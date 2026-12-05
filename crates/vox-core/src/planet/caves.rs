//! The cave network's graph: where the tunnels run, before anything is carved (`docs/design/procgen.md`,
//! section 2).
//!
//! The world is a lattice of cells 128 × 64 × 128 blocks, global in x, y and z. Each cell holds one
//! **node** at a hashed offset. Two cells that share a face are **linked** when a hash of the pair is
//! under `100 + cave_permille` in a thousand. The pair is keyed by its lower cell, so both cells ask
//! the same question. A node is a **cavern** one time in twelve (radius 10 to 18), else a tunnel
//! junction (radius 3 to 7). A **segment** joins two linked nodes, and it exists only when both nodes
//! stand at full strength (`Planet::strength`, the legacy tiles' mask), so a cave is whole or absent.
//!
//! This module reads the seed, the map's width, the cave switch and the legacy mask. It reads no
//! ground: no column, height or water. `carve.rs` (a later bead) turns segments into rock to remove.
//!
//! The lattice wraps in x at the map's width. A width is a multiple of 1,024, so of 128: a node one
//! width away is the same node, moved a width on. Integers only, so every machine agrees.

use super::Planet;
use super::features::FULL;
use crate::terrain::mix;

/// The side of a cell in blocks, `[x, y, z]`. A divisor of every map's width.
const CELL: [i64; 3] = [128, 64, 128];
/// The farthest a cave reaches from its segment: the largest radius (18) plus the wobble (2). A
/// segment whose endpoints, grown by this, miss a box cannot reach into it.
const REACH: i64 = 20;
/// Salt for the cave hashes, so they differ from every other hash of the seed.
const SALT: u64 = 0x5f1c_93e2_7a4d_b608;
/// Links per thousand before the switch: at `cave_permille` 300, 400 in a thousand (40 %).
const LINK_BASE: u64 = 100;
/// One node in this many is a cavern.
const CAVERN_ODDS: u64 = 12;

/// A node of the graph: a cell's point and its radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    /// Global block position, `[x, y, z]`.
    pub at: [i32; 3],
    /// Radius in blocks: 10 to 18 for a cavern, 3 to 7 for a junction.
    pub radius: i32,
    pub cavern: bool,
}

/// A tunnel between two linked nodes, in global blocks, with each end's radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub ra: i32,
    pub rb: i32,
}

