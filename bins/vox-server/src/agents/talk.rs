//! Talking to agents (docs/design/ai-navigation.md section 5): a player near an agent whose def
//! names a dialogue sends `ToServer::Talk`; the world runs the dialogue from its start for that
//! player alone and sends `ToClient::Dialogue` with the line and the choices offered. The player
//! answers with `Choose`, or ends it with `TalkEnd`, or walks more than [`TALK_LEAVE`] away. While
//! a player talks to it, the agent stands still and faces them (`Agents::step`). A player talks to
//! one agent at a time; an agent may talk to many players, each in their own place in the graph.
//!
//! Everything a client sends is checked here: the agent is live and has a dialogue, the player is
//! within [`TALK_REACH`], the choice is one that was offered, and talks and choices take tokens
//! from the player's use rate.
//!
//! The quest effects of a dialogue (`start_quest`, `quest_advance`, `give_item`, `take_item`) are
//! acted on here, and so are the world's quest events (`quest_reach`, `quest_objective`,
//! `quest_killed`, `quest_gained`) and the payment of a finished quest's reward. The book is in
//! `quests.rs`; the bag is `inventory.rs`'s, one shared bag (`<data>/bags.db` on a host). A reward
//! and an item are given only where that bag is on disk (`bag_lasting`): an instance with no
//! `bag_db` would write it to memory and lose it, so there the reward waits (done, unpaid) and is
//! paid at the next join, talk or answer in a world that can keep it.

use std::collections::BTreeSet;

use vox_core::dialogue::{Dialogue, Effect, Facts};
use vox_core::entity::EntityId;
use vox_core::in_blocks;
use vox_core::inventory::{COIN_ITEM, Inventory};
use vox_core::quest::{QuestBook, QuestEvent, Rewards, Start};
use vox_core::wire::{Act, ToClient};

use super::dist2;
use super::memory::{Memory, Who, now_secs};
use super::trade;
use crate::WorldState;
use crate::inventory::Store;
use crate::quests::{Answer, quest_set};

/// A player may start a talk within this many blocks of the agent's feet (3 m).
pub(crate) const TALK_REACH: f32 = in_blocks(3.0);
/// A talk ends when the player is farther than this from the agent (6 m).
pub(crate) const TALK_LEAVE: f32 = in_blocks(6.0);

/// One player's talk with an agent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Talk {
    pub(crate) agent: EntityId,
    /// the node shown, and the indices in it of the choices offered, in the order sent
    pub(crate) node: String,
    pub(crate) offered: Vec<u8>,
}

/// What a dialogue sees of the world for one player and one agent def.
struct Seen<'a> {
    memory: &'a Memory,
    def: &'a str,
    who: Who,
    hour: f64,
    rng: u64,
    mood: Option<String>,
    /// the player's quest book, once it has loaded (an account's only)
    book: Option<&'a QuestBook>,
    /// the player's bag, read once for this talk step (an account's only)
    bag: Option<&'a Inventory>,
}

