//! Agents (NPCs and automata) on the server. Their moves live here; the world ticks them after
//! its scripts (`tick`, `WorldState::agent_step`).
//!
//! [`Agents`] holds a world's live agents: each one's body ([`steer::Mover`]), its brain's memory
//! and its goal. [`Agents::step`] moves them one tick: an agent wakes only when a player is near
//! and at most [`MAX_AWAKE`] do; each awake agent runs its behaviour tree (`vox_core::brain`),
//! turns the movement intents into a goal on the nav grid, plans a path over the cached layers
//! and walks it with the players' body rules.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;

use vox_core::agent::{Agent, BrainRef, Look};
use vox_core::body::Body;
use vox_core::brain::{self, Intent, Mind, PlayerId, Senses, Value};
use vox_core::entity::EntityId;
use vox_core::in_blocks;
use vox_core::nav::{NavWorld, Profile, Size};
use vox_core::ray::raycast_with;
use vox_core::wire::{Act, Anim, MAX_CLIP};
use vox_core::world::Cell;
use vox_format::level::AgentFiles;

pub(crate) mod steer;
pub(crate) mod cache;
pub(crate) mod ground;
pub(crate) mod tick;
pub(crate) mod laws;
pub(crate) mod persist;
pub(crate) mod places;
mod away;
pub(crate) mod stock;
pub(crate) mod memory;
pub(crate) mod talk;
pub(crate) mod taming;
pub(crate) mod gossip;

use cache::{Cached, NavCache};
use steer::{Mover, StepResult};
use laws::ActorOf;

/// An agent wakes when a player is within this many blocks (64 m).
const WAKE_RADIUS: f32 = in_blocks(64.0);
/// The most agents awake at once; the nearest to a player win.
pub(crate) const MAX_AWAKE: usize = 128;
/// Brain nodes one agent may visit on a tick.
const BRAIN_NODES_AGENT: u32 = 64;
/// Brain nodes all the agents of a world may visit on a tick.
const BRAIN_NODES_WORLD: u32 = 4_096;
/// Cells the path searches of a world may expand a tick, on average: the world's credit grows by
/// this each tick, up to this. A search starts only while the credit is above 0 and is charged
/// what it expanded, so one search may take the credit below 0 and the next ticks pay it back:
/// over any `n` ticks at most `EXPANSIONS_WORLD * n + MAX_SEARCH` cells are expanded.
const EXPANSIONS_WORLD: i64 = 1_024;
/// The most cells one search may expand on the world thread, whatever its profile says (a
/// profile may say up to `nav::MAX_SEARCH_NODES`; longer searches wait for phase N9, off the
/// world thread). Twice the default `max_nodes`: no reachable 16 m goal in the bench needed more
/// than 1,577.
const MAX_SEARCH: u32 = 4_096;
/// The most placed agents a world has; a world's editors are refused the next one, and a world
/// whose files hold more brings the first this many (by id) alive.
pub(crate) const MAX_PLACED: usize = 256;
/// The most placed agents in one zone (128 m square); editors are refused the next one.
pub(crate) const MAX_PLACED_ZONE: usize = 64;
/// One tick in seconds.
const DT: f32 = 0.1;
/// The fewest ticks between two lines one agent says (2 s): a `say` in a tree that runs every
/// tick would otherwise fill the players' screens. A line asked for sooner is not said.
const SAY_EVERY: u64 = 20;
/// Ticks between one agent's blows.
const STRIKE_EVERY: u64 = 10;
/// Ticks between two blocks one agent puts down (2 s: tending is slow work).
const PLACE_EVERY: u64 = 20;
/// The fewest ticks between two clips one agent starts (1 s).
const CLIP_EVERY: u64 = 10;
/// A goal that is not standable snaps to the nearest standable cell this many cells away.
const SNAP: i32 = 4;
/// Nav layers `step` rebuilds itself; the world builds more within its time (`tick.rs`).
const LAYER_BUILDS: u32 = 1;

/// One live agent: its body, its brain's memory and its goal.
struct Live {
    id: EntityId,
    /// the id of its def in the agent files
    def: String,
    mover: Mover,
    mind: Mind,
    /// the cell it walks to, once it has one
    goal: Option<Cell>,
    /// a goal whose path is not planned yet: the expansions ran out, so it waits for a tick
    pending: bool,
    /// the planned path is partial (the search ran out short of the goal): reaching its end is
    /// not reaching the goal
    partial: bool,
    /// who it is to the world's laws: its roles and factions, from its params (`laws.rs`)
    actor: vox_core::rules::Actor,
    /// its home point, in blocks
    home: [f32; 3],
    /// how far it may go from home, in blocks
    leash: f32,
    awake: bool,
    asleep_since: Option<u64>, // the clock when it last fell asleep (`away.rs`)
    /// what its last step reported to the brain
    last: Option<StepResult>,
    /// its heading, in 256 steps of a turn (`heading`); kept while it does not move
    yaw: u8,
    /// its animation this tick (`Live::observe`); Idle while it sleeps
    anim: Anim,
    /// what it said and did this tick, for the players near it (`agent_send`)
    acts: Vec<Act>,
    /// the agents' clock when it last said a line, and last started a clip (`SAY_EVERY`,
    /// `CLIP_EVERY`)
    said: Option<u64>,
    /// the hour of the day the needs last passed (None before the first tick)
    hour_seen: Option<f64>,
    clipped: Option<u64>,
    /// acts from outside its brain (a dialogue's `emote`), sent with the next tick's
    queued: Vec<Act>,
    /// the reach of the blow it struck this tick, for the world to land or not (`take_strikes`), and the
    /// clock when it last struck
    strike: Option<f64>,
    struck: Option<u64>,
    /// the block it means to put down this tick (`take_places`), and the clock when it last did
    place: Option<(Cell, String)>,
    placed: Option<u64>,
}

/// Feet that move less than this many blocks in a tick have not moved: the threshold for a walk,
/// a fall and a turn (`Live::observe`).
const MOVED: f32 = 0.01;

/// The heading of a horizontal motion `(dx, dz)` in 256 steps of a full turn: `atan2(dx, dz)`, so
/// +z is 0, +x is 64, -z is 128 and -x is 192. The wire's yaw is a byte in 256 steps (`Move`'s
/// `yaw`), so a client turns it into a facing with one table; this fixes which way that table runs.
fn heading(dx: f32, dz: f32) -> u8 {
    let turns = (dx.atan2(dz) / TAU).rem_euclid(1.0);
    ((turns * 256.0).round() as u32 % 256) as u8
}

