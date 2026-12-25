//! Fire on the world's blocks. A chunk with burning cells gets one flame mesh over them: the same
//! crossed quads the fire block is drawn with (`blocks::flame_quads`). A burning cell is a solid
//! block (leaves, logs, planks), so its flame stands on top of it, in the air above, where the
//! whole flame shows; drawn in the cell itself, most of it would be inside the block. The mesh is
//! rebuilt when the chunk's flames change and is kept apart from the chunk's solid mesh, so a fire
//! never remeshes the blocks (`docs/design/block-state.md`, section 5). Burning plants are not
//! drawn here: the client does not yet know which plant a ground cell roots (block-state.md, spike A).
//! Steam is drawn the same way, below: a fire put out in water, and ice or snow that a reaction
//! melts (block-catalogue.md, section 9, step P8.8). The server sends none; the client works it out.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use vox_core::state::{ChunkStates, Kind};
use vox_core::world::{Cell, ChunkKey};

use crate::blocks::{Blocks, MeshData, MeshPart, PartMaterials, Palette, flame_cell, flame_neighbours, insert_part};
use crate::client::WorldClient;
use crate::fire_volume::{FireVolumeMaterial, build_field, field_image, volume_box};
use bevy::light::{NotShadowCaster, NotShadowReceiver};

/// Most chunks' flame meshes rebuilt in a frame; the rest wait for the next.
const REBUILDS_PER_FRAME: usize = 4;

/// The cell of a state index in chunk `key`. `ChunkStates` keys its cells as the chunk's blocks
/// are laid out: y, then z, then x, each 0 to 31 (`vox_core::world::index`).
pub fn cell_of(key: ChunkKey, idx: u16) -> Cell {
    let n = vox_core::CHUNK;
    let i = i32::from(idx);
    let o = key.origin();
    [o[0] + i % n, o[1] + i / (n * n), o[2] + (i / n) % n]
}

/// The burning cells of chunk `key`, in the chunk's own order (so the same fire gives the same list).
pub fn burning_cells(key: ChunkKey, states: &ChunkStates) -> Vec<Cell> {
    states.iter().filter(|&(_, kind, value)| kind == Kind::Burning && value > 0).map(|(idx, _, _)| cell_of(key, idx)).collect()
}

/// The cells the flames of some burning cells are drawn in: the air above each one, unless the
/// cell above is solid (the flame would be inside a block, out of sight). `solid` is the
/// confirmed world's.
pub fn flame_cells(cells: &[Cell], solid: impl Fn(Cell) -> bool) -> Vec<Cell> {
    cells.iter().map(|c| [c[0], c[1] + 1, c[2]]).filter(|above| !solid(*above)).collect()
}

/// How many of its eight neighbours on its level are flame too, for each of some flame cells (from
/// [`flame_cells`]); `has` says whether a cell anywhere holds flame, so a chunk's flames follow the
/// fire next door.
pub fn flame_reach(cells: &[Cell], has: impl Fn(Cell) -> bool) -> Vec<u8> {
    cells.iter().map(|c| flame_neighbours(IVec3::from(*c), |p| has(p.to_array()))).collect()
}

/// The flame mesh over some flame cells (from [`flame_cells`], with their [`flame_reach`]), at
/// `size` world units a block (the palette's), in world positions (as the chunk meshes are). A cell
/// with fire beside it reaches into the next and stands taller (`blocks::flame_cell`).
pub fn flame_mesh(cells: &[Cell], reach: &[u8], size: f32) -> MeshData {
    let mut out = MeshData::default();
    for (c, n) in cells.iter().zip(reach) {
        flame_cell(&mut out, IVec3::from(*c), *n, size);
    }
    out
}

/// Bumped when the fire on screen may have changed: a burning cell changed, a chunk with fire came,
/// or an edit landed (a block set above a flame hides it). `draw_fire` scans the states only after a
/// bump, or a new world, so a world with no change costs nothing per frame.
#[derive(Resource, Default)]
pub struct FireDirty(pub u64);

impl FireDirty {
    /// Says the fire may have changed (see [`FireDirty`]).
    pub fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}

