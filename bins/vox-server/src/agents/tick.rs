//! The world's side of the agents: what a world keeps for them (the live agents, the colliding
//! props' cells, a cost table per nav profile) and the step it runs each tick after its scripts
//! (`docs/design/ai-navigation.md`, sections 1, 3 and 8). The ground is the server's own rule for
//! what holds a prop up, plus the props (`ground::Ground`). The brains and searches are bounded
//! by counts; the layer builds past a tick's first stop when 1 ms of the thread's CPU clock has
//! gone on the agents (as scripts are timed), so how many layers are fresh on a tick can depend
//! on the machine's load. A stale layer still answers, so that changes how soon a path sees an
//! edit, never what a body can walk through.

use std::collections::BTreeMap;
use std::time::Duration;

use vox_core::body::Occupancy;
use vox_core::entity::Component;
use vox_core::nav::CostTable;
use vox_format::level::AgentFiles;

use rusqlite::{Connection, Transaction};
use vox_core::nav::NavWorld;

use super::ground::{Ground, water_id};
use super::memory::{Memory, MemoryWritten};
use super::persist::{self, Written};
use super::talk::Talk;
use super::{AgentView, Agents, cell_of, dist2};
use crate::WorldState;
use crate::scripting::cpu_now;
use vox_core::in_blocks;
use vox_core::wire::{AGENT_UNITS, AgentAct, AgentChange, Anim, MAX_AGENT_ACTS, ToClient, sane_agent_acts, sane_agents};
use vox_core::world::{Cell, ChunkKey};

/// The agents' share of a tick's CPU time: layer builds past the first stop when the step has
/// used it.
const AGENT_BUDGET: Duration = Duration::from_millis(1);
/// The most nav layers built or rebuilt in one tick, however much time is left.
const MAX_LAYER_BUILDS: u32 = 8;
/// The rules text for a world that has none: every block costs 1.
const NO_RULES: &str = r#"{"blocks":[]}"#;

/// What a world keeps for its agents.
pub(crate) struct AgentWorld {
    pub(crate) agents: Agents,
    /// the cells of the colliding props, rebuilt when a prop changes
    props: Occupancy,
    /// each nav profile's cost of a block, by profile id
    costs: BTreeMap<String, CostTable>,
    /// the palette id of water (not ground), as `WorldState::is_water` names it
    water: Option<u16>,
    /// the world's seed for the agents' brains: the same world gives the same choices
    seed: u64,
    /// the endless floor the layers were built with: they are all built again when it changes
    floor: Option<i32>,
    /// agent steps the world has run, kept across restarts (the meta row `agent_tick`): the
    /// brains' and the steering's clock (the script tick stands still while no trigger runs, so
    /// it is not this)
    tick: u64,
    /// the clock as last written
    tick_saved: u64,
    /// what each player was last told about each agent, by player id then agent id (`agent_send`).
    /// Not kept across a restart: a player who joins again is told every agent afresh.
    told: BTreeMap<u32, BTreeMap<u32, Told>>,
    /// what the agents remember about players (`memory`)
    pub(crate) memory: Memory,
    /// each player's talk with an agent, by player id (`talk`)
    pub(crate) talks: BTreeMap<u32, Talk>,
    /// where players stood last tick, for taming (`taming`)
    pub(crate) taming: super::taming::Taming,
    /// what villagers have been told and will pass on (`gossip`)
    pub(crate) gossip: super::gossip::Gossip,
    /// what each player was last told of their tame animals, by player id (`send_companions`)
    pub(crate) companions: BTreeMap<u32, Vec<vox_core::wire::Companion>>,
    /// what each player was last told of their quests (`quest_send`)
    pub(crate) quest_sent: super::quest_send::QuestSent,
    /// the quest books of the players here, kept in the directory (`quests`)
    pub(crate) quests: crate::quests::QuestRuntime,
    /// the fight's state: players' stamina and cooldowns, wind-ups, shots in the air (`world/combat.rs`)
    pub(crate) combat: crate::world::combat::CombatWorld,
}

