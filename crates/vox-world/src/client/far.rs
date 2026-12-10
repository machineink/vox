//! The far field on the client: the tiles the server streams for the coarser rings, decoded and
//! kept until the memory budget is full. When it is, the tile farthest from the player goes. This
//! file holds the tiles and says which ones changed (by a version number); drawing them is the
//! renderer's job.
//!
//! A tile holds the server's block ids (its palette, 1..=names), not this app's. A renderer maps
//! them the way chunks are mapped.

use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};

use vox_core::{
    octree::{self, Tile, TileKey},
    wire,
};

/// What the memory budget counts a node as, and each tile's flat share (its map entry, its header).
const NODE_BYTES: usize = 40;
const TILE_BYTES: usize = 64;
/// How many recent changes `changed_since` can answer for. A caller that last looked further back
/// than this gets only the changes still kept, so it should read `tiles()` whole.
const LOG_CAP: usize = 4096;

/// One far tile as held.
struct Held {
    /// (shared with the ring jobs that read it: `rings::TileSet`)
    tile: std::sync::Arc<Tile>,
    /// the depth the tile's bytes wrote
    depth: u8,
    /// the memory estimate this tile counts for in the budget
    size: usize,
    /// the lowest and highest block y of its blocks (see [`FarStore::occupied_y`])
    occupied: Option<(i32, i32)>,
    /// when it was last stored (a counter, not a time): the older goes first at a tie
    used: u64,
}

/// The depth at which [`occupied_y`] looks. Coarse enough to be cheap, fine enough that a thin
/// floor's range is not padded by a whole tile.
const OCCUPIED_DEPTH: u8 = 5;

/// What an accepted tile did to the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestOutcome {
    /// the tile is held (a new one, or a newer version of one held)
    Stored,
    /// the tile was empty, so the one held at its key (if any) is gone
    Cleared,
}

/// The far tiles the client holds, by key.
#[derive(Default)]
pub struct FarStore {
    tiles: HashMap<TileKey, Held>,
    /// the tile the player is in: when the budget is full, the farthest from here goes
    centre: TileKey,
    /// the sum of the held tiles' estimates
    total: usize,
    /// goes up on every change (a store, a replace, a removal)
    version: u64,
    /// the last `LOG_CAP` changes, as (version, key)
    log: VecDeque<(u64, TileKey)>,
    /// counts stores, for `Held::used`
    clock: u64,
}

impl FarStore {
    /// The tile the player is in (`vox_core::octree::tile_of` of their cell). Set it before
    /// ingesting, so the farthest tiles are the ones to drop.
    pub fn set_centre(&mut self, key: TileKey) {
        self.centre = key;
    }

