//! Rubble: the small chips that fly from a block when it is broken, bounce on the ground and lie
//! there for a while. Only for show: nothing is sent, nothing is kept, and the server never
//! sees it, so two players see different chips and nothing can desync.
//!
//! This is the stepping only, in blocks, with no engine in it: [`Rubble::burst`] starts the chips of
//! a broken block, [`Rubble::step`] moves them against the caller's idea of what is solid (through
//! [`crate::sweep::sweep_box`], so a chip never tunnels through a thin floor). The client draws them
//! (`vox_world::rubble`).

use crate::sweep::sweep_box;
use crate::world::Cell;
use crate::{CHUNK, in_blocks};

/// Half a chip's width, metres.
const HALF_M: f32 = 0.055;
/// Gravity, m/s² (the same as a player's, `moves::GRAVITY`).
const GRAVITY_M: f32 = 22.0;
/// The fastest a chip falls, m/s.
const TERMINAL_M: f32 = 30.0;
/// What a bounce keeps of the speed along the surface's normal.
const RESTITUTION: f32 = 0.35;
/// What a bounce on the ground keeps of the sideways speed.
const FRICTION: f32 = 0.6;
/// A chip that lands slower than this (m/s, up and sideways both) stays where it is.
const REST_SPEED_M: f32 = 1.2;
/// How long a chip lies on the ground before it goes, seconds (the last second it shrinks).
pub const REST_LIFE: f32 = 6.0;
/// How long a chip may be in the air before it goes, seconds.
pub const AIR_LIFE: f32 = 8.0;
/// How long a chip shrinks at the end of its life, seconds.
const SHRINK: f32 = 1.0;
/// The longest step simulated at once; a longer frame is taken as this long.
const MAX_DT: f32 = 0.05;

/// One chip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    /// a number that is its own for as long as it lives, so the drawing can follow it
    pub id: u32,
    /// the block it came from
    pub block: u16,
    /// the middle of it, in blocks
    pub pos: [f32; 3],
    vel: [f32; 3],
    /// yaw and pitch, radians
    pub turn: [f32; 2],
    spin: [f32; 2],
    age: f32,
    rest: f32,
    resting: bool,
}

impl Chip {
    /// Half its width, in blocks.
    pub fn half() -> f32 {
        in_blocks(HALF_M)
    }

    /// Whether it lies still.
    pub fn resting(&self) -> bool {
        self.resting
    }

    /// How big it is drawn: 1, shrinking to 0 over the last second of its life.
    pub fn scale(&self) -> f32 {
        let left = if self.resting { REST_LIFE - self.rest } else { AIR_LIFE - self.age };
        (left / SHRINK).clamp(0.0, 1.0)
    }

    fn expired(&self) -> bool {
        if self.resting { self.rest >= REST_LIFE } else { self.age >= AIR_LIFE }
    }
}

/// The chips alive, and the most that may be.
#[derive(Clone, Debug, Default)]
pub struct Rubble {
    chips: Vec<Chip>,
    max: usize,
    next_id: u32,
    bursts: u32,
}

