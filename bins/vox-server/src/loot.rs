//! Loot from dead agents (docs/design/items.md): the one place an agent's drops are rolled. The
//! death hook (`WorldState::on_agent_died`) reports an `AgentDied`; this rolls the dead agent's
//! table from `data/loot.json` and lays it at the corpse through `spawn_loot`. Nothing here
//! touches a bag: loot reaches a player by the drops' pickup.

use std::sync::OnceLock;

use vox_art::Rng;
use vox_core::combat::Who;
use vox_core::loot::Loot;

use crate::WorldState;
use crate::agents::trade;
use crate::world::combat::AgentDied;

/// The def whose death is shared: each party member near it gets their own copy of its loot.
const BOSS_DEF: &str = "crypt_lord";

/// The loot file, checked once per server (its checks are `vox-core`'s `loot` tests, so a bad file
/// is a bug in the build, not in a world).
fn loot() -> &'static Loot {
    static LOOT: OnceLock<Loot> = OnceLock::new();
    LOOT.get_or_init(|| Loot::from_json(include_str!("../../../data/loot.json"), trade::items()).expect("data/loot.json checks"))
}

/// Splits each merged count into stacks no bigger than the item's own, since a roll may merge
/// equal items past one stack (`Table::roll`).
fn stacks(rolled: Vec<(String, u16)>) -> Vec<(String, u16)> {
    let mut out = Vec::new();
    for (item, count) in rolled {
        // an item the server does not know has no drop to make; `spawn_loot` would skip it too
        let Some(stack) = trade::items().get(&item).map(|i| i.stack.max(1)) else { continue };
        let mut left = count;
        while left > 0 {
            let n = left.min(stack);
            out.push((item.clone(), n));
            left -= n;
        }
    }
    out
}

/// Rolls the loot of the agent that died in `ev` and puts it at its feet. Who may take it first
/// is the killer and their party; see [`WorldState::loot_takers`]. An agent whose def has no table
/// drops nothing.
pub(crate) fn drop_for_death(world: &mut WorldState, ev: &AgentDied) {
    let Some(table) = loot().for_agent(&ev.def) else { return };
    // the draw depends on the world, the agent and the tick only, so a test gets the same loot
    let seed = u64::from(world.sim_seed) ^ u64::from(ev.agent).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ world.sim_tick.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let rolled = stacks(table.roll(&mut Rng::new(seed)));
    if rolled.is_empty() {
        return;
    }
    // a witness's kill gives nothing, as it earns no quest credit (`kill_credit`)
    let Some(takers) = world.loot_takers(ev) else { return };
    // A dead agent has no way to keep what a full floor refuses, so a stack `spawn_loot` cannot lay
    // is lost; that is accepted. For the boss it would be uneven (the first members get a copy and
    // the later ones none), so say so.
    if ev.def == BOSS_DEF {
        let want = rolled.len() * takers.len();
        if !world.drops.room_for(want, world.sim_tick) {
            tracing::warn!("{}: the floor is full; the {} drops of {} copies of {}'s loot are not all laid", world.cfg.name, want, takers.len(), ev.def);
        }
        // one roll, a copy for each: nobody near the boss is left without a share
        for conn in takers {
            world.spawn_loot(&rolled, ev.at, &[conn]);
        }
    } else {
        world.spawn_loot(&rolled, ev.at, &takers);
    }
}

impl WorldState {
    /// The connections a death's loot is for, or none at all (`None`) when a witness made the kill.
    /// `ev.nearby_conns` is everyone within 40 blocks, so when a player made the kill, only their
    /// connection and the connections of the players in their party stay. Any other killer leaves
    /// the whole list. A party is found by account (`party_of`); a guest has no account, so their
    /// party is themselves. The killer comes first, even from beyond 40 blocks (an arrow from far
    /// off): a drop is held for at most 8 connections, in list order, so the killer's claim is
    /// never the one cut. For the boss it also means a ranger who kills it from afar still gets
    /// their copy; the rest of its list is the near party members.
    fn loot_takers(&self, ev: &AgentDied) -> Option<Vec<u64>> {
        let Some(Who::Player(pid)) = ev.killer else { return Some(ev.nearby_conns.clone()) };
        let Some((&killer_conn, killer)) = self.players.iter().find(|(_, p)| p.id == pid) else { return Some(ev.nearby_conns.clone()) };
        if killer.witness {
            return None;
        }
        let party = killer.account.and_then(|a| self.party_of.get(&a));
        let mut out: Vec<u64> = ev
            .nearby_conns
            .iter()
            .copied()
            .filter(|c| *c == killer_conn || party.is_some() && self.players.get(c).and_then(|p| p.account).and_then(|a| self.party_of.get(&a)) == party)
            .collect();
        out.retain(|c| *c != killer_conn);
        out.insert(0, killer_conn);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Message, PROTOCOL, mpsc};
    use vox_core::wire::{DropChange, ToClient};

