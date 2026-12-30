//! Where combat meets movement and time (A18): the bodies asked for at a past time, a blow's
//! knock-back on a body the server owns, and combat's step on the fast tick.

use super::shown_blob;
use crate::agents::tick::AgentWorld;
use crate::world::combat::BodyView;
use crate::world::fast::FAST_DT_MAX;
use crate::world::walk::Walk;
use crate::world::*;
use vox_core::agent::Agent;
use vox_core::combat::{Body, Hit, Shot, ShotSpawn, Who};
use vox_core::entity::EntityId;
use vox_core::movement::MoveCmd;
use vox_core::wire::CombatEvent;
use vox_format::level::AgentFiles;

const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": {}, "blocks": {},
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
const MELEE: &str = r#"{"brain":"melee","version":1,"root":{"ability":"cleave"}}"#;
const IDLE: &str = r#"{"brain":"idle","version":1,"root":{"wait":1}}"#;
const DEFS: &str = r#"{"version":1,"agents":[
  {"id":"beast","name":"Beast","look":"none","profile":"walker","brain":"melee","speed":1.5,
   "combat":{"hp":10,"abilities":["cleave"]}},
  {"id":"dummy","name":"Dummy","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":10}}]}"#;

const HOME: [f32; 3] = [0.5, 1.0, 0.5];
const NEAR: [f32; 3] = [0.5, 1.0, 6.5];
const CHEST: [f32; 3] = [0.5, 4.0, 0.5];

fn files() -> AgentFiles {
    let mut s = std::collections::BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.to_string());
    s.insert("agents/brains/melee.json".to_string(), MELEE.to_string());
    s.insert("agents/brains/idle.json".to_string(), IDLE.to_string());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    AgentFiles::from_sources(s).expect("the agent files parse")
}

/// A stone floor with damage on and one agent of `def` at `HOME`; `owned` is `--authoritative-moves`.
fn arena(name: &str, def: &str, owned: bool) -> (WorldState, EntityId) {
    let dir = std::env::temp_dir().join(format!("vox-combat-seams-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&db);
    let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "seams".into();
    c.edit_rate = 20.0;
    c.authoritative_moves = owned;
    // a walk for a player the server does not own too: the seams must leave it alone
    c.shadow_walk = true;
    let mut s = WorldState::open(c).unwrap();
    s.seq += 1;
    let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
    s.entities.put(s.seq, 0, "unit".into(), None, None, settings).expect("settings");
    s.refresh_from_entities();
    s.agents = AgentWorld::new(files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    for x in -30..30 {
        for z in -30..30 {
            s.world.set([x, 0, z], 2);
        }
    }
    let id = place(&mut s, def, HOME);
    (s, id)
}

fn place(s: &mut WorldState, def: &str, home: [f32; 3]) -> EntityId {
    s.seq += 1;
    let agent = Component::Agent(Agent { def: def.into(), home, leash_m: 2.0, params: "{}".into() });
    s.entities.put(s.seq, 0, "unit".into(), None, None, agent).expect("agent")
}

/// Joins `conn`, signed in, at `at`. The receiver must live as long as the test.
fn join(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(conn + 100), Some(at), None);
    s.players.get_mut(&conn).unwrap().at = Some(at);
    rx
}

/// The agents' tick and then a fast tick, `n` times.
fn tick(s: &mut WorldState, n: u32) {
    for _ in 0..n {
        s.agent_step();
        s.fast_step(0.1);
    }
}

fn events(rx: &mut mpsc::Receiver<Message>) -> Vec<CombatEvent> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Combat(v)) = wire::decode(&b)
        {
            out.extend(v);
        }
    }
    out
}

fn hits_on_players(ev: &[CombatEvent]) -> usize {
    ev.iter().filter(|e| matches!(e, CombatEvent::Hit { to: Who::Player(_), .. })).count()
}

fn player_hp(s: &WorldState, conn: u64) -> u8 {
    s.players[&conn].health.as_ref().expect("health").hp()
}

fn walk(s: &WorldState, conn: u64) -> &Walk {
    s.players[&conn].walk.as_ref().expect("a walk")
}

fn body_of(bodies: &[Body], who: Who) -> Body {
    *bodies.iter().find(|b| b.who == who).expect("the body is listed")
}

