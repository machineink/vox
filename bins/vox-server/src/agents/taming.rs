//! Taming by patience (docs/design/animals.md section 6a): an animal whose def's blackboard has a
//! `tame_secs` is won over by a signed-in player who stands still and unhurried within 3 m of it
//! for that long. What it keeps lives on the agent's own blackboard, so it is saved with the agent
//! and needs no table of its own: `trust` (0 to 100) while wild, then `owner` (an account id) and
//! `follow` (true: it walks after its owner; false: it stays), and `stranger` (true while another
//! player is within 6 m: a companion's brain warns its owner by it). `owner_pid` is the owner's player
//! id this tick, set only while they are in the world; the brain follows `@owner_pid`.
//! Guests cannot tame (they have no account to keep the animal under).

use std::collections::BTreeMap;

use vox_core::brain::Value;
use vox_core::entity::EntityId;
use vox_core::in_blocks;
use vox_core::wire::{Companion, MAX_COMPANIONS, ORDER_FOLLOW, ORDER_REACH_M, ORDER_SCOUT, ORDER_STAY, ToClient};

use super::{Agents, dist2};
use super::memory::Who;
use super::talk::Talk;
use crate::WorldState;

/// A player within this many blocks (3 m) of an animal can win it.
const NEAR: f32 = 12.0;
/// A player who moves more than this many blocks in a tick (2 m a second) is not still.
const STILL: f32 = 0.2;
/// Past this a tick (10 m a second) is a rush that frightens an animal.
const RUSH: f32 = 1.0;
/// Trust drained a tick while nobody is near (0.2 a second).
const DRAIN: f64 = 0.02;
/// Trust lost for a rush at the animal.
const FRIGHT: f64 = 0.5;
/// A stranger this close (6 m) to a tame animal is something to warn its owner of.
const WARN: f32 = 24.0;
/// A waypoint its owner has not found, within this many blocks (80 m), is something a finder
/// companion leads them to.
pub(crate) const FIND: f32 = 320.0;
/// The `Talk::node` of an orders panel, and the code of its closing choice.
pub(crate) const ORDERS_NODE: &str = "@orders";
pub(crate) const END: u8 = 255;
/// Most animals one account may keep tame in a world.
pub(crate) const MAX_TAMED: usize = 8;
/// An agent tick, in seconds.
const TICK_S: f64 = 0.1;

/// The players' last positions, to tell still from hurried.
#[derive(Default)]
pub(crate) struct Taming {
    last: BTreeMap<u32, [f32; 3]>,
}

/// A player as taming sees them: id, feet and account (none for a guest).
pub(crate) type Presence = (u32, [f32; 3], Option<u64>);

impl Agents {
    pub(super) fn bb_num(&self, id: EntityId, key: &str) -> Option<f64> {
        match self.live.get(&id)?.mind.blackboard.get(key) {
            Some(Value::Num(n)) => Some(*n),
            _ => None,
        }
    }

    fn bb_flag(&self, id: EntityId, key: &str) -> bool {
        matches!(self.live.get(&id).and_then(|l| l.mind.blackboard.get(key)), Some(Value::Bool(true)))
    }

    fn bb_set(&mut self, id: EntityId, key: &str, v: Value) {
        if let Some(l) = self.live.get_mut(&id) {
            l.mind.blackboard.insert(key.to_string(), v);
        }
    }

    /// The account that owns the animal, if it is tame.
    pub(crate) fn owner(&self, id: EntityId) -> Option<u64> {
        self.bb_num(id, "owner").map(|n| n as u64)
    }

    /// How many animals the account owns.
    pub(crate) fn tamed_by(&self, account: u64) -> usize {
        self.live.keys().filter(|id| self.owner(**id) == Some(account)).count()
    }

