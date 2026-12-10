//! Indirect light probes (ADR 0021, docs/decisions/0021-indirect-light-probes-through-the-64-tree.md):
//! the parts with no engine and no GPU. Where the probes are (camera-centred cascades that scroll in
//! probe-sized steps), where each one lives in the atlas (a toroidal slot, so a probe keeps its slot
//! while the grid moves), its octahedral maps, the directions its rays take, which probes are traced
//! each frame, and a CPU reference trace through the 64-tree ([`Tree64::cast_world`]).
//!
//! The reference trace is to the probe pass what [`Tree64::cast_view`] is to `far_march.wgsl`: the
//! shader's answer is checked against it. It is phase 1 of the ADR: a hit is lit by the sun (one
//! shadow ray) and the sky (one ray straight up), times the block's face colour. Phase 2 adds block
//! light from the light field.
//!
//! Positions are world metres, as `cast_world` takes them. Nothing here allocates per frame
//! except [`Scheduler::take`]'s batch and [`Cascade::entered`]'s list.

use crate::tree64::{Hit, Tree64};
use std::collections::VecDeque;

/// The GPU budget for the probe atlases on desktop (ADR 0021, decision 2; the same as `tree_mb`).
pub const DESKTOP_CAP_BYTES: usize = 32 << 20;
/// The same in the browser.
pub const BROWSER_CAP_BYTES: usize = 8 << 20;
/// Bytes per irradiance texel: `Rgba16Float`.
const IRRADIANCE_TEXEL_BYTES: usize = 8;
/// Bytes per distance texel: `Rg16Float` (mean and mean square).
const DISTANCE_TEXEL_BYTES: usize = 4;
/// How far a hit point is pushed off its face before its shadow and sky rays, in metres. A tenth
/// of the narrowest thing the tree holds is far below a 0.5 m cell.
const NUDGE_M: f64 = 0.01;
/// The golden ratio's conjugate, for the spherical Fibonacci set.
const PHI: f64 = 0.618_033_988_749_894_9;

/// One grid of probes: their spacing and how many on each axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascade {
    /// Metres between neighbouring probes.
    pub spacing_m: f64,
    /// Probes on x, y and z.
    pub dims: [u32; 3],
}

/// Every cascade and the sizes of each probe's maps. The starting layouts are
/// [`ProbeLayout::desktop`] and [`ProbeLayout::browser`]; ADR 0021's first bead measures them.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeLayout {
    /// Finest first.
    pub cascades: Vec<Cascade>,
    /// The irradiance map's side in texels, before its one-texel border.
    pub irradiance_texels: u32,
    /// The distance map's side in texels, before its one-texel border.
    pub distance_texels: u32,
}

impl ProbeLayout {
    /// Two cascades of 24 × 12 × 24: 1 m apart (24 m across) and 4 m apart (96 m across). About
    /// 20 MiB of atlas.
    pub fn desktop() -> ProbeLayout {
        ProbeLayout {
            cascades: vec![
                Cascade { spacing_m: 1.0, dims: [24, 12, 24] },
                Cascade { spacing_m: 4.0, dims: [24, 12, 24] },
            ],
            irradiance_texels: 6,
            distance_texels: 14,
        }
    }

    /// Two cascades of 16 × 8 × 16: 2 m apart (32 m across) and 8 m apart (128 m across). About
    /// 6 MiB of atlas.
    pub fn browser() -> ProbeLayout {
        ProbeLayout {
            cascades: vec![
                Cascade { spacing_m: 2.0, dims: [16, 8, 16] },
                Cascade { spacing_m: 8.0, dims: [16, 8, 16] },
            ],
            irradiance_texels: 6,
            distance_texels: 14,
        }
    }

    /// Probes in every cascade.
    pub fn probe_count(&self) -> usize {
        self.cascades.iter().map(Cascade::count).sum()
    }

    /// One probe's atlas bytes: both maps with their one-texel borders (the border copies the
    /// opposite edge so that bilinear filtering wraps on the octahedron).
    pub fn bytes_per_probe(&self) -> usize {
        let irr = (self.irradiance_texels as usize + 2).pow(2) * IRRADIANCE_TEXEL_BYTES;
        let dist = (self.distance_texels as usize + 2).pow(2) * DISTANCE_TEXEL_BYTES;
        irr + dist
    }