impl Live {
    /// Reads a tick's motion from the feet's positions before and after the walk. A turn follows
    /// the horizontal motion, and a still agent keeps its heading. Its animation is Walk when it
    /// moved across the ground, Fall when it dropped with no horizontal motion, else Idle. Why no
    /// ground flag: the mover keeps its falls and its ground to itself, so a fall is read from the
    /// feet's drop, which a walk down a step (with motion across the ground) reads as Walk.
    fn observe(&mut self, before: [f32; 3], after: [f32; 3]) {
        let (dx, dz) = (after[0] - before[0], after[2] - before[2]);
        let across = dx.hypot(dz);
        self.anim = if across > MOVED {
            self.yaw = heading(dx, dz);
            Anim::Walk
        } else if before[1] - after[1] > MOVED {
            Anim::Fall
        } else {
            Anim::Idle
        };
    }
}

/// One live agent as the wire shows it (`WorldState::agent_send`).
pub(crate) struct AgentView<'a> {
    pub(crate) id: EntityId,
    pub(crate) name: &'a str,
    pub(crate) look: &'a Look,
    /// its feet, in blocks
    pub(crate) at: [f32; 3],
    pub(crate) yaw: u8,
    pub(crate) anim: Anim,
    /// what it said and did this tick
    pub(crate) acts: &'a [Act],
    /// its def names a dialogue: players may talk to it
    pub(crate) talkable: bool,
}

/// A world's live agents and the files that define them.
pub(crate) struct Agents {
    live: BTreeMap<EntityId, Live>,
    files: AgentFiles,
    cache: RefCell<NavCache>,
    /// the rows read at open, each used by its agent as it comes alive (`persist`)
    restore: BTreeMap<EntityId, persist::SavedAgent>,
    /// rows of placed agents whose def or profile the files do not hold: kept, unused
    parked: BTreeMap<EntityId, persist::SavedAgent>,
    /// the hash of each agent's row as last written (or read at open)
    written: BTreeMap<EntityId, u64>,
    /// the hash of the brain files (`persist::brains_print`)
    brains: String,
    /// the cells the searches may still expand, below 0 while an overrun is paid back
    /// (`EXPANSIONS_WORLD`)
    credit: i64,
    /// cells the searches have expanded since the world opened
    expanded: u64,
}

impl Agents {
    pub(crate) fn new(files: AgentFiles) -> Self {
        let brains = persist::brains_print(&files);
        Agents {
            live: BTreeMap::new(),
            files,
            cache: RefCell::new(NavCache::default()),
            restore: BTreeMap::new(),
            parked: BTreeMap::new(),
            written: BTreeMap::new(),
            brains,
            credit: EXPANSIONS_WORLD,
            expanded: 0,
        }
    }

    /// The nav profiles the agent files hold, by id (the world builds a cost table for each).
    pub(crate) fn profiles(&self) -> &BTreeMap<String, Profile> {
        &self.files.profiles
    }

    /// Where a live agent's feet are, in blocks.
    #[cfg(test)]
    pub(crate) fn position(&self, id: EntityId) -> Option<[f32; 3]> {
        self.live.get(&id).map(|l| l.mover.at())
    }

    /// A live agent's mind.
    #[cfg(test)]
    pub(crate) fn mind_mut(&mut self, id: EntityId) -> Option<&mut Mind> {
        self.live.get_mut(&id).map(|l| &mut l.mind)
    }

    /// How many agents live now (placed, with a def and profile the files hold).
    pub(crate) fn len(&self) -> usize {
        self.live.len()
    }

    /// Each live agent as the wire shows it: its def's name and look, its feet, its heading and
    /// its animation. An agent whose def the files no longer hold is left out.
    pub(crate) fn views(&self) -> impl Iterator<Item = AgentView<'_>> + '_ {
        self.live.values().filter_map(|l| {
            let def = self.files.defs.defs.get(&l.def)?;
            Some(AgentView {
                id: l.id,
                name: &def.name,
                look: &def.look,
                at: l.mover.at(),
                yaw: l.yaw,
                anim: l.anim,
                acts: &l.acts,
                talkable: def.dialogue.is_some() || l.mind.blackboard.contains_key("tame_secs"),
            })
        })
    }

    /// The agent's mood (its blackboard's `mood`), if it has one.
    pub(crate) fn mood(&self, id: EntityId) -> Option<String> {
        match self.live.get(&id)?.mind.blackboard.get(vox_core::agent_needs::MOOD_KEY) {
            Some(Value::Str(m)) => Some(m.clone()),
            _ => None,
        }
    }

    /// A live agent's def id, its dialogue (if its def names one) and its feet, in blocks.
    pub(crate) fn talk_info(&self, id: EntityId) -> Option<(&str, Option<&vox_core::dialogue::Dialogue>, [f32; 3])> {
        let l = self.live.get(&id)?;
        let def = self.files.defs.defs.get(&l.def)?;
        let dialogue = def.dialogue.as_ref().and_then(|d| self.files.dialogues.get(d));
        Some((&l.def, dialogue, l.mover.at()))
    }

    /// Queues an act for a live agent, sent with the next tick's (a dialogue's `emote`).
    pub(crate) fn queue_act(&mut self, id: EntityId, act: Act) {
        if let Some(l) = self.live.get_mut(&id)
            && l.queued.len() < 4
        {
            l.queued.push(act);
        }
    }

    /// Builds or rebuilds up to `budget` nav layers, most demanded first.
    pub(crate) fn rebuild_layers(&self, ground: &impl NavWorld, budget: &mut u32) {
        self.cache.borrow_mut().rebuild(ground, budget);
    }

    /// Are layers waiting to be built or rebuilt?
    pub(crate) fn layers_waiting(&self) -> bool {
        self.cache.borrow().waiting()
    }

    /// Marks stale the layers whose chunks' versions changed (`NavCache::check_versions`); call it
    /// after the tick's rebuilds.
    pub(crate) fn check_versions(&self, version: impl Fn(vox_core::ChunkKey) -> Option<u32>) {
        self.cache.borrow_mut().check_versions(version);
    }

    /// Marks stale the layers a changed cell (a prop's) can reach.
    pub(crate) fn mark_stale_cells(&self, cells: impl IntoIterator<Item = Cell>) {
        self.cache.borrow_mut().mark_stale_cells(cells);
    }

    /// Forgets the nav layers: the blocks were replaced wholesale.
    pub(crate) fn clear_layers(&self) {
        self.cache.borrow_mut().clear();
    }

