//! Position history and rewind (`world/fast.rs`, `vox_core::history`): each player's place per fast
//! tick and each agent's per agent tick, looked up by the world clock; a `Correct` or a waypoint trip
//! empties a ring, and a jump no body could make is a step in it, not interpolated across.
//! No socket: messages go through `message`, the history is filled by hand with times relative to
//! `clock_s()`.

use crate::agents::tick::AgentWorld;
use crate::world::*;
use vox_core::agent::Agent;
use vox_core::combat::Who;
use vox_core::entity::Waypoint;
use vox_core::history::{MAX_REWIND_S, PosRing};
use vox_core::moves::MAX_SPEED;
use vox_format::level::AgentFiles;

/// Where the test player stands.
const AT: [f32; 3] = [0.5, 3.0, 0.5];

fn open(name: &str, trust: bool) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-rewind-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    c.trust_moves = trust;
    WorldState::open(c).unwrap()
}

/// A world with damage on, so a death runs `health_died`.
fn open_damage(name: &str) -> WorldState {
    let mut s = open(name, true);
    s.seq += 1;
    let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
    s.entities.put(s.seq, 0, "unit".into(), None, None, settings).expect("settings");
    s.refresh_from_entities();
    s
}

fn join(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(conn + 100), Some(at), None);
    rx
}

/// Fills the ring of `conn` with `n` samples 0.04 s apart, the newest at `newest_s`, one block
/// apart along x (the newest at x = `n - 1`). Returns the time of the newest.
fn fill(s: &mut WorldState, conn: u64, n: usize, newest_s: f64) -> f64 {
    let fastest = s.fastest_speed();
    let ring = &mut s.players.get_mut(&conn).unwrap().history;
    for i in 0..n {
        ring.push(newest_s - 0.04 * (n - 1 - i) as f64, [i as f32, 3.0, 0.5], fastest);
    }
    newest_s
}

fn at_of(s: &WorldState, who: Who, at_s: f64) -> Option<[f32; 3]> {
    s.rewound(at_s).into_iter().find(|(w, _)| *w == who).map(|(_, p)| p)
}

#[test]
fn rewind_finds_a_player_where_they_were() {
    let mut s = open("find", true);
    let _rx = join(&mut s, 1, AT);
    let id = s.players[&1].id;
    // a position per 0.04 s, 1 block apart, the newest just now: x = 10 at `now`
    let now = s.clock_s();
    fill(&mut s, 1, 11, now);
    s.players.get_mut(&1).unwrap().at = Some([10.0, 3.0, 0.5]);
    let back = at_of(&s, Who::Player(id), now - 0.12).expect("the player is a body");
    assert!((back[0] - 7.0).abs() < 1e-3, "0.12 s ago is 3 blocks behind: {back:?}");
    // between two samples
    let mid = at_of(&s, Who::Player(id), now - 0.10).unwrap();
    assert!((mid[0] - 7.5).abs() < 1e-3, "{mid:?}");
}

#[test]
fn rewind_a_request_far_back_is_clamped_to_the_window() {
    let mut s = open("clamp", true);
    let _rx = join(&mut s, 1, AT);
    let id = s.players[&1].id;
    // 0.6 s of samples, 25 blocks a second: x says how long ago, so the clamp shows in x
    let now = s.clock_s();
    {
        let fastest = s.fastest_speed();
        let p = s.players.get_mut(&1).unwrap();
        for i in 0..=15 {
            let t = now - 0.6 + 0.04 * f64::from(i);
            p.history.push(t, [((t - (now - 0.6)) * 25.0) as f32, 3.0, 0.5], fastest);
        }
        p.at = Some([15.0, 3.0, 0.5]);
    }
    // `rewound` reads the clock itself, somewhere between these two reads, however busy the machine
    // is: 10 s back (and MAX_REWIND_S before `now`) must both come out MAX_REWIND_S before that
    let x = |t: f64| ((t - MAX_REWIND_S - (now - 0.6)) * 25.0) as f32;
    for ask in [now - 10.0, now - MAX_REWIND_S] {
        let before = s.clock_s();
        let got = at_of(&s, Who::Player(id), ask).expect("clamped, not dropped");
        let after = s.clock_s();
        assert!(got[0] >= x(before) - 1e-3 && got[0] <= x(after) + 1e-3, "asked {ask}: {got:?}, wanted x in {}..={}", x(before), x(after));
    }
    // a time in the future is now, not later
    let ahead = at_of(&s, Who::Player(id), now + 10.0).unwrap();
    assert!(ahead[0] > 14.0, "{ahead:?}");
    // a time that is no number is now
    assert!(at_of(&s, Who::Player(id), f64::NAN).unwrap()[0] > 14.0);
}