    /// One tick of taming: trust grows for a still player near a wild animal, drains when nobody
    /// is, falls at a rush; at 100 the animal is tame and keeps its owner. Tame animals learn
    /// whether their owner is in the world.
    pub(crate) fn tame_step(&mut self, taming: &mut Taming, players: &[Presence], finds: &BTreeMap<u64, [f32; 3]>) {
        let ids: Vec<EntityId> = self.live.keys().copied().collect();
        let speed = |p: &Presence, last: &BTreeMap<u32, [f32; 3]>| last.get(&p.0).map_or(0.0, |l| dist2(*l, p.1).sqrt());
        for id in ids {
            // a down agent neither gains trust nor follows its owner until it is back up
            let Some(at) = self.live.get(&id).filter(|l| !l.is_down()).map(|l| l.mover.at()) else { continue };
            if let Some(owner) = self.owner(id) {
                let here = players.iter().find(|p| p.2 == Some(owner)).map(|p| f64::from(p.0));
                // a companion warns its owner of strangers: any other player within 6 m
                let stranger = players.iter().any(|p| p.2 != Some(owner) && dist2(at, p.1) <= WARN * WARN);
                self.bb_set(id, "stranger", Value::Bool(stranger));
                // a finder companion (its def says `finder`) is told where the owner's nearest
                // unfound waypoint is, as a cell its brain can walk to
                let spot = finds.get(&owner).filter(|_| self.bb_flag(id, "finder"));
                match spot {
                    Some(w) => self.bb_set(id, "find", Value::Str(format!("cell:{},{},{}", w[0].floor() as i32, w[1].floor() as i32, w[2].floor() as i32))),
                    None => {
                        if let Some(l) = self.live.get_mut(&id) {
                            l.mind.blackboard.remove("find");
                        }
                    }
                }
                match here {
                    Some(pid) => self.bb_set(id, "owner_pid", Value::Num(pid)),
                    None => {
                        if let Some(l) = self.live.get_mut(&id) {
                            l.mind.blackboard.remove("owner_pid");
                        }
                    }
                }
                continue;
            }
            let Some(secs) = self.bb_num(id, "tame_secs").filter(|s| *s > 0.0) else { continue };
            let trust = self.bb_num(id, "trust").unwrap_or(0.0);
            let near: Vec<&Presence> = players.iter().filter(|p| p.2.is_some() && dist2(at, p.1) <= NEAR * NEAR).collect();
            let mut next = trust;
            if near.is_empty() {
                next -= DRAIN;
            }
            let mut winner = None;
            for p in near {
                let s = speed(p, &taming.last);
                if s > RUSH {
                    next -= FRIGHT;
                } else if s <= STILL {
                    next += 100.0 * TICK_S / secs;
                    winner = p.2;
                }
            }
            let next = next.clamp(0.0, 100.0);
            match winner {
                Some(account) if next >= 100.0 && self.tamed_by(account) < MAX_TAMED => {
                    self.bb_set(id, "owner", Value::Num(account as f64));
                    self.bb_set(id, "follow", Value::Bool(true));
                    if let Some(l) = self.live.get_mut(&id) {
                        l.mind.blackboard.remove("trust");
                    }
                }
                // at the cap the trust stays full and the animal stays wild
                _ => self.bb_set(id, "trust", Value::Num(next)),
            }
        }
        taming.last = players.iter().map(|p| (p.0, p.1)).collect();
    }
}

impl Agents {
    /// The tame animals `account` keeps, for their order list (at most [`MAX_COMPANIONS`]).
    pub(crate) fn companions_of(&self, account: u64) -> Vec<Companion> {
        let flag = |id: EntityId, k: &str| self.bb_flag(id, k);
        self.live
            .keys()
            .filter(|id| self.owner(**id) == Some(account))
            .take(MAX_COMPANIONS)
            .map(|id| Companion {
                agent: id.0,
                name: self.live.get(id).and_then(|l| self.files.defs.defs.get(&l.def)).map_or_else(String::new, |d| d.name.clone()),
                follow: flag(*id, "follow"),
                scout: flag(*id, "finder"),
                can_scout: self.can_scout(*id),
            })
            .collect()
    }

    /// Whether the animal's def lets it scout (it has a `finder` flag at all).
    pub(crate) fn can_scout(&self, id: EntityId) -> bool {
        matches!(self.live.get(&id).and_then(|l| l.mind.blackboard.get("finder")), Some(Value::Bool(_)))
    }