/// What a player was last sent about one agent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Told {
    /// the agent's feet, in 1/16 blocks
    at: [i32; 3],
    yaw: u8,
    anim: Anim,
    /// the agents' clock when it was sent
    sent: u64,
}

/// The most agent changes one player is sent in a tick (`agent_send`).
const MAX_CHANGES_TICK: usize = 64;
/// An agent within this many blocks (16 m) of a player has its moves sent every tick; farther
/// off, every [`FAR_EVERY`]th tick.
const NEAR: f32 = in_blocks(16.0);
const FAR_EVERY: u64 = 5;

/// A change one player is owed: a `Gone` (`next` None), or the `Appear` or `Move` that brings the
/// player to `next`.
pub(crate) struct Owed {
    id: u32,
    msg: AgentChange,
    next: Option<Told>,
    /// the clock the player was last sent this agent at (None: never)
    last: Option<u64>,
}

/// The changes a player gets this tick, at most [`MAX_CHANGES_TICK`]: the `Gone`s first, then the
/// rest, the agents sent longest ago first (never sent first, by agent id; then by the clock they
/// were last sent, then by agent id). The rest wait for the next tick, where they sort first.
/// Why this order: an agent that was never shown must be reached, and no agent may wait forever
/// behind the others.
fn choose(mut owed: Vec<Owed>) -> Vec<Owed> {
    owed.sort_by_key(|o| (o.next.is_some(), o.last.is_some(), o.last.unwrap_or(0), o.id));
    owed.truncate(MAX_CHANGES_TICK);
    owed
}

/// A position in 1/16 blocks ([`AGENT_UNITS`]), or None when a coordinate is not finite or is out
/// of `i32`.
fn quantise(at: [f32; 3]) -> Option<[i32; 3]> {
    let mut out = [0; 3];
    for (o, v) in out.iter_mut().zip(at) {
        let q = (v * AGENT_UNITS as f32).round();
        if !q.is_finite() || q.abs() > i32::MAX as f32 {
            return None;
        }
        *o = q as i32;
    }
    Some(out)
}

/// Whether a player may be told of an agent standing in `cell`: they have no view (they get
/// everything), or the agent's chunk is in their view.
fn in_view_of(interest: Option<&crate::interest::Interest>, cell: Cell) -> bool {
    interest.is_none_or(|i| i.in_view(ChunkKey::of(cell)))
}

impl AgentWorld {
    /// The agents of a world whose agent files are `files`. `names` are its block names by id
    /// (with a content pack's, merged) and `rules_json` the block rules for them, for the cost
    /// tables; `palette` is the world's own palette, which names water; `name` seeds the brains.
    /// A profile whose cost table cannot be made costs 1 everywhere (logged).
    pub(crate) fn new(files: AgentFiles, names: &[String], rules_json: Option<&str>, palette: &[String], name: &str) -> Self {
        let agents = Agents::new(files);
        let mut costs = BTreeMap::new();
        for (id, profile) in agents.profiles() {
            match CostTable::from_palette(profile, names, rules_json.unwrap_or(NO_RULES)) {
                Ok(t) => {
                    costs.insert(id.clone(), t);
                }
                Err(e) => tracing::warn!("{name}: agent profile {id:?}: no cost table ({e}); every block costs 1"),
            }
        }
        // FNV-1a of the name: a seed that stays put across restarts
        let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        AgentWorld {
            agents,
            props: Occupancy::default(),
            costs,
            water: water_id(palette),
            seed,
            floor: None,
            tick: 0,
            tick_saved: 0,
            told: BTreeMap::new(),
            memory: Memory::default(),
            talks: BTreeMap::new(),
            taming: Default::default(),
            gossip: Default::default(),
            companions: BTreeMap::new(),
            quest_sent: Default::default(),
            quests: Default::default(),
            combat: Default::default(),
        }
    }

    /// Reads what a flush kept (`persist`): the clock, and the agents' rows, which the agents use
    /// as they come alive.
    pub(crate) fn load_saved(&mut self, db: &Connection) -> Result<(), String> {
        self.tick = persist::load_tick(db)?;
        self.tick_saved = self.tick;
        self.agents.restore_from(persist::load(db)?);
        self.memory = Memory::load(db, super::memory::now_secs())?;
        Ok(())
    }

