//! The server's walk (M1 A11, A13): each player's body is stepped from the move commands they
//! send (`ToServer::Input`) with the shared step in `vox_core::movement`.
//!
//! Shadow mode (`--shadow-walk on`): nothing here is enforced. `p.at` comes from the pose, no
//! `ToClient::Moved` is sent, and what is counted is how far the body ends up from the client's own
//! `Pose.at` (`walk_diverge_max_m` and `walk_diverge_avg_m` in the stats).
//!
//! `--authoritative-moves on`: for a player the server owns (see [`owns`]) the body here is the
//! truth. After each fast tick's steps `p.at` is the body's place, what the world reads from where
//! a player stands is read from it ([`WorldState::here`]), the pose sent on to others carries it,
//! and the player is told where it is (`Moved`, at most once a tick, when it changed). The
//! client's `Pose.at` is only kept to be measured, so the same stats can still be read. Their pose
//! never moves the body: there is no resync and no reseed to it, and an unstarted walk stands
//! where the server put them (arrival or spawn). The one exception is the spawn, which the move
//! check always lets a player reach: a pose at the spawn right after a break in their commands is
//! the client's "back to the start", and they are put there. `Moves::check` stays as an outer
//! budget on the simulated places, judged every [`SANITY_EVERY_S`]: a move it could not pay for is
//! undone. A pose outside the bounds or not finite is dropped: no `Correct`, which would reset the
//! body's fall and let it jump again in mid-air. The body is held inside the bounds a pose is taken
//! in. The spawn keeps the fall: the drop to it is judged as on the pose's path. An arrival rises no
//! faster than a jump, and the fall to Limbo is read from the server's body. A blow's knock-back is
//! added to its walking speed ([`Walk::push`]).
//!
//! With `--shadow-walk off`, the default, a player the server does not own has no walk: their commands are
//! dropped as they come, nothing is stepped for them, and they add nothing to the walk stats. So a
//! world with authority off pays nothing for the measuring. Owned players keep theirs.
//!
//! An owned body is stepped only while the player shows themself: a pose the others can draw, whole
//! and with a later tick than the last ([`Walk::show`]), came within [`SHOWN_WITHIN_S`], or came with
//! the commands that wait. Others are sent a player only with their pose, so without this a client
//! that sends commands and no pose would move unseen. Commands wait that long for a pose and are then
//! let go as a break in the stream, so `Moved` says where the body still stands. A player who sends no
//! commands does not move; one whose poses stop moves on for up to that long.
//!
//! The flag is on by default (vox-1eg.22; `off` goes back to the poses). The gate for it:
//! `walk_diverge_max_m` in shadow mode (`--authoritative-moves off`, `--shadow-walk on`, a real client
//! sending `Input`; `tools/dev/walk_gate.sh`) stays below 0.05 m on a walk through trees and stairs
//! (the bots' figure is a load number, not this gate). The readings are in
//! docs/design/load-test-2026-12-20.md. Still open with it on:
//! - Players on the next planet tile push the client and not the body here (vox-6p9).
//! - A pose is checked to be whole, not to draw anything: an avatar of no size passes (vox-06l).
//! - A silent player hangs: with no commands, or no pose, the body is not stepped, so there is no
//!   gravity and one who stops in mid-air stays there (the pose's path allowed the same).
//!
//! The commands are spent against the server's own clock, never faster than real time: a bank
//! earns [`STEP_HZ`] steps a second (read from the fast tick's step) plus [`BANK_SLACK`] of slack ([`BANK_MAX`]
//! for the first [`ARRIVING_S`] seconds),
//! so a client that sends more commands than a second holds gets no further. What waits past what
//! the bank allows by more than [`BACKLOG_MAX`] steps is dropped, oldest first, and counted
//! (`walk_dropped`), so a late burst cannot leave the body seconds behind. At most [`QUEUE_MAX`]
//! wait at all (the oldest give way). A stream that does not run on from the last command is a
//! break: the queue is cleared and the stream starts again from the number it sent; a message
//! that overlaps what was sent before and goes on past it only has its new part queued.
//!
//! How the divergence is read. A pose is the client's body after the commands it had sent so far,
//! so it is compared with the server's body after the same command, not with the body now (which
//! is behind by whatever waits in the queue). `claim` notes the number of the newest command
//! queued, and the step that makes that command measures; poses that come while that waits are
//! kept (the last [`CLAIMS_MAX`]) and each is measured in turn. This relies on the client sending its
//! `Input` before its `Pose` on the same socket (A12 does), so the server has the commands a pose
//! stands after. A pose whose command was dropped is not measured. In shadow mode a body
//! [`CORRECT_M`] or more off is also put at the pose (keeping its speeds) and counted
//! (`walk_corrections`): how often a player would be corrected. A body more than [`RESEED_M`]
//! from its pose is a teleport (a goto under `--trust-moves`, a doorway): the walk starts again
//! from the pose and is counted as a reseed. So `walk_diverge_max_m` never shows more than
//! [`RESEED_M`]; read `walk_reseeds` with it (a real disagreement, a stair taken for a cube, shows
//! up there). After commands were dropped or the stream broke, the body has missed steps the
//! client took, so the first pose after the gap puts the body at the pose (keeping its speeds) and
//! is not measured; otherwise that offset would be counted as disagreement. An owned body is never
//! put at a pose: a reseed is only counted, and the pose after a gap is only left unmeasured.
//!
//! Known gaps between this walk and the client's, so a divergence is read with them in mind:
//! - Past a planet tile's bounds the walk reads the borrowed chunks, which are made for the views
//!   that want them, a few a tick. Where none is made yet the server's body stands on nothing, as a
//!   client that has not been sent it does; only a body held at a side edge for a waking tile is
//!   kept at the height it last stood at. Falls and their damage (`ground_under`) do not read them.
//! - Plants past a tile's bounds are not met: no trunk stops the server's body there and no cover
//!   slows it, where the client roots them on the borrowed ground.
//! - Biome speed and gravity are read as the client reads them (`WorldClient::biome_rules_at`), by
//!   `Flora::rules_at` for the cell the body stands in before each step.
//! - The slow of a crown or cover is the client's (`PlantCells::slow_at`, `Part::slow`): the least
//!   over the cells the body overlaps, none from a burnt plant's crown or cover. Both read it before
//!   each step. The client has the cells of the plants it has
//!   built (a few a frame) and sees a burn or a regrowth some frames after the server. An owned
//!   player needs no other tolerance for these: the client ignores an error under 5 cm and blends
//!   one up to 2 m (`client::predict_move`).
//! - Tuning. The server uses `Tuning::default()`; a native client reads `VOX_FEEL_*` (`client::feel`),
//!   and the two agree only at the defaults. Edit mode's own flying speed is not modelled either:
//!   with authority on, an editor flying at the editor's speed is held to the default speed.
//! - Flight is honoured where the world has no damage. The client also allows it in edit mode, which
//!   the server does not know (so with authority on an editor cannot fly in a world with damage),
//!   and forbids it in a Limbo whose settings say `"damage": true`, where the server allows it
//!   (`damage_here` excepts Limbo).
//! - A doorway the world shows as closed bumps the client back, but the server's body walks on
//!   through its plane (doorways are not blocks), so under authority it holds nobody back.
//! - The commands already on their way when the server moves a player (a `Correct`) are stepped
//!   from the new place, about a round trip's worth of walking.
//! - The push from the others is what the client says it felt at each step ([`vox_core::pose::Felt`],
//!   behind its pose), if somebody was where they could have given it in the last [`FELT_WITHIN_S`].
//!   For a client that does not say (before 0.9.2), the other bodies are where it is taken to have seen
//!   them: the players [`PLAYER_LAG_S`] ago and the agents [`AGENT_LAG_S`] ago. Those lags are fixed, so
//!   there the push can differ a little.
//!
//! A block's boxes are the client's (`vox_core::walk_shape`): its shape from the palette's table
//! (`walk_blocks`), a fence, wall, pane, wire or stair also reading its four neighbours.
//!
//! Cost, per fast tick and per player with commands waiting: the bank and queue work is a few
//! operations; each cell a step asks about is one block lookup (a hash of its chunk, a second past
//! the bounds at most) and one table index, five of each for a connecting block, with nothing
//! allocated; the colliding props near the body are read once (from the props' columns, not cell
//! by cell) and so are the plants whose boxes the body's reach touches (their trunk cells, and a
//! note of each for its crown and cover); a step then probes two small sets, and the cells the body
//! overlaps in each plant whose box holds them. The biome's rules are looked up again each time the body enters a new cell (once a step at most): on a planet
//! tile that works out the ground column twice (its height, then its biome). A plant's cells are
//! grown once for its species, variant and turn and kept for the thread (about 2,000 cells each to
//! work out). No measurement under load yet;
//! `vox-bots` with `Input` sent (A12) is what to run, in a forest and among props. The other
//! bodies a player is pushed off are copied once a player, which is quadratic in the players and
//! cheap at 25 to 40.

