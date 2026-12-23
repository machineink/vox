//! A generated dungeon's encounters (`world/encounters.rs`): rooms fill when a player comes near,
//! the goal room holds one boss, chests open once, and a lone warrior can win. No socket: players
//! join and send through `join` and `message_at`, and the agents' clock is stepped by hand.

use crate::world::*;
use vox_core::combat::Who;
use vox_core::wire::CombatEvent;
use vox_core::entity::{EntityId, PROP_UNITS_PER_BLOCK};
use vox_core::generator::{Encounters, Marker, MarkerKind};
use vox_format::level::Level;

const BLOCKS: &str = include_str!("../../../../../data/blocks.json");
const ENCOUNTERS: &str = include_str!("../../../../../data/encounters.json");

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A party's copy of the generated crypt, named `name` (the name is the instance key, so it picks
/// the layout). `instance` false is a plain copy. Each call gets its own database file: tests run
/// on parallel threads in one process, and two that share an instance key (`probe-0`) must not
/// delete each other's file.
fn open(name: &str, instance: bool) -> WorldState {
    let level = std::sync::Arc::new(Level::read_dir(&root().join("data/worlds/dungeons/generated")).unwrap());
    let dir = std::env::temp_dir().join(format!("vox-encounters-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = dir.join(format!("{name}-{n}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    c.name = name.into();
    c.seed_world = Some(level);
    c.pools = vox_format::template::load_pools(&root().join("data/templates"));
    c.props = root().join("data/props");
    c.instance = instance;
    // the hero is moved by the test; and its edit rate is not what these check
    c.trust_moves = true;
    c.edit_rate = 1_000_000.0;
    WorldState::open(c).unwrap()
}

fn markers(s: &WorldState) -> Vec<Marker> {
    s.cfg.seed_world.as_ref().unwrap().markers(&s.cfg.pools, Some(s.cfg.name.as_str())).unwrap()
}

fn encounters() -> Encounters {
    Encounters::from_json(ENCOUNTERS).unwrap()
}

/// Joins `conn` (account `conn + 100`) at the spawn. The receiver must live as long as the test.
fn join(s: &mut WorldState, conn: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    let at = s.spawn;
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(conn + 100), Some(at), None);
    rx
}

/// Ends the grace before rooms wake: the first step sees the player (which starts it), then the
/// world's clock is moved on six seconds.
fn settle(s: &mut WorldState) {
    s.encounters_step();
    s.started = s.started.checked_sub(std::time::Duration::from_secs(6)).expect("the clock goes back");
}

fn put_at(s: &mut WorldState, conn: u64, at: [f32; 3]) {
    s.players.get_mut(&conn).unwrap().at = Some(at);
}

/// One tick of the world thread's work that matters here: the encounters, then the agents.
fn step(s: &mut WorldState) {
    s.encounters_step();
    s.agent_step();
    // agents' blows land in the fast tick's combat step
    s.fast_step(0.1);
}

fn run(s: &mut WorldState, ticks: u32) {
    for _ in 0..ticks {
        step(s);
    }
}

fn agents_of(s: &WorldState, def: &str) -> Vec<EntityId> {
    s.entities.map.iter().filter_map(|(id, (_, c))| matches!(c, Component::Agent(a) if a.def == def).then_some(*id)).collect()
}

fn agent_count(s: &WorldState) -> usize {
    s.entities.map.values().filter(|(_, c)| matches!(c, Component::Agent(_))).count()
}

/// The blocks a marker stands at, as the encounters compare them with a player.
fn cell(m: &Marker) -> [f32; 3] {
    [m.at[0] as f32 + 0.5, m.at[1] as f32, m.at[2] as f32 + 0.5]
}

/// The rooms (not the entrance) with a marker within the pool's `activate_m` of `at`.
fn rooms_near(s: &WorldState, at: [f32; 3]) -> Vec<u32> {
    let ms = markers(s);
    let reach2 = s.cfg.scale().blocks(encounters().pool("crypt").unwrap().activate_m).powi(2);
    let mut rooms: Vec<u32> = ms
        .iter()
        .filter(|m| !ms.iter().any(|o| o.room == m.room && o.kind == MarkerKind::Spawn))
        .filter(|m| {
            let c = cell(m);
            (0..3).map(|i| (c[i] - at[i]).powi(2)).sum::<f32>() <= reach2
        })
        .map(|m| m.room)
        .collect();
    rooms.sort_unstable();
    rooms.dedup();
    rooms
}

fn goal(ms: &[Marker]) -> &Marker {
    ms.iter().find(|m| m.kind == MarkerKind::Goal).expect("a goal marker")
}

/// What the planner puts in the rooms `rooms` for a party of `party`: agents and chests.
fn planned(s: &WorldState, rooms: &[u32], party: u8) -> (usize, usize) {
    let ms = markers(s);
    let seed = u64::from(name_seed(&s.cfg.name));
    let plans: Vec<_> = rooms.iter().filter_map(|r| encounters().plan_room("crypt", *r, &ms, party, seed)).collect();
    (plans.iter().map(|p| p.mobs.len() + usize::from(p.boss.is_some())).sum(), plans.iter().map(|p| p.chests.len()).sum())
}

fn chests(s: &WorldState) -> Vec<(EntityId, [f32; 3], u8)> {
    s.entities
        .map
        .iter()
        .filter_map(|(id, (_, c))| match c {
            Component::Prop(p) => Some((*id, p.at.map(|v| v as f32 / PROP_UNITS_PER_BLOCK as f32), p.state)),
            _ => None,
        })
        .collect()
}

#[test]
fn encounter_a_player_wakes_only_the_rooms_near_the_spawn() {
    let mut s = open("probe-0", true);
    let _rx = join(&mut s, 1);
    assert_eq!(agent_count(&s), 0, "nothing stands in the dungeon before a player is near");
    settle(&mut s);
    let ms = markers(&s);
    let goal_room = goal(&ms).room;
    let near = rooms_near(&s, s.spawn);
    assert!(!near.is_empty(), "a room is within reach of the spawn");
    assert!(!near.contains(&goal_room), "the goal room is far from the entrance");
    let rooms: std::collections::BTreeSet<u32> = ms.iter().map(|m| m.room).collect();
    assert!(rooms.len() > near.len() + 1, "some rooms are out of reach");
    run(&mut s, 3);
    let (mobs, chests_planned) = planned(&s, &near, 1);
    assert!(mobs > 0);
    assert_eq!(agent_count(&s), mobs, "the near rooms' mobs and no others");
    assert_eq!(chests(&s).len(), chests_planned);
    assert!(agents_of(&s, "crypt_lord").is_empty(), "the boss waits in the goal room");
}

#[test]
fn encounter_a_copy_that_is_not_an_instance_has_none() {
    let mut s = open("enc-plain", false);
    let _rx = join(&mut s, 1);
    run(&mut s, 3);
    assert!(s.encounters.is_none());
    assert_eq!(agent_count(&s), 0);
}

#[test]
fn encounter_two_players_give_more_mobs_than_one() {
    // two names, so each world has a database of its own (the same layout is not needed: the
    // counts are compared with what the planner says for each)
    let mut one = open("enc-party-1", true);
    let _a = join(&mut one, 1);
    settle(&mut one);
    run(&mut one, 3);
    let mut two = open("enc-party-2", true);
    let _b = join(&mut two, 1);
    let _c = join(&mut two, 2);
    settle(&mut two);
    run(&mut two, 3);
    let (near_one, near_two) = (rooms_near(&one, one.spawn), rooms_near(&two, two.spawn));
    assert_eq!(agent_count(&one), planned(&one, &near_one, 1).0);
    assert_eq!(agent_count(&two), planned(&two, &near_two, 2).0);
    assert!(agent_count(&one) > 0);
    // the layouts differ, so the party is compared in one world: the same rooms for one and for two
    assert!(agent_count(&two) > planned(&two, &near_two, 1).0, "a party of two meets more than one player would");
}

#[test]
fn encounter_the_goal_room_holds_exactly_one_crypt_lord() {
    let mut s = open("enc-boss", true);
    let mut rx = join(&mut s, 1);
    let ms = markers(&s);
    let at = cell(goal(&ms));
    put_at(&mut s, 1, at);
    settle(&mut s);
    run(&mut s, 3);
    assert_eq!(agents_of(&s, "crypt_lord").len(), 1);
    // a lone player brings no minions to the goal room, and nothing else stands there
    let in_goal: usize = s
        .entities
        .map
        .values()
        .filter(|(_, c)| matches!(c, Component::Agent(a) if ms.iter().any(|m| m.room == goal(&ms).room && (m.at[0] as f32 + 0.5, m.at[2] as f32 + 0.5) == (a.home[0], a.home[2]))))
        .count();
    assert_eq!(in_goal, 1);
    run(&mut s, 20);
    assert_eq!(agents_of(&s, "crypt_lord").len(), 1, "waking again changes nothing");
    let mut told = false;
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Notice { text }) = wire::decode(&b)
        {
            told |= text == "Something stirs...";
        }
    }
    assert!(told, "the players are told the boss room woke");
}

