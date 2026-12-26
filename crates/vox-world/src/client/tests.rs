use super::*;

#[test]
fn remap_palette_by_name() {
    let local = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
    // a Welcome palette in another order, with a name this app does not have
    let names: Vec<String> = ["dirt", "no-such-block", "stone", "grass"].iter().map(|s| s.to_string()).collect();
    let remap = remap_palette(&local, &names);
    let stone = local.id("stone").unwrap();
    assert_eq!(remap, vec![0, local.id("dirt").unwrap(), stone, stone, local.id("grass").unwrap()]);
    // air stays air, whatever the palette says
    assert_eq!(remap[0], 0);
}

/// A client with no light for a chunk reads it open, as the server serves it until its pass
/// lands and as `chunk_light_message` relies on when it sends nothing (docs/design/light.md 2.7).
#[test]
fn a_chunk_with_no_light_reads_open() {
    let w = WorldClient::new(None, "test".into());
    assert_eq!(w.light_at([5, 7, 9]), (15, 0));
    assert!(w.light_of(ChunkKey::of([5, 7, 9])).is_none());
}

#[test]
fn a_chunk_light_message_is_kept_and_remeshes_its_chunk() {
    let mut w = WorldClient::new(None, "test".into());
    let k = ChunkKey([0, 0, 0]);
    // a chunk with faces (one with none is not remeshed: chunks.rs's job tests)
    w.meshes.insert(k, Entity::PLACEHOLDER);
    let mut l = vox_core::light::ChunkLight::uniform(0, 0);
    l.set(vox_core::light::cell_index([1, 2, 3]), 9, 4);
    w.chunk_light(k, l);
    assert_eq!(w.light_at([1, 2, 3]), (9, 4));
    assert_eq!(w.light_at([0, 0, 0]), (0, 0), "the rest of a dark chunk stays dark");
    assert!(w.dirty.contains(&k), "the chunk is remeshed");
}

#[test]
fn new_blocks_put_a_chunk_back_to_open() {
    let mut w = WorldClient::new(None, "test".into());
    let k = ChunkKey([0, 0, 0]);
    w.chunk_light(k, vox_core::light::ChunkLight::uniform(0, 0));
    assert_eq!(w.light_at([1, 1, 1]), (0, 0));
    // the server sends a chunk's light only when it is current for that version, so the light
    // this client holds is not the new blocks' light
    w.chunk_replaced(k);
    assert_eq!(w.light_at([1, 1, 1]), (15, 0));
}

#[test]
fn a_dug_out_cell_is_lit_from_its_neighbours_not_black() {
    let mut w = WorldClient::new(None, "test".into());
    let k = ChunkKey([0, 0, 0]);
    // rock below y 8 (dark), open sky above; the cell (4, 7, 4) was rock and has just been dug out
    let mut l = vox_core::light::ChunkLight::uniform(15, 0);
    for y in 0..8 {
        for z in 0..32 {
            for x in 0..32 {
                l.set(vox_core::light::cell_index([x, y, z]), 0, 0);
            }
        }
    }
    w.chunk_light(k, l);
    w.view.confirmed.set([4, 7, 4], 0);
    assert_eq!(w.light_at([4, 7, 4]), (0, 0), "stale rock light");
    w.guess_light([4, 7, 4]);
    assert_eq!(w.light_at([4, 7, 4]).0, 15, "open sky above it");
    // a cell still solid keeps its light
    w.view.confirmed.set([4, 5, 4], 1);
    w.guess_light([4, 5, 4]);
    assert_eq!(w.light_at([4, 5, 4]), (0, 0));
}

#[test]
fn a_light_change_for_a_chunk_this_client_hasnt_is_dropped() {
    let mut w = WorldClient::new(None, "test".into());
    let change = vox_core::wire::LightChange { cell: [1, 2, 3], sky: 4, block: 5 };
    assert_eq!(w.light_changes(&[change]), 1, "dropped: no such chunk here");
    assert!(w.dirty.is_empty());
    assert_eq!(w.light_at([1, 2, 3]), (15, 0));
}

#[test]
fn respawn_limbo_wait_reads_its_settings_with_defaults() {
    let limbo = serde_json::json!({ "limbo": true, "respawn": { "wait_s": 3, "auto_s": 30 } });
    let w = LimboWait::from_settings(&limbo, 10.0).unwrap();
    assert_eq!((w.since, w.wait_s, w.auto_s), (10.0, 3.0, 30.0));
    let bare = LimboWait::from_settings(&serde_json::json!({ "limbo": true }), 0.0).unwrap();
    assert_eq!((bare.wait_s, bare.auto_s), (5.0, 60.0), "missing: the defaults");
    let bad = serde_json::json!({ "limbo": true, "respawn": { "wait_s": -1, "auto_s": "soon" } });
    let bad = LimboWait::from_settings(&bad, 0.0).unwrap();
    assert_eq!((bad.wait_s, bad.auto_s), (5.0, 60.0), "negative or not a number: the defaults");
    assert!(LimboWait::from_settings(&serde_json::json!({ "limbo": "yes" }), 0.0).is_none(), "only true is a Limbo");
    assert!(LimboWait::from_settings(&serde_json::json!({}), 0.0).is_none());
}

#[test]
fn respawn_is_asked_after_the_wait_and_automatic_after_auto() {
    let w = LimboWait { since: 10.0, wait_s: 5.0, auto_s: 60.0 };
    assert!(!w.may_respawn(14.9), "too soon");
    assert!(w.may_respawn(15.0));
    assert_eq!(w.auto_left(20.0), 50.0);
    assert_eq!(w.auto_left(100.0), 0.0, "never negative");
}

#[test]
fn only_the_two_server_reasons_are_retryable() {
    assert!(!bye_is_final("say hello first"));
    assert!(!bye_is_final("the world is closing"));
    assert!(bye_is_final("you joined again from another place"));
    assert!(bye_is_final("this world speaks version 18"));
    assert!(bye_is_final(""), "an empty reason is final: nothing says to try again");
    assert!(bye_is_final("the world is closing soon"), "the match is exact");
}

#[test]
fn a_retryable_bye_drops_the_link_and_schedules_a_redial() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    assert!(w.link.is_some());
    let before = w.now();
    w.on_bye("say hello first".into());
    assert!(w.link.is_none() && !w.ready && !w.session.greeted());
    let at = w.session.redial_at().expect("a redial is due");
    assert!((before + REDIAL_FIRST_S..=w.now() + REDIAL_FIRST_S).contains(&at), "{at}");
    assert_eq!(w.status, "Reconnecting");
    assert_eq!(w.session.redials(), 1);
}

#[test]
fn redials_double_and_the_sixth_in_a_row_says_why_and_stays() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    for n in 0..REDIAL_MOST {
        let before = w.now();
        w.on_bye("the world is closing".into());
        let wait = w.session.redial_at().expect("a redial") - before;
        let want = REDIAL_FIRST_S * f64::from(1u32 << n);
        assert!((wait - want).abs() < 0.5, "redial {n} waits {wait}, want {want}");
        assert_eq!(w.session.redials(), n + 1);
    }
    w.on_bye("the world is closing".into());
    assert!(w.session.redial_at().is_none(), "no redial after the last");
    assert_eq!(w.status, "Lost the world: the world is closing");
    assert!(w.link.is_none());
}

#[test]
fn a_final_bye_says_why_and_does_not_redial() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    w.on_bye("you joined again from another place".into());
    assert!(w.link.is_none() && w.session.redial_at().is_none() && w.session.redials() == 0);
    assert_eq!(w.status, "you joined again from another place");
}

#[test]
fn a_correction_moves_the_body_and_notices_once_every_five_seconds() {
    let mut w = WorldClient::new(None, "test".into());
    w.body.pos = [10.0, 2.0, 10.0];
    w.vy = -3.0;
    w.goal = Some(Vec3::new(11.0, 2.0, 11.0));
    w.corrected([4.0, 2.0, 4.0], 100.0);
    assert_eq!(w.body.pos, [4.0, 2.0, 4.0]);
    assert_eq!((w.vy, w.goal), (0.0, None));
    let (text, _) = w.notice.take().expect("the first correction is noticed");
    assert_eq!(text, "Moved back: the world did not accept that move");

    // a second one within 5 s still moves the body, but the player is not told again
    w.corrected([3.0, 2.0, 4.0], 102.0);
    assert_eq!(w.body.pos, [3.0, 2.0, 4.0]);
    assert!(w.notice.is_none(), "no second notice within 5 s");
    w.corrected([2.0, 2.0, 4.0], 104.9);
    assert!(w.notice.is_none(), "still within 5 s of the last notice");

    // 5 s after the last notice, the next correction is noticed again
    w.corrected([1.0, 2.0, 4.0], 105.0);
    assert_eq!(w.body.pos, [1.0, 2.0, 4.0]);
    assert!(w.notice.is_some(), "noticed again after 5 s");
}