    /// Reads one far tile from the wire and keeps it, replacing any held at its key. The server's
    /// order is the order it is kept in: a later tile for a key replaces an earlier one, whatever
    /// its depth. An empty tile removes the one held there. The budget is `cap_bytes`: tiles
    /// farthest from the centre go until the rest fit. A tile that alone is over the budget is
    /// refused, and the one held at its key is removed (it is older than what the server sent).
    ///
    /// Errors (nothing stored): a depth or size the wire refuses, a key past
    /// [`octree::MAX_TILE_KEY`], bytes that do not decode for `block_kinds` ids.
    pub fn ingest(&mut self, key: TileKey, depth: u8, bytes: &[u8], block_kinds: u16, cap_bytes: usize) -> Result<IngestOutcome, String> {
        if !wire::far_tile_ok(depth, bytes) {
            return Err(format!("far tile of depth {depth} and {} bytes is past the limits", bytes.len()));
        }
        // the decoder checks this too; saying it here names the key in the error
        if key.iter().any(|k| k.unsigned_abs() > octree::MAX_TILE_KEY.unsigned_abs()) {
            return Err(format!("tile key {key:?} is past {}", octree::MAX_TILE_KEY));
        }
        let tile = Tile::decode(key, bytes, block_kinds)?;
        if tile.is_empty() {
            self.remove(key);
            return Ok(IngestOutcome::Cleared);
        }
        let size = tile.node_count() * NODE_BYTES + TILE_BYTES;
        if size > cap_bytes {
            self.remove(key);
            return Err(format!("tile {key:?} needs {size} bytes, past the {cap_bytes} allowed"));
        }
        self.clock += 1;
        let occupied = occupied_range(&tile);
        let held = Held { depth: tile.depth_limit(), tile: std::sync::Arc::new(tile), size, occupied, used: self.clock };
        if let Some(old) = self.tiles.insert(key, held) {
            self.total -= old.size;
        }
        self.total += size;
        self.bump(key);
        // the new tile alone fits, so this stops before it would have to drop the new one
        while self.total > cap_bytes {
            let far = self
                .tiles
                .iter()
                .filter(|(k, _)| **k != key)
                .max_by_key(|(k, h)| (dist2(**k, self.centre), Reverse(h.used)))
                .map(|(k, _)| *k);
            match far {
                Some(k) => {
                    self.remove(k);
                }
                None => break,
            }
        }
        Ok(IngestOutcome::Stored)
    }