/// Puts samples in `conn`'s ring every 0.05 s from `now - 0.6`: x grows a block a sample.
fn past(s: &mut WorldState, conn: u64, now: f64) {
    let fastest = s.fastest_speed();
    let p = s.players.get_mut(&conn).unwrap();
    p.history.clear();
    for k in 0..=12 {
        p.history.push(now - 0.6 + 0.05 * f64::from(k), [k as f32, 1.0, 6.5], fastest);
    }
}

#[test]
fn combat_seams_bodies_rewound() {
    let (mut s, id) = arena("rewound", "dummy", false);
    let _a = join(&mut s, 1, [12.0, 1.0, 6.5]);
    let _b = join(&mut s, 2, [3.5, 1.0, 9.5]);
    tick(&mut s, 2);
    let (a, b) = (Who::Player(s.players[&1].id), Who::Player(s.players[&2].id));
    let now = s.clock_s();
    past(&mut s, 1, now);
    s.players.get_mut(&2).unwrap().history.clear();
    let fastest = s.fastest_speed();
    let ring = s.agent_history.entry(id.0).or_default();
    ring.clear();
    // a sample each 0.1 s, as the agents' tick takes them: from x = 4.5 to HOME
    for k in 0..=5u8 {
        ring.push(now - 0.5 + 0.1 * f64::from(k), [4.5 - 0.8 * f32::from(k), 1.0, 0.5], fastest);
    }
    let current = s.bodies(s.clock_s());

    // 0.12 s ago is between the samples at x = 9 and x = 10
    let then = s.bodies(now - 0.12);
    assert_eq!(then.len(), current.len());
    let got = body_of(&then, a);
    assert!((got.feet[0] - 9.6).abs() < 1e-3, "{:?}", got.feet);
    let as_now = body_of(&current, a);
    assert_eq!((got.half, got.height), (as_now.half, as_now.height), "only the feet move");
    // an agent is rewound too: 0.38 s of the 0.5 s from x = 4.5 to 0.5
    let agent = body_of(&then, Who::Agent(id.0));
    assert!((agent.feet[0] - (4.5 - 4.0 * 0.76)).abs() < 1e-3, "{:?}", agent.feet);
    // no samples: at its place now, not left out
    assert_eq!(body_of(&then, b), body_of(&current, b));

    // a very old time is held to the rewind window: 0.5 s back, x = 2 at that moment
    let before = s.clock_s();
    let old = body_of(&s.bodies(now - 100.0), a).feet[0];
    let after = s.clock_s();
    let at = |t: f64| ((t - vox_core::history::MAX_REWIND_S - (now - 0.6)) * 20.0).min(12.0) as f32;
    assert!(old >= at(before) - 1e-3 && old <= at(after) + 1e-3, "{old} not in {}..{}", at(before), at(after));
}

#[test]
fn combat_seams_now_is_current() {
    let (mut s, id) = arena("now", "dummy", false);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, [3.5, 1.0, 9.5]);
    tick(&mut s, 2);
    let now = s.clock_s();
    // the newest sample (x = 12, taken now) is older than where the last pose put them
    past(&mut s, 1, now);
    s.players.get_mut(&1).unwrap().at = Some([13.0, 1.0, 6.5]);
    // just corrected (an empty ring), and just joined
    let at = [7.5, 1.0, 9.5];
    s.players.get_mut(&2).unwrap().at = Some(at);
    s.correct(2, at);
    let _c = join(&mut s, 3, [-3.5, 1.0, 9.5]);
    assert!(s.players[&2].history.is_empty() && s.players[&3].history.is_empty());

    let got = s.bodies(s.clock_s());
    assert_eq!(got.len(), 4);
    for conn in 1..=3u64 {
        let p = &s.players[&conn];
        assert_eq!(body_of(&got, Who::Player(p.id)).feet, p.at.unwrap(), "player {conn}");
        assert_eq!(body_of(&s.bodies_now(), Who::Player(p.id)).feet, p.at.unwrap(), "player {conn}, asked for as now");
    }
    let agent = s.agents.agents.bodies();
    assert_eq!(body_of(&got, Who::Agent(id.0)), body_of(&agent, Who::Agent(id.0)));
    // and a past time still lists the empty rings, where they stand
    let then = s.bodies(now - 0.3);
    assert_eq!(then.len(), 4);
    for conn in 2..=3u64 {
        let p = &s.players[&conn];
        assert_eq!(body_of(&then, Who::Player(p.id)).feet, p.at.unwrap(), "player {conn}");
    }
}