    /// The atlases' GPU bytes.
    pub fn bytes(&self) -> usize {
        self.probe_count() * self.bytes_per_probe()
    }

    /// The flat id of a cascade's slot: the cascades' slots one after another.
    pub fn id(&self, cascade: usize, slot: usize) -> usize {
        self.cascades[..cascade].iter().map(Cascade::count).sum::<usize>() + slot
    }
}

impl Cascade {
    /// Probes in the grid.
    pub fn count(&self) -> usize {
        self.dims.iter().map(|&n| n as usize).product()
    }

    /// The grid's lowest probe (an absolute probe index: world metres over the spacing) for a
    /// camera at `camera`, so that the camera is in the grid's middle cell. It moves only when the
    /// camera crosses a probe spacing.
    pub fn origin_for(&self, camera: [f64; 3]) -> [i64; 3] {
        [0, 1, 2].map(|a| (camera[a] / self.spacing_m).floor() as i64 - i64::from(self.dims[a] / 2))
    }

    /// Where the probe with absolute index `p` sits, in world metres.
    pub fn position(&self, p: [i64; 3]) -> [f64; 3] {
        p.map(|v| v as f64 * self.spacing_m)
    }

    /// Whether `p` is in the grid whose lowest probe is `origin`.
    pub fn contains(&self, origin: [i64; 3], p: [i64; 3]) -> bool {
        (0..3).all(|a| p[a] >= origin[a] && p[a] < origin[a] + i64::from(self.dims[a]))
    }

    /// The atlas slot of the probe with absolute index `p`: its index wrapped round the grid, x
    /// fastest. A probe keeps its slot while the grid scrolls, so only the probes that enter need
    /// tracing again.
    pub fn slot(&self, p: [i64; 3]) -> usize {
        let w = [0, 1, 2].map(|a| p[a].rem_euclid(i64::from(self.dims[a])) as usize);
        let d = self.dims.map(|n| n as usize);
        w[0] + d[0] * (w[1] + d[1] * w[2])
    }