    const AT: [f32; 3] = [0.5, 3.0, 0.5];
    /// Where the dead agent lay: 20 blocks (5 m) from `AT`, seen but not walked over.
    const CORPSE: [f32; 3] = [20.5, 3.0, 0.5];

    fn open(name: &str) -> WorldState {
        let dir = std::env::temp_dir().join(format!("vox-loot-unit-{}", std::process::id()));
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

    /// Joins `conn` as account `conn + 100`, standing at `AT`.
    fn join(s: &mut WorldState, conn: u64) -> mpsc::Receiver<Message> {
        let (tx, rx) = mpsc::channel(16_384);
        s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(conn + 100), Some(AT), None);
        s.players.get_mut(&conn).unwrap().at = Some(AT);
        rx
    }

    /// The (item, count) of every drop that appeared in the messages queued for `rx`, in order.
    fn appeared(rx: &mut mpsc::Receiver<Message>) -> Vec<(String, u16)> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Message::Binary(b) = m
                && let Ok(ToClient::Drops(v)) = vox_core::wire::decode(&b)
            {
                out.extend(v.into_iter().filter_map(|c| match c {
                    DropChange::Appear { item, count, .. } => Some((item, count)),
                    _ => None,
                }));
            }
        }
        out
    }

    fn died(s: &WorldState, def: &str, killer_conn: u64, nearby: Vec<u64>) -> AgentDied {
        AgentDied { agent: 7, def: def.into(), at: CORPSE, killer: Some(Who::Player(s.players[&killer_conn].id)), nearby_conns: nearby }
    }

    fn count_of(s: &WorldState, conn: u64, item: &str) -> u32 {
        let account = s.players[&conn].account.unwrap();
        crate::inventory::Store::open(&s.cfg, &s.db).and_then(|st| st.load(account)).expect("the bag reads").count(item)
    }

    #[test]
    fn loot_a_dead_skeleton_drops_the_same_loot_each_time() {
        let run = |name| {
            let mut s = open(name);
            let mut rx = join(&mut s, 1);
            appeared(&mut rx);
            let ev = died(&s, "crypt_skeleton", 1, vec![1]);
            drop_for_death(&mut s, &ev);
            s.sim_run(1);
            appeared(&mut rx)
        };
        let (a, b) = (run("same-a"), run("same-b"));
        assert!(!a.is_empty(), "a skeleton always rolls at least once");
        assert_eq!(a, b);
        // and it is what the table gives for that draw
        let seed = u64::from(open("seed").sim_seed) ^ 7u64.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let want = stacks(loot().for_agent("crypt_skeleton").unwrap().roll(&mut Rng::new(seed)));
        let mut got = a.clone();
        let mut want_sorted = want;
        got.sort();
        want_sorted.sort();
        assert_eq!(got, want_sorted);
    }

    #[test]
    fn loot_an_unknown_def_drops_nothing() {
        let mut s = open("unknown");
        let mut rx = join(&mut s, 1);
        appeared(&mut rx);
        let ev = died(&s, "no_such_def", 1, vec![1]);
        drop_for_death(&mut s, &ev);
        assert_eq!(s.drops.len(), 0);
        s.sim_run(1);
        assert!(appeared(&mut rx).is_empty());
    }

    #[test]
    fn loot_counts_past_a_stack_are_split() {
        let got = stacks(vec![("iron_sword".into(), 3), ("coin_copper".into(), 5)]);
        assert_eq!(got, vec![("iron_sword".into(), 1), ("iron_sword".into(), 1), ("iron_sword".into(), 1), ("coin_copper".into(), 5)]);
    }

    #[test]
    fn loot_the_boss_gives_each_party_member_a_copy_and_a_stranger_none() {
        let mut s = open("boss");
        let mut rxs: Vec<_> = (1..=3).map(|c| join(&mut s, c)).collect();
        let before: Vec<u32> = (1..=3).map(|c| count_of(&s, c, "coin_copper")).collect();
        // 1 and 2 are a party; 3 stands as near but is not in it
        s.party_of.insert(101, 0);
        s.party_of.insert(102, 0);
        let ev = died(&s, "crypt_lord", 1, vec![1, 2, 3]);
        drop_for_death(&mut s, &ev);
        // the same roll twice: the table's own count of drops for the seed, once for each member
        let seed = u64::from(s.sim_seed) ^ 7u64.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ s.sim_tick.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let copy = stacks(loot().for_agent("crypt_lord").unwrap().roll(&mut Rng::new(seed)));
        assert_eq!(s.drops.len(), copy.len() * 2, "two copies, one for each party member");
        // everyone walks onto the corpse; only those the loot is held for can take it
        for c in 1..=3 {
            s.players.get_mut(&c).unwrap().at = Some(CORPSE);
        }
        s.sim_run(1);
        for rx in &mut rxs {
            appeared(rx);
        }
        let gained = |s: &WorldState, c: u64| count_of(s, c, "coin_copper") - before[c as usize - 1];
        let coins: u32 = copy.iter().filter(|(i, _)| i == "coin_copper").map(|(_, n)| u32::from(*n)).sum();
        assert_eq!((gained(&s, 1), gained(&s, 2)), (coins, coins), "the same roll for both");
        assert_eq!(gained(&s, 3), 0, "a stranger gets none while the loot is held");
    }

    #[test]
    fn party_listed_first_gets_the_boss_copy_for_an_account_in_two() {
        let mut s = open("two-parties");
        let _rxs: Vec<_> = (1..=2).map(|c| join(&mut s, c)).collect();
        // 101 is in this instance's party with 102, and in an older one with 500, listed after
        s.set_parties(&[vec![101, 102], vec![101, 500]]);
        for (killer, other) in [(1, 2), (2, 1)] {
            assert_eq!(s.loot_takers(&died(&s, "crypt_lord", killer, vec![1, 2])), Some(vec![killer, other]));
        }
    }

    #[test]
    fn loot_ordinary_loot_is_held_for_the_killers_party_only() {
        let mut s = open("ordinary");
        let _rxs: Vec<_> = (1..=3).map(|c| join(&mut s, c)).collect();
        s.party_of.insert(101, 4);
        s.party_of.insert(102, 4);
        assert_eq!(s.loot_takers(&died(&s, "crypt_skeleton", 1, vec![1, 2, 3])), Some(vec![1, 2]));
        // the killer comes first, however high their connection, and even from beyond 40 blocks
        assert_eq!(s.loot_takers(&died(&s, "crypt_skeleton", 2, vec![1, 2, 3])), Some(vec![2, 1]));
        assert_eq!(s.loot_takers(&died(&s, "crypt_skeleton", 2, vec![1, 3])), Some(vec![2, 1]));
        // and so does the boss's: a ranger's kill from beyond 40 blocks still has their copy
        assert_eq!(s.loot_takers(&died(&s, "crypt_lord", 2, vec![1, 3])), Some(vec![2, 1]));
        // no party: the killer alone
        s.party_of.clear();
        assert_eq!(s.loot_takers(&died(&s, "crypt_skeleton", 1, vec![1, 2, 3])), Some(vec![1]));
        // a kill by an agent leaves the whole list
        let by_agent = AgentDied { killer: Some(Who::Agent(9)), ..died(&s, "crypt_skeleton", 1, vec![1, 2, 3]) };
        assert_eq!(s.loot_takers(&by_agent), Some(vec![1, 2, 3]));
    }

    #[test]
    fn loot_a_witness_kill_drops_nothing() {
        let mut s = open("witness");
        let _rxs: Vec<_> = (1..=2).map(|c| join(&mut s, c)).collect();
        s.players.get_mut(&1).unwrap().witness = true;
        for def in ["crypt_skeleton", "crypt_lord"] {
            let ev = died(&s, def, 1, vec![2]);
            assert_eq!(s.loot_takers(&ev), None);
            drop_for_death(&mut s, &ev);
        }
        assert_eq!(s.drops.len(), 0);
    }
}