/// How fire is drawn: as a volume a ray is marched through (`fire_volume`), or as the crossed quads
/// of `blocks::flame_cell`, which cost a few quads a block and no marching. The handhelds and the
/// low preset take the quads; `VOX_FIRE=quads` or `VOX_FIRE=volume` chooses.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FireStyle {
    Volume,
    Quads,
}

impl Default for FireStyle {
    fn default() -> Self {
        match std::env::var("VOX_FIRE").as_deref() {
            Ok("quads") => Self::Quads,
            Ok("volume") => Self::Volume,
            // the ray march is GPU-bound: the Deck and the browser keep the crossed quads
            _ if cfg!(target_arch = "wasm32") || crate::detail::is_steam_deck(std::env::var("SteamDeck").ok().as_deref()) => Self::Quads,
            _ => Self::Volume,
        }
    }
}

/// The flame meshes on screen, by chunk: each one's entity and the flame cells it shows.
#[derive(Resource, Default)]
pub struct FireDraw {
    /// the world these are for: a new world drops them all
    world: Option<String>,
    chunks: HashMap<ChunkKey, (Entity, Vec<(Cell, u8)>)>,
    /// the [`FireDirty`] count the last full scan saw (none: scan)
    seen: Option<u64>,
    /// the box every volume is a scaled copy of
    cube: Option<Handle<Mesh>>,
    /// the style the entities on screen were made in: a change drops them all
    style: Option<FireStyle>,
    /// how many chunks the world held at the last scan: with the volume, a chunk that arrives may
    /// hold fire blocks, which no state message announces
    chunk_count: usize,
}

