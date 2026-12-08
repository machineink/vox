//! Light in a chunk: per cell, the sky light and the block light, each 0 to 15, in one byte
//! (sky in the high nibble, block in the low one). Light is a pure function of the blocks, so it
//! is not kept with them: this is the store, its run-length form for the wire and the disk, and
//! the checks a decode makes before it builds anything, and the sky and block passes that light a
//! set of chunks from the blocks, and the edit that relights them after one block changes. The
//! design is docs/design/light.md, sections 2.1 to 2.4 and 2.6; the queue that spends the edits'
//! light a tick at a time is `LightQueue` (section 2.4).

use crate::world::{Bounds, CHUNK, Cell, Chunk, ChunkKey, World, index, read_varint, varint};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::ops::Range;

const VOL: usize = (CHUNK * CHUNK * CHUNK) as usize;

/// The largest blob a chunk's light can take. Every run is at least two bytes (its length and its
/// value) and the runs cover at most `VOL` cells, so no valid blob is longer. The worst case, one
/// cell a run, is exactly this size, which is why the value is one raw byte and not a varint: a
/// varint would let a value of 128 or more push a valid chunk past the limit.
pub const MAX_LIGHT_BLOB: usize = 2 * VOL;

/// How a chunk's light is held. A chunk that is one value throughout (solid rock, open air above
/// the ground) is that one byte; anything else is the full array, on the heap.
#[derive(Clone, Debug)]
pub enum LightStore {
    Uniform(u8),
    Dense(Box<[u8; VOL]>),
}

/// The index of the cell `c` (blocks, world coordinates) within its chunk: `y*1024 + z*32 + x` on
/// the cell's place inside the chunk, so a caller with a world cell need not do the arithmetic.
pub fn cell_index(c: crate::world::Cell) -> u16 {
    let n = CHUNK;
    let [x, y, z] = [0, 1, 2].map(|i| c[i].rem_euclid(n) as u16);
    y * (n * n) as u16 + z * n as u16 + x
}

/// One chunk's light: `(sky, block)` for each of its `VOL` cells, by cell index (`y*1024 + z*32 +
/// x`, as [`crate::world::Cell`]s are numbered within a chunk).
#[derive(Clone, Debug)]
pub struct ChunkLight {
    store: LightStore,
}

/// Why a light blob was refused. A refused chunk is refused alone; the connection or the zone it
/// came in is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightError {
    /// a blob longer than [`MAX_LIGHT_BLOB`]
    TooBig,
    /// a blob that doesn't parse: a varint that is not in its only form, or a run with no value
    Bad,
    /// a run of length 0
    Zero,
    /// the runs cover more than the chunk's cells (a run goes past the end)
    Long,
    /// the runs cover fewer than the chunk's cells; an empty blob is this too
    Short,
    /// bytes after the runs have covered every cell
    Trailing,
}

impl fmt::Display for LightError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            LightError::TooBig => "a light blob is too big",
            LightError::Bad => "a light blob is malformed",
            LightError::Zero => "a light run has length 0",
            LightError::Long => "a light run goes past the chunk's cells",
            LightError::Short => "a light blob is short of the chunk's cells",
            LightError::Trailing => "a light blob has bytes after its last run",
        })
    }
}

/// One byte from its two nibbles. A value past 15 would spill into the other nibble, so it is
/// clamped rather than trusted.
fn pack(sky: u8, block: u8) -> u8 {
    (sky.min(15) << 4) | block.min(15)
}

/// A dense array of `v`, built on the heap. The length is `VOL` by construction.
fn dense_filled(v: u8) -> Box<[u8; VOL]> {
    vec![v; VOL].into_boxed_slice().try_into().unwrap_or_else(|_| unreachable!("a vec of VOL bytes"))
}

/// Checks the runs in `data` and calls `run(start, len, value)` for each, in cell order. Nothing is
/// allocated here, so a hostile blob costs no memory before it is refused. Each run is checked as
/// it is read: its length must be 1 or more and must fit in the cells left, and no byte may follow
/// the cells that the runs cover.
fn walk(data: &[u8], mut run: impl FnMut(usize, usize, u8)) -> Result<(), LightError> {
    if data.len() > MAX_LIGHT_BLOB {
        return Err(LightError::TooBig);
    }
    let mut at = 0usize;
    let mut pos = 0usize;
    while pos < data.len() {
        // every cell is covered, so anything left over is trailing (checked before it is read)
        if at == VOL {
            return Err(LightError::Trailing);
        }
        let n = read_varint(data, &mut pos).map_err(|_| LightError::Bad)? as usize;
        let v = *data.get(pos).ok_or(LightError::Bad)?;
        pos += 1;
        if n == 0 {
            return Err(LightError::Zero);
        }
        if n > VOL - at {
            return Err(LightError::Long);
        }
        run(at, n, v);
        at += n;
    }
    if at != VOL {
        return Err(LightError::Short);
    }
    Ok(())
}

impl LightStore {
    fn byte(&self, i: usize) -> u8 {
        match self {
            LightStore::Uniform(v) => *v,
            LightStore::Dense(cells) => cells[i],
        }
    }
}

impl ChunkLight {
    /// A chunk that is `(sky, block)` throughout, with no array held.
    pub fn uniform(sky: u8, block: u8) -> ChunkLight {
        ChunkLight { store: LightStore::Uniform(pack(sky, block)) }
    }

    /// `(sky, block)` at cell `idx`. The index must be a cell of the chunk.
    pub fn get(&self, idx: u16) -> (u8, u8) {
        let i = idx as usize;
        assert!(i < VOL, "a light index is a cell of its chunk");
        let v = self.store.byte(i);
        (v >> 4, v & 0x0F)
    }

    /// Set cell `idx` to `(sky, block)`. A set that matches a uniform chunk changes nothing and
    /// allocates nothing; one that differs makes the chunk dense (it stays dense after that).
    pub fn set(&mut self, idx: u16, sky: u8, block: u8) {
        let i = idx as usize;
        let v = pack(sky, block);
        assert!(i < VOL, "a light index is a cell of its chunk");
        match &mut self.store {
            LightStore::Uniform(u) => {
                let u = *u;
                if u == v {
                    return;
                }
                let mut cells = dense_filled(u);
                cells[i] = v;
                self.store = LightStore::Dense(cells);
            }
            LightStore::Dense(cells) => cells[i] = v,
        }
    }

    /// True while the chunk is one value throughout, with no array held.
    pub fn is_uniform(&self) -> bool {
        matches!(self.store, LightStore::Uniform(_))
    }