/// A blow from the agent `id` on `conn`'s player, pushing them `knock` blocks.
fn blow(s: &mut WorldState, conn: u64, id: EntityId, amount: u8, knock: [f32; 3]) {
    let (who, at) = (Who::Player(s.players[&conn].id), s.players[&conn].at.unwrap());
    s.apply_hit(Who::Agent(id.0), &Hit { who, amount, knock, slow: None }, at);
}

/// Lets `conn`'s body stand through `n` fast ticks: idle commands, then the pose that shows them.
fn stand(s: &mut WorldState, conn: u64, n: u32) {
    for _ in 0..n {
        let w = walk(s, conn);
        let first = w.queue.back().map_or(w.acked, |&(n, _)| n).wrapping_add(1);
        let at = w.state.body.pos;
        s.message(conn, ToServer::Input { first, cmds: vec![MoveCmd::default(); 2] });
        s.message(conn, ToServer::Pose { at, blob: shown_blob() });
        s.fast_step(0.04);
    }
}

#[test]
fn combat_seams_impulse_moves_an_authoritative_body() {
    let (mut s, id) = arena("impulse", "dummy", true);
    let mut rx = join(&mut s, 1, NEAR);
    assert!(walk(&s, 1).owned);
    stand(&mut s, 1, 5);
    let from = walk(&s, 1).state.body.pos;
    assert_eq!(walk(&s, 1).state.move_v, [0.0; 2]);
    while rx.try_recv().is_ok() {}

    blow(&mut s, 1, id, 1, [0.0, 0.0, 4.0]);
    let v = walk(&s, 1).state.move_v;
    assert!(v[0] == 0.0 && v[1] > 0.0, "{v:?}");

    stand(&mut s, 1, 15);
    let to = walk(&s, 1).state.body.pos;
    assert!((to[2] - from[2] - 4.0).abs() < 0.2 && (to[0] - from[0]).abs() < 1e-3, "{from:?} to {to:?}");
    assert_eq!(s.players[&1].at, Some(to));
    let mut told = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Moved { at, .. }) = wire::decode::<ToClient>(&b)
        {
            told.push(at);
        }
    }
    assert_eq!(told.last(), Some(&to), "the client is told where the blow left it");
}

#[test]
fn combat_seams_many_blows_carry_no_farther_than_the_longest_knock() {
    let (mut s, id) = arena("impulse-cap", "dummy", true);
    let _rx = join(&mut s, 1, NEAR);
    stand(&mut s, 1, 5);
    let from = walk(&s, 1).state.body.pos;
    let size = s.cfg.block_size;

    // straight up does nothing: no blow lifts
    blow(&mut s, 1, id, 1, [0.0, 40.0, 0.0]);
    assert_eq!((walk(&s, 1).state.move_v, walk(&s, 1).state.vy), ([0.0; 2], 0.0));
    // one huge blow, then several more in the same step
    blow(&mut s, 1, id, 1, [0.0, 0.0, f32::MAX]);
    let one = walk(&s, 1).state.move_v[1];
    assert!(one.is_finite() && one > 0.0, "{one}");
    for _ in 0..5 {
        blow(&mut s, 1, id, 1, [0.0, 0.0, 400.0]);
    }
    let v = walk(&s, 1).state.move_v;
    assert!(v[0] == 0.0 && (v[1] - one).abs() < 1e-3, "{v:?} past {one}");

    stand(&mut s, 1, 20);
    let far = (walk(&s, 1).state.body.pos[2] - from[2]) * size;
    let most = vox_core::combat::ability::KNOCK_MAX_M;
    assert!((far - most).abs() < 0.1, "{far} m, not {most} m");
}

/// A one-block stone wall across z = `z`.
fn wall(s: &mut WorldState, z: i32, block: u16) {
    for x in -4..5 {
        for y in 1..10 {
            s.world.set([x, y, z], block);
        }
    }
}