#[test]
fn a_death_or_an_asked_respawn_is_not_called_a_refused_move() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.health = Some((0, 20));
    w.corrected([1.0, 2.0, 3.0], 100.0);
    assert_eq!(w.body.pos, [1.0, 2.0, 3.0]);
    assert!(w.notice.is_none(), "a death moves you without a 'moved back'");
    w.health = Some((20, 20));
    w.session.set_respawn_asked_at(200.0);
    w.corrected([4.0, 2.0, 3.0], 201.0);
    assert!(w.notice.is_none(), "the respawn you asked for");
    w.corrected([5.0, 2.0, 3.0], 210.0);
    assert!(w.notice.is_some(), "later, a correction is a refused move again");
}

#[test]
fn a_correction_to_a_place_that_is_not_a_number_changes_nothing() {
    let mut w = WorldClient::new(None, "test".into());
    w.body.pos = [1.0, 2.0, 3.0];
    w.vy = -1.0;
    w.corrected([f32::NAN, 2.0, 3.0], 50.0);
    w.corrected([1.0, f32::INFINITY, 3.0], 50.0);
    assert_eq!(w.body.pos, [1.0, 2.0, 3.0]);
    assert_eq!(w.vy, -1.0);
    assert!(w.notice.is_none(), "no notice for a refused place");
}

#[test]
fn a_ready_world_starts_the_redials_afresh() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    for _ in 0..3 {
        w.on_bye("say hello first".into());
    }
    assert_eq!(w.session.redials(), 3);
    w.came_up();
    assert_eq!(w.session.redials(), 0);
    let before = w.now();
    w.on_bye("say hello first".into());
    let wait = w.session.redial_at().unwrap() - before;
    assert!((wait - REDIAL_FIRST_S).abs() < 0.5, "back to the first wait: {wait}");
}

#[test]
fn respawn_on_a_dead_link_rejoins_so_connect_runs() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.on_bye("say hello first".into());
    assert!(w.link.is_none() && w.session.redial_at().is_some());
    w.respawn();
    assert!(w.session.redial_at().is_none() && w.session.redials() == 0);
    // the same condition `receive` connects on: no link, and no status to wait on
    assert!(w.link.is_none() && w.status.is_empty());
    assert!(w.url.is_some(), "the same world's url");
    // and a final reason is cleared the same way
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.on_bye("you joined again from another place".into());
    w.respawn();
    assert!(w.status.is_empty() && w.link.is_none());
}

#[test]
fn a_connected_world_that_never_says_ready_is_joined_again_after_30_s() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    let t0 = w.session.connected_at().expect("Connected starts the wait");
    tick(&mut w, t0, t0 + NO_READY_S - 1.0);
    assert!(w.link.is_some(), "not yet: 29 s");
    tick(&mut w, t0 + NO_READY_S - 1.0, t0 + NO_READY_S + 1.0);
    assert!(w.link.is_none() && w.session.connected_at().is_none() && !w.session.greeted());
    assert!(w.session.redial_at().is_some(), "a redial is scheduled");
    assert_eq!(w.session.redials(), 1);
    assert_eq!(w.status, "Reconnecting");
}

#[test]
fn no_ready_wait_is_not_run_while_a_pack_load_or_a_crossing_holds_the_link() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    let t0 = w.session.connected_at().unwrap();
    w.start_pack_job(Vec::new(), Then::Base);
    tick(&mut w, t0, t0 + NO_READY_S + 1.0);
    assert!(w.link.is_some() && w.session.redial_at().is_none() && w.session.connected_at().is_some(), "a load has its own time");
    w.pack_job = None;
    w.travel = Some(("ws://127.0.0.1:8/".into(), t0, [0.0; 3]));
    tick(&mut w, t0 + NO_READY_S + 1.0, t0 + 2.0 * NO_READY_S + 2.0);
    assert!(w.link.is_some() && w.session.redial_at().is_none(), "a crossing is travel_check's");
}

/// Runs the check once a second from `from` to `to`, as the frame loop does.
fn tick(w: &mut WorldClient, from: f64, to: f64) {
    let mut t = from;
    while t <= to {
        w.no_ready_check(t);
        t += 1.0;
    }
}

#[test]
fn a_long_pause_restarts_the_wait_and_a_welcomed_portal_trip_goes_back() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    let t0 = w.session.connected_at().unwrap();
    w.no_ready_check(t0);
    // a hidden tab: no pass for 40 s; the Ready may be waiting unread, so the wait starts again
    w.no_ready_check(t0 + 40.0);
    assert!(w.link.is_some() && w.session.connected_at() == Some(t0 + 40.0));
    // welcomed after a portal (the way back kept in `back`) and never ready: turn round
    w.back = Some(("ws://127.0.0.1:8/".into(), t0, [0.0; 3]));
    tick(&mut w, t0 + 41.0, t0 + 72.0);
    assert!(w.link.is_none() && w.travel.is_some() && w.back.is_none());
    assert!(w.status.starts_with("Can't reach") && w.session.redial_at().is_none(), "{}", w.status);
}

#[test]
fn ready_before_30_s_clears_the_wait() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    let t0 = w.session.connected_at().unwrap();
    w.came_up();
    assert!(w.session.connected_at().is_none());
    w.ready = true;
    w.no_ready_check(t0 + NO_READY_S + 1.0);
    assert!(w.link.is_some() && w.session.redial_at().is_none(), "no change at 31 s");
}

#[test]
fn a_closed_link_redials_once_and_a_second_closed_changes_nothing() {
    let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
    w.connect();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Closed".into());
    assert!(w.link.is_none() && !w.ready && !w.session.greeted());
    assert!(w.session.redial_at().is_some());
    assert_eq!(w.status, "Reconnecting");
    let at = w.session.redial_at();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Closed".into());
    assert_eq!((w.session.redial_at(), w.session.redials(), w.status.as_str()), (at, 1, "Reconnecting"));
}

#[test]
fn coming_out_of_a_doorway_faces_away_from_it() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let portals = crate::portals::parse(&serde_json::json!({ "portals": [
        { "name": "north", "at": [0, 0, 0], "axis": "z", "size": [4, 6], "level": "yard", "arrive": [0, 0, 0] },
        { "name": "east", "at": [20, 0, 0], "axis": "x", "size": [4, 6], "level": "sea", "arrive": [0, 0, 0] },
    ]}));
    let same = |a: f32, b: f32| ((a - b + PI).rem_euclid(2.0 * PI) - PI).abs() < 1e-4;
    // out on the +z side of a doorway across z: facing +z, whichever way you looked
    let y = away_from_doorway(&portals, Vec3::new(0.5, 0.0, 1.5), 0.3).unwrap();
    assert!(same(y, PI), "{y}");
    // out on the -z side: facing -z
    assert!(same(away_from_doorway(&portals, Vec3::new(-1.0, 0.0, -0.8), 2.0).unwrap(), 0.0));
    // a doorway across x, out on its +x side: facing +x (yaw -pi/2 with -Z forward)
    assert!(same(away_from_doorway(&portals, Vec3::new(21.0, 0.0, 0.5), 0.0).unwrap(), -FRAC_PI_2));
    // right on the sill: the side you were already looking to
    assert!(same(away_from_doorway(&portals, Vec3::new(0.0, 0.0, 0.0), PI - 0.2).unwrap(), PI));
    assert!(same(away_from_doorway(&portals, Vec3::new(0.0, 0.0, 0.0), 0.2).unwrap(), 0.0));
    // nowhere near one, or beside its frame: as you were
    assert_eq!(away_from_doorway(&portals, Vec3::new(10.0, 0.0, 10.0), 0.0), None);
    assert_eq!(away_from_doorway(&portals, Vec3::new(5.0, 0.0, 1.0), 0.0), None, "beside the opening");
}

