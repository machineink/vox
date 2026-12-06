//! Original voxel creatures for the wildlife (`docs/design/procgen.md`, *Wildlife*): six species
//! (rabbit, deer, goat, bird, fish, crab), each a few rigid parts grown from a seed. **Look only**:
//! where they live and walk is in `vox-core::wildlife`, and they are drawn in `vox-world`.
//!
//! Built at [`VOXEL_M`] (6.25 cm, the plants' voxel size) in the creature's own frame: x points
//! forward, y up, z to the animal's side, and the ground is y = 0 under the middle of the body.
//! A part turns about its pivot by [`swing_deg`], read from the integer [`GAIT`] table, so the
//! same numbers come out on every target. There is no `sin` or `cos` here; the renderer takes
//! those. The shapes are written in this file, with no outside art.
//!
//! Every creature fits in a 2 m box, and a bird's wings span at least a metre.

use std::collections::BTreeMap;

use crate::grow::VOXEL_M;
use crate::rng::Rng;

/// Half a voxel: the smallest radius a shape is drawn with, so a thin limb is still a voxel.
const HALF: f32 = VOXEL_M * 0.5;

/// What a creature voxel is made of. The renderer picks the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mat {
    /// a rabbit's or goat's coat
    Fur,
    /// a lighter patch of fur: a belly, a face
    FurLight,
    /// a darker coat, a rabbit's feet
    FurDark,
    /// a deer's coat
    Hide,
    /// a deer's lighter patches
    HideLight,
    /// a stag's antlers
    Antler,
    /// a goat's horns
    Horn,
    /// hooves
    Hoof,
    /// a bird's body and wings
    Feather,
    /// a bird's breast
    FeatherLight,
    /// a bird's beak, and its legs
    Beak,
    /// a fish's body
    Scale,
    /// a fish's belly
    ScaleLight,
    /// fins and a tail fin
    Fin,
    /// a crab's shell and arms
    Shell,
    /// a crab's underside and legs
    ShellDark,
    /// eyes
    Eye,
    /// a nose
    Nose,
}

/// How a part moves while its creature walks, flies or swims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait {
    /// part of the body: it does not move
    Still,
    /// turns forward and back about its pivot (legs, the crab's arms)
    Leg(u8),
    /// turns about the body's long axis, up and down (wings)
    Flap(u8),
    /// turns from side to side (tails, fins)
    Sway(u8),
}

/// One stride's swing in degrees, by step 0 to 7. The phase of a part (its `u8` in [`Gait`])
/// is an offset into this table: a part at phase 4 swings against one at phase 0.
pub const GAIT: [i32; 8] = [0, 12, 20, 12, 0, -12, -20, -12];

/// The swing of a part in degrees at `step` of the gait cycle. Any step works: it wraps every 8.
pub fn swing_deg(gait: Gait, step: u32) -> i32 {
    let phase = match gait {
        Gait::Still => return 0,
        Gait::Leg(p) | Gait::Flap(p) | Gait::Sway(p) => p,
    };
    // Reduce `step` first: `step + phase` would overflow near u32::MAX (a panic in debug and a
    // wrong step in release, and wasm is built with overflow wrapping on).
    GAIT[((step % 8) + u32::from(phase)) as usize % 8]
}

/// A rigid piece of a creature. Its voxels are in the creature's frame, not the pivot's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// the part's voxels and what each is made of, in the creature's frame
    pub voxels: BTreeMap<[i32; 3], Mat>,
    /// the joint the part turns about, in voxels
    pub pivot: [i32; 3],
    /// how the part moves while the creature does
    pub gait: Gait,
}

impl Part {
    fn new(pivot_m: V3, gait: Gait) -> Self {
        Self {
            voxels: BTreeMap::new(),
            pivot: vox(pivot_m),
            gait,
        }
    }
}

/// A grown creature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Creature {
    /// which of the six species this is
    pub species: Species,
    /// 0 to 3: a colour variant the renderer may pick. The same seed gives the same one.
    pub variant: u8,
    /// the body first, then the parts that move with the gait
    pub parts: Vec<Part>,
}

impl Creature {
    /// The size of the box round every voxel, metres (x, y, z). Zero for an empty creature.
    pub fn size_m(&self) -> [f32; 3] {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for part in &self.parts {
            for v in part.voxels.keys() {
                for (a, c) in v.iter().enumerate() {
                    lo[a] = lo[a].min(*c);
                    hi[a] = hi[a].max(*c);
                }
            }
        }
        if lo[0] > hi[0] {
            return [0.0; 3];
        }
        [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) as f32 * VOXEL_M)
    }
}