    /// Is there anything for a flush to write? The clock moves on every step of a world with
    /// agents, so such a world writes at every flush (as one with a fire burning does); the rows
    /// of agents that did not change are skipped.
    pub(crate) fn unsaved(&self) -> bool {
        self.tick != self.tick_saved || self.agents.rows_gone() || self.memory.unsaved()
    }

    /// Writes the clock and the changed agents' rows inside the caller's transaction; pass the
    /// result to `written` once it has committed.
    pub(crate) fn write(&self, tx: &Transaction) -> Result<(u64, Written, MemoryWritten), String> {
        tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('agent_tick', ?1)", [self.tick.to_string()])
            .map_err(|e| e.to_string())?;
        Ok((self.tick, self.agents.write(tx, self.tick)?, self.memory.write(tx)?))
    }

    /// Records what `write` wrote. Call only after the transaction committed.
    pub(crate) fn written(&mut self, (tick, rows, memory): (u64, Written, MemoryWritten)) {
        self.tick_saved = tick;
        self.agents.written(rows);
        self.memory.written(memory);
    }

    /// The agents' clock now.
    pub(crate) fn clock_now(&self) -> u64 {
        self.tick
    }

    /// Forgets what a player was told, their talk and, for a guest, what the agents remembered
    /// about them: they have left (`WorldState::leave`).
    pub(crate) fn forget_player(&mut self, player: u32) {
        self.told.remove(&player);
        self.talks.remove(&player);
        self.quest_sent.forget(player);
        self.memory.forget_guest(player);
        self.combat.forget(player);
    }
}

impl AgentWorld {
    /// Is `c` a cell of a colliding prop? Combat's shots read it, so it must be current in a world
    /// with no agents too (`WorldState::follow_props`).
    pub(crate) fn prop_at(&self, c: vox_core::Cell) -> bool {
        self.props.contains(c)
    }
}

#[cfg(test)]
impl AgentWorld {
    /// The agents' clock.
    pub(crate) fn clock(&self) -> u64 {
        self.tick
    }
}

