//! The agents' combat runtime: vitals from a def's `combat` block, abilities and their cooldowns,
//! hits, death and coming back, slow and knock-back, healing (`combat.rs`).

use super::combat::{HEAL_AFTER_S, HEAL_EVERY_S, HitOutcome};
use super::ground::Ground;
use super::tests::{WALKER, floor_world};
use super::*;
use vox_core::body::Occupancy;
use vox_core::combat::Who;

/// Fights what it sees: runs from a player once its hp is low, else swings.
const MELEE_BEAST: &str = r#"{"brain":"melee_beast","version":1,"root":{"selector":[
  {"guard":{"health_below":4},"do":{"flee":"nearest_player"}},{"ability":"cleave"}]}}"#;
/// Shoots, and runs when hurt.
const ARCHER: &str = r#"{"brain":"archer","version":1,"root":{"selector":[
  {"guard":{"health_below":5},"do":{"flee":"nearest_player"}},{"ability":"shoot"}]}}"#;
const MARCH: &str = r#"{"brain":"march","version":1,"root":{"move_to":[30,1,0]}}"#;
const IDLE: &str = r#"{"brain":"idle","version":1,"root":{"wait":1}}"#;
const DEFS: &str = r#"{"version":1,"agents":[
  {"id":"beast","name":"Beast","look":"none","profile":"walker","brain":"melee_beast","speed":1.5,
   "combat":{"hp":10,"abilities":["cleave","nonesuch"],"respawn":30}},
  {"id":"shooter","name":"Shooter","look":"none","profile":"walker","brain":"archer","speed":1.5,
   "combat":{"hp":8,"abilities":["shoot"]}},
  {"id":"marcher","name":"Marcher","look":"none","profile":"walker","brain":"march","speed":1.5,
   "combat":{"hp":5}},
  {"id":"dummy","name":"Dummy","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":10,"respawn":5}},
  {"id":"tank","name":"Tank","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":200}},
  {"id":"villager","name":"Villager","look":"none","profile":"walker","brain":"idle","speed":1.5}]}"#;

fn files() -> AgentFiles {
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.to_string());
    for (name, text) in [("melee_beast", MELEE_BEAST), ("archer", ARCHER), ("march", MARCH), ("idle", IDLE)] {
        s.insert(format!("agents/brains/{name}.json"), text.to_string());
    }
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    AgentFiles::from_sources(s).expect("the agent files parse")
}

const HOME: [f32; 3] = [0.5, 1.0, 0.5];

fn placed(def: &str, params: &str) -> Agent {
    Agent { def: def.into(), home: HOME, leash_m: 64.0, params: params.into() }
}

/// One agent, id 1, of `def`.
fn one(def: &str, params: &str) -> Agents {
    let mut a = Agents::new(files());
    let agent = placed(def, params);
    a.sync([(EntityId(1), HOME, &agent)].into_iter(), &|_| false, 0);
    a
}

const ID: EntityId = EntityId(1);

fn step(a: &mut Agents, world: &vox_core::World, players: &[(u32, [f32; 3])], tick: u64) {
    let props = Occupancy::default();
    let ground = Ground { world, water: None, floor: None, props: &props };
    a.step(&ground, players, |_, _| Some(1.0), tick, 9, 12.0, &BTreeMap::new());
}

fn hp(a: &Agents) -> Option<u8> {
    a.live[&ID].vitals.as_ref().map(|v| v.hp)
}