/// The six species.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Rabbit,
    Deer,
    Goat,
    Bird,
    Fish,
    Crab,
}

impl Species {
    pub const ALL: [Species; 6] = [
        Species::Rabbit,
        Species::Deer,
        Species::Goat,
        Species::Bird,
        Species::Fish,
        Species::Crab,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Species::Rabbit => "rabbit",
            Species::Deer => "deer",
            Species::Goat => "goat",
            Species::Bird => "bird",
            Species::Fish => "fish",
            Species::Crab => "crab",
        }
    }

    /// Grows one creature of this species from `seed`.
    pub fn grow(self, seed: u64) -> Creature {
        // A salt, so the creature's numbers are not the plants' for the same seed.
        let mut r = Rng::new(seed ^ 0xA11_CE5E_ED00_D1CE);
        let variant = r.below(4) as u8;
        // Each creature is a little bigger or smaller than the next.
        let s = r.range(0.9, 1.1);
        let parts = match self {
            Species::Rabbit => rabbit(&mut r, s),
            Species::Deer => deer(&mut r, s),
            Species::Goat => goat(&mut r, s),
            Species::Bird => bird(&mut r, s),
            Species::Fish => fish(s),
            Species::Crab => crab(&mut r, s),
        };
        Creature {
            species: self,
            variant,
            parts,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// shapes, in metres in the creature's frame
// ---------------------------------------------------------------------------------------------

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The voxel holding a point, metres.
fn vox(p: V3) -> [i32; 3] {
    p.map(|x| (x / VOXEL_M).floor() as i32)
}

/// The middle of a voxel, metres. Shapes are tested at voxel centres.
fn centre(v: [i32; 3]) -> V3 {
    v.map(|x| (x as f32 + 0.5) * VOXEL_M)
}

/// Writes a voxel unless it lies under the ground: the feet stand on y = 0.
fn put(part: &mut Part, v: [i32; 3], m: Mat) {
    if v[1] < 0 {
        return;
    }
    part.voxels.insert(v, m);
}

/// An ellipsoid of radii `r` (metres) round `c`. Later shapes overwrite earlier ones, so a belly
/// or an eye is drawn after the body it sits on.
fn ellipsoid(part: &mut Part, c: V3, r: V3, m: Mat) {
    let r = r.map(|x| x.max(HALF));
    let lo = vox(sub(c, r));
    let hi = vox(add(c, r));
    let mut drawn = false;
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let q = sub(centre([x, y, z]), c);
                let e = (q[0] / r[0]) * (q[0] / r[0])
                    + (q[1] / r[1]) * (q[1] / r[1])
                    + (q[2] / r[2]) * (q[2] / r[2]);
                if e <= 1.0 {
                    put(part, [x, y, z], m);
                    drawn = true;
                }
            }
        }
    }
    // a shape thinner than a voxel still shows as one voxel, so an eye or a fin is never lost
    if !drawn {
        put(part, vox(c), m);
    }
}

/// A round-ended limb from `a` to `b`, radius `rad` (metres).
fn capsule(part: &mut Part, a: V3, b: V3, rad: f32, m: Mat) {
    let rad = rad.max(HALF);
    let d = sub(b, a);
    let l2 = dot(d, d);
    let lo = vox(std::array::from_fn(|i| a[i].min(b[i]) - rad));
    let hi = vox(std::array::from_fn(|i| a[i].max(b[i]) + rad));
    let mut drawn = false;
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let c = centre([x, y, z]);
                let t = if l2 < 1e-9 {
                    0.0
                } else {
                    (dot(sub(c, a), d) / l2).clamp(0.0, 1.0)
                };
                let q = sub(c, add(a, mul(d, t)));
                if dot(q, q) <= rad * rad {
                    put(part, [x, y, z], m);
                    drawn = true;
                }
            }
        }
    }
    if !drawn {
        put(part, vox(mul(add(a, b), 0.5)), m);
    }
}

/// A leg from `hip` to `foot`, swinging by `phase`. Its last 5 cm are the hoof or foot.
fn leg(hip: V3, foot: V3, rad: f32, phase: u8, skin: Mat, hoof: Mat) -> Part {
    let mut p = Part::new(hip, Gait::Leg(phase));
    capsule(&mut p, hip, foot, rad, skin);
    capsule(&mut p, add(foot, [0.0, 0.05, 0.0]), foot, rad, hoof);
    p
}

