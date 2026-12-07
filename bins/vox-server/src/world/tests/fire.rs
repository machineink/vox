//! Fire on the world thread without a socket: what lights it, how a tick changes the world,
//! what a reopen keeps, and what the plot rule and rain do. The air is pinned to dry (or to
//! rain) with `sim_env_override`, so a test does not depend on the weather's floats.

use crate::world::*;
use std::time::Duration;
use vox_core::state::Kind;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-fire-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the real palette and burn rules, in dry air.
fn open(db: &str) -> WorldState {
    open_fire(db, true)
}

/// As `open`, with fire on or off.
fn open_fire(db: &str, fire: bool) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db, palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.fire = fire;
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    s
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A block at `cell`, put as an edit would (the chunk is dirty).
fn put(s: &mut WorldState, cell: [i32; 3], block: u16) {
    s.world.set(cell, block);
    s.flora.invalidate_column(cell[0], cell[2]);
    s.dirty.insert(ChunkKey::of(cell));
}

/// A forest world for the plant tests: the Settings entity names the forest biome, a biome
/// paint makes it forest over x and z -20..20 (a plant's seed needs a paint), and a grass floor
/// at y 10 covers the same area, so plants root on it.
fn forest_world(db: &str) -> WorldState {
    forest_of(db, 20)
}

/// As `forest_world`, over x and z `-r..r` blocks.
fn forest_of(db: &str, r: i32) -> WorldState {
    let mut s = open(db);
    let grass = id(&s, "grass");
    for x in -r..r {
        for z in -r..r {
            put(&mut s, [x, 10, z], grass);
        }
    }
    let settings = Component::Settings(Settings { json: r#"{"biome":"forest"}"#.into() });
    let side = u16::try_from(2 * r).expect("a paint's size");
    let paint = Component::BiomePaint(vox_core::entity::BiomePaint { at: [-r, -r], size: [side, side], biome: "forest".into() });
    let seq = s.seq + 1;
    s.entities.put(seq, 0, "unit".into(), None, None, settings).expect("a settings entity");
    s.entities.put(seq + 1, 0, "unit".into(), None, None, paint).expect("a biome paint");
    s.seq = seq + 1;
    s.refresh_from_entities();
    s
}

/// The first plant the forest grows near the origin.
fn first_plant(s: &mut WorldState) -> flora::Plant {
    for cx in -5..5 {
        for cz in -5..5 {
            let skips = s.rules.root_skips();
            if let Some(p) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).cloned() {
                return p;
            }
        }
    }
    panic!("no plant near the origin");
}

/// A fire block placed beside the plant's first cell, lit by an igniter. Returns the plant's
/// anchor and the fire's cell.
fn light_beside(s: &mut WorldState, p: &flora::Plant) -> ([i32; 3], [i32; 3]) {
    let fire_cell = [p.cells[0][0] + 1, p.cells[0][1], p.cells[0][2]];
    let fire = id(s, "fire");
    put(s, fire_cell, fire);
    s.ignite_around(fire_cell, Some(7));
    (p.anchor, fire_cell)
}

#[test]
fn a_fire_beside_a_plant_burns_it_to_char_on_its_anchor() {
    let path = db("plant-burns");
    let mut s = forest_world(&path);
    let p = first_plant(&mut s);
    let (anchor, _) = light_beside(&mut s, &p);
    assert_ne!(s.world.state(anchor, Kind::Burning), 0, "the plant beside the fire did not light");
    s.sim_run(200);
    assert_eq!(s.world.state(anchor, Kind::PlantChar), 255, "the plant did not burn out");
    assert_eq!(s.world.state(anchor, Kind::Burning), 0);
    assert!(s.fire.is_empty());
}

#[test]
fn a_plant_fire_survives_a_reopen() {
    let path = db("plant-reopen");
    let (anchor, value);
    {
        let mut s = forest_world(&path);
        let p = first_plant(&mut s);
        let (a, _) = light_beside(&mut s, &p);
        s.sim_run(10);
        anchor = a;
        value = s.world.state(a, Kind::Burning);
        assert_ne!(value, 0);
        s.flush().unwrap();
    }
    let mut s = open(&path);
    assert_eq!(s.world.state(anchor, Kind::Burning), value, "the plant's fire was not kept");
    assert!(!s.fire.is_empty(), "the burning plant was not woken");
    s.sim_run(200);
    assert_eq!(s.world.state(anchor, Kind::PlantChar), 255, "the woken plant did not burn out");
}

#[test]
fn a_fire_block_on_a_plant_root_keeps_the_plant() {
    let path = db("plant-root-fire");
    let mut s = forest_world(&path);
    let p = first_plant(&mut s);
    // the fire block takes the root's own cell: a root scan passes over it, as the clients do
    let root = [p.anchor[0], p.anchor[1] + 1, p.anchor[2]];
    let fire = id(&s, "fire");
    put(&mut s, root, fire);
    let skips = s.rules.root_skips();
    assert_eq!(s.flora.plant_at_anchor(p.anchor, &s.world, &s.cfg.palette, &skips).cloned(), Some(p), "the plant went under a fire block");
}

/// Timing: one tick over 256 burning plants (the forest's first 256 in a 40 x 40 cell area, or
/// all of them when there are fewer), with the real flora. The limit is loose for a debug build.
#[test]
fn a_step_over_a_forest_of_burning_plants_is_quick() {
    let path = db("plant-timing");
    // a forest over 640 x 640 blocks: the 40 x 40 cells of the area are all inside it
    let mut s = forest_of(&path, 320);
    let mut found = Vec::new();
    for cx in -20..20 {
        for cz in -20..20 {
            let skips = s.rules.root_skips();
            if let Some(p) = s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).cloned() {
                found.push((p.anchor, p.species));
            }
        }
    }
    let burning = found.iter().filter(|(_, sp)| sim::plant_burn(*sp).is_some()).count().min(256);
    assert!(burning > 0, "no plant in the area");
    for &(anchor, species) in found.iter().filter(|(_, sp)| sim::plant_burn(*sp).is_some()).take(burning) {
        let burn = sim::plant_burn(species).unwrap();
        let Some(sim::Change::Burning { cell, value }) = s.fire.ignite_plant(anchor, None, &s.world, &s.rules, burn, s.sim_tick, s.sim_seed) else {
            panic!("the plant at {anchor:?} did not light");
        };
        assert!(s.set_cell_state(cell, Kind::Burning, value), "{cell:?} refused");
    }
    let started = Instant::now();
    s.sim_run(1);
    let took = started.elapsed();
    eprintln!("one step, {burning} burning plants of {} in the area: {took:?} ({} burning after)", found.len(), s.fire.len());
    let limit = Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 100 });
    assert!(s.fire.len() >= burning, "the fire went out in one tick");
    assert!(took < limit, "one step over {burning} burning plants took {took:?}");
}

