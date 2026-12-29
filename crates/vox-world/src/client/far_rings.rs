//! The far rings drawn as meshes: each ring chunk (see [`super::rings`]) is filled from the far
//! tiles held and meshed the way a chunk is, at its level's cell size, so the coarser rings show
//! beyond full detail. A ring is a [`FarRing`] entity with no `ChunkMesh`, so the chunk logic
//! leaves it alone. [`FarDraw::rings_off`] takes them all away (the ray-march pass sets it).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

use bevy::{light::NotShadowCaster, platform::time::Instant, prelude::*};
use vox_core::ChunkKey;
use vox_core::octree::TileKey;
use vox_core::world::Cell;

use super::jobs::{MeshBudget, Work};
use super::{ChunkMesh, WorldClient};
use super::rings::{self, GRID_SIDE, RingGrid, RingKey};
use crate::blocks::{Blocks, MeshPart, MeshTables, Meshes, PartMaterials, Palette, insert_part, mesh_cells_with_tables};
use crate::detail::Detail;

/// Cells along a ring chunk's side (as in [`super::rings`], which keeps its own copy private).
const SIDE: i32 = 32;
/// How many changes the far field's log keeps (`far.rs`, `LOG_CAP`). Past that, a caller that
/// last looked has lost some and must redo every ring.
const LOG_REACH: u64 = 4096;

/// A ring chunk's entity: the chunk's key. Its meshes are children, or the ring itself when it has
/// one mesh part (see [`ring_parts`]).
#[derive(Component)]
pub struct FarRing {
    pub key: RingKey,
}

/// Switches the far rings off (every ring entity goes, and none are made). The ray-march pass
/// sets it when it draws the far field itself. Absent or `false`: the rings are drawn.
#[derive(Resource, Default)]
pub struct FarDraw {
    pub rings_off: bool,
}

/// What the last frame's ring work did, for the harness to read.
#[derive(Resource, Default, Debug)]
pub struct FarStats {
    /// ring entities alive
    pub rings: usize,
    /// ring mesh parts alive (opaque, glass, flame and water meshes, summed over the rings)
    pub parts: usize,
    /// entities alive for the rings: each ring's entity plus its child parts
    pub entities: usize,
    /// ring chunks waiting to be meshed
    pub backlog: usize,
    /// ring chunks that drew nothing, so have no entity and are not refilled on a replan
    pub known_empty: usize,
    /// ring chunks whose mesh is out of date, and waiting to be meshed again
    pub stale: usize,
    /// ring meshes spawned this frame
    pub meshed_last_frame: usize,
    /// ring chunks the last replan planned
    pub planned: usize,
    /// planned ring chunks with nothing on screen yet (no mesh, not known to be empty): where the
    /// ground is still missing. The sky keeps the planet's map below you while it is
    /// (`outdoors::tile_map_weight_with`)
    pub missing: usize,
    /// the system's time this frame, ms
    pub ms_last_frame: f32,
}

/// What a ring plan was made from. The rings are drawn from the centre of the camera's chunk,
/// as full detail is streamed by chunk, so they change when the camera enters another chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanInputs {
    pub chunk: [i32; 3],
    pub radius_chunks: u16,
    pub rings: u8,
    pub y: (i32, i32),
}

/// Whether the plan must be made again: the first time, when its inputs moved, or when the far
/// field changed (a tile may have come or gone, and the plan keeps only chunks with a tile).
pub fn needs_replan(last: Option<PlanInputs>, now: PlanInputs, far_changed: bool) -> bool {
    last != Some(now) || far_changed
}

/// Whether every change after version `last` is still in the far field's log, when the version
/// is now `now` (see [`LOG_REACH`]).
pub fn changes_complete(last: u64, now: u64) -> bool {
    now.saturating_sub(last) <= LOG_REACH
}

/// What a replan keeps between replans: the inputs it was made from, the ring chunks whose mesh
/// was made from older inputs or tiles (`stale`), and the ring chunks that drew nothing.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct ReplanState {
    pub inputs: Option<PlanInputs>,
    pub stale: BTreeSet<RingKey>,
    pub known_empty: BTreeSet<RingKey>,
}

/// The state after a replan, and the ring chunks to mesh now, nearest first.
#[derive(Debug, PartialEq, Eq)]
pub struct Replan {
    pub stale: BTreeSet<RingKey>,
    pub known_empty: BTreeSet<RingKey>,
    pub queue: Vec<RingKey>,
}

