//! What each player (or watcher) is sent: streaming by view radius
//! (docs/design/chunk-streaming.md §3, vox-cti.7).
//!
//! A client that sends a [`View`] gets the chunks within its radius instead of the whole world:
//! those nearby on joining, nearest first, then the rest as it moves, paced to a byte budget.
//! Edits go only to players interested in their chunk. A chunk is dropped from what a player
//! holds only past the radius and two chunks more, so walking along the edge doesn't thrash.
//! A client that never sends a view gets everything, as before.

use std::collections::{HashSet, VecDeque};

use vox_core::world::{Bounds, CHUNK, ChunkKey};
use vox_core::wire::{Applied, View};

/// Chunks past the radius a held chunk may be before it counts as dropped (the client drops it
/// there too).
pub const KEEP_BEYOND: i32 = 2;
/// The budget a view that names none gets, kilobits a second (1 MB/s).
pub const DEFAULT_KBPS: u32 = 8000;
/// The most a view's budget may be, kilobits a second (8 MB/s).
pub const MOST_KBPS: u32 = 64_000;
/// Seconds of budget that may be saved up.
const BURST_SECONDS: f64 = 1.0;
/// The share of a view's budget the chunks get; far tiles get a quarter (far.rs), so the two
/// together stay within the budget.
pub const CHUNK_SHARE: f64 = 0.75;

/// What a world allows a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// the most chunks of full detail round a player
    pub radius: u16,
    pub rings: u8,
}

impl Limits {
    /// A world's limits from its settings: `radius_m` metres of full detail, `rings` rings.
    pub fn new(radius_m: f32, rings: u8) -> Limits {
        let chunks = (vox_core::in_blocks(radius_m.max(0.0)) / CHUNK as f32).ceil();
        Limits { radius: (chunks as u16).clamp(1, vox_core::wire::MAX_VIEW_RADIUS), rings }
    }
}

/// Squared distance between two chunks, in chunks.
pub(crate) fn dist2(a: ChunkKey, b: ChunkKey) -> i64 {
    (0..3).map(|i| (a.0[i] as i64 - b.0[i] as i64).pow(2)).sum()
}

/// One player's interest.
#[derive(Debug)]
pub struct Interest {
    view: View,
    /// chunks within the radius (cut to the world's height), whether they hold blocks or not
    wanted: HashSet<ChunkKey>,
    /// chunks with blocks, wanted and not yet sent, nearest first
    pending: VecDeque<ChunkKey>,
    queued: HashSet<ChunkKey>,
    /// chunks the player holds
    sent: HashSet<ChunkKey>,
    /// bytes it may be sent now
    tokens: f64,
    /// whether the chunks past a planet tile's bounds that this view wants are all made and queued
    /// (`world.rs`, `stream_borrowed`). Cleared when the view moves, so they are worked out again;
    /// a view that stands still is then not walked each tick.
    outside_done: bool,
}

impl Interest {
    /// A view, clamped to `limits` and to what any world allows.
    pub fn new(view: View, limits: Limits, bounds: Bounds) -> Interest {
        let mut i = Interest { view, wanted: HashSet::new(), pending: VecDeque::new(), queued: HashSet::new(), sent: HashSet::new(), tokens: 0.0, outside_done: false };
        i.set_view(view, limits, bounds);
        i
    }

    /// The view as granted: clamped by `set_view`.
    pub fn view(&self) -> View {
        self.view
    }