use super::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use vox_core::Scale;
use vox_core::world::Bounds;
use vox_core::biome::{self, CELL};
use vox_core::body::Body;
use vox_core::combat::ability::KNOCK_MAX_M;
use vox_core::moves::Falling;
use vox_core::movement::{AIR_FACTOR, MoveCmd, MoveEnv, MoveState, PUSH_MAX_M, PUSH_REACH_M, STEP_HZ, Tuning, may_push, push_from_others, push_id, push_of, step};
use vox_core::moves::SPAWN_RADIUS_M;
use vox_core::plants::{self, Part, Placed};
use vox_core::shape::Box16;
use vox_core::walk_shape::FULL_CUBE;

/// The most commands that wait to be stepped; past it the oldest are dropped to make room.
pub(crate) const QUEUE_MAX: usize = 120;
/// Steps the bank starts with, and holds over what the wall clock has earned since the last fast tick, for
/// a message that comes a little late.
pub(crate) const BANK_SLACK: f32 = 6.0;
/// The most steps the bank saves up just after a player arrives ([`ARRIVING_S`]), half a second's: their
/// client stands still for a moment as the world comes in and sends the steps of that time at once, and
/// they are walked, not dropped (vox-hhr). Only time that has passed is saved, so nobody gets further than
/// the clock allows; and only then, so nobody dodges a blow later by holding their steps back.
pub(crate) const BANK_MAX: f32 = 30.0;
/// How long after a walk begins the bank may save up [`BANK_MAX`], seconds.
pub(crate) const ARRIVING_S: f32 = 5.0;
/// Steps that may wait beyond what the bank allows this tick; the oldest past it are dropped.
pub(crate) const BACKLOG_MAX: usize = 12;
/// A simulated body farther than this from the pose's place (metres) is a teleport (a goto under
/// `--trust-moves`, a doorway): the walk starts again from the pose.
pub(crate) const RESEED_M: f32 = 3.0;
/// A shadow body this far from the pose (metres) is put at it and counted: the client ignores an
/// error under this and corrects one over it (`client::predict_move::IGNORE_M`).
const CORRECT_M: f32 = 0.05;
/// Water of this level (eighths) or more holds a fall to a sinking pace, as on the client.
const SINK_LEVEL: u8 = 4;
/// How old the other players' places are to a client when it steps: the pose flush and the wire.
const PLAYER_LAG_S: f64 = 0.06;
/// How old the agents' places are to a client when it steps: it draws them `agents::DELAY` (0.2 s)
/// behind the newest it was sent.
const AGENT_LAG_S: f64 = 0.24;
/// Blocks added all round the reach of a tick's steps when the cells to probe are gathered.
const REACH_MARGIN: i32 = 3;
/// Poses kept to be measured when the step of their command comes.
const CLAIMS_MAX: usize = 64;
/// An owned body is stepped only if its player sent a pose others can be shown this recently
/// (seconds, on `clock_s`): a client sends one 30 times a second, after its commands.
pub(crate) const SHOWN_WITHIN_S: f64 = 0.25;
/// Seconds between the move check's looks at an owned body. Not every tick: a tick may step a
/// burst of commands, and just after a join or a free move to the spawn the check has nothing saved
/// up; over a second the budget is past what the walk's bank allows (an arrival's
/// first second aside, when only a client that floods could meet it).
const SANITY_EVERY_S: f64 = 1.0;
/// Fast ticks a command waits for the push its client felt at it (see [`Walk::ready`]).
const FELT_TICKS: u8 = 2;
/// How far back (seconds) a client may have seen a body it says pushed it: an agent is drawn up to
/// 0.6 s behind (`agents::MAX_DELAY`), and the wire is on top of that.
const FELT_WITHIN_S: f64 = 0.8;

/// Whether the server owns a player's position (`--authoritative-moves`): not where moves are
/// trusted, not a witness, and not a guest in a world with no sign-in, who all keep the old path.
pub(crate) fn owns(cfg: &Config, account: Option<u64>, witness: bool) -> bool {
    cfg.authoritative_moves && !cfg.trust_moves && !witness && (account.is_some() || cfg.directory.is_some())
}

/// The divergence figures of a window, in metres, as the stats publish them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Window {
    pub(crate) max_m: f32,
    sum_m: f32,
    /// how many poses were measured
    pub(crate) n: u32,
    /// walks that started again from the pose (see [`RESEED_M`])
    pub(crate) reseeds: u32,
    /// shadow mode: times the body was put back at the pose for being [`CORRECT_M`] or more off
    pub(crate) corrections: u32,
    /// commands dropped for waiting too long
    pub(crate) dropped: u32,
    /// steps walked with a push the client said it felt
    pub(crate) pushed: u32,
}

impl Window {
    fn fold(&mut self, m: f32) {
        self.max_m = self.max_m.max(m);
        self.sum_m += m;
        self.n = self.n.saturating_add(1);
    }

    /// Adds another window's figures to this one.
    pub(crate) fn merge(&mut self, o: Window) {
        self.max_m = self.max_m.max(o.max_m);
        self.sum_m += o.sum_m;
        self.n = self.n.saturating_add(o.n);
        self.reseeds = self.reseeds.saturating_add(o.reseeds);
        self.corrections = self.corrections.saturating_add(o.corrections);
        self.dropped = self.dropped.saturating_add(o.dropped);
        self.pushed = self.pushed.saturating_add(o.pushed);
    }

    /// The mean divergence in metres; 0 with none counted.
    pub(crate) fn avg_m(&self) -> f32 {
        if self.n == 0 { 0.0 } else { self.sum_m / self.n as f32 }
    }
}

