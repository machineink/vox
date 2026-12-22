//! Which grown plant stands where, and the 0.25 m block cells it fills: the rules the server
//! (burning, and the walk it simulates: trunks, and the slow of crowns and cover) and the client
//! (drawing, walking) share.
//!
//! Placement is the client's rule moved here unchanged: the world's seed and the biome of the
//! 4 m cell (`biome::plant`), the root on the column's natural ground, and the sea's depth for
//! kelp and coral. The ground itself is the caller's (only the client has the blocks), passed
//! in as a closure, so everything else here is pure and both sides agree. A grown plant's
//! voxels are cut to block cells (`cells`): a cell is trunk when a quarter of its voxels are
//! wood, and trunk below head height is the only part you bump into.

use std::collections::BTreeMap;

use vox_art::grow::{Mat, Plant, Species};

use crate::world::Bounds;
use crate::{Cell, biome, terrain, whole_blocks};

/// Variants grown per species (every plant of a species looks like one of these).
pub const VARIANTS: u64 = 4;
/// Trunk cells this high (metres, from the root) and above are crown: you duck under them.
const HEAD_M: f32 = 2.2;
/// Ground cover (grass, kelp, coral) slows a walk to this share, and a crown to the next. Here,
/// not with the client's other walk numbers, because the server's walk reads them too.
pub const COVER_SLOW: f32 = 0.9;
pub const CROWN_SLOW: f32 = 0.6;

/// A species by its name in `data/biomes.json`.
pub fn species(name: &str) -> Option<Species> {
    Species::ALL.iter().copied().find(|s| s.name() == name)
}

/// A plant placed in one 4 m cell: where its root is, which species and variant, and its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// the 4 m cell (`biome::CELL` blocks) it roots in
    pub cell: [i32; 2],
    pub species: Species,
    /// the block the root stands on: `x` and `z` in the column, `y` the first free block above
    /// the ground
    pub root: [i32; 3],
    /// which of the species' [`VARIANTS`] it grows from
    pub variant: u64,
    /// quarter turns about +y, 0 to 3
    pub turn: u8,
}

/// The seed a world's plants are placed by: the map's seed when it has one, else the world's
/// name (hashed as the client always has), but only where something is painted (a hand-built
/// world gets no trees its owner didn't paint). `None` where no plants grow.
pub fn placement_seed(src: &biome::Lookup, world_name: &str) -> Option<u64> {
    match &src.source {
        Some(biome::Source::Map { seed, .. }) => Some(*seed),
        // a planet's tiles share its seed, so the same trees grow on every tile of it
        Some(biome::Source::Planet { planet, .. }) => Some(planet.seed),
        _ if !src.paint.is_empty() => Some(world_name.bytes().fold(0xC0FF_EE00u64, |h, b| h.rotate_left(5) ^ u64::from(b))),
        _ => None,
    }
}

/// What the plant in `cell` is, if any: its biome (the generated ground's at the cell's middle,
/// else the painting's), the tree or shrub that biome roots there, and where it stands.
///
/// `root(x, z, biome)` gives the block above the top solid, non-liquid block of column `(x, z)`,
/// if that block is natural ground for `biome` (the column's own biome, which is what the
/// client checks) and the column is known; `None` otherwise. Nothing is placed where the world
/// has no biome, no species of that name, or the sea is too shallow for the species.
pub fn place_cell(src: &biome::Lookup, seed: u64, cell: [i32; 2], root: &impl Fn(i32, i32, biome::BiomeId) -> Option<i32>) -> Option<Placed> {
    let generated = matches!(src.source, Some(biome::Source::Map { .. } | biome::Source::Planet { .. }));
    let [cx, cz] = cell;
    // checked: the cell comes from positions the network sent, so it can be anything
    let c = biome::CELL;
    let (bx, bz) = (cx.checked_mul(c)?, cz.checked_mul(c)?);
    let (mx, mz) = (bx.checked_add(c / 2)?, bz.checked_add(c / 2)?);
    let mid_h = src.height(mx, mz).unwrap_or(terrain::SEA + 40);
    let cell_biome = if generated { src.at(mx, mz, mid_h) } else { src.painted(mx, mz) }?;
    // the most a bank adds: if even that roots nothing, skip the column and water work below
    biome::plant_boosted(seed, cell_biome, cx, cz, biome::BANK_BOOST)?;
    if steep(src, mx, mz, mid_h) {
        return None;
    }
    let rooted = biome::plant_boosted(seed, cell_biome, cx, cz, biome::bank_boost(src, mx, mz))?;
    let sp = species(&rooted.species)?;
    let (x, z) = (bx.checked_add(rooted.at[0])?, bz.checked_add(rooted.at[1])?);
    // a planet's place is floored by hand (a yard): its biome's trees don't grow in it; nor in a
    // settlement's pad, which is levelled for its house (planet-settlements.md, section 4)
    if src.source.as_ref().is_some_and(|s| s.in_place(x, z) || s.in_settlement(x, z)) {
        return None;
    }
    // none in the water: the bank test looks at the middle column only, so the root is checked too
    if biome::in_fresh_water(src, x, z) {
        return None;
    }
    // the column's height only matters to a generated map (`Source::at` ignores it otherwise)
    let column = src.at(x, z, src.height(x, z).unwrap_or(terrain::SEA))?;
    let y = root(x, z, column)?;
    // sea plants need water over them: kelp stands up to 6 m tall, so it needs 5 m of sea;
    // coral and seagrass a metre
    let depth = (terrain::SEA + 1).saturating_sub(y);
    let need = match sp {
        Species::Kelp => whole_blocks(5.0),
        Species::Coral | Species::Seagrass => whole_blocks(1.0),
        _ => 0,
    };
    if need > 0 && depth < need {
        return None;
    }
    Some(Placed { cell, species: sp, root: [x, y, z], variant: rooted.seed % VARIANTS, turn: ((rooted.seed >> 20) % 4) as u8 })
}