/// A number from a number: splitmix64's finishing steps.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The `k`th number in [0, 1) of a hash.
fn unit(h: u64, k: u32) -> f32 {
    (mix(h ^ u64::from(k).wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 40) as f32 / (1u64 << 24) as f32
}

impl Rubble {
    /// No chips, and room for `max`.
    pub fn new(max: usize) -> Rubble {
        Rubble { max, ..Default::default() }
    }

    /// The chips alive.
    pub fn chips(&self) -> &[Chip] {
        &self.chips
    }

    pub fn len(&self) -> usize {
        self.chips.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chips.is_empty()
    }

    /// Room for this many; the chips alive stay, a lower cap only stops new ones.
    pub fn set_max(&mut self, max: usize) {
        self.max = max;
    }

    /// Drop them all (a new world).
    pub fn clear(&mut self) {
        self.chips.clear();
    }

    /// Start `count` chips of `block` from the cell it was broken in, as many as the cap leaves
    /// room for. Returns how many started. Which way each flies comes from the cell, how many
    /// bursts there have been, and the chip's number, so it is the same on every run.
    pub fn burst(&mut self, cell: Cell, block: u16, count: usize) -> usize {
        self.bursts = self.bursts.wrapping_add(1);
        let seed = cell.iter().fold(u64::from(self.bursts), |h, v| mix(h ^ (*v as i64 as u64)));
        let mut made = 0;
        for i in 0..count {
            if self.chips.len() >= self.max {
                break;
            }
            let h = mix(seed ^ i as u64);
            let at = |k: u32, c: i32| c as f32 + 0.5 + (unit(h, k) - 0.5) * 0.6;
            let pos = [at(0, cell[0]), at(1, cell[1]), at(2, cell[2])];
            let a = unit(h, 3) * std::f32::consts::TAU;
            let sideways = in_blocks(0.8 + 2.2 * unit(h, 4));
            let up = in_blocks(1.5 + 3.0 * unit(h, 5));
            self.next_id = self.next_id.wrapping_add(1);
            self.chips.push(Chip {
                id: self.next_id,
                block,
                pos,
                vel: [a.cos() * sideways, up, a.sin() * sideways],
                turn: [unit(h, 6) * std::f32::consts::TAU, unit(h, 7) * std::f32::consts::TAU],
                spin: [(unit(h, 8) - 0.5) * 16.0, (unit(h, 9) - 0.5) * 16.0],
                age: 0.0,
                rest: 0.0,
                resting: false,
            });
            made += 1;
        }
        made
    }

    /// Move every chip on by `dt` seconds. `solid` says whether a cell stops a chip (the caller
    /// decides: water and the like may not, a chunk not loaded yet may). A chip that has lived its
    /// life goes; one lying on a block that is taken away starts to fall; one in a block that is
    /// put where it lies goes.
    pub fn step(&mut self, dt: f32, solid: &impl Fn(Cell) -> bool) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(MAX_DT);
        let half = Chip::half();
        let g = in_blocks(GRAVITY_M);
        let terminal = in_blocks(TERMINAL_M);
        let rest_speed = in_blocks(REST_SPEED_M);
        self.chips.retain_mut(|c| {
            if c.resting {
                c.rest += dt;
                let cell = c.pos.map(|v| v.floor() as i32);
                if solid(cell) {
                    return false;
                }
                // still on something? (a chip lies with its underside on the floor)
                let below = [c.pos[0].floor() as i32, (c.pos[1] - half - 0.05).floor() as i32, c.pos[2].floor() as i32];
                if solid(below) {
                    return !c.expired();
                }
                c.resting = false;
                c.age = 0.0;
                return true;
            }
            c.age += dt;
            if c.expired() || c.pos[1] < -(CHUNK as f32) * 1024.0 {
                return false;
            }
            c.vel[1] = (c.vel[1] - g * dt).max(-terminal);
            c.turn[0] += c.spin[0] * dt;
            c.turn[1] += c.spin[1] * dt;
            let to = [c.pos[0] + c.vel[0] * dt, c.pos[1] + c.vel[1] * dt, c.pos[2] + c.vel[2] * dt];
            match sweep_box(c.pos, to, [half; 3], solid) {
                None => c.pos = to,
                Some(hit) => {
                    // up to the contact, a hair short of it
                    let t = (hit.t - 1e-3).max(0.0);
                    c.pos = std::array::from_fn(|i| c.pos[i] + (to[i] - c.pos[i]) * t);
                    for i in 0..3 {
                        if hit.normal[i] != 0 {
                            c.vel[i] = -c.vel[i] * RESTITUTION;
                        } else {
                            c.vel[i] *= if hit.normal[1] > 0 { FRICTION } else { 0.8 };
                        }
                    }
                    c.spin = c.spin.map(|s| s * 0.5);
                    let slow = c.vel.iter().all(|v| v.abs() < rest_speed);
                    if hit.normal[1] > 0 && slow {
                        c.vel = [0.0; 3];
                        c.spin = [0.0; 2];
                        c.resting = true;
                        c.rest = 0.0;
                    }
                }
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor: everything below y = 0 is solid.
    fn floor(c: Cell) -> bool {
        c[1] < 0
    }

    fn run(r: &mut Rubble, seconds: f32, solid: &impl Fn(Cell) -> bool) {
        for _ in 0..(seconds * 60.0) as usize {
            r.step(1.0 / 60.0, solid);
        }
    }

    #[test]
    fn a_burst_starts_chips_and_they_land_and_lie_on_the_floor() {
        let mut r = Rubble::new(64);
        assert_eq!(r.burst([3, 4, 3], 7, 10), 10);
        run(&mut r, 2.5, &floor);
        assert_eq!(r.len(), 10, "none has gone yet");
        for c in r.chips() {
            assert!(c.resting(), "{c:?} should be still by now");
            assert!(c.pos[1] >= Chip::half() - 0.01 && c.pos[1] < 0.3, "{c:?} lies on the floor");
            assert_eq!(c.block, 7);
        }
    }

    #[test]
    fn chips_fly_out_of_the_cell_they_were_broken_in() {
        let mut r = Rubble::new(64);
        r.burst([0, 10, 0], 1, 12);
        run(&mut r, 0.2, &floor);
        let spread = r.chips().iter().filter(|c| (c.pos[0] - 0.5).abs() > 0.3 || (c.pos[2] - 0.5).abs() > 0.3).count();
        assert!(spread >= 6, "{spread} of 12 have moved out");
        assert!(r.chips().iter().any(|c| c.pos[1] > 10.6), "some went up first");
    }

    #[test]
    fn the_cap_holds_and_a_full_pile_starts_nothing() {
        let mut r = Rubble::new(15);
        assert_eq!(r.burst([0, 5, 0], 1, 10), 10);
        assert_eq!(r.burst([5, 5, 0], 1, 10), 5);
        assert_eq!(r.burst([9, 5, 0], 1, 10), 0);
        assert_eq!(r.len(), 15);
    }

    #[test]
    fn chips_go_after_their_life_and_the_pile_clears() {
        let mut r = Rubble::new(64);
        r.burst([0, 2, 0], 1, 8);
        run(&mut r, REST_LIFE + 3.0, &floor);
        assert!(r.is_empty(), "{} left", r.len());
    }

    #[test]
    fn a_chip_lying_on_a_block_that_is_taken_away_falls_again() {
        let mut r = Rubble::new(8);
        r.burst([0, 3, 0], 1, 1);
        run(&mut r, 2.0, &floor);
        assert!(r.chips()[0].resting());
        // the floor goes: a hole one deeper
        let hole = |c: Cell| c[1] < -6;
        run(&mut r, 0.5, &hole);
        let c = r.chips().first().expect("still alive");
        assert!(!c.resting() && c.pos[1] < -1.0, "{c:?} fell");
    }

    #[test]
    fn a_block_put_where_a_chip_lies_takes_it() {
        let mut r = Rubble::new(8);
        r.burst([0, 3, 0], 1, 1);
        run(&mut r, 2.0, &floor);
        let c = r.chips()[0];
        let cell = c.pos.map(|v| v.floor() as i32);
        let walled = |p: Cell| floor(p) || p == cell;
        r.step(1.0 / 60.0, &walled);
        assert!(r.is_empty());
    }

    #[test]
    fn a_chip_does_not_pass_through_a_one_block_floor() {
        // a single slab of floor at y = 0, with air under it: fast chips must still land on it
        let slab = |c: Cell| c[1] == 0;
        let mut r = Rubble::new(64);
        r.burst([0, 40, 0], 1, 30);
        run(&mut r, 4.0, &slab);
        assert!(r.chips().iter().all(|c| c.pos[1] > 0.9), "all stopped above the slab: {:?}", r.chips().iter().map(|c| c.pos[1]).fold(f32::MAX, f32::min));
    }

    #[test]
    fn the_same_burst_goes_the_same_way() {
        let (mut a, mut b) = (Rubble::new(64), Rubble::new(64));
        for r in [&mut a, &mut b] {
            r.burst([1, 5, 2], 3, 10);
            run(r, 1.0, &floor);
        }
        assert_eq!(a.chips(), b.chips());
    }

    #[test]
    fn bad_time_steps_change_nothing() {
        let mut r = Rubble::new(8);
        r.burst([0, 5, 0], 1, 3);
        let before = r.chips().to_vec();
        r.step(f32::NAN, &floor);
        r.step(-1.0, &floor);
        r.step(0.0, &floor);
        assert_eq!(r.chips(), &before[..]);
    }

    #[test]
    fn a_chip_shrinks_over_its_last_second() {
        let mut r = Rubble::new(8);
        r.burst([0, 1, 0], 1, 1);
        run(&mut r, 1.0, &floor);
        assert_eq!(r.chips()[0].scale(), 1.0);
        run(&mut r, 1.0, &floor);
        let mut c = r.chips()[0];
        assert!(c.resting() && c.scale() == 1.0);
        c.rest = REST_LIFE - 0.5;
        assert!((c.scale() - 0.5).abs() < 1e-6);
    }
}
