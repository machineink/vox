//! Light in a chunk: per cell, the sky light and the block light, each 0 to 15, in one byte
//! (sky in the high nibble, block in the low one). Light is a pure function of the blocks, so it
//! is not kept with them: this is the store, its run-length form for the wire and the disk, and
//! the checks a decode makes before it builds anything, and the sky and block passes that light a
//! set of chunks from the blocks. The design is docs/design/light.md, sections 2.1 to 2.3 and 2.6.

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
}

impl Relit {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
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
                for y in (b.lo[1]..b.hi[1]).rev() {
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
                    let blocking = blocks(ch.map_or(0, |c| c.get([x, y, z])));
                    let sky = if open && !blocking { 15 } else { 0 };
                    open &= !blocking;
                    if want {
                        set_level(out, &mut relit, [x, y, z], Channel::Sky, sky);
                    }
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
    for &k in keys {
        for c in cells_in(k, b) {
            let s = level_of(out, c, ch);
            if s >= 2 && STEPS.iter().any(|&d| neighbour(c, d).is_some_and(|n| open_to(n) && level_of(out, n, ch) < s - 1)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A blob from `(run length, value)` pairs, written the way `encode` writes them.
    fn blob(runs: &[(usize, u8)]) -> Vec<u8> {
        let mut out = Vec::new();
        for &(n, v) in runs {
            varint(&mut out, n as u32);
            out.push(v);
        }
        out
    }

    fn round_trip(l: &ChunkLight) -> ChunkLight {
        let bytes = l.encode();
        let back = ChunkLight::decode(&bytes).expect("own encoding decodes");
        assert_eq!(back.encode(), bytes, "the encoding is stable");
        back
    }

    /// A small deterministic generator for the test fields (no crate rng in vox-core).
    fn lcg(seed: u64) -> impl FnMut() -> u8 {
        let mut s = seed;
        move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u8
        }
    }

    #[test]
    fn nibbles_pack_and_unpack() {
        let mut l = ChunkLight::uniform(15, 0);
        l.set(5, 3, 12);
        assert_eq!(l.get(5), (3, 12));
        assert_eq!(l.get(6), (15, 0));
        l.set(5, 15, 15);
        assert_eq!(l.get(5), (15, 15));
        // out-of-range values are clamped, so they never spill into the other nibble
        l.set(7, 99, 200);
        assert_eq!(l.get(7), (15, 15));
    }

    #[test]
    fn uniform_round_trip_stays_uniform() {
        let open = ChunkLight::uniform(15, 0);
        let back = round_trip(&open);
        assert!(back.is_uniform());
        assert_eq!(back.get(0), (15, 0));
        assert_eq!(back.get((VOL - 1) as u16), (15, 0));
        // one run of VOL cells: the varint 32768 (three bytes) and the value
        assert_eq!(open.encode(), vec![0x80, 0x80, 0x02, 0xF0]);
    }

    #[test]
    fn set_that_matches_uniform_stays_uniform() {
        let mut l = ChunkLight::uniform(0, 0);
        l.set(100, 0, 0);
        assert!(l.is_uniform());
        l.set(100, 0, 7);
        assert!(!l.is_uniform());
        assert_eq!(l.get(100), (0, 7));
        assert_eq!(l.get(101), (0, 0));
    }

    #[test]
    fn dense_round_trip_is_exact() {
        let mut l = ChunkLight::uniform(15, 0);
        for i in (0..VOL).step_by(37) {
            l.set(i as u16, (i % 16) as u8, (i / 37 % 16) as u8);
        }
        assert!(!l.is_uniform());
        let back = round_trip(&l);
        assert_eq!(back, l);
        for i in 0..VOL {
            assert_eq!(back.get(i as u16), l.get(i as u16));
        }
    }

    #[test]
    fn a_daylight_shaft_encodes_in_runs() {
        // dark below cell 10240 (y < 10), open sky above: two runs. 10240 is two varint bytes and
        // 22528 three, so 2 + 1 + 3 + 1 = 7 bytes
        let mut l = ChunkLight::uniform(0, 0);
        for i in 10240..VOL {
            l.set(i as u16, 15, 0);
        }
        let bytes = l.encode();
        assert_eq!(bytes.len(), 7);
        assert_eq!(round_trip(&l), l);
    }

    #[test]
    fn decode_accepts_runs_of_one_value_as_uniform() {
        let l = ChunkLight::decode(&blob(&[(VOL - 1, 7), (1, 7)])).expect("one value in two runs");
        assert!(l.is_uniform());
        assert_eq!(l.get(0), (0, 7));
    }

    #[test]
    fn worst_case_fits_the_limit() {
        // every cell differs from the next: VOL runs of one cell, exactly MAX_LIGHT_BLOB bytes
        let mut l = ChunkLight::uniform(0, 0);
        for i in (1..VOL).step_by(2) {
            l.set(i as u16, 1, 0);
        }
        let bytes = l.encode();
        assert_eq!(bytes.len(), MAX_LIGHT_BLOB);
        assert_eq!(round_trip(&l), l);
    }

    #[test]
    fn refuses_a_short_blob() {
        assert_eq!(ChunkLight::decode(&[]).unwrap_err(), LightError::Short);
        assert_eq!(ChunkLight::decode(&blob(&[(VOL - 1, 0)])).unwrap_err(), LightError::Short);
        assert_eq!(ChunkLight::decode(&blob(&[(100, 0), (100, 1)])).unwrap_err(), LightError::Short);
    }

    #[test]
    fn refuses_a_long_blob() {
        assert_eq!(ChunkLight::decode(&blob(&[(VOL + 1, 0)])).unwrap_err(), LightError::Long);
        // a run that goes past the cells left, after the others have covered most of them
        assert_eq!(ChunkLight::decode(&blob(&[(VOL - 1, 1), (2, 2)])).unwrap_err(), LightError::Long);
    }

    #[test]
    fn refuses_a_zero_run() {
        assert_eq!(ChunkLight::decode(&blob(&[(0, 0), (VOL, 0)])).unwrap_err(), LightError::Zero);
        assert_eq!(ChunkLight::decode(&blob(&[(VOL, 0), (0, 0)])).unwrap_err(), LightError::Trailing);
    }

    #[test]
    fn refuses_trailing_bytes() {
        let mut one = blob(&[(VOL, 3)]);
        one.push(0x00);
        assert_eq!(ChunkLight::decode(&one).unwrap_err(), LightError::Trailing);
        // the start of another run is trailing too, even when it is cut short
        let mut cut = blob(&[(VOL, 3)]);
        cut.push(0x80);
        assert_eq!(ChunkLight::decode(&cut).unwrap_err(), LightError::Trailing);
    }

    #[test]
    fn refuses_a_blob_too_big_before_reading_it() {
        let big = vec![0x01u8; MAX_LIGHT_BLOB + 1];
        assert_eq!(ChunkLight::decode(&big).unwrap_err(), LightError::TooBig);
    }

    #[test]
    fn refuses_a_malformed_run() {
        // a run with no value byte
        let mut cut = Vec::new();
        varint(&mut cut, 5);
        assert_eq!(ChunkLight::decode(&cut).unwrap_err(), LightError::Bad);
        // a varint in a longer form than it needs (1 written as two bytes)
        assert_eq!(ChunkLight::decode(&[0x81, 0x00, 0x00]).unwrap_err(), LightError::Bad);
        // a varint that runs off the end of the blob
        assert_eq!(ChunkLight::decode(&[0x80]).unwrap_err(), LightError::Bad);
    }

    #[test]
    fn encode_then_decode_is_the_identity_over_some_fields() {
        let mut fields: Vec<ChunkLight> = Vec::new();

        // open sky above a dark band, as a chunk under the ground's surface
        let mut shaft = ChunkLight::uniform(0, 0);
        for i in 10240..VOL {
            shaft.set(i as u16, 15, 0);
        }
        fields.push(shaft);

        // a lamp's block light, falling by one a block in Manhattan distance
        let mut halo = ChunkLight::uniform(0, 0);
        for i in 0..VOL {
            let (x, y, z) = (i % 32, i / 1024, (i / 32) % 32);
            let d = x.abs_diff(16) + y.abs_diff(12) + z.abs_diff(16);
            let b = 15usize.saturating_sub(d) as u8;
            if b > 0 {
                halo.set(i as u16, 0, b);
            }
        }
        fields.push(halo);

        // noise in both nibbles: the worst case for runs
        let mut next = lcg(7);
        let mut noisy = ChunkLight::uniform(0, 0);
        for i in 0..VOL {
            let v = next();
            noisy.set(i as u16, v >> 4, v & 0x0F);
        }
        fields.push(noisy);

        // one cell off a uniform chunk
        let mut one_off = ChunkLight::uniform(15, 0);
        one_off.set(12345, 2, 9);
        fields.push(one_off);

        // stripes of three values, repeating every three cells
        let mut stripes = ChunkLight::uniform(0, 0);
        for i in 0..VOL {
            stripes.set(i as u16, (i % 3) as u8, 0);
        }
        fields.push(stripes);

        for f in &fields {
            let back = round_trip(f);
            assert_eq!(&back, f);
            for i in 0..VOL {
                assert_eq!(back.get(i as u16), f.get(i as u16));
            }
        }
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;

    const STONE: u16 = 1;
    const GLASS: u16 = 2;
    /// A 2 x 2 x 2 chunk world, so there are chunk boundaries at 32.
    const B: Bounds = Bounds { lo: [0; 3], hi: [64; 3] };

    fn stone(id: u16) -> bool {
        id == STONE
    }

    fn all_keys() -> Vec<ChunkKey> {
        let mut v = Vec::new();
        for x in 0..2 {
            for y in 0..2 {
                for z in 0..2 {
                    v.push(ChunkKey([x, y, z]));
                }
            }
        }
        v
    }

    fn fill(w: &mut World, lo: Cell, hi: Cell, id: u16) {
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    w.set([x, y, z], id);
                }
            }
        }
    }

    /// The `(sky, block)` at a cell that the map holds.
    fn light_at(out: &LightMap, c: Cell) -> (u8, u8) {
        out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16)
    }

