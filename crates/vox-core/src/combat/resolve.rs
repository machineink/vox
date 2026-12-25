//! Turning "this ability, from here, at these bodies" into hits (combat.md §2). One pure function
//! for what lands at once (arcs and aimed targets) and one for the spawn of a projectile, which
//! flies on the server's ticks (B9) and is not resolved here.
//!
//! The caller passes the bodies, a test for solid blocks, the world's block size and a seeded
//! generator, and gets back who is hit, for how many half-hearts, pushed which way and slowed
//! how. Nothing here changes any state: the server applies the hits.
//!
//! Positions are in blocks and the ability file's lengths are in metres, so every length is
//! divided by `scale_block_m` (a world's block size in metres) on the way in.

use vox_art::Rng;

use super::geom::{Body, forward, in_arc, line_of_sight};
use super::{AbilityDef, Effect, Shape, Who};
use crate::world::Cell;

/// Most bodies one use may hit, nearest first.
pub const MAX_HITS: usize = 8;

/// Most bodies one use tests for sight, nearest first, so a crowd does not turn one swing into a
/// walk through the blocks for every body. Bodies past it are not hit, even if they are in sight.
pub const MAX_SIGHT_TESTS: usize = 4 * MAX_HITS;

/// Who is using the ability, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caster {
    pub who: Who,
    /// the middle of the feet, in blocks
    pub feet: [f32; 3],
    /// the heading, in radians (see [`super::geom`] for which way yaw 0 faces)
    pub yaw: f32,
    /// eye height above the feet, in blocks
    pub eyes: f32,
}

impl Caster {
    /// The eye, where sight and a shot start.
    fn eye(&self) -> [f32; 3] {
        [self.feet[0], self.feet[1] + self.eyes, self.feet[2]]
    }

    /// The height an arc swings at: the middle of the way to the eyes, about the chest.
    fn chest(&self) -> [f32; 3] {
        [self.feet[0], self.feet[1] + self.eyes * 0.5, self.feet[2]]
    }

    fn is_valid(&self) -> bool {
        self.feet.iter().all(|v| v.is_finite()) && self.yaw.is_finite() && self.eyes.is_finite() && self.eyes >= 0.0
    }
}

/// Where the user points. A client asks, the server checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// the point aimed at, in blocks
    pub point: [f32; 3],
    /// the body the user picked, for a `Target` ability
    pub target: Option<Who>,
}

/// One body hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub who: Who,
    /// half-hearts, rolled from the ability's damage (0 when it has none)
    pub amount: u8,
    /// the push, in blocks, along the ground plane away from the caster (zero when none)
    pub knock: [f32; 3],
    /// the share of speed kept, and for how many seconds
    pub slow: Option<(f32, f32)>,
}

/// What a projectile starts with. Lengths are in blocks, speeds in blocks a second.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotSpawn {
    /// the muzzle: the caster's eye
    pub from: [f32; 3],
    /// the velocity: toward the aim, at the ability's speed
    pub vel: [f32; 3],
    pub radius: f32,
    pub range: f32,
    /// blocks a second squared, downward
    pub gravity: f32,
    /// the ability's id
    pub ability: String,
}

