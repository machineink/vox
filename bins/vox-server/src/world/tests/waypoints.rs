//! Waypoints (docs/design/waypoints.md): found by walking to them, kept for the account across
//! joins, and travelled between only from a found one to a found one. No socket: messages go
//! through `message`, as the other world tests do.

use crate::world::*;
use vox_core::entity::Waypoint;

/// Where the test player starts (feet, blocks), away from every waypoint.
const AT: [f32; 3] = [0.5, 3.0, 0.5];
/// The two waypoints' places: well, near the start; ridge, far off.
const WELL: [f32; 3] = [40.5, 3.0, 0.5];
const RIDGE: [f32; 3] = [400.5, 3.0, 300.5];

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-waypoint-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

fn open_at(path: &str) -> WorldState {
    let mut c = Config::new(path, vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    // these tests are about waypoints, not the moves check: a pose anywhere is taken
    c.trust_moves = true;
    WorldState::open(c).unwrap()
}

/// Adds a waypoint and returns its id.
fn waypoint(s: &mut WorldState, name: &str, at: [f32; 3]) -> EntityId {
    let seq = s.seq + 1;
    let id = s.entities.put(seq, 0, "unit".into(), None, None, Component::Waypoint(Waypoint { name: name.into(), at, yaw: 90.0 })).unwrap();
    s.seq = seq;
    id
}

/// A player of `account` (None: a guest) joins on `conn` at `AT`.
fn join(s: &mut WorldState, conn: u64, account: Option<u64>) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], account, Some(AT), None);
    rx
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

/// The last waypoint list in `got`.
fn last_list(got: &[ToClient]) -> Option<Vec<EntityId>> {
    got.iter().rev().find_map(|m| match m {
        ToClient::Waypoints(v) => Some(v.clone()),
        _ => None,
    })
}

/// A pose at `at`, checked for waypoints at once (the check is paced, `FIND_EVERY`).
fn pose(s: &mut WorldState, conn: u64, at: [f32; 3]) {
    s.players.get_mut(&conn).unwrap().found.checked = f64::NEG_INFINITY;
    s.message(conn, ToServer::Pose { at, blob: vec![] });
}

#[test]
fn walking_to_a_waypoint_finds_it_and_the_account_keeps_it() {
    let path = db("find");
    let mut s = open_at(&path);
    let well = waypoint(&mut s, "Old well", WELL);
    let _ridge = waypoint(&mut s, "Ridge", RIDGE);
    let mut rx = join(&mut s, 1, Some(7));
    assert_eq!(last_list(&received(&mut rx)), Some(vec![]), "a newcomer is told it has found none");

    pose(&mut s, 1, [AT[0] + 4.0, AT[1], AT[2]]);
    assert_eq!(last_list(&received(&mut rx)), None, "nothing near: no list");
    // 3 m from the well (12 blocks): near enough
    pose(&mut s, 1, [WELL[0] - 12.0, WELL[1], WELL[2]]);
    assert_eq!(last_list(&received(&mut rx)), Some(vec![well]));
    pose(&mut s, 1, WELL);
    assert_eq!(last_list(&received(&mut rx)), None, "found once");

    // the account finds it again on its next visit, on another connection
    s.leave(1);
    let mut again = join(&mut s, 2, Some(7));
    assert_eq!(last_list(&received(&mut again)), Some(vec![well]));
    // another account has found none
    let mut other = join(&mut s, 3, Some(8));
    assert_eq!(last_list(&received(&mut other)), Some(vec![]));
}

#[test]
fn a_guest_finds_waypoints_for_the_visit_only() {
    let path = db("guest");
    let mut s = open_at(&path);
    let well = waypoint(&mut s, "Old well", WELL);
    let mut rx = join(&mut s, 1, None);
    received(&mut rx);
    pose(&mut s, 1, WELL);
    assert_eq!(last_list(&received(&mut rx)), Some(vec![well]));
    let kept: i64 = s.db.query_row("SELECT COUNT(*) FROM waypoints_found", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 0, "nothing is kept without an account");
}

