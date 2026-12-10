//! Meshing the world's chunks and putting them on screen.
//!
//! A chunk's mesh is made by a job ([`ChunkJob`], [`mesh_chunk`]) from a copy of what it reads (its
//! blocks and the blocks round it, its states, its light and its neighbours'), so on the desktop
//! it is made on the async compute threads and the frame only copies and uploads; the browser makes
//! it in place, within the frame's budget ([`super::jobs`]).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use super::jobs::{MeshBudget, Work};
use super::*;
use crate::blocks::{MeshPart, MeshTables, Meshes, PartMaterials, insert_part};
use vox_core::light::ChunkLight;
use vox_core::predict::Region;
use vox_core::state::ChunkStates;

/// A chunk's six neighbours, as offsets in chunks; [`on_side`] and [`side_light_differs`] number
/// the sides in this order.
pub(crate) const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// The axis of side `side` and whether it is the high end.
fn side_axis(side: usize) -> (usize, bool) {
    let d = SIDES[side];
    let axis = (0..3).find(|&a| d[a] != 0).unwrap_or(0);
    (axis, d[axis] > 0)
}

/// Whether `cell` lies in its chunk's layer against side `side` (the cells a neighbour's faces on
/// that side look into).
pub(crate) fn on_side(cell: [i32; 3], side: usize) -> bool {
    let (axis, high) = side_axis(side);
    let l = cell[axis].rem_euclid(vox_core::CHUNK);
    if high { l == vox_core::CHUNK - 1 } else { l == 0 }
}

/// Whether two lights of one chunk differ anywhere in its layer against side `side`.
pub(crate) fn side_light_differs(a: &ChunkLight, b: &ChunkLight, side: usize) -> bool {
    if a.is_uniform() && b.is_uniform() {
        return a.get(0) != b.get(0);
    }
    let (axis, high) = side_axis(side);
    let n = vox_core::CHUNK;
    let layer = if high { n - 1 } else { 0 };
    // the layer's two other axes
    let (p, q) = ((axis + 1) % 3, (axis + 2) % 3);
    (0..n).any(|u| {
        (0..n).any(|v| {
            let mut c = [0; 3];
            c[axis] = layer;
            c[p] = u;
            c[q] = v;
            let i = vox_core::light::cell_index(c);
            a.get(i) != b.get(i)
        })
    })
}

/// The order the chunks waiting for a remesh are done in: nearest the camera first, ties by key.
/// `WorldClient::dirty` stays the source of truth (other code inserts into it); this only keeps
/// the order. A frame with nothing new does no scan and no sort, and a camera that moves
/// rebuilds the heap once (O(n)) instead of sorting every frame.
#[derive(Default)]
pub struct RemeshQueue {
    /// the camera chunk and heading ([`heading_of`]) the heap was ordered for; `None` before the
    /// first sync and after a reset
    camera: Option<(ChunkKey, Option<u8>)>,
    /// a min-heap by distance (`Reverse`), then by key
    heap: BinaryHeap<Reverse<(i64, ChunkKey)>>,
    /// the keys in `heap`. Always a subset of `dirty`: `pop` takes a key off here, and the
    /// caller takes it out of `dirty`; a reset empties both whenever `dirty` is cleared.
    queued: HashSet<ChunkKey>,
    /// keys `sync` has looked at (the tests count them: nothing is looked at when nothing changed)
    #[cfg_attr(not(test), allow(dead_code))]
    scanned: usize,
    /// the mesh jobs running, by chunk; a newer job for a chunk replaces (and cancels) an older one
    running: HashMap<ChunkKey, Work<Option<Meshes>>>,
    /// finished jobs not yet put on screen (the frame's budget ran out), oldest first
    done: VecDeque<(ChunkKey, Option<Meshes>)>,
}

impl RemeshQueue {
    /// Bring the queue in line with `dirty` as seen from `camera`. The queue never holds a key
    /// that `dirty` lacks, so with the same camera chunk a `dirty` of the same size is the same
    /// set, and nothing is scanned.
    pub fn sync(&mut self, dirty: &HashSet<ChunkKey>, camera: ChunkKey, heading: Option<u8>) {
        if self.camera != Some((camera, heading)) {
            self.camera = Some((camera, heading));
            self.count(dirty.len());
            self.queued = dirty.iter().copied().collect();
            self.heap = BinaryHeap::from(
                dirty.iter().map(|&k| Reverse((priority(k, camera, heading), k))).collect::<Vec<_>>(),
            );
        } else if dirty.len() != self.queued.len() {
            self.count(dirty.len());
            for &k in dirty {
                if !self.queued.contains(&k) {
                    self.queued.insert(k);
                    self.heap.push(Reverse((priority(k, camera, heading), k)));
                }
            }
        }
    }

    /// The nearest chunk, taken off the queue. Keys that have left `dirty` since they were
    /// queued are skipped. The caller takes the returned key out of `dirty`.
    pub fn pop(&mut self, dirty: &HashSet<ChunkKey>) -> Option<ChunkKey> {
        while let Some(Reverse((_, k))) = self.heap.pop() {
            self.queued.remove(&k);
            if dirty.contains(&k) {
                return Some(k);
            }
        }
        None
    }

    /// Forget the order, and every job. Call whenever `dirty` is cleared: keys may come back in its
    /// place, so the next sync must start again from `dirty`, and a job's mesh is of the old world.
    pub fn reset(&mut self) {
        self.camera = None;
        self.heap.clear();
        self.queued.clear();
        self.cancel();
    }

    /// Drops every job, running or finished, and returns their chunks (a caller that keeps the
    /// world puts them back in `dirty`, so they are meshed again).
    pub fn cancel(&mut self) -> Vec<ChunkKey> {
        let mut keys: Vec<ChunkKey> = self.running.drain().map(|(k, _)| k).collect();
        keys.extend(self.done.drain(..).map(|(k, _)| k));
        keys
    }