    /// A new view (the player moved or changed their radius): what is wanted is worked out again;
    /// chunks held past the radius and [`KEEP_BEYOND`] are forgotten (the client drops them too).
    /// Returns whether anything changed but the budget (so there may be new chunks to queue).
    pub fn set_view(&mut self, view: View, limits: Limits, bounds: Bounds) -> bool {
        let v = view.sane();
        let budget = if v.budget_kbps == 0 { DEFAULT_KBPS } else { v.budget_kbps.min(MOST_KBPS) };
        let r = v.radius.clamp(1, limits.radius);
        // the centre comes from the network: held to the world's chunks and a radius round them,
        // so nothing below can overflow
        let pad = r as i32 + 1;
        let lo = bounds.lo.map(|b| b.div_euclid(CHUNK) - pad);
        let hi = bounds.hi.map(|b| b.div_euclid(CHUNK) + pad);
        let centre = ChunkKey([0, 1, 2].map(|i| v.centre.0[i].clamp(lo[i], hi[i])));
        let v = View { centre, radius: r, rings: v.rings.min(limits.rings), budget_kbps: budget };
        // only the budget changed: nothing to work out again
        let same = self.view.centre == v.centre && self.view.radius == v.radius && self.view.rings == v.rings && !self.wanted.is_empty();
        self.view = v;
        if same {
            return false;
        }
        self.outside_done = false;
        let r = v.radius as i32;
        let c = v.centre.0;
        // the world's height in chunks: nothing is wanted above or below it
        let (ylo, yhi) = (bounds.lo[1].div_euclid(CHUNK), (bounds.hi[1] - 1).div_euclid(CHUNK));
        self.wanted.clear();
        for dx in -r..=r {
            for dz in -r..=r {
                for y in (c[1] - r).max(ylo)..=(c[1] + r).min(yhi) {
                    let k = ChunkKey([c[0] + dx, y, c[2] + dz]);
                    if dist2(k, v.centre) <= (r as i64).pow(2) {
                        self.wanted.insert(k);
                    }
                }
            }
        }
        let keep = ((r + KEEP_BEYOND) as i64).pow(2);
        self.sent.retain(|k| dist2(*k, v.centre) <= keep);
        self.pending.retain(|k| self.wanted.contains(k));
        self.queued.retain(|k| self.wanted.contains(k));
        true
    }

    /// Queue the chunks with blocks (`existing`) that are wanted and not yet held, nearest first.
    pub fn queue(&mut self, existing: impl IntoIterator<Item = ChunkKey>) {
        for k in existing {
            if self.wanted.contains(&k) && !self.sent.contains(&k) && self.queued.insert(k) {
                self.pending.push_back(k);
            }
        }
        let centre = self.view.centre;
        self.pending.make_contiguous().sort_by_key(|k| dist2(*k, centre));
    }

    /// Everything queued, nearest first, marked as sent (the tests' shorthand; a join takes
    /// [`Interest::take_first`]).
    #[cfg(test)]
    pub fn take_all(&mut self) -> Vec<ChunkKey> {
        let out: Vec<ChunkKey> = self.pending.drain(..).collect();
        self.queued.clear();
        self.sent.extend(out.iter().copied());
        out
    }

    /// At most `n` of the queued chunks, nearest first, marked as sent: what a player gets on joining,
    /// before they are told the world is ready. The rest stay queued and go out paced
    /// ([`Interest::take_paced`]), so a join never puts more on a connection's queue than it holds.
    pub fn take_first(&mut self, n: usize) -> Vec<ChunkKey> {
        let n = n.min(self.pending.len());
        let out: Vec<ChunkKey> = self.pending.drain(..n).collect();
        for k in &out {
            self.queued.remove(k);
        }
        self.sent.extend(out.iter().copied());
        out
    }

    /// [`Interest::take_paced_most`] with no cap on the count (the tests' shorthand).
    #[cfg(test)]
    pub fn take_paced(&mut self, dt: f64, size: impl Fn(ChunkKey) -> usize) -> Vec<ChunkKey> {
        self.take_paced_most(dt, size, usize::MAX)
    }

    /// The queued chunks to send now, `dt` seconds after the last call: nearest first, while the
    /// budget lasts (`size` gives each one's bytes), and at most `most` of them: what the
    /// connection's queue has room for, whatever the budget says (a budget of small chunks can be
    /// thousands of them). At least one goes out whenever the budget isn't in debt and `most` allows,
    /// so a chunk bigger than a second's budget still gets through. What was really sent is
    /// charged after ([`Interest::charge`]).
    pub fn take_paced_most(&mut self, dt: f64, size: impl Fn(ChunkKey) -> usize, most: usize) -> Vec<ChunkKey> {
        let per_second = self.view.budget_kbps as f64 * 1000.0 / 8.0 * CHUNK_SHARE;
        self.tokens = (self.tokens + per_second * dt.max(0.0)).min(per_second * BURST_SECONDS);
        let mut out = Vec::new();
        while self.tokens > 0.0 && out.len() < most {
            let Some(k) = self.pending.pop_front() else { break };
            self.queued.remove(&k);
            self.tokens -= size(k) as f64;
            self.sent.insert(k);
            out.push(k);
        }
        out
    }

