//! What a report says about a player: the blocks they added net (a block into air counts, a
//! break takes one back, a replacement or no change counts nothing), and whether they moved
//! since the last report. No socket: edits go through `message`, the report through
//! `report_players`.

use crate::world::*;

/// Where the test player stands (feet, in blocks): every cell the tests edit is in reach.
const AT: [f32; 3] = [0.5, 3.0, 0.5];

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-net-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    // the tests make thousands of edits in a row: the edit rate is not what they check
    c.edit_rate = 1_000_000.0;
    WorldState::open(c).unwrap()
}

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A world with the real palette and burn rules (leaves burn, fire is on), in dry air.
fn open_burning(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-net-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.fire = true;
    c.edit_rate = 1_000_000.0;
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    s
}

fn block_id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A signed-in player joins standing at `at`. The receiver must live as long as the test: a
/// player whose channel is closed is removed.
fn join(s: &mut WorldState, at: [f32; 3]) -> (u64, mpsc::Receiver<Message>) {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], Some(7), Some(at), None);
    (1, rx)
}

fn edit(s: &mut WorldState, conn: u64, cell: [i32; 3], block: u16) {
    s.message(conn, ToServer::Edit { id: 0, cell, block });
}

/// Moves the player on `conn` to `to`, as a pose they could reach would.
fn move_to(s: &mut WorldState, conn: u64, to: [f32; 3]) {
    s.players.get_mut(&conn).unwrap().at = Some(to);
}

/// The report's (edits, active) for the one signed-in player in the world.
fn report(s: &mut WorldState) -> (i64, bool) {
    let v = s.report_players();
    assert_eq!(v.len(), 1, "one signed-in player is reported");
    (v[0]["edits"].as_i64().unwrap(), v[0]["active"].as_bool().expect("the report says whether the player moved"))
}

/// `n` by `n` cells at height `y`, from the origin, all in reach of `AT`.
fn square(n: i32, y: i32) -> Vec<[i32; 3]> {
    (0..n).flat_map(|x| (0..n).map(move |z| [x, y, z])).collect()
}

/// A world whose Settings entity says `json`, taken up as the entities are (see
/// `refresh_from_entities`).
fn open_with_settings(name: &str, json: &str) -> WorldState {
    let mut s = open(name);
    let seq = s.seq + 1;
    let settings = Component::Settings(Settings { json: json.into() });
    s.entities.put(seq, 0, "unit".into(), None, None, settings).expect("a settings entity");
    s.seq = seq;
    s.refresh_from_entities();
    s
}

/// Everything waiting in a player's channel, decoded.
fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// The trips in `got`: each one's url and arrival point.
fn trips_in(got: &[ToClient]) -> Vec<(String, [f32; 3])> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::Travel { url, arrive, .. } => Some((url.clone(), *arrive)),
            _ => None,
        })
        .collect()
}

/// A world with damage on (`"damage": true`), for the health tests.
fn open_damage(name: &str) -> WorldState {
    open_with_settings(name, r#"{"damage": true}"#)
}

#[test]
fn health_joiner_is_sent_full_health_after_the_welcome() {
    let mut s = open_damage("health-join");
    let (_conn, mut rx) = join(&mut s, AT);
    let got = received(&mut rx);
    let welcome = got.iter().position(|m| matches!(m, ToClient::Welcome { .. })).expect("a welcome");
    let health = got.iter().position(|m| *m == ToClient::Health { hp: 20, max: 20 }).expect("full health");
    assert!(health > welcome, "health comes after the welcome: {got:?}");
}

#[test]
fn health_is_not_sent_without_damage() {
    for json in [r#"{}"#, r#"{"damage": false}"#, r#"{"damage": "true"}"#, r#"{"limbo": true, "damage": true}"#] {
        let mut s = open_with_settings("health-off", json);
        let (_conn, mut rx) = join(&mut s, AT);
        assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "no health in {json}");
    }
}

#[test]
fn health_witness_is_sent_none() {
    let mut s = open_damage("health-witness");
    let (tx, mut rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Wit".into(), vec![], Some(7), Some(AT), None, true);
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a witness has no health");
}

#[test]
fn health_hurts_send_one_message_a_tick() {
    let mut s = open_damage("health-hurt");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 5);
    s.hurt(conn, 3);
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "nothing is sent before the flush");
    s.health_flush();
    assert_eq!(received(&mut rx).iter().filter(|m| **m == ToClient::Health { hp: 12, max: 20 }).count(), 1, "two hits, one message");
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "no change, no message");
}

#[test]
fn health_heal_is_capped_at_full() {
    let mut s = open_damage("health-heal");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 4);
    s.heal(conn, 9);
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "healed back to full: no change to send");
    s.hurt(conn, 1);
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 19, max: 20 }));
}

#[test]
fn health_regenerates_after_a_quiet_time() {
    let mut s = open_damage("health-regen");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 5);
    s.health_flush();
    received(&mut rx);
    // a hit a moment ago: nothing comes back yet
    s.health_at = Instant::now().checked_sub(Duration::from_secs(2)).expect("a clock that far back");
    s.health_step();
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "too soon after a hit");
    // the quiet time has passed: one half-heart back
    s.started = Instant::now().checked_sub(Duration::from_secs(100)).expect("a clock that far back");
    s.health_at = Instant::now().checked_sub(Duration::from_secs(2)).expect("a clock that far back");
    s.health_step();
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 16, max: 20 }));
}

#[test]
fn health_death_with_limbo_sends_one_trip() {
    let mut s = open_damage("health-death-limbo");
    s.cfg.limbo = Some(":7780".into());
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 20);
    let got = received(&mut rx);
    let zero = got.iter().position(|m| *m == ToClient::Health { hp: 0, max: 20 }).expect("the 0 is sent");
    let trip = got.iter().position(|m| matches!(m, ToClient::Travel { .. })).expect("a trip to Limbo");
    assert!(zero < trip, "the 0 goes before the trip: {got:?}");
    assert_eq!(trips_in(&got), vec![(":7780".to_string(), [0.0; 3])]);
    // dead once: a second hit before they are gone sends no second trip
    s.hurt(conn, 20);
    assert!(trips_in(&received(&mut rx)).is_empty(), "dead once: no second trip");
}

#[test]
fn health_death_without_limbo_respawns_at_the_spawn() {
    let mut s = open_damage("health-death-spawn");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 20);
    let spawn = s.spawn;
    let got = received(&mut rx);
    assert!(got.contains(&ToClient::Health { hp: 0, max: 20 }), "the 0 is sent: {got:?}");
    assert!(got.iter().any(|m| matches!(m, ToClient::Correct { at } if *at == spawn)), "back at the spawn");
    assert!(got.contains(&ToClient::Health { hp: 20, max: 20 }), "back at full health");
    assert!(trips_in(&got).is_empty(), "no Limbo, no trip");
    // back up and not dead: a later death counts again
    s.hurt(conn, 20);
    let again = received(&mut rx);
    assert!(again.iter().any(|m| matches!(m, ToClient::Correct { at } if *at == spawn)), "a second death is not ignored");
}

#[test]
fn health_respawn_without_limbo_heals() {
    let mut s = open_damage("health-respawn-heal");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.hurt(conn, 5);
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 15, max: 20 }));
    s.message(conn, ToServer::Respawn);
    s.health_flush();
    let got = received(&mut rx);
    assert!(got.contains(&ToClient::Health { hp: 20, max: 20 }), "healed by the respawn: {got:?}");
}

#[test]
fn health_drowning_hurts_once_the_breath_is_gone() {
    let mut s = open_falls("health-drown", r#"{"damage": true}"#);
    let water = block_id(&s, "water");
    // the feet and the head (0.9 of the height above the feet: cell 9, the height is in blocks) are in water
    s.world.set([0, 3, 0], water);
    s.world.set([0, 9, 0], water);
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    for _ in 0..15 {
        heat_second(&mut s);
    }
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "15 s of breath: no hurt");
    heat_second(&mut s);
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 19, max: 20 }), "out of breath costs a half-heart");
}

#[test]
fn health_a_dip_under_water_does_not_drown() {
    let mut s = open_falls("health-dip", r#"{"damage": true}"#);
    let water = block_id(&s, "water");
    s.world.set([0, 3, 0], water);
    s.world.set([0, 9, 0], water);
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    for _ in 0..10 {
        heat_second(&mut s);
    }
    // up for two seconds, then under again for ten: the breath is full each time
    s.world.set([0, 3, 0], 0);
    s.world.set([0, 9, 0], 0);
    for _ in 0..2 {
        heat_second(&mut s);
    }
    s.world.set([0, 3, 0], water);
    s.world.set([0, 9, 0], water);
    for _ in 0..10 {
        heat_second(&mut s);
    }
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a short dip is no hurt");
}

/// The real palette (slabs and their shapes too, so `planks_slab_bottom` is a name) in a world with
/// the Settings `json`, trusting the moves so a test may pose anywhere. For the fall tests.
fn open_falls(name: &str, json: &str) -> WorldState {
    const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));
    let dir = std::env::temp_dir().join(format!("vox-net-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vox_core::palette_names_with(BLOCKS, SHAPES).unwrap());
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.edit_rate = 1_000_000.0;
    c.trust_moves = true;
    let mut s = WorldState::open(c).unwrap();
    let seq = s.seq + 1;
    s.entities.put(seq, 0, "unit".into(), None, None, Component::Settings(Settings { json: json.into() })).expect("a settings entity");
    s.seq = seq;
    s.refresh_from_entities();
    s
}

/// A stone floor under `AT`: its top is at 3.0, where `AT`'s feet stand.
fn falls_floor(s: &mut WorldState) {
    let stone = block_id(s, "stone");
    s.world.set([0, 2, 0], stone);
}

#[test]
fn health_fall_onto_a_floor_hurts_by_the_table() {
    let mut s = open_falls("health-fall", r#"{"damage": true}"#);
    falls_floor(&mut s);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    // 40 blocks (10 m) up in the air, then down onto the floor: 6 half-hearts past the first 4 m
    s.message(conn, ToServer::Pose { at: [AT[0], 43.0, AT[2]], blob: vec![] });
    s.message(conn, ToServer::Pose { at: AT, blob: vec![] });
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 14, max: 20 }), "a 10 m drop costs 6");
}

#[test]
fn health_fall_into_water_does_not_hurt() {
    let mut s = open_falls("health-water", r#"{"damage": true}"#);
    let water = block_id(&s, "water");
    for y in 0..=2 {
        s.world.set([0, y, 0], water);
    }
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Pose { at: [AT[0], 43.0, AT[2]], blob: vec![] });
    s.message(conn, ToServer::Pose { at: AT, blob: vec![] });
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a drop into water is no fall");
}

#[test]
fn health_teleport_is_not_a_fall() {
    let mut s = open_falls("health-teleport", r#"{"damage": true}"#);
    falls_floor(&mut s);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Pose { at: [AT[0], 43.0, AT[2]], blob: vec![] });
    let id = s.players.get(&conn).unwrap().id;
    s.script_move(id, AT);
    s.message(conn, ToServer::Pose { at: AT, blob: vec![] });
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a teleport is no fall");
}

