//! Combat on the server: the one place that decides a hit (docs/design/combat.md). A player's
//! `ToServer::Ability` and an agent's attack both end in [`WorldState::resolve_use`], which tests
//! the ability's shape against the server's own bodies (`BodyView`) and lands each hit through
//! [`WorldState::apply_hit`]. A client says what it wants to use and where it aims, never what it
//! hit.
//!
//! The state lives in [`CombatWorld`], held inside `AgentWorld` (its own clock, one tick per 100 ms
//! `agent_step`, so it runs in a world with no agents too) and keyed by player id, so a player
//! who leaves is forgotten with `AgentWorld::forget_player` (a signed-in player in a world with damage
//! has theirs kept by account for a minute first: `WorldState::keep_vitals`). `combat_step` runs on the fast tick
//! (`fast_step`): wind-ups, agents' attacks and shots are resolved there (and a wind-up already due
//! before a player's next use, so the two land in the order they were begun). What happened goes out as
//! `ToClient::Combat`, queued by `emit_*` and sent together by `combat_flush`: to players within
//! [`NEAR_M`] of the event, and to the actor.
//!
//! Telegraph contract (the client draws from it): `at` is the caster's feet in 1/16 block, sizes
//! named `_x4` are quarter blocks, `yaw` is 256 steps of a turn with 0 facing +z
//! (`vox_core::combat::geom::forward`). A player caster is not sent their own telegraph: they
//! draw their wind-up from `Started`, and `Telegraph` has no field to tell their own from another's.

use std::collections::BTreeMap;

use vox_art::Rng;
use vox_core::body::Player as PlayerSize;
use vox_core::Cell;
use vox_core::combat::ability::{self, Effect, Shape};
use vox_core::combat::{
    Aim, Body, Caster, Cooldowns, Hit, MAX_SHOTS_PER_OWNER, MAX_SHOTS_PER_WORLD, Pool, STAMINA_MAX, STAMINA_REGEN_AFTER_S, STAMINA_REGEN_PER_S, Shot, ShotStep, Status, Swing, Who, launch, resolve_instant,
};
use vox_core::entity::EntityId;
use vox_core::wire::{AGENT_UNITS, CombatEvent, MAX_COMBAT_EVENTS, MAX_SHOTS_SENT, ShotState, TelegraphShape, sane_ability};

use super::*;
use crate::agents::combat::AgentAttack;

/// Players this near an event (metres) are told of it.
const NEAR_M: f32 = 24.0;
/// Seconds a combat tick stands for: `agent_step` runs every tick of 0.1 s, and advances the clock.
const TICK_S: f64 = 0.1;
/// A time this near the present (seconds) is the present to `BodyView::bodies`: the history holds
/// one sample a fast tick, so it has nothing finer, and its newest is older than a pose taken since.
const NOW_SLACK_S: f64 = 0.01;
/// Players this near a shot (metres) are told of it, and of its end.
const SHOT_NEAR_M: f32 = 64.0;
/// The farthest an aim point may be from the eyes (metres). A cap on what a client may send.
const AIM_MAX_M: f32 = 128.0;

/// Players this near (blocks, not metres) a death are in `AgentDied::nearby_conns`, for a drop a
/// boss shares among those who fought it (C11).
const DEATH_NEARBY_BLOCKS: f32 = 40.0;

/// Why a use was refused, as `CombatEvent::Refused` numbers them.
mod why {
    pub(super) const UNKNOWN: u8 = 0;
    pub(super) const COOLDOWN: u8 = 1;
    pub(super) const STAMINA: u8 = 2;
    pub(super) const BUSY: u8 = 3;
    pub(super) const RANGE: u8 = 4;
    pub(super) const DEAD: u8 = 5;
    pub(super) const OFF: u8 = 6;
}

/// An agent that has just gone down, as `on_agent_died` is told of it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgentDied {
    pub(crate) agent: u32,
    /// its def id
    pub(crate) def: String,
    /// its feet, in blocks
    pub(crate) at: [f32; 3],
    /// the last to hurt it (the rule: the last hitter gets the kill)
    pub(crate) killer: Option<Who>,
    /// the connections of the players (not witnesses) within [`DEATH_NEARBY_BLOCKS`] of `at`
    pub(crate) nearby_conns: Vec<u64>,
}

/// One player's fighting state, made at their first `Ability`.
pub(crate) struct PlayerCombat {
    pub(crate) stamina: Pool,
    pub(crate) cd: Cooldowns,
    pub(crate) swing: Swing,
    pub(crate) status: Status,
    /// the whole points of stamina they were last told (`Resources`)
    pub(crate) told_stamina: u16,
}

