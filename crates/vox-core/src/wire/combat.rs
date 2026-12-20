//! The fight's messages ([`ToServer::Ability`](super::ToServer::Ability),
//! [`ToClient::Combat`](super::ToClient::Combat) and [`ToClient::Shots`](super::ToClient::Shots))
//! and the checks their receivers run. Part of [`super`], kept apart for its size.

use serde::{Deserialize, Serialize};

use crate::combat::Who;

/// Most events in one [`ToClient::Combat`](super::ToClient::Combat). The receiver's cap: a longer list is refused whole.
pub const MAX_COMBAT_EVENTS: usize = 64;
/// Most shots in one [`ToClient::Shots`](super::ToClient::Shots). The receiver's cap: a longer list is refused whole.
pub const MAX_SHOTS_SENT: usize = 64;
/// Longest ability or item id on the wire, in bytes.
pub const MAX_COMBAT_ID: usize = 32;

/// The area a telegraph marks, in quarter blocks (`_x4`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelegraphShape {
    /// a cone in front of the attacker: `deg` wide, out to `reach_x4`
    Arc { deg: u16, reach_x4: u16 },
    /// a disc of radius `r_x4`
    Circle { r_x4: u16 },
    /// a strip `len_x4` long and `w_x4` wide
    Line { len_x4: u16, w_x4: u16 },
}

/// One thing that happened in a fight. The variant order is part of the wire format: append new
/// variants last. Positions (`at`) are in 1/16 of a block, as [`AGENT_UNITS`](super::AGENT_UNITS).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum CombatEvent {
    /// `from` hurt `to` for `amount` half-hearts; `kill` if it was the last
    Hit { from: Who, to: Who, amount: u8, kill: bool, at: [i32; 3] },
    /// the agent `id` now has `hp` of `max`
    AgentHp { id: u32, hp: u8, max: u8 },
    /// the receiver's stamina, in whole points
    Resources { stamina: u16, max: u16 },
    /// the ability `id` is on cooldown for `secs_x10` tenths of a second (sent to its user)
    Cooldown { id: String, secs_x10: u16 },
    /// `who` began the ability `id`, which takes `cast_x10` tenths of a second to wind up
    Started { who: Who, id: String, cast_x10: u8 },
    /// a warning of where a blow or shot will land, `secs_x10` tenths of a second before; `yaw` is in
    /// 256 steps of a full turn
    Telegraph { shot_or_zone: u32, shape: TelegraphShape, at: [i32; 3], yaw: u8, secs_x10: u8 },
    /// the shot `id` ended at `at`, and whether it hit something
    ShotGone { id: u32, at: [i32; 3], hit: bool },
    /// the [`ToServer::Ability`](super::ToServer::Ability) with this `seq` was refused: 0 unknown,
    /// 1 cooldown, 2 stamina, 3 busy, 4 range, 5 dead, 6 off
    Refused { seq: u16, why: u8 },
    /// the receiver picked up `count` of the item `item`
    Loot { item: String, count: u16 },
    /// the agent `id` is down
    Down { id: u32 },
    /// the agent `id` is back up
    Up { id: u32 },
}

/// One shot in flight, as [`ToClient::Shots`](super::ToClient::Shots) lists it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotState {
    pub id: u32,
    /// 0 arrow, 1 bolt
    pub ability_kind: u8,
    /// position in 1/16 of a block
    pub at: [i32; 3],
    /// velocity in 1/16 of a block per tenth of a second
    pub vel: [i16; 3],
}

/// Whether an ability or item id is well formed: 1 to [`MAX_COMBAT_ID`] bytes of `[a-z0-9_]`.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_COMBAT_ID && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether a [`ToClient::Combat`](super::ToClient::Combat) is one to use: at most
/// [`MAX_COMBAT_EVENTS`] events, every id well formed (1 to [`MAX_COMBAT_ID`] bytes of
/// `[a-z0-9_]`), and the agent ids of `Down` and `Up` nonzero. A list that fails is refused whole.
pub fn sane_combat(v: &[CombatEvent]) -> bool {
    v.len() <= MAX_COMBAT_EVENTS
        && v.iter().all(|e| match e {
            CombatEvent::Cooldown { id, .. } | CombatEvent::Started { id, .. } => id_ok(id),
            CombatEvent::Loot { item, .. } => id_ok(item),
            CombatEvent::Down { id } | CombatEvent::Up { id } => *id != 0,
            _ => true,
        })
}

/// Whether a [`ToClient::Shots`](super::ToClient::Shots) is one to use: at most [`MAX_SHOTS_SENT`].
pub fn sane_shots(v: &[ShotState]) -> bool {
    v.len() <= MAX_SHOTS_SENT
}

/// Whether a [`ToServer::Ability`](super::ToServer::Ability) is one to act on: its `id` well formed
/// and every number of `aim` finite. The server checks the rest (known ability, range, cost).
pub fn sane_ability(id: &str, aim: &[f32; 3]) -> bool {
    id_ok(id) && aim.iter().all(|c| c.is_finite())
}