/// Decides a replan (pure: the caller applies it). `plan` is the new plan, nearest first.
/// `changed` are the tiles that changed since the last replan (empty when `lost`). `touches(k)` says
/// whether a camera move from the old chunk to this one changes ring `k` (see
/// [`rings::touches_boundary`]); it is asked only when the camera changed chunk. `meshed(k)`
/// says whether `k` has a mesh. A change of radius, rings or y range, a first plan, `lost`, or a
/// jump of more than one chunk on any axis (a teleport, a portal arrival, a `Correct`) makes every
/// planned ring stale and forgets the known-empty ones. A step of one chunk makes stale only
/// the rings `touches` accepts. A changed tile makes stale the rings over it. The queue is every
/// stale ring, and every planned ring with no mesh that is not known empty. Stale and known-empty
/// entries of rings no longer planned are dropped.
pub fn next_queue(
    prev: &ReplanState,
    now: &PlanInputs,
    plan: &[RingKey],
    changed: &[TileKey],
    touches: impl Fn(RingKey) -> bool,
    lost: bool,
    meshed: impl Fn(RingKey) -> bool,
) -> Replan {
    let same_shape = prev.inputs.is_some_and(|p| p.radius_chunks == now.radius_chunks && p.rings == now.rings && p.y == now.y);
    let moved = prev.inputs.is_some_and(|p| p.chunk != now.chunk);
    let moved_far = prev.inputs.is_some_and(|p| (0..3).any(|i| (i64::from(p.chunk[i]) - i64::from(now.chunk[i])).abs() > 1));
    let mut stale = prev.stale.clone();
    let mut known_empty = prev.known_empty.clone();
    if !same_shape || lost || moved_far {
        stale.extend(plan.iter().copied());
        known_empty.clear();
    } else {
        if moved {
            for &k in plan {
                if touches(k) {
                    stale.insert(k);
                    known_empty.remove(&k);
                }
            }
        }
        stale.extend(rings::dirty_rings(changed, plan));
    }
    let planned: BTreeSet<RingKey> = plan.iter().copied().collect();
    stale.retain(|k| planned.contains(k));
    known_empty.retain(|k| planned.contains(k));
    let queue = plan
        .iter()
        .copied()
        .filter(|k| stale.contains(k) || (!meshed(*k) && !known_empty.contains(k)))
        .collect();
    Replan { stale, known_empty, queue }
}

/// The palette's height offset of a ring's parent, in metres: each level sits lower than the one
/// finer than it, by 0.1 m a level (level 1 at -0.1 m, level 3 at -0.3 m, level 8 at -0.8 m), so
/// where two rings overlap the finer one is drawn and they do not z-fight. The level is clamped to
/// 1..=[`rings::MAX_LEVEL`].
pub fn ring_drop(level: u8) -> f32 {
    -(0.1 * f32::from(level.clamp(1, rings::MAX_LEVEL)))
}

/// A fingerprint of a grid's cells, so a ring chunk that refills to the same cells keeps its mesh.
/// It is a local cache only: a 64-bit collision would keep an out-of-date mesh, which is unlikely.
fn cells_hash(grid: &RingGrid) -> u64 {
    let mut h = DefaultHasher::new();
    grid.cells.hash(&mut h);
    // the mood too: a char change alone must remesh the ring (its tile's version bump marks it dirty)
    grid.mood.hash(&mut h);
    h.finish()
}

/// The palette at `level`: the same blocks at `2^level` times the size, so one ring cell is one
/// block of the mesh (its positions are still metres).
pub fn scaled_palette(pal: &Palette, level: u8) -> Palette {
    Palette { size: pal.size * (1u32 << level.clamp(1, rings::MAX_LEVEL)) as f32, defs: pal.defs.clone() }
}

/// The index of grid cell `(x, y, z)` in a [`RingGrid`]'s cells, in the grid's own coordinates
/// (the border is cell 0 and `GRID_SIDE - 1`).
fn grid_index(x: usize, y: usize, z: usize) -> usize {
    (y * GRID_SIDE + z) * GRID_SIDE + x
}

/// The block at absolute ring cell `p` (at `key`'s level), read from the grid with `local` applied
/// to a held id. Outside the grid it is air, so the faces at a ring's edge stay drawn.
fn grid_block(grid: &RingGrid, key: RingKey, p: IVec3, local: impl Fn(u16) -> u16) -> u16 {
    let l = p - IVec3::from(key.at) * SIDE + IVec3::ONE;
    if !(l.cmpge(IVec3::ZERO).all() && l.cmplt(IVec3::splat(GRID_SIDE as i32)).all()) {
        return 0;
    }
    match grid.cells[grid_index(l.x as usize, l.y as usize, l.z as usize)] {
        0 => 0,
        id => local(id),
    }
}