    /// Counts `bytes` against the budget (negative gives them back): what was really sent past
    /// what [`Interest::take_paced`] was told. Held to a second's budget each way, so a bad guess
    /// can neither stall the view nor let it burst past a second's worth.
    pub fn charge(&mut self, bytes: f64) {
        if !bytes.is_finite() {
            return;
        }
        let second = self.view.budget_kbps as f64 * 1000.0 / 8.0 * CHUNK_SHARE * BURST_SECONDS;
        self.tokens = (self.tokens - bytes).clamp(-second, second);
    }

    /// Whether an edit to chunk `k` goes to this player: they hold it (in their view, or just
    /// past it and not yet forgotten), or it is in their view and not still waiting to be sent
    /// whole (which would carry the edit anyway).
    pub fn wants_edit(&self, k: ChunkKey) -> bool {
        self.sent.contains(&k) || (self.wanted.contains(&k) && !self.queued.contains(&k))
    }

    /// Whether chunk `k` is in the current view: the same set `set_view` works out (the centre and
    /// radius, clamped as it clamps them, cut to the world's height). A fill is checked against
    /// it, so a client fills only what it is streaming.
    pub fn in_view(&self, k: ChunkKey) -> bool {
        self.wanted.contains(&k)
    }

    /// Whether chunk `k`'s box lies outside `bounds` in x or z (its height is cut by the view
    /// already). A chunk is inside only when all of it is.
    pub fn wanted_outside(&self, bounds: Bounds) -> Vec<ChunkKey> {
        let c = self.view.centre;
        let inside = |v: i32, lo: i32, hi: i32| {
            let (a, b) = (i64::from(v) * i64::from(CHUNK), (i64::from(v) + 1) * i64::from(CHUNK));
            a >= i64::from(lo) && b <= i64::from(hi)
        };
        // most views lie wholly inside the bounds: the square round the centre that holds every
        // wanted chunk is checked first, so they cost no walk over the sphere
        let r = i32::from(self.view.radius);
        let (x_in, z_in) = (
            inside(c.0[0] - r, bounds.lo[0], bounds.hi[0]) && inside(c.0[0] + r, bounds.lo[0], bounds.hi[0]),
            inside(c.0[2] - r, bounds.lo[2], bounds.hi[2]) && inside(c.0[2] + r, bounds.lo[2], bounds.hi[2]),
        );
        if x_in && z_in {
            return Vec::new();
        }
        let mut out: Vec<ChunkKey> = self
            .wanted
            .iter()
            .copied()
            .filter(|k| !inside(k.0[0], bounds.lo[0], bounds.hi[0]) || !inside(k.0[2], bounds.lo[2], bounds.hi[2]))
            .collect();
        // the tie-break makes the order the same every time (the set's order is not)
        out.sort_by_key(|k| (dist2(*k, c), k.0));
        out
    }

    /// Whether the chunks past the bounds this view wants are all made and queued (see the field).
    pub fn outside_done(&self) -> bool {
        self.outside_done
    }

    /// Records whether those chunks are all made and queued.
    pub fn set_outside_done(&mut self, done: bool) {
        self.outside_done = done;
    }

    /// The view's centre, as `set_view` clamped it.
    pub fn centre(&self) -> ChunkKey {
        self.view.centre
    }

    /// The radius granted, in chunks.
    pub fn radius(&self) -> u16 {
        self.view.radius
    }

    /// The square of chunks this view reaches (`centre ± radius` on x and z) cut to `region`, an
    /// inclusive x and z range of chunks (`[[x_lo, x_hi], [z_lo, z_hi]]`). `None` when none of it
    /// lies in `region`. Worked out in closed form, not by walking the view's chunks, so a
    /// neighbour's tile costs the same however wide the view is (planet-edges E4a).
    #[allow(dead_code)] // the receiver's Want (E4c) calls this; until then only the tests do
    pub fn reach_in(&self, region: [[i32; 2]; 2]) -> Option<[[i32; 2]; 2]> {
        let c = self.view.centre.0;
        let r = i32::from(self.view.radius);
        let x = [c[0].saturating_sub(r).max(region[0][0]), c[0].saturating_add(r).min(region[0][1])];
        let z = [c[2].saturating_sub(r).max(region[1][0]), c[2].saturating_add(r).min(region[1][1])];
        (x[0] <= x[1] && z[0] <= z[1]).then_some([x, z])
    }

