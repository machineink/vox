//! Items lying on the floor (docs/design/items.md): kept in memory only, shown to the players near
//! them, and taken by walking over them or by `ToServer::Pickup`. A drop is what `DropItem` leaves,
//! or what chests and dead agents give (`WorldState::spawn_loot`, called by C10 and C11).
//!
//! Nothing here is saved: a world that closes loses what lay on its floor. Time is counted in sim
//! ticks (`sim::TICK_MS` each), the clock `sim_run` already keeps, so a test steps it by hand.
//! A drop is taken by the account's bag (`inventory::Store::add_item`), which says how much fits;
//! what does not fit stays.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use vox_core::entity::EntityId;
use vox_core::wire::{self, DropChange, MAX_DROP_CHANGES, ToClient};

use crate::WorldState;
use crate::agents::trade;
use crate::inventory::Store;
use crate::sim::TICK_MS;

/// Most drops on one world's floor; past it the oldest goes.
pub(crate) const MAX_DROPS: usize = 256;
/// Most connections a drop is held for.
const MAX_RESERVED: usize = 8;
/// How long a drop lies before it is gone: five minutes.
const LIFETIME_TICKS: u64 = 5 * 60 * 1000 / TICK_MS;
/// How long a drop a player let go of is theirs alone: two seconds.
const DROPPED_HOLD_TICKS: u64 = 2 * 1000 / TICK_MS;
/// How long loot is held for the players it was made for: half a minute (the lead's choice; the
/// bead gave no figure). C10 and C11 rely on it: a chest's or a boss's loot is not taken by others in that time.
const LOOT_HOLD_TICKS: u64 = 30 * 1000 / TICK_MS;
/// How long a walker whose bag had no room is left alone by a drop before it tries again, so a
/// full bag does not open the database every tick.
const RETRY_TICKS: u64 = 2;
/// A player takes a drop by standing this near it, in metres.
const WALK_OVER_M: f32 = 1.5;
/// A `Pickup` reaches this far, in metres (the Diablo camera clicks on drops).
const REACH_M: f32 = 3.0;
/// A player is shown the drops this near them, in blocks.
const SEE_BLOCKS: f32 = 48.0;

/// One item stack lying on the floor.
struct Lying {
    item: String,
    count: u16,
    at: [f32; 3],
    born: u64,
    /// the connections that may take it before `reserved_until`; empty: nobody is held back
    reserved_for: Vec<u64>,
    reserved_until: u64,
    /// the connection that let it go, until they have walked out of reach of it once: walking over
    /// it does not take it back (a `Pickup` still does)
    holder: Option<u64>,
    /// per connection, the tick before which walking over it is not tried again (no room last time)
    retry: HashMap<u64, u64>,
}

impl Lying {
    /// Whether `conn` may take it at `tick`.
    fn open_to(&self, conn: u64, tick: u64) -> bool {
        tick >= self.reserved_until || self.reserved_for.contains(&conn)
    }

    /// Whether it is held for someone at `tick`, and so not to be pushed out by a newer drop.
    fn held(&self, tick: u64) -> bool {
        !self.reserved_for.is_empty() && tick < self.reserved_until
    }
}

/// The items lying in one world.
#[derive(Default)]
pub(crate) struct Drops {
    next: u32,
    map: BTreeMap<u32, Lying>,
    /// what each connection has been shown: the drops it holds an `Appear` for
    told: HashMap<u64, BTreeSet<u32>>,
    /// the sim tick of the last step (or of the last `spawn_loot` or `DropItem`)
    clock: u64,
}