    /// Makes the live agents match the placed ones: a placed agent whose def and profile are
    /// held is added at its position, the live ones not placed any more are dropped, the rest
    /// are left as they are. An agent added with a row read at open for the same def starts
    /// from it (`restored`); the rows no agent used are dropped. `solid` is the ground, `now` the
    /// agents' clock.
    pub(crate) fn sync<'a>(
        &mut self,
        placed: impl Iterator<Item = (EntityId, [f32; 3], &'a Agent)>,
        solid: &impl Fn(Cell) -> bool,
        now: u64,
    ) {
        let mut seen = BTreeSet::new();
        for (id, pos, agent) in placed {
            seen.insert(id);
            if let Some(l) = self.live.get_mut(&id) {
                if l.def == agent.def {
                    // an editor moved its home or changed its leash: the next goal heeds them
                    l.home = agent.home;
                    l.leash = in_blocks(agent.leash_m);
                    l.actor = self.files.actor_of(agent);
                    continue;
                }
                // another def is another agent: it starts afresh below
                self.live.remove(&id);
            }
            if self.live.len() >= MAX_PLACED { continue; }
            let Some(def) = self.files.defs.defs.get(&agent.def) else { continue };
            let Some(profile) = self.files.profiles.get(&def.profile) else { continue };
            let size = profile.size();
            let mut mind = Mind::default();
            mind.blackboard = blackboard(&def.blackboard);
            mind.blackboard.extend(laws::params_blackboard(&agent.params));
            let mut body = Body { pos, half: size.half_width, height: size.height };
            let leash = in_blocks(agent.leash_m);
            if let Some(saved) = self.restore.remove(&id).filter(|r| r.def == agent.def) {
                restored(id, &saved, &self.brains, now, &mut mind, &mut body, agent.home, leash, solid);
            }
            let live = Live {
                id,
                def: agent.def.clone(),
                mover: Mover::new(u64::from(id.0), body),
                mind,
                goal: None,
                pending: false,
                partial: false,
                actor: self.files.actor_of(agent),
                home: agent.home,
                leash,
                awake: false, asleep_since: None,
                last: None,
                yaw: 0,
                anim: Anim::Idle,
                acts: Vec::new(),
                said: None,
                hour_seen: None,
                clipped: None,
                queued: Vec::new(),
                strike: None,
                struck: None,
                place: None,
                placed: None,
            };
            self.live.insert(id, live);
        }
        self.live.retain(|id, _| seen.contains(id));
        // a row of an agent still placed but not alive (its def or profile not held) is kept as
        // it is; one whose entity is gone or is no longer an agent is dropped, and the next flush
        // deletes it
        let rest = std::mem::take(&mut self.restore);
        self.parked.extend(rest.into_iter().filter(|(id, _)| seen.contains(id) && !self.live.contains_key(id)));
        // a parked agent removed since: its row goes at the next flush too
        self.parked.retain(|id, _| seen.contains(id));
    }