impl PlayerCombat {
    fn new(now: f64) -> PlayerCombat {
        PlayerCombat {
            stamina: Pool::full(STAMINA_MAX, STAMINA_REGEN_PER_S, STAMINA_REGEN_AFTER_S, now),
            cd: Cooldowns::new(),
            swing: Swing::default(),
            status: Status::default(),
            told_stamina: STAMINA_MAX as u16,
        }
    }
}

/// A wind-up in progress: the use resolves when the clock reaches `ready_at`. Dropping the entry is
/// how a wind-up will be interrupted (not in M1).
pub(crate) struct Pending {
    caster: Caster,
    ability: String,
    aim: Aim,
    ready_at: f64,
    /// the id its telegraph carried, and its shot's if it launches one
    id: u32,
}

#[cfg(test)]
impl Pending {
    pub(crate) fn set_caster(&mut self, who: Who) {
        self.caster.who = who;
    }
}

/// Everything combat keeps for a world.
pub(crate) struct CombatWorld {
    pub(crate) players: BTreeMap<u32, PlayerCombat>,
    /// shots in flight (stepped each fast tick by `step_shots`)
    pub(crate) shots: Vec<Shot>,
    next_shot: u32,
    /// combat ticks since the world started, advanced once per `agent_step`. Its own clock, not
    /// the agents': a world with no agents does not step them, and combat must still go on.
    tick: u64,
    pub(crate) pending: Vec<Pending>,
    /// what to send, by connection; `combat_flush` groups it
    out: Vec<(u64, CombatEvent)>,
    rng: Rng,
    /// every death `on_agent_died` was told of, for tests to read
    #[cfg(test)]
    pub(crate) died_log: Vec<AgentDied>,
}

impl Default for CombatWorld {
    fn default() -> Self {
        CombatWorld { players: BTreeMap::new(), shots: Vec::new(), next_shot: 1, tick: 0, pending: Vec::new(), out: Vec::new(), rng: Rng::new(0x636f_6d62_6174), #[cfg(test)] died_log: Vec::new() }
    }
}

impl CombatWorld {
    /// The combat clock in seconds, for cooldowns, pools, swings and wind-ups.
    pub(crate) fn now_s(&self) -> f64 {
        self.tick as f64 * TICK_S
    }

    /// One agent tick has passed.
    pub(crate) fn advance(&mut self) {
        self.tick += 1;
    }

    /// Drops the wind-ups of `who`: they died, and must not strike from where they fell when they are back.
    pub(crate) fn drop_windups(&mut self, who: Who) {
        self.pending.retain(|p| p.caster.who != who);
    }

    /// Forgets a player who has left: their state and any wind-up of theirs. Shots they fired fly on.
    pub(crate) fn forget(&mut self, player: u32) {
        self.players.remove(&player);
        self.drop_windups(Who::Player(player));
    }

    /// The next id for a telegraph or a shot (never 0).
    fn next_id(&mut self) -> u32 {
        let id = self.next_shot;
        self.next_shot = self.next_shot.checked_add(1).unwrap_or(1);
        id
    }

    fn shots_of(&self, who: Who) -> usize {
        self.shots.iter().filter(|s| s.owner == who).count()
    }

    /// Whether `who` may have one more shot in the air.
    fn shot_room(&self, who: Who) -> bool {
        self.shots.len() < MAX_SHOTS_PER_WORLD && self.shots_of(who) < MAX_SHOTS_PER_OWNER
    }
}

/// The bodies a hit is tested against.
pub(crate) trait BodyView {
    /// Every body that may be hit, as they stood at `at_time` (world seconds, `WorldState::clock_s`).
    fn bodies(&self, at_time: f64) -> Vec<Body>;

