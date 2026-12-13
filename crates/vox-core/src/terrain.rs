//! Generated ground for an atlas: a big map made of tiles, each an ordinary world
//! (`docs/design/world-network.md`, *The atlas*).
//!
//! The ground's height at a column depends only on the atlas's seed and the column's place on
//! the whole map (atlas coordinates), never on which tile is asking, so two tiles agree exactly
//! along their shared edge. Within a tile, positions are the world's own blocks: tile `(i, j)`'s
//! block `(x, z)` is atlas block `(i * TILE + x, j * TILE + z)`.
//!
//! Integer hashing and plain arithmetic only, so the same seed gives the same ground on every
//! machine this runs on.

use std::sync::Arc;

use crate::planet::Planet;
use crate::{Bounds, World};

/// A tile is this many blocks across (256 m): a world's whole width (`Bounds::default`).
pub const TILE: i32 = 1024;
/// Water fills up to this height (blocks: 2 m).
pub const SEA: i32 = 8;

/// Which tile of which atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    /// the atlas's name (`earth`): part of every tile's world id
    pub atlas: String,
    pub seed: u64,
    /// the atlas is `size[0]` tiles east to west and `size[1]` north to south
    pub size: [i32; 2],
    /// this tile, 0-based: `[0, 0]` is the north-west corner
    pub at: [i32; 2],
    /// the planet whose tile this is: its ground, its east-west wrap and its settings come from
    /// the planet (ADR 0008). None for a plain atlas, which is unchanged.
    pub planet: Option<Arc<Planet>>,
}

/// The four ways off a tile, and how far each goes (in tiles).
pub const EDGES: [(&str, [i32; 2]); 4] = [("east", [1, 0]), ("west", [-1, 0]), ("south", [0, 1]), ("north", [0, -1])];

impl Tile {
    /// A tile from its world id, `atlas-<name>-<i>-<j>`, if that's a tile of this atlas.
    pub fn from_id(id: &str, atlas: &str, seed: u64, size: [i32; 2]) -> Option<Tile> {
        let rest = id.strip_prefix("atlas-")?.strip_prefix(atlas)?.strip_prefix('-')?;
        let (i, j) = rest.split_once('-')?;
        // plain digits only, so each tile has exactly one id
        let num = |s: &str| (!s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))).then(|| s.parse::<i32>().ok()).flatten();
        let at = [num(i)?, num(j)?];
        (at[0] < size[0] && at[1] < size[1]).then(|| Tile { atlas: atlas.into(), seed, size, at, planet: None })
    }

    /// A tile of `planet`, from its world id (`atlas-<name>-<i>-<j>`), if that's one of its tiles.
    /// The seed and size are the planet's.
    pub fn of_planet(id: &str, name: &str, planet: Arc<Planet>) -> Option<Tile> {
        let t = Tile::from_id(id, name, planet.seed, planet.size)?;
        Some(Tile { planet: Some(planet), ..t })
    }

    /// Its world id.
    pub fn id(&self) -> String {
        tile_id(&self.atlas, self.at)
    }

    /// The tile `d` tiles away, if the atlas goes that far.
    pub fn next(&self, d: [i32; 2]) -> Option<Tile> {
        let z = self.at[1] + d[1];
        if self.planet.is_some() {
            // a planet wraps east to west; north and south don't wrap (the rows at each end are
            // ice caps, and the map stops there)
            let x = (self.at[0] + d[0]).rem_euclid(self.size[0]);
            // a planet one tile round has no east or west: going on would be coming back
            if d[0] != 0 && self.size[0] == 1 {
                return None;
            }
            return (z >= 0 && z < self.size[1]).then(|| Tile { at: [x, z], ..self.clone() });
        }
        let at = [self.at[0] + d[0], z];
        (at[0] >= 0 && at[1] >= 0 && at[0] < self.size[0] && at[1] < self.size[1]).then(|| Tile { at, ..self.clone() })
    }

    /// The ways off this tile that lead somewhere (not off the map).
    pub fn edges(&self) -> Vec<&'static str> {
        EDGES
            .iter()
            .filter(|(_, d)| {
                // a planet's east and west always lead on, unless it is one tile across
                if self.planet.is_some() && d[0] != 0 {
                    self.size[0] != 1
                } else {
                    self.next(*d).is_some()
                }
            })
            .map(|(n, _)| *n)
            .collect()
    }

    /// Ground height (blocks, the top solid block) at this tile's column `(x, z)`.
    pub fn height(&self, x: i32, z: i32) -> i32 {
        match &self.planet {
            // the planet's own column, which wraps east to west and so agrees across the edges
            Some(p) => p.column(self.at[0].saturating_mul(TILE).saturating_add(x), self.at[1].saturating_mul(TILE).saturating_add(z)).height,
            None => height(self.seed, self.at[0] * TILE + x, self.at[1] * TILE + z),
        }
    }

    /// The world's settings for this tile (sky, and which edges lead on). A planet's tile also
    /// gives the planet's seed, size and numbers, so the client works out the same ground and
    /// biomes from them; a plain atlas tile gives its biomes from its own seed.
    pub fn settings(&self) -> serde_json::Value {
        let origin = [self.at[0].saturating_mul(TILE), self.at[1].saturating_mul(TILE)];
        let mut s = serde_json::json!({
            "sky": "earth",
            "time": 12.0,
            "atlas": { "name": self.atlas, "tile": self.at, "size": self.size, "edges": self.edges() },
            // the atlas's seed and this tile's place on the map, so dips run on across edges
            "relief": { "seed": self.seed, "origin": origin, "version": crate::relief::VERSION },
            "hotbar": ["grass", "dirt", "stone", "planks", "log", "sand", "glass", "cobblestone", "bricks"],
        });
        match &self.planet {
            Some(p) => {
                s["atlas"]["wrap"] = serde_json::json!(true);
                // no biomes key: the client works them out from the planet
                s["planet"] = serde_json::json!({
                    "seed": p.seed,
                    "size": p.size,
                    "version": crate::planet::VERSION,
                    "params": serde_json::to_value(&p.params).unwrap_or(serde_json::Value::Null),
                    // the places shape the ground (flat yards, no trees in them): clients need them
                    // to agree with the server about biomes and plants
                    "places": serde_json::to_value(p.places()).unwrap_or(serde_json::Value::Null),
                });
                // the planet's own look (its sky, weather, hotbar...) over the defaults above;
                // `Planet::set_look` keeps out the keys this tile decides itself
                for (k, v) in p.look() {
                    s[k.as_str()] = v.clone();
                }
            }
            // and the biomes the same way: the client works out what's round it from these
            None => s["biomes"] = serde_json::json!({ "seed": self.seed, "origin": origin, "version": crate::biome::VERSION }),
        }
        s
    }
}