    /// Of `applied`, the edits player `me` is sent: those in chunks they see, and always their own
    /// (their client waits for each to confirm it). Only the first kind marks a chunk as held: an
    /// edit into a chunk with no blocks yet is how it arrives, but their own edit into a chunk
    /// still queued (or out of view) must not stop the whole chunk coming.
    pub fn edits_for(&mut self, applied: &[Applied], me: u32) -> Vec<Applied> {
        let mut out = Vec::new();
        for a in applied {
            let k = ChunkKey::of(a.cell);
            if self.wants_edit(k) {
                self.mark_sent(k);
                out.push(*a);
            } else if a.player == me {
                out.push(*a);
            }
        }
        out
    }

    /// Whether anything waits to be sent.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// How many chunks wait to be sent (the stats; `take_first` and `take_paced` take them).
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// How many chunks the player holds (the stats).
    pub fn sent_len(&self) -> usize {
        self.sent.len()
    }

    /// A chunk sent outside the queue (a whole chunk after a big build): held now.
    pub fn mark_sent(&mut self, k: ChunkKey) {
        if self.queued.remove(&k) {
            self.pending.retain(|q| *q != k);
        }
        self.sent.insert(k);
    }

    /// Chunk `k` changed where the player holds it (a neighbour's edit past a planet tile's edge):
    /// it is forgotten as sent, and queued again if the view wants it.
    pub fn resend(&mut self, k: ChunkKey) {
        self.sent.remove(&k);
        self.queue([k]);
    }

    /// The chunks the player holds, nearest the view's centre first (a promoted watcher is told
    /// their light and states again, nearest first).
    pub fn held_nearest(&self) -> Vec<ChunkKey> {
        let mut keys: Vec<ChunkKey> = self.sent.iter().copied().collect();
        let centre = self.view.centre;
        keys.sort_by_key(|k| (dist2(*k, centre), *k));
        keys
    }

