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

use vox_core::dialogue::{Dialogue, Effect, Facts};
use vox_core::entity::EntityId;
use vox_core::in_blocks;
use vox_core::wire::{Act, ToClient};

use super::dist2;
use super::memory::{Memory, Who, now_secs};
use crate::WorldState;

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
        let Some((pid, who, at)) = self.talker(conn) else { return };
        let agent = EntityId(agent);
        let Some((def, dialogue, feet)) = self.agents.agents.talk_info(agent) else { return };
        if dist2(at, feet) > TALK_REACH * TALK_REACH {
            return;
        }
        if dialogue.is_none() {
            // an animal: its owner gets the orders panel (taming.rs); anyone else, nothing
            let Who::Account(account) = who else { return };
            if self.agents.agents.owner(agent) != Some(account) || !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
                return;
            }
            self.orders_show(conn, pid, agent);
            return;
        }
        let def = def.to_string();
        if !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
            return;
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
        self.talk_effects(&def, who, agent, &effects);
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
        let step = {
            let aw = &self.agents;
            let Some((_, Some(d), _)) = aw.agents.talk_info(agent) else { return };
            let mut facts = Seen { memory: &aw.memory, def, who, hour, rng, mood: aw.agents.mood(agent) };
            step_of(d, node, &mut facts)
        };
        let Some(step) = step else {
            self.talk_end(conn, pid, agent);
            return;
        };
        self.talk_effects(def, who, agent, &step.effects);
        let choices: Vec<String> = step.offered.iter().map(|(_, t)| t.clone()).collect();
        let offered = step.offered.iter().map(|(i, _)| *i).collect();
        self.agents.talks.insert(pid, Talk { agent, node: step.node, offered });
        self.talk_send(conn, ToClient::Dialogue { agent: agent.0, line: step.line, choices });
    }

    /// Applies a node's or choice's effects for the player `who` and the agent.
    fn talk_effects(&mut self, def: &str, who: Who, agent: EntityId, effects: &[Effect]) {
        let now = now_secs();
        for e in effects {
            match e {
                Effect::Remember(f) => self.agents.memory.set(def, who, f, true, now),
                Effect::Forget(f) => self.agents.memory.set(def, who, f, false, now),
                Effect::Emote(clip) => self.agents.agents.queue_act(agent, Act::Clip(clip.clone())),
                // opened by `talk_choose` once the effects are done: a shop replaces the next node
                Effect::Shop => {}
                // acted on in D5
                Effect::StartQuest(_) | Effect::QuestAdvance(_) | Effect::GiveItem(..) | Effect::TakeItem(..) => {}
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