/// Is a pose at `at` (blocks) somewhere a player could have got to: finite and inside the world's
/// bounds with a margin. The Pose arm's own test, so a pose it would refuse never reaches the walk.
pub(crate) fn pose_inside(b: Bounds, at: [f32; 3]) -> bool {
    at.iter().all(|v| v.is_finite())
        && (at[0] as i32) > b.lo[0] - 64
        && (at[0] as i32) < b.hi[0] + 64
        && (at[2] as i32) > b.lo[2] - 64
        && (at[2] as i32) < b.hi[2] + 64
        && (at[1] as i32) > b.lo[1] - 64
        && (at[1] as i32) < b.hi[1] + 128
}

/// Is sequence number `a` at or before `b`, going round the `u32`'s end?
fn at_or_before(a: u32, b: u32) -> bool {
    b.wrapping_sub(a) as i32 >= 0
}

/// A plant's block cells by their offset from its root's block.
struct Shape {
    trunk: Vec<[i32; 3]>,
    /// the crown and cover cells, each with the share of speed it leaves (`Part::slow`)
    soft: HashMap<[i32; 3], f32>,
}

thread_local! {
    /// The shapes of the plants the world thread has met, by species, variant and turn: a plant's
    /// cells only move with its root, so one entry serves every plant and walk like it (a world has
    /// its own thread). There are only so many keys, so it is never emptied.
    static SHAPES: RefCell<HashMap<(u8, u64, u8), Arc<Shape>>> = RefCell::default();
}

/// The shape of `p`, grown once.
fn shape(p: &Placed) -> Arc<Shape> {
    SHAPES.with(|s| {
        let mut s = s.borrow_mut();
        let shape = s.entry((p.species as u8, p.variant, p.turn)).or_insert_with(|| {
            let origin = Placed { root: [0, 0, 0], ..*p };
            let (trunk, soft): (Vec<_>, Vec<_>) = plants::cells(&origin, &plants::grow(&origin)).into_iter().partition(|&(_, part)| part == Part::Trunk);
            Arc::new(Shape { trunk: trunk.into_iter().map(|(c, _)| c).collect(), soft: soft.into_iter().map(|(c, part)| (c, part.slow())).collect() })
        });
        shape.clone()
    })
}

/// What a `Moved` says: the command number, place, vertical speed, walking velocity and whether on
/// the ground.
type Told = (u32, [f32; 3], f32, [f32; 2], bool);

/// One player's simulated body and the commands waiting to move it.
#[derive(Debug)]
pub(crate) struct Walk {
    pub(crate) state: MoveState,
    /// the commands to step, each with its number, oldest first
    pub(crate) queue: VecDeque<(u32, MoveCmd)>,
    /// steps that may be taken now (see the module doc)
    pub(crate) bank: f32,
    /// seconds since the walk began (see [`ARRIVING_S`])
    age: f32,
    /// the number of the last command stepped (before the stream starts or after a break, the one before the stream's first)
    pub(crate) acked: u32,
    /// the last `Pose.at` the client sent, in blocks, kept whether or not the walk goes by it
    pub(crate) claimed: Option<[f32; 3]>,
    /// the poses not yet measured, each with the number of the newest command queued when it came, oldest first
    claims: VecDeque<(u32, [f32; 3])>,
    /// commands were dropped or the stream broke, the newest number lost: the first pose after it puts the body at the pose
    resync: Option<u32>,
    /// the stream has started: the first `Input` has come, so the walk is the commands' and not the pose's
    started: bool,
    /// the server owns the player's place (see [`owns`]): the pose never moves the body
    pub(crate) owned: bool,
    /// the height the feet last stood at, or were put at (what an edge's hold keeps them on)
    stood: f32,
    /// the stream broke since the last pose (what a "back to the start" follows)
    broke: bool,
    /// when the move check last looked at the body (world seconds); None since it was put somewhere
    pub(crate) checked: Option<f64>,
    /// when the last pose others can be shown came (`clock_s`), owned only
    pub(crate) shown: Option<f64>,
    /// that pose's tick: only a later one shows the player again
    shown_tick: Option<u64>,
    /// the newest command that had come when it did: that pose shows the player for those
    shown_to: Option<u32>,
    /// the push the client felt at each command waiting ([`vox_core::pose::Felt`]), oldest first
    felt: VecDeque<(u32, [i8; 2])>,
    /// the client says what it feels: its newest command that it has said it for
    felt_to: Option<u32>,
    /// fast ticks the queue's head has waited for what it felt
    felt_wait: u8,
    /// since when the commands queued have waited for such a pose
    waiting: Option<f64>,
    /// stepped or given a pose since the world last read where the player is (owned only)
    due: bool,
    /// the `Moved` last queued for the player
    told: Option<Told>,
    window: Window,
}

impl Walk {
    /// A body standing at `at` (feet, blocks) in a world of `scale`.
    pub(crate) fn new(at: [f32; 3], scale: Scale) -> Walk {
        Walk {
            state: MoveState { body: vox_core::body::Player::at(scale).body(at), vy: 0.0, move_v: [0.0; 2], grounded: true },
            queue: VecDeque::new(),
            bank: BANK_SLACK,
            age: 0.0,
            acked: 0,
            claimed: None,
            claims: VecDeque::new(),
            started: false,
            resync: None,
            owned: false,
            stood: at[1],
            broke: false,
            checked: None,
            shown: None,
            shown_tick: None,
            shown_to: None,
            felt: VecDeque::new(),
            felt_to: None,
            felt_wait: 0,
            waiting: None,
            due: false,
            told: None,
            window: Window::default(),
        }
    }

    /// The walk, with the server owning the player's place or not.
    pub(crate) fn owned_by_server(self, owned: bool) -> Walk {
        Walk { owned, ..self }
    }

    /// A blow knocks the body `knock` blocks along the ground: the speed that braking takes to
    /// nothing over that distance is added to the walking speed, so the next steps carry the body
    /// and `Moved` tells the client. The walking speed is then held to what carries
    /// [`KNOCK_MAX_M`], so neither a bad ability nor many blows at once fling the body. An upward
    /// part of `knock` is ignored: no blow lifts. An owned body is stepped only while its player's
    /// poses come, so one whose poses have stopped is not pushed until they come again (the speed is
    /// kept till then).
    pub(crate) fn push(&mut self, knock: [f32; 3], size: f32) {
        let far = knock[0].hypot(knock[2]);
        if !far.is_finite() || far <= 0.0 {
            return;
        }
        let rate = Tuning::default().decel * if self.state.grounded { 1.0 } else { AIR_FACTOR } / size;
        // braking a step at a time from `v` covers `v² / 2 rate - v / 2 STEP_HZ`; solved for `v`
        let lost = rate / STEP_HZ as f32;
        let speed_for = |blocks: f32| 0.5 * (lost + (lost * lost + 8.0 * rate * blocks).sqrt());
        let farthest = KNOCK_MAX_M / size;
        let v = speed_for(far.min(farthest));
        let [x, z] = [self.state.move_v[0] + knock[0] / far * v, self.state.move_v[1] + knock[2] / far * v];
        let k = (speed_for(farthest) / x.hypot(z)).min(1.0);
        self.state.move_v = [x * k, z * k];
    }

    /// The player was put at `at` by the server: the body stands there, still, and what waited is
    /// gone. The commands taken are counted as run, so the client drops them and the stream runs on.
    pub(crate) fn place(&mut self, at: [f32; 3]) {
        self.reseed(at);
        if let Some(&(newest, _)) = self.queue.back() {
            self.acked = newest;
        }
        self.queue.clear();
        self.felt.clear();
        self.shown_to = None;
        self.claims.clear();
        self.resync = None;
        self.broke = false;
        self.checked = None;
    }

