//! The bots of `--input shadow|authoritative`: the course they walk, the route over it, and each
//! bot's own model of its body, stepped with the same `movement::step` the client and the server
//! use, against the same blocks, so that an honest bot is not corrected.
//!
//! `walk_diverge_max_m` from these bots is a load figure: they model the server with the server's
//! own step, so it shows what the walk costs and that nothing drifts for an honest model. It is NOT
//! the owner gate for `--authoritative-moves`: that number comes from a real client in shadow mode.
//!
//! The route keeps the bots apart (a course each while there are enough, flown to over the others'
//! heads), so the figure leaves out pushes between players. In authoritative mode the bots take
//! every `Moved`, so the divergence figure there says nothing.

use std::collections::{HashSet, VecDeque};

use vox_core::biome;
use vox_core::body::Player;
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, STEP_HZ, Tuning, push_from_others, step};
use vox_core::moves::Falling;
use vox_core::shape::Box16;
use vox_core::wire::MAX_INPUT_CMDS;
use vox_core::world::CHUNK;
use vox_core::{BLOCK_M, Scale};

/// What the bots send besides their poses (`--input`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    /// poses only: guests who walk at random in a world that trusts them
    #[default]
    Off,
    /// signed-in bots send `Input`; the server only measures
    Shadow,
    /// signed-in bots send `Input`; the server owns their places and answers `Moved`
    Authoritative,
}

impl InputMode {
    pub fn parse(s: &str) -> Option<InputMode> {
        match s {
            "off" => Some(InputMode::Off),
            "shadow" => Some(InputMode::Shadow),
            "authoritative" => Some(InputMode::Authoritative),
            _ => None,
        }
    }
}

// ---- the course -------------------------------------------------------------------------

/// A box of solid blocks: its first and last block, both in it (as a level's `from` and `to`).
type Blocks = ([i32; 3], [i32; 3]);

/// One course's blocks, from its anchor (where the route starts): a staircase of one-block steps
/// going east, and a column of full blocks where a tree trunk would stand, south of it.
const COURSE: [Blocks; 4] = [
    ([6, 0, -3], [7, 0, 3]),
    ([8, 0, -3], [9, 1, 3]),
    ([10, 0, -3], [13, 2, 3]),
    ([9, 0, 11], [10, 11, 12]),
];
/// Blocks between anchors, more than the route reaches, so bots on different courses never touch.
const PITCH: i32 = 32;
/// How far a course reaches from its anchor, in blocks, with room to spare.
const REACH: i32 = 24;
/// How high a bot flies from the spawn to its course, in blocks: over the columns.
const FLY_HEIGHT: f32 = 20.0;
/// How far a bot creeps from the spawn (blocks), and at what share of flying speed, before it
/// flies fast. The server's move check saves up nothing for a player within a metre (4 blocks) of
/// the spawn, so a fast start is refused (`Correct`) whenever two poses arrive close together.
/// The bots start slowly until the move check near the spawn is fixed.
const LEAVE_FAR: f32 = 8.0;
const LEAVE_SPEED: f32 = 0.125;

const FULL: &[Box16] = &[Box16::FULL];

/// The floor and the courses of an input run. The bots are spread over a grid of courses inside
/// `--spread-m`, never the one at the spawn, where bots still joining stand.
pub struct Course {
    /// the floor's half-side, in blocks
    floor: i32,
    /// each bot's anchor, by its number
    anchors: Vec<[i32; 2]>,
    /// the courses with at least one bot
    used: Vec<[i32; 2]>,
    cells: HashSet<[i32; 3]>,
}

