//! The far field on the server: which far tiles each player is sent, and the tiles kept to
//! send them (docs/design/far-field-octree.md, "Server: keeping and sending far tiles").
//!
//! [`FarField`] holds the octree of each tile somebody wants. A tile is built from the world's
//! chunks the first time it is wanted, and an edit to a held tile updates it in place. [`FarInterest`]
//! is one player's side: which tiles at what depth (the rings beyond full detail, nearest
//! first), what each was last sent, and a byte budget that paces what goes out. Nothing here
//! touches the network or the world thread; the world feeds it chunks and sends its output.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use vox_core::octree::{
    Classes, MAX_DEPTH, MoodLayer, PATCH_BLOCKS, PATCHES_PER_SIDE, TILE_BLOCKS, Tile, TileKey, tile_of, tile_origin,
};
use vox_core::state::Kind;
use vox_core::world::{Bounds, CHUNK, Cell, Chunk, ChunkKey, World};
use vox_core::wire::{MAX_MESSAGE, View};

use crate::interest::{DEFAULT_KBPS, Limits, MOST_KBPS};

/// Tiles held at once, as a soft limit. Past this the tile used longest ago is dropped, but only
/// one used neither in this tick nor the last (see [`FarField::ensure`]). When every held tile was
/// used in the last two ticks the field grows past this instead, so the limit is in effect the
/// tiles wanted in those two ticks, and a steady set of wanted tiles is never rebuilt.
pub const MAX_HELD_TILES: usize = 256;
/// Seconds after an edit before a player who holds the older tile is sent the new one. Edits in
/// a burst then reach each player as one tile, not one tile per edit.
pub const REBUILD_EVERY: f64 = 3.0;
/// Seconds between two builds of the same remote tile (`FarField::edit`). A build is seconds of CPU on
/// a thread, so a tile that edits keep touching is rebuilt at most this often.
pub const REMOTE_REBUILD_EVERY: f64 = 30.0;
/// The most tiles wanted at once. A backstop for a large world with wide rings: the farthest
/// tiles are the ones dropped.
pub const MAX_WANTED_TILES: usize = 16_384;
/// A build (see [`FarField::note_build`]) that takes longer than this skips the next tick's build,
/// so the world thread's other work is not held up for more than one such build in two ticks.
pub const SLOW_BUILD: Duration = Duration::from_millis(8);
/// Builds running off the world thread at once, in the whole process (see [`BuildSlot`]). A planet
/// tile's far tiles past its own bounds are built that way. The cap is process-wide because
/// `vox-host` runs many worlds in one process, and each build is seconds of CPU.
///
/// At most [`builds_at_once`]: half the machine's threads, two to eight (two on a small container, as
/// before; eight on a 16-thread desktop, where a planet's far field was waiting on two), or
/// `VOX_FAR_BUILDS` (1 to 64) when set.
pub fn builds_at_once() -> usize {
    static AT_ONCE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *AT_ONCE.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
        let set = std::env::var("VOX_FAR_BUILDS").ok().and_then(|v| v.trim().parse::<usize>().ok());
        builds_for(threads, set)
    })
}

/// [`builds_at_once`] for a machine of `threads`, with `set` from the environment if any.
fn builds_for(threads: usize, set: Option<usize>) -> usize {
    match set {
        Some(n) => n.clamp(1, 64),
        None => (threads / 2).clamp(2, 8),
    }
}
/// Tree-held tiles at most on a planet world (`world.rs`, `far_held_cap`): the tiles that overlap the
/// world's own bounds, built from its chunks and edited in place. The tiles past the bounds are held as
/// their encodings instead (see [`MAX_REMOTE_BYTES`]). This one is hard: the farthest tree-held tile is
/// dropped to make room (`FarField::make_room_under`).
pub const MAX_HELD_PLANET_TILES: usize = 64;
/// Bytes of encodings held at most for the remote tiles of a planet world (`FarField::insert_remote`).
/// A remote tile is held as its encodings at every depth, and its tree is dropped once they are made.
/// Where the terrain is busy a tile's encodings are about 1 to 2.5 MB (`measure_planet_column` in
/// `world.rs` prints them), so this holds about 100 such tiles. This one is hard: the farthest remote
/// tiles are dropped to make room (`FarField::make_room_remote`).
pub const MAX_REMOTE_BYTES: usize = 256 << 20;
/// Seconds a tile whose build failed waits before it is asked for again (`FarField::build_failed`).
pub const FAILED_RETRY_SECS: f64 = 60.0;

/// Builds running in the process now (see [`BuildSlot`]).
static BUILDS_RUNNING: AtomicUsize = AtomicUsize::new(0);

/// A place among the process's builds (at most [`builds_at_once`]). It is given back when dropped,
/// so a build holds it until its thread ends, a panic included.
pub struct BuildSlot(());

impl BuildSlot {
    /// A slot, or None when [`builds_at_once`] builds are already running.
    pub fn take() -> Option<BuildSlot> {
        let mut running = BUILDS_RUNNING.load(Ordering::Acquire);
        loop {
            if running >= builds_at_once() {
                return None;
            }
            match BUILDS_RUNNING.compare_exchange_weak(running, running + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(BuildSlot(())),
                Err(now) => running = now,
            }
        }
    }
}

impl Drop for BuildSlot {
    fn drop(&mut self) {
        BUILDS_RUNNING.fetch_sub(1, Ordering::AcqRel);
    }
}
/// The floor of the far tiles' budget, kilobits a second.
const MIN_FAR_KBPS: u32 = 16;
/// The far tiles get this fraction of the view's budget; the chunks get the rest.
const FAR_SHARE: u32 = 4;
/// Seconds of far-tile budget that may be saved up.
const BURST_SECONDS: f64 = 1.0;
/// Ring levels past this are not told apart. A level this far out is past any world's bounds.
const MAX_LEVEL: u8 = 40;

/// The ring a tile is in, from its horizontal distance to the view's centre and the radius of
/// full detail `R` (both in blocks). Level 1 covers everything closer than `2R`, and each further
/// level doubles the distance: 2R is level 2, 4R level 3, 8R level 4. A tile is wanted when its
/// level is at most the view's rings, so `rings` coarser rings reach `R << rings`.
pub fn ring_level(distance: i64, radius: i64) -> u8 {
    let mut edge = radius.max(1);
    let mut level = 1;
    while level < MAX_LEVEL && distance >= edge.saturating_mul(2) {
        edge = edge.saturating_mul(2);
        level += 1;
    }
    level
}

/// The depth a ring's tiles are sent at: level 1 at the finest (9, half a metre), each ring one
/// coarser, and never below 1.
pub fn depth_for_level(level: u8) -> u8 {
    (MAX_DEPTH + 1) - level.clamp(1, MAX_DEPTH)
}

/// The square root of `n`, rounded down. The float guess is corrected in integers, so the
/// answer is exact (the distances are i128 because a view's centre can be far off the tiles).
fn isqrt(n: i128) -> i64 {
    if n <= 0 {
        return 0;
    }
    let mut r = (n as f64).sqrt() as i128;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r as i64
}

/// Horizontal distance in blocks from (`x`, `z`) to the nearest point of tile `key`'s box. Height
/// is left out: a tile is wanted by how far it is across the ground, and the world's height is
/// already cut by its bounds.
fn tile_distance(key: TileKey, x: i64, z: i64) -> i64 {
    let tile = TILE_BLOCKS as i64;
    let gap = |k: i32, p: i64| {
        let lo = k as i64 * tile;
        let hi = lo + tile - 1;
        if p < lo {
            lo - p
        } else if p > hi {
            p - hi
        } else {
            0
        }
    };
    isqrt((gap(key[0], x) as i128).pow(2) + (gap(key[2], z) as i128).pow(2))
}

/// The encodings of a far tile made off the world thread for a tile wholly outside the world's
/// bounds (`encode_tile`). Such a tile is held as these alone (`FarField::insert_remote`).
#[derive(Clone, Debug)]
pub struct Encodings {
    /// whether the tile holds no block (air is never sent)
    pub empty: bool,
    /// the wire form at each depth from 1 to [`MAX_DEPTH`]: index `depth - 1`
    pub depths: Vec<Vec<u8>>,
}

impl Encodings {
    /// The bytes all the depths take: what holding the tile costs.
    pub fn total_bytes(&self) -> usize {
        self.depths.iter().map(Vec::len).sum()
    }
}

/// The encodings of `tile` at every depth, so the tile can be held without its tree.
pub fn encode_tile(tile: &Tile) -> Encodings {
    Encodings {
        empty: tile.is_empty(),
        depths: (1..=MAX_DEPTH).map(|d| tile.encode(d)).collect(),
    }
}

/// What a far tile's encodings are keyed by in a [`FarCache`]: the planet they are made from (its
/// seed, the generator's version, its map size and [`identity`]) and the tile's key in the planet's
/// frame, not the world's (see [`CacheKey::new`]). One build makes every depth, so a tile is one
/// entry, not one per depth.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CacheKey {
    seed: u64,
    version: u32,
    size: [i32; 2],
    identity: u128,
    tile: TileKey,
}

impl CacheKey {
    /// The key for far tile `tile` of a world whose tile is `at` on a planet with this `seed`, `size` and
    /// `identity` (see [`identity`]), or None when a stored edit lies under the tile. Its ground is then
    /// not the generator's alone, so its own world builds it and it is never cached. `edited` are the
    /// chunks that may hold edits: the world's own stored chunks and its neighbours' edited ones
    /// (`neighbour_chunks`).
    ///
    /// The tile is keyed in the planet's frame: `at` plus its own (x, z) key, with x wrapped round the
    /// map (`Planet::u_of` wraps the ground, so the same planet tile has the same ground from any
    /// world). Two worlds whose tiles differ by a whole lap of the map share it. The tile's key
    /// in its own frame is not enough: `at` decides which ground it is.
    pub fn new(seed: u64, size: [i32; 2], identity: u128, at: [i32; 2], tile: TileKey, edited: impl IntoIterator<Item = ChunkKey>) -> Option<CacheKey> {
        // i64 so a chunk at the edge of the planet's coordinates can't overflow
        let origin = tile_origin(tile).map(i64::from);
        let side = i64::from(TILE_BLOCKS);
        let chunk = i64::from(CHUNK);
        let under = edited.into_iter().any(|ck| (0..3).all(|i| {
            let lo = i64::from(ck.0[i]) * chunk;
            lo < origin[i] + side && lo + chunk > origin[i]
        }));
        if under {
            return None;
        }
        let x = (i64::from(at[0]) + i64::from(tile[0])).rem_euclid(i64::from(size[0]));
        let planet_tile = [i32::try_from(x).ok()?, tile[1], i32::try_from(i64::from(at[1]) + i64::from(tile[2])).ok()?];
        Some(CacheKey { seed, version: vox_core::planet::VERSION, size, identity, tile: planet_tile })
    }
}

/// Two standard-library hashers fed the same fields, one seeded differently, so the identity is 128 bits.
/// Their output is the same in every run of a process (no random seed), which is what sharing needs.
struct Ident(std::collections::hash_map::DefaultHasher, std::collections::hash_map::DefaultHasher);

impl Ident {
    fn new() -> Ident {
        let mut second = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hasher::write_u8(&mut second, 1);
        Ident(std::collections::hash_map::DefaultHasher::new(), second)
    }

    /// One field: its length, then its bytes.
    fn put(&mut self, bytes: &[u8]) {
        for h in [&mut self.0, &mut self.1] {
            std::hash::Hasher::write_u64(h, bytes.len() as u64);
            std::hash::Hasher::write(h, bytes);
        }
    }

    fn finish(&self) -> u128 {
        let (a, b) = (std::hash::Hasher::finish(&self.0), std::hash::Hasher::finish(&self.1));
        (u128::from(a) << 64) | u128::from(b)
    }
}