/// A height step a plant's ground may have, blocks: a cell whose middle column and one 4 blocks
/// away (north, south, east or west) differ by more than this grows nothing, so trees stay off
/// cliffs.
const SLOPE_BLOCKS: i32 = 6;

/// Whether the ground around column `(mx, mz)` is too steep for a plant (see [`SLOPE_BLOCKS`]).
/// The heights are the lookup's, not the loaded blocks', so the server and the client agree.
fn steep(src: &biome::Lookup, mx: i32, mz: i32, mid_h: i32) -> bool {
    [(4, 0), (-4, 0), (0, 4), (0, -4)]
        .into_iter()
        .any(|(dx, dz)| src.height(mx.saturating_add(dx), mz.saturating_add(dz)).is_some_and(|h| (h - mid_h).abs() > SLOPE_BLOCKS))
}

/// The root a plant gets in column `(x, z)` of `biome`: the block above the top solid, non-liquid
/// block there, if that block is natural ground for `biome`. The whole height of the world is
/// looked down, so a plant far below you (seen from a hill, or from the air) still finds its
/// ground. `None` where the column isn't loaded or isn't natural ground.
///
/// The client and the server both call this, with their own blocks (`get`), liquids (`liquid`)
/// and block names (`name`, of an id). Natural ground is the biome's `ground.top`, and sand or
/// gravel under the sea.
///
/// `held` says whether the chunk of a cell may hold blocks (false: it holds none, so `get` is 0 all
/// through it). The scan passes such a chunk a whole chunk at a time: a planet tile is 8192 blocks
/// tall, and a cell-by-cell scan of it is about 8000 lookups a column.
pub fn natural_root(
    get: &impl Fn(Cell) -> u16,
    held: &impl Fn(Cell) -> bool,
    liquid: &impl Fn(u16) -> bool,
    name: &impl Fn(u16) -> String,
    bounds: Bounds,
    column: [i32; 2],
    biome: biome::BiomeId,
) -> Option<i32> {
    let [x, z] = column;
    let (lo, hi) = (bounds.lo[1], bounds.hi[1]);
    let ch = crate::world::CHUNK;
    // exclusive of `lo`: a column is at most the bounds' height, so a scan costs that much at most
    let floor = lo.saturating_add(1);
    let mut y = hi.saturating_sub(1);
    while y >= floor {
        if !held([x, y, z]) {
            // down to the top of the chunk below
            y = y.div_euclid(ch) * ch - 1;
            continue;
        }
        let b = get([x, y, z]);
        if b != 0 && !liquid(b) {
            let t = biome::table().get(biome);
            let name = name(b);
            let natural = t.ground.top.contains(&name) || (t.id == "sea" && (name == "sand" || name == "gravel"));
            return natural.then_some(y + 1);
        }
        y -= 1;
    }
    None
}

/// The plant to grow for a placed one: its species, from its variant's seed. The turn is not
/// part of the shape (`cells` and the client's mesh apply it).
pub fn grow(p: &Placed) -> Plant {
    p.species.grow(p.variant.wrapping_mul(0x9E37_79B9) ^ p.species as u64)
}

