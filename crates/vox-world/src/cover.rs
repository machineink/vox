//! Ground cover drawn round you: grass tufts, flowers, ferns, beach grass and glow bulbs from a
//! biome's `cover` list (`docs/design/biomes.md`, *Ground cover is not blocks*). They are small
//! plants the client draws, never solid and never stored, so nothing here is sent or saved.
//!
//! Placement is a pure function of the world's seed, the 4 m cell and the biome there
//! ([`cover_in_cell`]), so every client scatters the same tufts. Each plant is rooted on the
//! real top block of its column, as a tree is (`plants.rs`), and never on water. Plants share
//! one mesh per species and variant. Only cells within the level's cover reach (`Lods::cover_m`)
//! are drawn, nearest first, and at most `Lods::cover_max` at a time; the grass sways in the
//! vertex shader (`foliage::wind`).
//!
//! Seagrass is listed for the sea, but there the block above the sand is water, so no seagrass is
//! drawn yet. Those cells are looked at again every `RETRY_S`, as cells with ground not loaded
//! are, until the sea's cover is worth a rule of its own.

use std::collections::{HashMap, HashSet};

use bevy::{camera::visibility::VisibilityRange, prelude::*};
use vox_art::Rng;
use vox_art::grow::{VOXEL_M, place};
use vox_core::biome;
use vox_core::plants::{self as shared, Placed};
use vox_core::{BLOCK_M, terrain};

use crate::client::WorldClient;
use crate::detail::Detail;
use crate::foliage::{self, FoliageMats, FoliagePlugin, Lods};
use crate::plants::{mesh, spawn_voxels};

/// The desktop's cover reach and cap (`foliage::Lods::for_level(2)`), which the tests keep to.
/// Cover is drawn this near, m: a cell is in range when it lies within this distance of the
/// camera's cell, counted cell to cell (so the reach is about this far, not exact). A full
/// meadow's reach holds about 700 plants (grass at 0.35 and flowers at 0.06 per m²), so the cap
/// of 800 is just above that. The Deck's smaller reach and cap come from its foliage level.
#[cfg(test)]
const COVER_M: f32 = 24.0;
#[cfg(test)]
const MAX_PLANTS: usize = 800;
/// Cells looked at (their ground read and their plants placed) per frame, at most.
const LOOKS_PER_FRAME: usize = 12;
/// Root scans per frame, at most, for the shown cells' rechecks and the cells looked at (each
/// scans a column, as trees' do in `plants.rs`). Counting scans, not cells, keeps a dense biome
/// (a jungle, with fern and grass) from costing more per frame than a sparse one. A shown cell's
/// ground is looked at again in turn, so a plant whose block is dug out, built over or regrown
/// goes, and none is left floating. Rechecks take at most half of it, so new cells are not starved
/// on a full screen.
const ROOTS_PER_FRAME: usize = 120;
/// Seconds before a cell with no ground loaded yet is looked at again.
const RETRY_S: f32 = 3.0;
/// Cover is placed on sub-cells this wide, m: a sub-cell roots at most one plant, with the
/// biome's density per m² times the sub-cell's area, so a 4 m cell gets about `16 × density`.
const SUB_CELL_M: f32 = 0.5;
/// Salt for the cover's hashes, so they are not the trees' (`biome::plant`).
const SALT: u64 = 0xC07E_5EED;

/// A 64-bit hash of `x` (one step of `vox_art`'s SplitMix generator). `vox_core`'s own mixer is
/// crate-private, and every client must hash the same way, so this is the shared one.
fn hash(x: u64) -> u64 {
    Rng::new(x).next_u64()
}

/// One plant's shared meshes: its ordinary voxels, and the ones that glow.
type Meshes = (Option<Handle<Mesh>>, Option<Handle<Mesh>>);