/// The identity of a planet world's configuration for the far-tile cache: its planet's numbers, the
/// height its far tiles are built over (`bounds`'s y), the places laid over the ground with their
/// levels, the block names and the classes that light goes through. Two worlds with equal identities
/// make the same ground for the same planet tile, so they may share the cache's entries. The world
/// computes it once, when it opens, after its packs have joined the palette.
///
/// It is a 128-bit hash from the standard library's hasher, not BLAKE3: `vox-server` has no BLAKE3
/// dependency of its own, and the cache lives in one process, so no key is ever stored or compared across
/// runs. Each field is written with its length so the fields can't run together.
pub fn identity(
    planet: &vox_core::planet::Planet,
    bounds: Bounds,
    places: &[(vox_core::planet::PlaceShape, std::sync::Arc<vox_format::level::Level>)],
    palette: &[String],
    classes: &Classes,
) -> u128 {
    let mut h = Ident::new();
    h.put(format!("{:?}", planet.params).as_bytes());
    h.put(format!("{}:{}", bounds.lo[1], bounds.hi[1]).as_bytes());
    h.put(format!("{}", places.len()).as_bytes());
    for (shape, level) in places {
        h.put(format!("{shape:?}").as_bytes());
        level_into(&mut h, level);
    }
    h.put(format!("{}", palette.len()).as_bytes());
    for name in palette {
        h.put(name.as_bytes());
    }
    h.put(format!("{classes:?}").as_bytes());
    h.finish()
}

/// A place's level, for [`identity`]: its file, its numbers, its zones (their chunks' bytes and their
/// entities) and its scripts.
fn level_into(h: &mut Ident, level: &vox_format::level::Level) {
    h.put(format!("{:?}|{:?}", level.file, level.params).as_bytes());
    for z in &level.zones {
        h.put(format!("{:?}|{}", z.key, z.palette_version).as_bytes());
        for (ck, version, bytes) in &z.chunks {
            h.put(format!("{:?}|{version}", ck.0).as_bytes());
            h.put(bytes);
        }
        h.put(format!("{:?}", z.entities).as_bytes());
    }
    for (hash, source) in &level.scripts {
        h.put(&hash.0);
        h.put(source.as_bytes());
    }
}

/// The host's cache of far tiles made from generated ground alone (docs/design/planet-edges.md, *One
/// far-tile cache in `vox-host`*). One is made per host and shared by every world it runs, so two
/// tiles of one planet that share ground make it once. Entries are [`encode_tile`]'s; when a new one
/// would take the bytes held past the cap, the least recently used go first. Clones share the cache.
#[derive(Clone)]
pub struct FarCache(Arc<Mutex<Lru>>);

struct Lru {
    cap: usize,
    bytes: usize,
    /// bumped on every use, so the stamps order the entries by when they were last used
    clock: u64,
    held: HashMap<CacheKey, (Arc<Encodings>, u64)>,
    /// each held entry's stamp, oldest first
    by_use: BTreeMap<u64, CacheKey>,
}

impl FarCache {
    /// A cache that holds at most `cap` bytes of encodings.
    pub fn new(cap: usize) -> FarCache {
        FarCache(Arc::new(Mutex::new(Lru { cap, bytes: 0, clock: 0, held: HashMap::new(), by_use: BTreeMap::new() })))
    }

    /// The host's cache: [`MAX_REMOTE_BYTES`], the figure one world holds for its own remote tiles,
    /// here for every world of the host together.
    pub fn host() -> FarCache {
        FarCache::new(MAX_REMOTE_BYTES)
    }

    /// Whether `other` is this same cache.
    pub fn same_as(&self, other: &FarCache) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Bytes of encodings held now.
    pub fn bytes(&self) -> usize {
        self.lock().bytes
    }

    // a poisoned lock is recovered: a worker that panicked holds no half-made entry in it
    fn lock(&self) -> MutexGuard<'_, Lru> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The encodings held for `key`, marked as used now.
    pub fn get(&self, key: &CacheKey) -> Option<Arc<Encodings>> {
        let mut lru = self.lock();
        lru.clock += 1;
        let now = lru.clock;
        let (made, then) = lru.held.get_mut(key).map(|(made, stamp)| {
            let then = std::mem::replace(stamp, now);
            (made.clone(), then)
        })?;
        lru.by_use.remove(&then);
        lru.by_use.insert(now, key.clone());
        Some(made)
    }

    /// Holds `made` for `key`, evicting the least recently used entries to make room. An entry
    /// bigger than the whole cap is not held at all.
    pub fn put(&self, key: CacheKey, made: Encodings) {
        let size = made.total_bytes();
        let mut lru = self.lock();
        if size > lru.cap {
            return;
        }
        // a tile put again replaces its entry, so its old bytes come off first
        if let Some((old, then)) = lru.held.remove(&key) {
            lru.bytes -= old.total_bytes();
            lru.by_use.remove(&then);
        }
        while lru.bytes + size > lru.cap {
            let Some((_, gone)) = lru.by_use.pop_first() else { break };
            if let Some((old, _)) = lru.held.remove(&gone) {
                lru.bytes -= old.total_bytes();
            }
        }
        lru.clock += 1;
        let now = lru.clock;
        lru.bytes += size;
        lru.by_use.insert(now, key.clone());
        lru.held.insert(key, (Arc::new(made), now));
    }
}

/// One tile held by the field.
struct Held {
    /// the tree, for a tile the world may edit. A remote tile (see [`FarField::insert_remote`]) holds an
    /// empty placeholder here, and its encodings in `wire`.
    tile: Tile,
    /// held as its encodings only: nothing edits its tree (an edit only schedules a rebuild), so its tree is not kept
    remote: bool,
    /// for a remote tile, whether it holds no block (a tree tile says so in `tile`)
    remote_empty: bool,
    /// bumped by every edit; a player who was sent an older version is sent this one
    version: u32,
    /// when the tile first changed since anyone was last sent it; cleared by [`FarField::wire`]
    changed_at: Option<f64>,
    /// for a remote tile, when its encodings were last made (`insert_remote`); a tree tile leaves it 0
    built_at: f64,
    /// for a remote tile, when an edit in it makes it due for a rebuild (see [`FarField::wants_build`]);
    /// None when no edit is waiting
    rebuild_after: Option<f64>,
    /// the last `ensure` that asked for it, for choosing what to evict
    last_used: u64,
    /// encoded bytes by depth, each tagged with the version they encode
    wire: HashMap<u8, (u32, Vec<u8>)>,
}

/// The tiles held for the players of one world.
#[derive(Default)]
pub struct FarField {
    tiles: HashMap<TileKey, Held>,
    /// the last version handed out. It only grows, even across a rebuild or [`FarField::clear`],
    /// so a tile rebuilt after eviction never looks like the copy a player already holds.
    versions: u32,
    /// the tick counter (see [`FarField::next_tick`]); each `last_used` is a number from it
    ticks: u64,
    /// tiles built so far. The tests count them: a steady set of wanted tiles builds none.
    builds: u64,
    /// the last build took longer than [`SLOW_BUILD`]
    slow: bool,
    /// tiles being built off the world thread (`begin_build`): not picked again until they come back
    pending: HashSet<TileKey>,
    /// pending tiles that an edit or a restore landed in while they were built: their result is
    /// dropped when it comes back, so the tile is built again from the chunks as they are then
    stale: HashSet<TileKey>,
    /// tiles whose build failed, with the time (seconds, the world's clock) they may be asked for
    /// again. Not picked before then, so a build that panics every time is not run every tick.
    failed: HashMap<TileKey, f64>,
    /// bytes of the encodings of the remote tiles held (`insert_remote`), counted against
    /// [`MAX_REMOTE_BYTES`]
    remote_bytes: usize,
    /// the largest remote tile's encodings, in bytes: the size a build is expected to take
    largest_remote: usize,
    /// the tile and patch of each char change or block edit since the last [`FarField::flush_mood`].
    /// Only held tree tiles are noted: a change elsewhere can not move their layer.
    mood_dirty: HashSet<(TileKey, u16)>,
}

impl FarField {
    fn next_version(&mut self) -> u32 {
        // wraps only after four billion edits; nothing is compared that far apart
        self.versions = self.versions.wrapping_add(1);
        self.versions
    }

    /// Starts a tick and returns its number. Every [`FarField::touch`] and [`FarField::ensure`] is
    /// stamped with the tick it is in.
    pub fn next_tick(&mut self) -> u64 {
        self.ticks += 1;
        self.ticks
    }

    /// Whether this tick may build a tile. Not after a build that took over [`SLOW_BUILD`]: that
    /// build's tick is the one skipped. Call once per tick, before [`FarField::ensure`].
    pub fn may_build(&mut self) -> bool {
        !std::mem::take(&mut self.slow)
    }

    /// Records how long a build took, as the world measures it around [`FarField::ensure`].
    pub fn note_build(&mut self, took: Duration) {
        self.slow = took > SLOW_BUILD;
    }

    /// Marks held tile `key` as used at `now_tick`, so it is not evicted in that tick or the next.
    /// False if the tile is not held.
    pub fn touch(&mut self, key: TileKey, now_tick: u64) -> bool {
        match self.tiles.get_mut(&key) {
            Some(h) => {
                h.last_used = now_tick;
                true
            }
            None => false,
        }
    }