    /// Takes a message's commands, numbered from `first`. One that does not run on from the last
    /// is a break: the queue is cleared and the stream starts again from `first`. A message that
    /// reaches back over what was sent and on past it has its new part queued. An empty one is nothing.
    pub(crate) fn feed(&mut self, first: u32, cmds: &[MoveCmd]) {
        if cmds.is_empty() {
            return;
        }
        if self.queue.is_empty() {
            self.waiting = None;
        }
        if !self.started {
            self.started = true;
            self.acked = first.wrapping_sub(1);
        }
        let expected = self.queue.back().map_or(self.acked, |&(n, _)| n).wrapping_add(1);
        // how far this message starts behind where it is due (0 or more), and how many it has past that
        let back = if at_or_before(first, expected) { expected.wrapping_sub(first) as usize } else { usize::MAX };
        let (first, cmds) = if back > 0 && back < cmds.len() { (expected, &cmds[back..]) } else { (first, cmds) };
        if first != expected {
            tracing::debug!("a move stream broke: {first} came where {expected} was due");
            self.queue.clear();
            self.felt.clear();
            // (no pose came with the new stream yet: an old one must not show commands numbered before it)
            self.shown_to = None;
            self.acked = first.wrapping_sub(1);
            self.claims.clear();
            // what the client took between is lost to the body; every pose from here on is after it
            self.resync = Some(self.acked);
            self.broke = true;
        }
        for (i, &cmd) in cmds.iter().enumerate() {
            // the oldest give way, so the stream stays whole and a client that is far behind
            // carries on from its newest
            if self.queue.len() >= QUEUE_MAX {
                self.drop_oldest();
            }
            self.queue.push_back((first.wrapping_add(i as u32), cmd));
        }
    }

    /// A pose with tick `tick` came at `now`: true, and the player is shown, when it is later than the
    /// last. The others order poses by the tick and never draw an old one as new.
    pub(crate) fn show(&mut self, tick: u64, now: f64) -> bool {
        if self.shown_tick.is_some_and(|t| tick <= t) {
            return false;
        }
        (self.shown_tick, self.shown) = (Some(tick), Some(now));
        self.shown_to = self.queue.back().map(|&(n, _)| n);
        true
    }

    /// Of `steps`, those the others can be shown at `now`: all while the last pose is fresh, else those
    /// that came with it. (A client at 2 or 3 frames a second sends a quarter of a second's commands
    /// at once, and they may still be waiting when their pose is [`SHOWN_WITHIN_S`] old.)
    fn showable(&self, steps: usize, now: f64) -> usize {
        if !self.owned || self.shown.is_some_and(|t| now - t <= SHOWN_WITHIN_S) {
            return steps;
        }
        let Some(to) = self.shown_to else { return 0 };
        self.queue.iter().take(steps).take_while(|&&(n, _)| at_or_before(n, to)).count()
    }

    /// Whether a pose shows the player for what waits now.
    fn is_shown(&self, now: f64) -> bool {
        self.shown.is_some_and(|t| now - t <= SHOWN_WITHIN_S) || self.queue.front().is_some_and(|&(n, _)| self.shown_to.is_some_and(|to| at_or_before(n, to)))
    }

    /// What the client felt at the commands it sent before this pose. Only of commands that wait here.
    pub(crate) fn feel(&mut self, felt: &vox_core::pose::Felt) {
        let Some(&(newest, _)) = self.queue.back() else { return };
        let from = self.felt.back().map_or(self.acked, |&(n, _)| n);
        for (n, push) in felt.each() {
            if !at_or_before(n, from) && at_or_before(n, newest) {
                self.felt.push_back((n, push));
                self.felt_to = Some(n);
            }
        }
        while self.felt.len() > QUEUE_MAX {
            self.felt.pop_front();
        }
    }

    /// How many waiting commands may be stepped: from a client that says what it feels, those it has
    /// said it for. The pose that says it follows its commands at once, so a command waits for it no
    /// longer than [`FELT_TICKS`]; after that, and for an older client, the push is worked out here.
    fn ready(&mut self) -> usize {
        let Some(to) = self.felt_to else { return self.queue.len() };
        let told = self.queue.iter().take_while(|&&(n, _)| at_or_before(n, to)).count();
        if told > 0 || self.queue.is_empty() {
            self.felt_wait = 0;
            return told;
        }
        self.felt_wait += 1;
        if self.felt_wait <= FELT_TICKS {
            return 0;
        }
        (self.felt_wait, self.felt_to) = (0, None);
        self.queue.len()
    }

    /// The push the client felt at command `n`, if it said.
    fn felt_at(&mut self, n: u32) -> Option<[i8; 2]> {
        while self.felt.front().is_some_and(|&(m, _)| m != n && at_or_before(m, n)) {
            self.felt.pop_front();
        }
        self.felt.pop_front_if(|&mut (m, _)| m == n).map(|(_, push)| push)
    }

    /// Drops the oldest waiting command, unstepped, and notes that the body will lack its step. The poses that stood after it are never measured:
    /// their number is never stepped, and `measure` passes them over. (The queue is never left empty
    /// by this, so the next number due is still the newest queued, whatever `acked` says.)
    fn drop_oldest(&mut self) {
        if let Some((n, _)) = self.queue.pop_front() {
            self.window.dropped = self.window.dropped.saturating_add(1);
            self.resync = Some(n);
        }
    }

    /// An owned player is not showing themself, so nothing is stepped. What has waited
    /// [`SHOWN_WITHIN_S`] for a pose is let go, so it is never stepped in a burst later: a break,
    /// with the numbers counted as run, so the stream runs on and `Moved` says where the body still
    /// stands. The body keeps its speeds and footing (a reset would give a jump in mid-air).
    fn hold(&mut self, now: f64) {
        let Some(&(newest, _)) = self.queue.back() else { return };
        if now - *self.waiting.get_or_insert(now) < SHOWN_WITHIN_S {
            return;
        }
        self.window.dropped = self.window.dropped.saturating_add(self.queue.len() as u32);
        self.acked = newest;
        self.queue.clear();
        self.felt.clear();
        self.shown_to = None;
        self.claims.clear();
        self.resync = Some(newest);
    }

    /// The client's pose `at` (blocks). Until commands come, the body stands where the pose says, so
    /// a player who is not sending commands is not measured against a body left behind; an owned body
    /// stays where the server has it.
    pub(crate) fn claim(&mut self, at: [f32; 3]) {
        if !at.iter().all(|v| v.is_finite()) {
            return;
        }
        self.due = true;
        if !self.started && !self.owned {
            self.state.body.pos = at;
        }
        self.claimed = Some(at);
        if self.started {
            if self.claims.len() >= CLAIMS_MAX {
                self.claims.pop_front();
            }
            self.claims.push_back((self.queue.back().map_or(self.acked, |&(n, _)| n), at));
        }
    }

    /// Earns `earn` steps, drops what waits beyond [`BACKLOG_MAX`] over what the bank allows, and
    /// gives the steps to take now.
    fn plan(&mut self, earn: f32) -> usize {
        let slack = if self.age < ARRIVING_S { BANK_MAX } else { BANK_SLACK };
        self.age += earn / STEP_HZ as f32;
        self.bank = (self.bank + earn).min(slack + earn);
        let allowed = self.bank.max(0.0) as usize;
        while self.queue.len() > allowed + BACKLOG_MAX {
            self.drop_oldest();
        }
        allowed.min(self.ready())
    }