#[test]
fn travel_goes_from_a_found_waypoint_to_a_found_one_and_starts_the_move_check_there() {
    let path = db("travel");
    let mut s = open_at(&path);
    let well = waypoint(&mut s, "Old well", WELL);
    let ridge = waypoint(&mut s, "Ridge", RIDGE);
    let mut rx = join(&mut s, 1, Some(7));
    pose(&mut s, 1, RIDGE);
    pose(&mut s, 1, WELL);
    received(&mut rx);

    s.message(1, ToServer::GoTo { to: ridge });
    let got = received(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Arrived { at, yaw } if *at == RIDGE && *yaw == 90.0)), "{got:?}");
    assert_eq!(s.players[&1].at, Some(RIDGE));
    assert_eq!(s.players[&1].moves.last(), Some(RIDGE), "the move check starts at the arrival");

    // and back again
    s.message(1, ToServer::GoTo { to: well });
    assert!(received(&mut rx).iter().any(|m| matches!(m, ToClient::Arrived { at, .. } if *at == WELL)));
}

#[test]
fn travel_is_refused_away_from_a_waypoint_to_one_not_found_or_to_no_waypoint() {
    let path = db("refused");
    let mut s = open_at(&path);
    let well = waypoint(&mut s, "Old well", WELL);
    let ridge = waypoint(&mut s, "Ridge", RIDGE);
    let far = waypoint(&mut s, "Far", [800.5, 3.0, 800.5]);
    let mut rx = join(&mut s, 1, Some(7));
    pose(&mut s, 1, RIDGE);
    pose(&mut s, 1, WELL);
    received(&mut rx);
    let arrived = |got: &[ToClient]| got.iter().any(|m| matches!(m, ToClient::Arrived { .. }));

    // not found yet
    s.message(1, ToServer::GoTo { to: far });
    assert!(!arrived(&received(&mut rx)), "a waypoint not found");
    // to the one you stand at
    s.message(1, ToServer::GoTo { to: well });
    assert!(!arrived(&received(&mut rx)), "where you are");
    // an entity that is no waypoint (the settings) or none at all
    s.message(1, ToServer::GoTo { to: EntityId(u32::MAX - 1) });
    assert!(!arrived(&received(&mut rx)), "no such entity");
    // away from every waypoint, the spawn jump long past
    s.players.get_mut(&1).unwrap().joined_at -= vox_core::travel::SPAWN_JUMP_S + 1.0;
    pose(&mut s, 1, AT);
    s.message(1, ToServer::GoTo { to: ridge });
    assert!(!arrived(&received(&mut rx)), "not at a waypoint");
    assert_eq!(s.players[&1].at, Some(AT));

    // a removed waypoint is gone from the list and from travel
    pose(&mut s, 1, WELL);
    let seq = s.seq + 1;
    s.entities.remove(seq, 0, "unit".into(), None, ridge).unwrap();
    s.seq = seq;
    s.send_waypoints(1);
    assert_eq!(last_list(&received(&mut rx)), Some(vec![well]));
    s.message(1, ToServer::GoTo { to: ridge });
    assert!(!arrived(&received(&mut rx)), "a removed waypoint");
}

/// The Worlds menu's trip to a planet (`ToServer::GoWorld`, menus.md): to the planet's doorway
/// arrival, as a portal sends you; nothing for an unknown name or the dead.
#[test]
fn a_trip_to_a_planet_from_the_menu_goes_where_its_doorway_does() {
    let mut s = open_at(&db("go-world"));
    let mut rx = join(&mut s, 1, Some(7));
    received(&mut rx);
    let travel = |got: &[ToClient]| {
        got.iter().find_map(|m| match m {
            ToClient::Travel { url, arrive, ticket, .. } => Some((url.clone(), *arrive, ticket.is_some())),
            _ => None,
        })
    };
    s.message(1, ToServer::GoWorld { name: "Nowhere".into() });
    assert_eq!(travel(&received(&mut rx)), None, "no planet by that name");
    s.message(1, ToServer::GoWorld { name: "Tempest".into() });
    let way = vox_core::travel::planet_way("Tempest").unwrap();
    // no directory here: sent on without a ticket, as a portal would be
    assert_eq!(travel(&received(&mut rx)), Some((way.url.to_string(), way.arrive, false)));
    // the dead go nowhere from the menu
    s.players.get_mut(&1).unwrap().dead = true;
    s.message(1, ToServer::GoWorld { name: "Moon".into() });
    assert_eq!(travel(&received(&mut rx)), None, "dead");
}