    /// Run-length encoded, as [`crate::world::Chunk::encode`] is: pairs of varint(run length) and
    /// the run's value, in cell order. The value is one raw byte, not a varint (see
    /// [`MAX_LIGHT_BLOB`]). A chunk that is one value throughout is one run of `VOL`.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let LightStore::Uniform(v) = self.store {
            varint(&mut out, VOL as u32);
            out.push(v);
            return out;
        }
        let mut i = 0;
        while i < VOL {
            let v = self.store.byte(i);
            let mut n = 1;
            while i + n < VOL && self.store.byte(i + n) == v {
                n += 1;
            }
            varint(&mut out, n as u32);
            out.push(v);
            i += n;
        }
        out
    }

    /// Reads a blob from [`ChunkLight::encode`], from the network or from disk. It checks first:
    /// at most [`MAX_LIGHT_BLOB`] bytes; every run at least 1 cell and within the cells left; the
    /// runs cover exactly `VOL` cells; a varint is only in its one form; nothing follows the last
    /// run. A blob that fails any of these is an error, never a panic. The array is allocated
    /// only after the whole blob has passed.
    pub fn decode(data: &[u8]) -> Result<ChunkLight, LightError> {
        let mut first: Option<u8> = None;
        let mut uniform = true;
        walk(data, |_, _, v| match first {
            None => first = Some(v),
            Some(f) => {
                if f != v {
                    uniform = false;
                }
            }
        })?;
        // a blob that passed `walk` covers VOL cells, so it has at least one run
        let v = first.ok_or(LightError::Short)?;
        if uniform {
            return Ok(ChunkLight { store: LightStore::Uniform(v) });
        }
        let mut cells = dense_filled(0);
        walk(data, |start, len, v| {
            if let Some(s) = cells.get_mut(start..start + len) {
                s.fill(v);
            }
        })?;
        Ok(ChunkLight { store: LightStore::Dense(cells) })
    }
}

/// Two chunks are equal when every cell holds the same `(sky, block)`, however each is stored.
impl PartialEq for ChunkLight {
    fn eq(&self, other: &Self) -> bool {
        match (&self.store, &other.store) {
            (LightStore::Uniform(a), LightStore::Uniform(b)) => a == b,
            _ => (0..VOL).all(|i| self.store.byte(i) == other.store.byte(i)),
        }
    }
}

impl Eq for ChunkLight {}

impl ChunkLight {
    /// Makes a dense chunk uniform again when every cell holds the same byte. A pass writes cell by
    /// cell, so a chunk it fills with one value is dense until this runs; afterwards it holds one
    /// byte, as a chunk built uniform would.
    fn settle(&mut self) {
        let uniform = match &self.store {
            LightStore::Dense(cells) => cells.iter().all(|&c| c == cells[0]).then_some(cells[0]),
            LightStore::Uniform(_) => None,
        };
        if let Some(v) = uniform {
            self.store = LightStore::Uniform(v);
        }
    }
}

/// The chunks a pass changed: those where some cell's light moved. Kept sorted, so a caller sends
/// or redraws them in one order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relit {
    changed: BTreeSet<ChunkKey>,
    /// the chunks an edit moved: a subset of `changed`. Lets a caller send an edit's chunks without
    /// waiting for a whole relight's (`Relights` in vox-server).
    edited: BTreeSet<ChunkKey>,
}

impl Relit {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }
    /// The chunks an edit moved (a subset of [`Relit::iter`]).
    pub fn edited(&self) -> impl Iterator<Item = ChunkKey> + '_ {
        self.edited.iter().copied()
    }
    pub fn len(&self) -> usize {
        self.changed.len()
    }
    pub fn contains(&self, k: ChunkKey) -> bool {
        self.changed.contains(&k)
    }
    pub fn iter(&self) -> impl Iterator<Item = ChunkKey> + '_ {
        self.changed.iter().copied()
    }
}

/// Every chunk's light, by chunk. A chunk that is not in the map has no light computed yet.
#[derive(Clone, Debug, Default)]
pub struct LightMap {
    chunks: BTreeMap<ChunkKey, ChunkLight>,
}

impl LightMap {
    pub fn get(&self, k: ChunkKey) -> Option<&ChunkLight> {
        self.chunks.get(&k)
    }
    pub fn get_mut(&mut self, k: ChunkKey) -> Option<&mut ChunkLight> {
        self.chunks.get_mut(&k)
    }
    /// The chunk's light, created dark (no sky, no block light) when the map has none yet.
    pub fn entry(&mut self, k: ChunkKey) -> &mut ChunkLight {
        self.chunks.entry(k).or_insert_with(|| ChunkLight::uniform(0, 0))
    }
    pub fn insert(&mut self, k: ChunkKey, l: ChunkLight) -> Option<ChunkLight> {
        self.chunks.insert(k, l)
    }
    pub fn remove(&mut self, k: ChunkKey) -> Option<ChunkLight> {
        self.chunks.remove(&k)
    }
    pub fn len(&self) -> usize {
        self.chunks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (ChunkKey, &ChunkLight)> + '_ {
        self.chunks.iter().map(|(k, l)| (*k, l))
    }
}

const STEPS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// The cells of chunk index `k` along one axis that lie in `lo..hi`. Done in i64, so a chunk index
/// far outside the world (a caller may list one) gives an empty range, not an overflow.
fn axis_span(k: i32, lo: i32, hi: i32) -> Range<i32> {
    let c = CHUNK as i64;
    let a = (k as i64 * c).max(lo as i64);
    let z = (k as i64 * c + c).min(hi as i64);
    if a >= z { 0..0 } else { a as i32..z as i32 }
}

/// The cells of chunk `k` that lie in the bounds.
fn cells_in(k: ChunkKey, b: Bounds) -> impl Iterator<Item = Cell> {
    let xs = axis_span(k.0[0], b.lo[0], b.hi[0]);
    let ys = axis_span(k.0[1], b.lo[1], b.hi[1]);
    let zs = axis_span(k.0[2], b.lo[2], b.hi[2]);
    zs.flat_map(move |z| {
        let xs = xs.clone();
        ys.clone().flat_map(move |y| xs.clone().map(move |x| [x, y, z]))
    })
}

fn neighbour(c: Cell, d: [i32; 3]) -> Option<Cell> {
    Some([c[0].checked_add(d[0])?, c[1].checked_add(d[1])?, c[2].checked_add(d[2])?])
}

/// Which nibble of a cell a pass lights: the sky (high) or the block light (low). The spread is the
/// same for both; only the nibble it reads and writes differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    Sky,
    Block,
}

impl Channel {
    fn read(self, (sky, block): (u8, u8)) -> u8 {
        match self {
            Channel::Sky => sky,
            Channel::Block => block,
        }
    }

    /// Writes one nibble of cell `i`, keeping the other.
    fn write(self, l: &mut ChunkLight, i: u16, v: u8) {
        let (sky, block) = l.get(i);
        match self {
            Channel::Sky => l.set(i, v, block),
            Channel::Block => l.set(i, sky, v),
        }
    }
}

/// A cell's level in one channel. 0 where the map has no chunk.
fn level_of(out: &LightMap, c: Cell, ch: Channel) -> u8 {
    out.get(ChunkKey::of(c)).map_or(0, |l| ch.read(l.get(index(c) as u16)))
}

/// Writes a cell's level in one channel, keeping the other, and records the chunk when the value
/// moved. Only called for listed chunks, whose entries exist already.
fn set_level(out: &mut LightMap, relit: &mut Relit, c: Cell, ch: Channel, v: u8) {
    let k = ChunkKey::of(c);
    let l = out.entry(k);
    let i = index(c) as u16;
    if ch.read(l.get(i)) != v {
        ch.write(l, i, v);
        relit.changed.insert(k);
    }
}

