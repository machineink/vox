use crate::world::*;
use vox_format::level::Level;

const BLOCKS: &str = include_str!("../../../../../data/blocks.json");
const YARD: &str = include_str!("../../../../../data/levels/yard.json");

/// A fresh world at a temp database, seeded as `seed` says.
fn open_seeded(name: &str, seed: impl FnOnce(&mut Config)) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-seed-world-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(p.to_str().unwrap(), palette);
    c.name = "seeded".into();
    seed(&mut c);
    WorldState::open(c).unwrap()
}

fn portals(s: &WorldState) -> usize {
    s.entities.map.values().filter(|(_, c)| matches!(c, Component::Portal(_))).count()
}

#[test]
fn seed_world_fills_and_sets_entities() {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    // the yard places a villager: the folder is read with the agent files beside the JSON
    let levels = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/levels");
    let folder = Level::from_json_with_agents(YARD, &palette, &levels.join("yard.scripts"), &levels.join("yard.agents")).unwrap();
    let json = open_seeded("json", |c| c.seed = Some(YARD.into()));
    let from_folder = open_seeded("folder", |c| c.seed_world = Some(std::sync::Arc::new(folder)));

    assert!(json.world.count() > 0, "the yard has blocks");
    assert_eq!(from_folder.world.count(), json.world.count());
    assert_eq!(from_folder.cfg.bounds, json.cfg.bounds);
    assert_eq!(from_folder.settings, json.settings);
    assert!(portals(&json) > 0, "the yard has portals");
    assert_eq!(portals(&from_folder), portals(&json));
}

#[test]
fn the_yard_keeps_a_herd_with_models_that_exist() {
    use std::collections::BTreeMap;
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let levels = root.join("data/levels");
    let folder = Level::from_json_with_agents(YARD, &palette, &levels.join("yard.scripts"), &levels.join("yard.agents")).unwrap();
    let state = open_seeded("herd", |c| c.seed_world = Some(std::sync::Arc::new(folder)));
    let mut placed: BTreeMap<String, usize> = BTreeMap::new();
    for (_, c) in state.entities.map.values() {
        if let Component::Agent(a) = c {
            *placed.entry(a.def.clone()).or_default() += 1;
        }
    }
    let want: BTreeMap<String, usize> = [("villager", 1), ("neighbour", 1), ("traveller", 1), ("farmer", 1), ("warden", 1), ("cow", 2), ("sheep", 3), ("chicken", 3)].map(|(k, n)| (k.to_string(), n)).into();
    assert_eq!(placed, want);
    // an agent's look names a model file: every one of the herd's exists (animals.md phase A0)
    for name in ["cow", "sheep", "chicken"] {
        assert!(root.join("assets/models").join(format!("{name}.glb")).is_file(), "assets/models/{name}.glb");
    }
}

#[test]
fn every_place_the_villagers_day_names_exists_and_the_spots_vary() {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let levels = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/levels");
    let files = Level::from_json_with_agents(YARD, &palette, &levels.join("yard.scripts"), &levels.join("yard.agents")).unwrap().agents;
    let text = &files.sources["agents/brains/villager_day.json"];
    // each `"move_to": "<place>"` of the brain
    let names: std::collections::BTreeSet<&str> = text.split("\"move_to\"").skip(1).filter_map(|r| r.split('"').nth(1)).collect();
    assert!(names.len() >= 5, "the day goes to several places: {names:?}");
    for n in &names {
        assert!(files.places.spot(n, 0).is_some(), "place {n} is in agents/places.json");
    }
    let spots: std::collections::BTreeSet<_> = (0..24u64).filter_map(|h| files.places.spot("garden", (7 << 8) | h)).collect();
    assert!(spots.len() > 1, "the hours take different spots of the garden");
}