    fn sky(out: &LightMap, c: Cell) -> u8 {
        light_at(out, c).0
    }

    /// A world with a stone floor below y 10 and a stone roof at y 40 over x < 40: a cave of air
    /// between them, open on its east side at x 40, where the air goes up to the sky.
    fn cave() -> World {
        let mut w = World::new(B, 2);
        fill(&mut w, [0, 0, 0], [64, 10, 64], STONE);
        fill(&mut w, [0, 40, 0], [40, 41, 64], STONE);
        w
    }

    #[test]
    fn an_open_column_is_15_all_the_way_down() {
        let w = World::new(B, 2);
        let mut out = LightMap::default();
        let relit = sky_pass(&w, &stone, &all_keys(), &mut out);
        for y in [0, 1, 31, 32, 63] {
            assert_eq!(sky(&out, [5, y, 5]), 15, "y {y}");
        }
        // every chunk went from dark to lit
        assert_eq!(relit.len(), 8);
    }

    #[test]
    fn a_roof_puts_0_under_it() {
        let mut w = World::new(B, 2);
        fill(&mut w, [0, 40, 0], [64, 41, 64], STONE);
        let mut out = LightMap::default();
        let relit = sky_pass(&w, &stone, &all_keys(), &mut out);
        for y in [0, 39, 40] {
            assert_eq!(sky(&out, [9, y, 9]), 0, "under the roof at y {y}");
        }
        for y in [41, 63] {
            assert_eq!(sky(&out, [9, y, 9]), 15, "above the roof at y {y}");
        }
        // the dark chunk under the roof is one byte, and it did not change
        assert!(out.get(ChunkKey([0, 0, 0])).expect("listed").is_uniform());
        assert!(!relit.contains(ChunkKey([0, 0, 0])));
        assert!(relit.contains(ChunkKey([0, 1, 0])));
    }