impl WorldState {
    /// One agent step, right after the scripts each tick: the live agents follow the placed
    /// `Agent` entities, the props' cells follow the props, the awake agents think and move, then
    /// nav layers are built (one, more while the agents' time lasts, at most
    /// [`MAX_LAYER_BUILDS`]) and the layers whose blocks changed are marked for rebuilding.
    pub(crate) fn agent_step(&mut self) {
        // before the early returns: a world with no agents still has players with quests
        self.agents.quests.pump_all();
        // before combat and before the early returns: a shot meets the props of a world with no agents
        self.follow_props();
        self.agent_strikes(); // the blows the last step struck
        self.agents.combat.advance(); // combat's clock; its step is the fast tick's
        let start = cpu_now();
        // rows read at open are checked against the ground, which needs the props first
        let restoring = self.agents.agents.restoring();
        if !restoring {
            let WorldState { agents: aw, entities, .. } = self;
            aw.agents.sync(placed(entities), &|_| false, aw.tick);
            // a world with no agents pays for the scan alone (not the time of day, which reads
            // the settings). Its props' cells are already followed (`follow_props`).
            if aw.agents.len() == 0 {
                return;
            }
        }
        let hour = self.script_time();
        let floor = self.endless_floor();
        let WorldState { agents: aw, world, players, entities, .. } = self;
        // the floor is a setting, not a block: no chunk's version says it moved
        if floor != aw.floor {
            aw.floor = floor;
            aw.agents.clear_layers();
        }

        let ground = Ground { world, water: aw.water, floor, props: &aw.props };
        if restoring {
            aw.agents.sync(placed(entities), &|c| ground.solid(c), aw.tick);
            if aw.agents.len() == 0 {
                return;
            }
        }
        aw.tick += 1;
        let tick = aw.tick;

        let mut seen: Vec<(u32, [f32; 3])> = players.values().filter_map(|p| Some((p.id, p.at?))).collect();
        seen.sort_by_key(|(id, _)| *id);
        let costs = &aw.costs;
        let cost = |profile: &vox_core::nav::Profile, c: vox_core::Cell| match costs.get(&profile.id) {
            Some(t) => t.cost(world.get(c)),
            None => Some(1.0),
        };
        // the agents players are talking to, and where each talker stands
        let talking: BTreeMap<vox_core::entity::EntityId, [f32; 3]> = aw
            .talks
            .iter()
            .filter_map(|(pid, t)| seen.iter().find(|(id, _)| id == pid).map(|(_, at)| (t.agent, *at)))
            .collect();
        let presence: Vec<super::taming::Presence> = players.values().filter_map(|p| Some((p.id, p.at?, p.account))).collect();
        // the nearest waypoint each signed-in player has not found, for their finder companions
        let finds: BTreeMap<u64, [f32; 3]> = players
            .values()
            .filter_map(|p| {
                let (at, account) = (p.at?, p.account?);
                let near = entities.map.iter().filter_map(|(id, (_, c))| match c {
                    Component::Waypoint(w) if !p.found.ids.contains(id) && !p.found.names.contains(&w.name) => Some(w.at),
                    _ => None,
                });
                near.map(|w| (w, super::dist2(at, w))).filter(|(_, d)| *d <= super::taming::FIND * super::taming::FIND).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(w, _)| (account, w))
            })
            .collect();
        aw.agents.tame_step(&mut aw.taming, &presence, &finds);
        // the step builds one layer itself
        aw.agents.step(&ground, &seen, cost, tick, aw.seed, hour, &talking);
        let mut built = 1;
        while built < MAX_LAYER_BUILDS && aw.agents.layers_waiting() && cpu_now().saturating_sub(start) < AGENT_BUDGET {
            let mut one = 1;
            aw.agents.rebuild_layers(&ground, &mut one);
            built += 1;
        }
        aw.deliver_gossip(tick);
        aw.agents.check_versions(|k| world.chunk(k).map(|c| c.version));
    }
}

impl WorldState {
    /// A prop placed, moved or removed: the occupancy again, and the nav layers it reaches. Run
    /// every agent step, agents or not, so the shots' solid test and agents placed later both
    /// start from the props as they are.
    fn follow_props(&mut self) {
        let WorldState { agents: aw, entities, props, .. } = self;
        let moved = props.take_moved();
        if !moved.all && moved.cells.is_empty() {
            return;
        }
        let mut occ = Occupancy::default();
        for (_, c) in entities.map.values() {
            if let Component::Prop(p) = c {
                occ.extend(props.colliding_cells(p));
            }
        }
        aw.props = occ;
        if moved.all {
            aw.agents.clear_layers();
        } else {
            aw.agents.mark_stale_cells(moved.cells);
        }
    }
}

/// The placed agents: each `Agent` entity's id, home and component.
fn placed(entities: &crate::entities::Entities) -> impl Iterator<Item = (vox_core::entity::EntityId, [f32; 3], &vox_core::agent::Agent)> {
    entities.map.iter().filter_map(|(id, (_, c))| match c {
        Component::Agent(a) => Some((*id, a.home, a)),
        _ => None,
    })
}

