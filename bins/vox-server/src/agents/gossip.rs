//! Village gossip (docs/design/ai-navigation.md section 5): a dialogue's `gossip` effect makes
//! the agent remember a flag about the player, as `remember` does, and after [`DELAY`] ticks every
//! other kind of talker within [`RADIUS`] blocks of where it was told remembers
//! `heard_<flag>` about the same player. A reputation so spreads through a village at walking
//! pace without a number to balance; dialogue conditions read it as a flag. A world holds at most
//! [`MAX_PENDING`] undelivered items, and a listener never hears of what its own def was told.

use vox_core::dialogue::GOSSIP_PREFIX;

use super::dist2;
use super::memory::{Who, now_secs};
use super::tick::AgentWorld;

/// Ticks before the neighbours hear (a minute: a tick is 0.1 s).
pub(crate) const DELAY: u64 = 600;
/// How far the news carries from the teller, in blocks (32 m).
pub(crate) const RADIUS: f32 = 128.0;
/// Most items waiting at once; past it the oldest is dropped.
pub(crate) const MAX_PENDING: usize = 64;

struct Item {
    due: u64,
    def: String,
    at: [f32; 3],
    who: Who,
    flag: String,
}

/// News waiting to be passed on.
#[derive(Default)]
pub(crate) struct Gossip {
    pending: Vec<Item>,
}

impl Gossip {
    /// The agent of `def` at `at` told `flag` about `who` at tick `now`.
    pub(crate) fn tell(&mut self, def: &str, at: [f32; 3], who: Who, flag: &str, now: u64) {
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(Item { due: now + DELAY, def: def.to_string(), at, who, flag: flag.to_string() });
    }
}

impl AgentWorld {
    /// Passes on the news that is due at tick `tick`.
    pub(crate) fn deliver_gossip(&mut self, tick: u64) {
        if self.gossip.pending.iter().all(|i| i.due > tick) {
            return;
        }
        let (due, wait): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.gossip.pending).into_iter().partition(|i| i.due <= tick);
        self.gossip.pending = wait;
        let now = now_secs();
        for item in due {
            let heard = format!("{GOSSIP_PREFIX}{}", item.flag);
            for def in self.agents.talkers_near(item.at, RADIUS, &item.def) {
                self.memory.set(&def, item.who, &heard, true, now);
            }
        }
    }
}

impl super::Agents {
    /// The defs of the live agents with a dialogue within `r` blocks of `at`, other than `except`.
    pub(crate) fn talkers_near(&self, at: [f32; 3], r: f32, except: &str) -> Vec<String> {
        let mut defs: Vec<String> = self
            .live
            .values()
            .filter(|l| l.def != except && dist2(l.mover.at(), at) <= r * r)
            .filter(|l| self.files.defs.defs.get(&l.def).is_some_and(|d| d.dialogue.is_some()))
            .map(|l| l.def.clone())
            .collect();
        defs.sort();
        defs.dedup();
        defs
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vox_core::entity::EntityId;

    use super::super::tests::{WALKER, villager};
    use super::super::AgentFiles;
    use super::*;

    /// Two talkers beside each other and one far off, and a dumb animal with no dialogue.
    fn world() -> AgentWorld {
        let dlg = |id: &str| format!(r#"{{"dialogue":"{id}","version":1,"start":["n"],"nodes":{{"n":{{"line":"hi"}}}}}}"#);
        let def = |id: &str, talk: bool| {
            let d = if talk { format!(r#","dialogue":"{id}""#) } else { String::new() };
            format!(r#"{{"id":"{id}","name":"{id}","look":"none","profile":"walker","brain":"idle","speed":1.0{d}}}"#)
        };
        let mut s = BTreeMap::new();
        s.insert("agents/defs.json".to_string(), format!(r#"{{"version":1,"agents":[{},{},{},{}]}}"#, def("a", true), def("b", true), def("far", true), def("cow", false)));
        s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
        s.insert("agents/brains/idle.json".to_string(), r#"{"brain":"idle","version":1,"root":{"wait":5}}"#.into());
        for id in ["a", "b", "far"] {
            s.insert(format!("agents/dialogue/{id}.json"), dlg(id));
        }
        let mut w = AgentWorld::new(AgentFiles::from_sources(s).expect("files"), &[], None, &[], "t");
        let at = |x: f32| [x, 1.0, 0.5];
        let placed: Vec<(u32, &str, [f32; 3])> = vec![(1, "a", at(0.5)), (2, "b", at(20.5)), (3, "far", at(900.5)), (4, "cow", at(8.5))];
        let agents: Vec<_> = placed.iter().map(|(id, def, p)| (*id, *p, villager_of(def, *p))).collect();
        w.agents.sync(agents.iter().map(|(id, p, a)| (EntityId(*id), *p, a)), &|_| false, 0);
        w
    }

    fn villager_of(def: &str, at: [f32; 3]) -> vox_core::agent::Agent {
        let mut a = villager(at, 8.0);
        a.def = def.to_string();
        a
    }

    #[test]
    fn news_reaches_the_near_talkers_after_the_delay_and_not_the_teller() {
        let mut w = world();
        let who = Who::Account(5);
        w.gossip.tell("a", [0.5, 1.0, 0.5], who, "helped", 100);
        w.deliver_gossip(100 + DELAY - 1);
        assert!(!w.memory.has("b", who, "heard_helped"), "not before the delay");
        w.deliver_gossip(100 + DELAY);
        assert!(w.memory.has("b", who, "heard_helped"), "the near neighbour hears");
        assert!(!w.memory.has("a", who, "heard_helped"), "the teller is not told its own news");
        assert!(!w.memory.has("far", who, "heard_helped"), "900 blocks is beyond the village");
        assert!(!w.memory.has("cow", who, "heard_helped"), "an animal has no dialogue to hear it in");
        assert!(!w.memory.has("b", Who::Account(6), "heard_helped"), "only about that player");
    }
}
