//! The server's walk, run in shadow mode (M1 A11): each player's body is stepped from the move
//! commands they send (`ToServer::Input`) with the shared step in `vox_core::movement`, and how far
//! it ends up from the client's own `Pose.at` is counted. Nothing here is enforced: `p.at` still
//! comes from the pose, no `ToClient::Moved` is sent, and a player whose commands never come (an
//! older client) is not simulated at all. The number it makes, `walk_diverge_max_m` and
//! `walk_diverge_avg_m` in the stats, is what the step to a server-owned position (A13) is judged by.
//!
//! The commands are spent against the server's own clock, never faster than real time: a bank
//! earns [`STEP_HZ`] steps a second (read from the fast tick's step) plus [`BANK_SLACK`] of slack,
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
//! stands after. A pose whose command was dropped is not measured. A body more than [`RESEED_M`]
//! from its pose is a teleport (a goto under `--trust-moves`, a doorway): the walk starts again
//! from the pose and is counted as a reseed. So `walk_diverge_max_m` never shows more than
//! [`RESEED_M`]; read `walk_reseeds` with it (a real disagreement, a stair taken for a cube, shows
//! up there). After commands were dropped or the stream broke, the body has missed steps the
//! client took, so the first pose after the gap puts the body at the pose (keeping its speeds) and
//! is not measured; otherwise that offset would be counted as disagreement.
//!
//! Known gaps between this walk and the client's, so a divergence is read with them in mind:
//! - A resync or a reseed moves the body to the client's pose unchecked: right in shadow mode, a
//!   bypass once enforced. A13 must check such a target with `moves` (or refuse it) first.
//! - Shapes beyond cubes. A block's box is a full cube or, where the rules give a floor lower than
//!   a block (`sim::Rules::floor_top`), a bottom slab of that height. A stair, a fence, a top slab
//!   or a connecting block is a cube or a bottom slab here, where the client reads its real shape.
//! - Biome speed and gravity are read as the client reads them (`WorldClient::biome_rules`), by
//!   `Flora::rules_at` for the cell the body stands in at the start of a tick's steps (the client
//!   reads it once a frame).
//! - The slow of a crown or cover is the client's (`PlantCells::slow_at`, `Part::slow`): the least
//!   over the cells the body overlaps, none from a burnt plant's crown or cover. It is read before
//!   each step, where the client reads it once a frame, so the two can differ for a step or so at a
//!   plant's edge when a frame holds more than one. The client has the cells of the plants it has
//!   built (a few a frame) and sees a burn or a regrowth some frames after the server.
//!   A13's tolerance must cover both.
//! - Tuning. The server uses `Tuning::default()`; a native client reads `VOX_FEEL_*` (`client::feel`),
//!   and the two agree only at the defaults. Edit mode's own flying speed is not modelled either.
//! - Flight is honoured where the world has no damage. The client also allows it in edit mode, which
//!   the server does not know, and forbids it in a Limbo whose settings say `"damage": true`, where the
//!   server allows it (`damage_here` excepts Limbo); A13 should settle which is right.
//! - The client lifts a body out of a floor built through it (`Body::pop_out`); the server's does not.
//! - The other bodies are the other players' last poses and the agents' places, as the client draws
//!   them; a pose is older than the body it stands for, so the push can differ a little.
//!
//! Cost, per fast tick and per player with commands waiting: the bank and queue work is a few
//! operations; the colliding props near the body are read once (from the props' columns, not cell
//! by cell) and so are the plants whose boxes the body's reach touches (their trunk cells, and a
//! note of each for its crown and cover); a step then probes two small sets, and the cells the body
//! overlaps in each plant whose box holds them. The biome's rules are looked up once: on a planet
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
use vox_core::moves::Falling;
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, PUSH_MAX_M, STEP_HZ, Tuning, push_from_others, push_id, step};
use vox_core::plants::{self, Part, Placed};
use vox_core::shape::Box16;

/// The most commands that wait to be stepped; past it the oldest are dropped to make room.
pub(crate) const QUEUE_MAX: usize = 120;
/// Steps the bank holds over what the wall clock has earned since the last fast tick, for a message
/// that comes a little late.
pub(crate) const BANK_SLACK: f32 = 6.0;
/// Steps that may wait beyond what the bank allows this tick; the oldest past it are dropped.
pub(crate) const BACKLOG_MAX: usize = 12;
/// A simulated body farther than this from the pose's place (metres) is a teleport (a goto under
/// `--trust-moves`, a doorway): the walk starts again from the pose.
pub(crate) const RESEED_M: f32 = 3.0;
/// Water of this level (eighths) or more holds a fall to a sinking pace, as on the client.
const SINK_LEVEL: u8 = 4;
/// Blocks added all round the reach of a tick's steps when the cells to probe are gathered.
const REACH_MARGIN: i32 = 3;
/// Poses kept to be measured when the step of their command comes.
const CLAIMS_MAX: usize = 64;

const FULL: &[Box16] = &[Box16::FULL];