/// The char level to draw the cell at absolute ring cell `p` (of `key`'s level) with: the chunk's
/// column level (`RingGrid::mood`) when the cell is solid and no solid cell lies above it in the
/// chunk, else 0. The mesher reads it only for an opaque face, and a top face takes its sky bit from
/// the cells above, so a cliff side or a lower cell of a charred column stays clean. The mesher's own
/// sky test looks 24 blocks up through `get`; this one looks up the chunk's column, as the bead asks.
/// "Solid" here is a non-air id in the grid: unlike the mesher (`!clear(b)`) it cannot see that a glass
/// or water id is clear, as the palette is not passed in. Above the chunk's top row the cell is read as
/// air, as `grid_block` reads outside the grid, so a cell under a block in the chunk above can take the
/// level and tint.
pub fn mood_at(grid: &RingGrid, key: RingKey, p: IVec3) -> u8 {
    if grid.mood.is_empty() {
        return 0;
    }
    let l = p - IVec3::from(key.at) * SIDE;
    if !(l.cmpge(IVec3::ZERO).all() && l.cmplt(IVec3::splat(SIDE)).all()) {
        return 0;
    }
    let level = grid.mood[(l.z * SIDE + l.x) as usize];
    if level == 0 {
        return 0;
    }
    let solid = |y: i32| grid.cells[grid_index((l.x + 1) as usize, (y + 1) as usize, (l.z + 1) as usize)] != 0;
    if !solid(l.y) || (l.y + 1..SIDE).any(solid) {
        return 0;
    }
    level
}

/// What the mesher reads of a ring cell: its mood in the low byte and its light in the high byte. Far
/// tiles carry no light, so every cell is under open sky, as a chunk with no light yet is
/// (`chunks.rs`). With the byte left at 0 the shader draws the far ground black (vox-yl1).
fn mood_and_light(grid: &RingGrid, key: RingKey, p: IVec3) -> u16 {
    const OPEN_SKY: u16 = 15 << 4;
    u16::from(mood_at(grid, key, p)) | OPEN_SKY << 8
}

/// The non-air cells of a ring chunk, at their absolute ring cells (`key.at * 32`, plus the cell's
/// place in the chunk), with `local` applied to each id.
pub fn cells_for(key: RingKey, grid: &RingGrid, local: impl Fn(u16) -> u16) -> Vec<(IVec3, u16)> {
    let mut out = Vec::with_capacity(grid.drawn as usize);
    let base = IVec3::from(key.at) * SIDE;
    for y in 0..SIDE as usize {
        for z in 0..SIDE as usize {
            for x in 0..SIDE as usize {
                let id = grid.cells[grid_index(x + 1, y + 1, z + 1)];
                if id != 0 {
                    out.push((base + IVec3::new(x as i32, y as i32, z as i32), local(id)));
                }
            }
        }
    }
    out
}

/// The mesh parts a ring spawns, decided by its level and by which of the four meshes have faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingParts {
    pub opaque: bool,
    pub glass: bool,
    pub flame: bool,
    pub water: bool,
    /// exactly one part: that part is the ring's own entity, with no child
    pub single: bool,
}

/// Which parts a ring spawns. Glass and flame are drawn at level 1 only, where a cell is 0.5 m: a
/// flame at level 2 is a 1 m cross and reads as wrong. Water is kept at every level (the sea
/// surface must reach the horizon). Each argument says whether that mesh has faces.
pub fn ring_parts(level: u8, opaque: bool, glass: bool, flame: bool, water: bool) -> RingParts {
    let fine = level < 2;
    let (glass, flame) = (glass && fine, flame && fine);
    let count = [opaque, glass, flame, water].iter().filter(|&&on| on).count();
    RingParts { opaque, glass, flame, water, single: count == 1 }
}

/// A ring's spawned entities: its root (the ring, or its one part), the mesh parts on it, and every
/// entity it made (the root and its children).
#[derive(Clone, Copy, Debug)]
pub struct Spawned {
    root: Entity,
    parts: usize,
    entities: usize,
}

/// The entity a ring's next mesh part goes on: the ring itself when it has one part, else a new
/// child of the ring (so the parts go with it when it is despawned).
fn part_host(commands: &mut Commands, ring: Entity, single: bool) -> Entity {
    // (rings are the far field: past the cascades' reach, or not worth a shadow view each)
    if single {
        commands.entity(ring).insert(NotShadowCaster);
        ring
    } else {
        commands.spawn((ChildOf(ring), NotShadowCaster)).id()
    }
}

/// Everything one ring chunk's mesh is made from, taken from the client so it can be filled and
/// meshed away from the frame ([`ring_job`]).
struct RingJob {
    key: RingKey,
    centre: Cell,
    /// the chunks of a level-1 ring that are on screen in full detail when the job starts (see
    /// [`rings::plan_with`]); the ring draws the others. Empty at coarser levels
    full: Vec<[i64; 3]>,
    radius: u16,
    rings: u8,
    far_depth: u8,
    tiles: rings::TileSet,
    remap: Arc<Vec<u16>>,
    missing: u16,
    tables: Arc<MeshTables>,
    /// the fingerprint of the ring's mesh on screen, if it has one: the same cells need no mesh
    shown: Option<u64>,
}

