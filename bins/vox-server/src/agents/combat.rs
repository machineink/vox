//! Agents in a fight: the health, abilities, status effects and downtime of an agent whose def has
//! a `combat` block (`vox_core::agent::CombatStats`). An agent with no `combat` block has no
//! [`Vitals`] and takes no part: it is never hit, never attacks.
//!
//! The agent step starts an ability when its brain asks (`Intent::Ability`) and records the attack
//! for the world to resolve ([`Agents::take_attacks`]); the world hands hits back through
//! [`Agents::receive_hit`] and [`Agents::apply_status`]. A lethal hit puts the agent down: it is
//! not shown, not hit and not thought for, until its respawn time passes (or for good when its def
//! has none). The `Agent` entity itself is never touched.
//!
//! A brain's `cooldown` node starts its timer when its `ability` node finishes, and that node
//! always succeeds, even when [`Live::try_ability`] refuses the cast (a swing still running). So
//! the cooldown numbers in a brain's JSON are a ceiling on the rate, not the rate: the Crypt Lord's
//! cleave on the tick after a slam does nothing and still spends its 5 s. A later fix would have
//! the `ability` node fail when the cast is refused; tune the crypt's numbers with this in mind.
//!
//! One clock: the agents' tick, turned into seconds once, by [`now_s`], for the combat types
//! (`Cooldowns`, `Swing`, `Status`), which all take seconds.

use std::collections::BTreeSet;
use std::sync::Mutex;

use vox_core::agent::CombatStats;
use vox_core::body::PLAYER_HEIGHT;
use vox_core::combat::ability::{self, Shape};
use vox_core::combat::status::KNOCK_HALF_LIFE_S;
use vox_core::combat::{Aim, Body as CombatBody, Caster, Cooldowns, Status, Swing, Who};

use super::*;

/// Seconds out of combat before an agent starts to heal (as `health::REGEN_AFTER_S`).
pub(super) const HEAL_AFTER_S: f64 = 10.0;
/// Seconds between one half-heart healed and the next (as `health::REGEN_EVERY_S`).
pub(super) const HEAL_EVERY_S: f64 = 5.0;
/// An ability is tried when a player is within its reach (or range) and this many blocks more: a
/// cheap gate, the resolver does the real test.
const REACH_SLACK: f32 = 1.0;
/// Where a player's chest is, as a share of their height.
const CHEST: f32 = 0.6;
/// The longest a knock-back lasts, in seconds: past six half-lives its speed is gone.
const KNOCK_SECS: f64 = 1.0;
/// The largest and smallest share of a def's hp a placed agent's `scale` param may give.
const SCALE_MIN: f64 = 0.25;
const SCALE_MAX: f64 = 4.0;

/// The agents' tick in seconds. Every combat time of an agent is on this clock.
pub(super) fn now_s(tick: u64) -> f64 {
    tick as f64 * f64::from(DT)
}

/// An agent's health and fighting state.
#[derive(Clone, Debug)]
pub(crate) struct Vitals {
    pub(crate) hp: u8,
    pub(crate) max: u8,
    /// the tick it comes back, while it is down (`u64::MAX`: it does not)
    pub(crate) down_until: Option<u64>,
    pub(crate) swing: Swing,
    pub(crate) cooldowns: Cooldowns,
    pub(crate) status: Status,
    /// who last hurt it, for what happens when it dies (read by the death hook, `on_agent_died`)
    pub(crate) last_hit_by: Option<Who>,
    /// the abilities it may use: the def's, less any the ability file does not have
    pub(crate) abilities: Vec<String>,
    /// when it last hurt or was hurt, and when it last healed (agent seconds)
    combat_at: f64,
    healed_at: f64,
}

/// What a hit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HitOutcome {
    pub(crate) hp: u8,
    pub(crate) max: u8,
    /// this hit took the last of its hp (reported once: a down agent takes no more)
    pub(crate) died: bool,
}

/// An ability an agent started this tick, for the world to resolve (`Agents::take_attacks`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgentAttack {
    pub(crate) ability: String,
    /// who uses it and from where; the heading faces the aim
    pub(crate) caster: Caster,
    /// the nearest player's chest, and that player
    pub(crate) aim: Aim,
}

/// The factor a placed agent's `params` `scale` gives its def's hp: absent or not a finite number
/// is 1.0, and it is clamped to 0.25 to 4.
fn hp_scale(params: &str) -> f64 {
    let scale = serde_json::from_str::<serde_json::Value>(params).ok().and_then(|p| p.get("scale")?.as_f64());
    scale.filter(|s| s.is_finite()).unwrap_or(1.0).clamp(SCALE_MIN, SCALE_MAX)
}

/// Abilities already reported as missing, so a world of fifty wolves says it once.
static REPORTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