/// A planet that is asleep on the host is woken and waited for, as a doorway waits for it: the trip
/// from the menu is held (told the way is opening), then sent on once the world is up. Sent at once
/// it would meet a world still starting, and the client would give up first.
#[test]
fn a_trip_from_the_menu_to_a_sleeping_planet_waits_for_it_to_wake() {
    let mut s = open_at(&db("go-world-wake"));
    let host = std::sync::Arc::new(doors::tests::FakeHost::default());
    host.worlds.lock().unwrap().insert("7782".into(), doors::Way::Stopped);
    s.cfg.ways = Some(host.clone());
    let mut rx = join(&mut s, 1, Some(7));
    pose(&mut s, 1, AT);
    received(&mut rx);
    let trips = |got: &[ToClient]| got.iter().filter(|m| matches!(m, ToClient::Travel { .. })).count();
    s.message(1, ToServer::GoWorld { name: "Ember".into() });
    let got = received(&mut rx);
    assert_eq!(trips(&got), 0, "not sent into a world that is not up");
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { .. })), "told the way is opening");
    assert_eq!(host.woken.lock().unwrap().as_slice(), ["7782".to_string()], "the planet was woken");
    s.send_held();
    assert_eq!(trips(&received(&mut rx)), 0, "still starting");
    host.worlds.lock().unwrap().insert("7782".into(), doors::Way::Running);
    s.send_held();
    assert_eq!(trips(&received(&mut rx)), 1, "sent on once it is up");
}

/// Choosing where to spawn (the owner's rule, 2026-12-16): just after arriving, one trip to a found
/// waypoint from anywhere; then only from a waypoint, as before.
#[test]
fn just_arrived_a_player_may_jump_once_to_a_found_waypoint() {
    let mut s = open_at(&db("spawn-jump"));
    let well = waypoint(&mut s, "Old well", WELL);
    let ridge = waypoint(&mut s, "Ridge", RIDGE);
    let mut rx = join(&mut s, 1, Some(7));
    pose(&mut s, 1, RIDGE);
    pose(&mut s, 1, WELL);
    pose(&mut s, 1, AT);
    received(&mut rx);
    let arrived = |got: &[ToClient]| got.iter().any(|m| matches!(m, ToClient::Arrived { .. }));

    // away from every waypoint, just arrived: one jump
    s.message(1, ToServer::GoTo { to: ridge });
    assert!(arrived(&received(&mut rx)), "the spawn jump");
    assert_eq!(s.players[&1].at, Some(RIDGE));
    // standing at a found one, travel works as ever, and takes nothing
    s.message(1, ToServer::GoTo { to: well });
    assert!(arrived(&received(&mut rx)));
    // but away from one again, the jump is spent
    pose(&mut s, 1, AT);
    s.message(1, ToServer::GoTo { to: ridge });
    assert!(!arrived(&received(&mut rx)), "only once");

    // a fresh arrival gets a fresh jump, but not once its time is up
    s.leave(1);
    let mut rx = join(&mut s, 2, Some(7));
    received(&mut rx);
    s.players.get_mut(&2).unwrap().joined_at -= vox_core::travel::SPAWN_JUMP_S + 1.0;
    s.message(2, ToServer::GoTo { to: ridge });
    assert!(!arrived(&received(&mut rx)), "too late");
}