    /// Every body that may be hit, where it stands now, however long after the clock was read this runs.
    fn bodies_now(&self) -> Vec<Body> {
        self.bodies(f64::INFINITY)
    }
}

impl BodyView for WorldState {
    fn bodies(&self, at_time: f64) -> Vec<Body> {
        let size = PlayerSize::at(self.cfg.scale());
        let mut out: Vec<Body> = self
            .players
            .values()
            .filter(|p| !p.witness && !p.dead)
            .filter_map(|p| Some(Body { who: Who::Player(p.id), feet: p.at?, half: size.half, height: size.height }))
            .collect();
        out.extend(self.agents.agents.bodies());
        // players come from a hash map: a fixed order keeps one seed's damage rolls the same
        out.sort_by_key(|b| match b.who {
            Who::Player(id) => (0, id),
            Who::Agent(id) => (1, id),
        });
        // A time in the past moves each body's feet to where the history has it. Every caller asks
        // for now today (`bodies_now`: no message names a past moment), so no hit is rewound yet. A body the
        // history does not know stays where it stands.
        if at_time < self.clock_s() - NOW_SLACK_S {
            let past = self.rewound(at_time);
            for b in &mut out {
                if let Some(&(_, feet)) = past.iter().find(|(who, _)| *who == b.who) {
                    b.feet = feet;
                }
            }
        }
        out
    }
}

/// Whether players may hurt players. M1 (owner decision D3): never. This is the hook for PvP zones.
fn pvp_allowed(_from: Who, _to: Who) -> bool {
    false
}

/// Whether a use by `from` may hurt `to`: anyone may hurt an agent but another agent, an agent may
/// hurt a player, a player hurts a player only where `pvp_allowed` says so.
fn may_hit(from: Who, to: Who) -> bool {
    match (from, to) {
        (Who::Player(_), Who::Agent(_)) | (Who::Agent(_), Who::Player(_)) => true,
        (Who::Agent(_), Who::Agent(_)) => false,
        (Who::Player(_), Who::Player(_)) => pvp_allowed(from, to),
    }
}

/// A position in 1/16 blocks, as the wire has it (a value out of range saturates, NaN is 0).
fn units(at: [f32; 3]) -> [i32; 3] {
    at.map(|v| (v * AGENT_UNITS as f32).round() as i32)
}

/// A length in blocks as quarter blocks (`_x4` on the wire), at least 1.
fn x4(blocks: f32) -> u16 {
    (blocks * 4.0).round().clamp(1.0, f32::from(u16::MAX)) as u16
}

/// A shot as the wire lists it: position in 1/16 block, velocity in 1/16 block a tenth of a second.
/// 0 is an arrow (`shoot`), 1 a bolt (the other ranged abilities).
fn shot_state(s: &Shot) -> ShotState {
    let per_tenth = AGENT_UNITS as f32 * 0.1;
    ShotState {
        id: s.id,
        ability_kind: u8::from(s.ability != "shoot"),
        at: units(s.pos),
        vel: s.vel.map(|v| (v * per_tenth).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16),
    }
}

/// A heading as 256 steps of a turn.
fn yaw_byte(yaw: f32) -> u8 {
    if !yaw.is_finite() {
        return 0;
    }
    ((yaw / std::f32::consts::TAU).rem_euclid(1.0) * 256.0).round() as u32 as u8
}

/// Tenths of a second, at most 255.
fn tenths_u8(secs: f32) -> u8 {
    (secs * 10.0).round().clamp(0.0, 255.0) as u8
}

impl WorldState {
    /// `ToServer::Ability` (docs/design/combat.md). Refused, with `CombatEvent::Refused` to the sender,
    /// unless damage is on here and not Limbo, the message is well formed and names a known
    /// ability, the player is alive, they are under the rate limit (the edit bucket), their swing
    /// is over, the ability is off cooldown, and they have the stamina; then the swing starts and
    /// the use runs (now, or after its wind-up).
    pub(super) fn ability_used(&mut self, conn: u64, now: f64, id: String, aim: [f32; 3], target: Option<u32>, seq: u16) {
        let refuse = |s: &mut Self, why: u8| {
            s.emit_to(conn, CombatEvent::Refused { seq, why });
            s.combat_flush();
        };
        if !self.damage_here() {
            return refuse(self, why::OFF);
        }
        if !sane_ability(&id, &aim) {
            return refuse(self, why::UNKNOWN);
        }
        // M1: both kits are open to everyone and the kit is the player's own choice, so the server
        // checks only that the ability exists
        let Some(def) = ability::builtin().get(&id) else {
            return refuse(self, why::UNKNOWN);
        };
        let size = PlayerSize::at(self.cfg.scale());
        // A wind-up due by now lands before this use: the fast tick that would resolve it may not
        // have run since the combat clock reached it. Before the player is read, as an agent's blow
        // may kill them.
        self.resolve_due(self.agents.combat.now_s());
        let Some(p) = self.players.get_mut(&conn) else { return };
        let (pid, Some(feet)) = (p.id, p.at) else {
            return refuse(self, why::DEAD);
        };
        if p.dead || p.health.is_none() || p.witness {
            return refuse(self, why::DEAD);
        }
        if !p.bucket.take(now) {
            return refuse(self, why::BUSY);
        }

        let who = Who::Player(pid);
        let eye = [feet[0], feet[1] + size.eyes, feet[2]];
        let reach = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
        if reach(eye, aim) > self.blocks(AIM_MAX_M) {
            return refuse(self, why::RANGE);
        }
        let caster = Caster { who, feet, yaw: (aim[0] - feet[0]).atan2(aim[2] - feet[2]), eyes: size.eyes };
        let aim = Aim { point: aim, target: target.map(Who::Agent) };
        let block_m = self.cfg.scale().block_m();
        let bodies = self.bodies_now();
        match def.shape {
            // an ability on a picked body needs that body, within reach
            Shape::Target { reach_m } => {
                let chest = [feet[0], feet[1] + size.eyes * 0.5, feet[2]];
                if !bodies.iter().any(|b| Some(b.who) == aim.target && b.distance_from(chest) <= reach_m / block_m) {
                    return refuse(self, why::RANGE);
                }
            }
            Shape::Projectile { .. } => {
                if launch(def, &caster, &aim, block_m).is_none() {
                    return refuse(self, why::RANGE);
                }
                if !self.agents.combat.shot_room(who) {
                    return refuse(self, why::BUSY);
                }
            }
            Shape::Arc { .. } | Shape::SelfOnly => {}
        }

        let t = self.agents.combat.now_s();
        let pc = self.agents.combat.players.entry(pid).or_insert_with(|| PlayerCombat::new(t));
        if pc.swing.busy(t) {
            return refuse(self, why::BUSY);
        }
        if !pc.cd.ready(&id, t) {
            return refuse(self, why::COOLDOWN);
        }
        if !pc.stamina.spend(def.cost.stamina, t) {
            return refuse(self, why::STAMINA);
        }
        pc.cd.start(&id, t, f64::from(def.time.cooldown));
        pc.swing.begin(&id, t, f64::from(def.time.cast + def.time.recover));
        let secs_x10 = (def.time.cooldown * 10.0).round().clamp(0.0, f32::from(u16::MAX)) as u16;
        self.emit_to(conn, CombatEvent::Cooldown { id: id.clone(), secs_x10 });
        self.begin_use(caster, &id, aim, Some(conn), t, &bodies);
        self.combat_flush();
    }