#[test]
fn step_out_moves_a_player_behind_the_plane_to_the_side_they_face() {
    use std::f32::consts::FRAC_PI_2;
    // an east-west doorway at x = 0, 4 blocks wide; facing east (yaw -PI/2) is facing through it
    let portals = crate::portals::parse(&serde_json::json!({ "portals": [
        { "name": "east", "at": [0, 0, 0], "axis": "x", "size": [4, 6], "level": "islands", "arrive": [0, 0, 0] },
    ]}));
    let east = -FRAC_PI_2;
    // 0.37 blocks behind the plane, facing through: out on the side you face, same height and place
    let behind = Vec3::new(-0.37, 0.5, 0.5);
    let p = step_out(&portals, behind, east).expect("behind the plane");
    assert!((p.x - STEP).abs() < 1e-5, "{p}");
    assert!((p.y - behind.y).abs() < 1e-6 && (p.z - behind.z).abs() < 1e-6, "{p}");
    // a metre out on the side you face: already out, nothing to do
    assert_eq!(step_out(&portals, Vec3::new(vox_core::in_blocks(1.0), 0.5, 0.5), east), None);
    // facing along the plane (north): nothing to decide
    assert_eq!(step_out(&portals, behind, 0.0), None);
    // nowhere near the doorway: nothing
    assert_eq!(step_out(&portals, Vec3::new(10.0, 0.0, 10.0), east), None);
}

#[test]
fn step_out_after_arrival_walks_out_once_and_keeps_the_facing() {
    use std::f32::consts::FRAC_PI_2;
    let mut w = WorldClient {
        portals: crate::portals::parse(&serde_json::json!({ "portals": [
            { "name": "east", "at": [0, 0, 0], "axis": "x", "size": [4, 6], "level": "islands", "arrive": [0, 0, 0] },
        ]})),
        ..Default::default()
    };
    let east = -FRAC_PI_2;
    w.body.pos = [-0.37, 0.5, 0.5];
    w.cam_yaw = east;
    w.yaw = 0.3;
    w.move_yaw = Some(east);
    w.arrived_at = Some([-0.37, 0.5, 0.5]);
    w.step_out_after_arrival();
    // not moved there: walked, so that the server's walk goes too
    assert_eq!(w.body.pos, [-0.37, 0.5, 0.5]);
    let to = w.goal.take().expect("a place to walk to");
    assert!((to.x - STEP).abs() < 1e-5, "{to}");
    assert_eq!((to.y, to.z), (0.5, 0.5));
    assert_eq!((w.cam_yaw, w.yaw, w.move_yaw), (east, 0.3, Some(east)), "the facing is kept");
    assert_eq!(w.arrived_at, None, "done once");
    // a second call does nothing, even with the arrival set again
    w.step_out_after_arrival();
    assert_eq!(w.goal, None);
    // (a metre out, not the step's own edge: a body exactly at STEP can move by float noise)
    let out = [vox_core::in_blocks(1.0), 0.5, 0.5];
    w.body.pos = out;
    w.arrived_at = Some(out);
    w.step_out_after_arrival();
    assert_eq!((w.body.pos, w.goal), (out, None), "already out: no step");
}

fn armed() -> BuildRepeat {
    let mut r = BuildRepeat::default();
    r.step((false, false), (false, false), 0.0, 0.0);
    r
}

/// Voice compares where you stand with where others were seen: both must be in blocks
/// (poses carry metres), and the listener faces where the camera faces.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn voice_positions_are_in_blocks_and_the_listener_follows_the_camera() {
    let mut w = WorldClient::new(None, "Sam".into());
    w.body.pos = [100.0, 0.0, 100.0];
    w.cam_yaw = 1.25;
    w.yaw = 3.0; // the character's own heading must not matter
    let mut places = VecDeque::new();
    // one block away from the listener: poses are in metres, so scale the listener's place
    let m = vox_core::BLOCK_M;
    places.push_back((1, Vec3::new(101.0 * m, 0.0, 100.0 * m), 0.0));
    w.others.insert(7, Other { name: "Ann".into(), entity: None, stream: Stream::default(), places, ghost: false, offset: Vec3::ZERO, last_pose_at: 0.0 });
    assert_eq!(w.place_of(7), Some([101.0, 0.0, 100.0]));
    assert_eq!(w.place_of(8), None);
    let (at, yaw) = w.listener();
    assert_eq!(at, [100.0, 0.0, 100.0]);
    assert_eq!(yaw, 1.25);
}

#[test]
fn holding_break_repeats_while_the_aim_stays_put() {
    let mut r = armed();
    assert_eq!(r.step((true, false), (true, false), 1.0, 0.0), (true, false));
    assert_eq!(r.step((true, false), (false, false), 1.1, 0.0), (false, false), "not before the first delay");
    assert_eq!(r.step((true, false), (false, false), 1.31, 0.0), (true, false));
    assert_eq!(r.step((true, false), (false, false), 1.54, 0.01), (true, false), "small wobbles are fine");
}

#[test]
fn looking_round_while_holding_breaks_nothing_more() {
    let mut r = armed();
    assert_eq!(r.step((true, false), (true, false), 1.0, 0.0), (true, false));
    r.step((true, false), (false, false), 1.1, 0.05);
    r.step((true, false), (false, false), 1.2, 0.05);
    for t in [1.4, 1.7, 2.0, 3.0] {
        assert_eq!(r.step((true, false), (false, false), t, 0.0), (false, false), "swept away at {t}");
    }
    // a new press works again
    r.step((false, false), (false, false), 3.1, 0.0);
    assert_eq!(r.step((true, false), (true, false), 3.2, 0.3), (true, false));
}

#[test]
fn a_button_held_on_arrival_does_nothing_until_let_go() {
    let mut r = BuildRepeat::default();
    assert_eq!(r.step((true, false), (true, false), 0.0, 0.0), (false, false));
    assert_eq!(r.step((true, false), (false, false), 1.0, 0.0), (false, false));
    r.step((false, false), (false, false), 1.1, 0.0);
    assert_eq!(r.step((false, true), (false, true), 1.2, 0.0), (false, true));
}

#[test]
fn urls() {
    assert_eq!(ws_url("ws://h:7780"), "ws://h:7780/ws");
    assert_eq!(ws_url("ws://h:7780/ws"), "ws://h:7780/ws");
    assert_eq!(ws_url("http://h:7780/"), "ws://h:7780/ws");
    assert_eq!(ws_url("https://w.example"), "wss://w.example/ws");
    assert_eq!(ws_url("h:7780"), "ws://h:7780/ws");
}

#[test]
fn facing_matches_the_stage_camera() {
    // no turn, no tilt: looking down -z, like the stage camera at the character
    let f = facing(0.0, 0.0);
    assert!((f - Vec3::NEG_Z).length() < 1e-6);
    // tilted down: looking down
    assert!(facing(0.0, -0.5).y < 0.0);
    // a quarter turn left
    assert!((facing(std::f32::consts::FRAC_PI_2, 0.0) - Vec3::NEG_X).length() < 1e-6);
}

#[test]
fn under_water_by_level_and_depth() {
    let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
    // id 2 is a level-3 cell; id 3 a source
    w.water_level = vec![0, 0, 3, 8];
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    w.view.confirmed.set([0, 0, 0], 2);
    // its surface is 0.88 * 3 / 8 = 0.33 of a block up
    let below = w.depth_below_surface(Vec3::new(0.5, 0.2, 0.5)).expect("under the surface");
    assert!((below - 0.13 * vox_core::BLOCK_M).abs() < 1e-5, "{below}");
    assert_eq!(w.depth_below_surface(Vec3::new(0.5, 0.5, 0.5)), None, "above a level-3 surface");
    assert_eq!(w.depth_below_surface(Vec3::new(0.5, 1.5, 0.5)), None, "in the air above");
    assert_eq!(w.depth_below_surface(Vec3::new(0.5, -0.5, 0.5)), None, "in the cell below");
    // water above the cell makes it full: its surface is the block's top
    w.view.confirmed.set([0, 1, 0], 3);
    let full = w.depth_below_surface(Vec3::new(0.5, 0.9, 0.5)).expect("under a full cell");
    assert!((full - 0.1 * vox_core::BLOCK_M).abs() < 1e-5, "{full}");
}

#[test]
fn use_block_sends_the_server_id_in_reach_only() {
    let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
    w.names = vec!["planks_door_n_shut_l".into(), "stone".into()];
    w.remap = std::sync::Arc::new(vec![0, 1, 2]);
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    w.view.confirmed.set([2, 0, 0], 2);
    w.view.confirmed.set([60, 0, 0], 1);
    assert_eq!(w.use_message([60, 0, 0]), None, "too far sends nothing");
    assert_eq!(w.use_message([2, 0, 0]), Some(ToServer::UseBlock { id: 2, cell: [2, 0, 0] }), "the server's id");
    assert_eq!(w.use_message([0, 5, 0]), None, "air is not used");
}