    /// Whether the player holds chunk `k`.
    pub fn holds(&self, k: ChunkKey) -> bool {
        self.sent.contains(&k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(c: [i32; 3], radius: u16) -> View {
        View { centre: ChunkKey(c), radius, rings: 0, budget_kbps: 0 }
    }

    const LIMITS: Limits = Limits { radius: 16, rings: 3 };

    fn bounds() -> Bounds {
        Bounds { lo: [-10_000, -64, -10_000], hi: [10_000, 192, 10_000] }
    }

    #[test]
    fn a_world_limit_in_metres_is_chunks_of_quarter_metre_blocks() {
        // 128 m is 512 blocks, 16 chunks
        assert_eq!(Limits::new(128.0, 3).radius, 16);
        assert_eq!(Limits::new(0.0, 3).radius, 1, "at least the chunk you stand in");
        assert_eq!(Limits::new(1.0e6, 3).radius, vox_core::wire::MAX_VIEW_RADIUS);
    }

    #[test]
    fn a_view_is_clamped_to_the_world_and_wants_a_sphere_cut_to_its_height() {
        let i = Interest::new(View { budget_kbps: 1, ..view([0, 0, 0], 60) }, LIMITS, bounds());
        assert_eq!(i.view().radius, 16, "the world's limit");
        assert_eq!(i.view().budget_kbps, 1);
        assert!(i.wanted.contains(&ChunkKey([16, 0, 0])));
        assert!(!i.wanted.contains(&ChunkKey([16, 0, 1])), "a sphere, not a box");
        // the world is -64..192 blocks: chunks -2..=5 high
        assert!(i.wanted.contains(&ChunkKey([0, 5, 0])) && !i.wanted.contains(&ChunkKey([0, 6, 0])));
        assert!(i.wanted.contains(&ChunkKey([0, -2, 0])) && !i.wanted.contains(&ChunkKey([0, -3, 0])));
        let free = Interest::new(View { budget_kbps: u32::MAX, ..view([0, 0, 0], 2) }, LIMITS, bounds());
        assert_eq!(free.view().budget_kbps, MOST_KBPS);
        assert_eq!(Interest::new(view([0, 0, 0], 2), LIMITS, bounds()).view().budget_kbps, DEFAULT_KBPS);
    }

    #[test]
    fn in_view_is_the_sphere_the_view_wants() {
        let i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        assert!(i.in_view(ChunkKey([0, 0, 0])) && i.in_view(ChunkKey([4, 0, 0])));
        assert!(!i.in_view(ChunkKey([3, 0, 3])), "18 chunks away squared, past 4 squared");
        assert!(!i.in_view(ChunkKey([5, 0, 0])));
        // the world is -64..32 blocks high: chunks -2..=0 only
        let short = Bounds { lo: [-10_000, -64, -10_000], hi: [10_000, 32, 10_000] };
        let mut low = Interest::new(view([0, 0, 0], 4), LIMITS, short);
        assert!(!low.in_view(ChunkKey([0, 1, 0])), "nothing is wanted above the world");
        assert!(low.in_view(ChunkKey([0, 0, 0])));
        low.set_view(view([100, 0, 0], 4), LIMITS, short);
        assert!(!low.in_view(ChunkKey([0, 0, 0])), "the old view is gone");
        assert!(low.in_view(ChunkKey([100, 0, 0])));
    }

    #[test]
    fn wanted_outside_is_the_wanted_chunks_past_the_bounds_nearest_first() {
        // a planet tile's own chunks: -16..16 across, as its bounds are -512..512 blocks
        let tile = Bounds { lo: [-512, -512, -512], hi: [512, 8192, 512] };
        let i = Interest::new(view([15, 0, 0], 4), LIMITS, tile);
        let out = i.wanted_outside(tile);
        assert_eq!(out[0], ChunkKey([16, 0, 0]), "nearest first");
        assert!(out.iter().all(|k| k.0[0] >= 16), "only past the east edge: {out:?}");
        assert_eq!(out.len(), i.wanted.iter().filter(|k| k.0[0] >= 16).count(), "every one wanted past it");
        let c = ChunkKey([15, 0, 0]);
        assert!(out.windows(2).all(|w| dist2(w[0], c) <= dist2(w[1], c)));
        // the other sides, and a view wholly inside the bounds, give nothing
        let south = Interest::new(view([0, 0, -15], 4), LIMITS, tile);
        assert!(south.wanted_outside(tile).iter().all(|k| k.0[2] < -16));
        assert!(!south.wanted_outside(tile).is_empty());
        assert!(i.wanted_outside(bounds()).is_empty(), "nothing is past a wide world");
        let inside = Interest::new(view([0, 0, 0], 4), LIMITS, tile);
        assert!(inside.wanted_outside(tile).is_empty());
    }

    #[test]
    fn outside_box_is_the_views_square_cut_to_a_region() {
        // the east neighbour's tile, as seen from tile 0 (chunks -16..16 across)
        let east = [[16, 47], [-16, 15]];
        // a view at tile 0's east edge: its square is x 11..=19, z -4..=4, cut to x 16..=19
        let edge = Interest::new(view([15, 0, 0], 4), LIMITS, bounds());
        assert_eq!(edge.reach_in(east), Some([[16, 19], [-4, 4]]));
        // near a corner the cut is a corner of the square
        let corner = Interest::new(view([15, 0, 15], 4), LIMITS, bounds());
        assert_eq!(corner.reach_in(east), Some([[16, 19], [11, 15]]));
        // a wide view is cut to the neighbour's tile, not to its own square
        let wide = Interest::new(view([15, 0, 0], 16), LIMITS, bounds());
        assert_eq!(wide.reach_in(east), Some([[16, 31], [-16, 15]]));
        // a view wholly on tile 0 reaches nothing east of it, nor the tile west of it
        let inside = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        assert_eq!(inside.reach_in(east), None);
        let west = [[-48, -17], [-16, 15]];
        assert_eq!(edge.reach_in(west), None);
    }

    #[test]
    fn the_nearest_chunks_come_first_and_only_those_in_view() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        i.queue([ChunkKey([3, 0, 0]), ChunkKey([100, 0, 0]), ChunkKey([0, 0, 1]), ChunkKey([0, 0, 0]), ChunkKey([-2, 0, 2])]);
        assert_eq!(i.take_all(), vec![ChunkKey([0, 0, 0]), ChunkKey([0, 0, 1]), ChunkKey([-2, 0, 2]), ChunkKey([3, 0, 0])]);
        assert!(i.holds(ChunkKey([3, 0, 0])) && !i.holds(ChunkKey([100, 0, 0])));
        // queued again: what's held isn't sent twice
        i.queue([ChunkKey([3, 0, 0])]);
        assert!(i.take_all().is_empty());
    }

    #[test]
    fn a_join_takes_the_nearest_few_and_leaves_the_rest_queued() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        let world: Vec<ChunkKey> = (-4..=4).map(|x| ChunkKey([x, 0, 0])).collect();
        i.queue(world.iter().copied());
        let first = i.take_first(3);
        assert_eq!(first.len(), 3);
        assert_eq!(first[0], ChunkKey([0, 0, 0]));
        assert!(first.iter().all(|k| k.0[0].abs() <= 1), "the nearest: {first:?}");
        assert!(first.iter().all(|k| i.holds(*k)));
        // the other six are still queued: an edit there is not sent on its own, and pacing sends them
        assert!(!i.wants_edit(ChunkKey([4, 0, 0])));
        assert_eq!(i.take_paced(100.0, |_| 1).len(), 6);
        assert!(i.take_first(10).is_empty());
    }

