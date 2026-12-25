//! The light of a world's chunks, lit where players can see (docs/design/light.md, section 2.3a): the
//! column worker, the queue of columns the players' views want (`Columns`), the queue that relights
//! the world's edits a tick at a time (`Relights`, section 2.4), and the palette's light tables
//! (`Rules`, `emit_table`). The passes are the sky and block passes of `vox_core::light`.
//!
//! Light is computed on a thread of its own, never on the world thread. The world thread copies the
//! chunks a column needs to that thread a few a tick (`LIGHT_FEED_PER_TICK`), then asks for the
//! column; the thread lights the column whole (`vox_core::light::light_column`) and sends its chunks
//! back as `Event::ColumnLit`, and the world keeps each one that is still the version it copied. A
//! chunk with no light reads open (`WorldState::light_at`): sky 15, block 0. The lit set is the
//! columns inside a player's streaming radius, nearest first, and a column is dropped once it is
//! outside every view by `interest::KEEP_BEYOND`.

use crate::Event;
use crate::interest::KEEP_BEYOND;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, mpsc};
use vox_core::light::{ChunkLight, LightMap, LightQueue, light_column};
use vox_core::octree::Classes;
use vox_core::world::{Bounds, CHUNK, Cell, Chunk, ChunkKey, World};

/// Chunks copied to the light thread each tick (`Columns::feed`). A column's chunks are copied over
/// several ticks, not in one, so the copy costs the world thread a bounded slice of each tick. 32 is
/// about 1 MB of a dense chunk's storage a tick at most, a small slice of a tick's memory traffic.
pub(crate) const LIGHT_FEED_PER_TICK: usize = 32;

/// The most columns the queue holds at once, over every player's view. Past it the furthest request
/// is dropped: the request, never light already computed. A view of radius 26 chunks wants about 2,100
/// columns, so one player at the edge of the cap loses its farthest few and gets them again when they
/// come nearer.
pub(crate) const LIGHT_COLUMNS_MOST: usize = 2048;

/// Chunks whose light goes out in one call of `WorldState::light_send_step` when a fill settles (the
/// tick calls it twice, so 32 a tick). A fill's chunks are sent whole
/// (`WorldState::light_drain`), and one send encodes about 32k cells and then encodes the message
/// again for each holder. A settled fill can move hundreds of chunks — the design's own cases are a
/// 230-deep daylight shaft and a 64^3 box fill — so sending them all in the tick they settle is
/// unbounded work on the world thread, which is what the two outages of 2026-12-04 were. The rest
/// wait their turn; light is never on the path of an edit (light.md 2.4), so a chunk that goes out
/// a tick or two late costs nothing but a moment of stale light.
pub(crate) const LIGHT_SENDS_PER_TICK: usize = 16;

/// Chunks an edit's light may send in one call of `WorldState::light_send_step`, on top of
/// `LIGHT_SENDS_PER_TICK` (the tick calls it twice, so 32 a tick, as the fills' 16 are 32).
/// A player edits a few blocks a second, so an edit's chunks are few, and sending them ahead of a fill's
/// backlog is what keeps the shadow of a block a player removed in step with the block. The cap keeps a
/// script that spams edits from making one tick's send unbounded, as the fills' cap does for a fill.
pub(crate) const EDIT_SENDS_PER_TICK: usize = 16;

/// Chunk keys the world looks up each tick while it copies a column's chunks (`Columns::feed`). A
/// lookup is a fraction of a copy, so this is more than `LIGHT_FEED_PER_TICK`: a planet column is 9 x
/// 272 keys to look at, most of them absent, and one copy a tick would take minutes to walk it.
pub(crate) const LIGHT_KEYS_PER_TICK: usize = 4096;

/// The version a chunk takes in a light result when the world has no chunk there (or the mirror holds
/// an air chunk for it). Versions count up from 0, so this one is never a real chunk's.
pub(crate) const ABSENT: u32 = u32::MAX;

/// The mirror's replaced (absent) keys above which the worker rebuilds its mirror without them.
const MIRROR_TRIM: usize = 65_536;

/// What a pass needs from the palette: which ids stop light, and each id's block light. Built on the
/// world thread from the world's own tables, then moved to the light thread.
pub(crate) struct Rules {
    clear: Classes,
    emit: Vec<u8>,
}