#[test]
fn merged_names_with_a_hole_list_only_defined_ids() {
    let (w, local) = WorldClient::merged_for_test();
    let base = vox_core::palette_names_with(include_str!("../../../../data/blocks.json"), include_str!("../../../../data/shapes.json")).unwrap();
    let n = base.len() as u16;
    let ids: Vec<u16> = w.block_ids().collect();
    assert_eq!(ids.len(), base.len() + 2, "the expanded base and the pack's two");
    assert!(ids.contains(&1) && ids.contains(&n) && ids.contains(&2048) && ids.contains(&2049));
    assert!(!ids.contains(&(n + 1)) && !ids.contains(&2047) && !ids.contains(&2050), "holes are not blocks");
    assert_eq!(w.block_span(), 2302, "the span runs to the end of the pack's range");
    assert_eq!(w.view.confirmed.kinds, 2302, "the world's kinds follow the merged names");
    assert_eq!(w.block_name(2048), "cave-stone:rock");
    // the map to this app's ids: a pack block to its own def, a hole and an id in no range
    // to the missing block
    let missing = local.missing().unwrap();
    assert_eq!(w.local(2048), local.id("cave-stone:rock").unwrap());
    assert_eq!(w.local(n + 1), missing);
    assert_eq!(w.local(9999), missing);
    assert_eq!(w.local(0), 0);
}