/// The hits of an ability that lands at once: an `Arc` takes every body in the fan and in sight,
/// a `Target` the picked body if it is within reach and in sight. The caster is never hit.
/// Hits come nearest first, at most [`MAX_HITS`] from the nearest [`MAX_SIGHT_TESTS`] bodies in
/// reach, and damage is rolled `min..=max` from `rng` in
/// that order, so the same seed gives the same hits. Projectile and self shapes give none: a
/// projectile is made by [`launch`]. Non-finite input gives none.
pub fn resolve_instant(
    def: &AbilityDef,
    caster: &Caster,
    aim: &Aim,
    bodies: &[Body],
    solid: &impl Fn(Cell) -> bool,
    scale_block_m: f32,
    rng: &mut Rng,
) -> Vec<Hit> {
    if !caster.is_valid() || !(scale_block_m.is_finite() && scale_block_m > 0.0) {
        return Vec::new();
    }
    let (chest, eye) = (caster.chest(), caster.eye());
    // Sight runs from the eye to the middle of the body: a low wall does not hide a fighter.
    let seen = |b: &Body| line_of_sight(solid, eye, b.centre());
    // Candidates in reach, before sight, which is the costly test.
    let mut found: Vec<(f32, &Body)> = Vec::new();
    match def.shape {
        Shape::Arc { deg, reach_m } => {
            let reach = reach_m / scale_block_m;
            for b in bodies.iter().filter(|b| b.who != caster.who) {
                if in_arc(chest, caster.yaw, deg, reach, b) {
                    found.push((b.distance_from(chest), b));
                }
            }
        }
        Shape::Target { reach_m } => {
            let reach = reach_m / scale_block_m;
            if let Some(who) = aim.target.filter(|w| *w != caster.who)
                && let Some(b) = bodies.iter().find(|b| b.who == who && b.is_valid())
            {
                let d = b.distance_from(chest);
                if d <= reach {
                    found.push((d, b));
                }
            }
        }
        Shape::Projectile { .. } | Shape::SelfOnly => {}
    }
    // Stable, so two at one distance keep the caller's order and the rolls stay reproducible.
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().take(MAX_SIGHT_TESTS).filter(|(_, b)| seen(b)).take(MAX_HITS).map(|(_, b)| hit(def, caster, b, scale_block_m, rng)).collect()
}

/// One body's hit: the damage rolled, the push and the slow the ability's effects give.
fn hit(def: &AbilityDef, caster: &Caster, body: &Body, scale_block_m: f32, rng: &mut Rng) -> Hit {
    let mut amount = 0u8;
    let mut metres = 0.0f32;
    let mut slow = None;
    for e in &def.effects {
        match *e {
            Effect::Damage { min, max } => {
                let span = u32::from(max.saturating_sub(min)) + 1;
                // `below` is under `span`, and `span` is at most 256, so the sum is under 511, capped at 255.
                amount = amount.saturating_add((u32::from(min) + rng.below(span)).min(u32::from(u8::MAX)) as u8);
            }
            Effect::Knockback { metres: m } => metres += m,
            Effect::Slow { factor, secs } => slow = slow.or(Some((factor, secs))),
        }
    }
    let knock = if metres > 0.0 { push(caster, body, metres / scale_block_m) } else { [0.0; 3] };
    Hit { who: body.who, amount, knock, slow }
}

/// `blocks` along the ground from the caster to the body. A body on the caster's own spot is
/// pushed the way the caster faces.
fn push(caster: &Caster, body: &Body, blocks: f32) -> [f32; 3] {
    let c = body.centre();
    let (dx, dz) = (c[0] - caster.feet[0], c[2] - caster.feet[2]);
    let len = (dx * dx + dz * dz).sqrt();
    let (ux, uz) = if len > 1e-6 {
        (dx / len, dz / len)
    } else {
        let f = forward(caster.yaw);
        (f[0], f[1])
    };
    [ux * blocks, 0.0, uz * blocks]
}