#[test]
fn combat_seams_the_longest_step_skips_no_wall_and_no_body() {
    let (mut s, id) = arena("long-step", "dummy", false);
    let mut rx = join(&mut s, 1, NEAR);
    // the fastest a projectile may be (60 m/s): 60 blocks in the longest fast step
    let spawn = ShotSpawn { from: [0.5, 4.0, -10.5], vel: [0.0, 0.0, 240.0], radius: 0.1, range: 256.0, gravity: 0.0, ability: "shoot".into() };
    let full = vox_core::health::MAX_HP;

    wall(&mut s, 2, 2);
    s.agents.combat.shots.push(Shot::spawn(98, Who::Agent(id.0), &spawn));
    s.fast_step(FAST_DT_MAX);
    assert!(s.agents.combat.shots.is_empty());
    let ev = events(&mut rx);
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::ShotGone { at, hit: true, .. } if at[2] <= 2 * 16)), "stopped at the wall: {ev:?}");
    assert_eq!(player_hp(&s, 1), full);

    wall(&mut s, 2, 0);
    s.agents.combat.shots.push(Shot::spawn(99, Who::Agent(id.0), &spawn));
    s.fast_step(FAST_DT_MAX);
    assert!(s.agents.combat.shots.is_empty());
    assert_eq!(hits_on_players(&events(&mut rx)), 1);
    assert!(player_hp(&s, 1) < full);
}

#[test]
fn combat_seams_a_due_wind_up_goes_before_a_new_use() {
    let (mut s, _id) = arena("order", "dummy", false);
    let _rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let use_of = |id: &str, seq: u16| ToServer::Ability { id: id.into(), aim: CHEST, target: None, seq };
    // power_shot: a 0.6 s wind-up and no recovery
    s.message_at(1, use_of("power_shot", 1), 1.0);
    for _ in 0..5 {
        s.agent_step();
    }
    // not yet due: its player may not act
    s.message_at(1, use_of("shoot", 2), 2.0);
    assert!(s.agents.combat.shots.is_empty());
    assert_eq!(s.agents.combat.pending.len(), 1);
    // due by the combat clock, and no fast tick since
    s.agent_step();
    s.message_at(1, use_of("shoot", 3), 3.0);
    let shots: Vec<&str> = s.agents.combat.shots.iter().map(|shot| shot.ability.as_str()).collect();
    assert_eq!(shots, ["power_shot", "shoot"]);
    assert!(s.agents.combat.pending.is_empty());
}

#[test]
fn combat_seams_impulse_is_ignored_with_the_flag_off() {
    let (mut s, id) = arena("impulse-off", "dummy", false);
    let _rx = join(&mut s, 1, NEAR);
    assert!(!walk(&s, 1).owned);
    let before = walk(&s, 1).state;
    blow(&mut s, 1, id, 1, [0.0, 0.0, 4.0]);
    assert_eq!(walk(&s, 1).state, before);
    assert_eq!(s.players[&1].at, Some(NEAR));
    assert_eq!(player_hp(&s, 1), vox_core::health::MAX_HP - 1, "the blow itself landed");
}

#[test]
fn combat_seams_a_lethal_blow_does_not_push_the_respawned() {
    let (mut s, id) = arena("impulse-dead", "dummy", true);
    let _rx = join(&mut s, 1, NEAR);
    s.players.get_mut(&1).unwrap().health.as_mut().unwrap().hurt(18, 0.0);
    blow(&mut s, 1, id, 4, [0.0, 0.0, 4.0]);
    assert_eq!(player_hp(&s, 1), vox_core::health::MAX_HP, "sent back to the spawn");
    assert_eq!(walk(&s, 1).state.move_v, [0.0; 2]);
}

