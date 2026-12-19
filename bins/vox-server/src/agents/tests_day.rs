//! Tests of the villagers' day: places by the hour and needs that send them to meet themselves.

use std::collections::BTreeMap;

use vox_core::brain::Value;

use super::tests::{DEFS, SKYWARD, TRAPPED, WALKER, floor_world, villager};
use super::ground::Ground;
use super::*;
use vox_core::body::Occupancy;

/// A day's plan walks the agent to the named places of the hour, and the place of the same
/// name differs between agents (the salt), so a village does not queue at one cell.
#[test]
fn a_villager_walks_to_the_place_of_the_hour() {
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("\"brain\":\"wander\"", "\"brain\":\"day\""));
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert(
        "agents/brains/day.json".to_string(),
        r#"{"brain":"day","version":1,"root":{"selector":[
          {"guard":{"time_of_day":[6,12]},"do":{"move_to":"morning"}},
          {"guard":{"time_of_day":[12,18]},"do":{"move_to":"noon"}}]}}"#.into(),
    );
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    s.insert("agents/places.json".to_string(), r#"{"version":1,"places":{"morning":[[10,1,0],[10,1,6]],"noon":[-12,1,-12]}}"#.into());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed: Vec<_> = (1..=2).map(|i| (i, home, villager(home, 16.0))).collect();
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut tick = 0;
    for (hour, goal) in [(8.0, [10.5, 1.0, 3.0]), (14.0, [-11.5, 1.0, -11.5])] {
        for _ in 0..600 {
            a.step(&ground, &[(7u32, [0.5, 1.0, 30.5])], |_, _| Some(1.0), tick, 9, hour, &BTreeMap::new());
            tick += 1;
        }
        for id in [1, 2] {
            let p = a.live[&EntityId(id)].mover.at();
            // the morning's two spots are 6 blocks apart: within 3.5 of the midpoint; the noon spot is one
            assert!(dist2(p, goal).sqrt() <= 3.6, "agent {id} at hour {hour}: {p:?}");
        }
    }
}