#[test]
fn an_agent_with_vitals_exposes_its_health_to_its_brain() {
    let world = floor_world();
    // 16 m is 64 blocks: a runner's goal lies that far from the player, so the player stands where
    // the goal falls on the floor
    let player = [(7u32, [-30.5, 1.0, 0.5])];
    let mut a = one("shooter", "{}");
    assert_eq!(hp(&a), Some(8));
    step(&mut a, &world, &player, 1);
    assert!(a.live[&ID].goal.is_none(), "healthy: it shoots, it does not run");
    assert_eq!(a.take_attacks().len(), 1);
    // hurt below its brain's line: `health_below` reads its hp, so it flees
    a.receive_hit(ID, 4, Who::Player(7), 1).expect("hit");
    assert_eq!(hp(&a), Some(4));
    step(&mut a, &world, &player, 2);
    assert!(a.live[&ID].goal.is_some(), "hurt: it runs");
    assert!(a.take_attacks().is_empty());
}

#[test]
fn a_hit_lowers_hp_and_a_lethal_one_reports_died_once() {
    let mut a = one("beast", "{}");
    let out = a.receive_hit(ID, 3, Who::Player(7), 5).expect("hit");
    assert_eq!(out, HitOutcome { hp: 7, max: 10, died: false });
    assert_eq!(a.live[&ID].vitals.as_ref().and_then(|v| v.last_hit_by), Some(Who::Player(7)));
    let out = a.receive_hit(ID, 200, Who::Player(8), 6).expect("hit");
    assert_eq!(out, HitOutcome { hp: 0, max: 10, died: true });
    assert_eq!(a.live[&ID].vitals.as_ref().and_then(|v| v.last_hit_by), Some(Who::Player(8)));
    assert_eq!(a.receive_hit(ID, 1, Who::Player(8), 7), None, "a down agent takes no more, and dies once");
}

#[test]
fn a_down_agent_is_not_a_body_or_a_view_and_comes_back_after_its_respawn() {
    let world = floor_world();
    let mut a = one("dummy", "{}");
    assert_eq!(a.bodies().len(), 1);
    assert_eq!(a.views().count(), 1);
    // knocked away from home before it dies
    a.live.get_mut(&ID).unwrap().mover.jump_to([9.5, 1.0, 9.5], 0);
    assert!(a.receive_hit(ID, 99, Who::Player(1), 10).expect("hit").died);
    assert!(a.bodies().is_empty());
    assert_eq!(a.views().count(), 0, "agent_send sends Gone for what views leaves out");
    // 5 s is 50 ticks: down at tick 59, back at tick 60
    for tick in 11..60 {
        step(&mut a, &world, &[(1, [3.5, 1.0, 3.5])], tick);
        assert!(a.live[&ID].is_down(), "still down at tick {tick}");
    }
    step(&mut a, &world, &[(1, [3.5, 1.0, 3.5])], 60);
    assert!(!a.live[&ID].is_down());
    assert_eq!((hp(&a), a.bodies().len(), a.views().count()), (Some(10), 1, 1));
    let at = a.position(ID).unwrap();
    assert!(dist2(at, HOME) < 1.0, "back at home, not where it fell: {at:?}");
    // an agent with no respawn stays down
    let mut a = one("tank", "{}");
    assert!(a.receive_hit(ID, 255, Who::Player(1), 0).expect("hit").died);
    assert_eq!(a.live[&ID].vitals.as_ref().and_then(|v| v.down_until), Some(u64::MAX));
}

#[test]
fn an_ability_respects_its_cooldown_and_its_swing() {
    let world = floor_world();
    let near = [(7u32, [6.5, 1.0, 0.5])];
    // cleave: a 0.6 s swing and a 0.8 s cooldown
    let mut a = one("beast", "{}");
    let mut fired = Vec::new();
    for tick in 1..=20 {
        step(&mut a, &world, &near, tick);
        if !a.take_attacks().is_empty() {
            fired.push(tick);
        }
    }
    assert_eq!(fired, vec![1, 9, 17], "ready again after 0.8 s, not after the 0.6 s swing");
    // shoot: a 0.35 s swing, a 0.2 s cooldown: the swing is what holds the second shot
    let mut a = one("shooter", "{}");
    for (tick, expect) in [(1, true), (3, false), (5, true)] {
        step(&mut a, &world, &near, tick);
        assert_eq!(!a.take_attacks().is_empty(), expect, "tick {tick}");
    }
}

