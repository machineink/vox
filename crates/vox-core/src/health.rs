//! Health and damage as rules with no engine: the damage table, half-hearts, regeneration, the
//! floor under a player's feet, the fall tracker and breath under water (docs/design/health.md,
//! sections c and d).
//!
//! The server computes all of it from the poses it receives and the blocks it holds; a client
//! only shows the result. Health is counted in half-hearts, from 0 to [`MAX_HP`]. Every number
//! here is a starting value, kept in one table so a tuning change touches one place.

use crate::in_blocks;

/// Most half-hearts a player has: ten hearts. A starting value.
pub const MAX_HP: u8 = 20;
/// Falls up to this many metres hurt nothing. A starting value.
pub const FALL_FREE_M: f32 = 4.0;
/// Half-hearts for each whole metre beyond [`FALL_FREE_M`]. A starting value.
pub const FALL_PER_M: u8 = 1;
/// Half-hearts a second while in fire or heat. A starting value.
pub const HEAT_PER_SECOND: u8 = 1;
/// Quiet seconds after a hit before regeneration starts. A starting value.
pub const REGEN_AFTER_S: f64 = 10.0;
/// Seconds between regenerated half-hearts. A starting value.
pub const REGEN_EVERY_S: f64 = 4.0;
/// The least and most half-hearts a script may take or give in one action. Starting values.
pub const SCRIPT_MIN: u8 = 1;
/// See [`SCRIPT_MIN`].
pub const SCRIPT_MAX: u8 = 20;
/// At or below this many half-hearts the HUD marks low health. A starting value.
pub const LOW_HP: u8 = 6;
/// How far under a feet height the cell is looked up, so feet standing exactly on a top are
/// not read as sunk into it. About a centimetre, a starting value.
pub const SUPPORT_EPS: f32 = in_blocks(0.01);
/// Seconds of breath a player has under water. A starting value: the note gives none.
pub const BREATH_S: f32 = 15.0;
/// Seconds above water to fill breath back from empty. A starting value.
pub const BREATH_REFILL_S: f32 = 2.0;

/// Is damage on in a world with these applied settings? Only `"damage": true` says yes: a
/// missing key, `false`, or any other value (a string, a number) leaves it off, so every
/// existing world stays as it is. It reads the key as `building_allowed` reads `"build"`.
pub fn damage_on(settings: &serde_json::Value) -> bool {
    matches!(settings.get("damage"), Some(serde_json::Value::Bool(true)))
}

/// Half-hearts for a fall of `drop_blocks` blocks in a world of `block_size` metres a block.
/// Nothing up to [`FALL_FREE_M`]; then [`FALL_PER_M`] half-heart for each whole metre beyond
/// it, at most [`MAX_HP`]. A drop that is NaN or upward is nothing.
pub fn fall_damage(drop_blocks: f32, block_size: f32) -> u8 {
    let metres = drop_blocks * block_size;
    if metres.is_nan() || metres <= FALL_FREE_M {
        return 0;
    }
    let whole = (metres - FALL_FREE_M).floor();
    // an infinite drop lands here too, and is the most there is
    if whole >= f32::from(MAX_HP) {
        return MAX_HP;
    }
    (whole as u8).saturating_mul(FALL_PER_M).min(MAX_HP)
}

/// One player's health, and when it last changed (seconds, the server's clock).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    hp: u8,
    /// when they were last hurt
    hurt_at: f64,
    /// when they last regenerated or were last hurt: regeneration waits from both
    regen_at: f64,
}

impl Health {
    /// Full health, as at a join or an arrival through a doorway. `now` is the time (seconds).
    pub fn full(now: f64) -> Health {
        Health { hp: MAX_HP, hurt_at: now, regen_at: now }
    }

    /// Half-hearts left, 0 to [`MAX_HP`].
    pub fn hp(&self) -> u8 {
        self.hp
    }

    /// Take `n` half-hearts at time `now`, down to 0. Returns whether `hp` changed. Taking
    /// nothing is not a hit, so it does not reset regeneration.
    pub fn hurt(&mut self, n: u8, now: f64) -> bool {
        if n == 0 {
            return false;
        }
        let before = self.hp;
        self.hp = self.hp.saturating_sub(n);
        self.hurt_at = now;
        self.regen_at = now;
        self.hp != before
    }

    /// Give `n` half-hearts, up to [`MAX_HP`]. Returns whether `hp` changed.
    pub fn heal(&mut self, n: u8) -> bool {
        let before = self.hp;
        self.hp = self.hp.saturating_add(n).min(MAX_HP);
        self.hp != before
    }

    /// One half-heart back at time `now`, if they are hurt, [`REGEN_AFTER_S`] past the last
    /// hit and [`REGEN_EVERY_S`] past the last step back. At 0 nothing comes back: a dead
    /// player is put back by a respawn, not by time. Returns whether `hp` changed.
    pub fn regen(&mut self, now: f64) -> bool {
        if self.hp == 0 || self.hp >= MAX_HP {
            return false;
        }
        if now - self.hurt_at < REGEN_AFTER_S || now - self.regen_at < REGEN_EVERY_S {
            return false;
        }
        self.hp += 1;
        self.regen_at = now;
        true
    }
}