#[test]
fn health_a_short_drop_and_a_slab_step_do_not_hurt() {
    let mut s = open_falls("health-slab", r#"{"damage": true}"#);
    let slab = block_id(&s, "planks_slab_bottom");
    // the slab's top is 2.5: a 1 block step down onto it, and a drop of 3.1 m (12.5 blocks), cost nothing
    s.world.set([0, 2, 0], slab);
    let (conn, mut rx) = join(&mut s, [0.5, 2.5, 0.5]);
    received(&mut rx);
    s.message(conn, ToServer::Pose { at: [0.5, 3.5, 0.5], blob: vec![] });
    s.message(conn, ToServer::Pose { at: [0.5, 2.5, 0.5], blob: vec![] });
    s.message(conn, ToServer::Pose { at: [0.5, 15.0, 0.5], blob: vec![] });
    s.message(conn, ToServer::Pose { at: [0.5, 2.5, 0.5], blob: vec![] });
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a step and a drop under 4 m are no fall");
    // a fall from 10 m onto the same slab does hurt: the slab is a floor
    s.message(conn, ToServer::Pose { at: [0.5, 43.0, 0.5], blob: vec![] });
    s.message(conn, ToServer::Pose { at: [0.5, 2.5, 0.5], blob: vec![] });
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 14, max: 20 }), "a 10 m drop onto a slab costs 6");
}

#[test]
fn health_fall_with_damage_off_is_no_fall() {
    let mut s = open_falls("health-fall-off", r#"{}"#);
    falls_floor(&mut s);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Pose { at: [AT[0], 43.0, AT[2]], blob: vec![] });
    s.message(conn, ToServer::Pose { at: AT, blob: vec![] });
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "no damage, no health");
}

/// A player's heat clock backed a second, then one `health_step` and its flush: one second in heat.
fn heat_second(s: &mut WorldState) {
    s.health_at = Instant::now().checked_sub(Duration::from_secs(2)).expect("a clock that far back");
    s.health_step();
    s.health_flush();
}

#[test]
fn health_magma_hurts_each_second_and_leaving_it_stops() {
    let mut s = open_falls("health-magma", r#"{"damage": true}"#);
    let magma = block_id(&s, "magma");
    // AT's feet stand on the magma cell at (0, 2, 0)
    s.world.set([0, 2, 0], magma);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    heat_second(&mut s);
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 19, max: 20 }), "standing on magma costs a half-heart");
    heat_second(&mut s);
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 18, max: 20 }), "the next second costs another");
    move_to(&mut s, conn, [5.5, 3.0, 5.5]);
    heat_second(&mut s);
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "off the magma is no heat");
}

#[test]
fn health_a_burning_block_beside_the_feet_hurts() {
    let mut s = open_falls("health-burn-beside", r#"{"damage": true}"#);
    let stone = block_id(&s, "stone");
    // the block east of the feet's cell, at feet height
    s.world.set([1, 3, 0], stone);
    s.world.set_state([1, 3, 0], Kind::Burning, 500).unwrap();
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    heat_second(&mut s);
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 19, max: 20 }), "a burning block beside the feet hurts");
}

#[test]
fn health_fire_under_water_does_not_hurt() {
    let mut s = open_falls("health-burn-water", r#"{"damage": true}"#);
    let stone = block_id(&s, "stone");
    let water = block_id(&s, "water");
    s.world.set([1, 3, 0], stone);
    s.world.set_state([1, 3, 0], Kind::Burning, 500).unwrap();
    // the feet and the head are in water: the fire beside them is out
    s.world.set([0, 3, 0], water);
    s.world.set([0, 4, 0], water);
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    heat_second(&mut s);
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "water puts the fire out");
}

#[test]
fn health_heat_with_damage_off_hurts_nobody() {
    let mut s = open_falls("health-heat-off", r#"{}"#);
    let magma = block_id(&s, "magma");
    s.world.set([0, 2, 0], magma);
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    heat_second(&mut s);
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "no damage, no heat");
}

#[test]
fn health_a_burning_plants_flame_hurts() {
    let mut s = forest_falls("health-plant-flame");
    // the anchor (the ground under the root) of a plant near the origin
    let mut anchor = None;
    for cx in -1..=1 {
        for cz in -1..=1 {
            let skips = s.rules.root_skips();
            if let Some(a) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).map(|p| p.anchor) {
                anchor = anchor.or(Some(a));
            }
        }
    }
    let a = anchor.expect("no plant near the origin");
    // the feet half a block into the root's cell: the body covers the flame above the anchor, and
    // stands on nothing burning
    let at = [a[0] as f32 + 0.5, a[1] as f32 + 1.5, a[2] as f32 + 0.5];
    let (_conn, mut rx) = join(&mut s, at);
    received(&mut rx);
    heat_second(&mut s);
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "an unlit plant does not hurt");
    s.world.set_state(a, Kind::Burning, 500).unwrap();
    heat_second(&mut s);
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 19, max: 20 }), "the flame above a burning anchor hurts");
}

/// The forest of the plant tests, under the falls' settings: grass at y 10 over x and z -20..20 (a
/// paint makes it forest; a plant's seed needs one), and a stone floor at (60, 10, 60) for bare ground to
/// compare with. Trusting the moves, so a test may pose anywhere.
fn forest_falls(name: &str) -> WorldState {
    let mut s = open_falls(name, r#"{"damage": true, "biome": "forest"}"#);
    let grass = block_id(&s, "grass");
    let stone = block_id(&s, "stone");
    for x in -20..20 {
        for z in -20..20 {
            s.world.set([x, 10, z], grass);
        }
    }
    s.world.set([60, 10, 60], stone);
    let seq = s.seq + 1;
    let paint = Component::BiomePaint(vox_core::entity::BiomePaint { at: [-20, -20], size: [40, 40], biome: "forest".into() });
    s.entities.put(seq, 0, "unit".into(), None, None, paint).expect("a biome paint");
    s.seq = seq;
    s.refresh_from_entities();
    s
}

#[test]
fn health_a_grown_trunk_is_a_floor() {
    let mut s = forest_falls("health-trunk");
    // the highest trunk cell of the plants near the origin: the air above it is clear for the drop
    let mut top_cell: Option<[i32; 3]> = None;
    for cx in -1..=1 {
        for cz in -1..=1 {
            let skips = s.rules.root_skips();
            let Some(p) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).cloned() else { continue };
            let cells = vox_core::plants::cells(&p.placed, &vox_core::plants::grow(&p.placed));
            for (c, part) in cells {
                if part == vox_core::plants::Part::Trunk && top_cell.is_none_or(|t| c[1] > t[1]) {
                    top_cell = Some(c);
                }
            }
        }
    }
    let trunk = top_cell.expect("no trunk near the origin");
    let top = [trunk[0] as f32 + 0.5, trunk[1] as f32 + 1.0, trunk[2] as f32 + 0.5];
    let bare = [60.5, 11.0, 60.5];
    let (conn, mut rx) = join(&mut s, bare);
    received(&mut rx);
    // a quarter block down onto the trunk's top costs nothing
    s.message(conn, ToServer::Pose { at: [top[0], top[1] + 1.0, top[2]], blob: vec![] });
    s.message(conn, ToServer::Pose { at: top, blob: vec![] });
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a step onto a trunk is no fall");
    // a 10 m drop onto the trunk hurts as a drop onto stone does: the trunk is a floor (health.md section c)
    s.message(conn, ToServer::Pose { at: [top[0], top[1] + 40.0, top[2]], blob: vec![] });
    s.message(conn, ToServer::Pose { at: top, blob: vec![] });
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 14, max: 20 }), "a 10 m drop onto a trunk costs 6");
    // the same drop onto bare stone costs the same
    s.message(conn, ToServer::Pose { at: [60.5, 51.0, 60.5], blob: vec![] });
    s.message(conn, ToServer::Pose { at: bare, blob: vec![] });
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 8, max: 20 }), "a 10 m drop onto stone costs 6");
}

/// The actions a script's call hands the world after the judge, applied as `script_apply` applies
/// them (the trigger's id only names the block edits' author, so any id will do here).
fn apply_script(s: &mut WorldState, actions: &[vox_core::trigger::Action]) {
    s.script_apply(EntityId(0), "health-test", 0, &vox_core::trigger::Authority::World, actions, &[]);
}

#[test]
fn health_a_script_hurts_and_heals_a_player() {
    use vox_core::trigger::Action;
    let mut s = open_damage("health-script");
    let (conn, mut rx) = join(&mut s, AT);
    let id = s.players[&conn].id;
    received(&mut rx);
    apply_script(&mut s, &[Action::Damage { player: id, half_hearts: 5 }]);
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 15, max: 20 }), "a script's damage 5 leaves 15");
    apply_script(&mut s, &[Action::Heal { player: id, half_hearts: 2 }]);
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 17, max: 20 }), "a script's heal 2 gives 2 back");
    // a player who has left since the judge is skipped, not an error
    apply_script(&mut s, &[Action::Damage { player: id + 100, half_hearts: 5 }]);
}

