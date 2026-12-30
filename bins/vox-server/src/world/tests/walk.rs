//! The server's shadow walk (`world::walk`): commands stepped against the world's blocks, the bank
//! that keeps a flood from outrunning the clock, and the divergence from the client's own pose.

use super::{pose_at_tick, shown_blob, shown_pose};
use crate::world::walk::{BACKLOG_MAX, BANK_SLACK, QUEUE_MAX, Walk};
use crate::world::*;
use vox_core::body::Player as BodyPlayer;
use vox_core::moves::Falling;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, Tuning, push_from_others, step};
use vox_core::plants::{self, COVER_SLOW, CROWN_SLOW, Part};
use vox_core::state::Kind;
use vox_core::shape::Box16;

const BLOCK_M: f32 = vox_core::BLOCK_M;
/// A tick of the fast clock, seconds (25 Hz).
const TICK: f32 = 0.04;

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-walk-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("walk.db");
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
    c.name = "unit".into();
    c.trust_moves = true;
    c.shadow_walk = true;
    WorldState::open(c).unwrap()
}

/// A flat grass floor 60 blocks each way round the spawn, its top the returned feet's height.
fn floor(s: &mut WorldState) -> [f32; 3] {
    let at = s.spawn;
    let (bx, bz) = (at[0].floor() as i32, at[2].floor() as i32);
    let y = at[1].floor() as i32 - 1;
    for x in bx - 60..bx + 60 {
        for z in bz - 60..bz + 60 {
            s.world.set([x, y, z], 1);
        }
    }
    [bx as f32 + 0.5, y as f32 + 1.0, bz as f32 + 0.5]
}

/// Players `1..=n`, all standing at `at`, with the walks `join` makes from it.
fn join(s: &mut WorldState, n: u64, at: [f32; 3]) -> Vec<mpsc::Receiver<Message>> {
    (1..=n).map(|conn| join_one(s, conn, at)).collect()
}

/// Player `conn`, standing at `at`.
fn join_one(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join_as(conn, tx, vox_core::wire::PROTOCOL, format!("P{conn}"), vec![], None, Some(at), None, false);
    rx
}

fn walk(s: &WorldState, conn: u64) -> &Walk {
    s.players[&conn].walk.as_ref().expect("a walk")
}

fn pos(s: &WorldState, conn: u64) -> [f32; 3] {
    walk(s, conn).state.body.pos
}

/// The number the next command of `conn`'s stream is to have.
fn next_seq(s: &WorldState, conn: u64) -> u32 {
    let w = walk(s, conn);
    w.queue.back().map_or(w.acked, |&(n, _)| n).wrapping_add(1)
}

fn send(s: &mut WorldState, conn: u64, first: u32, cmds: Vec<MoveCmd>) {
    s.message(conn, ToServer::Input { first, cmds });
}

fn forward() -> MoveCmd {
    MoveCmd { dir: [0, 127], flags: 0 }
}

/// Sends `n` copies of `cmd` a few at a time, so no more than the backlog allowed waits, and ticks the
/// fast clock until all have been stepped.
fn drive(s: &mut WorldState, conn: u64, cmd: MoveCmd, n: usize) {
    let mut left = n;
    for _ in 0..10_000 {
        if left == 0 && walk(s, conn).queue.is_empty() {
            return;
        }
        let room = BACKLOG_MAX.saturating_sub(walk(s, conn).queue.len()).min(16);
        if left > 0 && room > 0 {
            let k = left.min(room);
            let first = if walk(s, conn).acked == 0 && walk(s, conn).queue.is_empty() { 1 } else { next_seq(s, conn) };
            send(s, conn, first, vec![cmd; k]);
            left -= k;
        }
        // an owned body is stepped only while its player's poses come, after the commands as a client's
        if walk(s, conn).owned {
            show(s, conn, pos(s, conn));
        }
        s.fast_step(TICK);
    }
    panic!("the commands were not stepped");
}

fn metres(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt() * BLOCK_M
}

/// A client's own prediction of its body, for the pose it sends after its commands: the same step on
/// the same floor, so a server that agrees measures nothing.
struct Client {
    st: MoveState,
    seq: u32,
    floor_y: i32,
    /// the plants' cells, as the client's `PlantCells` holds them: trunks are solid, the rest slows
    trunks: HashSet<[i32; 3]>,
    soft: HashMap<[i32; 3], Part>,
    /// the slowest share of speed a step has had
    slowest: f32,
}

impl Client {
    fn new(at: [f32; 3]) -> Client {
        let st = MoveState { body: BodyPlayer::at(vox_core::Scale::Quarter).body(at), vy: 0.0, move_v: [0.0; 2], grounded: true };
        Client { st, seq: 1, floor_y: at[1] as i32, trunks: HashSet::new(), soft: HashMap::new(), slowest: 1.0 }
    }

    /// Steps one command as the client does, reading the slow where the body stands.
    fn step(&mut self, cmd: MoveCmd) {
        let slow = self.st.body.slow(|c| self.soft.get(&c).map_or(1.0, |p| p.slow()));
        self.slowest = self.slowest.min(slow);
        let env = MoveEnv { falling: Falling::default(), biome_gravity: 1.0, speed_factor: 1.0, slow, in_water: false, push: [0.0; 2], tuning: Tuning::default(), size: BLOCK_M };
        let inside = self.st.body.overlapped();
        let (floor_y, trunks) = (self.floor_y, &self.trunks);
        step(&mut self.st, cmd, &env, |cell| (cell[1] < floor_y || (trunks.contains(&cell) && !inside.contains(&cell))).then_some(&[Box16::FULL][..]));
    }

    /// Steps `cmds` here and sends them to `conn` as `Input` (in messages of at most 16).
    fn cmds(&mut self, s: &mut WorldState, conn: u64, cmds: &[MoveCmd]) {
        for chunk in cmds.chunks(16) {
            for &c in chunk {
                self.step(c);
            }
            send(s, conn, self.seq, chunk.to_vec());
            self.seq = self.seq.wrapping_add(chunk.len() as u32);
        }
    }

    /// [`Client::cmds`], and then its pose.
    fn send(&mut self, s: &mut WorldState, conn: u64, cmds: &[MoveCmd]) {
        self.cmds(s, conn, cmds);
        s.message(conn, ToServer::Pose { at: self.st.body.pos, blob: vec![] });
    }
}

#[test]
fn walk_shadow_sixty_forward_commands_walk_4_5_m() {
    let mut s = open("sixty");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    drive(&mut s, 1, forward(), 60);
    let m = metres(pos(&s, 1), at);
    // one second at 4.5 m/s, less the short run-up to speed
    assert!((m - 4.5).abs() <= 4.5 * 0.05, "{m} m");
    assert_eq!(walk(&s, 1).acked, 60);
}

#[test]
fn walk_shadow_a_flood_in_one_tick_moves_no_more_than_the_bank_allows() {
    let mut s = open("flood");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    // 608 commands in 38 messages, before any tick: no more than QUEUE_MAX wait
    for i in 0..38u32 {
        send(&mut s, 1, 1 + i * 16, vec![forward(); 16]);
    }
    assert_eq!(walk(&s, 1).queue.len(), QUEUE_MAX);
    s.fast_step(TICK);
    // the slack and what 40 ms of the clock earns; the rest that waits is no more than the backlog allowed
    let allowed = (BANK_SLACK + TICK * 60.0) as usize;
    assert!(walk(&s, 1).queue.len() <= BACKLOG_MAX, "{} wait", walk(&s, 1).queue.len());
    let m = metres(pos(&s, 1), at);
    assert!(m > 0.0 && m <= allowed as f32 * 4.5 / 60.0 + 0.01, "{m} m");
    assert!(s.walk_window().dropped > 0, "the commands past the backlog are counted");
}