/// The cover plants a cell holds, rooted where they stand (`cover_in_cell`), for every cell on
/// screen, and their meshes, built once per species and variant.
#[derive(Resource, Default)]
pub struct Cover {
    /// for each world, so a new world starts clean
    world: Option<String>,
    /// the biomes the cover was placed by: painting starts it over
    biomes: Option<biome::Lookup>,
    /// the reach and cap these tufts were placed by: a change of foliage level starts them over
    lods: Option<Lods>,
    /// (species, variant) -> its meshes (solid, glowing), built once
    meshes: HashMap<(u8, u64), Meshes>,
    /// cell -> the plants shown in it: each one's entity and where it is rooted
    shown: HashMap<[i32; 2], Vec<(Entity, Placed)>>,
    /// plants shown, all cells together (at most [`MAX_PLANTS`])
    count: usize,
    /// cells looked at and found with no cover: `None` until the cell leaves range, `Some(t)`
    /// when some ground wasn't loaded yet, so it is looked at again after [`RETRY_S`]
    empty: HashMap<[i32; 2], Option<f32>>,
    /// shown cells still to be looked at again this round (within [`ROOTS_PER_FRAME`])
    recheck: Vec<[i32; 2]>,
    /// the camera's cell when the wanted cells were last worked out
    centre: Option<[i32; 2]>,
    /// cells in range, nearest first
    todo: Vec<[i32; 2]>,
    /// the cell whose plants did not fit under the cap, and how many it needs: it is not looked at
    /// again until they fit, so a full screen does not re-read it every frame
    full: Option<([i32; 2], usize)>,
}

/// The cells within `cover_m` metres of cell `centre`, nearest first (`(i² + j²)` in cells).
fn cells_in_reach(centre: [i32; 2], cell_m: f32, cover_m: f32) -> Vec<[i32; 2]> {
    let reach = (cover_m / cell_m).ceil() as i32;
    let mut offsets = Vec::new();
    for i in -reach..=reach {
        for j in -reach..=reach {
            if (i * i + j * j) as f32 * cell_m * cell_m <= cover_m * cover_m {
                offsets.push([i, j]);
            }
        }
    }
    offsets.sort_by_key(|o| o[0] * o[0] + o[1] * o[1]);
    // saturating: a camera far out must not wrap the cell numbers
    offsets.into_iter().map(|o| [centre[0].saturating_add(o[0]), centre[1].saturating_add(o[1])]).collect()
}

/// Whether `found` more plants fit under the cap `max` with `shown` already shown. `update`
/// applies the cap through this one rule, so the rule is tested where it is used.
fn fits(shown: usize, found: usize, max: usize) -> bool {
    shown.saturating_add(found) <= max
}

/// The fade of a tuft's reach, as a visibility range: it fades out before `cover_m` rather than
/// vanishing. Cells are kept by their 4 m cell's distance from the camera's cell, so a tuft can
/// be dropped up to a cell's diagonal (about 5.7 m) inside the reach; the fade is over before that.
fn fade_range(cover_m: f32) -> VisibilityRange {
    VisibilityRange { start_margin: 0.0..0.0, end_margin: (cover_m - 10.0)..(cover_m - 6.0), use_aabb: false }
}