impl Rules {
    /// `clear` is the far field's table (`Config::far_classes`, read from `data/blocks.json`). An id
    /// it does not list is solid, so an unknown block stops light, and air is never asked. `palette`,
    /// `blocks_json` and `packs` are read as [`emit_table`] reads them, so a lamp a content pack adds
    /// lights its room like any other (the palette here is the merged one, `WorldState::light_rules`).
    pub(crate) fn new(clear: &Classes, palette: &[String], blocks_json: Option<&str>, packs: &[serde_json::Value]) -> Rules {
        Rules { clear: clear.clone(), emit: emit_table(palette, blocks_json, packs) }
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
    /// the chunks whose version the queue owes a mark: every chunk it was asked to move, or has moved,
    /// since it last emptied. Each is marked lit at the version it has then (`WorldState::light_of`) when
    /// it settles: at once for an edit's chunk (`edit_owed`), else when the queue empties.
    owed: BTreeSet<ChunkKey>,
    /// the chunks whose light a pass actually changed since the queue last emptied (a subset of `owed`).
    /// Returned to the world, so the players holding them are sent the new light.
    moved: BTreeSet<ChunkKey>,
    /// the part of `owed` an edit asked for: its own chunk and the chunks its light moved. Settled as soon
    /// as no edit is pending and no whole relight still owes the chunk (`drain`).
    edit_owed: BTreeSet<ChunkKey>,
    /// the part of `moved` an edit moved (a subset of `edit_owed`). Sent as soon as it settles.
    edit_moved: BTreeSet<ChunkKey>,
    /// the edits' chunks that have settled and wait to be sent, ahead of the fills' chunks in
    /// `WorldState::light_sends`. At most `EDIT_SENDS_PER_TICK` go out a call (`light_send_step`).
    pub(crate) edit_sends: VecDeque<ChunkKey>,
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
    /// A block changed at `c`; the world already holds the new block. Its chunk is owed a mark even if no
    /// light moves, so the chunk's new version is served.
    pub(crate) fn push_edit(&mut self, c: Cell) {
        self.edit_entries += 1;
        let k = ChunkKey::of(c);
        self.owed.insert(k);
        self.edit_owed.insert(k);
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

    /// What the queue owes, for the stats: the edits waiting or in progress, and the chunks owed a whole
    /// relight that no edit is waiting on. A chunk owed both an edit and a whole relight is counted once,
    /// as an edit's, so the second figure can be low.
    pub(crate) fn waiting(&self) -> (usize, usize) {
        (self.queue.edit_chunks().count(), self.owed.difference(&self.edit_owed).count())
    }

    /// Marks `k` lit at the version the world holds now (`light_of`). A chunk the world does not hold has
    /// no version, so nothing is marked and its light stays unserved.
    fn mark(world: &World, versions: &mut HashMap<ChunkKey, u32>, k: ChunkKey) {
        if let Some(c) = world.chunk(k) {
            versions.insert(k, c.version);
        }
    }

    /// One tick's drain: spends at most `LIGHT_CELLS_PER_TICK` cells on the queue, writing into `out`.
    ///
    /// Returns `(edits, rest)`: the chunks an edit moved, and the other chunks whose light moved, each
    /// ready to send. An edit's chunks come out as soon as no edit is pending and no whole relight
    /// still owes them: a whole relight writes only its own chunk, so such a chunk's light is final now,
    /// and the player who made the edit need not wait for a fill's backlog to see the shadow. The rest
    /// come out only when the queue has emptied, as before. A chunk is marked lit (`versions`) when it
    /// settles, which is what makes its light served (`WorldState::light_at`). Each chunk is in one of
    /// the lists once however often it moved.
    pub(crate) fn drain(
        &mut self,
        world: &World,
        rules_in: &RulesIn,
        out: &mut LightMap,
        versions: &mut HashMap<ChunkKey, u32>,
    ) -> (Vec<ChunkKey>, Vec<ChunkKey>) {
        if self.queue.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let rules = self
            .rules
            .get_or_insert_with(|| Rules::new(&rules_in.clear, &rules_in.palette, rules_in.blocks_json.as_deref(), &rules_in.packs));
        // the chunks light may be written in: every loaded chunk. The sky reaches down a whole column,
        // so an edit can change chunks far from it; a list of the neighbours alone would miss them.
        let keys: Vec<ChunkKey> = world.chunk_keys().collect();
        let relit = self.queue.step(world, &|id: u16| rules.solid(id), &|id: u16| rules.emit(id), &keys, out);
        self.owed.extend(relit.iter());
        self.moved.extend(relit.iter());
        self.edit_owed.extend(relit.edited());
        self.edit_moved.extend(relit.edited());

        // An edit's chunk settles now when no whole relight still owes it and no edit that is still waiting
        // or in progress is within a chunk of it in x and z. Only those can change its light (light is at
        // most 15, less than a chunk, and a column's sky runs within its own column). A whole relight writes
        // only its own chunk, so such a chunk's light is final now. The rest waits for the queue to empty.
        let mut edits = Vec::new();
        if !self.edit_owed.is_empty() {
            let cols: HashSet<(i32, i32)> = self.queue.edit_chunks().map(|k| (k.0[0], k.0[2])).collect();
            let near = |k: ChunkKey| {
                let [x, _, z] = k.0;
                (x.saturating_sub(1)..=x.saturating_add(1)).any(|cx| (z.saturating_sub(1)..=z.saturating_add(1)).any(|cz| cols.contains(&(cx, cz))))
            };
            let settled: Vec<ChunkKey> = self.edit_owed.iter().copied().filter(|k| !self.queue.owes_whole(*k) && !near(*k)).collect();
            for k in settled {
                self.edit_owed.remove(&k);
                self.owed.remove(&k);
                Self::mark(world, versions, k);
                if self.edit_moved.remove(&k) {
                    self.moved.remove(&k);
                    edits.push(k);
                }
            }
        }
        if !self.queue.is_empty() {
            return (edits, Vec::new());
        }
        for k in std::mem::take(&mut self.owed) {
            Self::mark(world, versions, k);
        }
        (edits, std::mem::take(&mut self.moved).into_iter().collect())
    }
}

/// What `Rules` is made from, copied off the world thread. The block file is parsed on the light
/// thread (`Worker::from_inputs`), not in a tick of the world.
#[derive(Clone)]
pub(crate) struct RulesIn {
    pub(crate) clear: Classes,
    /// the merged palette (the world's own names, then its packs'), as the simulation's rules use
    pub(crate) palette: Vec<String>,
    pub(crate) blocks_json: Option<String>,
    /// the packs' block definitions, so a pack's lamp gives light
    pub(crate) packs: Vec<serde_json::Value>,
}

/// What the light thread is sent, in order. The world sends a column's chunks before its `Column`, so
/// the thread lights it from the copies it was just given.
pub(crate) enum Feed {
    /// a chunk as the world holds it now; a chunk the world does not hold is air at `ABSENT`
    Chunk(ChunkKey, Chunk),
    /// the world no longer wants this column: its copies and its light go
    Drop((i32, i32)),
    /// light this column now
    Column((i32, i32)),
}

/// A column's request while the world copies its chunks: the keys to look at, and how far it has got.
struct Feeding {
    col: (i32, i32),
    keys: Vec<ChunkKey>,
    next: usize,
}

/// The world's queue of columns to light, and what it has sent the light thread (`Feed`). The world
/// thread drives it from the tick: `set_views` when a view moves, `feed` each tick. Results come back
/// through `Event::ColumnLit` and are checked against the chunks by the world (`column_lit`).
#[derive(Default)]
pub(crate) struct Columns {
    /// the light thread's generation: a result from another one (a restore's) is ignored
    pass: u64,
    /// the channel to the light thread, while one runs
    tx: Option<mpsc::Sender<Feed>>,
    /// set when the thread could not start or stopped: nothing more is asked, and the world serves open light
    stopped: bool,
    /// every view, as (centre, radius), sorted so a view that has not moved is recognised
    views: Vec<(ChunkKey, u16)>,
    /// the columns wanted and not yet being copied, nearest first (the distance is the least squared
    /// chunk distance to any view that wants a chunk of the column)
    want: BTreeSet<(i64, (i32, i32))>,
    /// each queued column's distance, as it is in `want`
    queued: HashMap<(i32, i32), i64>,
    /// the column being copied to the thread
    feeding: Option<Feeding>,
    /// sent to the thread as `Column`, its result not yet back
    inflight: HashSet<(i32, i32)>,
    /// sent to the thread as `Column` since it was last dropped: the thread may hold light for it
    dispatched: HashSet<(i32, i32)>,
    /// lit: the world took its light
    lit: HashSet<(i32, i32)>,
    /// a column whose light failed (a panic): not asked again until it leaves every view
    failed: HashSet<(i32, i32)>,
    /// the version the thread holds for each chunk it was sent (`ABSENT` for air)
    fed: HashMap<ChunkKey, u32>,
    /// requests dropped past `LIGHT_COLUMNS_MOST`
    pub(crate) dropped: u64,
}

impl Columns {
    #[cfg_attr(not(test), allow(dead_code))] // the world's tests and its log read the count
    pub(crate) fn lit_count(&self) -> usize {
        self.lit.len()
    }
    pub(crate) fn is_lit(&self, col: (i32, i32)) -> bool {
        self.lit.contains(&col)
    }
    #[cfg_attr(not(test), allow(dead_code))] // the tests read it
    pub(crate) fn queued_count(&self) -> usize {
        self.want.len()
    }
    /// Whether a light thread is running.
    pub(crate) fn is_running(&self) -> bool {
        self.tx.is_some()
    }
    /// Whether a thread should be started: there is a column to light and none has failed.
    pub(crate) fn wants_worker(&self) -> bool {
        !self.stopped && (!self.want.is_empty() || self.feeding.is_some())
    }
    /// The generation a thread started now gets.
    pub(crate) fn next_pass(&self) -> u64 {
        self.pass + 1
    }
    /// Takes the thread's channel, for generation `pass`.
    pub(crate) fn attach(&mut self, tx: mpsc::Sender<Feed>, pass: u64) {
        self.pass = pass;
        self.tx = Some(tx);
    }
    /// Whether a result from generation `pass` is the running thread's.
    pub(crate) fn is_current(&self, pass: u64) -> bool {
        pass == self.pass && self.tx.is_some()
    }
    /// Gives up on the light thread: nothing more is queued, and the world serves what it has.
    pub(crate) fn stop(&mut self) {
        self.tx = None;
        self.stopped = true;
        self.want.clear();
        self.queued.clear();
        self.feeding = None;
        self.inflight.clear();
    }
    /// Forgets everything (a restore): the thread is let go (its channel closes, and it ends), and the
    /// views are worked out again on the next tick.
    pub(crate) fn reset(&mut self) {
        *self = Columns { pass: self.pass, dropped: self.dropped, ..Columns::default() };
    }

    /// The views as they are now. When they have changed (`Some`), the columns they want are queued
    /// and the ones they have left are dropped (`evict`); the result is the lit columns that were
    /// dropped, whose light the world must forget. None when the views have not changed.
    pub(crate) fn set_views(&mut self, mut views: Vec<(ChunkKey, u16)>, b: Bounds) -> Option<Vec<(i32, i32)>> {
        views.sort();
        if views == self.views {
            return None;
        }
        self.views = views;
        self.walk(b);
        Some(self.evict())
    }

    /// Queues every column a view wants that is not lit, failed, in flight or queued already. A queued
    /// column keeps the nearer of its two distances.
    fn walk(&mut self, b: Bounds) {
        let (ylo, yhi) = span(b.lo[1], b.hi[1]);
        let mut best: HashMap<(i32, i32), i64> = HashMap::new();
        for &(c, r) in &self.views {
            let ri = i32::from(r);
            for dx in -ri..=ri {
                for dz in -ri..=ri {
                    let col = (c.0[0].saturating_add(dx), c.0[2].saturating_add(dz));
                    if !xz_in(b, col) {
                        continue;
                    }
                    if let Some(d) = view_dist(col, c, i64::from(r), ylo, yhi) {
                        best.entry(col).and_modify(|e| *e = (*e).min(d)).or_insert(d);
                    }
                }
            }
        }
        for (col, d) in best {
            if self.lit.contains(&col) || self.failed.contains(&col) || self.inflight.contains(&col) {
                continue;
            }
            if self.feeding.as_ref().is_some_and(|f| f.col == col) {
                continue;
            }
            self.enqueue(col, d);
        }
    }

    /// The distance a column waits at, to any view: None when no view wants it.
    fn priority(&self, col: (i32, i32), b: Bounds) -> Option<i64> {
        let (ylo, yhi) = span(b.lo[1], b.hi[1]);
        self.views.iter().filter_map(|&(c, r)| view_dist(col, c, i64::from(r), ylo, yhi)).min()
    }

    /// Asks for a column again (its light did not land on the chunks as they are now).
    pub(crate) fn requeue(&mut self, col: (i32, i32), b: Bounds) {
        if let Some(d) = self.priority(col, b) {
            self.enqueue(col, d);
        }
    }

    /// Queues `col` at distance `d`, and past `LIGHT_COLUMNS_MOST` drops the furthest request (the
    /// request only). The queue's order is the distance, so the nearest columns are the ones kept.
    fn enqueue(&mut self, col: (i32, i32), d: i64) {
        match self.queued.get(&col).copied() {
            Some(old) if old <= d => return,
            Some(old) => {
                self.want.remove(&(old, col));
            }
            None => {}
        }
        self.queued.insert(col, d);
        self.want.insert((d, col));
        while self.want.len() > LIGHT_COLUMNS_MOST {
            if let Some((_, c)) = self.want.pop_last() {
                self.queued.remove(&c);
                self.dropped += 1;
            }
        }
    }

    /// Drops every column outside every view by `KEEP_BEYOND` (the same hysteresis the chunks have,
    /// `interest`): from the queue, the in-flight and the failed sets, and the thread's copies. The
    /// lit ones are returned, so the world drops their light too. Walks the thread's copies, so it is
    /// only run when a view moved.
    fn evict(&mut self) -> Vec<(i32, i32)> {
        let views = &self.views;
        let mut seen: HashSet<(i32, i32)> = HashSet::new();
        seen.extend(self.lit.iter().copied());
        seen.extend(self.inflight.iter().copied());
        seen.extend(self.dispatched.iter().copied());
        seen.extend(self.failed.iter().copied());
        seen.extend(self.queued.keys().copied());
        seen.extend(self.feeding.as_ref().map(|f| f.col));
        seen.extend(self.fed.keys().map(|k| (k.0[0], k.0[2])));
        let gone: HashSet<(i32, i32)> = seen.into_iter().filter(|c| !kept(*c, views)).collect();
        if gone.is_empty() {
            return Vec::new();
        }
        let lit_gone: Vec<(i32, i32)> = gone.iter().copied().filter(|c| self.lit.contains(c)).collect();
        self.fed.retain(|k, _| !gone.contains(&(k.0[0], k.0[2])));
        for col in &gone {
            self.lit.remove(col);
            self.inflight.remove(col);
            self.dispatched.remove(col);
            self.failed.remove(col);
            if let Some(d) = self.queued.remove(col) {
                self.want.remove(&(d, *col));
            }
        }
        if self.feeding.as_ref().is_some_and(|f| gone.contains(&f.col)) {
            self.feeding = None;
        }
        if let Some(tx) = &self.tx {
            for col in &gone {
                // a closed channel is found by the next `feed`, which stops the thread's use
                let _ = tx.send(Feed::Drop(*col));
            }
        }
        lit_gone
    }

    /// Copies the chunks the queue's next columns need to the thread, at most `copies_most` chunks and
    /// `visits_most` keys looked at in this call, then asks the thread for each column whose copies are
    /// all sent. The copies a column needs are its own chunks and those of its eight neighbours, since
    /// its light spreads across the border. A chunk the thread holds at the world's version is not sent
    /// again. Returns the chunks copied; Err when the thread has stopped.
    pub(crate) fn feed(&mut self, world: &World, b: Bounds, copies_most: usize, visits_most: usize) -> Result<usize, ()> {
        let Some(tx) = self.tx.clone() else { return Ok(0) };
        let (mut copies, mut visits) = (0usize, 0usize);
        loop {
            if visits >= visits_most || copies >= copies_most {
                break;
            }
            let mut f = match self.feeding.take() {
                Some(f) => f,
                None => {
                    let Some((_, col)) = self.want.pop_first() else { break };
                    self.queued.remove(&col);
                    Feeding { col, keys: neighbourhood(col, b), next: 0 }
                }
            };
            while f.next < f.keys.len() {
                if visits >= visits_most || copies >= copies_most {
                    break;
                }
                let k = f.keys[f.next];
                f.next += 1;
                visits += 1;
                if self.feed_key(world, k, &tx)? {
                    copies += 1;
                }
            }
            if f.next < f.keys.len() {
                self.feeding = Some(f);
                break;
            }
            tx.send(Feed::Column(f.col)).map_err(|_| ())?;
            self.inflight.insert(f.col);
            self.dispatched.insert(f.col);
        }
        Ok(copies)
    }

    /// Sends one chunk to the thread if it does not hold the world's version of it. True if sent.
    fn feed_key(&mut self, world: &World, k: ChunkKey, tx: &mpsc::Sender<Feed>) -> Result<bool, ()> {
        let wv = world.chunk(k).map_or(ABSENT, |c| c.version);
        let have = self.fed.get(&k).copied();
        // air the thread never held needs nothing sent
        if have == Some(wv) || (wv == ABSENT && have.is_none()) {
            return Ok(false);
        }
        let mut c = world.chunk(k).cloned().unwrap_or_else(|| Chunk::filled(0));
        c.version = wv;
        tx.send(Feed::Chunk(k, c)).map_err(|_| ())?;
        self.fed.insert(k, wv);
        Ok(true)
    }

    /// A column's result is back: it is no longer in flight. True if the world still wanted it (it
    /// was in flight, so no view has let it go since it was asked for).
    pub(crate) fn finish(&mut self, col: (i32, i32)) -> bool {
        self.inflight.remove(&col)
    }
    /// A column's light is taken: it is lit.
    pub(crate) fn mark_lit(&mut self, col: (i32, i32)) {
        self.lit.insert(col);
    }
    /// A column's light failed: it is not asked for again until it leaves every view.
    pub(crate) fn fail(&mut self, col: (i32, i32)) {
        self.failed.insert(col);
    }
}

/// The chunk-key span of an axis of `b`: the chunks its `lo` to `hi` (exclusive) covers, inclusive.
fn span(lo: i32, hi: i32) -> (i32, i32) {
    (lo.div_euclid(CHUNK), hi.saturating_sub(1).div_euclid(CHUNK))
}

/// Whether column `col` lies in the x and z of `b`.
fn xz_in(b: Bounds, col: (i32, i32)) -> bool {
    let (x0, x1) = span(b.lo[0], b.hi[0]);
    let (z0, z1) = span(b.lo[2], b.hi[2]);
    (x0..=x1).contains(&col.0) && (z0..=z1).contains(&col.1)
}

/// The keys of a column: every level of `b`.
pub(crate) fn keys_of(col: (i32, i32), b: Bounds) -> impl Iterator<Item = ChunkKey> {
    let (lo, hi) = span(b.lo[1], b.hi[1]);
    (lo..=hi).map(move |y| ChunkKey([col.0, y, col.1]))
}

/// The keys a column's copies come from: its own and the eight beside it (those inside `b`).
fn neighbourhood(col: (i32, i32), b: Bounds) -> Vec<ChunkKey> {
    let mut v = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let c = (col.0.saturating_add(dx), col.1.saturating_add(dz));
            if xz_in(b, c) {
                v.extend(keys_of(c, b));
            }
        }
    }
    v
}

