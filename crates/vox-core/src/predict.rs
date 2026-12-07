//! A player's view of the world: the blocks the server has confirmed, with the player's own
//! edits on top until the server answers them. Edits show at once; a refused one disappears.

use crate::state::{ChunkStates, Kind, StateChange};
use crate::wire::Applied;
use crate::world::{Cell, ChunkKey, Chunk, Why, World};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    id: u32,
    cell: Cell,
    block: u16,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    /// what the server has said
    pub confirmed: World,
    pending: Vec<Pending>,
    next_id: u32,
    /// the last edit number seen
    pub seq: u64,
}

impl View {
    pub fn new(world: World) -> Self {
        View { confirmed: world, ..Default::default() }
    }

    /// The block as this player sees it.
    pub fn get(&self, c: Cell) -> u16 {
        self.pending.iter().rev().find(|p| p.cell == c).map_or_else(|| self.confirmed.get(c), |p| p.block)
    }

    pub fn solid(&self, c: Cell) -> bool {
        self.get(c) != 0
    }

    /// Whether the chunk holding `c` may have blocks as this player sees them: the confirmed chunk
    /// is there and not empty, or one of the player's pending edits lies in it. A scan that skips
    /// the chunks where this is false sees what [`View::get`] would see.
    pub fn may_hold(&self, c: Cell) -> bool {
        let k = ChunkKey::of(c);
        self.confirmed.chunk(k).is_some_and(|ch| !ch.is_empty()) || self.pending.iter().any(|p| ChunkKey::of(p.cell) == k)
    }

    /// Every block in the cube from `lo`, `size` blocks a side, as this player sees them, in
    /// y, z, x order (the same as asking [`View::get`] for each, much faster: each chunk is
    /// looked up once, and pending edits are laid on top at the end).
    pub fn copy_region(&self, lo: Cell, size: i32, out: &mut Vec<u16>) {
        let size = [size; 3];
        let chunks = chunk_keys(lo, size).filter_map(|k| self.confirmed.chunk(k).map(|c| (k, c)));
        copy_box(lo, size, chunks, self.pending.iter().map(|p| (p.cell, p.block)), out);
    }

    /// What [`View::copy_region`] reads for the box from `lo`, `size` blocks along x, y and z,
    /// taken away from the view so it can be read elsewhere (a mesh worker): the confirmed chunks
    /// the box touches, cloned (a uniform chunk is a few bytes, a packed one its words), and your
    /// own edits inside it. [`Region::copy_into`] then gives what `copy_region` gives.
    pub fn region(&self, lo: Cell, size: [i32; 3]) -> Region {
        let chunks = chunk_keys(lo, size).filter_map(|k| self.confirmed.chunk(k).map(|c| (k, c.clone()))).collect();
        let hi = [0, 1, 2].map(|i| lo[i].saturating_add(size[i].max(0)));
        let pending = self
            .pending
            .iter()
            .filter(|p| (0..3).all(|i| p.cell[i] >= lo[i] && p.cell[i] < hi[i]))
            .map(|p| (p.cell, p.block))
            .collect();
        Region { lo, size, chunks, pending }
    }

    /// Make an edit locally: checked like the server would, shown at once. Returns the id
    /// to send it with.
    pub fn edit(&mut self, c: Cell, b: u16) -> Result<u32, Why> {
        if !self.confirmed.bounds.contains(c) {
            return Err(Why::Outside);
        }
        if b > self.confirmed.kinds {
            return Err(Why::NoSuchBlock);
        }
        if self.get(c) == b {
            return Err(Why::NoChange);
        }
        self.next_id = self.next_id.wrapping_add(1);
        self.pending.push(Pending { id: self.next_id, cell: c, block: b });
        Ok(self.next_id)
    }

    /// The server made an edit (anyone's). Returns the cell if what this player sees there
    /// changed.
    pub fn applied(&mut self, a: &Applied, me: u32) -> Option<Cell> {
        let before = self.get(a.cell);
        self.seq = self.seq.max(a.seq);
        self.confirmed.set(a.cell, a.block);
        if a.player == me {
            self.pending.retain(|p| p.id != a.id);
        }
        (self.get(a.cell) != before).then_some(a.cell)
    }