impl WorldState {
    /// Sends each player the agents in its view, after the agents' step (`agent_step`): an
    /// `Appear` for an agent it was not told of, a `Move` when a told agent's cell, heading or
    /// animation changed (on every tick within 16 m of the player, on every fifth tick beyond), and
    /// a `Gone` when a told agent is no longer live or no longer in view. At most
    /// [`MAX_CHANGES_TICK`] changes go to a player a tick (see `choose`), in one
    /// `ToClient::Agents` that is sent only when it has changes. What a player was told is kept in
    /// `AgentWorld::told` (only for players who were told something) and changes only when the
    /// message is queued. A player whose queue cannot take it is dropped, as `broadcast` drops one:
    /// an `Appear` or `Gone` lost would leave their view wrong for good. Watchers are not sent any.
    pub(crate) fn agent_send(&mut self) {
        // before the early return below: a world with no agents still has doorways and quests
        self.send_quests_all();
        // every two seconds each signed-in player is told their tame animals, if that changed
        if self.agents.tick % 20 == 0 && self.agents.agents.len() > 0 {
            let conns: Vec<u64> = self.players.keys().copied().collect();
            for c in conns {
                self.send_companions(c);
            }
        }
        let WorldState { agents: aw, players, .. } = self;
        let AgentWorld { agents, told, tick, .. } = aw;
        let clock = *tick;
        if agents.len() == 0 && told.is_empty() {
            return;
        }
        let nothing = BTreeMap::new();
        let mut gone = Vec::new();
        // the live agents with a finite position, by agent id
        let mut live: BTreeMap<u32, (AgentView<'_>, [i32; 3])> = BTreeMap::new();
        for v in agents.views() {
            if let Some(q) = quantise(v.at) {
                live.insert(v.id.0, (v, q));
            }
        }
        for (conn, p) in players.iter() {
            let mine = told.get(&p.id).unwrap_or(&nothing);
            let me = p.at;
            let mut owed = Vec::new();
            // the agents this player was told of: a change to send, or gone
            for (&id, t) in mine.iter() {
                match live.get(&id) {
                    Some((v, q)) if in_view_of(p.interest.as_ref(), cell_of(v.at)) => {
                        let changed = t.at != *q || t.yaw != v.yaw || t.anim != v.anim;
                        let near = me.is_some_and(|m| dist2(v.at, m) <= NEAR * NEAR);
                        if changed && (near || clock % FAR_EVERY == 0) {
                            let next = Told { at: *q, yaw: v.yaw, anim: v.anim, sent: clock };
                            let msg = AgentChange::Move { id, at: *q, yaw: v.yaw, anim: v.anim, tick: clock as u32 };
                            owed.push(Owed { id, msg, next: Some(next), last: Some(t.sent) });
                        }
                    }
                    _ => owed.push(Owed { id, msg: AgentChange::Gone { id }, next: None, last: Some(t.sent) }),
                }
            }
            // the agents in view this player was not told of
            for (&id, (v, q)) in &live {
                if mine.contains_key(&id) || !in_view_of(p.interest.as_ref(), cell_of(v.at)) {
                    continue;
                }
                let msg = AgentChange::Appear { id, look: v.look.clone(), name: v.name.to_string(), at: *q, yaw: v.yaw };
                // a def whose name the wire refuses is not shown (the files check names, so this is a backstop)
                if !sane_agents(std::slice::from_ref(&msg)) {
                    continue;
                }
                let next = Told { at: *q, yaw: v.yaw, anim: v.anim, sent: clock };
                owed.push(Owed { id, msg, next: Some(next), last: None });
            }
            let chosen = choose(owed);
            if chosen.is_empty() {
                Self::send_acts(&p.tx, me, told.get(&p.id), &live);
                continue;
            }
            let msgs: Vec<AgentChange> = chosen.iter().map(|o| o.msg.clone()).collect();
            // the agents shown now that can be talked to, told after their Appear
            let talkable: Vec<u32> = msgs
                .iter()
                .filter_map(|m| match m {
                    AgentChange::Appear { id, .. } if live.get(id).is_some_and(|(v, _)| v.talkable) => Some(*id),
                    _ => None,
                })
                .collect();
            // the record moves on only once the message is queued; a player who cannot take it is
            // dropped below (and told every agent afresh if they come back)
            if !Self::send_to(&p.tx, &ToClient::Agents(msgs)) || (!talkable.is_empty() && !Self::send_to(&p.tx, &ToClient::Talkable(talkable))) {
                gone.push(*conn);
                continue;
            }
            let mine = told.entry(p.id).or_default();
            for o in chosen {
                match o.next {
                    Some(t) => {
                        mine.insert(o.id, t);
                    }
                    None => {
                        mine.remove(&o.id);
                    }
                }
            }
            if mine.is_empty() {
                told.remove(&p.id);
            }
            Self::send_acts(&p.tx, me, told.get(&p.id), &live);
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// Sends a player what the agents within 16 m of them said and did this tick: only agents the
    /// player has been told of (an `Appear` went first, so the client has something to put a
    /// bubble on), at most [`MAX_AGENT_ACTS`], nearest first. Each act is checked as a client
    /// checks them, so one bad line drops only itself. Droppable: a player whose queue is full
    /// misses the bubble and stays.
    fn send_acts(tx: &tokio::sync::mpsc::Sender<axum::extract::ws::Message>, me: Option<[f32; 3]>, mine: Option<&BTreeMap<u32, Told>>, live: &BTreeMap<u32, (AgentView<'_>, [i32; 3])>) {
        let (Some(me), Some(mine)) = (me, mine) else { return };
        let mut near: Vec<(f32, u32, &AgentView<'_>)> = live
            .iter()
            .filter(|(id, (v, _))| !v.acts.is_empty() && mine.contains_key(id))
            .map(|(id, (v, _))| (dist2(v.at, me), *id, v))
            .filter(|(d2, _, _)| *d2 <= NEAR * NEAR)
            .collect();
        if near.is_empty() {
            return;
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let acts: Vec<AgentAct> = near
            .into_iter()
            .flat_map(|(_, id, v)| v.acts.iter().map(move |act| AgentAct { id, act: act.clone() }))
            .filter(|a| sane_agent_acts(std::slice::from_ref(a)))
            .take(MAX_AGENT_ACTS)
            .collect();
        if !acts.is_empty() {
            let _ = Self::send_to(tx, &ToClient::AgentActs(acts));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn move_to(id: u32, last: u64) -> Owed {
        let t = Told { at: [0; 3], yaw: 0, anim: Anim::Walk, sent: last };
        Owed { id, msg: AgentChange::Move { id, at: [0; 3], yaw: 0, anim: Anim::Walk, tick: 0 }, next: Some(t), last: Some(last) }
    }

    fn gone(id: u32) -> Owed {
        Owed { id, msg: AgentChange::Gone { id }, next: None, last: Some(1) }
    }

    /// 70 changes wanted: 2 Gones, a never-sent Appear and 67 Moves, the agent `id` last sent at
    /// clock `1000 - id`. 64 go: the Gones first, the never-sent Appear next, then the Moves
    /// oldest-sent first (the highest ids). The 6 most recently sent wait for the next tick.
    #[test]
    fn agents_the_cap_is_64_the_gones_come_first_and_the_oldest_sent_go_first() {
        let mut owed = vec![gone(900), gone(901)];
        owed.push(Owed {
            id: 500,
            msg: AgentChange::Appear { id: 500, look: vox_core::agent::Look::None, name: "New".into(), at: [0; 3], yaw: 0 },
            next: Some(Told { at: [0; 3], yaw: 0, anim: Anim::Idle, sent: 1 }),
            last: None,
        });
        owed.extend((0..67).map(|id| move_to(id, 1000 - u64::from(id))));
        let chosen = choose(owed);
        assert_eq!(chosen.len(), MAX_CHANGES_TICK);
        let ids: Vec<u32> = chosen.iter().map(|o| o.id).collect();
        assert_eq!(&ids[..3], &[900, 901, 500]);
        // the Moves that went: agents 66 down to 6, the oldest sent first; 0 to 5 wait
        let moved: Vec<u32> = ids[3..].to_vec();
        assert_eq!(moved, (6..=66).rev().collect::<Vec<u32>>());
        assert!(!ids.contains(&0) && !ids.contains(&5));
    }

    #[test]
    fn agents_quantise_to_sixteenths_and_refuse_what_is_not_finite() {
        assert_eq!(quantise([1.0, -0.5, 0.03]), Some([16, -8, 0]));
        assert_eq!(quantise([f32::NAN, 0.0, 0.0]), None);
        assert_eq!(quantise([0.0, f32::INFINITY, 0.0]), None);
    }
}
