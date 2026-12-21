//! Who gets whose pose, and how often (M1 A5 and A6). A spatial hash finds the players near a
//! point, `pose_rate` says what share of a sender's poses one receiver gets, and `pose_flush`
//! (run by the fast tick) sends each sender's newest pose to those it is for: at most one a
//! flush per receiver, instead of every pose to everyone.

use super::*;
use std::collections::HashMap;
use vox_core::Scale;
use vox_core::world::CHUNK;

/// A cell's edge in blocks. Two chunks wide: a radius of a few chunks reads a handful of cells.
pub(crate) const CELL: f32 = 64.0;

/// How near a player counts as "near", in metres: everyone inside it gets every pose.
pub(crate) const NEAR_M: f32 = 32.0;

/// The near radius in blocks of a world at `scale`.
pub(crate) fn near_blocks(scale: Scale) -> f32 {
    scale.blocks(NEAR_M)
}

/// Players hashed by where they stand (x and z; height is ignored), rebuilt each tick.
pub(crate) struct Grid {
    cell: f32,
    /// each entry keeps its position so `near` can cut to the exact radius
    cells: HashMap<[i32; 2], Vec<(u64, [f32; 2])>>,
}

impl Grid {
    pub(crate) fn new() -> Grid {
        Grid { cell: CELL, cells: HashMap::new() }
    }

    /// The cell holding (`x`, `z`). `as i32` saturates, so a huge coordinate cannot wrap.
    fn key(&self, x: f32, z: f32) -> [i32; 2] {
        [(x / self.cell).floor() as i32, (z / self.cell).floor() as i32]
    }

    /// Forget everyone and index `positions` (id, position in blocks). A non-finite position
    /// is left out: such a player is near nobody.
    pub(crate) fn rebuild(&mut self, positions: impl Iterator<Item = (u64, [f32; 3])>) {
        self.cells.clear();
        for (id, p) in positions {
            if !p.iter().all(|c| c.is_finite()) {
                continue;
            }
            let k = self.key(p[0], p[2]);
            self.cells.entry(k).or_default().push((id, [p[0], p[2]]));
        }
    }

    /// The ids within `radius` blocks of `at` on the ground plane (inclusive). A non-finite
    /// `at` or `radius`, or a negative radius, finds nobody. Order is not defined.
    pub(crate) fn near(&self, at: [f32; 3], radius: f32) -> impl Iterator<Item = u64> + '_ {
        let ok = at[0].is_finite() && at[2].is_finite() && radius.is_finite() && radius >= 0.0;
        let (x, z) = (at[0], at[2]);
        let r2 = radius * radius;
        let (lo, hi) = if ok { (self.key(x - radius, z - radius), self.key(x + radius, z + radius)) } else { ([0, 0], [-1, -1]) };
        // A huge radius would walk more cells than exist: go through the occupied ones instead.
        // checked: a radius near f32::MAX spans 2^32 cells a side, and the product overflows i64
        let span = (hi[0] as i64 - lo[0] as i64 + 1).max(0).checked_mul((hi[1] as i64 - lo[1] as i64 + 1).max(0));
        let scan_all = ok && span.is_none_or(|n| n > self.cells.len() as i64);
        let walked = (lo[0]..=hi[0]).flat_map(move |cx| (lo[1]..=hi[1]).map(move |cz| [cx, cz]));
        let keys: Box<dyn Iterator<Item = [i32; 2]> + '_> = if !ok {
            Box::new(std::iter::empty())
        } else if scan_all {
            Box::new(self.cells.keys().copied())
        } else {
            Box::new(walked)
        };
        keys.filter_map(move |k| self.cells.get(&k)).flatten().filter_map(move |(id, p)| {
            let (dx, dz) = (p[0] - x, p[1] - z);
            (dx * dx + dz * dz <= r2).then_some(*id)
        })
    }
}

/// How much of a sender's pose stream one receiver gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rate {
    /// every pose
    Full,
    /// one pose in every `n`
    Every(u8),
    /// one pose in every `n`, for a raid party member at any distance
    Party(u8),
    /// none
    Skip,
}

/// The share for a watcher or a receiver's far players: one in three, about 10 Hz from a 30 Hz sender.
pub(crate) const FAR_EVERY: u8 = 3;
/// The share for a party member: one in six, about 5 Hz. They stay on your map, not in your face.
pub(crate) const PARTY_EVERY: u8 = 6;

