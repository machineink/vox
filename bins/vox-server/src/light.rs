//! The light of a world's chunks: the background pass of a world (docs/design/light.md, section 2.5),
//! the queue that relights the world's edits a tick at a time (`Relights`, section 2.4), and a planet
//! tile's light as it is made at generation (section 2.3). The passes are the sky and block passes of
//! `vox_core::light`, with the two closures the server builds from its palette.
//!
//! The pass never runs on the world thread. `LightJob` copies the world's stored chunks to a thread
//! of its own a few a tick (`LIGHT_FEED_PER_TICK`); that thread lights them and sends the map back as
//! `Event::LightBuilt`. A chunk the pass has not lit yet reads as open (`WorldState::light_at`): sky
//! 15, block 0. Only the columns near stored chunks are lit (`lit_keys`): every other column is air
//! with no stored chunk in it, and its light is open by the same rule.

use crate::Event;
use std::collections::{BTreeSet, HashMap};
use std::sync::mpsc;
use vox_core::light::{LightMap, LightQueue, block_pass, sky_pass};
use vox_core::octree::Classes;
use vox_core::world::{Bounds, CHUNK, Cell, Chunk, ChunkKey, World};

/// Chunks copied to the pass's thread each tick (`LightJob::feed`). A world is copied over several
/// ticks, not in one, so the copy costs the world thread a bounded slice of each tick. 32 is about
/// 1 MB of a dense chunk's storage a tick at most, a small slice of a tick's memory traffic.
pub(crate) const LIGHT_FEED_PER_TICK: usize = 32;

/// The most chunks one pass lights (`lit_keys`). A planet tile is 8,192 chunks, the size light.md
/// 2.3 is sized for; a world with more lit chunks than that serves open light and runs no pass, so
/// no pass allocates or walks a world's whole bounds (a Limbo's bounds are about 143 million chunks).
pub(crate) const LIGHT_MAX_CHUNKS: usize = 8192;

/// How far, in chunk columns, the lit set reaches past a column with a stored chunk. Two makes the
/// light exact: a column three or more away from every stored chunk is all air, so its light is 15 in
/// sky and 0 in block light, which the passes would give it anyway. Block light travels 15 cells,
/// under one chunk, so it never gets past the listed columns; sky light falls off sideways only from
/// lit columns, and every column that could feed a listed one is listed.
const LIT_MARGIN: i32 = 2;

/// What a pass needs from the palette: which ids stop light, and each id's block light. Built on the
/// world thread from the world's own tables, then moved to the pass's thread.
pub(crate) struct Rules {
    clear: Classes,
    emit: Vec<u8>,
}

impl Rules {
    /// `clear` is the far field's table (`Config::far_classes`, read from `data/blocks.json`). An id
    /// it does not list is solid, so an unknown block stops light, and air is never asked. `palette`
    /// and `blocks_json` are read as [`emit_table`] reads them. Blocks a pack adds are not read here
    /// yet, so they give no light.
    pub(crate) fn new(clear: &Classes, palette: &[String], blocks_json: Option<&str>) -> Rules {
        Rules { clear: clear.clone(), emit: emit_table(palette, blocks_json, &[]) }
    }
    pub(crate) fn solid(&self, id: u16) -> bool {
        !self.clear.is_clear(id)
    }
    pub(crate) fn emit(&self, id: u16) -> u8 {
        self.emit.get(usize::from(id)).copied().unwrap_or(0)
    }
}

/// The light the world thread owes its edits (docs/design/light.md, sections 2.4 and 2.9). Every change
/// to a block queues its relight here, and the tick drains the queue once, spending at most
/// `LIGHT_CELLS_PER_TICK` cells (`vox_core::light::LightQueue`). Nothing waits on it: the edit is applied
/// and confirmed first, and the light follows over the next ticks.
#[derive(Default)]
pub(crate) struct Relights {
    queue: LightQueue,
    /// the chunks whose light the queue has been asked to move, or has moved, since the queue last
    /// emptied. When it empties each one is marked lit at the version it has then (`WorldState::light_of`).
    owed: BTreeSet<ChunkKey>,
    /// the palette's solid and glow tables, built on the first drain that has work: the block file is
    /// read once, not every tick
    rules: Option<Rules>,
    /// entries the producers made. An edit is one entry; a fill or a build is one entry per chunk it
    /// changed in each batch, never one per cell (a 64 cubed fill is at most a few dozen chunk entries,
    /// not 262,144 cells).
    pub(crate) edit_entries: u64,
    pub(crate) chunk_entries: u64,
}