    /// The server refused one of this player's edits. Returns the cell if what this player
    /// sees there changed.
    pub fn refused(&mut self, id: u32) -> Option<Cell> {
        let i = self.pending.iter().position(|p| p.id == id)?;
        let cell = self.pending[i].cell;
        let before = self.get(cell);
        self.pending.remove(i);
        (self.get(cell) != before).then_some(cell)
    }

    /// A whole chunk from the server. Its states are dropped, as the world's are; the server
    /// sends them next with [`View::chunk_state`].
    pub fn chunk(&mut self, k: ChunkKey, c: Chunk) {
        self.confirmed.put_chunk(k, c);
    }

    /// The states of chunk `k`, right after its [`View::chunk`] (empty removes them).
    pub fn chunk_state(&mut self, k: ChunkKey, s: ChunkStates) {
        self.confirmed.put_states(k, s);
    }

    /// State changes from the server, applied to the confirmed world. Unknown kinds are skipped.
    pub fn state_changes(&mut self, changes: &[StateChange]) {
        for ch in changes {
            self.confirmed.apply_state_change(ch);
        }
    }

    /// The state of `kind` at `c` as this player sees it. The predicted edits are not a world, so
    /// a cell whose predicted block differs from the confirmed one reads 0: the block there is
    /// not the one its state was about. The confirmed world clears the state itself when the
    /// server's edit lands ([`World::set`]).
    pub fn state(&self, c: Cell, kind: Kind) -> u16 {
        if self.get(c) != self.confirmed.get(c) {
            return 0;
        }
        self.confirmed.state(c, kind)
    }

    /// Edits not answered yet.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// The cells in chunk `k` where your own edits show a block other than the confirmed one:
    /// [`View::state`] reads 0 there.
    pub fn pending_changes_in(&self, k: ChunkKey) -> Vec<Cell> {
        self.pending
            .iter()
            .filter(|p| ChunkKey::of(p.cell) == k && self.get(p.cell) != self.confirmed.get(p.cell))
            .map(|p| p.cell)
            .fold(Vec::new(), |mut out, c| {
                if !out.contains(&c) {
                    out.push(c);
                }
                out
            })
    }
}

/// A box of blocks as a [`View`] saw it, owned (see [`View::region`]).
#[derive(Clone, Debug, Default)]
pub struct Region {
    lo: Cell,
    size: [i32; 3],
    chunks: Vec<(ChunkKey, Chunk)>,
    pending: Vec<(Cell, u16)>,
}

impl Region {
    /// The box's lowest cell.
    pub fn lo(&self) -> Cell {
        self.lo
    }

    /// The box's size in blocks along x, y and z.
    pub fn size(&self) -> [i32; 3] {
        self.size
    }

    /// Every block of the box in y, z, x order, as [`View::copy_region`] gives them.
    pub fn copy_into(&self, out: &mut Vec<u16>) {
        copy_box(self.lo, self.size, self.chunks.iter().map(|(k, c)| (*k, c)), self.pending.iter().copied(), out);
    }
}

/// The chunk keys a box from `lo`, `size` blocks along each axis, touches.
fn chunk_keys(lo: Cell, size: [i32; 3]) -> impl Iterator<Item = ChunkKey> {
    let hi = [0, 1, 2].map(|i| lo[i].saturating_add(size[i].max(1)) - 1);
    let (a, b) = (ChunkKey::of(lo), ChunkKey::of(hi));
    (a.0[1]..=b.0[1]).flat_map(move |y| (a.0[2]..=b.0[2]).flat_map(move |z| (a.0[0]..=b.0[0]).map(move |x| ChunkKey([x, y, z]))))
}