#[test]
fn encounter_a_room_wakes_once_however_often_a_player_comes_back() {
    let mut s = open("enc-once", true);
    let _rx = join(&mut s, 1);
    settle(&mut s);
    run(&mut s, 3);
    let first = agent_count(&s);
    assert!(first > 0);
    let spawn = s.spawn;
    put_at(&mut s, 1, [spawn[0] + 400.0, spawn[1], spawn[2] + 400.0]);
    run(&mut s, 5);
    put_at(&mut s, 1, spawn);
    run(&mut s, 5);
    assert_eq!(agent_count(&s), first, "no second fill");
    // the same after the player leaves and joins again
    s.leave(1);
    let _rx = join(&mut s, 2);
    run(&mut s, 5);
    assert_eq!(agent_count(&s), first);
}

#[test]
fn chest_gives_its_loot_once() {
    let mut s = open("enc-chest", true);
    let _rx = join(&mut s, 1);
    // go where a chest is: wake the rooms, and walk to the first
    let ms = markers(&s);
    let loot = ms.iter().find(|m| m.kind == MarkerKind::Loot && !ms.iter().any(|o| o.room == m.room && o.kind == MarkerKind::Spawn)).expect("a loot marker");
    put_at(&mut s, 1, cell(loot));
    settle(&mut s);
    run(&mut s, 3);
    let all = chests(&s);
    assert!(!all.is_empty(), "the Loot markers became chests");
    let (id, at, state) = all.into_iter().find(|(_, at, _)| (at[0] - cell(loot)[0]).abs() < 1.0 && (at[2] - cell(loot)[2]).abs() < 1.0).expect("a chest at the marker");
    assert_eq!(state, 0, "closed");
    // stand beside it, and use it
    put_at(&mut s, 1, [at[0] + 2.0, at[1], at[2]]);
    assert_eq!(s.drops.len(), 0);
    s.message_at(1, ToServer::Use { prop: id }, 1.0);
    let lying = s.drops.len();
    assert!(lying > 0, "the chest's loot lies on the floor");
    let state_of = |s: &WorldState| match &s.entities.map[&id].1 {
        Component::Prop(p) => p.state,
        _ => unreachable!(),
    };
    assert_eq!(state_of(&s), 1, "open");
    s.message_at(1, ToServer::Use { prop: id }, 5.0);
    assert_eq!(s.drops.len(), lying, "a second use gives nothing");
    assert_eq!(state_of(&s), 1);
}

