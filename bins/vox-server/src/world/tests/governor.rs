//! The tick governor (`world::governor`): five ticks over the budget shed the optional steps, one
//! slow tick does not, twenty quiet ticks bring them back, the budget setting is clamped to 10..=90,
//! and the switches and shedding skip water but never a circuit.

use crate::world::governor::{Change, ENTER_AFTER, Governor, LEAVE_AFTER, STEP_COUNT, Step, Stepper};
use crate::world::*;
use vox_core::state::Kind;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
const REACTIONS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/reactions.json"));
/// Three parts of the real circuits file: the real file names parts the base palette does not hold.
const CIRCUITS: &str = r#"{"version": 1, "conducts_tag": "conducts", "parts": [
        {"name": "generator", "kind": "generator"},
        {"name": "wire", "kind": "conductor"},
        {"name": "switch_lamp", "kind": "sink"}
    ]}"#;

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-governor-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the real blocks and three circuit parts, in dry air, fire off.
fn open(name: &str) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db(name), palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.circuits_json = Some(CIRCUITS.into());
    c.fire = false;
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    s
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A stone floor with a source of water on it, awake, and a generator, a wire and a lamp in a row
/// far from it. Returns the lamp.
fn scene(s: &mut WorldState) -> Cell {
    let stone = id(s, "stone");
    for x in -1..=8 {
        for z in -1..=8 {
            s.world.set([x, 0, z], stone);
        }
    }
    s.world.set([1, 1, 1], id(s, "water"));
    s.water.wake([1, 1, 1]);
    s.world.set([0, 0, 20], id(s, "generator"));
    s.world.set([1, 0, 20], id(s, "wire"));
    s.world.set([2, 0, 20], id(s, "switch_lamp"));
    [2, 0, 20]
}

/// How many cells of the floor's room hold flowing water (a level that is not a source).
fn flowing(s: &WorldState) -> usize {
    let mut n = 0;
    for x in 0..8 {
        for z in 0..8 {
            let b = s.world.get([x, 1, z]);
            if s.rules.water_level(b).is_some() && !s.rules.water_source(b) {
                n += 1;
            }
        }
    }
    n
}

fn shed(g: &mut Governor) {
    for _ in 0..ENTER_AFTER {
        g.observe(g.budget_ms + 1.0);
    }
    assert!(g.shedding());
}

#[test]
fn tick_governor_enters_after_five_over_budget_ticks() {
    let mut g = Governor::default();
    for _ in 0..ENTER_AFTER - 1 {
        assert_eq!(g.observe(80.0), Change::None);
        assert!(!g.shedding());
    }
    assert_eq!(g.observe(80.0), Change::Entered);
    assert!(g.shedding());
    assert_eq!(ENTER_AFTER, 5);
}

#[test]
fn tick_governor_ignores_a_single_slow_tick_and_a_broken_run() {
    let mut g = Governor::default();
    assert_eq!(g.observe(500.0), Change::None);
    for _ in 0..100 {
        g.observe(5.0);
    }
    assert!(!g.shedding());
    // four slow, one fine, four slow: never five in a row
    for _ in 0..10 {
        for _ in 0..4 {
            g.observe(80.0);
        }
        g.observe(10.0);
    }
    assert!(!g.shedding());
    // a tick exactly at the budget is not over it
    for _ in 0..20 {
        g.observe(g.budget_ms);
    }
    assert!(!g.shedding());
}

#[test]
fn tick_governor_leaves_after_twenty_quiet_ticks() {
    let mut g = Governor::default();
    shed(&mut g);
    let quiet = g.budget_ms * 0.5;
    for _ in 0..LEAVE_AFTER - 1 {
        assert_eq!(g.observe(quiet), Change::None);
    }
    assert!(g.shedding(), "nineteen quiet ticks are not enough");
    // a tick under the budget but not under 70 % of it is not quiet: the count starts again
    g.observe(g.budget_ms * 0.9);
    for _ in 0..LEAVE_AFTER - 1 {
        g.observe(quiet);
    }
    assert!(g.shedding());
    assert_eq!(g.observe(quiet), Change::Left);
    assert!(!g.shedding());
    assert_eq!(LEAVE_AFTER, 20);
}

