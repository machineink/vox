//! Which grown plants stand where in this world, as the clients see them (`vox_core::plants`).
//!
//! A plant roots in a 4 m cell on the natural ground of its column, and its voxels are cut to
//! block cells. The server works these out the same way the clients do, so it knows which
//! blocks a plant fills. Nothing is stored: a cell is placed and grown on first ask, kept in a
//! cache, and dropped when the block under its root changes or the world's biomes change.

use std::collections::HashMap;
use std::sync::Arc;

use vox_art::grow::{Plant as Grown, Species};
use vox_core::biome::{self, CELL};
use vox_core::entity::BiomePaint;
use vox_core::plants::{self, Placed};
use vox_core::world::{Cell, World};

/// How far (in 4 m cells) a plant can root from a cell its blocks reach. Every cell of a plant lies
/// within 31 blocks of its root (the tests check it; the widest, acacia, reaches 20). A block of
/// a query cell is within one block of a cell 16 blocks across, so the root is at most 1 + 31 / 16
/// = 2 cells away.
const REACH_CELLS: i32 = 2;
/// Cached plants before the cache starts over. A cell that is asked for again is placed again.
const CACHE_MAX: usize = 4096;
/// Cached block cells before the cache starts over: 4 million cells (48 MB of 12-byte cells, at
/// most, per world). A plant is about 2,000 cells (a crown), so this bounds the memory better than
/// `CACHE_MAX` alone. It has to hold a fire's working set: a forest of 1,437 plants over 40 × 40
/// cells is 3.1 million cells, and a cache that starts over every tick costs about 2.5 s a tick
/// in release (measured) against about 20 ms with the cells kept.
const CACHE_CELLS_MAX: usize = 4_000_000;

/// A plant in one 4 m cell: where it roots, its block cells, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plant {
    pub placed: Placed,
    /// the ground block under the root: `[x, root_y - 1, z]`
    pub anchor: Cell,
    /// every block cell of the plant (trunk, crown and cover), in `Cell` order. Shared, so a
    /// caller that keeps it (fire, per burning plant per tick) does not copy it.
    pub cells: Arc<[Cell]>,
    /// the corners of a box that holds every cell (and the root): a cell outside it, grown by one
    /// block, touches no cell of the plant
    pub min: Cell,
    pub max: Cell,
    pub species: Species,
}

impl Plant {
    /// Does a block cell of this plant lie within one block of `c` (in all of x, y and z)? The box
    /// is tested first. Then the sorted cells are searched run by run (one x at a time, then y), so
    /// a crown of thousands of cells costs a few dozen comparisons, not a scan of them.
    pub fn touches(&self, c: Cell) -> bool {
        if (0..3).any(|i| c[i] < self.min[i] - 1 || c[i] > self.max[i] + 1) {
            return false;
        }
        let cells: &[Cell] = &self.cells;
        (c[0] - 1..=c[0] + 1).any(|x| {
            let run = &cells[cells.partition_point(|p| p[0] < x)..cells.partition_point(|p| p[0] <= x)];
            (c[1] - 1..=c[1] + 1).any(|y| {
                // the first cell of this run at height `y` with z at least `c[2] - 1`
                let i = run.partition_point(|p| (p[1], p[2]) < (y, c[2] - 1));
                run.get(i).is_some_and(|p| p[1] == y && p[2] <= c[2] + 1)
            })
        })
    }
}

/// The plants of one world. Built from the world's settings and paints with [`Flora::rebuild`]
/// (and again whenever the paints change); queried with the world's blocks.
#[derive(Debug, Default)]
pub struct Flora {
    lookup: biome::Lookup,
    /// the seed the plants are placed by; `None` where no plants grow
    seed: Option<u64>,
    /// each species' variant grown once: every plant of that species and variant shares it
    grown: HashMap<(u8, u64), Grown>,
    /// 4 m cell (in `CELL` units) -> the plant rooted there, if any (`None` is cached too)
    cache: HashMap<[i32; 2], Option<Plant>>,
    /// the block cells of the plants in `cache`, summed (see `CACHE_CELLS_MAX`)
    cached_cells: usize,
}