/// What a block cell of a plant is: wood you bump into, a crown or leaves that slow you, or
/// ground cover (grass, kelp, coral) that slows you less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Trunk,
    Crown,
    Cover,
}

impl Part {
    /// The share of walking speed a cell of this part leaves: 1.0 for a trunk, which is solid.
    pub fn slow(self) -> f32 {
        match self {
            Part::Trunk => 1.0,
            Part::Crown => CROWN_SLOW,
            Part::Cover => COVER_SLOW,
        }
    }
}

/// The part a voxel material belongs to. Every material is classified: the match has no
/// wildcard, so a new `Mat` fails to compile here until it is given a part.
pub fn part_of(m: Mat) -> Option<Part> {
    Some(match m {
        Mat::Bark
        | Mat::BirchBark
        | Mat::BirchMark
        | Mat::DeadWood
        | Mat::Char
        | Mat::PalmBark
        | Mat::PalmRing
        | Mat::Cactus
        | Mat::CactusRib
        | Mat::GlowStem
        | Mat::Crystal
        | Mat::CrystalLight => Part::Trunk,
        Mat::Leaf
        | Mat::LeafLight
        | Mat::LeafDark
        | Mat::LeafAutumn
        | Mat::LeafOlive
        | Mat::SwampLeaf
        | Mat::Needle
        | Mat::NeedleDark
        | Mat::Snow
        | Mat::Blossom
        | Mat::Moss
        | Mat::Frond
        | Mat::FrondDark
        | Mat::Coconut
        | Mat::Glow => Part::Crown,
        Mat::Grass
        | Mat::GrassDry
        | Mat::Petal
        | Mat::Fern
        | Mat::Kelp
        | Mat::KelpBladder
        | Mat::Seagrass
        | Mat::CoralPink
        | Mat::CoralOrange
        | Mat::CoralPurple => Part::Cover,
    })
}