#[test]
fn rewind_a_player_with_an_empty_ring_is_returned_at_the_current_position() {
    let mut s = open("empty", true);
    let _a = join(&mut s, 1, AT);
    let _b = join(&mut s, 2, [4.5, 3.0, 4.5]);
    let (a, b) = (s.players[&1].id, s.players[&2].id);
    assert!(s.players[&1].history.is_empty(), "a joiner starts with an empty ring");
    let now = s.clock_s();
    fill(&mut s, 2, 5, now);
    let got = s.rewound(now - 0.1);
    assert_eq!(got.iter().find(|(w, _)| *w == Who::Player(a)).map(|(_, p)| *p), Some(AT), "not dropped");
    assert!(got.iter().any(|(w, _)| *w == Who::Player(b)));
    // a time older than the ring holds is the current place, too
    s.players.get_mut(&2).unwrap().at = Some([9.0, 3.0, 9.0]);
    assert_eq!(at_of(&s, Who::Player(b), now - 0.45), Some([9.0, 3.0, 9.0]));
}

#[test]
fn rewind_a_witness_and_the_dead_are_not_bodies() {
    let mut s = open("kinds", true);
    let _a = join(&mut s, 1, AT);
    let _b = join(&mut s, 2, AT);
    let _c = join(&mut s, 3, AT);
    let a = s.players[&1].id;
    s.players.get_mut(&2).unwrap().dead = true;
    s.players.get_mut(&3).unwrap().witness = true;
    let got: Vec<Who> = s.rewound(s.clock_s()).into_iter().map(|(w, _)| w).collect();
    assert_eq!(got, vec![Who::Player(a)]);
}

#[test]
fn rewind_the_fast_tick_records_each_players_place_by_the_world_clock() {
    let mut s = open("tick", true);
    let _rx = join(&mut s, 1, AT);
    assert!(s.players[&1].history.is_empty());
    let before = s.clock_s();
    s.fast_step(0.04);
    s.fast_step(0.04);
    let ring = &s.players[&1].history;
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.at(s.clock_s()), Some(AT), "a sample on the world clock");
    assert_eq!(ring.at(before - 0.01), None, "nothing from before the tick");
    // a ring never grows past its capacity
    for _ in 0..100 {
        s.fast_step(0.04);
    }
    assert_eq!(s.players[&1].history.len(), vox_core::history::CAPACITY);
}

fn ring_len(s: &WorldState, conn: u64) -> usize {
    s.players[&conn].history.len()
}

fn full_ring(s: &mut WorldState, conn: u64) {
    let now = s.clock_s();
    fill(s, conn, 6, now);
    assert_eq!(ring_len(s, conn), 6);
}

#[test]
fn rewind_a_pose_that_is_refused_empties_the_ring() {
    // message.rs: a far pose from a player is refused and corrected
    let mut s = open("pose", false);
    let mut rx = join(&mut s, 1, AT);
    full_ring(&mut s, 1);
    s.message(1, ToServer::Pose { at: [400.5, AT[1], 400.5], blob: vec![] });
    assert_eq!(ring_len(&s, 1), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { .. })));
}

#[test]
fn rewind_a_respawn_empties_the_ring() {
    // message.rs: a respawn in a world with no Limbo
    let mut s = open("respawn", true);
    let mut rx = join(&mut s, 1, AT);
    full_ring(&mut s, 1);
    s.message(1, ToServer::Respawn);
    assert_eq!(ring_len(&s, 1), 0);
    let spawn = s.spawn;
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { at } if *at == spawn)));
}

#[test]
fn rewind_a_law_eject_empties_the_ring() {
    use vox_core::rules::{Area, Effect, Law, Rules, Verb, Zone};
    // laws.rs: `eject`
    let mut s = open("eject", true);
    s.laws = Rules { preset: None, zones: vec![Zone { name: "vault".into(), area: Area::Rect { min: [4, 0], max: [8, 8] }, owners: vec![], preset: None, laws: vec![Law::new(Verb::Build, Effect::Eject)] }] };
    let mut rx = join(&mut s, 1, AT);
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    full_ring(&mut s, 1);
    s.message(1, ToServer::Edit { id: 1, cell: [5, 3, 2], block: 2 });
    assert_eq!(ring_len(&s, 1), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { .. })));
}