const ALTAR_LEVEL: &str = r#"{"name": "altar level", "world": {"triggers": [{"name": "altar",
        "script": "altar", "fn": "on_enter", "watch": {"box": {"from": [-6, 0, -22], "to": [6, 6, -10]}},
        "on": ["enter"], "params": {"message": "The altar hums."}}]}, "boxes": []}"#;
const ALTAR_SRC: &str = "function on_enter(who)\n\treturn who\nend\n";

#[test]
fn persist_a_level_seeds_its_scripts_and_triggers() {
    let dir = std::env::temp_dir().join(format!("vox-seed-scripts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("altar.luau"), ALTAR_SRC).unwrap();
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let level = std::sync::Arc::new(Level::from_json_in(ALTAR_LEVEL, &palette, &dir).unwrap());
    let name = vox_format::script::hash(ALTAR_SRC.as_bytes()).0;
    let db = dir.join("seeded-scripts.db");
    let _ = std::fs::remove_file(&db);
    let open = |level: &std::sync::Arc<Level>| {
        let mut c = Config::new(db.to_str().unwrap(), palette.clone());
        c.name = "seeded".into();
        c.seed_world = Some(level.clone());
        WorldState::open(c).unwrap()
    };
    let mut s = open(&level);
    assert_eq!(s.scripts.script(&name), Some(ALTAR_SRC), "the level's script is held");
    assert!(s.entities.map.values().any(|(_, c)| matches!(c, Component::Trigger(_))), "the level's trigger is an entity");
    s.flush().unwrap();
    drop(s);
    // after a reopen the script is read back from the table, and not seeded again
    let s = open(&level);
    assert_eq!(s.scripts.script(&name), Some(ALTAR_SRC), "the script did not survive the reopen");
    assert_eq!(s.scripts.held(), vec![name]);
}

/// A world folder whose ground is a generator's (docs/design/world-generators.md, step 3b): the
/// blocks are made on the first open, the entrance is the spawn, the altar an objective, and an
/// instance of it has a layout of its own.
#[test]
fn a_generated_dungeon_world_is_made_with_its_spawn_and_objective() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = std::sync::Arc::new(Level::read_dir(&dir).unwrap());
    let pools = vox_format::template::load_pools(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/templates"));
    let open = |name: &str, instance: bool| {
        open_seeded(name, |c| {
            c.seed_world = Some(level.clone());
            c.pools = pools.clone();
            c.instance = instance;
            c.name = name.into();
        })
    };
    let (a, b, c) = (open("gen-a", true), open("gen-b", true), open("gen-a", true));
    let spawn = |s: &WorldState| s.entities.map.values().filter_map(|(_, c)| if let Component::Spawn(sp) = c { Some(sp.at) } else { None }).collect::<Vec<_>>();
    let goal = |s: &WorldState| s.entities.map.values().filter(|(_, c)| matches!(c, Component::Objective(_))).count();
    assert!(a.world.count() > 10_000, "the dungeon's blocks are made");
    assert_eq!(spawn(&a).len(), 1, "one spawn: the entrance's, not the ground's");
    assert_eq!(goal(&a), 1);
    let at = spawn(&a)[0];
    // a party's copy starts its players at its own entrance, whatever a doorway's ticket said
    assert_eq!(a.spawn, at, "the instance's spawn is the generator's");
    assert_eq!(a.arrival(Some([1.0, 2.0, 3.0])), Some(at));
    assert_eq!(a.arrival(None), None);
    assert_eq!(open("gen-a", false).arrival(Some([1.0, 2.0, 3.0])), Some([1.0, 2.0, 3.0]), "not an instance: as given");
    assert_ne!(a.world.get([at[0] as i32, at[1] as i32 - 1, at[2] as i32]), 0, "the spawn stands on a floor");
    assert_eq!(a.world.get([at[0] as i32, at[1] as i32, at[2] as i32]), 0);
    // the client is told, before it may send a pose: it stands where the doorway's ticket said until then
    let (mut a, mut plain) = (a, open("gen-a", false));
    let join = |s: &mut WorldState, conn: u64, resume: Option<vox_core::resume::ResumeBody>| {
        let (tx, mut rx) = mpsc::channel(65_536);
        s.admit(conn, tx, PROTOCOL, "Sam".into(), vec![], Some(conn), Some([1.0, 2.0, 3.0]), None, None, false, resume);
        let mut got = Vec::new();
        while let Ok(Message::Binary(m)) = rx.try_recv() {
            match wire::decode(&m).unwrap() {
                ToClient::Arrived { at, .. } => got.push(Some(at)),
                ToClient::Ready => got.push(None),
                _ => {}
            }
        }
        (got, s.players[&conn].at)
    };
    assert_eq!(join(&mut a, 1, None), (vec![Some(at), None], Some(at)));
    assert_eq!(join(&mut plain, 1, None), (vec![None], Some([1.0, 2.0, 3.0])), "not a copy: as the ticket said");
    // a player who dropped comes back to where they were, not to the entrance
    let there = [at[0] + 3.0, at[1], at[2]];
    let motion = vox_core::travel::Motion::still(0.0);
    let resume = vox_core::resume::ResumeBody { world: "gen-a".into(), account: 2, name: "Sam".into(), at: there, motion, issued: 0, nonce: 1 };
    assert_eq!(join(&mut a, 2, Some(resume)), (vec![None], Some(there)));
    // the same instance is the same dungeon; another instance is another
    assert_eq!(spawn(&a), spawn(&c));
    assert_eq!(a.world.count(), c.world.count());
    assert_ne!(spawn(&a), spawn(&b));
    // the bounds hold the dungeon
    assert!(a.cfg.bounds.hi[0] >= 160 && a.cfg.bounds.lo[0] <= 0);
}

/// Every string under a key named `key`, at any depth of a JSON value.
fn strings_under(v: &serde_json::Value, key: &str, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m {
                if k == key {
                    match x {
                        serde_json::Value::String(s) => out.push(s.clone()),
                        serde_json::Value::Array(a) => out.extend(a.iter().filter_map(|s| s.as_str().map(str::to_string))),
                        _ => {}
                    }
                }
                strings_under(x, key, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings_under(x, key, out)),
        _ => {}
    }
}

/// The generated crypt's agent files (`agents/`): each def has a combat block whose abilities are
/// in `data/abilities.json`, each brain parses and names only those abilities in its `ability`
/// nodes, and the three kinds the encounter planner spawns are the defs, so a typo fails here.
#[test]
fn generated_dungeon_agents_name_real_abilities_and_the_planner_kinds() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let files = &level.agents;
    let ids: Vec<&str> = files.defs.defs.keys().map(String::as_str).collect();
    assert_eq!(ids, ["crypt_archer", "crypt_lord", "crypt_skeleton"]);
    let abilities = vox_core::combat::ability::builtin();
    for (id, def) in &files.defs.defs {
        let c = def.combat.as_ref().unwrap_or_else(|| panic!("{id} has no combat block"));
        for a in &c.abilities {
            assert!(abilities.get(a).is_some(), "{id} names no ability {a}");
        }
    }
    let mut brains = 0;
    for (path, text) in files.sources.iter().filter(|(p, _)| p.contains("/brains/")) {
        vox_core::brain::Tree::parse(text).unwrap_or_else(|e| panic!("{path}: {e}"));
        let json: serde_json::Value = serde_json::from_str(text).unwrap();
        let mut used = Vec::new();
        strings_under(&json, "ability", &mut used);
        assert!(!used.is_empty(), "{path} has an ability node");
        for a in &used {
            assert!(abilities.get(a).is_some(), "{path} names no ability {a}");
        }
        brains += 1;
    }
    assert_eq!(brains, 3, "one brain per def");
    // the planner's pool names the same kinds, so its spawns have defs
    let root: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/encounters.json")).unwrap()).unwrap();
    let mut named = Vec::new();
    strings_under(&root["crypt"], "def", &mut named);
    strings_under(&root["crypt"], "minions", &mut named);
    for n in &named {
        assert!(files.defs.defs.contains_key(n), "the planner spawns {n}, which has no def");
    }
}

/// Every crypt def with a combat block has its loot link in `data/loot.json`'s `agents` map, and
/// every link names a def that ships (`crates/vox-core/tests/quest_data.rs` checks the same way).
#[test]
fn generated_dungeon_defs_and_loot_links_agree() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let loot: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/loot.json")).unwrap()).unwrap();
    let links = loot["agents"].as_object().expect("data/loot.json: agents");
    for (id, def) in &level.agents.defs.defs {
        if def.combat.is_some() {
            assert!(links.contains_key(id), "{id} has no loot.json agents link");
        }
    }
    for id in links.keys() {
        assert!(level.agents.defs.defs.contains_key(id), "loot.json links {id}, which no shipped def has");
    }
}