    /// Gives a returning player the stamina, cooldowns and swing they left with (`keep_vitals`):
    /// stamina is brought up to now, as if they had stood here, and the client is told it and each
    /// cooldown still running.
    pub(super) fn restore_combat(&mut self, conn: u64, pid: u32, mut pc: PlayerCombat) {
        let now = self.agents.combat.now_s();
        pc.stamina.regen_to(now);
        pc.cd.prune(now);
        pc.told_stamina = pc.stamina.cur.floor() as u16;
        self.emit_to(conn, CombatEvent::Resources { stamina: pc.told_stamina, max: pc.stamina.max as u16 });
        for def in ability::builtin().iter().filter(|d| !pc.cd.ready(&d.id, now)) {
            let secs_x10 = (pc.cd.left(&def.id, now) * 10.0).round().clamp(0.0, f64::from(u16::MAX)) as u16;
            self.emit_to(conn, CombatEvent::Cooldown { id: def.id.clone(), secs_x10 });
        }
        self.agents.combat.players.insert(pid, pc);
        self.combat_flush();
    }

    /// Announces a use and runs it: at once, or after its wind-up (then also telegraphed, to everyone
    /// near but the caster `actor`).
    fn begin_use(&mut self, caster: Caster, ability: &str, aim: Aim, actor: Option<u64>, now: f64, bodies: &[Body]) {
        let Some(def) = ability::builtin().get(ability) else { return };
        let block_m = self.cfg.scale().block_m();
        let id = self.agents.combat.next_id();
        self.emit_near(caster.feet, actor, CombatEvent::Started { who: caster.who, id: ability.to_string(), cast_x10: tenths_u8(def.time.cast) });
        if def.time.cast <= 0.0 {
            self.resolve_use(&caster, ability, aim, id, bodies);
            return;
        }
        let shape = match def.shape {
            Shape::Arc { deg, reach_m } if deg >= 360.0 => Some(TelegraphShape::Circle { r_x4: x4(reach_m / block_m) }),
            Shape::Arc { deg, reach_m } => Some(TelegraphShape::Arc { deg: deg.round().clamp(1.0, 360.0) as u16, reach_x4: x4(reach_m / block_m) }),
            Shape::Target { reach_m } => Some(TelegraphShape::Circle { r_x4: x4(reach_m / block_m) }),
            Shape::Projectile { radius_m, range_m, .. } => Some(TelegraphShape::Line { len_x4: x4(range_m / block_m), w_x4: x4(2.0 * radius_m / block_m) }),
            Shape::SelfOnly => None,
        };
        if let Some(shape) = shape {
            let ev = CombatEvent::Telegraph { shot_or_zone: id, shape, at: units(caster.feet), yaw: yaw_byte(caster.yaw), secs_x10: tenths_u8(def.time.cast) };
            self.emit_near_but(caster.feet, actor, ev);
        }
        self.agents.combat.pending.push(Pending { caster, ability: ability.to_string(), aim, ready_at: now + f64::from(def.time.cast), id });
    }