    /// Hold tile `key`, building it from the world's chunks (`chunk`, with heights in `chunk_y`)
    /// if it is not held. Each call marks it as used at `now_tick`. When the field is full, the
    /// tile used longest ago is dropped, unless it was used in `now_tick` or the one before: then
    /// the field grows instead (the cap is soft, see [`MAX_HELD_TILES`]). Returns true when it built
    /// the tile, false when it was held.
    pub fn ensure<'a>(
        &mut self,
        key: TileKey,
        chunk: impl Fn(ChunkKey) -> Option<&'a Chunk>,
        chunk_y: RangeInclusive<i32>,
        classes: &Classes,
        now_tick: u64,
    ) -> bool {
        if let Some(h) = self.tiles.get_mut(&key) {
            h.last_used = now_tick;
            return false;
        }
        self.make_room(now_tick);
        self.builds += 1;
        let tile = Tile::build(key, chunk, chunk_y, classes);
        self.insert(key, tile, now_tick);
        true
    }

    /// Sets the mood layer of held tree tile `key` from the char in its chunks: each patch with char
    /// gets its [`patch_level`]. It does not bump the version, so it is for a tile nobody has been sent
    /// yet (right after `ensure` builds it). A remote or absent tile is left as it is.
    pub fn build_mood(&mut self, key: TileKey, world: &World, chunk_y: RangeInclusive<i32>, classes: &Classes) {
        let Some(h) = self.tiles.get(&key) else { return };
        if h.remote {
            return;
        }
        let mut mood = MoodLayer::default();
        for patch in char_patches(world, key, &chunk_y) {
            mood.set(patch, patch_level(world, key, patch, chunk_y.clone(), classes));
        }
        if let Some(h) = self.tiles.get_mut(&key) {
            *h.tile.mood_mut() = mood;
        }
    }

    /// Notes that the char or the block at `cell` changed, so its patch's level may have changed. A tile
    /// not held, or a remote one (its layer is fixed), is not noted.
    pub fn note_mood(&mut self, cell: Cell) {
        let key = tile_of(cell);
        if self.tiles.get(&key).is_some_and(|h| !h.remote) {
            let o = tile_origin(key);
            self.mood_dirty.insert((key, MoodLayer::patch_of(cell[0] - o[0], cell[2] - o[2])));
        }
    }

    /// Re-reads the level of each noted patch (see [`patch_level`]) and sets it in its tile's layer. A tile
    /// whose layer changed gets a new version and is due to be sent, as an edit makes it (`changed_at`,
    /// `wire`). Nothing noted changes nothing.
    pub fn flush_mood(&mut self, world: &World, chunk_y: RangeInclusive<i32>, classes: &Classes, now_secs: f64) {
        if self.mood_dirty.is_empty() {
            return;
        }
        let mut changed = HashSet::new();
        for (key, patch) in std::mem::take(&mut self.mood_dirty) {
            let level = patch_level(world, key, patch, chunk_y.clone(), classes);
            if let Some(h) = self.tiles.get_mut(&key).filter(|h| !h.remote)
                && h.tile.mood_mut().set(patch, level)
            {
                changed.insert(key);
            }
        }
        for key in changed {
            let version = self.next_version();
            if let Some(h) = self.tiles.get_mut(&key) {
                h.version = version;
                h.changed_at.get_or_insert(now_secs);
                h.wire.clear();
            }
        }
    }

    /// When the field is full, drops the tile used longest ago (see [`FarField::ensure`]).
    fn make_room(&mut self, now_tick: u64) {
        if self.tiles.len() >= MAX_HELD_TILES {
            let oldest = self.tiles.iter().min_by_key(|(_, h)| h.last_used).map(|(k, h)| (*k, h.last_used));
            if let Some((k, used)) = oldest
                && used.saturating_add(1) < now_tick
            {
                self.drop_held(&k);
            }
        }
    }

    fn insert(&mut self, key: TileKey, tile: Tile, now_tick: u64) {
        let version = self.next_version();
        self.tiles.insert(
            key,
            Held {
                tile,
                remote: false,
                remote_empty: false,
                version,
                changed_at: None,
                built_at: 0.0,
                rebuild_after: None,
                last_used: now_tick,
                wire: HashMap::new(),
            },
        );
    }

    /// The tick the last [`FarField::next_tick`] started.
    pub fn current_tick(&self) -> u64 {
        self.ticks
    }

    /// Marks tile `key` as being built off the world thread. It is not picked again until the build
    /// comes back ([`FarField::insert_built`]) or fails ([`FarField::build_failed`]).
    pub fn begin_build(&mut self, key: TileKey) {
        self.pending.insert(key);
    }

    /// Whether tile `key` is being built off the world thread.
    pub fn is_pending(&self, key: TileKey) -> bool {
        self.pending.contains(&key)
    }

    /// Holds a tile built off the world thread (see `begin_build`), as [`FarField::ensure`] would
    /// hold it. The build is dropped if an edit or a restore landed in it while it was built (see
    /// `stale`): the tile is then wanted and not held, so it is built again from the chunks as they
    /// are now. A tile already held is kept as it is.
    pub fn insert_built(&mut self, key: TileKey, tile: Tile, now_tick: u64) {
        self.pending.remove(&key);
        self.failed.remove(&key);
        if self.stale.remove(&key) || self.tiles.contains_key(&key) {
            return;
        }
        self.make_room(now_tick);
        self.builds += 1;
        self.insert(key, tile, now_tick);
    }

    /// A build that failed (its thread panicked, or could not be started) is no longer in flight.
    /// The tile is wanted and not held, but it is not asked for again until [`FAILED_RETRY_SECS`]
    /// after `now_secs`.
    pub fn build_failed(&mut self, key: TileKey, now_secs: f64) {
        self.pending.remove(&key);
        self.stale.remove(&key);
        self.failed.retain(|_, until| *until > now_secs);
        self.failed.insert(key, now_secs + FAILED_RETRY_SECS);
    }

    /// Makes room for building tree tile `key` (one not held as its encodings) under a hard cap of
    /// `cap` tree-held tiles: the tree-held tiles farthest from every player (`dists`; a tile no one
    /// wants is farthest of all) are dropped while they are farther than `key`. Remote tiles do not
    /// count (see [`FarField::make_room_remote`]). Mates that still do not fit are taken off the end
    /// of `mates`. False when every tree tile is nearer than `key`: the build then waits, rather than
    /// being built and dropped again each tick.
    pub fn make_room_under(
        &mut self,
        cap: usize,
        key: TileKey,
        mates: &mut Vec<TileKey>,
        dists: &HashMap<TileKey, i64>,
    ) -> bool {
        let dist = |k: &TileKey| dists.get(k).copied().unwrap_or(i64::MAX);
        let pick = dist(&key);
        while self.tiles.values().filter(|h| !h.remote).count() + 1 > cap {
            let far = self
                .tiles
                .iter()
                .filter(|(_, h)| !h.remote)
                .map(|(k, _)| (*k, dist(k)))
                .max_by_key(|(k, d)| (*d, *k));
            let Some((far, far_dist)) = far else {
                return false;
            };
            if far_dist <= pick {
                return false;
            }
            self.drop_held(&far);
        }
        let trees = self.tiles.values().filter(|h| !h.remote).count();
        while trees + 1 + mates.len() > cap {
            mates.pop();
        }
        true
    }

    /// Makes room for building remote tile `key` and `mates` (the rest of its column, see
    /// `column_mates`) within `budget` bytes of encodings. A build's size is not known until it is made,
    /// so the largest remote tile so far stands for each one, the builds in flight included. The remote
    /// tiles farthest from every player are dropped while they are farther than `key`; mates that still
    /// do not fit are taken off the end of `mates`. A held remote tile being rebuilt already has its bytes
    /// counted, so it takes no new room. False when no room can be made: the build waits.
    pub fn make_room_remote(
        &mut self,
        budget: usize,
        key: TileKey,
        mates: &mut Vec<TileKey>,
        dists: &HashMap<TileKey, i64>,
    ) -> bool {
        let pick = dists.get(&key).copied().unwrap_or(i64::MAX);
        let each = self.largest_remote;
        let own = usize::from(!self.tiles.get(&key).is_some_and(|h| h.remote));
        let busy = self.pending.len() + own;
        while self.remote_bytes.saturating_add(busy.saturating_mul(each)) > budget {
            let Some((far, far_dist)) = self.farthest_remote(dists) else {
                return false;
            };
            if far_dist <= pick {
                return false;
            }
            self.drop_held(&far);
        }
        while self.remote_bytes.saturating_add((busy + mates.len()).saturating_mul(each)) > budget {
            mates.pop();
        }
        true
    }

    /// Holds remote tile `key`, made off the world thread as its encodings (`encode_tile`). Nothing
    /// edits such a tile in place, so its tree is not kept: `bytes` and `is_empty_tile` serve from the
    /// encodings. Its bytes count against `budget` (`MAX_REMOTE_BYTES`): while they do not fit, the remote
    /// tiles farthest from every player (`dists`) are dropped, if they are farther than this one. A held
    /// remote tile that was due a rebuild (see `wants_build`) is replaced by this result: its old bytes are
    /// given up first. A result is dropped when an edit outran it (`stale`), and then the held tile waits
    /// another [`REMOTE_REBUILD_EVERY`] before it is rebuilt. A tree tile held under `key` is kept as it is.
    /// The tile may stand over the budget by one build when every held remote tile is nearer than it;
    /// `make_room_remote` keeps the next build waiting until there is room.
    pub fn insert_remote(
        &mut self,
        key: TileKey,
        enc: Encodings,
        now_tick: u64,
        now_secs: f64,
        budget: usize,
        dists: &HashMap<TileKey, i64>,
    ) {
        self.pending.remove(&key);
        self.failed.remove(&key);
        if self.stale.remove(&key) {
            if let Some(h) = self.tiles.get_mut(&key).filter(|h| h.remote) {
                h.built_at = now_secs;
                h.rebuild_after = Some(now_secs + REMOTE_REBUILD_EVERY);
            }
            return;
        }
        let held_remote = match self.tiles.get(&key) {
            Some(h) if !h.remote => return,
            Some(_) => true,
            None => false,
        };
        if held_remote {
            self.drop_held(&key);
        } else {
            self.make_room(now_tick);
        }
        let size = enc.total_bytes();
        let pick = dists.get(&key).copied().unwrap_or(i64::MAX);
        while self.remote_bytes.saturating_add(size) > budget {
            let Some((far, far_dist)) = self.farthest_remote(dists) else {
                break;
            };
            if far_dist <= pick {
                break;
            }
            self.drop_held(&far);
        }
        self.builds += 1;
        self.largest_remote = self.largest_remote.max(size);
        self.remote_bytes += size;
        let version = self.next_version();
        let wire = enc.depths.into_iter().enumerate().map(|(i, b)| ((i + 1) as u8, (version, b))).collect();
        let held = Held {
            tile: Tile::new(key),
            remote: true,
            remote_empty: enc.empty,
            version,
            changed_at: None,
            built_at: now_secs,
            rebuild_after: None,
            last_used: now_tick,
            wire,
        };
        self.tiles.insert(key, held);
    }

    /// The remote tile farthest from every player (a tile no one wants is farthest), with its distance.
    fn farthest_remote(&self, dists: &HashMap<TileKey, i64>) -> Option<(TileKey, i64)> {
        self.tiles
            .iter()
            .filter(|(_, h)| h.remote)
            .map(|(k, _)| (*k, dists.get(k).copied().unwrap_or(i64::MAX)))
            .max_by_key(|(k, d)| (*d, *k))
    }

    /// Drops held tile `key`, and its encodings from the bytes held.
    fn drop_held(&mut self, key: &TileKey) {
        self.mood_dirty.retain(|(k, _)| k != key);
        if let Some(h) = self.tiles.remove(key)
            && h.remote
        {
            self.remote_bytes -= h.wire.values().map(|(_, b)| b.len()).sum::<usize>();
        }
    }

    /// Whether tile `key`'s last build failed and it is still backing off at `now_secs`.
    pub fn backed_off(&self, key: TileKey, now_secs: f64) -> bool {
        self.failed.get(&key).is_some_and(|until| now_secs < *until)
    }

    /// Whether tile `key` should be built now: it is not being built, is not backing off, and is either
    /// not held, or a held remote tile whose rebuild is due (an edit in it, and its wait is over).
    pub fn wants_build(&self, key: TileKey, now_secs: f64) -> bool {
        if self.is_pending(key) || self.backed_off(key, now_secs) {
            return false;
        }
        match self.tiles.get(&key) {
            None => true,
            Some(h) => h.remote && h.rebuild_after.is_some_and(|t| now_secs >= t),
        }
    }

    /// An edit at `cell`, whose block is now what `get` says. A held tree tile is updated in place. A held
    /// remote tile keeps its encodings, which stay served: it is rebuilt from the chunks (which have the
    /// edit) once its wait is over (see `wants_build`). A tile not held is built from the chunks when it is
    /// next wanted. An edit into a tile being built marks that build stale.
    pub fn edit(&mut self, cell: Cell, get: impl Fn(Cell) -> u16, classes: &Classes, now_secs: f64) {
        let key = tile_of(cell);
        // a tile being built off the thread was cloned from the chunks before this edit, so its
        // result would lack it: the result is dropped when it comes back (see `insert_remote`)
        if self.pending.contains(&key) {
            self.stale.insert(key);
        }
        let Some(h) = self.tiles.get_mut(&key) else { return };
        if h.remote {
            // the wait runs from the tile's last build, at least 30 s, and from this edit; the first
            // edit sets it, so a steady stream of edits does not hold the rebuild off for ever
            let due = (h.built_at + REMOTE_REBUILD_EVERY).max(now_secs + REBUILD_EVERY);
            h.rebuild_after.get_or_insert(due);
            return;
        }
        let version = self.next_version();
        if let Some(h) = self.tiles.get_mut(&key) {
            h.tile.update_cell(cell, get, classes);
            h.version = version;
            h.changed_at.get_or_insert(now_secs);
            h.wire.clear();
        }
        // a block edit can clear a char, or cover or uncover a charred top (see `flush_mood`)
        self.note_mood(cell);
    }

    /// Forget every tile (after a snapshot restore): they are rebuilt from the chunks when wanted.
    pub fn clear(&mut self) {
        self.tiles.clear();
        self.mood_dirty.clear();
        self.remote_bytes = 0;
        // a build in flight was cloned from the chunks before the restore: its result is dropped
        self.stale.extend(self.pending.iter().copied());
    }

    /// The encoded tile at `depth` (clamped to the octree's range), from the cache when the
    /// version is still the one encoded. Taking the bytes counts as sending them, so the rebuild
    /// delay ([`REBUILD_EVERY`]) runs from the next edit.
    fn wire(&mut self, key: TileKey, depth: u8) -> Option<&[u8]> {
        let depth = depth.min(MAX_DEPTH);
        let h = self.tiles.get_mut(&key)?;
        h.changed_at = None;
        // a remote tile's encodings are all made when it is held, and its tree is empty: never encode it here
        if !h.remote {
            let fresh = matches!(h.wire.get(&depth), Some((v, _)) if *v == h.version);
            if !fresh {
                let bytes = h.tile.encode(depth);
                h.wire.insert(depth, (h.version, bytes));
            }
        }
        h.wire.get(&depth).map(|(_, b)| b.as_slice())
    }

    /// The bytes of tile `key` at `depth`, or None if it is not held.
    #[cfg(test)]
    pub fn bytes(&mut self, key: TileKey, depth: u8) -> Option<Vec<u8>> {
        self.wire(key, depth).map(<[u8]>::to_vec)
    }

    /// Whether tile `key` is held.
    pub fn holds(&self, key: TileKey) -> bool {
        self.tiles.contains_key(&key)
    }

    /// Whether tile `key` is held and holds no blocks (air is never sent).
    pub fn is_empty_tile(&self, key: TileKey) -> bool {
        self.tiles.get(&key).is_some_and(|h| if h.remote { h.remote_empty } else { h.tile.is_empty() })
    }

    /// The version of tile `key`, or None if it is not held.
    pub fn version(&self, key: TileKey) -> Option<u32> {
        self.tiles.get(&key).map(|h| h.version)
    }

    /// When tile `key` first changed since it was last taken for sending; None if it is not
    /// held or has not changed since.
    pub fn changed_at(&self, key: TileKey) -> Option<f64> {
        self.tiles.get(&key).and_then(|h| h.changed_at)
    }
}