impl Course {
    pub fn new(bots: usize, spread_m: f32) -> Course {
        let spread = (spread_m / BLOCK_M).ceil() as i32;
        let k = (spread / PITCH).max(1);
        let spots: Vec<[i32; 2]> = (-k..=k)
            .flat_map(|i| (-k..=k).map(move |j| [i * PITCH, j * PITCH]))
            .filter(|&a| a != [0, 0])
            .collect();
        // few bots are spaced out over the grid; more bots than courses share them in turn
        let n = spots.len();
        let anchors: Vec<[i32; 2]> = (0..bots).map(|i| spots[if bots <= n { i * n / bots } else { i % n }]).collect();
        let mut used = anchors.clone();
        used.sort_unstable();
        used.dedup();
        let mut cells = HashSet::new();
        for &[ax, az] in &used {
            for (from, to) in COURSE {
                for x in from[0]..=to[0] {
                    for y in from[1]..=to[1] {
                        cells.extend((from[2]..=to[2]).map(|z| [ax + x, y, az + z]));
                    }
                }
            }
        }
        Course { floor: (spread + CHUNK).max(k * PITCH + REACH), anchors, used, cells }
    }

    /// Where bot `i` starts its route: feet, in blocks, on the floor.
    pub fn anchor(&self, i: usize) -> [f32; 3] {
        let [x, z] = self.anchors[i % self.anchors.len()];
        [x as f32 + 0.5, 0.0, z as f32 + 0.5]
    }

    /// How many courses have bots on them.
    pub fn courses(&self) -> usize {
        self.used.len()
    }

    /// The level the world is seeded with: the same blocks as [`Course::solid`].
    pub fn level(&self) -> String {
        let r = self.floor;
        let mut boxes = vec![([-r, -1, -r], [r, -1, r])];
        for &[ax, az] in &self.used {
            boxes.extend(COURSE.iter().map(|(f, t)| ([ax + f[0], f[1], az + f[2]], [ax + t[0], t[1], az + t[2]])));
        }
        let boxes: Vec<String> = boxes
            .iter()
            .map(|(f, t)| format!(r#"{{ "block": "grass", "from": {f:?}, "to": {t:?} }}"#))
            .collect();
        format!(r#"{{ "world": {{ "sky": "void" }}, "boxes": [ {} ] }}"#, boxes.join(", "))
    }

    fn solid(&self, c: [i32; 3]) -> bool {
        (c[1] == -1 && c[0].abs() <= self.floor && c[2].abs() <= self.floor) || self.cells.contains(&c)
    }

    fn boxes(&self, c: [i32; 3]) -> Option<&'static [Box16]> {
        self.solid(c).then_some(FULL)
    }
}

// ---- the route --------------------------------------------------------------------------

/// One leg of the route: the way it heads on the ground (x, z), for how long, and whether jump is
/// held.
struct Leg {
    heading: [f32; 2],
    seconds: f32,
    jump: bool,
}

const fn leg(x: f32, z: f32, seconds: f32) -> Leg {
    Leg { heading: [x, z], seconds, jump: false }
}

/// The route, the same for every bot and every run: up the stairs and off their top, south, west
/// round the column, and north again, jumping.
const ROUTE: [Leg; 8] = [
    leg(1.0, 0.0, 1.2),
    leg(0.0, 1.0, 0.65),
    leg(-1.0, 0.0, 0.2),
    leg(-1.0, 1.0, 0.3),
    leg(-1.0, 0.0, 0.4),
    leg(-1.0, -1.0, 0.3),
    leg(-1.0, 0.0, 0.1),
    Leg { heading: [0.0, -1.0], seconds: 0.65, jump: true },
];

/// The walk home after a lap ends this near the anchor (blocks), or after this many steps.
const HOME_NEAR: f32 = 1.5;
const HOME_STEPS: u32 = 3 * STEP_HZ;

/// What a bot is doing: getting to its course by air (flight has no push from others, and needs no
/// way round the other courses), then lap after lap of [`ROUTE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// creep away from the spawn (see [`LEAVE_FAR`])
    Leave,
    Rise,
    Cross,
    /// fly down to the floor: a falling body would be pushed by the bots that pass over it
    Land,
    Leg(usize),
    /// back to the anchor, so a push or a brush with a block does not add up over the laps
    Home,
}

/// One bot's body as it predicts it, and where it is on the route.
pub struct Walker {
    pub state: MoveState,
    env: MoveEnv,
    scale: Scale,
    spawn: [f32; 3],
    anchor: [f32; 3],
    /// the height to fly over at
    rise_to: f32,
    phase: Phase,
    /// steps taken in the phase
    spent: u32,
    /// the number of the next command
    next: u32,
    /// the commands the server has not answered for yet (`--input authoritative` only)
    unacked: Option<VecDeque<(u32, MoveCmd)>>,
}

/// The most commands kept to be replayed, should `Moved` stop coming.
const UNACKED_MAX: usize = 600;

impl Walker {
    /// A body standing at the spawn, as the server makes it, in a world that falls by `falling`.
    pub fn new(spawn: [f32; 3], anchor: [f32; 3], block_size: f32, falling: Falling, authoritative: bool) -> Walker {
        let scale = Scale::of(block_size).unwrap_or_default();
        let biome = biome::Rules::default();
        Walker {
            state: MoveState { body: Player::at(scale).body(spawn), vy: 0.0, move_v: [0.0; 2], grounded: true },
            env: MoveEnv {
                falling,
                biome_gravity: biome.gravity,
                speed_factor: biome.speed,
                slow: 1.0,
                in_water: false,
                push: [0.0; 2],
                tuning: Tuning::default(),
                size: block_size,
            },
            scale,
            spawn,
            anchor,
            rise_to: spawn[1] + FLY_HEIGHT,
            phase: Phase::Leave,
            spent: 0,
            next: 1,
            unacked: authoritative.then(VecDeque::new),
        }
    }