#[test]
fn health_a_script_does_nothing_with_damage_off() {
    use vox_core::trigger::Action;
    let mut s = open_with_settings("health-script-off", r#"{"damage": false}"#);
    let (conn, mut rx) = join(&mut s, AT);
    let id = s.players[&conn].id;
    received(&mut rx);
    apply_script(&mut s, &[Action::Damage { player: id, half_hearts: 5 }, Action::Heal { player: id, half_hearts: 1 }]);
    s.health_flush();
    assert!(!received(&mut rx).iter().any(|m| matches!(m, ToClient::Health { .. })), "a script sends no health in a world with damage off");
}

#[test]
fn respawn_too_soon_is_ignored() {
    let mut s = open_with_settings("respawn-soon", r#"{"limbo": true, "respawn": {"url": ":7784", "arrive": [1, 2, 3], "yaw": 90, "wait_s": 5, "auto_s": 60}}"#);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Respawn);
    assert!(trips_in(&received(&mut rx)).is_empty(), "the wait has not passed: no trip");
}

#[test]
fn respawn_after_the_wait_travels_to_the_destination() {
    let mut s = open_with_settings("respawn-after", r#"{"limbo": true, "respawn": {"url": ":7784", "arrive": [1, 2, 3], "yaw": 90, "wait_s": 0}}"#);
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Respawn);
    assert_eq!(trips_in(&received(&mut rx)), vec![(":7784".to_string(), [1.0, 2.0, 3.0])]);
}

#[test]
fn respawn_is_automatic_after_auto_s_and_only_once() {
    let mut s = open_with_settings("respawn-auto", r#"{"limbo": true, "respawn": {"url": ":7784", "auto_s": 0}}"#);
    let (_conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    // limbo_step looks once a second: pretend the last look was long ago
    s.limbo_at = Instant::now().checked_sub(Duration::from_secs(2)).expect("a clock that far back");
    s.limbo_step();
    assert_eq!(trips_in(&received(&mut rx)), vec![(":7784".to_string(), [0.0; 3])]);
    s.limbo_at = Instant::now().checked_sub(Duration::from_secs(2)).expect("a clock that far back");
    s.limbo_step();
    assert!(trips_in(&received(&mut rx)).is_empty(), "sent on once");
}

#[test]
fn respawn_elsewhere_goes_to_limbo() {
    let mut s = open("respawn-elsewhere");
    s.cfg.limbo = Some(":7780".into());
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Respawn);
    assert_eq!(trips_in(&received(&mut rx)), vec![(":7780".to_string(), [0.0; 3])]);
}

#[test]
fn respawn_without_limbo_goes_to_spawn() {
    let mut s = open("respawn-spawn");
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    s.message(conn, ToServer::Respawn);
    let spawn = s.spawn;
    let got = received(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Correct { at } if *at == spawn)), "back at the spawn");
    assert!(trips_in(&got).is_empty(), "no Limbo, no trip");
}

#[test]
fn falling_out_goes_to_limbo() {
    let mut s = open("falling-out");
    s.cfg.limbo = Some(":7780".into());
    let (conn, mut rx) = join(&mut s, AT);
    received(&mut rx);
    let below = s.cfg.bounds.lo[1] as f32 - 65.0;
    s.message(conn, ToServer::Pose { at: [AT[0], below, AT[2]], blob: vec![] });
    assert_eq!(trips_in(&received(&mut rx)), vec![(":7780".to_string(), [0.0; 3])]);
    // still below: the same fall is not sent on again
    s.message(conn, ToServer::Pose { at: [AT[0], below - 1.0, AT[2]], blob: vec![] });
    assert!(trips_in(&received(&mut rx)).is_empty(), "once per fall");
}

/// A second signed-in player, on `conn` of `account`, standing at `at`.
fn join_as(s: &mut WorldState, conn: u64, account: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(account), Some(at), None);
    rx
}

/// Makes the player on `conn` a witness, as admission does (`Event::Join` with `witness`).
fn make_witness(s: &mut WorldState, conn: u64) {
    s.players.get_mut(&conn).unwrap().witness = true;
}

/// A doorway named "gate" in the z plane at `at` (feet, blocks), leading to `url`.
fn gate(s: &mut WorldState, at: [f32; 3], url: &str, arrive: [f32; 3]) {
    let p = Portal { name: "gate".into(), at, axis: Axis::Z, size: [8.0, 16.0], yaw: 0.0, level: "gate".into(), to: Dest::Url { url: url.into(), arrive }, key: None };
    let seq = s.seq + 1;
    s.entities.put(seq, 0, "unit".into(), None, None, Component::Portal(p)).expect("a doorway");
    s.seq = seq;
    s.refresh_from_entities();
}

/// The gate's sill (feet, blocks): a player standing on it is in the doorway.
const SILL: [f32; 3] = [0.5, 3.0, 1.5];
/// Far from the gate and the bottom: a player here is not at the doorway.
const FAR_OFF: [f32; 3] = [0.5, 3.0, 300.5];

/// A witness's far pose is taken as it is, and a player's is corrected (witness.md section 3).
#[test]
fn witness_far_pose_is_accepted_and_a_players_is_corrected() {
    let far = [400.5, AT[1], 400.5];
    let mut s = open("witness-pose");
    let mut player = join_as(&mut s, 1, 7, AT);
    let _witness = join_as(&mut s, 2, 8, AT);
    make_witness(&mut s, 2);
    received(&mut player);
    s.message(1, ToServer::Pose { at: far, blob: vec![] });
    s.message(2, ToServer::Pose { at: far, blob: vec![] });
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::Correct { .. })), "a player's far pose is corrected");
    assert_eq!(s.players[&1].at, Some(AT), "a player stays where the world last checked it");
    assert_eq!(s.players[&2].at, Some(far), "a witness's far pose is taken as it is");
}

/// Through a doorway from its sill, a witness travels as a player does, and to the same place;
/// a player far off is refused, and a witness far off goes through from where its pose puts it.
#[test]
fn witness_through_from_the_sill_travels_and_a_player_far_off_does_not() {
    let mut s = open("witness-through");
    gate(&mut s, SILL, ":7781", [9.0, 3.0, 9.0]);
    let mut player = join_as(&mut s, 1, 7, SILL);
    let mut witness = join_as(&mut s, 2, 8, SILL);
    make_witness(&mut s, 2);
    s.message(1, ToServer::Pose { at: SILL, blob: vec![] });
    s.message(2, ToServer::Pose { at: SILL, blob: vec![] });
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    s.message(2, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    let (player_trip, witness_trip) = (trips_in(&received(&mut player)), trips_in(&received(&mut witness)));
    assert_eq!(player_trip.len(), 1, "a player at the sill travels");
    assert_eq!(witness_trip, player_trip, "a witness at the sill arrives where a player does");

    move_to(&mut s, 1, FAR_OFF);
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    assert!(trips_in(&received(&mut player)).is_empty(), "a player far off is refused");
    s.message(2, ToServer::Pose { at: FAR_OFF, blob: vec![] });
    s.message(2, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(trips_in(&received(&mut witness)).len(), 1, "a witness far off goes through");
}

/// Off the bottom, a witness far above the floor is answered and a player there is not.
#[test]
fn witness_down_from_far_above_the_bottom_travels_and_a_player_does_not() {
    let mut s = open_with_settings("witness-down", r#"{"down": {"url": ":7790", "y": -100.0}}"#);
    // the bottom is at -64 blocks; a player goes down only within DOWN_SLACK (40 m) of it
    let high = [AT[0], 150.0, AT[2]];
    let mut player = join_as(&mut s, 1, 7, high);
    let mut witness = join_as(&mut s, 2, 8, AT);
    make_witness(&mut s, 2);
    s.message(2, ToServer::Pose { at: high, blob: vec![] });
    s.message(1, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    s.message(2, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    assert!(trips_in(&received(&mut player)).is_empty(), "a player far above the bottom is refused");
    let trips = trips_in(&received(&mut witness));
    assert_eq!(trips.len(), 1, "a witness far above the bottom is answered");
    assert_eq!(trips[0].0, ":7790");
    assert_eq!(trips[0].1[1], -100.0, "it arrives at the height the settings name");
}

/// The worlds on this host as a test has them (`doors::tests::FakeHost`), installed as the world's
/// `ways`: with none, a doorway to a world is unknown and sends on.
fn host_with(s: &mut WorldState, worlds: &[(&str, doors::Way)]) -> Arc<doors::tests::FakeHost> {
    let host = Arc::new(doors::tests::FakeHost::default());
    host.worlds.lock().unwrap_or_else(|e| e.into_inner()).extend(worlds.iter().map(|(n, w)| (n.to_string(), *w)));
    s.cfg.ways = Some(host.clone());
    host
}

fn set_way(host: &doors::tests::FakeHost, name: &str, way: doors::Way) {
    host.worlds.lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string(), way);
}

/// A player at a waking doorway's sill is held, not sent on: told it is opening, and sent on once
/// the world there is running (`send_held`, the server's once-a-second check).
#[test]
fn held_at_a_waking_doorway_is_sent_on_once_the_world_is_up() {
    let mut s = open("held-waking");
    let host = host_with(&mut s, &[("7782", doors::Way::Starting)]);
    gate(&mut s, SILL, ":7782", [9.0, 3.0, 9.0]);
    let mut player = join_as(&mut s, 1, 7, SILL);
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    let got = received(&mut player);
    assert!(trips_in(&got).is_empty(), "no trip to a world that is not up");
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { .. })), "the player is told the way is opening");
    assert_eq!(s.held.len(), 1, "the player is held at the sill");
    set_way(&host, "7782", doors::Way::Running);
    s.send_held();
    assert_eq!(trips_in(&received(&mut player)).len(), 1, "sent on once the world is up");
    assert!(s.held.is_empty());
}

/// Walking off a waking doorway's sill drops the hold: no trip even once the world is up, and the
/// player is told the doorway's state so the client stops waiting.
#[test]
fn held_walked_away_from_is_dropped_and_the_client_told() {
    let mut s = open("held-away");
    let host = host_with(&mut s, &[("7782", doors::Way::Starting)]);
    gate(&mut s, SILL, ":7782", [9.0, 3.0, 9.0]);
    let mut player = join_as(&mut s, 1, 7, SILL);
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    received(&mut player);
    // 40 blocks along from the sill: past any doorway's reach
    move_to(&mut s, 1, [SILL[0], SILL[1], SILL[2] + 40.0]);
    s.send_held();
    assert!(s.held.is_empty(), "the hold is gone");
    let got = received(&mut player);
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { portal, .. } if portal == "gate")), "the player is told the doorway's state");
    set_way(&host, "7782", doors::Way::Running);
    s.send_held();
    assert!(trips_in(&received(&mut player)).is_empty(), "walked away: no trip");
}

/// The way down to a starting world holds a falling player at the bottom (a block above it, as the
/// client holds them) and sends them on once it is running; held at the bottom is not walking off.
#[test]
fn held_way_down_waits_for_a_starting_world_then_sends_on() {
    let mut s = open_with_settings("held-down", r#"{"down": {"url": ":7782", "y": -100.0}}"#);
    let host = host_with(&mut s, &[("7782", doors::Way::Starting)]);
    let mut player = join_as(&mut s, 1, 7, AT);
    s.message(1, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    assert!(trips_in(&received(&mut player)).is_empty(), "no trip to a world that is not up");
    assert_eq!(s.held.len(), 1, "the player is held");
    let bottom = s.cfg.bounds.lo[1] as f32 + 1.0;
    move_to(&mut s, 1, [AT[0], bottom, AT[2]]);
    s.send_held();
    assert_eq!(s.held.len(), 1, "held at the bottom, the hold stays");
    set_way(&host, "7782", doors::Way::Running);
    s.send_held();
    let trips = trips_in(&received(&mut player));
    assert_eq!(trips.len(), 1, "sent on once the world is up");
    assert_eq!(trips[0].0, ":7782");
    assert_eq!(trips[0].1[1], -100.0, "it arrives at the height the settings name");
}

/// A world on the atlas tile `atlas-x-0-0` (of two by one tiles, so its east edge is `atlas-x-1-0`):
/// 16 by 8 by 16 blocks, its east edge at x 16.
fn open_tile(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-net-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    c.edit_rate = 1_000_000.0;
    c.bounds = vox_core::Bounds { lo: [0, 0, 0], hi: [16, 8, 16] };
    c.tile = vox_core::terrain::Tile::from_id("atlas-x-0-0", "x", 1, [2, 1]);
    WorldState::open(c).unwrap()
}

/// A player standing at the east edge of `open_tile`, held there by `Through` on `edge:east`.
const EAST_EDGE: [f32; 3] = [15.0, 3.0, 8.0];

/// A world on the atlas tile `id` (of `size` tiles), 64 by 8 by 64 blocks, 16 m across. Every edge is
/// within `WARM_NEAR_M` of a player in it, so each test is about the neighbours it names.
fn open_small_tile(name: &str, id: &str, size: [i32; 2]) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-net-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    c.edit_rate = 1_000_000.0;
    c.bounds = vox_core::Bounds { lo: [0, 0, 0], hi: [64, 8, 64] };
    c.tile = vox_core::terrain::Tile::from_id(id, "x", 1, size);
    WorldState::open(c).unwrap()
}

/// A player 10 m (40 blocks) from the east edge is near it, so the tile across it is warmed.
#[test]
fn a_player_near_an_edge_warms_the_tile_across_it() {
    let mut s = open_small_tile("warm-east", "atlas-x-0-0", [2, 1]);
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Stopped)]);
    let _player = join_as(&mut s, 1, 7, [24.5, 3.0, 32.5]);
    s.check_warm();
    let woken = host.woken.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(woken.iter().any(|n| n == "atlas-x-1-0"), "the tile across the east edge is warmed: {woken:?}");
}

