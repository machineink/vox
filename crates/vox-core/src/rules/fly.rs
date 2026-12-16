//! Telling flight from a jump or a fall, from poses alone (`Verb::Fly`, step 5b follow-up of
//! `docs/design/world-generators.md`). The wire carries no "flying" flag a client could lie about,
//! so the server watches what it already sees: a player with nothing under their feet for longer
//! than a jump and a short fall take, who has not dropped like a falling body, is flying. A jump
//! is airborne for under a second and a fall drops several metres in that time, so neither trips
//! it; hovering, climbing in the air or gliding level does.

/// Seconds in the air, without a fall, before the player counts as flying.
pub const FLY_AFTER_S: f64 = 1.5;
/// A body falling this many metres since it left the ground is falling, not flying.
pub const FALL_M: f32 = 3.0;

/// One player's airborne run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlyWatch {
    /// When the player left the ground and the height (blocks) they left it at; None on the ground.
    up: Option<(f64, f32)>,
    /// Where the player last stood on something: where a refused flight puts them back.
    pub ground: Option<[f32; 3]>,
}

impl FlyWatch {
    /// One pose at `now` (seconds), height `y` (blocks of `block_size` metres), `airborne` when
    /// nothing supports the feet. True while the run counts as flight.
    pub fn step(&mut self, now: f64, y: f32, airborne: bool, block_size: f32) -> bool {
        if !airborne || !y.is_finite() {
            self.up = None;
            return false;
        }
        let (since, from) = *self.up.get_or_insert((now, y));
        let fallen_m = (from - y) * block_size;
        if fallen_m >= FALL_M {
            // a fall: the run starts again from here, so a long fall is never flight
            self.up = Some((now, y));
            return false;
        }
        now - since >= FLY_AFTER_S
    }

    /// Forgets the run (a doorway, a correction, a teleport).
    pub fn reset(&mut self) {
        self.up = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_is_not_flight() {
        let mut w = FlyWatch::default();
        // up for 0.6 s, then down
        assert!(!w.step(0.0, 10.0, true, 0.25));
        assert!(!w.step(0.3, 12.0, true, 0.25));
        assert!(!w.step(0.6, 10.5, true, 0.25));
        assert!(!w.step(0.7, 10.0, false, 0.25));
    }

    #[test]
    fn hovering_past_the_allowance_is_flight_and_landing_clears_it() {
        let mut w = FlyWatch::default();
        assert!(!w.step(0.0, 10.0, true, 0.25));
        assert!(!w.step(1.0, 14.0, true, 0.25));
        assert!(w.step(1.6, 15.0, true, 0.25));
        assert!(w.step(5.0, 40.0, true, 0.25), "still flying");
        assert!(!w.step(5.1, 10.0, false, 0.25), "landed");
        assert!(!w.step(5.2, 10.0, true, 0.25), "a new run starts");
    }

    #[test]
    fn a_fall_is_not_flight_however_long() {
        let mut w = FlyWatch::default();
        // 12 m a second of drop for ten seconds, in 0.25 m blocks
        for i in 0..10 {
            let t = f64::from(i);
            assert!(
                !w.step(t, 400.0 - (i as f32) * 48.0, true, 0.25),
                "second {i}"
            );
        }
    }

    #[test]
    fn a_pose_with_no_height_is_ground() {
        let mut w = FlyWatch::default();
        assert!(!w.step(0.0, f32::NAN, true, 0.25));
    }
}