impl Facts for Seen<'_> {
    fn flag(&self, flag: &str) -> bool {
        self.memory.has(self.def, self.who, flag)
    }
    fn hour(&self) -> f64 {
        self.hour
    }
    fn mood(&self) -> Option<&str> {
        self.mood.as_deref()
    }
    fn quest_step(&self, quest: &str, step: &str) -> bool {
        let Some(state) = self.book.and_then(|b| b.quests.get(quest)).filter(|s| !s.done) else { return false };
        quest_set().get(quest).and_then(|d| d.steps.get(usize::from(state.step))).is_some_and(|s| s.id == step)
    }
    fn quest_done(&self, quest: &str) -> bool {
        self.book.and_then(|b| b.quests.get(quest)).is_some_and(|s| s.done)
    }
    fn has_item(&self, item: &str, count: u16) -> bool {
        // the bag's, and the quest items the player carries (held in the book, not the bag)
        let held: u32 = self.book.map_or(0, |b| b.quests.values().map(|s| s.held.get(item).copied().unwrap_or(0)).fold(0u32, u32::saturating_add));
        self.bag.map_or(0, |i| i.count(item)).saturating_add(held) >= u32::from(count)
    }
    fn roll(&mut self) -> f64 {
        // xorshift64: a draw for `chance`, seeded per talk step (nothing here needs to repeat)
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The node to show, and what showing it does, worked out against memory before anything changes.
struct Step {
    node: String,
    line: String,
    offered: Vec<(u8, String)>,
    effects: Vec<Effect>,
}

fn step_of(d: &Dialogue, node: Option<&str>, facts: &mut Seen<'_>) -> Option<Step> {
    let shown = match node {
        Some(n) => d.show(n, facts),
        None => d.start(facts),
    }?;
    Some(Step {
        node: shown.node.to_string(),
        line: shown.line.to_string(),
        offered: shown.offered.iter().map(|(i, t)| (*i, t.to_string())).collect(),
        effects: shown.effects.to_vec(),
    })
}

impl WorldState {
    /// Who a player is to the agents' memory, and where they stand.
    fn talker(&self, conn: u64) -> Option<(u32, Who, [f32; 3])> {
        let p = self.players.get(&conn)?;
        let who = p.account.map_or(Who::Guest(p.id), Who::Account);
        Some((p.id, who, p.at?))
    }

    /// A draw seed for one talk step: the agents' clock and who is talking to whom.
    fn talk_seed(&self, player: u32, agent: EntityId) -> u64 {
        (self.agents.clock_now() ^ (u64::from(player) << 32) ^ u64::from(agent.0)).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
    }

    /// `ToServer::Talk`: starts a talk with `agent` from its dialogue's start. Dropped when the
    /// agent is not live, has no dialogue or is out of reach, or the player's use rate is spent. A
    /// talk the player had with another agent ends first.
    pub(crate) fn talk_start(&mut self, conn: u64, now: f64, agent: u32) {
        // each early return says why at debug level: a dropped Talk has no answer on the wire, so
        // the log is the only way to tell which check refused it
        let Some((pid, who, at)) = self.talker(conn) else {
            tracing::debug!("talk: conn {conn} to agent {agent}: dropped, the player has no position yet");
            return;
        };
        let agent = EntityId(agent);
        let Some((def, dialogue, feet)) = self.agents.agents.talk_info(agent) else {
            tracing::debug!("talk: player {pid} to agent {}: dropped, the agent is not live", agent.0);
            return;
        };
        if dist2(at, feet) > TALK_REACH * TALK_REACH {
            tracing::debug!("talk: player {pid} to agent {}: dropped, out of reach (player at {at:?}, agent at {feet:?})", agent.0);
            return;
        }
        if dialogue.is_none() {
            // an animal: its owner gets the orders panel (taming.rs); anyone else, nothing
            let Who::Account(account) = who else {
                tracing::debug!("talk: player {pid} to agent {}: dropped, no dialogue and the player is a guest", agent.0);
                return;
            };
            if self.agents.agents.owner(agent) != Some(account) || !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
                tracing::debug!("talk: player {pid} to agent {}: dropped, not the owner or the use rate is spent", agent.0);
                return;
            }
            self.orders_show(conn, pid, agent);
            return;
        }
        let def = def.to_string();
        if !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
            tracing::debug!("talk: player {pid} to agent {}: dropped, the use rate is spent", agent.0);
            return;
        }
        // a reward that waited (a full bag, a world that could not keep it) is tried again here
        if let Who::Account(a) = who {
            self.agents.quests.asked_about(a);
            self.quest_settle(a);
        }
        if let Some(old) = self.agents.talks.remove(&pid)
            && old.agent != agent
        {
            self.talk_send(conn, ToClient::DialogueEnd { agent: old.agent.0 });
        }
        self.talk_show(conn, pid, who, agent, &def, None);
    }

    /// `ToServer::Choose`: takes the offered choice at `pick` of the player's talk with `agent`,
    /// applies its effects, and shows the node it leads to, or ends the talk.
    pub(crate) fn talk_choose(&mut self, conn: u64, now: f64, agent: u32, pick: u8) {
        let Some((pid, who, _)) = self.talker(conn) else { return };
        let agent = EntityId(agent);
        let Some(talk) = self.agents.talks.get(&pid).filter(|t| t.agent == agent).cloned() else { return };
        let Some(&index) = talk.offered.get(usize::from(pick)) else { return };
        if !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
            return;
        }
        if talk.node == super::shop::SHOP_NODE {
            self.shop_choose(conn, pid, who, agent, index);
            return;
        }
        if talk.node == super::taming::ORDERS_NODE {
            self.orders_choose(conn, pid, who, agent, index);
            return;
        }
        let Some((def, Some(d), _)) = self.agents.agents.talk_info(agent) else {
            self.talk_end(conn, pid, agent);
            return;
        };
        let def = def.to_string();
        let Some(choice) = d.choice(&talk.node, index) else { return };
        let (effects, next) = (choice.effects.clone(), choice.next.clone());
        self.talk_effects(conn, &def, who, agent, &effects);
        if effects.contains(&Effect::Shop) {
            self.shop_show(conn, pid, agent, None);
            return;
        }
        match next {
            Some(n) => self.talk_show(conn, pid, who, agent, &def, Some(&n)),
            None => self.talk_end(conn, pid, agent),
        }
    }

    /// `ToServer::TalkEnd`: the player closed the talk. No answer is sent.
    pub(crate) fn talk_close(&mut self, conn: u64, agent: u32) {
        let Some(p) = self.players.get(&conn) else { return };
        let pid = p.id;
        if self.agents.talks.get(&pid).is_some_and(|t| t.agent.0 == agent) {
            self.agents.talks.remove(&pid);
        }
    }

    /// Ends each talk whose player walked off past [`TALK_LEAVE`], left, or whose agent is gone or
    /// has no dialogue now. Run each tick after the agents' step.
    pub(crate) fn talk_check(&mut self) {
        // rewards that waited for room in a bag are looked at again once their wait is over
        for account in self.agents.quests.retry_due() {
            self.quest_settle(account);
        }
        if self.agents.talks.is_empty() {
            return;
        }
        let mut ended = Vec::new();
        for (&pid, t) in &self.agents.talks {
            let conn = self.players.iter().find(|(_, p)| p.id == pid).map(|(c, p)| (*c, p.at));
            let near = match (conn, self.agents.agents.talk_info(t.agent)) {
                (Some((_, Some(at))), Some((_, _, feet))) => dist2(at, feet) <= TALK_LEAVE * TALK_LEAVE,
                _ => false,
            };
            if !near {
                ended.push((pid, conn.map(|(c, _)| c), t.agent));
            }
        }
        for (pid, conn, agent) in ended {
            match conn {
                Some(c) => self.talk_end(c, pid, agent),
                None => {
                    self.agents.talks.remove(&pid);
                }
            }
        }
    }

    /// Shows the node `node` (or the start, for `None`) of `agent`'s dialogue to the player: its
    /// effects first, then `ToClient::Dialogue`. No node to show (none whose condition holds) ends
    /// the talk.
    fn talk_show(&mut self, conn: u64, pid: u32, who: Who, agent: EntityId, def: &str, node: Option<&str>) {
        let rng = self.talk_seed(pid, agent);
        let hour = self.script_time();
        // read once for the step: the conditions of every node and choice look at the same bag
        let bag = match who {
            Who::Account(a) => self.bag_inventory(a),
            Who::Guest(_) => None,
        };
        let step = {
            let aw = &self.agents;
            let Some((_, Some(d), _)) = aw.agents.talk_info(agent) else { return };
            let book = match who {
                Who::Account(a) => aw.quests.book(a),
                Who::Guest(_) => None,
            };
            let mut facts = Seen { memory: &aw.memory, def, who, hour, rng, mood: aw.agents.mood(agent), book, bag: bag.as_ref() };
            step_of(d, node, &mut facts)
        };
        let Some(step) = step else {
            self.talk_end(conn, pid, agent);
            return;
        };
        self.talk_effects(conn, def, who, agent, &step.effects);
        let choices: Vec<String> = step.offered.iter().map(|(_, t)| t.clone()).collect();
        let offered = step.offered.iter().map(|(i, _)| *i).collect();
        self.agents.talks.insert(pid, Talk { agent, node: step.node, offered });
        self.talk_send(conn, ToClient::Dialogue { agent: agent.0, line: step.line, choices });
    }

    /// Applies a node's or choice's effects for the player `who` and the agent.
    fn talk_effects(&mut self, conn: u64, def: &str, who: Who, agent: EntityId, effects: &[Effect]) {
        let now = now_secs();
        for e in effects {
            match e {
                Effect::Remember(f) => self.agents.memory.set(def, who, f, true, now),
                Effect::Forget(f) => self.agents.memory.set(def, who, f, false, now),
                Effect::Emote(clip) => self.agents.agents.queue_act(agent, Act::Clip(clip.clone())),
                // opened by `talk_choose` once the effects are done: a shop replaces the next node
                Effect::Shop => {}
                Effect::StartQuest(id) => self.quest_start(conn, def, who, id),
                Effect::QuestAdvance(id) => self.quest_advance(def, who, id),
                Effect::GiveItem(item, n) => self.quest_give(conn, who, item, *n),
                Effect::TakeItem(item, n) => self.quest_take(conn, who, item, *n),
                Effect::Gossip(f) => {
                    self.agents.memory.set(def, who, f, true, now);
                    if let Some((_, _, at)) = self.agents.agents.talk_info(agent) {
                        self.agents.gossip.tell(def, at, who, f, self.agents.clock_now());
                    }
                }
            }
        }
    }

    /// Ends the player's talk with `agent` and tells them.
    fn talk_end(&mut self, conn: u64, pid: u32, agent: EntityId) {
        self.agents.talks.remove(&pid);
        self.talk_send(conn, ToClient::DialogueEnd { agent: agent.0 });
    }

    /// Sends a talk message; a player whose queue cannot take it is dropped, as with the agents'
    /// changes (a lost line would leave their panel wrong).
    fn talk_send(&mut self, conn: u64, m: ToClient) {
        let sent = self.players.get(&conn).is_none_or(|p| Self::send_to(&p.tx, &m));
        if !sent {
            self.leave(conn);
        }
    }
}