/// Lights the listed chunks from the sky, in place in `out`.
///
/// Per column, from the top of the world's bounds down: the sky is 15 while nothing blocks and 0
/// from the first blocking cell on. Air does not dim the light going straight down, so a shaft of
/// daylight reaches the ground at full strength. Then the light spreads sideways and downwards,
/// falling by 1 a block, which lights the mouth of a cave.
///
/// `solid` says which block ids block light. Air (id 0) never does, so `solid` is not asked about
/// it. Only the cells of `chunks` are written, and the spread goes into them alone; the blocks of
/// other chunks are read (a column is checked from its top), but their light is not touched. A
/// caller lists every chunk whose light may move. Cells outside `world.bounds` are not part of the
/// world: they get no light and the spread does not leave the bounds.
///
/// The queue holds cells waiting to spread. A cell is queued when its light rises, and the spread
/// goes out in order of falling light, so each cell rises once and is queued at most once: at
/// most one entry (12 bytes) per listed cell, and only the cells on the lit edge are queued at
/// the start.
pub fn sky_pass(world: &World, solid: &dyn Fn(u16) -> bool, chunks: &[ChunkKey], out: &mut LightMap) -> Relit {
    let b = world.bounds;
    // air never blocks, so `solid` is only asked about the other ids
    let blocks = |id: u16| id != 0 && solid(id);
    let mut keys = chunks.to_vec();
    keys.sort();
    keys.dedup();
    let listed = |k: ChunkKey| keys.binary_search(&k).is_ok();
    let mut relit = Relit::default();
    for &k in &keys {
        out.entry(k);
    }

    // Phase 1: each column of the listed chunks, scanned from the top of the bounds down. The
    // chunk under the scan is looked up once per run of cells, not once per cell.
    let columns: BTreeSet<(i32, i32)> = keys.iter().map(|k| (k.0[0], k.0[2])).collect();
    for (kx, kz) in columns {
        for x in axis_span(kx, b.lo[0], b.hi[0]) {
            for z in axis_span(kz, b.lo[2], b.hi[2]) {
                let mut open = true;
                let mut held: Option<(i32, Option<&Chunk>, bool)> = None;
                let mut y = b.hi[1] - 1;
                while y >= b.lo[1] {
                    let ky = y.div_euclid(CHUNK);
                    let (ch, want) = match held {
                        Some((k, ch, want)) if k == ky => (ch, want),
                        _ => {
                            let key = ChunkKey([kx, ky, kz]);
                            let want = listed(key);
                            let ch = world.chunk(key);
                            held = Some((ky, ch, want));
                            (ch, want)
                        }
                    };
                    // A chunk that is neither in the world nor being written is 32 levels of air
                    // that change nothing: cross it in one step. A planet tile is 8,704 blocks
                    // tall, so walking that air is most of the cost of lighting a column.
                    if ch.is_none() && !want {
                        y = ky * CHUNK - 1;
                        continue;
                    }
                    let blocking = blocks(ch.map_or(0, |c| c.get([x, y, z])));
                    let sky = if open && !blocking { 15 } else { 0 };
                    open &= !blocking;
                    if want {
                        set_level(out, &mut relit, [x, y, z], Channel::Sky, sky);
                    }
                    y -= 1;
                }
            }
        }
    }

    // Phase 2: the spread, shared with the block pass.
    spread(world, &blocks, &keys, out, &mut relit, Channel::Sky);

    for &k in &keys {
        if let Some(l) = out.get_mut(k) {
            l.settle();
        }
    }
    relit
}

/// The spread, shared by the sky pass and the block pass. A lit cell lights a neighbour that is in a
/// listed chunk, inside the bounds and not blocking, when that neighbour is more than one step
/// darker. The starting levels must already be written: the queue starts at every listed cell that
/// can light a darker neighbour, and a cell is queued again only when its level rises. Levels only
/// rise and are bounded by 15, so it always ends. It is breadth-first, falling by 1 a block in all
/// six directions.
///
/// A cell rises **once** only when the seeds are all one value, as the sky pass's are (0 or 15):
/// the walk is then level-ordered and the queue holds at most one entry a cell. The block pass
/// seeds mixed strengths in cell order, so a cell next to a dim lamp and a bright one can rise
/// twice. The result is the same either way, because a brighter source always wins.
fn spread(world: &World, blocks: &dyn Fn(u16) -> bool, keys: &[ChunkKey], out: &mut LightMap, relit: &mut Relit, ch: Channel) {
    let b = world.bounds;
    let listed = |k: ChunkKey| keys.binary_search(&k).is_ok();
    let open_to = |c: Cell| b.contains(c) && listed(ChunkKey::of(c)) && !blocks(world.get(c));
    let mut queue: VecDeque<Cell> = VecDeque::new();
    // The seeding walks chunk by chunk and holds the chunk's light and blocks across its cells. A
    // neighbour in the same chunk, which is most of them, is read from those, not looked up in the
    // maps; only a neighbour across a chunk face asks `out` and `world`, as `level_of` and `open_to`
    // do. The same cells are queued in the same order, so the result is unchanged.
    for &k in keys {
        let held = out.get(k);
        let held_blocks = world.chunk(k);
        let level_here = |c: Cell| held.map_or(0, |l| ch.read(l.get(index(c) as u16)));
        let open_here = |c: Cell| b.contains(c) && !blocks(held_blocks.map_or(0, |hc| hc.get(c)));
        for c in cells_in(k, b) {
            let s = level_here(c);
            let darker = |n: Cell| {
                if ChunkKey::of(n) == k {
                    open_here(n) && level_here(n) < s - 1
                } else {
                    open_to(n) && level_of(out, n, ch) < s - 1
                }
            };
            if s >= 2 && STEPS.iter().any(|&d| neighbour(c, d).is_some_and(&darker)) {
                queue.push_back(c);
            }
        }
    }
    while let Some(c) = queue.pop_front() {
        let s = level_of(out, c, ch);
        if s <= 1 {
            continue;
        }
        for d in STEPS {
            let Some(n) = neighbour(c, d) else { continue };
            if open_to(n) && level_of(out, n, ch) < s - 1 {
                set_level(out, relit, n, ch, s - 1);
                queue.push_back(n);
            }
        }
    }
}

