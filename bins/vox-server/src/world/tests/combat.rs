//! Combat on the server (`world/combat.rs`): a player's `Ability` and an agent's attack are decided
//! by the server against its own positions. No socket: messages go through `message_at`, and the
//! combat clock (`CombatWorld.tick`, one tick a tenth of a second) is stepped from `agent_step`.

use crate::agents::tick::AgentWorld;
use crate::quests::{Answer, QUESTS_QUEUED};
use crate::world::combat::AgentDied;
use crate::world::*;
use vox_core::agent::Agent;
use vox_core::body::Player as PlayerSize;
use vox_core::combat::ability::{self, Shape};
use vox_core::combat::{Hit, Shot, ShotSpawn, Who};
use vox_core::entity::EntityId;
use vox_core::quest::QuestEvent;
use vox_core::wire::{CombatEvent, ShotState, TelegraphShape};
use vox_format::level::AgentFiles;

const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": {}, "blocks": {},
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
/// Swings at the nearest player in reach.
const MELEE: &str = r#"{"brain":"melee","version":1,"root":{"ability":"cleave"}}"#;
const IDLE: &str = r#"{"brain":"idle","version":1,"root":{"wait":1}}"#;
const DEFS: &str = r#"{"version":1,"agents":[
  {"id":"beast","name":"Beast","look":"none","profile":"walker","brain":"melee","speed":1.5,
   "combat":{"hp":10,"abilities":["cleave"]}},
  {"id":"dummy","name":"Dummy","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":10}},
  {"id":"talker","name":"Talker","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "dialogue":"chat","combat":{"hp":10}},
  {"id":"crypt_lord","name":"Lord","look":"none","profile":"walker","brain":"idle","speed":1.5,
   "combat":{"hp":10}}]}"#;

/// A one-line dialogue, for the def that can both talk and fight.
const CHAT: &str = r#"{"dialogue":"chat","version":1,"start":["n"],"nodes":{"n":{"line":"hi"}}}"#;

fn files() -> AgentFiles {
    let mut s = std::collections::BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.to_string());
    s.insert("agents/brains/melee.json".to_string(), MELEE.to_string());
    s.insert("agents/brains/idle.json".to_string(), IDLE.to_string());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    s.insert("agents/dialogue/chat.json".to_string(), CHAT.to_string());
    AgentFiles::from_sources(s).expect("the agent files parse")
}

/// Where agents stand, and the player's usual place: 6 blocks (1.5 m) south of the agent, facing it.
const HOME: [f32; 3] = [0.5, 1.0, 0.5];
const NEAR: [f32; 3] = [0.5, 1.0, 6.5];
/// The agent's chest, where a player aims.
const CHEST: [f32; 3] = [0.5, 4.0, 0.5];

/// A stone floor and one agent of `def` at `HOME` in a world with damage `damage`; `rate` is the
/// edit rate (a burst of that many messages).
fn arena(name: &str, damage: bool, def: &str, rate: f32) -> (WorldState, EntityId) {
    let dir = std::env::temp_dir().join(format!("vox-combat-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&db);
    let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "combat".into();
    c.edit_rate = rate;
    let mut s = WorldState::open(c).unwrap();
    if damage {
        s.seq += 1;
        let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
        s.entities.put(s.seq, 0, "unit".into(), None, None, settings).expect("settings");
        s.refresh_from_entities();
    }
    s.agents = AgentWorld::new(files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    for x in -20..20 {
        for z in -20..20 {
            s.world.set([x, 0, z], 2);
        }
    }
    s.seq += 1;
    let agent = Component::Agent(Agent { def: def.into(), home: HOME, leash_m: 2.0, params: "{}".into() });
    let id = s.entities.put(s.seq, 0, "unit".into(), None, None, agent).expect("agent");
    (s, id)
}

/// Joins `conn` at `at`. The receiver must live as long as the test.
fn join(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(conn + 100), Some(at), None);
    rx
}

/// Every combat event queued for the receiver, in order.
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

/// Runs the agents' tick `n` times (a tenth of a second each).
fn tick(s: &mut WorldState, n: u32) {
    for _ in 0..n {
        s.agent_step();
        s.fast_step(0.1);
    }
}

fn use_ability(s: &mut WorldState, conn: u64, id: &str, aim: [f32; 3], seq: u16, now: f64) {
    s.message_at(conn, ToServer::Ability { id: id.into(), aim, target: None, seq }, now);
}

/// The agent's hp, read from the agents without touching its state.
fn agent_hp(s: &WorldState, id: EntityId) -> u8 {
    s.agents.agents.hp_of(id).expect("a live agent")
}

fn player_hp(s: &WorldState, conn: u64) -> u8 {
    s.players[&conn].health.as_ref().expect("health").hp()
}

fn hits(ev: &[CombatEvent]) -> Vec<(Who, Who, u8)> {
    ev.iter()
        .filter_map(|e| match e {
            CombatEvent::Hit { from, to, amount, .. } => Some((*from, *to, *amount)),
            _ => None,
        })
        .collect()
}

fn refused(ev: &[CombatEvent]) -> Vec<(u16, u8)> {
    ev.iter()
        .filter_map(|e| match e {
            CombatEvent::Refused { seq, why } => Some((*seq, *why)),
            _ => None,
        })
        .collect()
}

#[test]
fn ability_cleave_hurts_an_agent_in_the_arc() {
    let (mut s, id) = arena("arc", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    assert_eq!(agent_hp(&s, id), 10);
    use_ability(&mut s, 1, "cleave", CHEST, 7, 1.0);
    let pid = s.players[&1].id;
    let ev = events(&mut rx);
    let got = hits(&ev);
    assert_eq!(got.len(), 1, "one hit: {ev:?}");
    let (from, to, amount) = got[0];
    assert_eq!((from, to), (Who::Player(pid), Who::Agent(id.0)));
    assert!((3..=4).contains(&amount), "cleave does 3 to 4 half-hearts, did {amount}");
    assert_eq!(agent_hp(&s, id), 10 - amount);
    assert!(ev.contains(&CombatEvent::AgentHp { id: id.0, hp: 10 - amount, max: 10 }));
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::Started { who, .. } if *who == Who::Player(pid))));
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::Cooldown { id, secs_x10: 8 } if id == "cleave")), "{ev:?}");
    assert!(refused(&ev).is_empty());
}