#[test]
fn walk_shadow_a_sustained_flood_stays_within_the_clock() {
    let mut s = open("sustained");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    // 1,600 commands a second for two seconds of the fast clock
    let ticks = 50;
    for _ in 0..ticks {
        for _ in 0..4 {
            let first = if walk(&s, 1).queue.is_empty() && walk(&s, 1).acked == 0 { 1 } else { next_seq(&s, 1) };
            send(&mut s, 1, first, vec![forward(); 16]);
        }
        s.fast_step(TICK);
    }
    // steps <= 6 + 60 t, so no farther than walking speed over that many
    let steps = BANK_SLACK + 60.0 * TICK * ticks as f32;
    let m = metres(pos(&s, 1), at);
    assert!(m <= steps * 4.5 / 60.0 + 0.01, "{m} m in {steps} steps");
    // and it did walk, at about real time
    assert!(m > 0.8 * steps * 4.5 / 60.0, "{m} m");
    assert!(s.walk_window().dropped > 0);
}

#[test]
fn walk_shadow_a_wall_stops_the_body() {
    let mut s = open("wall");
    let at = floor(&mut s);
    let wall_z = at[2].floor() as i32 + 6;
    for x in -4..=4 {
        for y in 0..6 {
            s.world.set([at[0].floor() as i32 + x, at[1] as i32 + y, wall_z], 1);
        }
    }
    let _rx = join(&mut s, 1, at);
    drive(&mut s, 1, forward(), 120);
    let z = pos(&s, 1)[2];
    // the box's half width is 0.3 m, 1.2 blocks: flush against the wall's face, and no further
    let flush = wall_z as f32 - 1.2;
    assert!(z > at[2] + 2.0 && z <= flush + 0.01, "z {z}, wall at {wall_z}");
    assert!(z >= flush - 0.2, "z {z} stopped short of the wall at {wall_z}");
}

#[test]
fn walk_shadow_a_plant_trunk_stops_the_body() {
    use vox_core::entity::BiomePaint;
    let mut s = open("trunk");
    let ground = floor(&mut s);
    let settings = serde_json::json!({ "biome": "forest" });
    let paint = BiomePaint { at: [-8, -8], size: [16, 16], biome: "forest".into() };
    s.flora.rebuild(&settings, "unit", [&paint]);
    // the floor is round the spawn: a plant in one of its 4 m cells with a trunk at the height of the feet,
    // four blocks of it standing, and room to walk to it from the south
    let (bx, bz) = (ground[0].floor() as i32, ground[2].floor() as i32);
    let mut found = None;
    let skips = s.rules.root_skips();
    for cx in (bx - 40).div_euclid(16)..=(bx + 40).div_euclid(16) {
        for cz in (bz - 40).div_euclid(16)..=(bz + 40).div_euclid(16) {
            let Some(p) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).cloned() else { continue };
            let trunk: Vec<[i32; 3]> = plants::cells(&p.placed, &plants::grow(&p.placed)).into_iter().filter(|&(_, part)| part == Part::Trunk).map(|(c, _)| c).collect();
            let y = ground[1] as i32;
            let tall = |c: [i32; 3]| (0..4).all(|d| trunk.contains(&[c[0], y + d, c[2]]));
            let Some(&c) = trunk.iter().find(|c| c[1] == y && tall(**c) && (c[2] - bz).abs() < 30 && (c[0] - bx).abs() < 30 && c[2] > bz + 6) else { continue };
            found = Some(c);
        }
    }
    drop(skips);
    let t = found.expect("a plant with a trunk to walk into");
    let start = [t[0] as f32 + 0.5, ground[1], t[2] as f32 - 10.0];
    let _rx = join(&mut s, 1, start);
    drive(&mut s, 1, forward(), 120);
    let z = pos(&s, 1)[2];
    assert!(z <= t[2] as f32 - 1.2 + 0.01, "z {z} passed the trunk at {t:?}");
    assert!(z > start[2] + 2.0, "z {z} did not walk from {}", start[2]);
}

#[test]
fn walk_shadow_a_backwards_sequence_number_clears_the_queue() {
    let mut s = open("backwards");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    send(&mut s, 1, 10, vec![forward(); 8]);
    assert_eq!(walk(&s, 1).queue.len(), 8);
    // one that runs on from the last is queued after it
    send(&mut s, 1, 18, vec![forward(); 2]);
    assert_eq!(walk(&s, 1).queue.len(), 10);
    // one that goes back, wholly over what was sent, is a break: what waited is gone, and the stream starts from the new number
    send(&mut s, 1, 12, vec![forward(); 3]);
    let nums = |s: &WorldState| walk(s, 1).queue.iter().map(|&(n, _)| n).collect::<Vec<_>>();
    assert_eq!(nums(&s), [12, 13, 14]);
    // one that reaches back over the queue and on past it has only its new part queued
    send(&mut s, 1, 13, vec![forward(); 4]);
    assert_eq!(nums(&s), [12, 13, 14, 15, 16]);
    // an empty one is nothing, and a message that is not sane (a flag nobody has) is not queued
    send(&mut s, 1, 0, vec![]);
    send(&mut s, 1, 17, vec![MoveCmd { dir: [0, 0], flags: 0x80 }]);
    assert_eq!(nums(&s), [12, 13, 14, 15, 16]);
}

#[test]
fn walk_shadow_an_empty_message_does_not_start_the_stream() {
    let mut s = open("empty");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    send(&mut s, 1, 500, vec![]);
    send(&mut s, 1, 7, vec![forward(); 2]);
    assert_eq!(walk(&s, 1).queue.iter().map(|&(n, _)| n).collect::<Vec<_>>(), [7, 8]);
}

#[test]
fn walk_shadow_sequence_numbers_wrap() {
    let mut s = open("wrap");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let first = u32::MAX - 3;
    send(&mut s, 1, first, vec![forward(); 8]);
    assert_eq!(walk(&s, 1).queue.iter().map(|&(n, _)| n).collect::<Vec<_>>(), [u32::MAX - 3, u32::MAX - 2, u32::MAX - 1, u32::MAX, 0, 1, 2, 3]);
    // a next message across the end runs on without a break
    send(&mut s, 1, 4, vec![forward(); 2]);
    assert_eq!(walk(&s, 1).queue.len(), 10);
    s.fast_step(TICK);
    s.fast_step(TICK);
    s.fast_step(TICK);
    assert!(walk(&s, 1).queue.is_empty());
    assert_eq!(walk(&s, 1).acked, 5);
    assert_eq!(s.walk_window().dropped, 0);
}