/// Lights the listed chunks' block light from their emitters, in place in `out`. The sky light is
/// not touched.
///
/// Every listed cell's block light is first set to its own emitter's strength, `emit(id)` clamped
/// to 15, or 0 for a block that does not emit (and for air, which never emits, as it never blocks).
/// Then the light spreads out of those cells, falling by 1 a block and stopping at a cell that
/// `solid` says blocks light, as in [`sky_pass`]. A lamp at 15 lights its neighbour at 14, and so
/// on out to 0.
///
/// The emitter table is the caller's: `vox-core` does not know the materials, so `emit` is built
/// where block ids are resolved. As in the sky pass, only the cells of `chunks` are written and the
/// spread goes into them alone; a lamp in an unlisted chunk does not light a listed one, so a
/// caller lists the chunks next to a lamp as well.
pub fn block_pass(
    world: &World,
    emit: &dyn Fn(u16) -> u8,
    solid: &dyn Fn(u16) -> bool,
    chunks: &[ChunkKey],
    out: &mut LightMap,
) -> Relit {
    let b = world.bounds;
    let blocks = |id: u16| id != 0 && solid(id);
    let mut keys = chunks.to_vec();
    keys.sort();
    keys.dedup();
    let mut relit = Relit::default();
    for &k in &keys {
        out.entry(k);
    }

    // Phase 1: each listed cell starts at its own emitter's strength, so no light from an earlier
    // pass survives where the emitter was removed.
    for &k in &keys {
        let chunk = world.chunk(k);
        for c in cells_in(k, b) {
            let id = chunk.map_or(0, |ch| ch.get(c));
            let strength = if id == 0 { 0 } else { emit(id).min(15) };
            set_level(out, &mut relit, c, Channel::Block, strength);
        }
    }

    // Phase 2: the spread, shared with the sky pass.
    spread(world, &blocks, &keys, out, &mut relit, Channel::Block);

    for &k in &keys {
        if let Some(l) = out.get_mut(k) {
            l.settle();
        }
    }
    relit
}

/// Lights one column of chunks at `col` (a chunk `(x, z)`, not a block), through the whole of the
/// world's bounds: sky first, then block light.
///
/// **The listed set is what heals the border.** [`spread`] writes only into the chunks it is given,
/// so this lists the column's own chunks *and* those of the eight adjacent columns for which `lit`
/// says light has already been computed. A lamp a few blocks inside this column therefore spreads
/// into its lit neighbours in this one pass, with no seam and no second pass. A neighbour that is
/// not lit is left out: there is nothing there to spread into, and it will list *this* column in
/// turn when its own call comes (docs/design/light.md 2.3a).
///
/// Adding a column only ever raises light, so there is no un-light phase and the spread converges.
///
/// **This is not budgeted, and must not be called on the world thread.** A column is lit whole, on
/// the light worker, which has no tick to miss; the world thread's budget
/// (`LIGHT_CELLS_PER_TICK`) is for edits. The returned [`Relit`] says which chunks changed, and
/// `cells` says how many cells the call worked on, which is what the pacing in 2.3a is measured
/// against.
pub fn light_column(
    world: &World,
    solid: &dyn Fn(u16) -> bool,
    emit: &dyn Fn(u16) -> u8,
    col: (i32, i32),
    lit: &dyn Fn((i32, i32)) -> bool,
    out: &mut LightMap,
) -> Relit {
    let b = world.bounds;
    let blocks = |id: u16| id != 0 && solid(id);
    let ys = b.lo[1].div_euclid(CHUNK)..=(b.hi[1] - 1).div_euclid(CHUNK);
    // Only the chunks that are really there, with one empty chunk above and below each of them so
    // the light at their faces is right. A planet tile's column is 272 chunks and all but a few are
    // air: lighting those would store 8 MB of `Uniform(15)` a column and cost the time that made
    // the whole-world pass impossible. Air with no chunk is served open anyway (2.5), so it needs
    // no light of its own.
    let near: Vec<ChunkKey> = {
        let mut v: Vec<ChunkKey> = Vec::new();
        for ky in ys.clone() {
            let k = ChunkKey([col.0, ky, col.1]);
            if world.chunk(k).is_some() {
                for dy in -1..=1 {
                    let at = ky + dy;
                    if ys.contains(&at) {
                        v.push(ChunkKey([col.0, at, col.1]));
                    }
                }
            }
        }
        v.sort();
        v.dedup();
        v
    };
    let mine = near;

    // The column itself is computed from scratch: both passes reset the levels of the chunks they
    // are given before spreading.
    let mut relit = sky_pass(world, solid, &mine, out);
    relit.changed.extend(block_pass(world, emit, solid, &mine, out).changed);

    // The border, into the lit neighbours. `spread` only ever **raises** a level, so running it
    // over the wider set carries this column's light across the border without recomputing the
    // neighbours — which would erase what reached them from columns this call does not list.
    // That is why the neighbours are not simply passed to the passes above.
    let mut wider = mine.clone();
    for (dx, dz) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
        let at = (col.0 + dx, col.1 + dz);
        if lit(at) {
            wider.extend(mine.iter().map(|k| ChunkKey([at.0, k.0[1], at.1])));
        }
    }
    if wider.len() > mine.len() {
        wider.sort();
        wider.dedup();
        spread(world, &blocks, &wider, out, &mut relit, Channel::Sky);
        spread(world, &blocks, &wider, out, &mut relit, Channel::Block);
        for &k in &wider {
            if let Some(l) = out.get_mut(k) {
                l.settle();
            }
        }
    }
    relit
}

/// What one call of [`edit`] may spend, and the fill it has not finished. A call spends one cell of
/// `left` for each cell it works on. When `left` runs out it returns, and the fill's frontier (the
/// cells taken down, the spread's queue and the step it is in) stays here, so the next call with
/// more cells picks it up at the same point. The steps do not depend on the allowance, so any number
/// of calls gives the same light and the same [`Relit`] as one call with the total.
#[derive(Debug, Default)]
pub struct Budget {
    left: usize,
    fill: Option<Fill>,
}

impl Budget {
    /// A budget for one call that may spend `cells` cells.
    pub fn new(cells: usize) -> Budget {
        Budget { left: cells, fill: None }
    }
    /// Gives the next call `cells` cells. An unfinished fill is kept.
    pub fn refill(&mut self, cells: usize) {
        self.left = cells;
    }
    /// True while a fill has not finished. Until it does the light is partly un-lit, so the caller
    /// must not edit another cell.
    pub fn is_pending(&self) -> bool {
        self.fill.is_some()
    }
    /// The cells the next call may still spend.
    pub fn left(&self) -> usize {
        self.left
    }
}

/// Relights the light after the block at `at` has changed, in place in `out`. The world already
/// holds the new block; `solid` and `emit` are the closures the passes take.
///
/// Light that rises (a block removed, a lamp placed) is seeded at `at` and spread out from it, as the
/// passes spread. Light that falls (a block placed in the open, a lamp broken) is taken down first:
/// the cells whose light could have come through `at` are un-lit, walking out from `at`, and the lit
/// cells beside them then feed a spread that lights them again from the sources still there. The sky
/// has one special case: a shaft of open sky under `at` loses its light all the way down to the
/// first block, and each cell's halo goes with it, so the walk goes down the column whatever the
/// chunks list (its blocks are read from the world, as the sky pass reads them).
///
/// Only the cells of `chunks` are written, as in the passes, and a cell outside the bounds or the
/// listed chunks changes nothing. The caller lists every chunk whose light may move, and passes the
/// same list on every call of one fill.
///
/// The fill is bounded by `budget`. When its cells run out the call returns with the light it has
/// written, and the rest waits in `budget` (see [`Budget`]). The returned [`Relit`] is the whole fill
/// so far, so the last call's is the edit's whole. A chunk whose light fell and came back in the
/// same fill is still listed, as any chunk a cell of which moved is.
///
/// A fill that is pending must finish before another cell is edited: a call for a different `at`
/// panics, because the light is only consistent again once the fill has finished.
pub fn edit(
    world: &World,
    solid: &dyn Fn(u16) -> bool,
    emit: &dyn Fn(u16) -> u8,
    at: Cell,
    chunks: &[ChunkKey],
    out: &mut LightMap,
    budget: &mut Budget,
) -> Relit {
    let mut keys = chunks.to_vec();
    keys.sort();
    keys.dedup();
    edit_sorted(world, solid, emit, at, &keys, out, budget)
}