/// The witness script's run (`m1.witness`) in a copy of the crypt named `name`: the hero is at the
/// objective before the wake grace ends, so every room within reach of the goal wakes together
/// around the fight; there is no wait at the spawn. Then it stands next to the boss and casts
/// slot 1 (cleave) at its rate. The warrior kit's first ability recovers in 0.6 s and cools down
/// in 0.8 s, so it is ready every 0.8 s: the hero casts every 8th tick, as the script's runner
/// does (the cooldown's slack, `TIME_SLACK_S`, lets a cast on exactly the 8th tick through). The real
/// runner lands about a block off the boss and goes again once it is more than 10 blocks away.
/// Stamina (20 a cast, 100 in all, 18 a second back after 0.8 s of quiet) then limits the rate, as
/// it does for a real player.
/// Returns the ticks the fight took and the hero's half-hearts at the end.
fn solo_run(name: &str) -> Result<(u32, u8), String> {
    let mut s = open(name, true);
    let mut rx = join(&mut s, 1);
    let spawn = s.spawn;
    // `goto_marker` runs the moment the quest step is up: the hero stands at the objective while
    // the grace still runs, and the rooms wake on the first step after it
    let objective = s.entities.map.values().find_map(|(_, c)| if let Component::Objective(o) = c { Some(o.at) } else { None }).expect("an objective");
    put_at(&mut s, 1, objective);
    settle(&mut s);
    step(&mut s);
    let boss = *agents_of(&s, "crypt_lord").first().expect("the boss is up once the grace is over");
    assert_eq!(agents_of(&s, "crypt_lord").len(), 1);
    // `goto_agent`, then the fight: the hero keeps next to the boss (the real one walks there)
    let mut seq = 0u16;
    for tick in 0..1200u32 {
        let at = s.agents.agents.position(boss).expect("the boss is live");
        let me = s.players[&1].at.unwrap();
        // the hero goes again when more than 10 blocks off or out of sight, as the script's `fight`
        // walks round a pillar
        if tick == 0 || (0..3).map(|i| (me[i] - at[i]).powi(2)).sum::<f32>() > 10.0f32.powi(2) || !in_sight(&s, me, at) {
            let spot = beside(&s, at);
            put_at(&mut s, 1, spot);
        }
        if tick % 8 == 0 {
            seq = seq.wrapping_add(1);
            s.message_at(1, ToServer::Ability { id: "cleave".into(), aim: [at[0], at[1] + 3.0, at[2]], target: None, seq }, f64::from(tick) / 10.0);
        }
        step(&mut s);
        // the boss is down when a blow says so: asking the agents would itself count as a hit
        let mut slain = false;
        while let Ok(m) = rx.try_recv() {
            if let Message::Binary(b) = m
                && let Ok(ToClient::Combat(v)) = wire::decode(&b)
            {
                slain |= v.iter().any(|e| matches!(e, CombatEvent::Hit { to: Who::Agent(a), kill: true, .. } if *a == boss.0));
            }
        }
        // a hero who fell is sent back to the spawn at full health (`health_died`)
        if s.players[&1].at == Some(spawn) {
            return Err(format!("{name}: the hero fell at tick {tick}"));
        }
        if slain {
            return Ok((tick, hp(&s)));
        }
    }
    Err(format!("{name}: the boss is not slain within 120 seconds"))
}