    /// Whether a mesh of chunk `k` is being made, or made and not yet on screen.
    pub fn running(&self, k: ChunkKey) -> bool {
        self.running.contains_key(&k) || self.done.iter().any(|(d, _)| *d == k)
    }

    /// No job running and none waiting to go on screen.
    pub fn idle(&self) -> bool {
        self.running.is_empty() && self.done.is_empty()
    }

    /// Drops any job for `k` (its chunk is gone, or a newer job takes its place).
    pub fn forget(&mut self, k: ChunkKey) {
        self.running.remove(&k);
        self.done.retain(|(d, _)| *d != k);
    }

    /// A job for `k`, in place of any older one.
    pub fn start(&mut self, k: ChunkKey, work: Work<Option<Meshes>>) {
        self.forget(k);
        self.running.insert(k, work);
    }

    /// Moves the jobs that have finished to `done`.
    pub fn collect(&mut self) {
        let finished: Vec<(ChunkKey, Option<Meshes>)> = self.running.iter_mut().filter_map(|(k, w)| w.poll().map(|m| (*k, m))).collect();
        for (k, m) in finished {
            self.running.remove(&k);
            self.done.push_back((k, m));
        }
    }

    /// The oldest finished job, taken.
    pub fn next_done(&mut self) -> Option<(ChunkKey, Option<Meshes>)> {
        self.done.pop_front()
    }

    /// How many jobs are running.
    pub fn running_count(&self) -> usize {
        self.running.len()
    }

    /// How many meshes are being made or waiting to go on screen.
    pub fn pending(&self) -> usize {
        self.running.len() + self.done.len()
    }

    fn count(&mut self, n: usize) {
        self.scanned += n;
    }
}

/// The camera's heading as one of eight sectors (0 is looking along -z, then a turn to the left
/// each 45 degrees, as `camera::facing` turns), or `None` for a yaw that is not a number. The
/// queue is ordered again only when the sector changes, so turning does not reorder it every frame.
pub(crate) fn heading_of(yaw: f32) -> Option<u8> {
    yaw.is_finite().then(|| (yaw / std::f32::consts::FRAC_PI_4).round().rem_euclid(8.0) as u8)
}

/// The order a chunk is meshed in, smallest first: its squared distance in chunks, and for a chunk
/// behind the heading four times that (as if twice as far), so what you look at fills in first.
/// The chunks within two of yours are never put back: you stand on them, whichever way you look.
fn priority(k: ChunkKey, camera: ChunkKey, heading: Option<u8>) -> i64 {
    let d2 = dist2(k, camera);
    let Some(h) = heading else { return d2 };
    if d2 <= 4 {
        return d2;
    }
    let a = f32::from(h) * std::f32::consts::FRAC_PI_4;
    let (fx, fz) = (-a.sin(), -a.cos());
    let (dx, dz) = ((i64::from(k.0[0]) - i64::from(camera.0[0])) as f32, (i64::from(k.0[2]) - i64::from(camera.0[2])) as f32);
    if dx * fx + dz * fz < 0.0 { d2.saturating_mul(4) } else { d2 }
}