    /// The next command: where the route says to go from where the body is now.
    fn command(&mut self) -> MoveCmd {
        loop {
            let pos = self.state.body.pos;
            let (dx, dz) = (self.anchor[0] - pos[0], self.anchor[2] - pos[2]);
            let dist = (dx * dx + dz * dz).sqrt();
            let next = match self.phase {
                Phase::Leave if (pos[0] - self.spawn[0]).hypot(pos[2] - self.spawn[2]) < LEAVE_FAR && dist > 0.05 => {
                    return MoveCmd { dir: MoveCmd::quantise([dx / dist * LEAVE_SPEED, dz / dist * LEAVE_SPEED]), flags: MoveCmd::FLY };
                }
                Phase::Leave => Phase::Rise,
                Phase::Rise if pos[1] < self.rise_to => return MoveCmd { dir: [0, 0], flags: MoveCmd::FLY | MoveCmd::UP },
                Phase::Rise => Phase::Cross,
                Phase::Cross if dist > 0.05 => {
                    // a part of a step's flight on the last one, to stop over the anchor
                    let step = self.env.tuning.fly / self.env.size / STEP_HZ as f32;
                    return MoveCmd { dir: MoveCmd::quantise([dx / step, dz / step]), flags: MoveCmd::FLY };
                }
                Phase::Cross => Phase::Land,
                Phase::Land if pos[1] > self.anchor[1] + 0.01 => return MoveCmd { dir: [0, 0], flags: MoveCmd::FLY | MoveCmd::DOWN },
                // one step off the wing, to stand on the floor again
                Phase::Land if !self.state.grounded => return MoveCmd::default(),
                Phase::Land => Phase::Leg(0),
                Phase::Leg(k) => {
                    let l = &ROUTE[k];
                    if self.spent < (l.seconds * STEP_HZ as f32).round() as u32 {
                        self.spent += 1;
                        let flags = if l.jump { MoveCmd::JUMP } else { 0 };
                        return MoveCmd { dir: MoveCmd::quantise(l.heading), flags };
                    }
                    if k + 1 < ROUTE.len() { Phase::Leg(k + 1) } else { Phase::Home }
                }
                Phase::Home if dist > HOME_NEAR && self.spent < HOME_STEPS => {
                    self.spent += 1;
                    return MoveCmd { dir: MoveCmd::quantise([dx / dist, dz / dist]), flags: 0 };
                }
                Phase::Home => Phase::Leg(0),
            };
            self.phase = next;
            self.spent = 0;
        }
    }