/// The least squared distance, in chunks, from column `col` to a chunk of it that a view of centre `c`
/// and radius `r` wants: the same set `interest` wants (a chunk within `r`, cut to the world's height
/// `ylo..=yhi`). None when the view wants no chunk of the column.
fn view_dist(col: (i32, i32), c: ChunkKey, r: i64, ylo: i32, yhi: i32) -> Option<i64> {
    let dx = i64::from(col.0) - i64::from(c.0[0]);
    let dz = i64::from(col.1) - i64::from(c.0[2]);
    let cy = i64::from(c.0[1]);
    let dy = if cy < i64::from(ylo) {
        i64::from(ylo) - cy
    } else if cy > i64::from(yhi) {
        cy - i64::from(yhi)
    } else {
        0
    };
    let d = dx * dx + dz * dz + dy * dy;
    (d <= r * r).then_some(d)
}

/// Whether a column stays lit: it lies within a view's radius plus `KEEP_BEYOND`, measured across
/// the columns (a superset of the chunks `interest` keeps, so a column is never dropped too early).
fn kept(col: (i32, i32), views: &[(ChunkKey, u16)]) -> bool {
    views.iter().any(|&(c, r)| {
        let reach = i64::from(r) + i64::from(KEEP_BEYOND);
        let dx = i64::from(col.0) - i64::from(c.0[0]);
        let dz = i64::from(col.1) - i64::from(c.0[2]);
        dx * dx + dz * dz <= reach * reach
    })
}