#[test]
fn rewind_a_refused_flight_empties_the_ring() {
    use vox_core::rules::{Area, Effect, Law, Rules, Verb, Zone};
    // laws.rs: `laws_flight`
    let mut s = open("fly", true);
    s.laws = Rules { preset: None, zones: vec![Zone { name: "vault".into(), area: Area::Rect { min: [4, 0], max: [8, 8] }, owners: vec![], preset: None, laws: vec![Law::new(Verb::Fly, Effect::Refuse)] }] };
    let mut rx = join(&mut s, 1, AT);
    s.players.get_mut(&1).unwrap().fly.ground = Some([5.5, 3.0, 2.5]);
    full_ring(&mut s, 1);
    let up = [5.5, 40.0, 2.5];
    for t in [0.0, 1.0, 2.0] {
        s.laws_flight(1, up, t);
    }
    assert_eq!(ring_len(&s, 1), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { .. })));
}

#[test]
fn rewind_a_death_without_limbo_empties_the_ring() {
    // health.rs: `health_died`
    let mut s = open_damage("death");
    let mut rx = join(&mut s, 1, AT);
    drain(&mut rx);
    full_ring(&mut s, 1);
    s.hurt(1, 20);
    assert_eq!(ring_len(&s, 1), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { .. })));
}

#[test]
fn rewind_a_script_move_empties_the_ring() {
    // scripts.rs: `script_move`
    let mut s = open("script", true);
    let mut rx = join(&mut s, 1, AT);
    full_ring(&mut s, 1);
    let id = s.players[&1].id;
    s.script_move(id, [2.5, 3.0, 2.5]);
    assert_eq!(ring_len(&s, 1), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Correct { at } if *at == [2.5, 3.0, 2.5])));
}

#[test]
fn rewind_a_waypoint_trip_never_gives_a_place_between_the_two() {
    // waypoints.rs `go_to` moves the player with no `Correct`, and empties the ring itself
    const WELL: [f32; 3] = [40.5, 3.0, 0.5];
    const RIDGE: [f32; 3] = [400.5, 3.0, 300.5];
    let mut s = open("trip", true);
    let mut rx = join(&mut s, 1, AT);
    let id = s.players[&1].id;
    let [well, ridge] = [("Old well", WELL), ("Ridge", RIDGE)].map(|(name, at)| {
        s.seq += 1;
        s.entities.put(s.seq, 0, "unit".into(), None, None, Component::Waypoint(Waypoint { name: name.into(), at, yaw: 0.0 })).expect("waypoint")
    });
    // standing at the well, the newest sample a little while ago
    let left = s.clock_s() - 0.1;
    let fastest = s.fastest_speed();
    let p = s.players.get_mut(&1).unwrap();
    p.at = Some(WELL);
    p.found.ids.extend([well, ridge]);
    for i in (0..6).rev() {
        p.history.push(left - 0.04 * f64::from(i), WELL, fastest);
    }
    drain(&mut rx);
    s.message(1, ToServer::GoTo { to: ridge });
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Arrived { at, .. } if *at == RIDGE)));
    s.fast_step(0.04);
    let now = s.clock_s();
    for i in 0..=50 {
        let got = at_of(&s, Who::Player(id), now - 0.01 * f64::from(i)).unwrap();
        assert!(got == WELL || got == RIDGE, "{i}0 ms ago: {got:?} is between the two");
    }
    assert_eq!(ring_len(&s, 1), 1, "only the arrival is left");
}

#[test]
fn rewind_a_pose_far_away_that_is_taken_is_a_step_in_the_ring() {
    // `--trust-moves` (the control page's goto): accepted, so no `Correct`
    let mut s = open("goto", true);
    let _rx = join(&mut s, 1, AT);
    let id = s.players[&1].id;
    full_ring(&mut s, 1);
    let left = s.clock_s();
    let far = [400.5, AT[1], 400.5];
    s.message(1, ToServer::Pose { at: far, blob: vec![] });
    s.fast_step(0.04);
    assert_eq!(ring_len(&s, 1), 7, "the past is kept");
    let now = s.clock_s();
    assert_eq!(s.players[&1].history.at(now), Some(far));
    for i in 0..=20 {
        let t = left - 0.1 + (now - (left - 0.1)) * f64::from(i) / 20.0;
        let got = at_of(&s, Who::Player(id), t).unwrap();
        assert!(got == far || got[0] <= 5.0, "{got:?} is between the two");
    }
}