/// The box from `lo`, `size` blocks along x, y and z, into `out` in y, z, x order: each chunk's
/// blocks where it overlaps the box (air elsewhere), then the pending edits in order, so the
/// newest wins as in [`View::get`].
fn copy_box<'a>(lo: Cell, size: [i32; 3], chunks: impl IntoIterator<Item = (ChunkKey, &'a Chunk)>, pending: impl IntoIterator<Item = (Cell, u16)>, out: &mut Vec<u16>) {
    let [nx, ny, nz] = size.map(|s| s.max(0) as usize);
    out.clear();
    out.resize(nx * ny * nz, 0);
    let hi = [0, 1, 2].map(|i| lo[i] + size[i].max(0));
    for (k, ch) in chunks {
        let o = k.origin();
        let a = [0, 1, 2].map(|i| lo[i].max(o[i]));
        let b = [0, 1, 2].map(|i| hi[i].min(o[i] + crate::world::CHUNK));
        for y in a[1]..b[1] {
            for z in a[2]..b[2] {
                let row = ((y - lo[1]) as usize * nz + (z - lo[2]) as usize) * nx;
                for x in a[0]..b[0] {
                    out[row + (x - lo[0]) as usize] = ch.get([x, y, z]);
                }
            }
        }
    }
    // your own edits, oldest first, so the newest wins as in `get`
    for (c, block) in pending {
        if (0..3).all(|i| c[i] >= lo[i] && c[i] < hi[i]) {
            out[((c[1] - lo[1]) as usize * nz + (c[2] - lo[2]) as usize) * nx + (c[0] - lo[0]) as usize] = block;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_a_region_matches_asking_block_by_block() {
        use crate::world::Bounds;
        let mut w = World::new(Bounds::default(), 9);
        let mut s = 12345u32;
        for _ in 0..4000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let c = [(s % 120) as i32 - 60, ((s >> 8) % 40) as i32 - 10, ((s >> 16) % 120) as i32 - 60];
            w.set(c, (s % 9) as u16 + 1);
        }
        let mut v = View::new(w);
        let _ = v.edit([1, 1, 1], 0);
        let _ = v.edit([31, 0, 32], 3);
        let _ = v.edit([31, 0, 32], 5);
        let lo = [-1, -1, -1];
        let mut out = Vec::new();
        v.copy_region(lo, 34, &mut out);
        let mut i = 0;
        for y in 0..34 {
            for z in 0..34 {
                for x in 0..34 {
                    let c = [lo[0] + x, lo[1] + y, lo[2] + z];
                    assert_eq!(out[i], v.get(c), "{c:?}");
                    i += 1;
                }
            }
        }
        assert_eq!(out[((1 + 0) * 34 + (32 + 1)) * 34 + (31 + 1)], 5, "the newest pending edit wins");

        // a region taken away gives the same blocks, for a box that is not a cube too
        let (lo, size) = ([-1, -17, -1], [34, 72, 34]);
        let mut taken = Vec::new();
        v.region(lo, size).copy_into(&mut taken);
        let mut i = 0;
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    let c = [lo[0] + x, lo[1] + y, lo[2] + z];
                    assert_eq!(taken[i], v.get(c), "{c:?}");
                    i += 1;
                }
            }
        }
        let changed = v.pending_changes_in(ChunkKey([0, 0, 1]));
        assert_eq!(changed.is_empty(), v.get([31, 0, 32]) == v.confirmed.get([31, 0, 32]));
        assert!(changed.iter().all(|c| *c == [31, 0, 32]), "once each: {changed:?}");
        assert!(v.pending_changes_in(ChunkKey([5, 5, 5])).is_empty());
    }
    use crate::world::Bounds;

    fn applied(seq: u64, player: u32, id: u32, cell: Cell, block: u16) -> Applied {
        Applied { seq, player, id, cell, block }
    }

    #[test]
    fn own_edit_shows_then_is_confirmed() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        let id = v.edit([1, 2, 3], 2).unwrap();
        assert_eq!(v.get([1, 2, 3]), 2);
        assert_eq!(v.confirmed.get([1, 2, 3]), 0);
        assert_eq!(v.applied(&applied(1, 9, id, [1, 2, 3], 2), 9), None, "already shown");
        assert_eq!(v.pending(), 0);
        assert_eq!(v.confirmed.get([1, 2, 3]), 2);
    }

    #[test]
    fn refused_edit_disappears() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        let id = v.edit([0, 0, 0], 1).unwrap();
        assert_eq!(v.refused(id), Some([0, 0, 0]));
        assert_eq!(v.get([0, 0, 0]), 0);
        assert_eq!(v.refused(id), None);
    }

    #[test]
    fn others_edits_show_unless_ours_is_pending() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        assert_eq!(v.applied(&applied(1, 2, 1, [5, 0, 0], 3), 9), Some([5, 0, 0]));
        assert_eq!(v.get([5, 0, 0]), 3);
        // ours goes on top of theirs until it's answered
        let id = v.edit([6, 0, 0], 1).unwrap();
        assert_eq!(v.applied(&applied(2, 2, 2, [6, 0, 0], 4), 9), None);
        assert_eq!(v.get([6, 0, 0]), 1);
        // ours lands after theirs: the same as what's shown
        assert_eq!(v.applied(&applied(3, 9, id, [6, 0, 0], 1), 9), None);
        assert_eq!(v.get([6, 0, 0]), 1);
        assert_eq!(v.seq, 3);
    }

    #[test]
    fn local_checks() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        assert_eq!(v.edit([0, 0, 0], 0), Err(Why::NoChange));
        assert_eq!(v.edit([0, 0, 0], 5), Err(Why::NoSuchBlock));
        assert_eq!(v.edit([999, 0, 0], 1), Err(Why::Outside));
        // two edits to one block: the later one shows; refusing the earlier leaves it
        let a = v.edit([0, 0, 0], 1).unwrap();
        let _b = v.edit([0, 0, 0], 2).unwrap();
        assert_eq!(v.refused(a), None);
        assert_eq!(v.get([0, 0, 0]), 2);
    }

    #[test]
    fn a_predicted_block_hides_the_state_it_would_clear() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        // blocks first: a block change clears the states at its cell
        v.confirmed.set([0, 0, 0], 2);
        v.confirmed.set([1, 0, 0], 2);
        // the chunk's states come as one blob, which replaces any earlier ones
        let mut s = ChunkStates::new();
        s.set(0, Kind::Char, 7).unwrap();
        s.set(0, Kind::Burning, 99).unwrap();
        s.set(1, Kind::Burning, 50).unwrap();
        v.chunk_state(ChunkKey::of([0, 0, 0]), s);
        assert_eq!(v.state([0, 0, 0], Kind::Char), 7);
        assert_eq!(v.state([0, 0, 0], Kind::Burning), 99);
        // a local edit to a cell shows at once, and its state reads 0 until the server answers
        let id = v.edit([0, 0, 0], 3).unwrap();
        assert_eq!(v.state([0, 0, 0], Kind::Char), 0);
        assert_eq!(v.state([0, 0, 0], Kind::Burning), 0);
        assert_eq!(v.state([1, 0, 0], Kind::Burning), 50, "other cells are not affected");
        // the server's answer lands: the block changes, so the confirmed states go with it
        v.applied(&applied(1, 9, id, [0, 0, 0], 3), 9);
        assert_eq!(v.confirmed.state([0, 0, 0], Kind::Char), 0);
        assert_eq!(v.confirmed.state([0, 0, 0], Kind::Burning), 0);
        assert_eq!(v.state([1, 0, 0], Kind::Burning), 50);
    }

    #[test]
    fn state_changes_apply_to_the_confirmed_world() {
        let mut v = View::new(World::new(Bounds::default(), 4));
        v.state_changes(&[
            StateChange { cell: [3, 3, 3], kind: 3, value: 8 },
            StateChange { cell: [3, 3, 3], kind: 200, value: 1 },
        ]);
        assert_eq!(v.confirmed.state([3, 3, 3], Kind::Snow), 8);
        v.state_changes(&[StateChange { cell: [3, 3, 3], kind: 3, value: 0 }]);
        assert_eq!(v.confirmed.state([3, 3, 3], Kind::Snow), 0);
        assert!(v.confirmed.states(ChunkKey::of([3, 3, 3])).is_none(), "an empty chunk keeps no entry");
    }
}