impl Relights {
    /// A block changed at `c`; the world already holds the new block.
    pub(crate) fn push_edit(&mut self, c: Cell) {
        self.edit_entries += 1;
        self.owed.insert(ChunkKey::of(c));
        self.queue.push_edit(c);
    }

    /// A chunk a fill or a build changed in this batch.
    pub(crate) fn push_chunk(&mut self, k: ChunkKey) {
        self.chunk_entries += 1;
        self.owed.insert(k);
        self.queue.push_chunk(k);
    }

    /// True when no relight is queued and none is half done.
    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Queues a whole relight of every chunk still owed. A pass that lands replaces the map the queue
    /// wrote into, and its copy of an owed chunk is older than the blocks, so each is relit on the new map.
    pub(crate) fn requeue_owed(&mut self) {
        for k in self.owed.iter().copied().collect::<Vec<_>>() {
            self.queue.push_chunk(k);
        }
    }

    /// One tick's drain: spends at most `LIGHT_CELLS_PER_TICK` cells on the queue, writing into `out`.
    /// When the queue has emptied, each chunk it owed is marked lit at its current version in `versions`,
    /// which is what makes its light served (`WorldState::light_at`). A chunk the queue has not
    /// emptied for keeps its old mark, so it reads as the pass left it until the queue is done.
    pub(crate) fn drain(
        &mut self,
        world: &World,
        far: &Classes,
        palette: &[String],
        blocks_json: Option<&str>,
        out: &mut LightMap,
        versions: &mut HashMap<ChunkKey, u32>,
    ) {
        if self.queue.is_empty() {
            return;
        }
        let rules = self.rules.get_or_insert_with(|| Rules::new(far, palette, blocks_json));
        // the chunks light may be written in: every loaded chunk, as the pass lights its own (`lit_keys`)
        let keys: Vec<ChunkKey> = world.chunk_keys().collect();
        let relit = self.queue.step(world, &|id: u16| rules.solid(id), &|id: u16| rules.emit(id), &keys, out);
        self.owed.extend(relit.iter());
        if !self.queue.is_empty() {
            return;
        }
        for k in std::mem::take(&mut self.owed) {
            if let Some(c) = world.chunk(k) {
                versions.insert(k, c.version);
            }
        }
    }
}

/// What `Rules` is made from, copied off the world thread. The block file is parsed on the pass's
/// thread (`run`), not in a tick of the world.
pub(crate) struct RulesIn {
    pub(crate) clear: Classes,
    pub(crate) palette: Vec<String>,
    pub(crate) blocks_json: Option<String>,
}

/// What the pass's thread is sent: a chunk to keep, and then `Done` once the copy is whole.
enum Feed {
    Chunk(ChunkKey, Chunk),
    Done,
}

/// A pass in progress, as the world thread holds it: the chunks to copy (in key order) and how far
/// the copy has got. The lighting itself runs on the thread `start` makes.
pub(crate) struct LightJob {
    /// which pass this is: a `LightBuilt` from a pass that was dropped (by a restore) is ignored
    pub(crate) pass: u64,
    keys: Vec<ChunkKey>,
    next: usize,
    /// None once `Done` is sent
    tx: Option<mpsc::Sender<Feed>>,
    /// each chunk's version when it was copied. The map is good for a chunk only while the world
    /// still holds that version (`WorldState::light_built`); a chunk absent at its copy is not here.
    pub(crate) fed: HashMap<ChunkKey, u32>,
}