#[test]
fn walk_shadow_diverge_uses_claimed_pose() {
    let mut s = open("diverge");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    // a client that predicts the same walk and sends its pose after its commands: nothing to measure
    let mut c = Client::new(at);
    // 60 commands, three to a tick
    for _ in 0..20 {
        c.send(&mut s, 1, &[forward(); 3]);
        s.fast_step(TICK);
    }
    while !walk(&s, 1).queue.is_empty() {
        s.fast_step(TICK);
    }
    assert!((metres(pos(&s, 1), at) - 4.5).abs() <= 4.5 * 0.05);
    let w = s.walk_window();
    assert!(w.n >= 15, "only {} poses measured", w.n);
    assert!(w.max_m < 0.01, "max {} m", w.max_m);
    assert_eq!((w.reseeds, w.dropped), (0, 0));
    // then a pose 0.5 m ahead of the body, which has no command left to move it
    let here = pos(&s, 1);
    let claim = [here[0], here[1], here[2] + 0.5 / BLOCK_M];
    s.message(1, ToServer::Pose { at: claim, blob: vec![] });
    s.fast_step(TICK);
    assert_eq!(s.players[&1].at, Some(claim), "the position is the pose's, never the simulation's");
    // counted, and the body put there, as a client with authority on would have been corrected
    assert_eq!(pos(&s, 1), claim);
    let w = s.walk_window();
    assert!((w.max_m - 0.5).abs() <= 0.05, "max {} m", w.max_m);
    assert_eq!((w.reseeds, w.corrections), (0, 1));
    // the window starts again
    assert_eq!(s.walk_window().max_m, 0.0);
}

#[test]
fn walk_shadow_a_late_burst_keeps_the_backlog_bounded_and_measures_nothing() {
    let mut s = open("burst");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let mut c = Client::new(at);
    let (mut made, mut sent) = (0usize, 0usize);
    let mut worst = 0;
    // a client making 60 commands a second, walking for two seconds and then standing; the first
    // 300 ms of them arrive together, as after a stall on the network, and the rest as made
    for k in 0..75 {
        let total = (k as f32 * 2.4).floor() as usize;
        let cmd = |i: usize| if i < 120 { forward() } else { MoveCmd::default() };
        let t = k as f32 * TICK;
        made = made.max(total);
        if t >= 0.3 {
            let batch: Vec<MoveCmd> = (sent..made).map(cmd).collect();
            if !batch.is_empty() {
                c.send(&mut s, 1, &batch);
            }
            sent = made;
        }
        s.fast_step(TICK);
        worst = worst.max(walk(&s, 1).queue.len());
    }
    assert!(worst <= BACKLOG_MAX, "{worst} waited");
    let w = s.walk_window();
    assert_eq!(w.dropped, 0);
    assert_eq!(w.reseeds, 0);
    assert!(w.n > 20, "only {} poses measured", w.n);
    assert!(w.max_m < 0.01, "max {} m", w.max_m);
}

#[test]
fn walk_shadow_push_matches_movement_push() {
    let mut s = open("push");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at).into_iter().chain(join(&mut s, 2, at)).collect::<Vec<_>>();
    let id = |c: u64| s.players[&c].id;
    let (a, b) = (id(1), id(2));
    let want = |me: u32, other: u32| push_from_others(at, me, &[(other, at)], s.cfg.scale());
    let (push_a, push_b) = (want(a, b), want(b, a));
    assert!(push_a.iter().any(|v| *v != 0.0), "two on one spot are pushed");
    assert_ne!(push_a, push_b, "to opposite sides");
    // one idle step each: the body moves by the push and nothing else
    let idle = MoveCmd::default();
    send(&mut s, 1, 1, vec![idle]);
    send(&mut s, 2, 1, vec![idle]);
    s.fast_step(TICK);
    for (conn, push) in [(1, push_a), (2, push_b)] {
        let p = pos(&s, conn);
        let got = [(p[0] - at[0]) * 60.0, (p[2] - at[2]) * 60.0];
        assert!((got[0] - push[0]).abs() < 1e-3 && (got[1] - push[1]).abs() < 1e-3, "player {conn}: {got:?} vs {push:?}");
    }
}

#[test]
fn walk_shadow_push_is_from_where_the_others_were_seen() {
    let mut s = open("push-seen");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at).into_iter().chain(join(&mut s, 2, at)).collect::<Vec<_>>();
    // the other stands here now, but was 40 blocks off when the first client saw them
    let (now, far) = (s.clock_s(), [at[0] + 40.0, at[1], at[2]]);
    let fastest = s.fastest_speed();
    let other = &mut s.players.get_mut(&2).unwrap().history;
    other.push(now - 0.2, far, fastest);
    other.push(now - 0.01, far, fastest);
    send(&mut s, 1, 1, vec![MoveCmd::default()]);
    s.fast_step(TICK);
    assert_eq!(pos(&s, 1), at, "not pushed by someone not yet seen");
}

#[test]
fn walk_shadow_back_to_the_start_stands_the_body_at_the_spawn() {
    let mut s = open("fell-out");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let mut c = Client::new(at);
    c.send(&mut s, 1, &[forward(); 3]);
    s.fast_step(TICK);
    // fallen far out of the world, then the client starts again at rest at the spawn
    let walk = s.players.get_mut(&1).unwrap().walk.as_mut().unwrap();
    walk.state.body.pos[1] -= 400.0;
    walk.state.vy = -100.0;
    c = Client { seq: c.seq + 1, ..Client::new(s.spawn) };
    c.send(&mut s, 1, &[forward(); 3]);
    s.fast_step(TICK);
    let w = s.walk_window();
    assert_eq!((w.reseeds, w.corrections), (0, 0));
    assert!(metres(pos(&s, 1), c.st.body.pos) < 0.01, "{:?} {:?}", pos(&s, 1), c.st.body.pos);
}

#[test]
fn walk_shadow_no_moved_and_reseed() {
    let mut s = open("reseed");
    let at = floor(&mut s);
    let mut rx = join(&mut s, 1, at);
    let mut c = Client::new(at);
    c.send(&mut s, 1, &[forward(); 16]);
    while !walk(&s, 1).queue.is_empty() {
        s.fast_step(TICK);
    }
    assert_eq!(s.walk_window().reseeds, 0);
    // a teleport (a goto under --trust-moves, a door): 10 m off, so the walk starts from there
    let here = pos(&s, 1);
    let far = [here[0] + 40.0, here[1], here[2]];
    s.message(1, ToServer::Pose { at: far, blob: vec![] });
    s.fast_step(TICK);
    let w = s.walk_window();
    assert_eq!(w.reseeds, 1);
    assert_eq!(w.max_m, 0.0, "a teleport is no divergence");
    assert_eq!(pos(&s, 1), far);
    // the client stays the authority: nothing was sent to say where the server's body is
    let rx = &mut rx[0];
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(msg) = wire::decode::<ToClient>(&b)
        {
            assert!(!matches!(msg, ToClient::Moved { .. }), "Moved sent in shadow mode");
        }
    }
}