/// A bottom slab of each height from 1 to 16 sixteenths (the last is a full cube), so a floor's
/// boxes can be handed out as `'static` slices.
const fn slabs() -> [[Box16; 1]; 17] {
    let mut out = [[Box16::FULL]; 17];
    let mut top = 1;
    while top < 16 {
        out[top] = [Box16::new([0, 0, 0], [16, top as u8, 16])];
        top += 1;
    }
    out
}
static SLABS: [[Box16; 1]; 17] = slabs();

/// The divergence figures of a window, in metres, as the stats publish them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Window {
    pub(crate) max_m: f32,
    sum_m: f32,
    /// how many poses were measured
    pub(crate) n: u32,
    /// walks that started again from the pose (see [`RESEED_M`])
    pub(crate) reseeds: u32,
    /// commands dropped for waiting too long
    pub(crate) dropped: u32,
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
        self.dropped = self.dropped.saturating_add(o.dropped);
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

/// One player's simulated body and the commands waiting to move it.
#[derive(Debug)]
pub(crate) struct Walk {
    pub(crate) state: MoveState,
    /// the commands to step, each with its number, oldest first
    pub(crate) queue: VecDeque<(u32, MoveCmd)>,
    /// steps that may be taken now (see the module doc)
    pub(crate) bank: f32,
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
    window: Window,
}

impl Walk {
    /// A body standing at `at` (feet, blocks) in a world of `scale`.
    pub(crate) fn new(at: [f32; 3], scale: Scale) -> Walk {
        Walk {
            state: MoveState { body: vox_core::body::Player::at(scale).body(at), vy: 0.0, move_v: [0.0; 2], grounded: true },
            queue: VecDeque::new(),
            bank: BANK_SLACK,
            acked: 0,
            claimed: None,
            claims: VecDeque::new(),
            started: false,
            resync: None,
            window: Window::default(),
        }
    }