#[test]
fn commands_and_prediction() {
    let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
    w.names = vec!["grass".into(), "stone".into()];
    w.remap = std::sync::Arc::new(vec![0, 1, 3]);
    w.hotbar = vec![1, 2];
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    w.view.confirmed.set([0, -1, 0], 1);
    // place next to you, not in you
    run_command(&mut w, "place:2:0:0:stone");
    assert_eq!(w.view.get([2, 0, 0]), 2);
    assert_eq!(w.local(w.view.get([2, 0, 0])), 3);
    run_command(&mut w, "place:0:1:0:stone");
    assert_eq!(w.view.get([0, 1, 0]), 0, "inside the player");
    run_command(&mut w, "remove:0:-1:0");
    assert_eq!(w.view.get([0, -1, 0]), 0);
    assert_eq!(w.view.pending(), 2);
    run_command(&mut w, "place:60:0:0:stone");
    assert_eq!(w.view.pending(), 2, "out of reach");
    run_command(&mut w, "slot:2");
    assert_eq!(w.selected(), 2);
    run_command(&mut w, "look:90:-30");
    assert!((w.cam_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
}

fn settings_world() -> WorldClient {
    let mut w = WorldClient::new(None, "me".into());
    w.names = vec!["grass".into(), "dirt".into(), "stone".into()];
    w
}

#[test]
fn a_welcome_clears_the_hearts_and_damage_comes_from_the_settings() {
    let pal = palette();
    let mut w = settings_world();
    w.health_said(9, 20);
    assert_eq!(w.health, Some((9, 20)));
    w.welcome(7, "b".into(), vec!["grass".into(), "dirt".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, None);
    assert_eq!(w.health, None, "the last world's hearts are not this one's");
    assert!(!w.damage, "no setting: damage off, as before");
    w.apply_settings(&serde_json::json!({"damage": true}), true);
    assert!(w.damage);
    w.apply_settings(&serde_json::json!({"damage": "yes"}), false);
    assert!(!w.damage, "only true turns damage on");
}

#[test]
fn falling_comes_from_the_settings_on_join_and_live() {
    let mut w = settings_world();
    w.apply_settings(&serde_json::json!({}), true);
    assert_eq!(w.falling, Falling::default());
    assert!(w.apply_live_settings(serde_json::json!({"falling": {"terminal": 120.0}})));
    assert_eq!(w.falling, Falling { gravity: 22.0, terminal: 120.0, max_fall: 130.0 });
}

#[test]
fn settings_key_drops_only_the_keys_the_server_merges() {
    let s = serde_json::json!({"floor": -3, "voice_radius": 20.0, "portals": [], "sky": "dusk"});
    assert_eq!(settings_key(&s), serde_json::json!({"floor": -3, "sky": "dusk"}));
}

#[test]
fn unchanged_settings_after_welcome_are_not_applied_again() {
    let mut w = settings_world();
    // what Welcome gives: the merged copy, with voice_radius and portals
    let welcome = serde_json::json!({"floor": -3, "hotbar": ["stone"], "voice_radius": 20.0, "portals": []});
    w.apply_settings(&welcome, true);
    w.settings_seen = Some(settings_key(&welcome));
    // the Settings entity itself has the same json, without the merged keys
    let entity = serde_json::json!({"floor": -3, "hotbar": ["stone"]});
    assert!(!w.apply_live_settings(entity), "identical: skipped");
    assert!(w.settings.is_none(), "nothing handed to the outdoors system");
}

#[test]
fn changed_hotbar_is_applied_and_slot_stays_in_range() {
    let mut w = settings_world();
    w.hotbar = vec![1, 2, 3, 1, 2, 3];
    w.slot = 5;
    assert!(w.apply_live_settings(serde_json::json!({"hotbar": ["stone"]})));
    assert_eq!(w.hotbar(), &[3]);
    assert_eq!(w.slot, 0);

    w.hotbar = vec![1, 2, 3];
    w.slot = 2;
    assert!(w.apply_live_settings(serde_json::json!({"hotbar": ["grass", "dirt"]})));
    assert_eq!(w.hotbar(), &[1, 2]);
    assert_eq!(w.slot, 1);
}

#[test]
fn live_change_without_voice_radius_keeps_it_and_the_camera() {
    let mut w = settings_world();
    w.voice_radius = 20.0;
    w.cam_yaw = 1.0;
    w.cam_pitch = -0.3;
    w.zoom = 13.0;
    assert!(w.apply_live_settings(serde_json::json!({"floor": 0, "camera": {"yaw": 90.0, "zoom": 30.0}})));
    assert_eq!(w.floor, Some(0), "applied");
    assert_eq!(w.voice_radius, 20.0, "not in the change, so unchanged");
    assert_eq!(w.cam_yaw, 1.0);
    assert_eq!(w.cam_pitch, -0.3);
    assert_eq!(w.zoom, 13.0);

    assert!(w.apply_live_settings(serde_json::json!({"voice_radius": 8.0})));
    assert_eq!(w.voice_radius, 8.0);
}

#[test]
fn walking_200_m_keeps_the_chunks_held_bounded() {
    let mut w = WorldClient { stream_radius: 4, ..WorldClient::default() };
    // a line of chunks with blocks in them, 100 chunks (800 m) long
    let mut c = vox_core::world::Chunk::default();
    c.set([0, 0, 0], 1);
    for x in -10..90 {
        w.view.confirmed.put_chunk(ChunkKey([x, 0, 0]), c.clone());
    }
    assert!(w.stream().is_some(), "the first view goes out");
    assert!(w.stream().is_none(), "the same chunk: nothing to send");
    // a metre at a time, east, 200 m
    let mut sent = 0;
    let mut most = 0;
    for step in 0..=200 {
        w.body.pos = [vox_core::in_blocks(step as f32), 0.0, 0.0];
        if let Some(v) = w.stream() {
            sent += 1;
            assert_eq!(v.centre, ChunkKey::of(w.body.pos.map(|p| p.floor() as i32)));
            assert_eq!(v.radius, 4);
        }
        most = most.max(w.view.confirmed.chunk_count());
    }
    // 200 m is 800 blocks, 25 chunks: a view each
    assert_eq!(sent, 25);
    // at most the radius and two more each way along the line
    assert!(most <= 2 * (4 + 2) + 1, "{most}");
    assert!(w.view.confirmed.chunk_count() <= 2 * (4 + 2) + 1, "{}", w.view.confirmed.chunk_count());
    assert!(w.view.confirmed.chunk(ChunkKey([0, 0, 0])).is_none(), "far behind: dropped");
    assert!(w.dropped.contains(&ChunkKey([0, 0, 0])), "its mesh goes at the next remesh");
}

#[test]
fn a_world_that_grants_less_is_asked_for_no_more() {
    let mut w = WorldClient { stream_radius: 16, ..WorldClient::default() };
    w.grant(&serde_json::json!({ "view_radius": 4 }));
    assert_eq!(w.view_now().radius, 4);
    w.grant(&serde_json::json!({ "view_radius": 1000 }));
    assert_eq!(w.view_now().radius, 16, "never more than the device asks");
    w.grant(&serde_json::json!({}));
    assert_eq!(w.view_now().radius, 16, "a world that says nothing");
}

#[test]
fn a_world_that_grants_fewer_rings_is_asked_for_no_more() {
    let mut w = WorldClient { far_rings: 3, ..Default::default() };
    assert_eq!(w.view_now().rings, 3);
    w.grant(&serde_json::json!({ "view_rings": 1 }));
    assert_eq!(w.granted_rings(), Some(1));
    assert_eq!(w.view_now().rings, 1, "the grant is the most asked");
    w.far_rings = 0;
    assert_eq!(w.view_now().rings, 0, "a device with no far field asks for none");
    w.far_rings = 3;
    w.grant(&serde_json::json!({ "view_rings": 99 }));
    assert_eq!(w.granted_rings(), Some(vox_core::wire::MAX_VIEW_RINGS), "clamped to what any world allows");
    assert_eq!(w.view_now().rings, 3, "never more than the device asks");
    w.grant(&serde_json::json!({}));
    assert_eq!(w.granted_rings(), None, "a world that says nothing");
    assert_eq!(w.view_now().rings, 3);
}

#[test]
fn the_starting_client_decides_the_token() {
    let kept = WorldClient { token: Some("from the environment".into()), ..Default::default() };
    assert_eq!(kept.with_token(None).token.as_deref(), Some("from the environment"), "with_token keeps it");
    let cleared = WorldClient { token: Some("expired".into()), ..Default::default() };
    assert_eq!(cleared.with_start_token(None).token, None, "None means no token");
    let set = WorldClient::default().with_start_token(Some("new".into()));
    assert_eq!(set.token.as_deref(), Some("new"));
}

#[test]
fn a_devices_view_in_metres_is_chunks() {
    assert_eq!(stream_radius(128.0), 16);
    assert_eq!(stream_radius(64.0), 8);
    assert_eq!(stream_radius(0.0), 1);
    let w = WorldClient { watch: true, ..WorldClient::default() };
    assert_eq!(w.view_now().radius, WATCH_RADIUS);
}

#[test]
fn judge_as_is_the_editor_with_no_plots_until_the_server_speaks() {
    use vox_core::edit::{PlotArea, Role};
    let mut w = WorldClient::default();
    assert_eq!(w.judge_as(), (Role::Editor, Some(ME), Vec::<PlotArea>::new()));
    // a builder's rights: one plot of theirs, one that is not, and no edit of any box
    w.rights = Some(Rights {
        editor: false,
        plots: vec![
            vox_core::wire::PlotRect { x0: 0, z0: 0, x1: 10, z1: 10, mine: true },
            vox_core::wire::PlotRect { x0: 10, z0: 0, x1: 20, z1: 10, mine: false },
        ],
    });
    let (role, account, plots) = w.judge_as();
    assert_eq!(role, Role::Builder);
    assert_eq!(account, Some(ME));
    assert_eq!(
        plots,
        vec![
            PlotArea { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![ME] },
            PlotArea { x0: 10, z0: 0, x1: 20, z1: 10, builders: vec![] },
        ]
    );
    w.rights = Some(Rights { editor: true, plots: vec![] });
    assert_eq!(w.judge_as().0, Role::Editor);
}

#[test]
fn view_from_moves_the_centre_off_the_body_while_set() {
    let mut w = WorldClient::default();
    w.body.pos = [0.5, 0.0, 0.5];
    assert_eq!(w.view_now().centre, ChunkKey::of([0, 0, 0]));
    // the editor view's focus, 200 blocks away on x: the centre is that chunk
    w.view_from = Some([200.5, 40.0, -70.5]);
    assert_eq!(w.view_now().centre, ChunkKey::of([200, 40, -71]));
    assert_eq!(w.view_now().radius, w.stream_radius, "the radius is the same as on the body");
    // cleared (play mode): the body's chunk again
    w.view_from = None;
    assert_eq!(w.view_now().centre, ChunkKey::of([0, 0, 0]));
}

#[test]
fn view_from_loses_to_an_arrival() {
    let mut w = WorldClient { view_from: Some([200.5, 0.0, 0.5]), ..Default::default() };
    let a = w.arrival([10.5, 0.0, 10.5], 0.0);
    w.arrival = Some(a);
    assert_eq!(w.view_now().centre, ChunkKey::of([10, 0, 10]), "the arrival is where the world puts us");
    w.arrival = None;
    assert_eq!(w.view_now().centre, ChunkKey::of([200, 0, 0]), "after it, the view's focus again");
}

#[test]
fn standing_still_the_view_is_the_body_chunk() {
    let mut w = WorldClient::default();
    w.body.pos = [40.5, 0.0, -3.5];
    assert_eq!(w.view_now().centre, ChunkKey::of([40, 0, -4]));
    // jumping or a slow drop does not lead the view
    w.velocity = [0.0, 5.0, 0.0];
    assert_eq!(w.view_now().centre, ChunkKey::of([40, 0, -4]));
    w.velocity = [0.0, -20.0, 0.0];
    assert_eq!(w.view_now().centre, ChunkKey::of([40, 0, -4]));
}

#[test]
fn walking_at_16_m_a_second_leads_the_view_two_chunks_east() {
    let mut w = WorldClient { ready: true, ..WorldClient::default() };
    w.body.pos = [0.5, 0.0, 0.5];
    w.velocity = [64.0, 0.0, 0.0]; // blocks a second: 16 m/s
    assert_eq!(w.view_now().centre, ChunkKey::of([64, 0, 0]), "one second ahead is 64 blocks, 2 chunks");
    // faster than the cap: still 64 blocks
    w.velocity = [200.0, 0.0, 0.0];
    let p = w.led(w.body.pos, 16);
    assert!((p[0] - 64.5).abs() < 1e-3 && p[2] == 0.5, "{p:?}");
    assert_eq!(w.view_now().centre, ChunkKey::of([64, 0, 0]));
}

#[test]
fn a_walk_does_not_lead_and_a_flight_at_8_m_a_second_leads_by_32_blocks() {
    let mut w = WorldClient { ready: true, ..WorldClient::default() };
    w.body.pos = [28.5, 0.0, 0.5];
    // 6 m/s, a run: no lead, so stepping about at a chunk's edge sends no Views
    w.velocity = [24.0, 0.0, 0.0];
    assert_eq!(w.led(w.body.pos, 16), w.body.pos);
    // 8 m/s, flying: 32 blocks ahead, from chunk 0 to chunk 1
    w.velocity = [32.0, 0.0, 0.0];
    let p = w.led(w.body.pos, 16);
    assert!((p[0] - 60.5).abs() < 1e-4 && p[2] == 0.5, "{p:?}");
    assert_eq!(w.view_now().centre, ChunkKey::of([60, 0, 0]));
    // a velocity left over from before a menu or a join does not lead
    w.ready = false;
    assert_eq!(w.view_now().centre, ChunkKey::of([28, 0, 0]));
}

#[test]
fn a_fall_leads_the_view_down_by_up_to_a_quarter_of_its_radius() {
    let mut w = WorldClient { ready: true, stream_radius: 16, ..WorldClient::default() };
    w.body.pos = [0.5, 1000.5, 0.5];
    // 10 m/s down: 40 blocks below
    w.velocity = [0.0, -40.0, 0.0];
    let p = w.led(w.body.pos, 16);
    assert!((p[1] - 960.5).abs() < 1e-3 && p[0] == 0.5 && p[2] == 0.5, "{p:?}");
    // terminal speed, 60 m/s: held to 4 chunks (128 blocks) at a radius of 16
    w.velocity = [0.0, -240.0, 0.0];
    assert_eq!(w.view_now().centre, ChunkKey::of([0, 872, 0]));
    // a small radius still leads the horizontal cap's two chunks
    let p = w.led(w.body.pos, 4);
    assert!((p[1] - 936.5).abs() < 1e-3, "{p:?}");
    // a fall and a flight together lead both ways
    w.velocity = [64.0, -240.0, 0.0];
    assert_eq!(w.view_now().centre, ChunkKey::of([64, 872, 0]));
    // a NaN velocity leads nothing
    w.velocity = [f32::NAN; 3];
    assert_eq!(w.led(w.body.pos, 16), w.body.pos);
    // nor does a fall before the world is ready
    w.ready = false;
    w.velocity = [0.0, -240.0, 0.0];
    assert_eq!(w.led(w.body.pos, 16), w.body.pos);
}

#[test]
fn an_arrival_an_editor_focus_or_watching_is_not_led() {
    let mut w = WorldClient { ready: true, ..WorldClient::default() };
    w.body.pos = [0.5, 0.0, 0.5];
    w.velocity = [64.0, 0.0, 0.0];
    assert_eq!(w.view_now().centre, ChunkKey::of([64, 0, 0]));
    w.watch = true;
    assert_eq!(w.view_now().centre, ChunkKey::of([0, 0, 0]), "a watcher's view is the body's");
    w.watch = false;
    w.view_from = Some([200.5, 0.0, 0.5]);
    assert_eq!(w.view_now().centre, ChunkKey::of([200, 0, 0]), "the editor's focus, not led");
    w.view_from = None;
    let a = w.arrival([10.5, 0.0, 10.5], 0.0);
    w.arrival = Some(a);
    assert_eq!(w.view_now().centre, ChunkKey::of([10, 0, 10]), "an arrival wins over the lead");
}

#[test]
fn a_new_view_goes_out_when_the_led_centre_moves_and_the_body_chunks_stay_kept() {
    let mut w = WorldClient { stream_radius: 4, ready: true, ..Default::default() };
    w.body.pos = [0.5, 0.0, 0.5];
    assert!(w.stream().is_some(), "the first view");
    assert!(w.stream().is_none(), "standing: the same chunk");
    // chunks put in after that first view, so none is dropped before the lead moves
    let mut c = vox_core::world::Chunk::default();
    c.set([0, 0, 0], 1);
    for x in -10..90 {
        w.view.confirmed.put_chunk(ChunkKey([x, 0, 0]), c.clone());
    }
    // the led centre moves two chunks east: a new view
    w.velocity = [64.0, 0.0, 0.0];
    let v = w.stream().expect("the led centre moved");
    assert_eq!(v.centre, ChunkKey::of([64, 0, 0]));
    // kept: the body's chunk, and everything within radius + 2 of the led centre (chunk 2)
    assert!(w.view.confirmed.chunk(ChunkKey([0, 0, 0])).is_some(), "the body's own chunk");
    assert!(w.view.confirmed.chunk(ChunkKey([-4, 0, 0])).is_some(), "6 chunks behind the led centre");
    assert!(w.view.confirmed.chunk(ChunkKey([-5, 0, 0])).is_none(), "7 behind: dropped");
    assert!(w.view.confirmed.chunk(ChunkKey([8, 0, 0])).is_some(), "6 ahead of it: kept");
    assert!(w.view.confirmed.chunk(ChunkKey([9, 0, 0])).is_none(), "7 ahead: dropped");
}

fn palette() -> crate::blocks::Palette {
    crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
}

/// A client in a world of two blocks with one solid chunk at `key`.
fn crossing_client(key: ChunkKey) -> WorldClient {
    let mut w = WorldClient::new(Some("ws://h:7780/w/a/ws".into()), "me".into());
    w.names = vec!["grass".into(), "dirt".into()];
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    let mut c = Chunk::default();
    c.set([1, 2, 3], 1);
    w.view.confirmed.put_chunk(key, c);
    w.ready = true;
    w
}

#[test]
fn only_a_frame_that_moves_by_whole_chunks_carries_chunks() {
    use vox_core::travel::Frame;
    // an atlas edge: a tile over
    assert_eq!(chunk_shift(&Frame::moved([-1024.0, 0.0, 0.0])), Some([-32, 0, 0]));
    assert_eq!(chunk_shift(&Frame::moved([0.0, 0.0, 1024.0])), Some([0, 0, 32]));
    assert_eq!(chunk_shift(&Frame::SAME), Some([0, 0, 0]));
    // the way down from orbit: 40060 is not a multiple of 32
    assert_eq!(chunk_shift(&Frame::moved([0.0, -40060.0, 0.0])), None);
    // turned, or not a number
    assert_eq!(chunk_shift(&Frame { offset: [64.0, 0.0, 0.0], turn: 0.5 }), None);
    assert_eq!(chunk_shift(&Frame::moved([f32::NAN, 0.0, 0.0])), None);
}

#[test]
fn rekeying_moves_a_chunk_and_its_states_by_the_shift_and_looks_ids_up() {
    let mut old = vox_core::World::new(vox_core::Bounds::default(), 2);
    let mut c = Chunk::default();
    c.set([1, 2, 3], 1);
    old.put_chunk(ChunkKey([30, 1, -4]), c);
    let mut st = vox_core::state::ChunkStates::new();
    st.set(7, vox_core::state::Kind::Char, 9).unwrap();
    old.put_states(ChunkKey([30, 1, -4]), st.clone());
    let mut out = vox_core::World::new(vox_core::Bounds::default(), 2);
    rekey_into(&old, [-32, 0, 1], None, &mut out);
    assert!(out.chunk(ChunkKey([30, 1, -4])).is_none());
    assert_eq!(out.chunk(ChunkKey([-2, 1, -3])).map(|c| c.get([1, 2, 3])), Some(1));
    assert_eq!(out.states(ChunkKey([-2, 1, -3])), Some(&st));
    // the other world names its blocks in another order: grass is 2 there; a block it lacks is the fallback
    let table = id_table(&["grass".to_string(), "ice".to_string()], &["dirt".to_string(), "grass".to_string()], 1);
    assert_eq!(table, vec![0, 2, 1]);
    let mut named = vox_core::World::new(vox_core::Bounds::default(), 2);
    rekey_into(&old, [0; 3], Some(&table), &mut named);
    assert_eq!(named.get([30 * 32 + 1, 32 + 2, -4 * 32 + 3]), 2);
}

#[test]
fn the_prepared_view_is_centred_where_the_crossing_puts_you() {
    use vox_core::travel::Frame;
    // standing at x = 1000, walking east at 10 blocks a second; the next tile is 1024 over
    let v = prepared_view([1000.0, 5.0, 0.0], [10.0, 0.0, 0.0], &Frame::moved([-1024.0, 0.0, 0.0]), 8, 3, 500);
    // 3 s on is x = 1030, which is x = 6 there
    assert_eq!(v.centre, ChunkKey::of([6, 5, 0]));
    assert_eq!((v.radius, v.rings, v.budget_kbps), (8, 3, 500));
    // a request over what any world allows is brought down
    let big = prepared_view([0.0; 3], [0.0; 3], &Frame::SAME, 1000, 100, 0);
    assert_eq!((big.radius, big.rings), (vox_core::wire::MAX_VIEW_RADIUS, vox_core::wire::MAX_VIEW_RINGS));
}

#[test]
fn a_prepared_world_expires_after_its_time_without_a_crossing() {
    assert!(!prepared_expired(10.0, 10.0 + PREPARED_FOR));
    assert!(prepared_expired(10.0, 10.1 + PREPARED_FOR));
}

#[test]
fn a_welcome_after_an_aligned_crossing_keeps_the_carried_chunks_and_the_body() {
    use vox_core::travel::{Frame, Motion};
    let pal = palette();
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    w.meshes.insert(ChunkKey([30, 0, 0]), Entity::PLACEHOLDER);
    w.lights.insert([30 * 32 + 1, 2, 3], LightKind::Lamp);
    // across the east edge: the tile you came from is 1024 blocks west there
    let acts = w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", None, [-50.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
    assert_eq!(acts, vec![MeshAct::Shift(Entity::PLACEHOLDER, Vec3::new(-1024.0 * w.block_size(), 0.0, 0.0))]);
    assert_eq!(w.url.as_deref(), Some("ws://h:7780/w/b/ws"));
    assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_none());
    assert!(w.view.confirmed.chunk(ChunkKey([-2, 0, 0])).is_some(), "the same ground, re-keyed");
    assert!(w.meshes.contains_key(&ChunkKey([-2, 0, 0])) && !w.meshes.contains_key(&ChunkKey([30, 0, 0])));
    assert_eq!(w.lights.get(&[-63, 2, 3]), Some(&LightKind::Lamp));
    assert!(w.ready, "ground to walk on: no loading pause");
    assert_eq!(w.body.pos, [-50.0, 5.0, 2.0]);
    // the walk goes on while the link connects
    w.body.pos = [-49.0, 5.0, 2.0];
    let held = w.take_crossing();
    assert_eq!(held, Some(true));
    w.welcome(7, "b".into(), vec!["grass".into(), "dirt".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, held);
    assert!(w.view.confirmed.chunk(ChunkKey([-2, 0, 0])).is_some(), "the welcome does not start the view over");
    assert_eq!(w.body.pos, [-49.0, 5.0, 2.0], "nor put the body at the spawn");
    assert!(w.ready);
    assert!(w.meshes.contains_key(&ChunkKey([-2, 0, 0])));
}

#[test]
fn a_welcome_with_other_block_names_translates_the_carried_chunks() {
    use vox_core::travel::{Frame, Motion};
    let pal = palette();
    let mut w = crossing_client(ChunkKey([0, 0, 0]));
    w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", None, [1.0, 5.0, 1.0], Motion::default(), Frame::SAME, Vec::new());
    let held = w.take_crossing();
    w.welcome(7, "b".into(), vec!["dirt".into(), "grass".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, held);
    assert_eq!(w.view.get([1, 2, 3]), 2, "grass is the second block there");
}

#[test]
fn a_prepared_world_is_laid_in_over_the_carried_ground_with_its_palette() {
    use vox_core::travel::{Frame, Motion};
    let pal = palette();
    // an atlas edge: the tile you stand on is carried a tile west; the next tile is the prepared one
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    let mut next = vox_core::World::new(vox_core::Bounds::default(), 2);
    let mut c = Chunk::default();
    c.set([1, 2, 3], 1);
    next.put_chunk(ChunkKey([5, 0, 0]), c);
    w.prepared = Some(Prepared {
        url: "ws://h:7780/w/b/ws".into(),
        frame: Frame::moved([-1024.0, 0.0, 0.0]),
        link: open_link("ws://127.0.0.1:9/w/b/ws".into()),
        world: next,
        // in the prepared world's names, dirt is 1 and grass 2: the carried grass (1 here) must become 2
        names: vec!["dirt".into(), "grass".into()],
        settings: serde_json::Value::Null,
        far: FarStore::default(),
        chunks: 1,
        since: 0.0,
        welcomed: true,
        up: false,
        needs_packs: false,
    });
    w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", None, [-50.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
    assert!(w.prepared.is_none(), "the prepared world is taken by the crossing");
    assert_eq!(w.names, vec!["dirt".to_string(), "grass".to_string()]);
    assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_none());
    // the carried chunk, re-keyed from 30 to -2, with its grass translated
    assert_eq!(w.view.confirmed.get([-2 * 32 + 1, 2, 3]), 2);
    // the prepared chunk, laid in at 5 with its own dirt
    assert_eq!(w.view.confirmed.get([5 * 32 + 1, 2, 3]), 1);
}

#[test]
fn a_crossing_with_no_ground_waits_as_before_and_an_unaligned_one_keeps_nothing() {
    use vox_core::travel::{Frame, Motion};
    let pal = palette();
    // aligned, but nothing under the arrival point: the scene is kept, the body waits
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", None, [500.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
    assert!(!w.ready);
    assert_eq!(w.take_crossing(), Some(false));
    // the way down: not a whole number of chunks, and nothing prepared: the old way
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    let acts = w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", None, [0.0, 5.0, 0.0], Motion::default(), Frame::moved([0.0, -40060.0, 0.0]), Vec::new());
    assert!(acts.is_empty() && w.take_crossing().is_none() && !w.ready);
    assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_some());
}

/// A far trip's crossing arms the hold in the next world's welcome (which resets the waypoint state).
fn far_arrival_at(w: &mut WorldClient, at: [f32; 3]) {
    let mut a = w.arrival(at, 0.0);
    a.pos = at;
    w.ways.far_asked_for_test(w.now());
    w.far_turn(&mut a, 0.0);
    w.ways = w.ways.next_world(w.now(), false);
}

#[test]
fn an_arrival_offers_one_free_trip_and_from_limbo_the_pick_waits_for_somewhere_to_go() {
    let mut w = WorldClient::default();
    w.ready = true;
    w.ways = w.ways.next_world(w.now(), true);
    assert!(w.spawn_jump(), "just arrived: the free trip is yours");
    let none = crate::entities::WorldEntities::default();
    assert!(!w.take_spawn_pick(&none), "nothing found yet: no Travel screen");
    assert!(w.ways.spawn_pick, "still waiting for the found list");
    w.go_to(super::waypoints::WayId::Far(0));
    assert!(!w.spawn_jump(), "any trip spends it");
    // a world not reached from Limbo offers the trip but opens nothing
    w.ways = w.ways.next_world(w.now(), false);
    assert!(w.spawn_jump() && !w.ways.spawn_pick);
}

#[test]
fn a_far_arrival_is_held_until_its_ground_is_in() {
    let mut w = WorldClient::default();
    let at = [10.0, 20.0, 10.0];
    far_arrival_at(&mut w, at);
    assert!(w.hold_arrival_at(0.0), "held behind the veil from the welcome on, with no ground");
    assert_eq!(w.body.pos, at);
    // the feet's own chunk in: let go at once
    w.view.confirmed.put_chunk(ChunkKey::of([10, 20, 10]), vox_core::world::Chunk::filled(1));
    assert!(!w.hold_arrival_at(0.1));
    // a crossing nobody asked a far trip for holds nothing
    let mut other = WorldClient::default();
    other.ways = other.ways.next_world(0.0, false);
    assert!(!other.hold_arrival_at(0.0));
}

#[test]
fn a_lower_chunk_alone_does_not_release_a_far_arrival_until_the_stream_settles() {
    let mut w = WorldClient::default();
    let at = [10.0, 20.0, 10.0];
    assert_eq!(super::waypoints::ground_for_test(&w.view.confirmed, at), 0);
    far_arrival_at(&mut w, at);
    let below = ChunkKey::of([10, 20, 10]);
    let below = ChunkKey([below.0[0], below.0[1] - 1, below.0[2]]);
    w.view.confirmed.put_chunk(below, vox_core::world::Chunk::filled(1));
    assert_eq!(super::waypoints::ground_for_test(&w.view.confirmed, at), 1, "ground below only");
    assert!(w.hold_arrival_at(0.0), "the chunk below is not the ground at the feet");
    assert!(w.hold_arrival_at(0.5));
    // another chunk arrives: the quiet starts again
    w.view.confirmed.put_chunk(ChunkKey([50, 0, 50]), vox_core::world::Chunk::filled(1));
    assert!(w.hold_arrival_at(1.0));
    assert!(w.hold_arrival_at(1.5));
    assert!(!w.hold_arrival_at(1.8), "quiet for the settle time: let go");
}

#[test]
fn a_held_arrival_is_let_go_after_the_most() {
    let mut w = WorldClient::default();
    far_arrival_at(&mut w, [10.0, 20.0, 10.0]);
    let start = w.ways.arriving.map(|(_, t)| t).unwrap();
    assert!(w.hold_arrival_at(start + 9.0));
    assert!(!w.hold_arrival_at(start + 10.5));
}

/// A prepared world for `ws://h:7780/w/b/ws` holding one chunk (its dirt at [1, 2, 3]), as the
/// crossing tests below find it.
fn prepared_with_a_chunk(up: bool, welcomed: bool) -> Prepared {
    let mut next = vox_core::World::new(vox_core::Bounds::default(), 2);
    let mut c = Chunk::default();
    c.set([1, 2, 3], 1);
    next.put_chunk(ChunkKey([5, 0, 0]), c);
    Prepared {
        url: "ws://h:7780/w/b/ws".into(),
        frame: vox_core::travel::Frame::moved([-1024.0, 0.0, 0.0]),
        link: open_link("ws://127.0.0.1:9/w/b/ws".into()),
        world: next,
        names: vec!["dirt".into(), "grass".into()],
        settings: serde_json::Value::Null,
        far: FarStore::default(),
        chunks: 1,
        since: 0.0,
        welcomed,
        up,
        needs_packs: false,
    }
}

/// Crosses to `/w/b/ws` with `ticket`, through the atlas-edge frame the prepared worlds above use.
fn cross_with_ticket(w: &mut WorldClient) {
    use vox_core::travel::{Frame, Motion};
    let pal = palette();
    w.travelled(&pal, &crate::LocalAvatar::default(), "/w/b/ws", Some("t1.a.b".into()), [-50.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
}

fn sent_messages(w: &WorldClient) -> Vec<ToServer> {
    w.sent.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(|b| wire::decode::<ToServer>(b).ok()).collect()
}

#[test]
fn a_crossing_keeps_a_prepared_link_that_is_up_and_welcomed_and_promotes_it() {
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    w.prepared = Some(prepared_with_a_chunk(true, true));
    cross_with_ticket(&mut w);
    assert!(w.prepared.is_none());
    // the prepared link is the link now: no dial waits for a connect, and nothing is said but the Promote
    assert!(w.link.is_some(), "the prepared link was kept");
    assert!(w.session.greeted() && w.session.connected_at().is_some());
    assert_eq!(w.status, "Connected");
    let sent = sent_messages(&w);
    match sent.first() {
        Some(ToServer::Promote { protocol, token, .. }) => assert_eq!((*protocol, token.as_deref()), (PROTOCOL, Some("t1.a.b"))),
        other => panic!("the first message is a Promote: {other:?}"),
    }
    assert!(!sent.iter().any(|m| matches!(m, ToServer::Hello { .. })), "no Hello on a promoted link");
    assert!(w.ticket.is_none(), "the ticket went with the Promote");
    assert!(w.stats.events.iter().any(|(_, kind, _)| *kind == "promote"));
    assert!(w.awaiting_promoted_welcome, "a Ready before the promoted Welcome is the watcher's, and is ignored");
    assert!(w.cross_times.as_ref().is_some_and(|c| c.open.is_some()));
    // the prepared chunk is the view's
    assert_eq!(w.view.confirmed.get([5 * 32 + 1, 2, 3]), 1);
}

#[test]
fn a_crossing_without_a_link_that_is_up_and_welcomed_dials_as_before() {
    for (up, welcomed) in [(false, true), (true, false), (false, false)] {
        let mut w = crossing_client(ChunkKey([30, 0, 0]));
        w.prepared = Some(prepared_with_a_chunk(up, welcomed));
        cross_with_ticket(&mut w);
        assert!(w.prepared.is_none(), "up {up}, welcomed {welcomed}: the prepared world is dropped");
        assert!(w.link.is_none() && !w.session.greeted(), "up {up}, welcomed {welcomed}: a new socket and Hello follow");
        assert!(sent_messages(&w).is_empty());
        assert_eq!(w.ticket.as_deref(), Some("t1.a.b"), "the ticket waits for the Hello");
        assert!(!w.awaiting_promoted_welcome);
    }
}

#[test]
fn a_prepared_world_that_requires_packs_is_dialled_not_promoted() {
    let mut p = prepared_with_a_chunk(true, true);
    let packs = ToClient::Packs { required: vec![wire::PackRef { id: "cave-stone".into(), version: "1.0.0".into(), blake3: "00".repeat(32), offset: 2048, count: 2 }] };
    assert!(!receive::take_prepared(&mut p, Incoming::Data(wire::encode(&packs)), None, None));
    assert!(p.needs_packs);
    let mut w = crossing_client(ChunkKey([30, 0, 0]));
    w.prepared = Some(p);
    cross_with_ticket(&mut w);
    assert!(w.prepared.is_none());
    assert!(w.link.is_none() && !w.session.greeted(), "a new socket and Hello follow");
    assert!(sent_messages(&w).is_empty());
    assert_eq!(w.ticket.as_deref(), Some("t1.a.b"), "the ticket waits for the Hello");
    // an empty list (a world with no packs) leaves it promotable
    let mut p = prepared_with_a_chunk(true, true);
    receive::take_prepared(&mut p, Incoming::Data(wire::encode(&ToClient::Packs { required: Vec::new() })), None, None);
    assert!(!p.needs_packs);
}

#[test]
fn a_status_other_than_connected_on_the_prepared_link_clears_up_and_welcomed() {
    let mut p = prepared_with_a_chunk(false, true);
    assert!(!receive::take_prepared(&mut p, Incoming::Status("Connected".into()), None, None));
    assert!(p.up);
    for status in ["Reconnecting", "Closed", "Can't reach the world: no"] {
        p.up = true;
        p.welcomed = true;
        assert!(!receive::take_prepared(&mut p, Incoming::Status(status.into()), None, None));
        assert!(!p.up && !p.welcomed, "{status}");
        assert!(p.world.chunk(ChunkKey([5, 0, 0])).is_some(), "the chunks stay");
    }
}

#[test]
fn edits_and_state_changes_on_the_prepared_link_keep_its_chunks_current() {
    use vox_core::wire::Applied;
    let mut p = prepared_with_a_chunk(true, true);
    let edits = ToClient::Edits(vec![
        Applied { seq: 1, player: 9, id: 0, cell: [5 * 32 + 1, 2, 3], block: 2 },
        // a chunk the prepared world does not hold: nothing to change, no chunk made
        Applied { seq: 2, player: 9, id: 0, cell: [9 * 32, 0, 0], block: 2 },
    ]);
    assert!(!receive::take_prepared(&mut p, Incoming::Data(wire::encode(&edits)), None, None));
    assert_eq!(p.world.get([5 * 32 + 1, 2, 3]), 2);
    assert!(p.world.chunk(ChunkKey([9, 0, 0])).is_none());
    // not welcomed (a new watcher's chunks are still to come): ignored
    p.welcomed = false;
    let again = ToClient::Edits(vec![Applied { seq: 3, player: 9, id: 0, cell: [5 * 32 + 1, 2, 3], block: 1 }]);
    receive::take_prepared(&mut p, Incoming::Data(wire::encode(&again)), None, None);
    assert_eq!(p.world.get([5 * 32 + 1, 2, 3]), 2);
    // a Bye is reported
    assert!(receive::take_prepared(&mut p, Incoming::Data(wire::encode(&ToClient::Bye { why: "x".into() })), None, None));
}

/// A client signed in at `ws://h:7780/w/a/ws` that has been sent a resume token there.
fn client_with_a_resume_token() -> WorldClient {
    let mut w = WorldClient::new(Some("ws://h:7780/w/a/ws".into()), "me".into());
    w.token = Some("v1.a.b".into());
    w.token_host = Some("h".into());
    w.resume = w.url.clone().map(|u| (u, "r1.a.b".into()));
    w
}

fn the_hello(w: &WorldClient) -> Option<ToServer> {
    sent_messages(w).into_iter().find(|m| matches!(m, ToServer::Hello { .. }))
}

#[test]
fn the_newest_resume_token_is_kept_for_the_world_that_sent_it() {
    let mut w = WorldClient::new(Some("ws://h:7780/w/a/ws".into()), "me".into());
    w.resume = None;
    w.resume = w.url.clone().map(|u| (u, "r1.old".into()));
    w.resume = w.url.clone().map(|u| (u, "r1.new".into()));
    assert_eq!(w.resume.as_ref().map(|(u, t)| (u.as_str(), t.as_str())), Some(("ws://h:7780/w/a/ws", "r1.new")));
}

#[test]
fn a_redial_of_the_same_world_sends_the_resume_token_once() {
    let mut w = client_with_a_resume_token();
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    match the_hello(&w) {
        Some(ToServer::Hello { token, resume, .. }) => assert_eq!((token.as_deref(), resume.as_deref()), (Some("v1.a.b"), Some("r1.a.b"))),
        other => panic!("no hello: {other:?}"),
    }
    assert!(w.resume.is_none(), "it is used up");
}

#[test]
fn a_resume_token_is_not_sent_to_another_world_or_with_a_ticket() {
    // another url (the world changed without a crossing noticing, or a crossing dropped it)
    let mut w = client_with_a_resume_token();
    w.url = Some("ws://h:7780/w/b/ws".into());
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    assert!(matches!(the_hello(&w), Some(ToServer::Hello { resume: None, token: Some(_), .. })));

    // a crossing drops it
    let mut w = client_with_a_resume_token();
    w.travel("/w/b/ws", w.arrival(Default::default(), 0.0));
    assert!(w.resume.is_none());
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    assert!(matches!(the_hello(&w), Some(ToServer::Hello { resume: None, .. })));

    // a ticket is the way in, not a sign-in token
    let mut w = client_with_a_resume_token();
    w.ticket = Some("t1.a.b".into());
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    assert!(matches!(the_hello(&w), Some(ToServer::Hello { resume: None, .. })));

    // no sign-in token, no resume
    let mut w = client_with_a_resume_token();
    w.token = None;
    receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
    assert!(matches!(the_hello(&w), Some(ToServer::Hello { resume: None, .. })));
}

#[test]
fn topdown_view_is_the_follow_camera_from_above_only() {
    let mut w = WorldClient { cam_mode: CamMode::Diablo, ..Default::default() };
    assert!(w.topdown_view());
    w.cam_mode = CamMode::Behind;
    assert!(!w.topdown_view());
    w.cam_mode = CamMode::Diablo;
    w.watch = true;
    assert!(!w.topdown_view(), "the watcher's drift");
    w.watch = false;
    w.view_from = Some([0.0, 0.0, 0.0]);
    assert!(!w.topdown_view(), "the editor's orbit");
    w.view_from = None;
    w.shot = Some(0);
    assert!(!w.topdown_view(), "a fixed shot");
    w.shot = None;
    w.forced_shot = Some(0);
    assert!(!w.topdown_view(), "a forced shot");
}

#[test]
fn detail_now_keeps_the_old_rows_without_a_detail() {
    let w = WorldClient { cam_mode: CamMode::Diablo, ..Default::default() };
    // Vox Stream has no Detail resource
    assert_eq!(w.detail_now(None), crate::detail::Detail::default());
    let d = crate::detail::Profile::Desktop.detail();
    assert_eq!(w.detail_now(Some(&d)).lod_rings, 0);
    let behind = WorldClient { cam_mode: CamMode::Behind, ..Default::default() };
    assert_eq!(behind.detail_now(Some(&d)), d);
}