#[test]
fn walk_shadow_a_gap_in_the_commands_is_not_counted_as_disagreement() {
    let mut s = open("resync");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let mut c = Client::new(at);
    // walking steadily, at 60 commands a second
    let mut made = 0usize;
    let mut pace = |k: usize| {
        let total = (k as f32 * 2.4).floor() as usize;
        let n = total - made;
        made = total;
        n
    };
    for k in 0..20 {
        let n = pace(k);
        c.send(&mut s, 1, &vec![forward(); n]);
        s.fast_step(TICK);
    }
    assert_eq!(s.walk_window().dropped, 0);
    // then 40 commands at once, as after a stall: those past the backlog are dropped, and the body misses their steps
    // (the floor is 60 blocks each way, so the walk is kept short)
    c.send(&mut s, 1, &[forward(); 40]);
    for k in 20..50 {
        let n = pace(k);
        c.send(&mut s, 1, &vec![forward(); n]);
        s.fast_step(TICK);
    }
    let w = s.walk_window();
    assert!(w.dropped > 10, "{} dropped", w.dropped);
    assert_eq!(w.reseeds, 0);
    assert!(w.n > 20, "only {} poses measured", w.n);
    assert!(w.max_m < 0.01, "max {} m", w.max_m);
}

#[test]
fn walk_shadow_a_pose_outside_the_world_is_not_kept_and_cannot_overflow() {
    let mut s = open("huge");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let mut c = Client::new(at);
    c.send(&mut s, 1, &[forward(); 6]);
    for bad in [[1e30, at[1], at[2]], [-1e30, at[1], at[2]], [at[0], 1e30, at[2]], [at[0], -1e30, at[2]], [at[0], at[1], f32::MAX]] {
        s.message(1, ToServer::Pose { at: bad, blob: vec![] });
        let first = next_seq(&s, 1);
        send(&mut s, 1, first, vec![forward()]);
        s.fast_step(TICK);
        assert_ne!(walk(&s, 1).claimed, Some(bad));
    }
    for _ in 0..5 {
        s.fast_step(TICK);
    }
    let w = s.walk_window();
    assert_eq!(w.reseeds, 0);
    assert!(pos(&s, 1).iter().all(|v| v.abs() < 1e6), "{:?}", pos(&s, 1));
}

/// The highest the feet get (blocks) over a jump and the fall back, two commands a tick so the
/// queue never waits.
fn apex(s: &mut WorldState, conn: u64) -> f32 {
    let mut top = pos(s, conn)[1];
    let mut first = 1;
    for i in 0..60 {
        let cmds = if i == 0 { vec![MoveCmd { dir: [0, 0], flags: MoveCmd::JUMP }, MoveCmd::default()] } else { vec![MoveCmd::default(); 2] };
        send(s, conn, first, cmds);
        first += 2;
        s.fast_step(TICK);
        top = top.max(pos(s, conn)[1]);
    }
    top
}

#[test]
fn walk_shadow_low_gravity_biome_lifts_the_jump_as_the_client_does() {
    let mut plain = open("grav-plain");
    let at = floor(&mut plain);
    let _rx = join(&mut plain, 1, at);
    let plain_up = apex(&mut plain, 1) - at[1];

    let mut moon = open("grav-space");
    let at = floor(&mut moon);
    moon.flora.rebuild(&serde_json::json!({ "biome": "space" }), "unit", std::iter::empty());
    let _rx = join(&mut moon, 1, at);
    let moon_up = apex(&mut moon, 1) - at[1];

    // a jump's height is v^2 / 2g with v set for the default gravity, so 0.35 of it lifts three times as high
    assert!(plain_up > 0.5, "the plain jump rose {plain_up}");
    let ratio = moon_up / plain_up;
    assert!((ratio - 1.0 / 0.35).abs() < 0.3, "moon {moon_up} against plain {plain_up}: {ratio}");
    // and the same rules the client reads for that cell
    let rules = moon.flora.rules_at([at[0].floor() as i32, at[1] as i32, at[2].floor() as i32], Some("grass"));
    assert_eq!(rules.gravity, 0.35);
}

/// An editor's painted area is read too, by both low-gravity biomes, and only inside it.
#[test]
fn walk_shadow_a_painted_low_gravity_biome_counts_only_inside_its_area() {
    for biome in ["space", "regolith"] {
        let mut s = open(&format!("grav-paint-{biome}"));
        let paint = vox_core::entity::BiomePaint { at: [-2, -2], size: [4, 4], biome: biome.into() };
        s.flora.rebuild(&serde_json::json!({}), "unit", std::iter::once(&paint));
        assert_eq!(s.flora.rules_at([0, 10, 0], None).gravity, 0.35, "{biome} inside");
        let out = 3 * vox_core::biome::CELL;
        assert_eq!(s.flora.rules_at([out, 10, out], None).gravity, 1.0, "{biome} outside");
    }
}

#[test]
fn walk_shadow_a_biome_slows_walking_on_its_own_ground() {
    let mut plain = open("speed-plain");
    let at = floor(&mut plain);
    let _rx = join(&mut plain, 1, at);
    drive(&mut plain, 1, forward(), 120);
    let far = metres(pos(&plain, 1), at);

    // the floor is grass, a swamp's own ground: its walking speed is 0.75, which the shared step
    // holds at `BIOME_SPEED_FLOOR` (0.9)
    let mut swamp = open("speed-swamp");
    let at = floor(&mut swamp);
    swamp.flora.rebuild(&serde_json::json!({ "biome": "swamp" }), "unit", std::iter::empty());
    let _rx = join(&mut swamp, 1, at);
    drive(&mut swamp, 1, forward(), 120);
    let slow = metres(pos(&swamp, 1), at);
    assert!(slow < far * 0.95 && slow > far * 0.85, "swamp {slow} m against {far} m");
}

/// A floor of grass in the forest (painted, so plants grow by the world's name), and the client's
/// cells of every plant on it, worked out from each placed plant as `vox_world::plants` does.
fn forest(s: &mut WorldState) -> ([f32; 3], Client, Vec<[i32; 3]>) {
    let ground = floor(s);
    let settings = serde_json::json!({ "biome": "forest" });
    let paint = vox_core::entity::BiomePaint { at: [-8, -8], size: [16, 16], biome: "forest".into() };
    s.flora.rebuild(&settings, "unit", [&paint]);
    let mut client = Client::new(ground);
    let mut anchors = Vec::new();
    let skips = s.rules.root_skips();
    let (bx, bz) = (ground[0].floor() as i32, ground[2].floor() as i32);
    for cx in (bx - 70).div_euclid(16)..=(bx + 70).div_euclid(16) {
        for cz in (bz - 70).div_euclid(16)..=(bz + 70).div_euclid(16) {
            let Some(p) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips) else { continue };
            anchors.push(p.anchor);
            for (cell, part) in plants::cells(&p.placed, &plants::grow(&p.placed)) {
                if part == Part::Trunk {
                    client.trunks.insert(cell);
                } else {
                    let held = client.soft.entry(cell).or_insert(part);
                    *held = (*held).min(part);
                }
            }
        }
    }
    drop(skips);
    (ground, client, anchors)
}

/// The commands of a walk through the plants: long enough to go in and out, short enough to meet
/// cover with no crown beside it.
const THROUGH: usize = 45;

