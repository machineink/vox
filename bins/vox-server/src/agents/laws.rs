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

impl Agents {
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

    /// How many live agents have `role`.
    #[cfg(test)]
    pub(crate) fn count_role(&self, role: &str) -> usize {
        self.live
            .values()
            .filter(|l| l.actor.roles.iter().any(|r| r == role))
            .count()
    }
}