/// The world id of tile `at` of atlas `name`.
pub fn tile_id(name: &str, at: [i32; 2]) -> String {
    format!("atlas-{name}-{}-{}", at[0], at[1])
}

/// A 64-bit mix (splitmix64's finaliser).
pub(crate) fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// A value in 0..65536 for lattice point `(x, z)` of octave `o`.
fn lattice(seed: u64, o: u32, x: i64, z: i64) -> i64 {
    let h = mix(seed ^ mix((x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ u64::from(o) << 56));
    (h >> 48) as i64
}

/// Smooth value noise at `(x, z)` with lattice spacing `step` (a power of two), in 0..65536,
/// in whole numbers only.
pub(crate) fn noise(seed: u64, o: u32, x: i32, z: i32, step: i32) -> i64 {
    let (x, z, s) = (i64::from(x), i64::from(z), i64::from(step));
    let (x0, z0) = (x.div_euclid(s), z.div_euclid(s));
    let (fx, fz) = (x.rem_euclid(s) * 1024 / s, z.rem_euclid(s) * 1024 / s);
    // smoothstep in 0..1024
    let ease = |t: i64| t * t * (3 * 1024 - 2 * t) / (1024 * 1024);
    let (u, v) = (ease(fx), ease(fz));
    let a = lattice(seed, o, x0, z0);
    let b = lattice(seed, o, x0 + 1, z0);
    let c = lattice(seed, o, x0, z0 + 1);
    let d = lattice(seed, o, x0 + 1, z0 + 1);
    let top = a + (b - a) * u / 1024;
    let bottom = c + (d - c) * u / 1024;
    top + (bottom - top) * v / 1024
}

/// The shared height field at atlas column `(x, z)`, blocks, before the biomes shape it:
/// plains and hills, with lakes and seas below `SEA`, from about -28 to 124 (-7 m to 31 m).
pub fn base_height(seed: u64, x: i32, z: i32) -> i32 {
    // broad land and sea (256 m), then hills (64 m), then roughness (16 m)
    let n = noise(seed, 0, x, z, 1024) * 6 + noise(seed, 1, x, z, 256) * 3 + noise(seed, 2, x, z, 64);
    // 0..655360 → about -28..124
    (n * 152 / 655_360 - 28) as i32
}

/// Ground height at atlas column `(x, z)`, blocks: the shared field as the land biomes round
/// it shape it (flattened in the tundra, dunes in the desert, pulled to the water line in a
/// swamp), blended across their borders (`biome::weights`). Below the sea every biome leaves
/// the field as it is, so coasts and lakes stay where the field puts them.
pub fn height(seed: u64, x: i32, z: i32) -> i32 {
    let h = base_height(seed, x, z);
    if h < SEA {
        return h;
    }
    let w = crate::biome::weights(seed, x, z);
    let total: i64 = w.iter().map(|(_, k)| i64::from(*k)).sum::<i64>().max(1);
    let mixed: i64 = w.iter().map(|(b, k)| i64::from(crate::biome::shape(seed, *b, h, x, z)) * i64::from(*k)).sum();
    // a biome may lift land but never sinks it under the sea (that would move the coast)
    ((mixed + total / 2).div_euclid(total) as i32).max(SEA)
}

/// Fill `world` with tile `t`'s ground: each column's biome (`biome::at`) gives its top block,
/// what's under it and how deep, then stone; water fills up to `SEA`. Blocks are looked up by
/// name in `palette`; one that's missing is left out.
pub fn fill(world: &mut World, t: &Tile, palette: &[String]) {
    if let Some(planet) = &t.planet {
        planet.fill(world, t.at, palette);
        return;
    }
    // "" is a hole in a palette merged with content packs, never a block
    let id = |name: &str| (!name.is_empty()).then(|| palette.iter().position(|n| n == name)).flatten().map(|i| i as u16 + 1);
    let water = id("water");
    let table = crate::biome::table();
    // each biome's blocks, looked up once
    struct Blocks {
        tops: Vec<Option<u16>>,
        under: Option<u16>,
        depth: i32,
        deep: Option<u16>,
    }
    let blocks: Vec<Blocks> = table
        .biomes
        .iter()
        .map(|b| Blocks {
            tops: b.ground.top.iter().map(|n| id(n)).collect(),
            under: id(&b.ground.under),
            depth: crate::whole_blocks(b.ground.under_m),
            deep: id(&b.ground.deep),
        })
        .collect();
    let b: Bounds = world.bounds;
    for x in b.lo[0]..b.hi[0] {
        for z in b.lo[2]..b.hi[2] {
            let h = t.height(x, z).clamp(b.lo[1], b.hi[1] - 1);
            let (ax, az) = (t.at[0] * TILE + x, t.at[1] * TILE + z);
            let biome = crate::biome::at(t.seed, ax, az, h);
            let g = &blocks[usize::from(biome)];
            // a biome with several top blocks picks one per column, by a hash
            let top = g.tops[(mix(t.seed ^ (ax as u64) << 32 ^ az as u64) % g.tops.len().max(1) as u64) as usize];
            for y in b.lo[1]..=h {
                let block = if y == h {
                    top
                } else if y >= h - g.depth {
                    g.under
                } else {
                    g.deep
                };
                if let Some(block) = block {
                    world.set([x, y, z], block);
                }
            }
            if let Some(water) = water {
                for y in h + 1..=SEA.min(b.hi[1] - 1) {
                    world.set([x, y, z], water);
                }
            }
        }
    }
}

/// Most columns one regrow may cover (a painting of 16 × 16 cells, 64 m a side): a regrow is
/// one build, applied a batch a tick, and its undo is kept like a build's.
pub const MAX_REGROW_COLUMNS: usize = 65_536;

/// Why a painting's ground can't be regrown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegrowWhy {
    /// it covers more than [`MAX_REGROW_COLUMNS`]
    TooBig,
    /// the world's palette has none of the biome's top blocks
    NoBlocks,
}

