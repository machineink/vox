//! Combat on the server (`world/combat.rs`): a player's `Ability` and an agent's attack are decided
//! by the server against its own positions. No socket: messages go through `message_at`, and the
//! agents' clock (one tick a tenth of a second) is stepped with `agent_step`.

use crate::agents::tick::AgentWorld;
use crate::world::*;
use vox_core::agent::Agent;
use vox_core::combat::Who;
use vox_core::entity::EntityId;
use vox_core::wire::{CombatEvent, TelegraphShape};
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
   "combat":{"hp":10}}]}"#;

fn files() -> AgentFiles {
    let mut s = std::collections::BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.to_string());
    s.insert("agents/brains/melee.json".to_string(), MELEE.to_string());
    s.insert("agents/brains/idle.json".to_string(), IDLE.to_string());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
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
    }
}

fn use_ability(s: &mut WorldState, conn: u64, id: &str, aim: [f32; 3], seq: u16, now: f64) {
    s.message_at(conn, ToServer::Ability { id: id.into(), aim, target: None, seq }, now);
}

/// The agent's hp, asked of the agents (a hit for nothing answers with it).
fn agent_hp(s: &mut WorldState, id: EntityId) -> u8 {
    let t = s.agents.clock_now();
    s.agents.agents.receive_hit(id, 0, Who::Player(0), t).expect("a live agent").hp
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
    assert_eq!(agent_hp(&mut s, id), 10);
    use_ability(&mut s, 1, "cleave", CHEST, 7, 1.0);
    let pid = s.players[&1].id;
    let ev = events(&mut rx);
    let got = hits(&ev);
    assert_eq!(got.len(), 1, "one hit: {ev:?}");
    let (from, to, amount) = got[0];
    assert_eq!((from, to), (Who::Player(pid), Who::Agent(id.0)));
    assert!((3..=4).contains(&amount), "cleave does 3 to 4 half-hearts, did {amount}");
    assert_eq!(agent_hp(&mut s, id), 10 - amount);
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
    assert_eq!(agent_hp(&mut s, id), 10);
    // facing it, but 18 blocks (4.5 m) away: past the 2.5 m reach
    tick(&mut s, 10);
    s.players.get_mut(&1).unwrap().at = Some([0.5, 1.0, 18.5]);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    let ev = events(&mut rx);
    assert!(hits(&ev).is_empty(), "{ev:?}");
    assert_eq!(agent_hp(&mut s, id), 10);
}

#[test]
fn ability_on_cooldown_is_refused_with_1_and_does_no_damage() {
    let (mut s, id) = arena("cd", true, "dummy", 20.0);
    let mut rx = join(&mut s, 1, NEAR);
    tick(&mut s, 2);
    use_ability(&mut s, 1, "cleave", CHEST, 1, 1.0);
    let after_first = agent_hp(&mut s, id);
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
    assert_eq!(agent_hp(&mut s, id), after_first);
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
    let hp = agent_hp(&mut s, id);
    let _ = events(&mut rx);
    use_ability(&mut s, 1, "cleave", CHEST, 2, 2.0);
    assert_eq!(refused(&events(&mut rx)), [(2, 2)]);
    assert_eq!(agent_hp(&mut s, id), hp);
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
    assert_eq!(agent_hp(&mut s, id), 10);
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
    assert_eq!(agent_hp(&mut s, id), 10);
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
    assert_eq!(agent_hp(&mut s, id), 10);
    tick(&mut s, 5);
    let ea = events(&mut a);
    assert_eq!(hits(&ea).len(), 1, "{ea:?}");
    assert!(agent_hp(&mut s, id) < 10);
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