// ---------------------------------------------------------------------------------------------
// the species
// ---------------------------------------------------------------------------------------------

fn rabbit(r: &mut Rng, s: f32) -> Vec<Part> {
    let ear = r.range(0.13, 0.19);
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.2, 0.0],
        [0.15 * s, 0.11 * s, 0.1 * s],
        Mat::Fur,
    );
    ellipsoid(
        &mut body,
        [0.0, 0.15, 0.0],
        [0.12 * s, 0.06, 0.08],
        Mat::FurLight,
    );
    ellipsoid(
        &mut body,
        [-0.16, 0.22, 0.0],
        [0.05, 0.05, 0.05],
        Mat::FurLight,
    );
    ellipsoid(
        &mut body,
        [0.17, 0.27, 0.0],
        [0.075 * s, 0.07 * s, 0.065 * s],
        Mat::Fur,
    );
    ellipsoid(&mut body, [0.245, 0.25, 0.0], [0.02, 0.02, 0.02], Mat::Nose);
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            &mut body,
            [0.215, 0.29, 0.055 * side],
            [0.018, 0.018, 0.018],
            Mat::Eye,
        );
        capsule(
            &mut body,
            [0.17, 0.33, 0.03 * side],
            [0.16, 0.33 + ear, 0.03 * side],
            0.022,
            Mat::Fur,
        );
    }
    let mut parts = vec![body];
    for (x, z, phase) in [
        (0.1, -0.07, 0),
        (0.1, 0.07, 4),
        (-0.1, -0.07, 4),
        (-0.1, 0.07, 0),
    ] {
        parts.push(leg(
            [x, 0.13, z],
            [x, 0.0, z],
            0.03,
            phase,
            Mat::Fur,
            Mat::FurDark,
        ));
    }
    parts
}

fn deer(r: &mut Rng, s: f32) -> Vec<Part> {
    // stags carry antlers; does do not
    let antlers = r.below(2) == 1;
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.85, 0.0],
        [0.45 * s, 0.2 * s, 0.2 * s],
        Mat::Hide,
    );
    ellipsoid(
        &mut body,
        [-0.42, 0.9, 0.0],
        [0.12, 0.14, 0.16],
        Mat::HideLight,
    );
    capsule(
        &mut body,
        [0.36, 0.9, 0.0],
        [0.5, 1.2, 0.0],
        0.09,
        Mat::Hide,
    );
    ellipsoid(&mut body, [0.56, 1.27, 0.0], [0.13, 0.1, 0.09], Mat::Hide);
    ellipsoid(&mut body, [0.69, 1.24, 0.0], [0.04, 0.04, 0.04], Mat::Nose);
    capsule(
        &mut body,
        [-0.45, 0.95, 0.0],
        [-0.52, 0.85, 0.0],
        0.03,
        Mat::HideLight,
    );
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            &mut body,
            [0.6, 1.3, 0.09 * side],
            [0.02, 0.02, 0.02],
            Mat::Eye,
        );
        capsule(
            &mut body,
            [0.5, 1.32, 0.07 * side],
            [0.46, 1.33, 0.22 * side],
            0.03,
            Mat::Hide,
        );
        if antlers {
            capsule(
                &mut body,
                [0.5, 1.36, 0.07 * side],
                [0.5, 1.6 * s, 0.12 * side],
                0.018,
                Mat::Antler,
            );
            capsule(
                &mut body,
                [0.5, 1.5, 0.12 * side],
                [0.42, 1.58 * s, 0.2 * side],
                0.018,
                Mat::Antler,
            );
        }
    }
    let mut parts = vec![body];
    for (x, z, phase) in [
        (0.3, -0.11, 0),
        (0.3, 0.11, 4),
        (-0.3, -0.11, 4),
        (-0.3, 0.11, 0),
    ] {
        parts.push(leg(
            [x, 0.8, z],
            [x, 0.0, z],
            0.04,
            phase,
            Mat::Hide,
            Mat::Hoof,
        ));
    }
    parts
}