#[test]
fn ability_cleave_outside_the_arc_or_reach_does_nothing() {
    let (mut s, id) = arena("miss", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    // aimed the other way: the agent is behind the player
    use_ability(&mut s, 1, "cleave", [0.5, 4.0, 12.5], 1, 1.0);
    assert!(hits(&events(&mut rx)).is_empty());
    assert_eq!(agent_hp(&s, id), 10);
    // facing it, but 18 blocks (4.5 m) away: past the 2.5 m reach
    tick(&mut s, 10);
    s.players.get_mut(&1).unwrap().at = Some([0.5, 1.0, 18.5]);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty(), "{ev:?}");
    assert_eq!(agent_hp(&s, id), 10);
}

#[test]
fn ability_on_cooldown_is_refused_with_1_and_does_no_damage() {
    let (mut s, id) = arena("cd", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "cleave", CHEST, 1, 1.0);
    let after_first = agent_hp(&s, id);
    assert!(after_first < 10);
    // at once, the swing is still on: busy
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "cleave", CHEST, 3, 1.0);
    assert_eq!(refused(&events(&mut rx)), [(3, 3)]);
    // 0.7 s on: the swing (0.6 s) is over, the cooldown (0.8 s) is not
    tick(&mut s, 7);
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    let ev = events(&mut rx);
    assert_eq!(refused(&ev), [(2, 1)], "{ev:?}");
    assert_eq!(agent_hp(&s, id), after_first);
}

#[test]
fn ability_cast_exactly_one_cooldown_later_is_not_refused() {
    // the cooldown is an f32 widened to f64 and the clock is tick * 0.1: 8 ticks must be enough
    let (mut s, _id) = arena("cd-exact", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    for round in 0..6_u16 {
        let _ = events(&mut rx);
        use_ability(&mut s, 1, "cleave", CHEST, round + 1, 1.0);
        let ev = events(&mut rx);
        assert!(refused(&ev).is_empty(), "round {round}: {ev:?}");
        tick(&mut s, 7);
        // refill, so only the cooldown and the swing are in question
        let pid = s.players[&1].id;
        let pc = s.agents.combat.players.get_mut(&pid).expect("their entry");
        pc.stamina.cur = pc.stamina.max;
        let _ = events(&mut rx);
        use_ability(&mut s, 1, "cleave", CHEST, 100 + round, 2.0);
        assert_eq!(refused(&events(&mut rx)), [(100 + round, 1)], "a tick early, round {round}");
        tick(&mut s, 1);
    }
}

#[test]
fn ability_a_wind_up_resolves_on_the_tick_it_announced_before_the_next_cast() {
    // power_shot: cast 0.6 s, recover 0. Its swing and its wind-up end together, so the wind-up
    // must resolve with the swing's slack, or `shoot` could start a tick before it launched
    let (mut s, _id) = arena("windup-slack", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "power_shot", CHEST, 1, 1.0);
    let ev = events(&mut rx);
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::Started { cast_x10: 6, .. })), "{ev:?}");
    assert_eq!(s.agents.combat.pending.len(), 1);
    tick(&mut s, 5);
    assert_eq!(s.agents.combat.pending.len(), 1, "still winding up at 0.5 s");
    tick(&mut s, 1);
    assert!(s.agents.combat.pending.is_empty(), "resolved on the sixth tick, as announced");
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "shoot", CHEST, 2, 2.0);
    assert!(refused(&events(&mut rx)).is_empty(), "the swing is over when the wind-up is");
}

#[test]
fn ability_without_stamina_is_refused_with_2() {
    let (mut s, id) = arena("stamina", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "cleave", CHEST, 1, 1.0);
    let pid = s.players[&1].id;
    s.agents.combat.players.get_mut(&pid).expect("their entry").stamina.cur = 0.0;
    tick(&mut s, 10);
    let hp = agent_hp(&s, id);
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    assert_eq!(refused(&events(&mut rx)), [(2, 2)]);
    assert_eq!(agent_hp(&s, id), hp);
}

#[test]
fn ability_does_nothing_where_damage_is_off() {
    let (mut s, id) = arena("off", false, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "cleave", CHEST, 4, 1.0);
    let ev = events(&mut rx);
    assert_eq!(refused(&ev), [(4, 6)], "{ev:?}");
    assert!(hits(&ev).is_empty());
    assert_eq!(agent_hp(&s, id), 10);
}