/// What a ring job made.
enum RingMade {
    /// the ring draws nothing here
    Empty,
    /// the same cells as the mesh on screen
    Same,
    /// a mesh, the fingerprint of the cells it was made from (boxed: the other two are a word), and
    /// the chunks it stands in for (`RingGrid::chunks`)
    Mesh(u64, Box<Meshes>, Vec<[i32; 3]>),
}

/// Fills a ring chunk from its tiles and meshes it (pure: any thread).
fn ring_job(job: &RingJob) -> RingMade {
    let grid = rings::fill_with(job.key, job.centre, job.radius, job.rings, job.far_depth, &job.tiles, &|c| job.full.contains(&c));
    if grid.drawn == 0 {
        return RingMade::Empty;
    }
    let hash = cells_hash(&grid);
    if job.shown == Some(hash) {
        return RingMade::Same;
    }
    let key = job.key;
    // server ids to this app's ids, for the cells and for the neighbours the mesher looks at
    let local = |id: u16| if id == 0 { 0 } else { job.remap.get(id as usize).copied().unwrap_or(job.missing) };
    let cells = cells_for(key, &grid, local);
    let get = |p: IVec3| grid_block(&grid, key, p, local);
    let made = mesh_cells_with_tables(cells, get, |p| mood_and_light(&grid, key, p), &job.tables, true);
    RingMade::Mesh(hash, Box::new(made), grid.chunks)
}

/// Puts one ring chunk's mesh on screen, the way `chunks::spawn_meshes` puts a chunk's, under a
/// [`FarRing`] (the ring itself when it has one part, see [`ring_parts`]). `None` when the ring
/// draws nothing at its level (the caller removes the old one).
fn spawn_ring(key: RingKey, made: Meshes, blocks: &Blocks, meshes: &mut Assets<Mesh>, commands: &mut Commands) -> Option<Spawned> {
    let Meshes { opaque, glass, water, flame } = made;
    let want = ring_parts(key.level, opaque.faces() > 0, glass.faces() > 0, flame.faces() > 0, water.faces() > 0);
    // nothing wanted (a coarse ring whose only faces were glass or flame): no entity at all
    if !(want.opaque || want.glass || want.flame || want.water) {
        return None;
    }
    let single = want.single;
    let root = commands
        .spawn((
            FarRing { key },
            Transform::from_xyz(0.0, ring_drop(key.level), 0.0),
            Visibility::default(),
        ))
        .id();
    // the name is for the inspector; formatting it for every ring costs a string in a release
    if cfg!(debug_assertions) {
        commands.entity(root).insert(Name::new(format!("far ring {key:?}")));
    }
    // (the parts' data lives only on the GPU, so their bounds are taken from the data: `insert_part`)
    let mats = PartMaterials::of(blocks);
    let mut parts = 0;
    if want.opaque {
        let host = part_host(commands, root, single);
        insert_part(&mut commands.entity(host), &mats, meshes, MeshPart::Solid, opaque);
        parts += 1;
    }
    if want.glass {
        let host = part_host(commands, root, single);
        insert_part(&mut commands.entity(host), &mats, meshes, MeshPart::Glass, glass);
        parts += 1;
    }
    if want.flame {
        let host = part_host(commands, root, single);
        insert_part(&mut commands.entity(host), &mats, meshes, MeshPart::Flame, flame);
        parts += 1;
    }
    if want.water {
        let host = part_host(commands, root, single);
        insert_part(&mut commands.entity(host), &mats, meshes, MeshPart::Water, water);
        parts += 1;
    }
    // a single part is the root itself, so the ring is one entity; otherwise the root plus each child
    let entities = if single { 1 } else { 1 + parts };
    Some(Spawned { root, parts, entities })
}

/// The system's own memory: the plan's inputs and what is stale, the ring entities and their
/// mesh fingerprints, and the ring chunks to mesh.
#[derive(Default)]
pub struct FarState {
    plan: ReplanState,
    /// the camera's cell when the plan was last made (its centre, which the rings are drawn from)
    centre: Cell,
    /// the far field's version when the plan was last made
    version: u64,
    /// the ring entity at each key (a BTreeMap: `RingKey` has no `Hash`)
    entities: BTreeMap<RingKey, Spawned>,
    /// the fingerprint of the cells each ring entity was meshed from
    hashes: BTreeMap<RingKey, u64>,
    /// ring chunks to mesh, nearest first; rebuilt by each replan
    backlog: VecDeque<RingKey>,
    /// the rings planned by the last replan: a job's mesh for one no longer planned is dropped
    planned: BTreeSet<RingKey>,
    /// the ring jobs running; a newer job for a ring replaces (and cancels) an older one
    running: BTreeMap<RingKey, Work<RingMade>>,
    /// finished jobs not yet put on screen (the frame's budget ran out), oldest first
    done: VecDeque<(RingKey, RingMade)>,
    /// the mesh tables of each level's scaled palette, built once
    tables: HashMap<u8, Arc<MeshTables>>,
    /// the `Blocks::generation` the tables and meshes were made from
    generation: Option<u32>,
    /// the chunks each level-1 ring on screen stands in for (`RingGrid::chunks`)
    covers: BTreeMap<RingKey, Vec<ChunkKey>>,
    /// cover taken away and added since `apply_cover` last ran, applied to `WorldClient::ring_cover`
    cover_out: Vec<ChunkKey>,
    cover_in: Vec<ChunkKey>,
    /// every cover was dropped (`reset`): the client's counts start again from nothing
    cover_reset: bool,
    /// the `WorldClient::chunk_frame` the covers are keyed in
    frame: Option<u32>,
    /// the frame count when the plan was last made ([`Detail::replan_frames`] spaces replans)
    replanned: Option<u32>,
}