    #[test]
    fn a_cave_mouth_is_lit_falling_by_one_a_block() {
        let w = cave();
        let mut out = LightMap::default();
        sky_pass(&w, &stone, &all_keys(), &mut out);
        assert_eq!(sky(&out, [40, 20, 5]), 15, "the opening");
        assert_eq!(sky(&out, [39, 20, 5]), 14);
        assert_eq!(sky(&out, [38, 20, 5]), 13);
        assert_eq!(sky(&out, [37, 20, 5]), 12);
        assert_eq!(sky(&out, [30, 20, 5]), 5);
        // too far from the opening to reach
        assert_eq!(sky(&out, [10, 20, 5]), 0);
        // the roof itself and the sky above it
        assert_eq!(sky(&out, [10, 40, 5]), 0);
        assert_eq!(sky(&out, [10, 41, 5]), 15);
    }

    #[test]
    fn the_spread_crosses_a_chunk_boundary_when_both_chunks_are_listed() {
        let w = cave();
        let mut out = LightMap::default();
        sky_pass(&w, &stone, &[ChunkKey([0, 0, 0]), ChunkKey([1, 0, 0])], &mut out);
        // x 31 is in the chunk at x 0, x 32 in the chunk at x 1
        assert_eq!(sky(&out, [32, 20, 5]), 7);
        assert_eq!(sky(&out, [31, 20, 5]), 6);
    }