/// The squared distance in chunks; `i64` so far-off chunks cannot overflow.
fn dist2(k: ChunkKey, camera: ChunkKey) -> i64 {
    (0..3)
        .map(|i| {
            let d = i64::from(k.0[i]) - i64::from(camera.0[i]);
            d * d
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(keys: &[[i32; 3]]) -> HashSet<ChunkKey> {
        keys.iter().map(|&k| ChunkKey(k)).collect()
    }

    /// pop everything, taking each key out of `dirty` as `remesh` does
    fn drain(q: &mut RemeshQueue, dirty: &mut HashSet<ChunkKey>) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        while let Some(k) = q.pop(dirty) {
            dirty.remove(&k);
            out.push(k.0);
        }
        out
    }

    #[test]
    fn chunks_nearest_first() {
        let mut dirty = set(&[[5, 0, 0], [1, 0, 0], [0, 3, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(drain(&mut q, &mut dirty), vec![[1, 0, 0], [0, 3, 0], [5, 0, 0]]);
    }

    #[test]
    fn chunks_ties_go_by_key() {
        // four chunks at the same distance: the order is by key, whatever the set's own order
        let mut dirty = set(&[[0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, 0, -1]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(drain(&mut q, &mut dirty), vec![[-1, 0, 0], [0, 0, -1], [0, 0, 1], [1, 0, 0]]);
    }

    #[test]
    fn chunks_removed_keys_are_skipped() {
        let mut dirty = set(&[[1, 0, 0], [2, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        dirty.remove(&ChunkKey([1, 0, 0]));
        assert_eq!(q.pop(&dirty), Some(ChunkKey([2, 0, 0])));
        dirty.remove(&ChunkKey([2, 0, 0]));
        assert_eq!(q.pop(&dirty), None);
    }

    #[test]
    fn chunks_camera_move_reorders() {
        let mut dirty = set(&[[0, 0, 0], [10, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        q.sync(&dirty, ChunkKey([10, 0, 0]), None);
        assert_eq!(drain(&mut q, &mut dirty), vec![[10, 0, 0], [0, 0, 0]]);
    }

    #[test]
    fn chunks_inserted_later_are_queued() {
        let mut dirty = set(&[[3, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        dirty.insert(ChunkKey([1, 0, 0]));
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(drain(&mut q, &mut dirty), vec![[1, 0, 0], [3, 0, 0]]);
    }

    #[test]
    fn chunks_ahead_come_before_chunks_as_far_behind() {
        // looking along -z (heading 0): ten chunks ahead before ten behind, and before seven behind;
        // the chunk next to you first whichever way it lies
        let mut dirty = set(&[[0, 0, 10], [0, 0, -10], [0, 0, 7], [0, 0, 1]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), Some(0));
        assert_eq!(drain(&mut q, &mut dirty), vec![[0, 0, 1], [0, 0, -10], [0, 0, 7], [0, 0, 10]]);
        // a quarter turn left looks along -x: the order follows it
        let mut dirty = set(&[[10, 0, 0], [-10, 0, 0]]);
        q.sync(&dirty, ChunkKey([0, 0, 0]), heading_of(std::f32::consts::FRAC_PI_2));
        assert_eq!(drain(&mut q, &mut dirty), vec![[-10, 0, 0], [10, 0, 0]]);
        assert_eq!(heading_of(f32::NAN), None);
        assert_eq!(heading_of(-std::f32::consts::FRAC_PI_4), Some(7));
    }

    #[test]
    fn chunks_no_scan_when_nothing_changed() {
        let mut dirty = set(&[[1, 0, 0], [2, 0, 0], [3, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        let scanned = q.scanned;
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(q.scanned, scanned, "same camera and size: no look at the keys");
        // taking one out (as remesh does) keeps the queue and `dirty` the same size
        let k = q.pop(&dirty).unwrap();
        dirty.remove(&k);
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(q.scanned, scanned, "a chunk meshed: still no scan");
    }

    #[test]
    fn chunks_reset_starts_again_from_dirty() {
        let mut dirty = set(&[[1, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        // a reset clears `dirty`; a new key takes its place, so the sizes match by chance
        q.reset();
        dirty.clear();
        dirty.insert(ChunkKey([2, 0, 0]));
        q.sync(&dirty, ChunkKey([0, 0, 0]), None);
        assert_eq!(drain(&mut q, &mut dirty), vec![[2, 0, 0]]);
    }
}

/// Rebuild the meshes of chunks that changed, nearest to you first. The frame takes away the meshes
/// of chunks dropped past the view, puts finished meshes on screen, and starts jobs for the chunks
/// waiting, within the main thread's share of the frame ([`crate::detail::Detail::mesh_budget_ms`],
/// shared with the far rings through [`MeshBudget`]): a world arriving all at once fills in over a
/// few frames instead of stopping the game. (At least one mesh goes on screen, and one job starts,
/// each frame.) On the desktop the jobs run on the async compute threads, as many at once as
/// [`super::jobs::most_running`] says; in the browser each runs in place.
#[allow(clippy::too_many_arguments)]
pub fn remesh(
    detail: Option<Res<crate::detail::Detail>>,
    frame: Option<Res<bevy::diagnostic::FrameCount>>,
    shared: Option<ResMut<MeshBudget>>,
    mut own: Local<MeshBudget>,
    mut w: ResMut<WorldClient>,
    blocks: Res<crate::blocks::Blocks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut block_mats: ResMut<Assets<crate::blocks::BlockMaterial>>,
    mut commands: Commands,
    mut backlog: Local<(usize, f64, f64, u32)>,
) {
    // the backlog is read once a second (the performance record): keep it true when idle too. It
    // counts the chunks waiting and the meshes being made
    let waiting = u32::try_from(w.dirty.len() + w.remesh.pending()).unwrap_or(u32::MAX);
    if w.stats.mesh_backlog != waiting {
        w.stats.mesh_backlog = waiting;
    }
    if !w.ready || (w.dirty.is_empty() && w.dropped.is_empty() && w.remesh.idle()) {
        return;
    }
    // The world's blocks carry light (`ATTRIBUTE_BLOCK_LIGHT`), so the shader reads it:
    // `BlockExt::params.w` is the switch (docs/design/light.md 2.7). It is set here, in the game's
    // own meshing system, rather than where the material is made, because the avatar shares that
    // material and passes no light: for it the switch stays 0 and the look is unchanged. (Read
    // first: taking it mutably marks the material changed every frame.)
    if block_mats.get(&blocks.world_solid).is_some_and(|m| m.extension.params.w != 1.0)
        && let Some(mut m) = block_mats.get_mut(&blocks.world_solid)
    {
        m.extension.params.w = 1.0;
    }
    let Some(tables) = blocks.tables.clone() else { return };
    let mut budget = shared;
    let budget: &mut MeshBudget = match budget.as_deref_mut() {
        Some(b) => b,
        None => &mut own,
    };
    let started = Instant::now();
    let total = Duration::from_millis(u64::from(crate::detail::Detail::of(detail.as_deref()).mesh_budget_ms));
    let left = budget.left(frame.map(|f| f.0), total);
    // a plain borrow, so the queue and `dirty` can be used at once
    let w = &mut *w;
    if backlog.0 == 0 {
        *backlog = (w.dirty.len().max(1), w.now(), 0.0, 0);
    }

    // the chunks dropped past the view: their meshes go now (unless the chunk came back since)
    for k in std::mem::take(&mut w.dropped) {
        if w.view.confirmed.chunk(k).is_some() {
            continue;
        }
        w.remesh.forget(k);
        w.dirty.remove(&k);
        if let Some(e) = w.meshes.remove(&k) {
            commands.entity(e).try_despawn();
        }
    }

    // finished meshes on screen, oldest first
    w.remesh.collect();
    let mut shown = 0;
    while shown == 0 || started.elapsed() < left {
        let Some((k, made)) = w.remesh.next_done() else { break };
        shown += 1;
        let old = match made {
            Some(m) => {
                let e = spawn_meshes(k, m, &blocks, &mut meshes, &mut commands);
                w.meshes.insert(k, e)
            }
            None => w.meshes.remove(&k),
        };
        // the far rings hand this chunk over to its own mesh (`far_rings`); bounded by the chunks
        // in view, and taken each frame
        w.meshed_now.push(k);
        if let Some(e) = old {
            commands.entity(e).try_despawn();
        }
    }

    // jobs for the chunks waiting, nearest first
    let here = ChunkKey::of(w.body.pos.map(|v| v.floor() as i32));
    w.remesh.sync(&w.dirty, here, heading_of(w.cam_yaw));
    let most = super::jobs::most_running();
    let mut begun = 0;
    while w.remesh.running_count() < most && (begun == 0 || started.elapsed() < left) {
        let Some(k) = w.remesh.pop(&w.dirty) else { break };
        w.dirty.remove(&k);
        // (a chunk the server hasn't got may still hold your own pending blocks)
        if w.view.confirmed.chunk(k).is_none() && w.view.pending() == 0 {
            w.remesh.forget(k);
            if let Some(e) = w.meshes.remove(&k) {
                commands.entity(e).try_despawn();
            }
            continue;
        }
        begun += 1;
        let job = w.chunk_job(k, tables.clone());
        w.remesh.start(k, Work::start(move || mesh_chunk(&job)));
    }

    let spent = started.elapsed();
    budget.spend(spent);
    backlog.2 += spent.as_secs_f64();
    // the session record reads these (`LinkStats`): this pass's time, and what still waits
    w.stats.mesh_ms += spent.as_secs_f32() * 1000.0;
    w.stats.total.mesh_ms += spent.as_secs_f64() * 1000.0;
    w.stats.mesh_backlog = u32::try_from(w.dirty.len() + w.remesh.pending()).unwrap_or(u32::MAX);
    backlog.3 += 1;
    if w.dirty.is_empty() && w.remesh.idle() {
        let (count, since, work, frames) = std::mem::take(&mut *backlog);
        if count > 16 {
            crate::note!(
                "[world] meshed {count} chunks: {:.0} ms of the frame's time over {frames} frames ({:.0} ms)",
                work * 1000.0,
                (w.now() - since) * 1000.0
            );
        }
    }
}

/// The char level a block's `Char` state shows, for the mesh's mood bits (`blocks::mesh_cells`):
/// 0 for none, then thirds of 1..=255. A burning cell has no char until it chars.
pub fn char_mood(value: u16) -> u8 {
    match value {
        0 => 0,
        1..=85 => 1,
        86..=170 => 2,
        _ => 3,
    }
}

/// The wet level a block's `Wet` state shows (the mood's wet bits, `blocks::with_mood`): 0 for
/// dry, then 1..=5, 6..=11 and 12.. (the state counts sixteenths of a block) as 1, 2 and 3.
pub fn wet_level(value: u16) -> u8 {
    match value {
        0 => 0,
        1..=5 => 1,
        6..=11 => 2,
        _ => 3,
    }
}

/// The mood bits a block's states give its opaque faces (`blocks::with_mood`): the char level,
/// the snow bit, the wet level and the charged bit. Charged is one bit, so any strength sets it.
pub fn state_mood(char_value: u16, snow: u16, wet: u16, charged: u16) -> u8 {
    char_mood(char_value) | u8::from(snow > 0) << 3 | wet_level(wet) << 4 | u8::from(charged > 0) << 6
}

/// Whether a state changing from `old` to `new` changes what the chunk's opaque mesh shows: the
/// char level, the snow bit, the wet level, or Charged turning on or off (one bit in the mesh, so
/// a change of strength does not remesh). Burning draws in the fire overlay (no remesh);
/// PlantChar is drawn by the plant (no remesh).
pub fn state_marks(old: u16, new: u16, kind: vox_core::state::Kind) -> bool {
    use vox_core::state::Kind;
    match kind {
        Kind::Char => char_mood(old) != char_mood(new),
        Kind::Snow => (old > 0) != (new > 0),
        Kind::Wet => wet_level(old) != wet_level(new),
        Kind::Charged => (old > 0) != (new > 0),
        Kind::Burning | Kind::PlantChar => false,
    }
}

/// The speed of a planet river's flow, in the mesher's units (1 is full speed). A starting point,
/// tuned by eye in the witness beads (docs/design/water.md section 5).
const RIVER_SPEED: f32 = 0.5;

/// Each block's flow from a planet's river: `Planet::water_at`'s `flow` as a unit direction times
/// [`RIVER_SPEED`], or `[0, 0]` where the column has none. It is read once per 4 by 4 columns and
/// kept for the chunk, so a chunk asks the planet 16 times, not 256 (docs/design/water.md section 8).
fn river_flow(planet: Option<(&vox_core::planet::Planet, [i32; 2])>) -> impl Fn(IVec3) -> [f32; 2] + '_ {
    let cache = std::cell::RefCell::new(std::collections::HashMap::<(i32, i32), [f32; 2]>::new());
    move |p: IVec3| {
        let Some((planet, origin)) = planet else { return [0.0; 2] };
        let cell = (p.x.div_euclid(4), p.z.div_euclid(4));
        let known = cache.borrow().get(&cell).copied();
        if let Some(f) = known {
            return f;
        }
        let at = planet.water_at(origin[0].saturating_add(cell.0.saturating_mul(4)), origin[1].saturating_add(cell.1.saturating_mul(4)));
        let f = match at {
            Some(col) if col.flow != [0, 0] => {
                let (x, z) = (f32::from(col.flow[0]), f32::from(col.flow[1]));
                let m = x.hypot(z);
                [x / m * RIVER_SPEED, z / m * RIVER_SPEED]
            }
            _ => [0.0; 2],
        };
        cache.borrow_mut().insert(cell, f);
        f
    }
}

/// How far below a chunk its mesh reads: a water face's depth looks down
/// [`crate::blocks::MAX_DEPTH`] blocks.
const BELOW: i32 = crate::blocks::MAX_DEPTH;
/// How far above a chunk its mesh reads: a top face's shelter test looks up
/// [`crate::blocks::SHELTER_UP`] blocks.
const ABOVE: i32 = crate::blocks::SHELTER_UP;

/// Everything one chunk's mesh is made from, copied out of the world so the mesh can be made away
/// from it ([`mesh_chunk`]). Taking one costs the clones of the chunks it touches (a uniform chunk
/// is a few bytes) and of a few shared pointers.
pub(crate) struct ChunkJob {
    key: ChunkKey,
    /// the chunk, a block all round it, [`BELOW`] blocks under it and [`ABOVE`] over it, as you see
    /// them (your own edits on top)
    region: Region,
    remap: Arc<Vec<u16>>,
    missing: u16,
    states: Option<ChunkStates>,
    /// cells of the chunk where your own edits show another block: their states read 0, as
    /// `View::state` says
    stale_states: Vec<[i32; 3]>,
    /// the light of the chunk and of its six neighbours, those this client holds (the rest are
    /// open): a face reads the cell in front of it, which on the chunk's edge is the neighbour's
    lights: Vec<(ChunkKey, Arc<ChunkLight>)>,
    planet: Option<(Arc<vox_core::planet::Planet>, [i32; 2])>,
    tables: Arc<MeshTables>,
}

impl WorldClient {
    /// The job that meshes chunk `k` as the world stands now.
    pub(crate) fn chunk_job(&self, k: ChunkKey, tables: Arc<MeshTables>) -> ChunkJob {
        let n = vox_core::CHUNK;
        let o = k.origin();
        let region = self.view.region([o[0] - 1, o[1] - BELOW, o[2] - 1], [n + 2, n + BELOW + ABOVE, n + 2]);
        let states = self.view.confirmed.states(k).cloned();
        let stale_states = if states.is_some() { self.view.pending_changes_in(k) } else { Vec::new() };
        let lights = std::iter::once(k)
            .chain(SIDES.iter().map(|d| ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(d[i])))))
            .filter_map(|c| self.light.get(&c).map(|l| (c, l.clone())))
            .collect();
        let planet = match self.biomes.source.as_ref() {
            Some(vox_core::biome::Source::Planet { planet, origin, .. }) => Some((planet.clone(), *origin)),
            _ => None,
        };
        ChunkJob { key: k, region, remap: self.remap.clone(), missing: self.missing, states, stale_states, lights, planet, tables }
    }
}

/// A chunk's mesh, from its job: `None` when it has no face at all (no blocks, or only blocks no
/// face of which can be seen: buried rock, which is most of a view). Pure, so it runs on any thread.
pub(crate) fn mesh_chunk(job: &ChunkJob) -> Option<Meshes> {
    let n = vox_core::CHUNK;
    let k = job.key;
    let o = IVec3::from(k.origin());
    let tables = &*job.tables;
    let lo = IVec3::from(job.region.lo());
    let size = IVec3::from(job.region.size());
    let mut grid = Vec::new();
    job.region.copy_into(&mut grid);
    // the server's ids to this app's, once for every cell
    for b in grid.iter_mut() {
        if *b != 0 {
            *b = job.remap.get(*b as usize).copied().unwrap_or(job.missing);
        }
    }
    let grid = &grid[..];
    // every block the mesher reads lies in the region (see BELOW and ABOVE); past it is air
    let get = move |p: IVec3| {
        let l = p - lo;
        if l.cmpge(IVec3::ZERO).all() && l.cmplt(size).all() { grid[((l.y * size.z + l.z) * size.x + l.x) as usize] } else { 0 }
    };
    let get = &get;
    // Any blocks at all, and whether every one of them, and every block next to the chunk's sides,
    // hides the faces it touches (`MeshTables::seals`): then no face can be seen, and the mesher's
    // pass over every cell is skipped. A third of the cost of meshing the chunk, at most.
    let mut any = false;
    let mut sealed = true;
    for y in -1..=n {
        for z in -1..=n {
            for x in -1..=n {
                let inside = [x, y, z].iter().filter(|v| (0..n).contains(*v)).count();
                // an edge or corner of the padding: no face looks into it
                if inside < 2 {
                    continue;
                }
                let b = get(o + IVec3::new(x, y, z));
                any |= inside == 3 && b != 0;
                sealed &= tables.seals(b);
            }
        }
    }
    if !any || sealed {
        return None;
    }
    // the chunk's own blocks, y then z then x, air skipped
    let cells = (0..n)
        .flat_map(move |y| (0..n).flat_map(move |z| (0..n).map(move |x| o + IVec3::new(x, y, z))))
        .filter_map(move |p| match get(p) {
            0 => None,
            b => Some((p, b)),
        });
    // the mood: char, snow, wet and charged from the chunk's states. Only the chunk's own cells
    // need them: of a neighbour's cell the mesher reads only the light (see `mood` below)
    let last_mood = std::cell::Cell::new((IVec3::splat(i32::MIN), 0u8));
    let mood_bits = |p: IVec3| {
        let Some(st) = &job.states else { return 0 };
        let c = p.to_array();
        if ChunkKey::of(c) != k {
            return 0;
        }
        // mesh_cells asks for each face of a cell in turn, so the last cell's answer is kept
        let (last, m) = last_mood.get();
        if last == p {
            return m;
        }
        let m = if job.stale_states.contains(&c) {
            0
        } else {
            use vox_core::state::Kind;
            let i = vox_core::light::cell_index(c);
            state_mood(st.get(i, Kind::Char), st.get(i, Kind::Snow), st.get(i, Kind::Wet), st.get(i, Kind::Charged))
        };
        last_mood.set((p, m));
        m
    };
    // a cell's light, one byte (sky high nibble, block low), from the light of the chunk it is in;
    // a chunk this client has no light for is open, which is what the server serves until its pass
    // lands and what it sends nothing for (docs/design/light.md 2.7)
    let light_at = |p: IVec3| {
        let c = p.to_array();
        let ck = ChunkKey::of(c);
        match job.lights.iter().find(|(lk, _)| *lk == ck) {
            Some((_, l)) => {
                let (sky, block) = l.get(vox_core::light::cell_index(c));
                sky << 4 | block
            }
            None => 15 << 4,
        }
    };
    // the mesher's mood is the low byte and the light the high byte (`blocks::mesh_cells`)
    let mood = |p: IVec3| u16::from(mood_bits(p)) | u16::from(light_at(p)) << 8;
    let flow_hint = river_flow(job.planet.as_ref().map(|(p, origin)| (&**p, *origin)));
    let m = crate::blocks::mesh_cells_with_flow(cells, get, mood, &flow_hint, tables, true);
    if m.opaque.faces() + m.glass.faces() + m.water.faces() + m.flame.faces() == 0 {
        return None;
    }
    Some(m)
}

/// Puts a chunk's mesh on screen: a [`ChunkMesh`] entity with a child for each part that has
/// faces. Returns the entity.
pub(super) fn spawn_meshes(k: ChunkKey, m: Meshes, blocks: &crate::blocks::Blocks, meshes: &mut Assets<Mesh>, commands: &mut Commands) -> Entity {
    let Meshes { opaque, glass, water, flame } = m;
    let e = commands
        .spawn((ChunkMesh, Transform::default(), Visibility::default(), Name::new(format!("chunk {:?}", k.0))))
        .id();
    // (the parts' data lives only on the GPU, so their bounds are taken from the data: `insert_part`)
    let mats = PartMaterials::of(blocks);
    commands.entity(e).with_children(|c| {
        if opaque.faces() > 0 {
            insert_part(&mut c.spawn_empty(), &mats, meshes, MeshPart::Solid, opaque);
        }
        if glass.faces() > 0 {
            insert_part(&mut c.spawn_empty(), &mats, meshes, MeshPart::Glass, glass);
        }
        if flame.faces() > 0 {
            insert_part(&mut c.spawn_empty(), &mats, meshes, MeshPart::Flame, flame);
        }
        if water.faces() > 0 {
            insert_part(&mut c.spawn_empty(), &mats, meshes, MeshPart::Water, water);
        }
    });
    e
}

#[cfg(test)]
mod mood_tests {
    use super::*;
    use vox_core::state::Kind;

    #[test]
    fn char_levels_are_thirds_of_the_range() {
        let levels: Vec<u8> = [0u16, 1, 85, 86, 170, 171, 255].iter().map(|&v| char_mood(v)).collect();
        assert_eq!(levels, vec![0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(char_mood(u16::MAX), 3, "a value past 255 is the top level");
    }

    #[test]
    fn wet_levels_are_thirds_of_sixteen() {
        let levels: Vec<u8> = [0u16, 1, 5, 6, 11, 12, 16].iter().map(|&v| wet_level(v)).collect();
        assert_eq!(levels, vec![0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn a_wet_level_change_remeshes_and_a_change_within_one_does_not() {
        assert!(state_marks(0, 1, Kind::Wet), "a puddle starts");
        assert!(!state_marks(1, 5, Kind::Wet), "same level: no remesh");
        assert!(state_marks(5, 6, Kind::Wet), "level 2 starts");
        assert!(state_marks(16, 0, Kind::Wet), "dried");
    }

    #[test]
    fn a_char_or_snow_change_remeshes_but_burning_does_not() {
        assert!(state_marks(0, 1, Kind::Char), "charring starts");
        assert!(!state_marks(1, 2, Kind::Char), "same level: no remesh");
        assert!(state_marks(200, 0, Kind::Char), "char cleared");
        assert!(state_marks(0, 5, Kind::Snow), "snow arrives");
        assert!(!state_marks(3, 7, Kind::Snow), "more snow, same bit");
        assert!(state_marks(5, 0, Kind::Snow), "snow melts");
        assert!(!state_marks(0, 200, Kind::Burning), "fire is an overlay");
        assert!(!state_marks(0, 5, Kind::PlantChar), "plants are drawn by the plant");
    }

    #[test]
    fn a_charge_on_or_off_remeshes_and_a_change_of_strength_does_not() {
        assert!(state_marks(0, 1, Kind::Charged), "a charge arrives: the lit face shows");
        assert!(!state_marks(3, 9, Kind::Charged), "a stronger charge is the same bit");
        assert!(state_marks(4, 0, Kind::Charged), "the charge leaves");
    }

    #[test]
    fn a_charged_state_sets_the_mood_bit_at_any_strength() {
        assert_eq!(state_mood(0, 0, 0, 0), 0, "no states, no mood");
        assert_eq!(state_mood(0, 0, 0, 1), 0b100_0000, "the lowest strength sets the bit");
        assert_eq!(state_mood(0, 0, 0, 15), 0b100_0000, "and the highest");
        assert_eq!(
            crate::blocks::with_mood(0, state_mood(0, 0, 0, 7)) & crate::blocks::CHARGED_BIT,
            crate::blocks::CHARGED_BIT,
            "and the face carries it"
        );
        assert_eq!(state_mood(200, 5, 6, 0), char_mood(200) | 0b1000 | (wet_level(6) << 4), "the other states are as before");
    }
}

#[cfg(test)]
mod river_tests {
    use super::*;
    use vox_core::planet::{Params, Planet};

    /// The flow of a column's `water_at` `flow` (or `[0, 0]` for a column with no water), as the
    /// mesher should draw it: its unit direction times the speed. A lake, the sea and dry land
    /// have none.
    fn expected(flow: [i8; 2]) -> [f32; 2] {
        if flow == [0, 0] {
            return [0.0; 2];
        }
        let (x, z) = (f32::from(flow[0]), f32::from(flow[1]));
        let m = x.hypot(z);
        [x / m * RIVER_SPEED, z / m * RIVER_SPEED]
    }

    /// `Planet::water_at`'s flow at `(x, z)`, `[0, 0]` where the column is dry.
    fn flow_at(planet: &Planet, x: i32, z: i32) -> [i8; 2] {
        planet.water_at(x, z).map_or([0, 0], |c| c.flow)
    }

    #[test]
    fn a_river_block_takes_the_flow_at_its_four_by_four_corner() {
        // a 200 by 200 tile planet with no bends has rivers (the ground's own test uses it too);
        // the samples are cell centres, as there. A smaller planet has none.
        let planet = Planet::new(7, [200, 200], Params { landform_permille: 0, ..Params::default() }).unwrap();
        let c = i64::from(planet.cell);
        let centre = |cx: usize, cy: usize| ((cx as i64 * c + c / 2 - 512) as i32, (cy as i64 * c + c / 2 - 512) as i32);
        // the first river corner (stopping early), and the first dry one
        let mut river = None;
        let mut dry = None;
        'scan: for cy in 0..planet.grid[1] {
            for cx in 0..planet.grid[0] {
                let (x, z) = centre(cx, cy);
                match planet.water_at(x, z) {
                    Some(w) if w.flow != [0, 0] && river.is_none() => river = Some((x, z)),
                    None if dry.is_none() => dry = Some((x, z)),
                    _ => {}
                }
                if river.is_some() && dry.is_some() {
                    break 'scan;
                }
            }
        }
        let (rx, rz) = river.expect("the planet has a river");
        // the tile's origin is the river's corner, so the chunk's block (0, 0) is that corner
        let flow = river_flow(Some((&planet, [rx, rz])));
        let want = expected(flow_at(&planet, rx, rz));
        assert_ne!(want, [0.0; 2]);
        // every block in the 4 by 4 cell shares the corner's flow, and the cell's neighbours
        // on each side are sampled at their own corners, the div_euclid for a negative block too
        for p in [IVec3::new(0, 0, 0), IVec3::new(3, 5, 3), IVec3::new(2, -7, 1)] {
            assert_eq!(flow(p), want, "block {p}");
        }
        for (p, at) in [(IVec3::new(4, 0, 0), (rx + 4, rz)), (IVec3::new(-1, 0, 0), (rx - 4, rz))] {
            assert_eq!(flow(p), expected(flow_at(&planet, at.0, at.1)), "block {p}");
        }
        // a dry corner, and no planet at all, give no flow
        let (dx, dz) = dry.expect("the planet has dry land");
        assert_eq!(river_flow(Some((&planet, [dx, dz])))(IVec3::ZERO), [0.0; 2]);
        assert_eq!(river_flow(None)(IVec3::ZERO), [0.0; 2]);
    }
}

#[cfg(test)]
mod job_tests {
    use super::*;
    use crate::blocks::{MeshData, mesh_cells_with_flow};
    use crate::materials::MaterialIndex;

    /// The tables of the test palette, with a rectangle for every face name so every face is drawn.
    fn tables_for(pal: &crate::blocks::Palette) -> MeshTables {
        let mut rects = HashMap::new();
        for d in &pal.defs {
            for name in [d.top.as_str(), d.side(), d.bottom()].into_iter().chain(d.side_covered.as_deref()) {
                rects.insert(name.to_string(), [0.0, 0.0, 1.0, 1.0]);
            }
        }
        MeshTables::new(pal, &rects, &MaterialIndex::empty())
    }

    /// The server id of the first name containing `part`.
    fn sid(w: &WorldClient, part: &str) -> u16 {
        w.names.iter().position(|n| n.contains(part)).map(|i| i as u16 + 1).unwrap_or_else(|| panic!("no block like {part}"))
    }

    /// What the mesher makes reading the world directly, as the frame used to: every block, state
    /// and light from the client itself, the light of each cell from the chunk it is in.
    fn reference(w: &WorldClient, k: ChunkKey, tables: &MeshTables) -> Meshes {
        let n = vox_core::CHUNK;
        let o = IVec3::from(k.origin());
        let get = |p: IVec3| w.local(w.view.get(p.to_array()));
        let cells: Vec<(IVec3, u16)> = (0..n)
            .flat_map(|y| (0..n).flat_map(move |z| (0..n).map(move |x| o + IVec3::new(x, y, z))))
            .filter_map(|p| match get(p) {
                0 => None,
                b => Some((p, b)),
            })
            .collect();
        let mood = |p: IVec3| {
            let c = p.to_array();
            use vox_core::state::Kind;
            let bits = if ChunkKey::of(c) == k {
                state_mood(w.view.state(c, Kind::Char), w.view.state(c, Kind::Snow), w.view.state(c, Kind::Wet), w.view.state(c, Kind::Charged))
            } else {
                0
            };
            let (sky, block) = w.light_at(c);
            u16::from(bits) | u16::from(sky << 4 | block) << 8
        };
        mesh_cells_with_flow(cells, get, mood, |_| [0.0; 2], tables, true)
    }

    fn same(a: &MeshData, b: &MeshData, what: &str) {
        assert_eq!(a.pos, b.pos, "{what}: positions");
        assert_eq!(a.idx, b.idx, "{what}: indices");
        assert_eq!(a.col, b.col, "{what}: colours");
        assert_eq!(a.slot, b.slot, "{what}: slots");
        assert_eq!(a.mood, b.mood, "{what}: moods");
        assert_eq!(a.light, b.light, "{what}: light");
        assert_eq!(a.local, b.local, "{what}: places");
    }

    /// A client whose world is rough ground with water, glass, shaped blocks and a cave round
    /// chunk [0, 0, 0], with light for the chunk and one neighbour and a pending edit.
    fn rough_world() -> (WorldClient, crate::blocks::Palette) {
        let (mut w, pal) = WorldClient::merged_for_test();
        let bounds = vox_core::Bounds { lo: [-1024, -1024, -1024], hi: [1024, 1024, 1024] };
        let mut world = vox_core::World::new(bounds, w.names.len() as u16);
        let ids = ["stone", "dirt", "grass", "glass", "water_8", "water_3", "_slab", "_stairs", "_fence", "leaves"].map(|p| sid(&w, p));
        let mut s = 0x9e37_79b9u32;
        let mut rand = move || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        for x in -40..72 {
            for z in -40..72 {
                let h = 10 + ((x as f32 * 0.21).sin() * 6.0 + (z as f32 * 0.13).cos() * 7.0) as i32;
                for y in -40..h.min(80) {
                    // a cave, open to the sky through a shaft
                    if (8..20).contains(&x) && (8..20).contains(&z) && (0..6).contains(&y) || ((12..15).contains(&x) && (12..15).contains(&z) && y >= 0) {
                        continue;
                    }
                    let b = if y == h - 1 { ids[2] } else if y > h - 4 { ids[1] } else { ids[0] };
                    world.set([x, y, z], b);
                }
                // something on top now and then
                let r = rand();
                if r % 7 == 0 {
                    world.set([x, h, z], ids[3 + (r as usize / 7) % 7]);
                }
            }
        }
        w.view = vox_core::predict::View::new(world);
        let mut l = ChunkLight::uniform(15, 0);
        for i in 0..2000u16 {
            l.set(i * 13 % 32768, (i % 16) as u8, (i % 7) as u8);
        }
        w.chunk_light(ChunkKey([0, 0, 0]), l.clone());
        w.chunk_light(ChunkKey([1, 0, 0]), l);
        w.view.edit([5, 30, 5], ids[0]).expect("an edit in the air above");
        (w, pal)
    }

    #[test]
    fn a_job_meshes_what_reading_the_world_directly_meshes() {
        let (w, pal) = rough_world();
        let tables = Arc::new(tables_for(&pal));
        for k in [[0, 0, 0], [1, 0, 0], [0, -1, 0], [-1, 0, 1], [1, 1, 1]].map(ChunkKey) {
            let made = mesh_chunk(&w.chunk_job(k, tables.clone()));
            let want = reference(&w, k, &tables);
            let faces = want.opaque.faces() + want.glass.faces() + want.water.faces() + want.flame.faces();
            match made {
                None => assert_eq!(faces, 0, "{k:?}: no mesh, so no faces"),
                Some(m) => {
                    assert!(faces > 0, "{k:?}");
                    same(&m.opaque, &want.opaque, "opaque");
                    same(&m.glass, &want.glass, "glass");
                    same(&m.water, &want.water, "water");
                    same(&m.flame, &want.flame, "flame");
                }
            }
        }
    }

    #[test]
    fn buried_rock_is_not_meshed_and_neither_is_air() {
        let (mut w, pal) = WorldClient::merged_for_test();
        let tables = Arc::new(tables_for(&pal));
        let bounds = vox_core::Bounds { lo: [-1024, -1024, -1024], hi: [1024, 1024, 1024] };
        let mut world = vox_core::World::new(bounds, w.names.len() as u16);
        let stone = sid(&w, "stone");
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    world.put_chunk(ChunkKey([x, y, z]), vox_core::world::Chunk::filled(stone));
                }
            }
        }
        w.view = vox_core::predict::View::new(world);
        assert!(mesh_chunk(&w.chunk_job(ChunkKey([0, 0, 0]), tables.clone())).is_none(), "sealed all round");
        assert!(mesh_chunk(&w.chunk_job(ChunkKey([5, 5, 5]), tables.clone())).is_none(), "air");
        // one hole next to a side: the chunk has faces there
        w.view.confirmed.set([32, 4, 4], 0);
        let m = mesh_chunk(&w.chunk_job(ChunkKey([0, 0, 0]), tables.clone())).expect("a face toward the hole");
        assert_eq!(m.opaque.faces(), 1);
        // and the chunk at the edge of what is held faces the air past it
        assert!(mesh_chunk(&w.chunk_job(ChunkKey([1, 0, 0]), tables)).is_some());
    }

    #[test]
    fn sides_and_their_light() {
        assert!(on_side([31, 5, 5], 0) && on_side([0, 5, 5], 1) && on_side([5, 31, 5], 2) && on_side([5, 0, 5], 3));
        assert!(on_side([5, 5, 31], 4) && on_side([5, 5, -32], 5) && on_side([-1, 0, 0], 0));
        assert!(!on_side([30, 5, 5], 0) && !on_side([31, 5, 5], 1));
        let open = ChunkLight::uniform(15, 0);
        assert!(!side_light_differs(&open, &ChunkLight::uniform(15, 0), 0));
        assert!(side_light_differs(&open, &ChunkLight::uniform(0, 0), 3));
        let mut lit = ChunkLight::uniform(15, 0);
        lit.set(vox_core::light::cell_index([31, 7, 9]), 3, 3);
        assert!(side_light_differs(&open, &lit, 0), "the +x layer");
        for side in 1..6 {
            assert!(!side_light_differs(&open, &lit, side), "side {side}");
        }
    }

    #[test]
    fn light_remeshes_only_chunks_with_faces_and_the_neighbours_it_touches() {
        let mut w = WorldClient::new(None, "test".into());
        let k = ChunkKey([0, 0, 0]);
        let east = ChunkKey([1, 0, 0]);
        let west = ChunkKey([-1, 0, 0]);
        // no mesh anywhere: buried rock gains nothing from light
        w.chunk_light(k, ChunkLight::uniform(0, 0));
        assert!(w.dirty.is_empty());
        // meshes with faces: the chunk, and the neighbour whose side now reads other light
        w.meshes.insert(k, Entity::PLACEHOLDER);
        w.meshes.insert(east, Entity::PLACEHOLDER);
        w.meshes.insert(west, Entity::PLACEHOLDER);
        let mut l = ChunkLight::uniform(0, 0);
        l.set(vox_core::light::cell_index([31, 1, 1]), 9, 0);
        w.chunk_light(k, l);
        assert!(w.dirty.contains(&k) && w.dirty.contains(&east));
        assert!(!w.dirty.contains(&west), "the -x side is as dark as before");
    }
}