#[test]
fn tick_governor_budget_setting_is_clamped_to_10_through_90() {
    let ms = |v: serde_json::Value| tick_budget_ms(&serde_json::json!({ "tick_budget_ms": v }));
    assert_eq!(ms(serde_json::json!(1)), 10.0);
    assert_eq!(ms(serde_json::json!(-5.0)), 10.0);
    assert_eq!(ms(serde_json::json!(40)), 40.0);
    assert_eq!(ms(serde_json::json!(1000)), 90.0);
    assert_eq!(ms(serde_json::json!("fast")), 60.0);
    assert_eq!(tick_budget_ms(&serde_json::json!({})), 60.0);
    let mut g = Governor::default();
    g.set_budget(f32::NAN);
    assert_eq!(g.budget_ms, 60.0);
    g.set_budget(3.0);
    assert_eq!(g.budget_ms, 10.0);
    g.set_budget(99.0);
    assert_eq!(g.budget_ms, 90.0);
}

#[test]
fn tick_governor_switches_default_on_and_only_false_turns_one_off() {
    let on = Switches { weather: true, light: true, water: true, fire: true };
    assert_eq!(sim_switches(&serde_json::json!({})), on);
    assert_eq!(sim_switches(&serde_json::json!({ "sim": { "water": "no", "fire": 0 } })), on);
    let off = sim_switches(&serde_json::json!({ "sim": { "weather": false, "light": false, "water": false, "fire": false } }));
    assert_eq!(off, Switches { weather: false, light: false, water: false, fire: false });
    assert!(sim_switches(&serde_json::json!({ "sim": { "light": false } })).water);
}

#[test]
fn tick_governor_stepper_charges_laps_to_their_steps() {
    let mut st = Stepper::new(Instant::now());
    std::thread::sleep(Duration::from_millis(5));
    st.lap(Step::Light);
    st.lap(Step::Rest);
    assert!(st.ms[Step::Light as usize] >= 4.0, "{:?}", st.ms);
    assert_eq!(st.ms.len(), STEP_COUNT);
    assert_eq!(st.ms[Step::Weather as usize], 0.0);
}

#[test]
fn tick_governor_switch_off_skips_water_but_a_circuit_still_ticks() {
    // control: with everything on, both run
    let mut s = open("sw_control");
    let lamp = scene(&mut s);
    s.sim_run(20);
    assert!(flowing(&s) > 0, "the water spreads when the switch is on");
    assert!(s.world.state(lamp, Kind::Charged) > 0);

    let mut s = open("sw_off");
    let lamp = scene(&mut s);
    s.applied = serde_json::json!({ "sim": { "water": false } });
    s.sim_run(20);
    assert_eq!(flowing(&s), 0, "water is off in the settings");
    assert!(s.world.state(lamp, Kind::Charged) > 0, "the circuit still ticks");
}

#[test]
fn tick_governor_switch_shedding_skips_water_but_a_circuit_still_ticks() {
    let mut s = open("shed");
    let lamp = scene(&mut s);
    shed(&mut s.governor);
    s.sim_run(20);
    assert_eq!(flowing(&s), 0, "water is shed");
    assert!(s.world.state(lamp, Kind::Charged) > 0, "the circuit still ticks while shedding");
    // quiet again: the water that waited runs
    for _ in 0..LEAVE_AFTER {
        s.governor.observe(1.0);
    }
    assert!(!s.governor.shedding());
    s.sim_run(40);
    assert!(flowing(&s) > 0, "the water spreads once the governor lets go");
}

/// A world with the real blocks and reaction rows, and fire on, in dry air.
fn open_fire(name: &str) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db(name), palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.reactions_json = Some(REACTIONS.into());
    c.fire = true;
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    s
}

/// A log with a fire block beside it, lit as a player's edit lights it. Returns the log's cell.
fn light_a_log(s: &mut WorldState) -> Cell {
    let (log, fire) = (id(s, "log"), id(s, "fire"));
    s.world.set([0, 10, 0], log);
    s.world.set([1, 10, 0], fire);
    s.ignite_around([1, 10, 0], Some(7));
    [0, 10, 0]
}

#[test]
fn tick_governor_switch_fire_off_lights_nothing() {
    let mut s = open_fire("fire_new");
    let log = light_a_log(&mut s);
    assert!(s.world.state(log, Kind::Burning) != 0, "control: fire is on and the log catches");

    let mut s = open_fire("fire_new_off");
    s.applied = serde_json::json!({ "sim": { "fire": false } });
    let log = light_a_log(&mut s);
    assert_eq!(s.world.state(log, Kind::Burning), 0, "nothing is lit with the switch off");
    assert!(s.fire.is_empty());
    s.sim_run(50);
    assert_eq!(s.world.state(log, Kind::Burning), 0);
}