/// What is in the cell under a player's feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Under {
    /// air: nothing to stand on
    Open,
    /// water (a liquid block): it holds you up, but it is no floor
    Liquid,
    /// a solid block, or a grown trunk (a full 16): its top is `top16` sixteenths of a block
    /// above the cell's bottom (a slab is 8, a full block 16)
    Solid { top16: u8 },
}

/// The cell a player's feet are in, or stand on: the cell of `feet_y` less [`SUPPORT_EPS`].
pub fn floor_cell(feet_y: f32) -> i32 {
    (feet_y - SUPPORT_EPS).floor() as i32
}

/// Do the feet stand on `under`? Only a solid cell whose top is at or above the feet (within
/// [`SUPPORT_EPS`]) holds them. Where in doubt this says yes: a false "no" is false damage,
/// and a false "yes" only forgives a fall.
pub fn supported(feet_y: f32, under: Under) -> bool {
    match under {
        Under::Solid { top16 } => {
            let bottom = floor_cell(feet_y) as f32;
            feet_y <= bottom + f32::from(top16.min(16)) / 16.0 + SUPPORT_EPS
        }
        Under::Open | Under::Liquid => false,
    }
}

/// What a player's feet are over, for the fall tracker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Air,
    Water,
    Floor,
}

/// The highest point since a player last stood on something or was in water. A fall is that
/// point down to where they land, so a step down a ledge counts from the top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fall {
    /// the highest `y` (blocks) seen since the last floor or water; None when there is none
    highest: Option<f32>,
}

impl Fall {
    /// One reported height `y` (blocks) over `ground`. In the air it keeps the highest `y`. On
    /// a floor it returns the damage for the drop from that highest point and forgets it; in
    /// water it returns 0 and forgets. A non-finite `y` changes nothing.
    pub fn step(&mut self, y: f32, ground: Ground, block_size: f32) -> u8 {
        if !y.is_finite() {
            return 0;
        }
        match ground {
            Ground::Air => {
                self.highest = Some(self.highest.map_or(y, |h| h.max(y)));
                0
            }
            Ground::Water => {
                self.highest = None;
                0
            }
            Ground::Floor => {
                // no air seen before this floor means no fall to count
                let top = self.highest.take().unwrap_or(y);
                fall_damage(top - y, block_size)
            }
        }
    }

    /// Forget the fall in progress, as a doorway or a teleport does: a teleport is not a fall.
    pub fn reset(&mut self) {
        self.highest = None;
    }
}

/// A player's breath under water: [`BREATH_S`] seconds at most, refilled from empty in
/// [`BREATH_REFILL_S`] seconds above water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    /// seconds of breath left, 0 to [`BREATH_S`]
    left: f32,
}

impl Breath {
    /// Full breath, as at a join or a respawn.
    pub fn full() -> Breath {
        Breath { left: BREATH_S }
    }