fn goat(r: &mut Rng, s: f32) -> Vec<Part> {
    let horn = r.range(0.12, 0.16);
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.6, 0.0],
        [0.33 * s, 0.18 * s, 0.16 * s],
        Mat::Fur,
    );
    capsule(&mut body, [0.3, 0.7, 0.0], [0.42, 0.9, 0.0], 0.07, Mat::Fur);
    ellipsoid(&mut body, [0.46, 0.95, 0.0], [0.1, 0.09, 0.08], Mat::Fur);
    ellipsoid(
        &mut body,
        [0.54, 0.9, 0.0],
        [0.05, 0.05, 0.05],
        Mat::FurLight,
    );
    capsule(
        &mut body,
        [0.52, 0.86, 0.0],
        [0.5, 0.76, 0.0],
        0.02,
        Mat::FurDark,
    );
    capsule(
        &mut body,
        [-0.33, 0.7, 0.0],
        [-0.38, 0.76, 0.0],
        0.03,
        Mat::Fur,
    );
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            &mut body,
            [0.52, 0.98, 0.05 * side],
            [0.015, 0.015, 0.015],
            Mat::Eye,
        );
        capsule(
            &mut body,
            [0.44, 1.02, 0.05 * side],
            [0.4, 1.02 + horn, 0.1 * side],
            0.02,
            Mat::Horn,
        );
    }
    let mut parts = vec![body];
    for (x, z, phase) in [
        (0.2, -0.1, 0),
        (0.2, 0.1, 4),
        (-0.2, -0.1, 4),
        (-0.2, 0.1, 0),
    ] {
        parts.push(leg(
            [x, 0.4, z],
            [x, 0.0, z],
            0.03,
            phase,
            Mat::Fur,
            Mat::Hoof,
        ));
    }
    parts
}

fn bird(r: &mut Rng, s: f32) -> Vec<Part> {
    // from the shoulder to the wing tip: 0.44 to 0.5 m, so the span is at least a metre
    let wing = r.range(0.44, 0.5);
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.3, 0.0],
        [0.14 * s, 0.11 * s, 0.09 * s],
        Mat::Feather,
    );
    ellipsoid(
        &mut body,
        [0.02, 0.27, 0.0],
        [0.1, 0.06, 0.07],
        Mat::FeatherLight,
    );
    ellipsoid(
        &mut body,
        [0.14, 0.4, 0.0],
        [0.07, 0.065, 0.065],
        Mat::Feather,
    );
    ellipsoid(&mut body, [0.21, 0.39, 0.0], [0.04, 0.02, 0.02], Mat::Beak);
    ellipsoid(
        &mut body,
        [-0.19, 0.27, 0.0],
        [0.07, 0.025, 0.07],
        Mat::Feather,
    );
    let mut wings = Vec::new();
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            &mut body,
            [0.16, 0.42, 0.04 * side],
            [0.012, 0.012, 0.012],
            Mat::Eye,
        );
        // the wing turns about its shoulder, so it flaps up and down
        let mut w = Part::new([0.0, 0.34, 0.08 * side], Gait::Flap(0));
        ellipsoid(
            &mut w,
            [-0.02, 0.34, (0.08 + wing / 2.0) * side],
            [0.1, 0.03, wing / 2.0],
            Mat::Feather,
        );
        wings.push(w);
    }
    let mut parts = vec![body];
    parts.extend(wings);
    for (z, phase) in [(-0.03, 0), (0.03, 4)] {
        parts.push(leg(
            [0.0, 0.2, z],
            [0.02, 0.0, z],
            0.02,
            phase,
            Mat::Beak,
            Mat::Beak,
        ));
    }
    parts
}

fn fish(s: f32) -> Vec<Part> {
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.1, 0.0],
        [0.18 * s, 0.09 * s, 0.05 * s],
        Mat::Scale,
    );
    ellipsoid(
        &mut body,
        [0.0, 0.07, 0.0],
        [0.16 * s, 0.04, 0.04],
        Mat::ScaleLight,
    );
    ellipsoid(&mut body, [-0.02, 0.2, 0.0], [0.07, 0.05, 0.01], Mat::Fin);
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            &mut body,
            [0.08, 0.08, 0.06 * side],
            [0.05, 0.02, 0.02],
            Mat::Fin,
        );
        ellipsoid(
            &mut body,
            [0.12, 0.12, 0.04 * side],
            [0.02, 0.02, 0.02],
            Mat::Eye,
        );
    }
    // the tail fin turns about the body's vertical axis, so it wags side to side
    let mut tail = Part::new([-0.16, 0.1, 0.0], Gait::Sway(0));
    ellipsoid(&mut tail, [-0.23, 0.1, 0.0], [0.07, 0.1, 0.01], Mat::Fin);
    vec![body, tail]
}