/// Puts a reward in the bag, all of it or none: coins and every item must fit.
fn take_rewards(inv: &mut Inventory, r: &Rewards) -> bool {
    let items = trade::items();
    inv.add(items, COIN_ITEM, r.coins) == r.coins && r.items.iter().all(|(id, n)| inv.add(items, id, *n) == *n)
}

/// What a reward is, for the notice.
fn reward_line(r: &Rewards) -> String {
    let mut parts = Vec::new();
    if r.coins > 0 {
        parts.push(format!("{} coins", r.coins));
    }
    for (id, n) in &r.items {
        let name = trade::items().get(id).map_or(id.as_str(), |i| i.name.as_str());
        parts.push(if *n > 1 { format!("{n} x {name}") } else { name.to_string() });
    }
    format!("Reward: {}", parts.join(", "))
}

/// The account an office answer is about.
fn answer_account(a: &Answer) -> u64 {
    match a {
        Answer::Loaded { account, .. } | Answer::Saved { account, .. } | Answer::Conflict { account, .. } | Answer::Failed { account, .. } | Answer::Rejected { account, .. } => *account,
    }
}

impl WorldState {
    /// Whether this world's bag is kept: the shared `bag_db`, a planet's database, or a world file.
    /// An instance with none has `:memory:` and its bag would be gone when it closes.
    pub(crate) fn bag_lasting(&self) -> bool {
        self.cfg.bag_db.is_some() || crate::world::waypoints::planet_db_path(&self.cfg).is_some() || self.cfg.db.as_os_str() != ":memory:"
    }