/// The cover in 4 m cell `cell`: for each species the biome lists there, a sub-cell scatter
/// (`vox_art::grow::place`), each plant rooted where `root` says. `root(x, z, biome)` is the
/// block above the natural ground of column `(x, z)` for `biome`, or `None` where there is no
/// such ground, no loaded column, or water over it (the caller decides; cover never grows in
/// water). Nothing is placed in a planet's places, in a settlement's pad, or in fresh water (`biome::in_fresh_water`).
///
/// Deterministic: the same seed, cell and ground give the same plants in the same order.
pub fn cover_in_cell(src: &biome::Lookup, seed: u64, cell: [i32; 2], root: &impl Fn(i32, i32, biome::BiomeId) -> Option<i32>) -> Vec<Placed> {
    let generated = matches!(src.source, Some(biome::Source::Map { .. } | biome::Source::Planet { .. }));
    let [cx, cz] = cell;
    let c = biome::CELL;
    // checked: the cell comes from the camera, but a huge camera position must not wrap
    let (Some(bx), Some(bz)) = (cx.checked_mul(c), cz.checked_mul(c)) else { return Vec::new() };
    let (Some(mx), Some(mz)) = (bx.checked_add(c / 2), bz.checked_add(c / 2)) else { return Vec::new() };
    // the cell's biome is the one at its middle, as for trees (`shared::place_cell`)
    let mid_h = src.height(mx, mz).unwrap_or(terrain::SEA + 40);
    let cell_biome = if generated { src.at(mx, mz, mid_h) } else { src.painted(mx, mz) };
    let Some(cell_biome) = cell_biome else { return Vec::new() };
    let cell_key = (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    let mut out = Vec::new();
    for (name, density) in &biome::table().get(cell_biome).cover {
        let Some(species) = shared::species(name) else { continue };
        // the chance per sub-cell: the density is per m², and a sub-cell is a quarter of a m²
        let chance = (density * SUB_CELL_M * SUB_CELL_M).clamp(0.0, 1.0);
        let salt = hash(seed ^ SALT ^ cell_key ^ (species as u64).wrapping_mul(0x5851_F42D_4C95_7F2D));
        for (x_m, z_m, pseed) in place(salt, c as f32 * BLOCK_M, SUB_CELL_M, chance, species) {
            // metres from the cell's corner, in blocks; `x_m` is never negative
            let x = bx.saturating_add((x_m / BLOCK_M) as i32);
            let z = bz.saturating_add((z_m / BLOCK_M) as i32);
            if src.source.as_ref().is_some_and(|s| s.in_place(x, z) || s.in_settlement(x, z)) || biome::in_fresh_water(src, x, z) {
                continue;
            }
            let column = src.at(x, z, src.height(x, z).unwrap_or(terrain::SEA));
            let Some(y) = column.and_then(|b| root(x, z, b)) else { continue };
            out.push(Placed { cell, species, root: [x, y, z], variant: pseed % shared::VARIANTS, turn: ((pseed >> 20) % 4) as u8 });
        }
    }
    out
}

/// The root of a cover plant in column `(x, z)` of `biome`: the natural ground's block above,
/// unless the block there is water (cover never grows in water). The same scan as trees
/// (`plants::top_root`), with the same blocks.
fn ground(w: &WorldClient, x: i32, z: i32, biome: biome::BiomeId) -> Option<i32> {
    let y = shared::natural_root(
        &|c| w.view.get(c),
        &|c| w.view.may_hold(c),
        &|b| w.is_liquid(b),
        &|b| w.block_name(b).to_string(),
        w.view.confirmed.bounds,
        [x, z],
        biome,
    )?;
    (!w.is_liquid(w.view.get([x, y, z]))).then_some(y)
}

/// Every frame in a world: work out which cells are in range, place the cover in a few of them,
/// and drop the cells out of range.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut cover: ResMut<Cover>,
    w: Res<WorldClient>,
    time: Res<Time>,
    cams: Query<&Transform, With<crate::WorldCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<FoliageMats>,
    detail: Option<Res<Detail>>,
    mut commands: Commands,
) {
    let cover = &mut *cover;
    let lods = foliage::lods(detail.as_deref());
    // a new world (or new biomes, or a new foliage level): clear everything
    let here = (w.active() && w.ready).then(|| w.world.clone());
    if cover.world != here || cover.biomes.as_ref() != Some(&w.biomes) || cover.lods != Some(lods) {
        cover.lods = Some(lods);
        for (_, list) in cover.shown.drain() {
            for (e, _) in list {
                commands.entity(e).try_despawn();
            }
        }
        cover.count = 0;
        cover.empty.clear();
        cover.recheck.clear();
        cover.todo.clear();
        cover.centre = None;
        cover.full = None;
        cover.world = here;
        cover.biomes = Some(w.biomes.clone());
    }
    let src = &w.biomes;
    let Some(seed) = shared::placement_seed(src, &w.world) else { return };
    if cover.world.is_none() {
        return;
    }
    let Ok(cam) = cams.single() else { return };
    let size = w.block_size();
    let me = cam.translation / size;
    let cell_m = biome::CELL as f32 * size;
    let centre = [(me.x / biome::CELL as f32).floor() as i32, (me.z / biome::CELL as f32).floor() as i32];
    // the cells in range, nearest first, whenever you cross into a new cell
    if cover.centre != Some(centre) {
        cover.centre = Some(centre);
        let cells = cells_in_reach(centre, cell_m, lods.cover_m);
        let keep: HashSet<[i32; 2]> = cells.iter().copied().collect();
        let mut gone = 0;
        cover.shown.retain(|c, list| {
            let k = keep.contains(c);
            if !k {
                for (e, _) in list.iter() {
                    commands.entity(*e).try_despawn();
                }
                gone += list.len();
            }
            k
        });
        cover.count -= gone;
        cover.empty.retain(|c, _| keep.contains(c));
        cover.full = None;
        cover.todo = cells;
    }
    let now = time.elapsed_secs();
    // one budget of root scans a frame: rechecks take at most half, the looks get the rest
    let mut roots_left = ROOTS_PER_FRAME;
    let mut recheck_left = ROOTS_PER_FRAME / 2;
    // the ground under cover already shown: blocks change (an edit, a build, a regrow)
    if cover.recheck.is_empty() {
        cover.recheck = cover.shown.keys().copied().collect();
    }
    while recheck_left > 0 {
        let Some(c) = cover.recheck.pop() else { break };
        let Some(list) = cover.shown.get(&c) else { continue };
        let want: Vec<Placed> = list.iter().map(|(_, p)| *p).collect();
        let roots = std::cell::Cell::new(0usize);
        let now_there = cover_in_cell(src, seed, c, &|x, z, b| {
            roots.set(roots.get() + 1);
            ground(&w, x, z, b)
        });
        let used = roots.get();
        recheck_left = recheck_left.saturating_sub(used);
        roots_left = roots_left.saturating_sub(used);
        if now_there == want {
            continue;
        }
        let Some(list) = cover.shown.remove(&c) else { continue };
        for (e, _) in &list {
            commands.entity(*e).try_despawn();
        }
        cover.count -= list.len();
    }
    let todo = std::mem::take(&mut cover.todo);
    let mut looked = 0;
    for c in &todo {
        if looked >= LOOKS_PER_FRAME || roots_left == 0 || cover.count >= lods.cover_max {
            break;
        }
        if cover.shown.contains_key(c) {
            continue;
        }
        // a cell looked at and found bare is looked at again only once its ground may be loaded
        if let Some(retry) = cover.empty.get(c) {
            match retry {
                None => continue,
                Some(t) if now - t < RETRY_S => continue,
                Some(_) => {}
            }
        }
        // a cell refused for room is not read again until its plants fit (the count only falls)
        if cover.full.is_some_and(|(full_c, need)| full_c == *c && !fits(cover.count, need, lods.cover_max)) {
            break;
        }
        looked += 1;
        cover.full = None;
        let missing = std::cell::Cell::new(false);
        let roots = std::cell::Cell::new(0usize);
        let found = cover_in_cell(src, seed, *c, &|x, z, b| {
            roots.set(roots.get() + 1);
            let y = ground(&w, x, z, b);
            if y.is_none() {
                missing.set(true);
            }
            y
        });
        roots_left = roots_left.saturating_sub(roots.get());
        if found.is_empty() {
            cover.empty.insert(*c, missing.get().then_some(now));
            continue;
        }
        if !fits(cover.count, found.len(), lods.cover_max) {
            cover.full = Some((*c, found.len()));
            break;
        }
        let mut ents = Vec::with_capacity(found.len());
        for p in &found {
            let (ms, mg) = cover
                .meshes
                .entry((p.species as u8, p.variant))
                .or_insert_with(|| {
                    let (solid, glow) = mesh(&shared::grow(p), VOXEL_M);
                    (solid.map(|m| meshes.add(m)), glow.map(|m| meshes.add(m)))
                })
                .clone();
            let [x, y, z] = p.root;
            let at = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5) * size;
            let rot = Quat::from_rotation_y(p.turn as f32 * std::f32::consts::FRAC_PI_2);
            // (a tuft's 91 quads would cost every cascade for a shadow too small to see: no caster)
            let e = spawn_voxels(&mut commands, at, rot, (ms, mg), &mats, fade_range(lods.cover_m), false, "cover");
            ents.push((e, *p));
        }
        cover.count += ents.len();
        cover.shown.insert(*c, ents);
    }
    cover.todo = todo;
}