/// Near the north-east corner of a tile with neighbours on both sides, the tile on the corner is
/// warmed as well as the two across the edges.
#[test]
fn a_player_near_a_corner_warms_the_tile_on_it() {
    let mut s = open_small_tile("warm-corner", "atlas-x-1-1", [3, 3]);
    let host = host_with(&mut s, &[]);
    let _player = join_as(&mut s, 1, 7, [24.5, 3.0, 24.5]);
    s.check_warm();
    let woken = host.woken.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(woken.iter().any(|n| n == "atlas-x-2-0"), "the tile on the north-east corner is warmed: {woken:?}");
    assert!(woken.iter().any(|n| n == "atlas-x-2-1"), "the tile across the east edge is warmed: {woken:?}");
    assert!(woken.iter().any(|n| n == "atlas-x-1-0"), "the tile across the north edge is warmed: {woken:?}");
}

/// A player near an edge whose tile across it is starting is told the way is opening (`Waking`),
/// once (not again each second), and shown it open once that tile is up.
#[test]
fn a_player_near_an_edge_is_told_it_is_opening_then_open() {
    let mut s = open_small_tile("warm-told", "atlas-x-0-0", [2, 1]);
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Stopped)]);
    let mut player = join_as(&mut s, 1, 7, [24.5, 3.0, 32.5]);
    received(&mut player);
    s.check_warm();
    let got = received(&mut player);
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "edge:east" && *state == DoorState::Waking)), "told the way east is opening");
    s.check_warm();
    assert!(!received(&mut player).iter().any(|m| matches!(m, ToClient::DoorState { portal, .. } if portal == "edge:east")), "not told again while it is opening");
    set_way(&host, "atlas-x-1-0", doors::Way::Running);
    s.check_edge_doors();
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "edge:east" && *state == DoorState::Open)), "once the tile is up, the edge shows open");
}

/// A world on tile [1, 1] of a 4 by 3 planet (no places), with the planet tile's own bounds: 512
/// blocks to each side. A player 32 blocks (8 m) from its east edge warms the tile across it.
#[test]
fn a_planet_tile_warms_the_tile_across_its_east_edge() {
    let planet = Arc::new(vox_core::planet::Planet::new(7, [4, 3], vox_core::planet::Params::default()).unwrap());
    let tile = vox_core::terrain::Tile::of_planet(&vox_core::terrain::tile_id("earth", [1, 1]), "earth", planet).unwrap();
    let mut c = Config::new(":memory:", vec!["grass".into(), "stone".into()]);
    c.name = tile.id();
    c.tile = Some(tile);
    c.view_radius_m = 32.0;
    c.snow = false;
    c.wet = false;
    c.fire = false;
    let mut s = WorldState::open(c).unwrap();
    let host = host_with(&mut s, &[("atlas-earth-2-1", doors::Way::Stopped)]);
    let _player = join_as(&mut s, 1, 7, [480.5, 3.0, 0.5]);
    s.check_warm();
    let woken = host.woken.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(woken.iter().any(|n| n == "atlas-earth-2-1"), "the planet tile across the east edge is warmed: {woken:?}");
}

/// At an edge with the next tile still starting, the player is held (told it is opening), and sent
/// on to that tile once it is up.
#[test]
fn held_at_an_edge_waits_for_the_next_tile_then_goes_on() {
    let mut s = open_tile("held-edge");
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Starting)]);
    let mut player = join_as(&mut s, 1, 7, EAST_EDGE);
    s.message(1, ToServer::Through { portal: "edge:east".into(), side: 1, motion: Motion::still(0.0) });
    let got = received(&mut player);
    assert!(trips_in(&got).is_empty(), "no trip to a tile that is not up");
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text.contains("next tile"))), "the player is told the next tile is opening");
    assert_eq!(s.held.len(), 1, "the player is held at the edge");
    set_way(&host, "atlas-x-1-0", doors::Way::Running);
    s.send_held();
    let trips = trips_in(&received(&mut player));
    assert_eq!(trips.len(), 1, "sent on once the next tile is up");
    assert_eq!(trips[0].0, "/w/atlas-x-1-0/ws", "to the next tile, by its address");
}

/// Walking along an edge is no walk-off, and a walk away from it drops the hold, told as the edge's
/// state (`edge:east`), which the world then refreshes once the next tile is up.
#[test]
fn held_at_an_edge_walked_along_is_held_and_walked_off_is_dropped_then_refreshed() {
    let mut s = open_tile("held-edge-walk");
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Starting)]);
    let mut player = join_as(&mut s, 1, 7, EAST_EDGE);
    s.message(1, ToServer::Through { portal: "edge:east".into(), side: 1, motion: Motion::still(0.0) });
    received(&mut player);
    move_to(&mut s, 1, [15.0, 3.0, 2.0]);
    s.send_held();
    assert_eq!(s.held.len(), 1, "along the edge is still held");
    move_to(&mut s, 1, [47.0, 3.0, 8.0]);
    s.send_held();
    assert!(s.held.is_empty(), "walked well away from the edge: the hold is gone");
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "edge:east" && *state == DoorState::Unlinked)), "told the edge is no longer waited for");
    set_way(&host, "atlas-x-1-0", doors::Way::Running);
    s.check_doors();
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "edge:east" && *state == DoorState::Open)), "once the next tile is up, the edge shows open again");
}

/// Given up while held (the next tile has gone), the player is told it is closed, by the next tile's
/// plain name rather than a side.
#[test]
fn held_at_an_edge_given_up_names_the_next_tile() {
    let mut s = open_tile("held-edge-gone");
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Starting)]);
    let mut player = join_as(&mut s, 1, 7, EAST_EDGE);
    s.message(1, ToServer::Through { portal: "edge:east".into(), side: 1, motion: Motion::still(0.0) });
    received(&mut player);
    set_way(&host, "atlas-x-1-0", doors::Way::Absent);
    s.send_held();
    assert!(s.held.is_empty(), "the hold is over");
    let got = received(&mut player);
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text == "The way to the next tile is closed")), "told the way is closed");
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "edge:east" && *state == DoorState::Unlinked)), "and its state");
}

/// A witness crosses from wherever it stands (it is not checked for its position, witness.md), so a
/// far-off sill is held while the next tile starts, not dropped as walked off.
#[test]
fn held_witness_at_an_edge_from_far_off_is_held_while_the_next_tile_starts() {
    let mut s = open_tile("held-edge-witness");
    let host = host_with(&mut s, &[("atlas-x-1-0", doors::Way::Starting)]);
    let mut witness = join_as(&mut s, 1, 7, AT);
    make_witness(&mut s, 1);
    s.message(1, ToServer::Through { portal: "edge:east".into(), side: 1, motion: Motion::still(0.0) });
    received(&mut witness);
    assert_eq!(s.held.len(), 1, "held where the witness stands, far from the edge");
    s.send_held();
    assert_eq!(s.held.len(), 1, "still held while the next tile starts");
    set_way(&host, "atlas-x-1-0", doors::Way::Running);
    s.send_held();
    assert_eq!(trips_in(&received(&mut witness)).len(), 1, "sent on once the next tile is up");
}