impl LightJob {
    /// Starts the thread that lights a world with `bounds`. It keeps what `feed` sends it; on `Done` it
    /// lights the stored chunks and the columns near them (`lit_keys`) and sends `Event::LightBuilt`
    /// (with None if the pass panics, or if the lit set is over `LIGHT_MAX_CHUNKS`).
    pub(crate) fn start(
        keys: Vec<ChunkKey>,
        bounds: Bounds,
        kinds: u16,
        rules: RulesIn,
        pass: u64,
        events: tokio::sync::mpsc::Sender<Event>,
        name: &str,
    ) -> Result<LightJob, String> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name(format!("light-{name}"))
            .spawn(move || run(rx, bounds, kinds, rules, pass, events))
            .map_err(|e| format!("couldn't start its thread: {e}"))?;
        Ok(LightJob { pass, keys, next: 0, tx: Some(tx), fed: HashMap::new() })
    }

    /// Copies up to `most` pending keys from `world` to the thread, and `Done` once the last is sent.
    /// Returns how many keys it went through (a key whose chunk has gone is passed over), so one call
    /// does at most `most` work. Err when the thread has stopped.
    pub(crate) fn feed(&mut self, world: &World, most: usize) -> Result<usize, ()> {
        let Some(tx) = &self.tx else { return Ok(0) };
        let mut n = 0;
        while n < most && self.next < self.keys.len() {
            let k = self.keys[self.next];
            self.next += 1;
            n += 1;
            if let Some(c) = world.chunk(k) {
                self.fed.insert(k, c.version);
                tx.send(Feed::Chunk(k, c.clone())).map_err(|_| ())?;
            }
        }
        if self.next == self.keys.len()
            && let Some(tx) = self.tx.take()
        {
            tx.send(Feed::Done).map_err(|_| ())?;
        }
        Ok(n)
    }
}

/// The pass's thread: keeps the chunks it is sent, then lights them. A panic in the passes, or a lit
/// set over the cap, is caught and sent as None, so the world is not left waiting for a map that never comes.
fn run(rx: mpsc::Receiver<Feed>, bounds: Bounds, kinds: u16, inputs: RulesIn, pass: u64, events: tokio::sync::mpsc::Sender<Event>) {
    let mut world = World::new(bounds, kinds);
    loop {
        match rx.recv() {
            Ok(Feed::Chunk(k, c)) => world.put_chunk(k, c),
            Ok(Feed::Done) => break,
            // the world stopped before the copy was whole: nothing to light
            Err(_) => return,
        }
    }
    // the lit set is worked out here, not on the world thread: a world over the cap gives no map (None)
    let map = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let rules = Rules::new(&inputs.clear, &inputs.palette, inputs.blocks_json.as_deref());
        let stored: Vec<ChunkKey> = world.chunk_keys().collect();
        let keys = lit_keys(world.bounds, &stored)?;
        Some(light_chunks(&world, &keys, &|id: u16| rules.solid(id), &|id: u16| rules.emit(id)))
    }))
    .ok()
    .flatten();
    // the world has stopped when this fails, and nothing is left to take the map
    let _ = events.blocking_send(Event::LightBuilt { pass, map });
}

/// The index of cell `c` within its chunk, numbered as `vox_core::world` numbers a chunk's cells.
pub(crate) fn cell_index(c: Cell) -> u16 {
    let l = |v: i32| v.rem_euclid(CHUNK) as u16;
    (l(c[1]) * CHUNK as u16 + l(c[2])) * CHUNK as u16 + l(c[0])
}

/// The chunks a pass lights: every chunk in the bounds of the columns that hold a stored chunk, grown
/// by `LIT_MARGIN` columns each way and clipped to the bounds, at every height of the bounds. The
/// columns outside that are all air (`LIT_MARGIN`), so their light is not stored, and the lit set
/// scales with the stored chunks, not with the bounds. None when the set would be over
/// `LIGHT_MAX_CHUNKS` (or there are more stored chunks than that): the caller serves open light.
pub(crate) fn lit_keys(bounds: Bounds, stored: &[ChunkKey]) -> Option<Vec<ChunkKey>> {
    if stored.len() > LIGHT_MAX_CHUNKS {
        return None;
    }
    let span = |lo: i32, hi: i32| lo.div_euclid(CHUNK)..=hi.saturating_sub(1).div_euclid(CHUNK);
    let (xs, ys, zs) = (span(bounds.lo[0], bounds.hi[0]), span(bounds.lo[1], bounds.hi[1]), span(bounds.lo[2], bounds.hi[2]));
    let mut cols: BTreeSet<(i32, i32)> = BTreeSet::new();
    for k in stored {
        for dz in -LIT_MARGIN..=LIT_MARGIN {
            for dx in -LIT_MARGIN..=LIT_MARGIN {
                let (x, z) = (k.0[0] + dx, k.0[2] + dz);
                if xs.contains(&x) && zs.contains(&z) {
                    cols.insert((x, z));
                }
            }
        }
    }
    if cols.len() * ys.clone().count() > LIGHT_MAX_CHUNKS {
        return None;
    }
    let mut keys = Vec::with_capacity(cols.len() * ys.clone().count());
    for (x, z) in cols {
        for y in ys.clone() {
            keys.push(ChunkKey([x, y, z]));
        }
    }
    Some(keys)
}