/// Regrowing the ground under a painted biome (`docs/design/biomes.md`, *Regrow*): in each column
/// the painting covers, the top block, if it is natural ground (any biome's `ground.top` or
/// `ground.under`, by name in `palette`), becomes one of `biome`'s top blocks, picked per column
/// by the same hash [`fill`] uses (`seed`, and `offset` the tile's place on the map in blocks, so
/// an atlas tile regrows as it would have been generated). Anything else on top (water, a placed
/// block of another kind, nothing) leaves the column as it is: painting a forest over a road
/// doesn't dig the road up. Only the surface changes; what's under it stays. The changes come
/// back as (cell, new block), only where the block differs, for the server to apply as a build.
pub fn regrow(world: &World, paint: &crate::entity::BiomePaint, biome: crate::biome::BiomeId, palette: &[String], seed: u64, offset: [i32; 2]) -> Result<Vec<([i32; 3], u16)>, RegrowWhy> {
    let c = crate::biome::CELL;
    let columns = usize::from(paint.size[0]) * usize::from(paint.size[1]) * (c as usize) * (c as usize);
    if columns > MAX_REGROW_COLUMNS {
        return Err(RegrowWhy::TooBig);
    }
    let id = |name: &str| palette.iter().position(|n| n == name).map(|i| i as u16 + 1);
    let table = crate::biome::table();
    let tops: Vec<Option<u16>> = table.get(biome).ground.top.iter().map(|n| id(n)).collect();
    if tops.iter().all(Option::is_none) {
        return Err(RegrowWhy::NoBlocks);
    }
    let natural: Vec<u16> = table.biomes.iter().flat_map(|b| b.ground.top.iter().chain(std::iter::once(&b.ground.under))).filter_map(|n| id(n)).collect();
    let b = world.bounds;
    let (lo_x, lo_z) = (paint.at[0].saturating_mul(c), paint.at[1].saturating_mul(c));
    let (hi_x, hi_z) = (lo_x.saturating_add(i32::from(paint.size[0]) * c), lo_z.saturating_add(i32::from(paint.size[1]) * c));
    let mut out = Vec::new();
    for x in lo_x.max(b.lo[0])..hi_x.min(b.hi[0]) {
        for z in lo_z.max(b.lo[2])..hi_z.min(b.hi[2]) {
            let Some((y, old)) = top_block(world, x, z) else { continue };
            if !natural.contains(&old) {
                continue;
            }
            let (ax, az) = (offset[0].wrapping_add(x), offset[1].wrapping_add(z));
            let pick = (mix(seed ^ (ax as u64) << 32 ^ az as u64) % tops.len() as u64) as usize;
            // a top block the palette lacks falls back to one it has
            let Some(new) = tops[pick].or_else(|| tops.iter().flatten().next().copied()) else { continue };
            if new != old {
                out.push(([x, y, z], new));
            }
        }
    }
    Ok(out)
}