/// Every frame: a flame mesh for each chunk whose burning cells changed, a few a frame, and none
/// for a chunk that has no fire left.
pub fn draw_fire(
    mut fire: ResMut<FireDraw>,
    dirty: Res<FireDirty>,
    w: Res<WorldClient>,
    blocks: Option<Res<Blocks>>,
    mut meshes: ResMut<Assets<Mesh>>,
    style: Res<FireStyle>,
    mut images: ResMut<Assets<Image>>,
    mut volumes: ResMut<Assets<FireVolumeMaterial>>,
    mut commands: Commands,
) {
    let here = (w.active() && w.ready).then(|| w.world.clone());
    if fire.world != here || fire.style != Some(*style) {
        fire.style = Some(*style);
        for (_, (e, _)) in fire.chunks.drain() {
            commands.entity(e).try_despawn();
        }
        fire.world = here;
        fire.seen = None;
    }
    let Some(blocks) = blocks else { return };
    let Some(pal) = blocks.palette.as_ref() else { return };
    if fire.world.is_none() {
        return;
    }
    let confirmed = &w.view.confirmed;
    // a chunk that is no longer held (its states went with it) loses its flames now, every frame
    fire.chunks.retain(|k, (e, _)| {
        let keep = confirmed.states(*k).is_some() || confirmed.chunk(*k).is_some();
        if !keep {
            commands.entity(*e).try_despawn();
        }
        keep
    });
    let held = confirmed.chunk_count();
    let arrived = *style == FireStyle::Volume && fire.chunk_count != held;
    if fire.seen == Some(dirty.0) && !arrived {
        return;
    }
    fire.chunk_count = held;
    let mats = PartMaterials::of(&blocks);
    let mut live = HashSet::new();
    let mut rebuilt = 0;
    // fire blocks placed in the world, by chunk: with the volume they are drawn here, with the
    // burning cells (the mesher leaves their quads out), so the two merge into one fire
    let mut block_cells: HashMap<ChunkKey, Vec<Cell>> = HashMap::new();
    if *style == FireStyle::Volume {
        for k in confirmed.chunk_keys() {
            let Some(chunk) = confirmed.chunk(k) else { continue };
            if !chunk.palette().any(|id| pal.def(id).is_some_and(|d| d.flame)) {
                continue;
            }
            let o = k.origin();
            let n = vox_core::CHUNK;
            let mut found = Vec::new();
            for y in 0..n {
                for z in 0..n {
                    for x in 0..n {
                        if pal.def(chunk.get([x, y, z])).is_some_and(|d| d.flame) {
                            found.push([o[0] + x, o[1] + y, o[2] + z]);
                        }
                    }
                }
            }
            if !found.is_empty() {
                block_cells.insert(k, found);
            }
        }
    }
    let block_at = |c: Cell| block_cells.get(&ChunkKey([c[0].div_euclid(vox_core::CHUNK), c[1].div_euclid(vox_core::CHUNK), c[2].div_euclid(vox_core::CHUNK)])).is_some_and(|v| v.contains(&c));
    let mut keys: Vec<ChunkKey> = confirmed.state_chunks();
    for k in block_cells.keys() {
        if !keys.contains(k) {
            keys.push(*k);
        }
    }
    // a chunk left for the next frame (the budget was spent) keeps the scan due
    let mut deferred = false;
    for k in keys {
        let burning = confirmed.states(k).map(|s| burning_cells(k, s)).unwrap_or_default();
        // the flames are compared, not the burning cells, so a block set above a flame (which
        // hides it) rebuilds the mesh too; a chunk whose flames are all covered has none
        let mut cells = flame_cells(&burning, |c| confirmed.solid(c));
        if let Some(b) = block_cells.get(&k) {
            cells.extend(b.iter().copied());
        }
        if cells.is_empty() {
            continue;
        }
        live.insert(k);
        // a cell's flame follows the fire round it, across chunk edges too: a flame cell is the cell
        // above a burning one, with no block in it
        let has = |c: Cell| (confirmed.state([c[0], c[1] - 1, c[2]], Kind::Burning) > 0 && !confirmed.solid(c)) || block_at(c);
        let reach = flame_reach(&cells, has);
        let shown_now: Vec<(Cell, u8)> = cells.iter().copied().zip(reach.iter().copied()).collect();
        if fire.chunks.get(&k).is_some_and(|(_, shown)| *shown == shown_now) {
            continue;
        }
        if rebuilt == REBUILDS_PER_FRAME {
            deferred = true;
            continue;
        }
        rebuilt += 1;
        let e = if *style == FireStyle::Volume {
            let Some(field) = build_field(&cells, &has) else { continue };
            let cube = fire.cube.get_or_insert_with(|| meshes.add(Cuboid::new(1.0, 1.0, 1.0))).clone();
            let (lo, hi) = volume_box(&field);
            let material = volumes.add(FireVolumeMaterial::new(&field, images.add(field_image(&field)), k.origin(), pal.size, true));
            commands
                .spawn((
                    Name::new(format!("fire volume {:?}", k.0)),
                    Mesh3d(cube),
                    MeshMaterial3d(material),
                    Transform::from_translation((lo + hi) * 0.5 * pal.size).with_scale((hi - lo) * pal.size),
                    NotShadowCaster,
                    NotShadowReceiver,
                    crate::NoBevel,
                ))
                .id()
        } else {
            let mesh = flame_mesh(&cells, &reach, pal.size);
            let mut e = commands.spawn(Name::new(format!("fire {:?}", k.0)));
            insert_part(&mut e, &mats, &mut meshes, MeshPart::Flame, mesh);
            e.id()
        };
        if let Some((old, _)) = fire.chunks.insert(k, (e, shown_now)) {
            commands.entity(old).try_despawn();
        }
    }
    // chunks that no longer hold fire (burnt out, or streamed away)
    fire.chunks.retain(|k, (e, _)| {
        let keep = live.contains(k);
        if !keep {
            commands.entity(*e).try_despawn();
        }
        keep
    });
    if !deferred {
        fire.seen = Some(dirty.0);
    }
}

/// How long a puff of steam is drawn, in seconds.
pub const STEAM_LIFE: f32 = 1.5;
/// Most puffs live at once. An event past that is dropped: a puff that starts a second late is not
/// worth drawing.
pub const STEAM_MAX_LIVE: usize = 64;
/// The `Wet` value at which a burning cell that goes out is drawn as steam: the server's `WET_OUT`
/// (bins/vox-server/src/sim.rs), the wetness at which water puts a fire out (block-catalogue.md,
/// section 9, the fire-out row). Kept in step by hand: the client cannot see the server's crate.
pub const STEAM_WET: u16 = 8;
/// How far a puff rises over its life, in blocks.
const STEAM_RISE: f32 = 2.0;
/// The opacity of a puff when it starts; it fades to nothing over its life.
const STEAM_ALPHA: f32 = 0.55;