impl Flora {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the world's biomes from its settings (`"biome"` or `"biomes"`) and its painted
    /// biomes, and drops every cached plant. `world_name` seeds plants of a painted world (see
    /// `vox_core::plants::placement_seed`).
    pub fn rebuild<'a>(&mut self, settings: &serde_json::Value, world_name: &str, paints: impl IntoIterator<Item = &'a BiomePaint>) {
        self.lookup = biome::Lookup { source: biome::Source::from_settings(settings), paint: Vec::new() };
        self.lookup.set_paint(paints);
        self.seed = plants::placement_seed(&self.lookup, world_name);
        self.cache.clear();
        self.cached_cells = 0;
    }

    /// How the biome at block cell `[x, y, z]` changes moving, as the client reads it
    /// (`WorldClient::biome_rules`): its speed on the block under the feet (`ground`, a block's
    /// name, `None` in the air) and its gravity. A world with no biome there moves by the default rules.
    /// Why here: the lookup is private to `Flora`, and the walk must agree with the client.
    pub fn rules_at(&self, [x, y, z]: Cell, ground: Option<&str>) -> biome::Rules {
        let h = self.lookup.height(x, z).unwrap_or(y.saturating_sub(1));
        match self.lookup.at(x, z, h) {
            Some(here) => biome::rules(here, ground),
            None => biome::Rules::default(),
        }
    }

    /// The plant rooted in 4 m cell `cell` (`[x / CELL, z / CELL]` of a block), placed on the
    /// world's blocks now. `skips_root` says which blocks a root scan passes over: liquid and
    /// flame (`sim::Rules::root_skips`), so a root is never on them.
    pub fn at_cell(&mut self, cell: [i32; 2], world: &World, palette: &[String], skips_root: &dyn Fn(u16) -> bool) -> Option<&Plant> {
        if !self.cache.contains_key(&cell) {
            let plant = self.place(cell, world, palette, skips_root);
            let cells = plant.as_ref().map_or(0, |p| p.cells.len());
            // the cache is only a saving: over either limit it starts again
            if self.cache.len() >= CACHE_MAX || self.cached_cells + cells > CACHE_CELLS_MAX {
                self.cache.clear();
                self.cached_cells = 0;
            }
            self.cached_cells += cells;
            self.cache.insert(cell, plant);
        }
        self.cache.get(&cell).and_then(|p| p.as_ref())
    }

    /// The plant whose anchor is exactly `anchor` (its root's ground block), if there is one.
    pub fn plant_at_anchor(&mut self, anchor: Cell, world: &World, palette: &[String], skips_root: &dyn Fn(u16) -> bool) -> Option<&Plant> {
        let cell = [anchor[0].div_euclid(CELL), anchor[2].div_euclid(CELL)];
        let p = self.at_cell(cell, world, palette, skips_root)?;
        (p.anchor == anchor).then_some(p)
    }

    /// The anchors of the plants that have a block cell within one block (in all of x, y and z)
    /// of `cell`, sorted. The plants rooted within `REACH_CELLS` of `cell`'s 4 m cell are looked at
    /// (5 × 5 cells, so a plant rooted two cells away with its crown over `cell` is found).
    pub fn plants_touching(&mut self, cell: Cell, world: &World, palette: &[String], skips_root: &dyn Fn(u16) -> bool) -> Vec<Cell> {
        let [cx, cz] = [cell[0].div_euclid(CELL), cell[2].div_euclid(CELL)];
        let mut out = Vec::new();
        for dx in -REACH_CELLS..=REACH_CELLS {
            for dz in -REACH_CELLS..=REACH_CELLS {
                let Some(p) = self.at_cell([cx + dx, cz + dz], world, palette, skips_root) else { continue };
                if p.touches(cell) {
                    out.push(p.anchor);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// A block in column `(x, z)` changed: the 4 m cell holding that column is dropped, and the
    /// plant rooted there is placed again the next time it is asked for (its root may now be on
    /// other ground). A cell is 16 × 16 blocks, so a change at any height over that footprint
    /// drops it too. That is more often than needed, and safe.
    pub fn invalidate_column(&mut self, x: i32, z: i32) {
        if let Some(Some(p)) = self.cache.remove(&[x.div_euclid(CELL), z.div_euclid(CELL)]) {
            self.cached_cells = self.cached_cells.saturating_sub(p.cells.len());
        }
    }

    /// Places and grows the plant of `cell` on the world's blocks; no cache.
    fn place(&mut self, cell: [i32; 2], world: &World, palette: &[String], skips_root: &dyn Fn(u16) -> bool) -> Option<Plant> {
        let seed = self.seed?;
        // ids are 1-based in the palette; air (0) is never a ground or a liquid
        let name = |id: u16| if id == 0 { String::new() } else { palette.get(usize::from(id) - 1).cloned().unwrap_or_default() };
        let held = |c: Cell| world.chunk(vox_core::world::ChunkKey::of(c)).is_some_and(|k| !k.is_empty());
        let root = |x: i32, z: i32, b: biome::BiomeId| plants::natural_root(&|c| world.get(c), &held, &skips_root, &name, world.bounds, [x, z], b);
        let placed = plants::place_cell(&self.lookup, seed, cell, &root)?;
        let grown = self.grown.entry((placed.species as u8, placed.variant)).or_insert_with(|| plants::grow(&placed));
        let cells: Arc<[Cell]> = plants::cells(&placed, grown).into_keys().collect();
        let [x, y, z] = placed.root;
        // the box starts at the root, so it holds the root as well as every cell
        let (min, max) = cells.iter().fold(([x, y, z], [x, y, z]), |(lo, hi), c| {
            (std::array::from_fn(|i| lo[i].min(c[i])), std::array::from_fn(|i| hi[i].max(c[i])))
        });
        Some(Plant { placed, anchor: [x, y - 1, z], cells, min, max, species: placed.species })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::world::Bounds;

    const GRASS: u16 = 1;
    const STONE: u16 = 3;
    const WATER: u16 = 4;
    /// the fire block, as `data/blocks.json` has it: flame, which a root scan passes over
    const FIRE: u16 = 5;

    fn palette() -> Vec<String> {
        ["grass", "dirt", "stone", "water", "fire"].map(String::from).to_vec()
    }

    fn no_water(b: u16) -> bool {
        b == WATER
    }

    /// What the server passes over in a root scan: liquid and flame.
    fn no_water_or_fire(b: u16) -> bool {
        b == WATER || b == FIRE
    }

    /// A flat grass ground at y = 0 over the whole test area (cells -6..6 of 16 blocks).
    fn grass_world() -> World {
        let mut w = World::new(Bounds { lo: [-128, -8, -128], hi: [128, 16, 128] }, 4);
        for x in -128..128 {
            for z in -128..128 {
                w.set([x, 0, z], GRASS);
            }
        }
        w
    }

    /// A forest over the whole test area: painted (so its plants are seeded by the world's name)
    /// and the world's one biome.
    fn forest(flora: &mut Flora, world_name: &str) {
        let settings = serde_json::json!({ "biome": "forest" });
        let paint = BiomePaint { at: [-8, -8], size: [16, 16], biome: "forest".into() };
        flora.rebuild(&settings, world_name, [&paint]);
    }

    /// Every 4 m cell of the test area.
    fn cells() -> impl Iterator<Item = [i32; 2]> {
        (-6..6).flat_map(|x| (-6..6).map(move |z| [x, z]))
    }

    /// The first plant of the test area, and its cell.
    fn first_plant(flora: &mut Flora, world: &World) -> ([i32; 2], Plant) {
        let pal = palette();
        cells()
            .find_map(|c| flora.at_cell(c, world, &pal, &no_water).cloned().map(|p| (c, p)))
            .expect("no plant in 144 cells of a forest")
    }

    #[test]
    fn a_forest_grows_plants_on_grass() {
        let world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let found: Vec<Plant> = cells().filter_map(|c| flora.at_cell(c, &world, &pal, &no_water).cloned()).collect();
        assert!(!found.is_empty(), "no plants in 144 cells");
        for p in &found {
            assert_eq!(world.get(p.anchor), GRASS, "{p:?}: anchor is not grass");
            assert_eq!(p.anchor[1], p.placed.root[1] - 1);
            assert!(!p.cells.is_empty(), "{p:?}: no cells");
            assert!(p.cells.windows(2).all(|w| w[0] < w[1]), "{p:?}: cells not in order");
            assert_eq!(p.species, p.placed.species);
            for c in p.cells.iter() {
                assert!((0..3).all(|i| p.min[i] <= c[i] && c[i] <= p.max[i]), "{p:?}: cell {c:?} outside its box");
            }
        }
    }

    #[test]
    fn every_cell_of_a_plant_is_within_31_blocks_of_its_root() {
        for species in Species::ALL {
            for variant in 0..plants::VARIANTS {
                for turn in 0..4u8 {
                    let p = Placed { cell: [0, 0], species, root: [0, 0, 0], variant, turn };
                    for c in plants::cells(&p, &plants::grow(&p)).into_keys() {
                        let far = c[0].abs().max(c[2].abs());
                        assert!(far <= 31, "{species:?} variant {variant} turn {turn}: cell {c:?} is {far} blocks out");
                    }
                }
            }
        }
    }

    #[test]
    fn at_cell_is_stable_across_calls() {
        let world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        for c in cells() {
            let a = flora.at_cell(c, &world, &pal, &no_water).cloned();
            assert_eq!(a.as_ref(), flora.at_cell(c, &world, &pal, &no_water));
        }
    }

    #[test]
    fn plant_at_anchor_round_trips() {
        let world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let (_, p) = first_plant(&mut flora, &world);
        let back = flora.plant_at_anchor(p.anchor, &world, &pal, &no_water).cloned();
        assert_eq!(back, Some(p.clone()));
        // a block that is not a plant's anchor has no plant
        let off = [p.anchor[0], p.anchor[1] + 1, p.anchor[2]];
        assert_eq!(flora.plant_at_anchor(off, &world, &pal, &no_water), None);
    }

    #[test]
    fn touches_agrees_with_a_scan_of_the_cells() {
        let world = grass_world();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let (_, p) = first_plant(&mut flora, &world);
        for c in p.cells.iter() {
            for d in (-2..=2).flat_map(|x| (-2..=2).flat_map(move |y| (-2..=2).map(move |z| [x, y, z]))) {
                let at = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
                let scan = p.cells.iter().any(|q| (0..3).all(|i| (q[i] - at[i]).abs() <= 1));
                assert_eq!(p.touches(at), scan, "{at:?} near the plant at {:?}", p.anchor);
            }
        }
    }

    #[test]
    fn plants_touching_a_plant_cell_finds_its_anchor() {
        let world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let (_, p) = first_plant(&mut flora, &world);
        for c in p.cells.iter() {
            let touching = flora.plants_touching(*c, &world, &pal, &no_water);
            assert!(touching.contains(&p.anchor), "cell {c:?} of the plant at {:?} does not touch it: {touching:?}", p.anchor);
            assert!(touching.windows(2).all(|w| w[0] < w[1]), "not sorted: {touching:?}");
        }
    }

    #[test]
    fn invalidating_a_column_drops_its_plant_when_the_ground_changes() {
        let mut world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let (cell, p) = first_plant(&mut flora, &world);
        // stone under the root is not a forest's ground: the plant is gone once looked at again
        world.set(p.anchor, STONE);
        assert!(flora.at_cell(cell, &world, &pal, &no_water).is_some(), "a cached plant stays until its column changes");
        flora.invalidate_column(p.anchor[0], p.anchor[2]);
        assert_eq!(flora.at_cell(cell, &world, &pal, &no_water), None);
        assert_eq!(flora.plant_at_anchor(p.anchor, &world, &pal, &no_water), None);
    }

    #[test]
    fn a_fire_block_over_the_ground_keeps_every_plant() {
        let pal = palette();
        let plain = grass_world();
        let mut with_fire = grass_world();
        // fire on the ground of every column of the test area: a root scan passes over it
        for x in -96..96 {
            for z in -96..96 {
                with_fire.set([x, 1, z], FIRE);
            }
        }
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        let want: Vec<Option<Plant>> = cells().map(|c| flora.at_cell(c, &plain, &pal, &no_water).cloned()).collect();
        assert!(want.iter().any(Option::is_some), "no plants to keep");
        let mut kept = Flora::new();
        forest(&mut kept, "yard");
        let got: Vec<Option<Plant>> = cells().map(|c| kept.at_cell(c, &with_fire, &pal, &no_water_or_fire).cloned()).collect();
        assert_eq!(got, want, "a fire block over the ground took a plant away");
        // the same world without the flame in the scan: the fire is taken for a root's cover
        let mut lost = Flora::new();
        forest(&mut lost, "yard");
        assert!(cells().all(|c| lost.at_cell(c, &with_fire, &pal, &no_water).is_none()));
    }

    #[test]
    fn two_floras_agree() {
        let world = grass_world();
        let pal = palette();
        let mut a = Flora::new();
        let mut b = Flora::new();
        forest(&mut a, "yard");
        forest(&mut b, "yard");
        for c in cells() {
            assert_eq!(a.at_cell(c, &world, &pal, &no_water).cloned(), b.at_cell(c, &world, &pal, &no_water).cloned(), "cell {c:?}");
        }
        // a different world name seeds other plants (the same forest, placed differently)
        let mut other = Flora::new();
        forest(&mut other, "sam");
        let same = cells().all(|c| a.at_cell(c, &world, &pal, &no_water).cloned() == other.at_cell(c, &world, &pal, &no_water).cloned());
        assert!(!same, "two world names placed every plant alike");
    }

    #[test]
    fn an_empty_lookup_grows_nothing() {
        let world = grass_world();
        let pal = palette();
        let mut flora = Flora::new();
        forest(&mut flora, "yard");
        assert!(cells().any(|c| flora.at_cell(c, &world, &pal, &no_water).is_some()));
        // no settings biome, no paint: nothing grows, and the cache is dropped
        flora.rebuild(&serde_json::json!({}), "yard", std::iter::empty());
        assert!(cells().all(|c| flora.at_cell(c, &world, &pal, &no_water).is_none()));
    }
}