impl FarState {
    /// Starts over when the blocks were rebuilt (a world with packs): the tables hold the old
    /// palette's tiles and rectangles, and the ring meshes and their materials come from the old
    /// atlas, so every ring is meshed again.
    fn follow_generation(&mut self, generation: u32, commands: &mut Commands) {
        if self.generation == Some(generation) {
            return;
        }
        self.generation = Some(generation);
        self.tables.clear();
        self.reset(commands);
    }

    /// Takes a ring's entity away (its mesh is out of date, or it is no longer drawn).
    fn despawn(&mut self, k: RingKey, commands: &mut Commands) {
        self.hashes.remove(&k);
        self.uncover(k);
        if let Some(e) = self.entities.remove(&k) {
            commands.entity(e.root).try_despawn();
        }
    }

    /// Ring `k` no longer stands in for its chunks.
    fn uncover(&mut self, k: RingKey) {
        if let Some(old) = self.covers.remove(&k) {
            self.cover_out.extend(old);
        }
    }

    /// Ring `k`'s mesh on screen now stands in for `chunks` (and no longer for what it did).
    fn cover(&mut self, k: RingKey, chunks: Vec<[i32; 3]>) {
        self.uncover(k);
        if !chunks.is_empty() {
            let chunks: Vec<ChunkKey> = chunks.into_iter().map(ChunkKey).collect();
            self.cover_in.extend(chunks.iter().copied());
            self.covers.insert(k, chunks);
        }
    }

    /// Drops every cover when the chunk keys changed frame (a crossing, a new world): their keys
    /// name other chunks now, and a cover too few only shows a chunk mesh under its ring for a
    /// moment, where a cover too many would hide ground. Called before this frame's covers change.
    fn follow_frame(&mut self, w: &WorldClient) {
        if self.frame != Some(w.chunk_frame) {
            self.frame = Some(w.chunk_frame);
            if !self.covers.is_empty() || !self.cover_in.is_empty() {
                self.covers.clear();
                self.cover_reset = true;
            }
        }
    }

    /// Brings the client's counts (`WorldClient::ring_cover`) up to this frame's covers.
    fn apply_cover(&mut self, w: &mut WorldClient) {
        if self.cover_reset {
            self.cover_reset = false;
            self.cover_out.clear();
            self.cover_in.clear();
            w.ring_cover.clear();
            for k in self.covers.values().flatten() {
                *w.ring_cover.entry(*k).or_insert(0) += 1;
            }
            w.ring_cover_version = w.ring_cover_version.wrapping_add(1);
            return;
        }
        if self.cover_out.is_empty() && self.cover_in.is_empty() {
            return;
        }
        for k in self.cover_out.drain(..) {
            if let Some(n) = w.ring_cover.get_mut(&k) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    w.ring_cover.remove(&k);
                }
            }
        }
        for k in self.cover_in.drain(..) {
            *w.ring_cover.entry(k).or_insert(0) += 1;
        }
        w.ring_cover_version = w.ring_cover_version.wrapping_add(1);
    }

    /// Takes every ring away and forgets the plan (the rings are off, or the world is not ready).
    fn reset(&mut self, commands: &mut Commands) {
        for (_, e) in std::mem::take(&mut self.entities) {
            commands.entity(e.root).try_despawn();
        }
        self.hashes.clear();
        self.backlog.clear();
        self.planned.clear();
        self.running.clear();
        self.done.clear();
        self.plan = ReplanState::default();
        if !self.covers.is_empty() || !self.cover_in.is_empty() {
            self.covers.clear();
            self.cover_reset = true;
        }
    }
}

fn publish(stats: Option<&mut FarStats>, st: &FarState, meshed: usize, started: Instant) {
    if let Some(s) = stats {
        *s = FarStats {
            rings: st.entities.len(),
            parts: st.entities.values().map(|s| s.parts).sum(),
            entities: st.entities.values().map(|s| s.entities).sum(),
            // the rings waiting and the rings being made: the work still to do
            backlog: st.backlog.len() + st.running.len() + st.done.len(),
            known_empty: st.plan.known_empty.len(),
            stale: st.plan.stale.len(),
            meshed_last_frame: meshed,
            planned: st.planned.len(),
            // the three sets do not overlap: a ring on screen is not known empty, and a replan
            // takes away the rings and known-empty entries no longer planned
            missing: st.planned.len().saturating_sub(st.entities.len() + st.plan.known_empty.len()),
            ms_last_frame: started.elapsed().as_secs_f32() * 1000.0,
        };
    }
}

