//! Preparing a crossing by time (ADR 0004 decision 1): a player who would reach a doorway, an open
//! atlas edge or the way down within the time a crossing takes to set up is told to prepare it
//! (`ToClient::Prepare`, with no ticket), and a stopped destination on this host is woken then.
//! Once per crossing per 15 s (`PREPARE_EVERY`); a player standing still is told nothing.
//!
//! No socket and no waiting: the poses go through `message_at` and the check through
//! `check_prepare_at`, both at a time the test gives. Over a socket these raced the world thread's
//! once-a-second check against the machine's clock, and a busy machine ran the check late (a
//! faller told 637 blocks up, not 960 to 1,440). Here the clock is stepped, and each walk is run
//! with the check at several phases against the poses, so "about three seconds out" is exact.

use std::f32::consts::PI;

use crate::world::*;
use vox_core::terrain::{self, Tile};

/// A walker's pace: 3.2 m/s, a pose every 0.1 s, so 0.32 m (1.28 blocks) a pose.
const POSE_STEP: f32 = vox_core::in_blocks(0.32);
/// A walker's speed in blocks a second: 3.2 m/s.
const WALK: f32 = vox_core::in_blocks(3.2);
/// A walker's pose every 0.1 s.
const WALK_EVERY: f64 = 0.1;
/// The seconds between two runs of the check, as the run loop has it.
const CHECK: f64 = DOOR_CHECK.as_secs_f64();
/// When the check first runs after the first pose, for each run of a walk: the run loop's check
/// has no fixed phase against a player's poses, so every claim is held at each of these.
const PHASES: [f64; 6] = [0.013, 0.2, 0.401, 0.55, 0.787, 0.999];

/// One doorway, two blocks from the spawn's line: "sea", to a world on this host.
const PORTAL_LEVEL: &str = r#"{ "world": { "sky": "void", "portals": [
    {"name": "sea", "at": [0.5, 0, 2.0], "axis": "z", "size": [4, 6], "level": "sea", "url": "/w/sea/ws", "arrive": [0, 0, 11.5], "yaw": 0}
  ] }, "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// Orbit's shape, as the fall tests have it: a bottom 8 km down and a way down to the yard.
const ORBIT: &str = r#"{ "bounds": {"lo": [-512, -32064, -512], "hi": [512, 192, 512]},
  "world": { "sky": "void", "falling": {"gravity": 9.81, "terminal": 120},
    "down": {"url": ":7781", "level": "yard", "y": 8000} },
  "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// A host for the test: worlds by name, and which were woken.
#[derive(Default)]
struct Host {
    worlds: Mutex<HashMap<String, doors::Way>>,
    woken: Mutex<Vec<String>>,
}

impl doors::Ways for Host {
    fn way(&self, name: &str) -> doors::Way {
        *self.worlds.lock().unwrap_or_else(|e| e.into_inner()).get(name).unwrap_or(&doors::Way::Absent)
    }
    fn wake(&self, name: &str) {
        self.woken.lock().unwrap_or_else(|e| e.into_inner()).push(name.to_string());
        self.worlds.lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string(), doors::Way::Starting);
    }
}

fn config(name: &str, level: &str) -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = name.into();
    c.seed = Some(level.into());
    c.trust_moves = true;
    c
}

/// A world with one player (a guest, connection 1) and a clock the test steps.
struct Walk {
    s: WorldState,
    rx: mpsc::Receiver<Message>,
    /// the time now, seconds since the world started
    now: f64,
    /// when the check runs next
    check_at: f64,
}

/// A `Prepare`'s url, ticket and frame.
type Prepared = (String, Option<String>, Frame);

impl Walk {
    /// Opens the world and joins the player; the check first runs `phase` seconds from now.
    fn start(c: Config, phase: f64) -> Walk {
        let mut s = WorldState::open(c).unwrap();
        let (tx, mut rx) = mpsc::channel(16_384);
        s.join(1, tx, PROTOCOL, "Ann".into(), vec![], None, None, None);
        while rx.try_recv().is_ok() {}
        // well past the join, which read the machine's clock: nothing of it is recent on this one
        let now = 100.0;
        Walk { s, rx, now, check_at: now + phase }
    }