/// The highest block in column `(x, z)` and its height, skipping empty chunks.
fn top_block(world: &World, x: i32, z: i32) -> Option<(i32, u16)> {
    let b = world.bounds;
    let ch = crate::world::CHUNK;
    let mut y = b.hi[1] - 1;
    while y >= b.lo[1] {
        if world.chunk(crate::world::ChunkKey::of([x, y, z])).is_none_or(|k| k.is_empty()) {
            // down to the top of the chunk below
            y = y.div_euclid(ch) * ch - 1;
            continue;
        }
        let v = world.get([x, y, z]);
        if v != 0 {
            return Some((y, v));
        }
        y -= 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(at: [i32; 2]) -> Tile {
        Tile { atlas: "earth".into(), seed: 7, size: [4, 3], at, planet: None }
    }

    #[test]
    fn tiles_and_their_ids() {
        let t = Tile::from_id("atlas-earth-2-1", "earth", 7, [4, 3]).unwrap();
        assert_eq!(t.at, [2, 1]);
        assert_eq!(t.id(), "atlas-earth-2-1");
        for bad in ["atlas-earth-4-0", "atlas-earth-0-3", "atlas-earth--1-0", "atlas-earth-01-0", "atlas-mars-0-0", "atlas-earth-0", "atlas-earth-a-0", "void"] {
            assert!(Tile::from_id(bad, "earth", 7, [4, 3]).is_none(), "{bad}");
        }
        // the corner leads east and south only; the middle every way
        assert_eq!(tile([0, 0]).edges(), ["east", "south"]);
        assert_eq!(tile([1, 1]).edges().len(), 4);
        assert_eq!(tile([3, 2]).next([1, 0]), None);
        assert_eq!(tile([0, 0]).next([1, 0]).unwrap().at, [1, 0]);
    }

    #[test]
    fn ground_agrees_across_edges() {
        let (a, b) = (tile([0, 0]), tile([1, 0]));
        // tile 0's column x is tile 1's column x - TILE: the same place
        for z in [-256, -3, 0, 100, 255] {
            for x in [250, 255, 256, 300] {
                assert_eq!(a.height(x, z), b.height(x - TILE, z));
            }
        }
        // the same every time, different with another seed, and in range
        assert_eq!(height(7, 1000, -2000), height(7, 1000, -2000));
        let hs: Vec<i32> = (0..2000).map(|i| height(7, i * 37, i * 53)).collect();
        assert!(hs.iter().all(|h| (-32..=128).contains(h)), "{:?}", hs.iter().minmax());
        assert!(hs.iter().any(|&h| h < SEA) && hs.iter().any(|&h| h > SEA + 10), "some sea, some hills");
        assert!((0..200).any(|i| height(7, i * 41, 0) != height(8, i * 41, 0)));
        // neighbouring columns don't jump (walkable ground)
        for i in 0..500 {
            assert!((height(7, i, 77) - height(7, i + 1, 77)).abs() <= 3);
        }
    }

    #[test]
    fn planet_tiles_wrap_east_to_west() {
        use crate::planet::Params;
        let p = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        let of = |at: [i32; 2]| Tile::of_planet(&tile_id("earth", at), "earth", p.clone()).unwrap();
        assert_eq!(of([3, 1]).next([1, 0]).unwrap().at, [0, 1]);
        assert_eq!(of([0, 1]).next([-1, 0]).unwrap().at, [3, 1]);
        // north and south stop at the map's ends
        assert_eq!(of([3, 0]).next([0, -1]), None);
        assert_eq!(of([3, 2]).next([0, 1]), None);
        for at in [[0, 0], [3, 0], [1, 2], [3, 2]] {
            let e = of(at).edges();
            assert!(e.contains(&"east") && e.contains(&"west"), "{at:?}: {e:?}");
        }
        assert_eq!(of([0, 0]).edges(), ["east", "west", "south"]);
        assert!(Tile::of_planet("atlas-earth-4-0", "earth", p.clone()).is_none());
        // the ground across the east edge is the same ground: the planet's columns wrap
        assert_eq!(of([3, 1]).height(TILE + 5, 0), of([0, 1]).height(5, 0));
        let t = of([1, 2]);
        for (x, z) in [(-300, 5), (0, 0), (511, -512), (700, 900)] {
            assert_eq!(t.height(x, z), p.column(TILE + x, 2 * TILE + z).height, "{x},{z}");
        }
    }

    #[test]
    fn planet_settings_and_fill_come_from_the_planet() {
        use crate::planet::Params;
        let p = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        let t = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", p.clone()).unwrap();
        let s = t.settings();
        assert_eq!(s["planet"]["seed"], 7);
        assert_eq!(s["planet"]["size"], serde_json::json!([4, 3]));
        assert_eq!(s["planet"]["version"], crate::planet::VERSION);
        assert_eq!(s["planet"]["params"]["land_permille"], 350);
        assert_eq!(s["atlas"]["wrap"], true);
        assert!(s.get("biomes").is_none());
        // a plain atlas keeps its biomes and has no planet
        let plain = tile([1, 1]).settings();
        assert!(plain.get("biomes").is_some() && plain.get("planet").is_none() && plain["atlas"].get("wrap").is_none());

        let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water", "snow", "gravel", "ash", "basalt"].map(String::from).to_vec();
        let bounds = Bounds { lo: [-32, -64, -32], hi: [32, 128, 32] };
        let mut a = World::new(bounds, palette.len() as u16);
        fill(&mut a, &t, &palette);
        let mut b = World::new(bounds, palette.len() as u16);
        p.fill(&mut b, t.at, &palette);
        let mut filled = 0;
        for x in -32..32 {
            for y in -64..128 {
                for z in -32..32 {
                    assert_eq!(a.get([x, y, z]), b.get([x, y, z]), "{x},{y},{z}");
                    filled += usize::from(a.get([x, y, z]) != 0);
                }
            }
        }
        assert!(filled > 0);
    }

    trait MinMax {
        fn minmax(self) -> (i32, i32);
    }
    impl<'a, I: Iterator<Item = &'a i32>> MinMax for I {
        fn minmax(self) -> (i32, i32) {
            self.fold((i32::MAX, i32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)))
        }
    }

    #[test]
    fn filled_ground() {
        let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water", "snow", "gravel", "ash", "basalt"].map(String::from).to_vec();
        let mut w = World::new(Bounds { lo: [-8, -32, -8], hi: [8, 96, 8] }, palette.len() as u16);
        let t = tile([1, 1]);
        fill(&mut w, &t, &palette);
        for (x, z) in [(-8, -8), (0, 0), (7, 7)] {
            let h = t.height(x, z);
            // `ground` is where you'd stand: on the top block, or on the water if that counts
            let top = w.ground(x, z, 95).unwrap();
            assert!(top == h + 1 || (h < SEA && top == SEA + 1), "column {x},{z}: {top} for {h}");
        }
    }

    #[test]
    fn biomes_choose_the_ground() {
        // find a tundra column and a desert column on the map, and fill round each
        let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water", "snow", "gravel", "ash", "basalt"].map(String::from).to_vec();
        let t = crate::biome::table();
        for (want, block) in [("tundra", "snow"), ("desert", "sand")] {
            let id = t.id(want).unwrap();
            let (ax, az) = (0..400_000)
                .step_by(97)
                .map(|k| (k, k * 7 % 300_000))
                .find(|(x, z)| { let h = height(7, *x, *z); h > SEA + 8 && crate::biome::at(7, *x, *z, h) == id })
                .expect("the map has one");
            let tile = Tile { atlas: "earth".into(), seed: 7, size: [1000, 1000], at: [ax.div_euclid(TILE), az.div_euclid(TILE)], planet: None };
            let (x, z) = (ax.rem_euclid(TILE), az.rem_euclid(TILE));
            let mut w = World::new(Bounds { lo: [x - 1, -32, z - 1], hi: [x + 2, 128, z + 2] }, palette.len() as u16);
            fill(&mut w, &tile, &palette);
            let top = tile.height(x, z);
            let got = w.get([x, top, z]);
            assert_eq!(palette.get(usize::from(got).wrapping_sub(1)).map(String::as_str), Some(block), "{want} at {ax},{az}");
        }
    }

    #[test]
    fn regrow_rewrites_natural_ground_only() {
        use crate::entity::BiomePaint;
        let palette: Vec<String> = ["grass", "dirt", "stone", "water", "sand", "planks"].map(String::from).to_vec();
        let id = |n: &str| palette.iter().position(|p| p == n).unwrap() as u16 + 1;
        let bounds = Bounds { lo: [0, 0, 0], hi: [64, 64, 64] };
        let mut w = World::new(bounds, palette.len() as u16);
        for x in 0..32 {
            for z in 0..32 {
                w.set([x, 9, z], id("dirt"));
                w.set([x, 10, z], id("grass"));
            }
        }
        // a hand-built floor, a pond and a hole stay as they are
        w.set([1, 11, 1], id("planks"));
        w.set([2, 11, 2], id("water"));
        w.set([3, 10, 3], 0);
        w.set([3, 9, 3], 0);
        let desert = crate::biome::table().id("desert").unwrap();
        let p = BiomePaint { at: [0, 0], size: [1, 1], biome: "desert".into() };
        let got = regrow(&w, &p, desert, &palette, 0, [0, 0]).unwrap();
        // 16 × 16 columns, less the three left as they are
        assert_eq!(got.len(), 16 * 16 - 3);
        assert!(got.iter().all(|&(c, b)| c[1] == 10 && b == id("sand") && c[0] < 16 && c[2] < 16));
        for c in [[1, 10, 1], [2, 10, 2], [3, 10, 3]] {
            assert!(!got.iter().any(|&(at, _)| at == c), "{c:?}");
        }
        // regrowing what's already there changes nothing; a too-big painting is refused
        let meadow = crate::biome::table().id("meadow").unwrap();
        let p2 = BiomePaint { at: [0, 0], size: [1, 1], biome: "meadow".into() };
        assert!(regrow(&w, &p2, meadow, &palette, 0, [0, 0]).unwrap().is_empty());
        let big = BiomePaint { at: [0, 0], size: [17, 16], biome: "desert".into() };
        assert_eq!(regrow(&w, &big, desert, &palette, 0, [0, 0]), Err(RegrowWhy::TooBig));
        // a palette without any of the biome's tops can't regrow it
        let snow = crate::biome::table().id("tundra").unwrap();
        assert_eq!(regrow(&w, &p, snow, &palette, 0, [0, 0]), Err(RegrowWhy::NoBlocks));
    }
}