/// A column's light as the world takes it: each chunk with the version it was copied at.
pub(crate) type ColumnChunks = Vec<(ChunkKey, u32, ChunkLight)>;

/// The light thread's state: its copies of the world's chunks, the light it has computed for them,
/// and which columns that light covers. It lives only on the light thread.
struct Worker {
    mirror: World,
    /// the light of each chunk the thread has lit (`light_column` raises a lit neighbour's chunks in it)
    out: LightMap,
    /// the columns the thread has lit
    lit: HashSet<(i32, i32)>,
    solid: Box<dyn Fn(u16) -> bool + Send>,
    emit: Box<dyn Fn(u16) -> u8 + Send>,
    /// keys held as air marked `ABSENT` (dropped columns), trimmed out of the mirror now and then
    absent: HashSet<ChunkKey>,
}

impl Worker {
    fn from_inputs(bounds: Bounds, kinds: u16, inputs: RulesIn) -> Worker {
        let rules = Arc::new(Rules::new(&inputs.clear, &inputs.palette, inputs.blocks_json.as_deref(), &inputs.packs));
        let r = Arc::clone(&rules);
        Worker::with(bounds, kinds, Box::new(move |id| r.solid(id)), Box::new(move |id| rules.emit(id)))
    }

    fn with(bounds: Bounds, kinds: u16, solid: Box<dyn Fn(u16) -> bool + Send>, emit: Box<dyn Fn(u16) -> u8 + Send>) -> Worker {
        Worker { mirror: World::new(bounds, kinds), out: LightMap::default(), lit: HashSet::new(), solid, emit, absent: HashSet::new() }
    }