/// A tile one player should have: where, at what depth, and how far from the view's centre.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Want {
    key: TileKey,
    depth: u8,
    dist: i64,
}

/// Sort nearest first and keep the [`MAX_WANTED_TILES`] nearest. Doing this as the list grows
/// keeps its memory bounded; a tile dropped now is farther than all the ones kept.
fn keep_nearest(wanted: &mut Vec<Want>) {
    wanted.sort_by_key(|w| (w.dist, w.key));
    wanted.truncate(MAX_WANTED_TILES);
}

/// One player's far tiles: what they should have, and what they were sent.
#[derive(Debug)]
pub struct FarInterest {
    /// the view as granted: clamped to the world's limits
    view: View,
    /// the centre, radius and rings `wanted` was worked out for
    layout: Option<(ChunkKey, u16, u8)>,
    /// the tiles wanted, nearest first
    wanted: Vec<Want>,
    /// what each tile was last sent: the depth it was wanted at, and the version. The bytes may
    /// have gone at a shallower depth (see [`FarInterest::take_paced`]); this records the want.
    sent: HashMap<TileKey, (u8, u32)>,
    /// the tiles whose bytes were sent, and that no empty version has since replaced. An edit that
    /// empties one of them is sent once, so the client clears it. Air is never sent, so it is never
    /// here.
    shown: HashSet<TileKey>,
    /// bytes it may be sent now
    tokens: f64,
}

impl FarInterest {
    /// A view, clamped to `limits` and to what any world allows.
    pub fn new(view: View, limits: Limits, bounds: Bounds) -> FarInterest {
        let mut i = FarInterest {
            view,
            layout: None,
            wanted: Vec::new(),
            sent: HashMap::new(),
            shown: HashSet::new(),
            tokens: 0.0,
        };
        i.set_view(view, limits, bounds);
        i
    }

    /// How many wanted tiles are still owed at `now_secs`: the ones `take_paced` would send or build
    /// (the same test as `due`, which the tests use). For the stats.
    pub fn pending_len(&self, now_secs: f64, held: &FarField) -> usize {
        self.wanted.iter().filter(|w| self.needs(w.key, w.depth, now_secs, held)).count()
    }

    /// A new view (the player moved, or changed radius or rings). The tiles wanted are worked
    /// out again. Tiles sent past the rings and two tiles more are forgotten, so a later view
    /// sends them again. Returns whether the layout changed (a budget change alone does not).
    pub fn set_view(&mut self, view: View, limits: Limits, bounds: Bounds) -> bool {
        let v = view.sane();
        let budget = if v.budget_kbps == 0 { DEFAULT_KBPS } else { v.budget_kbps.min(MOST_KBPS) };
        let radius = v.radius.min(limits.radius).max(1) as i64;
        let rings = v.rings.min(limits.rings);
        // the centre comes from the network: held to the world's chunks and a radius round them
        // (as interest.rs does), with plain min and max so nothing can panic
        let chunk = CHUNK as i64;
        let pad = radius + 1;
        let lo = bounds.lo.map(|b| (b as i64).div_euclid(chunk) - pad);
        let hi = bounds.hi.map(|b| (b as i64).div_euclid(chunk) + pad);
        let centre = ChunkKey([0, 1, 2].map(|i| (v.centre.0[i] as i64).max(lo[i]).min(hi[i]) as i32));
        self.view = View { centre, radius: radius as u16, rings, budget_kbps: budget };

        let key = (centre, radius as u16, rings);
        if self.layout == Some(key) {
            return false;
        }
        self.layout = Some(key);

        // distances are from the centre chunk's corner, in blocks
        let r_blocks = radius * chunk;
        let (px, pz) = (centre.0[0] as i64 * chunk, centre.0[2] as i64 * chunk);
        // a tile at level L is wanted when L <= rings, that is, closer than R << rings
        let span = r_blocks << rings.min(MAX_LEVEL);

        let mut wanted = Vec::new();
        if rings >= 1 {
            let tile = TILE_BLOCKS as i64;
            let first = bounds.lo.map(|b| (b as i64).div_euclid(tile));
            let last = bounds.hi.map(|b| (b as i64 - 1).div_euclid(tile));
            // only tiles inside the world, and only those a span away from the centre
            let half = span / tile + 1;
            let (cx, cz) = (px.div_euclid(tile), pz.div_euclid(tile));
            for tx in (cx - half).max(first[0])..=(cx + half).min(last[0]) {
                for ty in first[1]..=last[1] {
                    for tz in (cz - half).max(first[2])..=(cz + half).min(last[2]) {
                        let key = [tx as i32, ty as i32, tz as i32];
                        let dist = tile_distance(key, px, pz);
                        if dist >= span {
                            continue;
                        }
                        let level = ring_level(dist, r_blocks);
                        if level <= rings {
                            wanted.push(Want { key, depth: depth_for_level(level), dist });
                            if wanted.len() >= 2 * MAX_WANTED_TILES {
                                keep_nearest(&mut wanted);
                            }
                        }
                    }
                }
            }
        }
        keep_nearest(&mut wanted);
        self.wanted = wanted;

        // a tile sent past the rings and two tiles more is forgotten, as chunks are (interest.rs)
        let keep = span + 2 * TILE_BLOCKS as i64;
        self.sent.retain(|k, _| tile_distance(*k, px, pz) <= keep);
        self.shown.retain(|k| self.sent.contains_key(k));
        true
    }

    /// Whether tile `key` at `depth` should be sent or built now. A tile not held is due, so the
    /// caller builds it with [`FarField::ensure`]. A tile sent at a coarser depth than now wanted
    /// is due. So is one held at a newer version, once the rebuild delay has passed since its
    /// change (or it was taken for sending, which clears the wait).
    fn needs(&self, key: TileKey, depth: u8, now_secs: f64, held: &FarField) -> bool {
        if !held.holds(key) {
            return true;
        }
        match self.sent.get(&key) {
            None => true,
            Some(&(sent_depth, sent_version)) => {
                sent_depth < depth
                    || (held.version(key) != Some(sent_version)
                        && held.changed_at(key).is_none_or(|t| now_secs - t >= REBUILD_EVERY))
            }
        }
    }

    /// The tiles to send now, nearest first, each with the depth it is wanted at. Tests only:
    /// the world sends through [`FarInterest::take_paced`].
    #[cfg(test)]
    pub fn due(&self, now_secs: f64, held: &FarField) -> Vec<(TileKey, u8)> {
        self.wanted
            .iter()
            .filter(|w| self.needs(w.key, w.depth, now_secs, held))
            .map(|w| (w.key, w.depth))
            .collect()
    }

    /// Marks every held tile this player wants as used at `tick`, so eviction leaves it alone.
    pub fn touch_held(&self, field: &mut FarField, tick: u64) {
        for w in &self.wanted {
            field.touch(w.key, tick);
        }
    }

    /// The nearest tile wanted that `wants_build`, with its distance (`wanted` is nearest first).
    fn nearest_missing(&self, held: &FarField, now_secs: f64) -> Option<(i64, TileKey)> {
        self.wanted
            .iter()
            .find(|w| held.wants_build(w.key, now_secs))
            .map(|w| (w.dist, w.key))
    }

    /// Bytes a second for far tiles: a quarter of the view's budget, at least 16 kbps.
    fn bytes_per_second(&self) -> f64 {
        let kbps = (self.view.budget_kbps / FAR_SHARE).max(MIN_FAR_KBPS);
        kbps as f64 * 1000.0 / 8.0
    }

    /// The far tiles to send now, `dt` seconds after the last call, nearest first, while the
    /// budget lasts. Each comes with the depth its bytes are at. A tile whose bytes at its wanted
    /// depth are over one frame ([`MAX_MESSAGE`]) goes at the deepest shallower depth that fits;
    /// if not even depth 1 fits, it is counted as sent and not retried until it changes. Air is
    /// counted as sent without bytes, and a tile an edit has emptied is sent once, empty, to a
    /// player who held it (see `shown`). Tiles not yet held are skipped (see `needs`).
    /// At least one goes whenever the budget is not in debt, so a tile bigger than a second's
    /// budget still gets through.
    pub fn take_paced(&mut self, dt: f64, now_secs: f64, field: &mut FarField) -> Vec<(TileKey, u8, Vec<u8>)> {
        let per_second = self.bytes_per_second();
        self.tokens = (self.tokens + per_second * dt.max(0.0)).min(per_second * BURST_SECONDS);
        // taken out so the loop can read `self` (through `needs`) while it records what it sent
        let wanted = std::mem::take(&mut self.wanted);
        let mut out = Vec::new();
        for w in &wanted {
            if self.tokens <= 0.0 {
                break;
            }
            if !field.holds(w.key) || !self.needs(w.key, w.depth, now_secs, field) {
                continue;
            }
            let Some(version) = field.version(w.key) else { continue };
            let empty = field.is_empty_tile(w.key);
            // `fit` also takes the tile for sending (which clears its rebuild wait), even when
            // the bytes are not sent
            let bytes = fit(field, w.key, w.depth);
            self.sent.insert(w.key, (w.depth, version));
            let Some((depth, bytes)) = bytes else { continue };
            if empty {
                // air is never sent; a tile the player holds that an edit has emptied is sent once
                if !self.shown.remove(&w.key) {
                    continue;
                }
            } else {
                self.shown.insert(w.key);
            }
            self.tokens -= bytes.len() as f64;
            out.push((w.key, depth, bytes));
        }
        self.wanted = wanted;
        out
    }
}

/// The tile to build this tick: the nearest wanted tile that `wants_build` (not held, or a held remote
/// tile due a rebuild; not being built; not backing off after a failed build), across the interests. A tie goes round the interests from `start`, so
/// no player is always first.
pub fn pick_build(interests: &[&FarInterest], held: &FarField, start: usize, now_secs: f64) -> Option<TileKey> {
    let n = interests.len();
    if n == 0 {
        return None;
    }
    let mut best: Option<(i64, TileKey)> = None;
    for step in 0..n {
        let i = interests[(start % n + step) % n];
        if let Some((dist, key)) = i.nearest_missing(held, now_secs)
            && best.is_none_or(|(d, _)| dist < d)
        {
            best = Some((dist, key));
        }
    }
    best.map(|(_, key)| key)
}