/// Plans the far rings and meshes them, within the device's per-frame budget
/// ([`Detail::mesh_budget_ms`]; at least one ring chunk always goes). A replan happens when the
/// camera enters another chunk, the radius or rings change, or the far field changes (see
/// [`next_queue`] for what it re-meshes). A ring whose mesh is stale keeps its old mesh until the
/// new one is spawned, and a ring that refills to the same cells keeps its mesh.
#[allow(clippy::too_many_arguments)]
pub fn far_rings(
    detail: Option<Res<Detail>>,
    draw: Option<Res<FarDraw>>,
    mut stats: Option<ResMut<FarStats>>,
    frame: Option<Res<bevy::diagnostic::FrameCount>>,
    shared: Option<ResMut<MeshBudget>>,
    mut own: Local<MeshBudget>,
    mut client: ResMut<WorldClient>,
    blocks: Res<Blocks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut state: Local<FarState>,
) {
    let started = Instant::now();
    let d = Detail::of(detail.as_deref());
    let frame_no = frame.as_deref().map(|f| f.0);
    let switched_off = draw.as_deref().is_some_and(|f| f.rings_off);
    // the handover's bookkeeping is ours alone: other systems reading the client need not see a change
    let w: &mut WorldClient = client.bypass_change_detection();
    let meshed_now = std::mem::take(&mut w.meshed_now);
    state.follow_frame(w);
    let pal = match blocks.palette.as_ref() {
        Some(pal) if w.ready && d.far && !switched_off => pal,
        _ => {
            state.reset(&mut commands);
            state.apply_cover(w);
            publish(stats.as_deref_mut(), &state, 0, started);
            return;
        }
    };
    let st = &mut *state;
    st.follow_generation(blocks.generation, &mut commands);

    // the same radius and rings the server is asked for (`WorldClient::view_now`), and the view's
    // chunk; the rings are drawn from the middle of that chunk
    let view = w.view_now();
    let centre: Cell = view.centre.origin().map(|v| v.saturating_add(SIDE / 2));
    let b = w.view.confirmed.bounds;
    let inputs = PlanInputs { chunk: view.centre.0, radius_chunks: view.radius, rings: view.rings, y: (b.lo[1], b.hi[1]) };
    let version = w.far.version();
    let far_changed = version != st.version;
    let cam_chunk = view.centre.0.map(i64::from);
    // a chunk is drawn in full detail when it is inside the sphere and its own mesh is on screen;
    // until then the nearest ring draws its ground (the handover)
    let full = |w: &WorldClient, c: [i64; 3]| {
        rings::in_sphere(c, cam_chunk, view.radius)
            && match (i32::try_from(c[0]), i32::try_from(c[1]), i32::try_from(c[2])) {
                (Ok(x), Ok(y), Ok(z)) => w.chunk_shown(ChunkKey([x, y, z])),
                _ => false,
            }
    };

    // a replan marks stale every ring over a changed tile, which on four slow cores is a frame's
    // worth of work on its own: where the profile asks, it waits out `replan_frames` since the last
    // (the first plan, and a camera that left its chunks behind, are never held)
    let held = d.replan_frames > 0
        && matches!((st.replanned, frame_no), (Some(then), Some(now)) if now.wrapping_sub(then) < d.replan_frames)
        && st.plan.inputs.is_some_and(|last| last.radius_chunks == inputs.radius_chunks && last.rings == inputs.rings && last.y == inputs.y);
    if !held && needs_replan(st.plan.inputs, inputs, far_changed) {
        st.replanned = frame_no;
        let lost = !changes_complete(st.version, version);
        let changed: Vec<TileKey> = if lost { Vec::new() } else { w.far.changed_since(st.version) };
        let wr: &WorldClient = w;
        // the heights to plan: the ground's own, so it is planned from however high (vox-cb6)
        let window = rings::plan_window(centre[1], (b.lo[1], b.hi[1]), wr.far.occupied_range());
        let plan = rings::plan_with(centre, view.radius, view.rings, window, |k| wr.far.occupied_y(k), |c| full(wr, c));
        let old_centre = st.centre;
        let (radius, rings_n) = (view.radius, view.rings);
        let next = next_queue(
            &st.plan,
            &inputs,
            &plan,
            &changed,
            |k| rings::touches_boundary(k, old_centre, centre, radius, rings_n),
            lost,
            // a ring being made counts as meshed: queuing it again would only cancel its job
            |k| st.entities.contains_key(&k) || st.running.contains_key(&k) || st.done.iter().any(|(d, _)| *d == k),
        );
        // rings no longer planned go, with their fingerprints
        let planned: BTreeSet<RingKey> = plan.iter().copied().collect();
        let gone: Vec<RingKey> = st.entities.keys().filter(|k| !planned.contains(k)).copied().collect();
        for k in gone {
            st.despawn(k, &mut commands);
        }
        st.plan = ReplanState { inputs: Some(inputs), stale: next.stale, known_empty: next.known_empty };
        st.backlog = next.queue.into();
        st.planned = planned;
        st.centre = centre;
        st.version = version;
    }

    // the handover: a chunk inside the sphere whose mesh just went on screen is no longer the
    // ring's to draw, so its level-1 ring is made again without it, ahead of the other work (it is
    // near). Until the new ring mesh is up the chunk's own mesh stays hidden (`hide_far_chunks`),
    // so the ground is never missing and never drawn twice.
    for k in meshed_now {
        if !rings::in_sphere(k.0.map(i64::from), cam_chunk, view.radius) {
            continue;
        }
        let rk = RingKey::of_cell(1, k.origin());
        if !st.planned.contains(&rk) || st.plan.known_empty.contains(&rk) {
            continue;
        }
        // a ring with no mesh and no job is still in the backlog from its replan
        let made = st.entities.contains_key(&rk) || st.running.contains_key(&rk) || st.done.iter().any(|(d, _)| *d == rk);
        if made && st.plan.stale.insert(rk) {
            st.backlog.push_front(rk);
        }
    }

    let mut budget = shared;
    let budget: &mut MeshBudget = match budget.as_deref_mut() {
        Some(b) => b,
        None => &mut own,
    };
    let left = budget.left(frame.map(|f| f.0), Duration::from_millis(u64::from(d.mesh_budget_ms)));
    // finished rings on screen, oldest first (at least one a frame)
    let finished: Vec<(RingKey, RingMade)> = st.running.iter_mut().filter_map(|(k, job)| job.poll().map(|m| (*k, m))).collect();
    for (k, made) in finished {
        st.running.remove(&k);
        st.done.push_back((k, made));
    }
    let mut meshed = 0;
    let mut shown = 0;
    while shown == 0 || (started.elapsed() < left && shown < d.far_show_max) {
        let Some((k, made)) = st.done.pop_front() else { break };
        shown += 1;
        if !st.planned.contains(&k) {
            continue;
        }
        match made {
            RingMade::Empty => {
                st.plan.known_empty.insert(k);
                st.despawn(k, &mut commands);
            }
            RingMade::Same => {
                st.plan.known_empty.remove(&k);
                // the mesh it matched went while the job ran: make it again
                if !st.entities.contains_key(&k) {
                    st.backlog.push_back(k);
                }
            }
            RingMade::Mesh(hash, m, chunks) => {
                st.plan.known_empty.remove(&k);
                match spawn_ring(k, *m, &blocks, &mut meshes, &mut commands) {
                    Some(s) => {
                        meshed += 1;
                        if let Some(old) = st.entities.insert(k, s) {
                            commands.entity(old.root).try_despawn();
                        }
                        st.hashes.insert(k, hash);
                        st.cover(k, chunks);
                    }
                    // nothing it draws at its level (a coarse ring of glass or flame alone): as
                    // empty as an empty ring, so it is not counted missing or made again
                    None => {
                        st.despawn(k, &mut commands);
                        st.plan.known_empty.insert(k);
                    }
                }
            }
        }
    }
    // jobs for the rings waiting, nearest first
    let most = ring_jobs_most();
    let mut begun = 0;
    while st.running.len() < most && (begun == 0 || (started.elapsed() < left && begun < d.far_start_max)) {
        let Some(k) = st.backlog.pop_front() else { break };
        begun += 1;
        st.plan.stale.remove(&k);
        st.done.retain(|(d, _)| *d != k);
        let tables = st
            .tables
            .entry(k.level)
            .or_insert_with(|| Arc::new(MeshTables::for_rings(&scaled_palette(pal, k.level), &blocks.rects, &blocks.materials)))
            .clone();
        let shown = if st.entities.contains_key(&k) { st.hashes.get(&k).copied() } else { None };
        let full_now: Vec<[i64; 3]> =
            if k.level == 1 { rings::level1_chunks(k).into_iter().filter(|c| full(w, *c)).collect() } else { Vec::new() };
        let job = RingJob {
            key: k,
            centre,
            full: full_now,
            radius: view.radius,
            rings: view.rings,
            far_depth: d.far_depth,
            tiles: rings::TileSet::for_ring(k, &w.far),
            remap: w.remap.clone(),
            missing: w.missing,
            tables,
            shown,
        };
        st.running.insert(k, Work::start(move || ring_job(&job)));
    }
    st.apply_cover(w);
    budget.spend(started.elapsed());
    publish(stats.as_deref_mut(), st, meshed, started);
}

