//! Wildlife drawn round you: the ambient animals of `vox_core::wildlife` (`docs/design/procgen.md`,
//! section 5), as small voxel creatures from `vox_art::creature`. Nothing here is sent, stored or
//! hit: where an animal is comes from the planet's seed and time (`vox_core::wildlife::position`),
//! and the client only reads its own loaded blocks for the ground.
//!
//! Only a planet's ground has animals (its biome table lists them). Each 64 m territory cell in
//! reach is looked at once, nearest first, and its animals are spawned; at most
//! [`vox_core::wildlife::MAX_LIVE`] are on screen at a time. Each creature is a root entity with
//! one child per rigid part, so a leg or a wing turns about its pivot by the gait table. A creature
//! turns to face the way it moves. Near you an animal runs off at twice its walking speed and
//! walks back when you leave; that is local and cosmetic, so players need not agree on it.
//!
//! Creatures are built once per species and look (four looks each), so there are at most 24
//! creature meshes however many animals there are.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use vox_art::Rng;
use vox_art::creature::{self, Creature, Gait, Mat, Part, Species};
use vox_art::grow::VOXEL_M;
use vox_core::planet::planet_time;
use vox_core::wildlife::{self, Animal, MAX_LIVE, Spot};
use vox_core::{BLOCK_M, biome, terrain};
use vox_core::world::CHUNK;

use crate::client::WorldClient;

/// Animals are drawn this near, m: a territory cell is in reach when it lies within this distance
/// of the camera's cell (counted cell to cell, as `cover.rs` does). Less in the browser.
#[cfg(not(target_arch = "wasm32"))]
const WILDLIFE_M: f32 = 128.0;
#[cfg(target_arch = "wasm32")]
const WILDLIFE_M: f32 = 64.0;
/// Territory cells looked at (their animals placed and spawned) per frame, at most.
const LOOKS_PER_FRAME: usize = 4;
/// How far above and below the camera the ground under an animal is read, blocks. A planet tile
/// is thousands of blocks tall, and a scan of all of it per animal would cost far more than a
/// frame has; an animal on ground outside this window is not drawn.
const SCAN_UP: i32 = 32;
const SCAN_DOWN: i32 = 512;
/// You flee an animal this near, blocks (10 m).
const FLEE_BLOCKS: f32 = 10.0 / BLOCK_M;
/// An animal's cosmetic run from its home stops at this far, blocks (16 m).
const FLEE_MAX: f32 = 64.0;
/// Salt for the look hash, so it is not the placement's hashes (`vox_core::wildlife`).
const SALT: u64 = 0x0D0D_E1F3_A110_FA70;

/// A 64-bit hash of `x` (one step of `vox_art`'s SplitMix generator), as `cover.rs` uses.
fn hash(x: u64) -> u64 {
    Rng::new(x).next_u64()
}

/// A walker's speed, blocks a second: the table `vox_core::wildlife` walks by (its copy is
/// private to that module, so it is repeated here for the run).
fn walk_bps(kind: Species) -> f32 {
    match kind {
        Species::Rabbit => 8.0,
        Species::Deer | Species::Goat => 6.0,
        Species::Fish => 4.0,
        Species::Crab | Species::Bird => 2.0,
    }
}

/// Milliseconds a gait step lasts: a wing beats faster than a leg swings.
fn stride_ms(kind: Species) -> i64 {
    match kind {
        Species::Bird => 90,
        _ => 150,
    }
}