#[test]
fn ability_unknown_or_malformed_is_refused_with_0() {
    let (mut s, _) = arena("unknown", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    use_ability(&mut s, 1, "no_such_move", CHEST, 1, 1.0);
    use_ability(&mut s, 1, "cleave", [f32::NAN, 0.0, 0.0], 2, 1.0);
    assert_eq!(refused(&events(&mut rx)), [(1, 0), (2, 0)]);
}

#[test]
fn ability_never_hurts_another_player() {
    let (mut s, _id) = arena("pvp", true, "dummy", 20.0);
    let mut a = join(&mut s, 1, NEAR);
    let mut b = join(&mut s, 2, [0.5, 1.0, 9.5]);
    let before = (player_hp(&s, 1), player_hp(&s, 2));
    // player 2 stands 3 blocks in front of player 1, well inside the arc, and so does the agent beyond
    use_ability(&mut s, 1, "cleave", [0.5, 4.0, 9.5], 1, 1.0);
    tick(&mut s, 10);
    use_ability(&mut s, 1, "slam", [0.5, 4.0, 9.5], 2, 5.0);
    tick(&mut s, 10);
    assert_eq!((player_hp(&s, 1), player_hp(&s, 2)), before);
    for ev in [events(&mut a), events(&mut b)] {
        assert!(!ev.iter().any(|e| matches!(e, CombatEvent::Hit { to: Who::Player(_), .. })), "{ev:?}");
    }
}

#[test]
fn combat_an_agents_melee_lowers_a_players_hp_through_hurt() {
    let (mut s, _id) = arena("melee", true, "beast", 20.0);
    let mut rx = join(&mut s, 1, [0.5, 1.0, 3.5]);
    assert_eq!(player_hp(&s, 1), 20);
    tick(&mut s, 5);
    let lost = 20 - player_hp(&s, 1);
    assert!((3..=4).contains(&lost), "one cleave of 3 to 4 half-hearts, lost {lost}");
    let ev = events(&mut rx);
    let pid = s.players[&1].id;
    assert!(hits(&ev).iter().any(|(from, to, _)| matches!(from, Who::Agent(_)) && *to == Who::Player(pid)), "{ev:?}");
}

#[test]
fn combat_a_lethal_agent_blow_runs_the_death_path() {
    let (mut s, _id) = arena("lethal", true, "beast", 20.0);
    let mut rx = join(&mut s, 1, [0.5, 1.0, 3.5]);
    s.players.get_mut(&1).unwrap().health.as_mut().unwrap().hurt(18, 0.0);
    assert_eq!(player_hp(&s, 1), 2);
    let spawn = s.spawn;
    tick(&mut s, 5);
    // no Limbo here: they are put back at the spawn at full health (health.md d.3)
    let mut corrected = false;
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && matches!(wire::decode(&b), Ok(ToClient::Correct { at }) if at == spawn)
        {
            corrected = true;
        }
    }
    assert!(corrected, "the player was not sent back to the spawn");
    assert_eq!(player_hp(&s, 1), vox_core::health::MAX_HP);
}

#[test]
fn combat_a_burst_of_abilities_is_rate_limited() {
    // two uses of burst and no refill
    let (mut s, _id) = arena("rate", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    s.players.get_mut(&1).unwrap().bucket = vox_core::world::Bucket::new(0.0, 2.0);
    tick(&mut s, 2);
    let mut started = 0;
    let mut limited = Vec::new();
    for seq in 0..5u16 {
        // each use a second after the last, so a swing, a cooldown or stamina never stops it
        tick(&mut s, 10);
        use_ability(&mut s, 1, "cleave", CHEST, seq, 1.0 + f64::from(seq));
        let ev = events(&mut rx);
        started += ev.iter().filter(|e| matches!(e, CombatEvent::Started { .. })).count();
        limited.extend(refused(&ev));
    }
    assert_eq!(started, 2);
    assert_eq!(limited, [(2, 3), (3, 3), (4, 3)]);
}

#[test]
fn combat_a_wall_blocks_an_arc_hit() {
    let (mut s, id) = arena("wall", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    for x in -6..=6 {
        for y in 1..=10 {
            s.world.set([x, y, 3], 2);
        }
    }
    use_ability(&mut s, 1, "cleave", CHEST, 1, 1.0);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty(), "{ev:?}");
    assert_eq!(agent_hp(&s, id), 10);
    // the swing still happened
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::Started { .. })));
}

#[test]
fn ability_a_wind_up_is_telegraphed_to_others_and_lands_later() {
    let (mut s, id) = arena("windup", true, "dummy", 20.0);
    let mut a = join(&mut s, 1, NEAR);
    let mut b = join(&mut s, 2, [4.5, 1.0, 6.5]);
    tick(&mut s, 2);
    // slam: a 0.4 s wind-up, a circle of 3 m (12 blocks, 48 quarter blocks) round the caster's feet
    use_ability(&mut s, 1, "slam", CHEST, 1, 1.0);
    let (ea, eb) = (events(&mut a), events(&mut b));
    assert!(hits(&ea).is_empty(), "nothing lands before the wind-up ends");
    assert!(ea.iter().any(|e| matches!(e, CombatEvent::Started { cast_x10: 4, .. })));
    assert!(!ea.iter().any(|e| matches!(e, CombatEvent::Telegraph { .. })), "the caster draws their own wind-up: {ea:?}");
    let tele: Vec<_> = eb.iter().filter(|e| matches!(e, CombatEvent::Telegraph { .. })).collect();
    assert_eq!(tele.len(), 1, "{eb:?}");
    assert!(matches!(tele[0], CombatEvent::Telegraph { shape: TelegraphShape::Circle { r_x4: 48 }, at: [8, 16, 104], secs_x10: 4, .. }), "{:?}", tele[0]);
    assert_eq!(agent_hp(&s, id), 10);
    tick(&mut s, 5);
    let ea = events(&mut a);
    assert_eq!(hits(&ea).len(), 1, "{ea:?}");
    assert!(agent_hp(&s, id) < 10);
}

#[test]
fn ability_shoot_launches_a_shot_the_server_owns() {
    let (mut s, _id) = arena("shot", true, "dummy", 20.0);
    let _rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "shoot", CHEST, 1, 1.0);
    let pid = s.players[&1].id;
    assert_eq!(s.agents.combat.shots.len(), 1);
    assert_eq!(s.agents.combat.shots[0].owner, Who::Player(pid));
}

#[test]
fn ability_a_leaving_player_is_forgotten() {
    let (mut s, _id) = arena("forget", true, "dummy", 20.0);
    let _rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "slam", CHEST, 1, 1.0);
    let pid = s.players[&1].id;
    assert!(s.agents.combat.players.contains_key(&pid));
    s.leave(1);
    assert!(s.agents.combat.players.is_empty());
    assert!(s.agents.combat.pending.is_empty());
}