/// A need rises with the game's hours, the mood follows, and the brain walks to meet it and
/// resets it: hunger sends the villager to the feeding spot, then it goes back.
#[test]
fn a_need_sends_the_villager_to_meet_it() {
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"fed","speed":1.5,
          "needs":{"hunger":{"rise":30,"start":0}},"moods":[{"mood":"hungry","key":"hunger","over":70}]}]}"#.into(),
    );
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert(
        "agents/brains/fed.json".to_string(),
        r#"{"brain":"fed","version":1,"root":{"selector":[
          {"guard":{"blackboard":["hunger",">",70]},"do":{"sequence":[{"move_to":"feed"},{"wait":1},{"set":["hunger",0]}]}},
          {"move_to":"rest"}]}}"#.into(),
    );
    s.insert("agents/places.json".to_string(), r#"{"version":1,"places":{"feed":[12,1,0],"rest":[-12,1,0]}}"#.into());
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(AgentFiles::from_sources(s).expect("the files parse"));
    let placed = [(1, home, villager(home, 16.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let (mut fed, mut hungry_seen) = (false, false);
    for tick in 0..2400u64 {
        // a game hour every 200 ticks
        let hour = 6.0 + tick as f64 / 200.0;
        a.step(&ground, &[(7u32, [0.5, 1.0, 20.5])], |_, _| Some(1.0), tick, 9, hour, &BTreeMap::new());
        let l = &a.live[&EntityId(1)];
        hungry_seen |= l.mind.blackboard.get("mood") == Some(&Value::Str("hungry".into()));
        fed |= l.mover.at()[0] > 9.0;
    }
    assert!(hungry_seen && fed, "hungry {hungry_seen}, fed {fed}");
}

/// A goal across a long wall is reached by a route through its gap (N4), where one block search
/// from the start only floods the near side and gives up.
#[test]
fn a_goal_behind_a_long_wall_is_reached_through_the_gap() {
    let mut w = floor_world();
    // a wall across z = 0 from x = -40 to 19: the gap is at x 20..39
    for x in -40..20 {
        for y in 1..=12 {
            w.set([x, y, 0], 1);
        }
    }
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("\"brain\":\"wander\"", "\"brain\":\"across\""));
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/across.json".to_string(), r#"{"brain":"across","version":1,"root":{"move_to":[-30,1,30]}}"#.into());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let props = Occupancy::default();
    let ground = Ground { world: &w, water: None, floor: None, props: &props };
    let home = [-29.5, 1.0, -29.5];
    let mut a = Agents::new(AgentFiles::from_sources(s).expect("the files parse"));
    let placed = [(1, home, villager(home, 64.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let (mut east, mut arrived) = (f32::MIN, false);
    for tick in 0..3000u64 {
        a.step(&ground, &[(7u32, [0.5, 1.0, -20.5])], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        let p = a.live[&EntityId(1)].mover.at();
        east = east.max(p[0]);
        arrived |= p[2] > 28.0;
    }
    assert!(arrived && east > 18.0, "arrived {arrived}, furthest east {east}");
}

/// A traveller with a 200 m leash walks 150 m down a long strip: past the old 64 m cap, over a
/// route of chunks.
#[test]
fn a_traveller_walks_far_past_the_old_leash() {
    let mut w = vox_core::World::new(vox_core::Bounds::default(), 2);
    for x in -20..640 {
        for z in -10..10 {
            w.set([x, 0, z], 1);
        }
    }
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("\"brain\":\"wander\"", "\"brain\":\"far\""));
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/far.json".to_string(), r#"{"brain":"far","version":1,"root":{"move_to":[600,1,0]}}"#.into());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let props = Occupancy::default();
    let ground = Ground { world: &w, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(AgentFiles::from_sources(s).expect("the files parse"));
    let placed = [(1, home, villager(home, 200.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut far = 0.0f32;
    for tick in 0..4000u64 {
        a.step(&ground, &[(7u32, [far, 1.0, 0.5])], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        far = far.max(a.live[&EntityId(1)].mover.at()[0]);
    }
    assert!(far > 590.0, "got {far} blocks along (the old cap was 256)");
}

/// The yard's real grazer brain: a player walking up makes the animal back away, and a
/// hungry villager's mood is readable by the dialogue.
#[test]
fn a_grazer_backs_away_from_a_player_and_a_mood_is_readable() {
    let brain = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/worlds/yard/agents/brains/grazer.json"))
        .expect("the yard's grazer brain");
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"grazer","speed":1.5,
          "needs":{"hunger":{"rise":30,"start":90}},"moods":[{"mood":"hungry","key":"hunger","over":70}]}]}"#.into(),
    );
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/grazer.json".to_string(), brain);
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed = [(1, home, villager(home, 64.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    // a player stands 6 blocks away (inside the 4 m guard: 16 blocks) and stays there
    let player = [6.5, 1.0, 0.5];
    for tick in 0..400u64 {
        a.step(&ground, &[(7u32, player)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    let p = a.live[&EntityId(1)].mover.at();
    assert!(dist2(p, player).sqrt() > 7.0, "it should have backed away, got {p:?}");
    assert_eq!(a.mood(EntityId(1)).as_deref(), Some("hungry"));
}

/// A signed-in player who stands still beside a cow wins it; the cow then follows them when they
/// walk off, stays when told to, and a guest cannot win it.
#[test]
fn a_patient_player_tames_a_cow_which_then_follows() {
    use super::taming::{Presence, Taming};
    let brain = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/worlds/yard/agents/brains/grazer.json"))
        .expect("the yard's grazer brain");
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"grazer","speed":1.5,
          "blackboard":{"tame_secs":5}}]}"#
            .into(),
    );
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/grazer.json".to_string(), brain);
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed = [(1, home, villager(home, 64.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut taming = Taming::default();
    let me = |at| -> Vec<Presence> { vec![(7, at, Some(42))] };
    let cow = EntityId(1);
    // a guest standing there for ages wins nothing
    for _ in 0..300 {
        a.tame_step(&mut taming, &[(8, [10.5, 1.0, 0.5], None)], &Default::default());
    }
    assert_eq!(a.owner(cow), None);
    // 5 s of standing still at 2 m: tame
    for tick in 0..60u64 {
        a.tame_step(&mut taming, &me([10.5, 1.0, 0.5]), &Default::default());
        a.step(&ground, &[(7u32, [10.5, 1.0, 0.5])], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    assert_eq!(a.owner(cow), Some(42), "tame after 5 s of patience: trust {:?} at {:?}", a.bb_num(cow, "trust"), a.live[&cow].mover.at());
    // the owner walks 40 blocks away: the cow follows
    let far = [40.5, 1.0, 0.5];
    for tick in 60..900u64 {
        a.tame_step(&mut taming, &me(far), &Default::default());
        a.step(&ground, &[(7u32, far)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    assert!(dist2(a.live[&cow].mover.at(), far).sqrt() < 14.0, "it should have followed to {far:?}, at {:?}", a.live[&cow].mover.at());
    // told to stay, it stays when they walk back
    assert!(a.order(cow, 42, far, vox_core::wire::ORDER_STAY));
    assert!(!a.order(cow, 43, far, vox_core::wire::ORDER_FOLLOW), "only the owner commands it");
    let stay = a.live[&cow].mover.at();
    for tick in 900..1100u64 {
        a.tame_step(&mut taming, &me(home), &Default::default());
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    assert!(dist2(a.live[&cow].mover.at(), stay).sqrt() < 2.0, "it stayed put");
}

/// A brain's `place` node reaches the world as a block to put down, at most once every two
/// seconds, at the cell it names.
#[test]
fn a_place_node_asks_the_world_for_a_block_at_its_pace() {
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("\"brain\":\"wander\"", "\"brain\":\"tend\""));
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/tend.json".to_string(), r#"{"brain":"tend","version":1,"root":{"place":[[2,1,0],"stone"]}}"#.into());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed = [(1, home, villager(home, 16.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut asked = 0;
    for tick in 0..100u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        for p in a.take_places() {
            assert_eq!((p.cell, p.block.as_str()), ([2, 1, 0], "stone"));
            asked += 1;
        }
    }
    assert!((4..=6).contains(&asked), "one every 20 ticks over 100: {asked}");
}

/// A def that names a profession gets the profession's brain, speed and roles; an agent's own
/// params add to the roles and nothing is listed twice; a profession nobody holds is refused.
#[test]
fn a_profession_gives_its_agents_a_brain_and_roles() {
    use super::laws::ActorOf;
    let mut s = BTreeMap::new();
    s.insert(
        "agents/professions/guard.json".to_string(),
        r#"{"profession":"guard","version":1,"profile":"walker","brain":"wander","speed":2.0,"roles":["guard"],"factions":["town"]}"#.into(),
    );
    s.insert("agents/defs.json".to_string(), r#"{"version":1,"agents":[{"id":"rex","name":"Rex","look":"none","profession":"guard"}]}"#.into());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/wander.json".to_string(), r#"{"brain":"wander","version":1,"root":{"wait":1}}"#.into());
    let files = AgentFiles::from_sources(s.clone()).expect("the files parse");
    assert_eq!(files.defs.defs["rex"].speed, 2.0);
    let mut a = villager([0.5, 1.0, 0.5], 4.0);
    a.def = "rex".into();
    a.params = r#"{"roles":["guard","night"]}"#.into();
    let actor = files.actor_of(&a);
    assert_eq!(actor.roles, vec!["guard".to_string(), "night".to_string()]);
    assert_eq!(actor.factions, vec!["town".to_string()]);
    s.remove("agents/professions/guard.json");
    assert!(AgentFiles::from_sources(s).is_err(), "a def naming a profession no file holds");
}

/// A tame animal warns its owner when a stranger comes within 6 m: the `stranger` key turns on, and
/// its brain says the "alert" line. No stranger, no warning.
#[test]
fn a_companion_warns_its_owner_of_a_stranger() {
    use super::taming::{Presence, Taming};
    let brain = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/levels/yard.agents/brains/grazer.json")).expect("brain");
    let lines = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/levels/yard.agents/lines.json")).expect("lines");
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"grazer","speed":1.5,
          "blackboard":{"tame_secs":5,"owner":42,"follow":true}}]}"#
            .into(),
    );
    s.insert("agents/lines.json".to_string(), lines);
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/grazer.json".to_string(), brain);
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed = [(1, home, villager(home, 64.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut taming = Taming::default();
    let said = |a: &Agents| a.live[&EntityId(1)].acts.iter().any(|x| matches!(x, Act::Say(t) if t.contains("Careful")));
    let mut warned = false;
    // the owner (account 42) stands 10 blocks off; a stranger (guest) 8 blocks from the animal
    let both: Vec<Presence> = vec![(7, [10.5, 1.0, 0.5], Some(42)), (8, [0.5, 1.0, 8.5], None)];
    for tick in 0..40u64 {
        a.tame_step(&mut taming, &both, &Default::default());
        a.step(&ground, &[(7u32, both[0].1), (8u32, both[1].1)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        warned |= said(&a);
    }
    assert!(warned, "it warned of the stranger");
    // alone with its owner it stays quiet
    let mut quiet = Agents::new(AgentFiles::from_sources({
        let mut s = BTreeMap::new();
        s.insert("agents/defs.json".to_string(), r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"grazer","speed":1.5,"blackboard":{"tame_secs":5,"owner":42,"follow":true}}]}"#.into());
        s.insert("agents/lines.json".to_string(), std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/levels/yard.agents/lines.json")).unwrap());
        s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
        s.insert("agents/brains/grazer.json".to_string(), std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/levels/yard.agents/brains/grazer.json")).unwrap());
        s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
        s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
        s
    }).unwrap());
    quiet.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut t2 = Taming::default();
    let me: Vec<Presence> = vec![(7, [10.5, 1.0, 0.5], Some(42))];
    for tick in 0..40u64 {
        quiet.tame_step(&mut t2, &me, &Default::default());
        quiet.step(&ground, &[(7u32, me[0].1)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        assert!(!said(&quiet), "no stranger, no warning");
    }
}

/// A finder companion walks to the nearest waypoint its owner has not found, and calls out; with
/// nothing to find it stays with its owner.
#[test]
fn a_finder_companion_leads_its_owner_to_an_unfound_waypoint() {
    use super::taming::{Presence, Taming};
    let read = |p: &str| std::fs::read_to_string(format!("{}/../../data/levels/yard.agents/{p}", env!("CARGO_MANIFEST_DIR"))).expect(p);
    let build = || {
        let mut s = BTreeMap::new();
        s.insert(
            "agents/defs.json".to_string(),
            r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"pecker","speed":1.5,
              "blackboard":{"tame_secs":5,"owner":42,"follow":true,"finder":true}}]}"#
                .into(),
        );
        s.insert("agents/lines.json".to_string(), read("lines.json"));
        s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
        s.insert("agents/brains/pecker.json".to_string(), read("brains/pecker.json"));
        s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
        s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
        Agents::new(AgentFiles::from_sources(s).expect("the files parse"))
    };
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let placed = [(1, home, villager(home, 64.0))];
    let owner: Vec<Presence> = vec![(7, [3.5, 1.0, 0.5], Some(42))];
    let run = |finds: BTreeMap<u64, [f32; 3]>| {
        let mut a = build();
        a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
        let mut taming = Taming::default();
        let mut called = false;
        for tick in 0..120u64 {
            a.tame_step(&mut taming, &owner, &finds);
            a.step(&ground, &[(7u32, owner[0].1)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
            called |= a.live[&EntityId(1)].acts.iter().any(|x| matches!(x, Act::Say(t) if t.contains("Over here")));
        }
        (a.live[&EntityId(1)].mover.at(), called)
    };
    let (at, called) = run(BTreeMap::from([(42, [14.5, 1.0, 0.5])]));
    assert!(called, "it called out");
    assert!(at[0] > 9.0, "it walked toward the waypoint, ended at {at:?}");
    let (at, called) = run(BTreeMap::new());
    assert!(!called && at[0] < 8.0, "with nothing to find it stays by its owner: {at:?}");
}

/// A traveller that slept a minute or more wakes where a walker circling its route would be, and
/// one that slept less stays put: nothing runs while it sleeps.
#[test]
fn a_traveller_turns_up_along_its_route_after_sleeping() {
    let route = [[0, 1, 0], [20, 1, 0], [20, 1, 20]];
    // 10 blocks along the first leg; 25 along is 5 up the second; a lap is 68.28 blocks
    assert_eq!(super::away::along(&route, 10.0), Some([10.5, 1.0, 0.5]));
    let p = super::away::along(&route, 25.0).unwrap();
    assert!((p[0] - 20.5).abs() < 1e-3 && (p[2] - 5.5).abs() < 1e-3, "{p:?}");
    let lap = super::away::along(&route, 68.2843 + 10.0).unwrap();
    assert!((lap[0] - 10.5).abs() < 0.6, "past a lap it goes round again: {lap:?}");
    assert_eq!(super::away::along(&route[..1], 5.0), None);
    assert_eq!(super::away::along(&route, f32::NAN), None);
}

/// Woken after a long sleep, a traveller is on its route where the clock puts it, not where it
/// fell asleep; woken after a short one it is where it was.
#[test]
fn a_sleeping_traveller_is_moved_on_by_the_clock() {
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"V","look":"none","profile":"walker","brain":"trapped","speed":1.5,
          "blackboard":{"route":"road"}}]}"#
            .into(),
    );
    s.insert("agents/places.json".to_string(), r#"{"version":1,"routes":{"road":[[0,1,0],[40,1,0],[40,1,40]]}}"#.into());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let mut a = Agents::new(AgentFiles::from_sources(s).expect("the files parse"));
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let placed = [(1, home, villager(home, 200.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let (near, far) = ([(7u32, [2.5, 1.0, 0.5])], [(7u32, [3000.5, 1.0, 0.5])]);
    let go = |a: &mut Agents, p: &[(u32, [f32; 3])], tick: u64| a.step(&ground, p, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    go(&mut a, &near, 1); // awake
    go(&mut a, &far, 2); // asleep from here
    go(&mut a, &near, 100); // 10 s later: still there
    assert!(a.live[&EntityId(1)].mover.at()[0] < 2.0, "a short sleep keeps it where it was");
    go(&mut a, &far, 101);
    go(&mut a, &near, 1000); // 90 s asleep
    let want = super::away::along(&[[0, 1, 0], [40, 1, 0], [40, 1, 40]], 1000.0 * 0.1 * vox_core::in_blocks(1.5)).unwrap();
    let at = a.live[&EntityId(1)].mover.at();
    assert!((at[0] - want[0]).abs() < 1.0 && (at[2] - want[2]).abs() < 1.0, "at {at:?}, want {want:?}");
}

/// Orders: only the owner, only in reach, only known words; stay and follow set the animal's
/// `follow`, scout flips a finder's flag, and the owner's list shows all of it.
#[test]
fn an_owner_orders_a_companion_and_nobody_else_can() {
    use vox_core::wire::{ORDER_FOLLOW, ORDER_SCOUT, ORDER_STAY};
    let mut s = BTreeMap::new();
    s.insert(
        "agents/defs.json".to_string(),
        r#"{"version":1,"agents":[{"id":"villager","name":"Hen","look":"none","profile":"walker","brain":"trapped","speed":1.5,
          "blackboard":{"owner":42,"follow":true,"finder":true}}]}"#
            .into(),
    );
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    let mut a = Agents::new(AgentFiles::from_sources(s).expect("the files parse"));
    let home = [0.5, 1.0, 0.5];
    let placed = [(1, home, villager(home, 64.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let hen = EntityId(1);
    let list = a.companions_of(42);
    assert_eq!((list.len(), list[0].name.as_str(), list[0].follow, list[0].scout), (1, "Hen", true, true));
    assert!(a.companions_of(7).is_empty(), "nobody else's list shows it");
    assert!(!a.order(hen, 7, home, ORDER_STAY), "not theirs");
    assert!(!a.order(hen, 42, [400.0, 1.0, 0.5], ORDER_STAY), "out of reach");
    assert!(!a.order(hen, 42, home, 9), "unknown order");
    assert!(a.order(hen, 42, home, ORDER_STAY));
    assert!(!a.companions_of(42)[0].follow);
    assert!(a.order(hen, 42, home, ORDER_FOLLOW));
    assert!(a.companions_of(42)[0].follow);
    assert!(a.order(hen, 42, home, ORDER_SCOUT));
    assert!(!a.companions_of(42)[0].scout);
}

/// The yard's farmer sows, grows, ripens and harvests one bed with blocks the world already has:
/// it asks for a sprout, then green wheat, then ripe wheat, then bare farmland, in that order, and says its lines.
#[test]
fn a_farmer_tends_its_bed_through_the_seasons() {
    let read = |f: &str| std::fs::read_to_string(format!("{}/../../data/levels/yard.agents/{f}", env!("CARGO_MANIFEST_DIR"))).expect(f);
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("\"brain\":\"wander\",\"speed\":1.5", "\"brain\":\"farmer\",\"speed\":1.5,\"blackboard\":{\"crop\":0}"));
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/brains/farmer.json".to_string(), read("brains/farmer.json"));
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    s.insert("agents/lines.json".to_string(), read("lines.json"));
    s.insert("agents/places.json".to_string(), r#"{"version":1,"places":{"garden":[4,1,0],"bed":[2,1,2]}}"#.into());
    let files = AgentFiles::from_sources(s).expect("the files parse");
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files);
    let placed = [(1, home, villager(home, 16.0))];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut seen: Vec<String> = Vec::new();
    for tick in 0..2600u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        for p in a.take_places() {
            assert_eq!(p.cell, [2, 1, 2], "always the bed");
            if seen.last() != Some(&p.block) {
                seen.push(p.block);
            }
        }
    }
    assert_eq!(seen[..4], ["wheat_sprout", "wheat_green", "wheat_ripe", "farmland"], "the bed's seasons: {seen:?}");
}

/// A village's farmer gets its field from its params (`stand` and `bed` cells on the blackboard) and
/// works it with the stock brain: sprout, green, ripe, farmland, always at the bed.
#[test]
fn a_village_farmer_works_the_field_its_params_name() {
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut farmer = super::stock::village_farmer("town", 1.0, 0.0, 1.0, [0.0, 0.0]);
    farmer.home = home;
    farmer.leash_m = 16.0;
    let mut a = Agents::new(super::stock::village_files());
    let placed = [(1, home, farmer)];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    let mut seen: Vec<String> = Vec::new();
    for tick in 0..2600u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        for p in a.take_places() {
            assert_eq!(p.cell, [4, 1, 0], "the bed named in the params");
            if seen.last() != Some(&p.block) {
                seen.push(p.block);
            }
        }
    }
    assert_eq!(seen[..4], ["wheat_sprout", "wheat_green", "wheat_ripe", "farmland"], "{seen:?}");
}

/// A farmer's wheat goes to the shopkeeper beside it: the farmer carries it in its bag (`item_wheat`),
/// the shopkeeper pays 80% of its value in copper coins from its own purse, and no coin is made or lost.
#[test]
fn a_farmer_sells_carried_wheat_to_the_shopkeeper_for_coins() {
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(super::stock::village_files());
    let mut farmer = super::stock::village_farmer("town", 1.0, 0.0, 1.0, [0.0, 0.0]);
    farmer.home = home;
    farmer.leash_m = 16.0;
    let mut shop = super::stock::village_agents("town", [home[0] + 1.0, home[2]], 1.0, 0, 16.0).remove(1);
    shop.leash_m = 16.0;
    let placed = [(1, home, farmer), (2, [home[0] + 1.0, 1.0, home[2]], shop)];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    a.live.get_mut(&EntityId(1)).unwrap().mind.blackboard.insert("item_wheat".into(), Value::Num(9.0));
    let coins = |a: &Agents, i: u32| match a.live[&EntityId(i)].mind.blackboard.get("item_coin_copper") {
        Some(Value::Num(n)) => *n,
        _ => 0.0,
    };
    let before = coins(&a, 1) + coins(&a, 2);
    for tick in 0..600u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    // wheat is worth 2: 80% rounds down to 1 coin each, and the farmer had 9, so 8 were offered
    let wheat = |i: u32| a.live[&EntityId(i)].mind.blackboard.get("item_wheat").cloned();
    assert_eq!(wheat(1), Some(Value::Num(1.0)), "it sold 8 of its 9");
    assert_eq!(wheat(2), Some(Value::Num(8.0)), "the shopkeeper holds them");
    assert_eq!(coins(&a, 1), 8.0, "paid 1 each");
    assert_eq!(coins(&a, 1) + coins(&a, 2), before, "no coin appears or vanishes");
}

/// With no coins a shopkeeper buys nothing, and a sale never goes to a seller's own pocket.
#[test]
fn a_broke_shopkeeper_buys_nothing() {
    let (world, props) = (floor_world(), Occupancy::default());
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(super::stock::village_files());
    let mut farmer = super::stock::village_farmer("town", 1.0, 0.0, 1.0, [0.0, 0.0]);
    farmer.home = home;
    farmer.leash_m = 16.0;
    let mut shop = super::stock::village_agents("town", [home[0] + 1.0, home[2]], 1.0, 0, 16.0).remove(1);
    shop.leash_m = 16.0;
    let placed = [(1, home, farmer), (2, [home[0] + 1.0, 1.0, home[2]], shop)];
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    a.live.get_mut(&EntityId(1)).unwrap().mind.blackboard.insert("item_wheat".into(), Value::Num(9.0));
    a.live.get_mut(&EntityId(2)).unwrap().mind.blackboard.insert("item_coin_copper".into(), Value::Num(0.0));
    for tick in 0..100u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        // the shopkeeper's own refill (+20 every 10 s) would pay for 20 wheat: keep the purse empty
        a.live.get_mut(&EntityId(2)).unwrap().mind.blackboard.insert("item_coin_copper".into(), Value::Num(0.0));
    }
    assert_eq!(a.live[&EntityId(1)].mind.blackboard.get("item_wheat"), Some(&Value::Num(9.0)), "nothing sold");
}