/// One puff on screen: its entity, its own material (its opacity fades), where it starts (world
/// units), how far it drifts (blocks, over its life) and when it started (seconds).
struct Puff {
    entity: Entity,
    material: Handle<StandardMaterial>,
    base: Vec3,
    drift: Vec2,
    born: f32,
}

/// The steam events waiting for the next frame (cells), and the puffs on screen.
#[derive(Resource, Default)]
pub struct Steam {
    queue: Vec<Cell>,
    puffs: Vec<Puff>,
}

impl Steam {
    /// A puff for this cell: a fire put out in water, or ice or snow that melted. An event that
    /// would not fit in the queue is dropped (no more than the live cap can start in a frame).
    pub fn note(&mut self, cell: Cell) {
        if self.queue.len() < STEAM_MAX_LIVE {
            self.queue.push(cell);
        }
    }
}

/// The cells where steam starts for these applied state changes (cell, kind, value before, value
/// after): a burning cell that went out while its `Wet` is [`STEAM_WET`] or more. `wet` reads the
/// world as it is after the message, so a wet change in the same message counts. A burn-out on a
/// dry cell is no steam.
pub fn burnt_out_wet(applied: &[(Cell, Kind, u16, u16)], wet: impl Fn(Cell) -> u16) -> Vec<Cell> {
    applied
        .iter()
        .filter(|&&(c, kind, old, new)| kind == Kind::Burning && old > 0 && new == 0 && wet(c) >= STEAM_WET)
        .map(|&(c, _, _, _)| c)
        .collect()
}

/// Whether an applied edit from block `before` to block `after` (their names) melts: ice, dense
/// ice or snow into water or air.
pub fn melts(before: &str, after: &str) -> bool {
    matches!(before, "ice" | "dense_ice" | "snow") && matches!(after, "water" | "air")
}

/// Whether an applied edit by `player` makes steam: a melt that a reaction made. A player who mines
/// ice or snow melts nothing (the block is only taken away), so makes no steam.
pub fn melt_steam(player: u32, before: &str, after: &str) -> bool {
    player == vox_core::wire::REACTION_PLAYER && melts(before, after)
}

/// The name of block `id` (0 is air).
pub fn name_of(pal: &Palette, id: u16) -> &str {
    if id == 0 { "air" } else { pal.def(id).map_or("", |d| d.name.as_str()) }
}

/// How many of `queued` new puffs fit when `live` are on screen.
pub fn steam_room(live: usize, queued: usize) -> usize {
    queued.min(STEAM_MAX_LIVE.saturating_sub(live))
}