    /// Starts the body again from `at`, standing.
    fn reseed(&mut self, at: [f32; 3]) {
        self.state = MoveState { body: Body { pos: at, ..self.state.body }, vy: 0.0, move_v: [0.0; 2], grounded: true };
        self.stood = at[1];
    }

    /// Measures the body against each pose whose command has just been stepped (or whose command is
    /// the last one stepped, for a pose that came with nothing waiting). Poses whose number has gone
    /// by without being stepped (dropped) are passed over. The first pose after a gap in the commands
    /// puts the body at the pose instead (keeping its speeds) and is not counted. An owned body is
    /// never moved: that pose is passed over, and a reseed is only counted. True if the body was
    /// moved to a pose, by that or a reseed, so what was gathered round it is stale.
    fn measure(&mut self, size: f32) -> bool {
        let mut moved = false;
        if !self.started {
            return moved;
        }
        while let Some(&(seq, claimed)) = self.claims.front() {
            if seq != self.acked {
                if at_or_before(seq, self.acked) {
                    self.claims.pop_front();
                    continue;
                }
                break;
            }
            self.claims.pop_front();
            if self.resync.is_some_and(|gap| !at_or_before(seq, gap)) {
                self.resync = None;
                if !self.owned {
                    self.state.body.pos = claimed;
                    moved = true;
                }
                continue;
            }
            let pos = self.state.body.pos;
            let m = (0..3).map(|i| (pos[i] - claimed[i]).powi(2)).sum::<f32>().sqrt() * size;
            if m > RESEED_M {
                if !self.owned {
                    self.reseed(claimed);
                    moved = true;
                }
                self.window.reseeds = self.window.reseeds.saturating_add(1);
            } else {
                self.window.fold(m);
                // shadow: put back where a client with authority on would have been corrected, so
                // one difference is counted once and does not grow (vox-1eg.22)
                if !self.owned && m >= CORRECT_M {
                    self.state.body.pos = claimed;
                    self.window.corrections = self.window.corrections.saturating_add(1);
                    moved = true;
                }
            }
        }
        moved
    }
}

/// The pose `at` of a player: the walk is made from it where there is none yet (a guest, whose
/// first place is its first pose), and kept up to date where there is.
pub(crate) fn claim(walk: &mut Option<Walk>, at: [f32; 3], scale: Scale, bounds: Bounds) {
    if !pose_inside(bounds, at) {
        return;
    }
    walk.get_or_insert_with(|| Walk::new(at, scale)).claim(at);
}

/// The blocks as the walk reads them: the world's, and past a planet tile's bounds the ground the
/// client is sent there (the borrowed chunks, or a neighbour's edit not yet made into one). Only
/// read: nothing is made or loaded for a step.
#[derive(Clone, Copy)]
struct Ground<'a> {
    world: &'a World,
    bounds: Bounds,
    borrowed: &'a HashMap<ChunkKey, Option<Chunk>>,
    neighbour_chunks: &'a HashMap<ChunkKey, Chunk>,
}

impl Ground<'_> {
    /// Is `c` beyond the bounds to a side?
    fn past(&self, c: [i32; 3]) -> bool {
        [0, 2].iter().any(|&i| c[i] < self.bounds.lo[i] || c[i] >= self.bounds.hi[i])
    }

    /// The block at `c`; None past the bounds where no ground is held yet (nothing, to the client too).
    fn known(&self, c: [i32; 3]) -> Option<u16> {
        if !self.past(c) {
            return Some(self.world.get(c));
        }
        let key = ChunkKey::of(c);
        match self.borrowed.get(&key) {
            Some(chunk) => Some(chunk.as_ref().map_or(0, |k| k.get(c))),
            None => self.neighbour_chunks.get(&key).map(|k| k.get(c)),
        }
    }

    fn get(&self, c: [i32; 3]) -> u16 {
        self.known(c).unwrap_or(0)
    }
}

/// What the walk reads of the world: the blocks and their shapes. (The cells props and trunks hold
/// near the body are [`Near`].)
struct Surroundings<'a> {
    ground: Ground<'a>,
    rules: &'a sim::Rules,
    shapes: &'a walk_blocks::WalkBlocks,
    floor: Option<i32>,
    /// held at a side edge for a waking tile: past the bounds, ground not held yet is solid below this
    held: Option<i32>,
    size: f32,
}

impl Surroundings<'_> {
    /// The boxes of a cell, as the client's `block_boxes` picks them: a solid block's shape (or a
    /// full cube), the endless floor, none for air, liquid and flame.
    fn block(&self, c: [i32; 3]) -> Option<&[Box16]> {
        let floored = self.floor.is_some_and(|f| c[1] < f);
        let Some(id) = self.ground.known(c) else {
            return (floored || self.held.is_some_and(|y| c[1] < y)).then_some(FULL_CUBE);
        };
        // (an id past the palette, from a neighbour whose own is longer, is solid, as on the client)
        if self.rules.floor_top(id).is_none() && self.shapes.knows(id) {
            return floored.then_some(FULL_CUBE);
        }
        Some(self.shapes.boxes(id, c, |n| self.ground.get(n)))
    }
}

/// A plant near the body whose crown and cover slow it: its root, the box its cells lie in, and
/// its shape.
struct Soft {
    root: [i32; 3],
    min: [i32; 3],
    max: [i32; 3],
    shape: Arc<Shape>,
}

/// The cells of colliding props and plant trunks inside the box a tick's steps can reach, and the
/// plants whose crowns and cover are in it.
#[derive(Default)]
struct Near {
    props: HashSet<[i32; 3]>,
    trunks: HashSet<[i32; 3]>,
    soft: Vec<Soft>,
}

impl Near {
    /// The share of speed cell `c` leaves, as the client's `PlantCells::slow_at`: where plants
    /// touch, the slowest counts.
    fn slow_at(&self, c: [i32; 3]) -> f32 {
        let holds = |p: &&Soft| (0..3).all(|i| p.min[i] <= c[i] && c[i] <= p.max[i]);
        let at = |p: &Soft| p.shape.soft.get(&std::array::from_fn(|i| c[i].saturating_sub(p.root[i]))).copied();
        self.soft.iter().filter(holds).filter_map(at).fold(1.0, f32::min)
    }
}

/// What stops a body, cell by cell: props, blocks and trunks. `inside` are the cells it overlaps
/// now, whose trunks are open to it.
fn boxes<'a>(sur: &'a Surroundings, near: &'a Near, inside: Vec<[i32; 3]>) -> impl Fn([i32; 3]) -> Option<&'a [Box16]> + 'a {
    move |c| {
        if near.props.contains(&c) {
            return Some(FULL_CUBE);
        }
        if let Some(b) = sur.block(c) {
            return Some(b);
        }
        (near.trunks.contains(&c) && !inside.contains(&c)).then_some(FULL_CUBE)
    }
}