    /// Starts over on the same world: the clock moves on past `PREPARE_EVERY` and the poses' use
    /// (`POSE_STALE`), so nothing of the walk before is left, and the check next runs `phase`
    /// seconds from then. For a world that is slow to open (a generated tile).
    fn again(&mut self, phase: f64) {
        self.now += PREPARE_EVERY.as_secs_f64() + 5.0;
        self.check_at = self.now + phase;
        while self.rx.try_recv().is_ok() {}
    }

    /// The `Prepare`s sent since the last look.
    fn prepares(&mut self) -> Vec<Prepared> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            if let Message::Binary(b) = m
                && let ToClient::Prepare { url, ticket, frame, .. } = wire::decode(&b).unwrap()
            {
                out.push((url, ticket, frame));
            }
        }
        out
    }

    /// Moves the clock on to `t`, running each check that falls due on the way.
    fn advance_to(&mut self, t: f64) {
        while self.check_at <= t {
            self.s.check_prepare_at(self.check_at);
            self.check_at += CHECK;
        }
        self.now = t;
    }

    /// Sends `poses`, one every `every` seconds, the checks running between them as they fall due,
    /// and keeps each `Prepare` with the index of the pose sent last before it.
    fn drive(&mut self, poses: &[[f32; 3]], every: f64) -> Vec<(usize, Prepared)> {
        let mut got = Vec::new();
        let from = self.now;
        for (i, at) in poses.iter().enumerate() {
            self.s.message_at(1, ToServer::Pose { at: *at, blob: vec![] }, self.now);
            // the next pose's time from the first one's, so the steps do not drift
            self.advance_to(from + (i + 1) as f64 * every);
            got.extend(self.prepares().into_iter().map(|p| (i, p)));
        }
        got
    }
}

/// The poses of a walk from `a` to `b` at a walker's pace, `a` left out.
fn walk(poses: &mut Vec<[f32; 3]>, a: [f32; 3], b: [f32; 3]) {
    let len = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f32>().sqrt();
    let n = (len / POSE_STEP).round().max(1.0) as usize;
    for k in 1..=n {
        let t = k as f32 / n as f32;
        poses.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
    }
}

#[test]
fn a_walker_is_told_to_prepare_a_doorway_about_three_seconds_out_once() {
    for phase in PHASES {
        let host = Arc::new(Host::default());
        host.worlds.lock().unwrap().insert("sea".into(), doors::Way::Stopped);
        let mut c = config("void", PORTAL_LEVEL);
        c.ways = Some(host.clone());
        let mut w = Walk::start(c, phase);
        // from 60 blocks out, to 6 out and back, and out to 6 again: about 12 seconds, all within 15
        let (a, b) = ([0.5, 0.0, -58.0], [0.5, 0.0, -8.0]);
        let mut poses = vec![a];
        walk(&mut poses, a, b);
        walk(&mut poses, b, a);
        walk(&mut poses, a, b);
        let got = w.drive(&poses, WALK_EVERY);
        assert_eq!(got.len(), 1, "phase {phase}: prepared {} times: {got:?}", got.len());
        let (i, (to, ticket, frame)) = &got[0];
        assert_eq!(to, "/w/sea/ws");
        assert_eq!(*ticket, None, "a prepare has no ticket");
        // 2 blocks is the doorway's plane. Told at the first check under 3 s out: the check before
        // it, a second earlier, was at 3 s or more, so this one is more than 2 s out (less the
        // pose the check may be behind by)
        let eta = (2.0 - poses[*i][2]) / WALK;
        assert!(eta > 2.0 - WALK_EVERY as f32 - 1e-3 && eta < PREPARE_SECS, "phase {phase}: prepared {eta:.2} s out");
        // the frame the doorway's carry makes from the south side: turned half round, and the
        // arrival point 11.5 blocks past the sill, from the sill's own point
        assert!((frame.turn + PI).abs() < 1e-3, "turn {}", frame.turn);
        assert!((frame.offset[0] - 0.5).abs() < 1e-2 && frame.offset[1].abs() < 1e-2 && (frame.offset[2] - 13.5).abs() < 1e-2, "offset {:?}", frame.offset);
        // the stopped destination is woken by the prepare, once
        assert_eq!(host.woken.lock().unwrap().as_slice(), ["sea".to_string()]);
    }
}