/// The way down holds a falling player through a sideways drift (the height is what the client pins).
#[test]
fn held_way_down_drifting_sideways_is_still_held() {
    let mut s = open_with_settings("held-down-drift", r#"{"down": {"url": ":7782", "y": -100.0}}"#);
    let _host = host_with(&mut s, &[("7782", doors::Way::Starting)]);
    let mut player = join_as(&mut s, 1, 7, AT);
    s.message(1, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    received(&mut player);
    move_to(&mut s, 1, [AT[0] + 100.0, AT[1], AT[2] - 100.0]);
    s.send_held();
    assert_eq!(s.held.len(), 1, "a long sideways drift at the same height is still held");
}

/// A held way that goes Stopped (its start failed, or nothing woke it) is woken again while the
/// player waits, and the player stays held. One hold per player: a second ask replaces the first.
#[test]
fn held_stopped_way_is_woken_again_and_one_hold_per_player() {
    let mut s = open_with_settings("held-stopped", r#"{"down": {"url": ":7782", "y": -100.0}}"#);
    let host = host_with(&mut s, &[("7782", doors::Way::Stopped)]);
    let mut player = join_as(&mut s, 1, 7, AT);
    s.message(1, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(host.woken.lock().unwrap_or_else(|e| e.into_inner()).as_slice(), ["7782".to_string()], "woken when asked");
    assert_eq!(s.held.len(), 1, "held while it starts");
    s.message(1, ToServer::Through { portal: "edge:down".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(s.held.len(), 1, "a second ask does not add a second hold");
    received(&mut player);
    set_way(&host, "7782", doors::Way::Stopped);
    s.send_held();
    assert_eq!(host.woken.lock().unwrap_or_else(|e| e.into_inner()).len(), 2, "a stopped way is woken again while the player waits");
    assert_eq!(s.held.len(), 1, "still held");
}

/// A Limbo wakes its respawn's world as a player joins, so the trip there finds it up.
#[test]
fn limbo_join_wakes_the_yard_it_will_send_on_to() {
    let mut s = open_with_settings("limbo-wake", r#"{"limbo": true, "respawn": {"url": ":7784", "arrive": [1, 2, 3], "yaw": 90, "wait_s": 5, "auto_s": 60}}"#);
    let host = host_with(&mut s, &[("7784", doors::Way::Stopped)]);
    let _player = join_as(&mut s, 1, 7, AT);
    assert_eq!(host.woken.lock().unwrap_or_else(|e| e.into_inner()).as_slice(), ["7784".to_string()], "the respawn's world is woken on the join");
}

/// A witness on `conn` of `account`, standing at `at`: `join_as` with `witness`, as admission does.
fn join_witness(s: &mut WorldState, conn: u64, account: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join_as(conn, tx, PROTOCOL, format!("W{conn}"), vec![], Some(account), Some(at), None, true);
    rx
}

/// A witness is not in the report to the directory, nor in the status page's names.
#[test]
fn witness_is_left_out_of_the_report_and_the_status_names() {
    let mut s = open("witness-report");
    let _player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    let accounts: Vec<u64> = s.report_players().iter().map(|v| v["account"].as_u64().unwrap()).collect();
    assert_eq!(accounts, vec![7], "a witness is not reported");
    assert_eq!(s.player_names(), vec!["P1".to_string()], "a witness is not named on the status page");
}

/// Under `witness_triggers` a script can see a witness's box events, but it is named `witness`,
/// never by its real name.
#[test]
fn a_script_names_a_witness_witness() {
    let mut s = open("witness-script-name");
    let _player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    s.cfg.witness_triggers = true;
    let names: Vec<(u32, String)> = s.script_players().into_iter().map(|(p, _)| (p.id, p.name)).collect();
    assert_eq!(names, vec![(1, "P1".to_string()), (2, "witness".to_string())], "a script names a witness witness");
}

/// A script's player lists leave a witness out, with or without `witness_triggers`.
#[test]
fn witness_is_in_no_script_player_list() {
    let mut s = open("witness-lists");
    let _player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    let boxed = Some(([-5, -5, -5], [50, 50, 50]));
    for flag in [false, true] {
        s.cfg.witness_triggers = flag;
        let players = s.script_players();
        let auth = vox_core::trigger::Authority::World;
        let view = s.script_view(&auth, &players, boxed);
        let inside: Vec<u32> = crate::script_host::Host::players_inside(&view).iter().map(|p| p.id).collect();
        assert_eq!(inside, vec![1], "a script lists the player and not the witness (witness_triggers {flag})");
        let near: Vec<u32> = crate::script_host::Host::players_near(&view, AT.map(f64::from), 5.0).iter().map(|p| p.id).collect();
        assert_eq!(near, vec![1], "players_near leaves the witness out (witness_triggers {flag})");
    }
}

/// The names carried by the `Joined` messages in `got`.
fn joined_names(got: &[ToClient]) -> Vec<(u32, String)> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::Joined { player, name, .. } => Some((*player, name.clone())),
            _ => None,
        })
        .collect()
}

/// A player present when a witness joins is told of it as `witness` and a ghost, in that order.
#[test]
fn ghost_a_player_present_sees_a_joining_witness_as_a_ghost() {
    let mut s = open("ghost-present");
    let mut player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    let got = received(&mut player);
    let joined = got.iter().position(|m| matches!(m, ToClient::Joined { player: 2, .. })).expect("a joined message for the witness");
    assert_eq!(joined_names(&got).iter().find(|(p, _)| *p == 2).map(|(_, n)| n.as_str()), Some("witness"), "the witness is named witness");
    assert!(matches!(got.get(joined + 1), Some(ToClient::Ghost { player: 2 })), "Ghost follows the witness's Joined at once");
    assert!(!joined_names(&got).iter().any(|(_, n)| n == "W2"), "the witness's real name is in no Joined");
}

/// A player joining later is told of each witness present: `witness` and a ghost.
#[test]
fn ghost_a_player_joining_later_is_told_of_the_witness() {
    let mut s = open("ghost-late");
    let _player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    let mut late = join_as(&mut s, 3, 9, AT);
    let got = received(&mut late);
    assert!(joined_names(&got).contains(&(2, "witness".to_string())), "a later player is told of the witness as witness");
    let joined = got.iter().position(|m| matches!(m, ToClient::Joined { player: 2, .. })).expect("a joined message for the witness");
    assert!(matches!(got.get(joined + 1), Some(ToClient::Ghost { player: 2 })), "a later player's Ghost follows the witness's Joined at once");
    assert!(!joined_names(&got).iter().any(|(_, n)| n == "W2"), "the witness's real name is in no Joined");
}

/// A watcher, present before or joining after a witness, is told of it as a ghost, with no real name.
#[test]
fn ghost_a_watcher_is_told_of_the_witness() {
    let mut s = open("ghost-watch");
    let (tx, mut before) = mpsc::channel(16_384);
    s.watch(9, tx, PROTOCOL, None);
    let _witness = join_witness(&mut s, 2, 8, AT);
    let got = received(&mut before);
    let joined = got.iter().position(|m| matches!(m, ToClient::Joined { player: 2, .. })).expect("a joined message for the witness");
    assert!(matches!(got.get(joined + 1), Some(ToClient::Ghost { player: 2 })), "a watcher's Ghost follows the witness's Joined at once");
    let (tx, mut after) = mpsc::channel(16_384);
    s.watch(10, tx, PROTOCOL, None);
    let got = received(&mut after);
    let joined = got.iter().position(|m| matches!(m, ToClient::Joined { player: 2, .. })).expect("a joined message for the witness");
    assert!(matches!(got.get(joined + 1), Some(ToClient::Ghost { player: 2 })), "a watcher joining later is told of the witness, its Ghost right after");
    assert!(!joined_names(&got).iter().any(|(_, n)| n == "W2"), "a watcher never learns the witness's real name");
}

/// A witness's poses reach the other players, and its leaving is told to them.
#[test]
fn ghost_its_poses_and_leaving_reach_other_players() {
    let mut s = open("ghost-pose");
    let mut player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    received(&mut player);
    s.message(2, ToServer::Pose { at: SILL, blob: vec![] });
    s.fast_step(0.04); // poses go out with the fast tick
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::Pose { player: 2, .. })), "a witness's pose reaches a player");
    s.leave(2);
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::Left { player: 2 })), "a witness's leaving is told to a player");
}

/// The status page's names still leave a witness out, though it is shown as a ghost.
#[test]
fn ghost_status_names_still_leave_the_witness_out() {
    let mut s = open("ghost-status");
    let _player = join_as(&mut s, 1, 7, AT);
    let _witness = join_witness(&mut s, 2, 8, AT);
    assert_eq!(s.player_names(), vec!["P1".to_string()], "the status page does not name a witness");
}

/// Lightning near a witness tells the players near it, not the witness.
#[test]
fn witness_is_not_told_of_lightning() {
    let mut s = open("witness-struck");
    let mut player = join_as(&mut s, 1, 7, AT);
    let mut witness = join_witness(&mut s, 2, 8, AT);
    s.tell_struck([0, 3, 0], 100);
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::Notice { .. })), "a player near the strike is told");
    assert!(!received(&mut witness).iter().any(|m| matches!(m, ToClient::Notice { .. })), "a witness is not told");
}

/// A witness hears no nearby voice: a player's voice reaches the other player and not the witness.
#[test]
fn witness_hears_no_voice() {
    let mut s = open("witness-voice");
    let mut player = join_as(&mut s, 1, 7, AT);
    let mut other = join_as(&mut s, 3, 9, AT);
    let mut witness = join_witness(&mut s, 2, 8, AT);
    let packet = vox_core::wire::VoicePacket {
        channel: vox_core::wire::VOICE_NEARBY,
        seq: 1,
        samples: vox_core::wire::VOICE_SAMPLES,
        pred: 0,
        index: 0,
        data: vec![0x5a; vox_core::wire::VOICE_BYTES],
    };
    s.message(1, ToServer::Voice(packet));
    assert!(received(&mut other).iter().any(|m| matches!(m, ToClient::Voice { .. })), "a player hears the voice");
    assert!(!received(&mut witness).iter().any(|m| matches!(m, ToClient::Voice { .. })), "a witness hears no voice");
    assert!(!received(&mut player).iter().any(|m| matches!(m, ToClient::Voice { .. })), "a speaker hears no echo");
}

/// Witnesses do not count against `max_players`; `max_witnesses` caps them on their own.
#[test]
fn witnesses_do_not_count_against_max_players_and_are_capped_on_their_own() {
    let mut s = open("witness-caps");
    s.cfg.max_players = 1;
    s.cfg.max_witnesses = 1;
    let _w1 = join_witness(&mut s, 1, 8, AT);
    let mut player = join_as(&mut s, 2, 7, AT);
    assert!(s.players.contains_key(&2), "a player joins beside a witness");
    assert!(!received(&mut player).iter().any(|m| matches!(m, ToClient::Bye { .. })));
    let mut w2 = join_witness(&mut s, 3, 9, AT);
    assert!(!s.players.contains_key(&3), "a second witness is over the cap");
    assert!(received(&mut w2).iter().any(|m| matches!(m, ToClient::Bye { why } if why == "too many witnesses here")));
    let _p3 = join_as(&mut s, 4, 10, AT);
    assert!(!s.players.contains_key(&4), "the world is full of players");
}

/// A witness's edit is dropped: no block changes and nothing is sent back.
#[test]
fn witness_edit_changes_nothing() {
    let mut s = open("witness-edit");
    let (conn, mut rx) = join(&mut s, AT);
    make_witness(&mut s, conn);
    received(&mut rx);
    edit(&mut s, conn, [1, 0, 1], 1);
    edit(&mut s, conn, [1, 0, 2], 1);
    assert_eq!(s.world.get([1, 0, 1]), 0, "the block stays");
    assert_eq!(s.world.get([1, 0, 2]), 0, "no block changes");
    assert_eq!(s.players[&conn].witness_dropped.get("Edit"), Some(&2), "each dropped edit is counted");
    assert!(received(&mut rx).is_empty(), "nothing is sent back");
}

/// A witness's join and leave are each written once, with its name and account (witness.md section 6).
#[test]
fn witness_join_and_leave_are_audited() {
    let mut s = open("witness-audit-join");
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(AT), None, true);
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): joined at {}", at_text(AT))], "a join is written once");
    s.leave(1);
    assert_eq!(audit_lines(), vec!["witness Ada (account 8): left".to_string()], "a leave is written once");
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(2, tx, PROTOCOL, "Bo".into(), vec![], None, Some(AT), None, true);
    assert_eq!(audit_lines(), vec![format!("witness Bo (account guest): joined at {}", at_text(AT))], "a guest is named as one");
}

/// A witness's crossing is written once, with the doorway and where it stood (witness.md section 6).
#[test]
fn witness_through_is_audited_with_where_it_stood() {
    let mut s = open("witness-audit-through");
    gate(&mut s, SILL, ":7781", [9.0, 3.0, 9.0]);
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(SILL), None, true);
    audit_lines();
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): through gate from {}", at_text(SILL))], "a crossing is written once");
}

/// A portal name from the wire cannot start a line of its own, and is capped (witness.md section 6).
#[test]
fn witness_portal_text_is_cleaned_and_capped() {
    assert_eq!(audit_text("gate\nwitness Mal (account 1): left"), "gatewitness Mal (account 1): left", "a newline is stripped");
    let long = "x".repeat(100);
    assert_eq!(audit_text(&long), format!("{}...", "x".repeat(64)), "a long name stops at 64");
    let mut s = open("witness-audit-newline");
    gate(&mut s, SILL, ":7781", [9.0, 3.0, 9.0]);
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(SILL), None, true);
    audit_lines();
    s.message(1, ToServer::Through { portal: "gate\nwitness Mal (account 1): left".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): through gatewitness Mal (account 1): left from {}", at_text(SILL))], "the newline is gone and the line is one line");
}