    /// One step of `dt` seconds, with the head under water or not. Returns whether the player
    /// should be hurt this step: their breath was already at zero when the step began. So the
    /// breath lasts [`BREATH_S`] seconds under water, and every step after that hurts. Coming up
    /// refills them, so a short dip costs nothing.
    pub fn step(&mut self, head_in_water: bool, dt: f32) -> bool {
        if head_in_water {
            let out = self.left <= 0.0;
            self.left = (self.left - dt).max(0.0);
            out
        } else {
            self.left = (self.left + dt * BREATH_S / BREATH_REFILL_S).min(BREATH_S);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `metres` as blocks, the unit the rules take.
    fn m(metres: f32) -> f32 {
        crate::in_blocks(metres)
    }

    #[test]
    fn falls_are_free_to_four_metres_then_one_half_heart_a_metre() {
        let b = crate::BLOCK_M;
        assert_eq!(fall_damage(m(0.0), b), 0);
        assert_eq!(fall_damage(m(4.0), b), 0);
        assert_eq!(fall_damage(m(4.9), b), 0);
        assert_eq!(fall_damage(m(5.0), b), 1);
        assert_eq!(fall_damage(m(10.0), b), 6);
        assert_eq!(fall_damage(m(24.0), b), 20);
        assert_eq!(fall_damage(m(100.0), b), 20);
        assert_eq!(fall_damage(f32::INFINITY, b), 20);
    }

    #[test]
    fn a_nan_or_upward_drop_costs_nothing() {
        assert_eq!(fall_damage(f32::NAN, crate::BLOCK_M), 0);
        assert_eq!(fall_damage(-m(40.0), crate::BLOCK_M), 0);
    }

    #[test]
    fn hurt_and_heal_clamp_at_zero_and_full() {
        let mut h = Health::full(0.0);
        assert!(h.hurt(5, 1.0));
        assert_eq!(h.hp(), 15);
        assert!(h.hurt(100, 1.0));
        assert_eq!(h.hp(), 0);
        assert!(!h.hurt(1, 1.0));
        assert!(h.heal(50));
        assert_eq!(h.hp(), MAX_HP);
        assert!(!h.heal(1));
        assert!(!h.hurt(0, 2.0));
    }

    #[test]
    fn regeneration_waits_ten_seconds_then_steps_every_four() {
        let mut h = Health::full(0.0);
        h.hurt(5, 0.0);
        assert!(!h.regen(9.9));
        assert!(h.regen(10.0));
        assert_eq!(h.hp(), 16);
        assert!(!h.regen(13.9));
        assert!(h.regen(14.0));
        assert_eq!(h.hp(), 17);
        assert!(h.regen(18.0));
        assert!(h.regen(22.0));
        assert!(h.regen(26.0));
        assert_eq!(h.hp(), MAX_HP);
        assert!(!h.regen(100.0));
    }

    #[test]
    fn a_new_hit_restarts_the_quiet_time_and_zero_does_not_regenerate() {
        let mut h = Health::full(0.0);
        h.hurt(1, 30.0);
        assert!(!h.regen(39.9));
        assert!(h.regen(40.0));
        let mut dead = Health::full(0.0);
        dead.hurt(MAX_HP, 0.0);
        assert!(!dead.regen(100.0));
        assert_eq!(dead.hp(), 0);
    }

    #[test]
    fn damage_is_on_only_for_a_true_setting() {
        assert!(damage_on(&serde_json::json!({"damage": true})));
        assert!(!damage_on(&serde_json::json!({"damage": false})));
        assert!(!damage_on(&serde_json::json!({})));
        assert!(!damage_on(&serde_json::json!({"damage": "true"})));
        assert!(!damage_on(&serde_json::json!({"damage": 1})));
    }

    #[test]
    fn feet_are_supported_on_a_top_and_not_above_one() {
        // a full block in cell 3: its top is 4.0, and feet on it are supported
        assert!(supported(4.0, Under::Solid { top16: 16 }));
        // a slab in cell 3: its top is 3.5
        assert!(supported(3.5, Under::Solid { top16: 8 }));
        // a block above the slab: the cell under the feet (cell 4) is air
        assert!(!supported(4.5, Under::Open));
        // water holds you up but is no floor; air is not one either
        assert!(!supported(3.0, Under::Liquid));
        assert!(!supported(3.0, Under::Open));
    }

    #[test]
    fn a_ten_metre_drop_to_a_floor_hurts_six_once() {
        let mut f = Fall::default();
        assert_eq!(f.step(m(10.0), Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 6);
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 0);
    }

    #[test]
    fn the_same_drop_into_water_costs_nothing() {
        let mut f = Fall::default();
        assert_eq!(f.step(m(10.0), Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(0.0), Ground::Water, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 0);
    }

    #[test]
    fn a_stepped_fall_counts_from_the_highest_point() {
        let mut f = Fall::default();
        assert_eq!(f.step(m(8.0), Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(10.0), Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(9.0), Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 6);
    }

    #[test]
    fn reset_forgets_the_fall_and_a_nan_height_changes_nothing() {
        let mut f = Fall::default();
        f.step(m(20.0), Ground::Air, crate::BLOCK_M);
        f.reset();
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 0);
        f.step(m(10.0), Ground::Air, crate::BLOCK_M);
        assert_eq!(f.step(f32::NAN, Ground::Air, crate::BLOCK_M), 0);
        assert_eq!(f.step(m(0.0), Ground::Floor, crate::BLOCK_M), 6);
    }

    #[test]
    fn breath_lasts_fifteen_seconds_then_hurts_each_step() {
        let mut b = Breath::full();
        for _ in 0..15 {
            assert!(!b.step(true, 1.0));
        }
        assert!(b.step(true, 1.0), "the sixteenth second under water hurts");
        assert!(b.step(true, 1.0), "and so does each one after");
    }

    #[test]
    fn breath_refills_from_empty_in_two_seconds_above_water() {
        let mut b = Breath::full();
        for _ in 0..15 {
            b.step(true, 1.0);
        }
        assert!(!b.step(false, 1.0));
        assert_eq!(b.left, BREATH_S / 2.0, "half the refill after one second");
        assert!(!b.step(false, 1.0));
        assert_eq!(b.left, BREATH_S, "full after two");
        assert!(!b.step(true, 1.0), "full breath lasts again");
    }

    #[test]
    fn a_short_dip_does_not_hurt() {
        let mut b = Breath::full();
        for _ in 0..10 {
            assert!(!b.step(true, 1.0));
        }
        for _ in 0..2 {
            assert!(!b.step(false, 1.0));
        }
        assert_eq!(b.left, BREATH_S);
        for _ in 0..15 {
            assert!(!b.step(true, 1.0), "a fresh dip has its full breath");
        }
    }
}