    /// An order from `account` to the animal `id`, standing at `from`: false when it is not theirs,
    /// not live, farther than [`ORDER_REACH_M`], or the order is unknown. A `scout` order only
    /// means something to an animal whose def lets it find (`finder` on its blackboard at all).
    pub(crate) fn order(&mut self, id: EntityId, account: u64, from: [f32; 3], order: u8) -> bool {
        let Some(at) = self.live.get(&id).filter(|l| !l.is_down()).map(|l| l.mover.at()) else { return false };
        let reach = in_blocks(ORDER_REACH_M);
        if self.owner(id) != Some(account) || dist2(at, from) > reach * reach {
            return false;
        }
        match order {
            ORDER_STAY | ORDER_FOLLOW => self.bb_set(id, "follow", Value::Bool(order == ORDER_FOLLOW)),
            ORDER_SCOUT => {
                let Some(l) = self.live.get_mut(&id) else { return false };
                match l.mind.blackboard.get("finder") {
                    Some(Value::Bool(on)) => {
                        let on = !*on;
                        l.mind.blackboard.insert("finder".into(), Value::Bool(on));
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }
}

impl WorldState {
    /// Shows the orders panel for the owner's animal: the talk panel with a line and the orders it
    /// understands (no dialogue file: the choices are made here). An order code of `END` closes it.
    pub(crate) fn orders_show(&mut self, conn: u64, pid: u32, agent: EntityId) {
        let Some(c) = self.players.get(&conn).and_then(|p| p.account).and_then(|a| self.agents.agents.companions_of(a).into_iter().find(|c| c.agent == agent.0)) else { return };
        let mut offered = vec![if c.follow { ORDER_STAY } else { ORDER_FOLLOW }];
        let mut choices = vec![if c.follow { "Stay here" } else { "Come with me" }.to_string()];
        if self.agents.agents.can_scout(agent) {
            offered.push(ORDER_SCOUT);
            choices.push(if c.scout { "Stop leading me to shrines" } else { "Lead me to shrines" }.to_string());
        }
        offered.push(END);
        choices.push("Goodbye".to_string());
        let line = format!("{}: {}.", c.name, if c.follow { "coming with you" } else { "staying here" });
        self.agents.talks.insert(pid, Talk { agent, node: ORDERS_NODE.to_string(), offered });
        if let Some(p) = self.players.get(&conn) {
            let _ = Self::send_to(&p.tx, &ToClient::Dialogue { agent: agent.0, line, choices });
        }
    }

    /// A choice on the orders panel: an order (then the panel shows the new state) or the end.
    pub(crate) fn orders_choose(&mut self, conn: u64, pid: u32, who: Who, agent: EntityId, code: u8) {
        let (Who::Account(account), Some(at)) = (who, self.players.get(&conn).and_then(|p| p.at)) else { return };
        if code == END {
            self.agents.talks.remove(&pid);
            let _ = self.players.get(&conn).map(|p| Self::send_to(&p.tx, &ToClient::DialogueEnd { agent: agent.0 }));
            return;
        }
        if self.agents.agents.order(agent, account, at, code) {
            self.agents.agents.queue_act(agent, vox_core::wire::Act::Say(if code == ORDER_STAY { "Staying." } else { "Coming!" }.into()));
        }
        self.orders_show(conn, pid, agent);
    }

    /// `ToServer::Order`: the checks are `Agents::order`'s, and a player's use rate pays for it.
    pub(crate) fn order_agent(&mut self, conn: u64, now: f64, agent: u32, order: u8) {
        let Some((account, at)) = self.players.get(&conn).and_then(|p| Some((p.account?, p.at?))) else { return };
        if !self.players.get_mut(&conn).is_some_and(|p| p.uses.take(now)) {
            return;
        }
        if self.agents.agents.order(EntityId(agent), account, at, order) {
            self.agents.agents.queue_act(EntityId(agent), vox_core::wire::Act::Say(if order == ORDER_STAY { "Staying." } else { "Coming!" }.into()));
            self.send_companions(conn);
        }
    }

    /// Tells `conn` which animals it can order (`ToClient::Companions`), and notes what it was told.
    pub(crate) fn send_companions(&mut self, conn: u64) {
        let Some(p) = self.players.get(&conn) else { return };
        let Some(account) = p.account else { return };
        let list = self.agents.agents.companions_of(account);
        if self.agents.companions.get(&p.id) == Some(&list) || (list.is_empty() && !self.agents.companions.contains_key(&p.id)) {
            return;
        }
        let id = p.id;
        let _ = Self::send_to(&p.tx, &ToClient::Companions(list.clone()));
        self.agents.companions.insert(id, list);
    }
}