/// A crossing the bucket refuses is still written, so the log has every crossing a witness tried.
#[test]
fn witness_refused_through_is_audited() {
    let mut s = open("witness-audit-refused");
    gate(&mut s, SILL, ":7781", [9.0, 3.0, 9.0]);
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(SILL), None, true);
    s.players.get_mut(&1).unwrap().bucket = vox_core::world::Bucket::new(0.0, 0.0);
    audit_lines();
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): through gate from {}", at_text(SILL))], "a refused crossing is written");
}

/// A held count is written before the witness's leave line, not lost (witness.md section 6).
#[test]
fn witness_held_count_is_written_before_it_leaves() {
    let start = [-400.5, AT[1], -400.5];
    let far = [400.5, AT[1], 400.5];
    let mut s = open("witness-audit-leave");
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(start), None, true);
    audit_lines();
    s.message(1, ToServer::Pose { at: far, blob: vec![] });
    s.message(1, ToServer::Pose { at: start, blob: vec![] });
    s.leave(1);
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): teleport from {} to {}", at_text(start), at_text(far)), "witness Ada (account 8): (1 more)".to_string(), "witness Ada (account 8): left".to_string()], "the count comes before the leave");
}

/// A witness's jump is written once; a second jump within a second is counted, and the count is
/// written before the next line (witness.md section 6).
#[test]
fn witness_jumps_are_audited_one_a_second() {
    // across the bounds' middle: 1131 blocks, past the fastest fall over PREPARE_SECS (840 blocks)
    let start = [-400.5, AT[1], -400.5];
    let far = [400.5, AT[1], 400.5];
    let mut s = open("witness-audit-jump");
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(start), None, true);
    audit_lines();
    s.message(1, ToServer::Pose { at: far, blob: vec![] });
    s.message(1, ToServer::Pose { at: start, blob: vec![] });
    assert_eq!(audit_lines(), vec![format!("witness Ada (account 8): teleport from {} to {}", at_text(start), at_text(far))], "the second jump is held back");
    let later = s.started.elapsed().as_secs_f64() + 2.0;
    audit_paced(s.players.get_mut(&1).unwrap(), later, "through gate from nowhere");
    assert_eq!(audit_lines(), vec!["witness Ada (account 8): (1 more)".to_string(), "witness Ada (account 8): through gate from nowhere".to_string()], "the count comes first, on the next line");
}

/// A kind a witness may not send is written once per connection (witness.md section 6).
#[test]
fn witness_dropped_kinds_are_audited_once() {
    let mut s = open("witness-audit-drop");
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Ada".into(), vec![], Some(8), Some(AT), None, true);
    audit_lines();
    edit(&mut s, 1, [1, 0, 1], 1);
    edit(&mut s, 1, [1, 0, 2], 1);
    assert_eq!(audit_lines(), vec!["witness Ada (account 8): Edit dropped".to_string()], "the first drop of a kind is written, the next is counted");
}

/// A witness's pose onto an objective is taken, but reaches nothing.
#[test]
fn witness_pose_onto_an_objective_does_not_reach_it() {
    let mut s = open("witness-objective");
    s.objective = Some(Objective { name: "altar".into(), at: [40.0, 3.0, 40.0], radius: 5.0 });
    let (conn, mut rx) = join(&mut s, AT);
    make_witness(&mut s, conn);
    received(&mut rx);
    s.message(conn, ToServer::Pose { at: [40.0, 3.0, 40.0], blob: vec![] });
    assert_eq!(s.players[&conn].at, Some([40.0, 3.0, 40.0]), "the pose is taken");
    assert!(!s.reached, "a witness does not reach an objective");
}

#[test]
fn build_false_refuses_edits() {
    let mut s = open_with_settings("build-false-edit", r#"{"build": false}"#);
    let (conn, mut rx) = join(&mut s, AT);
    edit(&mut s, conn, [1, 0, 1], 1);
    assert_eq!(s.world.get([1, 0, 1]), 0, "the block stays");
    let got = received(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 0, why: Why::Outside })));
}

#[test]
fn build_false_refuses_fills() {
    let mut s = open_with_settings("build-false-fill", r#"{"build": false}"#);
    // a guest is an editor on a local `--editors-all` world, so only the setting refuses this fill
    s.cfg.editors_all = true;
    let (tx, mut rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Guest".into(), vec![], None, Some(AT), None);
    s.message(1, ToServer::Fill { id: 50, min: [0, 1, 0], max: [3, 4, 3], block: 1, mode: edit::FillMode::Solid });
    assert!(s.builds.is_empty(), "nothing is queued");
    assert_eq!(s.world.get([0, 1, 0]), 0);
    let got = received(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 50, why: EntityWhy::Unavailable })));
}

#[test]
fn placing_and_breaking_the_same_block_over_and_over_earns_nothing() {
    let mut s = open("loop");
    let (conn, _rx) = join(&mut s, AT);
    let c = [1, 0, 1];
    for _ in 0..1000 {
        edit(&mut s, conn, c, 1);
        edit(&mut s, conn, c, 0);
    }
    assert_eq!(s.world.get(c), 0, "the cell is air again");
    assert_eq!(report(&mut s).0, 0, "a block placed and broken again adds nothing net");
}

#[test]
fn placing_blocks_reports_each_once() {
    let mut s = open("place");
    let (conn, _rx) = join(&mut s, AT);
    let cells: Vec<[i32; 3]> = (0..3).flat_map(|y| square(10, y)).collect();
    assert_eq!(cells.len(), 300);
    for &c in &cells {
        assert_eq!(s.world.get(c), 0, "the test cells start as air");
        edit(&mut s, conn, c, 1);
    }
    assert_eq!(report(&mut s).0, 300, "each block placed into air counts once");
    assert_eq!(report(&mut s).0, 0, "the next report starts again");
}

#[test]
fn breaking_blocks_then_placing_them_back_earns_nothing() {
    let mut s = open("break");
    let (conn, _rx) = join(&mut s, AT);
    let cells = square(10, 0);
    for &c in &cells {
        s.world.set(c, 1);
    }
    for &c in &cells {
        edit(&mut s, conn, c, 0);
    }
    assert_eq!(report(&mut s).0, 0, "breaking takes nothing from a report");
    for &c in &cells {
        edit(&mut s, conn, c, 1);
    }
    assert_eq!(report(&mut s).0, 0, "placing them back pays off the breaks, and nothing more");
}

#[test]
fn a_break_is_paid_off_by_later_placements() {
    let mut s = open("debt");
    let (conn, _rx) = join(&mut s, AT);
    let cells = square(10, 0);
    for &c in &cells {
        s.world.set(c, 1);
        edit(&mut s, conn, c, 0);
    }
    assert_eq!(report(&mut s).0, 0, "a break owes the next placements");
    // 150 new blocks, one layer up: the first 100 pay off the breaks
    let more: Vec<[i32; 3]> = square(10, 1).into_iter().chain(square(10, 2).into_iter().take(50)).collect();
    for &c in &more {
        edit(&mut s, conn, c, 1);
    }
    assert_eq!(report(&mut s).0, 50, "only the placements past the breaks count");
}

#[test]
fn replacing_a_block_counts_only_the_placement_into_air() {
    let mut s = open("replace");
    let (conn, _rx) = join(&mut s, AT);
    let c = [2, 0, 2];
    edit(&mut s, conn, c, 1);
    edit(&mut s, conn, c, 2);
    edit(&mut s, conn, c, 2);
    edit(&mut s, conn, [3, 0, 3], 0);
    assert_eq!(report(&mut s).0, 1, "one block into air; the replacement and the no-ops count nothing");
}

#[test]
fn building_without_moving_is_not_active() {
    let mut s = open("idle-build");
    let (conn, _rx) = join(&mut s, AT);
    assert!(!report(&mut s).1, "the first report has nothing to compare with");
    for x in 0..5 {
        edit(&mut s, conn, [x, 0, 1], 1);
    }
    let (edits, active) = report(&mut s);
    assert_eq!(edits, 5);
    assert!(!active, "edits alone are not presence");
}

#[test]
fn a_player_is_active_only_after_moving_since_the_last_report() {
    let mut s = open("moves");
    let (conn, _rx) = join(&mut s, AT);
    assert!(!report(&mut s).1, "the first report has nothing to compare with");
    assert!(!report(&mut s).1, "standing still");
    move_to(&mut s, conn, [AT[0] + 3.0, AT[1], AT[2]]);
    assert!(report(&mut s).1, "three blocks across since the last report");
    assert!(!report(&mut s).1, "and not again until they move");
    move_to(&mut s, conn, [AT[0] + 3.0, AT[1] + 1.5, AT[2]]);
    assert!(report(&mut s).1, "a jump up counts too");
}

/// The squares of `square` at each height in `ys`: 100 cells per height.
fn layers(ys: &[i32]) -> Vec<[i32; 3]> {
    ys.iter().flat_map(|&y| square(10, y)).collect()
}

/// A signed-in player of `account` on `conn`, joined at `AT`. Its receiver must be kept.
fn join_conn(s: &mut WorldState, conn: u64, account: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, "Ann".into(), vec![], Some(account), Some(AT), None);
    rx
}

/// Sets `cells` to a block (stone's id 1 here), as they were before a player broke them.
fn fill(s: &mut WorldState, cells: &[[i32; 3]]) {
    for &c in cells {
        s.world.set(c, 1);
    }
}

#[test]
fn a_debt_follows_the_account_across_leaving_and_rejoining() {
    let mut s = open("debt-rejoin");
    let _first = join_conn(&mut s, 1, 7);
    for &c in &layers(&[1, 2]) {
        edit(&mut s, 1, c, 1);
    }
    assert_eq!(report(&mut s).0, 200, "200 placed");
    let broken = layers(&[0, 3]);
    fill(&mut s, &broken);
    for &c in &broken {
        edit(&mut s, 1, c, 0);
    }
    s.leave(1);
    let _again = join_conn(&mut s, 1, 7);
    for &c in &layers(&[4, 5]) {
        edit(&mut s, 1, c, 1);
    }
    assert_eq!(report(&mut s).0, 0, "the 200 placed after rejoining only pay off the 200 broken before leaving");
}

#[test]
fn two_connections_of_one_account_share_one_net() {
    let mut s = open("two-conns");
    let _a = join_conn(&mut s, 1, 7);
    let _b = join_conn(&mut s, 2, 7);
    for &c in &layers(&[1, 2]) {
        edit(&mut s, 1, c, 1);
    }
    let broken = layers(&[0, 3]);
    fill(&mut s, &broken);
    for &c in &broken {
        edit(&mut s, 2, c, 0);
    }
    let v = s.report_players();
    assert_eq!(v.len(), 1, "one account is one entry, however many connections it has");
    assert_eq!(v[0]["edits"].as_i64(), Some(0), "200 placed by one connection, 200 broken by the other");
    s.leave(2);
    assert_eq!(report(&mut s).0, 0, "the breaking connection leaving does not bring the debt back");
}