impl Vitals {
    /// Full health for an agent of def `def` with `stats`, scaled by the placed `params`.
    pub(super) fn new(def: &str, stats: &CombatStats, params: &str) -> Vitals {
        let max = (f64::from(stats.max_hp) * hp_scale(params)).round().clamp(1.0, 255.0) as u8;
        let known = ability::builtin();
        let mut abilities = Vec::new();
        for id in &stats.abilities {
            if known.get(id).is_some() {
                abilities.push(id.clone());
            } else if REPORTED.lock().unwrap_or_else(|e| e.into_inner()).insert(format!("{def}/{id}")) {
                tracing::warn!("agent def {def}: ability {id:?} is not in the ability file: it loads without it");
            }
        }
        Vitals {
            hp: max,
            max,
            down_until: None,
            swing: Swing::default(),
            cooldowns: Cooldowns::new(),
            status: Status::default(),
            last_hit_by: None,
            abilities,
            combat_at: f64::NEG_INFINITY,
            healed_at: f64::NEG_INFINITY,
        }
    }
}

impl Live {
    /// Is it down (dead, waiting to come back)?
    pub(super) fn is_down(&self) -> bool {
        self.vitals.as_ref().is_some_and(|v| v.down_until.is_some())
    }

    /// Starts the ability `id` if it may: it has it, it is ready, it is not mid-swing and a player
    /// is within its reach. The attack is kept for `take_attacks`; the agent turns to face it.
    pub(super) fn try_ability(&mut self, id: &str, players: &[(PlayerId, [f32; 3])], height: f32, tick: u64) {
        let now = now_s(tick);
        let Some(v) = self.vitals.as_mut() else { return };
        if v.down_until.is_some() || !v.abilities.iter().any(|a| a == id) || v.swing.busy(now) || !v.cooldowns.ready(id, now) {
            return;
        }
        let Some(def) = ability::builtin().get(id) else { return };
        let reach_m = match def.shape {
            Shape::Arc { reach_m, .. } | Shape::Target { reach_m } => reach_m,
            Shape::Projectile { range_m, .. } => range_m,
            Shape::SelfOnly => 0.0,
        };
        let reach = in_blocks(reach_m) + REACH_SLACK;
        let at = self.mover.at();
        let Some(&(pid, p)) = players
            .iter()
            .filter(|(_, p)| dist2(at, *p) <= reach * reach)
            .min_by(|a, b| dist2(at, a.1).total_cmp(&dist2(at, b.1)).then(a.0.cmp(&b.0)))
        else {
            return;
        };
        if !v.swing.begin(id, now, f64::from(def.time.cast + def.time.recover)) {
            return;
        }
        v.cooldowns.start(id, now, f64::from(def.time.cooldown));
        v.combat_at = now;
        let (dx, dz) = (p[0] - at[0], p[2] - at[2]);
        if dx.hypot(dz) > MOVED {
            self.yaw = heading(dx, dz);
        }
        // the same heading the wire's byte has, as the radians the resolver's `forward` reads
        let yaw = f32::from(self.yaw) / 256.0 * TAU;
        self.attack = Some(AgentAttack {
            ability: id.to_string(),
            caster: Caster { who: Who::Agent(self.id.0), feet: at, yaw, eyes: 0.9 * height },
            aim: Aim { point: [p[0], p[1] + PLAYER_HEIGHT * CHEST, p[2]], target: Some(Who::Player(pid)) },
        });
    }

    /// Shoves it along the knock it is under this tick, through the body's collision.
    pub(super) fn shoved(&mut self, solid: impl Fn(Cell) -> bool, tick: u64) {
        let Some(v) = self.vitals.as_mut() else { return };
        let d = v.status.take_knock(DT, now_s(tick));
        if d != [0.0; 3] {
            self.mover.push(solid, d, tick);
        }
    }

    /// Brings it back at home with full hp.
    fn restore(&mut self, tick: u64) {
        if let Some(v) = self.vitals.as_mut() {
            v.hp = v.max;
            v.down_until = None;
            v.swing = Swing::default();
            v.cooldowns = Cooldowns::new();
            v.status.clear();
            v.combat_at = f64::NEG_INFINITY;
        }
        self.mover.jump_to(self.home, tick);
        self.stand_down();
    }

    /// Drops its goal, path and anything it meant to do this tick.
    fn stand_down(&mut self) {
        self.goal = None;
        self.pending = false;
        self.partial = false;
        self.last = None;
        self.attack = None;
        self.strike = None;
        self.place = None;
        self.anim = Anim::Idle;
    }
}