#[test]
fn ability_the_clock_runs_in_a_world_with_no_agents() {
    let (mut s, id) = arena("no-agents", true, "dummy", 20.0);
    // the arena's one agent is taken away again (the settings entity stays): this world has none to step
    s.entities.map.remove(&id);
    let mut rx = join(&mut s, 1, NEAR);
    use_ability(&mut s, 1, "slam", CHEST, 1, 1.0);
    let pid = s.players[&1].id;
    assert_eq!(s.agents.combat.pending.len(), 1, "the wind-up waits");
    // a wind-up of 0.4 s, a swing of 1.2 s and a cooldown of 10 s
    tick(&mut s, 5);
    assert!(s.agents.combat.pending.is_empty(), "the wind-up ended");
    tick(&mut s, 100);
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    let ev = events(&mut rx);
    assert!(refused(&ev).is_empty(), "{ev:?}");
    assert!(ev.iter().any(|e| matches!(e, CombatEvent::Started { who, .. } if *who == Who::Player(pid))));
}

#[test]
fn combat_agent_attacks_are_dropped_where_damage_is_off() {
    let (mut s, _id) = arena("off-attacks", false, "beast", 20.0);
    let mut rx = join(&mut s, 1, [0.5, 1.0, 3.5]);
    tick(&mut s, 5);
    assert!(events(&mut rx).is_empty(), "no Started or Telegraph for a blow that cannot land");
}

#[test]
fn combat_wind_ups_already_due_are_dropped_when_damage_goes_off() {
    let (mut s, id) = arena("off-windup", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "slam", CHEST, 1, 1.0);
    assert_eq!(s.agents.combat.pending.len(), 1, "the wind-up waits");
    let _ = events(&mut rx);
    // damage goes off while the blow is wound up
    s.applied = serde_json::json!({});
    tick(&mut s, 5);
    assert!(s.agents.combat.pending.is_empty(), "the wind-up ended");
    assert!(hits(&events(&mut rx)).is_empty());
    assert_eq!(agent_hp(&s, id), 10);
}

// Shots (B13): `shot_*`. A shot lives in `CombatWorld::shots` and flies a tenth of a second a tick.

/// The shooter's place for the far tests: 80 blocks (20 m) from the agent at `HOME`.
const FAR: [f32; 3] = [0.5, 1.0, 80.5];

/// An arena with floor all the way to `FAR`, and the shooter (connection 1) standing on it.
fn far_arena(name: &str) -> (WorldState, EntityId, mpsc::Receiver<Message>) {
    let (mut s, id) = arena(name, true, "dummy", 20.0);
    for x in -8..=8 {
        for z in 20..=90 {
            s.world.set([x, 0, z], 2);
        }
    }
    let rx = join(&mut s, 1, FAR);
    tick(&mut s, 2);
    (s, id, rx)
}

fn eye_of(s: &WorldState, feet: [f32; 3]) -> [f32; 3] {
    [feet[0], feet[1] + PlayerSize::at(s.cfg.scale()).eyes, feet[2]]
}

/// The aim point that sends a shot of `ability` from `eye` through `target` along its flatter
/// ballistic arc, so a test does not depend on a guessed drop.
fn lob(s: &WorldState, ability: &str, eye: [f32; 3], target: [f32; 3]) -> [f32; 3] {
    let Shape::Projectile { speed_mps, gravity_mps2, .. } = ability::builtin().get(ability).expect("known").shape else {
        panic!("{ability} is not a projectile");
    };
    let block_m = s.cfg.scale().block_m();
    let (v, g) = (speed_mps / block_m, gravity_mps2 / block_m);
    let (dx, dz, y) = (target[0] - eye[0], target[2] - eye[2], target[1] - eye[1]);
    let x = dx.hypot(dz);
    let disc = v.powi(4) - g * (g * x * x + 2.0 * y * v * v);
    let tan = (v * v - disc.sqrt()) / (g * x);
    let h = 10.0 / (1.0 + tan * tan).sqrt();
    [eye[0] + dx / x * h, eye[1] + tan * h, eye[2] + dz / x * h]
}

/// Every `ToClient::Shots` list queued for the receiver, in order.
fn shot_lists(rx: &mut mpsc::Receiver<Message>) -> Vec<Vec<ShotState>> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Shots(v)) = wire::decode(&b)
        {
            out.push(v);
        }
    }
    out
}

/// What each `ShotGone` of `ev` says about a hit.
fn gone(ev: &[CombatEvent]) -> Vec<bool> {
    ev.iter()
        .filter_map(|e| match e {
            CombatEvent::ShotGone { hit, .. } => Some(*hit),
            _ => None,
        })
        .collect()
}

/// A shot that stays in the air for the next tick: no speed, no gravity.
fn hanging(id: u32, owner: Who, pos: [f32; 3]) -> Shot {
    Shot::spawn(id, owner, &ShotSpawn { from: pos, vel: [0.0; 3], radius: 0.1, range: 100.0, gravity: 0.0, ability: "shoot".into() })
}