/// [`edit`] for a list that is already sorted and without repeats. The queue sorts its list once a
/// tick and calls this, so an item does not copy or sort the chunk list again.
fn edit_sorted(
    world: &World,
    solid: &dyn Fn(u16) -> bool,
    emit: &dyn Fn(u16) -> u8,
    at: Cell,
    keys: &[ChunkKey],
    out: &mut LightMap,
    budget: &mut Budget,
) -> Relit {
    let mut fill = match budget.fill.take() {
        Some(f) => {
            assert!(f.at == at && f.keys == keys, "a pending light fill must finish before another edit starts");
            f
        }
        None => {
            if !writable(world, keys, at) {
                return Relit::default();
            }
            Fill::new(at)
        }
    };
    // a pending fill holds the list it began with. A new fill works on the caller's list and keeps a
    // copy only if it has to wait.
    let held = std::mem::take(&mut fill.keys);
    let list: &[ChunkKey] = if held.is_empty() { keys } else { &held };
    let mut left = budget.left;
    let done = fill.run(list, world, solid, emit, out, &mut left);
    budget.left = left;
    if done {
        for k in fill.relit.iter() {
            if let Some(l) = out.get_mut(k) {
                l.settle();
            }
        }
        return fill.relit;
    }
    fill.keys = if held.is_empty() { keys.to_vec() } else { held };
    let relit = fill.relit.clone();
    budget.fill = Some(fill);
    relit
}

/// The steps of a fill, run once per channel: the sky first, then the block light. The two channels
/// read the same blocks and write different nibbles, so their order does not change the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// the listed chunks get their light entries, one cell each, so a fill that lists many chunks pays
    /// for them; the channels' steps come after it
    Keys,
    /// the start of a channel: the cell's old level is read and cleared (no budget)
    Start,
    /// sky only: the cells under the cell, down to the first block, that were open to the sky,
    /// each taken down
    Down,
    /// the un-light walk: each cell taken down takes down its neighbours that were lit less
    Unlight,
    /// sky only: whether the column above the cell is open to the sky
    Above,
    /// the cell's own level, from its emitter, from the open sky, or from its lit neighbours (no budget)
    AtSeed,
    /// each cell taken down gets its own source back, and the lit cells beside it join the spread
    Seed,
    /// sky only: the cells under the cell relit, when the cell is open to the sky
    Walk,
    /// the spread: a breadth-first walk from the queue, as the passes spread
    Spread,
    /// every channel is done
    Done,
}

/// A fill in progress: everything a resumed call needs to go on from where the last one stopped.
#[derive(Debug)]
struct Fill {
    at: Cell,
    /// the list the fill began with, sorted and without repeats. It is kept only while the fill is
    /// pending: a fill that finishes in one call works on the caller's list and copies nothing
    keys: Vec<ChunkKey>,
    /// how many listed chunks have their entries made (see [`Step::Keys`])
    made: usize,
    relit: Relit,
    ch: Channel,
    step: Step,
    /// the cells taken down, with their levels before, in the order they were taken down
    unlit: Vec<(Cell, u8)>,
    /// how far the un-light walk has got through `unlit`
    cursor: usize,
    /// how far seeding has got through `unlit`
    seeded: usize,
    queue: VecDeque<Cell>,
    /// the height the column steps are at (a block's y, as the walk goes up or down)
    y: i64,
    /// sky: no block sits above `at` in the bounds
    open: bool,
}

/// Whether a cell is one this fill may write: in the bounds and in a listed chunk.
fn writable(world: &World, keys: &[ChunkKey], c: Cell) -> bool {
    world.bounds.contains(c) && keys.binary_search(&ChunkKey::of(c)).is_ok()
}

/// The level a cell gets from its own block: an emitter's strength, clamped as the block pass clamps
/// it. Air never emits. The sky's own seed depends on the column, so the caller works it out.
fn emitted(world: &World, emit: &dyn Fn(u16) -> u8, c: Cell) -> u8 {
    let id = world.get(c);
    if id == 0 { 0 } else { emit(id).min(15) }
}

impl Fill {
    fn new(at: Cell) -> Fill {
        Fill {
            at,
            keys: Vec::new(),
            made: 0,
            relit: Relit::default(),
            ch: Channel::Sky,
            step: Step::Keys,
            unlit: Vec::new(),
            cursor: 0,
            seeded: 0,
            queue: VecDeque::new(),
            y: 0,
            open: true,
        }
    }