/// How many ring jobs may run at once: twice the chunks' share on the desktop. A finished job is
/// only collected once a frame, so at 30 fps each slot turns over at most 30 times a second; the
/// orbit fall's capture (okf status/orbit-fall-capture-2026-12-09) showed about 20 rings shown a
/// frame with the ring system using about 1 ms of its 8 ms, the pool's threads idle between
/// collections, and some 9,000 rings missing at landing taking 30 s to fill. The pool runs the
/// chunks' jobs first (`remesh` starts them earlier in the frame). In the browser jobs run in place
/// within the frame's budget, so the number there is the chunks' own.
fn ring_jobs_most() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        super::jobs::most_running().saturating_mul(2)
    }
    #[cfg(target_arch = "wasm32")]
    {
        super::jobs::most_running()
    }
}

/// Whether a chunk is inside the full-detail sphere round `centre`: at most `radius_chunks` chunks
/// away, by the squared chunk distance (the server's rule, `dist2 <= r²`). The rings draw the
/// chunks outside it (see [`rings`]'s `outside_sphere`, which is private to that module).
fn chunk_visible(key: ChunkKey, centre: ChunkKey, radius_chunks: u16) -> bool {
    // i64 with saturating steps: two i32 keys can differ by more than an i32 can square
    let d2 = (0..3).fold(0i64, |s, i| {
        let d = i64::from(key.0[i]).saturating_sub(i64::from(centre.0[i]));
        s.saturating_add(d.saturating_mul(d))
    });
    d2 <= i64::from(radius_chunks).pow(2)
}