#[test]
fn the_net_is_bounded_per_account_and_zero_is_not_stored() {
    let mut n = Net::default();
    let last = NET_ACCOUNTS as u64 + 1;
    for a in 1..=last {
        n.count(a, 0, 1);
    }
    assert_eq!(n.by_account.len(), NET_ACCOUNTS, "the oldest account is dropped at the bound");
    assert_eq!(n.get(1), 0, "the one that became non-zero first is gone");
    assert_eq!(n.get(last), 1, "the newest is kept");
    // account 9 goes back to zero: it is not stored, so nothing else is dropped when it returns
    n.count(9, 1, 0);
    assert_eq!(n.by_account.len(), NET_ACCOUNTS - 1, "a zero is not stored");
    n.count(9, 0, 1);
    assert_eq!(n.get(2), 1, "no account was dropped for account 9 coming back");
}

#[test]
fn the_net_is_clamped_and_a_debt_is_paid_only_by_placements() {
    let mut n = Net::default();
    for _ in 0..5_000 {
        n.count(42, 0, 1);
    }
    assert_eq!(n.get(42), EDITS_REPORTED_MOST, "the credit is capped");
    assert_eq!(n.pay(42), EDITS_REPORTED_MOST);
    assert_eq!(n.get(42), 0, "paying takes the credit");
    n.count(43, 1, 0);
    assert_eq!(n.pay(43), 0, "a debt is not paid out");
    assert_eq!(n.get(43), -1, "and stays");
}

/// Places 200 leaves as account 7, lights them from a fire block beside them (lit by
/// `igniter`), lets them burn out, and returns the report's edits for account 7.
fn burn_out_placed_leaves(name: &str, igniter: Option<u64>) -> i64 {
    let mut s = open_burning(name);
    let leaves = block_id(&s, "leaves");
    let fire = block_id(&s, "fire");
    let _rx = join_conn(&mut s, 1, 7);
    let cells = layers(&[0, 1]);
    for &c in &cells {
        edit(&mut s, 1, c, leaves);
    }
    // the fire block is put in as the world's own (no edit, so it is not counted)
    let spark = [-1, 0, 0];
    s.world.set(spark, fire);
    s.ignite_around(spark, igniter);
    assert!(!s.fire.is_empty(), "the leaves beside the fire did not light");
    s.sim_run(400);
    assert!(cells.iter().all(|&c| s.world.get(c) == 0), "the leaves did not all burn out");
    assert!(s.fire.is_empty(), "the fire did not end");
    report(&mut s).0
}

#[test]
fn fire_that_burns_out_leaves_a_player_placed_counts_as_breaking_them() {
    assert_eq!(burn_out_placed_leaves("burnout", Some(7)), 0, "200 placed, 200 burnt by their own igniter");
}

#[test]
fn fire_lit_by_nobody_charges_nobody() {
    assert_eq!(burn_out_placed_leaves("nobody", None), 200, "the burnt leaves are not charged to anyone");
}

/// A placed agent comes alive in a running world: it walks while a player is near (the tick
/// calls `agent_step` after the scripts), and stands still once the player is gone.
#[test]
fn a_placed_agent_walks_while_a_player_is_near() {
    let mut s = open("agent-walks");
    let agents = crate::agents::tick::AgentWorld::new(crate::agents::tests::files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    s.agents = agents;
    let stone = block_id(&s, "stone");
    for x in -20..20 {
        for z in -20..20 {
            s.world.set([x, 0, z], stone);
        }
    }
    let home = [0.5, 1.0, 0.5];
    let agent = Component::Agent(vox_core::agent::Agent { def: "villager".into(), home, leash_m: 2.0, params: "{}".into() });
    let id = s.entities.put(1, 0, "p".into(), None, None, agent).unwrap();
    let (conn, _rx) = join(&mut s, [3.5, 1.0, 0.5]);
    let mut moved = false;
    for _ in 0..50 {
        s.agent_step();
        let p = s.agents.agents.position(id).expect("the agent is live");
        moved |= (p[0] - home[0]).abs() + (p[2] - home[2]).abs() > 0.05;
    }
    assert!(moved, "the agent never moved");
    // the player leaves: the agent sleeps where it stands
    s.leave(conn);
    s.agent_step();
    let still = s.agents.agents.position(id).unwrap();
    for _ in 0..20 {
        s.agent_step();
    }
    assert_eq!(s.agents.agents.position(id), Some(still));
}

/// Agents are kept across a restart (vox-agt.15): an agent starts where it was, with its
/// blackboard and the agents' clock; the row of an agent whose entity went while the world
/// was closed is not used, and the next flush deletes it.
#[test]
fn persist_agents_across_a_restart() {
    use crate::agents::tick::AgentWorld;
    use vox_core::brain::Value;
    let files = crate::agents::tests::files;
    let mut s = open("agent-persist");
    let path = s.cfg.db.clone();
    s.agents = AgentWorld::new(files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    let stone = block_id(&s, "stone");
    for x in -20..20 {
        for z in -20..20 {
            s.world.set([x, 0, z], stone);
        }
    }
    let agent = |home: [f32; 3]| Component::Agent(vox_core::agent::Agent { def: "villager".into(), home, leash_m: 2.0, params: "{}".into() });
    let home = [0.5, 1.0, 0.5];
    let id = s.entities.put(1, 0, "p".into(), None, None, agent(home)).unwrap();
    let gone = s.entities.put(2, 0, "p".into(), None, None, agent([8.5, 1.0, 8.5])).unwrap();
    let (_conn, _rx) = join(&mut s, [3.5, 1.0, 0.5]);
    for _ in 0..30 {
        s.agent_step();
    }
    let at = s.agents.agents.position(id).unwrap();
    assert!((at[0] - home[0]).abs() + (at[2] - home[2]).abs() > 0.05, "the agent never moved");
    s.agents.agents.mind_mut(id).unwrap().blackboard.insert("met".into(), Value::Str("Ann".into()));
    let clock = s.agents.clock();
    s.flush().unwrap();
    let rows = |s: &WorldState| -> i64 { s.db.query_row("SELECT COUNT(*) FROM agent_state", [], |r| r.get(0)).unwrap() };
    assert_eq!(rows(&s), 2);
    drop(s);

    // the second agent's entity goes while the world is closed
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute("DELETE FROM entities WHERE id = ?1", [gone.0]).unwrap();
    }
    let mut c = Config::new(path.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    let mut s = WorldState::open(c).unwrap();
    s.agents = AgentWorld::new(files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    s.agents.load_saved(&s.db).unwrap();
    assert_eq!(s.agents.clock(), clock, "the agents' clock was not kept");
    // no player: the agent is asleep, so it stands where it was kept
    s.agent_step();
    assert_eq!(s.agents.agents.position(id), Some(at), "the agent did not start where it was");
    assert_eq!(s.agents.agents.mind_mut(id).unwrap().blackboard.get("met"), Some(&Value::Str("Ann".into())));
    assert_eq!(s.agents.agents.position(gone), None);
    s.flush().unwrap();
    assert_eq!(rows(&s), 1, "the gone agent's row was not deleted");
    let kept: i64 = s.db.query_row("SELECT entity FROM agent_state", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, i64::from(id.0));
}

/// A player who comes through a ticket starts moving as the ticket says, held to the move limits
/// (`Motion::sane`); a player without a ticket starts still.
#[test]
fn a_ticket_starts_the_player_moving_as_it_says() {
    let mut s = open("arrive-motion");
    let _walker = join_as(&mut s, 1, 7, AT);
    let _still = join_as(&mut s, 2, 8, AT);
    s.arrive_moving(1, Some(Motion { velocity: [500.0, 0.0, 0.0], yaw: 0.0 }));
    s.arrive_moving(2, None);
    let held = Motion { velocity: [500.0, 0.0, 0.0], yaw: 0.0 }.sane(s.cfg.block_size).velocity;
    assert_eq!(s.players.get(&1).unwrap().velocity, held);
    assert!(held[0] > 0.0 && held[0] < 500.0, "a fast ticket is held to the sideways limit");
    assert_eq!(s.players.get(&2).unwrap().velocity, [0.0; 3]);
}

/// A signed-in player on `conn` of `account`, joined through the event loop's `admit` (as the `Join`
/// event does), so the replacement rule runs.
fn admit_player(s: &mut WorldState, conn: u64, account: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.admit(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(account), Some(AT), None, None, false, None);
    rx
}

/// One account holds one player here: its second connection replaces the first, which is told it
/// was replaced and is dropped (and the others hear it left). Another account's player stays.
#[test]
fn a_second_connection_of_an_account_replaces_the_first() {
    let mut s = open("account-replace");
    let mut first = admit_player(&mut s, 1, 7);
    let mut other = admit_player(&mut s, 2, 8);
    assert!(s.players.contains_key(&1) && s.players.contains_key(&2), "two accounts both join");
    received(&mut other);

    let _second = admit_player(&mut s, 3, 7);
    assert!(received(&mut first).iter().any(|m| matches!(m, ToClient::Bye { .. })), "the replaced connection is told");
    assert!(!s.players.contains_key(&1), "the replaced connection is no longer a player");
    assert!(s.players.contains_key(&3), "the new connection is a player");
    assert!(s.players.contains_key(&2), "a player of another account stays");
    assert!(received(&mut other).iter().any(|m| matches!(m, ToClient::Left { player: 1 })), "the others hear the replaced one left");
}

/// A player never replaces a witness of its account (witness.md section 3): the witness stays.
#[test]
fn a_player_does_not_replace_a_witness_of_its_account() {
    let mut s = open("account-witness");
    let mut witness = join_witness(&mut s, 1, 7, AT);
    let _player = admit_player(&mut s, 2, 7);
    assert!(s.players.contains_key(&1), "the witness stays");
    assert!(s.players.contains_key(&2), "the player joins");
    assert!(!received(&mut witness).iter().any(|m| matches!(m, ToClient::Bye { .. })), "the witness is not told it was replaced");
}

/// A watcher round the origin, with a block, its light and a state in its view, sent all that.
fn watching_a_block(s: &mut WorldState, conn: u64) -> (mpsc::Receiver<Message>, ChunkKey) {
    s.world.set([5, 0, 5], 1);
    let k = ChunkKey::of([5, 0, 5]);
    let v = s.world.chunk(k).unwrap().version;
    s.light.insert(k, vox_core::light::ChunkLight::uniform(0, 0));
    s.light_versions.insert(k, v);
    assert!(s.set_cell_state([5, 0, 5], vox_core::state::Kind::Char, 3));
    let (tx, rx) = mpsc::channel(16_384);
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 3, rings: 0, budget_kbps: 0 };
    s.watch(conn, tx, PROTOCOL, Some(view));
    (rx, k)
}

/// A promoted watcher is a player on the same socket: told the world with its real number, sent no
/// chunk it already held but the light and states of each again, and no longer a watcher.
#[test]
fn promote_a_watcher_keeps_its_chunks_and_becomes_a_player() {
    let mut s = open("promote-keeps");
    let (mut wrx, k) = watching_a_block(&mut s, 9);
    let got = received(&mut wrx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Chunk { key, .. } if *key == k)), "the watcher was sent the chunk");
    assert!(s.watchers.contains_key(&9) && s.watcher_interest.contains_key(&9) && s.watchers.len() == 1);
    let mut other = join_as(&mut s, 2, 8, AT);
    received(&mut other);

    s.admit_promoted(9, PROTOCOL, "Ann".into(), vec![1], Some(7), Some(AT), None, false);
    let got = received(&mut wrx);
    assert!(matches!(got.iter().find(|m| matches!(m, ToClient::Welcome { .. })), Some(ToClient::Welcome { you: 9, name, .. }) if name == "Ann"), "welcomed with its real number and name: {got:?}");
    assert!(!got.iter().any(|m| matches!(m, ToClient::Chunk { key, .. } if *key == k)), "a chunk it held is not sent again");
    assert!(got.iter().any(|m| matches!(m, ToClient::ChunkLight { key, .. } if *key == k)), "its light is sent again");
    assert!(got.iter().any(|m| matches!(m, ToClient::ChunkState { key, .. } if *key == k)), "its states are sent again");
    assert!(got.iter().any(|m| matches!(m, ToClient::Ready)));
    assert!(!s.watchers.contains_key(&9) && !s.watcher_interest.contains_key(&9) && !s.watcher_far.contains_key(&9), "no longer a watcher");
    let p = s.players.get(&9).expect("a player now");
    assert_eq!(p.name, "Ann");
    assert!(p.interest.as_ref().is_some_and(|i| i.holds(k)), "it keeps the chunk it held");
    assert!(received(&mut other).iter().any(|m| matches!(m, ToClient::Joined { player: 9, name, .. } if name == "Ann")), "the others are told of it by name");
}