#[test]
fn a_walker_still_pacing_by_a_doorway_is_told_again_after_fifteen_seconds() {
    for phase in PHASES {
        let mut c = config("void", PORTAL_LEVEL);
        c.ways = Some(Arc::new(Host::default()));
        let mut w = Walk::start(c, phase);
        // to and fro between 30 and 10 blocks from the doorway's plane (under 3 s out all the way),
        // for about 22 seconds
        let (a, b) = ([0.5, 0.0, -28.0], [0.5, 0.0, -8.0]);
        let mut poses = vec![a];
        for _ in 0..7 {
            walk(&mut poses, a, b);
            walk(&mut poses, b, a);
        }
        let got = w.drive(&poses, WALK_EVERY);
        assert_eq!(got.len(), 2, "phase {phase}: prepared {} times: {got:?}", got.len());
        // the second no sooner than PREPARE_EVERY after the first, and at the first check after
        // that which finds them walking towards it (a walk away and back is 3.2 s at most)
        let gap = (got[1].0 - got[0].0) as f64 * WALK_EVERY;
        let every = PREPARE_EVERY.as_secs_f64();
        assert!(gap >= every - 1e-6 && gap <= every + 4.0, "phase {phase}: told again after {gap:.1} s");
    }
}

#[test]
fn a_pair_of_poses_a_millisecond_apart_is_no_velocity_and_no_prepare() {
    for phase in PHASES {
        let mut c = config("void", PORTAL_LEVEL);
        c.ways = Some(Arc::new(Host::default()));
        let mut w = Walk::start(c, phase);
        // 58 blocks from the doorway's plane. Taken over 1 ms, these two poses would read as 100 blocks a
        // second, and be told to prepare; the baseline stays for 50 ms, so they must not.
        let (a, b) = ([0.5, 0.0, -58.0], [0.5, 0.0, -57.9]);
        let t = w.now;
        w.s.message_at(1, ToServer::Pose { at: a, blob: vec![] }, t);
        w.s.message_at(1, ToServer::Pose { at: b, blob: vec![] }, t + 0.001);
        // the check runs once a second: past two runs, the first within the second a pose stays fresh
        w.advance_to(t + 2.5);
        let got = w.prepares();
        assert!(got.is_empty(), "phase {phase}: prepared from two poses 1 ms apart: {got:?}");
    }
}

#[test]
fn the_same_step_over_sixty_milliseconds_is_a_velocity_and_a_prepare() {
    // the control for the test above: 6 blocks in 60 ms is the same 100 blocks a second, taken over
    // a span long enough to count, so the 58 blocks are under 3 s away and the prepare comes
    let mut c = config("void", PORTAL_LEVEL);
    c.ways = Some(Arc::new(Host::default()));
    let mut w = Walk::start(c, 0.5);
    let (a, b) = ([0.5, 0.0, -58.0], [0.5, 0.0, -52.0]);
    let t = w.now;
    w.s.message_at(1, ToServer::Pose { at: a, blob: vec![] }, t);
    w.s.message_at(1, ToServer::Pose { at: b, blob: vec![] }, t + 0.06);
    w.advance_to(t + 0.5);
    assert_eq!(w.prepares().len(), 1, "a real velocity towards the doorway is told to prepare");
}

#[test]
fn a_player_standing_still_near_a_doorway_is_told_nothing() {
    for phase in PHASES {
        let mut c = config("void", PORTAL_LEVEL);
        c.ways = Some(Arc::new(Host::default()));
        let mut w = Walk::start(c, phase);
        // 7 blocks from the sill, not moving
        let poses = vec![[0.5, 0.0, -5.0]; 40];
        let got = w.drive(&poses, WALK_EVERY);
        assert!(got.is_empty(), "phase {phase}: prepared while standing still: {got:?}");
    }
}

#[test]
fn a_velocity_from_a_pose_over_a_second_old_is_told_nothing() {
    // walking at the doorway from 20 blocks out (under 3 s), then the poses stop: a check within
    // the second still reads the walk, one after it (`POSE_STALE`) takes them as standing still
    for (wait, told) in [(0.9, 1), (1.1, 0)] {
        let mut c = config("void", PORTAL_LEVEL);
        c.ways = Some(Arc::new(Host::default()));
        // the first check only after the poses and the wait
        let mut w = Walk::start(c, 0.2 + wait);
        let t = w.now;
        w.s.message_at(1, ToServer::Pose { at: [0.5, 0.0, -18.0], blob: vec![] }, t);
        w.s.message_at(1, ToServer::Pose { at: [0.5, 0.0, -18.0 + POSE_STEP], blob: vec![] }, t + 0.1);
        w.s.message_at(1, ToServer::Pose { at: [0.5, 0.0, -18.0 + 2.0 * POSE_STEP], blob: vec![] }, t + 0.2);
        w.advance_to(t + 0.2 + wait);
        assert_eq!(w.prepares().len(), told, "a check {wait} s after the last pose");
    }
}