#[test]
fn a_charred_plant_does_not_light_again() {
    let path = db("plant-charred");
    let mut s = forest_world(&path);
    let p = first_plant(&mut s);
    let (anchor, fire_cell) = light_beside(&mut s, &p);
    s.sim_run(200);
    assert_eq!(s.world.state(anchor, Kind::PlantChar), 255);
    s.ignite_around(fire_cell, Some(7));
    assert_eq!(s.world.state(anchor, Kind::Burning), 0, "a charred plant caught again");
    assert!(s.fire.is_empty());
}

#[test]
fn a_fire_block_lights_the_log_by_it_and_the_fire_burns_its_leaves_to_air() {
    let path = db("ignite");
    let mut s = open(&path);
    let (fire, log, leaves) = (id(&s, "fire"), id(&s, "log"), id(&s, "leaves"));
    let (log_cell, fire_cell, leaves_cell) = ([0, 10, 0], [1, 10, 0], [0, 11, 0]);
    put(&mut s, log_cell, log);
    put(&mut s, leaves_cell, leaves);
    put(&mut s, fire_cell, fire);
    let (tx, mut rx) = mpsc::channel(4096);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], None, None, None);
    while rx.try_recv().is_ok() {}

    s.ignite_around(fire_cell, Some(7));
    assert_ne!(s.world.state(log_cell, Kind::Burning), 0, "the log did not light");
    assert_eq!(s.world.get(fire_cell), fire, "the hearth is inert");
    // 400 ticks (200 s) is past the log's burn (120 ticks plus a little) and the leaves' (24)
    s.sim_run(400);

    assert_eq!(s.world.get(leaves_cell), 0, "the leaves did not burn away");
    assert_eq!(s.world.state(log_cell, Kind::Char), 255, "the log did not char");
    assert_eq!(s.world.state(log_cell, Kind::Burning), 0);
    assert!(s.fire.is_empty(), "fires still burning: {}", s.fire.len());
    assert!(s.log.iter().any(|e| e.2 == "fire" && e.4 == leaves_cell && e.6 == 0), "the leaves' burn is not logged as fire");
    // the fire's block changes went to the players as edits by the fire's own number
    let mut fire_edit = false;
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m
            && let Ok(ToClient::Edits(v)) = wire::decode(&b)
        {
            fire_edit |= v.iter().any(|a| a.player == wire::FIRE_PLAYER && a.cell == leaves_cell && a.block == 0);
        }
    }
    assert!(fire_edit, "no Applied edit by FIRE_PLAYER reached the player");
}