/// Where to start walking forward (+z) so the client's body is slowed to `share` and no more, and
/// still gets past: tried from in front of each cell that leaves that share at body height.
fn way_through(client: &Client, ground: [f32; 3], share: f32) -> [f32; 3] {
    let y = ground[1] as i32;
    let mut cells: Vec<[i32; 3]> = client.soft.iter().filter(|(c, p)| p.slow() == share && (y..y + 6).contains(&c[1])).map(|(c, _)| *c).collect();
    cells.sort();
    cells
        .into_iter()
        .filter(|c| (c[0] as f32 - ground[0]).abs() < 40.0 && (c[2] as f32 - ground[2]).abs() < 30.0)
        .flat_map(|c| [-1.5, 0.0, 1.5, 2.5].map(|dx| [c[0] as f32 + 0.5 + dx, ground[1], c[2] as f32 - 5.0]))
        .find(|&start| {
            let mut c = Client::new(start);
            (c.trunks, c.soft) = (client.trunks.clone(), client.soft.clone());
            (0..THROUGH).for_each(|_| c.step(forward()));
            c.slowest == share && c.st.body.pos[2] > start[2] + 8.0
        })
        .expect("a way through the plants")
}

/// Walks [`THROUGH`] commands forward from `start`, three to a tick with a pose after each three, as `client`
/// predicts them, and says where the server's body ends.
fn walk_through(s: &mut WorldState, client: &mut Client, start: [f32; 3]) -> [f32; 3] {
    (client.st, client.slowest) = (Client::new(start).st, 1.0);
    let _rx = join(s, 1, start);
    for _ in 0..THROUGH / 3 {
        client.send(s, 1, &[forward(); 3]);
        s.fast_step(TICK);
    }
    while !walk(s, 1).queue.is_empty() {
        s.fast_step(TICK);
    }
    pos(s, 1)
}

#[test]
fn walk_shadow_cover_and_crowns_slow_the_body_as_the_client_does() {
    for (share, name) in [(COVER_SLOW, "cover"), (CROWN_SLOW, "crown")] {
        let mut s = open(name);
        let (ground, mut client, _) = forest(&mut s);
        let start = way_through(&client, ground, share);
        let end = walk_through(&mut s, &mut client, start);
        assert_eq!(client.slowest, share, "{name}: the walk was not slowed");
        let w = s.walk_window();
        assert!(w.n >= 12, "{name}: only {} poses measured", w.n);
        assert!(w.max_m < 0.01, "{name}: max {} m", w.max_m);
        assert_eq!((w.reseeds, w.dropped), (0, 0), "{name}");
        assert!(metres(end, client.st.body.pos) < 0.01, "{name}: {end:?} against {:?}", client.st.body.pos);
    }
}

#[test]
fn walk_shadow_a_burnt_plants_crown_and_cover_do_not_slow() {
    let mut s = open("burnt");
    let (ground, mut client, anchors) = forest(&mut s);
    let start = way_through(&client, ground, CROWN_SLOW);
    let mut slowed = Client::new(start);
    (slowed.trunks, slowed.soft) = (client.trunks.clone(), client.soft.clone());
    (0..THROUGH).for_each(|_| slowed.step(forward()));
    for a in anchors {
        s.world.set_state(a, Kind::PlantChar, 255).unwrap();
    }
    // the client holds a burnt plant's trunk only
    client.soft.clear();
    let end = walk_through(&mut s, &mut client, start);
    let w = s.walk_window();
    assert!(w.n >= 12, "only {} poses measured", w.n);
    assert!(w.max_m < 0.01, "max {} m", w.max_m);
    assert_eq!(w.reseeds, 0);
    assert!(end[2] > slowed.st.body.pos[2] + 1.0, "{end:?} is no farther than a slowed walk {:?}", slowed.st.body.pos);
}

// --- `--authoritative-moves` (A13): what the socket tests (tests/authoritative_move.rs) cannot reach

/// A world that owns where its players are.
fn open_owned(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-walk-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("walk.db");
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
    c.name = "unit".into();
    c.authoritative_moves = true;
    WorldState::open(c).unwrap()
}

/// Player 1, signed in, standing at `at`.
fn join_owned(s: &mut WorldState, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join_as(1, tx, vox_core::wire::PROTOCOL, "P1".into(), vec![], Some(7), Some(at), None, false);
    assert!(walk(s, 1).owned);
    rx
}

#[test]
fn authoritative_move_a_body_built_over_is_lifted_out() {
    let mut s = open_owned("built-over");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    let feet = at.map(|v| v.floor() as i32);
    s.world.set(feet, 1);
    drive(&mut s, 1, MoveCmd::default(), 6);
    let y = s.players[&1].at.expect("a place")[1];
    assert!((y - (at[1] + 1.0)).abs() < 0.01, "y {y}, the block's top is {}", at[1] + 1.0);
}

#[test]
fn authoritative_move_the_move_check_undoes_a_body_flung_too_far() {
    let mut s = open_owned("budget");
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    // an honest walk away from the spawn is never refused: a second passes between the batches, so
    // the check looks at it each time
    let mut looks = Vec::new();
    for _ in 0..6 {
        drive(&mut s, 1, forward(), 20);
        looks.push(walk(&s, 1).checked.expect("the check has run"));
        s.started -= Duration::from_secs(1);
    }
    assert!(looks.windows(2).all(|w| w[1] > w[0]), "the check did not look each second: {looks:?}");
    let good = s.players[&1].at.expect("a place");
    assert!(metres(good, at) > 4.0, "walked to {good:?}");
    assert!(corrects(&mut rx).is_empty(), "an honest walk was corrected");
    // the check is due: the place it looks at now is the last good one
    let due = |s: &mut WorldState| s.players.get_mut(&1).unwrap().walk.as_mut().unwrap().checked = Some(f64::MIN);
    let now = s.clock_s();
    s.players.get_mut(&1).unwrap().moves.start(good, now);
    // a body that went farther than any player could (a push gone wrong, say)
    s.players.get_mut(&1).unwrap().walk.as_mut().unwrap().state.body.pos[0] += 200.0;
    due(&mut s);
    drive(&mut s, 1, forward(), 1);
    assert_eq!(s.players[&1].at, Some(good));
    assert_eq!(pos(&s, 1), good);
    assert_eq!(corrects(&mut rx), [good], "told to go back");
    // put back again too soon to be told: no rewind across that move either
    s.players.get_mut(&1).unwrap().walk.as_mut().unwrap().state.body.pos[0] += 200.0;
    due(&mut s);
    drive(&mut s, 1, forward(), 1);
    assert_eq!(s.players[&1].at, Some(good));
    assert!(corrects(&mut rx).is_empty(), "told twice within half a second");
    assert_eq!(s.players[&1].history.len(), 1, "what was kept leads across the server's own move");
}

/// The places of the `Correct`s waiting.
fn corrects(rx: &mut mpsc::Receiver<Message>) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        if let Ok(ToClient::Correct { at }) = vox_core::wire::decode::<ToClient>(&b) {
            out.push(at);
        }
    }
    out
}

#[test]
fn authoritative_move_what_is_read_is_the_servers_body_not_the_poses() {
    let mut s = open_owned("no-pose");
    s.applied = serde_json::json!({ "damage": true });
    let at = floor(&mut s);
    // 40 blocks (10 m) up: the fall hurts, though every pose says they never left that height
    let up = [at[0], at[1] + 40.0, at[2]];
    let _rx = join_owned(&mut s, up);
    let full = s.players[&1].health.expect("health").hp();
    for first in (1..150).step_by(3) {
        send(&mut s, 1, first, vec![MoveCmd::default(); 3]);
        show(&mut s, 1, up);
        s.fast_step(TICK);
    }
    let p = &s.players[&1];
    assert!(p.health.expect("health").hp() < full || p.dead, "no damage from a 10 m fall");
}

