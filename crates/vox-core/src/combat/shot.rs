//! A projectile as a pure server entity: a ballistic point with a radius, stepped through the
//! blocks and the fighters' boxes, with no engine and no clock (combat.md §2).
//!
//! Everything is in blocks, as the rest of `vox-core` is, so `left_m` and the other lengths here
//! are block counts: [`launch`](super::launch) has already divided the ability's metres by the
//! world's block size. The caller owns the shots, passes `dt` and the solid test, and decides what
//! a hit does; this module only says what the shot met first.

use super::{Body, ShotSpawn, Who, geom::segment_vs_aabb};
use crate::sweep::sweep_box;
use crate::world::Cell;

/// Most shots a world holds at once. The server refuses a launch past it (B13).
pub const MAX_SHOTS_PER_WORLD: usize = 128;
/// Most shots one owner has in the air. The server refuses a launch past it (B13).
pub const MAX_SHOTS_PER_OWNER: usize = 4;

/// Seconds after launch in which the owner's own box is ignored, so a shot that starts inside or
/// at the edge of the caster does not hit the caster at the muzzle.
pub const MUZZLE_GRACE_S: f32 = 0.15;
/// A shot older than this is gone, whatever range it has left, so a slow or stuck shot cannot
/// live for ever.
pub const MAX_AGE_S: f32 = 6.0;

/// The longest piece of a step, along its longest axis, that goes to one `sweep_box` call. The
/// sweep refuses a box that spans more than 4,096 cells and returns no hit, which would let a
/// fast shot through a wall. A piece spans at most 4 blocks plus the box's width (2 * radius, at
/// most 8 blocks for the 1 m radius the abilities allow) plus 2 cells of rounding, so 14 cells
/// an axis and 14^3 = 2,744 cells, under the cap for every valid radius.
const PIECE_BLOCKS: f32 = 4.0;
/// Most pieces one step is cut into: 512 blocks of flight in one step. A step that needs more is
/// not a real shot (a huge speed or `dt`), and is ended.
const MAX_PIECES: usize = 128;

/// A projectile in flight.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub id: u32,
    pub owner: Who,
    /// the ability's id
    pub ability: String,
    /// the middle of the shot, in blocks
    pub pos: [f32; 3],
    /// blocks a second
    pub vel: [f32; 3],
    /// half the shot's size, in blocks
    pub radius: f32,
    /// blocks a second squared, downward
    pub gravity: f32,
    /// range still to fly, in blocks (the name keeps the ability's `range_m`)
    pub left_m: f32,
    /// seconds since launch
    pub age: f32,
}

/// What one step of a shot met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShotStep {
    /// still in the air
    Flying,
    /// stopped by a solid block; `at` is where the shot's middle was
    HitBlock { cell: Cell, at: [f32; 3] },
    /// reached a fighter's box; `at` is where the shot's middle was
    HitBody { who: Who, at: [f32; 3] },
    /// out of range or time, or its numbers stopped being finite
    Expired,
}

impl Shot {
    /// A shot at the start of its flight, as [`launch`](super::launch) described it.
    pub fn spawn(id: u32, owner: Who, spawn: &ShotSpawn) -> Shot {
        Shot {
            id,
            owner,
            ability: spawn.ability.clone(),
            pos: spawn.from,
            vel: spawn.vel,
            radius: spawn.radius,
            gravity: spawn.gravity,
            left_m: spawn.range,
            age: 0.0,
        }
    }

    fn is_finite(&self) -> bool {
        self.pos.iter().chain(&self.vel).all(|v| v.is_finite())
            && self.radius.is_finite()
            && self.radius >= 0.0
            && self.gravity.is_finite()
            && self.left_m.is_finite()
            && self.age.is_finite()
    }