/// The rate at which a sender's poses go to a receiver. Distances are in blocks (turn metres
/// into blocks with the world's `Scale`; `near_blocks` does it for the near radius). In order:
/// a sender with no usable position gets `Skip`; a receiver with no view (`view_blocks` is
/// `None`, an old client) gets `Full`, as before; a watcher gets `Every(3)`; within `near_blocks` it
/// is `Full` (a party member beside you too: never fewer poses than a stranger there); a party
/// member farther off gets `Party(6)` at any distance; within the receiver's view radius
/// `Every(3)`; otherwise `Skip`.
pub(crate) fn pose_rate(dist_blocks: f32, near_blocks: f32, view_blocks: Option<f32>, same_party: bool, watcher: bool) -> Rate {
    if !dist_blocks.is_finite() {
        return Rate::Skip;
    }
    let Some(view) = view_blocks else { return Rate::Full };
    if watcher {
        return Rate::Every(FAR_EVERY);
    }
    if dist_blocks <= near_blocks {
        Rate::Full
    } else if same_party {
        Rate::Party(PARTY_EVERY)
    } else if dist_blocks <= view {
        Rate::Every(FAR_EVERY)
    } else {
        Rate::Skip
    }
}

/// Whether the sender's `n`th pose, taken alone, goes out at `rate`. `n` is the sender's own pose
/// counter. An `Every(0)` is taken as every pose. The flush does not see every `n` (poses that
/// came between two flushes are replaced by the newest), so it asks `due_since`.
pub(crate) fn due(rate: Rate, n: u64) -> bool {
    match rate {
        Rate::Full => true,
        Rate::Every(k) | Rate::Party(k) => k == 0 || n.is_multiple_of(u64::from(k)),
        Rate::Skip => false,
    }
}

/// Whether a flush that finds the sender's counter at `n`, after the last one found it at `prev`,
/// sends at `rate`. The share is judged over the poses in between: `Every(k)` and `Party(k)` send when
/// a multiple of `k` fell in `(prev, n]`, which is exactly one flush in `k` poses however the counter
/// steps (the client's 30 Hz against a 25 Hz flush steps 1,1,1,1,2, and a 10 Hz flush steps by 3). Judging
/// `n` alone would skip the remainders that no flush lands on, and a far party member could get nothing.
pub(crate) fn due_since(rate: Rate, prev: u64, n: u64) -> bool {
    match rate {
        Rate::Every(k) | Rate::Party(k) if k > 0 => n / u64::from(k) != prev / u64::from(k),
        _ => due(rate, n),
    }
}

/// What the pose flush remembers between ticks.
pub(crate) struct Flush {
    /// per sender (by connection), the `pose_n` the last flush found: a sender whose count has not
    /// moved has nothing new to send, and `due_since` judges the gap from it. It is kept per sender,
    /// not per receiver, so a receiver that joins later or changes rate needs no state of its own:
    /// it is sent the next pose its rate calls for.
    sent: HashMap<u64, u64>,
    /// the players by place, rebuilt each flush that has something to send
    grid: Grid,
}

impl Flush {
    pub(crate) fn new() -> Flush {
        Flush { sent: HashMap::new(), grid: Grid::new() }
    }
}