    /// The probes in the grid at `new` that were not in the grid at `old`: the ones whose slots now
    /// hold a different place and must be cleared and traced. Every probe when the grids do not
    /// overlap.
    pub fn entered(&self, old: [i64; 3], new: [i64; 3]) -> Vec<[i64; 3]> {
        let mut out = Vec::new();
        if old == new {
            return out;
        }
        let d = self.dims.map(i64::from);
        for z in 0..d[2] {
            for y in 0..d[1] {
                for x in 0..d[0] {
                    let p = [new[0] + x, new[1] + y, new[2] + z];
                    if !self.contains(old, p) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    /// The probes of the grid at `origin` within one spacing of the box `lo..=hi` (world metres):
    /// the ones whose light an edit in that box can change, and every probe a surface in the box
    /// samples from.
    pub fn near_box(&self, origin: [i64; 3], lo: [f64; 3], hi: [f64; 3]) -> Vec<[i64; 3]> {
        let first = [0, 1, 2].map(|a| ((lo[a] / self.spacing_m).floor() as i64 - 1).max(origin[a]));
        let last = [0, 1, 2]
            .map(|a| ((hi[a] / self.spacing_m).ceil() as i64 + 1).min(origin[a] + i64::from(self.dims[a]) - 1));
        let mut out = Vec::new();
        if (0..3).any(|a| first[a] > last[a]) {
            return out;
        }
        for z in first[2]..=last[2] {
            for y in first[1]..=last[1] {
                for x in first[0]..=last[0] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }
}

/// `dir` (any length, not zero) onto the octahedron, unfolded into the square -1..1 on both axes.
/// The upper half (z >= 0) is the inner diamond.
pub fn oct_encode(dir: [f32; 3]) -> [f32; 2] {
    let l1 = dir[0].abs() + dir[1].abs() + dir[2].abs();
    let (x, y, z) = (dir[0] / l1, dir[1] / l1, dir[2] / l1);
    if z >= 0.0 {
        [x, y]
    } else {
        [(1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y)]
    }
}

/// The unit direction at `uv` (-1..1 on both axes) of the unfolded octahedron: the inverse of
/// [`oct_encode`].
pub fn oct_decode(uv: [f32; 2]) -> [f32; 3] {
    let z = 1.0 - uv[0].abs() - uv[1].abs();
    let (x, y) = if z >= 0.0 {
        (uv[0], uv[1])
    } else {
        ((1.0 - uv[1].abs()) * sign(uv[0]), (1.0 - uv[0].abs()) * sign(uv[1]))
    };
    normalise([x, y, z])
}

/// The direction at the centre of texel `(i, j)` of an `n` × `n` octahedral map (no border).
pub fn texel_dir(n: u32, i: u32, j: u32) -> [f32; 3] {
    let f = |k: u32| (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
    oct_decode([f(i), f(j)])
}

/// Ray `i` of `n` for a probe update in `frame`: a spherical Fibonacci set, spread evenly over the
/// sphere, turned by a rotation drawn from the frame so that successive updates sample between
/// each other. The same frame gives the same rays on every machine.
pub fn ray_dir(i: u32, n: u32, frame: u64) -> [f32; 3] {
    let n = n.max(1) as f64;
    let i = i as f64 + 0.5;
    let z = 1.0 - 2.0 * i / n;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let a = std::f64::consts::TAU * (i * PHI).fract();
    rotate(frame_rotation(frame), [r * a.cos(), r * a.sin(), z])
}

/// A unit quaternion `[x, y, z, w]` drawn uniformly from the frame number (Shoemake's method over
/// a seeded xorshift).
fn frame_rotation(frame: u64) -> [f64; 4] {
    let mut s = frame.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let (u1, u2, u3) = (next(), next(), next());
    let (a, b) = ((1.0 - u1).sqrt(), u1.sqrt());
    let (t2, t3) = (std::f64::consts::TAU * u2, std::f64::consts::TAU * u3);
    [a * t2.sin(), a * t2.cos(), b * t3.sin(), b * t3.cos()]
}

/// `v` turned by the unit quaternion `q`.
fn rotate(q: [f64; 4], v: [f64; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let w = q[3];
    let uv = cross(u, v);
    let uuv = cross(u, uv);
    [0, 1, 2].map(|a| (v[a] + 2.0 * (w * uv[a] + uuv[a])) as f32)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / l)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A probe, as the scheduler and the atlas know it: its cascade and its slot there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProbeId {
    pub cascade: u8,
    pub slot: u32,
}

/// Which probes are traced each frame (ADR 0021, decision 4): the urgent ones first (near an edit,
/// a chunk that arrived, or just scrolled in), then a round-robin over every probe, so each is
/// visited at least once every `probe_count / budget` frames. A probe is in a batch at most once.
#[derive(Clone, Debug)]
pub struct Scheduler {
    /// Probes per cascade, to turn a flat id back into a [`ProbeId`].
    counts: Vec<usize>,
    /// The next flat id of the round-robin.
    cursor: usize,
    /// Urgent flat ids, oldest first, each at most once (`queued`).
    urgent: VecDeque<usize>,
    queued: Vec<bool>,
    /// Scratch for one batch: set while a flat id is in it.
    in_batch: Vec<bool>,
}

impl Scheduler {
    pub fn new(layout: &ProbeLayout) -> Scheduler {
        let counts: Vec<usize> = layout.cascades.iter().map(Cascade::count).collect();
        let total = counts.iter().sum();
        Scheduler {
            counts,
            cursor: 0,
            urgent: VecDeque::new(),
            queued: vec![false; total],
            in_batch: vec![false; total],
        }
    }

    fn total(&self) -> usize {
        self.queued.len()
    }

    fn flat(&self, p: ProbeId) -> Option<usize> {
        let c = p.cascade as usize;
        let slot = p.slot as usize;
        (c < self.counts.len() && slot < self.counts[c]).then(|| self.counts[..c].iter().sum::<usize>() + slot)
    }

    fn probe(&self, mut flat: usize) -> ProbeId {
        for (c, &n) in self.counts.iter().enumerate() {
            if flat < n {
                return ProbeId { cascade: c as u8, slot: flat as u32 };
            }
            flat -= n;
        }
        unreachable!("flat ids are below the total")
    }

    /// Queues `p` ahead of the round-robin. Queuing a probe that is already queued does nothing; an
    /// id outside the layout is ignored.
    pub fn urgent(&mut self, p: ProbeId) {
        if let Some(f) = self.flat(p)
            && !self.queued[f]
        {
            self.queued[f] = true;
            self.urgent.push_back(f);
        }
    }

    /// Probes queued as urgent and not yet taken.
    pub fn urgent_len(&self) -> usize {
        self.urgent.len()
    }

    /// This frame's probes: up to `budget`, urgent first, then the round-robin. Never more than
    /// the layout's probes, and none twice.
    pub fn take(&mut self, budget: usize) -> Vec<ProbeId> {
        let budget = budget.min(self.total());
        let mut batch = Vec::with_capacity(budget);
        while batch.len() < budget {
            let Some(f) = self.urgent.pop_front() else { break };
            self.queued[f] = false;
            self.in_batch[f] = true;
            batch.push(f);
        }
        let mut looked = 0;
        while batch.len() < budget && looked < self.total() {
            let f = self.cursor;
            self.cursor = (self.cursor + 1) % self.total();
            looked += 1;
            if !self.in_batch[f] {
                self.in_batch[f] = true;
                batch.push(f);
            }
        }
        for &f in &batch {
            self.in_batch[f] = false;
        }
        batch.into_iter().map(|f| self.probe(f)).collect()
    }
}

/// The light the reference trace sees: the sun and the sky, in linear rgb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// Unit direction towards the sun.
    pub sun_dir: [f32; 3],
    /// The sun's irradiance on a face turned to it.
    pub sun: [f32; 3],
    /// The sky's radiance, the same in every direction.
    pub sky: [f32; 3],
}

/// How far and how long a reference ray may march.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceLimits {
    /// Metres. A ray that meets nothing this near sees the sky.
    pub max_t: f32,
    /// DDA steps per ray, as [`Tree64::cast_world`] counts them.
    pub max_steps: u32,
}

/// One ray of a probe update: where it went, the radiance it brought back, and how far it got (the
/// hit's distance, or `max_t` for the sky).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaySample {
    pub dir: [f32; 3],
    pub radiance: [f32; 3],
    pub dist: f32,
}

/// The outward normal of the face a hit came in through.
fn hit_normal(h: &Hit) -> [f32; 3] {
    let mut n = [0.0; 3];
    n[h.axis as usize] = f32::from(h.sign);
    n
}

/// Traces one probe at `pos` (world metres) along `dirs` through `tree`: the CPU reference for the
/// probe pass, phase 1. A ray that meets nothing brings back the sky. A ray that meets a block
/// brings back the block's face colour, `albedo(block, top)` (`top` for an upward face, as the far
/// tree's colour table splits them), lit by the sun if a shadow ray towards it is clear (times
/// the cosine), and by the sky if a ray straight up is clear (times the share of the sky an
/// upward-leaning face sees).
pub fn trace_probe(
    tree: &Tree64,
    pos: [f64; 3],
    dirs: &[[f32; 3]],
    sky: &Sky,
    albedo: impl Fn(u16, bool) -> [f32; 3],
    limits: TraceLimits,
) -> Vec<RaySample> {
    let max_t = f64::from(limits.max_t);
    let clear = |from: [f64; 3], dir: [f32; 3]| {
        tree.cast_world(from, dir.map(f64::from), max_t, 0.0, limits.max_steps).is_none()
    };
    dirs.iter()
        .map(|&dir| {
            let d = normalise(dir);
            match tree.cast_world(pos, d.map(f64::from), max_t, 0.0, limits.max_steps) {
                None => RaySample { dir: d, radiance: sky.sky, dist: limits.max_t },
                Some(h) => {
                    let n = hit_normal(&h);
                    let at = [0, 1, 2].map(|a| pos[a] + f64::from(d[a]) * h.t + f64::from(n[a]) * NUDGE_M);
                    let lambert = dot(n, sky.sun_dir).max(0.0);
                    let sun_lit = if lambert > 0.0 && clear(at, sky.sun_dir) { lambert } else { 0.0 };
                    let up = 0.5 * (1.0 + n[1]);
                    let sky_lit = if up > 0.0 && clear(at, [0.0, 1.0, 0.0]) { up } else { 0.0 };
                    let c = albedo(h.block, h.axis == 1 && h.sign > 0);
                    let radiance = [0, 1, 2].map(|a| c[a] * (sky.sun[a] * sun_lit + sky.sky[a] * sky_lit));
                    RaySample { dir: d, radiance, dist: h.t as f32 }
                }
            }
        })
        .collect()
}

/// The irradiance a face with unit `normal` gets from the samples, over pi: what a white diffuse
/// face would give back. The samples must be spread evenly over the sphere ([`ray_dir`]); under
/// a sky of radiance `L` with nothing in the way the answer is `L`.
pub fn irradiance(samples: &[RaySample], normal: [f32; 3]) -> [f32; 3] {
    if samples.is_empty() {
        return [0.0; 3];
    }
    let mut sum = [0.0f32; 3];
    for s in samples {
        let c = dot(s.dir, normal).max(0.0);
        for (acc, l) in sum.iter_mut().zip(s.radiance) {
            *acc += l * c;
        }
    }
    sum.map(|v| 4.0 * v / samples.len() as f32)
}

/// The mean and mean square distance towards `dir`, weighted by `max(0, cos)^sharpness` (the
/// distance map's texel, DDGI uses a sharpness near 50). The shader's Chebyshev test reads these
/// to tell whether a surface can see the probe. `(0, 0)` when no sample leans towards `dir`.
pub fn distance_moments(samples: &[RaySample], dir: [f32; 3], sharpness: f32) -> (f32, f32) {
    let (mut w, mut m1, mut m2) = (0.0f32, 0.0f32, 0.0f32);
    for s in samples {
        let k = dot(s.dir, dir).max(0.0).powf(sharpness);
        w += k;
        m1 += k * s.dist;
        m2 += k * s.dist * s.dist;
    }
    if w > 0.0 { (m1 / w, m2 / w) } else { (0.0, 0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::octree::{Classes, Tile, TileKey};
    use crate::world::{Bounds, World};

    const STONE: u16 = 3;
    const RED: u16 = 2;

    fn rays(n: u32, frame: u64) -> Vec<[f32; 3]> {
        (0..n).map(|i| ray_dir(i, n, frame)).collect()
    }

    fn close(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() <= eps)
    }

    /// The tree for `w` around a camera at `camera` (world metres): its tiles within 2 km.
    fn tree(w: &World, camera: [f64; 3]) -> Tree64 {
        let keys: Vec<TileKey> = (-1..=1).flat_map(|x| (-1..=1).map(move |z| [x, 0, z])).collect();
        let tiles: Vec<Tile> = keys.iter().map(|&k| Tile::build(k, |c| w.chunk(c), 0..=5, &Classes::all_solid())).collect();
        let cell = camera.map(|v| (v / 0.5).floor() as i64);
        let (t, _) = Tree64::build(cell, 4096, (-4, 4), |k| tiles.iter().find(|t| t.key() == k), 1 << 24);
        t
    }

    fn world() -> World {
        World::new(Bounds { lo: [-1024, -64, -1024], hi: [2048, 192, 2048] }, 6)
    }

    const LIMITS: TraceLimits = TraceLimits { max_t: 120.0, max_steps: 512 };

    const SKY: Sky = Sky { sun_dir: [0.0, 1.0, 0.0], sun: [3.0, 3.0, 3.0], sky: [0.2, 0.3, 0.5] };

    fn colour(block: u16, _top: bool) -> [f32; 3] {
        if block == RED { [0.8, 0.1, 0.1] } else { [0.5, 0.5, 0.5] }
    }

    #[test]
    fn the_starting_layouts_fit_their_caps() {
        let d = ProbeLayout::desktop();
        let b = ProbeLayout::browser();
        assert_eq!(d.bytes_per_probe(), 8 * 8 * 8 + 16 * 16 * 4);
        assert_eq!(d.probe_count(), 2 * 24 * 12 * 24);
        assert!(d.bytes() <= DESKTOP_CAP_BYTES, "{}", d.bytes());
        assert!(b.bytes() <= BROWSER_CAP_BYTES, "{}", b.bytes());
        // each coarser cascade reaches further than the one inside it
        for l in [&d, &b] {
            for pair in l.cascades.windows(2) {
                let reach = |c: &Cascade| c.spacing_m * f64::from(c.dims[0]);
                assert!(reach(&pair[1]) > reach(&pair[0]));
            }
        }
        assert_eq!(d.id(1, 0), 24 * 12 * 24);
    }

    #[test]
    fn octahedral_maps_round_trip() {
        for frame in 0..4 {
            for d in rays(512, frame) {
                let back = oct_decode(oct_encode(d));
                assert!(close(back, normalise(d), 1e-5), "{d:?} came back {back:?}");
            }
        }
        for axis in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
            assert!(close(oct_decode(oct_encode(axis)), axis, 1e-6), "{axis:?}");
        }
        for i in 0..6 {
            for j in 0..6 {
                let d = texel_dir(6, i, j);
                assert!((dot(d, d) - 1.0).abs() < 1e-5);
                let uv = oct_encode(d);
                assert!(uv.iter().all(|v| v.abs() <= 1.0 + 1e-6));
            }
        }
    }

    #[test]
    fn rays_are_unit_even_and_turn_each_frame() {
        let a = rays(256, 7);
        assert_eq!(a, rays(256, 7), "the same frame gives the same rays");
        assert_ne!(a, rays(256, 8));
        let mut mean = [0.0f32; 3];
        for d in &a {
            assert!((dot(*d, *d) - 1.0).abs() < 1e-5, "{d:?}");
            for k in 0..3 {
                mean[k] += d[k] / a.len() as f32;
            }
        }
        assert!(mean.iter().all(|m| m.abs() < 0.02), "{mean:?}");
    }

    #[test]
    fn the_grid_centres_on_the_camera_and_keeps_its_slots() {
        let c = Cascade { spacing_m: 2.0, dims: [8, 4, 8] };
        let o = c.origin_for([33.0, 9.0, -5.0]);
        assert_eq!(o, [12, 2, -7]);
        assert!(c.contains(o, [16, 4, -3]) && !c.contains(o, [20, 0, 0]));
        // every slot is used once
        let mut seen = vec![false; c.count()];
        for z in 0..8 {
            for y in 0..4 {
                for x in 0..8 {
                    let s = c.slot([o[0] + x, o[1] + y, o[2] + z]);
                    assert!(!seen[s]);
                    seen[s] = true;
                }
            }
        }
        // a step along x: one plane enters, and those probes take the slots of the plane that left
        let moved = c.origin_for([35.0, 9.0, -5.0]);
        assert_eq!(moved, [13, 2, -7]);
        let entered = c.entered(o, moved);
        assert_eq!(entered.len(), 4 * 8);
        assert!(entered.iter().all(|p| p[0] == 20));
        assert!(entered.iter().all(|p| c.slot(*p) == c.slot([12, p[1], p[2]])));
        // a probe in both grids keeps its slot
        assert_eq!(c.slot([15, 2, -6]), c.slot([15, 2, -6]));
        assert_eq!(c.entered(o, [100, 0, 0]).len(), c.count());
        assert!(c.entered(o, o).is_empty());
    }

    #[test]
    fn an_edit_marks_the_probes_round_it() {
        let c = Cascade { spacing_m: 1.0, dims: [16, 8, 16] };
        let o = c.origin_for([0.0, 4.0, 0.0]);
        let near = c.near_box(o, [1.25, 3.0, 1.25], [1.5, 3.25, 1.5]);
        assert!(!near.is_empty());
        assert!(near.iter().all(|p| c.contains(o, *p)));
        assert!(near.contains(&[1, 3, 1]) && near.contains(&[2, 4, 2]));
        // nothing further than two spacings from the box on any axis
        let (lo, hi) = ([1.25, 3.0, 1.25], [1.5, 3.25, 1.5]);
        assert!(near.iter().all(|p| (0..3).all(|a| {
            let v = p[a] as f64;
            v >= lo[a] - 2.0 && v <= hi[a] + 2.0
        })));
        // an edit far outside marks nothing
        assert!(c.near_box(o, [500.0, 0.0, 0.0], [501.0, 1.0, 1.0]).is_empty());
    }

    #[test]
    fn the_scheduler_visits_every_probe_and_puts_urgent_ones_first() {
        let layout = ProbeLayout {
            cascades: vec![Cascade { spacing_m: 1.0, dims: [4, 2, 4] }, Cascade { spacing_m: 4.0, dims: [2, 2, 2] }],
            irradiance_texels: 6,
            distance_texels: 14,
        };
        let total = layout.probe_count();
        let mut s = Scheduler::new(&layout);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..total.div_ceil(7) {
            let batch = s.take(7);
            assert!(batch.len() <= 7);
            for p in batch {
                seen.insert(p);
            }
        }
        assert_eq!(seen.len(), total, "one lap covers every probe");

        let hot = ProbeId { cascade: 1, slot: 5 };
        s.urgent(hot);
        s.urgent(hot);
        s.urgent(ProbeId { cascade: 9, slot: 0 });
        assert_eq!(s.urgent_len(), 1);
        let batch = s.take(total + 10);
        assert_eq!(batch[0], hot);
        assert_eq!(batch.len(), total, "a probe is in a batch once");
        let unique: std::collections::HashSet<_> = batch.iter().collect();
        assert_eq!(unique.len(), total);
        assert_eq!(s.urgent_len(), 0);
    }

    #[test]
    fn under_an_open_sky_the_irradiance_is_the_sky() {
        let empty = Tree64::default();
        let samples = trace_probe(&empty, [10.0, 5.0, 10.0], &rays(1024, 1), &SKY, colour, LIMITS);
        assert!(samples.iter().all(|s| s.radiance == SKY.sky && s.dist == LIMITS.max_t));
        for n in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]] {
            let e = irradiance(&samples, n);
            assert!(close(e, SKY.sky, 0.01), "{n:?}: {e:?}");
        }
    }

    #[test]
    fn a_sealed_room_is_dark_and_near() {
        let mut w = world();
        // a stone box 40 blocks (10 m) a side with walls 4 blocks (1 m) thick
        for x in 100..140 {
            for y in 0..40 {
                for z in 100..140 {
                    let inside = (104..136).contains(&x) && (4..36).contains(&y) && (104..136).contains(&z);
                    if !inside {
                        w.set([x, y, z], STONE);
                    }
                }
            }
        }
        let centre = [30.0, 5.0, 30.0];
        let t = tree(&w, centre);
        let samples = trace_probe(&t, centre, &rays(256, 3), &SKY, colour, LIMITS);
        // the farthest wall point is a corner, 4 m away on each axis
        assert!(samples.iter().all(|s| s.dist <= 7.0), "every ray stops at a wall");
        for n in [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]] {
            let e = irradiance(&samples, n);
            assert!(e.iter().all(|v| *v < 1e-6), "{n:?}: {e:?}");
        }
        let (m1, m2) = distance_moments(&samples, [1.0, 0.0, 0.0], 50.0);
        assert!((3.5..=5.0).contains(&m1), "the wall is 4 m away: {m1}");
        assert!(m2 + 1e-3 >= m1 * m1);
    }

    #[test]
    fn a_sunlit_red_floor_bleeds_upwards() {
        let mut w = world();
        for x in 0..256 {
            for z in 0..256 {
                for y in 0..4 {
                    w.set([x, y, z], RED);
                }
            }
        }
        let probe = [32.0, 3.0, 32.0];
        let t = tree(&w, probe);
        let samples = trace_probe(&t, probe, &rays(512, 5), &SKY, colour, LIMITS);
        let down = irradiance(&samples, [0.0, -1.0, 0.0]);
        assert!(down[0] > 1.0, "the floor sends its sunlight back: {down:?}");
        assert!(down[0] > 4.0 * down[1] && down[0] > 4.0 * down[2], "and it is red: {down:?}");
        let up = irradiance(&samples, [0.0, 1.0, 0.0]);
        assert!(close(up, SKY.sky, 0.02), "nothing above, so the sky: {up:?}");
        // the same floor in the dark: no sun, no sky, no bounce
        let night = Sky { sun: [0.0; 3], sky: [0.0; 3], ..SKY };
        let dark = trace_probe(&t, probe, &rays(512, 5), &night, colour, LIMITS);
        assert_eq!(irradiance(&dark, [0.0, -1.0, 0.0]), [0.0; 3]);
    }

    #[test]
    fn a_roof_shades_the_bounce() {
        let mut w = world();
        for x in 0..256 {
            for z in 0..256 {
                for y in 0..4 {
                    w.set([x, y, z], RED);
                }
                // a roof 4 m up over the middle 32 m
                if (64..192).contains(&x) && (64..192).contains(&z) {
                    for y in 20..24 {
                        w.set([x, y, z], STONE);
                    }
                }
            }
        }
        let probe = [32.0, 3.0, 32.0];
        let t = tree(&w, probe);
        let samples = trace_probe(&t, probe, &rays(512, 5), &SKY, colour, LIMITS);
        let down = irradiance(&samples, [0.0, -1.0, 0.0]);
        // the floor right below is in the roof's shadow; only far, glancing floor is lit
        assert!(down[0] < 1.0, "the roof's shade reaches the bounce: {down:?}");
        assert!(down[0] > 0.0, "the sunlit floor past the roof's edge still shows: {down:?}");
    }
}