    /// Works through the steps until they are done (true) or `left` runs out (false). Each cell
    /// worked on costs one from `left`, and the check is made before each one, so the frontier is
    /// always at a cell boundary.
    fn run(&mut self, keys: &[ChunkKey], world: &World, solid: &dyn Fn(u16) -> bool, emit: &dyn Fn(u16) -> u8, out: &mut LightMap, left: &mut usize) -> bool {
        let b = world.bounds;
        let at = self.at;
        let blocks = |c: Cell| {
            let id = world.get(c);
            id != 0 && solid(id)
        };
        let can = |c: Cell| writable(world, keys, c);
        // as the passes: air never blocks, and only a listed cell that does not block takes light
        let open_to = |c: Cell| can(c) && !blocks(c);
        loop {
            let ch = self.ch;
            match self.step {
                Step::Done => return true,
                Step::Keys => {
                    while self.made < keys.len() {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        out.entry(keys[self.made]);
                        self.made += 1;
                    }
                    self.step = Step::Start;
                }
                Step::Start => {
                    let old = level_of(out, at, ch);
                    self.unlit.clear();
                    self.cursor = 0;
                    self.seeded = 0;
                    self.queue.clear();
                    self.open = true;
                    if old > 0 {
                        set_level(out, &mut self.relit, at, ch, 0);
                        self.unlit.push((at, old));
                    }
                    self.y = at[1] as i64 - 1;
                    // a cell at 15 is open to the sky, and so is the column under it
                    self.step = if ch == Channel::Sky && old == 15 { Step::Down } else { Step::Unlight };
                }
                Step::Down => {
                    while self.y >= b.lo[1] as i64 {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let c = [at[0], self.y as i32, at[2]];
                        if blocks(c) {
                            break;
                        }
                        if can(c) {
                            let s = level_of(out, c, ch);
                            if s > 0 {
                                set_level(out, &mut self.relit, c, ch, 0);
                                self.unlit.push((c, s));
                            }
                        }
                        self.y -= 1;
                    }
                    self.step = Step::Unlight;
                }
                Step::Unlight => {
                    while self.cursor < self.unlit.len() {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let (c, old) = self.unlit[self.cursor];
                        self.cursor += 1;
                        for d in STEPS {
                            let Some(n) = neighbour(c, d) else { continue };
                            if !can(n) {
                                continue;
                            }
                            // lit less than the cell taken down: it was lit through it, so it goes
                            // too. A cell lit as much or more has another source and stays.
                            let s = level_of(out, n, ch);
                            if s != 0 && s < old {
                                set_level(out, &mut self.relit, n, ch, 0);
                                self.unlit.push((n, s));
                            }
                        }
                    }
                    self.y = at[1] as i64 + 1;
                    self.step = if ch == Channel::Sky { Step::Above } else { Step::AtSeed };
                }
                Step::Above => {
                    while self.y < b.hi[1] as i64 {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        if blocks([at[0], self.y as i32, at[2]]) {
                            self.open = false;
                            break;
                        }
                        self.y += 1;
                    }
                    self.y = at[1] as i64 - 1;
                    self.step = Step::AtSeed;
                }
                Step::AtSeed => {
                    let v0 = match ch {
                        Channel::Sky => {
                            if self.open && !blocks(at) {
                                15
                            } else {
                                0
                            }
                        }
                        Channel::Block => emitted(world, emit, at),
                    };
                    // a cell that takes light may take it from a lit neighbour; the spread then
                    // carries on from here. Cells taken down are zero for now, and the spread
                    // reaches them from the cells beside them.
                    let mut pull = 0;
                    if open_to(at) {
                        for d in STEPS {
                            if let Some(n) = neighbour(at, d).filter(|&n| can(n)) {
                                pull = pull.max(level_of(out, n, ch).saturating_sub(1));
                            }
                        }
                    }
                    let v = v0.max(pull);
                    if v > 0 {
                        set_level(out, &mut self.relit, at, ch, v);
                        self.queue.push_back(at);
                    }
                    self.step = Step::Seed;
                }
                Step::Seed => {
                    while self.seeded < self.unlit.len() {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let (c, old) = self.unlit[self.seeded];
                        self.seeded += 1;
                        if c != at {
                            // the cells under `at` in its column are the walk's: whether they see
                            // the sky depends on `at`, which the walk checks
                            let under = ch == Channel::Sky && c[0] == at[0] && c[2] == at[2] && c[1] < at[1];
                            if !under {
                                // a sky cell that was at 15 is open to the sky, and `at` does not
                                // change that for the cells off its column
                                let v = match ch {
                                    Channel::Sky => {
                                        if old == 15 {
                                            15
                                        } else {
                                            0
                                        }
                                    }
                                    Channel::Block => emitted(world, emit, c),
                                };
                                if v > 0 && can(c) {
                                    set_level(out, &mut self.relit, c, ch, v);
                                    self.queue.push_back(c);
                                }
                            }
                        }
                        // the lit cells beside a cell taken down are the boundary the spread
                        // lights the cell again from
                        for d in STEPS {
                            if let Some(n) = neighbour(c, d).filter(|&n| can(n) && level_of(out, n, ch) >= 2) {
                                self.queue.push_back(n);
                            }
                        }
                    }
                    self.y = at[1] as i64 - 1;
                    self.step = if ch == Channel::Sky && self.open && !blocks(at) { Step::Walk } else { Step::Spread };
                }
                Step::Walk => {
                    while self.y >= b.lo[1] as i64 {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let c = [at[0], self.y as i32, at[2]];
                        if blocks(c) {
                            break;
                        }
                        if can(c) && level_of(out, c, ch) < 15 {
                            set_level(out, &mut self.relit, c, ch, 15);
                            self.queue.push_back(c);
                        }
                        self.y -= 1;
                    }
                    self.step = Step::Spread;
                }
                Step::Spread => {
                    while !self.queue.is_empty() {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let Some(c) = self.queue.pop_front() else { break };
                        let s = level_of(out, c, ch);
                        if s <= 1 {
                            continue;
                        }
                        for d in STEPS {
                            let Some(n) = neighbour(c, d) else { continue };
                            if open_to(n) && level_of(out, n, ch) < s - 1 {
                                set_level(out, &mut self.relit, n, ch, s - 1);
                                self.queue.push_back(n);
                            }
                        }
                    }
                    if ch == Channel::Sky {
                        self.ch = Channel::Block;
                        self.step = Step::Start;
                    } else {
                        self.step = Step::Done;
                    }
                }
            }
        }
    }
}

/// Most cells the light work may spend in one tick, across every queued edit and chunk relight
/// (see [`LightQueue::step`]). It is the number `BUILD_PER_TICK` uses (4,096 blocks): a tick spends
/// on light about what a build already spends on blocks. A cell is one visit: a block read, a light write, or a
/// chunk's light entry made for a fill's list (one per listed chunk). This counts work, not time, and
/// every target spends the same.
pub const LIGHT_CELLS_PER_TICK: usize = 4_096;

/// Most edits the queue holds before the oldest is dropped for a whole-chunk relight (see
/// [`LightQueue::push_edit`]). An edit is 12 bytes, so the cap is 48 KiB. A player's edits come at
/// most 10 a second (design 2.4), so this is about seven minutes of one player's edits at that rate
/// before anything is dropped.
pub const LIGHT_QUEUE_MOST: usize = 4_096;

/// The light work not yet done: edits, whole-chunk relights and the one item in progress.
///
/// [`LightQueue::step`] spends at most [`LIGHT_CELLS_PER_TICK`] cells a call. Nothing waits on the
/// light: an edit's block is already in the world and is confirmed at once, and the light follows
/// over the next ticks (design 2.4). A fill that does not finish in a call keeps its frontier in the
/// [`Budget`] and resumes in the next call, so the work is spread over as many calls as it needs.
///
/// Order: an edit goes first, oldest first, unless a whole-chunk relight waits within one chunk of it in
/// x and z (at any height). Then the whole relights go first, as they always did. The reason is what an
/// edit reads: the light beside it as it stands. A whole relight writes only its own chunk, so an edit
/// that settled against a neighbour still owed a whole relight would be left stale there. An item in
/// progress is never interrupted. Nothing is dropped but two things: an edit past the cap (its chunk and the six round it
/// are relit whole instead), and a whole relight of a chunk that is not in `chunks`, which is not
/// loaded and so has nothing to relight here. The queue does not keep that request, so whatever loads
/// a chunk must light it.
#[derive(Debug, Default)]
pub struct LightQueue {
    /// edits waiting, oldest first; at most [`LIGHT_QUEUE_MOST`]
    edits: VecDeque<Cell>,
    /// chunks waiting for a whole relight; a set, so a chunk waits once however often it is asked
    /// for, and the list is bounded by the chunks in the world
    whole: BTreeSet<ChunkKey>,
    /// the item in progress, kept out of the two lists so that dropping the oldest edit never
    /// touches a fill that is pending
    current: Option<Current>,
    budget: Budget,
}

