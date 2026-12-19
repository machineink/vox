//! The agents' tests of the core: syncing, steps, brains, saved minds, laws (the rest are in `tests_day.rs`).

use super::ground::Ground;
use super::*;
use std::collections::BTreeMap;
use vox_core::body::Occupancy;
use vox_core::{Bounds, World};

/// The design's walker profile (`docs/design/ai-navigation.md`, section 3).
pub(super) const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": { "burnable": 1.2 },
  "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
const WANDER: &str = r#"{"brain":"wander","version":1,"root":{"wander":4}}"#;
/// Walks to a cell inside a sealed room (see `sealed_room`).
pub(super) const TRAPPED: &str = r#"{"brain":"trapped","version":1,"root":{"move_to":[30,1,30]}}"#;
/// Walks to a cell high in the air, with nothing to stand on near it.
pub(super) const SKYWARD: &str = r#"{"brain":"skyward","version":1,"root":{"move_to":[0,60,0]}}"#;
pub(super) const DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Villager","look":"none",
  "profile":"walker","brain":"wander","speed":1.5},
  {"id":"guard","name":"Guard","look":"none","profile":"walker","brain":"trapped","speed":1.5},
  {"id":"bird","name":"Bird","look":"none","profile":"walker","brain":"skyward","speed":1.5}]}"#;

/// A villager that wanders (`WANDER`) with the walker profile, plus two test brains.
pub(crate) fn files() -> AgentFiles {
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.to_string());
    s.insert("agents/brains/wander.json".to_string(), WANDER.to_string());
    s.insert("agents/brains/trapped.json".to_string(), TRAPPED.to_string());
    s.insert("agents/brains/skyward.json".to_string(), SKYWARD.to_string());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    AgentFiles::from_sources(s).expect("the agent files parse")
}

/// A stone floor at y = 0 over x and z in -40..40.
pub(super) fn floor_world() -> World {
    let mut w = World::new(Bounds::default(), 2);
    for x in -40..40 {
        for z in -40..40 {
            w.set([x, 0, z], 1);
        }
    }
    w
}

/// The floor, with a closed room round x and z 28..=32 (walls at 27 and 33, a roof at 11):
/// standable inside, unreachable from outside.
fn sealed_room() -> World {
    let mut w = floor_world();
    for y in 1..=11 {
        for i in 27..=33 {
            for c in [[i, y, 27], [i, y, 33], [27, y, i], [33, y, i]] {
                w.set(c, 1);
            }
        }
    }
    for x in 27..=33 {
        for z in 27..=33 {
            w.set([x, 11, z], 1);
        }
    }
    w
}

pub(super) fn villager(home: [f32; 3], leash_m: f32) -> Agent {
    Agent { def: "villager".into(), home, leash_m, params: "{}".into() }
}

fn agents_with(placed: &[(u32, [f32; 3], Agent)]) -> Agents {
    let mut a = Agents::new(files());
    a.sync(placed.iter().map(|(id, p, ag)| (EntityId(*id), *p, ag)), &|_| false, 0);
    a
}