/// The other tiles in `key`'s (x, z) column that some player wants and that `wants_build` (see
/// `pick_build`): they are made in the same job as `key` (`world.rs`, `start_far_build`), so the
/// planet is filled once for the column. Sorted and without duplicates.
pub fn column_mates(interests: &[&FarInterest], held: &FarField, key: TileKey, now_secs: f64) -> Vec<TileKey> {
    let mut out: Vec<TileKey> = interests
        .iter()
        .flat_map(|i| i.wanted.iter())
        .map(|w| w.key)
        .filter(|k| k[0] == key[0] && k[2] == key[2] && *k != key)
        .filter(|k| held.wants_build(*k, now_secs))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The distance of each wanted tile to its nearest player (over the interests): a tile no one wants
/// is not in the map.
pub fn wanted_dists(interests: &[&FarInterest]) -> HashMap<TileKey, i64> {
    let mut out: HashMap<TileKey, i64> = HashMap::new();
    for w in interests.iter().flat_map(|i| i.wanted.iter()) {
        out.entry(w.key).and_modify(|d| *d = (*d).min(w.dist)).or_insert(w.dist);
    }
    out
}

/// Whether chunk `c` lies in tile `key`, with its height in `chunk_y`.
fn chunk_in_tile(key: TileKey, c: ChunkKey, chunk_y: &RangeInclusive<i32>) -> bool {
    tile_of(c.origin()) == key && chunk_y.contains(&c.0[1])
}

/// The patches of tile `key` that have a `Char` state in the tile's chunks (in `chunk_y`), sorted and
/// each once.
fn char_patches(world: &World, key: TileKey, chunk_y: &RangeInclusive<i32>) -> Vec<u16> {
    let o = tile_origin(key);
    let mut patches: Vec<u16> = Vec::new();
    for c in world.state_chunks() {
        if !chunk_in_tile(key, c, chunk_y) {
            continue;
        }
        for cell in crate::snow::states_at(world, c, Kind::Char) {
            patches.push(MoodLayer::patch_of(cell[0] - o[0], cell[2] - o[2]));
        }
    }
    patches.sort_unstable();
    patches.dedup();
    patches
}

/// The char level of patch `patch` of tile `key` (`MoodLayer`, decision 4): 0 unless some block column
/// of the patch has a `Char` state in the tile's chunks. Then each column's highest solid block counts,
/// and the level is the largest of the columns' char levels. A charred wall under a roof does not count:
/// only the block a player would see from above.
pub fn patch_level(world: &World, key: TileKey, patch: u16, chunk_y: RangeInclusive<i32>, classes: &Classes) -> u8 {
    let o = tile_origin(key);
    let px = (i32::from(patch) % PATCHES_PER_SIDE) * PATCH_BLOCKS;
    let pz = (i32::from(patch) / PATCHES_PER_SIDE) * PATCH_BLOCKS;
    let (x0, z0) = (o[0] + px, o[2] + pz);
    // a patch lies in one chunk column, so only the chunks above its corner can hold its char
    let column = |c: &Cell| (x0..x0 + PATCH_BLOCKS).contains(&c[0]) && (z0..z0 + PATCH_BLOCKS).contains(&c[2]);
    let column_chunks = || {
        let cx = x0.div_euclid(CHUNK);
        let cz = z0.div_euclid(CHUNK);
        chunk_y.clone().map(move |cy| ChunkKey([cx, cy, cz]))
    };
    let charred = column_chunks()
        .filter(|k| chunk_in_tile(key, *k, &chunk_y))
        .any(|k| crate::snow::states_at(world, k, Kind::Char).iter().any(&column));
    if !charred {
        return 0;
    }
    // the scan covers the chunk heights asked for, inside the tile
    let lo = (*chunk_y.start()).max(o[1].div_euclid(CHUNK));
    let hi = (*chunk_y.end()).min(o[1].div_euclid(CHUNK) + TILE_BLOCKS / CHUNK - 1);
    if lo > hi {
        return 0;
    }
    let (ylo, yhi) = (lo * CHUNK, (hi + 1) * CHUNK - 1);
    let mut level = 0;
    for x in x0..x0 + PATCH_BLOCKS {
        for z in z0..z0 + PATCH_BLOCKS {
            if let Some(top) = highest_solid(world, x, z, ylo, yhi, classes) {
                level = level.max(MoodLayer::level_of_char(world.state(top, Kind::Char)));
            }
        }
    }
    level
}

/// The highest solid block of column `x`, `z` between heights `ylo` and `yhi`, if there is one.
/// A chunk that is absent or empty is skipped whole, as `sim::top_solid` does.
fn highest_solid(world: &World, x: i32, z: i32, ylo: i32, yhi: i32, classes: &Classes) -> Option<Cell> {
    let mut y = yhi;
    while y >= ylo {
        if world.chunk(ChunkKey::of([x, y, z])).is_none_or(|c| c.is_empty()) {
            // down to the top of the chunk below
            y = y.div_euclid(CHUNK) * CHUNK - 1;
            continue;
        }
        if classes.is_solid(world.get([x, y, z])) {
            return Some([x, y, z]);
        }
        y -= 1;
    }
    None
}

/// The deepest depth at or below `depth` whose bytes fit one frame, with those bytes. None when
/// not even depth 1 fits.
fn fit(field: &mut FarField, key: TileKey, depth: u8) -> Option<(u8, Vec<u8>)> {
    (1..=depth.min(MAX_DEPTH)).rev().find_map(|d| {
        let bytes = field.wire(key, d)?;
        (bytes.len() <= MAX_MESSAGE).then(|| (d, bytes.to_vec()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::wire::MAX_VIEW_RADIUS;
    use vox_core::world::World;

    const BOUNDS: Bounds = Bounds { lo: [-4096, -64, -4096], hi: [4096, 192, 4096] };
    const LIMITS: Limits = Limits { radius: 16, rings: 8 };

    fn ys() -> RangeInclusive<i32> {
        -2..=5
    }

    fn view(c: [i32; 3], radius: u16, rings: u8) -> View {
        View { centre: ChunkKey(c), radius, rings, budget_kbps: 0 }
    }

    /// Ground: a layer of blocks at y = 0, across the chunk.
    fn flat_chunk(k: ChunkKey) -> Chunk {
        let mut c = Chunk::default();
        let o = k.origin();
        for x in 0..CHUNK {
            for z in 0..CHUNK {
                c.set([o[0] + x, 0, o[2] + z], 1);
            }
        }
        c
    }

    /// Blocks of three kinds at random: a chunk that encodes big (about 9 KB at depth 9).
    fn noisy_chunk(k: ChunkKey, seed: u32) -> Chunk {
        let mut c = Chunk::default();
        let o = k.origin();
        let mut s = seed.wrapping_mul(0x9E37_79B9) | 1;
        for x in 0..CHUNK {
            for y in 0..CHUNK {
                for z in 0..CHUNK {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    c.set([o[0] + x, o[1] + y, o[2] + z], (s % 3) as u16 + 1);
                }
            }
        }
        c
    }

    /// Flat ground in chunks x and z 0..4 (tile [0,0,0]), and one chunk in tile [2,0,0].
    fn flat_world() -> World {
        let mut w = World::new(BOUNDS, 4);
        for cx in 0..4 {
            for cz in 0..4 {
                let k = ChunkKey([cx, 0, cz]);
                w.put_chunk(k, flat_chunk(k));
            }
        }
        let far = ChunkKey([64, 0, 0]);
        w.put_chunk(far, flat_chunk(far));
        w
    }

    fn build(field: &mut FarField, w: &World, key: TileKey, tick: u64) {
        field.ensure(key, |k| w.chunk(k), ys(), &Classes::all_solid(), tick);
    }

    #[test]
    fn a_tile_built_off_the_thread_is_held_unless_an_edit_landed_in_it() {
        let w = flat_world();
        let classes = Classes::all_solid();
        let built = |k: TileKey| Tile::build(k, |c| w.chunk(c), ys(), &classes);
        let mut field = FarField::default();
        let i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);

        // a tile being built is not picked again, and is not held until it comes back
        field.begin_build([0, 0, 0]);
        assert_ne!(pick_build(&[&i], &field, 0, 0.0), Some([0, 0, 0]));
        field.insert_built([0, 0, 0], built([0, 0, 0]), 1);
        assert!(field.holds([0, 0, 0]) && !field.is_pending([0, 0, 0]));

        // an edit that lands while tile [2, 0, 0] is built is not in its chunks: the result is dropped,
        // and the tile is wanted again
        field.begin_build([2, 0, 0]);
        field.edit([2048, 0, 0], |_| 1, &classes, 0.0);
        field.insert_built([2, 0, 0], built([2, 0, 0]), 1);
        assert!(!field.holds([2, 0, 0]));
        assert!(pick_build(&[&i], &field, 0, 0.0).is_some());

        // the build begun after the edit is kept
        field.begin_build([2, 0, 0]);
        field.insert_built([2, 0, 0], built([2, 0, 0]), 1);
        assert!(field.holds([2, 0, 0]));
    }

    #[test]
    fn a_remote_tile_is_held_as_its_encodings_and_never_edited() {
        let w = flat_world();
        let classes = Classes::all_solid();
        let tile = Tile::build([0, 0, 0], |c| w.chunk(c), ys(), &classes);
        let enc = encode_tile(&tile);
        assert_eq!(enc.depths.len(), usize::from(MAX_DEPTH));
        assert!(!enc.empty);
        let mut field = FarField::default();
        field.insert_remote([0, 0, 0], enc.clone(), 1, 0.0, usize::MAX, &HashMap::new());
        assert!(field.holds([0, 0, 0]) && !field.is_empty_tile([0, 0, 0]));
        assert_eq!(field.remote_bytes, enc.total_bytes());
        for d in 1..=MAX_DEPTH {
            assert_eq!(field.bytes([0, 0, 0], d), Some(tile.encode(d)), "depth {d}");
        }
        // an edit to the held remote tile changes nothing: its tree is not kept
        let version = field.version([0, 0, 0]);
        field.edit([0, 0, 0], |_| 0, &classes, 0.0);
        assert_eq!(field.version([0, 0, 0]), version);
        assert_eq!(field.bytes([0, 0, 0], 9), Some(tile.encode(9)));
        // dropping it gives its bytes back
        field.clear();
        assert_eq!(field.remote_bytes, 0);
    }

    #[test]
    fn an_edit_in_a_remote_tile_is_rebuilt_after_its_wait_and_served_meanwhile() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        let mut field = FarField::default();
        let old = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
        field.insert_remote(key, old.clone(), 1, 0.0, usize::MAX, &HashMap::new());
        let old_bytes = field.bytes(key, 9).unwrap();

        // a whole half-metre cell of block 2 on the ground, at t = 1 s, as in the tree tile's edit test
        let cell: Vec<Cell> = (4..6).flat_map(|x| (0..2).flat_map(move |y| (4..6).map(move |z| [x, y, z]))).collect();
        for c in &cell {
            w.set(*c, 2);
        }
        for c in &cell {
            field.edit(*c, |c| w.get(c), &classes, 1.0);
        }
        // built at 0 s, so the rebuild waits for 30 s from then, which is later than 3 s from the edit
        assert_eq!(field.tiles[&key].rebuild_after, Some(30.0));
        assert!(!field.wants_build(key, 29.9), "within 30 s of its build: wait");
        assert!(field.wants_build(key, 30.0), "then due");
        assert_eq!(field.bytes(key, 9), Some(old_bytes.clone()), "meanwhile the old bytes are served");
        assert_eq!(field.remote_bytes, old.total_bytes());

        // the build the world starts at 30 s, from the edited chunks, lands at 31 s
        field.begin_build(key);
        assert!(!field.wants_build(key, 30.0), "being built: not picked again");
        let new = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
        assert_ne!(old_bytes, new.depths[8], "premise: the edit changed the depth 9 bytes");
        let version = field.version(key);
        field.insert_remote(key, new.clone(), 2, 31.0, usize::MAX, &HashMap::new());
        assert_ne!(field.version(key), version, "a newer version");
        assert_eq!(field.bytes(key, 9), Some(new.depths[8].clone()), "the new bytes are held");
        assert_eq!(field.remote_bytes, new.total_bytes(), "the budget counts the new bytes, not the old");
        assert!(!field.wants_build(key, 1000.0), "held and not edited since: nothing due");
    }

    #[test]
    fn an_edit_during_a_remote_rebuild_drops_its_result_and_waits_another_30_seconds() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        let mut field = FarField::default();
        let old = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
        field.insert_remote(key, old.clone(), 1, 0.0, usize::MAX, &HashMap::new());
        let old_bytes = field.bytes(key, 9).unwrap();
        // a build of the chunks as they are now, then an edit at 40 s lands while it is built
        field.begin_build(key);
        let early = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
        w.set([4, 1, 4], 2);
        field.edit([4, 1, 4], |c| w.get(c), &classes, 40.0);
        assert!(field.is_pending(key), "the build is still in flight");
        // its result comes back at 41 s: it is dropped, the held bytes stay, and the tile waits 30 s more
        field.insert_remote(key, early, 2, 41.0, usize::MAX, &HashMap::new());
        assert_eq!(field.bytes(key, 9), Some(old_bytes));
        assert_eq!(field.remote_bytes, old.total_bytes());
        assert!(!field.wants_build(key, 70.9), "30 s after the dropped build: wait");
        assert!(field.wants_build(key, 71.0), "then due again");
    }

    #[test]
    fn remote_tiles_stay_within_the_byte_budget_and_the_farthest_go_first() {
        let w = flat_world();
        let enc = encode_tile(&Tile::build([0, 0, 0], |c| w.chunk(c), ys(), &Classes::all_solid()));
        let size = enc.total_bytes();
        let budget = 2 * size;
        let dists: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([5, 0, 0], 5), ([9, 0, 0], 9)]);
        let mut field = FarField::default();
        field.insert_remote([9, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
        field.insert_remote([5, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
        assert_eq!(field.remote_bytes, budget);
        // the nearest one fits only if the farthest goes
        field.insert_remote([0, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
        assert!(field.holds([0, 0, 0]) && field.holds([5, 0, 0]) && !field.holds([9, 0, 0]));
        assert_eq!(field.remote_bytes, budget);
        // a build with no room, with every held tile nearer than it, waits
        // (the one at 5 is nearer than 6, so it stays: one build's share does not fit)
        let wanted: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([5, 0, 0], 5), ([7, 0, 0], 6)]);
        let mut mates = vec![[8, 0, 0]];
        assert!(!field.make_room_remote(budget, [7, 0, 0], &mut mates, &wanted));
        assert!(field.holds([5, 0, 0]) && field.holds([0, 0, 0]));
        assert_eq!(field.remote_bytes, budget);
        // the size of a build is the largest made so far
        assert_eq!(field.largest_remote, size);
    }

    #[test]
    fn rings_double_with_distance_and_depth_halves_with_each_ring() {
        let r = 256;
        assert_eq!(ring_level(0, r), 1);
        assert_eq!(ring_level(r - 1, r), 1);
        assert_eq!(ring_level(r + 1, r), 1, "just past the radius is still level 1");
        assert_eq!(ring_level(2 * r, r), 2);
        assert_eq!(ring_level(4 * r, r), 3);
        assert_eq!(ring_level(8 * r, r), 4);
        assert_eq!(ring_level(i64::MAX, r), MAX_LEVEL, "saturates, never overflows");
        assert_eq!(depth_for_level(1), 9);
        assert_eq!(depth_for_level(2), 8);
        assert_eq!(depth_for_level(4), 6);
        assert_eq!(depth_for_level(9), 1);
        assert_eq!(depth_for_level(200), 1);
        assert_eq!(depth_for_level(0), 9);
    }

    #[test]
    fn a_near_tile_is_depth_9_and_a_far_one_is_coarser() {
        let w = flat_world();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        build(&mut field, &w, [2, 0, 0], 0);
        // radius 8 chunks (256 blocks), 4 rings: tile [2,0,0] is 2048 blocks off, level 4
        let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
        let due = i.due(0.0, &field);
        assert!(due.contains(&([0, 0, 0], 9)), "{due:?}");
        assert!(due.contains(&([2, 0, 0], 6)), "{due:?}");
        let sent = i.take_paced(100.0, 0.0, &mut field);
        assert!(sent.iter().any(|(k, d, _)| *k == [0, 0, 0] && *d == 9));
        assert!(sent.iter().any(|(k, d, _)| *k == [2, 0, 0] && *d == 6));
        for (k, d, bytes) in &sent {
            let t = Tile::decode(*k, bytes, 4).unwrap();
            assert_eq!(t.key(), *k, "depth {d}");
        }
    }

    #[test]
    fn wanted_tiles_come_nearest_first() {
        let i = FarInterest::new(view([0, 0, 0], 8, 3), LIMITS, BOUNDS);
        // tiles are wanted by ground distance, so the tiles above and below the centre tile tie
        assert_eq!(i.wanted[0].dist, 0);
        assert!(i.wanted[..2].iter().all(|w| w.dist == 0 && w.key[0] == 0 && w.key[2] == 0));
        assert!(i.wanted.windows(2).all(|p| p[0].dist <= p[1].dist));
    }

    #[test]
    fn an_edit_is_sent_at_a_newer_version_after_three_seconds() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        // one ring: the near tiles only
        let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        let first = i.take_paced(10.0, 0.0, &mut field);
        assert!(first.iter().any(|(k, d, _)| *k == [0, 0, 0] && *d == 9));
        let old_version = field.version([0, 0, 0]).unwrap();
        let old_bytes = field.bytes([0, 0, 0], 9).unwrap();

        // a whole half-metre cell of block 2 on the ground, at t = 1 s. One block alone would
        // not show: a leaf takes its commonest solid block (the far field's rule), so fill it.
        let cell: Vec<Cell> = (4..6).flat_map(|x| (0..2).flat_map(move |y| (4..6).map(move |z| [x, y, z]))).collect();
        for c in &cell {
            w.set(*c, 2);
        }
        for c in &cell {
            field.edit(*c, |c| w.get(c), &classes, 1.0);
        }
        assert_ne!(field.version([0, 0, 0]).unwrap(), old_version);
        assert_eq!(field.changed_at([0, 0, 0]), Some(1.0));
        assert!(!i.due(2.5, &field).contains(&([0, 0, 0], 9)), "1.5 s after the edit: wait");
        assert!(i.due(4.0, &field).contains(&([0, 0, 0], 9)), "3 s after the edit: due");

        let resent = i.take_paced(10.0, 4.0, &mut field);
        let (_, d, bytes) = resent.iter().find(|(k, _, _)| *k == [0, 0, 0]).expect("resent");
        assert_eq!(*d, 9);
        assert_ne!(bytes, &old_bytes, "the new block is in it");
        assert!(!i.due(5.0, &field).contains(&([0, 0, 0], 9)), "sent at the new version: not due");
    }

    #[test]
    fn a_tile_too_big_for_one_frame_is_sent_at_a_depth_that_fits() {
        let mut w = World::new(BOUNDS, 4);
        // eight noisy chunks in tile [0,0,0]: about 75 KB at depth 9, about 9 KB at depth 8
        for cx in 0..8 {
            let k = ChunkKey([cx, 0, 0]);
            w.put_chunk(k, noisy_chunk(k, cx as u32 + 1));
        }
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        assert!(field.bytes([0, 0, 0], 9).unwrap().len() > MAX_MESSAGE, "premise: too big at depth 9");

        let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        let sent = i.take_paced(10.0, 0.0, &mut field);
        let (_, d, bytes) = sent.iter().find(|s| s.0 == [0, 0, 0]).expect("sent");
        assert_eq!(*d, 8);
        assert!(bytes.len() <= MAX_MESSAGE);
        assert_eq!(i.sent[&[0, 0, 0]], (9, field.version([0, 0, 0]).unwrap()), "recorded as the depth wanted");
        assert!(i.due(0.0, &field).iter().all(|(k, _)| *k != [0, 0, 0]), "sent: not due again");
    }

    #[test]
    fn at_a_low_budget_one_tile_goes_per_second_of_budget() {
        let mut w = World::new(BOUNDS, 4);
        // two noisy chunks, in tiles [0,0,0] and [-1,0,0]: each about 9 KB at depth 9
        w.put_chunk(ChunkKey([0, 0, 0]), noisy_chunk(ChunkKey([0, 0, 0]), 7));
        w.put_chunk(ChunkKey([-1, 0, 0]), noisy_chunk(ChunkKey([-1, 0, 0]), 9));
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        build(&mut field, &w, [-1, 0, 0], 0);
        // 16 kbps is 2,000 bytes a second, and that is also the most saved up
        let mut i = FarInterest::new(View { budget_kbps: 16, ..view([0, 0, 0], 8, 1) }, LIMITS, BOUNDS);
        let a = i.take_paced(1.0, 0.0, &mut field);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].0, [0, 0, 0], "nearest first");
        assert!(i.take_paced(0.0, 0.0, &mut field).is_empty(), "in debt for the first");
        let b = i.take_paced(10.0, 0.0, &mut field);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].0, [-1, 0, 0]);
    }

    #[test]
    fn air_is_never_sent_but_is_not_due_again() {
        let w = flat_world();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        // tile [1,0,0] has no chunks in it: air, 1024 blocks off, level 3 with 3 rings
        build(&mut field, &w, [1, 0, 0], 0);
        assert!(field.is_empty_tile([1, 0, 0]));
        let mut i = FarInterest::new(view([0, 0, 0], 8, 3), LIMITS, BOUNDS);
        let sent = i.take_paced(100.0, 0.0, &mut field);
        assert!(sent.iter().all(|(k, _, _)| *k != [1, 0, 0]), "air is not sent");
        assert!(!i.due(0.0, &field).contains(&([1, 0, 0], 7)), "but counts as sent");
    }

    #[test]
    fn clear_forgets_every_tile() {
        let w = flat_world();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        let before = field.version([0, 0, 0]).unwrap();
        field.clear();
        assert!(!field.holds([0, 0, 0]));
        assert!(field.bytes([0, 0, 0], 9).is_none());
        assert_eq!(field.version([0, 0, 0]), None);
        build(&mut field, &w, [0, 0, 0], 1);
        assert!(field.version([0, 0, 0]).unwrap() > before, "a rebuild is a newer version");
    }

    #[test]
    fn past_256_held_tiles_the_least_recently_used_is_dropped() {
        let mut field = FarField::default();
        let classes = Classes::all_solid();
        for n in 0..MAX_HELD_TILES as i32 {
            field.ensure([n, 0, 0], |_| None, ys(), &classes, n as u64);
        }
        assert_eq!(field.tiles.len(), MAX_HELD_TILES);
        // use tile 0 again, so tile 1 is now the least recently used
        field.ensure([0, 0, 0], |_| None, ys(), &classes, 300);
        field.ensure([MAX_HELD_TILES as i32, 0, 0], |_| None, ys(), &classes, 301);
        assert_eq!(field.tiles.len(), MAX_HELD_TILES);
        assert!(field.holds([0, 0, 0]) && field.holds([MAX_HELD_TILES as i32, 0, 0]));
        assert!(!field.holds([1, 0, 0]), "the one used longest ago went");
    }

    #[test]
    fn a_hostile_view_neither_panics_nor_grows_without_bound() {
        let hostile = View { centre: ChunkKey([i32::MAX; 3]), radius: u16::MAX, rings: 255, budget_kbps: u32::MAX };
        let limits = Limits { radius: u16::MAX, rings: u8::MAX };
        let field = FarField::default();
        // the world's own bounds, and a wide one whose tiles all lie within reach
        let wide = Bounds { lo: [-(1 << 30), -64, -(1 << 30)], hi: [1 << 30, 192, 1 << 30] };
        for bounds in [BOUNDS, wide] {
            let mut i = FarInterest::new(hostile, limits, bounds);
            assert!(i.view.radius <= MAX_VIEW_RADIUS && i.view.rings <= vox_core::wire::MAX_VIEW_RINGS);
            assert!(i.wanted.len() <= MAX_WANTED_TILES);
            assert!(i.due(0.0, &field).len() <= MAX_WANTED_TILES);
            assert!(i.take_paced(1.0, 0.0, &mut FarField::default()).is_empty());
        }
    }

    #[test]
    fn a_view_that_only_changes_its_budget_changes_no_layout() {
        let mut i = FarInterest::new(view([0, 0, 0], 8, 2), LIMITS, BOUNDS);
        assert!(!i.set_view(View { budget_kbps: 500, ..view([0, 0, 0], 8, 2) }, LIMITS, BOUNDS));
        assert!(i.set_view(view([3, 0, 0], 8, 2), LIMITS, BOUNDS));
    }

    #[test]
    fn a_tile_sent_far_behind_the_view_is_forgotten() {
        let w = flat_world();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        assert_eq!(i.take_paced(10.0, 0.0, &mut field).len(), 1);
        // 3840 blocks off: past the 512-block span and two tiles more
        i.set_view(view([120, 0, 0], 8, 1), LIMITS, BOUNDS);
        assert!(!i.sent.contains_key(&[0, 0, 0]));
    }

    /// One tick of the world's far work with no chunks: touch what is held and wanted, then build
    /// one tile, as `stream_far` does.
    fn run_tick(field: &mut FarField, interests: &[&FarInterest]) {
        let tick = field.next_tick();
        for f in interests {
            f.touch_held(field, tick);
        }
        if let Some(key) = pick_build(interests, field, tick as usize, 0.0) {
            field.ensure(key, |_| None, ys(), &Classes::all_solid(), tick);
        }
    }

    #[test]
    fn a_steady_set_past_the_cap_is_never_rebuilt() {
        // 300 tiles wanted, 150 by each of two players: more than MAX_HELD_TILES
        let mut a = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        let mut b = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        a.wanted = (0..150).map(|n| Want { key: [n, 0, 0], depth: 9, dist: n as i64 }).collect();
        b.wanted = (0..150).map(|n| Want { key: [n, 0, 1], depth: 9, dist: n as i64 }).collect();
        let interests = [&a, &b];
        let mut field = FarField::default();
        // the first pass: one build a tick, so 300 ticks
        for _ in 0..300 {
            run_tick(&mut field, &interests);
        }
        assert_eq!(field.builds, 300, "the first pass builds each wanted tile once");
        assert_eq!(field.tiles.len(), 300, "past the old cap, none of them was dropped");
        for _ in 0..20 {
            run_tick(&mut field, &interests);
        }
        assert_eq!(field.builds, 300, "the steady state builds nothing");
        assert_eq!(field.tiles.len(), 300);
    }

    #[test]
    fn a_tile_used_in_this_tick_or_the_last_is_not_evicted() {
        let mut field = FarField::default();
        let classes = Classes::all_solid();
        for n in 0..MAX_HELD_TILES as i32 {
            field.ensure([n, 0, 0], |_| None, ys(), &classes, 10);
        }
        // all were used in tick 10, so the field grows past its cap rather than drop one
        field.ensure([1000, 0, 0], |_| None, ys(), &classes, 10);
        assert_eq!(field.tiles.len(), MAX_HELD_TILES + 1);
        // in tick 12 the tiles of tick 10 are stale, so one goes to make room
        field.ensure([1001, 0, 0], |_| None, ys(), &classes, 12);
        assert_eq!(field.tiles.len(), MAX_HELD_TILES + 1);
        assert!(field.holds([1001, 0, 0]));
    }

    #[test]
    fn touch_marks_a_held_tile_only() {
        let mut field = FarField::default();
        assert!(!field.touch([0, 0, 0], 5), "not held: nothing to touch");
        field.ensure([0, 0, 0], |_| None, ys(), &Classes::all_solid(), 1);
        assert!(field.touch([0, 0, 0], 5));
        assert_eq!(field.tiles[&[0, 0, 0]].last_used, 5);
    }

    #[test]
    fn a_failed_build_is_not_asked_for_again_for_a_minute() {
        let mut field = FarField::default();
        let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
        i.wanted = vec![
            Want { key: [0, 0, 0], depth: 9, dist: 0 },
            Want { key: [0, 1, 0], depth: 9, dist: 1 },
            Want { key: [5, 0, 0], depth: 9, dist: 5 },
        ];
        // the others in the column are made with it, and only those not held or backing off
        assert_eq!(column_mates(&[&i], &field, [0, 0, 0], 10.0), vec![[0, 1, 0]]);
        assert_eq!(pick_build(&[&i], &field, 0, 10.0), Some([0, 0, 0]));
        field.begin_build([0, 0, 0]);
        field.build_failed([0, 0, 0], 10.0);
        assert!(!field.is_pending([0, 0, 0]) && field.backed_off([0, 0, 0], 69.0));
        assert_ne!(pick_build(&[&i], &field, 0, 69.0), Some([0, 0, 0]));
        assert_eq!(pick_build(&[&i], &field, 0, 70.0), Some([0, 0, 0]));
    }

    #[test]
    fn a_planet_world_holds_its_cap_and_drops_the_farthest_first() {
        let mut field = FarField::default();
        for k in [[0, 0, 0], [1, 0, 0], [9, 0, 0]] {
            field.insert_built(k, Tile::new(k), 1);
        }
        let dists: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([1, 0, 0], 1), ([9, 0, 0], 9), ([2, 0, 0], 2)]);
        // a tile at distance 2 with room for two: the one at 9 goes, then the one at 1 is nearer, so the
        // build waits and nothing else goes
        let mut mates = Vec::new();
        assert!(!field.make_room_under(2, [2, 0, 0], &mut mates, &dists));
        assert!(field.holds([0, 0, 0]) && field.holds([1, 0, 0]) && !field.holds([9, 0, 0]));
        // a nearer tile (distance 0) may take the place of the one at 1
        let nearer: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([1, 0, 0], 1), ([3, 0, 0], 0)]);
        assert!(field.make_room_under(2, [3, 0, 0], &mut mates, &nearer));
        assert!(field.holds([0, 0, 0]) && !field.holds([1, 0, 0]));
        // mates that do not fit are taken off the end
        let mut mates = vec![[4, 0, 0], [5, 0, 0]];
        assert!(field.make_room_under(2, [3, 0, 0], &mut mates, &nearer));
        assert!(mates.is_empty());
    }

    #[test]
    fn builds_at_once_follow_the_machine() {
        assert_eq!(builds_for(1, None), 2, "a small container keeps two");
        assert_eq!(builds_for(4, None), 2);
        assert_eq!(builds_for(16, None), 8);
        assert_eq!(builds_for(128, None), 8);
        assert_eq!(builds_for(16, Some(3)), 3, "the environment wins");
        assert_eq!(builds_for(16, Some(0)), 1);
    }

    #[test]
    fn at_most_builds_at_once_run_in_the_process() {
        let held: Vec<BuildSlot> = (0..builds_at_once()).map(|_| BuildSlot::take().expect("a slot")).collect();
        assert!(BuildSlot::take().is_none(), "one more than the cap");
        drop(held);
        assert!(BuildSlot::take().is_some(), "given back when the builds end");
    }

    #[test]
    fn the_build_goes_to_the_nearest_missing_tile_and_ties_rotate() {
        let mut a = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        let mut b = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        a.wanted = vec![Want { key: [0, 0, 0], depth: 9, dist: 0 }, Want { key: [5, 0, 0], depth: 9, dist: 5 }];
        b.wanted = vec![Want { key: [0, 0, 1], depth: 9, dist: 0 }, Want { key: [3, 0, 0], depth: 9, dist: 3 }];
        let mut field = FarField::default();
        assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([0, 0, 0]), "a tie goes to the first from 0");
        assert_eq!(pick_build(&[&a, &b], &field, 1, 0.0), Some([0, 0, 1]), "and to the first from 1");
        field.ensure([0, 0, 0], |_| None, ys(), &Classes::all_solid(), 0);
        assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([0, 0, 1]));
        field.ensure([0, 0, 1], |_| None, ys(), &Classes::all_solid(), 0);
        assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([3, 0, 0]), "nearest across players");
        assert_eq!(pick_build(&[], &field, 0, 0.0), None);
    }

    #[test]
    fn a_slow_build_skips_the_next_tick() {
        let mut field = FarField::default();
        assert!(field.may_build());
        field.note_build(SLOW_BUILD + Duration::from_millis(1));
        assert!(!field.may_build(), "the tick after a slow build builds nothing");
        assert!(field.may_build());
        field.note_build(Duration::from_millis(3));
        assert!(field.may_build());
    }

    #[test]
    fn a_tile_an_edit_empties_is_sent_empty_once() {
        // a leaf is 2 blocks across and shows only when at least half its blocks are solid, so
        // fill a whole one (the cells 0..2 in each axis) and empty it again
        let leaf: Vec<Cell> = (0..2).flat_map(|x| (0..2).flat_map(move |y| (0..2).map(move |z| [x, y, z]))).collect();
        let mut w = World::new(BOUNDS, 4);
        let mut c = Chunk::default();
        for cell in &leaf {
            c.set(*cell, 1);
        }
        w.put_chunk(ChunkKey([0, 0, 0]), c);
        let classes = Classes::all_solid();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
        assert_eq!(i.take_paced(10.0, 0.0, &mut field).len(), 1, "the block is sent");
        for cell in &leaf {
            w.set(*cell, 0);
            field.edit(*cell, |c| w.get(c), &classes, 1.0);
        }
        assert!(field.is_empty_tile([0, 0, 0]), "premise: the edit emptied the tile");
        assert!(i.take_paced(10.0, 2.0, &mut field).is_empty(), "within the rebuild delay");
        let sent = i.take_paced(10.0, 4.0, &mut field);
        assert_eq!(sent.len(), 1, "the emptied tile is sent");
        assert_eq!(sent[0].0, [0, 0, 0]);
        assert!(Tile::decode([0, 0, 0], &sent[0].2, 4).unwrap().is_empty(), "as an empty tile");
        assert!(i.take_paced(10.0, 10.0, &mut field).is_empty(), "and not again");
    }

    #[test]
    fn an_empty_tile_never_sent_is_not_sent_when_it_changes() {
        // a tile that was never sent (air) and is edited while empty: nothing goes out
        let mut w = World::new(BOUNDS, 4);
        w.put_chunk(ChunkKey([0, 0, 0]), flat_chunk(ChunkKey([0, 0, 0])));
        let classes = Classes::all_solid();
        let mut field = FarField::default();
        build(&mut field, &w, [0, 0, 0], 0);
        build(&mut field, &w, [1, 0, 0], 0);
        // four rings: tile [1,0,0] is 1024 blocks off, which is level 4
        let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
        assert!(i.wanted.iter().any(|w| w.key == [1, 0, 0]), "premise: the air tile is wanted");
        // the first take counts the air as sent
        let first = i.take_paced(100.0, 0.0, &mut field);
        assert!(first.iter().all(|(k, _, _)| *k != [1, 0, 0]));
        // an edit into the air tile (a held tile) makes it non-empty, then empty again, later
        w.set([1024, 0, 0], 1);
        field.edit([1024, 0, 0], |c| w.get(c), &classes, 1.0);
        w.set([1024, 0, 0], 0);
        field.edit([1024, 0, 0], |c| w.get(c), &classes, 1.0);
        assert!(field.is_empty_tile([1, 0, 0]), "premise: back to air");
        assert!(i.take_paced(100.0, 10.0, &mut field).iter().all(|(k, _, _)| *k != [1, 0, 0]), "never sent, so not sent empty");
    }

    /// A shape variant counts as its base in a far tile (block-catalogue.md, section 7): a stair
    /// in a cube of planks makes the same tile as planks, and a cube of panes is a cube of glass
    /// (clear). The classes are the palette's, with its variants.
    #[test]
    fn a_variant_is_its_base_in_a_far_tile() {
        let blocks = include_str!("../../../data/blocks.json");
        let names = vox_core::palette_names_with(blocks, include_str!("../../../data/shapes.json")).unwrap();
        let classes = Classes::from_palette(&names, blocks).unwrap();
        let id = |n: &str| names.iter().position(|m| m == n).unwrap() as u16 + 1;
        let (planks, stairs, glass, pane) = (id("planks"), id("planks_stairs_n_bottom"), id("glass"), id("glass_pane"));
        // a 32 block cube of `block` at the tile's corner, with `one` in its middle
        let tile_of_cube = |block: u16, one: Option<u16>| {
            let mut w = World::new(BOUNDS, names.len() as u16);
            for x in 100..132 {
                for y in 0..32 {
                    for z in 100..132 {
                        w.set([x, y, z], block);
                    }
                }
            }
            if let Some(b) = one {
                w.set([115, 10, 115], b);
            }
            let mut field = FarField::default();
            field.ensure([0, 0, 0], |k| w.chunk(k), ys(), &classes, 1);
            field.tiles.remove(&[0, 0, 0]).unwrap().tile
        };
        let stair = tile_of_cube(planks, Some(stairs));
        assert_eq!(stair.lookup([115, 10, 115]), planks, "a stair reads as its planks");
        assert_eq!(stair.encode(9), tile_of_cube(planks, None).encode(9), "the same tile as planks");
        assert!(classes.is_clear(pane), "a pane stays clear");
        assert_eq!(tile_of_cube(pane, None).lookup([115, 10, 115]), glass, "a pane cube is glass in the far field");
        assert_eq!(tile_of_cube(pane, None).encode(9), tile_of_cube(glass, None).encode(9));
    }

    #[test]
    fn far_mood_a_charred_top_block_is_sent_as_version_2_at_level_3() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
        let mut field = FarField::default();
        assert!(field.ensure(key, |k| w.chunk(k), ys(), &classes, 1), "built, not held");
        field.build_mood(key, &w, ys(), &classes);
        let bytes = field.bytes(key, 9).unwrap();
        assert_eq!(bytes[0], 2);
        let tile = Tile::decode(key, &bytes, 4).unwrap();
        assert_eq!(tile.mood().len(), 1);
        assert_eq!(tile.mood().get(0), 3, "char 200 is level 3");
    }

    #[test]
    fn far_mood_a_block_built_over_the_char_leaves_the_layer_empty() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
        w.set([1, 1, 1], 1);
        let mut field = FarField::default();
        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        let bytes = field.bytes(key, 9).unwrap();
        assert_eq!(bytes[0], 1, "no layer: version 1");
        assert_eq!(bytes, Tile::build(key, |k| w.chunk(k), ys(), &classes).encode(9));
    }

    #[test]
    fn far_mood_two_charred_columns_of_one_patch_give_the_largest_level() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        w.set_state([1, 0, 1], Kind::Char, 50).unwrap();
        w.set_state([2, 0, 2], Kind::Char, 100).unwrap();
        // a third patch, one patch east, with char 255
        w.set_state([9, 0, 1], Kind::Char, 255).unwrap();
        let mut field = FarField::default();
        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        let tile = Tile::decode(key, &field.bytes(key, 9).unwrap(), 4).unwrap();
        assert_eq!(tile.mood().get(0), 2, "the largest of 50 (level 1) and 100 (level 2)");
        assert_eq!(tile.mood().get(1), 3);
        assert_eq!(tile.mood().len(), 2);
    }

    #[test]
    fn far_mood_a_tile_with_no_char_gives_the_bytes_it_gave_before() {
        let w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        let mut field = FarField::default();
        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        let plain = Tile::build(key, |k| w.chunk(k), ys(), &classes);
        for d in 1..=MAX_DEPTH {
            assert_eq!(field.bytes(key, d), Some(plain.encode(d)), "depth {d}");
        }
        assert_eq!(field.bytes(key, 9).unwrap()[0], 1);
    }

    #[test]
    fn far_mood_a_char_set_in_a_held_tile_changes_its_version_and_bytes_and_clearing_restores_them() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        let mut field = FarField::default();
        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        let before = field.bytes(key, 9).unwrap();
        let v0 = field.version(key).unwrap();

        w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
        field.note_mood([1, 0, 1]);
        field.flush_mood(&w, ys(), &classes, 5.0);
        assert_ne!(field.version(key), Some(v0), "a changed layer is a new version");
        assert_eq!(field.changed_at(key), Some(5.0), "and is due to be sent");
        let charred = field.bytes(key, 9).unwrap();
        assert_ne!(charred, before);
        assert_eq!(charred[0], 2);

        w.set_state([1, 0, 1], Kind::Char, 0).unwrap();
        field.note_mood([1, 0, 1]);
        field.flush_mood(&w, ys(), &classes, 6.0);
        assert_eq!(field.bytes(key, 9).unwrap(), before, "no layer again: the version 1 bytes of before");
    }

    #[test]
    fn far_mood_a_block_edit_that_removes_the_charred_block_drops_the_level() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
        let mut field = FarField::default();
        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        assert_eq!(field.bytes(key, 9).unwrap()[0], 2);
        let v0 = field.version(key).unwrap();

        // the ground under the char goes: the edit notes the patch itself (no `note_mood` here)
        w.set([1, 0, 1], 0);
        field.edit([1, 0, 1], |c| w.get(c), &classes, 2.0);
        field.flush_mood(&w, ys(), &classes, 2.0);
        assert_ne!(field.version(key), Some(v0));
        let tile = Tile::decode(key, &field.bytes(key, 9).unwrap(), 4).unwrap();
        assert!(tile.mood().is_empty(), "no solid top under the char: the level is gone");
    }

    #[test]
    fn far_mood_a_note_for_a_tile_not_held_is_ignored_and_no_note_changes_nothing() {
        let mut w = flat_world();
        let classes = Classes::all_solid();
        let key = [0, 0, 0];
        let mut field = FarField::default();

        // a char in a tile that is not held: noting it keeps nothing
        w.set_state([2048, 0, 0], Kind::Char, 200).unwrap();
        field.note_mood([2048, 0, 0]);
        assert!(field.mood_dirty.is_empty(), "a tile not held is not noted");

        field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
        field.build_mood(key, &w, ys(), &classes);
        let v0 = field.version(key).unwrap();
        // a char set without a note is not seen by the flush
        w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
        field.flush_mood(&w, ys(), &classes, 1.0);
        assert_eq!(field.version(key), Some(v0), "no note means no change");
        assert_eq!(field.changed_at(key), None);
    }
}