impl WorldState {
    /// The colliding props' cells and the trunk cells in `lo..=hi` (blocks), and the plants with a
    /// crown or cover to meet there, each found from the props' columns and the plants' boxes rather
    /// than by asking cell by cell.
    fn near_cells(&mut self, lo: [i32; 3], hi: [i32; 3]) -> Near {
        let inside = |c: &[i32; 3]| (0..3).all(|i| lo[i] <= c[i] && c[i] <= hi[i]);
        let mut near = Near::default();
        // props: one look at each column the box spans, a column being 16 blocks across
        let mut ids: HashSet<EntityId> = HashSet::new();
        let mut x = lo[0];
        loop {
            let mut z = lo[2];
            loop {
                ids.extend(self.props.around([x, lo[1], z]));
                if z >= hi[2] {
                    break;
                }
                z = z.saturating_add(16).min(hi[2]);
            }
            if x >= hi[0] {
                break;
            }
            x = x.saturating_add(16).min(hi[0]);
        }
        for id in ids {
            if let Some((_, Component::Prop(q))) = self.entities.map.get(&id) {
                near.props.extend(self.props.colliding_cells(q).into_iter().filter(inside));
            }
        }
        // plants: those rooted in the 4 m cells round the box (a plant reaches 31 blocks from its root),
        // read only where their own box meets this one
        let skips = self.rules.root_skips();
        let reach = 1 + 31 / CELL + 1;
        let (cx, cz) = ((lo[0].div_euclid(CELL), hi[0].div_euclid(CELL)), (lo[2].div_euclid(CELL), hi[2].div_euclid(CELL)));
        for px in cx.0 - reach..=cx.1 + reach {
            for pz in cz.0 - reach..=cz.1 + reach {
                let Some(p) = self.flora.at_cell([px, pz], &self.world, &self.cfg.palette, &skips) else { continue };
                if (0..3).any(|i| p.max[i] < lo[i] || p.min[i] > hi[i]) {
                    continue;
                }
                let (root, shape) = (p.placed.root, shape(&p.placed));
                near.trunks.extend(shape.trunk.iter().map(|o| std::array::from_fn(|i| root[i].saturating_add(o[i]))).filter(inside));
                // a burnt plant keeps its trunk only, as the client draws it (`PlantChar` on the ground under its root)
                if !shape.soft.is_empty() && self.world.state(p.anchor, Kind::PlantChar) == 0 {
                    near.soft.push(Soft { root, min: p.min, max: p.max, shape });
                }
            }
        }
        near
    }

    /// One fast tick's share of the walks (`fast_step`): the banks earn `dt` seconds of steps, and a
    /// player with commands waiting, or a pose not yet measured, is stepped and measured.
    pub(super) fn walk_step(&mut self, dt: f32) {
        let earn = dt.clamp(0.0, fast::FAST_DT_MAX) * STEP_HZ as f32;
        let mut work: Vec<(u64, usize)> = Vec::new();
        let clock = self.clock_s();
        for (&conn, p) in self.players.iter_mut() {
            let Some(w) = p.walk.as_mut() else { continue };
            // the bank earns even when nothing waits; a pose whose command is already stepped is measured at once
            let steps = w.plan(earn);
            w.measure(self.cfg.block_size);
            // a player others cannot be shown is not moved
            if w.owned && !w.is_shown(clock) {
                w.hold(clock);
                continue;
            }
            let steps = w.showable(steps, clock);
            w.waiting = None;
            if steps > 0 {
                work.push((conn, steps));
            }
        }
        if work.is_empty() {
            return;
        }
        let scale = self.cfg.scale();
        let size = self.cfg.block_size;
        let falling = Falling::from_settings(&self.applied);
        let fly_ok = !self.damage_here();
        let floor = self.endless_floor();
        let tuning = Tuning::default();
        let (now, spawn) = (self.started.elapsed().as_secs_f64(), self.spawn);
        // owned bodies the move check would not pay for, to be told once the players are free
        let mut undone = Vec::new();
        // the bodies a player is pushed off: the other players where their poses say, and the agents
        // where the client that sends these commands saw them, not where they are now: a player's
        // newest pose is a flush and the wire old, and an agent is drawn behind that again
        // (vox-1eg.18)
        let seen = clock - PLAYER_LAG_S;
        let mut bodies: Vec<(u32, [f32; 3])> =
            self.players.values().filter(|o| !o.witness && !o.dead).filter_map(|o| Some((o.id, o.history.at(seen).or(o.at)?))).collect();
        bodies.extend(self.agents.agents.views().map(|a| {
            let seen = self.agent_history.get(&a.id.0).and_then(|r| r.at(clock - AGENT_LAG_S));
            (push_id(a.id.0), seen.unwrap_or(a.at))
        }));
        // where everybody was lately, only when a client says it was pushed
        let mut trails: Vec<(u32, [f32; 3])> = Vec::new();
        if self.players.values().any(|p| p.walk.as_ref().is_some_and(|w| w.felt.iter().any(|&(_, q)| q != [0, 0]))) {
            let since = clock - FELT_WITHIN_S;
            for o in self.players.values().filter(|o| !o.witness && !o.dead) {
                trails.extend(o.history.since(since).chain(o.at).map(|at| (o.id, at)));
            }
            for a in self.agents.agents.views() {
                let id = push_id(a.id.0);
                let kept = self.agent_history.get(&a.id.0).into_iter().flat_map(|r| r.since(since));
                trails.extend(kept.chain([a.at]).map(|at| (id, at)));
            }
        }
        for (conn, steps) in work {
            let Some(p) = self.players.get_mut(&conn) else { continue };
            let (Some(mut walk), id) = (p.walk.take(), p.id) else { continue };
            // the box the body can reach in these steps: its speed any way (a knocked body's is past a
            // run's), plus the push and a margin
            let knocked = walk.state.move_v[0].hypot(walk.state.move_v[1]) * size;
            let per_step_h = (tuning.fly.max(tuning.run).max(knocked) + PUSH_MAX_M) / size / STEP_HZ as f32;
            let per_step_v = (tuning.fly_up.max(falling.terminal).max(falling.max_fall) / size + walk.state.vy.abs()) / STEP_HZ as f32;
            let (rh, rv) = (walk.state.body.half + steps as f32 * per_step_h, steps as f32 * per_step_v);
            let b = walk.state.body;
            // the position and reach are floats from the network's poses: the casts saturate, so the sums must too
            let lo = [(b.pos[0] - rh).floor() as i32, (b.pos[1] - rv).floor() as i32, (b.pos[2] - rh).floor() as i32].map(|v| v.saturating_sub(REACH_MARGIN));
            let hi = [(b.pos[0] + rh).floor() as i32, (b.pos[1] + b.height + rv).floor() as i32, (b.pos[2] + rh).floor() as i32].map(|v| v.saturating_add(REACH_MARGIN));
            // (and what a body lifted out of a floor built through it can reach, `pop_out`)
            let near = self.near_cells(lo, [hi[0], hi[1].saturating_add(b.height.ceil() as i32 + 1), hi[2]]);
            let others: Vec<(u32, [f32; 3])> = bodies.iter().copied().filter(|&(i, _)| i != id).collect();
            // (only the places the body can come near in these steps: in a crowd the rest are most of them)
            let by = rh + scale.blocks(PUSH_REACH_M);
            let trails: Vec<(u32, [f32; 3])> = trails.iter().copied().filter(|&(i, o)| i != id && (o[0] - b.pos[0]).abs() <= by && (o[2] - b.pos[2]).abs() <= by).collect();
            let ground_blocks = Ground { world: &self.world, bounds: self.cfg.bounds, borrowed: &self.borrowed, neighbour_chunks: &self.neighbour_chunks };
            // the biome round the body, read as the client reads it (the block under the feet names
            // the ground); the column is worked out again only when the body changes cell
            let (flora, palette) = (&mut self.flora, &self.cfg.palette);
            let mut last: Option<([i32; 3], biome::Rules)> = None;
            let mut biome_at = |pos: [f32; 3]| {
                let cell = pos.map(|v| v.floor() as i32);
                if let Some((_, rules)) = last.filter(|&(c, _)| c == cell) {
                    return rules;
                }
                let under = ground_blocks.get([cell[0], cell[1].saturating_sub(1), cell[2]]);
                let ground = (under != 0).then(|| palette.get(usize::from(under) - 1).map_or("?", |s| s.as_str()));
                let rules = flora.rules_at(cell, ground);
                last = Some((cell, rules));
                rules
            };
            // waiting at a side edge for the next tile: don't let the body fall where this world
            // holds no ground to stand on (owned only: in shadow the client's own body is the truth)
            let held = walk.owned.then(|| self.held.iter().find(|h| h.conn == conn && h.door != "edge:down" && h.door.starts_with("edge:")));
            // the floor is where they last stood, not where they asked from: asking again at the top of
            // a jump must not raise it. (A landing rests a hair off its floor, hence the margin.)
            let held = held.flatten().map(|_| (walk.stood + 0.01).floor() as i32);
            let sur = Surroundings { ground: ground_blocks, rules: &self.rules, shapes: &self.walk_blocks, floor, held, size };
            walk.advance(steps, id, &sur, &near, &others, &trails, &mut biome_at, falling, fly_ok, scale);
            // held where a pose is still taken (`pose_inside`): past it every pose would be dropped, and
            // a body nobody shows is never stepped, so it could not walk back. (Not from below: the fall
            // to Limbo.)
            if walk.owned {
                let Bounds { lo, hi } = self.cfg.bounds;
                let pos = &mut walk.state.body.pos;
                for i in [0, 2] {
                    pos[i] = pos[i].clamp(lo[i] as f32 - 63.0, hi[i] as f32 + 63.0);
                }
                pos[1] = pos[1].min(hi[1] as f32 + 127.0);
            }
            // held at the bottom for a waking world below, as the client holds itself (`hold_for_answer`):
            // a body left to fall would be far past the sill, and the hold given up
            if walk.owned && self.held.iter().any(|h| h.conn == conn && h.door == "edge:down") {
                let lowest = self.cfg.bounds.lo[1] as f32 + 1.0;
                walk.state.body.pos[1] = walk.state.body.pos[1].max(lowest);
            }
            if let Some(p) = self.players.get_mut(&conn) {
                if walk.owned {
                    walk.due = true;
                    let at = walk.state.body.pos;
                    p.at = Some(at);
                    let since = *walk.checked.get_or_insert(now);
                    if now - since >= SANITY_EVERY_S {
                        walk.checked = Some(now);
                        p.moves.set_falling(falling);
                        if let Err(back) = p.moves.check(at, now, size, spawn) {
                            tracing::debug!("{}'s simulated body moved farther than a player can: put back", p.name);
                            walk.place(back);
                            p.at = Some(back);
                            // no rewind across the server's own move (`correct` clears it too, but may be too soon to send)
                            p.history.clear();
                            if now - p.corrected_at >= 0.5 {
                                p.corrected_at = now;
                                undone.push((conn, back));
                            }
                        }
                    }
                }
                p.walk = Some(walk);
            }
        }
        for (conn, back) in undone {
            self.correct(conn, back);
        }
    }