#[test]
fn a_wandering_agent_walks_near_its_player_and_stays_on_its_leash() {
    let world = floor_world();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
    let start = a.live[&EntityId(1)].mover.at();
    let players = [(7u32, [12.5, 1.0, 0.5])];
    let leash = in_blocks(2.0) + 1.0;
    let mut moved = false;
    for tick in 0..50 {
        a.step(&ground, &players, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        let p = a.live[&EntityId(1)].mover.at();
        moved |= (p[0] - start[0]).abs() + (p[2] - start[2]).abs() > 0.05;
        assert!(dist2(p, home).sqrt() <= leash, "off the leash at tick {tick}: {p:?}");
        assert!(!ground.solid(cell_of(p)), "feet in a block at tick {tick}: {p:?}");
    }
    assert!(moved, "the agent never moved");
}

#[test]
fn a_failed_search_spends_the_expansions_and_the_next_goal_waits() {
    let world = sealed_room();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let guard = Agent { def: "guard".into(), home, leash_m: 16.0, params: "{}".into() };
    let mut a = agents_with(&[(1, home, guard.clone()), (2, [2.5, 1.0, 0.5], guard)]);
    a.step(&ground, &[(7u32, [4.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
    // the first floods the floor looking for a way in (more than the world's 1,024 a tick,
    // never more than one search's 4,096) and walks the partial path; the second waits its
    // turn
    assert!(a.live[&EntityId(1)].partial, "no way in: a partial path");
    assert!(!a.live[&EntityId(1)].pending);
    assert!(a.live[&EntityId(2)].pending, "the second goal waits for the next tick");
    assert_eq!(a.live[&EntityId(2)].last, Some(StepResult::Moving));
    assert!(a.expanded > 1_024 && a.expanded <= u64::from(MAX_SEARCH), "{} expanded", a.expanded);
}

/// However many goals fail, the searches expand at most 1,024 cells a tick on average, plus
/// one search's overrun: a profile's larger `max_nodes` is cut to `MAX_SEARCH`.
#[test]
fn the_searches_keep_to_the_worlds_expansions_over_many_ticks() {
    let world = sealed_room();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let guards: Vec<(u32, [f32; 3], Agent)> = (1..=20)
        .map(|i| {
            let at = [0.5 + (i % 5) as f32, 1.0, 0.5 + (i / 5) as f32];
            (i, at, Agent { def: "guard".into(), home: at, leash_m: 16.0, params: "{}".into() })
        })
        .collect();
    let mut a = agents_with(&guards);
    for tick in 0..30u64 {
        a.step(&ground, &[(7u32, home)], |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
        let ticks = tick + 1;
        assert!(a.expanded <= 1_024 * ticks + u64::from(MAX_SEARCH), "tick {tick}: {} expanded", a.expanded);
    }
    assert!(a.expanded > 1_024 * 10, "the guards searched: {}", a.expanded);
}

/// The first 256 placed agents (by id) come alive; an agent whose def changes starts afresh,
/// one whose home or leash changes keeps going with the new ones.
#[test]
fn sync_caps_the_live_agents_and_follows_their_edits() {
    let home = [0.5, 1.0, 0.5];
    let v = villager(home, 2.0);
    let placed: Vec<(EntityId, [f32; 3], &Agent)> = (1..=300).map(|i| (EntityId(i), home, &v)).collect();
    let mut a = Agents::new(files());
    a.sync(placed.iter().copied(), &|_| false, 0);
    assert_eq!(a.live.len(), MAX_PLACED);
    assert_eq!(a.live.keys().next_back(), Some(&EntityId(MAX_PLACED as u32)));
    let mut moved = villager([4.5, 1.0, 0.5], 3.0);
    moved.home = [4.5, 1.0, 0.5];
    a.live.get_mut(&EntityId(1)).unwrap().mind.blackboard.insert("k".into(), Value::Bool(true));
    a.sync([(EntityId(1), home, &moved)].into_iter(), &|_| false, 0);
    let l = &a.live[&EntityId(1)];
    assert_eq!((l.home, l.leash), ([4.5, 1.0, 0.5], in_blocks(3.0)));
    assert!(l.mind.blackboard.contains_key("k"), "the same def keeps its mind");
    let mut guard = villager(home, 2.0);
    guard.def = "guard".into();
    a.sync([(EntityId(1), home, &guard)].into_iter(), &|_| false, 0);
    assert_eq!(a.live[&EntityId(1)].def, "guard");
    assert!(!a.live[&EntityId(1)].mind.blackboard.contains_key("k"), "another def starts afresh");
}

/// A turn follows the motion across the ground (+x is 64, -z is 128, -x is 192, +z is 0), a
/// still agent keeps its heading, and a drop with no motion across is a fall.
#[test]
fn a_turn_follows_the_motion_and_a_still_agent_keeps_its_heading() {
    let home = [0.5, 1.0, 0.5];
    let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
    let l = a.live.get_mut(&EntityId(1)).unwrap();
    assert_eq!((l.yaw, l.anim), (0, Anim::Idle));
    l.observe([0.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
    assert_eq!((l.yaw, l.anim), (64, Anim::Walk), "east");
    l.observe([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
    assert_eq!((l.yaw, l.anim), (64, Anim::Idle), "still: the heading stays");
    l.observe([1.0, 1.0, 0.0], [1.0, 1.0, -1.0]);
    assert_eq!((l.yaw, l.anim), (128, Anim::Walk), "north is -z");
    l.observe([1.0, 1.0, -1.0], [1.0, 0.5, -1.0]);
    assert_eq!((l.yaw, l.anim), (128, Anim::Fall), "dropped with no motion across");
    assert_eq!((heading(0.0, 1.0), heading(-1.0, 0.0)), (0, 192), "south, west");
}

#[test]
fn a_goal_with_nothing_to_stand_on_gives_up() {
    let world = floor_world();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let bird = Agent { def: "bird".into(), home, leash_m: 4.0, params: "{}".into() };
    let mut a = agents_with(&[(1, home, bird)]);
    a.step(&ground, &[(7u32, [4.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
    assert_eq!(a.live[&EntityId(1)].last, Some(StepResult::GaveUp));
    assert!(a.live[&EntityId(1)].goal.is_none());
}

#[test]
fn an_agent_with_only_a_far_player_does_not_move() {
    let world = floor_world();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let home = [0.5, 1.0, 0.5];
    let mut a = agents_with(&[(1, home, villager(home, 2.0))]);
    let start = a.live[&EntityId(1)].mover.at();
    let players = [(7u32, [400.5, 1.0, 0.5])]; // 100 m away
    for tick in 0..50 {
        a.step(&ground, &players, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
    }
    assert_eq!(a.live[&EntityId(1)].mover.at(), start);
    assert!(!a.live[&EntityId(1)].awake);
}

#[test]
fn at_most_max_awake_agents_wake_for_one_player() {
    let world = floor_world();
    let props = Occupancy::default();
    let ground = Ground { world: &world, water: None, floor: None, props: &props };
    let placed: Vec<(u32, [f32; 3], Agent)> = (0..200u32)
        .map(|i| {
            let p = [(i % 20) as f32 * 2.0 + 0.5, 1.0, (i / 20) as f32 * 2.0 + 0.5];
            (i, p, villager(p, 2.0))
        })
        .collect();
    let mut a = agents_with(&placed);
    a.step(&ground, &[(7u32, [0.5, 1.0, 0.5])], |_, _| Some(1.0), 0, 9, 12.0, &BTreeMap::new());
    let awake = a.live.values().filter(|l| l.awake).count();
    assert!(awake <= MAX_AWAKE, "{awake} awake");
    assert_eq!(awake, MAX_AWAKE);
}

#[test]
fn sync_adds_the_placed_agents_and_drops_the_rest() {
    let home = [0.5, 1.0, 0.5];
    let mut a = agents_with(&[(1, home, villager(home, 2.0)), (2, home, villager(home, 2.0))]);
    assert_eq!(a.live.len(), 2);
    let kept = villager(home, 2.0);
    let mut unknown = villager(home, 2.0);
    unknown.def = "ghost".into();
    a.sync([(EntityId(1), home, &kept), (EntityId(3), home, &unknown)].into_iter(), &|_| false, 0);
    let ids: Vec<EntityId> = a.live.keys().copied().collect();
    assert_eq!(ids, [EntityId(1)]);
}

/// Rows read at open start their agents where they were, and fall back to a fresh start where
/// they do not fit: another def, a position inside the ground or past the leash, a mind that
/// does not read; a mind saved under other brain files keeps its blackboard only.
#[test]
fn sync_starts_agents_from_their_rows_where_they_fit() {
    use persist::SavedAgent;
    let home = [0.5, 1.0, 0.5];
    let mut a = Agents::new(files());
    let brains = a.brains.clone();
    // a mind with a running node (a sequence on its second child) and a blackboard key
    let mind = r#"{"bb":{"met":"Ann"},"s":[[[],{"child":1}]]}"#;
    let row = |def: &str, at: [f32; 3], brains: &str, mind: &str| SavedAgent { def: def.into(), brains: brains.into(), at, mind: mind.into() };
    let near = [1.5, 1.0, 0.5];
    a.restore_from(BTreeMap::from([
        (EntityId(1), row("villager", near, &brains, mind)),
        (EntityId(2), row("guard", near, &brains, mind)),
        (EntityId(3), row("villager", [0.5, 1.0, 13.5], &brains, mind)),
        (EntityId(4), row("villager", near, "0000000000000000", mind)),
        (EntityId(5), row("villager", near, &brains, "{}")),
        (EntityId(6), row("villager", [0.5, 1.0, 2.5], &brains, mind)),
        (EntityId(7), row("ghost", near, &brains, mind)),
        (EntityId(9), row("villager", near, &brains, mind)),
    ]));
    assert!(a.restoring());
    let v = villager(home, 2.0);
    let mut ghost = villager(home, 2.0);
    ghost.def = "ghost".into();
    let placed = [1, 2, 3, 4, 5, 6].map(|i| (EntityId(i), home, &v)).into_iter().chain([(EntityId(7), home, &ghost)]);
    // the ground is a stone column at x 0, z 2
    a.sync(placed, &|c: Cell| c[0] == 0 && c[2] == 2, 50);
    assert!(!a.restoring(), "rows no agent used are dropped");
    let at = |i: u32| a.live[&EntityId(i)].mover.at();
    let met = |a: &Agents, i: u32| a.live[&EntityId(i)].mind.blackboard.get("met").cloned();
    let running = |a: &Agents, i: u32| a.live[&EntityId(i)].mind.to_json().contains("child");
    assert_eq!((at(1), met(&a, 1), running(&a, 1)), (near, Some(Value::Str("Ann".into())), true));
    assert_eq!((at(2), met(&a, 2)), (home, None), "another def's row starts fresh");
    assert_eq!((at(3), met(&a, 3), running(&a, 3)), (home, Some(Value::Str("Ann".into())), true), "past the leash: home");
    assert_eq!((at(4), met(&a, 4), running(&a, 4)), (near, Some(Value::Str("Ann".into())), false), "other brains: no running nodes");
    assert_eq!((at(5), met(&a, 5)), (near, None), "a bad mind starts fresh");
    assert_eq!(at(6), home, "inside the ground: home");
    // the ghost's def is not held: its row is kept, unused. Entity 9 is not placed: its row
    // goes at the next write.
    assert!(!a.live.contains_key(&EntityId(7)));
    assert!(a.parked.contains_key(&EntityId(7)));
    assert!(a.rows_gone());
    a.written.retain(|id, _| *id != EntityId(9));
    assert!(!a.rows_gone(), "a parked row is not a row gone");
}
#[test]
fn a_herds_middle_counts_only_its_kin_within_reach() {
    let same = [(EntityId(1), [0.0, 0.0, 0.0]), (EntityId(2), [10.0, 0.0, 0.0]), (EntityId(3), [0.0, 0.0, 20.0]), (EntityId(4), [100.0, 0.0, 0.0])];
    // 1 sees 2 and 3 within 25 blocks, not 4: the middle of the three
    assert_eq!(herd_middle(&same, EntityId(1), [0.0; 3], 25.0), Some([10.0 / 3.0, 20.0 / 3.0]));
    // 4 is alone
    assert_eq!(herd_middle(&same, EntityId(4), [100.0, 0.0, 0.0], 25.0), None);
    // and so is anyone whose kin are out of reach
    assert_eq!(herd_middle(&same, EntityId(1), [0.0; 3], 5.0), None);
}

/// An agent's roles come from its params and a wanted player turns the guards, and only the
/// guards, hostile (and calm again when no one is wanted).
#[test]
fn guards_turn_hostile_when_someone_is_wanted() {
    let home = [0.5, 1.0, 0.5];
    let mut guard = villager(home, 2.0);
    guard.params = r#"{"roles": ["guard"], "factions": ["town"]}"#.into();
    let mut a = agents_with(&[(1, home, guard), (2, home, villager(home, 2.0))]);
    assert_eq!(a.actor(EntityId(1)).unwrap().roles, vec!["guard".to_string()]);
    assert_eq!(a.count_role("guard"), 1);
    a.set_wanted(true);
    assert_eq!(a.live[&EntityId(1)].mind.blackboard.get("hostile"), Some(&Value::Bool(true)));
    assert_eq!(a.live[&EntityId(2)].mind.blackboard.get("hostile"), None, "a villager is not a guard");
    a.set_wanted(false);
    assert_eq!(a.live[&EntityId(1)].mind.blackboard.get("hostile"), Some(&Value::Bool(false)));
    // the same laws answer for them by role: a guard may harm where a villager may not
    use vox_core::rules::{Area, Effect, Law, Rules, Verb, Who, Zone};
    let law = Law::new(Verb::Harm, Effect::Refuse).except([Who::Role("guard".into())]);
    let rules = Rules { preset: None, zones: vec![Zone { name: "keep".into(), area: Area::World, owners: vec![], preset: None, laws: vec![law] }] };
    assert!(!rules.check(a.actor(EntityId(1)).unwrap(), Verb::Harm, [0, 0, 0]).blocks());
    assert!(rules.check(a.actor(EntityId(2)).unwrap(), Verb::Harm, [0, 0, 0]).blocks());
}