#[test]
fn authoritative_move_no_pose_after_a_gap_takes_the_body() {
    let mut s = open_owned("no-resync");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    drive(&mut s, 1, forward(), 12);
    let here = pos(&s, 1);
    // a gap in the stream (shadow mode would take the next pose), then a pose far enough to reseed
    send(&mut s, 1, 1000, vec![MoveCmd::default()]);
    for z in [here[2] + 4.0, here[2] + 100.0] {
        s.message(1, ToServer::Pose { at: [here[0], here[1], z], blob: vec![] });
        s.fast_step(TICK);
    }
    assert!(metres(pos(&s, 1), here) < 0.5, "the body went to a pose: {:?} from {here:?}", pos(&s, 1));
    assert_eq!(s.players[&1].at, Some(pos(&s, 1)));
}

#[test]
fn authoritative_move_a_fall_held_for_a_waking_world_stays_at_the_bottom() {
    let mut s = open_owned("held-down");
    // no floor under them: a fall from a block above the bottom
    let lowest = s.cfg.bounds.lo[1] as f32 + 1.0;
    let _rx = join_owned(&mut s, [0.5, lowest, 0.5]);
    s.held.push(crate::Held { conn: 1, name: "below".into(), door: "edge:down".into(), sill: [0.5, lowest, 0.5], reach: 12.0, url: ":7781".into(), arrive: [0.0; 3], motion: vox_core::travel::Motion::still(0.0), frame: vox_core::travel::Frame::SAME, since: Instant::now() });
    drive(&mut s, 1, MoveCmd::default(), 60);
    assert_eq!(s.players[&1].at.expect("a place")[1], lowest);
}

#[test]
fn authoritative_move_a_moved_lost_to_a_full_queue_is_told_again() {
    let mut s = open_owned("full-queue");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    // a queue of one, already taken: the player is behind
    let (tx, mut rx) = mpsc::channel(1);
    tx.try_send(Message::Binary(Vec::new().into())).unwrap();
    s.players.get_mut(&1).unwrap().tx = tx;
    show(&mut s, 1, at);
    send(&mut s, 1, 1, vec![forward(); 6]);
    s.fast_step(TICK);
    assert_eq!((walk(&s, 1).acked, walk(&s, 1).queue.len()), (6, 0), "the body has stopped");
    let stopped = pos(&s, 1);
    assert!(metres(stopped, at) > 0.0);
    assert!(moveds(&mut rx).is_empty(), "there was no room for it");
    // nothing moves it again, and there is room now: it is told where it stopped, once
    s.fast_step(TICK);
    assert_eq!(moveds(&mut rx), [(6, stopped)]);
    s.fast_step(TICK);
    assert!(moveds(&mut rx).is_empty(), "told twice");
}

#[test]
fn walk_shadow_off_keeps_no_walk_for_a_player_the_server_does_not_own() {
    let mut s = open("off");
    s.cfg.shadow_walk = false;
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    // and a guest with no place yet, whose walk the first pose would make
    let (tx, _rx2) = mpsc::channel(16_384);
    s.join_as(2, tx, vox_core::wire::PROTOCOL, "P2".into(), vec![], None, None, None, false);
    for conn in [1, 2] {
        send(&mut s, conn, 1, vec![forward(); 12]);
        show(&mut s, conn, at);
        s.fast_step(TICK);
        assert!(s.players[&conn].walk.is_none(), "player {conn} has a walk");
        assert_eq!(s.players[&conn].at, Some(at), "player {conn}'s pose is still where they are");
    }
    assert_eq!(s.walk_window(), Default::default());
}

#[test]
fn walk_shadow_off_leaves_an_owned_player_walking() {
    let mut s = open_owned("off-owned");
    s.cfg.shadow_walk = false;
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    drive(&mut s, 1, forward(), 12);
    assert!(metres(pos(&s, 1), at) > 0.1);
    assert_eq!(moveds(&mut rx).last(), Some(&(12, pos(&s, 1))));
}

/// A pose from `conn` claiming `at`, with a blob others can be shown.
fn show(s: &mut WorldState, conn: u64, at: [f32; 3]) {
    s.message(conn, ToServer::Pose { at, blob: shown_blob() });
}

fn jump() -> MoveCmd {
    MoveCmd { dir: [0, 0], flags: MoveCmd::JUMP }
}

#[test]
fn authoritative_move_an_outside_pose_in_mid_air_changes_nothing() {
    let mut s = open_owned("outside");
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    show(&mut s, 1, at);
    send(&mut s, 1, 1, vec![jump(); 12]);
    s.fast_step(TICK);
    let state = |s: &WorldState| {
        let (w, p) = (walk(s, 1), &s.players[&1]);
        (w.state.body.pos, w.state.vy, w.state.move_v, w.state.grounded, w.queue.len(), p.at, p.pose_n)
    };
    let before = state(&s);
    assert!(!before.3 && before.1 > 0.0, "rising: {before:?}");
    for bad in [[1.0e9, at[1], at[2]], [f32::NAN, at[1], at[2]], [at[0], f32::INFINITY, at[2]]] {
        show(&mut s, 1, bad);
        assert_eq!(state(&s), before, "after a pose at {bad:?}");
    }
    assert!(corrects(&mut rx).is_empty(), "no Correct for an owned player");
    // and no second jump from where they hang
    let next = next_seq(&s, 1);
    send(&mut s, 1, next, vec![jump(); 3]);
    for _ in 0..3 {
        show(&mut s, 1, at);
        s.fast_step(TICK);
    }
    assert!(!walk(&s, 1).state.grounded);
    assert!(walk(&s, 1).state.vy < before.1, "rose again: {} after {}", walk(&s, 1).state.vy, before.1);
}

/// The `Moved`s waiting, as (command number, place).
fn moveds(rx: &mut mpsc::Receiver<Message>) -> Vec<(u32, [f32; 3])> {
    let mut out = Vec::new();
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        if let Ok(ToClient::Moved { seq, at, .. }) = vox_core::wire::decode::<ToClient>(&b) {
            out.push((seq, at));
        }
    }
    out
}

#[test]
fn authoritative_move_commands_wait_a_moment_for_the_pose_that_follows_them() {
    let mut s = open_owned("first");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    // the client's order: its commands, then its pose, and a tick may fall between
    send(&mut s, 1, 1, vec![forward(); 8]);
    s.fast_step(TICK);
    assert_eq!((pos(&s, 1), walk(&s, 1).queue.len()), (at, 8), "not yet stepped, and not dropped");
    show(&mut s, 1, at);
    for _ in 0..4 {
        s.fast_step(TICK);
    }
    assert_eq!((walk(&s, 1).acked, walk(&s, 1).queue.len(), s.walk_window().dropped), (8, 0, 0));
    assert!(pos(&s, 1)[2] > at[2]);
}