    /// What the world reads from where a player is, all in one place: their velocity, a fall, the
    /// objective, the waypoints, quest places and the flight laws. `at` is the pose's place, or for
    /// a player the server owns the simulated body's (`owned_reads`). `now` is seconds since the
    /// world started.
    pub(super) fn here(&mut self, conn: u64, at: [f32; 3], now: f64) {
        // the velocity from a baseline place at least VELOCITY_MIN_DT old (`check_prepare` reads it);
        // the baseline stays until then. A jump farther than the fastest plausible speed over
        // PREPARE_SECS is a teleport (a correction, a doorway), not a velocity: the baseline moves to
        // it and the velocity is zero.
        let fastest = self.fastest_speed();
        let Some(p) = self.players.get_mut(&conn) else { return };
        match p.last_pose {
            Some((_, t)) if now - t < VELOCITY_MIN_DT => {}
            Some((from, t)) => {
                let dt = (now - t) as f32;
                let jump = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                p.velocity = if jump > fastest * PREPARE_SECS { [0.0; 3] } else { std::array::from_fn(|i| (at[i] - from[i]) / dt) };
                p.last_pose = Some((at, now));
            }
            None => {
                p.velocity = [0.0; 3];
                p.last_pose = Some((at, now));
            }
        }
        p.at = Some(at);
        let witness = p.witness;
        // a fall onto a floor hurts (health.md section c): the drop from the highest point since the
        // last floor, read from the server's blocks under the feet, never from the pose's own flags.
        // Only a player with health keeps a fall (not a witness, not in a world with damage off). The
        // moves check is not what this reads, so `--trust-moves` falls are counted too (section h).
        let fell_by = if p.health.is_some() { p.fall.step(at[1], ground_under(&self.world, &self.rules, &mut self.flora, &self.cfg.palette, at), self.cfg.block_size) } else { 0 };
        if !witness && !self.reached && self.objective.as_ref().is_some_and(|o| o.holds(at)) {
            self.reach(None);
        }
        // after the pose is kept and shown: a fatal fall sends them to Limbo or the spawn (health.md d)
        if fell_by > 0 {
            self.hurt(conn, fell_by);
        }
        self.find_waypoints(conn, at, now);
        self.quest_reach(conn, at, now);
        self.laws_flight(conn, at, now);
    }

    /// [`Self::here`] for each owned player whose body was stepped, or who sent a pose, since last
    /// time: the fast tick's, so one who sends commands and no pose is read all the same.
    pub(super) fn owned_reads(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let due: Vec<(u64, [f32; 3])> = self
            .players
            .iter_mut()
            .filter_map(|(&conn, p)| {
                let w = p.walk.as_mut()?;
                (w.owned && std::mem::take(&mut w.due)).then_some((conn, p.at?))
            })
            .collect();
        for (conn, at) in due {
            // the fall to Limbo, read from the server's body as the Pose arm reads it from a pose
            let out = self.fallen_out(at[1]);
            let Some(p) = self.players.get_mut(&conn) else { continue };
            if !out {
                p.fell = false;
                self.here(conn, at, now);
            } else if !std::mem::replace(&mut p.fell, true) {
                let (account, tx) = (p.account, p.tx.clone());
                self.to_limbo(conn, account, &tx);
            }
        }
    }

    /// Whether height `y` is 64 blocks under the floor of a world with a Limbo to fall to (a Limbo
    /// itself has no fall to take).
    pub(super) fn fallen_out(&self, y: f32) -> bool {
        y < (self.cfg.bounds.lo[1] - 64) as f32 && self.cfg.limbo.is_some() && !is_limbo(&self.applied)
    }

