//! Steering one agent's body along a path of cells, with the players' body rules: the box
//! walks, climbs a step, falls and is pushed off others (`docs/design/ai-navigation.md`, "How it
//! moves", steps 3 and 4). A [`Mover`] only moves through [`Body::travel`]; nothing sets its
//! position. Positions are in blocks, speeds in blocks a second, and a tick is 100 ms.

use vox_core::body::{Body, PLAYER_HALF, STEP_UP, push_apart};
use vox_core::in_blocks;
use vox_core::moves::{GRAVITY, MAX_SPEED, TERMINAL_FALL};
use vox_core::world::Cell;

/// A waypoint counts as reached when the feet are this close to its centre, horizontally.
const REACH: f32 = 0.3;
/// Stuck: the distance to the waypoint must shrink by this much within [`STUCK_TICKS`].
const PROGRESS: f32 = 0.25;
/// Ticks without that progress before a try counts as stuck (2 s).
const STUCK_TICKS: u64 = 20;
/// The third stuck try in a row gives up the path.
const GIVE_UP_AFTER: u8 = 3;
/// The longest step the caller may ask for, in seconds.
const MAX_DT: f32 = 0.25;
/// Others farther than this (3 m) are not looked at for a push.
const PUSH_REACH: f32 = in_blocks(3.0);
/// The push players use (`vox-world` `controls.rs`): a 0.1 m dead zone and at most 1 m/s.
const PUSH_DEAD_ZONE: f32 = in_blocks(0.1);
const PUSH_MAX: f32 = in_blocks(1.0);

/// An agent's body and the path it walks.
#[derive(Debug)]
pub(crate) struct Mover {
    /// who this is among the bodies it is pushed off: two bodies exactly on top of each other
    /// push apart in opposite directions, decided by the smaller id
    id: u64,
    body: Body,
    /// the vertical speed in blocks a second; falls are banked here, as a player's are
    vel_y: f32,
    path: Vec<Cell>,
    /// the index of the waypoint being walked to
    next: usize,
    /// the tick the walk last made progress (or a waypoint was reached)
    progress_at: u64,
    /// the smallest horizontal distance to the current waypoint seen
    best: f32,
    /// stuck tries in a row on this waypoint
    tries: u8,
}

/// What one step of a walk reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepResult {
    Arrived,
    Moving,
    Stuck,
    GaveUp,
}

/// The centre of a cell's floor: where the feet go for that cell.
fn waypoint(c: Cell) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5]
}