fn crab(r: &mut Rng, s: f32) -> Vec<Part> {
    let mut body = Part::new([0.0; 3], Gait::Still);
    ellipsoid(
        &mut body,
        [0.0, 0.07, 0.0],
        [0.1 * s, 0.05, 0.15 * s],
        Mat::Shell,
    );
    ellipsoid(
        &mut body,
        [0.0, 0.05, 0.0],
        [0.09 * s, 0.03, 0.13 * s],
        Mat::ShellDark,
    );
    for side in [-1.0f32, 1.0] {
        capsule(
            &mut body,
            [0.09, 0.08, 0.04 * side],
            [0.11, 0.15, 0.05 * side],
            0.012,
            Mat::Shell,
        );
        ellipsoid(
            &mut body,
            [0.11, 0.16, 0.05 * side],
            [0.02, 0.02, 0.02],
            Mat::Eye,
        );
    }
    let mut parts = vec![body];
    // the arms wave against each other; the claw's tip is the pincer
    for side in [-1.0f32, 1.0] {
        let phase = if side < 0.0 { 0 } else { 4 };
        let mut arm = Part::new([0.1, 0.06, 0.12 * side], Gait::Sway(phase));
        capsule(
            &mut arm,
            [0.1, 0.06, 0.12 * side],
            [0.22, 0.06, 0.2 * side],
            0.03,
            Mat::Shell,
        );
        ellipsoid(
            &mut arm,
            [0.27, 0.06, 0.22 * side],
            [0.05, 0.03, 0.04],
            Mat::Shell,
        );
        parts.push(arm);
    }
    for side in [-1.0f32, 1.0] {
        for i in 0..3u8 {
            let x = (f32::from(i) - 1.0) * 0.05 * r.range(0.9, 1.1);
            let phase = 2 * i + if side < 0.0 { 0 } else { 4 };
            parts.push(leg(
                [x, 0.06, 0.1 * side],
                [x * 1.5, 0.0, 0.26 * side],
                0.02,
                phase,
                Mat::ShellDark,
                Mat::ShellDark,
            ));
        }
    }
    parts
}

// ---------------------------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_parts() {
        for s in Species::ALL {
            assert_eq!(s.grow(42), s.grow(42), "{}", s.name());
        }
    }

    #[test]
    fn another_seed_gives_other_parts() {
        // One pair of seeds can collide (a fish varies only by its size and variant), so look
        // across several seeds.
        for s in Species::ALL {
            let first = s.grow(0);
            assert!(
                (1..16).any(|seed| s.grow(seed) != first),
                "{} varies with its seed",
                s.name()
            );
        }
    }

    #[test]
    fn every_part_is_drawn_and_stands_on_the_ground() {
        for s in Species::ALL {
            let c = s.grow(5);
            assert!(!c.parts.is_empty(), "{}", s.name());
            for p in &c.parts {
                assert!(!p.voxels.is_empty(), "{}: an empty part", s.name());
                assert!(
                    p.voxels.keys().all(|v| v[1] >= 0),
                    "{}: a voxel under the ground",
                    s.name()
                );
            }
        }
    }

    #[test]
    fn creatures_fit_in_two_metres() {
        for s in Species::ALL {
            for seed in 0..16 {
                let size = s.grow(seed).size_m();
                // size_m is zero for an empty creature, so > 0 also says it has voxels
                for m in size {
                    assert!(m > 0.0 && m <= 2.0, "{} {seed}: {size:?}", s.name());
                }
            }
        }
    }

    #[test]
    fn a_bird_has_a_metre_of_wing() {
        for seed in 0..16 {
            let size = Species::Bird.grow(seed).size_m();
            // wings span the side, z
            assert!(size[2] >= 1.0, "bird {seed}: {size:?}");
        }
    }

    #[test]
    fn the_gait_table_turns_back_on_itself() {
        for i in 0..4 {
            assert_eq!(GAIT[i + 4], -GAIT[i]);
        }
        assert_eq!(swing_deg(Gait::Still, 3), 0);
        assert_eq!(swing_deg(Gait::Leg(0), 9), swing_deg(Gait::Leg(0), 1));
        assert_eq!(swing_deg(Gait::Sway(4), 0), swing_deg(Gait::Leg(0), 4));
    }

    #[test]
    fn the_gait_wraps_at_the_top_of_u32() {
        // u32::MAX is 7 mod 8, so the step is 7 and the phase is taken from there
        assert_eq!(swing_deg(Gait::Leg(0), u32::MAX), GAIT[7]);
        assert_eq!(swing_deg(Gait::Leg(1), u32::MAX), GAIT[0]);
        assert_eq!(swing_deg(Gait::Leg(0), u32::MAX - 7), GAIT[0]);
        assert_eq!(swing_deg(Gait::Leg(0), u32::MAX - 6), GAIT[1]);
    }
}