#[test]
fn an_ability_is_ready_exactly_one_cooldown_later_from_any_tick() {
    // cleave: 0.8 s cooldown, kept as an f32 and widened; the clock is tick * DT
    let near = [(7u32, [6.5, 1.0, 0.5])];
    for start in 1..=120_u64 {
        let mut a = one("beast", "{}");
        let v = a.live.get_mut(&ID).unwrap();
        v.try_ability("cleave", &near, 1.0, start);
        assert!(!a.take_attacks().is_empty(), "first cast at tick {start}");
        let v = a.live.get_mut(&ID).unwrap();
        v.try_ability("cleave", &near, 1.0, start + 7);
        assert!(a.take_attacks().is_empty(), "a tick early at {start}");
        let v = a.live.get_mut(&ID).unwrap();
        v.try_ability("cleave", &near, 1.0, start + 8);
        assert!(!a.take_attacks().is_empty(), "exactly one cooldown later at {start}");
    }
}

#[test]
fn an_attack_carries_the_caster_and_the_nearest_players_chest() {
    let world = floor_world();
    let mut a = one("beast", "{}");
    step(&mut a, &world, &[(9, [20.5, 1.0, 0.5]), (7, [3.5, 1.0, 0.5])], 1);
    let attacks = a.take_attacks();
    assert_eq!(attacks.len(), 1);
    let at = &attacks[0];
    assert_eq!(at.ability, "cleave");
    assert_eq!(at.caster.who, Who::Agent(1));
    assert_eq!(at.aim.target, Some(Who::Player(7)));
    assert!(at.aim.point[1] > 1.0 && (at.aim.point[0] - 3.5).abs() < 1e-3);
    // it faces +x: yaw 64 steps of 256 is a quarter turn
    assert!((at.caster.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.05, "{}", at.caster.yaw);
    assert!(a.take_attacks().is_empty(), "taken once");
}

#[test]
fn a_player_out_of_reach_draws_no_attack() {
    let world = floor_world();
    let mut a = one("beast", "{}");
    // cleave reaches 2.5 m (10 blocks) and the gate adds one block
    step(&mut a, &world, &[(7, [30.5, 1.0, 0.5])], 1);
    assert!(a.take_attacks().is_empty());
}

#[test]
fn an_agent_may_use_only_what_its_def_names() {
    let world = floor_world();
    let near = [(7u32, [6.5, 1.0, 0.5])];
    // the archer's def names shoot only: a brain that asks for cleave is ignored
    let mut a = one("shooter", "{}");
    a.live.get_mut(&ID).unwrap().try_ability("cleave", &near, 1.0, 1);
    assert!(a.take_attacks().is_empty());
    // a villager has no vitals: no ability
    let mut a = one("villager", "{}");
    a.live.get_mut(&ID).unwrap().try_ability("cleave", &near, 1.0, 1);
    assert!(a.take_attacks().is_empty());
    step(&mut a, &world, &near, 1);
    assert!(a.take_attacks().is_empty());
}

#[test]
fn a_slow_lowers_speed() {
    let world = floor_world();
    let run = |slow: Option<(f32, f32)>| {
        let mut a = one("marcher", "{}");
        if slow.is_some() {
            assert!(a.apply_status(ID, slow, [0.0; 3], 0));
        }
        for tick in 1..=20 {
            step(&mut a, &world, &[(7, [0.5, 1.0, 5.5])], tick);
        }
        a.position(ID).unwrap()[0] - HOME[0]
    };
    let free = run(None);
    let slowed = run(Some((0.4, 10.0)));
    assert!(free > 6.0, "it walks: {free}");
    assert!(slowed < free * 0.6 && slowed > 0.0, "slowed to {slowed} of {free}");
}

#[test]
fn a_knock_pushes_an_agent_through_the_step_and_stops_at_a_wall() {
    let world = floor_world();
    let mut a = one("dummy", "{}");
    assert!(a.apply_status(ID, None, [4.0, 0.0, 0.0], 0));
    for tick in 1..=15 {
        step(&mut a, &world, &[(7, [0.5, 1.0, 5.5])], tick);
    }
    let moved = a.position(ID).unwrap()[0] - HOME[0];
    assert!((3.5..=4.5).contains(&moved), "pushed about 4 blocks: {moved}");
    // the same push against a wall
    let mut m = Mover::new(1, Body { pos: HOME, half: 0.3, height: 1.8 });
    let wall = |c: Cell| c[1] >= 1 && c[0] == 3 || c[1] == 0;
    m.push(wall, [5.0, 0.0, 0.0], 0);
    assert!(m.at()[0] < 3.0, "stopped by the wall: {:?}", m.at());
    m.push(wall, [f32::NAN, 0.0, 0.0], 1);
    assert!(m.at()[0].is_finite());
}

#[test]
fn a_hit_on_an_agent_without_vitals_is_refused() {
    let mut a = one("villager", "{}");
    assert_eq!(a.receive_hit(ID, 3, Who::Player(1), 0), None);
    assert!(!a.apply_status(ID, Some((0.5, 1.0)), [1.0, 0.0, 0.0], 0));
    assert!(a.bodies().is_empty());
    assert_eq!(hp(&a), None);
    assert_eq!(a.receive_hit(EntityId(99), 3, Who::Player(1), 0), None, "and for one that is not live");
}

#[test]
fn a_def_naming_an_unknown_ability_loads_without_it() {
    let a = one("beast", "{}");
    let v = a.live[&ID].vitals.as_ref().expect("vitals");
    assert_eq!(v.abilities, vec!["cleave".to_string()]);
}

#[test]
fn the_scale_param_scales_max_hp_within_limits() {
    let max = |def: &str, params: &str| one(def, params).live[&ID].vitals.as_ref().map(|v| (v.hp, v.max));
    assert_eq!(max("beast", r#"{"scale":2.0}"#), Some((20, 20)));
    assert_eq!(max("beast", "{}"), Some((10, 10)));
    assert_eq!(max("beast", r#"{"scale":1000}"#), Some((40, 40)), "clamped to 4.0");
    assert_eq!(max("beast", r#"{"scale":0.0}"#), Some((3, 3)), "clamped to 0.25: 2.5 rounds up");
    assert_eq!(max("beast", r#"{"scale":"big"}"#), Some((10, 10)), "not a number: 1.0");
    assert_eq!(max("beast", r#"{"scale":null}"#), Some((10, 10)));
    assert_eq!(max("beast", "not json"), Some((10, 10)));
    assert_eq!(max("tank", r#"{"scale":4.0}"#), Some((255, 255)), "capped at a u8");
    assert_eq!(max("tank", r#"{"scale":2.0}"#), Some((255, 255)));
    assert_eq!(max("tank", r#"{"scale":1.0}"#), Some((200, 200)));
}

#[test]
fn hp_comes_back_slowly_once_out_of_combat() {
    let world = floor_world();
    let mut a = one("dummy", "{}");
    a.receive_hit(ID, 5, Who::Player(1), 0);
    assert_eq!(hp(&a), Some(5));
    let after = (HEAL_AFTER_S * 10.0) as u64;
    let every = (HEAL_EVERY_S * 10.0) as u64;
    for tick in 1..=after + every + 20 {
        step(&mut a, &world, &[], tick);
        let expect = if tick < after { 5 } else if tick < after + every { 6 } else { 7 };
        assert_eq!(hp(&a), Some(expect), "tick {tick}");
    }
    // a new hit restarts the wait
    a.receive_hit(ID, 1, Who::Player(1), 200);
    for tick in 201..299 {
        step(&mut a, &world, &[], tick);
    }
    assert_eq!(hp(&a), Some(6));
}