#[test]
fn authoritative_move_commands_with_no_pose_are_let_go_and_never_burst() {
    let mut s = open_owned("hidden");
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    send(&mut s, 1, 1, vec![forward(); 8]);
    s.fast_step(TICK);
    s.started -= Duration::from_millis(300);
    s.fast_step(TICK);
    assert_eq!((pos(&s, 1), walk(&s, 1).queue.len(), walk(&s, 1).acked), (at, 0, 8));
    assert_eq!(moveds(&mut rx).last(), Some(&(8, at)), "told where the body still stands");
    assert_eq!(s.walk_window().dropped, 8);
    // a pose now steps nothing that was let go; the stream runs on from its next number
    show(&mut s, 1, at);
    s.fast_step(TICK);
    assert_eq!(pos(&s, 1), at);
    send(&mut s, 1, 9, vec![forward(); 4]);
    show(&mut s, 1, at);
    s.fast_step(TICK);
    assert!(pos(&s, 1)[2] > at[2]);
    // and a pose too old stops them again, mid-air or not
    s.started -= Duration::from_millis(300);
    let here = pos(&s, 1);
    send(&mut s, 1, 13, vec![forward(); 4]);
    s.fast_step(TICK);
    assert_eq!(pos(&s, 1), here);
}

#[test]
fn authoritative_move_back_to_the_start_hurts_as_the_poses_path_does() {
    let hearts = |s: &WorldState| s.players[&1].health.expect("health").hp();
    // the path of the pose: seen 42 blocks up, then at the spawn
    let mut off = open("spawn-fall-off");
    off.applied = serde_json::json!({ "damage": true });
    let at = floor(&mut off);
    let up = [at[0], at[1] + 42.0, at[2]];
    let (tx, _rx) = mpsc::channel(16_384);
    off.join_as(1, tx, vox_core::wire::PROTOCOL, "P1".into(), vec![], Some(7), Some(up), None, false);
    let full = hearts(&off);
    show(&mut off, 1, up);
    show(&mut off, 1, at);
    let lost = full - hearts(&off);
    assert!(lost > 0, "the drop hurts");
    // the server's own body: up there, falling, then a break in the commands and a claim of the spawn
    let mut on = open_owned("spawn-fall-on");
    on.applied = serde_json::json!({ "damage": true });
    let at = floor(&mut on);
    let _rx = join_owned(&mut on, [at[0], at[1] + 42.0, at[2]]);
    show(&mut on, 1, at);
    on.fast_step(TICK);
    send(&mut on, 1, 1, vec![MoveCmd::default()]);
    on.fast_step(TICK);
    assert_eq!(hearts(&on), full, "still in the air");
    send(&mut on, 1, 3, vec![MoveCmd::default()]);
    show(&mut on, 1, at);
    assert!(metres(pos(&on, 1), at) < 1.0, "back at the start: {:?}", pos(&on, 1));
    drive(&mut on, 1, MoveCmd::default(), 12);
    assert_eq!(full - hearts(&on), lost);
}

#[test]
fn authoritative_move_an_arrival_rises_no_faster_than_a_jump() {
    let rise = vox_core::travel::Motion { velocity: [0.0, 1000.0, 0.0], yaw: 0.0 };
    let mut s = open_owned("arrive-up");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    s.arrive_moving(1, Some(rise));
    let jump = (2.0 * Falling::default().gravity * Tuning::default().jump).sqrt() / BLOCK_M;
    assert_eq!((walk(&s, 1).state.vy, s.players[&1].velocity[1]), (jump, jump));
    // a fall goes on as it came
    s.arrive_moving(1, Some(vox_core::travel::Motion { velocity: [0.0, -100.0, 0.0], yaw: 0.0 }));
    assert_eq!(walk(&s, 1).state.vy, -100.0);
}

/// The urls of the `Travel`s waiting.
fn travels(rx: &mut mpsc::Receiver<Message>) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        if let Ok(ToClient::Travel { url, .. }) = vox_core::wire::decode::<ToClient>(&b) {
            out.push(url);
        }
    }
    out
}

#[test]
fn authoritative_move_the_fall_to_limbo_is_the_servers_bodys() {
    let mut s = open_owned("limbo-fall");
    s.cfg.limbo = Some(":7780".into());
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    let below = s.cfg.bounds.lo[1] as f32 - 80.0;
    // a claim of being below goes nowhere
    show(&mut s, 1, [at[0], below, at[2]]);
    s.fast_step(TICK);
    assert!(travels(&mut rx).is_empty(), "the pose's word sent them");
    // the server's body down there does, once
    s.players.get_mut(&1).unwrap().walk.as_mut().unwrap().state.body.pos[1] = below;
    for first in [1, 2, 3] {
        send(&mut s, 1, first, vec![MoveCmd::default()]);
        show(&mut s, 1, at);
        s.fast_step(TICK);
    }
    assert_eq!(travels(&mut rx), [":7780"]);
}

#[test]
fn authoritative_move_a_body_is_held_where_a_pose_is_taken() {
    let mut s = open_owned("edge-of-bounds");
    let at = floor(&mut s);
    let limit = s.cfg.bounds.hi[0] as f32 + 63.0;
    let _rx = join_owned(&mut s, [limit - 8.0, at[1], at[2]]);
    let fly = |x: i8| MoveCmd { dir: [x, 0], flags: MoveCmd::FLY };
    drive(&mut s, 1, fly(127), 60);
    assert_eq!(pos(&s, 1)[0], limit);
    drive(&mut s, 1, fly(-127), 30);
    assert!(pos(&s, 1)[0] < limit - 4.0, "it walks back: {}", pos(&s, 1)[0]);
}

#[test]
fn authoritative_move_an_old_or_junk_pose_shows_nobody() {
    let mut s = open_owned("junk");
    let at = floor(&mut s);
    let mut rx = join_owned(&mut s, at);
    s.message(1, ToServer::Pose { at, blob: pose_at_tick(50).blob() });
    let shown = s.players[&1].pose_n;
    // time enough for that pose to be old, then commands with poses the others would not draw
    s.started -= Duration::from_millis(300);
    let whole = pose_at_tick(51).blob();
    for blob in [vec![7; 233], vec![0; 40], whole[..whole.len() - 1].to_vec(), pose_at_tick(50).blob(), pose_at_tick(49).blob()] {
        let first = next_seq(&s, 1);
        send(&mut s, 1, first, vec![forward(); 4]);
        s.message(1, ToServer::Pose { at, blob });
        s.fast_step(TICK);
        s.started -= Duration::from_millis(300);
        s.fast_step(TICK);
        assert_eq!((pos(&s, 1), s.players[&1].pose_n), (at, shown), "moved, or was sent on, unseen");
    }
    // the next whole one does
    let first = next_seq(&s, 1);
    send(&mut s, 1, first, vec![forward(); 4]);
    s.message(1, ToServer::Pose { at, blob: whole });
    s.fast_step(TICK);
    assert!(pos(&s, 1)[2] > at[2]);
    assert_eq!(s.players[&1].pose_n, shown + 1);
    assert!(corrects(&mut rx).is_empty());
}

/// A client at 2 or 3 frames a second sends each frame's quarter second of steps at once, then its
/// pose. All of them are walked, though the last of them wait until that pose is no longer fresh.
#[test]
fn authoritative_move_two_or_three_frames_a_second_lose_no_command() {
    for frame_ticks in [8, 13] {
        let mut s = open_owned(&format!("slow-{frame_ticks}"));
        let at = floor(&mut s);
        let mut rx = join_owned(&mut s, at);
        let mut c = Client::new(at);
        for _ in 0..6 {
            c.cmds(&mut s, 1, &[forward(); 15]);
            show(&mut s, 1, at);
            for _ in 0..frame_ticks {
                s.started -= Duration::from_secs_f32(TICK);
                s.fast_step(TICK);
            }
        }
        assert_eq!(s.walk_window().dropped, 0, "{frame_ticks} ticks a frame");
        assert!(metres(pos(&s, 1), c.st.body.pos) < 0.01, "server {:?}, client {:?}", pos(&s, 1), c.st.body.pos);
        assert!(corrects(&mut rx).is_empty());
    }
}