/// A watcher holding more chunks than the promoted queue has room to resend light for: the rest are
/// queued to come whole, paced, so every held chunk gets its light before the stream ends.
#[test]
fn promote_with_more_held_chunks_than_the_queue_has_room_for_streams_the_rest_with_their_light() {
    let mut s = open("promote-many");
    for x in -4..=4 {
        for z in -4..=4 {
            let cell = [x * 32 + 1, 0, z * 32 + 1];
            s.world.set(cell, 1);
            let k = ChunkKey::of(cell);
            let v = s.world.chunk(k).unwrap().version;
            s.light.insert(k, vox_core::light::ChunkLight::uniform(0, 0));
            s.light_versions.insert(k, v);
        }
    }
    let (tx, mut rx) = mpsc::channel(600);
    let filler = tx.clone();
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 5, rings: 0, budget_kbps: 1_000_000 };
    s.watch(9, tx, PROTOCOL, Some(view));
    for _ in 0..20 {
        received(&mut rx);
        s.stream_step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    received(&mut rx);
    let held = s.watcher_interest.get(&9).unwrap().held_nearest();
    assert!(held.len() > 64, "the watcher was sent the chunks of its round view: {}", held.len());
    // a queue with 320 places free (the reserve is 256, and the view's chunks have light): promote can send the light of only some
    while filler.capacity() > 320 {
        filler.try_send(Message::Ping(Vec::new().into())).unwrap();
    }

    s.admit_promoted(9, PROTOCOL, "Ann".into(), vec![], Some(7), Some(AT), None, false);
    let queued = s.players.get(&9).and_then(|p| p.interest.as_ref()).map_or(0, |i| i.pending_len());
    assert!(queued > 0, "the chunks past the reserve are queued again");
    assert!(queued < held.len(), "the nearest were sent their light at once");

    let mut lit = std::collections::HashSet::new();
    for _ in 0..50 {
        for m in received(&mut rx) {
            if let ToClient::ChunkLight { key, .. } = m {
                lit.insert(key);
            }
        }
        s.stream_step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for m in received(&mut rx) {
        if let ToClient::ChunkLight { key, .. } = m {
            lit.insert(key);
        }
    }
    let missing: Vec<_> = held.iter().filter(|k| !lit.contains(k)).collect();
    assert!(missing.is_empty(), "{} held chunks never got their light again", missing.len());
}

/// A promote on a connection that is no watcher (none at all, or a player) does nothing.
#[test]
fn promote_on_a_connection_that_is_not_a_watcher_is_harmless() {
    let mut s = open("promote-unknown");
    s.admit_promoted(77, PROTOCOL, "Ghost".into(), vec![], Some(5), None, None, false);
    assert!(s.players.is_empty() && s.watchers.is_empty());
    let mut rx = join_as(&mut s, 1, 7, AT);
    received(&mut rx);
    // the same account on a player's socket replaces no one and tells it nothing
    s.admit_promoted(1, PROTOCOL, "Ann".into(), vec![], Some(7), None, None, false);
    assert_eq!(s.players.len(), 1);
    assert!(received(&mut rx).is_empty());
}

/// A full world refuses a promotion with a Bye, and the watcher is gone.
#[test]
fn promote_into_a_full_world_is_refused_with_bye() {
    let mut s = open("promote-full");
    s.cfg.max_players = 1;
    let _first = join_as(&mut s, 1, 7, AT);
    let (tx, mut wrx) = mpsc::channel(16_384);
    s.watch(9, tx, PROTOCOL, None);
    received(&mut wrx);
    s.admit_promoted(9, PROTOCOL, "Bea".into(), vec![], Some(8), None, None, false);
    let got = received(&mut wrx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Bye { why } if why == "the world is full")), "{got:?}");
    assert!(!s.players.contains_key(&9) && !s.watchers.contains_key(&9));
    assert_eq!(s.players.len(), 1);
}

/// A promotion on another protocol is refused with a Bye, and replaces no one.
#[test]
fn promote_on_another_protocol_is_refused_and_replaces_no_one() {
    let mut s = open("promote-protocol");
    let mut first = join_as(&mut s, 1, 7, AT);
    received(&mut first);
    let (tx, mut wrx) = mpsc::channel(16_384);
    s.watch(9, tx, PROTOCOL, None);
    received(&mut wrx);
    s.admit_promoted(9, PROTOCOL + 1, "Ann".into(), vec![], Some(7), None, None, false);
    assert!(received(&mut wrx).iter().any(|m| matches!(m, ToClient::Bye { .. })));
    assert!(s.players.contains_key(&1) && !s.players.contains_key(&9));
    assert!(received(&mut first).is_empty(), "the player of that account is not replaced");
}

/// The directory refusing a trip (a dungeon for a party they are not in) keeps the player where they
/// are, tells them why, and shows the doorway closed; a trip it gave a ticket for goes on.
#[test]
fn a_refused_trip_keeps_the_player_and_says_why() {
    let mut s = open("refused-trip");
    gate(&mut s, SILL, "dungeon:crypt", [9.0, 3.0, 9.0]);
    let mut player = join_as(&mut s, 1, 7, SILL);
    let motion = Motion::still(0.0);
    s.ticket_answered(1, ("dungeon:crypt".into(), None, SILL, motion, Frame::SAME), Some("gate".into()), Some("dungeons are for raid parties: go with yours".into()));
    let got = received(&mut player);
    assert!(trips_in(&got).is_empty(), "no trip to a bare dungeon address");
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text.contains("raid parties"))), "{got:?}");
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "gate" && *state == DoorState::Unlinked)), "{got:?}");
    s.ticket_answered(1, ("/w/crypt-1/ws".into(), Some("t".into()), SILL, motion, Frame::SAME), Some("gate".into()), None);
    assert_eq!(trips_in(&received(&mut player)).len(), 1, "a ticket goes on");
}

/// A signed-in world whose gate leads to a dungeon, with a trip channel so a trip asked of the
/// directory can be seen. `solo` is `--solo-dungeons`.
fn dungeon_gate(name: &str, solo: bool) -> (WorldState, mpsc::Receiver<crate::Trip>) {
    let mut s = open(name);
    s.cfg.directory = Some(vox_core::auth::key_from_seed([9; 32]).verifying_key());
    s.cfg.solo_dungeons = solo;
    let (trip_tx, trips) = mpsc::channel(8);
    s.trips = Some(trip_tx);
    // a dungeon doorway as a level writes it (`Dest::Dungeon`), not an address that happens to start with "dungeon:"
    let p = Portal { name: "gate".into(), at: SILL, axis: Axis::Z, size: [8.0, 16.0], yaw: 0.0, level: "gate".into(), to: Dest::Dungeon { name: "crypt".into(), arrive: [9.0, 3.0, 9.0] }, key: None };
    let seq = s.seq + 1;
    s.entities.put(seq, 0, "unit".into(), None, None, Component::Portal(p)).expect("a doorway");
    s.seq = seq;
    s.refresh_from_entities();
    (s, trips)
}

/// Without `--solo-dungeons` a lone signed-in player is no party: the doorway shows restricted and
/// the directory is never asked.
#[test]
fn a_lone_player_at_a_dungeon_doorway_is_refused_by_the_world_without_solo_dungeons() {
    let (mut s, mut trips) = dungeon_gate("solo-off", false);
    let mut player = join_as(&mut s, 1, 7, SILL);
    move_to(&mut s, 1, SILL);
    s.check_doors();
    assert!(received(&mut player).iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "gate" && matches!(state, DoorState::Restricted(_)))));
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    assert!(trips.try_recv().is_err(), "no trip asked of the directory");
}

/// With `--solo-dungeons` the doorway shows open to a lone signed-in player, and going through asks
/// the directory (which makes their party); a guest is still told to sign in, and the directory's
/// refusal is shown as before (`ticket_answered`).
#[test]
fn a_lone_player_may_ask_for_a_dungeon_with_solo_dungeons() {
    let (mut s, mut trips) = dungeon_gate("solo-on", true);
    let mut player = join_as(&mut s, 1, 7, SILL);
    move_to(&mut s, 1, SILL);
    s.check_doors();
    let got = received(&mut player);
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { portal, state } if portal == "gate" && *state == DoorState::Open)), "shown open before the trip");
    s.message(1, ToServer::Through { portal: "gate".into(), side: 1, motion: Motion::still(0.0) });
    let trip = trips.try_recv().expect("the directory is asked");
    assert_eq!((trip.account, trip.to.as_str(), trip.door.as_deref()), (7, "dungeon:crypt", Some("gate")));
    let got = received(&mut player);
    assert!(!got.iter().any(|m| matches!(m, ToClient::DoorState { state: DoorState::Restricted(_), .. })), "{got:?}");

    s.ticket_answered(1, ("dungeon:crypt".into(), None, SILL, Motion::still(0.0), Frame::SAME), Some("gate".into()), Some("no witnesses".into()));
    let got = received(&mut player);
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text == "no witnesses")), "{got:?}");
    assert!(got.iter().any(|m| matches!(m, ToClient::DoorState { state: DoorState::Unlinked, .. })), "{got:?}");

    // a guest has no account: the flag does not make them a party
    assert!(!s.who(None).in_party);
}