    #[test]
    fn the_spread_stops_at_a_chunk_that_is_not_listed() {
        let w = cave();
        let mut out = LightMap::default();
        sky_pass(&w, &stone, &[ChunkKey([1, 0, 0])], &mut out);
        assert!(out.get(ChunkKey([0, 0, 0])).is_none(), "an unlisted chunk is not written");
        assert_eq!(sky(&out, [32, 20, 5]), 7);
    }

    #[test]
    fn a_column_with_nothing_in_it_stays_uniform() {
        let w = World::new(B, 2);
        let mut out = LightMap::default();
        // a key far outside the world lists nothing and must not overflow
        let mut keys = all_keys();
        keys.push(ChunkKey([1 << 30, 0, 0]));
        let relit = sky_pass(&w, &stone, &keys, &mut out);
        for k in all_keys() {
            let l = out.get(k).expect("listed");
            assert!(l.is_uniform(), "{k:?}");
            assert_eq!(l.get(0), (15, 0));
        }
        assert!(!relit.contains(ChunkKey([1 << 30, 0, 0])));
    }

    #[test]
    fn only_the_solid_ids_block_light() {
        let mut w = World::new(B, 2);
        fill(&mut w, [0, 40, 0], [64, 41, 64], GLASS);
        let mut out = LightMap::default();
        sky_pass(&w, &stone, &all_keys(), &mut out);
        // glass is not in `stone`, so the light goes straight through it
        assert_eq!(sky(&out, [9, 0, 9]), 15);
        assert_eq!(light_at(&out, [9, 40, 9]), (15, 0));
        assert_eq!(w.get([9, 40, 9]), GLASS);
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;

    const STONE: u16 = 1;
    /// a lamp: emits 15
    const LAMP: u16 = 2;
    /// a dimmer lamp: emits 9
    const DIM: u16 = 3;
    /// a block with no emit (0)
    const PLAIN: u16 = 4;
    /// emits 200, past the 0..=15 range, so it is clamped
    const BRIGHT: u16 = 5;
    /// the same 2 x 2 x 2 chunk world as the sky tests
    const B: Bounds = Bounds { lo: [0; 3], hi: [64; 3] };

    fn emit(id: u16) -> u8 {
        match id {
            LAMP => 15,
            DIM => 9,
            BRIGHT => 200,
            _ => 0,
        }
    }

    fn stone(id: u16) -> bool {
        id == STONE
    }

    fn all_keys() -> Vec<ChunkKey> {
        let mut v = Vec::new();
        for x in 0..2 {
            for y in 0..2 {
                for z in 0..2 {
                    v.push(ChunkKey([x, y, z]));
                }
            }
        }
        v
    }

    fn fill(w: &mut World, lo: Cell, hi: Cell, id: u16) {
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    w.set([x, y, z], id);
                }
            }
        }
    }

    /// A world of open air with the given blocks placed.
    fn world_with(blocks: &[(Cell, u16)]) -> World {
        let mut w = World::new(B, 6);
        for &(c, id) in blocks {
            w.set(c, id);
        }
        w
    }

    /// The `(sky, block)` at a cell that the map holds.
    fn light_at(out: &LightMap, c: Cell) -> (u8, u8) {
        out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16)
    }

    fn block(out: &LightMap, c: Cell) -> u8 {
        light_at(out, c).1
    }

    fn sky(out: &LightMap, c: Cell) -> u8 {
        light_at(out, c).0
    }

    #[test]
    fn one_lamp_in_open_air_falls_by_one_a_block() {
        let w = world_with(&[([10, 10, 10], LAMP)]);
        let mut out = LightMap::default();
        let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert_eq!(block(&out, [10, 10, 10]), 15, "the source");
        assert_eq!(block(&out, [11, 10, 10]), 14);
        assert_eq!(block(&out, [12, 10, 10]), 13);
        assert_eq!(block(&out, [13, 10, 10]), 12);
        // the spread goes in six directions, so a diagonal cell is as far as its steps: 2 away
        assert_eq!(block(&out, [11, 11, 10]), 13);
        assert_eq!(block(&out, [10, 8, 7]), 10, "five steps away");
        assert_eq!(block(&out, [0, 10, 10]), 5, "ten steps away");
        // fourteen steps is the last cell that gets any light: 15 falls by 1 a step, so a cell
        // fifteen steps away would be 0, which is no light at all
        assert_eq!(block(&out, [10, 24, 10]), 1, "fourteen steps away, the last lit cell");
        assert_eq!(block(&out, [10, 25, 10]), 0, "fifteen steps away");
        assert_eq!(block(&out, [10, 26, 10]), 0, "sixteen steps away");
        assert!(relit.contains(ChunkKey([0, 0, 0])));
    }

    #[test]
    fn two_lamps_take_the_brighter() {
        let w = world_with(&[([10, 10, 10], LAMP), ([14, 10, 10], DIM)]);
        let mut out = LightMap::default();
        block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        // two steps from the lamp (13) and from the dim lamp (7): the lamp
        assert_eq!(block(&out, [12, 10, 10]), 13);
        // the dim lamp's own cell: the lamp is four steps off, 11, which beats its 9
        assert_eq!(block(&out, [14, 10, 10]), 11);
        // two steps past the dim lamp (7) and six from the lamp (9): the lamp's 9 is the brighter
        assert_eq!(block(&out, [16, 10, 10]), 9);
    }

    #[test]
    fn a_lamp_behind_a_wall_does_not_light_the_far_side() {
        let mut w = world_with(&[([10, 10, 10], LAMP)]);
        // a wall across the whole world at x 12
        fill(&mut w, [12, 0, 0], [13, 64, 64], STONE);
        let mut out = LightMap::default();
        block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert_eq!(block(&out, [11, 10, 10]), 14, "this side");
        assert_eq!(block(&out, [12, 10, 10]), 0, "the wall takes no light");
        assert_eq!(block(&out, [13, 10, 10]), 0, "the far side");
        assert_eq!(block(&out, [20, 10, 10]), 0, "the far side, further on");
    }

    #[test]
    fn an_emit_of_zero_is_not_a_source() {
        let w = world_with(&[([10, 10, 10], PLAIN)]);
        let mut out = LightMap::default();
        let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert!(relit.is_empty(), "nothing lit");
        for k in all_keys() {
            let l = out.get(k).expect("listed");
            assert!(l.is_uniform(), "{k:?}");
            assert_eq!(l.get(0), (0, 0));
        }
    }

    #[test]
    fn strength_above_15_is_clamped() {
        let w = world_with(&[([10, 10, 10], BRIGHT)]);
        let mut out = LightMap::default();
        block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert_eq!(block(&out, [10, 10, 10]), 15, "the source, clamped from 200");
        assert_eq!(block(&out, [11, 10, 10]), 14);
    }

    #[test]
    fn the_block_pass_keeps_the_sky_light() {
        let w = world_with(&[([10, 10, 10], LAMP)]);
        let mut out = LightMap::default();
        sky_pass(&w, &stone, &all_keys(), &mut out);
        block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert_eq!(sky(&out, [10, 10, 10]), 15, "the open sky stays");
        assert_eq!(sky(&out, [11, 10, 10]), 15);
        assert_eq!(block(&out, [11, 10, 10]), 14);
    }

    #[test]
    fn a_lamp_in_an_unlisted_chunk_does_not_light_a_listed_one() {
        // the lamp is in the chunk at x 0; only the chunk at x 1 is listed, as the sky pass does
        let w = world_with(&[([30, 10, 10], LAMP)]);
        let mut out = LightMap::default();
        block_pass(&w, &emit, &stone, &[ChunkKey([1, 0, 0])], &mut out);
        assert!(out.get(ChunkKey([0, 0, 0])).is_none(), "an unlisted chunk is not written");
        assert_eq!(block(&out, [32, 10, 10]), 0);
    }

    #[test]
    fn a_dark_world_is_uniform_and_relights_nothing() {
        let w = World::new(B, 6);
        let mut out = LightMap::default();
        let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
        assert!(relit.is_empty());
        assert!(out.get(ChunkKey([0, 0, 0])).expect("listed").is_uniform());
    }
}