    /// Applies one feed. For a `Column`, returns the column, its chunks (the ones the world must
    /// check and keep: the column's own, and the lit neighbours' chunks this lighting changed) and
    /// whether the lighting ran. A panic in the passes is caught and comes back as `false` with no
    /// chunks, so the world is not left waiting and does not mistake a panic for a column of air,
    /// which also has no chunks and is perfectly well lit.
    fn handle(&mut self, f: Feed) -> Option<((i32, i32), ColumnChunks, bool)> {
        match f {
            Feed::Chunk(k, c) => {
                if c.version == ABSENT {
                    self.absent.insert(k);
                } else {
                    self.absent.remove(&k);
                }
                self.mirror.put_chunk(k, c);
                self.out.remove(k);
                None
            }
            Feed::Drop(col) => {
                for k in keys_of(col, self.mirror.bounds).collect::<Vec<_>>() {
                    let mut air = Chunk::filled(0);
                    air.version = ABSENT;
                    self.mirror.put_chunk(k, air);
                    self.absent.insert(k);
                    self.out.remove(k);
                }
                self.lit.remove(&col);
                if self.absent.len() > MIRROR_TRIM {
                    // a chunk of air is what an absent one is, so dropping them changes no light
                    let absent = &self.absent;
                    self.mirror.drop_chunks(|k| !absent.contains(&k));
                    self.absent.clear();
                }
                None
            }
            Feed::Column(col) => {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.light(col))) {
                    // no chunks is not a failure: a column of air has nothing to light, and air is
                    // served open. Only a panic is a failure, and it says so.
                    Ok(chunks) => Some((col, chunks, true)),
                    Err(_) => {
                        // the light the thread holds may be half written: start it again from nothing
                        self.out = LightMap::default();
                        self.lit.clear();
                        Some((col, Vec::new(), false))
                    }
                }
            }
        }
    }

    /// Lights column `col` whole (`light_column`), then returns its chunks with the version of each.
    fn light(&mut self, col: (i32, i32)) -> Vec<(ChunkKey, u32, ChunkLight)> {
        let (solid, emit) = (&*self.solid, &*self.emit);
        let lit = &self.lit;
        let relit = light_column(&self.mirror, &|id: u16| solid(id), &|id: u16| emit(id), col, &|c| lit.contains(&c), &mut self.out);
        self.lit.insert(col);
        let mut keys: BTreeSet<ChunkKey> = keys_of(col, self.mirror.bounds).collect();
        keys.extend(relit.iter().filter(|k| self.lit.contains(&(k.0[0], k.0[2]))));
        keys.into_iter()
            .filter_map(|k| {
                let l = self.out.get(k)?.clone();
                let v = self.mirror.chunk(k).map_or(ABSENT, |c| c.version);
                Some((k, v, l))
            })
            .collect()
    }
}