    /// Moves the agents one tick. `ground` is the world's cells, `players` their ids and feet,
    /// `cost` the cost of a cell for a profile (`None` is impassable), `hour` the time of day.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        ground: &impl NavWorld,
        players: &[(PlayerId, [f32; 3])],
        cost: impl Fn(&Profile, Cell) -> Option<f32>,
        tick: u64,
        world_seed: u64,
        hour: f64,
        talking: &BTreeMap<EntityId, [f32; 3]>,
    ) {
        let Agents { live, files, cache, credit, expanded, .. } = self;
        let cache: &RefCell<NavCache> = cache;

        // wake: the agents nearest a player, up to MAX_AWAKE, ties by id
        let was_awake: BTreeSet<EntityId> = live.values().filter(|l| l.awake).map(|l| l.id).collect();
        for l in live.values_mut() {
            l.asleep_since = if l.awake { Some(tick) } else { l.asleep_since };
            l.awake = false;
            // a sleeping agent stands still: it is not shown walking
            l.anim = Anim::Idle;
            // last tick's lines and clips were sent then; what came from outside its brain goes now
            l.acts = std::mem::take(&mut l.queued);
        }
        let wake2 = WAKE_RADIUS * WAKE_RADIUS;
        let mut near: Vec<(f32, EntityId)> = live
            .values()
            .filter_map(|l| {
                let d2 = players.iter().map(|(_, p)| dist2(l.mover.at(), *p)).fold(f32::INFINITY, f32::min);
                (d2 <= wake2).then_some((d2, l.id))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.truncate(MAX_AWAKE);
        let mut awake: Vec<EntityId> = near.into_iter().map(|(_, id)| id).collect();
        awake.sort();
        for id in &awake {
            if let Some(l) = live.get_mut(id) {
                l.awake = true;
                // what its last step reported belongs to before it slept
                if !was_awake.contains(id) {
                    l.last = None;
                    l.away(files, tick);
                }
            }
        }

        // where each awake agent stands, by def, for a herd's middle
        let mut herds: BTreeMap<String, Vec<(EntityId, [f32; 3])>> = BTreeMap::new();
        for id in &awake {
            if let Some(l) = live.get(id) {
                herds.entry(l.def.clone()).or_default().push((*id, l.mover.at()));
            }
        }
        let mut world_budget = BRAIN_NODES_WORLD;
        // the credit a search may start from this tick (see EXPANSIONS_WORLD)
        *credit = (*credit + EXPANSIONS_WORLD).min(EXPANSIONS_WORLD);
        for &id in &awake {
            let others: Vec<(u64, [f32; 3])> = awake
                .iter()
                .filter(|o| **o != id)
                .filter_map(|o| live.get(o).map(|l| (u64::from(o.0), l.mover.at())))
                .collect();
            let Some(l) = live.get_mut(&id) else { continue };
            let Some(def) = files.defs.defs.get(&l.def) else { continue };
            let Some(profile) = files.profiles.get(&def.profile) else { continue };
            let size = profile.size();
            let BrainRef::Tree(tree) = &def.brain;

            // game time passes for its needs, and its mood follows them
            if !def.needs.is_empty() {
                // a clock set back reads as most of a day: treat that as no time
                let hours = l.hour_seen.map_or(0.0, |h| (hour - h).rem_euclid(24.0)).min(12.0) % 12.0;
                l.hour_seen = Some(hour);
                def.needs.pass(&mut l.mind.blackboard, hours);
            }

            // the brain: its intents for this tick
            let at = l.mover.at();
            let senses = AgentSenses {
                ground,
                players,
                at,
                height: size.height,
                feet: cell_of(at),
                hour,
                places: &files.places,
                salt: u64::from(id.0) << 8 | hour as u64,
                stuck: matches!(l.last, Some(StepResult::Stuck | StepResult::GaveUp)),
                goal_done: match l.last {
                    Some(StepResult::Arrived) => Some(true),
                    Some(StepResult::GaveUp) => Some(false),
                    _ => None,
                },
            };
            let mut rng = brain::seed(world_seed, id.0, tick);
            let mut nodes = BRAIN_NODES_AGENT.min(world_budget);
            let before = nodes;
            let (_, intents) =
                brain::tick(&files.brains, tree.as_str(), &mut l.mind, &senses, &mut rng, tick, &mut nodes);
            world_budget -= before - nodes;

            // what it says and does: one line and one clip at most, each within its rate. An agent a
            // player is talking to says nothing of its own (the panel is its voice), stands still
            // and faces them
            let talker = talking.get(&id).copied();
            let mut face = talker.map(cell_of);
            for intent in intents.iter().filter(|i| talker.is_none() || !matches!(i, Intent::Say(_))) {
                match intent {
                    Intent::Say(name) if !l.acts.iter().any(|a| matches!(a, Act::Say(_))) && l.said.is_none_or(|t| tick >= t + SAY_EVERY) => {
                        l.acts.push(Act::Say(files.lines.text(name).to_string()));
                        l.said = Some(tick);
                    }
                    Intent::Emote(clip) | Intent::Animate(clip)
                        if !l.acts.iter().any(|a| matches!(a, Act::Clip(_)))
                            && l.clipped.is_none_or(|t| tick >= t + CLIP_EVERY)
                            && !clip.is_empty()
                            && clip.chars().count() <= MAX_CLIP =>
                    {
                        l.acts.push(Act::Clip(clip.clone()));
                        l.clipped = Some(tick);
                    }
                    Intent::Strike(reach) if l.struck.is_none_or(|t| tick >= t + STRIKE_EVERY) => {
                        l.strike = Some(*reach);
                        l.struck = Some(tick);
                    }
                    Intent::Place { cell, block } if l.placed.is_none_or(|t| tick >= t + PLACE_EVERY) => {
                        l.place = Some((*cell, block.clone()));
                        l.placed = Some(tick);
                    }
                    Intent::Face(c) if face.is_none() => face = Some(*c),
                    _ => {}
                }
            }

            // the first movement intent: None when there is none, Some(None) to stop
            let mut want: Option<Option<Cell>> = None;
            let mut unreachable_goal = false;
            for intent in &intents {
                want = match intent {
                    Intent::Goal(c) => Some(Some(*c)),
                    Intent::Home => Some(Some(cell_of(l.home))),
                    Intent::Wander { radius } => {
                        let angle = rng.unit() * TAU;
                        let d = rng.unit() * in_blocks(*radius as f32);
                        // a herd wanders about its middle, so it drifts together; the leash still holds
                        let h = def.herd_m.and_then(|m| herd_middle(herds.get(&l.def)?, id, at, in_blocks(m))).map_or(l.home, |c| [c[0], l.home[1], c[1]]);
                        Some(Some(cell_of([h[0] + d * angle.cos(), h[1], h[2] + d * angle.sin()])))
                    }
                    Intent::Follow { player, distance } => match player_pos(players, *player) {
                        Some(p) if dist2(at, p).sqrt() <= in_blocks(*distance as f32) => Some(None),
                        Some(p) => Some(Some(cell_of(p))),
                        None => None,
                    },
                    Intent::Flee { from, distance } => player_pos(players, *from).map(|p| {
                        let (mut dx, mut dz) = (at[0] - p[0], at[2] - p[2]);
                        let n = dx.hypot(dz);
                        if n > 1e-6 {
                            dx /= n;
                            dz /= n;
                        } else {
                            (dx, dz) = (1.0, 0.0);
                        }
                        let r = in_blocks(*distance as f32);
                        Some(cell_of([p[0] + dx * r, p[1], p[2] + dz * r]))
                    }),
                    Intent::Stop => Some(None),
                    _ => None,
                };
                if want.is_some() {
                    break;
                }
            }
            // a `wait` that starts stands the agent still, unless the tick also moves it (a
            // `follow` beside a `wait` in a parallel): talking to a player, it stops to face them
            if (want.is_none() && intents.contains(&Intent::Wait)) || talker.is_some() {
                want = Some(None);
            }
            match want {
                Some(None) => {
                    l.goal = None;
                    l.pending = false;
                    l.partial = false;
                    l.mover.set_path(Vec::new(), tick);
                }
                Some(Some(raw)) => {
                    let pulled = leash_pull(raw, l.home, l.leash);
                    // the same goal asked for again after a walk ended (arrived, possibly pushed
                    // off since, or given up) is planned again; one still being walked is not
                    let ended = matches!(l.last, Some(StepResult::Arrived | StepResult::GaveUp));
                    match snap(cache, ground, size, pulled) {
                        Some(g) if l.goal != Some(g) || ended => {
                            l.goal = Some(g);
                            l.pending = true;
                            // the old walk is to an old goal
                            l.partial = false;
                            l.mover.set_path(Vec::new(), tick);
                        }
                        Some(_) => {}
                        // nothing to stand on near it: the brain hears GaveUp, not a stale Arrived
                        None => unreachable_goal = true,
                    }
                }
                None => {}
            }

            // the path to a new goal; it waits when the expansions are spent
            let mut deferred = false;
            let mut no_route = unreachable_goal;
            if no_route {
                l.goal = None;
                l.pending = false;
                l.partial = false;
                l.mover.set_path(Vec::new(), tick);
            }
            if l.pending {
                match l.goal {
                    None => l.pending = false,
                    Some(_) if *credit <= 0 => deferred = true,
                    Some(goal) => {
                        l.pending = false;
                        let from = snap(cache, ground, size, cell_of(l.mover.at()));
                        let route = from.and_then(|f| {
                            let cached = Cached { world: ground, cache };
                            let mut search = profile.search();
                            search.max_nodes = search.max_nodes.min(MAX_SEARCH);
                            vox_core::nav_route::find_route(&cached, size, profile.moves(), |c| cost(profile, c), f, goal, search)
                        });
                        match route {
                            Some(r) => {
                                *credit -= i64::from(r.expanded);
                                *expanded += u64::from(r.expanded);
                                l.partial = r.partial;
                                l.mover.set_path(r.cells, tick);
                            }
                            None => {
                                // find_path answers None only when the start is not standable,
                                // before expanding anything (an unreachable goal gives a partial
                                // path and its real count); one unit keeps it from being free
                                *credit -= 1;
                                // a goal with no route: the brain hears GaveUp, and the same goal
                                // asked for again is planned again
                                no_route = true;
                                l.goal = None;
                                l.partial = false;
                                l.mover.set_path(Vec::new(), tick);
                            }
                        }
                    }
                }
            }

            // the move, pushed off the other awake agents
            let speed = in_blocks(def.speed);
            let before = l.mover.at();
            let r = l.mover.step(|c| ground.solid(c), speed, &others, DT, tick);
            let after = l.mover.at();
            l.observe(before, after);
            // a `face` turns an agent that is standing still toward the cell; a walk faces its way
            if let Some(c) = face.filter(|_| l.anim == Anim::Idle) {
                let (dx, dz) = (c[0] as f32 + 0.5 - after[0], c[2] as f32 + 0.5 - after[2]);
                if dx.hypot(dz) > MOVED {
                    l.yaw = heading(dx, dz);
                }
            }
            // with no path the mover reports Arrived at once; the brain must not take that for a goal
            // the end of a partial path is not the goal: GaveUp, so a brain that asks again plans
            // again from nearer
            let ended_short = r == StepResult::Arrived && l.partial;
            if ended_short {
                l.partial = false;
            }
            l.last = Some(if deferred {
                StepResult::Moving
            } else if no_route || ended_short {
                StepResult::GaveUp
            } else {
                r
            });
        }
        let mut builds = LAYER_BUILDS;
        cache.borrow_mut().rebuild(ground, &mut builds);
    }
}

/// The brain's view of one agent on one tick.
struct AgentSenses<'a, G: NavWorld> {
    ground: &'a G,
    players: &'a [(PlayerId, [f32; 3])],
    /// the agent's feet, in blocks
    at: [f32; 3],
    height: f32,
    feet: Cell,
    hour: f64,
    /// the world's named places and routes
    places: &'a vox_core::agent_places::Places,
    /// what picks one spot of a place with several: the agent and the hour, so it holds while the
    /// agent walks there and differs from agent to agent and hour to hour
    salt: u64,
    stuck: bool,
    goal_done: Option<bool>,
}