/// Where a projectile ability starts and how it moves: from the caster's eye, toward `aim.point`,
/// at the ability's speed. `None` for any other shape, a zero-length aim, a non-positive or
/// non-finite block size, or non-finite input. The server checks the aim point's range (B9).
pub fn launch(def: &AbilityDef, caster: &Caster, aim: &Aim, block_m: f32) -> Option<ShotSpawn> {
    let Shape::Projectile { speed_mps, radius_m, range_m, gravity_mps2 } = def.shape else {
        return None;
    };
    if !caster.is_valid() || !(block_m.is_finite() && block_m > 0.0) || !aim.point.iter().all(|v| v.is_finite()) {
        return None;
    }
    let from = caster.eye();
    let d = [aim.point[0] - from[0], aim.point[1] - from[1], aim.point[2] - from[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len <= 1e-6 || !len.is_finite() {
        return None;
    }
    let speed = speed_mps / block_m;
    Some(ShotSpawn {
        from,
        vel: [d[0] / len * speed, d[1] / len * speed, d[2] / len * speed],
        radius: radius_m / block_m,
        range: range_m / block_m,
        gravity: gravity_mps2 / block_m,
        ability: def.id.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::ability::{Cost, Style, Timing};

    const NO_WALL: fn(Cell) -> bool = |_| false;

    fn def(shape: Shape, effects: Vec<Effect>) -> AbilityDef {
        let style = if matches!(shape, Shape::Projectile { .. }) { Style::Ranged } else { Style::Melee };
        AbilityDef {
            id: "test".into(),
            name: "Test".into(),
            style,
            cost: Cost { stamina: 0.0 },
            time: Timing { cast: 0.0, recover: 0.0, cooldown: 0.0 },
            shape,
            effects,
            turn_ap: None,
        }
    }

    fn cleave() -> AbilityDef {
        def(Shape::Arc { deg: 90.0, reach_m: 2.5 }, vec![Effect::Damage { min: 3, max: 4 }, Effect::Knockback { metres: 1.0 }, Effect::Slow { factor: 0.5, secs: 2.0 }])
    }

    /// A caster at the origin facing -z (yaw pi; yaw 0 faces +z), with the eyes of a 0.25 m block
    /// world's player.
    fn caster() -> Caster {
        Caster { who: Who::Player(1), feet: [0.0, 0.0, 0.0], yaw: std::f32::consts::PI, eyes: 6.4 }
    }

    fn aim_none() -> Aim {
        Aim { point: [0.0, 0.0, -1.0], target: None }
    }

    fn body(id: u32, x: f32, z: f32) -> Body {
        Body { who: Who::Agent(id), feet: [x, 0.0, z], half: 1.2, height: 7.2 }
    }

    fn run(d: &AbilityDef, bodies: &[Body], block_m: f32) -> Vec<Hit> {
        resolve_instant(d, &caster(), &aim_none(), bodies, &NO_WALL, block_m, &mut Rng::new(5))
    }

    #[test]
    fn an_arc_hits_what_is_in_front_and_not_the_caster() {
        let me = Body { who: Who::Player(1), feet: [0.0, 0.0, 0.0], half: 1.2, height: 7.2 };
        let hits = run(&cleave(), &[me, body(1, 0.0, -6.0), body(2, 0.0, 6.0), body(3, 30.0, 0.0)], 0.25);
        assert_eq!(hits.iter().map(|h| h.who).collect::<Vec<_>>(), [Who::Agent(1)]);
    }

    #[test]
    fn the_arc_edge_is_the_edge_of_the_fan() {
        // 90 degrees at 0.25 m blocks: reach 10 blocks, 45 degrees either side
        let at = |deg: f32, id: u32| {
            let r = deg.to_radians();
            Body { half: 0.0, ..body(id, -8.0 * r.sin(), -8.0 * r.cos()) }
        };
        let hits = run(&cleave(), &[at(44.0, 1), at(46.0, 2), at(-44.0, 3), at(-46.0, 4)], 0.25);
        let mut who: Vec<_> = hits.iter().map(|h| h.who).collect();
        who.sort_by_key(|w| format!("{w:?}"));
        assert_eq!(who, [Who::Agent(1), Who::Agent(3)]);
    }

    #[test]
    fn reach_is_a_boundary_and_scales_with_the_block_size() {
        let thin = |z: f32| Body { half: 0.0, ..body(1, 0.0, z) };
        // 2.5 m: 10 blocks at 0.25 m, 5 at 0.5 m
        assert_eq!(run(&cleave(), &[thin(-9.9)], 0.25).len(), 1);
        assert_eq!(run(&cleave(), &[thin(-10.1)], 0.25).len(), 0);
        assert_eq!(run(&cleave(), &[thin(-4.9)], 0.5).len(), 1);
        assert_eq!(run(&cleave(), &[thin(-5.1)], 0.5).len(), 0);
        // so 8 blocks away is in reach in one world and out of it in the other
        assert_eq!(run(&cleave(), &[thin(-8.0)], 0.25).len(), 1);
        assert_eq!(run(&cleave(), &[thin(-8.0)], 0.5).len(), 0);
    }

    #[test]
    fn a_body_above_the_swing_is_missed() {
        let high = Body { feet: [0.0, 10.0, -5.0], ..body(1, 0.0, -5.0) };
        assert!(run(&cleave(), &[high], 0.25).is_empty());
    }

    #[test]
    fn a_wall_between_blocks_the_hit() {
        // a wall of blocks across z = -3, tall enough to cover the eye and the body's middle
        let wall = |c: Cell| c[2] == -3 && (0..10).contains(&c[1]);
        let hits = resolve_instant(&cleave(), &caster(), &aim_none(), &[body(1, 0.0, -6.0)], &wall, 0.25, &mut Rng::new(5));
        assert!(hits.is_empty());
        // the same body with the wall not between them
        let behind_caster = |c: Cell| c[2] == 3 && (0..10).contains(&c[1]);
        let hits = resolve_instant(&cleave(), &caster(), &aim_none(), &[body(1, 0.0, -6.0)], &behind_caster, 0.25, &mut Rng::new(5));
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn knockback_goes_away_from_the_caster_on_the_ground_plane() {
        let hits = run(&cleave(), &[body(1, 0.0, -6.0)], 0.25);
        // 1 m at 0.25 m blocks is 4 blocks
        assert_eq!(hits[0].knock, [0.0, 0.0, -4.0]);
        // and 2 blocks in a world of half-metre blocks
        let hits = run(&cleave(), &[body(1, 0.0, -3.0)], 0.5);
        assert_eq!(hits[0].knock, [0.0, 0.0, -2.0]);
        // a body to the side is pushed to the side, whatever height it is hit at
        let hits = run(&def(Shape::Arc { deg: 360.0, reach_m: 4.0 }, vec![Effect::Knockback { metres: 2.0 }]), &[body(1, 6.0, 0.0)], 0.25);
        assert_eq!(hits[0].knock, [8.0, 0.0, 0.0]);
        assert_eq!(hits[0].amount, 0);
        assert_eq!(hits[0].slow, None);
    }

    #[test]
    fn a_body_on_the_casters_spot_is_pushed_the_way_it_faces() {
        let d = def(Shape::Arc { deg: 360.0, reach_m: 4.0 }, vec![Effect::Knockback { metres: 1.0 }]);
        let hits = run(&d, &[body(1, 0.0, 0.0)], 0.25);
        assert_eq!(hits.len(), 1);
        assert!((hits[0].knock[2] + 4.0).abs() < 1e-4 && hits[0].knock[0].abs() < 1e-4, "{:?}", hits[0].knock);
    }

    #[test]
    fn damage_is_rolled_in_range_and_the_slow_comes_through() {
        let mut seen = [false; 2];
        for seed in 0..40 {
            let hits = resolve_instant(&cleave(), &caster(), &aim_none(), &[body(1, 0.0, -6.0)], &NO_WALL, 0.25, &mut Rng::new(seed));
            let a = hits[0].amount;
            assert!((3..=4).contains(&a), "{a}");
            seen[usize::from(a - 3)] = true;
            assert_eq!(hits[0].slow, Some((0.5, 2.0)));
        }
        assert_eq!(seen, [true, true], "both ends of the range come up");
    }

    #[test]
    fn a_fixed_damage_is_that_damage() {
        let d = def(Shape::Arc { deg: 90.0, reach_m: 2.5 }, vec![Effect::Damage { min: 7, max: 7 }]);
        assert_eq!(run(&d, &[body(1, 0.0, -6.0)], 0.25)[0].amount, 7);
    }

    #[test]
    fn the_same_seed_gives_the_same_hits() {
        let bodies: Vec<Body> = (0..5).map(|i| body(i, 0.0, -3.0 - i as f32)).collect();
        let d = def(Shape::Arc { deg: 90.0, reach_m: 4.0 }, vec![Effect::Damage { min: 1, max: 20 }]);
        let a = resolve_instant(&d, &caster(), &aim_none(), &bodies, &NO_WALL, 0.25, &mut Rng::new(99));
        let b = resolve_instant(&d, &caster(), &aim_none(), &bodies, &NO_WALL, 0.25, &mut Rng::new(99));
        let c = resolve_instant(&d, &caster(), &aim_none(), &bodies, &NO_WALL, 0.25, &mut Rng::new(100));
        assert_eq!(a.len(), 5);
        assert_eq!(a, b);
        assert_ne!(a, c, "another seed rolls other damage");
    }

    #[test]
    fn hits_come_nearest_first_and_are_capped() {
        let d = def(Shape::Arc { deg: 360.0, reach_m: 16.0 }, vec![Effect::Damage { min: 1, max: 1 }]);
        // twelve bodies in a line, given farthest first
        let bodies: Vec<Body> = (1..=12).rev().map(|i| Body { half: 0.0, ..body(i, 0.0, -(i as f32) * 4.0) }).collect();
        let hits = resolve_instant(&d, &caster(), &aim_none(), &bodies, &NO_WALL, 0.25, &mut Rng::new(1));
        assert_eq!(hits.len(), MAX_HITS);
        let ids: Vec<Who> = hits.iter().map(|h| h.who).collect();
        assert_eq!(ids, (1..=8).map(Who::Agent).collect::<Vec<_>>());
    }

    #[test]
    fn a_target_ability_hits_the_picked_body_within_reach_and_sight() {
        let d = def(Shape::Target { reach_m: 3.0 }, vec![Effect::Damage { min: 2, max: 2 }]);
        let bodies = [body(1, 0.0, -6.0), body(2, 0.0, -8.0), body(3, 0.0, -30.0)];
        let aim = |who| Aim { point: [0.0, 0.0, -6.0], target: who };
        let go = |who, wall: &dyn Fn(Cell) -> bool, m: f32| resolve_instant(&d, &caster(), &aim(who), &bodies, &wall, m, &mut Rng::new(2));
        // only the one picked, even with another in front of the aim
        let hits = go(Some(Who::Agent(2)), &NO_WALL, 0.25);
        assert_eq!(hits.iter().map(|h| (h.who, h.amount)).collect::<Vec<_>>(), [(Who::Agent(2), 2)]);
        // out of reach is refused
        assert!(go(Some(Who::Agent(3)), &NO_WALL, 0.25).is_empty());
        // reach is metres: 3 m is 6 blocks at 0.5 m, so the body 8 blocks away is out and 6 - 1.2 in
        assert!(go(Some(Who::Agent(2)), &NO_WALL, 0.5).is_empty());
        assert_eq!(go(Some(Who::Agent(1)), &NO_WALL, 0.5).len(), 1);
        // no pick, an unknown pick and the caster itself
        assert!(go(None, &NO_WALL, 0.25).is_empty());
        assert!(go(Some(Who::Agent(77)), &NO_WALL, 0.25).is_empty());
        assert!(go(Some(Who::Player(1)), &NO_WALL, 0.25).is_empty());
        // a wall in between
        assert!(go(Some(Who::Agent(1)), &|c: Cell| c[2] == -3 && (0..10).contains(&c[1]), 0.25).is_empty());
    }

    #[test]
    fn projectile_and_self_shapes_give_no_instant_hits() {
        let shot = def(Shape::Projectile { speed_mps: 18.0, radius_m: 0.3, range_m: 30.0, gravity_mps2: 0.0 }, vec![Effect::Damage { min: 1, max: 1 }]);
        assert!(run(&shot, &[body(1, 0.0, -6.0)], 0.25).is_empty());
        let me = def(Shape::SelfOnly, vec![]);
        assert!(run(&me, &[body(1, 0.0, -6.0)], 0.25).is_empty());
    }

    #[test]
    fn bad_input_gives_no_hits() {
        let bodies = [body(1, 0.0, -6.0)];
        let go = |c: Caster, m: f32| resolve_instant(&cleave(), &c, &aim_none(), &bodies, &NO_WALL, m, &mut Rng::new(1));
        assert_eq!(go(caster(), 0.25).len(), 1);
        assert!(go(Caster { yaw: f32::NAN, ..caster() }, 0.25).is_empty());
        assert!(go(Caster { feet: [f32::INFINITY, 0.0, 0.0], ..caster() }, 0.25).is_empty());
        assert!(go(caster(), 0.0).is_empty());
        assert!(go(caster(), f32::NAN).is_empty());
        assert!(go(caster(), -0.25).is_empty());
        let nan_body = [Body { feet: [f32::NAN, 0.0, -6.0], ..body(1, 0.0, -6.0) }];
        assert!(resolve_instant(&cleave(), &caster(), &aim_none(), &nan_body, &NO_WALL, 0.25, &mut Rng::new(1)).is_empty());
    }

    #[test]
    fn a_bad_body_picked_by_a_target_ability_is_no_hit_and_no_panic() {
        let d = def(Shape::Target { reach_m: 3.0 }, vec![Effect::Damage { min: 2, max: 2 }]);
        let aim = Aim { point: [0.0, 0.0, -6.0], target: Some(Who::Agent(1)) };
        let go = |b: Body| resolve_instant(&d, &caster(), &aim, &[b], &NO_WALL, 0.25, &mut Rng::new(1));
        assert_eq!(go(body(1, 0.0, -6.0)).len(), 1, "the good body is hit");
        assert!(go(Body { feet: [f32::NAN, 0.0, -6.0], ..body(1, 0.0, -6.0) }).is_empty());
        assert!(go(Body { half: -1.0, ..body(1, 0.0, -6.0) }).is_empty());
        assert!(go(Body { height: f32::INFINITY, ..body(1, 0.0, -6.0) }).is_empty());
    }

    #[test]
    fn a_walled_off_crowd_is_only_tested_so_far() {
        // thirty-two bodies behind a wall use up the sight tests, so the open one past them is not tried
        let d = def(Shape::Arc { deg: 360.0, reach_m: 16.0 }, vec![Effect::Damage { min: 1, max: 1 }]);
        let wall = |c: Cell| c[2] == -3 && (0..10).contains(&c[1]) && (-5..5).contains(&c[0]);
        let mut bodies: Vec<Body> = (1..=MAX_SIGHT_TESTS as u32).map(|i| Body { half: 0.0, ..body(i, 0.0, -6.0 - i as f32 * 0.01) }).collect();
        bodies.push(Body { half: 0.0, ..body(99, 20.0, 0.0) });
        let hits = resolve_instant(&d, &caster(), &aim_none(), &bodies, &wall, 0.25, &mut Rng::new(1));
        assert!(hits.is_empty(), "{hits:?}");
        // one fewer behind the wall and it is
        bodies.remove(0);
        let hits = resolve_instant(&d, &caster(), &aim_none(), &bodies, &wall, 0.25, &mut Rng::new(1));
        assert_eq!(hits.iter().map(|h| h.who).collect::<Vec<_>>(), [Who::Agent(99)]);
    }

    #[test]
    fn a_walled_off_crowd_does_not_use_up_the_cap() {
        // nine bodies behind a wall, nearer than one in the open: the open one is still hit
        let d = def(Shape::Arc { deg: 360.0, reach_m: 16.0 }, vec![Effect::Damage { min: 1, max: 1 }]);
        let wall = |c: Cell| c[2] == -3 && (0..10).contains(&c[1]) && (-5..5).contains(&c[0]);
        let mut bodies: Vec<Body> = (1..=9).map(|i| Body { half: 0.0, ..body(i, 0.0, -6.0 - i as f32 * 0.1) }).collect();
        bodies.push(Body { half: 0.0, ..body(10, 20.0, 0.0) });
        let hits = resolve_instant(&d, &caster(), &aim_none(), &bodies, &wall, 0.25, &mut Rng::new(1));
        assert_eq!(hits.iter().map(|h| h.who).collect::<Vec<_>>(), [Who::Agent(10)]);
    }

    fn arrow() -> AbilityDef {
        def(Shape::Projectile { speed_mps: 18.0, radius_m: 0.3, range_m: 30.0, gravity_mps2: 9.0 }, vec![Effect::Damage { min: 2, max: 2 }])
    }

    #[test]
    fn launch_aims_from_the_eye_at_the_ability_speed() {
        let aim = Aim { point: [0.0, 6.4, -20.0], target: None };
        let s = launch(&arrow(), &caster(), &aim, 0.25).expect("spawn");
        assert_eq!(s.from, [0.0, 6.4, 0.0]);
        // 18 m/s is 72 blocks a second, straight down -z
        assert!(s.vel[0].abs() < 1e-4 && s.vel[1].abs() < 1e-4 && (s.vel[2] + 72.0).abs() < 1e-3, "{:?}", s.vel);
        assert!((s.radius - 1.2).abs() < 1e-5 && (s.range - 120.0).abs() < 1e-4 && (s.gravity - 36.0).abs() < 1e-4);
        assert_eq!(s.ability, "test");
        // at half-metre blocks the same ability is half as many blocks
        let s = launch(&arrow(), &caster(), &aim, 0.5).expect("spawn");
        assert!((s.vel[2] + 36.0).abs() < 1e-3 && (s.range - 60.0).abs() < 1e-4);
    }

    #[test]
    fn launch_normalises_a_slanted_aim() {
        let aim = Aim { point: [30.0, 6.4 + 40.0, -90.0], target: None };
        let s = launch(&arrow(), &caster(), &aim, 0.25).expect("spawn");
        let speed = (s.vel[0] * s.vel[0] + s.vel[1] * s.vel[1] + s.vel[2] * s.vel[2]).sqrt();
        assert!((speed - 72.0).abs() < 1e-3, "{speed}");
        assert!(s.vel[0] > 0.0 && s.vel[1] > 0.0 && s.vel[2] < 0.0);
    }

    #[test]
    fn launch_refuses_what_it_cannot_aim() {
        let ok = Aim { point: [0.0, 6.4, -20.0], target: None };
        let at = |p: [f32; 3]| Aim { point: p, target: None };
        assert!(launch(&arrow(), &caster(), &at([f32::NAN, 0.0, 0.0]), 0.25).is_none());
        assert!(launch(&arrow(), &caster(), &at([0.0, f32::INFINITY, 0.0]), 0.25).is_none());
        assert!(launch(&arrow(), &caster(), &at([0.0, 6.4, 0.0]), 0.25).is_none(), "aim on the muzzle");
        assert!(launch(&arrow(), &Caster { yaw: f32::NAN, ..caster() }, &ok, 0.25).is_none());
        assert!(launch(&arrow(), &caster(), &ok, 0.0).is_none());
        assert!(launch(&arrow(), &caster(), &ok, f32::NAN).is_none());
        assert!(launch(&cleave(), &caster(), &ok, 0.25).is_none(), "an arc is not a shot");
    }
}
