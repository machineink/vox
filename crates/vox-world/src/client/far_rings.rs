//! The far rings drawn as meshes: each ring chunk (see [`super::rings`]) is filled from the far
//! tiles held and meshed the way a chunk is, at its level's cell size, so the coarser rings show
//! beyond full detail. A ring is a [`FarRing`] entity with no `ChunkMesh`, so the chunk logic
//! leaves it alone. [`FarDraw::rings_off`] takes them all away (the ray-march pass sets it).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

use bevy::{platform::time::Instant, prelude::*};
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
    if single { ring } else { commands.spawn(ChildOf(ring)).id() }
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
    let made = mesh_cells_with_tables(cells, get, |p| u16::from(mood_at(&grid, key, p)), &job.tables, true);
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
            Name::new(format!("far ring {key:?}")),
        ))
        .id();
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

    if needs_replan(st.plan.inputs, inputs, far_changed) {
        let lost = !changes_complete(st.version, version);
        let changed: Vec<TileKey> = if lost { Vec::new() } else { w.far.changed_since(st.version) };
        let wr: &WorldClient = w;
        let plan = rings::plan_with(centre, view.radius, view.rings, (b.lo[1], b.hi[1]), |k| wr.far.occupied_y(k), |c| full(wr, c));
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
    while shown == 0 || started.elapsed() < left {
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
                    None => st.despawn(k, &mut commands),
                }
            }
        }
    }
    // jobs for the rings waiting, nearest first
    let most = super::jobs::most_running();
    let mut begun = 0;
    while st.running.len() < most && (begun == 0 || started.elapsed() < left) {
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
mod tests {
    use super::*;
    use crate::blocks::{RING_DEPTH, mesh_cells, mesh_cells_with_tables, test_tables};

    fn palette() -> Palette {
        Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
    }

    /// The material index and the atlas's rectangles, as `setup` builds them.
    fn tables() -> (crate::materials::MaterialIndex, HashMap<String, [f32; 4]>) {
        let (_, mats, atlas) = test_tables();
        (mats, atlas.rects)
    }

    /// A grid with the given cells set (chunk-local coordinates, `0..32`), the rest air.
    fn grid_with(cells: &[([usize; 3], u16)]) -> RingGrid {
        let mut g = RingGrid { cells: vec![0; GRID_SIDE * GRID_SIDE * GRID_SIDE], drawn: 0, mood: Vec::new(), chunks: Vec::new() };
        for &([x, y, z], id) in cells {
            g.cells[grid_index(x + 1, y + 1, z + 1)] = id;
            g.drawn += 1;
        }
        g
    }

    #[test]
    fn a_chunk_mesh_shows_once_no_ring_stands_in_for_it() {
        // far field off: everything shows
        assert!(!chunk_hidden(false, true, true, false));
        // rings: hidden exactly while covered, inside the sphere or out
        assert!(chunk_hidden(true, true, true, true), "inside, the ring not yet made without it");
        assert!(!chunk_hidden(true, true, false, true), "inside and handed over");
        assert!(!chunk_hidden(true, true, false, false), "left the sphere, no ring draws it yet");
        assert!(chunk_hidden(true, true, true, false), "outside, the ring draws it");
        // the march: by the sphere, as before
        assert!(chunk_hidden(true, false, false, false));
        assert!(!chunk_hidden(true, false, true, true));
    }

    #[test]
    fn covers_count_each_ring_and_drop_on_a_new_frame() {
        let mut st = FarState::default();
        let mut w = WorldClient::default();
        // the first frame: nothing to drop, and the covers made after it stay
        st.follow_frame(&w);
        let (a, b) = (RingKey { level: 1, at: [0, 0, 0] }, RingKey { level: 1, at: [1, 0, 0] });
        st.cover(a, vec![[0, 0, 0], [1, 0, 0]]);
        st.cover(b, vec![[1, 0, 0]]);
        st.apply_cover(&mut w);
        assert_eq!(w.ring_cover.get(&ChunkKey([1, 0, 0])), Some(&2));
        let v = w.ring_cover_version;
        // remade without a chunk: its count goes down, and the version moves
        st.cover(a, vec![[0, 0, 0]]);
        st.apply_cover(&mut w);
        assert_eq!(w.ring_cover.get(&ChunkKey([1, 0, 0])), Some(&1));
        assert_ne!(w.ring_cover_version, v);
        // nothing changed: the version stays
        let v = w.ring_cover_version;
        st.apply_cover(&mut w);
        assert_eq!(w.ring_cover_version, v);
        // an empty ring covers nothing; a despawn uncovers
        st.cover(b, Vec::new());
        st.apply_cover(&mut w);
        assert!(!w.ring_cover.contains_key(&ChunkKey([1, 0, 0])));
        // a crossing renames the chunks: every cover goes
        st.cover(a, vec![[0, 0, 0]]);
        st.apply_cover(&mut w);
        assert!(!w.ring_cover.is_empty());
        w.chunk_frame += 1;
        st.follow_frame(&w);
        st.apply_cover(&mut w);
        assert!(w.ring_cover.is_empty() && st.covers.is_empty());
    }

    fn inputs() -> PlanInputs {
        PlanInputs { chunk: [0, 0, 0], radius_chunks: 8, rings: 3, y: (-64, 256) }
    }

    #[test]
    fn far_needs_replan_when_inputs_or_the_far_field_change() {
        let a = inputs();
        assert!(needs_replan(None, a, false), "the first plan");
        assert!(!needs_replan(Some(a), a, false), "nothing moved");
        assert!(needs_replan(Some(a), a, true), "a tile came or went");
        assert!(needs_replan(Some(a), PlanInputs { chunk: [1, 0, 0], ..a }, false), "camera in another chunk");
        assert!(needs_replan(Some(a), PlanInputs { radius_chunks: 9, ..a }, false));
        assert!(needs_replan(Some(a), PlanInputs { rings: 2, ..a }, false));
        assert!(needs_replan(Some(a), PlanInputs { y: (0, 256), ..a }, false));
    }

    #[test]
    fn a_rebuild_of_the_blocks_clears_the_tables_and_the_rings() {
        let pal = Palette { size: 0.25, defs: vec![] };
        let mut st = FarState::default();
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        st.follow_generation(0, &mut commands);
        st.tables.insert(1, Arc::new(MeshTables::for_rings(&pal, &HashMap::new(), &crate::materials::MaterialIndex::empty())));
        st.hashes.insert(ring(0), 7);
        st.plan.inputs = Some(inputs());
        st.follow_generation(0, &mut commands);
        assert!(st.tables.contains_key(&1) && st.hashes.contains_key(&ring(0)), "the same blocks: nothing is forgotten");
        st.follow_generation(1, &mut commands);
        assert!(st.tables.is_empty() && st.hashes.is_empty(), "rebuilt blocks: the tables and fingerprints go");
        assert!(st.plan.inputs.is_none(), "and the plan starts over, so every ring is queued again");
        assert_eq!(st.generation, Some(1));
        queue.apply(&mut world);
    }

    #[test]
    fn far_changes_are_complete_within_the_log() {
        assert!(changes_complete(10, 10));
        assert!(changes_complete(10, 10 + LOG_REACH));
        assert!(!changes_complete(10, 11 + LOG_REACH), "one change was dropped from the log");
    }

    /// A level-1 ring chunk at x `x` (each 64 blocks; the tile is 1024 blocks, so x 16 is tile 1).
    fn ring(x: i32) -> RingKey {
        RingKey { level: 1, at: [x, 0, 0] }
    }

    fn set(keys: &[RingKey]) -> BTreeSet<RingKey> {
        keys.iter().copied().collect()
    }

    #[test]
    fn far_a_tile_arrival_mid_move_keeps_the_stale_rings_queued() {
        // A camera move made rings 1, 2 and 3 stale, and none is meshed yet. A tile arrives over
        // ring 2 and 3 before they are: the replan must still queue ring 1 too, not only the tile's.
        let a = inputs();
        let plan = [ring(0), ring(1), ring(16), ring(17)];
        let prev = ReplanState { inputs: Some(a), stale: set(&plan[1..]), known_empty: BTreeSet::new() };
        let got = next_queue(&prev, &a, &plan, &[[1, 0, 0]], |_| false, false, |k| k == ring(0));
        assert_eq!(got.queue, plan[1..].to_vec(), "every stale ring, nearest first");
        assert_eq!(got.stale, set(&plan[1..]));
        assert!(got.known_empty.is_empty());
    }

    #[test]
    fn far_a_ring_that_left_the_plan_is_forgotten() {
        let a = inputs();
        let prev = ReplanState { inputs: Some(a), stale: set(&[ring(5)]), known_empty: set(&[ring(6)]) };
        let plan = [ring(0)];
        let got = next_queue(&prev, &a, &plan, &[], |_| false, false, |_| true);
        assert!(got.stale.is_empty(), "a stale ring out of the plan is dropped");
        assert!(got.known_empty.is_empty(), "a known-empty ring out of the plan is dropped");
        assert!(got.queue.is_empty());
    }

    #[test]
    fn far_an_empty_ring_is_not_requeued() {
        let a = inputs();
        let plan = [ring(0), ring(1)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
        // ring 1 has no mesh and is not known empty: it is queued; ring 0 is not
        let got = next_queue(&prev, &a, &plan, &[], |_| false, false, |_| false);
        assert_eq!(got.queue, vec![ring(1)]);
        assert_eq!(got.known_empty, set(&[ring(0)]));
        // a tile changes elsewhere: still not requeued
        let got = next_queue(&prev, &a, &plan, &[[40, 0, 0]], |_| false, false, |_| false);
        assert_eq!(got.queue, vec![ring(1)]);
        // the camera moves to another chunk, but not over ring 0's boundary: still not requeued
        let moved = PlanInputs { chunk: [1, 0, 0], ..a };
        let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |_| false);
        assert_eq!(got.queue, vec![ring(1)]);
        assert_eq!(got.known_empty, set(&[ring(0)]));
    }

    #[test]
    fn far_a_dirty_empty_ring_is_requeued() {
        let a = inputs();
        let plan = [ring(0), ring(16)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&plan) };
        // a tile over ring 16 changed: that ring is queued again, ring 0 stays out
        let got = next_queue(&prev, &a, &plan, &[[1, 0, 0]], |_| false, false, |_| false);
        assert_eq!(got.queue, vec![ring(16)]);
        assert_eq!(got.stale, set(&[ring(16)]));
    }

    #[test]
    fn far_a_chunk_crossing_marks_only_the_rings_on_a_boundary() {
        let a = inputs();
        let plan = [ring(0), ring(1), ring(2)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: BTreeSet::new() };
        let moved = PlanInputs { chunk: [1, 0, 0], ..a };
        let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |_| true);
        assert_eq!(got.stale, set(&[ring(1)]));
        assert_eq!(got.queue, vec![ring(1)]);
        // a new ring (no mesh) is queued too, as is every ring the crossing touches
        let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |k| k != ring(2));
        assert_eq!(got.queue, vec![ring(1), ring(2)]);
    }

    #[test]
    fn far_a_radius_rings_or_y_change_marks_everything() {
        let a = inputs();
        let plan = [ring(0), ring(1), ring(2)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(2)]) };
        for now in [PlanInputs { radius_chunks: 9, ..a }, PlanInputs { rings: 2, ..a }, PlanInputs { y: (0, 256), ..a }] {
            let got = next_queue(&prev, &now, &plan, &[], |_| false, false, |_| true);
            assert_eq!(got.stale, set(&plan), "{now:?}");
            assert!(got.known_empty.is_empty(), "{now:?}");
            assert_eq!(got.queue, plan.to_vec(), "{now:?}");
        }
    }

    #[test]
    fn far_a_lost_log_or_a_first_plan_marks_everything() {
        let a = inputs();
        let plan = [ring(0), ring(1)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
        let got = next_queue(&prev, &a, &plan, &[], |_| false, true, |_| true);
        assert_eq!(got.queue, plan.to_vec());
        assert!(got.known_empty.is_empty());
        let first = next_queue(&ReplanState::default(), &a, &plan, &[], |_| false, false, |_| false);
        assert_eq!(first.queue, plan.to_vec());
        assert_eq!(first.stale, set(&plan));
    }

    #[test]
    fn far_ring_drop_sinks_each_coarser_level() {
        assert!((ring_drop(1) + 0.1).abs() < 1e-6, "level 1 is 0.1 m down");
        assert!((ring_drop(3) + 0.3).abs() < 1e-6, "level 3 is 0.3 m down");
        assert!((ring_drop(8) + 0.8).abs() < 1e-6, "level 8 is 0.8 m down");
        for level in 1..rings::MAX_LEVEL {
            assert!(ring_drop(level + 1) < ring_drop(level), "level {level}");
        }
        assert_eq!(ring_drop(0), ring_drop(1), "a level below 1 is clamped");
        assert_eq!(ring_drop(200), ring_drop(rings::MAX_LEVEL), "a level above the cap is clamped");
    }

    #[test]
    fn far_a_camera_jump_replans_every_ring() {
        let a = inputs();
        let plan = [ring(0), ring(1)];
        let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
        // a step of one chunk on every axis is not a jump: ring 0 stays out of the queue
        let step = PlanInputs { chunk: [1, 1, 1], ..a };
        let got = next_queue(&prev, &step, &plan, &[], |_| false, false, |_| true);
        assert!(got.queue.is_empty());
        assert_eq!(got.known_empty, set(&[ring(0)]));
        // a teleport of more than one chunk on one axis (here z) plans every ring again
        for jump in [[0, 0, -2], [0, 5, 0], [9, 0, 0]] {
            let far = PlanInputs { chunk: jump, ..a };
            let got = next_queue(&prev, &far, &plan, &[], |_| false, false, |_| true);
            assert_eq!(got.queue, plan.to_vec(), "{jump:?}");
            assert_eq!(got.stale, set(&plan), "{jump:?}");
            assert!(got.known_empty.is_empty(), "{jump:?}");
        }
    }

    #[test]
    fn far_chunk_visible_is_inside_the_sphere() {
        let c = ChunkKey([0, 0, 0]);
        assert!(chunk_visible(c, c, 2), "the centre");
        assert!(chunk_visible(ChunkKey([2, 0, 0]), c, 2), "on the boundary: dist2 == r^2");
        assert!(chunk_visible(ChunkKey([-1, -1, 0]), c, 2), "inside, diagonal");
        assert!(!chunk_visible(ChunkKey([2, 1, 0]), c, 2), "just outside: dist2 5 > 4");
        assert!(!chunk_visible(ChunkKey([3, 0, 0]), c, 2), "outside");
        assert!(!chunk_visible(ChunkKey([i32::MIN, 0, 0]), ChunkKey([i32::MAX, 0, 0]), 2), "far apart, no overflow");
    }

    #[test]
    fn far_a_mesh_fingerprint_follows_the_cells() {
        let a = grid_with(&[([1, 2, 3], 4)]);
        let b = grid_with(&[([1, 2, 3], 4)]);
        let c = grid_with(&[([1, 2, 4], 4)]);
        assert_eq!(cells_hash(&a), cells_hash(&b));
        assert_ne!(cells_hash(&a), cells_hash(&c));
    }

    #[test]
    fn far_cells_for_maps_a_patch_to_its_ring_cells() {
        // a 2 × 2 patch of stone at chunk-local x, z in 0..2, drawn with a remapped id 7
        let key = RingKey { level: 2, at: [1, 0, -1] };
        let g = grid_with(&[([0, 0, 0], 3), ([1, 0, 0], 3), ([0, 0, 1], 3), ([1, 0, 1], 3)]);
        let mut got = cells_for(key, &g, |id| if id == 3 { 7 } else { id });
        got.sort_by_key(|(p, _)| (p.y, p.z, p.x));
        // the chunk's origin is key.at * 32 cells
        let base = IVec3::new(32, 0, -32);
        let want = vec![(base, 7), (base + IVec3::X, 7), (base + IVec3::Z, 7), (base + IVec3::X + IVec3::Z, 7)];
        assert_eq!(got, want);
    }

    #[test]
    fn far_grid_block_is_air_outside_the_grid() {
        let key = RingKey { level: 1, at: [0, 0, 0] };
        let g = grid_with(&[([0, 0, 0], 3)]);
        assert_eq!(grid_block(&g, key, IVec3::ZERO, |id| id + 1), 4);
        assert_eq!(grid_block(&g, key, IVec3::new(1, 0, 0), |id| id + 1), 0);
        assert_eq!(grid_block(&g, key, IVec3::new(-2, 0, 0), |id| id + 1), 0, "outside the grid");
        assert_eq!(grid_block(&g, key, IVec3::new(40, 0, 0), |id| id + 1), 0, "outside the grid");
    }

    #[test]
    fn far_scaled_palette_is_a_ring_cell_in_metres() {
        let pal = palette();
        assert_eq!(pal.size, 0.25, "data/blocks.json's block size");
        let scaled = scaled_palette(&pal, 2);
        assert_eq!(scaled.size, 1.0);
        assert_eq!(scaled.defs.len(), pal.defs.len());
    }

    #[test]
    fn far_a_ring_stone_is_one_scaled_cell_in_metres() {
        let pal = palette();
        let scaled = scaled_palette(&pal, 2);
        let stone = pal.id("stone").unwrap();
        // one stone at ring cell (1, 0, 0) of a level-2 ring chunk at the origin
        let key = RingKey { level: 2, at: [0, 0, 0] };
        let g = grid_with(&[([1, 0, 0], stone)]);
        let cells = cells_for(key, &g, |id| id);
        assert_eq!(cells, vec![(IVec3::new(1, 0, 0), stone)]);
        let (mats, rects) = tables();
        let m = mesh_cells(cells, |p| grid_block(&g, key, p, |id| id), |_| 0, &scaled, &rects, &mats, true);
        assert_eq!(m.opaque.faces(), 6, "a lone block: six faces");
        let lo = m.opaque.pos.iter().fold([f32::MAX; 3], |a, p| [0, 1, 2].map(|i| a[i].min(p[i])));
        let hi = m.opaque.pos.iter().fold([f32::MIN; 3], |a, p| [0, 1, 2].map(|i| a[i].max(p[i])));
        // x from 1 × 0.25 × 4 = 1.0 m to 2.0 m; y from 0 to 1.0 m (the top)
        assert_eq!(lo, [1.0, 0.0, 0.0]);
        assert_eq!(hi, [2.0, 1.0, 1.0]);
    }

    #[test]
    fn far_ring_water_is_flat_and_deep_with_no_flow() {
        // a level-2 ring of water: a full cell beside a level-3 one, on air, with no neighbours
        // to scan. Its water is 4 m deep at every vertex, no flow, and bits 1 (open top) and 2
        // (side) as its faces demand: no foot and no fall.
        let pal = palette();
        let scaled = scaled_palette(&pal, 2);
        let (mats, rects) = tables();
        let (full, low) = (pal.id("water_8").unwrap(), pal.id("water_3").unwrap());
        let cells: HashMap<IVec3, u16> = [(IVec3::ZERO, full), (IVec3::X, low)].into();
        let get = |p: IVec3| cells.get(&p).copied().unwrap_or(0);
        let list: Vec<(IVec3, u16)> = cells.iter().map(|(p, id)| (*p, *id)).collect();
        let ring = MeshTables::for_rings(&scaled, &rects, &mats);
        let w = mesh_cells_with_tables(list.clone(), get, |_| 0, &ring, true).water;
        assert!(w.faces() > 0, "the ring's water is drawn");
        for ((n, c), p) in w.nrm.iter().zip(&w.col).zip(&w.pos) {
            assert_eq!(c[0], RING_DEPTH, "depth at {p:?} is 4 m");
            assert_eq!((c[1], c[2]), (0.0, 0.0), "no flow at {p:?}");
            let want = if *n == [0.0, 1.0, 0.0] {
                1.0
            } else if *n == [0.0, -1.0, 0.0] {
                0.0
            } else {
                2.0
            };
            assert_eq!(c[3], want, "bits at {p:?} facing {n:?}");
        }
        // the same cells scanned (the chunks' tables) do have flow, so the ring's zero is the rule
        let scan = MeshTables::new(&scaled, &rects, &mats);
        let s = mesh_cells_with_tables(list, get, |_| 0, &scan, true).water;
        assert!(s.col.iter().any(|c| c[1] != 0.0 || c[2] != 0.0), "a scanned level step has flow");
    }

    #[test]
    fn far_ring_parts_at_level_one_keep_every_mesh() {
        let all = ring_parts(1, true, true, true, true);
        assert_eq!(all, RingParts { opaque: true, glass: true, flame: true, water: true, single: false });
        let opaque = ring_parts(1, true, false, false, false);
        assert_eq!(opaque, RingParts { opaque: true, glass: false, flame: false, water: false, single: true });
        let water = ring_parts(1, false, false, false, true);
        assert_eq!(water, RingParts { opaque: false, glass: false, flame: false, water: true, single: true }, "water alone is the ring");
        let opaque_water = ring_parts(1, true, false, false, true);
        assert_eq!(opaque_water, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level 1 with water: not single");
        let glass = ring_parts(1, true, true, false, false);
        assert!(glass.glass && !glass.single, "glass at level 1 is a second part");
        let nothing = ring_parts(1, false, false, false, false);
        assert_eq!(nothing, RingParts { opaque: false, glass: false, flame: false, water: false, single: false }, "no parts: no single");
    }

    #[test]
    fn far_ring_parts_from_level_two_drop_glass_and_flame_but_keep_water() {
        for level in 2..=rings::MAX_LEVEL {
            let all = ring_parts(level, true, true, true, true);
            assert_eq!(all, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level {level}");
            let opaque_water = ring_parts(level, true, false, false, true);
            assert_eq!(opaque_water, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level {level}");
            let water = ring_parts(level, false, false, false, true);
            assert_eq!(water, RingParts { opaque: false, glass: false, flame: false, water: true, single: true }, "level {level}: water alone is one entity");
            let opaque = ring_parts(level, true, false, false, false);
            assert_eq!(opaque, RingParts { opaque: true, glass: false, flame: false, water: false, single: true }, "level {level}");
            let glass_flame = ring_parts(level, false, true, true, false);
            assert_eq!(glass_flame, RingParts { opaque: false, glass: false, flame: false, water: false, single: false }, "level {level}");
        }
    }

    #[test]
    fn far_mood_at_reads_the_level_of_a_charred_top_cell() {
        const STONE: u16 = 3;
        let key = RingKey { level: 1, at: [0, 0, 0] };
        for level in 1..=3u8 {
            // stone at (4, 0, 4) and (4, 1, 4), the column charred to `level`; stone at (5, 0, 4) beside it
            let mut g = grid_with(&[([4, 0, 4], STONE), ([4, 1, 4], STONE), ([5, 0, 4], STONE)]);
            g.mood = vec![0; 32 * 32];
            g.mood[4 * 32 + 4] = level;
            let at = |x: i32, y: i32, z: i32| mood_at(&g, key, IVec3::new(x, y, z));
            assert_eq!(at(4, 1, 4), level, "the top cell of the charred column, level {level}");
            assert_eq!(at(4, 0, 4), 0, "a cell with a solid cell above it stays clean");
            assert_eq!(at(5, 0, 4), 0, "a cell beside it, in a clean column");
            assert_eq!(at(4, 2, 4), 0, "air in the charred column");
            assert_eq!(at(-1, 1, 4), 0, "outside the chunk");
        }
    }

    #[test]
    fn far_a_mood_change_alone_changes_the_mesh_fingerprint() {
        let mut a = grid_with(&[([1, 2, 3], 4)]);
        let mut b = grid_with(&[([1, 2, 3], 4)]);
        a.mood = vec![0; 32 * 32];
        b.mood = vec![0; 32 * 32];
        a.mood[5] = 1;
        b.mood[5] = 2;
        assert_eq!(a.cells, b.cells);
        assert_ne!(cells_hash(&a), cells_hash(&b));
    }

    #[test]
    fn far_two_stones_of_different_mood_draw_two_top_faces() {
        const STONE: u16 = 3;
        let pal = palette();
        let scaled = scaled_palette(&pal, 2);
        let key = RingKey { level: 2, at: [0, 0, 0] };
        let (mats, rects) = tables();
        // the top faces of two neighbouring stones on a floor: one merged face when their moods agree
        let top_faces = |a: u8, b: u8| {
            let mut g = grid_with(&[([0, 0, 0], STONE), ([1, 0, 0], STONE)]);
            g.mood = vec![0; 32 * 32];
            g.mood[0] = a;
            g.mood[1] = b;
            let cells = cells_for(key, &g, |id| id);
            let m = mesh_cells(cells, |p| grid_block(&g, key, p, |id| id), |p| u16::from(mood_at(&g, key, p)), &scaled, &rects, &mats, true);
            // four vertices a face, and a top's normal points up
            m.opaque.nrm.iter().filter(|n| n[1] > 0.5).count() / 4
        };
        assert_eq!(top_faces(2, 2), 1, "equal moods merge their tops");
        assert_eq!(top_faces(1, 2), 2, "different moods draw two tops");
    }
}
