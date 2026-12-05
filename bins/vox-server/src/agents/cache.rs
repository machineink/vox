//! The nav layer cache: for each chunk and body size, which cells a body of that size stands in
//! (`nav::standable`), kept as bits, so a search asks a bit instead of making about eighty block
//! lookups per cell. A layer is built from one read of the blocks round its chunk
//! (`nav::standable_box`). Geometry only; costs are read live. A changed block marks the layers its box
//! can reach stale. A stale layer still answers, and `rebuild` redoes stale and wanted layers a
//! budget at a time (`docs/design/ai-navigation.md`, "The cache"). A changed block is found by
//! its chunk's version (`check_versions`), a changed prop by its cells (`mark_stale_cells`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use vox_core::nav::{self, NavWorld, Size};
use vox_core::world::{CHUNK, Cell, ChunkKey};

/// Layers kept for one size. The 257th drops the least recently demanded one of that size.
const MAX_LAYERS_PER_SIZE: usize = 256;
/// Wanted-but-missing layers remembered; past this the least recently demanded is forgotten.
const MAX_WANTED: usize = 1024;
/// Cells in a chunk, and the 64-bit words that hold one bit per cell.
const CELLS: usize = (CHUNK as usize).pow(3);
const WORDS: usize = CELLS / 64;

/// A body size as its exact bits, so it can be an ordered key. Layers are per exact size: a
/// layer built for one size answers only that size, which keeps it agreeing with `nav::standable`
/// for every profile that uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SizeKey([u32; 2]);

impl SizeKey {
    fn of(size: Size) -> Self {
        SizeKey([size.half_width.to_bits(), size.height.to_bits()])
    }

    fn size(self) -> Size {
        Size { half_width: f32::from_bits(self.0[0]), height: f32::from_bits(self.0[1]) }
    }
}

/// One chunk's standable cells for one size. `stale` layers still answer; they are rebuilt later.
struct Layer {
    bits: Box<[u64; WORDS]>,
    stale: bool,
    last_demand: u64,
    /// the versions of the 27 chunks round it when last checked (`check_versions`), hashed; None
    /// until the first check after it is built
    seen: Option<u64>,
}

/// The layers of every chunk and size, and the layers asked for but not built yet.
#[derive(Default)]
pub(crate) struct NavCache {
    layers: BTreeMap<(SizeKey, ChunkKey), Layer>,
    /// wanted layers and the demand counter of their last ask
    wanted: BTreeMap<(SizeKey, ChunkKey), u64>,
    /// counts every `standable` call; demand is ordered by it
    clock: u64,
}

impl NavCache {
    /// Is `c` standable for `size`? From the chunk's layer when there is one, and the call counts
    /// as demand for it. Otherwise the layer is wanted for the next [`NavCache::rebuild`] and the
    /// answer is worked out now with `nav::standable`.
    pub(crate) fn standable(&mut self, world: &impl NavWorld, size: Size, c: Cell) -> bool {
        // a size that is never standable (a profile from an untrusted folder, say) gets no layer:
        // it would only cost rebuilds and a reach that overflows in `mark_stale_cells`
        if !size.sane() {
            return false;
        }
        self.clock += 1;
        let key = (SizeKey::of(size), ChunkKey::of(c));
        if let Some(layer) = self.layers.get_mut(&key) {
            layer.last_demand = self.clock;
            return bit(&layer.bits, c);
        }
        let full = !self.wanted.contains_key(&key) && self.wanted.len() >= MAX_WANTED;
        if let Some(old) = full.then(|| self.wanted.iter().min_by_key(|(_, d)| **d).map(|(k, _)| *k)).flatten() {
            self.wanted.remove(&old);
        }
        self.wanted.insert(key, self.clock);
        nav::standable(world, size, c)
    }