/// The item the queue is working on.
#[derive(Debug)]
enum Current {
    Edit(Cell),
    Chunk(ChunkRelight),
}

impl LightQueue {
    /// True when no work waits and none is half done. A queue that is empty costs nothing to step.
    pub fn is_empty(&self) -> bool {
        self.current.is_none() && self.edits.is_empty() && self.whole.is_empty()
    }

    /// True while a single-cell edit waits or is in progress.
    pub fn has_edit(&self) -> bool {
        !self.edits.is_empty() || matches!(self.current, Some(Current::Edit(_)))
    }

    /// The chunk of each edit that waits or is in progress.
    pub fn edit_chunks(&self) -> impl Iterator<Item = ChunkKey> + '_ {
        let current = match &self.current {
            Some(Current::Edit(at)) => Some(ChunkKey::of(*at)),
            _ => None,
        };
        self.edits.iter().map(|at| ChunkKey::of(*at)).chain(current)
    }

    /// True while a whole relight of `key` waits or is in progress.
    pub fn owes_whole(&self, key: ChunkKey) -> bool {
        self.whole.contains(&key) || matches!(&self.current, Some(Current::Chunk(cr)) if cr.key == key)
    }

    /// True when a whole relight waits for a chunk within one chunk of `k` in x and z, at any height.
    /// That is the neighbourhood an edit's light can reach and read (light is at most 15, less than a
    /// chunk), so the edit must wait for those relights (see the order note on [`LightQueue`]).
    fn owed_near(&self, k: ChunkKey) -> bool {
        let [x, _, z] = k.0;
        (x.saturating_sub(1)..=x.saturating_add(1)).any(|wx| {
            self.whole
                .range(ChunkKey([wx, i32::MIN, i32::MIN])..=ChunkKey([wx, i32::MAX, i32::MAX]))
                .any(|w| (i64::from(w.0[2]) - i64::from(z)).abs() <= 1)
        })
    }

    /// Queues the relight of an edited cell (the world already holds the new block).
    ///
    /// Past [`LIGHT_QUEUE_MOST`] the oldest edit is dropped and its chunk is queued for a whole
    /// relight instead, so a flood of edits costs chunks, not memory. The chunk's six neighbours are
    /// queued too: light that crossed the seam from the dropped edit's chunk has to be relit on the
    /// far side, and a whole relight only reads the light beside it (see [`ChunkRelight`]). A
    /// neighbour that is not loaded is dropped at step time.
    pub fn push_edit(&mut self, cell: Cell) {
        while self.edits.len() >= LIGHT_QUEUE_MOST {
            let Some(old) = self.edits.pop_front() else { break };
            let k = ChunkKey::of(old);
            self.whole.insert(k);
            for d in STEPS {
                self.whole.insert(ChunkKey(std::array::from_fn(|i| k.0[i].saturating_add(d[i]))));
            }
        }
        self.edits.push_back(cell);
    }

    /// Queues a whole relight of one chunk (a fill or a build calls this once per chunk it touched).
    pub fn push_chunk(&mut self, key: ChunkKey) {
        self.whole.insert(key);
    }

    /// Works on the queue for one tick: spends at most [`LIGHT_CELLS_PER_TICK`] cells and returns the
    /// chunks whose light moved in this call.
    ///
    /// `chunks` is the set of loaded chunks light may be written in, as for [`edit`]. A chunk that is
    /// not in it is skipped. An edit that is pending keeps the list it began with, so a chunk that
    /// loads or unloads between calls cannot break the fill (`edit` checks that the list is the same).
    ///
    /// A call that leaves work behind has spent its whole allowance. A fill still pending reports the
    /// chunks it has changed so far, so a chunk may appear in more than one call's result. Each call
    /// sorts `chunks` once and copies a pending fill's list: that is once a tick, not once an item.
    pub fn step(
        &mut self,
        world: &World,
        solid: &dyn Fn(u16) -> bool,
        emit: &dyn Fn(u16) -> u8,
        chunks: &[ChunkKey],
        out: &mut LightMap,
    ) -> Relit {
        let mut relit = Relit::default();
        if self.is_empty() {
            return relit;
        }
        let mut listed = chunks.to_vec();
        listed.sort();
        listed.dedup();
        // the list a pending fill began with (read before the refill; a pending fill is always the
        // item in progress, so this is the list `edit` expects)
        let began = self.budget.fill.as_ref().map(|f| f.keys.clone());
        self.budget.refill(LIGHT_CELLS_PER_TICK);
        loop {
            if self.current.is_none() {
                if self.budget.left == 0 {
                    break;
                }
                let front = self.edits.front().copied();
                let next = match front {
                    Some(at) if !self.owed_near(ChunkKey::of(at)) => {
                        self.edits.pop_front();
                        Current::Edit(at)
                    }
                    _ => match self.whole.pop_first() {
                        Some(k) => {
                            // a chunk that is not loaded has nothing to relight
                            if listed.binary_search(&k).is_err() {
                                continue;
                            }
                            Current::Chunk(ChunkRelight::new(k, world.bounds))
                        }
                        // no whole relight waits at all, so an edit goes even if one was near
                        None => match self.edits.pop_front() {
                            Some(at) => Current::Edit(at),
                            None => break,
                        },
                    },
                };
                // an item costs at least one cell, so a long run of cheap items still ends
                self.budget.left -= 1;
                self.current = Some(next);
            }
            let finished = match &mut self.current {
                Some(Current::Edit(at)) => {
                    let keys: &[ChunkKey] = match &began {
                        Some(keys) if self.budget.is_pending() => keys.as_slice(),
                        _ => listed.as_slice(),
                    };
                    let r = edit_sorted(world, solid, emit, *at, keys, out, &mut self.budget);
                    relit.edited.extend(r.changed.iter().copied());
                    relit.changed.extend(r.changed);
                    !self.budget.is_pending()
                }
                Some(Current::Chunk(cr)) => {
                    let env = Around { world, solid, emit, listed: &listed };
                    cr.run(env, out, &mut self.budget.left, &mut relit)
                }
                None => break,
            };
            if !finished {
                break;
            }
            self.current = None;
        }
        relit
    }
}

/// The order a whole relight goes through the sky and then the block light, one chunk alone. Each
/// stage is the matching part of [`sky_pass`] or [`block_pass`], cell by cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChunkStep {
    /// sky: each column of the chunk, scanned down the whole world (as `sky_pass` does)
    Columns,
    /// block: each cell takes its emitter's strength
    Emit,
    /// the cells that can light a darker neighbour in the chunk are queued
    Seed,
    /// the spread, as `spread` does it, inside the chunk
    Spread,
    Done,
}