#[test]
fn shot_hits_an_agent_20_m_away_after_its_travel_time() {
    let (mut s, id, mut rx) = far_arena("shot-far");
    let aim = lob(&s, "shoot", eye_of(&s, FAR), CHEST);
    use_ability(&mut s, 1, "shoot", aim, 1, 1.0);
    assert_eq!(s.agents.combat.shots.len(), 1);
    let _ = events(&mut rx);
    // 80 blocks at 28 m/s (112 blocks a second); the agent's box and the shot's radius start about
    // 2.3 blocks short of its middle, so the shot reaches it at about 0.7 s: not in 6 ticks, in 8
    tick(&mut s, 6);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty() && gone(&ev).is_empty(), "{ev:?}");
    assert_eq!(agent_hp(&s, id), 10);
    assert_eq!(s.agents.combat.shots.len(), 1);
    tick(&mut s, 2);
    let ev = events(&mut rx);
    let got = hits(&ev);
    assert_eq!(got.len(), 1, "{ev:?}");
    assert_eq!((got[0].0, got[0].1), (Who::Player(s.players[&1].id), Who::Agent(id.0)));
    assert!((2..=3).contains(&got[0].2), "a shot does 2 to 3, did {}", got[0].2);
    assert_eq!(agent_hp(&s, id), 10 - got[0].2);
    assert_eq!(gone(&ev), [true], "{ev:?}");
    assert!(s.agents.combat.shots.is_empty(), "a spent shot is taken out");
}

#[test]
fn shot_arcs_over_a_wall_at_the_right_angle_and_not_a_low_one() {
    let (mut s, id, mut rx) = far_arena("shot-wall");
    // a wall of 5 blocks (1.25 m) half way: the shooter's eye is above it, but a shot aimed straight
    // at the agent's chest drops into it, and the ballistic aim clears it
    for x in -6..=6 {
        for y in 1..=5 {
            s.world.set([x, y, 40], 2);
        }
    }
    let eye = eye_of(&s, FAR);
    use_ability(&mut s, 1, "shoot", CHEST, 1, 1.0);
    tick(&mut s, 10);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty(), "{ev:?}");
    assert_eq!(gone(&ev), [true], "a shot that meets a block ends with a hit: {ev:?}");
    assert_eq!(agent_hp(&s, id), 10);
    assert!(s.agents.combat.shots.is_empty());
    // the cooldown (0.2 s) and swing (0.35 s) are over
    let aim = lob(&s, "shoot", eye, CHEST);
    use_ability(&mut s, 1, "shoot", aim, 2, 3.0);
    tick(&mut s, 10);
    let ev = events(&mut rx);
    assert_eq!(hits(&ev).len(), 1, "{ev:?}");
    assert!(agent_hp(&s, id) < 10);
}

/// A colliding prop (one cell, two high) placed on the block column (0, 30) of a world whose
/// agents have all gone, as an edit places it. Returns the cells it covers.
fn prop_in_the_way(s: &mut WorldState, tag: &str) -> Vec<[i32; 3]> {
    use vox_core::entity::{PROP_UNITS_PER_BLOCK, Prop};
    let (folder, hash) = super::script_index::one_prop_pack(tag);
    s.props = crate::props::PropLibrary::load(std::path::Path::new("/no/such/props"));
    s.props.add_pack("cave-stone", &folder);
    let at = [0, 0, 30 * PROP_UNITS_PER_BLOCK];
    let prop = Prop { prop: hash, at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None };
    s.seq += 1;
    let comp = Component::Prop(prop.clone());
    let id = s.entities.put(s.seq, 0, "unit".into(), None, None, comp.clone()).expect("prop");
    s.props.index_change(id, None, Some(&comp));
    let _ = std::fs::remove_dir_all(folder);
    s.props.colliding_cells(&prop)
}

#[test]
fn shot_is_stopped_by_a_colliding_prop_in_a_world_with_no_agents() {
    let (mut s, id, mut rx) = far_arena("shot-prop");
    // no agents: the agent step returns early, after it has followed the props
    s.entities.remove(s.seq + 1, 0, "unit".into(), None, id).expect("the agent was placed");
    tick(&mut s, 2);
    assert_eq!(s.agents.agents.len(), 0);
    let cells = prop_in_the_way(&mut s, "shot-prop");
    assert!(!cells.is_empty(), "the prop covers cells");
    assert!(!s.agents.prop_at(cells[0]), "nothing has followed the prop yet");
    tick(&mut s, 1);
    assert!(cells.iter().all(|c| s.agents.prop_at(*c)), "the occupancy follows the props with no agents");
    // from beyond the prop along the row of its highest cell (above the stone floor, so only the
    // prop is in the way), straight at it, at 112 blocks a second
    let [x, y, z] = *cells.iter().max_by_key(|c| c[1]).expect("a cell");
    assert!(y > 0, "the prop stands above the floor: {cells:?}");
    let owner = Who::Player(s.players[&1].id);
    let from = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 25.5];
    s.agents.combat.shots.push(Shot::spawn(99, owner, &ShotSpawn { from, vel: [0.0, 0.0, -112.0], radius: 0.1, range: 200.0, gravity: 0.0, ability: "shoot".into() }));
    let _ = events(&mut rx);
    tick(&mut s, 3);
    let ev = events(&mut rx);
    assert_eq!(gone(&ev), [true], "a shot that meets a prop ends with a hit: {ev:?}");
    // it ends at the prop (positions are in 1/16 block), not further along its row
    let at = ev.iter().find_map(|e| if let CombatEvent::ShotGone { at, .. } = e { Some(*at) } else { None }).expect("a ShotGone");
    assert!((at[2] as f32 / 16.0 - z as f32).abs() <= 2.0, "it ended at the prop (z {z}): {at:?}");
    assert!(s.agents.combat.shots.is_empty());
}

#[test]
fn shot_in_flight_does_no_harm_when_damage_goes_off() {
    let (mut s, id, mut rx) = far_arena("shot-off");
    let aim = lob(&s, "shoot", eye_of(&s, FAR), CHEST);
    use_ability(&mut s, 1, "shoot", aim, 1, 1.0);
    assert_eq!(s.agents.combat.shots.len(), 1);
    s.applied = serde_json::json!({});
    let _ = events(&mut rx);
    tick(&mut s, 10);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty(), "{ev:?}");
    assert_eq!(agent_hp(&s, id), 10);
    assert!(s.agents.combat.shots.is_empty(), "the shot still ends");
}