/// The generated town (step 4): made on the first open, its spawn on the plaza, standing on paving.
#[test]
fn a_generated_town_world_is_made_with_its_spawn_on_the_plaza() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let level = std::sync::Arc::new(Level::read_dir(&root.join("worlds/town")).unwrap());
    let pools = vox_format::template::load_pools(&root.join("templates"));
    let state = open_seeded("town", |c| {
        c.seed_world = Some(level.clone());
        c.pools = pools.clone();
    });
    let spawns: Vec<_> = state.entities.map.values().filter_map(|(_, c)| if let Component::Spawn(s) = c { Some(s.at) } else { None }).collect();
    assert_eq!(spawns.len(), 1);
    let at = spawns[0];
    let cell = |dy: i32| state.world.get([at[0] as i32, at[1] as i32 + dy, at[2] as i32]);
    assert_eq!(cell(0), 0, "the spawn is in air");
    let paving = state.cfg.palette.iter().position(|n| n == "cobblestone").unwrap() as u16 + 1;
    assert_eq!(cell(-1), paving, "on the plaza's paving");
    assert!(state.world.count() > 100_000, "the town's blocks are made");
}

/// The town's laws (step 5): loaded from its generator's preset and plaza, trade allowed only in
/// the market, and a block edit by a stranger refused with the reason.
#[test]
fn the_towns_laws_refuse_a_strangers_edit_and_say_why() {
    use vox_core::rules::{Actor, Effect, Verb};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let level = std::sync::Arc::new(Level::read_dir(&root.join("worlds/town")).unwrap());
    let pools = vox_format::template::load_pools(&root.join("templates"));
    let mut s = open_seeded("town-laws", |c| {
        c.seed_world = Some(level.clone());
        c.pools = pools.clone();
    });
    let at = s.entities.map.values().find_map(|(_, c)| if let Component::Spawn(sp) = c { Some(sp.at) } else { None }).unwrap();
    let cell = [at[0] as i32, at[1] as i32, at[2] as i32];
    let who = Actor::default();
    let here = cell.map(i64::from);
    // trade is allowed on the plaza (the market) and refused far from it, in the town's own preset
    assert_eq!(s.laws.check(&who, Verb::Trade, here).effect, Effect::Allow);
    assert!(s.laws.check(&who, Verb::Trade, [here[0] + 90, here[1], here[2] + 90]).blocks());

    let (tx, mut rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Pat".into(), vec![], Some(7), Some(at), None);
    s.message(1, ToServer::Edit { id: 9, cell, block: 1 });
    assert_eq!(s.world.get(cell), 0, "the block was not placed");
    let mut got = Vec::new();
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        got.push(wire::decode::<ToClient>(&b).unwrap());
    }
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 9, why: Why::Outside })), "refused: {got:?}");
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text.contains("Building"))), "told why: {got:?}");
}