    /// Fly for `dt` seconds. Gravity changes the velocity first and the new velocity moves the
    /// shot (semi-implicit Euler). The step's segment is tested against the blocks with the shot's
    /// box swept through them, and against each fighter's box grown by the radius; whichever is
    /// met first along the segment wins, a block before a fighter at the same point. The owner's
    /// box is ignored for [`MUZZLE_GRACE_S`] after launch. A hit, or the end of the range or of
    /// [`MAX_AGE_S`], ends the shot: the caller drops it. A negative or non-finite `dt`, or a shot
    /// with non-finite numbers, expires.
    pub fn step(&mut self, dt: f32, solid: &impl Fn(Cell) -> bool, bodies: &[Body]) -> ShotStep {
        if !dt.is_finite() || dt < 0.0 || !self.is_finite() {
            return ShotStep::Expired;
        }
        if dt == 0.0 {
            return ShotStep::Flying;
        }
        // The sweep ignores a cell its box already overlaps at the start, so a muzzle inside a
        // block would fire through it. The middle point is checked here; a block that only the
        // box's edge overlaps at the muzzle is caught below by sweeping the middle point too.
        if solid(self.pos.map(|v| v.floor() as i32)) {
            return ShotStep::HitBlock { cell: self.pos.map(|v| v.floor() as i32), at: self.pos };
        }
        self.vel[1] -= self.gravity * dt;
        let from = self.pos;
        let d: [f32; 3] = std::array::from_fn(|i| self.vel[i] * dt);
        let to: [f32; 3] = std::array::from_fn(|i| from[i] + d[i]);
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if !to.iter().all(|v| v.is_finite()) || !len.is_finite() {
            return ShotStep::Expired;
        }
        let longest = d.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let pieces = (longest / PIECE_BLOCKS).ceil().max(1.0);
        if pieces > MAX_PIECES as f32 {
            return ShotStep::Expired;
        }
        let pieces = pieces as usize;
        // The step is cut off where the range runs out: a hit past that point never happens.
        let reach = if len > self.left_m { (self.left_m.max(0.0)) / len } else { 1.0 };

        let at = |t: f32| -> [f32; 3] { std::array::from_fn(|i| from[i] + d[i] * t) };
        let half = [self.radius; 3];

        // The earliest block, as a fraction of the whole step. The box is swept for blocks it
        // runs into, and the middle point as well: the box's sweep skips a cell the box overlaps
        // at the start of a piece (a one-block wall or ceiling a wide shot is pressed against),
        // but the point is never inside a block here, so it still meets that cell.
        let mut best: Option<(f32, ShotStep)> = None;
        for k in 0..pieces {
            let (t0, t1) = (k as f32 / pieces as f32, (k + 1) as f32 / pieces as f32);
            if t0 >= reach {
                break;
            }
            let boxed = sweep_box(at(t0), at(t1), half, solid);
            let point = sweep_box(at(t0), at(t1), [0.0; 3], solid);
            let hit = match (boxed, point) {
                (Some(b), Some(p)) if p.t < b.t => Some(p),
                (Some(b), _) => Some(b),
                (None, p) => p,
            };
            if let Some(hit) = hit {
                let t = t0 + (t1 - t0) * hit.t;
                if t <= reach {
                    best = Some((t, ShotStep::HitBlock { cell: hit.cell, at: at(t) }));
                }
                // The first piece with a hit holds the earliest one.
                break;
            }
        }

        // A body's box grown by the radius, tested as a segment from the shot's middle.
        for body in bodies {
            if body.who == self.owner && self.age < MUZZLE_GRACE_S {
                continue;
            }
            if !body.is_valid() {
                continue;
            }
            let (lo, hi) = body.aabb();
            let lo = lo.map(|v| v - self.radius);
            let hi = hi.map(|v| v + self.radius);
            let Some(t) = segment_vs_aabb(from, to, lo, hi) else {
                continue;
            };
            if t > reach {
                continue;
            }
            // A tie goes to the block (strict), and between bodies to the one met first.
            if best.as_ref().is_none_or(|(bt, _)| t < *bt) {
                best = Some((t, ShotStep::HitBody { who: body.who, at: at(t) }));
            }
        }

        if let Some((t, result)) = best {
            self.pos = at(t);
            self.left_m = (self.left_m - len * t).max(0.0);
            self.age += dt;
            return result;
        }

        self.pos = at(reach);
        self.left_m = (self.left_m - len * reach).max(0.0);
        self.age += dt;
        if reach < 1.0 || self.left_m <= 0.0 || self.age > MAX_AGE_S {
            return ShotStep::Expired;
        }
        ShotStep::Flying
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: Who = Who::Player(1);

    fn spawn(pos: [f32; 3], vel: [f32; 3]) -> Shot {
        let sp = ShotSpawn { from: pos, vel, radius: 0.1, range: 1000.0, gravity: 0.0, ability: "bolt".into() };
        Shot::spawn(7, OWNER, &sp)
    }

    fn body(who: Who, feet: [f32; 3]) -> Body {
        Body { who, feet, half: 0.4, height: 1.8 }
    }

    fn open(_: Cell) -> bool {
        false
    }

    #[test]
    fn spawn_copies_the_launch() {
        let sp = ShotSpawn { from: [1.0, 2.0, 3.0], vel: [4.0, 5.0, 6.0], radius: 0.2, range: 30.0, gravity: 9.0, ability: "fire".into() };
        let s = Shot::spawn(3, Who::Agent(9), &sp);
        assert_eq!((s.id, s.owner, s.ability.as_str()), (3, Who::Agent(9), "fire"));
        assert_eq!((s.pos, s.vel, s.radius, s.gravity, s.left_m, s.age), ([1.0, 2.0, 3.0], [4.0, 5.0, 6.0], 0.2, 9.0, 30.0, 0.0));
    }

    #[test]
    fn flies_straight() {
        let mut s = spawn([0.5, 5.5, 0.5], [20.0, 0.0, 10.0]);
        for _ in 0..10 {
            assert_eq!(s.step(0.1, &open, &[]), ShotStep::Flying);
        }
        assert!((s.pos[0] - 20.5).abs() < 1e-3 && (s.pos[2] - 10.5).abs() < 1e-3, "{:?}", s.pos);
        assert!((s.pos[1] - 5.5).abs() < 1e-6);
        assert!((s.left_m - (1000.0 - 5.0 * 5f32.sqrt() * 2.0)).abs() < 0.05, "{}", s.left_m);
    }

    #[test]
    fn gravity_matches_half_g_t_squared() {
        let mut s = spawn([0.5, 100.5, 0.5], [10.0, 0.0, 0.0]);
        s.gravity = 39.2;
        for _ in 0..100 {
            assert_eq!(s.step(0.01, &open, &[]), ShotStep::Flying);
        }
        let drop = 100.5 - s.pos[1];
        let expected = 0.5 * 39.2 * 1.0;
        assert!((drop - expected).abs() / expected < 0.05, "drop {drop}, expected {expected}");
        assert!((s.pos[0] - 10.5).abs() < 1e-3);
    }

    #[test]
    fn a_wall_stops_it_at_the_right_cell() {
        let wall = |c: Cell| c[0] >= 10;
        let mut s = spawn([0.5, 5.5, 0.5], [20.0, 0.0, 0.0]);
        let mut result = ShotStep::Flying;
        for _ in 0..10 {
            result = s.step(0.1, &wall, &[]);
            if result != ShotStep::Flying {
                break;
            }
        }
        let ShotStep::HitBlock { cell, at } = result else { panic!("{result:?}") };
        assert_eq!(cell, [10, 5, 0]);
        // the middle stops one radius short of the wall's face
        assert!((at[0] - 9.9).abs() < 1e-3, "{at:?}");
    }

    #[test]
    fn a_fast_shot_does_not_tunnel_through_a_thin_wall() {
        // 60 m/s is 240 blocks a second, along the diagonal: 240 / sqrt(3) on each axis. A step
        // of 0.1 s is 24 blocks long, through a plane one block thick.
        let wall = |c: Cell| c[0] == 30;
        let v = 240.0 / 3f32.sqrt();
        let mut s = spawn([0.5, 0.5, 0.5], [v, v, v]);
        let mut result = ShotStep::Flying;
        for _ in 0..5 {
            result = s.step(0.1, &wall, &[]);
            if result != ShotStep::Flying {
                break;
            }
        }
        let ShotStep::HitBlock { cell, .. } = result else { panic!("{result:?}") };
        assert_eq!(cell[0], 30);
    }

    #[test]
    fn a_wide_fast_shot_hits_a_patch_its_middle_misses() {
        // Radius 4 blocks (1 m) at 240 blocks a second along the diagonal: one step's box spans
        // far more than the sweep's 4,096 cells, so this passes only because the step is cut into
        // pieces. The patch of wall is off the middle's line, so only the box meets it.
        let patch = |c: Cell| c[0] == 30 && (24..=26).contains(&c[1]) && (24..=26).contains(&c[2]);
        let v = 240.0 / 3f32.sqrt();
        let mut s = spawn([0.5, 0.5, 0.5], [v, v, v]);
        s.radius = 4.0;
        let mut result = ShotStep::Flying;
        for _ in 0..5 {
            result = s.step(0.1, &patch, &[]);
            if result != ShotStep::Flying {
                break;
            }
        }
        let ShotStep::HitBlock { cell, at } = result else { panic!("{result:?}") };
        assert_eq!(cell[0], 30);
        // the box's face reaches the wall with the middle one radius short of it
        assert!((at[0] - 26.0).abs() < 0.1, "{at:?}");
    }

    #[test]
    fn a_wide_shot_pressed_against_a_ceiling_hits_it() {
        // Radius 1.2 blocks (0.3 m), the middle 0.8 below a ceiling one block thick, so the box
        // already overlaps the ceiling at the muzzle and only the middle point can meet it.
        let ceiling = |c: Cell| c[1] == 5;
        let mut s = spawn([0.5, 4.2, 0.5], [0.0, 10.0, 0.0]);
        s.radius = 1.2;
        let ShotStep::HitBlock { cell, at } = s.step(0.1, &ceiling, &[]) else { panic!("no block hit") };
        assert_eq!(cell, [0, 5, 0]);
        assert!((at[1] - 5.0).abs() < 1e-3, "{at:?}");
    }

    #[test]
    fn a_body_in_front_of_a_wall_is_hit_first() {
        let wall = |c: Cell| c[0] >= 10;
        let target = Who::Player(2);
        let bodies = [body(target, [5.0, 5.0, 0.5])];
        let mut s = spawn([0.5, 5.5, 0.5], [100.0, 0.0, 0.0]);
        let ShotStep::HitBody { who, at } = s.step(0.5, &wall, &bodies) else { panic!("no body hit") };
        assert_eq!(who, target);
        // the box's face is at 4.6, and the radius is 0.1
        assert!((at[0] - 4.5).abs() < 1e-3, "{at:?}");
    }

    #[test]
    fn a_body_behind_a_wall_is_not_hit() {
        let wall = |c: Cell| c[0] >= 10;
        let bodies = [body(Who::Player(2), [15.0, 5.0, 0.5])];
        let mut s = spawn([0.5, 5.5, 0.5], [100.0, 0.0, 0.0]);
        let ShotStep::HitBlock { cell, .. } = s.step(0.5, &wall, &bodies) else { panic!("no block hit") };
        assert_eq!(cell, [10, 5, 0]);
    }

    #[test]
    fn the_owner_is_spared_at_the_muzzle_but_not_later() {
        let bodies = [body(OWNER, [0.5, 5.0, 0.5])];
        let mut s = spawn([0.5, 5.8, 0.5], [1.0, 0.0, 0.0]);
        assert_eq!(s.step(0.05, &open, &bodies), ShotStep::Flying);
        let mut late = spawn([0.5, 5.8, 0.5], [1.0, 0.0, 0.0]);
        late.age = 0.2;
        assert!(matches!(late.step(0.05, &open, &bodies), ShotStep::HitBody { who, .. } if who == OWNER));
    }

    #[test]
    fn another_body_is_hit_during_the_muzzle_grace() {
        let other = Who::Player(2);
        let bodies = [body(OWNER, [0.5, 5.0, 0.5]), body(other, [0.5, 5.0, 0.5])];
        let mut s = spawn([0.5, 5.8, 0.5], [1.0, 0.0, 0.0]);
        assert!(matches!(s.step(0.05, &open, &bodies), ShotStep::HitBody { who, .. } if who == other));
    }

    #[test]
    fn range_runs_out() {
        let mut sp = ShotSpawn { from: [0.5, 5.5, 0.5], vel: [10.0, 0.0, 0.0], radius: 0.1, range: 5.0, gravity: 0.0, ability: "x".into() };
        sp.range = 5.0;
        let mut s = Shot::spawn(1, OWNER, &sp);
        let mut steps = 0;
        while s.step(0.1, &open, &[]) == ShotStep::Flying {
            steps += 1;
            assert!(steps < 10, "never expired");
        }
        assert!((4..=5).contains(&steps), "{steps}");
        assert!(s.pos[0] <= 5.5 + 1e-3, "flew past its range: {:?}", s.pos);
    }

    #[test]
    fn a_wall_past_the_range_is_not_hit() {
        let wall = |c: Cell| c[0] >= 10;
        let mut s = spawn([0.5, 5.5, 0.5], [100.0, 0.0, 0.0]);
        s.left_m = 3.0;
        assert_eq!(s.step(0.5, &wall, &[]), ShotStep::Expired);
        assert!((s.pos[0] - 3.5).abs() < 1e-3);
    }

    #[test]
    fn old_shots_expire() {
        let mut s = spawn([0.5, 5.5, 0.5], [0.1, 0.0, 0.0]);
        s.age = MAX_AGE_S - 0.05;
        assert_eq!(s.step(0.1, &open, &[]), ShotStep::Expired);
    }

    #[test]
    fn non_finite_state_expires() {
        let mut s = spawn([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(s.step(0.1, &open, &[]), ShotStep::Expired);
        let mut s = spawn([0.0; 3], [f32::INFINITY, 0.0, 0.0]);
        assert_eq!(s.step(0.1, &open, &[]), ShotStep::Expired);
        let mut s = spawn([0.0; 3], [1.0, 0.0, 0.0]);
        assert_eq!(s.step(f32::NAN, &open, &[]), ShotStep::Expired);
    }

    #[test]
    fn the_nearer_of_two_bodies_is_hit_in_either_order() {
        let (near, far) = (Who::Player(2), Who::Player(3));
        let a = body(near, [5.0, 5.0, 0.5]);
        let b = body(far, [8.0, 5.0, 0.5]);
        for bodies in [[a, b], [b, a]] {
            let mut s = spawn([0.5, 5.5, 0.5], [100.0, 0.0, 0.0]);
            assert!(matches!(s.step(0.2, &open, &bodies), ShotStep::HitBody { who, .. } if who == near));
        }
    }

    #[test]
    fn a_muzzle_inside_a_block_hits_it() {
        let solid = |c: Cell| c == [0, 5, 0];
        let mut s = spawn([0.5, 5.5, 0.5], [10.0, 0.0, 0.0]);
        assert!(matches!(s.step(0.1, &solid, &[]), ShotStep::HitBlock { cell: [0, 5, 0], .. }));
    }
}