pub struct CoverPlugin;

impl Plugin for CoverPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FoliagePlugin>() {
            app.add_plugins(FoliagePlugin);
        }
        app.init_resource::<Cover>().add_systems(Update, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A painted meadow over the first cells: the plain test ground (no generated map).
    fn meadow() -> biome::Lookup {
        let id = biome::table().id("meadow").expect("meadow");
        biome::Lookup { source: None, paint: vec![([-8, -8], [16, 16], id)] }
    }

    fn flat(_: i32, _: i32, _: biome::BiomeId) -> Option<i32> {
        Some(10)
    }

    #[test]
    fn cover_placement_is_deterministic() {
        let src = meadow();
        let mut total = 0;
        for cx in -4..4 {
            for cz in -4..4 {
                let a = cover_in_cell(&src, 7, [cx, cz], &flat);
                let b = cover_in_cell(&src, 7, [cx, cz], &flat);
                assert_eq!(a, b, "cell {cx},{cz}");
                total += a.len();
            }
        }
        assert!(total > 0, "a meadow grows cover");
        // another seed scatters other tufts: some cell's list differs
        let differs = (-4..4).flat_map(|cx| (-4..4).map(move |cz| (cx, cz))).any(|(cx, cz)| cover_in_cell(&src, 8, [cx, cz], &flat) != cover_in_cell(&src, 7, [cx, cz], &flat));
        assert!(differs, "seed 8 places the cover as seed 7 does");
    }

    #[test]
    fn cover_is_rooted_where_the_ground_is() {
        let src = meadow();
        for cx in -4..4 {
            for cz in -4..4 {
                for p in cover_in_cell(&src, 7, [cx, cz], &flat) {
                    assert_eq!(p.root[1], 10, "the root is the ground the closure gave");
                    assert_eq!(p.cell, [cx, cz]);
                    assert!(p.turn < 4 && p.variant < shared::VARIANTS);
                    // the root lies in its own 4 m cell
                    assert_eq!(p.root[0].div_euclid(biome::CELL), cx);
                    assert_eq!(p.root[2].div_euclid(biome::CELL), cz);
                }
            }
        }
    }

    #[test]
    fn cover_never_grows_on_water() {
        let src = meadow();
        // water over every column: no ground to root on, so nothing grows
        let wet = |_: i32, _: i32, _: biome::BiomeId| -> Option<i32> { None };
        for cx in -4..4 {
            for cz in -4..4 {
                assert!(cover_in_cell(&src, 7, [cx, cz], &wet).is_empty());
            }
        }
    }

    #[test]
    fn cover_respects_the_cap() {
        // the rule itself: the last plant that fits, and not one more
        assert!(fits(0, MAX_PLANTS, MAX_PLANTS));
        assert!(fits(MAX_PLANTS - 3, 3, MAX_PLANTS));
        assert!(!fits(MAX_PLANTS - 2, 3, MAX_PLANTS));
        assert!(!fits(usize::MAX, 1, MAX_PLANTS));
        let cells = cells_in_reach([0, 0], biome::CELL as f32 * 0.25, COVER_M);
        assert!(cells.len() <= 120, "{}", cells.len());
        assert_eq!(cells[0], [0, 0], "the nearest cell first");
        // a full meadow's cover in range fits the shown cap, so the outer cells are not left bare
        let src = meadow();
        let total: usize = cells.iter().map(|c| cover_in_cell(&src, 7, *c, &flat).len()).sum();
        assert!(total <= MAX_PLANTS, "{total} plants in range, cap {MAX_PLANTS}");
    }

    #[test]
    fn a_dense_biome_hits_the_cap() {
        // a jungle's fern and grass (`data/biomes.json`) are over the cap in 24 m, so `update`
        // stops showing new cells before the reach is full, and never goes over
        let id = biome::table().id("jungle").expect("jungle");
        let src = biome::Lookup { source: None, paint: vec![([-8, -8], [16, 16], id)] };
        let cells = cells_in_reach([0, 0], biome::CELL as f32 * 0.25, COVER_M);
        let in_reach: usize = cells.iter().map(|c| cover_in_cell(&src, 7, *c, &flat).len()).sum();
        assert!(in_reach > MAX_PLANTS, "{in_reach} plants in reach");
        // the same rule `update` applies, cell by cell, nearest first
        let mut shown = 0;
        let mut refused = 0;
        for c in &cells {
            let found = cover_in_cell(&src, 7, *c, &flat).len();
            if found == 0 {
                continue;
            }
            if fits(shown, found, MAX_PLANTS) {
                shown += found;
            } else {
                refused += 1;
            }
        }
        assert!(shown <= MAX_PLANTS, "{shown} shown, cap {MAX_PLANTS}");
        assert!(refused > 0, "some cells wait for room");
    }

    #[test]
    fn a_biome_without_cover_grows_none() {
        let id = biome::table().id("tundra").expect("tundra");
        let src = biome::Lookup { source: None, paint: vec![([-8, -8], [16, 16], id)] };
        assert!(biome::table().get(id).cover.is_empty());
        for cx in -4..4 {
            for cz in -4..4 {
                assert!(cover_in_cell(&src, 7, [cx, cz], &flat).is_empty());
            }
        }
    }

    /// Every level's tufts have faded out before their cell can leave the reach (a cell's
    /// diagonal inside it), and each reach holds the plants its cap allows.
    #[test]
    fn a_tuft_has_faded_before_its_cell_can_drop() {
        let diagonal = biome::CELL as f32 * 0.25 * std::f32::consts::SQRT_2;
        for level in 0..=crate::detail::FOLIAGE_MAX {
            let l = Lods::for_level(level);
            let r = fade_range(l.cover_m);
            assert!(0.0 < r.end_margin.start && r.end_margin.start < r.end_margin.end, "level {level}: {:?}", r.end_margin);
            assert!(r.end_margin.end <= l.cover_m - diagonal, "level {level}: {:?} vs reach {}", r.end_margin, l.cover_m);
        }
    }
}
