//! Light in a chunk: per cell, the sky light and the block light, each 0 to 15, in one byte
//! (sky in the high nibble, block in the low one). Light is a pure function of the blocks, so it
//! is not kept with them: this is the store, its run-length form for the wire and the disk, and
//! the checks a decode makes before it builds anything. The design is docs/design/light.md,
//! sections 2.1, 2.2 and 2.6.

use crate::world::{CHUNK, read_varint, varint};
use std::fmt;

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