/// Commands that wait past the pose's life are still walked when they came with it, and not when they
/// came after it.
#[test]
fn authoritative_move_a_pose_shows_the_commands_that_came_with_it_however_long_they_wait() {
    let mut s = open_owned("wait");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    send(&mut s, 1, 1, vec![forward(); 6]);
    show(&mut s, 1, at);
    send(&mut s, 1, 7, vec![forward(); 2]);
    s.started -= Duration::from_millis(300);
    s.fast_step(TICK);
    assert_eq!((walk(&s, 1).acked, walk(&s, 1).queue.len()), (6, 2));
}

/// The push a client says it felt is the push its body is given, so a body the server would have
/// pushed otherwise still ends where the client's does (vox-1eg.18).
#[test]
fn walk_shadow_a_felt_push_is_walked_as_the_client_walked_it() {
    use vox_core::movement::{push_of, quantise_push};
    let mut s = open("felt");
    let at = floor(&mut s);
    let near = [at[0] + 1.0, at[1], at[2]];
    let _rx = (join_one(&mut s, 1, at), join_one(&mut s, 2, near));
    let q = quantise_push([-1.7, 0.6], s.cfg.scale());
    let mut want = at;
    for _ in 0..3 {
        let v = push_of(q, s.cfg.scale());
        want = [want[0] + v[0] / 60.0, want[1], want[2] + v[1] / 60.0];
    }
    send(&mut s, 1, 1, vec![MoveCmd::default(); 3]);
    s.message(1, ToServer::Pose { at: want, blob: shown_pose().blob_with(&vox_core::pose::Felt::new(1, vec![q; 3])) });
    s.fast_step(TICK);
    assert!(metres(pos(&s, 1), want) < 1e-4, "{:?} for {want:?}", pos(&s, 1));
    let w = s.walk_window();
    assert_eq!((w.pushed, w.corrections, w.reseeds), (3, 0, 0), "walked there, not put there");
    // what is sent on to the others is the pose alone
    assert!(vox_core::pose::Sent::read(&s.players[&1].blob).is_some_and(|p| p.felt.is_none()));
    // the next commands wait for what was felt at them, and no longer than a moment
    let here = pos(&s, 1);
    send(&mut s, 1, 4, vec![MoveCmd::default()]);
    s.fast_step(TICK);
    assert_eq!((pos(&s, 1), walk(&s, 1).queue.len()), (here, 1));
    for _ in 0..3 {
        s.fast_step(TICK);
    }
    assert!(walk(&s, 1).queue.is_empty(), "walked with the server's own push");
}

#[test]
fn walk_shadow_a_felt_push_needs_somebody_near_and_is_never_more_than_a_push() {
    let mut s = open("felt-alone");
    let at = floor(&mut s);
    let _rx = join(&mut s, 1, at);
    let felt = vox_core::pose::Felt::new(1, vec![[-128, -128]; 3]);
    send(&mut s, 1, 1, vec![MoveCmd::default(); 3]);
    s.message(1, ToServer::Pose { at, blob: shown_pose().blob_with(&felt) });
    s.fast_step(TICK);
    assert_eq!(pos(&s, 1), at, "nobody is near enough to push");
    let v = vox_core::movement::push_of([-128, -128], s.cfg.scale());
    assert!(v[0].hypot(v[1]) <= s.cfg.scale().blocks(vox_core::movement::PUSH_MAX_M) + 1e-4, "{v:?}");
}

/// A stream numbered back behind an old pose is a new one: the pose does not show it, so nobody walks on
/// unseen by counting again.
#[test]
fn authoritative_move_an_old_pose_does_not_show_a_stream_that_starts_again() {
    let mut s = open_owned("back");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    send(&mut s, 1, 1000, vec![forward(); 4]);
    show(&mut s, 1, at);
    s.fast_step(TICK);
    let here = pos(&s, 1);
    assert!(here[2] > at[2]);
    s.started -= Duration::from_millis(300);
    for k in 0..10 {
        send(&mut s, 1, 500 + k * 4, vec![forward(); 4]);
        s.started -= Duration::from_millis(100);
        s.fast_step(TICK);
    }
    assert_eq!(pos(&s, 1), here, "walked on with no pose");
}

/// A push the client says it felt is walked only if somebody was where they could have given it.
#[test]
fn walk_shadow_a_felt_push_from_the_wrong_side_or_level_is_not_walked() {
    use vox_core::movement::quantise_push;
    for (name, off, ok) in [("west", [-1.5, 0.0], true), ("east", [1.5, 0.0], false), ("above", [-1.5, 9.0], false), ("far", [-9.0, 0.0], false)] {
        let mut s = open(&format!("felt-{name}"));
        let at = floor(&mut s);
        let other = [at[0] + off[0], at[1] + off[1], at[2]];
        let _rx = (join_one(&mut s, 1, at), join_one(&mut s, 2, other));
        let q = quantise_push([2.0, 0.0], s.cfg.scale());
        send(&mut s, 1, 1, vec![MoveCmd::default(); 3]);
        s.message(1, ToServer::Pose { at, blob: shown_pose().blob_with(&vox_core::pose::Felt::new(1, vec![q; 3])) });
        s.fast_step(TICK);
        assert_eq!(pos(&s, 1)[0] > at[0], ok, "{name}: {:?} from {at:?}", pos(&s, 1));
    }
}

/// Arriving in a world stops the client for a moment, and the steps of that time come at once: time has
/// passed for them, so all are walked (vox-hhr). A flood still gets no further than the clock.
#[test]
fn authoritative_move_the_steps_of_a_hitch_are_walked_and_a_flood_is_not() {
    let mut s = open_owned("hitch");
    let at = floor(&mut s);
    let _rx = join_owned(&mut s, at);
    let mut c = Client::new(at);
    c.cmds(&mut s, 1, &[forward(); 4]);
    show(&mut s, 1, at);
    s.fast_step(TICK);
    for _ in 0..10 {
        s.fast_step(TICK);
    }
    c.cmds(&mut s, 1, &[forward(); 24]);
    show(&mut s, 1, at);
    for _ in 0..3 {
        s.fast_step(TICK);
    }
    assert_eq!(s.walk_window().dropped, 0);
    assert!(metres(pos(&s, 1), c.st.body.pos) < 0.01, "server {:?}, client {:?}", pos(&s, 1), c.st.body.pos);
    // later on, standing still saves up no more than the usual slack: no dodging by holding steps back
    for _ in 0..250 {
        s.fast_step(TICK);
    }
    let (here, next) = (walk(&s, 1).acked, next_seq(&s, 1));
    send(&mut s, 1, next, vec![forward(); 120]);
    show(&mut s, 1, at);
    s.fast_step(TICK);
    assert!(walk(&s, 1).acked - here <= 120);
    let walked = metres(pos(&s, 1), c.st.body.pos);
    assert!(walked < 4.5 * (BANK_SLACK + 3.0) / 60.0 + 0.1, "went {walked} m");
}