impl WorldState {
    /// Send each sender's newest pose, once, to the players it is for. A receiver gets it when it
    /// is near (inside the largest view in the world, cut by `pose_rate` to that receiver's own),
    /// when it has no view (an old client: everything, as before), or when it is in the sender's
    /// raid party; a watcher gets one in three. Poses that came since the last flush were
    /// replaced by the newest in `Player.blob`, so a busy sender costs no more than a quiet one.
    /// A receiver whose queue has closed leaves, as a broadcast would have made it.
    pub(super) fn pose_flush(&mut self) {
        let WorldState { players, watchers, party_of, repl, cfg, .. } = self;
        // a sender that left takes its count with it
        repl.sent.retain(|c, _| players.contains_key(c));
        let pending: Vec<u64> = players.iter().filter(|(c, p)| p.pose_n != repl.sent.get(c).copied().unwrap_or(0)).map(|(c, _)| *c).collect();
        if pending.is_empty() {
            return;
        }
        let near = near_blocks(cfg.scale());
        // what the grid is asked for: as far as anyone's view reaches (at least the near radius)
        let chunk = CHUNK as f32;
        let reach = players.values().filter_map(|p| p.interest.as_ref()).map(|i| f32::from(i.radius()) * chunk).fold(near, f32::max);
        repl.grid.rebuild(players.iter().filter_map(|(c, p)| p.at.map(|at| (*c, at))));
        // with no view, or no place yet (it has not sent its first pose), a player is sent everything, as
        // before; and a party's members are sent at any distance
        let no_view: Vec<u64> = players.iter().filter(|(_, p)| p.interest.is_none() || p.at.is_none()).map(|(c, _)| *c).collect();
        let mut parties: HashMap<u32, Vec<u64>> = HashMap::new();
        for (c, p) in players.iter() {
            if let Some(party) = p.account.and_then(|a| party_of.get(&a)) {
                parties.entry(*party).or_default().push(*c);
            }
        }
        let mut gone: Vec<u64> = Vec::new();
        for conn in pending {
            let Some(from) = players.get(&conn) else { continue };
            let n = from.pose_n;
            let prev = repl.sent.insert(conn, n).unwrap_or(0);
            let Some(at) = from.at else { continue };
            let party = from.account.and_then(|a| party_of.get(&a)).copied();
            // encoded once; each receiver gets a cheap clone of the same frame
            let frame = Message::Binary(wire::encode(&ToClient::Pose { player: from.id, blob: from.blob.clone() }).into());
            let mut to: HashSet<u64> = repl.grid.near(at, reach).collect();
            to.extend(no_view.iter().copied());
            to.extend(party.and_then(|q| parties.get(&q)).into_iter().flatten().copied());
            to.remove(&conn);
            for c in to {
                let Some(r) = players.get(&c) else { continue };
                // no place yet: no view is taken either (above), so the distance does not matter
                let dist = r.at.map_or(0.0, |a| ((a[0] - at[0]).powi(2) + (a[2] - at[2]).powi(2)).sqrt());
                let view = r.interest.as_ref().filter(|_| r.at.is_some()).map(|i| f32::from(i.radius()) * chunk);
                let same_party = party.is_some() && r.account.and_then(|a| party_of.get(&a)).copied() == party;
                let rate = pose_rate(dist, near, view, same_party, false);
                // a full queue drops a pose (the next one makes it up); a closed one ends the player
                if due_since(rate, prev, n) && matches!(r.tx.try_send(frame.clone()), Err(mpsc::error::TrySendError::Closed(_))) {
                    gone.push(c);
                }
            }
            // a watcher sees the world from outside: one pose in three, and not who it is (a pose names no one)
            if due_since(pose_rate(0.0, near, Some(0.0), false, true), prev, n) {
                for (c, tx) in watchers.iter() {
                    if matches!(tx.try_send(frame.clone()), Err(mpsc::error::TrySendError::Closed(_))) {
                        gone.push(*c);
                    }
                }
            }
        }
        for c in gone {
            self.leave(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The poses a receiver at `rate` is sent when the sender's counter moves by `steps` (repeated)
    /// from `start`, over `flushes` flushes.
    fn sent(rate: Rate, start: u64, steps: &[u64], flushes: usize) -> Vec<u64> {
        let (mut prev, mut out) = (start, Vec::new());
        for i in 0..flushes {
            let n = prev + steps[i % steps.len()];
            if due_since(rate, prev, n) {
                out.push(n);
            }
            prev = n;
        }
        out
    }

    #[test]
    fn pose_interest_party_gets_five_hz_from_a_30_hz_sender_and_25_hz_flush() {
        // the counter moves 1,1,1,1,2 a flush: 6 poses a 200 ms, 125 flushes in 5 s are 25 flushes a s
        for start in 0..6 {
            let got = sent(Rate::Party(6), start, &[1, 1, 1, 1, 2], 125);
            // 150 poses in 5 s: one in six is 25, so about 5 Hz, never starved
            assert_eq!(got.len(), 25, "start {start}: {got:?}");
        }
    }

    #[test]
    fn pose_interest_steps_of_two_and_three_never_starve() {
        for start in 0..6 {
            // 15 Hz flush: 2 a flush; 10 Hz flush: 3 a flush; 120 poses either way
            for (steps, flushes) in [(&[2u64][..], 60usize), (&[3][..], 40)] {
                assert_eq!(sent(Rate::Party(6), start, steps, flushes).len(), 20, "party, steps {steps:?}, start {start}");
                assert_eq!(sent(Rate::Every(3), start, steps, flushes).len(), 40, "every three, steps {steps:?}, start {start}");
            }
        }
    }

    #[test]
    fn pose_interest_full_and_skip_ignore_the_gap() {
        assert!(due_since(Rate::Full, 3, 9));
        assert!(!due_since(Rate::Skip, 3, 9));
        assert!(due_since(Rate::Every(0), 3, 9));
        // no multiple of three in (4, 5]: not sent; one in (5, 6]: sent
        assert!(!due_since(Rate::Every(3), 4, 5));
        assert!(due_since(Rate::Every(3), 5, 6));
    }
}