/// A hash of a cell (FNV-1a over its coordinates): the same cell always draws the same puff.
pub fn cell_hash(c: Cell) -> u32 {
    c.iter().flat_map(|v| v.to_le_bytes()).fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn steam_colour(alpha: f32) -> Color {
    Color::srgba(0.93, 0.95, 0.97, alpha)
}

/// Three pale quads crossed round the vertical axis, each a square of half a unit (scaled when
/// drawn). The angles come from the cell's hash. Unlit and two-sided, so the material says so.
fn puff_mesh(h: u32) -> MeshData {
    let mut out = MeshData::default();
    let turn = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::FRAC_PI_3;
    for i in 0..3 {
        let a = turn + i as f32 * std::f32::consts::FRAC_PI_3;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let base = out.pos.len() as u32;
        let corners = [(-d, -1.0_f32), (d, -1.0), (d, 1.0), (-d, 1.0)];
        for (k, (p, y)) in corners.into_iter().enumerate() {
            out.pos.push((p + Vec3::Y * y).to_array());
            out.nrm.push([0.0, 1.0, 0.0]);
            out.uv.push([(k == 1 || k == 2) as u8 as f32, (k >= 2) as u8 as f32]);
            out.tan.push([1.0, 0.0, 0.0, 1.0]);
            out.col.push([1.0; 4]);
        }
        out.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    out
}

/// Every frame: the queued steam starts as puffs (as many as the live cap leaves room for). Each
/// puff rises, grows and fades for [`STEAM_LIFE`] seconds, then goes. Nothing is sent or kept.
pub fn draw_steam(
    mut steam: ResMut<Steam>,
    time: Res<Time>,
    blocks: Option<Res<Blocks>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut transforms: Query<&mut Transform>,
    mut commands: Commands,
) {
    // the sizes are the palette's: without it there is no world to draw in, so the queue is dropped
    let Some(size) = blocks.as_deref().and_then(|b| b.palette.as_ref()).map(|p| p.size) else {
        steam.queue.clear();
        return;
    };
    let now = time.elapsed_secs();
    let Steam { queue, puffs } = &mut *steam;
    puffs.retain(|p| {
        let keep = now - p.born < STEAM_LIFE;
        if !keep {
            commands.entity(p.entity).try_despawn();
        }
        keep
    });
    let room = steam_room(puffs.len(), queue.len());
    for cell in queue.drain(..).take(room) {
        let h = cell_hash(cell);
        let base = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 1.0, cell[2] as f32 + 0.5) * size;
        let drift = Vec2::new(((h >> 16) & 0xff) as f32 / 255.0 - 0.5, ((h >> 24) & 0xff) as f32 / 255.0 - 0.5);
        let mesh = puff_mesh(h);
        let bounds = mesh.bounds();
        let material = mats.add(StandardMaterial {
            base_color: steam_colour(STEAM_ALPHA),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let mut e = commands.spawn((
            Mesh3d(meshes.add(mesh.into_gpu_mesh())),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(base).with_scale(Vec3::splat(size * 0.35)),
            crate::NoBevel,
            Name::new(format!("steam {cell:?}")),
        ));
        // (its data lives only on the GPU, so its bounds are given, as the fire's are)
        if let Some(b) = bounds {
            e.insert(b);
        }
        puffs.push(Puff { entity: e.id(), material, base, drift, born: now });
    }
    for p in puffs.iter() {
        let t = ((now - p.born) / STEAM_LIFE).clamp(0.0, 1.0);
        if let Ok(mut tf) = transforms.get_mut(p.entity) {
            tf.translation = p.base + Vec3::new(p.drift.x * t, STEAM_RISE * t, p.drift.y * t) * size;
            tf.scale = Vec3::splat(size * (0.35 + 0.6 * t));
        }
        if let Some(mut m) = mats.get_mut(&p.material) {
            m.base_color = steam_colour(STEAM_ALPHA * (1.0 - t));
        }
    }
}

pub struct FirePlugin;

impl Plugin for FirePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<FireVolumeMaterial>::default()).init_resource::<FireStyle>();
        let volume = *app.world().resource::<FireStyle>() == FireStyle::Volume;
        crate::blocks::FIRE_BLOCKS_AS_VOLUME.store(volume, std::sync::atomic::Ordering::Relaxed);
        app.init_resource::<FireDraw>().init_resource::<FireDirty>().init_resource::<Steam>().add_systems(Update, (draw_fire, draw_steam));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_index_is_its_cell_in_the_chunk() {
        // chunk (1, 0, 0) starts at x = 32; index = (y * 32 + z) * 32 + x
        let key = ChunkKey([1, 0, 0]);
        let idx = ((2 * 32 + 5) * 32 + 3) as u16;
        assert_eq!(cell_of(key, idx), [35, 2, 5]);
        assert_eq!(cell_of(key, 0), [32, 0, 0]);
    }

    #[test]
    fn only_burning_cells_are_listed_in_order() {
        let key = ChunkKey([0, 0, 0]);
        let mut s = ChunkStates::new();
        s.set(40, Kind::Burning, 500).unwrap();
        s.set(7, Kind::Burning, 300).unwrap();
        s.set(9, Kind::Char, 200).unwrap();
        s.set(11, Kind::Burning, 0).unwrap();
        assert_eq!(burning_cells(key, &s), vec![cell_of(key, 7), cell_of(key, 40)]);
        assert!(burning_cells(key, &ChunkStates::new()).is_empty());
    }

    #[test]
    fn each_burning_cell_is_four_flame_quads() {
        let m = mesh_of(&[[0, 0, 0], [3, 1, 2]], 0.25);
        assert_eq!(m.faces(), 8);
        assert!(m.pos.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    /// The flame mesh of some flame cells, each one's reach read from the same cells.
    fn mesh_of(cells: &[Cell], size: f32) -> MeshData {
        let reach = flame_reach(cells, |c| cells.contains(&c));
        flame_mesh(cells, &reach, size)
    }

    fn top_of(m: &MeshData) -> f32 {
        m.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max)
    }

    #[test]
    fn a_lone_flame_is_the_crossed_pair_and_a_flame_with_fire_beside_it_reaches_out() {
        let one = mesh_of(&[[0, 0, 0]], 1.0);
        assert_eq!(one.faces(), 4);
        assert!((top_of(&one) - 1.45).abs() < 1e-5);
        let (lo, hi) = (one.pos.iter().map(|p| p[0]).fold(f32::MAX, f32::min), one.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max));
        assert!((lo - 0.1).abs() < 1e-5 && (hi - 0.9).abs() < 1e-5);
        // with fire beside it, the quads run out past the cell's own edge, into the next one's
        let row = mesh_of(&[[0, 0, 0], [1, 0, 0], [2, 0, 0]], 1.0);
        assert!(row.pos.iter().any(|p| p[0] < 0.0) && row.pos.iter().any(|p| p[0] > 3.0));
        // cells that only touch at a corner count as beside; cells on another level do not
        assert!(top_of(&mesh_of(&[[0, 0, 0], [1, 0, 1]], 1.0)) > 1.45);
        assert!((top_of(&mesh_of(&[[0, 0, 0], [0, 1, 0]], 1.0)) - 2.45).abs() < 1e-5);
    }

    #[test]
    fn a_patch_is_highest_in_the_middle_and_hides_the_cost_of_its_inside() {
        let cells: Vec<Cell> = (0..7).flat_map(|x| (0..7).map(move |z| [x, 0, z])).collect();
        let reach = flame_reach(&cells, |c| cells.contains(&c));
        let height = |c: Cell| {
            let i = cells.iter().position(|d| *d == c).unwrap();
            top_of(&flame_mesh(&cells[i..=i], &reach[i..=i], 1.0))
        };
        // corner < edge < middle
        assert!(height([0, 0, 0]) < height([3, 0, 0]) && height([3, 0, 0]) < height([3, 0, 3]));
        // a cell with fire all round draws half the quads (one pair), so a patch of 49 costs well
        // under 49 lone fires' 196 quads
        let m = flame_mesh(&cells, &reach, 1.0);
        assert!(m.faces() < 49 * 4 - 25 * 2 + 1);
    }

    #[test]
    fn the_flame_does_not_depend_on_where_chunks_are_cut() {
        // the same fire seen from two chunks: each cell's reach is read from the world, so the
        // cells on either side of the line agree with a mesh made in one piece
        let cells: Vec<Cell> = (30..35).map(|x| [x, 4, 0]).collect();
        let reach = flame_reach(&cells, |c| cells.contains(&c));
        let whole = flame_mesh(&cells, &reach, 1.0);
        let left = flame_mesh(&cells[..2], &reach[..2], 1.0);
        let right = flame_mesh(&cells[2..], &reach[2..], 1.0);
        assert_eq!(whole.pos.len(), left.pos.len() + right.pos.len());
        assert_eq!(reach, vec![1, 2, 2, 2, 1]);
    }

    #[test]
    fn a_flame_stands_on_its_block_unless_a_block_covers_it() {
        // a burning block with air above: its flame is in the cell above, so it shows whole
        let cells = flame_cells(&[[4, 9, 4], [5, 9, 4]], |c| c == [5, 10, 4]);
        assert_eq!(cells, vec![[4, 10, 4]]);
        // the flame's quads start at the top of the block (its cell's top, y + 1)
        let m = mesh_of(&cells, 0.25);
        let lowest = m.pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        assert_eq!(lowest, 10.0 * 0.25);
    }

    use vox_core::state::StateChange;
    use vox_core::world::{Bounds, World};

    /// Applies one change the way `receive.rs` does, and returns it as (cell, kind, before, after).
    fn change(w: &mut World, cell: Cell, kind: Kind, value: u16) -> (Cell, Kind, u16, u16) {
        let old = w.state(cell, kind);
        w.apply_state_change(&StateChange { cell, kind: kind as u8, value });
        (cell, kind, old, w.state(cell, kind))
    }

    fn held_world(c: Cell) -> World {
        let mut w = World::new(Bounds::default(), 4);
        w.set(c, 2);
        w
    }

    #[test]
    fn steam_is_made_when_burning_clears_on_a_wet_cell() {
        let c = [1, 1, 1];
        let mut w = held_world(c);
        change(&mut w, c, Kind::Burning, 500);
        change(&mut w, c, Kind::Wet, 8);
        let out = change(&mut w, c, Kind::Burning, 0);
        assert_eq!(burnt_out_wet(&[out], |p| w.state(p, Kind::Wet)), vec![c]);
    }

    #[test]
    fn steam_is_not_made_for_a_plain_burn_out() {
        let c = [1, 1, 1];
        let mut w = held_world(c);
        change(&mut w, c, Kind::Burning, 500);
        let out = change(&mut w, c, Kind::Burning, 0);
        assert!(burnt_out_wet(&[out], |p| w.state(p, Kind::Wet)).is_empty());
    }

    #[test]
    fn steam_needs_wet_of_at_least_eight() {
        let c = [1, 1, 1];
        let mut w = held_world(c);
        change(&mut w, c, Kind::Burning, 500);
        change(&mut w, c, Kind::Wet, 7);
        let out = change(&mut w, c, Kind::Burning, 0);
        assert!(burnt_out_wet(&[out], |p| w.state(p, Kind::Wet)).is_empty(), "wet 7 is below 8");
        change(&mut w, c, Kind::Wet, 8);
        assert_eq!(burnt_out_wet(&[out], |p| w.state(p, Kind::Wet)), vec![c], "wet 8 is enough");
    }

    #[test]
    fn steam_is_made_when_a_melt_edit_applies() {
        assert!(melts("ice", "water"));
        assert!(melts("dense_ice", "air"));
        assert!(melts("snow", "air"));
        assert!(!melts("stone", "air"));
        assert!(!melts("water", "ice"));
        assert!(melt_steam(vox_core::wire::REACTION_PLAYER, "ice", "water"), "a reaction's melt makes steam");
        assert!(!melt_steam(7, "ice", "water"), "a player mining ice made steam");
        assert!(!melt_steam(vox_core::wire::FIRE_PLAYER, "snow", "air"), "fire's edit made steam");
        let mut s = Steam::default();
        if melt_steam(vox_core::wire::REACTION_PLAYER, "ice", "water") {
            s.note([4, 4, 4]);
        }
        assert_eq!(s.queue, vec![[4, 4, 4]]);
    }

    #[test]
    fn steam_is_at_most_64_puffs_live() {
        assert_eq!(steam_room(0, 100), 64);
        assert_eq!(steam_room(60, 10), 4);
        assert_eq!(steam_room(64, 1), 0);
        let mut s = Steam::default();
        for i in 0..100 {
            s.note([i, 0, 0]);
        }
        assert_eq!(s.queue.len(), 64);
    }

    #[test]
    fn steam_puff_is_the_same_for_the_same_cell() {
        assert_eq!(cell_hash([3, 4, 5]), cell_hash([3, 4, 5]));
        assert_ne!(cell_hash([3, 4, 5]), cell_hash([5, 4, 3]));
        let m = puff_mesh(cell_hash([3, 4, 5]));
        assert_eq!(m.faces(), 3);
        assert_eq!(m.pos, puff_mesh(cell_hash([3, 4, 5])).pos);
    }
}