#[test]
fn tick_governor_switch_fire_off_puts_out_what_burns() {
    let mut s = open_fire("fire_out");
    let log = light_a_log(&mut s);
    assert!(s.world.state(log, Kind::Burning) != 0);
    s.applied = serde_json::json!({ "sim": { "fire": false } });
    s.sim_run(1);
    assert_eq!(s.world.state(log, Kind::Burning), 0, "the fire is put out");
    assert!(s.fire.is_empty(), "and no longer tracked");
    assert!(s.pending_states.contains(&(log, Kind::Burning as u8)), "players are told");
    s.sim_run(50);
    assert_eq!(s.world.state(log, Kind::Burning), 0, "it does not come back");
}

#[test]
fn tick_governor_switch_shedding_keeps_fires_waiting() {
    let mut s = open_fire("fire_shed");
    let log = light_a_log(&mut s);
    let before = s.world.state(log, Kind::Burning);
    assert!(before != 0);
    shed(&mut s.governor);
    s.sim_run(30);
    assert_eq!(s.world.state(log, Kind::Burning), before, "a shed fire is neither stepped nor put out");
    assert!(!s.fire.is_empty());
}

#[test]
fn tick_governor_switch_shedding_still_runs_an_awake_reaction() {
    let mut s = open_fire("reaction_shed");
    let (magma, water) = (id(&s, "magma"), id(&s, "water"));
    s.world.set([4, 10, 4], magma);
    s.world.set([4, 11, 4], water);
    s.reactions.wake([4, 10, 4]);
    shed(&mut s.governor);
    s.sim_run(20);
    assert_eq!(s.world.get([4, 10, 4]), id(&s, "obsidian"), "magma under water turns to obsidian while shedding");
}

/// A world one column wide, with a light thread's event channel, for the light switch's test.
fn open_lit(name: &str) -> (WorldState, mpsc::Receiver<Event>) {
    let mut s = open(name);
    s.world.bounds = vox_core::world::Bounds { lo: [-64, -32, -64], hi: [64, 64, 64] };
    let (tx, rx) = mpsc::channel(64);
    s.far_events = Some(tx);
    (s, rx)
}

/// Ticks the light as the event loop does until column (0, 0) is lit.
fn light_until_lit(s: &mut WorldState, rx: &mut mpsc::Receiver<Event>) {
    for _ in 0..200_000 {
        s.light_step();
        while let Ok(ev) = rx.try_recv() {
            if let Event::ColumnLit { pass, col, chunks, ok } = ev {
                s.column_lit(pass, col, chunks, ok);
            }
        }
        if s.light_cols.is_lit((0, 0)) {
            return;
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    panic!("the light did not land");
}

#[test]
fn tick_governor_light_switched_back_on_relights_a_chunk_edited_while_off() {
    let (mut s, mut rx) = open_lit("light_back_on");
    let stone = id(&s, "stone");
    s.world.set([5, 1, 5], stone);
    s.watcher_interest.insert(
        1,
        crate::interest::Interest::new(
            vox_core::wire::View { centre: ChunkKey([0, 0, 0]), radius: 1, rings: 0, budget_kbps: 0 },
            crate::interest::Limits { radius: 16, rings: 0 },
            s.world.bounds,
        ),
    );
    light_until_lit(&mut s, &mut rx);
    let k = ChunkKey::of([5, 1, 5]);
    assert_eq!(s.light_versions.get(&k), s.world.chunk(k).map(|c| &c.version), "lit at its version");

    // the switch goes off, a block is placed, and the tick does what it does with light off
    s.light_switched_off();
    s.world.set([6, 1, 5], stone);
    s.light_switched_off();
    assert!(s.light.get(k).is_none() && s.light_versions.is_empty(), "the light held is let go");
    assert_eq!(s.light_cols.lit_count(), 0, "and no column counts as lit");

    // switched on: the column is asked for again, and its chunk is lit at the version it has now
    light_until_lit(&mut s, &mut rx);
    assert_eq!(s.light_versions.get(&k), s.world.chunk(k).map(|c| &c.version), "the stale chunk is lit again");
    assert!(s.light.get(k).is_some());
}
