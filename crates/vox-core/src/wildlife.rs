//! Wildlife: the ambient animals a client draws, where they are and how they move
//! (`docs/design/procgen.md`, section 5).
//!
//! An animal is a function of the planet seed, its 64 m territory cell, its index in the cell and
//! the planet time. Every client computes the same place for the same moment, so players see the
//! same animals with no server entity and no message. Nothing here is stored, hit or tamed.
//!
//! Placement and the legs are integer arithmetic over map coordinates, except the species' weights
//! (`f32` from the biome table, summed and compared in a fixed order: IEEE arithmetic with no fused
//! operations, so every target gets the same counts). The last step from one waypoint to the next
//! is `f32`, which is cosmetic: no two players need agree on it.
//!
//! The ground comes from the caller as a function of the column, [`Spot`]. The client reads its
//! loaded blocks; a test reads a made-up map. `None` means the column is not loaded, and the
//! animal is not drawn there. Looks are in `vox_art::creature`; the client draws them.

use vox_art::creature::Species;

use crate::biome::{BiomeId, table};
use crate::planet::wave;
use crate::terrain::mix;

/// A territory cell's side, blocks (64 m).
pub const CELL: i32 = 256;
/// How far an animal wanders from its home, blocks (12 m).
pub const LEASH: i32 = 48;
/// Most animals in one territory cell, whatever its biome lists.
pub const MAX_PER_CELL: usize = 3;
/// Most animals drawn at once. The client keeps the nearest cells' animals up to this.
pub const MAX_LIVE: usize = 48;

/// Each animal's legs last 20 to 40 s, by its hash. The same length every leg, so a leg is a
/// function of the time alone.
const LEG_MIN_MS: i64 = 20_000;
const LEG_SPAN_MS: u64 = 20_001;
/// A waypoint is at most this far from home on each axis: a square of half-side 33 blocks
/// lies inside the leash circle (33 × √2 < 48), so no waypoint is refused for its distance.
const WANDER: i32 = 33;
/// A step for the steepness test (1 m), and the rise over one step that counts as steep.
const STEP: i32 = 4;
const TOO_STEEP: i32 = 2;
/// How deep a fish swims, blocks under the surface (1 to 4 blocks, by hash).
const DEPTH_MAX: i32 = 4;
/// A crab keeps within this of water, blocks (6 m); the probe looks every `SHORE_STEP`.
const SHORE: i32 = 24;
const SHORE_STEP: usize = 8;
/// A bird circles its home at 16 to 40 blocks (4 to 10 m) and flies 48 to 96 blocks (12 to 24 m)
/// above the ground.
const CIRCLE_MIN: i64 = 16;
const CIRCLE_SPAN: u64 = 25;
const FLY_MIN: u64 = 48;
const FLY_SPAN: u64 = 48;
/// A bird flies in a flock of 3 to [`FLOCK_MAX`], the leader and the rest trailing it round the
/// same circle in a V: each follower [`LAG_MS`] more behind than the one before on its side, 3
/// blocks (0.75 m) wider and, on the second side's birds, 3 blocks higher.
pub const FLOCK_MAX: usize = 5;
const FLOCK_MIN: usize = 3;
const LAG_MS: i64 = 900;
const WING_GAP: f32 = 3.0;
const WING_RISE: i32 = 3;

const SALT: u64 = 0x5EED_1DE0_F0A4_C3B7;

/// What the caller knows of a column: the height of its ground (the top face of its top solid
/// block, blocks) and the surface of the water above it, if there is water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub top: i32,
    pub water: Option<i32>,
}

/// One animal of a territory cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animal {
    pub kind: Species,
    /// its index in the cell, 0 to [`MAX_PER_CELL`] - 1
    pub index: u8,
    /// its territory cell: map position divided by [`CELL`], rounding down
    pub cell: [i32; 2],
    /// the planet seed
    pub seed: u64,
}

/// The species a biome's `fauna` names (`"deer"`), if it is one.
pub fn species(name: &str) -> Option<Species> {
    Species::ALL.into_iter().find(|s| s.name() == name)
}

/// The territory cell holding map column `(x, z)`.
pub fn cell_of(x: i32, z: i32) -> [i32; 2] {
    [x.div_euclid(CELL), z.div_euclid(CELL)]
}