impl Drops {
    /// Puts `count` of `item` on the floor at `at` and returns its id. None, with nothing made, if
    /// the item is not one the server knows, `count` is 0, `at` is not finite, or the floor is full
    /// of held drops. At [`MAX_DROPS`] the oldest drop that is not held goes (its viewers are told
    /// by the next step); a held one is never pushed out, so nobody can spam drops to clear another
    /// player's loot.
    pub(crate) fn spawn(&mut self, item: &str, count: u16, at: [f32; 3]) -> Option<u32> {
        if count == 0 || !at.iter().all(|x| x.is_finite()) || trade::items().get(item).is_none() {
            return None;
        }
        if self.map.len() >= MAX_DROPS {
            let clock = self.clock;
            let oldest = self.map.iter().filter(|(_, d)| !d.held(clock)).min_by_key(|(i, d)| (d.born, **i)).map(|(i, _)| *i)?;
            self.map.remove(&oldest);
        }
        let mut id = self.next;
        while self.map.contains_key(&id) {
            id = id.wrapping_add(1);
        }
        self.next = id.wrapping_add(1);
        let drop = Lying { item: item.to_string(), count, at, born: self.clock, reserved_for: Vec::new(), reserved_until: 0, holder: None, retry: HashMap::new() };
        self.map.insert(id, drop);
        Some(id)
    }

    /// Whether a drop could be made now: the floor has room, or a drop that is not held to push out.
    fn has_room(&self) -> bool {
        self.map.len() < MAX_DROPS || self.map.values().any(|d| !d.held(self.clock))
    }

    /// Whether `n` more drops could be laid at `tick`: free places, plus drops not held that would be pushed out.
    pub(crate) fn room_for(&self, n: usize, tick: u64) -> bool {
        MAX_DROPS.saturating_sub(self.map.len()) + self.map.values().filter(|d| !d.held(tick)).count() >= n
    }

    /// Whether nothing is lying here and nobody is owed word of anything: the step has no work.
    pub(crate) fn is_idle(&self) -> bool {
        self.map.is_empty() && self.told.values().all(BTreeSet::is_empty)
    }

    /// Holds drop `id` for `conns` (at most [`MAX_RESERVED`] of them) until tick `until`.
    fn reserve(&mut self, id: u32, conns: &[u64], until: u64) {
        if let Some(d) = self.map.get_mut(&id) {
            d.reserved_for = conns.iter().copied().take(MAX_RESERVED).collect();
            d.reserved_until = until;
        }
    }

    /// How many drops lie here.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

impl WorldState {
    /// Puts `loot` (item, count) on the floor round `at`, one copy of it, held until half a minute
    /// has passed for the connections in `for_conns` (the first of them to reach a drop takes it;
    /// empty: nobody is held back). To give several players a copy each, call it once for each with
    /// `&[conn]`. The drops are spread a few centimetres so stacks do not lie on one another. Items
    /// the server does not know are left out, and so is any item when the floor is full of held
    /// drops (it cannot be laid; the caller keeps it).
    pub(crate) fn spawn_loot(&mut self, loot: &[(String, u16)], at: [f32; 3], for_conns: &[u64]) {
        self.drops.clock = self.sim_tick;
        let until = if for_conns.is_empty() { 0 } else { self.sim_tick + LOOT_HOLD_TICKS };
        let scale = self.cfg.scale();
        for (i, (item, count)) in loot.iter().enumerate() {
            // a spiral out from the middle: each drop a little further round than the last
            let angle = i as f32 * 2.399_963;
            let r = scale.blocks((0.03 * (i as f32 + 1.0)).min(0.2));
            let spot = [at[0] + r * angle.cos(), at[1], at[2] + r * angle.sin()];
            if let Some(id) = self.drops.spawn(item, *count, spot) {
                self.drops.reserve(id, for_conns, until);
            }
        }
    }

    /// A player used a prop (`ToServer::Use`, reach and rate already checked): a chest of a
    /// dungeon's encounters opens and gives its loot through `spawn_loot` (`world/encounters.rs`).
    pub(crate) fn prop_used(&mut self, conn: u64, prop: EntityId) {
        self.chest_used(conn, prop);
    }

