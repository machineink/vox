//! Leaving and coming back heals nothing (health.md, "Leaving and coming back"): what a signed-in
//! player had waits for them for a moment, and a death keeps nothing. No socket.

use crate::world::health::{KEPT_VITALS_S, MAX_KEPT_VITALS};
use crate::world::*;
use vox_core::combat::STAMINA_MAX;
use vox_core::health::MAX_HP;
use vox_core::wire::CombatEvent;

const SECRET: &str = "world-secret";
const AT: [f32; 3] = [0.5, 1.0, 0.5];
const ACCOUNT: u64 = 7;
/// Slam's stamina cost and cooldown (`data/abilities.json`): a long enough cooldown to watch.
const SLAM_COST: f32 = 35.0;
const SLAM_COOLDOWN_X10: u16 = 100;

/// A world with damage `damage` and, with `limbo`, somewhere the dead are sent.
fn open(name: &str, damage: bool, limbo: bool) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-kept-vitals-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&db);
    let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "kept".into();
    c.world_secret = Some(SECRET.into());
    c.limbo = limbo.then(|| "/w/limbo/ws".into());
    let mut s = WorldState::open(c).unwrap();
    if damage {
        s.seq += 1;
        let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
        s.entities.put(s.seq, 0, "unit".into(), None, None, settings).expect("settings");
        s.refresh_from_entities();
    }
    s
}

/// `account` joins on `conn` the way the `Join` event does, and stands at `AT`.
fn join_as(s: &mut WorldState, conn: u64, account: Option<u64>, witness: bool) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.admit(conn, tx, PROTOCOL, format!("P{conn}"), vec![], account, Some(AT), None, None, witness, None);
    s.players.get_mut(&conn).unwrap().at = Some(AT);
    rx
}

fn join(s: &mut WorldState, conn: u64) -> mpsc::Receiver<Message> {
    join_as(s, conn, Some(ACCOUNT), false)
}

fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// The half-hearts the client was told, in order.
fn told_hp(got: &[ToClient]) -> Vec<u8> {
    got.iter().filter_map(|m| if let ToClient::Health { hp, .. } = m { Some(*hp) } else { None }).collect()
}

fn combat_events(got: &[ToClient]) -> Vec<CombatEvent> {
    got.iter().filter_map(|m| if let ToClient::Combat(v) = m { Some(v.clone()) } else { None }).flatten().collect()
}

fn hp(s: &WorldState, conn: u64) -> u8 {
    s.players[&conn].health.expect("health").hp()
}

fn slam(s: &mut WorldState, conn: u64, seq: u16) {
    s.message_at(conn, ToServer::Ability { id: "slam".into(), aim: [0.5, 1.0, 4.5], target: None, seq }, f64::from(seq));
}

/// `seconds` of the combat clock, a tenth a step, with no one here.
fn pass(s: &mut WorldState, seconds: u32) {
    for _ in 0..seconds * 10 {
        s.agent_step();
    }
}

/// Makes what `ACCOUNT` left `seconds` older.
fn age(s: &mut WorldState, seconds: f64) {
    s.kept_vitals.get_mut(&ACCOUNT).expect("kept").left -= seconds;
}

/// Joins `ACCOUNT` on conn 1, takes it down to 5 half-hearts, slams and leaves.
fn hurt_and_leave(s: &mut WorldState) {
    let _rx = join(s, 1);
    s.hurt(1, MAX_HP - 5);
    slam(s, 1, 1);
    s.leave(1);
}

#[test]
fn kept_a_rejoin_gets_health_stamina_and_cooldowns_back() {
    let mut s = open("rejoin", true, false);
    hurt_and_leave(&mut s);
    let mut rx = join(&mut s, 2);
    let got = received(&mut rx);
    assert_eq!(hp(&s, 2), 5);
    assert_eq!(told_hp(&got), [5], "the client is told what was kept, not full");
    let events = combat_events(&got);
    let stamina = (STAMINA_MAX - SLAM_COST) as u16;
    assert!(events.contains(&CombatEvent::Resources { stamina, max: STAMINA_MAX as u16 }), "{events:?}");
    assert!(events.contains(&CombatEvent::Cooldown { id: "slam".into(), secs_x10: SLAM_COOLDOWN_X10 }), "{events:?}");
    // and the server holds them too: the swing still locks (3), then the slam is on cooldown (1)
    slam(&mut s, 2, 2);
    pass(&mut s, 2);
    slam(&mut s, 2, 3);
    let events = combat_events(&received(&mut rx));
    assert!(events.contains(&CombatEvent::Refused { seq: 2, why: 3 }), "{events:?}");
    assert!(events.contains(&CombatEvent::Refused { seq: 3, why: 1 }), "{events:?}");
    // taken: they are given once
    assert!(s.kept_vitals.is_empty());
}