    fn apply(&mut self, cmd: MoveCmd, course: &Course) {
        step(&mut self.state, cmd, &self.env, |c| course.boxes(c));
    }

    /// Takes up to [`MAX_INPUT_CMDS`] of the `due` steps and returns the first command's number
    /// and the commands, for one `Input`. `others` are the other players' places (blocks), pushed
    /// off as the server does: worked out once for the batch.
    pub fn advance(&mut self, due: u64, me: u32, others: &[(u32, [f32; 3])], course: &Course) -> (u32, Vec<MoveCmd>) {
        self.env.push = push_from_others(self.state.body.pos, me, others, self.scale);
        let first = self.next;
        let n = due.min(MAX_INPUT_CMDS as u64) as usize;
        let mut cmds = Vec::with_capacity(n);
        for _ in 0..n {
            let cmd = self.command();
            self.apply(cmd, course);
            if let Some(q) = self.unacked.as_mut() {
                if q.len() >= UNACKED_MAX {
                    q.pop_front();
                }
                q.push_back((self.next, cmd));
            }
            cmds.push(cmd);
            self.next = self.next.wrapping_add(1);
        }
        (first, cmds)
    }

    /// The server's body after command `seq` (`ToClient::Moved`): take it, then step again what
    /// the server has not stepped yet, as the client reconciles.
    pub fn moved(&mut self, seq: u32, at: [f32; 3], vy: f32, move_v: [f32; 2], grounded: bool, course: &Course) {
        let Some(mut q) = self.unacked.take() else { return };
        while q.front().is_some_and(|&(n, _)| seq.wrapping_sub(n) as i32 >= 0) {
            q.pop_front();
        }
        self.state.body.pos = at;
        (self.state.vy, self.state.move_v, self.state.grounded) = (vy, move_v, grounded);
        for &(_, cmd) in &q {
            self.apply(cmd, course);
        }
        self.unacked = Some(q);
    }