    /// The drops' step, once per sim tick: what lay too long goes, players take the drops they
    /// stand on, and each player is told which drops came into view and which left it.
    pub(crate) fn drops_step(&mut self) {
        let tick = self.sim_tick;
        self.drops.clock = tick;
        self.drops.map.retain(|_, d| tick.saturating_sub(d.born) < LIFETIME_TICKS);
        // nobody is told of a drop that is not there, so nothing to say once the floor is bare
        // and every player has been told so
        if self.drops.is_idle() {
            self.drops.told.clear();
            return;
        }
        let mut lost = Vec::new();
        let reach2 = self.cfg.scale().blocks(WALK_OVER_M).powi(2);
        // players in connection order, so the first to reach a drop is the same on every run
        let mut conns: Vec<u64> = self.players.keys().copied().collect();
        conns.sort_unstable();
        // whoever let a drop go may walk over it again only once they have been out of its reach
        let players = &self.players;
        for d in self.drops.map.values_mut() {
            if let Some(h) = d.holder
                && !players.get(&h).and_then(|p| p.at).is_some_and(|a| dist2(a, d.at) <= reach2)
            {
                d.holder = None;
            }
        }
        let mut walkers = Vec::new();
        for (&id, d) in &self.drops.map {
            for conn in &conns {
                if d.holder == Some(*conn) {
                    continue;
                }
                let Some(p) = self.players.get(conn) else { continue };
                let near = p.at.is_some_and(|a| dist2(a, d.at) <= reach2);
                if near && p.account.is_some() && !p.dead && !p.witness && d.open_to(*conn, tick) && d.retry.get(conn).is_none_or(|t| tick >= *t) {
                    walkers.push((*conn, id));
                }
            }
        }
        for (conn, id) in walkers {
            self.take_drop(conn, id, true, &mut lost);
        }
        self.drops_sync(&mut lost);
        for conn in lost {
            self.leave(conn);
        }
    }

    /// Tells each player of the drops that came within [`SEE_BLOCKS`] and of those that left it or
    /// were taken, `MAX_DROP_CHANGES` to a message. A player not yet told of anything (just joined)
    /// is sent all that is near them. `lost` takes the connections that could not be written to.
    fn drops_sync(&mut self, lost: &mut Vec<u64>) {
        let see2 = SEE_BLOCKS * SEE_BLOCKS;
        let players = &self.players;
        self.drops.told.retain(|conn, _| players.contains_key(conn));
        for (conn, p) in &self.players {
            let Some(at) = p.at else { continue };
            let told = self.drops.told.entry(*conn).or_default();
            let mut changes = Vec::new();
            for id in told.iter() {
                if !self.drops.map.get(id).is_some_and(|d| dist2(at, d.at) <= see2) {
                    changes.push(DropChange::Gone { drop: *id });
                }
            }
            for (id, d) in &self.drops.map {
                if !told.contains(id) && dist2(at, d.at) <= see2 {
                    changes.push(DropChange::Appear { drop: *id, item: d.item.clone(), count: d.count, at: d.at });
                }
            }
            for chunk in changes.chunks(MAX_DROP_CHANGES) {
                // what is remembered follows what was queued, so a message that could not be sent is not counted
                if !Self::send_to(&p.tx, &ToClient::Drops(chunk.to_vec())) {
                    lost.push(*conn);
                    break;
                }
                for c in chunk {
                    match c {
                        DropChange::Appear { drop, .. } => told.insert(*drop),
                        DropChange::Gone { drop } => told.remove(drop),
                    };
                }
            }
        }
    }