impl<G: NavWorld> AgentSenses<'_, G> {
    /// Can the agent's eyes see the player's head? Nothing solid may lie on the line between.
    fn sees(&self, p: [f32; 3]) -> bool {
        let eye = [self.at[0], self.at[1] + 0.9 * self.height, self.at[2]];
        // a player's head, about 1.5 m above the feet
        let aim = [p[0], p[1] + in_blocks(1.5), p[2]];
        let d = [aim[0] - eye[0], aim[1] - eye[1], aim[2] - eye[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if dist == 0.0 {
            return true;
        }
        if !dist.is_finite() {
            return false;
        }
        let dir = [d[0] / dist, d[1] / dist, d[2] / dist];
        raycast_with(|c| self.ground.solid(c), eye, dir, dist).is_none()
    }

    /// The nearest player within `r_m` metres (and in sight, when asked), ties by player id.
    fn nearest(&self, r_m: f64, sight: bool) -> Option<PlayerId> {
        let r = in_blocks(r_m as f32);
        self.players
            .iter()
            .filter(|(_, p)| dist2(self.at, *p) <= r * r)
            .filter(|(_, p)| !sight || self.sees(*p))
            .min_by(|a, b| dist2(self.at, a.1).total_cmp(&dist2(self.at, b.1)).then(a.0.cmp(&b.0)))
            .map(|(id, _)| *id)
    }
}

impl<G: NavWorld> Senses for AgentSenses<'_, G> {
    fn player_near(&self, r_m: f64) -> Option<PlayerId> {
        self.nearest(r_m, false)
    }

    fn player_in_sight(&self, r_m: f64) -> Option<PlayerId> {
        self.nearest(r_m, true)
    }

    fn player_cell(&self, p: PlayerId) -> Option<Cell> {
        player_pos(self.players, p).map(cell_of)
    }

    fn here(&self) -> Cell {
        self.feet
    }

    fn place(&self, name: &str) -> Option<Cell> {
        self.places.spot(name, self.salt)
    }

    fn route(&self, name: &str) -> Option<Vec<Cell>> {
        self.places.route(name)
    }

    fn time_of_day(&self) -> f64 {
        self.hour
    }

    fn prop_state(&self, _prop: u32) -> Option<u8> {
        None
    }

    fn health(&self) -> Option<u8> {
        None
    }

    fn stuck(&self) -> bool {
        self.stuck
    }

    fn goal_done(&self) -> Option<bool> {
        self.goal_done
    }
}

/// The middle (x and z, blocks) of the agent `me` at `at` and the others of its def within `reach`
/// blocks of it, or `None` when it is alone: a herd wanders about this rather than each agent about
/// its own home. `same` lists every awake agent of the def.
fn herd_middle(same: &[(EntityId, [f32; 3])], me: EntityId, at: [f32; 3], reach: f32) -> Option<[f32; 2]> {
    let r2 = reach * reach;
    let kin: Vec<&[f32; 3]> = same.iter().filter(|(id, p)| *id != me && dist2(*p, at) <= r2).map(|(_, p)| p).collect();
    if kin.is_empty() {
        return None;
    }
    let n = kin.len() as f32 + 1.0;
    Some([(kin.iter().map(|p| p[0]).sum::<f32>() + at[0]) / n, (kin.iter().map(|p| p[2]).sum::<f32>() + at[2]) / n])
}