#[test]
fn burning_fires_and_the_sim_tick_survive_a_reopen() {
    let path = db("reopen");
    let (log_cell, fire_cell) = ([0, 10, 0], [1, 10, 0]);
    let (tick, value);
    {
        let mut s = open(&path);
        let (fire, log) = (id(&s, "fire"), id(&s, "log"));
        put(&mut s, log_cell, log);
        put(&mut s, fire_cell, fire);
        s.ignite_around(fire_cell, None);
        s.sim_run(10);
        assert!(!s.fire.is_empty());
        tick = s.sim_tick;
        value = s.world.state(log_cell, Kind::Burning);
        assert_ne!(value, 0);
        s.flush().unwrap();
    }
    let mut s = open(&path);
    assert_eq!(s.sim_tick, tick, "the sim tick was not kept");
    assert_eq!(s.world.state(log_cell, Kind::Burning), value, "the fire's end was not kept");
    assert_eq!(s.fire.len(), 1, "the burning log was not woken");
    s.sim_run(5);
    assert_eq!(s.sim_tick, tick + 5);
    assert!(!s.fire.is_empty(), "the fire went out at once");
    assert_eq!(s.world.state(log_cell, Kind::Burning), value);
}

#[test]
fn a_stall_runs_at_most_four_ticks_and_the_lost_time_is_not_owed() {
    let path = db("stall");
    let mut s = open(&path);
    // ten seconds behind: four ticks run, and the clock is set to now rather than kept behind
    s.sim_at = Instant::now().checked_sub(Duration::from_secs(10)).expect("a clock that far back");
    s.sim_step();
    assert_eq!(s.sim_tick, 4, "a stall ran more than four ticks");
    assert!(s.sim_at.elapsed() < Duration::from_millis(sim::TICK_MS), "the lost time is still owed");
    s.sim_step();
    assert_eq!(s.sim_tick, 4, "a tick ran straight after the catch-up");
    // the rule itself: whole ticks, capped; the time they take is what is paid
    let ms = Duration::from_millis;
    assert_eq!(sim_ticks_due(ms(1_200)), (2, ms(1_000)));
    assert_eq!(sim_ticks_due(ms(499)), (0, ms(0)));
    assert_eq!(sim_ticks_due(ms(2_000)), (4, ms(2_000)));
    assert_eq!(sim_ticks_due(Duration::from_secs(3_600)), (4, ms(2_000)));
}

#[test]
fn a_saved_fire_is_put_out_when_the_world_opens_with_fire_off() {
    let path = db("fire-off-open");
    let (log_cell, fire_cell) = ([0, 10, 0], [1, 10, 0]);
    {
        let mut s = open(&path);
        let (fire, log) = (id(&s, "fire"), id(&s, "log"));
        put(&mut s, log_cell, log);
        put(&mut s, fire_cell, fire);
        s.ignite_around(fire_cell, None);
        assert_ne!(s.world.state(log_cell, Kind::Burning), 0, "the log did not light");
        s.flush().unwrap();
    }
    let s = open_fire(&path, false);
    assert!(s.fire.is_empty(), "a fire woke with fire off");
    assert_eq!(s.world.state(log_cell, Kind::Burning), 0, "the saved fire was not put out");
    assert_eq!(s.world.state(log_cell, Kind::Char), 0, "fire off charred the log");
    assert_eq!(s.world.get(log_cell), id(&s, "log"));
    drop(s);
    // the clearing was saved: a reopen with fire on finds nothing burning
    let s = open(&path);
    assert_eq!(s.world.state(log_cell, Kind::Burning), 0, "the clearing was not saved");
    assert!(s.fire.is_empty());
}