    /// The server sent the player back to `at` (`ToClient::Correct`): stand there, as the server's
    /// body does, and fly to the course again.
    pub fn correct(&mut self, at: [f32; 3]) {
        self.state.body.pos = at;
        (self.state.vy, self.state.move_v, self.state.grounded) = (0.0, [0.0; 2], true);
        if let Some(q) = self.unacked.as_mut() {
            q.clear();
        }
        self.phase = Phase::Leave;
        self.spent = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::wire;

    fn walker(course: &Course, authoritative: bool) -> Walker {
        Walker::new([0.5, 0.0, 0.5], course.anchor(0), BLOCK_M, Falling::default(), authoritative)
    }

    #[test]
    fn the_route_climbs_the_stairs_goes_round_the_column_and_comes_home() {
        let course = Course::new(1, 40.0);
        let a = course.anchor(0);
        let mut w = walker(&course, false);
        let (mut laps, mut top, mut south, mut air, mut last) = (0, 0.0f32, 0.0f32, 0.0f32, w.phase);
        for _ in 0..40 * STEP_HZ {
            let (_, cmds) = w.advance(1, 1, &[], &course);
            assert!(wire::sane_input(&cmds), "{cmds:?}");
            let p = w.state.body.pos;
            let rel = [p[0] - a[0], p[2] - a[2]];
            match w.phase {
                // the first leg is the climb, the next four the far side and the column
                Phase::Leg(0) => top = top.max(p[1]),
                Phase::Leg(1..=6) => {
                    south = south.max(rel[1]);
                    // past the column's west face only after passing it
                    if rel[0] < 8.0 {
                        air = air.max(rel[1]);
                    }
                }
                _ => {}
            }
            if last == Phase::Home && w.phase == Phase::Leg(0) {
                laps += 1;
                assert!((rel[0].powi(2) + rel[1].powi(2)).sqrt() <= HOME_NEAR + 0.5, "lap {laps} ended at {rel:?}");
            }
            last = w.phase;
        }
        assert!(laps >= 5, "only {laps} laps");
        assert!(top >= 2.9, "never got up the stairs: {top}");
        assert!(south > 14.0 && air > 12.0, "did not go round the column: {south} {air}");
    }

    #[test]
    fn a_bot_creeps_away_from_the_spawn_before_it_flies_fast() {
        let course = Course::new(50, 60.0);
        for i in 0..50 {
            let mut w = Walker::new([0.5, 0.0, 0.5], course.anchor(i), BLOCK_M, Falling::default(), false);
            while w.phase == Phase::Leave {
                let from = w.state.body.pos;
                w.advance(1, 1, &[], &course);
                let moved = (0..3).map(|a| (w.state.body.pos[a] - from[a]).powi(2)).sum::<f32>().sqrt();
                // a command's move, well under what a command that just left a metre of the spawn needs
                assert!(w.phase != Phase::Leave || moved < 0.1, "bot {i} moved {moved} blocks");
            }
            let p = w.state.body.pos;
            assert!((p[0] - 0.5).hypot(p[2] - 0.5) >= LEAVE_FAR - 0.1, "bot {i} left from {p:?}");
        }
    }

    #[test]
    fn two_bots_on_one_route_walk_it_alike() {
        let course = Course::new(8, 40.0);
        let (mut a, mut b) = (walker(&course, false), walker(&course, true));
        for _ in 0..1000 {
            a.advance(2, 1, &[], &course);
            // in one step or two, the same commands, so the same place
            b.advance(1, 1, &[], &course);
            b.advance(1, 1, &[], &course);
        }
        assert_eq!(a.state.body.pos, b.state.body.pos);
    }

    #[test]
    fn a_moved_that_agrees_changes_nothing_and_one_that_does_not_is_replayed() {
        let course = Course::new(1, 40.0);
        let (mut w, mut server) = (walker(&course, true), walker(&course, false));
        server.advance(16, 1, &[], &course);
        w.advance(16, 1, &[], &course);
        w.advance(16, 1, &[], &course);
        let here = w.state.body.pos;
        let s = server.state;
        w.moved(16, s.body.pos, s.vy, s.move_v, s.grounded, &course);
        assert_eq!(w.state.body.pos, here);
        assert_eq!(w.unacked.as_ref().map(VecDeque::len), Some(16));
        let off = [s.body.pos[0] + 1.0, s.body.pos[1], s.body.pos[2]];
        w.moved(16, off, s.vy, s.move_v, s.grounded, &course);
        assert!((w.state.body.pos[0] - here[0] - 1.0).abs() < 1e-3, "{:?} {here:?}", w.state.body.pos);
    }

    #[test]
    fn courses_are_spread_apart_and_clear_of_the_spawn() {
        let c = Course::new(50, 40.0);
        assert_eq!(c.courses(), 50);
        assert!((0..50).all(|i| c.anchor(i) != [0.5, 0.0, 0.5]));
        // more bots than courses share them, and the smallest spread still has some
        assert_eq!(Course::new(20, 1.0).courses(), 8);
        // the floor box is within what a level may hold (200 m corner to corner)
        let wide = Course::new(500, 60.0);
        assert!((wide.floor as f32 * 2.0 + 1.0) * std::f32::consts::SQRT_2 * BLOCK_M < 200.0, "{}", wide.floor);
        assert!(wide.solid([wide.floor, -1, 0]) && !wide.solid([0, 0, 0]) && wide.solid([-PITCH + 6, 0, -PITCH]));
    }

    #[test]
    fn the_level_holds_the_blocks_the_model_walks_on() {
        let course = Course::new(3, 16.0);
        let blocks = vox_core::level::load(&course.level(), &["grass".to_string()]).unwrap();
        assert!(blocks.keys().all(|&c| course.solid(c)));
        let floor = (course.floor as usize * 2 + 1).pow(2);
        assert_eq!(blocks.len(), floor + course.cells.len());
    }
}