#[test]
fn shot_does_not_hit_its_owner() {
    let (mut s, id) = arena("shot-owner", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let before = player_hp(&s, 1);
    use_ability(&mut s, 1, "shoot", CHEST, 1, 1.0);
    tick(&mut s, 5);
    let ev = events(&mut rx);
    assert!(!ev.iter().any(|e| matches!(e, CombatEvent::Hit { to: Who::Player(_), .. })), "{ev:?}");
    assert_eq!(player_hp(&s, 1), before);
    // it left the owner's box and went on to the agent
    assert_eq!(hits(&ev).len(), 1, "{ev:?}");
    assert!(agent_hp(&s, id) < 10);
}

#[test]
fn shot_caps_per_owner_and_per_world_refuse_a_launch_with_3() {
    let (mut s, _id) = arena("shot-caps", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let pid = s.players[&1].id;
    for i in 0..4 {
        s.agents.combat.shots.push(hanging(1 + i, Who::Player(pid), [0.5, 30.0, 6.5]));
    }
    use_ability(&mut s, 1, "shoot", CHEST, 7, 1.0);
    let ev = events(&mut rx);
    assert_eq!(refused(&ev), [(7, 3)], "{ev:?}");
    assert!(!ev.iter().any(|e| matches!(e, CombatEvent::Cooldown { .. } | CombatEvent::Started { .. })), "a refused launch costs nothing: {ev:?}");
    assert_eq!(s.agents.combat.shots.len(), 4);
    // another owner's room is not used up by this one's shots
    s.agents.combat.shots.clear();
    for i in 0..128 {
        s.agents.combat.shots.push(hanging(1 + i, Who::Agent(1_000 + i), [0.5, 30.0, 6.5]));
    }
    use_ability(&mut s, 1, "shoot", CHEST, 8, 2.0);
    assert_eq!(refused(&events(&mut rx)), [(8, 3)]);
    assert_eq!(s.agents.combat.shots.len(), 128);
    // one fewer and it goes
    s.agents.combat.shots.pop();
    use_ability(&mut s, 1, "shoot", CHEST, 9, 3.0);
    let ev = events(&mut rx);
    assert!(refused(&ev).is_empty(), "{ev:?}");
    assert_eq!(s.agents.combat.shots.len(), 128);
}

#[test]
fn shot_expires_at_its_range_and_gives_its_room_back() {
    let (mut s, _id) = arena("shot-expire", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    // up and away from the agent: 40 m of range is 1.4 s at 28 m/s, and the ground is far below
    let aim = [0.5, 30.0, 30.0];
    for round in 0..5u16 {
        use_ability(&mut s, 1, "shoot", aim, round, 1.0 + f64::from(round) * 3.0);
        let ev = events(&mut rx);
        assert!(refused(&ev).is_empty(), "round {round}: {ev:?}");
        tick(&mut s, 20);
        let ev = events(&mut rx);
        assert_eq!(gone(&ev), [false], "round {round}: {ev:?}");
        assert!(s.agents.combat.shots.is_empty());
    }
}

#[test]
fn shot_in_flight_still_lands_when_its_shooter_disconnects() {
    let (mut s, id, rx) = far_arena("shot-leave");
    let aim = lob(&s, "shoot", eye_of(&s, FAR), CHEST);
    use_ability(&mut s, 1, "shoot", aim, 1, 1.0);
    drop(rx);
    s.leave(1);
    assert_eq!(s.agents.combat.shots.len(), 1, "the shot flies on");
    tick(&mut s, 8);
    assert!(s.agents.combat.shots.is_empty());
    assert!(agent_hp(&s, id) < 10);
}

#[test]
fn shot_message_goes_to_a_nearby_player_and_not_to_one_200_m_away() {
    let (mut s, _id) = arena("shot-send", true, "dummy", 20.0);
    let mut shooter = join(&mut s, 1, NEAR);
    let mut near = join(&mut s, 2, [8.5, 1.0, 6.5]);
    let mut far = join(&mut s, 3, [0.5, 1.0, 800.5]);
    tick(&mut s, 2);
    for rx in [&mut shooter, &mut near, &mut far] {
        let _ = shot_lists(rx);
    }
    use_ability(&mut s, 1, "shoot", [0.5, 30.0, 30.0], 1, 1.0);
    tick(&mut s, 1);
    let id = s.agents.combat.shots[0].id;
    for (name, rx) in [("shooter", &mut shooter), ("near", &mut near)] {
        let lists = shot_lists(rx);
        assert_eq!(lists.len(), 1, "{name}: once per tick");
        assert_eq!(lists[0].len(), 1);
        assert_eq!(lists[0][0].id, id);
        assert_eq!(lists[0][0].ability_kind, 0, "shoot is an arrow");
        assert!(lists[0][0].vel[2] > 0, "it flies toward +z: {:?}", lists[0][0]);
    }
    assert!(shot_lists(&mut far).is_empty(), "200 m away is told nothing");
}

#[test]
fn shot_list_sent_is_nearest_first_and_at_most_64() {
    let (mut s, _id) = arena("shot-list", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let _ = shot_lists(&mut rx);
    // 100 shots every 6 blocks out to 600 blocks (150 m) away, 29 blocks up, the farther ones launched first
    for i in (0..100u32).rev() {
        s.agents.combat.shots.push(hanging(1 + i, Who::Agent(1_000 + i), [0.5, 30.0, 6.5 + 6.0 * i as f32]));
    }
    tick(&mut s, 1);
    let lists = shot_lists(&mut rx);
    assert_eq!(lists.len(), 1);
    // only those within 64 m (256 blocks) of the player: i = 0..=42 (6i blocks along, 29 up)
    let ids: Vec<u32> = lists[0].iter().map(|l| l.id).collect();
    assert_eq!(ids, (1..=43).collect::<Vec<u32>>());
    // all 100 in range are cut at 64, the nearest kept
    let (mut s, _id) = arena("shot-list-2", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let _ = shot_lists(&mut rx);
    for i in (0..100u32).rev() {
        s.agents.combat.shots.push(hanging(1 + i, Who::Agent(1_000 + i), [0.5, 30.0, 6.5 + 2.0 * i as f32]));
    }
    tick(&mut s, 1);
    let ids: Vec<u32> = shot_lists(&mut rx)[0].iter().map(|l| l.id).collect();
    assert_eq!(ids, (1..=64).collect::<Vec<u32>>());
}

/// A hit of `amount` on the agent from `from`, through the one path every hit takes.
fn strike(s: &mut WorldState, from: Who, id: EntityId, amount: u8) {
    s.apply_hit(from, &Hit { who: Who::Agent(id.0), amount, knock: [0.0; 3], slow: None }, HOME);
}

/// Joins `conn` as a guest: no account.
fn join_guest(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("G{conn}"), vec![], None, Some(at), None);
    s.players.get_mut(&conn).unwrap().at = Some(at);
    rx
}

/// The account `join` gives `conn`.
fn account(conn: u64) -> u64 {
    conn + 100
}

#[test]
fn death_records_one_died_with_def_killer_and_nearby() {
    let (mut s, id) = arena("death-one", true, "crypt_lord", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, [0.5, 1.0, 10.5]);
    tick(&mut s, 2);
    let pid = s.players[&1].id;
    strike(&mut s, Who::Player(pid), id, 4);
    assert!(s.agents.combat.died_log.is_empty(), "alive: no death");
    strike(&mut s, Who::Player(pid), id, 6);
    let log = &s.agents.combat.died_log;
    assert_eq!(log, &[AgentDied { agent: id.0, def: "crypt_lord".into(), at: HOME, killer: Some(Who::Player(pid)), nearby_conns: vec![1, 2] }]);
}

#[test]
fn death_second_hit_on_the_down_agent_records_nothing_more() {
    let (mut s, id) = arena("death-twice", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let pid = s.players[&1].id;
    strike(&mut s, Who::Player(pid), id, 10);
    strike(&mut s, Who::Player(pid), id, 10);
    strike(&mut s, Who::Player(pid), id, 1);
    assert_eq!(s.agents.combat.died_log.len(), 1);
}

#[test]
fn death_the_last_hitter_is_the_killer() {
    let (mut s, id) = arena("death-last", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    let (p1, p2) = (s.players[&1].id, s.players[&2].id);
    strike(&mut s, Who::Player(p1), id, 5);
    strike(&mut s, Who::Player(p2), id, 5);
    assert_eq!(s.agents.combat.died_log[0].killer, Some(Who::Player(p2)));
}

#[test]
fn death_credits_the_killer_alone_or_with_their_party_here() {
    let (mut s, id) = arena("death-credit", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    let _c = join(&mut s, 3, NEAR);
    let _d = join(&mut s, 4, NEAR);
    tick(&mut s, 2);
    let died = |killer| AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer, nearby_conns: Vec::new() };
    let p = |conn: u64| Some(Who::Player(s.players[&conn].id));
    // no party: the killer alone
    assert_eq!(s.kill_credit(&died(p(2))), [account(2)]);
    // 1, 2 and 4 are in party 7, 3 in party 8; account 500 is in party 7 but is not in this world
    for c in [1, 2, 4] {
        s.party_of.insert(account(c), 7);
    }
    s.party_of.insert(account(3), 8);
    s.party_of.insert(500, 7);
    assert_eq!(s.kill_credit(&died(p(2))), [account(1), account(2), account(4)]);
    assert_eq!(s.kill_credit(&died(p(3))), [account(3)]);
    // and the real path records the death once
    let pid = s.players[&4].id;
    strike(&mut s, Who::Player(pid), id, 10);
    assert_eq!(s.agents.combat.died_log.len(), 1);
}

/// The directory lists an instance's own party first (game.rs, `rules`), and the world keeps the
/// first it sees for an account: a member of an older party too is still credited with their own.
#[test]
fn party_listed_first_counts_for_an_account_in_two() {
    let (mut s, id) = arena("death-two-parties", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    // 1 is in this instance's party with 2, and in an older one with 500, listed after
    s.set_parties(&[vec![account(1), account(2)], vec![account(1), 500]]);
    let died = |conn: u64| AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer: Some(Who::Player(s.players[&conn].id)), nearby_conns: Vec::new() };
    assert_eq!(s.kill_credit(&died(1)), [account(1), account(2)]);
    assert_eq!(s.kill_credit(&died(2)), [account(1), account(2)]);
}

/// The real path, from a blow to loot on the floor: `apply_hit`, `on_agent_died`, `drop_loot_for`.
#[test]
fn loot_a_boss_killed_by_a_hit_lays_its_drops() {
    let (mut s, id) = arena("loot-real", true, "crypt_lord", 20.0);
    let _a = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    assert_eq!(s.drops.len(), 0);
    let pid = s.players[&1].id;
    strike(&mut s, Who::Player(pid), id, 10);
    assert!(s.drops.len() > 0, "the dead boss's loot lies at its feet");
}

#[test]
fn death_a_guest_kill_credits_nobody() {
    let (mut s, id) = arena("death-guest", true, "dummy", 20.0);
    let _a = join_guest(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    s.party_of.insert(account(2), 7);
    let pid = s.players[&1].id;
    let died = AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer: Some(Who::Player(pid)), nearby_conns: Vec::new() };
    assert!(s.kill_credit(&died).is_empty());
}

#[test]
fn death_a_witness_is_never_credited_nor_counted_in_a_party() {
    let (mut s, id) = arena("death-witness", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    s.party_of.insert(account(1), 7);
    s.party_of.insert(account(2), 7);
    s.players.get_mut(&2).unwrap().witness = true;
    let (p1, p2) = (s.players[&1].id, s.players[&2].id);
    let died = |killer| AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer: Some(Who::Player(killer)), nearby_conns: Vec::new() };
    // the witness kills: nobody
    assert!(s.kill_credit(&died(p2)).is_empty());
    // a player kills: the witness in their party is left out
    assert_eq!(s.kill_credit(&died(p1)), [account(1)]);
    // and a witness is not in `nearby_conns`
    strike(&mut s, Who::Player(p1), id, 10);
    assert_eq!(s.agents.combat.died_log[0].nearby_conns, vec![1]);
}

#[test]
fn death_by_an_agent_or_with_no_killer_credits_nobody() {
    let (mut s, id) = arena("death-agent", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let died = |killer| AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer, nearby_conns: Vec::new() };
    assert!(s.kill_credit(&died(Some(Who::Agent(9)))).is_empty());
    assert!(s.kill_credit(&died(None)).is_empty());
    // a killer who has left the world is nobody either
    assert!(s.kill_credit(&died(Some(Who::Player(999)))).is_empty());
}

#[test]
fn death_an_open_talk_ends_when_its_agent_goes_down() {
    let (mut s, id) = arena("death-talk", true, "talker", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let pid = s.players[&1].id;
    s.talk_start(1, 1.0, id.0);
    assert!(s.agents.talks.contains_key(&pid), "the talk opened");
    while rx.try_recv().is_ok() {}
    strike(&mut s, Who::Player(pid), id, 10);
    s.talk_check();
    assert!(s.agents.talks.is_empty(), "the talk ended");
    let mut ended = false;
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        ended |= matches!(wire::decode(&b), Ok(ToClient::DialogueEnd { agent }) if agent == id.0);
    }
    assert!(ended, "the player is told the talk is over");
}

#[test]
fn death_far_players_are_not_nearby() {
    let (mut s, id) = arena("death-far", true, "dummy", 20.0);
    let _a = join(&mut s, 1, NEAR);
    let _b = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    // 100 blocks off; the near one is 6
    s.players.get_mut(&2).unwrap().at = Some([0.5, 1.0, 100.5]);
    let pid = s.players[&1].id;
    strike(&mut s, Who::Player(pid), id, 10);
    assert_eq!(s.agents.combat.died_log[0].nearby_conns, vec![1]);
}

/// A world where `account(1)` has taken the Crypt's Heart and is at its boss step.
fn quest_arena(name: &str) -> (WorldState, EntityId, mpsc::Receiver<Message>, mpsc::Receiver<crate::quests::QuestCall>) {
    let (mut s, id) = arena(name, true, "crypt_lord", 20.0);
    let (tx, calls) = mpsc::channel(QUESTS_QUEUED);
    s.agents.quests.attach(tx);
    let rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    s.quest_answer(Answer::Loaded { account: account(1), rows: Some(Vec::new()) });
    s.agents.quests.start(account(1), "crypt_heart");
    let at = [0.5, 3.0, 0.5];
    s.agents.quests.event(account(1), QuestEvent::Reached { world: "generated-ab12".into(), at });
    (s, id, rx, calls)
}

fn heart_step(s: &WorldState) -> Option<u8> {
    s.agents.quests.book(account(1)).and_then(|b| b.quests.get("crypt_heart")).map(|q| q.step)
}

#[test]
fn death_of_the_crypt_lord_advances_the_wardens_kill_step() {
    let (mut s, id, _rx, _calls) = quest_arena("death-quest");
    assert_eq!(heart_step(&s), Some(1), "at the boss step");
    let pid = s.players[&1].id;
    strike(&mut s, Who::Player(pid), id, 10);
    assert_eq!(heart_step(&s), Some(2), "the kill was counted");
}

#[test]
fn death_of_another_def_or_by_an_agent_leaves_the_kill_step() {
    let (mut s, id, _rx, _calls) = quest_arena("death-quest-other");
    let pid = s.players[&1].id;
    let died = |def: &str, killer| AgentDied { agent: id.0, def: def.into(), at: HOME, killer, nearby_conns: Vec::new() };
    s.on_agent_died(died("dummy", Some(Who::Player(pid))));
    s.on_agent_died(died("crypt_lord", Some(Who::Agent(9))));
    s.on_agent_died(died("crypt_lord", None));
    assert_eq!(heart_step(&s), Some(1));
    assert_eq!(s.agents.combat.died_log.len(), 3);
}

/// A player who dies in a wind-up and is back at the spawn before it is due does not strike from where
/// they fell; an agent's wind-up ends with it too (vox-1eg.21).
#[test]
fn combat_a_wind_up_dies_with_its_caster() {
    let (mut s, id) = arena("windup-death", true, "dummy", 20.0);
    assert!(s.cfg.limbo.is_none(), "they respawn here");
    let _rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    let me = Who::Player(s.players[&1].id);
    use_ability(&mut s, 1, "slam", CHEST, 1, 1.0);
    assert_eq!(s.agents.combat.pending.len(), 1, "a wind-up is under way");
    let full = agent_hp(&s, id);
    s.hurt_now(1, vox_core::health::MAX_HP);
    assert!(!s.players[&1].dead, "back at the spawn");
    assert!(s.agents.combat.pending.is_empty());
    tick(&mut s, 20);
    assert_eq!(agent_hp(&s, id), full, "no blow from where they fell");
    // and an agent's
    let _rx2 = join(&mut s, 2, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 2, "slam", CHEST, 1, 1.0);
    let mut theirs = s.agents.combat.pending.pop().expect("a wind-up");
    theirs.set_caster(Who::Agent(id.0));
    s.agents.combat.pending.push(theirs);
    s.on_agent_died(AgentDied { agent: id.0, def: "dummy".into(), at: HOME, killer: Some(me), nearby_conns: Vec::new() });
    assert!(s.agents.combat.pending.is_empty());
}