#[test]
fn kept_cooldowns_and_stamina_run_on_while_away_and_health_does_not() {
    let mut s = open("clock", true, false);
    hurt_and_leave(&mut s);
    pass(&mut s, 5);
    let mut rx = join(&mut s, 2);
    let events = combat_events(&received(&mut rx));
    assert!(events.contains(&CombatEvent::Resources { stamina: STAMINA_MAX as u16, max: STAMINA_MAX as u16 }), "{events:?}");
    assert!(events.contains(&CombatEvent::Cooldown { id: "slam".into(), secs_x10: SLAM_COOLDOWN_X10 - 50 }), "{events:?}");
    assert_eq!(hp(&s, 2), 5);
    // once the cooldown is over nothing is said of it
    s.leave(2);
    pass(&mut s, 6);
    let mut rx = join(&mut s, 3);
    let events = combat_events(&received(&mut rx));
    assert!(!events.iter().any(|e| matches!(e, CombatEvent::Cooldown { .. })), "{events:?}");
}

#[test]
fn kept_breath_waits_too() {
    let mut s = open("breath", true, false);
    let _a = join(&mut s, 1);
    s.players.get_mut(&1).unwrap().breath.step(true, 10.0);
    let had = s.players[&1].breath;
    s.leave(1);
    let _b = join(&mut s, 2);
    assert_eq!(s.players[&2].breath, had);
}

#[test]
fn kept_for_a_newer_connection_that_replaces_the_old() {
    let mut s = open("replaced", true, false);
    let _a = join(&mut s, 1);
    s.hurt(1, 9);
    let mut rx = join(&mut s, 2);
    assert!(!s.players.contains_key(&1), "replaced");
    assert_eq!(hp(&s, 2), MAX_HP - 9);
    assert_eq!(told_hp(&received(&mut rx)), [MAX_HP - 9]);
}

#[test]
fn kept_for_a_watcher_that_is_promoted() {
    let mut s = open("promoted", true, false);
    hurt_and_leave(&mut s);
    let (tx, mut rx) = mpsc::channel(16_384);
    s.watch(2, tx, PROTOCOL, None);
    s.admit_promoted(2, PROTOCOL, "P2".into(), vec![], Some(ACCOUNT), None, None, false);
    assert_eq!(hp(&s, 2), 5);
    let got = received(&mut rx);
    assert_eq!(told_hp(&got), [5]);
    assert!(combat_events(&got).iter().any(|e| matches!(e, CombatEvent::Cooldown { .. })));
}

#[test]
fn kept_only_for_the_window() {
    let mut s = open("window", true, false);
    hurt_and_leave(&mut s);
    age(&mut s, KEPT_VITALS_S - 1.0);
    let _a = join(&mut s, 2);
    assert_eq!(hp(&s, 2), 5);
    s.leave(2);
    age(&mut s, KEPT_VITALS_S + 1.0);
    let mut rx = join(&mut s, 3);
    let got = received(&mut rx);
    assert_eq!(hp(&s, 3), MAX_HP);
    assert_eq!(told_hp(&got), [MAX_HP]);
    assert!(combat_events(&got).is_empty());
}

#[test]
fn kept_nothing_of_the_dead() {
    // with a Limbo the dead player is still here, waiting for the trip, when the link drops
    let mut s = open("dead", true, true);
    let _a = join(&mut s, 1);
    slam(&mut s, 1, 1);
    s.hurt(1, MAX_HP);
    assert!(s.players[&1].dead);
    s.leave(1);
    assert!(s.kept_vitals.is_empty());
    let mut rx = join(&mut s, 2);
    assert_eq!(hp(&s, 2), MAX_HP);
    assert!(!s.players[&2].dead, "not held dead");
    assert_eq!(told_hp(&received(&mut rx)), [MAX_HP]);
}

#[test]
fn kept_nothing_for_a_guest_or_without_damage() {
    let mut s = open("guest", true, false);
    let _a = join_as(&mut s, 1, None, false);
    s.hurt(1, 9);
    s.leave(1);
    assert!(s.kept_vitals.is_empty());
    let mut s = open("harmless", false, false);
    let _a = join(&mut s, 1);
    s.leave(1);
    assert!(s.kept_vitals.is_empty());
}

#[test]
fn kept_a_witness_of_the_account_neither_takes_nor_loses_it() {
    let mut s = open("witness", true, false);
    hurt_and_leave(&mut s);
    let mut rx = join_as(&mut s, 2, Some(ACCOUNT), true);
    assert!(told_hp(&received(&mut rx)).is_empty());
    s.leave(2);
    let _b = join(&mut s, 3);
    assert_eq!(hp(&s, 3), 5);
}

#[test]
fn kept_old_entries_are_pruned_and_the_map_is_capped() {
    let mut s = open("cap", true, false);
    hurt_and_leave(&mut s);
    age(&mut s, KEPT_VITALS_S + 1.0);
    let _a = join_as(&mut s, 2, Some(8), false);
    s.leave(2);
    assert_eq!(s.kept_vitals.keys().copied().collect::<Vec<_>>(), [8], "the old one went");
    // account 8 left first, so it is the one forgotten when the map is full
    s.kept_vitals.get_mut(&8).unwrap().left -= 1.0;
    for n in 0..MAX_KEPT_VITALS as u64 {
        let _rx = join_as(&mut s, 10 + n, Some(100 + n), false);
        s.leave(10 + n);
    }
    assert_eq!(s.kept_vitals.len(), MAX_KEPT_VITALS);
    assert!(!s.kept_vitals.contains_key(&8));
}
