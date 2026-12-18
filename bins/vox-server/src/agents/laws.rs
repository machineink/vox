//! Agents under the world's laws (`vox_core::rules`): an agent's roles and factions come from its
//! `params` (`{"roles": ["guard"], "factions": ["town"]}`), so a guard, a shopkeeper or a mayor is
//! asked the same verbs as a player ([`Agents::actor`]); and a guard is told when a player in the
//! world is wanted ([`Agents::set_wanted`]), as the `hostile` key of its blackboard, which its
//! behaviour tree reads like any other sense (`{"blackboard": ["hostile", "==", true]}`).

use super::*;
use vox_core::rules::Actor;

/// The role whose agents turn hostile when someone in the world is wanted.
pub(crate) const GUARD_ROLE: &str = "guard";
/// The blackboard key a guard's behaviour reads.
pub(crate) const HOSTILE_KEY: &str = "hostile";

/// A blow an agent struck: where it stood, its standing to the laws, and its reach in blocks.
pub(crate) struct Strike {
    pub(crate) at: [f32; 3],
    pub(crate) actor: Actor,
    pub(crate) reach: f64,
}

/// A block an agent means to put down: its standing to the laws, where it stood, and the cell and
/// the block's name. The world checks reach, the laws and the palette before it lands.
pub(crate) struct Placing {
    pub(crate) at: [f32; 3],
    pub(crate) actor: Actor,
    pub(crate) cell: Cell,
    pub(crate) block: String,
}

impl Agents {
    /// The blocks agents meant to place this tick, taken once.
    pub(crate) fn take_places(&mut self) -> Vec<Placing> {
        self.live
            .values_mut()
            .filter_map(|l| {
                let (cell, block) = l.place.take()?;
                Some(Placing { at: l.mover.at(), actor: l.actor.clone(), cell, block })
            })
            .collect()
    }

    /// The actor the live agent `id` is to the laws; None for an agent that is not live.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn actor(&self, id: EntityId) -> Option<&Actor> {
        self.live.get(&id).map(|l| &l.actor)
    }

    /// Sets `hostile` on every live guard: true while a player in the world is wanted, false
    /// otherwise. Only guards are touched, and only when the value changes.
    pub(crate) fn set_wanted(&mut self, wanted: bool) {
        for l in self
            .live
            .values_mut()
            .filter(|l| l.actor.roles.iter().any(|r| r == GUARD_ROLE))
        {
            if l.mind.blackboard.get(HOSTILE_KEY) != Some(&Value::Bool(wanted)) {
                l.mind
                    .blackboard
                    .insert(HOSTILE_KEY.to_string(), Value::Bool(wanted));
            }
        }
    }

    /// The blows agents struck this tick: who, where, as what to the laws, and how far they reach. Taken
    /// once, so a blow is landed (or refused by the laws) once.
    pub(crate) fn take_strikes(&mut self) -> Vec<Strike> {
        self.live
            .values_mut()
            .filter_map(|l| Some(Strike { at: l.mover.at(), actor: l.actor.clone(), reach: l.strike.take()? }))
            .collect()
    }

    /// How many live agents have `role`.
    #[cfg(test)]
    pub(crate) fn count_role(&self, role: &str) -> usize {
        self.live
            .values()
            .filter(|l| l.actor.roles.iter().any(|r| r == role))
            .count()
    }
}

/// What a def's roles and factions add to a placed agent's own (a profession's roles reach every
/// agent of it; the placed params may add more, and nothing is listed twice).
pub(crate) trait ActorOf {
    fn actor_of(&self, agent: &vox_core::agent::Agent) -> Actor;
}

impl ActorOf for vox_format::level::AgentFiles {
    fn actor_of(&self, agent: &vox_core::agent::Agent) -> Actor {
        let mut a = Actor::from_params(&agent.params);
        if let Some(def) = self.defs.defs.get(&agent.def) {
            for r in &def.roles {
                if !a.roles.contains(r) {
                    a.roles.push(r.clone());
                }
            }
            for f in &def.factions {
                if !a.factions.contains(f) {
                    a.factions.push(f.clone());
                }
            }
        }
        a
    }
}

/// The blackboard keys an agent's params add to its def's (`{"blackboard": {"bed": "cell:1,2,3"}}`): how
/// a generated place hands its people spots that are no named place (a farmer's field).
pub(super) fn params_blackboard(params: &str) -> std::collections::BTreeMap<String, vox_core::brain::Value> {
    let Ok(serde_json::Value::Object(p)) = serde_json::from_str::<serde_json::Value>(params) else { return Default::default() };
    p.get("blackboard").map(|b| super::blackboard(&b.to_string())).unwrap_or_default()
}