/// A lone warrior beats the shipped crypt as the witness script runs it: the move to the objective
/// before the grace ends, then slot 1 only, and at least 8 half-hearts are left. Sixteen layouts
/// (the instance name picks one), so a tuning that only suits one dungeon fails here: in one of
/// them a skeleton room lies about 20 blocks from the goal.
#[test]
fn encounter_solo_winnable() {
    let mut failed = Vec::new();
    for name in ["enc-solo", "enc-solo-2", "enc-solo-3", "enc-solo-4", "enc-solo-5", "enc-solo-6", "enc-solo-7", "enc-solo-8", "enc-solo-9", "enc-solo-10", "enc-solo-11", "enc-solo-12", "enc-solo-13", "enc-solo-14", "enc-solo-15", "enc-solo-16"] {
        match solo_run(name) {
            // the hero is left with hearts, and the fight is far inside the script's 120 seconds
            // (a hero nobody hurt means the agents' blows were never resolved, so nothing was tested)
            Ok((_, left)) if left >= vox_core::health::MAX_HP => failed.push(format!("{name}: nobody struck the hero")),
            Ok((ticks, left)) if left >= 8 && ticks < 1200 => println!("{name}: boss down after {ticks} ticks, hero has {left} half-hearts"),
            Ok((ticks, left)) => failed.push(format!("{name}: boss down after {ticks} ticks, but the hero has only {left} half-hearts")),
            Err(e) => failed.push(e),
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Whether nothing solid stands on the line from a hero at `from` (eyes and chest) to `to`.
fn in_sight(s: &WorldState, from: [f32; 3], to: [f32; 3]) -> bool {
    (0..=24).all(|k| {
        let f = k as f32 / 24.0;
        [2.0f32, 5.0].iter().all(|dy| {
            let c = [(from[0] + (to[0] - from[0]) * f).floor() as i32, (from[1] + dy).floor() as i32, (from[2] + (to[2] - from[2]) * f).floor() as i32];
            s.world.get(c) == 0
        })
    })
}

/// A place to stand 1 to 4 blocks from `at`: open air with a floor, as `goto_agent` finds one.
fn beside(s: &WorldState, at: [f32; 3]) -> [f32; 3] {
    let free = |p: [f32; 3]| {
        let c = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
        s.world.get(c) == 0 && s.world.get([c[0], c[1] + 1, c[2]]) == 0 && s.world.get([c[0], c[1] + 2, c[2]]) == 0 && s.world.get([c[0], c[1] - 1, c[2]]) != 0
    };
    for d in [3.0f32, 2.0, 4.0, 1.0] {
        for (dx, dz) in [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)] {
            let p = [at[0] + dx, at[1], at[2] + dz];
            if free(p) && in_sight(s, p, at) {
                return p;
            }
        }
    }
    panic!("no open floor beside the boss at {at:?}");
}

fn hp(s: &WorldState) -> u8 {
    s.players[&1].health.as_ref().expect("health").hp()
}

/// Players who come through the doorway one by one are counted together: nothing wakes until the
/// grace is over, and the rooms are then planned for everyone who has joined.
#[test]
fn encounter_a_second_player_within_the_grace_is_counted_in_the_party() {
    let mut s = open("enc-grace", true);
    let _a = join(&mut s, 1);
    s.encounters_step();
    let _b = join(&mut s, 2);
    s.encounters_step();
    assert_eq!(agent_count(&s), 0, "nothing wakes inside the grace");
    settle(&mut s);
    run(&mut s, 3);
    let near = rooms_near(&s, s.spawn);
    let (duo, _) = planned(&s, &near, 2);
    assert!(duo > planned(&s, &near, 1).0, "a party of two has more to meet");
    assert_eq!(agent_count(&s), duo, "the rooms are planned for two");
}

/// A witness is a test presence: it wakes nothing, and a player is counted without it.
#[test]
fn encounter_a_witness_wakes_nothing_and_does_not_count() {
    let mut s = open("enc-witness", true);
    let _w = join(&mut s, 1);
    s.players.get_mut(&1).unwrap().witness = true;
    settle(&mut s);
    run(&mut s, 5);
    assert_eq!(agent_count(&s), 0, "a witness alone wakes no room");
    let _p = join(&mut s, 2);
    s.encounters_step();
    s.started = s.started.checked_sub(std::time::Duration::from_secs(6)).unwrap();
    run(&mut s, 3);
    let near = rooms_near(&s, s.spawn);
    assert_eq!(agent_count(&s), planned(&s, &near, 1).0, "the party is the one player");
}

/// The cap stops the mobs, never the boss: it is placed even when earlier rooms used the cap up.
#[test]
fn encounter_the_cap_never_takes_the_boss() {
    // an instance whose goal room is not near the spawn
    let mut s = open("probe-0", true);
    let _rx = join(&mut s, 1);
    s.encounters.as_mut().unwrap().cap = 2;
    settle(&mut s);
    run(&mut s, 3);
    assert_eq!(agent_count(&s), 2, "the cap holds the near rooms to two mobs");
    let ms = markers(&s);
    put_at(&mut s, 1, cell(goal(&ms)));
    run(&mut s, 3);
    assert_eq!(agents_of(&s, "crypt_lord").len(), 1, "the boss is placed past the cap");
    assert_eq!(agent_count(&s), 3, "and no other mob is");
}

/// A witness or a dead player opens no chest, and a chest the floor has no room for stays shut.
#[test]
fn chest_stays_shut_for_a_witness_a_dead_player_and_a_full_floor() {
    let mut s = open("enc-chest-guard", true);
    let _rx = join(&mut s, 1);
    let ms = markers(&s);
    let loot = ms.iter().find(|m| m.kind == MarkerKind::Loot && !ms.iter().any(|o| o.room == m.room && o.kind == MarkerKind::Spawn)).expect("a loot marker");
    put_at(&mut s, 1, cell(loot));
    settle(&mut s);
    run(&mut s, 3);
    let (id, at, _) = chests(&s).into_iter().find(|(_, at, _)| (at[0] - cell(loot)[0]).abs() < 1.0 && (at[2] - cell(loot)[2]).abs() < 1.0).expect("a chest at the marker");
    let state_of = |s: &WorldState| match &s.entities.map[&id].1 {
        Component::Prop(p) => p.state,
        _ => unreachable!(),
    };
    s.players.get_mut(&1).unwrap().witness = true;
    s.chest_used(1, id);
    s.players.get_mut(&1).unwrap().witness = false;
    s.players.get_mut(&1).unwrap().dead = true;
    s.chest_used(1, id);
    s.players.get_mut(&1).unwrap().dead = false;
    assert_eq!((state_of(&s), s.drops.len()), (0, 0), "still shut, and nothing lies on the floor");
    // a floor full of drops held for someone else
    put_at(&mut s, 1, [at[0] + 2.0, at[1], at[2]]);
    let held = vec![("coin_copper".to_string(), 1u16); crate::drops::MAX_DROPS];
    s.spawn_loot(&held, at, &[99]);
    assert_eq!(s.drops.len(), crate::drops::MAX_DROPS);
    s.message_at(1, ToServer::Use { prop: id }, 1.0);
    assert_eq!(state_of(&s), 0, "no room for its loot: the chest stays shut");
    // the holds run out: the same chest opens on a later use
    s.sim_tick += 400;
    s.message_at(1, ToServer::Use { prop: id }, 5.0);
    assert_eq!(state_of(&s), 1);
}