/// What the chunk-hide system last set, so it writes only what changed.
#[derive(Default)]
pub struct HideState {
    /// the view, gate and cover the last pass used: (centre, radius, rings, gate, rings drawn, cover version)
    view: Option<(ChunkKey, u16, u8, bool, bool, u64)>,
    /// each chunk mesh's entity and whether it was set hidden
    hidden: HashMap<Entity, bool>,
}

/// Whether a chunk's own mesh is hidden. With the rings drawing the far field (`rings_drawn`) it is
/// hidden while a ring mesh on screen stands in for it (`covered`, see `far_rings`): a chunk inside
/// the sphere shows once its ring was made again without it, and a chunk that has left the sphere
/// stays on screen until a ring draws it, so the ground is never missing. The ray-march draws the
/// cells outside the sphere with no meshes to go by, so then a chunk outside it is hidden. With
/// the far field off (`gate` false) every chunk shows.
fn chunk_hidden(gate: bool, rings_drawn: bool, covered: bool, inside: bool) -> bool {
    if !gate {
        return false;
    }
    if rings_drawn { covered } else { !inside }
}

/// Hides the chunk meshes the far field draws, by the rings or by the ray-march pass (which draws
/// the same cells). Chunks are held out to two chunks past the radius, and the far field draws the
/// cells beyond it, so without this those chunks are drawn twice. The rings hand a chunk over to
/// its own mesh only when both are ready ([`chunk_hidden`]); the march goes by the sphere. When the
/// far field is off, every chunk mesh is shown again. It walks the chunk meshes when the view, the
/// cover or the meshes change, and writes only the visibility that changed.
pub fn hide_far_chunks(
    detail: Option<Res<Detail>>,
    draw: Option<Res<FarDraw>>,
    w: Res<WorldClient>,
    blocks: Res<Blocks>,
    mut state: Local<HideState>,
    mut vis: Query<&mut Visibility, With<ChunkMesh>>,
) {
    let d = Detail::of(detail.as_deref());
    let view = w.view_now();
    // the far field is on: the rings or the march draw the cells beyond the sphere
    let gate = w.ready && d.far && blocks.palette.is_some() && view.rings > 0;
    let rings_drawn = !draw.as_deref().is_some_and(|f| f.rings_off);
    let st = &mut *state;
    let key = (view.centre, view.radius, view.rings, gate, rings_drawn, w.ring_cover_version);
    // unchanged view and cover, and every chunk mesh already known: nothing to write
    if st.view == Some(key) && st.hidden.len() == w.meshes.len() && w.meshes.values().all(|e| st.hidden.contains_key(e)) {
        return;
    }
    let mut hidden = HashMap::with_capacity(w.meshes.len());
    for (k, &e) in w.meshes.iter() {
        let hide = chunk_hidden(gate, rings_drawn, w.ring_cover.contains_key(k), chunk_visible(*k, view.centre, view.radius));
        if st.hidden.get(&e) != Some(&hide) {
            // (an entity that is gone is skipped, and is retried next frame)
            let Ok(mut v) = vis.get_mut(e) else { continue };
            *v = if hide { Visibility::Hidden } else { Visibility::default() };
        }
        hidden.insert(e, hide);
    }
    st.hidden = hidden;
    st.view = Some(key);
}

#[cfg(test)]
mod tests;