    /// Resolves one use against `bodies`: an arc or an aimed target hits what it hits now, a
    /// projectile becomes a shot (stepped elsewhere).
    fn resolve_use(&mut self, caster: &Caster, ability: &str, aim: Aim, id: u32, bodies: &[Body]) {
        let Some(def) = ability::builtin().get(ability) else { return };
        let block_m = self.cfg.scale().block_m();
        match def.shape {
            Shape::SelfOnly => {}
            Shape::Projectile { .. } => {
                let Some(spawn) = launch(def, caster, &aim, block_m) else { return };
                if self.agents.combat.shot_room(caster.who) {
                    self.agents.combat.shots.push(Shot::spawn(id, caster.who, &spawn));
                }
            }
            Shape::Arc { .. } | Shape::Target { .. } => {
                // who may be hit at all, so a crowd of players does not use up the hits an agent could take
                let targets: Vec<Body> = bodies.iter().filter(|b| may_hit(caster.who, b.who)).copied().collect();
                let WorldState { world, agents: aw, .. } = self;
                let solid = |c| world.solid(c);
                let hits = resolve_instant(def, caster, &aim, &targets, &solid, block_m, &mut aw.combat.rng);
                for hit in hits {
                    // where the target stands, from the bodies the hit was tested against
                    if let Some(feet) = bodies.iter().find(|b| b.who == hit.who).map(|b| b.feet) {
                        self.apply_hit(caster.who, &hit, feet);
                    }
                }
            }
        }
    }

    /// Lands one hit. An agent takes it through `Agents::receive_hit` and `apply_status`. A player
    /// takes it only from an agent (or where `pvp_allowed`): `laws_forbid_harm` is asked once,
    /// then `hurt_now` runs the existing death path.
    pub(super) fn apply_hit(&mut self, from: Who, hit: &Hit, feet: [f32; 3]) {
        if !may_hit(from, hit.who) {
            return;
        }
        let actor = self.conn_of(from);
        let tick = self.agents.clock_now();
        match hit.who {
            Who::Agent(id) => {
                let id = EntityId(id);
                let Some(out) = self.agents.agents.receive_hit(id, hit.amount, from, tick) else { return };
                self.agents.agents.apply_status(id, hit.slow, hit.knock, tick);
                let at = units(feet);
                self.emit_near_units(at, actor, CombatEvent::Hit { from, to: hit.who, amount: hit.amount, kill: out.died, at });
                self.emit_near_units(at, actor, CombatEvent::AgentHp { id: id.0, hp: out.hp, max: out.max });
                if out.died {
                    self.emit_near_units(at, actor, CombatEvent::Down { id: id.0 });
                    // `receive_hit` says `died` once, so the hook runs once per death
                    if let Some((def, killer)) = self.agents.agents.fall_of(id) {
                        let nearby_conns = self.conns_within(feet, DEATH_NEARBY_BLOCKS);
                        self.on_agent_died(AgentDied { agent: id.0, def, at: feet, killer, nearby_conns });
                    }
                }
            }
            Who::Player(_) => {
                let Some(conn) = self.conn_of(hit.who) else { return };
                let Some(p) = self.players.get(&conn) else { return };
                let (Some(hp), false) = (p.health.as_ref().map(|h| h.hp()), p.dead) else { return };
                // the laws may refuse harm here: then nothing happens and nothing is said
                if self.laws_forbid_harm(conn) {
                    return;
                }
                // the laws have just said yes, so `hurt_now` does not ask them again
                self.hurt_now(conn, hit.amount);
                let at = units(feet);
                let kill = hit.amount >= hp;
                self.emit_near_units(at, Some(conn), CombatEvent::Hit { from, to: hit.who, amount: hit.amount, kill, at });
                // a killed player has been sent back already: the blow does not push them there
                if !kill {
                    self.apply_impulse_to_player(conn, hit.knock);
                }
            }
        }
    }