    /// Tells what the tick settled about owned players: the place in the pose sent on (metres), and
    /// to the player `Moved`, when it changed.
    pub(super) fn owned_tell(&mut self) {
        let size = self.cfg.block_size;
        let mut gone = Vec::new();
        for (&conn, p) in self.players.iter_mut() {
            let Some(w) = p.walk.as_mut().filter(|w| w.owned) else { continue };
            if let Some(at) = p.at {
                // (nothing to write into before their first pose)
                wire::set_pose_blob_at(&mut p.blob, at.map(|v| v * size));
            }
            if !w.started {
                continue;
            }
            let MoveState { body, vy, move_v, grounded } = w.state;
            let state = (w.acked, body.pos, vy, move_v, grounded);
            if w.told != Some(state) {
                let moved = wire::encode(&ToClient::Moved { seq: w.acked, at: body.pos, vy, move_v, grounded });
                // not `send_to`, which counts a droppable message lost to a full queue as sent. This one
                // goes only when the state changes, so a body that stopped right after such a loss would
                // never be told: what was not queued stays untold, and is tried again next tick.
                match p.tx.try_send(Message::Binary(moved.into())) {
                    Ok(()) => w.told = Some(state),
                    Err(mpsc::error::TrySendError::Full(_)) => {}
                    Err(mpsc::error::TrySendError::Closed(_)) => gone.push(conn),
                }
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// A player's pose at `claimed`: at the spawn right after a break in their commands it is
    /// the client's "back to the start" (it fell out of the world, say), and they are put there, the
    /// one place their own word moves them to (the move check always lets them reach it).
    pub(super) fn back_to_start(&mut self, conn: u64, claimed: [f32; 3], now: f64) {
        let (spawn, radius) = (self.spawn, self.blocks(SPAWN_RADIUS_M));
        let near = |a: [f32; 3]| (0..3).map(|i| (a[i] - spawn[i]).powi(2)).sum::<f32>().sqrt() <= radius;
        let Some(p) = self.players.get_mut(&conn) else { return };
        let Some(w) = p.walk.as_mut() else { return };
        // (a body already there needs no moving: a `Correct` to the spawn leaves the same trace)
        if !std::mem::take(&mut w.broke) || p.dead || !near(claimed) || near(w.state.body.pos) {
            return;
        }
        // the commands queued came after the break, so from the spawn: they stay
        w.reseed(spawn);
        w.claims.clear();
        w.resync = None;
        w.checked = None;
        // shadow: only the body follows, so the steps after it are compared from the same rest
        if !w.owned {
            return;
        }
        p.history.clear();
        p.moves.start(spawn, now);
        p.last_pose = None;
        p.velocity = [0.0; 3];
        // read there as the pose's path reads that pose: the fall in progress is kept, so the drop
        // from its highest point to the spawn hurts the same
        self.here(conn, spawn, now);
    }

    /// The divergence figures of every player's walk since the last call, which start again (the stats'
    /// window). A player who left in the window takes theirs with them.
    pub(super) fn walk_window(&mut self) -> Window {
        let mut all = Window::default();
        for p in self.players.values_mut() {
            if let Some(w) = p.walk.as_mut() {
                all.merge(std::mem::take(&mut w.window));
            }
        }
        all
    }
}

impl Walk {
    /// Steps the queue as far as the bank allows (what `plan` gave), measuring the body against the
    /// pose as its command is stepped. `others` are the other bodies a player is pushed off,
    /// and `trails` every body's places of late, which a push the client felt is judged by.
    #[allow(clippy::too_many_arguments)]
    fn advance(&mut self, steps: usize, me: u32, sur: &Surroundings, near: &Near, others: &[(u32, [f32; 3])], trails: &[(u32, [f32; 3])], biome_at: &mut dyn FnMut([f32; 3]) -> biome::Rules, falling: Falling, fly_ok: bool, scale: Scale) {
        self.bank -= steps as f32;
        let sinks = |c: [i32; 3]| sur.rules.water_level(sur.ground.get(c)).is_some_and(|l| l >= SINK_LEVEL);
        let mut env = MoveEnv { falling, biome_gravity: 1.0, speed_factor: 1.0, slow: 1.0, in_water: false, push: [0.0; 2], tuning: Tuning::default(), size: sur.size };
        // a floor, row or stamp built through the body would hold it fast: lift it onto what was
        // built, as the client does (not while flying)
        if self.queue.front().is_some_and(|(_, c)| !fly_ok || c.flags & MoveCmd::FLY == 0) {
            let mut body = self.state.body;
            let max_up = vox_core::body::Player::at(scale).height + 1.0;
            if body.pop_out(boxes(sur, near, body.overlapped()), max_up) {
                self.state.body = body;
                self.state.vy = self.state.vy.max(0.0);
            }
        }
        for done in 0..steps {
            let Some((n, mut cmd)) = self.queue.pop_front() else { break };
            // flight is the client's to ask only where the world lets players fly
            if !fly_ok {
                cmd.flags &= !(MoveCmd::FLY | MoveCmd::UP | MoveCmd::DOWN);
            }
            self.acked = n;
            // a trunk the body starts inside can be walked out of, as on the client
            let boxes = boxes(sur, near, self.state.body.overlapped());
            // read before each step, where the client reads them (`Walk::env`): the biome, water,
            // the push from the others, and the crown or cover (`step` leaves flight unslowed)
            let pos = self.state.body.pos;
            let rules = biome_at(pos);
            (env.biome_gravity, env.speed_factor) = (rules.gravity, rules.speed);
            let feet = pos.map(|v| v.floor() as i32);
            env.in_water = sinks([feet[0], feet[1].saturating_add(1), feet[2]]) || sinks(feet);
            // the push is what the client says it felt, if somebody was where they could have given it a
            // moment ago; `push_of` holds it to what the shared rule could give. (A client may say it
            // felt none: then its body is not nudged aside, which moves nobody.)
            let felt = self.felt_at(n).map(|q| push_of(q, scale));
            env.push = match felt {
                _ if cmd.flags & MoveCmd::FLY != 0 => [0.0; 2],
                Some([0.0, 0.0]) => [0.0; 2],
                Some(v) if trails.iter().any(|&(_, o)| may_push(pos, o, v, scale)) => {
                    self.window.pushed = self.window.pushed.saturating_add(1);
                    v
                }
                Some(_) => [0.0; 2],
                None => push_from_others(pos, me, others, scale),
            };
            env.slow = self.state.body.slow(|c| near.slow_at(c));
            step(&mut self.state, cmd, &env, boxes);
            if self.state.grounded {
                self.stood = self.state.body.pos[1];
            }
            // the body moved to a pose: what was gathered round it is stale, so the rest wait for the next tick
            if self.measure(sur.size) {
                self.bank += (steps - done - 1) as f32;
                break;
            }
        }
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    /// A kept shape moved to a plant's root is that plant's own cells, whatever its turn and root.
    #[test]
    fn walk_shadow_a_kept_shape_is_the_plants_cells_at_any_root_and_turn() {
        for turn in 0..4u8 {
            for root in [[5, 20, -7], [-130, 3, 44]] {
                let p = Placed { cell: [0, 0], species: vox_art::grow::Species::ALL[0], root, variant: 1, turn };
                let kept = shape(&p);
                let at = |c: &[i32; 3]| [c[0] + root[0], c[1] + root[1], c[2] + root[2]];
                let own = plants::cells(&p, &plants::grow(&p));
                assert_eq!(kept.trunk.len() + kept.soft.len(), own.len());
                assert!(kept.trunk.iter().all(|c| own.get(&at(c)) == Some(&Part::Trunk)), "turn {turn} at {root:?}");
                assert!(kept.soft.iter().all(|(c, slow)| own.get(&at(c)).is_some_and(|part| part.slow() == *slow)), "turn {turn} at {root:?}");
            }
        }
    }
}
