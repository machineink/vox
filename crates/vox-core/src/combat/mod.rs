//! Combat's state as rules with no engine: who a fighter is, a stamina pool, cooldowns, the lock
//! while a swing plays, status effects (a slow, a knock-back), and the abilities and kits read
//! from `data/abilities.json` (`ability`), the hit tests (`geom`) and the function that turns an
//! ability into hits (`resolve`) and the projectile it may launch, stepped through blocks and
//! bodies (`shot`).
//!
//! Like [`crate::health`] none of it reads a clock: the caller passes `now` (seconds, the
//! server's clock) into every call. Every number here is a starting value, kept in one place so
//! a tuning change touches one place.

use serde::{Deserialize, Serialize};

pub mod ability;
pub mod geom;
pub mod pool;
pub mod resolve;
pub mod shot;
pub mod status;

pub use ability::{Abilities, AbilityDef, Cost, Effect, Kit, Shape, Style, Timing};
pub use geom::Body;
pub use pool::{Cooldowns, Pool, Swing};
pub use resolve::{Aim, Caster, Hit, MAX_HITS, ShotSpawn, launch, resolve_instant};
pub use shot::{MAX_SHOTS_PER_OWNER, MAX_SHOTS_PER_WORLD, Shot, ShotStep};
pub use status::Status;

/// Full stamina, in points. A starting value.
pub const STAMINA_MAX: f32 = 100.0;
/// Points of stamina that come back each second once regeneration has started. A starting value.
pub const STAMINA_REGEN_PER_S: f32 = 18.0;
/// Quiet seconds after spending stamina before it starts to come back. A starting value.
pub const STAMINA_REGEN_AFTER_S: f64 = 0.8;
/// Most cooldowns one fighter holds at once. A cap, so a long run of ability names from outside
/// cannot grow the list without bound.
pub const MAX_COOLDOWNS: usize = 16;

/// Who a fighter is. The ids are the ones on the wire: a player's id, or an agent's
/// `EntityId.0`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    /// a player, by the id the server gave them
    Player(u32),
    /// an agent (a villager, an animal), by its entity id
    Agent(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_round_trips_through_postcard() {
        for who in [Who::Player(0), Who::Player(7), Who::Agent(u32::MAX), Who::Agent(42)] {
            let bytes = postcard::to_stdvec(&who).expect("encode");
            let back: Who = postcard::from_bytes(&bytes).expect("decode");
            assert_eq!(back, who);
        }
    }

    #[test]
    fn a_player_and_an_agent_with_one_id_are_different() {
        assert_ne!(Who::Player(3), Who::Agent(3));
    }
}