/// The host's far-tile cache: a tile made once is served to the worlds that share it, an edit under
/// a tile keeps it out of the cache, and the least recently used entries go past the cap.
#[cfg(test)]
mod cache_tests {
    use super::*;
    use std::cell::Cell;

    const SIZE: [i32; 2] = [4, 2];
    /// tile [2,0,0] holds chunks x 64..96 (blocks 2048..3072) and so the chunk [64,0,0]
    const TILE: TileKey = [2, 0, 0];
    const AT: ChunkKey = ChunkKey([64, 0, 0]);
    /// the identity and the world's tile on the planet (`at`) the tests key by
    const ID: u128 = 1;
    const FRAME: [i32; 2] = [0, 0];

    /// A chunk of ground at y = 0, as `flat_chunk` makes it in the field's tests.
    fn ground() -> Chunk {
        let mut c = Chunk::default();
        let o = AT.origin();
        for x in 0..CHUNK {
            for z in 0..CHUNK {
                c.set([o[0] + x, 0, o[2] + z], 1);
            }
        }
        c
    }

    /// The encodings of tile `key` with `chunk` at [`AT`] (air where there is none).
    fn made(key: TileKey, chunk: Option<&Chunk>) -> Encodings {
        let tile = Tile::build(key, |k| chunk.filter(|_| k == AT), -2..=5, &Classes::all_solid());
        encode_tile(&tile)
    }