    /// Every held tile: its key, the tile, and the depth its bytes wrote.
    pub fn tiles(&self) -> impl Iterator<Item = (TileKey, &Tile, u8)> + '_ {
        self.tiles.iter().map(|(k, h)| (*k, &*h.tile, h.depth))
    }

    /// The tile held at `key`, if any.
    pub fn get(&self, key: TileKey) -> Option<&Tile> {
        self.tiles.get(&key).map(|h| &*h.tile)
    }

    /// The tile held at `key`, shared (a ring job keeps it while the store may drop it).
    pub fn tile_arc(&self, key: TileKey) -> Option<std::sync::Arc<Tile>> {
        self.tiles.get(&key).map(|h| h.tile.clone())
    }

    /// The lowest and highest block y the tile at `key` holds, as `[lo, hi)` in blocks, or `None`
    /// when no tile is held there or it has no block. It is read at [`OCCUPIED_DEPTH`] (32-block
    /// nodes, as `visit` gives them), so a few blocks too small to show at that depth do not count.
    /// The planner uses it to skip ring chunks above or below the blocks.
    pub fn occupied_y(&self, key: TileKey) -> Option<(i32, i32)> {
        self.tiles.get(&key).and_then(|h| h.occupied)
    }

    /// The lowest and highest block y of every held tile together (`[lo, hi)`, blocks), or `None`
    /// with none held or none holding a block: the ground's heights, which the ring planner looks
    /// at ([`super::rings::plan_window`]). A walk over the held tiles (a few hundred at most).
    pub fn occupied_range(&self) -> Option<(i32, i32)> {
        self.tiles.values().filter_map(|h| h.occupied).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The memory the held tiles count for, in the budget's estimate (not an exact size).
    pub fn bytes_held(&self) -> usize {
        self.total
    }

    /// Goes up on every change. Keep the last one you saw and ask `changed_since` with it.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The keys that changed after version `v`, each once, sorted: stored, replaced or removed.
    /// Removed keys are included, so the renderer can drop their meshes. See [`LOG_CAP`] for how
    /// far back this can see.
    pub fn changed_since(&self, v: u64) -> Vec<TileKey> {
        let mut keys: Vec<TileKey> = self.log.iter().filter(|(ver, _)| *ver > v).map(|(_, k)| *k).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// Drops every tile (a new connection, a new world, or the far field switched off). Does
    /// nothing, and changes no version, when there are none.
    pub fn clear(&mut self) {
        if self.tiles.is_empty() {
            return;
        }
        let keys: Vec<TileKey> = self.tiles.keys().copied().collect();
        for k in keys {
            self.remove(k);
        }
    }

    /// Takes the tile at `key` out. Returns whether one was there.
    fn remove(&mut self, key: TileKey) -> bool {
        match self.tiles.remove(&key) {
            Some(h) => {
                self.total -= h.size;
                self.bump(key);
                true
            }
            None => false,
        }
    }

    /// Records a change to `key` under a new version.
    fn bump(&mut self, key: TileKey) {
        self.version += 1;
        self.log.push_back((self.version, key));
        if self.log.len() > LOG_CAP {
            self.log.pop_front();
        }
    }
}

/// The lowest and highest block y of a tile's visible blocks, as `[lo, hi)`.
fn occupied_range(tile: &Tile) -> Option<(i32, i32)> {
    let mut range: Option<(i32, i32)> = None;
    tile.visit(OCCUPIED_DEPTH, |at, size, _| {
        let (lo, hi) = (at[1], at[1].saturating_add(size));
        range = Some(match range {
            Some((a, b)) => (a.min(lo), b.max(hi)),
            None => (lo, hi),
        });
    });
    range
}

/// Squared distance between two tile keys, in tiles. Keys are at most 2^21 apart on an axis, so
/// the sum fits an `i64`.
fn dist2(a: TileKey, b: TileKey) -> i64 {
    (0..3)
        .map(|i| {
            let d = i64::from(a[i]) - i64::from(b[i]);
            d * d
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{
        octree::Classes,
        world::{Bounds, World},
    };

    const STONE: u16 = 3;
    const KINDS: u16 = 6;
    const BIG: usize = 1 << 30;

    /// A stone floor 64 blocks square and 4 deep, inside tile 0.
    fn floor() -> Tile {
        let mut w = World::new(Bounds { lo: [-2048, -64, -2048], hi: [2048, 192, 2048] }, KINDS);
        for x in 0..64 {
            for z in 0..64 {
                for y in 0..4 {
                    w.set([x, y, z], STONE);
                }
            }
        }
        Tile::build([0, 0, 0], |k| w.chunk(k), 0..=0, &Classes::all_solid())
    }

    /// The floor's estimate in the budget.
    fn floor_size() -> usize {
        floor().node_count() * NODE_BYTES + TILE_BYTES
    }

    #[test]
    fn ingest_stores_a_real_tile() {
        let t = floor();
        let bytes = t.encode(9);
        let mut s = FarStore::default();
        assert_eq!(s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG), Ok(IngestOutcome::Stored));
        let got: Vec<_> = s.tiles().map(|(k, tile, d)| (k, tile.node_count(), d)).collect();
        // the floor is 1 m deep, so the encoder writes depth 8 (no child below it), and the held
        // depth is the one the bytes wrote, not the 9 a built tile has
        assert_eq!(got, vec![([0, 0, 0], t.node_count(), 8)]);
        assert_eq!(s.get([0, 0, 0]).map(|g| g.lookup([5, 1, 5])), Some(STONE));
        assert_eq!(s.bytes_held(), floor_size());
        assert_eq!(s.version(), 1);
        assert_eq!(s.changed_since(0), vec![[0, 0, 0]]);
    }

    #[test]
    fn bad_input_is_refused_and_nothing_stored() {
        let bytes = floor().encode(9);
        let mut s = FarStore::default();
        assert!(s.ingest([octree::MAX_TILE_KEY + 1, 0, 0], 9, &bytes, KINDS, BIG).is_err(), "key");
        assert!(s.ingest([0, 0, 0], 13, &bytes, KINDS, BIG).is_err(), "depth 13");
        assert!(s.ingest([0, 0, 0], 9, &[0xFF; 8], KINDS, BIG).is_err(), "garbage");
        assert!(s.ingest([0, 0, 0], 9, &bytes, 2, BIG).is_err(), "ids past the palette");
        assert_eq!(s.tiles().count(), 0);
        assert_eq!(s.version(), 0);
        assert_eq!(s.bytes_held(), 0);
    }

    #[test]
    fn empty_tile_clears_the_held_one() {
        let bytes = floor().encode(9);
        let empty = Tile::build([0, 0, 0], |_| None, 0..=0, &Classes::all_solid()).encode(9);
        let mut s = FarStore::default();
        s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        assert_eq!(s.ingest([0, 0, 0], 9, &empty, KINDS, BIG), Ok(IngestOutcome::Cleared));
        assert!(s.get([0, 0, 0]).is_none());
        assert_eq!(s.bytes_held(), 0);
    }

    #[test]
    fn budget_evicts_the_farthest_and_keeps_the_nearest() {
        let bytes = floor().encode(9);
        let one = floor_size();
        let mut s = FarStore::default();
        s.set_centre([0, 0, 0]);
        s.ingest([9, 0, 0], 9, &bytes, KINDS, 2 * one + 1).unwrap();
        s.ingest([0, 0, 0], 9, &bytes, KINDS, 2 * one + 1).unwrap();
        // the third does not fit: [9, 0, 0] is the farthest, so it goes (the new one stays)
        s.ingest([1, 0, 0], 9, &bytes, KINDS, 2 * one + 1).unwrap();
        let mut keys: Vec<TileKey> = s.tiles().map(|(k, _, _)| k).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec![[0, 0, 0], [1, 0, 0]]);
        assert!(s.bytes_held() <= 2 * one + 1);
    }

    #[test]
    fn a_tile_over_the_budget_alone_is_refused() {
        let bytes = floor().encode(9);
        let mut s = FarStore::default();
        s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        assert!(s.ingest([0, 0, 0], 9, &bytes, KINDS, floor_size() - 1).is_err());
        // the older one at that key is gone: the server has sent something newer
        assert!(s.get([0, 0, 0]).is_none());
    }

    #[test]
    fn changed_since_reports_stored_replaced_and_removed() {
        let bytes = floor().encode(9);
        let empty = Tile::build([0, 0, 0], |_| None, 0..=0, &Classes::all_solid()).encode(9);
        let mut s = FarStore::default();
        s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        s.ingest([1, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        let mark = s.version();
        assert_eq!(mark, 2);
        s.ingest([1, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        assert_eq!(s.changed_since(mark), vec![[1, 0, 0]], "replaced");
        s.ingest([0, 0, 0], 9, &empty, KINDS, BIG).unwrap();
        assert_eq!(s.changed_since(mark), vec![[0, 0, 0], [1, 0, 0]], "removed, and replaced");
        assert_eq!(s.changed_since(s.version()), Vec::<TileKey>::new());
    }

    #[test]
    fn occupied_y_is_the_held_tiles_block_range() {
        let bytes = floor().encode(9);
        let mut s = FarStore::default();
        assert_eq!(s.occupied_y([0, 0, 0]), None, "nothing held");
        s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        // the floor is 4 blocks thick at the tile's bottom: its depth-5 node is 32 blocks
        assert_eq!(s.occupied_y([0, 0, 0]), Some((0, 32)));
        assert_eq!(s.occupied_y([1, 0, 0]), None, "a key with no tile");
        s.clear();
        assert_eq!(s.occupied_y([0, 0, 0]), None, "cleared");
    }

    #[test]
    fn clear_drops_everything_and_reports_it() {
        let bytes = floor().encode(9);
        let mut s = FarStore::default();
        s.ingest([0, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        s.ingest([1, 0, 0], 9, &bytes, KINDS, BIG).unwrap();
        s.clear();
        assert_eq!(s.tiles().count(), 0);
        assert_eq!(s.bytes_held(), 0);
        assert_eq!(s.changed_since(0), vec![[0, 0, 0], [1, 0, 0]]);
        let v = s.version();
        s.clear();
        assert_eq!(s.version(), v, "clearing an empty store changes nothing");
    }
}