/// A hash for one field of cell `c`, which must already be wrapped (see [`wrapped`]).
fn draw(seed: u64, c: [i64; 3], field: u64) -> u64 {
    let cell = mix((c[0] as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (c[1] as u64).wrapping_mul(0x8cb9_2ba7_2f3d_8dd7)
        ^ (c[2] as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ (field << 48));
    mix(seed ^ SALT ^ cell)
}

/// Cell `c` with its x taken modulo the map's width in cells, so a cell one width away draws the
/// same numbers as the cell it copies.
fn wrapped(planet: &Planet, c: [i64; 3]) -> [i64; 3] {
    [c[0].rem_euclid(planet.width() / CELL[0]), c[1], c[2]]
}

/// Clamps a global position to `i32`. Only a map far past its own size reaches the clamp.
fn block(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// The node of cell `c`. Its x is unwrapped: `c[0]` one width's cells on gives the same node at
/// one width more.
pub(crate) fn node(planet: &Planet, c: [i64; 3]) -> Node {
    let w = wrapped(planet, c);
    let offset = |field: u64, size: i64| (draw(planet.seed, w, field) % size as u64) as i64;
    let at = [
        c[0] * CELL[0] + offset(0, CELL[0]),
        c[1] * CELL[1] + offset(1, CELL[1]),
        c[2] * CELL[2] + offset(2, CELL[2]),
    ];
    let cavern = draw(planet.seed, w, 3).is_multiple_of(CAVERN_ODDS);
    let r = draw(planet.seed, w, 4);
    let radius = if cavern {
        10 + (r % 9) as i32
    } else {
        3 + (r % 5) as i32
    };
    Node {
        at: [block(at[0]), block(at[1]), block(at[2])],
        radius,
        cavern,
    }
}

/// Whether the cell `lower` and its neighbour one step up on `axis` are linked. Off with the cave
/// switch at 0, so no caves are made at all.
fn linked(planet: &Planet, lower: [i64; 3], axis: usize) -> bool {
    if planet.params.cave_permille == 0 {
        return false;
    }
    let h = draw(planet.seed, wrapped(planet, lower), 16 + axis as u64);
    h % 1000 < LINK_BASE + u64::from(planet.params.cave_permille)
}

/// Whether cells `a` and `b` share a face and are linked. The same answer whichever is first.
fn joined(planet: &Planet, a: [i64; 3], b: [i64; 3]) -> bool {
    let Some(axis) = (0..3).find(|&i| a[i] != b[i]) else {
        return false;
    };
    let face = (0..3).all(|i| i == axis || a[i] == b[i]) && (a[axis] - b[axis]).abs() == 1;
    if !face {
        return false;
    }
    let lower = if a[axis] < b[axis] { a } else { b };
    linked(planet, lower, axis)
}

/// The cave strength at a node: the legacy mask at its own column, which must be full.
fn strength_at(planet: &Planet, at: [i32; 3]) -> i64 {
    planet.strength(at[0], at[2])
}

/// The segment from cell `lower` to its neighbour on `axis`, when the two are linked and both nodes
/// are at full strength.
fn segment(planet: &Planet, lower: [i64; 3], axis: usize) -> Option<Segment> {
    if !linked(planet, lower, axis) {
        return None;
    }
    let mut upper = lower;
    upper[axis] += 1;
    let (a, b) = (node(planet, lower), node(planet, upper));
    if strength_at(planet, a.at) != FULL || strength_at(planet, b.at) != FULL {
        return None;
    }
    Some(Segment {
        a: a.at,
        b: b.at,
        ra: a.radius,
        rb: b.radius,
    })
}

/// Whether a segment's endpoints, grown by [`REACH`], meet the box `lo..=hi`.
fn meets(s: &Segment, lo: [i32; 3], hi: [i32; 3]) -> bool {
    (0..3).all(|i| {
        let a = i64::from(s.a[i].min(s.b[i])) - REACH;
        let b = i64::from(s.a[i].max(s.b[i])) + REACH;
        a <= i64::from(hi[i]) && b >= i64::from(lo[i])
    })
}

/// The segments that could reach the box `lo..=hi` (inclusive, `[x, y, z]`): those whose endpoints,
/// grown by [`REACH`], meet it. Empty with the cave switch at 0.
pub(crate) fn segments_near(planet: &Planet, lo: [i32; 3], hi: [i32; 3]) -> Vec<Segment> {
    let mut out = Vec::new();
    if planet.params.cave_permille == 0 {
        return out;
    }
    // An endpoint lies in `lo - REACH ..= hi + REACH`, so its cell is in `e0..=e1`. A segment is
    // keyed by its lower cell, one below its lower endpoint at most, so the keys run one lower.
    let range = |axis: usize| {
        let s = CELL[axis];
        let e0 = (i64::from(lo[axis]) - REACH).div_euclid(s);
        let e1 = (i64::from(hi[axis]) + REACH).div_euclid(s);
        (e0 - 1)..=e1
    };
    let (xs, ys, zs) = (range(0), range(1), range(2));
    for z in zs {
        for y in ys.clone() {
            for x in xs.clone() {
                for axis in 0..3 {
                    if let Some(s) = segment(planet, [x, y, z], axis)
                        && meets(&s, lo, hi)
                    {
                        out.push(s);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;
    use crate::terrain::TILE;

    /// The test map: 64 × 32 tiles, 65,536 × 32,768 blocks, so 512 cells wrap in x.
    const SIZE: [i32; 2] = [64, 32];

    /// The cave switch the planet uses from pgn.24 on.
    const PERMILLE: u16 = 300;

    fn planet() -> Planet {
        Planet::new(
            7,
            SIZE,
            Params {
                cave_permille: PERMILLE,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// Cells `-12..12` by `0..4` by `-12..12`: a sample across the origin, the top of the world's
    /// caves and the zero of the wrap.
    fn sample() -> Vec<[i64; 3]> {
        let mut out = Vec::new();
        for y in 0..4 {
            for z in -12..12 {
                for x in -12..12 {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    /// The segments in a stable order, for comparing two searches.
    fn sorted(mut v: Vec<Segment>) -> Vec<Segment> {
        v.sort_by_key(|s| (s.a, s.b));
        v
    }

    /// Every segment that could reach `lo..=hi`, found by walking a box of cells far wider than
    /// any reach, so it shares none of `segments_near`'s range arithmetic.
    fn brute(p: &Planet, lo: [i32; 3], hi: [i32; 3]) -> Vec<Segment> {
        let margin = 400;
        let cells = |axis: usize| {
            let s = CELL[axis];
            let a = (i64::from(lo[axis]) - margin).div_euclid(s);
            let b = (i64::from(hi[axis]) + margin).div_euclid(s);
            a..=b
        };
        let mut out = Vec::new();
        for z in cells(2) {
            for y in cells(1) {
                for x in cells(0) {
                    for axis in 0..3 {
                        if let Some(s) = segment(p, [x, y, z], axis)
                            && meets(&s, lo, hi)
                        {
                            out.push(s);
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn graph_is_deterministic() {
        let (a, b) = (planet(), planet());
        for c in sample() {
            assert_eq!(node(&a, c), node(&b, c), "cell {c:?}");
        }
        let (lo, hi) = ([-300, -40, -200], [260, 90, 180]);
        assert_eq!(
            sorted(segments_near(&a, lo, hi)),
            sorted(segments_near(&b, lo, hi))
        );
        // another seed makes another graph
        let other = Planet::new(
            8,
            SIZE,
            Params {
                cave_permille: PERMILLE,
                ..Params::default()
            },
        )
        .unwrap();
        assert_ne!(
            sorted(segments_near(&a, lo, hi)),
            sorted(segments_near(&other, lo, hi))
        );
    }

    #[test]
    fn links_are_symmetric() {
        let p = planet();
        let mut links = 0usize;
        let mut pairs = 0usize;
        for c in sample() {
            for axis in 0..3 {
                let mut up = c;
                up[axis] += 1;
                let ab = joined(&p, c, up);
                assert_eq!(ab, joined(&p, up, c), "pair {c:?} {up:?}");
                pairs += 1;
                links += usize::from(ab);
            }
        }
        // the threshold: 40 % by default, with room for the sample's noise
        assert!(
            links * 100 >= pairs * 35 && links * 100 < pairs * 45,
            "links {links} of {pairs}"
        );
    }

    #[test]
    fn graph_wraps_east_to_west() {
        let p = planet();
        let w = p.width();
        let nx = w / CELL[0];
        for c in sample() {
            let far = [c[0] + nx, c[1], c[2]];
            let (n, m) = (node(&p, c), node(&p, far));
            assert_eq!(m.at, [n.at[0] + w as i32, n.at[1], n.at[2]], "cell {c:?}");
            assert_eq!((m.radius, m.cavern), (n.radius, n.cavern), "cell {c:?}");
            for axis in 0..3 {
                assert_eq!(linked(&p, c, axis), linked(&p, far, axis), "cell {c:?}");
            }
        }
        // the caves near a box are the caves near its copy one width on
        let (lo, hi) = ([-200, -40, -150], [100, 60, 90]);
        let shift = |s: &Segment| Segment {
            a: [s.a[0] + w as i32, s.a[1], s.a[2]],
            b: [s.b[0] + w as i32, s.b[1], s.b[2]],
            ..*s
        };
        let copy: Vec<Segment> = segments_near(&p, lo, hi).iter().map(shift).collect();
        let moved = segments_near(
            &p,
            [lo[0] + w as i32, lo[1], lo[2]],
            [hi[0] + w as i32, hi[1], hi[2]],
        );
        assert_eq!(sorted(copy), sorted(moved));
    }

    #[test]
    fn most_nodes_join_one_network() {
        // Bond percolation on the cells of a 48³ box, links inside the box only; the sample is its
        // middle 24³. The largest component among the box's cells must hold at least 80 % of the
        // sample. Links out of the box can only join more, so this is a lower bound.
        const N: i64 = 48;
        const LO: i64 = 12;
        const HI: i64 = 36;
        let p = planet();
        let idx = |c: [i64; 3]| ((c[2] * N + c[1]) * N + c[0]) as usize;
        let mut label = vec![u32::MAX; (N * N * N) as usize];
        let mut best = Vec::new();
        let mut comp = 0u32;
        for z in 0..N {
            for y in 0..N {
                for x in 0..N {
                    if label[idx([x, y, z])] != u32::MAX {
                        continue;
                    }
                    let mut members = Vec::new();
                    let mut stack = vec![[x, y, z]];
                    label[idx([x, y, z])] = comp;
                    while let Some(c) = stack.pop() {
                        members.push(c);
                        for axis in 0..3 {
                            for step in [-1i64, 1] {
                                let mut d = c;
                                d[axis] += step;
                                if d.iter().any(|&v| !(0..N).contains(&v)) {
                                    continue;
                                }
                                if label[idx(d)] == u32::MAX && joined(&p, c, d) {
                                    label[idx(d)] = comp;
                                    stack.push(d);
                                }
                            }
                        }
                    }
                    let inside = members
                        .iter()
                        .filter(|c| c.iter().all(|&v| (LO..HI).contains(&v)))
                        .count();
                    best.push(inside);
                    comp += 1;
                }
            }
        }
        let largest = best.iter().copied().max().unwrap_or(0);
        let sample_cells = ((HI - LO) * (HI - LO) * (HI - LO)) as usize;
        assert!(
            largest * 5 >= sample_cells * 4,
            "largest {largest} of {sample_cells}"
        );
    }

    #[test]
    fn node_radii_are_in_range() {
        let p = planet();
        let mut caverns = 0usize;
        let cells = sample();
        for &c in &cells {
            let n = node(&p, c);
            if n.cavern {
                caverns += 1;
                assert!((10..=18).contains(&n.radius), "cavern {n:?}");
            } else {
                assert!((3..=7).contains(&n.radius), "junction {n:?}");
            }
        }
        // one in twelve, with room for the sample
        assert!(
            caverns * 100 >= cells.len() * 6 && caverns * 100 < cells.len() * 11,
            "caverns {caverns}"
        );
    }

    #[test]
    fn segments_near_matches_a_brute_force_search() {
        let p = planet();
        let w = p.width() as i32;
        let boxes = [
            ([-200, -40, -150], [100, 60, 90]),
            ([-5, -5, -5], [5, 5, 5]),
            ([300, 100, 700], [340, 140, 760]),
            // across the east-west wrap: the box's corner is one width from the origin
            ([w - 60, -30, -100], [w + 60, 30, 100]),
            // deep under the surface and the far edge of a cell
            ([-1000, -300, 2000], [-900, -250, 2100]),
        ];
        let mut total = 0usize;
        for (lo, hi) in boxes {
            let fast = sorted(segments_near(&p, lo, hi));
            assert_eq!(fast, sorted(brute(&p, lo, hi)), "box {lo:?} {hi:?}");
            total += fast.len();
        }
        assert!(total > 0, "no segments in any sample box");
    }

    #[test]
    fn no_caves_with_the_switch_at_0() {
        let p = Planet::new(
            7,
            SIZE,
            Params {
                cave_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        assert!(segments_near(&p, [-3000, -300, -3000], [3000, 300, 3000]).is_empty());
        assert!(!joined(&p, [0, 0, 0], [1, 0, 0]));
    }

    #[test]
    fn segments_keep_to_full_strength() {
        // a legacy tile: its inside has no nodes at strength, so no segment ends there, and every
        // segment near it keeps to full strength at both ends
        let legacy = [2i32, 3];
        let p = Planet::new(
            7,
            SIZE,
            Params {
                cave_permille: PERMILLE,
                legacy: vec![legacy],
                ..Params::default()
            },
        )
        .unwrap();
        let t = i64::from(TILE);
        let (ti, tj) = (i64::from(legacy[0]), i64::from(legacy[1]));
        // the tile's own columns run from `i * TILE - 512` (as `Planet::u_of` maps them). The
        // ground eases back over 512 blocks (`legacy_blend`), so the box runs 1,200 blocks past
        // each side to reach columns at full strength
        let lo = [
            (ti * t - 512 - 1200) as i32,
            -200,
            (tj * t - 512 - 1200) as i32,
        ];
        let hi = [
            (ti * t + 511 + 1200) as i32,
            200,
            (tj * t + 511 + 1200) as i32,
        ];
        let found = segments_near(&p, lo, hi);
        assert!(!found.is_empty(), "no caves near the legacy tile to test");
        for s in &found {
            for at in [s.a, s.b] {
                assert_eq!(strength_at(&p, at), FULL, "segment {s:?}");
            }
        }
    }
}