    /// What the account's bag holds, where it is kept.
    fn bag_inventory(&self, account: u64) -> Option<Inventory> {
        Store::open(&self.cfg, &self.db)?.load(account)
    }

    /// Changes the bag with `f`, which says whether it went through (if not, nothing changes), and
    /// sends the account its bag. None if the bag cannot be reached or is not kept.
    fn bag_change(&self, account: u64, f: impl FnOnce(&mut Inventory) -> bool) -> Option<bool> {
        if !self.bag_lasting() {
            return None;
        }
        let store = Store::open(&self.cfg, &self.db)?;
        let ok = store.mutate(account, |inv| {
            let before = inv.clone();
            let ok = f(inv);
            if !ok {
                *inv = before;
            }
            ok
        })?;
        if ok && let Some(m) = store.snapshot_message(account) {
            for p in self.players.values().filter(|p| p.account == Some(account) && !p.witness) {
                let _ = Self::send_to(&p.tx, &m);
            }
        }
        Some(ok)
    }

    fn quest_notice(&self, account: u64, text: String) {
        for p in self.players.values().filter(|p| p.account == Some(account) && !p.witness) {
            let _ = Self::send_to(&p.tx, &ToClient::Notice { text: text.clone() });
        }
    }

    fn quest_notice_to(&self, conn: u64, text: &str) {
        if let Some(p) = self.players.get(&conn) {
            let _ = Self::send_to(&p.tx, &ToClient::Notice { text: text.to_string() });
        }
    }

    /// The directory's answer about a book ([`Event::Quest`](crate::Event::Quest)); then what the
    /// answer makes possible: a reward whose rows are now saved, a claim a loaded book allows.
    pub(crate) fn quest_answer(&mut self, answer: Answer) {
        let account = answer_account(&answer);
        self.agents.quests.answer(answer);
        self.quest_settle(account);
    }

    /// Tells the account the steps it finished, pays the rewards whose rows are saved, and claims
    /// the rewards of quests finished and unpaid (the first phase: see [`crate::quests`]). A reward
    /// that does not fit waits `PAY_RETRY`, with one notice. Nothing is paid where the bag is not kept.
    pub(crate) fn quest_settle(&mut self, account: u64) {
        self.quest_settle_pass(account);
        // nothing held back after this pass: the next reward that does not fit is announced again
        if !self.agents.quests.held_off(account) {
            self.agents.quests.told_clear(account);
        }
    }

    fn quest_settle_pass(&mut self, account: u64) {
        let set = quest_set();
        for (id, applied) in self.agents.quests.take_news(account) {
            let Some(def) = set.get(&id) else { continue };
            self.quest_notice(account, format!("{}: {}", def.title, if applied.finished { "complete" } else { "step done" }));
        }
        if self.agents.quests.held_off(account) {
            return;
        }
        let grants = self.agents.quests.take_ready(account);
        let due = self.agents.quests.unpaid(account);
        if grants.is_empty() && due.is_empty() {
            return;
        }
        for g in grants {
            match self.bag_change(account, |inv| take_rewards(inv, &g.rewards)) {
                Some(true) => {
                    self.agents.quests.told_clear(account);
                    let title = set.get(&g.quest).map_or("Quest", |d| d.title.as_str());
                    self.quest_notice(account, format!("{title}: {}", reward_line(&g.rewards)));
                }
                // a bag that is full, or that could not be reached: held, and tried again later
                failed => {
                    if failed == Some(false) && self.agents.quests.tell_once(account) {
                        self.quest_notice(account, "Your bag is full: make room for your reward".into());
                    }
                    self.agents.quests.requeue(g);
                }
            }
        }
        if due.is_empty() || !self.bag_lasting() {
            return;
        }
        let Some(mut trial) = self.bag_inventory(account) else { return };
        for id in due {
            let Some(def) = set.get(&id) else { continue };
            // the reward must fit before the quest is marked paid: a paid mark is not undone
            if !take_rewards(&mut trial, &def.rewards) {
                if self.agents.quests.tell_once(account) {
                    self.quest_notice(account, format!("{}: make room in your bag for the reward", def.title));
                }
                self.agents.quests.hold_off(account);
                break;
            }
            self.agents.quests.claim(account, &id);
        }
    }