    /// `conn` takes drop `id`: what fits goes in their bag. Judged here, for both the walk-over and
    /// `Pickup`: a signed-in player who is alive, a drop they may take, a bag with room for some.
    /// A whole drop taken is gone; part of one leaves the rest lying, shown afresh with its new
    /// count. Everyone who saw it is told it is gone; the taker is sent their bag and a toast.
    /// `walking` marks the walk-over, which is not tried again for a moment when the bag was full.
    /// Connections that could not be written to are added to `lost`.
    fn take_drop(&mut self, conn: u64, id: u32, walking: bool, lost: &mut Vec<u64>) {
        let tick = self.sim_tick;
        let Some(d) = self.drops.map.get(&id) else { return };
        if !d.open_to(conn, tick) {
            return;
        }
        let Some(p) = self.players.get(&conn) else { return };
        let Some(account) = p.account else { return };
        if p.dead || p.witness {
            return;
        }
        let (item, count, tx) = (d.item.clone(), d.count, p.tx.clone());
        let Some(store) = Store::open(&self.cfg, &self.db) else { return };
        let fitted = store.add_item(account, &item, u32::from(count)).unwrap_or(0);
        let snapshot = store.snapshot_message(account);
        drop(store);
        if fitted == 0 {
            if walking && let Some(d) = self.drops.map.get_mut(&id) {
                d.retry.insert(conn, tick + RETRY_TICKS);
            }
            return;
        }
        // `fitted` is at most `count`, which is a u16
        let left = count.saturating_sub(u16::try_from(fitted).unwrap_or(u16::MAX));
        if left == 0 {
            self.drops.map.remove(&id);
        } else if let Some(d) = self.drops.map.get_mut(&id) {
            d.count = left;
        }
        // those who saw it are told it is gone; what is left is shown again by the next sync
        for (c, told) in self.drops.told.iter_mut() {
            if told.remove(&id)
                && let Some(p) = self.players.get(c)
                && !Self::send_to(&p.tx, &ToClient::Drops(vec![DropChange::Gone { drop: id }]))
            {
                lost.push(*c);
            }
        }
        let name = trade::items().get(&item).map_or(item.as_str(), |i| i.name.as_str());
        let toast = ToClient::Notice { text: format!("Picked up {fitted} x {name}") };
        let sent = snapshot.is_none_or(|m| Self::send_to(&tx, &m)) && Self::send_to(&tx, &toast);
        if !sent {
            lost.push(conn);
        }
    }

    /// `ToServer::Pickup`: takes drop `id` if the sender is signed in, within their rate and within
    /// reach (3 m of where they stand), by the same rules as walking over it. Anything else is
    /// dropped with no reply: a client that clicks on a drop it cannot have is shown the true
    /// floor by the next sync.
    pub(crate) fn pickup(&mut self, conn: u64, now: f64, id: u32) {
        let Some(p) = self.players.get_mut(&conn) else { return };
        if p.account.is_none() || p.dead || !p.bucket.take(now) {
            return;
        }
        let Some(at) = p.at else { return };
        let reach2 = self.cfg.scale().blocks(REACH_M).powi(2);
        if !self.drops.map.get(&id).is_some_and(|d| dist2(at, d.at) <= reach2) {
            return;
        }
        let mut lost = Vec::new();
        self.take_drop(conn, id, false, &mut lost);
        for c in lost {
            self.leave(c);
        }
    }