    #[test]
    fn moving_queues_what_comes_into_view_and_drops_what_is_well_behind() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        let world: Vec<ChunkKey> = (-20..=20).map(|x| ChunkKey([x, 0, 0])).collect();
        i.queue(world.iter().copied());
        assert_eq!(i.take_all().len(), 9, "-4..=4");
        // four chunks east: 5..=8 come into view; -4..=-3 are past the radius but kept (hysteresis)
        i.set_view(view([4, 0, 0], 4), LIMITS, bounds());
        i.queue(world.iter().copied());
        let new: Vec<i32> = i.take_all().iter().map(|k| k.0[0]).collect();
        assert_eq!(new, vec![5, 6, 7, 8]);
        assert!(i.holds(ChunkKey([-2, 0, 0])), "6 chunks behind: within radius + 2");
        assert!(!i.holds(ChunkKey([-3, 0, 0])), "7 behind: dropped");
    }

    #[test]
    fn sending_is_paced_to_the_budget_but_never_stalls() {
        // 80 kbps is 10,000 bytes a second, and the chunks get three quarters of it: 7,500
        let mut i = Interest::new(View { budget_kbps: 80, ..view([0, 0, 0], 4) }, LIMITS, bounds());
        let keys: Vec<ChunkKey> = (0..4).map(|x| ChunkKey([x, 0, 0])).collect();
        i.queue(keys.iter().copied());
        // a tenth of a second: 750 bytes, so one 3,000-byte chunk goes (and the budget is in debt)
        assert_eq!(i.take_paced(0.1, |_| 3000).len(), 1);
        assert!(i.take_paced(0.1, |_| 3000).is_empty(), "still paying for the first");
        // a second's worth (saved up to 6,000 after the debt): two more
        assert_eq!(i.take_paced(1.0, |_| 3000).len(), 2);
        // one bigger than a second's budget still goes
        let mut big = Interest::new(View { budget_kbps: 8, ..view([0, 0, 0], 4) }, LIMITS, bounds());
        big.queue(keys[..1].iter().copied());
        assert_eq!(big.take_paced(0.05, |_| 60_000).len(), 1);
    }

    #[test]
    fn bytes_charged_after_sending_set_the_pace() {
        // 80 kbps: 7,500 bytes a second for chunks
        let mut i = Interest::new(View { budget_kbps: 80, ..view([0, 0, 0], 4) }, LIMITS, bounds());
        let keys: Vec<ChunkKey> = (0..4).map(|x| ChunkKey([x, 0, 0])).collect();
        i.queue(keys.iter().copied());
        // at most what the queue has room for, whatever the budget
        let mut j = Interest::new(View { budget_kbps: 80, ..view([0, 0, 0], 4) }, LIMITS, bounds());
        j.queue(keys.iter().copied());
        assert_eq!(j.take_paced_most(10.0, |_| 8, 3).len(), 3);
        assert_eq!(j.take_paced_most(0.0, |_| 8, 3).len(), 1, "the rest next time");
        // guessed tiny, so all four go at once; the real bytes then put the pace in debt
        assert_eq!(i.take_paced(0.1, |_| 8).len(), 4);
        i.charge(4.0 * 3000.0 - 32.0);
        i.queue([ChunkKey([0, 0, 1])]);
        assert!(i.take_paced(0.5, |_| 8).is_empty(), "paying for what was really sent");
        // the debt is held to a second's budget, and a NaN is ignored
        i.charge(1e12);
        i.charge(f64::NAN);
        assert_eq!(i.take_paced(1.01, |_| 8).len(), 1);
    }

    #[test]
    fn edits_go_to_those_in_view_and_not_ahead_of_a_queued_chunk() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        i.queue([ChunkKey([1, 0, 0])]);
        assert!(!i.wants_edit(ChunkKey([1, 0, 0])), "queued: the chunk will carry it");
        assert!(i.wants_edit(ChunkKey([2, 0, 0])), "in view, no blocks yet: the edit is how it arrives");
        assert!(!i.wants_edit(ChunkKey([50, 0, 0])), "out of view");
        i.mark_sent(ChunkKey([1, 0, 0]));
        assert!(i.wants_edit(ChunkKey([1, 0, 0])));
        assert!(i.take_all().is_empty(), "sent outside the queue, so no longer queued");
    }

    #[test]
    fn a_held_chunk_just_past_the_view_still_gets_edits() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        let world: Vec<ChunkKey> = (-10..=10).map(|x| ChunkKey([x, 0, 0])).collect();
        i.queue(world.iter().copied());
        i.take_all();
        // a step east: chunk -5 is past the radius but still held, so its edits still come
        i.set_view(view([1, 0, 0], 4), LIMITS, bounds());
        assert!(i.holds(ChunkKey([-4, 0, 0])) && !i.wanted.contains(&ChunkKey([-4, 0, 0])));
        assert!(i.wants_edit(ChunkKey([-4, 0, 0])));
    }

    #[test]
    fn a_centre_from_the_network_cant_overflow() {
        for c in [[i32::MAX; 3], [i32::MIN; 3], [i32::MAX, i32::MIN, 0]] {
            let i = Interest::new(view(c, 16), LIMITS, bounds());
            assert!(i.view().centre.0.iter().all(|v| v.abs() < 1000), "{:?}", i.view().centre);
        }
    }

    #[test]
    fn your_own_edit_in_a_queued_chunk_comes_back_and_the_chunk_still_comes() {
        let mut i = Interest::new(view([0, 0, 0], 4), LIMITS, bounds());
        i.queue([ChunkKey([1, 0, 0])]);
        let mine = Applied { seq: 1, player: 7, id: 1, cell: [40, 0, 0], block: 2 };
        let theirs = Applied { seq: 2, player: 8, id: 1, cell: [41, 0, 0], block: 2 };
        let far = Applied { seq: 3, player: 7, id: 2, cell: [4000, 0, 0], block: 2 };
        // chunk [1, 0, 0] is queued: someone else's edit there waits for it; mine comes back
        assert_eq!(i.edits_for(&[mine, theirs, far], 7), vec![mine, far]);
        assert!(!i.holds(ChunkKey([1, 0, 0])), "not held: the whole chunk still comes");
        assert_eq!(i.take_all(), vec![ChunkKey([1, 0, 0])]);
        assert!(!i.holds(ChunkKey([125, 0, 0])), "far off: not held either");
        // in view and not queued: the edit is how the chunk arrives
        let near = Applied { seq: 4, player: 8, id: 1, cell: [64, 0, 0], block: 2 };
        assert_eq!(i.edits_for(&[near], 7), vec![near]);
        assert!(i.holds(ChunkKey([2, 0, 0])));
    }
}