    /// What a world does for one far tile: asks the cache under `key` (None when an edit lies under
    /// the tile), and on a miss builds it and stores it under `key`. `builds` counts the builds.
    fn ask(cache: &FarCache, key: Option<CacheKey>, builds: &Cell<u32>, chunk: Option<&Chunk>) -> Encodings {
        if let Some(k) = &key
            && let Some(hit) = cache.get(k)
        {
            return (*hit).clone();
        }
        builds.set(builds.get() + 1);
        let made = made(TILE, chunk);
        if let Some(k) = key {
            cache.put(k, made.clone());
        }
        made
    }

    fn sized(bytes: usize) -> Encodings {
        Encodings { empty: false, depths: vec![vec![0; bytes]] }
    }

    #[test]
    fn two_worlds_sharing_the_host_cache_build_a_tile_once_per_key() {
        let cache = FarCache::host();
        let other = cache.clone();
        assert!(cache.same_as(&other), "the two worlds hold one cache");
        let c = ground();
        let builds = Cell::new(0);
        let key = |seed| CacheKey::new(seed, SIZE, ID, FRAME, TILE, []);

        let first = ask(&cache, key(7), &builds, Some(&c));
        let second = ask(&other, key(7), &builds, Some(&c));
        assert_eq!(builds.get(), 1, "the second world is served from the cache");
        assert_eq!(first.depths, second.depths);

        ask(&cache, key(8), &builds, Some(&c));
        assert_eq!(builds.get(), 2, "another planet's seed is another entry");
        ask(&cache, CacheKey::new(7, SIZE, ID, FRAME, [2, 0, 1], []), &builds, Some(&c));
        assert_eq!(builds.get(), 3, "another tile of the same planet is another entry");
    }