/// The plant's block cells, as the server and the client both see them: its voxels cut to
/// 0.25 m cells, turned `p.turn` quarter turns about the root, with the trunk above head height
/// made crown.
///
/// A voxel is a quarter block, so a cell holds 4 × 4 × 4 of them, and a cell is trunk when a
/// quarter of its voxels are wood, else crown when crown and trunk make an eighth, else cover
/// when any part makes a sixteenth. The mesh is centred half a voxel off the cell grid in x
/// and z, so a voxel can sit on a cell's edge; the cells are worked out for the unturned plant
/// and then turned, which keeps the four quarter turns exact.
pub fn cells(p: &Placed, plant: &Plant) -> BTreeMap<Cell, Part> {
    // voxel counts per cell, by offset from the root's block; index: trunk, crown, cover
    let mut counts: BTreeMap<[i64; 3], [u32; 3]> = BTreeMap::new();
    for (v, m) in &plant.voxels {
        let Some(part) = part_of(*m) else { continue };
        // in eighths of a block from the root's middle (the middle of its block, at 4): a
        // voxel's centre is at (vx, vy + 0.5) voxels in the mesh, with x and z centred on vx,
        // so 2·vx and 2·vy + 1 eighths (a voxel is a quarter block, so 2 eighths)
        let off = [
            (4 + 2 * i64::from(v[0])).div_euclid(8),
            (2 * i64::from(v[1]) + 1).div_euclid(8),
            (4 + 2 * i64::from(v[2])).div_euclid(8),
        ];
        counts.entry(off).or_default()[part as usize] += 1;
    }
    let head = i64::from(whole_blocks(HEAD_M));
    let turns = i64::from(p.turn % 4);
    let mut out = BTreeMap::new();
    for (off, [trunk, crown, cover]) in counts {
        let part = if trunk >= 16 {
            Part::Trunk
        } else if trunk + crown >= 8 {
            Part::Crown
        } else if trunk + crown + cover >= 4 {
            Part::Cover
        } else {
            continue;
        };
        // you do not collide with a trunk above your head
        let part = if part == Part::Trunk && off[1] >= head { Part::Crown } else { part };
        // a quarter turn maps (x, z) to (z, -x) about the root, the same turn as the mesh's
        let (mut x, mut z) = (off[0], off[2]);
        for _ in 0..turns {
            (x, z) = (z, -x);
        }
        let cell = [i64::from(p.root[0]) + x, i64::from(p.root[1]) + off[1], i64::from(p.root[2]) + z];
        let (Ok(a), Ok(b), Ok(c)) = (i32::try_from(cell[0]), i32::try_from(cell[1]), i32::try_from(cell[2])) else { continue };
        out.insert([a, b, c], part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vox_art::grow::VOXEL_M;

    /// The mesh's voxel size is a quarter of a block: the eighths in `cells` rely on it.
    #[test]
    fn a_voxel_is_a_quarter_block() {
        assert_eq!(VOXEL_M * 4.0, crate::BLOCK_M);
    }

    fn map_lookup() -> biome::Lookup {
        biome::Lookup { source: Some(biome::Source::Map { seed: 7, origin: [0, 0] }), paint: Vec::new() }
    }

    /// Natural ground at block 100, whatever the biome.
    fn flat(_: i32, _: i32, _: biome::BiomeId) -> Option<i32> {
        Some(100)
    }

    fn placed(species: Species, variant: u64, turn: u8) -> Placed {
        Placed { cell: [0, 0], species, root: [100, 100, 100], variant, turn }
    }

    /// Every material, so a new one shows up here as well as in `part_of`'s match.
    const ALL_MATS: [Mat; 37] = [
        Mat::Bark,
        Mat::BirchBark,
        Mat::BirchMark,
        Mat::Leaf,
        Mat::LeafLight,
        Mat::LeafDark,
        Mat::LeafAutumn,
        Mat::Needle,
        Mat::NeedleDark,
        Mat::Snow,
        Mat::Cactus,
        Mat::CactusRib,
        Mat::Blossom,
        Mat::DeadWood,
        Mat::Char,
        Mat::Grass,
        Mat::GrassDry,
        Mat::Petal,
        Mat::SwampLeaf,
        Mat::Moss,
        Mat::LeafOlive,
        Mat::Fern,
        Mat::PalmBark,
        Mat::PalmRing,
        Mat::Frond,
        Mat::FrondDark,
        Mat::Coconut,
        Mat::Kelp,
        Mat::KelpBladder,
        Mat::Seagrass,
        Mat::CoralPink,
        Mat::CoralOrange,
        Mat::CoralPurple,
        Mat::Crystal,
        Mat::CrystalLight,
        Mat::Glow,
        Mat::GlowStem,
    ];

    #[test]
    fn every_material_is_classified() {
        for m in ALL_MATS {
            assert!(part_of(m).is_some(), "{m:?}");
        }
    }

    #[test]
    fn placement_is_deterministic_and_finds_plants() {
        let src = map_lookup();
        let mut found = 0;
        let mut species = BTreeSet::new();
        for cx in 0..64 {
            for cz in 0..64 {
                let a = place_cell(&src, 7, [cx, cz], &flat);
                assert_eq!(a, place_cell(&src, 7, [cx, cz], &flat));
                if let Some(p) = a {
                    found += 1;
                    species.insert(p.species.name());
                    assert!(p.variant < VARIANTS && p.turn < 4);
                    assert_eq!(p.root[1], 100);
                    assert_eq!([p.root[0].div_euclid(biome::CELL), p.root[2].div_euclid(biome::CELL)], [cx, cz]);
                }
            }
        }
        assert!(found > 0, "no plants in 64 x 64 cells");
        assert!(species.len() > 1, "one species only: {species:?}");
    }

    #[test]
    fn an_oak_has_a_trunk_at_its_root_and_a_crown_above_the_head() {
        for variant in 0..VARIANTS {
            let p = placed(Species::Oak, variant, 0);
            let c = cells(&p, &grow(&p));
            assert!(
                c.iter().any(|(k, part)| *part == Part::Trunk && (k[0] - 100).abs() <= 2 && (k[2] - 100).abs() <= 2 && (100..=104).contains(&k[1])),
                "variant {variant}: no trunk at the root"
            );
            assert!(c.iter().any(|(k, part)| *part == Part::Crown && k[1] >= 109), "variant {variant}: no crown above the head");
            assert!(c.iter().all(|(k, part)| !(*part == Part::Trunk && k[1] >= 109)), "variant {variant}: trunk above the head");
        }
    }

    /// Every species that grows a trunk (palm included), so the trunk tests cover them all.
    const TREES: [Species; 10] = [
        Species::Oak,
        Species::Birch,
        Species::AutumnMaple,
        Species::Acacia,
        Species::SwampTree,
        Species::Pine,
        Species::SnowPine,
        Species::Cactus,
        Species::Snag,
        Species::Palm,
    ];

    /// Every tree, variant and turn has a trunk cell at its root: the cell just above the root's
    /// block, or the next three up, within a block of the root across.
    #[test]
    fn every_tree_has_a_trunk_cell_at_its_root() {
        for sp in TREES {
            for variant in 0..VARIANTS {
                for turn in 0..4u8 {
                    let p = placed(sp, variant, turn);
                    let c = cells(&p, &grow(&p));
                    let at_root = c.iter().any(|(k, part)| {
                        *part == Part::Trunk && (k[0] - 100).abs() <= 1 && (k[2] - 100).abs() <= 1 && (100..=103).contains(&k[1])
                    });
                    assert!(at_root, "{sp:?} variant {variant} turn {turn}: no trunk cell at the root");
                }
            }
        }
    }

    /// A trunk cell holds wood: every `Trunk` cell is one a trunk voxel falls in, turned as
    /// `cells` turns them.
    #[test]
    fn every_trunk_cell_holds_a_trunk_voxel() {
        for sp in TREES {
            for variant in 0..VARIANTS {
                for turn in 0..4u8 {
                    let p = placed(sp, variant, turn);
                    let plant = grow(&p);
                    let mut wood = BTreeSet::new();
                    for (v, m) in &plant.voxels {
                        if part_of(*m) != Some(Part::Trunk) {
                            continue;
                        }
                        let (mut x, mut z) = (
                            (4 + 2 * i64::from(v[0])).div_euclid(8),
                            (4 + 2 * i64::from(v[2])).div_euclid(8),
                        );
                        for _ in 0..turn {
                            (x, z) = (z, -x);
                        }
                        let y = (2 * i64::from(v[1]) + 1).div_euclid(8);
                        wood.insert([i64::from(p.root[0]) + x, i64::from(p.root[1]) + y, i64::from(p.root[2]) + z]);
                    }
                    for (k, part) in cells(&p, &plant) {
                        if part == Part::Trunk {
                            let k = k.map(i64::from);
                            assert!(wood.contains(&k), "{sp:?} variant {variant} turn {turn}: trunk cell {k:?} holds no wood");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn crystals_are_trunk_and_glow_is_crown() {
        assert_eq!(part_of(Mat::Crystal), Some(Part::Trunk));
        assert_eq!(part_of(Mat::CrystalLight), Some(Part::Trunk));
        assert_eq!(part_of(Mat::Glow), Some(Part::Crown));
    }

    #[test]
    fn a_cactus_has_trunk_and_grass_is_only_cover() {
        let cactus = placed(Species::Cactus, 0, 0);
        assert!(cells(&cactus, &grow(&cactus)).values().any(|p| *p == Part::Trunk));
        let grass = placed(Species::GrassTuft, 0, 0);
        assert!(cells(&grass, &grow(&grass)).values().all(|p| *p == Part::Cover));
    }

    #[test]
    fn a_quarter_turn_maps_each_cell_offset_to_its_turned_one() {
        let p0 = placed(Species::Oak, 0, 0);
        let plant = grow(&p0);
        let c0 = cells(&p0, &plant);
        for turn in 1u8..4 {
            let p = Placed { turn, ..p0 };
            let ct = cells(&p, &plant);
            assert_eq!(c0.len(), ct.len(), "turn {turn}");
            // (dx, dz) from the root's block turns to (dz, -dx), once per quarter turn
            let mut want = c0.clone();
            for _ in 0..turn {
                want = want.iter().map(|(k, part)| ([100 + (k[2] - 100), k[1], 100 - (k[0] - 100)], *part)).collect();
            }
            assert_eq!(ct, want, "turn {turn}");
        }
        assert!(c0.values().any(|p| *p == Part::Trunk));
    }

    /// Block names by id for the fake columns below (0 is air).
    const NAMES: [&str; 6] = ["air", "grass", "stone", "water", "sand", "gravel"];

    fn name(b: u16) -> String {
        NAMES[usize::from(b)].to_string()
    }

    fn wet(b: u16) -> bool {
        b == 3
    }

    /// The root of column (0, 0) of `bounds` when it holds `blocks` (`(y, id)`), air elsewhere.
    fn root_of(blocks: &[(i32, u16)], bounds: Bounds, biome: biome::BiomeId) -> Option<i32> {
        let get = |c: Cell| blocks.iter().find(|(y, _)| *y == c[1]).map_or(0, |(_, b)| *b);
        // a chunk is held when one of the blocks is in it (the column is the same all the way up)
        let ch = crate::world::CHUNK;
        let held = |c: Cell| blocks.iter().any(|(y, _)| y.div_euclid(ch) == c[1].div_euclid(ch));
        natural_root(&get, &held, &wet, &name, bounds, [0, 0], biome)
    }

    /// The same, with every chunk held: a cell-by-cell scan, as it was before chunks were skipped.
    fn root_of_every_cell(blocks: &[(i32, u16)], bounds: Bounds, biome: biome::BiomeId) -> Option<i32> {
        let get = |c: Cell| blocks.iter().find(|(y, _)| *y == c[1]).map_or(0, |(_, b)| *b);
        natural_root(&get, &|_| true, &wet, &name, bounds, [0, 0], biome)
    }

    #[test]
    fn natural_root_is_the_block_above_the_top_solid_natural_block() {
        let forest = biome::table().id("forest").unwrap();
        let desert = biome::table().id("desert").unwrap();
        let sea = biome::table().id("sea").unwrap();
        let b = Bounds { lo: [0, 0, 0], hi: [1, 10, 1] };
        // grass with air above: the root is the block above the grass
        assert_eq!(root_of(&[(3, 1)], b, forest), Some(4));
        // water over the grass is skipped, so the root is still above the grass
        assert_eq!(root_of(&[(3, 1), (5, 3)], b, forest), Some(4));
        // stone is not a forest's ground; sand is a desert's
        assert_eq!(root_of(&[(3, 2)], b, forest), None);
        assert_eq!(root_of(&[(3, 4)], b, desert), Some(4));
        assert_eq!(root_of(&[(3, 4)], b, forest), None);
        // the sea takes sand and gravel under its water, and nothing else
        assert_eq!(root_of(&[(2, 4), (4, 3)], b, sea), Some(3));
        assert_eq!(root_of(&[(2, 5)], b, sea), Some(3));
        assert_eq!(root_of(&[(2, 5)], b, forest), None);
        assert_eq!(root_of(&[(2, 2)], b, sea), None);
        // only water, or nothing at all: no root
        assert_eq!(root_of(&[(3, 3)], b, forest), None);
        assert_eq!(root_of(&[], b, forest), None);
        // the scan stops at the bounds' bottom: ground at `lo` itself is not looked at
        assert_eq!(root_of(&[(0, 1)], b, forest), None);
        // ...and the column's top is the bounds' top, exclusive
        let tall = Bounds { lo: [0, 0, 0], hi: [1, 3, 1] };
        assert_eq!(root_of(&[(2, 1)], tall, forest), Some(3));
        assert_eq!(root_of(&[(3, 1)], tall, forest), None);
    }

    #[test]
    fn skipping_empty_chunks_gives_the_same_roots_as_every_cell() {
        let forest = biome::table().id("forest").unwrap();
        let desert = biome::table().id("desert").unwrap();
        let sea = biome::table().id("sea").unwrap();
        // a planet tile's height: a few blocks far apart, with whole empty chunks between them
        let tall = Bounds { lo: [0, -100, 0], hi: [1, 8192, 1] };
        let cases: [&[(i32, u16)]; 7] = [
            &[(5000, 1)],
            &[(5000, 1), (5003, 3)],
            &[(40, 1), (3000, 1)],
            &[(40, 1), (70, 2)],
            &[(7000, 2), (100, 4)],
            &[(31, 1), (32, 1)],
            &[(-100, 1), (-99, 4)],
        ];
        for blocks in cases {
            for b in [forest, desert, sea] {
                assert_eq!(root_of(blocks, tall, b), root_of_every_cell(blocks, tall, b), "{blocks:?}");
            }
        }
        // and the answers themselves, on the gaps
        assert_eq!(root_of(&[(5000, 1)], tall, forest), Some(5001));
        assert_eq!(root_of(&[(5000, 1), (5003, 3)], tall, forest), Some(5001));
        assert_eq!(root_of(&[(40, 1), (3000, 1)], tall, forest), Some(3001));
        assert_eq!(root_of(&[(7000, 2), (100, 4)], tall, forest), None);
        assert_eq!(root_of(&[(-100, 1), (-99, 4)], tall, forest), None);
    }

    #[test]
    fn extreme_coordinates_are_skipped_not_overflowed() {
        let src = map_lookup();
        for cell in [[i32::MAX, i32::MAX], [i32::MIN, i32::MIN], [i32::MAX / 32, i32::MAX / 32], [i32::MIN / 32, 0]] {
            let _ = place_cell(&src, 7, cell, &flat);
        }
        assert!(place_cell(&src, 7, [i32::MAX, 0], &flat).is_none());
        let lowest = |_: i32, _: i32, _: biome::BiomeId| Some(i32::MIN);
        let highest = |_: i32, _: i32, _: biome::BiomeId| Some(i32::MAX);
        let _ = place_cell(&src, 7, [0, 0], &lowest);
        let _ = place_cell(&src, 7, [0, 0], &highest);
        let p = Placed { cell: [0, 0], species: Species::Oak, root: [i32::MAX, i32::MIN, i32::MAX], variant: 0, turn: 3 };
        let _ = cells(&p, &grow(&p));
    }

    #[test]
    fn a_painted_world_seeds_by_its_name_and_an_empty_one_grows_nothing() {
        let forest = biome::table().id("forest").unwrap();
        let painted = biome::Lookup { source: None, paint: vec![([0, 0], [1, 1], forest)] };
        let fold = "yard".bytes().fold(0xC0FF_EE00u64, |h, b| h.rotate_left(5) ^ u64::from(b));
        assert_eq!(placement_seed(&painted, "yard"), Some(fold));
        assert_eq!(placement_seed(&biome::Lookup::default(), "yard"), None);
        assert_eq!(placement_seed(&map_lookup(), "yard"), Some(7));
        // one biome for a whole hand-built world, not painted: no plants
        let one = biome::Lookup { source: Some(biome::Source::One(forest)), paint: Vec::new() };
        assert_eq!(placement_seed(&one, "yard"), None);
    }

    #[test]
    fn a_planets_place_grows_no_plant_and_a_planet_seeds_by_its_seed() {
        use crate::planet::{Params, PlaceShape, Planet};
        let mut p = Planet::new(7, [4, 3], Params::default()).unwrap();
        let place = PlaceShape {
            name: "yard".into(),
            tile: [1, 1],
            at: [0, 0, 0],
            lo: [-100, -100],
            hi: [100, 100],
            floor: -1,
            blend: 0,
            biome: "meadow".into(),
        };
        p.set_places(vec![place]).unwrap();
        let planet = std::sync::Arc::new(p);
        let sky: std::sync::Arc<dyn crate::planet::PlanetWeather> = std::sync::Arc::new(crate::planet::Formula { planet: planet.clone() });
        let src = biome::Lookup { source: Some(biome::Source::Planet { planet, origin: [0, 0], sky }), paint: Vec::new() };
        assert_eq!(placement_seed(&src, "yard"), Some(7));
        // cell (64, 64) is blocks 1024..1040, inside the place; meadow grows a tree there for some seeds
        let meadow = biome::table().id("meadow").unwrap();
        let (cx, cz) = (1024 / biome::CELL, 1024 / biome::CELL);
        assert!((0..400).any(|s| biome::plant(s, meadow, cx, cz).is_some()), "meadow plants this cell for some seed");
        for s in 0..400 {
            assert_eq!(place_cell(&src, s, [cx, cz], &flat), None, "seed {s}");
        }
    }

    /// Seed 7's planet with mesas (`landform_permille` 1000): its ground has cliffs, which the
    /// generated map (`map_lookup`) does not, since its heights are smooth.
    fn cliff_lookup() -> biome::Lookup {
        use crate::planet::{Formula, Params, Planet, PlanetWeather};
        let planet = std::sync::Arc::new(Planet::new(7, [200, 200], Params { landform_permille: 1000, ..Params::default() }).unwrap());
        let sky: std::sync::Arc<dyn PlanetWeather> = std::sync::Arc::new(Formula { planet: planet.clone() });
        biome::Lookup { source: Some(biome::Source::Planet { planet, origin: [0, 0], sky }), paint: Vec::new() }
    }

    /// The middle column of cell `(cx, cz)` and its height, the way `place_cell` takes them.
    fn middle(src: &biome::Lookup, cx: i32, cz: i32) -> (i32, i32, i32) {
        let (mx, mz) = (cx * biome::CELL + biome::CELL / 2, cz * biome::CELL + biome::CELL / 2);
        (mx, mz, src.height(mx, mz).unwrap())
    }

    /// Cells across the whole planet (it is 200 tiles of 64 cells, a cell 16 blocks), every 64th
    /// cell each way: about 40,000 cells. The tests check that some of them are steep.
    fn planet_cells() -> impl Iterator<Item = [i32; 2]> {
        (0..12_800).step_by(64).flat_map(|cz| (0..12_800).step_by(64).map(move |cx| [cx, cz]))
    }

    #[test]
    fn no_tree_on_a_cliff() {
        let src = cliff_lookup();
        let (mut cliffs, mut trees_on_flat) = (0, 0);
        for [cx, cz] in planet_cells() {
            let (mx, mz, mid) = middle(&src, cx, cz);
            let candidate = biome::plant(7, src.at(mx, mz, mid).unwrap(), cx, cz).is_some();
            let placed = place_cell(&src, 7, [cx, cz], &flat).is_some();
            if steep(&src, mx, mz, mid) {
                cliffs += usize::from(candidate);
                assert!(!placed, "a tree on the cliff cell {cx},{cz}");
            } else {
                trees_on_flat += usize::from(placed);
            }
        }
        assert!(cliffs > 0, "no cliff cell roots a tree on this planet, so the rule is untested");
        assert!(trees_on_flat > 0, "no tree on flat ground either");
    }

    #[test]
    fn slope_rule_agrees_across_root_closures() {
        // two closures that disagree about the ground's height: the slope is read from the lookup,
        // so the verdict on steep cells is the same, and on land the same trees grow
        let src = cliff_lookup();
        let level = |_: i32, _: i32, _: biome::BiomeId| Some(100);
        let uneven = |x: i32, z: i32, _: biome::BiomeId| Some(40 + (x ^ z).rem_euclid(50));
        let (mut agreed, mut cliffs) = (0, 0);
        for [cx, cz] in planet_cells() {
            let (mx, mz, mid) = middle(&src, cx, cz);
            let a = place_cell(&src, 7, [cx, cz], &level).is_some();
            let b = place_cell(&src, 7, [cx, cz], &uneven).is_some();
            if steep(&src, mx, mz, mid) {
                cliffs += 1;
                assert!(!a && !b, "a tree on the cliff cell {cx},{cz}");
                continue;
            }
            // a sea plant's depth depends on the ground the closure gives, so only land is compared
            let sea = biome::plant(7, src.at(mx, mz, mid).unwrap(), cx, cz)
                .and_then(|r| species(&r.species))
                .is_some_and(|s| matches!(s, Species::Kelp | Species::Coral | Species::Seagrass));
            if !sea {
                assert_eq!(a, b, "the closures disagree on cell {cx},{cz}");
                agreed += usize::from(a);
            }
        }
        assert!(cliffs > 0, "no cliff cell on this planet");
        assert!(agreed > 0, "no land tree on this planet");
    }

    /// No root in a settlement's pad and blend, over the cells round the sites of a sample of tiles.
    /// The same planet with no settlements does root trees there, so the check is what keeps them out.
    #[test]
    fn no_root_lands_in_a_settlement() {
        use crate::planet::{Formula, Params, Planet, PlanetWeather, settlements};
        use std::sync::Arc;
        let source = |permille: u16| {
            let planet = Arc::new(Planet::new(7, [200, 200], Params { settlement_permille: permille, ..Params::default() }).unwrap());
            let sky: Arc<dyn PlanetWeather> = Arc::new(Formula { planet: planet.clone() });
            let lookup = biome::Lookup { source: Some(biome::Source::Planet { planet: planet.clone(), origin: [0, 0], sky }), paint: Vec::new() };
            (planet, lookup)
        };
        let (on_planet, on) = source(1000);
        let (_, off) = source(0);
        let tiles: Vec<[i32; 2]> = (0..20).flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b])).collect();
        let sites: Vec<_> = tiles.iter().flat_map(|&t| settlements::plan(&on_planet, t)).take(40).collect();
        assert!(!sites.is_empty(), "no sites in the sample");
        let reach = settlements::APRON + settlements::BLEND;
        let (mut cells, mut inside_without, mut inside_with) = (0, 0, 0);
        for s in &sites {
            let (pmin, pmax) = ([s.min[0] - reach, s.min[1] - reach], [s.max[0] + reach, s.max[1] + reach]);
            let inside = |p: &Placed| (pmin[0]..pmax[0]).contains(&p.root[0]) && (pmin[1]..pmax[1]).contains(&p.root[2]);
            for cx in pmin[0].div_euclid(biome::CELL)..=pmax[0].div_euclid(biome::CELL) {
                for cz in pmin[1].div_euclid(biome::CELL)..=pmax[1].div_euclid(biome::CELL) {
                    cells += 1;
                    if place_cell(&off, 7, [cx, cz], &flat).is_some_and(|p| inside(&p)) {
                        inside_without += 1;
                    }
                    if place_cell(&on, 7, [cx, cz], &flat).is_some_and(|p| inside(&p)) {
                        inside_with += 1;
                    }
                }
            }
        }
        assert!(cells > 0);
        assert!(inside_without > 0, "no root in any site's pad even without settlements: the test sees nothing");
        assert_eq!(inside_with, 0, "a root in a settlement");
    }
}