/// The creature's look: 0 to 3, by the animal's own hash, so animals of a kind differ a little.
fn look(a: &Animal) -> u8 {
    let cell = (a.cell[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (a.cell[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (hash(a.seed ^ SALT ^ cell ^ u64::from(a.index).wrapping_mul(0x2545_F491_4F6C_DD1D)) % 4) as u8
}

/// A creature's parts as drawn: each part's mesh (`None` for an empty one), its gait and pivot.
type PartMeshes = Vec<(Option<Handle<Mesh>>, Gait, [i32; 3])>;

/// The creature a (species, look) pair is drawn as. The look is the seed, so the same pair always
/// grows the same parts.
fn creature_of(kind: Species, look: u8) -> Creature {
    kind.grow(kind as u64 * 4 + u64::from(look))
}

/// A creature part's colours (sRGB), by material. The renderer picks them; nothing outside is copied.
fn colour(m: Mat) -> [u8; 3] {
    match m {
        Mat::Fur => [150, 118, 88],
        Mat::FurLight => [206, 186, 160],
        Mat::FurDark => [96, 76, 58],
        Mat::Hide => [140, 96, 62],
        Mat::HideLight => [198, 166, 126],
        Mat::Antler => [196, 184, 160],
        Mat::Horn => [218, 208, 186],
        Mat::Hoof => [54, 46, 42],
        Mat::Feather => [96, 88, 80],
        Mat::FeatherLight => [226, 220, 210],
        Mat::Beak => [232, 170, 60],
        Mat::Scale => [96, 130, 150],
        Mat::ScaleLight => [200, 214, 220],
        Mat::Fin => [120, 160, 190],
        Mat::Shell => [196, 70, 50],
        Mat::ShellDark => [140, 50, 40],
        Mat::Eye => [24, 22, 24],
        Mat::Nose => [40, 30, 30],
    }
}

/// One part's mesh: one quad per face that no voxel of the same part covers, coloured per voxel
/// (a slight shade by a hash, as `plants::mesh` does). Positions are metres from the pivot, so the
/// part turns about it. `None` for a part with no voxels.
fn part_mesh(part: &Part) -> Option<Mesh> {
    const DIRS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    let corners = |d: [i32; 3]| -> [[f32; 3]; 4] {
        match d {
            [1, 0, 0] => [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
            [-1, 0, 0] => [[0., 0., 0.], [0., 0., 1.], [0., 1., 1.], [0., 1., 0.]],
            [0, 1, 0] => [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]],
            [0, -1, 0] => [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
            [0, 0, 1] => [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
            _ => [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]],
        }
    };
    let (mut pos, mut nrm, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (v, m) in &part.voxels {
        let h = (v[0] as i64 as u64).wrapping_mul(73_856_093) ^ (v[1] as i64 as u64).wrapping_mul(19_349_663) ^ (v[2] as i64 as u64).wrapping_mul(83_492_791);
        let shade = 0.92 + 0.16 * ((h >> 7) & 255) as f32 / 255.0;
        let c = colour(*m);
        let l = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
        let rgba = [l.red * shade, l.green * shade, l.blue * shade, 1.0];
        for d in DIRS {
            if part.voxels.contains_key(&[v[0] + d[0], v[1] + d[1], v[2] + d[2]]) {
                continue;
            }
            let base = pos.len() as u32;
            for k in corners(d) {
                let p = [0, 1, 2].map(|a| (v[a] as f32 + k[a] - part.pivot[a] as f32) * VOXEL_M);
                pos.push(p);
                nrm.push([d[0] as f32, d[1] as f32, d[2] as f32]);
                col.push(rgba);
            }
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    (!idx.is_empty()).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx))
    })
}

/// A part's pose at gait `step`: a leg turns about the side axis (forward and back), a wing about
/// the long axis (up and down), a fin or tail about the vertical axis (side to side).
fn pose(gait: Gait, step: u32) -> Quat {
    let rad = (creature::swing_deg(gait, step) as f32).to_radians();
    match gait {
        Gait::Still => Quat::IDENTITY,
        Gait::Leg(_) => Quat::from_rotation_z(rad),
        Gait::Flap(_) => Quat::from_rotation_x(rad),
        Gait::Sway(_) => Quat::from_rotation_y(rad),
    }
}

/// The ground of column `column` between `lo` and `hi` (blocks): the top of its first solid
/// block going down, and the surface of the water above it if there is water. `None` where no
/// solid block is held in the window (not loaded, or nothing but air). Chunks that hold nothing
/// are passed a whole chunk at a time, as `plants::top_root` does.
fn surface(get: impl Fn([i32; 3]) -> u16, held: impl Fn([i32; 3]) -> bool, liquid: impl Fn(u16) -> bool, column: [i32; 2], lo: i32, hi: i32) -> Option<Spot> {
    let [x, z] = column;
    let mut y = hi;
    let mut water = None;
    while y >= lo {
        let c = [x, y, z];
        if !held(c) {
            y = y.div_euclid(CHUNK) * CHUNK - 1;
            continue;
        }
        let b = get(c);
        if b == 0 {
            y -= 1;
            continue;
        }
        if liquid(b) {
            // the first liquid going down is the surface
            water.get_or_insert(y + 1);
            y -= 1;
            continue;
        }
        return Some(Spot { top: y + 1, water });
    }
    None
}

/// The 64 m territory cells within `WILDLIFE_M` of cell `centre`, nearest first (`i² + j²` in cells).
fn cells_in_reach(centre: [i32; 2], cell_m: f32) -> Vec<[i32; 2]> {
    let reach = (WILDLIFE_M / cell_m).ceil() as i32;
    let mut offsets = Vec::new();
    for i in -reach..=reach {
        for j in -reach..=reach {
            if (i * i + j * j) as f32 * cell_m * cell_m <= WILDLIFE_M * WILDLIFE_M {
                offsets.push([i, j]);
            }
        }
    }
    offsets.sort_by_key(|o| o[0] * o[0] + o[1] * o[1]);
    offsets.into_iter().map(|o| [centre[0].saturating_add(o[0]), centre[1].saturating_add(o[1])]).collect()
}

/// The animals of territory cell `cell`: the biome at the cell's middle decides them, as the
/// cover's biome does (`cover.rs`). A planet's `wildlife_permille` of 0 gives none.
fn cell_animals(src: &biome::Lookup, seed: u64, cell: [i32; 2], permille: u32) -> Vec<Animal> {
    let c = wildlife::CELL;
    let [cx, cz] = cell;
    let (Some(bx), Some(bz)) = (cx.checked_mul(c), cz.checked_mul(c)) else { return Vec::new() };
    let (Some(mx), Some(mz)) = (bx.checked_add(c / 2), bz.checked_add(c / 2)) else { return Vec::new() };
    let mid_h = src.height(mx, mz).unwrap_or(terrain::SEA + 40);
    let Some(b) = src.at(mx, mz, mid_h) else { return Vec::new() };
    wildlife::animals_in_cell(seed, cell, b, permille)
}

/// How far an animal has run from its home, blocks, after one frame. Near you it runs directly
/// away at twice its walking speed (`run`); away from you it walks back at `walk`. Never past the
/// home, and never farther than [`FLEE_MAX`].
fn flee_step(flee: [f32; 2], from_you: [f32; 2], near: bool, run: f32, walk: f32, dt: f32) -> [f32; 2] {
    let len = flee[0].hypot(flee[1]);
    if near {
        let n = from_you[0].hypot(from_you[1]);
        let dir = if n > 1e-3 { [from_you[0] / n, from_you[1] / n] } else { [1.0, 0.0] };
        let (x, z) = (flee[0] + dir[0] * run * dt, flee[1] + dir[1] * run * dt);
        let l = x.hypot(z);
        if l > FLEE_MAX { [x * FLEE_MAX / l, z * FLEE_MAX / l] } else { [x, z] }
    } else {
        let step = walk * dt;
        if len <= step {
            [0.0; 2]
        } else {
            let k = (len - step) / len;
            [flee[0] * k, flee[1] * k]
        }
    }
}

/// Where a running animal is, from its home `b` and its run: over the ground it reaches. A bird
/// keeps its height. A fish needs water deep enough over the new column; a land animal or a crab
/// needs dry ground. `None` where it cannot go (the run is then dropped, not the animal).
fn displaced(kind: Species, b: [f32; 3], run: [f32; 2], ground: &impl Fn(i32, i32) -> Option<Spot>) -> Option<[f32; 3]> {
    let (x, z) = (b[0] + run[0], b[2] + run[1]);
    let s = ground(x.floor() as i32, z.floor() as i32)?;
    match kind {
        Species::Bird => Some([x, b[1], z]),
        Species::Fish => {
            let w = s.water? as f32;
            (b[1] > s.top as f32 && b[1] < w).then_some([x, b[1], z])
        }
        _ => s.water.is_none().then_some([x, s.top as f32, z]),
    }
}

/// One animal on screen: its root entity, its parts' entities and their gaits, and how it has
/// moved (its run, where it was last frame, and the way it faces).
struct Live {
    root: Entity,
    parts: Vec<(Entity, Gait)>,
    animal: Animal,
    /// its place in the animal's flock (0 for the animal itself; a bird has followers)
    member: usize,
    run: [f32; 2],
    last: Option<[f32; 3]>,
    yaw: f32,
}

/// The animals round you, their shared meshes, and the cells they belong to.
#[derive(Resource, Default)]
pub struct Wildlife {
    /// for each world, so a new world starts clean
    world: Option<String>,
    /// the biomes the animals were placed by: painting starts them over
    biomes: Option<biome::Lookup>,
    solid: Option<Handle<StandardMaterial>>,
    /// (species, look) -> each part's mesh, its gait and its pivot in voxels, built once
    meshes: HashMap<(u8, u8), PartMeshes>,
    /// cell -> its animals on screen (none for a cell with none, so it is not looked at again)
    shown: HashMap<[i32; 2], Vec<Live>>,
    /// animals on screen, all cells together (at most [`MAX_LIVE`])
    count: usize,
    /// the camera's cell when the cells in reach were last worked out
    centre: Option<[i32; 2]>,
    /// cells in reach not yet looked at, nearest first
    todo: Vec<[i32; 2]>,
}

/// Every frame in a world: work out which territory cells are in reach, spawn the animals of a
/// few of them, move every animal on screen, and drop the cells out of reach.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut wild: ResMut<Wildlife>,
    w: Res<WorldClient>,
    time: Res<Time>,
    cams: Query<&Transform, With<crate::WorldCamera>>,
    mut shapes: Query<&mut Transform, Without<crate::WorldCamera>>,
    mut vis: Query<&mut Visibility>,
    mut assets: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let wild = &mut *wild;
    // a new world (or new biomes): clear everything
    let here = (w.active() && w.ready).then(|| w.world.clone());
    if wild.world != here || wild.biomes.as_ref() != Some(&w.biomes) {
        for (_, list) in wild.shown.drain() {
            for live in list {
                commands.entity(live.root).try_despawn();
            }
        }
        wild.count = 0;
        wild.centre = None;
        wild.todo.clear();
        wild.world = here;
        wild.biomes = Some(w.biomes.clone());
    }
    let src = &w.biomes;
    // animals live on a planet's ground only (its biome table names them)
    let Some(biome::Source::Planet { planet, .. }) = &src.source else { return };
    if wild.world.is_none() {
        return;
    }
    let Some(seed) = vox_core::plants::placement_seed(src, &w.world) else { return };
    let Ok(cam) = cams.single() else { return };
    let size = w.block_size();
    let me = cam.translation / size;
    let permille = u32::from(planet.params.wildlife_permille);
    let t_ms = (planet_time(&planet.params, crate::outdoors::wall_unix_s()) * 1000.0).floor() as i64;
    let solid = wild.solid.get_or_insert_with(|| mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.2, ..default() })).clone();

    // the cells in reach, nearest first, whenever you cross into a new cell
    let cell_m = wildlife::CELL as f32 * size;
    let centre = [(me.x / wildlife::CELL as f32).floor() as i32, (me.z / wildlife::CELL as f32).floor() as i32];
    if wild.centre != Some(centre) {
        wild.centre = Some(centre);
        let cells = cells_in_reach(centre, cell_m);
        let keep: HashSet<[i32; 2]> = cells.iter().copied().collect();
        let mut gone = 0;
        wild.shown.retain(|c, list| {
            let k = keep.contains(c);
            if !k {
                for live in list.iter() {
                    commands.entity(live.root).try_despawn();
                }
                gone += list.len();
            }
            k
        });
        wild.count -= gone;
        wild.todo = cells;
    }

    // spawn the animals of the next few cells; a cell that does not fit under the cap waits
    let todo = std::mem::take(&mut wild.todo);
    let mut waiting = Vec::new();
    let mut looked = 0;
    for c in todo {
        if wild.shown.contains_key(&c) {
            continue;
        }
        if looked >= LOOKS_PER_FRAME {
            waiting.push(c);
            continue;
        }
        looked += 1;
        let found = cell_animals(src, seed, c, permille);
        // a bird's flock is drawn whole: every member counts against the cap
        let drawn: usize = found.iter().map(wildlife::flock_size).sum();
        if wild.count.saturating_add(drawn) > MAX_LIVE {
            waiting.push(c);
            continue;
        }
        let mut lives = Vec::with_capacity(drawn);
        for a in found {
            let key = (a.kind as u8, look(&a));
            let parts = wild
                .meshes
                .entry(key)
                .or_insert_with(|| {
                    let grown = creature_of(a.kind, key.1);
                    grown.parts.iter().map(|p| (part_mesh(p).map(|m| assets.add(m)), p.gait, p.pivot)).collect()
                })
                .clone();
            for member in 0..wildlife::flock_size(&a) {
                let mut kids = Vec::with_capacity(parts.len());
                let root = commands
                    .spawn((Transform::default(), Visibility::Hidden, Name::new("wildlife")))
                    .with_children(|parent| {
                        for (mesh, gait, pivot) in &parts {
                            let Some(m) = mesh else { continue };
                            let at = Vec3::from_array(pivot.map(|v| v as f32 * VOXEL_M));
                            let e = parent.spawn((Mesh3d(m.clone()), MeshMaterial3d(solid.clone()), Transform::from_translation(at), crate::NoBevel)).id();
                            kids.push((e, *gait));
                        }
                    })
                    .id();
                lives.push(Live { root, parts: kids, animal: a, member, run: [0.0; 2], last: None, yaw: 0.0 });
            }
        }
        wild.count += lives.len();
        wild.shown.insert(c, lives);
    }
    wild.todo = waiting;

    // the ground each animal reads: a window round the camera's height, and each column once a frame
    let bounds = w.view.confirmed.bounds;
    let cam_y = me.y.floor() as i32;
    let hi = cam_y.saturating_add(SCAN_UP).min(bounds.hi[1].saturating_sub(1));
    let lo = cam_y.saturating_sub(SCAN_DOWN).max(bounds.lo[1].saturating_add(1));
    let cache: RefCell<HashMap<[i32; 2], Option<Spot>>> = RefCell::new(HashMap::new());
    let ground = |x: i32, z: i32| {
        *cache.borrow_mut().entry([x, z]).or_insert_with(|| surface(|c| w.view.get(c), |c| w.view.may_hold(c), |b| w.is_liquid(b), [x, z], lo, hi))
    };
    let dt = time.delta_secs();
    let player = [me.x, me.z];
    for list in wild.shown.values_mut() {
        for live in list.iter_mut() {
            let a = live.animal;
            let Some(home) = wildlife::position_member(&a, live.member, t_ms, ground) else {
                live.run = [0.0; 2];
                live.last = None;
                if let Ok(mut v) = vis.get_mut(live.root) {
                    *v = Visibility::Hidden;
                }
                continue;
            };
            let from = [home[0] - player[0], home[2] - player[1]];
            let near = from[0].hypot(from[1]) < FLEE_BLOCKS;
            let walk = walk_bps(a.kind);
            live.run = flee_step(live.run, from, near, 2.0 * walk, walk, dt);
            let at = match displaced(a.kind, home, live.run, &ground) {
                Some(p) => p,
                None => {
                    live.run = [0.0; 2];
                    home
                }
            };
            // moving: it faces the way it went, and its parts swing; resting, it stands still
            let moving = live.last.is_some_and(|p| (at[0] - p[0]).hypot(at[2] - p[2]) > 1e-4);
            if let (true, Some(p)) = (moving, live.last) {
                let (dx, dz) = (at[0] - p[0], at[2] - p[2]);
                live.yaw = (-dz).atan2(dx);
            }
            if let Ok(mut t) = shapes.get_mut(live.root) {
                t.translation = Vec3::from_array(at) * size;
                t.rotation = Quat::from_rotation_y(live.yaw);
            }
            if let Ok(mut v) = vis.get_mut(live.root) {
                *v = Visibility::Visible;
            }
            let step = (t_ms.div_euclid(stride_ms(a.kind)).rem_euclid(8)) as u32;
            for (e, gait) in &live.parts {
                if let Ok(mut t) = shapes.get_mut(*e) {
                    t.rotation = if moving { pose(*gait, step) } else { Quat::IDENTITY };
                }
            }
            live.last = Some(at);
        }
    }
}

pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wildlife>().add_systems(Update, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A column of solid ground to `top`, with water to `surface` over it.
    fn lake(top: i32, surface: i32) -> impl Fn([i32; 3]) -> u16 {
        move |c: [i32; 3]| {
            if c[1] < top {
                3 // stone
            } else if c[1] < surface {
                9 // water
            } else {
                0
            }
        }
    }

    #[test]
    fn a_surface_reads_the_water_over_the_ground() {
        let get = lake(10, 14);
        let s = surface(&get, |_| true, |b| b == 9, [0, 0], -100, 40);
        assert_eq!(s, Some(Spot { top: 10, water: Some(14) }));
    }

    #[test]
    fn dry_ground_has_no_water_and_air_has_no_ground() {
        let dry = |c: [i32; 3]| if c[1] < 10 { 3 } else { 0 };
        assert_eq!(surface(dry, |_| true, |b| b == 9, [0, 0], -100, 40), Some(Spot { top: 10, water: None }));
        // nothing held in the window: no ground
        assert_eq!(surface(|_| 0, |_| false, |_| false, [0, 0], -100, 40), None);
        // held but all air: no ground either
        assert_eq!(surface(|_| 0, |_| true, |_| false, [0, 0], -100, 40), None);
    }

    #[test]
    fn the_cells_in_reach_are_round_and_nearest_first() {
        let cells = cells_in_reach([0, 0], wildlife::CELL as f32 * BLOCK_M);
        assert_eq!(cells[0], [0, 0], "the nearest cell first");
        // 128 m is two cells of 64 m: the far ring is in reach, the corners of the square are not
        assert!(cells.contains(&[2, 0]));
        assert!(!cells.contains(&[2, 2]));
        let dists: Vec<i32> = cells.iter().map(|c| c[0] * c[0] + c[1] * c[1]).collect();
        assert!(dists.windows(2).all(|w| w[0] <= w[1]), "nearest first");
    }

    #[test]
    fn wildlife_needs_wildlife_permille() {
        let meadow = biome::Lookup { source: None, paint: vec![([-64, -64], [128, 128], biome::table().id("meadow").expect("meadow"))] };
        let cells: Vec<[i32; 2]> = (-4..4).flat_map(|i| (-4..4).map(move |j| [i, j])).collect();
        assert!(cells.iter().all(|c| cell_animals(&meadow, 7, *c, 0).is_empty()));
        assert!(cells.iter().any(|c| !cell_animals(&meadow, 7, *c, 1000).is_empty()), "a meadow has animals at full permille");
    }

    #[test]
    fn every_part_of_every_species_is_built_about_its_pivot() {
        for kind in Species::ALL {
            let grown = creature_of(kind, 0);
            assert!(!grown.parts.is_empty());
            assert!(grown.parts.iter().filter_map(part_mesh).count() > 0, "{kind:?} draws a part");
        }
        // one voxel at its pivot: the mesh is the voxel's own box, its corners at 0 and one voxel
        let mut one = Part { voxels: Default::default(), pivot: [4, 0, 4], gait: Gait::Still };
        one.voxels.insert([4, 0, 4], Mat::Fur);
        let mesh = part_mesh(&one).expect("a voxel draws");
        let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).expect("positions").as_float3().expect("float3");
        for p in pos {
            for a in p {
                assert!(a.abs() < 1e-6 || (a - VOXEL_M).abs() < 1e-6, "{a}");
            }
        }
    }

    #[test]
    fn a_run_grows_near_you_and_walks_back_when_you_leave() {
        let (run, walk) = (16.0, 8.0);
        let away = [3.0, 0.0];
        let grown = flee_step([0.0; 2], away, true, run, walk, 0.5);
        assert!(grown[0] > 0.0 && grown[1].abs() < 1e-6, "runs directly away: {grown:?}");
        // far from you it walks back, and stops at home rather than past it
        let back = flee_step(grown, away, false, run, walk, 0.1);
        assert!(back[0].hypot(back[1]) < grown[0].hypot(grown[1]));
        assert_eq!(flee_step(grown, away, false, run, walk, 100.0), [0.0; 2]);
        // never farther than the cap
        let mut far = [0.0; 2];
        for _ in 0..1000 {
            far = flee_step(far, away, true, run, walk, 0.5);
        }
        assert!(far[0].hypot(far[1]) <= FLEE_MAX + 1e-3);
    }

    #[test]
    fn a_fish_does_not_run_onto_dry_land() {
        let dry = |_: i32, _: i32| Some(Spot { top: 10, water: None });
        let b = [0.0, 8.0, 0.0];
        assert_eq!(displaced(Species::Fish, b, [1.0, 0.0], &dry), None);
        let wet = |_: i32, _: i32| Some(Spot { top: 2, water: Some(12) });
        assert_eq!(displaced(Species::Fish, b, [1.0, 0.0], &wet), Some([1.0, 8.0, 0.0]));
    }
}