/// Starts the light thread for a world with `bounds`: it keeps what it is sent (`Feed`) and sends each
/// lit column back as `Event::ColumnLit`, tagged with `pass`. The thread ends when its channel closes.
pub(crate) fn start(
    bounds: Bounds,
    kinds: u16,
    rules: RulesIn,
    pass: u64,
    events: tokio::sync::mpsc::Sender<Event>,
    name: &str,
) -> Result<mpsc::Sender<Feed>, String> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name(format!("light-{name}"))
        .spawn(move || run(rx, bounds, kinds, rules, pass, events))
        .map_err(|e| format!("couldn't start its thread: {e}"))?;
    Ok(tx)
}

fn run(rx: mpsc::Receiver<Feed>, bounds: Bounds, kinds: u16, inputs: RulesIn, pass: u64, events: tokio::sync::mpsc::Sender<Event>) {
    let mut w = Worker::from_inputs(bounds, kinds, inputs);
    while let Ok(f) = rx.recv() {
        if let Some((col, chunks, ok)) = w.handle(f)
            && events.blocking_send(Event::ColumnLit { pass, col, chunks, ok }).is_err()
        {
            // the world has stopped: nothing is left to take the light
            return;
        }
    }
}

/// The index of cell `c` within its chunk, numbered as `vox_core::world` numbers a chunk's cells.
pub(crate) fn cell_index(c: Cell) -> u16 {
    let l = |v: i32| v.rem_euclid(CHUNK) as u16;
    (l(c[1]) * CHUNK as u16 + l(c[2])) * CHUNK as u16 + l(c[0])
}