#[test]
fn a_faller_is_told_to_prepare_the_way_down_about_three_seconds_out() {
    // 120 m/s is 480 blocks a second: a pose every 40 ms, 19.2 blocks down each
    const FALL: f32 = 480.0;
    const POSE_DROP: f32 = 19.2;
    for phase in PHASES {
        let mut w = Walk::start(config("orbit", ORBIT), phase);
        let lo = -32064.0_f32;
        // from 2,500 blocks up
        let mut poses = Vec::new();
        let mut y = lo + 2500.0;
        while y > lo + 100.0 {
            poses.push([3.0, y, -4.0]);
            y -= POSE_DROP;
        }
        let got = w.drive(&poses, 0.04);
        assert_eq!(got.len(), 1, "phase {phase}: prepared {} times: {got:?}", got.len());
        let (i, (to, ticket, frame)) = &got[0];
        assert_eq!(to, ":7781");
        assert_eq!(*ticket, None, "a prepare has no ticket");
        // 3 s at 480 blocks a second is 1,440 blocks. Told at the first check under that: the check
        // before it, a second (480 blocks) earlier, was at 1,440 or more, so this one is above 960
        // (less the pose the check may be behind by)
        let dist = poses[*i][1] - lo;
        let (most, least) = (FALL * PREPARE_SECS, FALL * (PREPARE_SECS - 1.0) - POSE_DROP - 0.5);
        assert!(dist > least && dist < most, "phase {phase}: prepared {dist} blocks above the bottom");
        // the frame moves straight down to the height the settings give (8000), as the way down does
        assert!(frame.turn.abs() < 1e-6, "turn {}", frame.turn);
        assert!(frame.offset[0].abs() < 1e-3 && frame.offset[2].abs() < 1e-3, "offset {:?}", frame.offset);
        assert!((frame.offset[1] - (8000.0 - poses[*i][1])).abs() < 1e-2, "offset {:?}", frame.offset);
    }
}

#[test]
fn a_walker_on_an_atlas_tile_is_told_to_prepare_the_next_tile() {
    let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water"].map(String::from).to_vec();
    let mut cfg = Config::new(":memory:", palette);
    let tile = Tile { atlas: "earth".into(), seed: 7, size: [2, 1], at: [0, 0], planet: None };
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.trust_moves = true;
    // one world for every phase: a tile's ground takes seconds to make
    let mut w = Walk::start(cfg, 0.0);
    for phase in PHASES {
        w.again(phase);
        // east along the middle of the tile, from 72 blocks short of its edge (512) to 6 short of it
        let (a, b) = ([440.5, 0.0, 10.5], [505.5, 0.0, 10.5]);
        let mut poses = vec![a];
        walk(&mut poses, a, b);
        let got = w.drive(&poses, WALK_EVERY);
        assert_eq!(got.len(), 1, "phase {phase}: prepared {} times: {got:?}", got.len());
        let (i, (to, ticket, frame)) = &got[0];
        assert_eq!(to, "/w/atlas-earth-1-0/ws");
        assert_eq!(*ticket, None, "a prepare has no ticket");
        // as at a doorway: the first check under 3 s out, so more than 2 s out, less a pose
        let eta = (512.0 - poses[*i][0]) / WALK;
        assert!(eta > 2.0 - WALK_EVERY as f32 - 1e-3 && eta < PREPARE_SECS, "phase {phase}: prepared {eta:.2} s out");
        // the next tile lies a tile east: its frame moves the coordinates a tile west, no turn
        let t = terrain::TILE as f32;
        assert!((frame.offset[0] + t).abs() < 1e-3 && frame.offset[1].abs() < 1e-3 && frame.offset[2].abs() < 1e-3, "offset {:?}", frame.offset);
        assert!(frame.turn.abs() < 1e-6);
    }
}