/// Each tick, for every agent with vitals, awake or not: one that is down comes back when its time
/// is up, effects that ended are dropped, and one out of combat heals.
pub(super) fn upkeep(live: &mut BTreeMap<EntityId, Live>, tick: u64) {
    let now = now_s(tick);
    for l in live.values_mut() {
        let Some(v) = l.vitals.as_mut() else { continue };
        match v.down_until {
            Some(t) if tick >= t => l.restore(tick),
            Some(_) => {}
            None => {
                v.status.prune(now);
                v.cooldowns.prune(now);
                if v.hp < v.max && now - v.combat_at >= HEAL_AFTER_S && now - v.healed_at >= HEAL_EVERY_S {
                    v.hp += 1;
                    v.healed_at = now;
                }
            }
        }
    }
}

impl Agents {
    /// The attacks agents started this tick, taken once.
    pub(crate) fn take_attacks(&mut self) -> Vec<AgentAttack> {
        self.live.values_mut().filter_map(|l| l.attack.take()).collect()
    }

    /// The agents that may be hit: each with vitals that is not down, as a box (feet from the
    /// mover, size from its nav profile).
    pub(crate) fn bodies(&self) -> Vec<CombatBody> {
        self.live
            .values()
            .filter(|l| l.vitals.is_some() && !l.is_down())
            .filter_map(|l| {
                let size = self.files.profiles.get(&self.files.defs.defs.get(&l.def)?.profile)?.size();
                Some(CombatBody { who: Who::Agent(l.id.0), feet: l.mover.at(), half: size.half_width, height: size.height })
            })
            .collect()
    }

    /// Lands `amount` half-hearts on agent `id`, from `from`, at agent tick `now_tick`. None when it
    /// is refused: the agent is not live, has no vitals (it does not fight) or is already down.
    /// A lethal hit puts it down for its def's `respawn_s` (for good when it has none) and says
    /// `died` once; nothing else happens to the entity.
    pub(crate) fn receive_hit(&mut self, id: EntityId, amount: u8, from: Who, now_tick: u64) -> Option<HitOutcome> {
        let respawn = self.files.defs.defs.get(&self.live.get(&id)?.def)?.combat.as_ref().and_then(|c| c.respawn_s);
        let l = self.live.get_mut(&id)?;
        let v = l.vitals.as_mut().filter(|v| v.down_until.is_none())?;
        v.hp = v.hp.saturating_sub(amount);
        v.last_hit_by = Some(from);
        v.combat_at = now_s(now_tick);
        let (hp, max) = (v.hp, v.max);
        let died = hp == 0;
        if died {
            v.down_until = Some(respawn.map_or(u64::MAX, |s| now_tick.saturating_add((f64::from(s) / f64::from(DT)).round() as u64)));
            v.swing = Swing::default();
            v.status.clear();
            l.mover.set_path(Vec::new(), now_tick);
            l.stand_down();
        }
        Some(HitOutcome { hp, max, died })
    }

    /// Agent `id`'s hp, read without changing anything (a hit for nothing would set its killer and
    /// restart its heal timer). None when it is not live or has no vitals.
    #[cfg(test)]
    pub(crate) fn hp_of(&self, id: EntityId) -> Option<u8> {
        self.live.get(&id)?.vitals.as_ref().map(|v| v.hp)
    }

    /// What the death hook needs of agent `id`: its def id and who last hurt it. None when it is not
    /// live or has no vitals.
    pub(crate) fn fall_of(&self, id: EntityId) -> Option<(String, Option<Who>)> {
        let l = self.live.get(&id)?;
        Some((l.def.clone(), l.vitals.as_ref()?.last_hit_by))
    }

    /// Puts a slow (`(share of speed kept, seconds)`) and a knock (blocks to be pushed in all, along
    /// each axis) on agent `id` at agent tick `now_tick`. False when it has no vitals or is down.
    pub(crate) fn apply_status(&mut self, id: EntityId, slow: Option<(f32, f32)>, knock: [f32; 3], now_tick: u64) -> bool {
        let Some(v) = self.live.get_mut(&id).and_then(|l| l.vitals.as_mut()).filter(|v| v.down_until.is_none()) else {
            return false;
        };
        let now = now_s(now_tick);
        v.status.prune(now);
        if let Some((factor, secs)) = slow {
            v.status.apply_slow(factor, now + f64::from(secs.max(0.0)));
        }
        if knock != [0.0; 3] {
            // `take_knock` moves a step by the exact distance the decaying velocity covers, so
            // over the knock's `KNOCK_SECS` a velocity `v` carries the agent
            // `v * (half-life / ln 2) * (1 - 0.5^(KNOCK_SECS / half-life))`: choose the starting
            // velocity whose total is the distance asked for, whatever the tick
            let k = std::f32::consts::LN_2 / (KNOCK_HALF_LIFE_S * (1.0 - 0.5f32.powf(KNOCK_SECS as f32 / KNOCK_HALF_LIFE_S)));
            v.status.apply_knock(knock.map(|d| d * k), now + KNOCK_SECS);
        }
        true
    }
}