/// The squared distance between two points, in blocks.
fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// The cell a point stands in.
fn cell_of(p: [f32; 3]) -> Cell {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn player_pos(players: &[(PlayerId, [f32; 3])], id: PlayerId) -> Option<[f32; 3]> {
    players.iter().find(|(p, _)| *p == id).map(|(_, pos)| *pos)
}

/// A goal farther than the leash from home is pulled straight toward home, onto the leash.
fn leash_pull(goal: Cell, home: [f32; 3], leash: f32) -> Cell {
    let g = [goal[0] as f32 + 0.5, goal[1] as f32, goal[2] as f32 + 0.5];
    let (dx, dz) = (g[0] - home[0], g[2] - home[2]);
    let d = dx.hypot(dz);
    if d.is_nan() || d <= leash {
        return goal;
    }
    let k = leash / d;
    cell_of([home[0] + dx * k, g[1], home[2] + dz * k])
}

/// The standable cell nearest `c` within [`SNAP`] cells in x, y and z (ties: the smaller cell).
fn snap(cache: &RefCell<NavCache>, ground: &impl NavWorld, size: Size, c: Cell) -> Option<Cell> {
    if cache.borrow_mut().standable(ground, size, c) {
        return Some(c);
    }
    let mut best: Option<(i32, Cell)> = None;
    for dx in -SNAP..=SNAP {
        for dy in -SNAP..=SNAP {
            for dz in -SNAP..=SNAP {
                let cand = [c[0].saturating_add(dx), c[1].saturating_add(dy), c[2].saturating_add(dz)];
                let d2 = dx * dx + dy * dy + dz * dz;
                if best.is_some_and(|b| b <= (d2, cand)) {
                    continue;
                }
                if cache.borrow_mut().standable(ground, size, cand) {
                    best = Some((d2, cand));
                }
            }
        }
    }
    best.map(|(_, cell)| cell)
}

/// Starts an agent from its saved row: the mind, if it reads (its running nodes forgotten if the
/// brain files changed since), and the position, if it is within the leash of home (with a metre
/// to spare) and not inside the ground. Otherwise that part starts fresh, at home with the def's
/// blackboard.
#[allow(clippy::too_many_arguments)]
fn restored(
    id: EntityId,
    saved: &persist::SavedAgent,
    brains: &str,
    now: u64,
    mind: &mut Mind,
    body: &mut Body,
    home: [f32; 3],
    leash: f32,
    solid: &impl Fn(Cell) -> bool,
) {
    match Mind::from_json(&saved.mind, now) {
        Ok(mut m) => {
            if saved.brains != brains {
                m.forget_running();
            }
            *mind = m;
        }
        Err(why) => tracing::info!("agent {}: its saved mind isn't valid ({why}): it starts fresh", id.0),
    }
    // a body walks a little past its goal, which is clamped to the leash
    let reach = leash + in_blocks(1.0);
    if dist2(saved.at, home) <= reach * reach && !body.blocked(solid, saved.at) {
        body.pos = saved.at;
    }
}

/// A def's blackboard text as values: booleans, numbers and strings (other values are left out).
fn blackboard(text: &str) -> BTreeMap<String, Value> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(k, v)| {
            let v = match v {
                serde_json::Value::Bool(b) => Value::Bool(b),
                serde_json::Value::Number(n) => Value::Num(n.as_f64()?),
                serde_json::Value::String(s) => Value::Str(s),
                _ => return None,
            };
            Some((k, v))
        })
        .collect()
}

#[cfg(test)]
mod tests_day;

#[cfg(test)]
pub(crate) mod tests {
    use super::ground::Ground;
    use super::*;
    use std::collections::BTreeMap;
    use vox_core::body::Occupancy;
    use vox_core::{Bounds, World};