    /// Rebuilds stale layers and builds wanted ones, most recently demanded first (ties: the
    /// smaller key), one unit of `budget` each, until the budget is spent.
    pub(crate) fn rebuild(&mut self, world: &impl NavWorld, budget: &mut u32) {
        let mut todo: Vec<(u64, (SizeKey, ChunkKey), bool)> = Vec::new();
        todo.extend(self.layers.iter().filter(|(_, l)| l.stale).map(|(k, l)| (l.last_demand, *k, false)));
        todo.extend(self.wanted.iter().map(|(k, d)| (*d, *k, true)));
        todo.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (demand, key, wanted) in todo {
            if *budget == 0 {
                break;
            }
            // a stale layer evicted by an earlier build in this round is not rebuilt
            if !wanted && !self.layers.contains_key(&key) {
                continue;
            }
            *budget -= 1;
            let (sk, ck) = key;
            let bits = build(world, sk.size(), ck);
            self.wanted.remove(&key);
            match self.layers.get_mut(&key) {
                Some(layer) => {
                    layer.bits = bits;
                    layer.stale = false;
                    layer.seen = None;
                }
                None => {
                    self.make_room(sk);
                    self.layers.insert(key, Layer { bits, stale: false, last_demand: demand, seen: None });
                }
            }
        }
    }