/// One chunk's light, relit in budgeted pieces: the sky pass and then the block pass, over that chunk
/// alone. The chunk is written only where it is. Its border cells take light from the listed neighbours
/// as it stands (the seed stage), so those neighbours must be right already. Light that the chunk's old
/// light gave a neighbour is not taken back; that is why a degraded edit queues the six chunks round it.
/// The cursors keep the place between calls, and each cell visited costs one from the budget.
#[derive(Debug)]
struct ChunkRelight {
    key: ChunkKey,
    ch: Channel,
    stage: ChunkStep,
    /// the cursor: a column in the sky's first stage, a cell in the others
    at: usize,
    /// sky columns: the height the scan is at, and whether it is still open to the sky
    y: i64,
    open: bool,
    queue: VecDeque<Cell>,
}

/// What a whole relight reads, borrowed for one call: the world, the two closures the passes take, and
/// the chunks light may be written in (the seam reads only those).
#[derive(Clone, Copy)]
struct Around<'a> {
    world: &'a World,
    solid: &'a dyn Fn(u16) -> bool,
    emit: &'a dyn Fn(u16) -> u8,
    listed: &'a [ChunkKey],
}

impl ChunkRelight {
    fn new(key: ChunkKey, b: Bounds) -> ChunkRelight {
        ChunkRelight {
            key,
            ch: Channel::Sky,
            stage: ChunkStep::Columns,
            at: 0,
            y: b.hi[1] as i64 - 1,
            open: true,
            queue: VecDeque::new(),
        }
    }

    /// Works until the chunk is relit (true) or `left` runs out (false). `relit` gets the chunk when
    /// a cell in it moved.
    fn run(&mut self, env: Around, out: &mut LightMap, left: &mut usize, relit: &mut Relit) -> bool {
        let Around { world, solid, emit, listed } = env;
        let b = world.bounds;
        let k = self.key;
        let xs = axis_span(k.0[0], b.lo[0], b.hi[0]);
        let ys = axis_span(k.0[1], b.lo[1], b.hi[1]);
        let zs = axis_span(k.0[2], b.lo[2], b.hi[2]);
        let len = |r: &Range<i32>| (r.end - r.start).max(0) as usize;
        let (nx, ny, nz) = (len(&xs), len(&ys), len(&zs));
        let n = nx * ny * nz;
        let blocks = |id: u16| id != 0 && solid(id);
        // the i-th cell, in the order `cells_in` gives them; only called for i < n, so nx and ny > 0
        let cell = |i: usize| {
            [xs.start + (i % nx) as i32, ys.start + ((i / nx) % ny) as i32, zs.start + (i / (nx * ny)) as i32]
        };
        // as the passes: only a cell of this chunk that does not block takes light
        let open_to = |c: Cell| b.contains(c) && ChunkKey::of(c) == k && !blocks(world.get(c));
        out.entry(k);
        loop {
            match self.stage {
                ChunkStep::Columns => {
                    while self.at < nx * nz {
                        let x = xs.start + (self.at % nx) as i32;
                        let z = zs.start + (self.at / nx) as i32;
                        while self.y >= b.lo[1] as i64 {
                            // An absent chunk is all air, so the scan can cross it in one budget
                            // cell instead of walking its 32 empty levels: a planet tile is 8,704
                            // blocks tall, and walking it is why the old whole-world pass took
                            // minutes. **Never the chunk being relit**: its own levels must be
                            // written, absent or not, or a listed-but-absent chunk ends dark where
                            // a full pass leaves it open (its entry starts at uniform(0, 0)).
                            let ky = self.y.div_euclid(CHUNK as i64);
                            if ky as i32 != k.0[1] && world.chunk(ChunkKey([k.0[0], ky as i32, k.0[2]])).is_none() {
                                if *left == 0 {
                                    return false;
                                }
                                *left -= 1;
                                // Skip to the bottom of this chunk; the next iteration will check the chunk below.
                                self.y = ky * CHUNK as i64 - 1;
                                continue;
                            }
                            if *left == 0 {
                                return false;
                            }
                            *left -= 1;
                            let y = self.y as i32;
                            self.y -= 1;
                            let blocking = blocks(world.get([x, y, z]));
                            if ys.contains(&y) {
                                let sky = if self.open && !blocking { 15 } else { 0 };
                                set_level(out, relit, [x, y, z], Channel::Sky, sky);
                            }
                            self.open &= !blocking;
                        }
                        self.at += 1;
                        self.y = b.hi[1] as i64 - 1;
                        self.open = true;
                    }
                    self.at = 0;
                    self.stage = ChunkStep::Seed;
                }
                ChunkStep::Emit => {
                    while self.at < n {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let c = cell(self.at);
                        self.at += 1;
                        let id = world.get(c);
                        let strength = if id == 0 { 0 } else { emit(id).min(15) };
                        set_level(out, relit, c, Channel::Block, strength);
                    }
                    self.at = 0;
                    self.stage = ChunkStep::Seed;
                }
                ChunkStep::Seed => {
                    while self.at < n {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        let c = cell(self.at);
                        self.at += 1;
                        // light that comes in from a listed chunk beside this one. The chunk is relit alone,
                        // so its border cells take it from the neighbour as it stands (a cave mouth, a lamp
                        // over the seam). The neighbour is read here, never written.
                        if open_to(c) {
                            let brightest = STEPS
                                .iter()
                                .filter_map(|&d| neighbour(c, d))
                                .filter(|&nb| {
                                    b.contains(nb)
                                        && ChunkKey::of(nb) != k
                                        && listed.binary_search(&ChunkKey::of(nb)).is_ok()
                                })
                                .map(|nb| level_of(out, nb, self.ch))
                                .max()
                                .unwrap_or(0);
                            let from = brightest.saturating_sub(1);
                            if from > level_of(out, c, self.ch) {
                                set_level(out, relit, c, self.ch, from);
                            }
                        }
                        let s = level_of(out, c, self.ch);
                        if s >= 2
                            && STEPS.iter().any(|&d| {
                                neighbour(c, d).is_some_and(|nb| open_to(nb) && level_of(out, nb, self.ch) < s - 1)
                            })
                        {
                            self.queue.push_back(c);
                        }
                    }
                    self.at = 0;
                    self.stage = ChunkStep::Spread;
                }
                ChunkStep::Spread => {
                    while let Some(c) = self.queue.front().copied() {
                        if *left == 0 {
                            return false;
                        }
                        *left -= 1;
                        self.queue.pop_front();
                        let s = level_of(out, c, self.ch);
                        if s <= 1 {
                            continue;
                        }
                        for d in STEPS {
                            let Some(nb) = neighbour(c, d) else { continue };
                            if open_to(nb) && level_of(out, nb, self.ch) < s - 1 {
                                set_level(out, relit, nb, self.ch, s - 1);
                                self.queue.push_back(nb);
                            }
                        }
                    }
                    if self.ch == Channel::Sky {
                        self.ch = Channel::Block;
                        self.stage = ChunkStep::Emit;
                    } else {
                        self.stage = ChunkStep::Done;
                    }
                }
                ChunkStep::Done => {
                    if let Some(l) = out.get_mut(k) {
                        l.settle();
                    }
                    return true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod sky_tests;

#[cfg(test)]
mod block_tests;

#[cfg(test)]
mod edit_tests;

#[cfg(test)]
mod column_tests;

#[cfg(test)]
mod queue_tests;

#[cfg(test)]
mod column_cost;