#[test]
fn rewind_the_fastest_legal_flight_and_fall_are_interpolated() {
    let mut s = open("fastest", true);
    let _rx = join(&mut s, 1, AT);
    let (flight, fall) = (s.cfg.scale().blocks(MAX_SPEED), s.fastest_speed());
    let mut at = AT;
    // each sample's place, and the clock either side of the tick that took it
    let mut taken = Vec::new();
    for _ in 0..10 {
        // a tick's worth of flying sideways while falling as fast as the check takes
        at[0] += flight * 0.04;
        at[1] -= fall * 0.04;
        s.players.get_mut(&1).unwrap().at = Some(at);
        std::thread::sleep(std::time::Duration::from_millis(2));
        let before = s.clock_s();
        s.fast_step(0.04);
        taken.push((before, at, s.clock_s()));
    }
    assert_eq!(ring_len(&s, 1), 10);
    for pair in taken.windows(2) {
        let ((before, a, after), (next, b, end)) = (pair[0], pair[1]);
        // a machine that stalled past the gap the ring interpolates over proves nothing here
        if end - before > vox_core::history::MAX_EXTRAP_S {
            continue;
        }
        let got = s.players[&1].history.at((after + next) / 2.0).unwrap();
        assert!(got[0] > a[0] && got[0] < b[0] && got[1] < a[1] && got[1] > b[1], "{got:?} is not between {a:?} and {b:?}");
    }
}

#[test]
fn rewind_the_teleport_speed_follows_the_worlds_falling_and_block_size() {
    let mut s = open("speed", true);
    // 70 m/s of falling in 0.25 m blocks
    assert_eq!(s.fastest_speed(), 280.0);
    s.cfg.block_size = 0.5;
    assert_eq!(s.fastest_speed(), 140.0);
    s.applied = serde_json::json!({"falling": {"terminal": 120.0, "max_fall": 130.0}});
    assert_eq!(s.fastest_speed(), 260.0);
}

#[test]
fn rewind_a_correct_for_a_player_who_left_is_skipped() {
    let mut s = open("gone", true);
    s.correct(99, AT);
    assert!(s.players.is_empty());
}

fn drain(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": {}, "blocks": {},
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
const IDLE: &str = r#"{"brain":"idle","version":1,"root":{"wait":1}}"#;
const DEFS: &str = r#"{"version":1,"agents":[
  {"id":"dummy","name":"Dummy","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":10}}]}"#;

#[test]
fn rewind_an_agent_is_kept_by_the_world_clock_and_forgotten_when_it_goes() {
    let mut s = open("agent", true);
    let mut files = std::collections::BTreeMap::new();
    files.insert("agents/defs.json".to_string(), DEFS.to_string());
    files.insert("agents/brains/idle.json".to_string(), IDLE.to_string());
    files.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.agents = AgentWorld::new(AgentFiles::from_sources(files).expect("files"), &s.cfg.palette, None, &s.cfg.palette, "unit");
    for x in -10..10 {
        for z in -10..10 {
            s.world.set([x, 0, z], 2);
        }
    }
    s.seq += 1;
    let agent = Component::Agent(Agent { def: "dummy".into(), home: [0.5, 1.0, 0.5], leash_m: 2.0, params: "{}".into() });
    let eid = s.entities.put(s.seq, 0, "unit".into(), None, None, agent).expect("agent");
    s.agent_step();
    assert!(s.agent_history.is_empty(), "nothing is kept until the world thread records");
    let before = s.clock_s();
    s.record_agents();
    s.record_agents();
    let id = eid.0;
    let ring: &PosRing = s.agent_history.get(&id).expect("a ring for the agent");
    assert_eq!(ring.len(), 2);
    assert!(ring.at(before - 0.01).is_none(), "nothing from before it was recorded");
    let now = s.clock_s();
    let got = at_of(&s, Who::Agent(id), now);
    assert!(got.is_some(), "the agent is a body");
    assert_eq!(got, ring.at(now), "answered from its ring");
    // a place no body could have come from since the last one (a teleport) is a step: the past stays
    let (t, fastest) = (s.clock_s(), s.fastest_speed());
    let (home, far) = (got.unwrap_or_default(), [900.5, 1.0, 900.5]);
    s.agent_history.get_mut(&id).unwrap().push(t, far, fastest);
    assert_eq!(s.agent_history[&id].len(), 3);
    assert_eq!(s.agent_history[&id].at((now + t) / 2.0), Some(home), "no place between the two");
    assert_eq!(s.agent_history[&id].at(t), Some(far));
    // read before the next sample is kept, so a time between the two whatever the thread waits for
    let between = (t + s.clock_s()) / 2.0;
    s.record_agents();
    assert_eq!(s.agent_history[&id].len(), 4);
    assert_eq!(s.agent_history[&id].at(between), Some(far), "back where it is: a step again");
    // a body with no ring is returned where it is, not dropped
    s.agent_history.clear();
    assert!(at_of(&s, Who::Agent(id), now).is_some());
    // gone: its ring goes with it
    s.record_agents();
    assert!(s.agent_history.contains_key(&id));
    s.agents = AgentWorld::new(AgentFiles::default(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    s.record_agents();
    assert!(s.agent_history.is_empty(), "no agent, no ring");
}