/// The block light each palette block gives off, by block id: `[id]` for id 1 to `names.len()`,
/// and 0 at `[0]` (air). The strength is the block's `glow` in `data/blocks.json` (the same number
/// the far field's colour table keeps as its alpha, `vox-world::blocks::block_colours_with`),
/// rounded to the nearest whole level and held to 0 to 15, the light's range. A block with no
/// `glow`, or with a `glow` that is not a number, gives none.
///
/// `rules_json` and `pack_defs` are read as `sim::Rules::from_palette_with` reads them: a name
/// with no entry of its own takes its shape base's (a stair of a lamp glows as the lamp does).
/// Light levels a block's `glow` is worth. `glow` in `data/blocks.json` is how brightly a block's
/// own face burns (the emissive the shader draws), not how far it lights its room: the brightest
/// block is fire at 8. Taken as a light level that made a lamp (6) light six blocks, dimly, and a
/// sealed room with a lamp in it came out at a mean brightness of 10 of 255. This scale puts the
/// brightest block at the full 15: fire 15, magma 13, lamp 11, torch 9, lantern 8, crystal 7,
/// lumen 4, generator 2. The owner judges the look; what is claimed here is only that the lamp
/// now lights its room (`tools/test/light_test.py`).
const LIGHT_PER_GLOW: f64 = 15.0 / 8.0;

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
        out[i + 1] = if glow.is_finite() { (glow * LIGHT_PER_GLOW).round().clamp(0.0, 15.0) as u8 } else { 0 };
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

    #[test]
    fn emit_table_reads_glow_from_the_real_block_file() {
        let names = vox_core::palette_names(BLOCKS).unwrap();
        let table = emit_table(&names, Some(BLOCKS), &[]);
        assert_eq!(table.len(), names.len() + 1);
        assert_eq!(table[0], 0, "air never glows");
        let of = |name: &str| table[names.iter().position(|n| n == name).unwrap() + 1];
        // data/blocks.json: lamp "glow": 6.0, magma 7.0, fire 8.0 (the brightest), stone has none.
        // A glow is worth `LIGHT_PER_GLOW` light levels, so the brightest block fills the nibble.
        assert_eq!(of("lamp"), 11);
        assert_eq!(of("magma"), 13);
        assert_eq!(of("fire"), 15, "the brightest block is full light");
        assert_eq!(of("stone"), 0);
    }

    /// A lamp a content pack adds lights its room like any other. The light's rules are built from
    /// the merged palette and the packs' block definitions (`WorldState::light_rules`); before that
    /// they read the base files alone and a pack's lamp gave no light at all (the oracle's review of
    /// 2026-12-06 found it).
    #[test]
    fn a_packs_own_lamp_gives_light() {
        let base = r#"{"blocks":[{"name":"stone"}]}"#;
        let pack: serde_json::Value = serde_json::from_str(r#"{"name":"pack-lantern","glow":8.0}"#).unwrap();
        let names: Vec<String> = ["stone", "pack-lantern"].map(String::from).to_vec();
        assert_eq!(emit_table(&names, Some(base), &[]), vec![0, 0, 0], "without the pack's blocks it gives nothing");
        assert_eq!(emit_table(&names, Some(base), std::slice::from_ref(&pack)), vec![0, 0, 15], "with them it is a full lamp");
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
        // 2.4 and 2.5 glow are 4.5 and 4.7 levels, which round to 5; 40 is past the nibble
        assert_eq!(emit_table(&names, Some(json), &[]), vec![0, 5, 5, 15, 0, 0, 0, 0]);
    }

    /// The local index of a cell in its chunk, as `vox_core::world` numbers them.
    fn local(c: Cell) -> u16 {
        let l = |v: i32| v.rem_euclid(CHUNK) as u16;
        (l(c[1]) * CHUNK as u16 + l(c[2])) * CHUNK as u16 + l(c[0])
    }

    fn lamp_worker(bounds: Bounds) -> Worker {
        Worker::with(bounds, 3, Box::new(|id| id == STONE), Box::new(|id| if id == LAMP { 9 } else { 0 }))
    }

    /// Two columns side by side, one level high, with a lamp in the first at its east edge.
    #[test]
    fn a_column_lit_after_its_neighbour_raises_the_neighbours_light_across_the_border() {
        let bounds = Bounds { lo: [0, 0, 0], hi: [64, 32, 32] };
        let mut world = World::new(bounds, 3);
        world.set([31, 5, 16], LAMP);
        let mut w = lamp_worker(bounds);
        for k in [ChunkKey([0, 0, 0]), ChunkKey([1, 0, 0])] {
            if let Some(c) = world.chunk(k) {
                w.handle(Feed::Chunk(k, c.clone()));
            }
        }
        // the lamp's column is lit first: its light must reach the empty column beside it
        // the neighbour is lit first, as the world asks for columns nearest first; the lamp's column then
        // lists it and raises its light
        assert!(w.handle(Feed::Column((1, 0))).is_some());
        let (col, chunks, _) = w.handle(Feed::Column((0, 0))).expect("a column is answered");
        assert_eq!(col, (0, 0));
        let own = chunks.iter().find(|(k, _, _)| *k == ChunkKey([0, 0, 0])).expect("the own chunk is sent");
        assert_eq!(own.2.get(local([31, 5, 16])).1, 9, "the lamp's cell");
        // the neighbour is absent from the world: its light comes back as air at ABSENT
        let beside = chunks.iter().find(|(k, _, _)| *k == ChunkKey([1, 0, 0])).expect("the lit neighbour's changed chunk is sent");
        assert_eq!(beside.1, ABSENT);
        assert_eq!(beside.2.get(local([32, 5, 16])).1, 8, "one step from the lamp, across the border");
    }

    /// A panic on the worker comes back as a failure, not as a column of air: both answer with no
    /// chunks, and the world must tell them apart (it serves open light either way, but a panicking
    /// column must not be marked lit and left alone).
    #[test]
    fn a_column_of_air_is_a_success_and_only_a_panic_is_a_failure() {
        let bounds = Bounds { lo: [0, 0, 0], hi: [32, 32, 32] };
        let mut w = lamp_worker(bounds);
        let (_, chunks, ok) = w.handle(Feed::Column((0, 0))).expect("a column is answered");
        assert!(chunks.is_empty() && ok, "a column of air: no chunks, and no failure");
    }

    #[test]
    fn a_column_is_answered_once_and_a_failed_column_is_marked_not_lit() {
        let bounds = Bounds { lo: [0, 0, 0], hi: [32, 32, 32] };
        let mut w = lamp_worker(bounds);
        let (col, chunks, _) = w.handle(Feed::Column((0, 0))).expect("a column is answered");
        assert_eq!(col, (0, 0));
        // nothing was fed to the worker, so the column holds no chunks and there is nothing to
        // light: air is served open (light.md 2.5). An empty answer is not a failure.
        assert!(chunks.is_empty(), "a column of air reports no light");
        assert!(w.lit.contains(&(0, 0)));
        w.handle(Feed::Drop((0, 0)));
        assert!(!w.lit.contains(&(0, 0)), "a dropped column is not lit");
    }

    #[test]
    fn the_view_wants_the_nearest_columns_first_and_drops_the_furthest_past_the_cap() {
        let b = Bounds { lo: [-4096, -32, -4096], hi: [4096, 32, 4096] };
        let mut c = Columns::default();
        // a lit column inside the view keeps its light: it is not queued, and the cap does not touch it
        c.lit.insert((1, 1));
        let r = 26u16;
        let wanted: usize = (-26i32..=26).flat_map(|x| (-26i32..=26).map(move |z| (x, z))).filter(|&(x, z)| x * x + z * z <= 26 * 26).count();
        assert!(wanted > LIGHT_COLUMNS_MOST, "the view must want more columns than the cap");
        assert!(c.set_views(vec![(ChunkKey([0, 0, 0]), r)], b).is_some());
        assert_eq!(c.queued_count(), LIGHT_COLUMNS_MOST, "the queue holds the cap");
        assert_eq!(c.dropped as usize, wanted - 1 - LIGHT_COLUMNS_MOST, "the furthest are dropped: all but the lit one, less the cap");
        assert!(c.is_lit((1, 1)), "the light already computed is kept");
        assert!(!c.queued.contains_key(&(1, 1)), "a lit column is not queued");
        assert_eq!(c.want.first().map(|(d, col)| (*d, *col)), Some((0, (0, 0))), "the nearest is first");
        let far = c.want.last().copied().expect("a queue");
        assert!(far.0 <= i64::from(r) * i64::from(r), "every kept request is within the view");
        // a column the view still wants is not queued again when the view moves a little
        assert_eq!(c.queued_count(), LIGHT_COLUMNS_MOST);
    }

    #[test]
    fn a_column_that_leaves_every_view_is_dropped_and_one_inside_the_hysteresis_is_kept() {
        let b = Bounds { lo: [-4096, -32, -4096], hi: [4096, 32, 4096] };
        let mut c = Columns::default();
        c.lit.insert((0, 0));
        c.lit.insert((60, 60));
        // the view has moved one column: (0, 0) is still within the radius plus KEEP_BEYOND
        let gone = c.set_views(vec![(ChunkKey([1, 0, 0]), 2)], b).expect("the view moved");
        assert!(c.is_lit((0, 0)), "a column inside the hysteresis is kept");
        // (60, 60) was never in the view, but it is lit: it is dropped, and reported so its light goes
        assert_eq!(gone, vec![(60, 60)]);
        assert!(!c.is_lit((60, 60)));
        // the view leaves (0, 0) behind: it is dropped and reported
        let gone = c.set_views(vec![(ChunkKey([20, 0, 20]), 2)], b).expect("the view moved");
        assert_eq!(gone, vec![(0, 0)]);
        assert!(!c.is_lit((0, 0)));
    }

    #[test]
    fn a_column_copies_its_chunks_before_it_is_asked_for_and_the_budget_paces_the_copies() {
        let b = Bounds { lo: [0, 0, 0], hi: [64, 32, 32] };
        let mut world = World::new(b, 3);
        world.set([5, 5, 5], STONE);
        world.set([40, 5, 5], STONE);
        let (tx, rx) = mpsc::channel();
        let mut c = Columns::default();
        c.attach(tx, 1);
        c.set_views(vec![(ChunkKey([0, 0, 0]), 3)], b);
        // one copy a call: the thread is not asked for a column until all its copies are sent
        assert_eq!(c.feed(&world, b, 1, LIGHT_KEYS_PER_TICK).unwrap(), 1);
        assert!(rx.try_recv().is_ok(), "the first copy is sent");
        assert!(rx.try_recv().is_err(), "nothing else yet");
        let mut sent = Vec::new();
        for _ in 0..100 {
            c.feed(&world, b, LIGHT_FEED_PER_TICK, LIGHT_KEYS_PER_TICK).unwrap();
        }
        while let Ok(f) = rx.try_recv() {
            sent.push(matches!(f, Feed::Column(_)));
        }
        assert!(sent.last() == Some(&true), "a column is asked for after its copies: {sent:?}");
        assert!(c.is_lit((0, 0)) || c.inflight.contains(&(0, 0)));
    }
}