#[test]
fn combat_seams_step_is_the_fast_ticks() {
    let (mut s, id) = arena("fast", "dummy", false);
    let _rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    // slam: a 0.4 s wind-up
    s.message_at(1, ToServer::Ability { id: "slam".into(), aim: CHEST, target: None, seq: 1 }, 1.0);
    assert_eq!(s.agents.combat.pending.len(), 1);
    // a shot that would be a block on after 0.1 s
    let spawn = ShotSpawn { from: [0.5, 30.0, 0.5], vel: [10.0, 0.0, 0.0], radius: 0.1, range: 100.0, gravity: 0.0, ability: "shoot".into() };
    s.agents.combat.shots.push(Shot::spawn(99, Who::Agent(id.0), &spawn));
    for _ in 0..6 {
        s.agent_step();
    }
    assert_eq!(s.agents.combat.pending.len(), 1, "the agent tick resolves nothing");
    assert_eq!(s.agents.agents.hp_of(id), Some(10));
    assert_eq!(s.agents.combat.shots[0].pos, spawn.from, "nor does it fly a shot");
    s.fast_step(0.1);
    assert!(s.agents.combat.pending.is_empty(), "the next fast tick resolves it");
    assert!(s.agents.agents.hp_of(id).unwrap() < 10);
    assert!((s.agents.combat.shots[0].pos[0] - 1.5).abs() < 1e-4, "{:?}", s.agents.combat.shots[0].pos);
}

/// Moves the spawn well out of everyone's reach, so a player who dies is out of the fight.
fn far_spawn(s: &mut WorldState) {
    s.spawn = [25.5, 1.0, 25.5];
}

#[test]
fn combat_seams_a_second_swing_spares_the_respawned() {
    let (mut s, _id) = arena("two-swings", "beast", false);
    place(&mut s, "beast", [-2.5, 1.0, 0.5]);
    far_spawn(&mut s);
    let mut rx = join(&mut s, 1, [-0.5, 1.0, 3.5]);
    s.players.get_mut(&1).unwrap().health.as_mut().unwrap().hurt(18, 0.0);
    // both beasts swing on the same agent tick
    for _ in 0..5 {
        s.agent_step();
        s.fast_step(0.1);
    }
    let ev = events(&mut rx);
    assert_eq!(ev.iter().filter(|e| matches!(e, CombatEvent::Started { who: Who::Agent(_), .. })).count(), 2, "{ev:?}");
    assert_eq!(hits_on_players(&ev), 1, "{ev:?}");
    assert_eq!(player_hp(&s, 1), vox_core::health::MAX_HP);
}

#[test]
fn combat_seams_a_second_shot_spares_the_respawned() {
    let (mut s, id) = arena("two-shots", "dummy", false);
    far_spawn(&mut s);
    let mut rx = join(&mut s, 1, NEAR);
    s.players.get_mut(&1).unwrap().health.as_mut().unwrap().hurt(18, 0.0);
    let from = [NEAR[0], NEAR[1] + 3.0, NEAR[2] - 4.0];
    let spawn = ShotSpawn { from, vel: [0.0, 0.0, 60.0], radius: 0.1, range: 100.0, gravity: 0.0, ability: "shoot".into() };
    for shot in [98, 99] {
        s.agents.combat.shots.push(Shot::spawn(shot, Who::Agent(id.0), &spawn));
    }
    s.fast_step(0.1);
    assert!(s.agents.combat.shots.is_empty());
    let ev = events(&mut rx);
    assert_eq!(hits_on_players(&ev), 1, "{ev:?}");
    assert_eq!(player_hp(&s, 1), vox_core::health::MAX_HP);
}

/// Blow after blow throws a body farther than it could have walked. It is the server's doing, so the move
/// check does not send the player back for it (vox-1eg.21).
#[test]
fn combat_seams_repeated_knocks_are_not_corrected_by_the_move_check() {
    let (mut s, id) = arena("impulse-many", "dummy", true);
    let mut rx = join(&mut s, 1, NEAR);
    stand(&mut s, 1, 5);
    let from = walk(&s, 1).state.body.pos;
    for _ in 0..12 {
        blow(&mut s, 1, id, 0, [0.0, 0.0, 16.0]);
        stand(&mut s, 1, 5);
        s.started -= std::time::Duration::from_millis(200);
    }
    let gone = (walk(&s, 1).state.body.pos[2] - from[2]) * s.cfg.block_size;
    assert!(gone > 20.0, "thrown only {gone} m");
    let mut sent_back = 0;
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Correct { .. }) = wire::decode::<ToClient>(&b)
        {
            sent_back += 1;
        }
    }
    assert_eq!(sent_back, 0);
}