    /// Marks stale every layer whose chunk can have changed answers because of these changed
    /// cells. A cell changes `standable` for feet within its reach: the box goes from the feet up
    /// `height` blocks over `half_width` either side, plus the cell under the feet. The reach is
    /// taken a cell wider than that, so it is a superset (in worlds within 2^24 blocks of the
    /// origin; farther out `f32` rounding can widen a body's box past it).
    pub(crate) fn mark_stale_cells(&mut self, cells: impl IntoIterator<Item = Cell>) {
        let sizes: BTreeSet<SizeKey> = self.layers.keys().map(|(s, _)| *s).collect();
        for c in cells {
            for &sk in &sizes {
                let size = sk.size();
                if !size.sane() {
                    continue;
                }
                let half = size.half_width.ceil() as i32 + 1;
                let height = size.height.ceil() as i32 + 1;
                let lo = [c[0].saturating_sub(half), c[1].saturating_sub(height), c[2].saturating_sub(half)];
                let hi = [c[0].saturating_add(half), c[1].saturating_add(1), c[2].saturating_add(half)];
                let (a, b) = (ChunkKey::of(lo), ChunkKey::of(hi));
                for x in a.0[0]..=b.0[0] {
                    for y in a.0[1]..=b.0[1] {
                        for z in a.0[2]..=b.0[2] {
                            if let Some(layer) = self.layers.get_mut(&(sk, ChunkKey([x, y, z]))) {
                                layer.stale = true;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Marks stale every layer one of whose 27 chunks (its own and the 26 round it, all a body's
    /// box can reach: `MAX_HALF_WIDTH` and `MAX_HEIGHT` are under a chunk) has a different
    /// `version` from when it was last checked; `version` gives a chunk's (None when there is no
    /// chunk). A layer built since the last check takes the versions now as its own, so call this
    /// right after `rebuild`, before any block can change. Every block change bumps its chunk's
    /// version, so this catches them all however they were made; props are not blocks
    /// (`mark_stale_cells`).
    pub(crate) fn check_versions(&mut self, version: impl Fn(ChunkKey) -> Option<u32>) {
        for ((_, k), layer) in self.layers.iter_mut() {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        let n = [k.0[0].wrapping_add(dx), k.0[1].wrapping_add(dy), k.0[2].wrapping_add(dz)];
                        let v = version(ChunkKey(n)).map_or(0, |v| u64::from(v) + 1);
                        h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
                    }
                }
            }
            if layer.seen.is_some_and(|s| s != h) {
                layer.stale = true;
            }
            layer.seen = Some(h);
        }
    }

    /// Are any layers wanted or stale, so a `rebuild` has work?
    pub(crate) fn waiting(&self) -> bool {
        !self.wanted.is_empty() || self.layers.values().any(|l| l.stale)
    }

    /// Forgets every layer, for when the blocks are replaced wholesale (a restore).
    pub(crate) fn clear(&mut self) {
        self.layers.clear();
        self.wanted.clear();
    }

    /// Makes room for one more layer of `sk`: drops the least recently demanded one when there
    /// are already [`MAX_LAYERS_PER_SIZE`]. Ties go to the smaller chunk key.
    fn make_room(&mut self, sk: SizeKey) {
        let lo = (sk, ChunkKey([i32::MIN; 3]));
        let hi = (sk, ChunkKey([i32::MAX; 3]));
        if self.layers.range(lo..=hi).count() < MAX_LAYERS_PER_SIZE {
            return;
        }
        if let Some(victim) = self.layers.range(lo..=hi).min_by_key(|(_, l)| l.last_demand).map(|(k, _)| *k) {
            self.layers.remove(&victim);
        }
    }
}

/// A world whose `standable` answers come from the cache, for `nav::find_path` and the other
/// searches that take a `NavWorld`. Solid cells are the world's own; the cache is shared through
/// a `RefCell` because the searches only borrow the world.
pub(crate) struct Cached<'a, W: NavWorld> {
    pub(crate) world: &'a W,
    pub(crate) cache: &'a RefCell<NavCache>,
}

impl<W: NavWorld> NavWorld for Cached<'_, W> {
    fn solid(&self, c: Cell) -> bool {
        self.world.solid(c)
    }

    fn standable(&self, size: Size, feet: Cell) -> bool {
        self.cache.borrow_mut().standable(self.world, size, feet)
    }
}

/// A cell's place in its chunk: `y*1024 + z*32 + x`, below 32768 (as `vox_core::world` has it).
fn local_index(c: Cell) -> usize {
    let l = |v: i32| v.rem_euclid(CHUNK) as usize;
    (l(c[1]) * CHUNK as usize + l(c[2])) * CHUNK as usize + l(c[0])
}

fn bit(bits: &[u64; WORDS], c: Cell) -> bool {
    let i = local_index(c);
    (bits[i / 64] >> (i % 64)) & 1 == 1
}

/// `o` moved by `d`, or `None` if a coordinate would leave i32.
fn plus(o: Cell, d: [i32; 3]) -> Option<Cell> {
    Some([o[0].checked_add(d[0])?, o[1].checked_add(d[1])?, o[2].checked_add(d[2])?])
}

/// The standable bits of one chunk for `size`: `nav::standable_box` over the chunk, which reads
/// the blocks round it once. Where that cannot answer, `nav::standable` cell by cell; a size that
/// is never standable builds an empty layer without reading a block.
fn build(world: &impl NavWorld, size: Size, chunk: ChunkKey) -> Box<[u64; WORDS]> {
    let mut bits = Box::new([0u64; WORDS]);
    if !size.sane() {
        return bits;
    }
    let o = chunk.origin();
    // the box's index is (y * 32 + z) * 32 + x, the same as `local_index`
    if let Some(standing) = nav::standable_box(world, size, o, [CHUNK; 3]) {
        for (i, _) in standing.iter().enumerate().filter(|(_, s)| **s) {
            bits[i / 64] |= 1u64 << (i % 64);
        }
        return bits;
    }
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let Some(c) = plus(o, [x, y, z]) else { continue };
                if nav::standable(world, size, c) {
                    let i = local_index(c);
                    bits[i / 64] |= 1u64 << (i % 64);
                }
            }
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use vox_art::Rng;

    /// A floor at y = 0 everywhere, plus solid pillars.
    struct World(HashSet<Cell>);

    impl NavWorld for World {
        fn solid(&self, c: Cell) -> bool {
            c[1] == 0 || self.0.contains(&c)
        }
    }

    /// Pillars one to four blocks up, scattered over x and z in -8..56.
    fn random_world(seed: u64) -> World {
        let mut rng = Rng::new(seed);
        let mut solid = HashSet::new();
        for _ in 0..300 {
            let x = rng.below(64) as i32 - 8;
            let z = rng.below(64) as i32 - 8;
            let y = 1 + rng.below(4) as i32;
            solid.insert([x, y, z]);
        }
        World(solid)
    }

    fn sk(size: Size) -> SizeKey {
        SizeKey::of(size)
    }

    #[test]
    fn a_built_layer_agrees_with_standable_on_every_cell() {
        let w = random_world(1);
        let size = Size::PLAYER;
        let mut cache = NavCache::default();
        cache.standable(&w, size, [0, 1, 0]);
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        assert_eq!(budget, 7);
        assert!(cache.layers.contains_key(&(sk(size), ChunkKey([0, 0, 0]))));
        let o = ChunkKey([0, 0, 0]).origin();
        let mut standing = 0usize;
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    let c = [o[0] + x, o[1] + y, o[2] + z];
                    let want = nav::standable(&w, size, c);
                    assert_eq!(cache.standable(&w, size, c), want, "cell {c:?}");
                    standing += usize::from(want);
                }
            }
        }
        assert!(standing > 0 && standing < CELLS, "the random world should have both kinds of cell");
    }

    #[test]
    fn layers_agree_with_standable_for_other_sizes_and_chunks() {
        // a narrow body, a wide tall one, a half width on a whole block, and one never standable;
        // over the chunk at the origin and the one below it (the floor is its top row's ground)
        let sizes = [
            Size { half_width: 0.3, height: 1.5 },
            Size { half_width: 2.5, height: 9.0 },
            Size { half_width: 2.0, height: 4.0 },
            Size { half_width: 100.0, height: 4.0 },
        ];
        let w = random_world(5);
        for size in sizes {
            for chunk in [ChunkKey([0, 0, 0]), ChunkKey([0, -1, 0]), ChunkKey([1, 0, -1])] {
                let bits = build(&w, size, chunk);
                let o = chunk.origin();
                for y in 0..CHUNK {
                    for z in 0..CHUNK {
                        for x in 0..CHUNK {
                            let c = [o[0] + x, o[1] + y, o[2] + z];
                            assert_eq!(bit(&bits, c), nav::standable(&w, size, c), "{size:?} cell {c:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_block_change_marks_the_neighbour_chunk_and_the_old_answer_stands_until_rebuild() {
        let mut w = random_world(1);
        let size = Size::PLAYER;
        let mut cache = NavCache::default();
        cache.standable(&w, size, [0, 1, 0]);
        cache.standable(&w, size, [32, 1, 0]);
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);

        let o = ChunkKey([0, 0, 0]).origin();
        let mut before = Vec::new();
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    let c = [o[0] + x, o[1] + y, o[2] + z];
                    before.push((c, nav::standable(&w, size, c)));
                }
            }
        }

        // a block in chunk (1, 0, 0), next to the border with chunk (0, 0, 0)
        let changed_cell = [32, 2, 10];
        assert!(!w.0.contains(&changed_cell), "pick a free cell for this test");
        w.0.insert(changed_cell);
        let (c, old) = before
            .iter()
            .copied()
            .find(|&(c, old)| nav::standable(&w, size, c) != old)
            .expect("a feet cell in the neighbour chunk changes");
        cache.mark_stale_cells([changed_cell]);
        assert!(cache.layers[&(sk(size), ChunkKey([0, 0, 0]))].stale, "the neighbour chunk is marked");
        assert!(cache.layers[&(sk(size), ChunkKey([1, 0, 0]))].stale, "the changed cell's chunk is marked");

        // the stale layer still gives the old answer, until it is rebuilt
        assert_eq!(cache.standable(&w, size, c), old);
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        assert_eq!(cache.standable(&w, size, c), !old);
        assert!(!cache.layers[&(sk(size), ChunkKey([0, 0, 0]))].stale);
    }

    #[test]
    fn a_size_never_standable_gets_no_layer_and_marks_nothing() {
        let w = random_world(6);
        let huge = Size { half_width: 1e30, height: 4.0 };
        let mut cache = NavCache::default();
        assert!(!cache.standable(&w, huge, [0, 1, 0]));
        assert!(cache.wanted.is_empty());
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        assert!(cache.layers.is_empty());
        // a layer of an insane size put in by hand is skipped, not overflowed over
        let layer = Layer { bits: Box::new([0u64; WORDS]), stale: false, last_demand: 1, seen: None };
        cache.layers.insert((sk(huge), ChunkKey([0, 0, 0])), layer);
        cache.mark_stale_cells([[0, 1, 0]]);
        assert!(!cache.layers[&(sk(huge), ChunkKey([0, 0, 0]))].stale);
    }

    #[test]
    fn a_changed_chunk_version_marks_the_layers_round_it() {
        let w = random_world(7);
        let size = Size::PLAYER;
        let mut cache = NavCache::default();
        cache.standable(&w, size, [0, 1, 0]);
        cache.standable(&w, size, [96, 1, 0]);
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        let mut versions: BTreeMap<ChunkKey, u32> = BTreeMap::new();
        versions.insert(ChunkKey([1, 0, 0]), 4);
        // the first check after a build is the baseline: nothing is stale
        cache.check_versions(|k| versions.get(&k).copied());
        assert!(cache.layers.values().all(|l| !l.stale));
        cache.check_versions(|k| versions.get(&k).copied());
        assert!(cache.layers.values().all(|l| !l.stale), "nothing changed");
        // a block set in chunk (1, 0, 0): the layer at (0, 0, 0) is its neighbour, (3, 0, 0) is not
        versions.insert(ChunkKey([1, 0, 0]), 5);
        cache.check_versions(|k| versions.get(&k).copied());
        assert!(cache.layers[&(sk(size), ChunkKey([0, 0, 0]))].stale);
        assert!(!cache.layers[&(sk(size), ChunkKey([3, 0, 0]))].stale);
        // a chunk appearing where there was none counts too
        versions.insert(ChunkKey([4, 1, 0]), 0);
        cache.check_versions(|k| versions.get(&k).copied());
        assert!(cache.layers[&(sk(size), ChunkKey([3, 0, 0]))].stale);
    }

    #[test]
    fn the_budget_caps_the_rebuilds() {
        let w = random_world(2);
        let size = Size::PLAYER;
        let mut cache = NavCache::default();
        for i in 0..20 {
            cache.standable(&w, size, [i * 32, 1, 0]);
        }
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        assert_eq!(budget, 0);
        assert_eq!(cache.layers.len(), 8);
        assert_eq!(cache.wanted.len(), 12);

        // the rest on the next tick
        let mut budget = 100;
        cache.rebuild(&w, &mut budget);
        assert_eq!(cache.layers.len(), 20);
        assert!(cache.wanted.is_empty());

        // stale layers share the budget the same way: 8 of 20 are redone, 12 stay stale
        for layer in cache.layers.values_mut() {
            layer.stale = true;
        }
        assert!(cache.layers.values().all(|l| l.stale));
        let mut budget = 8;
        cache.rebuild(&w, &mut budget);
        assert_eq!(budget, 0);
        assert_eq!(cache.layers.values().filter(|l| l.stale).count(), 12);
    }

    #[test]
    fn find_path_over_the_cache_matches_the_plain_world() {
        let w = random_world(4);
        let size = Size::PLAYER;
        let moves = nav::Moves::PLAYER;
        let search = nav::Search { max_nodes: 4096, heuristic_weight: 1.0 };
        let (from, to) = ([2, 1, 2], [20, 1, 9]);
        let plain = nav::find_path(&w, size, moves, |_| Some(nav::STRAIGHT), from, to, search);
        assert!(plain.is_some(), "the random world should have a route");

        let cache = RefCell::new(NavCache::default());
        let cached = Cached { world: &w, cache: &cache };
        // the first search only asks: every answer is worked out from the blocks
        assert_eq!(nav::find_path(&cached, size, moves, |_| Some(nav::STRAIGHT), from, to, search), plain);
        // then the layers are built, and the same search answers from their bits
        let mut budget = 8;
        cache.borrow_mut().rebuild(&w, &mut budget);
        assert!(cache.borrow().layers.contains_key(&(sk(size), ChunkKey([0, 0, 0]))));
        assert_eq!(nav::find_path(&cached, size, moves, |_| Some(nav::STRAIGHT), from, to, search), plain);
    }

    #[test]
    fn the_257th_layer_drops_the_least_recently_demanded() {
        let w = random_world(3);
        let size = Size::PLAYER;
        let mut cache = NavCache::default();
        // 256 layers already built (empty bits will do: only their demand matters here), demanded
        // in order: chunk 0 least recently, chunk 255 most recently
        for i in 0..256 {
            let layer = Layer { bits: Box::new([0u64; WORDS]), stale: false, last_demand: i as u64 + 1, seen: None };
            cache.layers.insert((sk(size), ChunkKey([i, 0, 0])), layer);
        }
        cache.clock = 256;
        // chunk 1 is now the least recently demanded; chunk 0 is asked again
        cache.standable(&w, size, [0, 1, 0]);
        // a 257th chunk is asked for and built
        cache.standable(&w, size, [256 * 32, 1, 0]);
        let mut budget = 1;
        cache.rebuild(&w, &mut budget);
        assert_eq!(budget, 0);
        assert_eq!(cache.layers.keys().filter(|(s, _)| *s == sk(size)).count(), 256);
        assert!(cache.layers.contains_key(&(sk(size), ChunkKey([256, 0, 0]))));
        assert!(cache.layers.contains_key(&(sk(size), ChunkKey([0, 0, 0]))));
        assert!(!cache.layers.contains_key(&(sk(size), ChunkKey([1, 0, 0]))));
    }
}