    /// `start_quest`: the quest's giver is this agent's def, the player has not had it, and has room
    /// in their log. A guest is told to sign in.
    fn quest_start(&mut self, conn: u64, def: &str, who: Who, id: &str) {
        let Who::Account(account) = who else {
            self.quest_notice_to(conn, "Sign in to take quests");
            return;
        };
        let Some(q) = quest_set().get(id).filter(|q| q.giver == def) else { return };
        match self.agents.quests.start(account, id) {
            Some(Start::Started) => self.quest_notice(account, format!("Quest taken: {}", q.title)),
            Some(Start::Full) => self.quest_notice(account, "Your quest log is full".into()),
            None => self.quest_notice(account, "Your quests have not loaded: try again".into()),
            Some(_) => {}
        }
    }

    /// `quest_advance`: the quest's active step is a talk or a hand-in to this agent's def (and, for
    /// a hand-in, the player holds enough). Anything else does nothing.
    fn quest_advance(&mut self, def: &str, who: Who, id: &str) {
        let Who::Account(account) = who else { return };
        if self.agents.quests.event_for(account, id, QuestEvent::Advance { def: def.to_string() }) {
            self.quest_settle(account);
        }
    }

    /// `give_item`: the whole stack goes in the bag or none of it.
    fn quest_give(&mut self, conn: u64, who: Who, item: &str, n: u16) {
        let Who::Account(account) = who else { return };
        let n = u32::from(n);
        match self.bag_change(account, |inv| inv.add(trade::items(), item, n) == n) {
            Some(false) => self.quest_notice_to(conn, "Your bag is full"),
            None => self.quest_notice_to(conn, "Your bag cannot keep that here"),
            Some(true) => {}
        }
    }

    /// `take_item`: the whole count comes out of the bag or none of it.
    fn quest_take(&mut self, _conn: u64, who: Who, item: &str, n: u16) {
        let Who::Account(account) = who else { return };
        let n = u32::from(n);
        let _ = self.bag_change(account, |inv| inv.count(item) >= n && inv.remove(item, n) == n);
    }

    /// The accounts of the players here, witnesses and guests left out.
    pub(crate) fn quest_accounts(&self) -> Vec<u64> {
        self.players.values().filter(|p| !p.witness).filter_map(|p| p.account).collect()
    }

    /// After an accepted pose: the player is in this world at `at`, for a quest's `reach` step. The
    /// world's name is matched by prefix (`generated-<hex>`, `atlas-home-39-154`). Rate limited and
    /// only for a player whose book has a reach step under way. A witness never produces events.
    pub(crate) fn quest_reach(&mut self, conn: u64, at: [f32; 3], now: f64) {
        let Some(account) = self.players.get(&conn).filter(|p| !p.witness).and_then(|p| p.account) else { return };
        let world = self.cfg.name.clone();
        if self.agents.quests.reach(account, now, QuestEvent::Reached { world, at }) {
            self.quest_settle(account);
        }
    }

    /// The objective was reached (`WorldState::reach`): everyone `accounts` names is credited, by
    /// the objective's name.
    pub(crate) fn quest_objective(&mut self, name: &str, accounts: &[u64]) {
        for account in accounts.iter().copied().collect::<BTreeSet<_>>() {
            self.agents.quests.event(account, QuestEvent::Objective { name: name.to_string() });
            self.quest_settle(account);
        }
    }

    /// The kill entry point: an agent of `def` died, and `credited` are the accounts that earn it
    /// (the killer and their party's, in this world). B14's `on_agent_died` calls it. Accounts with
    /// no book here (guests, other worlds) are ignored.
    pub(crate) fn quest_killed(&mut self, def: &str, credited: &[u64]) {
        for account in credited.iter().copied().collect::<BTreeSet<_>>() {
            self.agents.quests.event(account, QuestEvent::Killed { def: def.to_string() });
            self.quest_settle(account);
        }
    }