    /// `ToServer::DropItem`: takes up to `count` of the bag's `item` out and lays it at the sender's
    /// feet, theirs alone for two seconds. They do not take it back by walking over it until they
    /// have stepped out of its reach once (`Pickup` still does). Judged as the other item messages
    /// are: a signed-in player (not a witness, who takes none either) within their edit rate, a well
    /// formed item. The item leaves the bag
    /// only if the drop can be made (a finite spot, room on the floor). The sender is sent their
    /// bag whatever came of it.
    pub(crate) fn drop_item(&mut self, conn: u64, now: f64, item: String, count: u16) {
        let Some(p) = self.players.get_mut(&conn) else { return };
        let Some(account) = p.account else { return };
        if !wire::sane_drop_item(&item, count) || p.dead || p.witness || !p.bucket.take(now) {
            return;
        }
        let (at, tx) = (p.at, p.tx.clone());
        let Some(store) = Store::open(&self.cfg, &self.db) else { return };
        self.drops.clock = self.sim_tick;
        // a thing the server cannot show is not taken out of the bag to vanish: the spot, the
        // item and the room on the floor are looked at first
        let spot = at.filter(|a| a.iter().all(|x| x.is_finite()) && trade::items().get(&item).is_some() && self.drops.has_room());
        if let Some(at) = spot {
            let out = store.remove_item(account, &item, u32::from(count)).unwrap_or(0);
            if out > 0 {
                let held = self.sim_tick + DROPPED_HOLD_TICKS;
                // `out` is at most `count`, which is a u16
                match self.drops.spawn(&item, u16::try_from(out).unwrap_or(u16::MAX), at) {
                    Some(id) => {
                        self.drops.reserve(id, &[conn], held);
                        if let Some(d) = self.drops.map.get_mut(&id) {
                            d.holder = Some(conn);
                        }
                    }
                    // the checks above should have made this impossible; if not, nothing is lost
                    None => {
                        store.add_item(account, &item, out);
                    }
                }
            }
        }
        let snapshot = store.snapshot_message(account);
        drop(store);
        if let Some(m) = snapshot
            && !Self::send_to(&tx, &m)
        {
            self.leave(conn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Message, PROTOCOL, ToServer, mpsc};

    /// Where the test player stands, and the account that owns the bag.
    const AT: [f32; 3] = [0.5, 3.0, 0.5];
    const ACCOUNT: u64 = 9;

    fn open(name: &str) -> WorldState {
        let dir = std::env::temp_dir().join(format!("vox-drops-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join(format!("{name}.db"));
        let bags = dir.join(format!("{name}-bags.db"));
        for p in [&db, &bags] {
            let _ = std::fs::remove_file(p);
        }
        let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
        c.name = "unit".into();
        c.bag_db = Some(bags);
        c.edit_rate = 1000.0;
        WorldState::open(c).unwrap()
    }

    /// Joins `conn` (named by their number) as `account`, standing at `AT`.
    fn join(s: &mut WorldState, conn: u64, account: Option<u64>) -> mpsc::Receiver<Message> {
        let (tx, rx) = mpsc::channel(16_384);
        s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], account, Some(AT), None);
        s.players.get_mut(&conn).unwrap().at = Some(AT);
        rx
    }

    fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Message::Binary(b) = m {
                out.push(wire::decode(&b).unwrap());
            }
        }
        out
    }

    /// The changes of every `Drops` message in `got`, one list each.
    fn drop_messages(got: &[ToClient]) -> Vec<Vec<DropChange>> {
        got.iter().filter_map(|m| if let ToClient::Drops(v) = m { Some(v.clone()) } else { None }).collect()
    }

    fn bag(s: &WorldState) -> vox_core::inventory::Inventory {
        Store::open(&s.cfg, &s.db).and_then(|st| st.load(ACCOUNT)).expect("the bag reads")
    }

    fn give(s: &WorldState, id: &str, n: u32) {
        assert_eq!(Store::open(&s.cfg, &s.db).unwrap().add_item(ACCOUNT, id, n), Some(n));
    }

    /// A spot `blocks` east of the player.
    fn east(blocks: f32) -> [f32; 3] {
        [AT[0] + blocks, AT[1], AT[2]]
    }

    /// `message_at` drops a witness's `DropItem` before it gets here; this is the function's own
    /// refusal, as `take_drop` has one.
    #[test]
    fn drops_kept_in_the_bag_of_a_witnesss_account() {
        let mut s = open("witness-drop");
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        give(&s, "apple", 3);
        s.players.get_mut(&1).unwrap().witness = true;
        received(&mut rx);
        s.drop_item(1, 1.0, "apple".into(), 3);
        assert_eq!((bag(&s).count("apple"), s.drops.len()), (3, 0));
        assert!(received(&mut rx).is_empty(), "no bag is sent to a witness");
    }