fn horizontal(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Mover {
    pub(crate) fn new(id: u64, body: Body) -> Self {
        Mover { id, body, vel_y: 0.0, path: Vec::new(), next: 0, progress_at: 0, best: f32::INFINITY, tries: 0 }
    }

    /// Starts walking `path`. The stuck tries carry on only when the path still ends where the
    /// last one did, so a re-plan to the same goal keeps its count.
    pub(crate) fn set_path(&mut self, path: Vec<Cell>, tick: u64) {
        if self.path.last() != path.last() {
            self.tries = 0;
        }
        self.path = path;
        self.next = 0;
        self.best = f32::INFINITY;
        self.progress_at = tick;
    }

    /// Puts the feet at `pos` and drops the walk: an agent that was away turns up there.
    pub(crate) fn jump_to(&mut self, pos: [f32; 3], tick: u64) {
        self.body.pos = pos;
        self.vel_y = 0.0;
        self.set_path(Vec::new(), tick);
    }

    /// Shoves the body by `delta` blocks (a knock-back) through the same collision as a step: it
    /// stops at a wall and climbs what a walk would. A non-finite shove does nothing. The stuck
    /// count is told the tick so a shove is not mistaken for a stall.
    pub(crate) fn push(&mut self, solid: impl Fn(Cell) -> bool, delta: [f32; 3], tick: u64) {
        if delta.iter().any(|v| !v.is_finite()) {
            return;
        }
        self.body.travel(solid, delta, STEP_UP);
        self.progress_at = tick;
    }

    /// Where the feet are, in blocks.
    pub(crate) fn at(&self) -> [f32; 3] {
        self.body.pos
    }

    /// Passes the waypoints the feet are already at; true when none is left.
    fn advance(&mut self, tick: u64) -> bool {
        while let Some(&c) = self.path.get(self.next) {
            if horizontal(self.body.pos, waypoint(c)) > REACH {
                break;
            }
            self.next += 1;
            self.best = f32::INFINITY;
            self.progress_at = tick;
            self.tries = 0;
        }
        self.next >= self.path.len()
    }

    /// Moves one tick toward the current waypoint. `solid` is the blocks (props included) the body
    /// can't enter; `others` are the ids and feet of the other bodies to be pushed off; `speed` is
    /// the walk in blocks a second. A non-finite input does nothing and reports `Moving`. An agent
    /// that has arrived still falls and is still pushed: bodies are soft, so one standing on its
    /// goal must give way to a player or another agent rather than stand stacked with it.
    pub(crate) fn step(
        &mut self,
        solid: impl Fn(Cell) -> bool,
        speed: f32,
        others: &[(u64, [f32; 3])],
        dt: f32,
        tick: u64,
    ) -> StepResult {
        if !speed.is_finite() || !dt.is_finite() || others.iter().flat_map(|(_, p)| p).any(|v| !v.is_finite()) {
            return StepResult::Moving;
        }
        let arrived = self.advance(tick);
        let speed = speed.clamp(0.0, in_blocks(MAX_SPEED));
        let dt = dt.clamp(0.0, MAX_DT);
        let pos = self.body.pos;

        // walk toward the waypoint, but no further than it is this step
        let (mut vx, mut vz) = match self.path.get(self.next) {
            Some(&c) if !arrived => {
                let target = waypoint(c);
                let dist = horizontal(pos, target);
                let walk = if dt > 0.0 { speed.min(dist / dt) } else { 0.0 };
                if dist > 0.0 {
                    ((target[0] - pos[0]) / dist * walk, (target[2] - pos[2]) / dist * walk)
                } else {
                    (0.0, 0.0)
                }
            }
            _ => (0.0, 0.0),
        };
        // and be pushed off the others the players push with; the sum is capped as a player's is,
        // so a crowd pushes no harder than one body
        let mut push = [0.0f32; 2];
        for &(id, o) in others {
            if id == self.id || horizontal(pos, o) > PUSH_REACH {
                continue;
            }
            // agents are sized for quarter-metre worlds until they take the world's scale
            // (docs/design/world-block-size.md, step 5)
            let [px, pz] = push_apart(pos, o, 2.0 * PLAYER_HALF, PUSH_DEAD_ZONE, PUSH_MAX, self.id < id, vox_core::body::PLAYER_HEIGHT);
            push[0] += px;
            push[1] += pz;
        }
        let n = push[0].hypot(push[1]);
        if n > PUSH_MAX {
            push = push.map(|v| v * PUSH_MAX / n);
        }
        vx += push[0];
        vz += push[1];

        // gravity, capped at the terminal fall
        self.vel_y = (self.vel_y - in_blocks(GRAVITY) * dt).max(-in_blocks(TERMINAL_FALL));
        let contact = self.body.travel(solid, [vx * dt, self.vel_y * dt, vz * dt], STEP_UP);
        // on the ground or against a ceiling: no more fall or rise
        if contact.ground || contact.hit[1] {
            self.vel_y = 0.0;
        }

        if arrived || self.advance(tick) {
            return StepResult::Arrived;
        }

        // given up: it stays so until the caller sets a new path, so a caller that misses the first
        // GaveUp still sees it on the next step
        if self.tries >= GIVE_UP_AFTER {
            return StepResult::GaveUp;
        }

        // progress: the waypoint is nearer by PROGRESS than it has been
        let d = horizontal(self.body.pos, waypoint(self.path[self.next]));
        if d <= self.best - PROGRESS {
            self.progress_at = tick;
        }
        self.best = self.best.min(d);
        if tick.saturating_sub(self.progress_at) < STUCK_TICKS {
            return StepResult::Moving;
        }
        self.tries = self.tries.saturating_add(1);
        self.progress_at = tick;
        self.best = f32::INFINITY;
        if self.tries >= GIVE_UP_AFTER { StepResult::GaveUp } else { StepResult::Stuck }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use vox_art::Rng;
    use vox_core::body::PLAYER_HEIGHT;

    const DT: f32 = 0.1;

    fn walker(cell: Cell) -> Mover {
        Mover::new(1, Body { pos: waypoint(cell), half: PLAYER_HALF, height: PLAYER_HEIGHT })
    }

    fn floor(c: Cell) -> bool {
        c[1] == -1
    }

    fn fast() -> f32 {
        in_blocks(4.0)
    }

    /// A random walk of up to 12 cells on the floor, skipping blocked neighbours.
    fn random_path(rng: &mut Rng, start: Cell, blocked: &impl Fn(Cell) -> bool) -> Vec<Cell> {
        const DIRS: [[i32; 3]; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
        let mut path = vec![start];
        for _ in 0..12 {
            let here = *path.last().unwrap();
            let d = DIRS[rng.below(4) as usize];
            let next = [here[0] + d[0], here[1], here[2] + d[2]];
            if !blocked(next) {
                path.push(next);
            }
        }
        path
    }

    #[test]
    fn walks_a_straight_path_and_arrives() {
        let mut m = walker([0, 0, 0]);
        m.set_path((0..10).map(|x| [x, 0, 0]).collect(), 0);
        let arrived = (0..100u64).any(|tick| m.step(floor, fast(), &[], DT, tick) == StepResult::Arrived);
        assert!(arrived, "no arrival within 100 ticks");
        assert!((m.at()[0] - 9.5).abs() < REACH + 0.01, "stopped at {:?}", m.at());
    }

    #[test]
    fn climbs_a_two_cell_step() {
        // the floor is one block lower for x < 5: the raised part's top is at y = 2
        let raised = |c: Cell| c[1] <= if c[0] < 5 { -1 } else { 1 };
        let path: Vec<Cell> = (0..5).map(|x| [x, 0, 0]).chain((5..9).map(|x| [x, 2, 0])).collect();
        let mut m = walker([0, 0, 0]);
        m.set_path(path, 0);
        let arrived = (0..200u64).any(|tick| m.step(raised, fast(), &[], DT, tick) == StepResult::Arrived);
        assert!(arrived, "no arrival within 200 ticks");
        assert!(m.at()[0] > 5.0, "did not get onto the raised floor: {:?}", m.at());
        assert!((m.at()[1] - 2.0).abs() < 0.01, "feet not on the top: {:?}", m.at());
    }

    #[test]
    fn random_paths_never_end_inside_a_block() {
        let mut rng = Rng::new(1);
        let mut pillars: HashSet<Cell> = HashSet::new();
        for _ in 0..80 {
            pillars.insert([rng.below(30) as i32 - 15, 0, rng.below(30) as i32 - 15]);
        }
        // the start's footprint is clear: the box is 2.4 blocks across (`PLAYER_HALF` is in blocks)
        pillars.retain(|c| !((-1..=1).contains(&c[0]) && (-1..=1).contains(&c[2])));
        let solid = |c: Cell| c[1] == -1 || (c[1] == 0 && pillars.contains(&c));
        let mut m = walker([0, 0, 0]);
        m.set_path(random_path(&mut rng, [0, 0, 0], &solid), 0);
        let mut arrivals = 0;
        for tick in 0..500u64 {
            let r = m.step(solid, fast(), &[], DT, tick);
            assert!(!m.body.blocked(&solid, m.at()), "inside a block at tick {tick}: {:?}", m.at());
            if matches!(r, StepResult::Arrived | StepResult::GaveUp) {
                if r == StepResult::Arrived {
                    arrivals += 1;
                }
                let p = m.at();
                let here = [p[0].floor() as i32, 0, p[2].floor() as i32];
                m.set_path(random_path(&mut rng, here, &solid), tick);
            }
        }
        assert!(arrivals > 0, "no path was ever finished");
    }

    #[test]
    fn a_wall_across_the_path_gives_stuck_then_stuck_then_gave_up() {
        let wall = |c: Cell| c[1] == -1 || (c[0] == 5 && (0..4).contains(&c[1]) && (-2..3).contains(&c[2]));
        let mut m = walker([0, 0, 0]);
        m.set_path((0..10).map(|x| [x, 0, 0]).collect(), 0);
        let mut seen = Vec::new();
        for tick in 0..300u64 {
            let r = m.step(wall, fast(), &[], DT, tick);
            if r != StepResult::Moving {
                seen.push(r);
            }
            if r == StepResult::GaveUp {
                break;
            }
        }
        assert_eq!(seen, [StepResult::Stuck, StepResult::Stuck, StepResult::GaveUp]);
    }

    #[test]
    fn two_movers_walking_at_each_other_are_pushed_apart() {
        // both walk to the same cell from opposite sides
        let mut a = walker([0, 0, 0]);
        let mut b = walker([10, 0, 0]);
        b.id = 2;
        a.set_path((0..=5).map(|x| [x, 0, 0]).collect(), 0);
        b.set_path((5..=10).rev().map(|x| [x, 0, 0]).collect(), 0);
        for tick in 0..60u64 {
            let (pa, pb) = (a.at(), b.at());
            a.step(floor, fast(), &[(2, pb)], DT, tick);
            b.step(floor, fast(), &[(1, pa)], DT, tick);
        }
        assert!(horizontal(a.at(), b.at()) > REACH, "still together: {:?} {:?}", a.at(), b.at());
    }

    #[test]
    fn an_arrived_body_still_gives_way() {
        let mut a = walker([0, 0, 0]);
        a.set_path(vec![[0, 0, 0]], 0);
        assert_eq!(a.step(floor, fast(), &[], DT, 0), StepResult::Arrived);
        let start = a.at();
        // someone stands half a block to the east: the arrived body is pushed west
        let other = [start[0] + 0.5, start[1], start[2]];
        for tick in 1..10u64 {
            assert_eq!(a.step(floor, fast(), &[(2, other), (1, a.at())], DT, tick), StepResult::Arrived);
        }
        assert!(a.at()[0] < start[0] - 0.2, "{:?} from {:?}", a.at(), start);
    }

    #[test]
    fn two_bodies_exactly_stacked_push_apart_both_ways() {
        let mut a = walker([0, 0, 0]);
        let mut b = walker([0, 0, 0]);
        b.id = 2;
        for tick in 0..30u64 {
            let (pa, pb) = (a.at(), b.at());
            a.step(floor, fast(), &[(2, pb)], DT, tick);
            b.step(floor, fast(), &[(1, pa)], DT, tick);
        }
        assert!(a.at()[0] < b.at()[0] - 1.0, "{:?} {:?}", a.at(), b.at());
    }

    #[test]
    fn a_non_finite_input_does_nothing() {
        let mut m = walker([0, 0, 0]);
        m.set_path((0..10).map(|x| [x, 0, 0]).collect(), 0);
        let before = m.at();
        assert_eq!(m.step(floor, f32::NAN, &[], DT, 0), StepResult::Moving);
        assert_eq!(m.step(floor, fast(), &[(2, [f32::INFINITY, 0.0, 0.0])], DT, 0), StepResult::Moving);
        assert_eq!(m.at(), before);
    }
}
