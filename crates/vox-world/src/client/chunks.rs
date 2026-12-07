//! Meshing the world's chunks and putting them on screen.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use super::*;
use crate::blocks::{MeshPart, PartMaterials, insert_part};

/// The order the chunks waiting for a remesh are done in: nearest the camera first, ties by key.
/// `WorldClient::dirty` stays the source of truth (other code inserts into it); this only keeps
/// the order. A frame with nothing new does no scan and no sort, and a camera that moves
/// rebuilds the heap once (O(n)) instead of sorting every frame.
#[derive(Default)]
pub struct RemeshQueue {
    /// the camera chunk the heap was ordered for; `None` before the first sync and after a reset
    camera: Option<ChunkKey>,
    /// a min-heap by distance (`Reverse`), then by key
    heap: BinaryHeap<Reverse<(i64, ChunkKey)>>,
    /// the keys in `heap`. Always a subset of `dirty`: `pop` takes a key off here, and the
    /// caller takes it out of `dirty`; a reset empties both whenever `dirty` is cleared.
    queued: HashSet<ChunkKey>,
    /// keys `sync` has looked at (the tests count them: nothing is looked at when nothing changed)
    #[cfg_attr(not(test), allow(dead_code))]
    scanned: usize,
}

impl RemeshQueue {
    /// Bring the queue in line with `dirty` as seen from `camera`. The queue never holds a key
    /// that `dirty` lacks, so with the same camera chunk a `dirty` of the same size is the same
    /// set, and nothing is scanned.
    pub fn sync(&mut self, dirty: &HashSet<ChunkKey>, camera: ChunkKey) {
        if self.camera != Some(camera) {
            self.camera = Some(camera);
            self.count(dirty.len());
            self.queued = dirty.iter().copied().collect();
            self.heap = BinaryHeap::from(
                dirty.iter().map(|&k| Reverse((dist2(k, camera), k))).collect::<Vec<_>>(),
            );
        } else if dirty.len() != self.queued.len() {
            self.count(dirty.len());
            for &k in dirty {
                if !self.queued.contains(&k) {
                    self.queued.insert(k);
                    self.heap.push(Reverse((dist2(k, camera), k)));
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

    /// Forget the order. Call whenever `dirty` is cleared: keys may come back in its place, so
    /// the next sync must start again from `dirty`.
    pub fn reset(&mut self) {
        self.camera = None;
        self.heap.clear();
        self.queued.clear();
    }

    fn count(&mut self, n: usize) {
        self.scanned += n;
    }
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
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(drain(&mut q, &mut dirty), vec![[1, 0, 0], [0, 3, 0], [5, 0, 0]]);
    }

    #[test]
    fn chunks_ties_go_by_key() {
        // four chunks at the same distance: the order is by key, whatever the set's own order
        let mut dirty = set(&[[0, 0, 1], [1, 0, 0], [-1, 0, 0], [0, 0, -1]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(drain(&mut q, &mut dirty), vec![[-1, 0, 0], [0, 0, -1], [0, 0, 1], [1, 0, 0]]);
    }

    #[test]
    fn chunks_removed_keys_are_skipped() {
        let mut dirty = set(&[[1, 0, 0], [2, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        dirty.remove(&ChunkKey([1, 0, 0]));
        assert_eq!(q.pop(&dirty), Some(ChunkKey([2, 0, 0])));
        dirty.remove(&ChunkKey([2, 0, 0]));
        assert_eq!(q.pop(&dirty), None);
    }

    #[test]
    fn chunks_camera_move_reorders() {
        let mut dirty = set(&[[0, 0, 0], [10, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        q.sync(&dirty, ChunkKey([10, 0, 0]));
        assert_eq!(drain(&mut q, &mut dirty), vec![[10, 0, 0], [0, 0, 0]]);
    }

    #[test]
    fn chunks_inserted_later_are_queued() {
        let mut dirty = set(&[[3, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        dirty.insert(ChunkKey([1, 0, 0]));
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(drain(&mut q, &mut dirty), vec![[1, 0, 0], [3, 0, 0]]);
    }

    #[test]
    fn chunks_no_scan_when_nothing_changed() {
        let mut dirty = set(&[[1, 0, 0], [2, 0, 0], [3, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        let scanned = q.scanned;
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(q.scanned, scanned, "same camera and size: no look at the keys");
        // taking one out (as remesh does) keeps the queue and `dirty` the same size
        let k = q.pop(&dirty).unwrap();
        dirty.remove(&k);
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(q.scanned, scanned, "a chunk meshed: still no scan");
    }

    #[test]
    fn chunks_reset_starts_again_from_dirty() {
        let mut dirty = set(&[[1, 0, 0]]);
        let mut q = RemeshQueue::default();
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        // a reset clears `dirty`; a new key takes its place, so the sizes match by chance
        q.reset();
        dirty.clear();
        dirty.insert(ChunkKey([2, 0, 0]));
        q.sync(&dirty, ChunkKey([0, 0, 0]));
        assert_eq!(drain(&mut q, &mut dirty), vec![[2, 0, 0]]);
    }
}

/// Rebuild the meshes of chunks that changed, nearest to you first, within the device's
/// per-frame budget ([`crate::detail::Detail::mesh_budget_ms`]): a world arriving all at once
/// fills in over a few frames instead of stopping the game. (At least one chunk always goes.)
pub fn remesh(
    detail: Option<Res<crate::detail::Detail>>,
    mut w: ResMut<WorldClient>,
    blocks: Res<crate::blocks::Blocks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut block_mats: ResMut<Assets<crate::blocks::BlockMaterial>>,
    mut commands: Commands,
    mut backlog: Local<(usize, f64, f64, u32)>,
) {
    // the backlog is read once a second (the performance record): keep it true when idle too
    let waiting = u32::try_from(w.dirty.len()).unwrap_or(u32::MAX);
    if w.stats.mesh_backlog != waiting {
        w.stats.mesh_backlog = waiting;
    }
    if !w.ready || w.dirty.is_empty() {
        return;
    }
    // The world's blocks carry light (`ATTRIBUTE_BLOCK_LIGHT`), so the shader reads it:
    // `BlockExt::params.w` is the switch (docs/design/light.md 2.7). It is set here, in the game's
    // own meshing system, rather than where the material is made, because the avatar shares that
    // material and passes no light: for it the switch stays 0 and the look is unchanged.
    if let Some(mut m) = block_mats.get_mut(&blocks.world_solid)
        && m.extension.params.w != 1.0
    {
        m.extension.params.w = 1.0;
    }
    let Some(tables) = blocks.tables.as_ref() else { return };
    // a plain borrow, so the queue and `dirty` can be used at once
    let w = &mut *w;
    let here = ChunkKey::of(w.body.pos.map(|v| v.floor() as i32));
    w.remesh.sync(&w.dirty, here);
    if backlog.0 == 0 {
        *backlog = (w.dirty.len(), w.now(), 0.0, 0);
    }
    let budget = u128::from(crate::detail::Detail::of(detail.as_deref()).mesh_budget_ms);
    let started = Instant::now();
    let mut grid = Vec::new();
    let mut done = 0;
    loop {
        if done > 0 && started.elapsed().as_millis() >= budget {
            break;
        }
        let Some(k) = w.remesh.pop(&w.dirty) else { break };
        w.dirty.remove(&k);
        done += 1;
        if let Some(e) = w.meshes.remove(&k) {
            commands.entity(e).try_despawn();
        }
        // (a chunk the server hasn't got may still hold your own pending blocks)
        if w.view.confirmed.chunk(k).is_none() && w.view.pending() == 0 {
            continue;
        }
        if let Some(e) = spawn_chunk(w, k, tables, &blocks, &mut meshes, &mut commands, &mut grid) {
            w.meshes.insert(k, e);
        }
    }
    backlog.2 += started.elapsed().as_secs_f64();
    // the session record reads these (`LinkStats`): this pass's time, and what still waits
    w.stats.mesh_ms += started.elapsed().as_secs_f32() * 1000.0;
    w.stats.mesh_backlog = w.dirty.len() as u32;
    backlog.3 += 1;
    if w.dirty.is_empty() {
        let (count, since, work, frames) = std::mem::take(&mut *backlog);
        if count > 16 {
            crate::note!(
                "[world] meshed {count} chunks: {:.0} ms of work over {frames} frames ({:.0} ms)",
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

pub(super) fn spawn_chunk(
    w: &WorldClient,
    k: ChunkKey,
    tables: &crate::blocks::MeshTables,
    blocks: &crate::blocks::Blocks,
    meshes: &mut Assets<Mesh>,
    commands: &mut Commands,
    grid: &mut Vec<u16>,
) -> Option<Entity> {
    let o = IVec3::from(k.origin());
    let n = vox_core::CHUNK;
    // the chunk and a block all round it, copied out once (chunk by chunk, not block by
    // block): the mesher looks at each block's neighbours many times over
    let side = (n + 2) as usize;
    let at = |l: IVec3| (l.y as usize * side + l.z as usize) * side + l.x as usize;
    w.view.copy_region((o - 1).to_array(), n + 2, grid);
    // one pass over the padded grid remaps every block and notes whether the chunk has any;
    // the cells are then read from the grid as the mesher asks, with no list of them
    let mut any = false;
    for y in -1..=n {
        for z in -1..=n {
            for x in -1..=n {
                let i = at(IVec3::new(x, y, z) + 1);
                let b = w.local(grid[i]);
                grid[i] = b;
                any |= b != 0 && (0..n).contains(&x) && (0..n).contains(&y) && (0..n).contains(&z);
            }
        }
    }
    if !any {
        return None;
    }
    let grid: &[u16] = &grid[..];
    let get = |p: IVec3| {
        let l = p - o + 1;
        if l.cmpge(IVec3::ZERO).all() && l.cmplt(IVec3::splat(n + 2)).all() {
            grid[at(l)]
        } else {
            w.local(w.view.get(p.to_array()))
        }
    };
    // the chunk's own blocks, y then z then x: the interior of the padded grid, air skipped
    let cells = (0..n)
        .flat_map(move |y| (0..n).flat_map(move |z| (0..n).map(move |x| IVec3::new(x, y, z))))
        .filter_map(move |l| match grid[at(l + 1)] {
            0 => None,
            b => Some((o + l, b)),
        });
    // the mood: char, snow and wet from the confirmed states (a chunk with none reads no state at all)
    let has_states = w.view.confirmed.states(k).is_some();
    // mesh_cells asks for each face of a cell in turn, so the last cell's answer is kept (two
    // state lookups a call otherwise)
    let last_mood = std::cell::Cell::new((IVec3::splat(i32::MIN), 0u8));
    let mood_bits = |p: IVec3| {
        if !has_states {
            return 0;
        }
        let (last, m) = last_mood.get();
        if last == p {
            return m;
        }
        let c = p.to_array();
        use vox_core::state::Kind;
        let m = state_mood(
            w.view.state(c, Kind::Char),
            w.view.state(c, Kind::Snow),
            w.view.state(c, Kind::Wet),
            w.view.state(c, Kind::Charged),
        );
        last_mood.set((p, m));
        m
    };
    // the chunk's light, one byte a cell (sky high nibble, block low): zero until the client keeps
    // the chunk's light (docs/design/light.md 2.7): a chunk this client has no light for is open,
    // which is what the server serves until its pass lands and what it sends nothing for
    let chunk_light = w.light_of(k).cloned();
    let light_at = |p: IVec3| match &chunk_light {
        Some(l) => {
            let (sky, block) = l.get(vox_core::light::cell_index([p.x, p.y, p.z]));
            sky << 4 | block
        }
        None => 15 << 4,
    };
    // the mesher's mood is the low byte and the light the high byte (`blocks::mesh_cells`)
    let mood = |p: IVec3| u16::from(mood_bits(p)) | u16::from(light_at(p)) << 8;
    // a planet's river flow comes from the planet and the tile's origin in its blocks
    let planet = match w.biomes.source.as_ref() {
        Some(vox_core::biome::Source::Planet { planet, origin, .. }) => Some((planet.as_ref(), *origin)),
        _ => None,
    };
    let flow_hint = river_flow(planet);
    let crate::blocks::Meshes { opaque, glass, water, flame } = crate::blocks::mesh_cells_with_flow(cells, get, mood, &flow_hint, tables, true);
    let e = commands
        .spawn((
            ChunkMesh,
            Transform::default(),
            Visibility::default(),
            Name::new(format!("chunk {:?}", k.0)),
        ))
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
    Some(e)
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