/// A hash of the seed, the cell and some numbers (the animal's index, a salt, a leg).
fn roll(seed: u64, cell: [i32; 2], parts: &[i64]) -> u64 {
    let mut h = mix(seed ^ SALT ^ (cell[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cell[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    for &p in parts {
        h = mix(h ^ p as u64);
    }
    h
}

/// A hash as a number in 0..1.
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The animals of territory cell `cell` in a biome with `fauna`, given the biome at the cell's
/// middle. Each biome's `fauna` says how many of each species a cell has at full
/// `wildlife_permille` (1000); `permille` scales the count, and 0 gives none. The count is
/// `floor(expected + u)` for one hash `u` in 0..1, so the mean is the expected count, and at
/// most [`MAX_PER_CELL`].
pub fn animals_in_cell(seed: u64, cell: [i32; 2], biome: BiomeId, permille: u32) -> Vec<Animal> {
    let fauna: Vec<(Species, f32)> = table()
        .get(biome)
        .fauna
        .iter()
        .filter_map(|(name, w)| Some((species(name)?, w.max(0.0))))
        .collect();
    let total: f32 = fauna.iter().map(|(_, w)| w).sum();
    let expected = total * permille.min(1000) as f32 / 1000.0;
    let count = ((expected + unit(roll(seed, cell, &[-1]))) as usize).min(MAX_PER_CELL);
    (0..count)
        .filter_map(|i| {
            let pick = unit(roll(seed, cell, &[i as i64, 0])) * total;
            let mut acc = 0.0;
            let kind = fauna.iter().find_map(|(s, w)| {
                acc += w;
                (pick < acc).then_some(*s)
            })?;
            Some(Animal { kind, index: i as u8, cell, seed })
        })
        .collect()
}

/// The animal's home: a point in its cell, map blocks.
pub fn home(a: &Animal) -> [i32; 2] {
    let h = roll(a.seed, a.cell, &[i64::from(a.index), 1]);
    [
        a.cell[0].saturating_mul(CELL).saturating_add((h & 0xFF) as i32),
        a.cell[1].saturating_mul(CELL).saturating_add(((h >> 8) & 0xFF) as i32),
    ]
}

/// How fast a species walks, blocks a second (a block is 0.25 m): a rabbit 2 m/s, a deer or a
/// goat 1.5 m/s, a fish 1 m/s, a crab 0.5 m/s. A bird does not walk (see [`bird`]). A walk is
/// cut short at the end of its leg, so a long walk by a slow species (a crab's can be 132 blocks
/// in a 20 to 40 s leg) is faster than this figure.
fn walk_bps(kind: Species) -> i64 {
    match kind {
        Species::Rabbit => 8,
        Species::Deer | Species::Goat => 6,
        Species::Fish => 4,
        Species::Crab | Species::Bird => 2,
    }
}

/// The length of the animal's legs, ms: 20 to 40 s, by its hash.
fn leg_ms(a: &Animal) -> i64 {
    LEG_MIN_MS + (roll(a.seed, a.cell, &[i64::from(a.index), 2]) % LEG_SPAN_MS) as i64
}

/// How far into its leg the animal starts at planet time 0, ms, so animals are not in step.
fn phase_ms(a: &Animal, leg: i64) -> i64 {
    (roll(a.seed, a.cell, &[i64::from(a.index), 3]) % leg as u64) as i64
}

/// How deep a fish swims, blocks under the surface.
fn depth(a: &Animal) -> i32 {
    1 + (roll(a.seed, a.cell, &[i64::from(a.index), 6]) % DEPTH_MAX as u64) as i32
}

/// Whether `p` suits a kind of animal as a waypoint. Ground it cannot see (unloaded) never
/// qualifies. A waypoint that does not suit is replaced by home.
fn suits<G: Fn(i32, i32) -> Option<Spot>>(kind: Species, p: [i32; 2], ground: &G) -> bool {
    let Some(s) = ground(p[0], p[1]) else {
        return false;
    };
    match kind {
        // a fish needs room for its depth under the surface
        Species::Fish => s.water.is_some_and(|w| w > s.top + DEPTH_MAX),
        Species::Crab => s.water.is_none() && !steep(p, s.top, ground) && near_water(p, ground),
        Species::Bird => true,
        Species::Rabbit | Species::Deer | Species::Goat => s.water.is_none() && !steep(p, s.top, ground),
    }
}

/// Whether the ground rises or falls more than [`TOO_STEEP`] over one [`STEP`] in x or z. An
/// unloaded neighbour counts as steep.
fn steep<G: Fn(i32, i32) -> Option<Spot>>(p: [i32; 2], top: i32, ground: &G) -> bool {
    [(STEP, 0), (-STEP, 0), (0, STEP), (0, -STEP)].into_iter().any(|(dx, dz)| {
        match ground(p[0].saturating_add(dx), p[1].saturating_add(dz)) {
            Some(n) => (n.top - top).abs() > TOO_STEEP,
            None => true,
        }
    })
}

/// Whether there is water within [`SHORE`] of `p`, probed every [`SHORE_STEP`] blocks.
fn near_water<G: Fn(i32, i32) -> Option<Spot>>(p: [i32; 2], ground: &G) -> bool {
    let r = SHORE;
    (-r..=r).step_by(SHORE_STEP).any(|dz| {
        (-r..=r).step_by(SHORE_STEP).any(|dx| {
            dx * dx + dz * dz <= r * r
                && ground(p[0].saturating_add(dx), p[1].saturating_add(dz)).is_some_and(|s| s.water.is_some())
        })
    })
}

/// The waypoint of leg `n`: a point in the leash by the animal's hash, or home where that point
/// does not suit the animal (it rests at home for the leg).
fn waypoint<G: Fn(i32, i32) -> Option<Spot>>(a: &Animal, n: i64, ground: &G) -> [i32; 2] {
    let home = home(a);
    let h = roll(a.seed, a.cell, &[i64::from(a.index), 4, n]);
    let w = WANDER as u64 * 2 + 1;
    let p = [
        home[0].saturating_add((h % w) as i32 - WANDER),
        home[1].saturating_add(((h >> 16) % w) as i32 - WANDER),
    ];
    if suits(a.kind, p, ground) { p } else { home }
}

/// Where an animal is at planet time `t_ms` (whole milliseconds, cut once from
/// `planet::planet_time`), as `[x, y, z]` in map blocks: `x` and `z` on the ground and `y` the
/// height of its feet (a fish's, under the surface; a bird's, in the air). `None` where it is not
/// drawn: its column is not loaded, or a fish is not in the water, or a land animal or a crab is
/// in water.
///
/// A walker's legs go from waypoint to waypoint; it walks the straight line at its speed, then
/// rests at the waypoint until the leg ends. Every point it walks through is inside the leash
/// (a convex disk round home), so it never leaves it. A walker whose home does not suit it (a
/// crab far from water, a deer on a steep slope) is not drawn at all: home is where it rests.
pub fn position<G: Fn(i32, i32) -> Option<Spot>>(a: &Animal, t_ms: i64, ground: G) -> Option<[f32; 3]> {
    position_member(a, 0, t_ms, ground)
}

/// How many animals of `a`'s kind go about together: a bird's flock (3 to [`FLOCK_MAX`], by its
/// hash), and 1 for every other species. Member 0 is the animal [`position`] places.
pub fn flock_size(a: &Animal) -> usize {
    if a.kind != Species::Bird {
        return 1;
    }
    FLOCK_MIN + (roll(a.seed, a.cell, &[i64::from(a.index), 9]) % (FLOCK_MAX - FLOCK_MIN + 1) as u64) as usize
}

/// Where member `member` of the animal's flock is at `t_ms` (see [`flock_size`]): the animal
/// itself for member 0, and for a bird's followers a place in the V behind its leader. A member
/// at or past the flock's size, and a walker's or swimmer's member other than 0, is `None`.
pub fn position_member<G: Fn(i32, i32) -> Option<Spot>>(a: &Animal, member: usize, t_ms: i64, ground: G) -> Option<[f32; 3]> {
    if member >= flock_size(a) {
        return None;
    }
    if a.kind == Species::Bird {
        return bird(a, member, t_ms, &ground);
    }
    if !suits(a.kind, home(a), &ground) {
        return None;
    }
    let leg = leg_ms(a);
    let t = t_ms.saturating_add(phase_ms(a, leg));
    let n = t.div_euclid(leg);
    let local = t.rem_euclid(leg);
    let from = waypoint(a, n - 1, &ground);
    let to = waypoint(a, n, &ground);
    let steps = i64::from(from[0].abs_diff(to[0])) + i64::from(from[1].abs_diff(to[1]));
    let walk = (steps * 1000 / walk_bps(a.kind)).min(leg);
    let (x, z) = if walk == 0 {
        (to[0] as f32, to[1] as f32)
    } else {
        let k = local.min(walk) as f32 / walk as f32;
        (
            from[0] as f32 + (to[0] as f32 - from[0] as f32) * k,
            from[1] as f32 + (to[1] as f32 - from[1] as f32) * k,
        )
    };
    let s = ground(x.floor() as i32, z.floor() as i32)?;
    match a.kind {
        Species::Fish => {
            let w = s.water?;
            let y = w - depth(a);
            (y > s.top).then_some([x, y as f32, z])
        }
        _ => s.water.is_none().then_some([x, s.top as f32, z]),
    }
}

/// A bird's place: a circle round home, at a height above the ground under it. It does not walk.
/// A flock's follower `member` (1 or more) is on the same circle a while behind the leader, on
/// alternate sides of it, so the flock flies as a V.
fn bird<G: Fn(i32, i32) -> Option<Spot>>(a: &Animal, member: usize, t_ms: i64, ground: &G) -> Option<[f32; 3]> {
    let home = home(a);
    let period = leg_ms(a);
    let rank = member.div_ceil(2) as i64;
    let side = if member % 2 == 1 { 1.0 } else { -1.0 };
    let t = t_ms.saturating_add(phase_ms(a, period)).saturating_sub(rank * LAG_MS);
    let turn = t.rem_euclid(period) as f32 / period as f32;
    let r = (CIRCLE_MIN + (roll(a.seed, a.cell, &[i64::from(a.index), 5]) % CIRCLE_SPAN) as i64) as f32;
    let r = if member == 0 { r } else { r + side * rank as f32 * WING_GAP };
    // a quarter turn apart: the cosine and the sine
    let x = home[0] as f32 + r * wave(turn + 0.25);
    let z = home[1] as f32 + r * wave(turn);
    let s = ground(x.floor() as i32, z.floor() as i32)?;
    let fly = FLY_MIN + roll(a.seed, a.cell, &[i64::from(a.index), 7]) % FLY_SPAN;
    let rise = if member > 0 && side < 0.0 { WING_RISE } else { 0 };
    Some([x, (s.top + fly as i32 + rise) as f32, z])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up map: a lake (water at 44 over a basin at 24) of radius 200 blocks round the
    /// origin, rough dry ground round it, and nothing loaded beyond 2000 blocks.
    fn map(x: i32, z: i32) -> Option<Spot> {
        if x.abs() > 2000 || z.abs() > 2000 {
            return None;
        }
        if x * x + z * z < 200 * 200 {
            return Some(Spot { top: 24, water: Some(44) });
        }
        let rough = 40 + 6 * ((x.div_euclid(8) * 7 + z.div_euclid(8) * 13).rem_euclid(3));
        Some(Spot { top: rough, water: None })
    }

    /// The same lake on flat dry ground. `map`'s rough ground is steep almost everywhere, so no
    /// crab has a dry, unsteep home by the water there; this one has a shore a crab can keep to.
    fn flat_shore(x: i32, z: i32) -> Option<Spot> {
        if x.abs() > 2000 || z.abs() > 2000 {
            return None;
        }
        if x * x + z * z < 200 * 200 {
            return Some(Spot { top: 24, water: Some(44) });
        }
        Some(Spot { top: 40, water: None })
    }

    fn cells() -> impl Iterator<Item = [i32; 2]> {
        (-8..8).flat_map(|cx| (-8..8).map(move |cz| [cx, cz]))
    }

    fn all_biomes() -> Vec<BiomeId> {
        (0..table().biomes.len() as BiomeId).collect()
    }

    #[test]
    fn same_seed_same_animals() {
        let meadow = table().id("meadow").unwrap();
        let mut any = false;
        for c in cells() {
            let a = animals_in_cell(7, c, meadow, 1000);
            assert_eq!(a, animals_in_cell(7, c, meadow, 1000));
            for an in &a {
                assert_eq!(position(an, 12_345, map), position(an, 12_345, map));
            }
            any |= !a.is_empty();
        }
        assert!(any, "the meadow has animals somewhere");
        // another seed gives other animals in some cell
        assert!(cells().any(|c| animals_in_cell(7, c, meadow, 1000) != animals_in_cell(8, c, meadow, 1000)));
    }

    #[test]
    fn an_animal_never_leaves_its_leash() {
        let mut drawn = 0;
        for biome in all_biomes() {
            for c in cells() {
                for a in animals_in_cell(7, c, biome, 1000) {
                    let h = home(&a);
                    for k in -40..40 {
                        // steps of 7.3 s over several legs, before and after planet time 0
                        let t = k * 7_300 + 3;
                        if let Some([x, _, z]) = position(&a, t, map) {
                            drawn += 1;
                            let (dx, dz) = (x - h[0] as f32, z - h[1] as f32);
                            let limit = LEASH as f32 + 0.5;
                            assert!(dx * dx + dz * dz <= limit * limit, "{:?} at {x},{z} from home {h:?}", a.kind);
                        }
                    }
                }
            }
        }
        assert!(drawn > 0);
    }

    #[test]
    fn a_fish_stays_in_water() {
        let sea = table().id("sea").unwrap();
        let mut drawn = 0;
        for c in cells() {
            for a in animals_in_cell(7, c, sea, 1000).into_iter().filter(|a| a.kind == Species::Fish) {
                for k in -40..40 {
                    let t = k * 7_300 + 3;
                    if let Some([x, y, z]) = position(&a, t, map) {
                        drawn += 1;
                        let s = map(x.floor() as i32, z.floor() as i32).expect("loaded");
                        let w = s.water.expect("a fish is over water");
                        assert!(y < w as f32 && y > s.top as f32, "fish at {y}, surface {w}, ground {}", s.top);
                    }
                }
            }
        }
        assert!(drawn > 0, "some fish are in the lake");
    }

    #[test]
    fn at_most_three_animals_a_cell() {
        for biome in all_biomes() {
            for c in cells() {
                assert!(animals_in_cell(7, c, biome, 1000).len() <= MAX_PER_CELL);
                assert!(animals_in_cell(7, c, biome, 5000).len() <= MAX_PER_CELL);
                assert!(animals_in_cell(7, c, biome, 0).is_empty());
            }
        }
    }

    #[test]
    fn a_crab_stays_dry_and_by_the_shore() {
        // several seeds, so some crab has a home by the lake; the test then checks every drawn spot
        let beach = table().id("beach").unwrap();
        let mut drawn = 0;
        for seed in 1..=16 {
            for c in cells() {
                for a in animals_in_cell(seed, c, beach, 1000).into_iter().filter(|a| a.kind == Species::Crab) {
                    let h = home(&a);
                    for k in -40..40 {
                        if let Some([x, _, z]) = position(&a, k * 7_300 + 3, flat_shore) {
                            drawn += 1;
                            assert!(flat_shore(x.floor() as i32, z.floor() as i32).is_some_and(|s| s.water.is_none()));
                            assert!(near_water(h, &flat_shore), "a crab at home {h:?} is not within {SHORE} of water");
                        }
                    }
                }
            }
        }
        assert!(drawn > 0, "some crab has a home by the lake");
    }

    #[test]
    fn every_fauna_name_is_a_species() {
        for b in &table().biomes {
            for (name, _) in &b.fauna {
                assert!(species(name).is_some(), "{}: no species {name}", b.id);
            }
        }
    }

    #[test]
    fn nothing_is_drawn_without_a_loaded_column() {
        let a = Animal { kind: Species::Deer, index: 0, cell: [40, 40], seed: 7 };
        assert_eq!(position(&a, 0, |_, _| None), None);
    }
    #[test]
    fn a_bird_flies_with_a_flock_that_trails_it_and_nothing_else_does() {
        let flat = |_x: i32, _z: i32| Some(Spot { top: 40, water: None });
        let mut flocks = 0;
        for index in 0..3u8 {
            for seed in 0..40u64 {
                let a = Animal { kind: Species::Bird, index, cell: [seed as i32 % 5, 2], seed };
                let n = flock_size(&a);
                assert!((FLOCK_MIN..=FLOCK_MAX).contains(&n), "a flock of {n}");
                assert_eq!(position_member(&a, n, 12_345, flat), None, "past the flock");
                let leader = position(&a, 12_345, flat).unwrap();
                assert_eq!(position_member(&a, 0, 12_345, flat), Some(leader));
                for m in 1..n {
                    let p = position_member(&a, m, 12_345, flat).unwrap();
                    let d = ((p[0] - leader[0]).powi(2) + (p[2] - leader[2]).powi(2)).sqrt();
                    assert!(d > 1.0 && d < 40.0, "member {m} is {d} blocks from its leader");
                    assert!((p[1] - leader[1]).abs() <= WING_RISE as f32, "a flock stays near one height");
                    assert_eq!(position_member(&a, m, 12_345, flat), Some(p), "the same moment, the same place");
                }
                flocks += 1;
            }
        }
        assert_eq!(flocks, 120);
        for kind in [Species::Rabbit, Species::Deer, Species::Goat, Species::Fish, Species::Crab] {
            let a = Animal { kind, index: 0, cell: [0, 0], seed: 1 };
            assert_eq!(flock_size(&a), 1);
            assert_eq!(position_member(&a, 1, 0, flat), None);
        }
    }

}