    #[test]
    fn drops_walking_over_one_takes_it() {
        let mut s = open("walk");
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        // 20 blocks (5 m) away: seen, not taken
        s.drops.spawn("apple", 3, east(20.0));
        s.sim_run(1);
        let got = received(&mut rx);
        assert!(matches!(drop_messages(&got).as_slice(), [v] if matches!(v.as_slice(), [DropChange::Appear { count: 3, .. }])), "{got:?}");
        assert_eq!(bag(&s).count("apple"), 0);
        // within 1.5 m (6 blocks): taken, and the viewer is told
        s.players.get_mut(&1).unwrap().at = Some(east(16.0));
        s.sim_run(1);
        let got = received(&mut rx);
        assert_eq!(s.drops.len(), 0);
        assert_eq!(bag(&s).count("apple"), 3);
        assert_eq!(drop_messages(&got), vec![vec![DropChange::Gone { drop: 0 }]]);
        assert!(got.iter().any(|m| matches!(m, ToClient::Inventory { .. })), "the taker is sent their bag");
        assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text == "Picked up 3 x Apple")), "{got:?}");
    }

    #[test]
    fn drops_a_joining_player_is_sent_the_near_ones_in_chunks_of_64() {
        let mut s = open("chunks");
        for _ in 0..100 {
            s.drops.spawn("apple", 1, east(20.0));
        }
        // one more past the sight of the player
        s.drops.spawn("apple", 1, east(200.0));
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.sim_run(1);
        let msgs = drop_messages(&received(&mut rx));
        let sizes: Vec<usize> = msgs.iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![64, 36]);
        assert!(msgs.iter().flatten().all(|c| matches!(c, DropChange::Appear { .. })));
        // nothing is sent again while nothing changes
        s.sim_run(1);
        assert!(drop_messages(&received(&mut rx)).is_empty());
        // out of range is Gone, in 64s
        s.players.get_mut(&1).unwrap().at = Some(east(190.0));
        s.sim_run(1);
        let sizes: Vec<usize> = drop_messages(&received(&mut rx)).iter().map(Vec::len).collect();
        assert_eq!(sizes.iter().sum::<usize>(), 101, "the 100 that were shown go; the far one now is");
        assert!(sizes.iter().all(|n| *n <= MAX_DROP_CHANGES));
    }

    #[test]
    fn drops_a_full_bag_leaves_the_item_on_the_floor() {
        let mut s = open("full");
        // 24 swords fill the 24 stacks of one bag
        assert_eq!(Store::open(&s.cfg, &s.db).unwrap().add_item(ACCOUNT, "iron_sword", 30), Some(24));
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.drops.spawn("apple", 2, AT);
        s.sim_run(3);
        assert_eq!(s.drops.len(), 1, "no room: it stays");
        assert_eq!(bag(&s).count("apple"), 0);
        let got = received(&mut rx);
        assert!(!got.iter().any(|m| matches!(m, ToClient::Inventory { .. } | ToClient::Notice { .. })), "{got:?}");
        assert!(drop_messages(&got).iter().flatten().all(|c| matches!(c, DropChange::Appear { .. })));
        // room made, it is taken
        Store::open(&s.cfg, &s.db).unwrap().remove_item(ACCOUNT, "iron_sword", 1);
        s.sim_run(3);
        assert_eq!(s.drops.len(), 0);
        assert_eq!(bag(&s).count("apple"), 2);
    }

    #[test]
    fn drops_pickup_needs_reach_and_a_far_one_is_dropped() {
        let mut s = open("reach");
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        let far = s.drops.spawn("apple", 1, east(40.0)).unwrap();
        s.message_at(1, ToServer::Pickup { drop: far }, 100.0);
        assert_eq!(s.drops.len(), 1, "10 m is out of reach");
        assert_eq!(bag(&s).count("apple"), 0);
        assert!(received(&mut rx).is_empty(), "no reply");
        // 10 blocks (2.5 m) is past the walk-over but within reach
        let near = s.drops.spawn("apple", 1, east(10.0)).unwrap();
        s.message_at(1, ToServer::Pickup { drop: near }, 100.0);
        assert_eq!(bag(&s).count("apple"), 1);
        assert_eq!(s.drops.len(), 1);
        // an id that is not there takes nothing
        s.message_at(1, ToServer::Pickup { drop: 999 }, 100.0);
        assert_eq!(s.drops.len(), 1);
        // a guest has no bag: a drop at their feet stays, as it would for reach alone
        let mut guest_rx = join(&mut s, 2, None);
        received(&mut guest_rx);
        let here = s.drops.spawn("apple", 1, AT).unwrap();
        s.message_at(2, ToServer::Pickup { drop: here }, 100.0);
        assert!(s.drops.map.contains_key(&here), "a guest is refused");
        assert_eq!(bag(&s).count("apple"), 1);
    }

    #[test]
    fn drops_the_oldest_goes_past_the_cap() {
        let mut s = open("cap");
        let ids: Vec<u32> = (0..MAX_DROPS + 44).map(|_| s.drops.spawn("apple", 1, east(100.0)).unwrap()).collect();
        assert_eq!(s.drops.len(), MAX_DROPS);
        assert!(!s.drops.map.contains_key(&ids[0]) && !s.drops.map.contains_key(&ids[43]));
        assert!(s.drops.map.contains_key(&ids[44]));
        // unknown items, no count and a stray position make nothing
        assert!(s.drops.spawn("no_such_item", 1, AT).is_none());
        assert!(s.drops.spawn("apple", 0, AT).is_none());
        assert!(s.drops.spawn("apple", 1, [f32::NAN, 0.0, 0.0]).is_none());
        // and they lie five minutes
        s.sim_run(u32::try_from(LIFETIME_TICKS).unwrap());
        assert_eq!(s.drops.len(), 0);
    }

    #[test]
    fn drops_held_ones_are_not_pushed_out_at_the_cap() {
        let mut s = open("cap-held");
        let ids: Vec<u32> = (0..MAX_DROPS).map(|_| s.drops.spawn("apple", 1, east(100.0)).unwrap()).collect();
        for id in &ids[..10] {
            s.drops.reserve(*id, &[7], 100);
        }
        for _ in 0..100 {
            s.drops.spawn("apple", 1, east(100.0)).unwrap();
        }
        assert_eq!(s.drops.len(), MAX_DROPS);
        assert!(ids[..10].iter().all(|id| s.drops.map.contains_key(id)), "held drops stay");
        assert!(!s.drops.map.contains_key(&ids[10]), "the oldest that is not held goes");
        // with every drop held, a new one is refused rather than pushing one out
        for id in ids.iter().chain(s.drops.map.keys().copied().collect::<Vec<_>>().iter()) {
            s.drops.reserve(*id, &[7], 100);
        }
        assert!(s.drops.spawn("apple", 1, AT).is_none());
        assert_eq!(s.drops.len(), MAX_DROPS);
        // and a player's DropItem then keeps the item in the bag
        give(&s, "apple", 3);
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 2 }, 100.0);
        assert_eq!(bag(&s).count("apple"), 3);
        assert_eq!(s.drops.len(), MAX_DROPS);
        assert!(received(&mut rx).iter().any(|m| matches!(m, ToClient::Inventory { .. })), "still told what they hold");
    }

    #[test]
    fn drops_a_stray_position_keeps_the_item_in_the_bag() {
        let mut s = open("stray");
        give(&s, "apple", 3);
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.players.get_mut(&1).unwrap().at = Some([f32::NAN, 3.0, 0.5]);
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 2 }, 100.0);
        assert_eq!(bag(&s).count("apple"), 3);
        assert_eq!(s.drops.len(), 0);
    }

    #[test]
    fn drops_tick_with_every_sim_flag_off() {
        let mut s = open("flags-off");
        s.cfg.fire = false;
        s.cfg.snow = false;
        s.cfg.wet = false;
        s.cfg.decay = false;
        s.cfg.circuits = false;
        s.cfg.reactions = false;
        s.cfg.water = false;
        let behind = |s: &mut WorldState| s.sim_at = std::time::Instant::now() - std::time::Duration::from_millis(TICK_MS * 2 + 10);
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        behind(&mut s);
        s.sim_step();
        assert_eq!(s.sim_tick, 0, "a bare floor and no sims: nothing to run");
        s.drops.spawn("apple", 2, east(20.0));
        behind(&mut s);
        s.sim_step();
        assert!(s.sim_tick > 0);
        assert!(matches!(drop_messages(&received(&mut rx)).as_slice(), [v] if matches!(v.as_slice(), [DropChange::Appear { .. }])));
        s.players.get_mut(&1).unwrap().at = Some(east(16.0));
        behind(&mut s);
        s.sim_step();
        assert_eq!(s.drops.len(), 0);
        assert_eq!(bag(&s).count("apple"), 2);
        // the Gone has gone out too, so the step goes idle again
        assert!(s.drops.is_idle());
    }

    #[test]
    fn drops_a_reserved_one_waits_for_its_players() {
        let mut s = open("reserve");
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.spawn_loot(&[("apple".to_string(), 1), ("wheat".to_string(), 2)], AT, &[7]);
        let spots: Vec<[f32; 3]> = s.drops.map.values().map(|d| d.at).collect();
        assert_ne!(spots[0], spots[1], "the stacks are spread");
        s.sim_run(2);
        assert_eq!(s.drops.len(), 2, "held for connection 7");
        s.sim_run(u32::try_from(LOOT_HOLD_TICKS).unwrap());
        assert_eq!(s.drops.len(), 0, "anyone after the hold");
        assert_eq!((bag(&s).count("apple"), bag(&s).count("wheat")), (1, 2));
    }

    #[test]
    fn drops_a_dropped_item_lies_at_the_feet_and_the_dropper_leaves_it_for_others() {
        let mut s = open("drop");
        give(&s, "apple", 5);
        let mut rx = join(&mut s, 1, Some(ACCOUNT));
        received(&mut rx);
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 2 }, 100.0);
        assert_eq!(bag(&s).count("apple"), 3);
        assert_eq!(s.drops.len(), 1);
        let got = received(&mut rx);
        assert!(got.iter().any(|m| matches!(m, ToClient::Inventory { .. })));
        // well past the two seconds, the dropper standing on it does not take it back
        s.sim_run(10);
        assert_eq!(s.drops.len(), 1, "not walked back over by whoever let it go");
        assert_eq!(bag(&s).count("apple"), 3);
        // another player walking up takes it once the two seconds are over
        let mut rx2 = join(&mut s, 2, Some(ACCOUNT + 1));
        received(&mut rx2);
        s.sim_run(1);
        assert_eq!(s.drops.len(), 0);
        assert_eq!(Store::open(&s.cfg, &s.db).unwrap().load(ACCOUNT + 1).unwrap().count("apple"), 2);
        // the second player is out of the way; the dropper steps off and back, and takes theirs
        s.players.get_mut(&2).unwrap().at = Some(east(100.0));
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 1 }, 100.0);
        s.sim_run(6);
        assert_eq!(s.drops.len(), 1);
        s.players.get_mut(&1).unwrap().at = Some(east(20.0));
        s.sim_run(1);
        s.players.get_mut(&1).unwrap().at = Some(AT);
        s.sim_run(1);
        assert_eq!(s.drops.len(), 0);
        assert_eq!(bag(&s).count("apple"), 3);
        // Pickup works at once, even standing on it
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 1 }, 100.0);
        let id = *s.drops.map.keys().next().unwrap();
        s.message_at(1, ToServer::Pickup { drop: id }, 100.0);
        assert_eq!((s.drops.len(), bag(&s).count("apple")), (0, 3));
        // more than the bag has takes what it holds; a thing that is not an item, or none of it, change nothing
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 50 }, 100.0);
        assert_eq!(bag(&s).count("apple"), 0, "what it holds goes");
        s.message_at(1, ToServer::DropItem { item: "no_such_item".into(), count: 1 }, 100.0);
        s.message_at(1, ToServer::DropItem { item: "apple".into(), count: 0 }, 100.0);
        assert_eq!(s.drops.len(), 1);
    }
}