/// The sky pass, then the block pass, over `keys`. `solid` says which block ids stop light
/// (`vox_core::light`); `emit` gives each id's block light, 0 to 15.
fn light_chunks(world: &World, keys: &[ChunkKey], solid: &dyn Fn(u16) -> bool, emit: &dyn Fn(u16) -> u8) -> LightMap {
    let mut out = LightMap::default();
    sky_pass(world, solid, keys, &mut out);
    block_pass(world, emit, solid, keys, &mut out);
    out
}

/// The light of the chunks `lit_keys` picks for `world` (the same passes as `light_chunks`). Over the
/// cap it lights nothing: the pass's thread checks the cap before it lights (`run`).
#[cfg_attr(not(test), allow(dead_code))] // a planet tile's generation (bead vox-lo1.14) is its next caller
pub fn light_tile(world: &World, solid: &dyn Fn(u16) -> bool, emit: &dyn Fn(u16) -> u8) -> LightMap {
    let stored: Vec<ChunkKey> = world.chunk_keys().collect();
    let Some(keys) = lit_keys(world.bounds, &stored) else { return LightMap::default() };
    light_chunks(world, &keys, solid, emit)
}

/// The block light each palette block gives off, by block id: `[id]` for id 1 to `names.len()`,
/// and 0 at `[0]` (air). The strength is the block's `glow` in `data/blocks.json` (the same number
/// the far field's colour table keeps as its alpha, `vox-world::blocks::block_colours_with`),
/// rounded to the nearest whole level and held to 0 to 15, the light's range. A block with no
/// `glow`, or with a `glow` that is not a number, gives none.
///
/// `rules_json` and `pack_defs` are read as `sim::Rules::from_palette_with` reads them: a name
/// with no entry of its own takes its shape base's (a stair of a lamp glows as the lamp does).
pub fn emit_table(names: &[String], rules_json: Option<&str>, pack_defs: &[serde_json::Value]) -> Vec<u8> {
    let parsed: Option<serde_json::Value> = rules_json.and_then(|t| serde_json::from_str(t).ok());
    let base: &[serde_json::Value] = parsed
        .as_ref()
        .and_then(|v| v.get("blocks"))
        .and_then(|b| b.as_array())
        .map_or(&[], |a| a.as_slice());
    // the first entry with a name wins, as the palette's own reader takes it
    let mut by_name: HashMap<&str, &serde_json::Value> = HashMap::new();
    for b in base.iter().chain(pack_defs) {
        if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
            by_name.entry(name).or_insert(b);
        }
    }
    let bases: Vec<String> = by_name.keys().map(|k| (*k).to_string()).collect();
    let mut out = vec![0u8; names.len() + 1];
    for (i, name) in names.iter().enumerate() {
        let base = if by_name.contains_key(name.as_str()) {
            name.as_str()
        } else {
            vox_core::shape::base_of_any(name, &bases).unwrap_or(name.as_str())
        };
        let glow = by_name.get(base).and_then(|e| e.get("glow")).and_then(|g| g.as_f64()).unwrap_or(0.0);
        // a NaN or infinite glow is no light (`clamp` alone would keep a NaN)
        out[i + 1] = if glow.is_finite() { glow.round().clamp(0.0, 15.0) as u8 } else { 0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::world::{Bounds, Cell};

    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

    const STONE: u16 = 1;
    const LAMP: u16 = 2;
    const GLASS: u16 = 3;

    /// A small world of 2 x 2 x 2 chunks: a stone floor under y = 0, a lamp in the air (or none), a
    /// glass block (clear, so it does not stop light) and a stone roof over one column.
    fn small_world(lamp: bool) -> World {
        let mut w = World::new(Bounds { lo: [0, -32, 0], hi: [64, 32, 64] }, 3);
        for x in 0..64 {
            for z in 0..64 {
                for y in -32..0 {
                    w.set([x, y, z], STONE);
                }
            }
        }
        if lamp {
            w.set([10, 5, 10], LAMP);
        }
        w.set([20, 0, 20], GLASS);
        for y in 10..12 {
            w.set([40, y, 40], STONE);
        }
        w
    }

    fn keys() -> Vec<ChunkKey> {
        let mut k = Vec::new();
        for z in 0..2 {
            for y in -1..1 {
                for x in 0..2 {
                    k.push(ChunkKey([x, y, z]));
                }
            }
        }
        k
    }

    /// The local index of a cell in its chunk, as `vox_core::world` numbers them.
    fn local(c: Cell) -> u16 {
        let l = |v: i32| v.rem_euclid(CHUNK) as u16;
        (l(c[1]) * CHUNK as u16 + l(c[2])) * CHUNK as u16 + l(c[0])
    }

    fn at(map: &LightMap, c: Cell) -> (u8, u8) {
        map.get(ChunkKey::of(c)).expect("a chunk in the bounds is lit").get(local(c))
    }

    #[test]
    fn light_tile_light_equals_the_full_passes_over_the_same_blocks() {
        let world = small_world(true);
        let solid = |id: u16| id == STONE;
        let emit = |id: u16| if id == LAMP { 9 } else { 0 };
        let tile = light_tile(&world, &solid, &emit);

        // the same two passes by hand, over the same chunks
        let mut full = LightMap::default();
        sky_pass(&world, &solid, &keys(), &mut full);
        block_pass(&world, &emit, &solid, &keys(), &mut full);
        for k in keys() {
            assert_eq!(tile.get(k), full.get(k), "chunk {k:?} differs from the full passes");
        }
        assert_eq!(tile.len(), keys().len(), "every chunk of the bounds is lit, stored or not");

        // the lamp lights its neighbour at 8, and open air above the floor is full daylight
        assert_eq!(at(&tile, [10, 5, 10]).1, 9);
        assert_eq!(at(&tile, [11, 5, 10]).1, 8);
        assert_eq!(at(&tile, [10, 20, 10]).0, 15, "open sky over a column with no roof");
        // the roof blocks the sky, and the open air beside it lights the cell under it, one step down
        assert_eq!(at(&tile, [40, 10, 40]).0, 0, "the roof cuts the sky");
        assert_eq!(at(&tile, [40, 9, 40]).0, 14, "under the roof, one step from the open air beside it");
        assert_eq!(at(&tile, [40, 12, 40]).0, 15, "above the roof");
    }

    #[test]
    fn light_tile_without_emitters_has_no_block_light_anywhere() {
        let world = small_world(false);
        let solid = |id: u16| id == STONE;
        let emit = |_: u16| 0u8;
        let tile = light_tile(&world, &solid, &emit);
        for k in keys() {
            let l = tile.get(k).expect("a chunk in the bounds is lit");
            for i in 0..(CHUNK * CHUNK * CHUNK) as u16 {
                assert_eq!(l.get(i).1, 0, "block light in chunk {k:?} at cell {i}");
            }
        }
    }

    #[test]
    fn emit_table_reads_glow_from_the_real_block_file() {
        let names = vox_core::palette_names(BLOCKS).unwrap();
        let table = emit_table(&names, Some(BLOCKS), &[]);
        assert_eq!(table.len(), names.len() + 1);
        assert_eq!(table[0], 0, "air never glows");
        let of = |name: &str| table[names.iter().position(|n| n == name).unwrap() + 1];
        // data/blocks.json: lamp "glow": 6.0, magma 7.0, stone has none
        assert_eq!(of("lamp"), 6);
        assert_eq!(of("magma"), 7);
        assert_eq!(of("stone"), 0);
    }

    #[test]
    fn emit_table_rounds_and_clamps_glow_into_a_nibble() {
        let json = r#"{"blocks":[
            {"name":"dim","glow":2.4},
            {"name":"half","glow":2.5},
            {"name":"bright","glow":40.0},
            {"name":"bad","glow":"lots"},
            {"name":"negative","glow":-3.0},
            {"name":"plain"}
        ]}"#;
        let names: Vec<String> = ["dim", "half", "bright", "bad", "negative", "plain", "unknown"].map(String::from).to_vec();
        assert_eq!(emit_table(&names, Some(json), &[]), vec![0, 2, 3, 15, 0, 0, 0, 0]);
    }
}