    #[test]
    fn the_least_recently_used_entry_goes_first_past_the_cap() {
        let cache = FarCache::new(250);
        let key = |t: i32| CacheKey::new(1, SIZE, ID, FRAME, [t, 0, 0], []).unwrap();
        cache.put(key(0), sized(100));
        cache.put(key(1), sized(100));
        assert!(cache.get(&key(0)).is_some(), "0 is used now, so 1 is the oldest");
        cache.put(key(2), sized(100));
        assert_eq!(cache.bytes(), 200, "300 would pass the cap: one entry went");
        assert!(cache.get(&key(1)).is_none(), "1 was evicted");
        assert!(cache.get(&key(0)).is_some() && cache.get(&key(2)).is_some());

        cache.put(key(3), sized(251));
        assert!(cache.get(&key(3)).is_none(), "an entry past the whole cap is not held");
        assert_eq!(cache.bytes(), 200);
    }

    #[test]
    fn an_edit_under_a_tile_keeps_it_out_of_the_cache() {
        assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [AT]).is_none(), "a chunk inside the tile");
        assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [ChunkKey([96, 0, 0])]).is_some(), "the next tile's chunk is not under it");
        assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [ChunkKey([63, 0, 0])]).is_some(), "the chunk before it is not under it");

        let cache = FarCache::host();
        let builds = Cell::new(0);
        let pure = CacheKey::new(7, SIZE, ID, FRAME, TILE, []).unwrap();
        let ground_only = ask(&cache, Some(pure.clone()), &builds, Some(&ground()));
        assert_eq!(builds.get(), 1);

        // the same tile with an edit in it: its world builds its own, and the cache is not read or written
        // a whole layer, so the edit shows at every depth (one voxel can vanish in the coarser encodings)
        let mut edited = ground();
        let o = AT.origin();
        for x in 0..CHUNK {
            for z in 0..CHUNK {
                edited.set([o[0] + x, 3, o[2] + z], 2);
            }
        }
        let own = ask(&cache, CacheKey::new(7, SIZE, ID, FRAME, TILE, [AT]), &builds, Some(&edited));
        assert_eq!(builds.get(), 2, "the edited tile was built, not served");
        assert_ne!(own.depths, ground_only.depths, "it carries the edit");
        let still = cache.get(&pure).expect("the pure entry is still held");
        assert_eq!(still.depths, ground_only.depths, "the edit did not replace it");
    }

    #[test]
    fn a_tile_is_keyed_by_its_planet_tile_not_by_its_own_key() {
        // the same tile key [0,0,0] seen from worlds on other tiles: other ground, so another key
        let seen = |frame: [i32; 2]| CacheKey::new(7, SIZE, ID, frame, [0, 0, 0], []).unwrap();
        assert_ne!(seen([0, 0]), seen([1, 0]), "a world one planet tile east has other ground");
        assert_ne!(seen([0, 0]), seen([0, 1]), "a world one row south has other ground");
        assert_eq!(seen([0, 0]), seen([SIZE[0], 0]), "a lap of the map east is the same ground");
        // the same planet tile, reached from two worlds' frames, is one key
        assert_eq!(seen([1, 0]), CacheKey::new(7, SIZE, ID, FRAME, [1, 0, 0], []).unwrap());
        assert_eq!(seen([1, 0]), CacheKey::new(7, SIZE, ID, [2, 0], [-1, 0, 0], []).unwrap());
    }

    #[test]
    fn the_identity_changes_with_the_planet_its_places_its_palette_and_its_classes() {
        use vox_core::planet::{Params, PlaceShape, Planet};
        let planet = Planet::new(7, SIZE, Params::default()).unwrap();
        let mut taller = Params::default();
        taller.mountain_m += 1;
        let taller = Planet::new(7, SIZE, taller).unwrap();
        let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
        let names: Vec<String> = vec!["stone".into(), "dirt".into()];
        let level = std::sync::Arc::new(vox_format::level::Level::from_json(r#"{"name": "a place", "boxes": []}"#, &names).unwrap());
        let shape = PlaceShape {
            name: "hut".into(),
            tile: [0, 0],
            at: [0, 0, 0],
            lo: [0, 0],
            hi: [8, 8],
            floor: 0,
            blend: 0,
            biome: "meadow".into(),
        };
        let solid = Classes::all_solid();
        let base = identity(&planet, bounds, &[], &names, &solid);
        assert_eq!(base, identity(&planet, bounds, &[], &names, &solid), "the same config has the same identity");
        assert_ne!(base, identity(&taller, bounds, &[], &names, &solid), "other params: other ground");
        let shorter = Bounds { hi: [1 << 20, 2048, 1 << 20], ..bounds };
        assert_ne!(base, identity(&planet, shorter, &[], &names, &solid), "other heights: other chunks");
        assert_ne!(base, identity(&planet, bounds, &[(shape, level)], &names, &solid), "a place laid over the ground");
        assert_ne!(base, identity(&planet, bounds, &[], &["stone".to_string()], &solid), "another palette");
        assert_ne!(base, identity(&planet, bounds, &[], &names, &Classes::new(vec![true])), "other classes");
    }

    #[test]
    fn the_identity_changes_with_the_landform_switch_and_the_legacy_tiles() {
        use vox_core::planet::{Params, Planet};
        let names: Vec<String> = vec!["stone".into(), "dirt".into()];
        let solid = Classes::all_solid();
        let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
        let make = |params: Params| Planet::new(7, SIZE, params).unwrap();
        // the landform switch is on by default (pgn.24), so the base is the switch off
        let flat = Params { landform_permille: 0, ..Params::default() };
        let base = identity(&make(flat), bounds, &[], &names, &solid);
        assert_ne!(base, identity(&make(Params::default()), bounds, &[], &names, &solid), "the landform switch: other ground");
        // against the same switches, so only the legacy list differs
        let legacy = Params { legacy: vec![[0, 0]], ..Params::default() };
        assert_ne!(identity(&make(Params::default()), bounds, &[], &names, &solid), identity(&make(legacy), bounds, &[], &names, &solid), "a legacy tile: other ground");
    }
}