    /// The one dispatcher for a death: loot first (C11), then the quest's kill step (D5). Nothing
    /// else reads a death, so a new consumer is added here and nowhere else.
    pub(super) fn on_agent_died(&mut self, died: AgentDied) {
        self.agents.combat.drop_windups(Who::Agent(died.agent));
        self.drop_loot_for(&died);
        let credited = self.kill_credit(&died);
        if !credited.is_empty() {
            self.quest_killed(&died.def, &credited);
        }
        #[cfg(test)]
        self.agents.combat.died_log.push(died);
    }

    /// Where loot is rolled and dropped: the only place it is (`loot.rs`).
    fn drop_loot_for(&mut self, died: &AgentDied) {
        crate::loot::drop_for_death(self, died);
    }

    /// The accounts that earn a kill: the killer's, and those of the other players here in the same
    /// party. `party_of` is keyed by account, so a member is found by their account, not their
    /// connection. A guest has no account, and a witness is never credited (nor counted as a party
    /// member), whatever their account. Sorted, no duplicates. Nothing for a kill by an agent.
    pub(super) fn kill_credit(&self, died: &AgentDied) -> Vec<u64> {
        let Some(Who::Player(pid)) = died.killer else { return Vec::new() };
        let Some(account) = self.players.values().find(|p| p.id == pid && !p.witness).and_then(|p| p.account) else { return Vec::new() };
        let mut out = vec![account];
        if let Some(party) = self.party_of.get(&account) {
            out.extend(self.players.values().filter(|p| !p.witness).filter_map(|p| p.account).filter(|a| self.party_of.get(a) == Some(party)));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The connections of the players (witnesses left out) within `radius` blocks of `at`, in order.
    fn conns_within(&self, at: [f32; 3], radius: f32) -> Vec<u64> {
        let mut out: Vec<u64> = self
            .players
            .iter()
            .filter(|(_, p)| !p.witness)
            .filter(|(_, p)| p.at.is_some_and(|a| (0..3).map(|i| (a[i] - at[i]).powi(2)).sum::<f32>() <= radius * radius))
            .map(|(c, _)| *c)
            .collect();
        out.sort_unstable();
        out
    }

    /// Knock-back on a player (`knock`: blocks to be pushed in all). Only a body the server owns
    /// (`--authoritative-moves`) is pushed: otherwise the player's place is the client's claim, and
    /// the server cannot move it. A blow's slow is not applied to players: the client's walk knows
    /// none and `Moved` carries none, so the server slowing alone would only pull them back.
    fn apply_impulse_to_player(&mut self, conn: u64, knock: [f32; 3]) {
        let (size, now) = (self.cfg.block_size, self.started.elapsed().as_secs_f64());
        let Some(p) = self.players.get_mut(&conn) else { return };
        if let Some(w) = p.walk.as_mut().filter(|w| w.owned) {
            w.push(knock, size);
            // the server's own doing: the move check must not count it against them
            // (a knock that is not a number pushes nobody, and `min` would make it the longest)
            let far = knock[0].hypot(knock[2]);
            if far.is_finite() {
                p.moves.pushed(far.min(vox_core::combat::ability::KNOCK_MAX_M / size), now);
            }
        }
    }

    /// The connection of a player, if `who` is one here.
    fn conn_of(&self, who: Who) -> Option<u64> {
        let Who::Player(pid) = who else { return None };
        self.players.iter().find(|(_, p)| p.id == pid).map(|(c, _)| *c)
    }

    /// One step of combat, each fast tick of `dt` seconds: resolves the wind-ups that are due,
    /// starts the attacks agents began, flies the shots, brings stamina back and sends what happened.
    pub(crate) fn combat_step(&mut self, dt: f32) {
        let now = self.agents.combat.now_s();
        self.resolve_due(now);
        // taken every step, and dropped where damage is off: no one is told of a blow that cannot
        // land
        let attacks = self.agents.agents.take_attacks();
        let attacks = if self.damage_here() { attacks } else { Vec::new() };
        // a list for each use: an earlier blow of this step may have killed a player, who then
        // stands somewhere else
        for AgentAttack { ability, caster, aim } in attacks {
            let bodies = self.bodies_now();
            self.begin_use(caster, &ability, aim, None, now, &bodies);
        }
        // after the wind-ups, so a shot launched this step flies at once
        self.step_shots(dt);
        // stamina: back with time; each player is told when it moved by a whole point
        for (conn, p) in &self.players {
            let Some(pc) = self.agents.combat.players.get_mut(&p.id) else { continue };
            pc.status.prune(now);
            pc.cd.prune(now);
            pc.stamina.regen_to(now);
            let points = pc.stamina.cur.floor() as u16;
            if points.abs_diff(pc.told_stamina) >= 1 {
                pc.told_stamina = points;
                self.agents.combat.out.push((*conn, CombatEvent::Resources { stamina: points, max: pc.stamina.max as u16 }));
            }
        }
        self.combat_flush();
        self.send_shots();
    }

    /// Resolves the wind-ups due by `now` (combat's clock). Where damage is off they are dropped, so
    /// damage turned off stops a blow that was begun just before.
    fn resolve_due(&mut self, now: f64) {
        // with the swing's slack (`Swing::busy`), so a wind-up resolves no later than the swing that guards it ends
        let slack = vox_core::combat::pool::TIME_SLACK_S;
        let (due, wait): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.agents.combat.pending).into_iter().partition(|p| p.ready_at <= now + slack);
        self.agents.combat.pending = wait;
        if !self.damage_here() {
            return;
        }
        for p in due {
            // a list for each: an earlier blow may have killed a player
            let bodies = self.bodies_now();
            // a caster who is gone or down by now does not strike
            if bodies.iter().any(|b| b.who == p.caster.who) {
                self.resolve_use(&p.caster, &p.ability, p.aim, p.id, &bodies);
            }
        }
    }

    /// Flies every shot for `dt` seconds through the world's blocks and the fighters' boxes, and
    /// ends the ones that hit or ran out. A shot is its owner's only while it leaves them: after that, and for a shot whose
    /// owner has gone, it meets only what its owner may hurt, so a shot already in the air lands
    /// after its shooter disconnects, and passes through bodies it could not harm.
    fn step_shots(&mut self, dt: f32) {
        if self.agents.combat.shots.is_empty() {
            return;
        }
        let bodies = self.bodies_now();
        let floor = self.endless_floor();
        let mut shots = std::mem::take(&mut self.agents.combat.shots);
        let mut ended: Vec<(Shot, ShotStep)> = Vec::new();
        {
            // The agents' ground: the endless floor, every block that is not water (a shot flies
            // over water) and the cells of colliding props.
            let (world, palette, agents) = (&self.world, &self.cfg.palette, &self.agents);
            let solid = |c: Cell| {
                let b = world.get(c);
                floor.is_some_and(|f| c[1] < f) || (b != 0 && palette.get(usize::from(b) - 1).is_none_or(|n| n != "water")) || agents.prop_at(c)
            };
            shots.retain_mut(|shot| {
                let mine: Vec<Body> =
                    bodies.iter().filter(|b| if b.who == shot.owner { !shot.cleared_owner } else { may_hit(shot.owner, b.who) }).copied().collect();
                match shot.step(dt, &solid, &mine) {
                    ShotStep::Flying => true,
                    end => {
                        ended.push((shot.clone(), end));
                        false
                    }
                }
            });
        }
        self.agents.combat.shots = shots;
        for (shot, end) in ended {
            let (at, hit) = match end {
                ShotStep::HitBody { who, at } => {
                    // a shot already in the air when damage went off ends without harm
                    if self.damage_here() {
                        self.shot_lands(&shot, who, &bodies);
                    }
                    (at, true)
                }
                ShotStep::HitBlock { at, .. } => (at, true),
                ShotStep::Expired => (shot.pos, false),
                ShotStep::Flying => continue,
            };
            let owner = self.conn_of(shot.owner);
            self.queue_within(SHOT_NEAR_M, at, owner, true, CombatEvent::ShotGone { id: shot.id, at: units(at), hit });
        }
    }

    /// A shot reached `who`: the damage and slow of its ability land through `apply_hit`.
    fn shot_lands(&mut self, shot: &Shot, who: Who, bodies: &[Body]) {
        let Some(def) = ability::builtin().get(&shot.ability) else { return };
        let Some(feet) = bodies.iter().find(|b| b.who == who).map(|b| b.feet) else { return };
        // the shots of a step fly against one list: an earlier one may have killed the target, who
        // no longer stands there
        if !self.bodies_now().iter().any(|b| b.who == who && b.feet == feet) {
            return;
        }
        let mut amount = 0u8;
        let mut slow = None;
        for e in &def.effects {
            match *e {
                Effect::Damage { min, max } => {
                    let span = u32::from(max.saturating_sub(min)) + 1;
                    amount = amount.saturating_add((u32::from(min) + self.agents.combat.rng.below(span)).min(u32::from(u8::MAX)) as u8);
                }
                Effect::Slow { factor, secs } => slow = slow.or(Some((factor, secs))),
                // no shot in the kits pushes, and a push needs a direction the shot's body has not given
                Effect::Knockback { .. } => {}
            }
        }
        self.apply_hit(shot.owner, &Hit { who, amount, knock: [0.0; 3], slow }, feet);
    }

    /// Tells each player the shots within [`SHOT_NEAR_M`] of them, nearest first and at most
    /// [`MAX_SHOTS_SENT`] (a longer list is refused whole by the receiver), in one message.
    fn send_shots(&mut self) {
        if self.agents.combat.shots.is_empty() {
            return;
        }
        let r = self.blocks(SHOT_NEAR_M);
        let mut gone = Vec::new();
        for (conn, p) in &self.players {
            let Some(at) = p.at else { continue };
            let mut near: Vec<(f32, &Shot)> = self
                .agents
                .combat
                .shots
                .iter()
                .map(|s| ((0..3).map(|i| (s.pos[i] - at[i]).powi(2)).sum::<f32>(), s))
                .filter(|(d, _)| *d <= r * r)
                .collect();
            if near.is_empty() {
                continue;
            }
            // stable: shots at one distance keep their launch order
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let list: Vec<ShotState> = near.into_iter().take(MAX_SHOTS_SENT).map(|(_, s)| shot_state(s)).collect();
            if !Self::send_to(&p.tx, &ToClient::Shots(list)) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    fn emit_to(&mut self, conn: u64, ev: CombatEvent) {
        self.agents.combat.out.push((conn, ev));
    }

    /// `ev` to every player within [`NEAR_M`] of `at` (blocks), and to `actor`.
    fn emit_near(&mut self, at: [f32; 3], actor: Option<u64>, ev: CombatEvent) {
        self.queue_near(at, actor, true, ev);
    }

    /// As `emit_near`, but not to `actor`.
    fn emit_near_but(&mut self, at: [f32; 3], actor: Option<u64>, ev: CombatEvent) {
        self.queue_near(at, actor, false, ev);
    }

    /// As `emit_near`, from a position in 1/16 blocks.
    fn emit_near_units(&mut self, at: [i32; 3], actor: Option<u64>, ev: CombatEvent) {
        self.queue_near(at.map(|v| v as f32 / AGENT_UNITS as f32), actor, true, ev);
    }

    fn queue_near(&mut self, at: [f32; 3], actor: Option<u64>, to_actor: bool, ev: CombatEvent) {
        self.queue_within(NEAR_M, at, actor, to_actor, ev);
    }

    /// `ev` to every player within `metres` of `at` (blocks), and to `actor` when `to_actor`.
    fn queue_within(&mut self, metres: f32, at: [f32; 3], actor: Option<u64>, to_actor: bool, ev: CombatEvent) {
        let r = self.blocks(metres);
        for (conn, p) in &self.players {
            let is_actor = Some(*conn) == actor;
            let near = p.at.is_some_and(|a| (0..3).map(|i| (a[i] - at[i]).powi(2)).sum::<f32>() <= r * r);
            if (is_actor && to_actor) || (!is_actor && near) {
                self.agents.combat.out.push((*conn, ev.clone()));
            }
        }
    }

    /// Sends what was queued: one `ToClient::Combat` per player (more only past the receiver's cap
    /// of [`MAX_COMBAT_EVENTS`]). A player whose queue is full is dropped, as `broadcast` drops one.
    fn combat_flush(&mut self) {
        if self.agents.combat.out.is_empty() {
            return;
        }
        let mut by_conn: BTreeMap<u64, Vec<CombatEvent>> = BTreeMap::new();
        for (conn, ev) in std::mem::take(&mut self.agents.combat.out) {
            by_conn.entry(conn).or_default().push(ev);
        }
        let mut gone = Vec::new();
        for (conn, events) in by_conn {
            let Some(p) = self.players.get(&conn) else { continue };
            for chunk in events.chunks(MAX_COMBAT_EVENTS) {
                if !Self::send_to(&p.tx, &ToClient::Combat(chunk.to_vec())) {
                    gone.push(conn);
                    break;
                }
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }
}