    /// Takes a message's commands, numbered from `first`. One that does not run on from the last
    /// is a break: the queue is cleared and the stream starts again from `first`. A message that
    /// reaches back over what was sent and on past it has its new part queued. An empty one is nothing.
    pub(crate) fn feed(&mut self, first: u32, cmds: &[MoveCmd]) {
        if cmds.is_empty() {
            return;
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
            self.acked = first.wrapping_sub(1);
            self.claims.clear();
            // what the client took between is lost to the body; every pose from here on is after it
            self.resync = Some(self.acked);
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

    /// Drops the oldest waiting command, unstepped, and notes that the body will lack its step. The poses that stood after it are never measured:
    /// their number is never stepped, and `measure` passes them over. (The queue is never left empty
    /// by this, so the next number due is still the newest queued, whatever `acked` says.)
    fn drop_oldest(&mut self) {
        if let Some((n, _)) = self.queue.pop_front() {
            self.window.dropped = self.window.dropped.saturating_add(1);
            self.resync = Some(n);
        }
    }

    /// The client's pose `at` (blocks). Until commands come, the body stands where the pose says, so
    /// a player who is not sending commands is not measured against a body left behind.
    pub(crate) fn claim(&mut self, at: [f32; 3]) {
        if !at.iter().all(|v| v.is_finite()) {
            return;
        }
        if !self.started {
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
        self.bank = (self.bank + earn).min(BANK_SLACK + earn);
        let allowed = self.bank.max(0.0) as usize;
        while self.queue.len() > allowed + BACKLOG_MAX {
            self.drop_oldest();
        }
        allowed.min(self.queue.len())
    }

    /// Starts the body again from `at`, standing.
    fn reseed(&mut self, at: [f32; 3]) {
        self.state = MoveState { body: Body { pos: at, ..self.state.body }, vy: 0.0, move_v: [0.0; 2], grounded: true };
    }

    /// Measures the body against each pose whose command has just been stepped (or whose command is
    /// the last one stepped, for a pose that came with nothing waiting). Poses whose number has gone
    /// by without being stepped (dropped) are passed over. The first pose after a gap in the commands
    /// puts the body at the pose instead (keeping its speeds) and is not counted. True if the body
    /// was moved to a pose, by that or a reseed, so what was gathered round it is stale.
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
                self.state.body.pos = claimed;
                moved = true;
                continue;
            }
            let pos = self.state.body.pos;
            let m = (0..3).map(|i| (pos[i] - claimed[i]).powi(2)).sum::<f32>().sqrt() * size;
            if m > RESEED_M {
                self.reseed(claimed);
                self.window.reseeds = self.window.reseeds.saturating_add(1);
                moved = true;
            } else {
                self.window.fold(m);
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

/// What the walk reads of the world: the blocks, and the cells props and trunks hold near the body.
struct Surroundings<'a> {
    world: &'a World,
    rules: &'a sim::Rules,
    floor: Option<i32>,
    size: f32,
    /// the biome's speed and gravity where the body stands
    biome: biome::Rules,
}

impl Surroundings<'_> {
    /// The boxes of a block: the endless floor and solid blocks as cubes, a lower floor (a slab) as
    /// a bottom slab, air, liquid and flame as none.
    fn block(&self, c: [i32; 3]) -> Option<&'static [Box16]> {
        if self.floor.is_some_and(|f| c[1] < f) {
            return Some(FULL);
        }
        self.rules.floor_top(self.world.get(c)).map(|top| &SLABS[usize::from(top.min(16))][..])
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
        let mut work: Vec<u64> = Vec::new();
        for (&conn, p) in self.players.iter_mut() {
            let Some(w) = p.walk.as_mut() else { continue };
            // the bank earns even when nothing waits; a pose whose command is already stepped is measured at once
            let steps = w.plan(earn);
            w.measure(self.cfg.block_size);
            if steps > 0 {
                work.push(conn);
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
        // the bodies a player is pushed off: the other players where their poses say, and the agents
        let mut bodies: Vec<(u32, [f32; 3])> = self.players.values().filter(|o| !o.witness).filter_map(|o| o.at.map(|a| (o.id, a))).collect();
        bodies.extend(self.agents.agents.views().map(|a| (push_id(a.id.0), a.at)));
        for conn in work {
            let Some(p) = self.players.get_mut(&conn) else { continue };
            let (Some(mut walk), id) = (p.walk.take(), p.id) else { continue };
            let steps = walk.bank.max(0.0) as usize;
            let steps = steps.min(walk.queue.len());
            // the box the body can reach in these steps: its speed any way, plus the push and a margin
            let per_step_h = (tuning.fly.max(tuning.run) + PUSH_MAX_M) / size / STEP_HZ as f32;
            let per_step_v = (tuning.fly_up.max(falling.terminal).max(falling.max_fall) / size + walk.state.vy.abs()) / STEP_HZ as f32;
            let (rh, rv) = (walk.state.body.half + steps as f32 * per_step_h, steps as f32 * per_step_v);
            let b = walk.state.body;
            // the position and reach are floats from the network's poses: the casts saturate, so the sums must too
            let lo = [(b.pos[0] - rh).floor() as i32, (b.pos[1] - rv).floor() as i32, (b.pos[2] - rh).floor() as i32].map(|v| v.saturating_sub(REACH_MARGIN));
            let hi = [(b.pos[0] + rh).floor() as i32, (b.pos[1] + b.height + rv).floor() as i32, (b.pos[2] + rh).floor() as i32].map(|v| v.saturating_add(REACH_MARGIN));
            let near = self.near_cells(lo, hi);
            let others: Vec<(u32, [f32; 3])> = bodies.iter().copied().filter(|&(i, _)| i != id).collect();
            // the biome round the body, read as the client reads it: the block under the feet names the ground
            let cell = b.pos.map(|v| v.floor() as i32);
            let under = self.world.get([cell[0], cell[1].saturating_sub(1), cell[2]]);
            let ground = (under != 0).then(|| self.cfg.palette.get(usize::from(under) - 1).map_or("?", |s| s.as_str()));
            let biome = self.flora.rules_at(cell, ground);
            let sur = Surroundings { world: &self.world, rules: &self.rules, floor, size, biome };
            walk.advance(id, &sur, &near, &others, falling, fly_ok, scale);
            if let Some(p) = self.players.get_mut(&conn) {
                p.walk = Some(walk);
            }
        }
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
    /// pose as its command is stepped. `others` are the other bodies a player is pushed off.
    #[allow(clippy::too_many_arguments)]
    fn advance(&mut self, me: u32, sur: &Surroundings, near: &Near, others: &[(u32, [f32; 3])], falling: Falling, fly_ok: bool, scale: Scale) {
        let steps = (self.bank.max(0.0) as usize).min(self.queue.len());
        if steps == 0 {
            return;
        }
        self.bank -= steps as f32;
        let push = push_from_others(self.state.body.pos, me, others, scale);
        let feet = self.state.body.pos.map(|v| v.floor() as i32);
        let sinks = |c: [i32; 3]| sur.rules.water_level(sur.world.get(c)).is_some_and(|l| l >= SINK_LEVEL);
        let in_water = sinks([feet[0], feet[1].saturating_add(1), feet[2]]) || sinks(feet);
        let mut env = MoveEnv { falling, biome_gravity: sur.biome.gravity, speed_factor: sur.biome.speed, slow: 1.0, in_water, push, tuning: Tuning::default(), size: sur.size };
        for done in 0..steps {
            let Some((n, mut cmd)) = self.queue.pop_front() else { break };
            // flight is the client's to ask only where the world lets players fly
            if !fly_ok {
                cmd.flags &= !(MoveCmd::FLY | MoveCmd::UP | MoveCmd::DOWN);
            }
            self.acked = n;
            // a trunk the body starts inside can be walked out of, as on the client
            let inside = self.state.body.overlapped();
            let boxes = |c: [i32; 3]| -> Option<&'static [Box16]> {
                if near.props.contains(&c) {
                    return Some(FULL);
                }
                if let Some(b) = sur.block(c) {
                    return Some(b);
                }
                (near.trunks.contains(&c) && !inside.contains(&c)).then_some(FULL)
            };
            // the crown or cover the body stands in before this step (`step` leaves flight unslowed)
            env.slow = self.state.body.slow(|c| near.slow_at(c));
            step(&mut self.state, cmd, &env, boxes);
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