    /// The design's walker profile (`docs/design/ai-navigation.md`, section 3).
    pub(super) const WALKER: &str = r#"{ "profile": "walker", "version": 1,
      "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
      "swims": false, "opens_doors": true,
      "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
      "tags": { "burnable": 1.2 },
      "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
      "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
      "smooth": true }"#;
    const WANDER: &str = r#"{"brain":"wander","version":1,"root":{"wander":4}}"#;
    /// Walks to a cell inside a sealed room (see `sealed_room`).
    pub(super) const TRAPPED: &str = r#"{"brain":"trapped","version":1,"root":{"move_to":[30,1,30]}}"#;
    /// Walks to a cell high in the air, with nothing to stand on near it.
    pub(super) const SKYWARD: &str = r#"{"brain":"skyward","version":1,"root":{"move_to":[0,60,0]}}"#;
    pub(super) const DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Villager","look":"none",
      "profile":"walker","brain":"wander","speed":1.5},
      {"id":"guard","name":"Guard","look":"none","profile":"walker","brain":"trapped","speed":1.5},
      {"id":"bird","name":"Bird","look":"none","profile":"walker","brain":"skyward","speed":1.5}]}"#;

    /// A villager that wanders (`WANDER`) with the walker profile, plus two test brains.
    pub(crate) fn files() -> AgentFiles {
        let mut s = BTreeMap::new();
        s.insert("agents/defs.json".to_string(), DEFS.to_string());
        s.insert("agents/brains/wander.json".to_string(), WANDER.to_string());
        s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
        s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
        s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
        AgentFiles::from_sources(s).expect("the agent files parse")
    }

    /// A stone floor at y = 0 over x and z in -40..40.
    pub(super) fn floor_world() -> World {
        let mut w = World::new(Bounds::default(), 2);
        for x in -40..40 {
            for z in -40..40 {
                w.set([x, 0, z], 1);
            }
        }
        w
    }

    /// The floor, with a closed room round x and z 28..=32 (walls at 27 and 33, a roof at 11):
    /// standable inside, unreachable from outside.
    fn sealed_room() -> World {
        let mut w = floor_world();
        for y in 1..=11 {
            for i in 27..=33 {
                for c in [[i, y, 27], [i, y, 33], [27, y, i], [33, y, i]] {
                    w.set(c, 1);
                }
            }
        }
        for x in 27..=33 {
            for z in 27..=33 {
                w.set([x, 11, z], 1);
            }
        }
        w
    }

    pub(super) fn villager(home: [f32; 3], leash_m: f32) -> Agent {
        Agent { def: "villager".into(), home, leash_m, params: "{}".into() }
    }

    fn agents_with(placed: &[(u32, [f32; 3], Agent)]) -> Agents {
        let mut a = Agents::new(files());
        a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
        a
    }

    #[test]
    fn a_wandering_agent_walks_near_its_player_and_stays_on_its_leash() {
        let world = floor_world();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let home = [0.5, 1.0, 0.5];
        let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
        let start = a.live[&EntityId(1)].mover.at();
        let players = [(7u32, [12.5, 1.0, 0.5])];
        let leash = in_blocks(2.0) + 1.0;
        let mut moved = false;
        for tick in 0..50 {
            a.step(&ground, &players, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
            let p = a.live[&EntityId(1)].mover.at();
            moved |= (p[0] - start[0]).abs() + (p[2] - start[2]).abs() > 0.05;
            assert!(dist2(p, home).sqrt() <= leash, "off the leash at tick {tick}: {p:?}");
            assert!(!ground.solid(cell_of(p)), "feet in a block at tick {tick}: {p:?}");
        }
        assert!(moved, "the agent never moved");
    }

    #[test]
    fn a_failed_search_spends_the_expansions_and_the_next_goal_waits() {
        let world = sealed_room();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let home = [0.5, 1.0, 0.5];
        let guard = Agent { def: "guard".into(), home, leash_m: 16.0, params: "{}".into() };
        let mut a = agents_with(&[(1, home, guard.clone()), (2, [2.5, 1.0, 0.5], guard)]);
        a.step(&ground, &[(7u32, [4.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
        // the first floods the floor looking for a way in (more than the world's 1,024 a tick,
        // never more than one search's 4,096) and walks the partial path; the second waits its
        // turn
        assert!(a.live[&EntityId(1)].partial, "no way in: a partial path");
        assert!(!a.live[&EntityId(1)].pending);
        assert!(a.live[&EntityId(2)].pending, "the second goal waits for the next tick");
        assert_eq!(a.live[&EntityId(2)].last, Some(StepResult::Moving));
        assert!(a.expanded > 1_024 && a.expanded <= u64::from(MAX_SEARCH), "{} expanded", a.expanded);
    }

    /// However many goals fail, the searches expand at most 1,024 cells a tick on average, plus
    /// one search's overrun: a profile's larger `max_nodes` is cut to `MAX_SEARCH`.
    #[test]
    fn the_searches_keep_to_the_worlds_expansions_over_many_ticks() {
        let world = sealed_room();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let home = [0.5, 1.0, 0.5];
        let guards: Vec<(u32, [f32; 3], Agent)> = (1..=20)
            .map(|i| {
                let at = [0.5 + (i % 5) as f32, 1.0, 0.5 + (i / 5) as f32];
                (i, at, Agent { def: "guard".into(), home: at, leash_m: 16.0, params: "{}".into() })
            })
            .collect();
        let mut a = agents_with(&guards);
        for tick in 0..30u64 {
            a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
            let ticks = tick + 1;
            assert!(a.expanded <= 1_024 * ticks + u64::from(MAX_SEARCH), "tick {tick}: {} expanded", a.expanded);
        }
        assert!(a.expanded > 1_024 * 10, "the guards searched: {}", a.expanded);
    }

    /// The first 256 placed agents (by id) come alive; an agent whose def changes starts afresh,
    /// one whose home or leash changes keeps going with the new ones.
    #[test]
    fn sync_caps_the_live_agents_and_follows_their_edits() {
        let home = [0.5, 1.0, 0.5];
        let v = villager(home, 2.0);
        let placed: Vec<(EntityId, [f32; 3], &Agent)> = (1..=300).map(|i| (EntityId(i), home, &v)).collect();
        let mut a = Agents::new(files());
        a.sync(placed.iter().copied(), &|_| false, 0);
        assert_eq!(a.live.len(), MAX_PLACED);
        assert_eq!(a.live.keys().next_back(), Some(&EntityId(MAX_PLACED as u32)));
        let mut moved = villager([4.5, 1.0, 0.5], 3.0);
        moved.home = [4.5, 1.0, 0.5];
        a.live.get_mut(&EntityId(1)).unwrap().mind.blackboard.insert("k".into(), Value::Bool(true));
        a.sync([(EntityId(1), home, &moved)].into_iter(), &|_| false, 0);
        let l = &a.live[&EntityId(1)];
        assert_eq!((l.home, l.leash), ([4.5, 1.0, 0.5], in_blocks(3.0)));
        assert!(l.mind.blackboard.contains_key("k"), "the same def keeps its mind");
        let mut guard = villager(home, 2.0);
        guard.def = "guard".into();
        a.sync([(EntityId(1), home, &guard)].into_iter(), &|_| false, 0);
        assert_eq!(a.live[&EntityId(1)].def, "guard");
        assert!(!a.live[&EntityId(1)].mind.blackboard.contains_key("k"), "another def starts afresh");
    }

    /// A turn follows the motion across the ground (+x is 64, -z is 128, -x is 192, +z is 0), a
    /// still agent keeps its heading, and a drop with no motion across is a fall.
    #[test]
    fn a_turn_follows_the_motion_and_a_still_agent_keeps_its_heading() {
        let home = [0.5, 1.0, 0.5];
        let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
        let l = a.live.get_mut(&EntityId(1)).unwrap();
        assert_eq!((l.yaw, l.anim), (0, Anim::Idle));
        l.observe([0.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
        assert_eq!((l.yaw, l.anim), (64, Anim::Walk), "east");
        l.observe([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
        assert_eq!((l.yaw, l.anim), (64, Anim::Idle), "still: the heading stays");
        l.observe([1.0, 1.0, 0.0], [1.0, 1.0, -1.0]);
        assert_eq!((l.yaw, l.anim), (128, Anim::Walk), "north is -z");
        l.observe([1.0, 1.0, -1.0], [1.0, 0.5, -1.0]);
        assert_eq!((l.yaw, l.anim), (128, Anim::Fall), "dropped with no motion across");
        assert_eq!((heading(0.0, 1.0), heading(-1.0, 0.0)), (0, 192), "south, west");
    }

    #[test]
    fn a_goal_with_nothing_to_stand_on_gives_up() {
        let world = floor_world();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let home = [0.5, 1.0, 0.5];
        let bird = Agent { def: "bird".into(), home, leash_m: 4.0, params: "{}".into() };
        let mut a = agents_with(&[(1, home, bird)]);
        a.step(&ground, &[(7u32, [4.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
        assert_eq!(a.live[&EntityId(1)].last, Some(StepResult::GaveUp));
        assert!(a.live[&EntityId(1)].goal.is_none());
    }

    #[test]
    fn an_agent_with_only_a_far_player_does_not_move() {
        let world = floor_world();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let home = [0.5, 1.0, 0.5];
        let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
        let start = a.live[&EntityId(1)].mover.at();
        let players = [(7u32, [400.5, 1.0, 0.5])]; // 100 m away
        for tick in 0..50 {
            a.step(&ground, &players, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        }
        assert_eq!(a.live[&EntityId(1)].mover.at(), start);
        assert!(!a.live[&EntityId(1)].awake);
    }

    #[test]
    fn at_most_max_awake_agents_wake_for_one_player() {
        let world = floor_world();
        let props = Occupancy::default();
        let ground = Ground { world: &world, water: None, floor: None, props: &props };
        let placed: Vec<(u32, [f32; 3], Agent)> = (0..200u32)
            .map(|i| {
                let p = [(i % 20) as f32 * 2.0 + 0.5, 1.0, (i / 20) as f32 * 2.0 + 0.5];
                (i, p, villager(p, 2.0))
            })
            .collect();
        let mut a = agents_with(&placed);
        a.step(&ground, &[(7u32, [0.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
        let awake = a.live.values().filter(|l| l.awake).count();
        assert!(awake <= MAX_AWAKE, "{awake} awake");
        assert_eq!(awake, MAX_AWAKE);
    }

    #[test]
    fn sync_adds_the_placed_agents_and_drops_the_rest() {
        let home = [0.5, 1.0, 0.5];
        let mut a = agents_with(&[(1, home, villager(home, 2.0)), (2, home, villager(home, 2.0))]);
        assert_eq!(a.live.len(), 2);
        let kept = villager(home, 2.0);
        let mut unknown = villager(home, 2.0);
        unknown.def = "ghost".into();
        a.sync([(EntityId(1), home, &kept), (EntityId(3), home, &unknown)].into_iter(), &|_| false, 0);
        let ids: Vec<EntityId> = a.live.keys().copied().collect();
        assert_eq!(ids, [EntityId(1)]);
    }

    /// Rows read at open start their agents where they were, and fall back to a fresh start where
    /// they do not fit: another def, a position inside the ground or past the leash, a mind that
    /// does not read; a mind saved under other brain files keeps its blackboard only.
    #[test]
    fn sync_starts_agents_from_their_rows_where_they_fit() {
        use persist::SavedAgent;
        let home = [0.5, 1.0, 0.5];
        let mut a = Agents::new(files());
        let brains = a.brains.clone();
        // a mind with a running node (a sequence on its second child) and a blackboard key
        let mind = r#"{"bb":{"met":"Ann"},"s":[[[],{"child":1}]]}"#;
        let row = |def: &str, at: [f32; 3], brains: &str, mind: &str| SavedAgent { def: def.into(), brains: brains.into(), at, mind: mind.into() };
        let near = [1.5, 1.0, 0.5];
        a.restore_from(BTreeMap::from([
            (EntityId(1), row("villager", near, &brains, mind)),
            (EntityId(2), row("guard", near, &brains, mind)),
            (EntityId(3), row("villager", [0.5, 1.0, 13.5], &brains, mind)),
            (EntityId(4), row("villager", near, "0000000000000000", mind)),
            (EntityId(5), row("villager", near, &brains, "{}")),
            (EntityId(6), row("villager", [0.5, 1.0, 2.5], &brains, mind)),
            (EntityId(7), row("ghost", near, &brains, mind)),
            (EntityId(9), row("villager", near, &brains, mind)),
        ]));
        assert!(a.restoring());
        let v = villager(home, 2.0);
        let mut ghost = villager(home, 2.0);
        ghost.def = "ghost".into();
        let placed = [1, 2, 3, 4, 5, 6].map(|i| (EntityId(i), home, &v)).into_iter().chain([(EntityId(7), home, &ghost)]);
        // the ground is a stone column at x 0, z 2
        a.sync(placed, &|c: Cell| c[0] == 0 && c[2] == 2, 50);
        assert!(!a.restoring(), "rows no agent used are dropped");
        let at = |i: u32| a.live[&EntityId(i)].mover.at();
        let met = |a: &Agents, i: u32| a.live[&EntityId(i)].mind.blackboard.get("met").cloned();
        let running = |a: &Agents, i: u32| a.live[&EntityId(i)].mind.to_json().contains("child");
        assert_eq!((at(1), met(&a, 1), running(&a, 1)), (near, Some(Value::Str("Ann".into())), true));
        assert_eq!((at(2), met(&a, 2)), (home, None), "another def's row starts fresh");
        assert_eq!((at(3), met(&a, 3), running(&a, 3)), (home, Some(Value::Str("Ann".into())), true), "past the leash: home");
        assert_eq!((at(4), met(&a, 4), running(&a, 4)), (near, Some(Value::Str("Ann".into())), false), "other brains: no running nodes");
        assert_eq!((at(5), met(&a, 5)), (near, None), "a bad mind starts fresh");
        assert_eq!(at(6), home, "inside the ground: home");
        // the ghost's def is not held: its row is kept, unused. Entity 9 is not placed: its row
        // goes at the next write.
        assert!(!a.live.contains_key(&EntityId(7)));
        assert!(a.parked.contains_key(&EntityId(7)));
        assert!(a.rows_gone());
        a.written.retain(|id, _| *id != EntityId(9));
        assert!(!a.rows_gone(), "a parked row is not a row gone");
    }
    #[test]
    fn a_herds_middle_counts_only_its_kin_within_reach() {
        let same = [(EntityId(1), [0.0, 0.0, 0.0]), (EntityId(2), [10.0, 0.0, 0.0]), (EntityId(3), [0.0, 0.0, 20.0]), (EntityId(4), [100.0, 0.0, 0.0])];
        // 1 sees 2 and 3 within 25 blocks, not 4: the middle of the three
        assert_eq!(herd_middle(&same, EntityId(1), [0.0; 3], 25.0), Some([10.0 / 3.0, 20.0 / 3.0]));
        // 4 is alone
        assert_eq!(herd_middle(&same, EntityId(4), [100.0, 0.0, 0.0], 25.0), None);
        // and so is anyone whose kin are out of reach
        assert_eq!(herd_middle(&same, EntityId(1), [0.0; 3], 5.0), None);
    }

    /// An agent's roles come from its params and a wanted player turns the guards, and only the
    /// guards, hostile (and calm again when no one is wanted).
    #[test]
    fn guards_turn_hostile_when_someone_is_wanted() {
        let home = [0.5, 1.0, 0.5];
        let mut guard = villager(home, 2.0);
        guard.params = r#"{"roles": ["guard"], "factions": ["town"]}"#.into();
        let mut a = agents_with(&[(1, home, guard), (2, home, villager(home, 2.0))]);
        assert_eq!(a.actor(EntityId(1)).unwrap().roles, vec!["guard".to_string()]);
        assert_eq!(a.count_role("guard"), 1);
        a.set_wanted(true);
        assert_eq!(a.live[&EntityId(1)].mind.blackboard.get("hostile"), Some(&Value::Bool(true)));
        assert_eq!(a.live[&EntityId(2)].mind.blackboard.get("hostile"), None, "a villager is not a guard");
        a.set_wanted(false);
        assert_eq!(a.live[&EntityId(1)].mind.blackboard.get("hostile"), Some(&Value::Bool(false)));
        // the same laws answer for them by role: a guard may harm where a villager may not
        use vox_core::rules::{Area, Effect, Law, Rules, Verb, Who, Zone};
        let law = Law::new(Verb::Harm, Effect::Refuse).except([Who::Role("guard".into())]);
        let rules = Rules { preset: None, zones: vec![Zone { name: "keep".into(), area: Area::World, owners: vec![], preset: None, laws: vec![law] }] };
        assert!(!rules.check(a.actor(EntityId(1)).unwrap(), Verb::Harm, [0, 0, 0]).blocks());
        assert!(rules.check(a.actor(EntityId(2)).unwrap(), Verb::Harm, [0, 0, 0]).blocks());
    }
}