#[test]
fn a_chunk_that_fire_changes_by_more_than_bulk_chunk_goes_out_whole() {
    let path = db("bulk");
    let mut s = open(&path);
    let leaves = id(&s, "leaves");
    // 1,024 leaves in the chunk at the origin, and 10 in the next chunk along x: all lit to end
    // at tick 1, so one tick burns them all to air
    let mut cells = Vec::new();
    for x in 0..32 {
        for z in 0..32 {
            cells.push([x, 10, z]);
        }
    }
    cells.extend((40..50).map(|x| [x, 10, 0]));
    for &c in &cells {
        put(&mut s, c, leaves);
        s.world.set_state(c, Kind::Burning, 1).unwrap();
        s.fire.wake(c, None);
    }
    let (tx, mut rx) = mpsc::channel(4096);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], None, None, None);
    while rx.try_recv().is_ok() {}

    s.sim_run(1);
    assert!(cells.iter().all(|&c| s.world.get(c) == 0), "the leaves did not burn away");
    let (mut whole, mut fire_edits) = (Vec::new(), 0);
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            match wire::decode(&b) {
                Ok(ToClient::Chunk { key, .. }) => whole.push(key),
                Ok(ToClient::Edits(v)) => fire_edits += v.iter().filter(|a| a.player == wire::FIRE_PLAYER).count(),
                _ => {}
            }
        }
    }
    assert_eq!(whole, vec![ChunkKey::of([0, 10, 0])], "the big chunk did not go out whole alone");
    assert_eq!(fire_edits, 10, "the small chunk's fire edits did not go out one by one");
}

#[test]
fn with_fire_off_nothing_lights_and_the_clock_does_nothing() {
    let path = db("off");
    let mut s = open(&path);
    s.cfg.fire = false;
    // water is a tick of its own now (bead 4): with it on, the tick runs with fire off
    s.cfg.water = false;
    let (fire, log) = (id(&s, "fire"), id(&s, "log"));
    put(&mut s, [0, 10, 0], log);
    put(&mut s, [1, 10, 0], fire);
    s.ignite_around([1, 10, 0], None);
    assert!(s.fire.is_empty());
    assert_eq!(s.world.state([0, 10, 0], Kind::Burning), 0);
    s.sim_step();
    assert_eq!(s.sim_tick, 0, "a tick ran with fire off");
    assert_eq!(s.world.get([0, 10, 0]), log);
}

#[test]
fn fire_does_not_light_a_plot_its_igniter_cannot_build_in() {
    let path = db("plot");
    let mut s = open(&path);
    let (fire, log) = (id(&s, "fire"), id(&s, "log"));
    // account 2 builds in the plot; account 1 places a fire just outside its edge
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![2] }];
    put(&mut s, [0, 10, 5], log);
    put(&mut s, [-1, 10, 5], fire);
    s.ignite_around([-1, 10, 5], Some(1));
    assert_eq!(s.world.state([0, 10, 5], Kind::Burning), 0, "lit by a stranger");
    assert!(s.fire.is_empty());
    // the builder may light it
    s.ignite_around([-1, 10, 5], Some(2));
    assert_ne!(s.world.state([0, 10, 5], Kind::Burning), 0, "not lit by a builder");
}

#[test]
fn rain_puts_out_an_exposed_fire_and_a_charred_block_does_not_catch_again() {
    let path = db("rain");
    let mut s = open(&path);
    let (fire, log) = (id(&s, "fire"), id(&s, "log"));
    let log_cell = [0, 10, 0];
    s.sim_env_override = Some(sim::Env { rain_tenths: 50, ..sim::Env::dry() });
    put(&mut s, log_cell, log);
    put(&mut s, [1, 10, 0], fire);
    s.ignite_around([1, 10, 0], None);
    assert!(!s.fire.is_empty());
    s.sim_run(200);
    assert!(s.fire.is_empty(), "the rain did not put it out");
    assert_eq!(s.world.get(log_cell), log, "the log is still there");
    assert_eq!(s.world.state(log_cell, Kind::Char), 128, "the rain's char");
    // the wet log is charred: a fire beside it does not take it again
    s.ignite_around([1, 10, 0], None);
    assert!(s.fire.is_empty());
    assert_eq!(s.world.state(log_cell, Kind::Burning), 0);
}