    /// The gain entry point: the account gained `n` of a quest item. Nothing calls it in M1: the
    /// quest chain has no collect step, and a collect step needs its source (a pickup of a quest
    /// item) to be written first.
    #[cfg_attr(not(test), allow(dead_code))] // no caller yet, as above
    pub(crate) fn quest_gained(&mut self, account: u64, item: &str, n: u32) {
        self.agents.quests.event(account, QuestEvent::Gained { item: item.to_string(), n });
        self.quest_settle(account);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quests::{QuestCall, Row};
    use crate::{Config, Message, PROTOCOL, mpsc};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use vox_core::wire;

    const AT: [f32; 3] = [0.5, 3.0, 0.5];
    const ACCOUNT: u64 = 9;
    const AGENT: EntityId = EntityId(0);

    /// The directory's quest table as a test double: the same compare-and-set.
    #[derive(Default)]
    struct Dir {
        rows: BTreeMap<String, (Value, u64)>,
    }

    struct Fixture {
        s: WorldState,
        dir: Dir,
        calls: mpsc::Receiver<QuestCall>,
        rx: mpsc::Receiver<Message>,
        bags: std::path::PathBuf,
    }

    impl Fixture {
        /// A world with the shared bag, one player at `AT` (an account, or a guest), and a line to
        /// a directory double. The book is loaded.
        fn new(name: &str, account: Option<u64>) -> Fixture {
            Fixture::with_bag(name, account, None)
        }

        /// As `new`, with the bag file of another world (one host, one bag) if one is given.
        fn with_bag(name: &str, account: Option<u64>, shared: Option<std::path::PathBuf>) -> Fixture {
            let dir = std::env::temp_dir().join(format!("vox-quest-unit-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let db = dir.join(format!("{name}.db"));
            let bags = shared.clone().unwrap_or_else(|| dir.join(format!("{name}-bags.db")));
            for p in [Some(&db), shared.is_none().then_some(&bags)].into_iter().flatten() {
                let _ = std::fs::remove_file(p);
            }
            let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
            c.name = "atlas-home-39-154".into();
            c.bag_db = Some(bags.clone());
            let mut s = WorldState::open(c).unwrap();
            let (tx, calls) = mpsc::channel(crate::quests::QUESTS_QUEUED);
            s.agents.quests.attach(tx);
            let (ptx, rx) = mpsc::channel(16_384);
            s.join(1, ptx, PROTOCOL, "P1".into(), vec![], account, Some(AT), None);
            s.players.get_mut(&1).unwrap().at = Some(AT);
            let mut f = Fixture { s, dir: Dir::default(), calls, rx, bags };
            f.serve();
            f
        }

        /// Answers every call waiting, and the ones those answers make.
        fn serve(&mut self) {
            self.serve_n(usize::MAX);
        }

        /// Answers at most `n` calls, in order.
        fn serve_n(&mut self, n: usize) {
            for _ in 0..n {
                let Ok(call) = self.calls.try_recv() else { return };
                let answer = match call {
                    QuestCall::Load { account } => Answer::Loaded { account, rows: Some(self.dir.rows.iter().map(|(q, (s, v))| Row { quest: q.clone(), state: s.clone(), version: *v }).collect()) },
                    QuestCall::Save { account, quest, state, expect } => {
                        let have = self.dir.rows.get(&quest).map_or(0, |(_, v)| *v);
                        if have == expect {
                            self.dir.rows.insert(quest.clone(), (state, have + 1));
                            Answer::Saved { account, quest, version: have + 1 }
                        } else {
                            let (state, version) = self.dir.rows[&quest].clone();
                            Answer::Conflict { account, quest: quest.clone(), row: Row { quest, state, version } }
                        }
                    }
                };
                self.s.quest_answer(answer);
            }
        }

        fn bag(&self) -> Inventory {
            Store::open(&self.s.cfg, &self.s.db).and_then(|st| st.load(ACCOUNT)).expect("the bag reads")
        }

        fn step(&self) -> Option<(u8, bool, bool)> {
            self.s.agents.quests.book(ACCOUNT).and_then(|b| b.quests.get("crypt_heart")).map(|q| (q.step, q.done, q.paid))
        }

        fn notices(&mut self) -> Vec<String> {
            let mut out = Vec::new();
            while let Ok(m) = self.rx.try_recv() {
                if let Message::Binary(b) = m
                    && let Ok(ToClient::Notice { text }) = wire::decode(&b)
                {
                    out.push(text);
                }
            }
            out
        }

        fn say(&mut self, def: &str, effect: Effect) {
            self.s.talk_effects(1, def, Who::Account(ACCOUNT), AGENT, &[effect]);
            self.serve();
        }

        fn walk(&mut self, world: &str, now: f64) {
            self.s.cfg.name = world.into();
            self.s.quest_reach(1, AT, now);
            self.serve();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.bags);
        }
    }

    fn start() -> Effect {
        Effect::StartQuest("crypt_heart".into())
    }

    #[test]
    fn quest_start_then_advance_with_the_wrong_def_does_nothing() {
        let mut f = Fixture::new("wrong-def", Some(ACCOUNT));
        // only the giver's def starts it
        f.say("smith", start());
        assert_eq!(f.step(), None);
        f.say("warden", start());
        assert_eq!(f.step(), Some((0, false, false)));
        assert!(f.notices().contains(&"Quest taken: The Crypt's Heart".to_string()));
        // to the last step (the hand-in to the warden), then the wrong def
        f.walk("generated-ab12", 1.0);
        f.s.quest_killed("crypt_lord", &[ACCOUNT]);
        f.walk("atlas-home-39-154", 2.0);
        f.serve();
        assert_eq!(f.step(), Some((3, false, false)));
        f.say("smith", Effect::QuestAdvance("crypt_heart".into()));
        assert_eq!(f.step(), Some((3, false, false)), "a hand-in to the wrong agent changes nothing");
        assert_eq!(f.dir.rows["crypt_heart"].0["step"], json!(3));
    }

    #[test]
    fn quest_a_guest_cannot_start() {
        let mut f = Fixture::new("guest", None);
        f.s.talk_effects(1, "warden", Who::Guest(1), AGENT, &[start()]);
        assert!(f.notices().contains(&"Sign in to take quests".to_string()));
        assert!(f.dir.rows.is_empty());
    }

    #[test]
    fn quest_the_sample_chain_ends_with_a_paid_reward() {
        let mut f = Fixture::new("chain", Some(ACCOUNT));
        let coins = f.bag().coins;
        f.say("warden", start());
        // a pose before the quest wants a reach does nothing at the wrong world; here it is the right one
        f.walk("generated-ab12", 1.0);
        assert_eq!(f.step(), Some((1, false, false)));
        // the poses come fast: a second look within the rate limit is skipped
        f.walk("atlas-home-39-154", 1.01);
        assert_eq!(f.step(), Some((1, false, false)));
        // a gain is nothing to a chain with no collect step
        f.s.quest_gained(ACCOUNT, "crypt_heart", 1);
        assert_eq!(f.step(), Some((1, false, false)));
        f.s.quest_killed("crypt_lord", &[ACCOUNT, ACCOUNT]);
        f.serve();
        assert_eq!(f.step(), Some((2, false, false)));
        f.s.quest_objective("anything", &[ACCOUNT]);
        f.walk("atlas-home-39-154", 2.0);
        assert_eq!(f.step(), Some((3, false, false)));
        // the heart is held, not in the bag; the hand-in finishes the quest
        assert!(f.s.agents.quests.book(ACCOUNT).unwrap().quests["crypt_heart"].held.contains_key("crypt_heart"));
        f.s.talk_effects(1, "warden", Who::Account(ACCOUNT), AGENT, &[Effect::QuestAdvance("crypt_heart".into())]);
        // phase one: marked paid and saved, nothing handed over yet
        assert_eq!(f.step(), Some((3, true, true)));
        assert_eq!(f.bag().coins, coins);
        assert_eq!(f.bag().count("ring"), 0);
        // phase two: the directory confirms the rows, then it is paid
        f.serve();
        assert_eq!(f.bag().coins, coins + 150);
        assert_eq!(f.bag().count("ring"), 1);
        assert_eq!(f.dir.rows["crypt_heart"].0["paid"], json!(true));
        assert_eq!(f.dir.rows["_book"].0["flags"], json!(["crypt_cleared"]));
        let notes = f.notices();
        assert!(notes.iter().any(|n| n.starts_with("The Crypt's Heart: Reward: 150 coins")), "{notes:?}");
        // a second hand-in is nothing, and nothing is paid twice
        f.say("warden", Effect::QuestAdvance("crypt_heart".into()));
        assert_eq!((f.bag().coins, f.bag().count("ring")), (coins + 150, 1));
    }

    #[test]
    fn quest_a_reward_waits_where_the_bag_is_not_kept_and_is_paid_at_the_next_join_that_can() {
        let mut f = Fixture::new("lasting", Some(ACCOUNT));
        let coins = f.bag().coins;
        // an instance with no shared bag: its own database is memory
        let kept = f.s.cfg.bag_db.take();
        f.s.cfg.db = ":memory:".into();
        assert!(!f.s.bag_lasting());
        f.dir.rows.insert("crypt_heart".into(), (json!({ "step": 3, "count": 0, "held": { "crypt_heart": 1 }, "done": false, "paid": false }), 1));
        f.s.agents.quests.leave(Some(ACCOUNT), false);
        f.s.agents.quests.join(Some(ACCOUNT), false);
        f.serve();
        f.say("warden", Effect::QuestAdvance("crypt_heart".into()));
        assert_eq!(f.step(), Some((3, true, false)), "finished, and not marked paid");
        f.s.quest_settle(ACCOUNT);
        f.serve();
        assert_eq!(f.step(), Some((3, true, false)));
        assert_eq!(f.dir.rows["crypt_heart"].0["paid"], json!(false));
        // the next join in a world that keeps the bag: paid
        f.s.cfg.bag_db = kept;
        f.s.agents.quests.leave(Some(ACCOUNT), false);
        f.serve();
        f.s.agents.quests.join(Some(ACCOUNT), false);
        f.serve();
        assert_eq!(f.step(), Some((3, true, true)));
        assert_eq!((f.bag().coins, f.bag().count("ring")), (coins + 150, 1));
    }

    #[test]
    fn quest_a_reward_is_not_paid_before_its_save_is_confirmed() {
        let mut f = Fixture::new("two-phase", Some(ACCOUNT));
        let coins = f.bag().coins;
        f.dir.rows.insert("crypt_heart".into(), (json!({ "step": 3, "count": 0, "held": { "crypt_heart": 1 }, "done": false, "paid": false }), 1));
        f.s.agents.quests.leave(Some(ACCOUNT), false);
        f.s.agents.quests.join(Some(ACCOUNT), false);
        f.serve();
        f.s.talk_effects(1, "warden", Who::Account(ACCOUNT), AGENT, &[Effect::QuestAdvance("crypt_heart".into())]);
        // the saves are out and unanswered: marked, not paid
        assert_eq!(f.step(), Some((3, true, true)));
        assert_eq!(f.bag().coins, coins);
        // the directory could not be reached: still not paid
        let Ok(QuestCall::Save { account, quest, .. }) = f.calls.try_recv() else { panic!("a save was sent") };
        f.s.quest_answer(Answer::Failed { account, quest });
        f.s.quest_settle(ACCOUNT);
        assert_eq!(f.bag().coins, coins);
    }

    #[test]
    fn quest_a_full_bag_holds_the_reward_unpaid() {
        let mut f = Fixture::new("full", Some(ACCOUNT));
        // the purse cannot take 150 more
        Store::open(&f.s.cfg, &f.s.db).unwrap().mutate(ACCOUNT, |inv| inv.coins = vox_core::inventory::MAX_COINS - 10).unwrap();
        f.dir.rows.insert("crypt_heart".into(), (json!({ "step": 3, "count": 0, "held": { "crypt_heart": 1 }, "done": false, "paid": false }), 1));
        f.s.agents.quests.leave(Some(ACCOUNT), false);
        f.s.agents.quests.join(Some(ACCOUNT), false);
        f.serve();
        f.say("warden", Effect::QuestAdvance("crypt_heart".into()));
        assert_eq!(f.step(), Some((3, true, false)));
        assert!(f.notices().iter().any(|n| n.contains("make room")));
        // the player makes room; from the tick, once the wait is over, the reward is claimed and paid
        Store::open(&f.s.cfg, &f.s.db).unwrap().mutate(ACCOUNT, |inv| inv.coins = 0).unwrap();
        f.s.talk_check();
        assert_eq!(f.step(), Some((3, true, false)), "the wait is not over");
        // the bag is still full at the next retry: the player is not told again
        Store::open(&f.s.cfg, &f.s.db).unwrap().mutate(ACCOUNT, |inv| inv.coins = vox_core::inventory::MAX_COINS - 10).unwrap();
        f.s.agents.quests.release_holds();
        f.s.talk_check();
        assert!(f.notices().is_empty(), "one notice per held reward");
        Store::open(&f.s.cfg, &f.s.db).unwrap().mutate(ACCOUNT, |inv| inv.coins = 0).unwrap();
        f.s.agents.quests.release_holds();
        f.s.talk_check();
        f.serve();
        assert_eq!(f.step(), Some((3, true, true)));
        assert_eq!((f.bag().coins, f.bag().count("ring")), (150, 1));
    }

    /// Runs `f` on a world with the shared directory table in place of its own.
    fn on<R>(w: &mut Fixture, shared: &mut Dir, f: impl FnOnce(&mut Fixture) -> R) -> R {
        std::mem::swap(&mut w.dir, shared);
        let r = f(w);
        std::mem::swap(&mut w.dir, shared);
        r
    }

    #[test]
    fn quest_two_worlds_claiming_at_once_pay_one_reward() {
        let mut shared = Dir::default();
        let mut a = Fixture::new("twice-a", Some(ACCOUNT));
        let mut b = Fixture::with_bag("twice-b", Some(ACCOUNT), Some(a.bags.clone()));
        let coins = a.bag().coins;
        shared.rows.insert("crypt_heart".into(), (json!({ "step": 3, "count": 0, "held": { "crypt_heart": 1 }, "done": false, "paid": false }), 1));
        for w in [&mut a, &mut b] {
            on(w, &mut shared, |w| {
                w.s.agents.quests.leave(Some(ACCOUNT), false);
                w.s.agents.quests.join(Some(ACCOUNT), false);
                w.serve();
            });
        }
        // A hands the heart in, and its first two saves (done, then the flags) are stored; the paid
        // row is out and not answered yet
        on(&mut a, &mut shared, |w| {
            w.s.talk_effects(1, "warden", Who::Account(ACCOUNT), AGENT, &[Effect::QuestAdvance("crypt_heart".into())]);
            w.serve_n(2);
        });
        // the player crosses: B has the book as it was, hands in, and all of its saves are stored
        on(&mut b, &mut shared, |w| {
            w.s.talk_effects(1, "warden", Who::Account(ACCOUNT), AGENT, &[Effect::QuestAdvance("crypt_heart".into())]);
            w.serve();
        });
        // A's paid row meets B's identical one: a 409 that is not its own confirmation
        on(&mut a, &mut shared, |w| w.serve());
        assert_eq!(a.bag().coins, coins + 150, "paid once");
        assert_eq!(a.bag().count("ring"), 1);
    }
}
