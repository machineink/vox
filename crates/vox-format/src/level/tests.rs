use super::*;
use vox_core::{entity::Spawn, palette_names};

/// `data/` at the repository root.
fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn palette() -> Vec<String> {
    palette_names(&fs::read_to_string(data_dir().join("blocks.json")).unwrap()).unwrap()
}

/// A folder under the temp dir, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!("vox-level-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn level_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        // a level's own folders (`<stem>.scripts/`, `<stem>.agents/`) hold no levels
        if p.is_dir() && !p.extension().is_some_and(|e| e == "scripts" || e == "agents") {
            level_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "json") {
            out.push(p);
        }
    }
}

/// The same blocks, cell by cell, and the same chunks (versions aside).
fn same_blocks(a: &World, b: &World) {
    assert_eq!(a.bounds, b.bounds);
    assert_eq!(a.keys(), b.keys(), "chunks differ");
    assert_eq!(a.count(), b.count());
    for k in a.keys() {
        let (Some(ca), Some(cb)) = (a.chunk(k), b.chunk(k)) else {
            panic!("chunk {k:?} is missing");
        };
        let o = k.origin();
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    let c = [o[0] + x, o[1] + y, o[2] + z];
                    assert_eq!(ca.get(c), cb.get(c), "block at {c:?}");
                }
            }
        }
    }
}

#[test]
fn every_data_level_is_the_same_as_a_folder() {
    let pal = palette();
    let mut files = Vec::new();
    level_files(&data_dir().join("levels"), &mut files);
    assert!(files.len() >= 5, "found {} levels", files.len());
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let started = std::time::Instant::now();
        // a level's triggers name scripts in its `<stem>.scripts/` folder and its placed agents
        // are defined in `<stem>.agents/` (as vox-convert reads them)
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let scripts = path.with_file_name(format!("{stem}.scripts"));
        let agents = path.with_file_name(format!("{stem}.agents"));
        let level = Level::from_json_with_agents(&text, &pal, &scripts, &agents).unwrap_or_else(|e| panic!("{name}: {e}"));
        let dir = TempDir::new(&name);
        level.write_dir(&dir.0).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = Level::read_dir(&dir.0).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back.file, level.file, "{name}: world.ron");
        // zones list their chunks in the order they were written (sorted), which a read
        // doesn't keep, so compare them in key order
        let by_key = |zs: &[Zone]| -> Vec<Zone> {
            zs.iter()
                .map(|z| {
                    let mut z = z.clone();
                    z.chunks.sort_by_key(|(k, _, _)| *k);
                    z
                })
                .collect()
        };
        assert_eq!(by_key(&back.zones), by_key(&level.zones), "{name}: zones");

        let mut direct = World::new(level.bounds().unwrap_or_default(), pal.len() as u16);
        json_level::fill(&mut direct, &text, &pal).unwrap();
        let mut from_dir = World::new(level.bounds().unwrap_or_default(), pal.len() as u16);
        back.fill(&mut from_dir, &pal).unwrap();
        same_blocks(&direct, &from_dir);

        // a trigger's script is the hash of its file, which `from_json_in` took the same way
        let resolve = |stem: &str| -> Result<[u8; 16], String> {
            let src = fs::read(scripts.join(format!("{stem}.luau"))).map_err(|e| e.to_string())?;
            Ok(script::hash(&src).0)
        };
        assert_eq!(back.components(), json_level::entities_with(&text, &resolve).unwrap(), "{name}: components");
        // a converted level is not a planet, so its folder says nothing of one
        assert!(back.params.is_none() && back.file.generator.is_none() && back.file.places.is_empty(), "{name}: planet keys");
        assert_eq!(back.file.name, serde_json::from_str::<Value>(&text).unwrap()["name"].as_str().unwrap_or(""));
        println!("{name}: {} zones, {} blocks, round trip {:?}", back.zones.len(), from_dir.count(), started.elapsed());
    }
}

#[test]
fn a_block_the_palette_lacks_is_named() {
    let pal = palette();
    let text = r#"{"name": "crafted", "boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
    let level = Level::from_json(text, &pal).unwrap();
    let dir = TempDir::new("missing-name");
    level.write_dir(&dir.0).unwrap();
    // the same folder, with its palette's "stone" renamed to a block this build doesn't have
    let ron_path = dir.0.join(WORLD_FILE);
    let ron = fs::read_to_string(&ron_path).unwrap();
    assert_eq!(ron.matches("\"stone\"").count(), 1);
    fs::write(&ron_path, ron.replace("\"stone\"", "\"lava\"")).unwrap();

    let back = Level::read_dir(&dir.0).unwrap();
    let mut world = World::new(Bounds::default(), pal.len() as u16);
    let err = back.fill(&mut world, &pal).unwrap_err();
    assert!(err.0.contains("lava"), "{err}");
    assert_eq!(world.count(), 0, "nothing is set when a name is missing");
}

#[test]
fn a_zone_file_with_the_wrong_name_is_refused() {
    let pal = palette();
    let text = r#"{"boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
    let level = Level::from_json(text, &pal).unwrap();
    assert_eq!(level.zones.len(), 1);
    let dir = TempDir::new("wrong-zone-name");
    level.write_dir(&dir.0).unwrap();
    let zones = dir.0.join(ZONES_DIR);
    fs::rename(zones.join("0_0.blocks"), zones.join("3_3.blocks")).unwrap();
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("3_3.blocks"), "{err}");
}

#[test]
fn writing_again_removes_zones_the_level_no_longer_has() {
    let pal = palette();
    let with = Level::from_json(r#"{"boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#, &pal).unwrap();
    let without = Level::from_json(r#"{"boxes": []}"#, &pal).unwrap();
    let dir = TempDir::new("stale");
    with.write_dir(&dir.0).unwrap();
    without.write_dir(&dir.0).unwrap();
    assert_eq!(Level::read_dir(&dir.0).unwrap(), without);
}

#[test]
fn a_chunk_key_too_big_for_its_origin_is_skipped_not_a_panic() {
    // the largest x the zone format's key allows, and a y whose origin is past i32
    let pal = palette();
    let mut chunk = Chunk::default();
    chunk.set([0, 0, 0], 1);
    let key = ChunkKey([1_600_000_000, i32::MAX / 2, 0]);
    let zone = Zone::from_chunks(ZoneKey { x: 100_000_000, z: 0 }, 0, [(key, &chunk)]);
    let level = Level {
        file: WorldFile {
            name: "crafted".into(),
            about: String::new(),
            bounds: None,
            palette: vec!["stone".into()],
            settings: Value::Null,
            entities: Vec::new(),
            generator: None,
            places: Vec::new(),
            block_m: None,
            rules: None,
        },
        zones: vec![zone],
        params: None,
        scripts: BTreeMap::new(),
        agents: AgentFiles::default(),
    };
    let dir = TempDir::new("crafted-chunk");
    level.write_dir(&dir.0).unwrap();
    assert!(dir.0.join(ZONES_DIR).join("100000000_0.blocks").is_file());

    let back = Level::read_dir(&dir.0).unwrap();
    let mut world = World::new(Bounds::default(), pal.len() as u16);
    assert_eq!(back.fill(&mut world, &pal).unwrap(), 0);
    assert_eq!(world.count(), 0);
}

#[test]
fn an_entity_with_a_non_finite_position_is_refused() {
    let dir = TempDir::new("nan-entity");
    let level = Level {
        file: WorldFile {
            name: "nan".into(),
            about: String::new(),
            bounds: None,
            palette: Vec::new(),
            settings: Value::Null,
            entities: vec![Component::Spawn(Spawn {
                at: [f32::NAN, 0.0, 0.0],
                yaw: 0.0,
            })],
            generator: None,
            places: Vec::new(),
            block_m: None,
            rules: None,
        },
        zones: Vec::new(),
        params: None,
        scripts: BTreeMap::new(),
        agents: AgentFiles::default(),
    };
    level.write_dir(&dir.0).unwrap();
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("entity 0"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_world_ron_that_is_a_symlink_is_refused() {
    let real = TempDir::new("symlink-target");
    let level = Level::from_json(r#"{"name": "real", "boxes": []}"#, &palette()).unwrap();
    level.write_dir(&real.0).unwrap();
    let dir = TempDir::new("symlink-folder");
    fs::create_dir_all(&dir.0).unwrap();
    std::os::unix::fs::symlink(real.0.join(WORLD_FILE), dir.0.join(WORLD_FILE)).unwrap();
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("regular file"), "{err}");
}

#[test]
fn a_json_level_written_and_read_back_is_equal() {
    // a box across four zones and several chunks in each, so the order of the chunks matters
    let text = r#"{"name": "round trip", "about": "four zones", "world": {"sky": "void"},
            "boxes": [{ "block": "stone", "from": [-40, 0, -40], "to": [40, 6, 40] }]}"#;
    let level = Level::from_json(text, &palette()).unwrap();
    assert!(level.zones.len() > 1, "found {} zones", level.zones.len());
    let dir = TempDir::new("round-trip");
    level.write_dir(&dir.0).unwrap();
    assert_eq!(Level::read_dir(&dir.0).unwrap(), level);
}

/// `data/worlds/`, where the committed world folders are (`home` and the places it uses).
fn worlds_dir() -> PathBuf {
    data_dir().join("worlds")
}

#[test]
fn home_is_a_planet_with_lanternford_as_its_first_place() {
    let home = Level::read_dir(&worlds_dir().join("home")).unwrap();
    assert_eq!(home.file.name, "Home");
    assert_eq!(
        home.file.generator,
        Some(Generator::Planet { seed: 7, size: [200, 200], version: 3 })
    );
    // the landing tile was made before version 3, so it is the whole legacy list (see planet.ron);
    // settlements are on (0.5.7, docs/design/planet-settlements.md)
    // and the station in its sky (docs/design/sky-station.md); orbit_hangs_over_... checks its tile
    let station = vox_core::planet::StationSpec { name: "Orbit".into(), over: [39, 154], alt_km: 250, period_s: 720, heading_deg: 60, start_permille: 0, span_m: 20000 };
    let crypt_door = vox_core::planet::sites::EntranceSpec { tile: [39, 154], at: [200, 40], dungeon: "generated".into(), arrive: [0.0; 3], ..Default::default() };
    assert_eq!(home.params, Some(Params { legacy: vec![[39, 154]], settlement_permille: 1000, generator: 5, station: Some(station), entrances: vec![crypt_door], ..Params::default() }));
    assert_eq!(home.file.palette, palette());
    assert!(home.zones.is_empty(), "the planet makes the ground; home has no blocks of its own");
    // Lanternford, then the Crypt's gate and the city's waypoint shrine in its square; all three name
    // their height (the city's streets, the natural ground at the origin), so doorways elsewhere can
    // name arrival points in the landing tile's blocks. Then the shrines, one a land biome
    // (docs/design/waypoints.md, "On the planet"), each on the natural ground
    assert_eq!(home.file.places.len(), 12);
    let city = &home.file.places[0];
    assert_eq!((city.name.as_str(), city.world.as_str()), ("lanternford", "lanternford"));
    assert_eq!((city.at, city.y, city.floor), ([0, 0], Some(21), -1));
    assert_eq!(home.file.places[1].name, "crypt-gate");
    assert_eq!((home.file.places[2].name.as_str(), home.file.places[2].y), ("way-lanternford", Some(21)));
    for shrine in &home.file.places[2..] {
        assert!(shrine.name.starts_with("way-") && shrine.world.starts_with("way_"), "{}", shrine.name);
    }
    for shrine in &home.file.places[3..] {
        assert_eq!(shrine.y, None, "{}", shrine.name);
    }
}

#[test]
fn home_makes_its_planet_with_lanternford_on_the_ground() {
    let worlds = worlds_dir();
    let home = Level::read_dir(&worlds.join("home")).unwrap();
    let (planet, places) = home.planet(&worlds).unwrap();
    assert_eq!(planet.size, [200, 200]);
    assert_eq!(planet.places().len(), 12);
    let shape = &planet.places()[0];
    let (_, city) = &places[0];
    assert_eq!(shape.name, "lanternford");
    // a kilometre across: wider than a tile (1024 blocks), so the tiles round the landing tile lay
    // their parts of it too
    assert!(shape.hi[0] - shape.lo[0] >= 4000 && shape.hi[1] - shape.lo[1] >= 4000, "{shape:?}");

    // the footprint covers every chunk of the city's blocks (footprints are whole chunks)
    let mut blocks = 0;
    for zone in &city.zones {
        for (k, chunk) in zone.decode_chunks().unwrap() {
            if chunk.is_empty() {
                continue;
            }
            blocks += 1;
            let o = k.origin();
            for a in 0..2 {
                let axis = [0, 2][a];
                assert!(
                    shape.lo[a] <= o[axis] && o[axis] + CHUNK <= shape.hi[a],
                    "chunk {o:?} outside the footprint {:?}..{:?}",
                    shape.lo,
                    shape.hi
                );
            }
        }
    }
    assert!(blocks > 0, "the city has no blocks");

    // the floor sits on the natural ground at the origin, and the planet's ground there is
    // the floor, so the city stands on the ground it was set into
    let origin_x = i32::try_from(i64::from(shape.tile[0]) * 1024 + i64::from(shape.at[0])).unwrap();
    let origin_z = i32::try_from(i64::from(shape.tile[1]) * 1024 + i64::from(shape.at[2])).unwrap();
    let ground = planet.natural_column(origin_x, origin_z).height;
    assert_eq!(shape.at[1] + shape.floor, ground);
    assert_eq!(planet.column(origin_x, origin_z).height, ground);
}

#[test]
fn orbit_hangs_over_the_planet_home_and_the_citys_tile() {
    let home = Level::read_dir(&worlds_dir().join("home")).unwrap();
    let orbit = Level::read_dir(&worlds_dir().join("orbit")).unwrap();
    let Some(Generator::Planet { seed, size, version }) = home.file.generator else { panic!("home has no planet") };
    let city = home.file.places.iter().find(|p| p.name == "lanternford").expect("home has Lanternford");
    let below = &orbit.file.settings["planet_below"];
    assert_eq!(below["seed"], seed);
    assert_eq!(below["size"], serde_json::json!(size));
    assert_eq!(below["version"], version);
    assert_eq!(below["over"], serde_json::json!(city.tile));
    // orbit gives its numbers as home's (the generator's defaults and the legacy list), so the
    // client's planet is home's planet over the legacy tiles too
    let station = vox_core::planet::StationSpec { name: "Orbit".into(), over: [39, 154], alt_km: 250, period_s: 720, heading_deg: 60, start_permille: 0, span_m: 20000 };
    assert_eq!(home.params, Some(Params { legacy: vec![[39, 154]], settlement_permille: 1000, generator: 5, station: Some(station.clone()), entrances: home.params.as_ref().unwrap().entrances.clone(), ..Params::default() }));
    // and the station hangs over the city's tile, where the fall from it lands
    assert_eq!(station.over, city.tile);
    // the map seen from orbit is the ground's (`column`), which settlements don't change, so
    // orbit leaves them out: its numbers are home's but for the settlement switch
    let below_params: Params = serde_json::from_value(below["params"].clone()).unwrap();
    // generator 5 is generator 3's ground with the new settlement planner, so the map from orbit is
    // the same under either and orbit names the older one
    let home_ground = home.params.map(|p| Params {
        settlement_permille: 0,
        settlement_skip: Vec::new(),
        generator: 3,
        vocabulary: Default::default(),
        // a doorway is an entity, not ground: the map from orbit has none
        entrances: Vec::new(),
        ..p
    });
    assert_eq!(Some(below_params), home_ground);
}

/// Reads a copy of `home`'s `world.ron` in a folder of its own, with `from` replaced by `to`.
fn home_copy_with(dir: &TempDir, from: &str, to: &str) -> Result<Level, Error> {
    let ron = fs::read_to_string(worlds_dir().join("home").join(WORLD_FILE)).unwrap();
    assert!(ron.contains(from), "home's world.ron has no {from}");
    fs::create_dir_all(&dir.0).unwrap();
    fs::write(dir.0.join(WORLD_FILE), ron.replace(from, to)).unwrap();
    Level::read_dir(&dir.0)
}

#[test]
fn a_place_outside_the_worlds_folder_is_refused() {
    let dir = TempDir::new("place-escape");
    let err = home_copy_with(&dir, "world: \"lanternford\"", "world: \"../x\"").unwrap_err();
    assert!(err.0.contains("../x"), "{err}");
}

#[test]
fn a_planet_of_another_version_is_refused() {
    let dir = TempDir::new("planet-version");
    let (now, next) = (vox_core::planet::VERSION, vox_core::planet::VERSION + 1);
    let level = home_copy_with(&dir, &format!("version: {now}"), &format!("version: {next}")).unwrap();
    let err = level.planet(&worlds_dir()).unwrap_err();
    assert!(err.0.contains(&format!("planet version {next}")), "{err}");
}

/// A level with one trigger that names the script `altar`, as scripting.md's example has it.
const ALTAR_LEVEL: &str = r#"{"name": "altar level", "world": {"triggers": [{"name": "altar",
        "script": "altar", "fn": "on_enter", "watch": {"box": {"from": [-6, 0, -22], "to": [6, 6, -10]}},
        "on": ["enter"], "params": {"message": "The altar hums."}}]}, "boxes": []}"#;
const ALTAR_SRC: &str = "function on_enter(who)\n\treturn who\nend\n";

/// The folder `altar.scripts/` beside the level `altar-level.json`, with `altar.luau` in it.
fn altar_scripts(dir: &TempDir) -> PathBuf {
    let scripts = dir.0.join("altar-level.scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("altar.luau"), ALTAR_SRC).unwrap();
    scripts
}

#[test]
fn a_level_with_a_script_round_trips_through_its_folder() {
    let pal = palette();
    let dir = TempDir::new("level-script-round-trip");
    let level = Level::from_json_in(ALTAR_LEVEL, &pal, &altar_scripts(&dir)).unwrap();
    let hash = script::hash(ALTAR_SRC.as_bytes());
    assert_eq!(level.scripts.len(), 1);
    assert_eq!(level.scripts.get(&hash).map(String::as_str), Some(ALTAR_SRC));
    assert!(level.file.entities.iter().any(|c| matches!(c, Component::Trigger(t) if t.script == hash.0)));

    let out = TempDir::new("level-script-round-trip-out");
    level.write_dir(&out.0).unwrap();
    assert!(out.0.join(SCRIPTS_DIR).join(format!("{}.luau", hash.hex())).is_file());
    assert_eq!(Level::read_dir(&out.0).unwrap(), level);
}

#[test]
fn writing_a_level_clears_stray_files_from_its_scripts_folder() {
    let dir = TempDir::new("level-script-stray");
    let level = Level::from_json_in(ALTAR_LEVEL, &palette(), &altar_scripts(&dir)).unwrap();
    let out = TempDir::new("level-script-stray-out");
    let scripts = out.0.join(SCRIPTS_DIR);
    fs::create_dir_all(scripts.join("backup.d")).unwrap();
    fs::write(scripts.join(".DS_Store"), "x").unwrap();
    level.write_dir(&out.0).unwrap();
    assert!(!scripts.join(".DS_Store").exists());
    assert!(!scripts.join("backup.d").exists());
    assert_eq!(Level::read_dir(&out.0).unwrap(), level);
}

#[test]
fn a_level_with_a_missing_script_names_it() {
    let dir = TempDir::new("level-script-missing");
    fs::create_dir_all(&dir.0).unwrap();
    let err = Level::from_json_in(ALTAR_LEVEL, &palette(), &dir.0).unwrap_err();
    assert!(err.0.contains("altar"), "{err}");
}

#[test]
fn a_tampered_script_is_refused_on_read() {
    let dir = TempDir::new("level-script-tampered");
    let level = Level::from_json_in(ALTAR_LEVEL, &palette(), &altar_scripts(&dir)).unwrap();
    let out = TempDir::new("level-script-tampered-out");
    level.write_dir(&out.0).unwrap();
    let hex = script::hash(ALTAR_SRC.as_bytes()).hex();
    let path = out.0.join(SCRIPTS_DIR).join(format!("{hex}.luau"));

    // other source under the same name: the hash no longer matches
    fs::write(&path, "function on_enter(who)\n\treturn 'changed'\nend\n").unwrap();
    let err = Level::read_dir(&out.0).unwrap_err();
    assert!(err.0.contains(&hex), "{err}");

    // a control character is refused by the script check, before the hash
    fs::write(&path, "bad\0").unwrap();
    let err = Level::read_dir(&out.0).unwrap_err();
    assert!(err.0.contains("control"), "{err}");

    // a script no trigger names is refused, even a good one
    fs::write(&path, ALTAR_SRC).unwrap();
    let stray = "0".repeat(32);
    fs::write(out.0.join(SCRIPTS_DIR).join(format!("{stray}.luau")), ALTAR_SRC).unwrap();
    let err = Level::read_dir(&out.0).unwrap_err();
    assert!(err.0.contains(&stray), "{err}");
}

#[test]
fn a_level_without_triggers_has_no_scripts() {
    let text = r#"{"name": "plain", "boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
    // no scripts folder is read when no trigger names one
    let none = TempDir::new("level-no-scripts");
    let level = Level::from_json_in(text, &palette(), &none.0).unwrap();
    assert!(level.scripts.is_empty());
    let dir = TempDir::new("level-no-triggers-out");
    level.write_dir(&dir.0).unwrap();
    assert!(!dir.0.join(SCRIPTS_DIR).exists());
    assert_eq!(Level::read_dir(&dir.0).unwrap(), level);
    assert_eq!(level, Level::from_json(text, &palette()).unwrap());
}

/// A guard's tree, as brain.rs's tests have it: the id is the first `"guard"`, the node is another.
const GUARD_FILE: &str = r#"{ "brain": "guard", "version": 1,
      "root": { "selector": [
        { "guard": { "player_near": 6, "blackboard": ["hostile", "==", true] },
          "do": { "sequence": [ { "say": "halt" }, { "follow": "nearest_player", "distance": 2 } ] } },
        { "sequence": [ { "time_of_day": [20, 6] }, { "move_to": "@post" }, { "wait": 30 } ] },
        { "patrol": "market_round" } ] } }"#;

/// A def for one guard, with its brain and profile named.
const AGENT_DEFS: &str = r#"{ "version": 1, "agents": [
        { "id": "guard", "name": "Guard", "look": { "character": "guard" },
          "profile": "walker", "brain": "guard", "speed": 2.0 } ] }"#;

/// The walker profile of ai-navigation.md, section 3.
const WALKER_FILE: &str = r#"{ "profile": "walker", "version": 1,
      "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
      "swims": false, "opens_doors": true,
      "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
      "tags": { "burnable": 1.2 },
      "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
      "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
      "smooth": true }"#;

/// The three files of one guard, by their paths in a folder.
fn guard_sources() -> BTreeMap<String, String> {
    [
        ("agents/defs.json", AGENT_DEFS),
        ("agents/brains/guard.json", GUARD_FILE),
        ("agents/profiles/walker.json", WALKER_FILE),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// A level with no blocks, written to `dir`, then `files` (path in the folder, text) added.
fn folder_with(dir: &TempDir, files: &[(String, String)]) {
    Level::from_json(r#"{"name": "agents", "boxes": []}"#, &palette())
        .unwrap()
        .write_dir(&dir.0)
        .unwrap();
    for (path, text) in files {
        let p = dir.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
}

#[test]
fn a_folder_of_agents_reads_and_round_trips() {
    let agents = AgentFiles::from_sources(guard_sources()).unwrap();
    assert_eq!(agents.defs.defs["guard"].profile, "walker");
    assert_eq!(agents.defs.defs["guard"].brain, BrainRef::Tree("guard".into()));
    assert_eq!(agents.brains.get("guard").map(|t| t.id.as_str()), Some("guard"));
    assert_eq!(agents.profiles["walker"].id, "walker");

    let mut level = Level::from_json(r#"{"name": "agents", "boxes": []}"#, &palette()).unwrap();
    level.agents = agents.clone();
    let dir = TempDir::new("agents-round-trip");
    level.write_dir(&dir.0).unwrap();
    for (path, text) in guard_sources() {
        assert_eq!(fs::read_to_string(dir.0.join(path)).unwrap(), text);
    }
    let back = Level::read_dir(&dir.0).unwrap();
    assert_eq!(back.agents, agents);
    assert_eq!(back, level);
}

#[test]
fn a_def_naming_a_missing_brain_is_refused() {
    let mut sources = guard_sources();
    sources.remove("agents/brains/guard.json");
    let err = AgentFiles::from_sources(sources).unwrap_err();
    assert!(err.contains("agents/defs.json") && err.contains("brain \"guard\""), "{err}");
}

#[test]
fn a_65th_brain_file_is_refused_before_it_is_read() {
    let dir = TempDir::new("agents-65-brains");
    let files: Vec<(String, String)> = (0..65)
        .map(|i| (format!("agents/brains/b{i}.json"), GUARD_FILE.replacen("\"guard\"", &format!("\"b{i}\""), 1)))
        .collect();
    folder_with(&dir, &files);
    // a file that could not be read as text: the count is refused before any file is read
    fs::write(dir.0.join("agents/brains/b0.json"), [0xff, 0xfe]).unwrap();
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("agents/brains") && err.0.contains("64"), "{err}");
}

#[test]
fn a_brain_file_named_for_another_id_is_refused() {
    let dir = TempDir::new("agents-brain-name");
    folder_with(&dir, &[("agents/brains/other.json".to_string(), GUARD_FILE.to_string())]);
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("agents/brains/other.json"), "{err}");
}

#[test]
fn a_stray_file_in_brains_is_refused() {
    let dir = TempDir::new("agents-stray");
    folder_with(&dir, &[("agents/brains/notes.txt".to_string(), "x".to_string())]);
    let err = Level::read_dir(&dir.0).unwrap_err();
    assert!(err.0.contains("notes.txt"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_symlinked_agents_folder_is_neither_read_nor_written_through() {
    let elsewhere = TempDir::new("agents-elsewhere");
    fs::create_dir_all(&elsewhere.0).unwrap();
    fs::write(elsewhere.0.join("keep.txt"), "mine").unwrap();
    let dir = TempDir::new("agents-link");
    folder_with(&dir, &[]);
    std::os::unix::fs::symlink(&elsewhere.0, dir.0.join("agents")).unwrap();
    assert!(Level::read_dir(&dir.0).is_err());
    let mut level = Level::from_json(r#"{"name": "agents", "boxes": []}"#, &palette()).unwrap();
    level.agents = AgentFiles::from_sources(guard_sources()).unwrap();
    assert!(level.write_dir(&dir.0).is_err());
    level.agents = AgentFiles::default();
    assert!(level.write_dir(&dir.0).is_err());
    // nothing was written into, or removed from, the folder the link points at
    assert_eq!(fs::read_to_string(elsewhere.0.join("keep.txt")).unwrap(), "mine");
    assert!(!elsewhere.0.join("defs.json").exists());
}

#[test]
fn a_def_naming_a_missing_profile_is_refused() {
    let mut sources = guard_sources();
    sources.remove("agents/profiles/walker.json");
    let err = AgentFiles::from_sources(sources).unwrap_err();
    assert!(err.contains("agents/defs.json") && err.contains("walker"), "{err}");
}

#[test]
fn writing_again_removes_agent_files_the_level_no_longer_has() {
    let mut level = Level::from_json(r#"{"name": "agents", "boxes": []}"#, &palette()).unwrap();
    level.agents = AgentFiles::from_sources(guard_sources()).unwrap();
    let dir = TempDir::new("agents-stale");
    level.write_dir(&dir.0).unwrap();
    level.agents = AgentFiles::default();
    level.write_dir(&dir.0).unwrap();
    assert!(!dir.0.join("agents/defs.json").exists());
    assert!(!dir.0.join("agents/brains/guard.json").exists());
    assert!(!dir.0.join("agents/profiles/walker.json").exists());
    assert_eq!(Level::read_dir(&dir.0).unwrap().agents, AgentFiles::default());
}

/// The scenes turned into planets (docs/design/scene-planets.md): each folder makes its planet with
/// its scene set wholly inside the landing tile, its floor on the natural ground, its look in every
/// tile's settings, and the doorways that lead to it arriving at the scene's own height.
#[test]
fn scene_planets_make_with_their_scene_on_the_landing_tile() {
    let worlds = worlds_dir();
    let orbit = Level::read_dir(&worlds.join("orbit")).unwrap();
    let portals: Vec<vox_core::entity::Portal> =
        orbit.file.entities.iter().filter_map(|c| if let Component::Portal(p) = c { Some(p.clone()) } else { None }).collect();
    // (planet folder, its place's world, its sky, the orbit doorway that leads to it)
    for (folder, scene, sky, door) in [("ember", "islands", "islands", "islands"), ("lumen", "void", "void", "lumen"), ("moon", "moon_base", "moon", "moon")] {
        let level = Level::read_dir(&worlds.join(folder)).unwrap();
        let (planet, places) = level.planet(&worlds).unwrap_or_else(|e| panic!("{folder}: {e}"));
        // the scene, then four waypoint shrines (docs/design/waypoints.md, "On the planet")
        assert_eq!(places.len(), 5, "{folder}");
        assert_eq!(places[0].0.world, scene, "{folder}");
        for (shrine, _) in &places[1..] {
            assert!(shrine.name.starts_with("way-") && shrine.world.starts_with(&format!("way_{folder}_")), "{}", shrine.name);
            assert_eq!(shrine.y, None, "{}", shrine.name);
        }
        let shape = &planet.places()[0];
        // inside its tile: a tile's blocks run from -512 to 512 round its centre
        assert!(shape.lo.iter().all(|&v| v + shape.at[0].min(shape.at[2]) >= -512), "{folder}: {:?}", shape.lo);
        assert!(shape.hi.iter().all(|&v| v + shape.at[0].max(shape.at[2]) <= 512), "{folder}: {:?}", shape.hi);
        let (x, z) = (shape.tile[0] * 1024 + shape.at[0], shape.tile[1] * 1024 + shape.at[2]);
        assert_eq!(shape.at[1] + shape.floor, planet.natural_column(x, z).height, "{folder}: its y is not on the ground");
        assert_eq!(planet.look()["sky"], sky, "{folder}");
        let tile = vox_core::terrain::Tile::of_planet(&vox_core::terrain::tile_id(folder, shape.tile), folder, std::sync::Arc::new(planet.clone())).unwrap();
        assert_eq!(tile.settings()["sky"], sky, "{folder}");
        // the station's doorway arrives at the scene's own y, in the landing tile's blocks
        let p = portals.iter().find(|p| p.name == door).unwrap_or_else(|| panic!("orbit has no {door} doorway"));
        let (_, arrive) = p.travel().unwrap();
        assert_eq!(arrive[1], shape.at[1] as f32, "{folder}: orbit's {door} doorway");
    }
}
#[test]
fn a_world_file_says_its_block_size_and_only_the_two_are_taken() {
    let file = |block_m| WorldFile {
        name: "half".into(),
        about: String::new(),
        bounds: None,
        palette: vec!["stone".into()],
        settings: Value::Null,
        entities: Vec::new(),
        generator: None,
        places: Vec::new(),
        block_m,
        rules: None,
    };
    assert_eq!(file(None).scale(), Ok(vox_core::Scale::Quarter));
    assert_eq!(file(Some(0.5)).scale(), Ok(vox_core::Scale::Half));
    assert!(check_file(&file(Some(0.5))).is_ok());
    assert!(check_file(&file(Some(0.375))).is_err());
    assert!(check_file(&file(Some(f32::NAN))).is_err());
    // written and read back as RON: absent stays absent, 0.5 survives
    let text = ron::to_string(&file(Some(0.5))).unwrap();
    assert_eq!(ron::from_str::<WorldFile>(&text).unwrap().block_m, Some(0.5));
    assert!(!ron::to_string(&file(None)).unwrap().contains("block_m"));
}

#[test]
fn a_halved_level_has_an_eighth_of_the_blocks_and_round_trips() {
    // 80 x 6 x 80 stone (`to` is inclusive) across four zones, on even blocks: every 2 x 2 x 2
    // cube is full or empty, so exactly an eighth remain
    let text = r#"{"name": "halve", "world": {"sky": "void"},
            "boxes": [{ "block": "stone", "from": [-40, 0, -40], "to": [39, 5, 39] }]}"#;
    let pal = palette();
    let level = Level::from_json(text, &pal).unwrap();
    let half = level.halved().unwrap();
    assert_eq!(half.file.block_m, Some(0.5));
    assert_eq!(half.file.scale().unwrap(), vox_core::Scale::Half);
    let count = |l: &Level| {
        let mut w = World::new(l.bounds().unwrap_or_default(), pal.len() as u16);
        l.fill(&mut w, &pal).unwrap();
        w.count()
    };
    assert_eq!(count(&half) * 8, count(&level));
    let dir = TempDir::new("halved");
    half.write_dir(&dir.0).unwrap();
    assert_eq!(Level::read_dir(&dir.0).unwrap(), half);
    // once is enough: a half-metre level is not halved again
    assert!(half.halved().is_err());
}

#[test]
fn tempest_is_a_half_metre_ocean_planet_with_the_sea_in_open_water() {
    let worlds = worlds_dir();
    let tempest = Level::read_dir(&worlds.join("tempest")).unwrap();
    assert_eq!(tempest.file.name, "Tempest");
    assert_eq!(tempest.file.scale().unwrap(), vox_core::Scale::Half);
    assert_eq!(tempest.file.palette, palette());
    // generator 4 (plates and winds) and two moons, read from planet.ron
    let params = tempest.params.clone().unwrap();
    assert_eq!((params.generator, params.moons.len(), params.sun_tide_cm), (4, 2, 20));
    let (planet, places) = tempest.planet(&worlds).unwrap();
    assert_eq!(planet.size, [256, 128]);
    let (_, sea) = &places[0];
    assert_eq!(sea.file.scale().unwrap(), vox_core::Scale::Half, "the place is the half-metre sea");
    // the place's water (its y = -5) is at the planet's sea level, and the sea round it is open
    let shape = &planet.places()[0];
    assert_eq!(shape.at[1] - 5, vox_core::terrain::SEA);
    let x = shape.tile[0] * 1024;
    let z = shape.tile[1] * 1024;
    for d in [-320, 0, 320] {
        for e in [-320, 0, 320] {
            assert!(planet.natural_column(x + d, z + e).height < vox_core::terrain::SEA, "land at ({d}, {e})");
        }
    }
}

#[test]
fn a_place_of_another_block_size_than_its_planet_is_refused() {
    let worlds = worlds_dir();
    let mut tempest = Level::read_dir(&worlds.join("tempest")).unwrap();
    tempest.file.places[0].world = "sea".into();
    let err = tempest.planet(&worlds).unwrap_err();
    assert!(err.0.contains("its blocks are 0.25 m"), "{}", err.0);
}

/// `world.ron`'s optional `generator` (docs/design/world-generators.md): a world with none is
/// written and read as before, and the plain generators round-trip through the folder.
#[test]
fn world_spec_round_trips_with_and_without_a_generator() {
    let pal = palette();
    // none: `world.ron` says nothing of a generator, and an old file (one that never had the key)
    // reads back with `None`
    let dir = TempDir::new("gen-none");
    let level = Level::from_json(r#"{"name": "plain", "boxes": []}"#, &pal).unwrap();
    level.write_dir(&dir.0).unwrap();
    let text = fs::read_to_string(dir.0.join(WORLD_FILE)).unwrap();
    // (a block is named "generator" in the palette, so look for the key)
    assert!(!text.contains("generator:"), "{text}");
    let back = Level::read_dir(&dir.0).unwrap();
    assert_eq!(back.file.generator, None);
    assert_eq!(back.file, level.file);

    let dungeon = Generator::Dungeon(vox_core::generator::DungeonParams { seed: 9, rules: "crypt".into(), ..Default::default() });
    for spec in [Generator::Flat { block: "grass".into(), height: 12 }, Generator::Void, dungeon] {
        let dir = TempDir::new(&format!("gen-{}", spec.name()));
        let mut level = Level::from_json(r#"{"name": "made", "boxes": []}"#, &pal).unwrap();
        level.file.generator = Some(spec.clone());
        level.write_dir(&dir.0).unwrap();
        assert!(fs::read_to_string(dir.0.join(WORLD_FILE)).unwrap().contains("generator:"));
        let back = Level::read_dir(&dir.0).unwrap();
        assert_eq!(back.file.generator, Some(spec.clone()));
        assert_eq!(back.file, level.file);
        // a plain generator has no planet.ron, and the registry makes it from the spec alone
        assert!(back.params.is_none());
        let made = spec.build(None, None, Default::default()).unwrap();
        assert_eq!(made.name(), spec.name());
    }
    // a planet spec cannot be built without its planet
    assert!(Generator::Planet { seed: 1, size: [4, 4], version: 3 }.build(None, None, Default::default()).is_err());
}

#[test]
fn a_flat_spec_makes_the_ground_it_names() {
    let pal = palette();
    let spec = Generator::Flat { block: "stone".into(), height: 3 };
    let made = spec.build(None, None, Default::default()).unwrap();
    let chunk = made.paint([0, 0], vox_core::world::ChunkKey([0, 0, 0]), &pal).unwrap();
    let stone = pal.iter().position(|n| n == "stone").unwrap() as u16 + 1;
    assert_eq!((chunk.get([1, 3, 1]), chunk.get([1, 4, 1])), (stone, 0));
}

#[test]
fn the_generated_crypt_in_data_reads_and_builds_a_solvable_dungeon() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let Some(Generator::Dungeon(params)) = level.file.generator.clone() else {
        panic!("the sample names a dungeon generator");
    };
    assert_eq!(params.rules, "crypt");
    let made = level.file.generator.as_ref().unwrap().build(None, None, Default::default()).unwrap();
    assert_eq!(made.name(), "dungeon");
    assert_eq!(made.rules(), Some("crypt"));
    let marks = made.markers([0, 0]);
    assert!(marks.iter().any(|m| m.kind == vox_core::generator::MarkerKind::Spawn));
    assert!(made.markers([1, 0]).is_empty(), "only tile [0, 0] has a dungeon");
}

/// `Level::markers` is what `generate` makes its entities from, for the plain world and for a copy,
/// and it carries the mobs and loot the entities leave out.
#[test]
fn level_markers_match_what_generate_sees_and_keep_mobs_and_loot() {
    use vox_core::generator::{MarkerKind, to_components};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let bounds = level.bounds().expect("the sample has bounds from its generator");
    let pal = level.file.palette.clone();
    let pools = Default::default();
    for instance in [None, Some("party-1"), Some("party-2")] {
        let marks = level.markers(&pools, instance).unwrap();
        assert!(marks.iter().any(|m| m.kind == MarkerKind::Mob) && marks.iter().any(|m| m.kind == MarkerKind::Loot));
        let mut world = vox_core::World::new(bounds, pal.len() as u16);
        let comps = level.generate(&mut world, &pal, &pools, instance).unwrap();
        assert_eq!(comps, to_components(&marks), "{instance:?}");
        assert_eq!(marks, level.markers(&pools, instance).unwrap(), "the same copy is the same markers");
    }
    assert_ne!(level.markers(&pools, Some("party-1")).unwrap(), level.markers(&pools, Some("party-2")).unwrap());
    assert_ne!(level.markers(&pools, None).unwrap(), level.markers(&pools, Some("party-1")).unwrap());
}

/// A world with no generator has no markers.
#[test]
fn level_markers_are_empty_without_a_generator() {
    let level = Level::read_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/limbo")).unwrap();
    assert!(level.markers(&Default::default(), None).unwrap().is_empty());
}

/// With the real template pools every Normal room is a `crypt_hall`, which has no Spawn anchor, so
/// the planner must scatter its mobs and loot; before that, the crypt had a boss and nothing else.
#[test]
fn level_the_generated_crypt_with_the_real_templates_has_mobs_and_loot_outside_the_goal() {
    use vox_core::generator::{Encounters, MarkerKind};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let Some(Generator::Dungeon(params)) = level.file.generator.clone() else {
        panic!("the sample names a dungeon generator");
    };
    let encounters = Encounters::from_json(&fs::read_to_string(data_dir().join("encounters.json")).unwrap()).unwrap();
    let pools = crate::template::load_pools(&data_dir().join("templates"));
    assert!(!pools.tagged("crypt_room").is_empty(), "the real pools hold crypt rooms");
    let bounds = level.bounds().expect("the sample has bounds from its generator");
    let pal = level.file.palette.clone();
    for seed in 0..6 {
        let spec = Generator::Dungeon(vox_core::generator::DungeonParams { seed, ..params.clone() });
        let made = spec.build(None, None, pools.clone()).unwrap();
        let marks = made.markers([0, 0]);
        let goal = marks.iter().find(|m| m.kind == MarkerKind::Goal).expect("a goal marker").room;
        let outside = |k: MarkerKind| marks.iter().filter(|m| m.kind == k && m.room != goal).count();
        assert!(outside(MarkerKind::Mob) > 0, "seed {seed}: no minions outside the goal room");
        assert!(outside(MarkerKind::Loot) > 0, "seed {seed}: no chests outside the goal room");
        // each spot is a standing place in the world the generator fills: air for feet and head,
        // something under the feet
        let mut world = vox_core::World::new(bounds, pal.len() as u16);
        made.fill(&mut world, [0, 0], &pal, vox_core::generator::Detail::Full);
        for m in marks.iter().filter(|m| matches!(m.kind, MarkerKind::Mob | MarkerKind::Loot)) {
            let [x, y, z] = [m.at[0] as i32, m.at[1] as i32, m.at[2] as i32];
            assert_eq!(world.get([x, y, z]), 0, "seed {seed}: {m:?} is inside a block");
            assert_eq!(world.get([x, y + 1, z]), 0, "seed {seed}: {m:?} has a block over its head");
            assert_ne!(world.get([x, y - 1, z]), 0, "seed {seed}: {m:?} has nothing under it");
        }
        // the plan the server runs: chests for a lone player, and more mobs for a party of two
        let solo = encounters.plan_all(&params.rules, &marks, 1, seed);
        let duo = encounters.plan_all(&params.rules, &marks, 2, seed);
        let mobs = |plans: &[vox_core::generator::RoomPlan]| plans.iter().map(|p| p.mobs.len()).sum::<usize>();
        assert!(solo.iter().any(|p| !p.chests.is_empty()), "seed {seed}: no chests planned");
        assert!(mobs(&duo) > mobs(&solo), "seed {seed}: a party of 2 gets no more mobs than one player");
    }
}

/// The Generated Crypt as the world file spells it, with the real template pools: the dungeon for
/// `seed`, the palette and the blocks it makes.
fn real_crypt(seed: u64) -> (vox_core::generator::Dungeon, Vec<String>, vox_core::World) {
    use vox_core::generator::Generator as _;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated");
    let level = Level::read_dir(&dir).unwrap();
    let Some(Generator::Dungeon(params)) = level.file.generator.clone() else {
        panic!("the sample names a dungeon generator");
    };
    let pools = crate::template::load_pools(&data_dir().join("templates"));
    let pal = level.file.palette.clone();
    let d = vox_core::generator::Dungeon::new(&vox_core::generator::DungeonParams { seed, ..params }, pools);
    let mut world = vox_core::World::new(d.params().bounds(), pal.len() as u16);
    d.fill(&mut world, [0, 0], &pal, vox_core::generator::Detail::Full);
    (d, pal, world)
}

/// The sample asks for an open top and an exit, and stays at the default quarter-metre blocks (the
/// server's agents assume them).
#[test]
fn level_the_generated_crypt_is_open_topped_with_an_exit_at_quarter_scale() {
    let level = Level::read_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/worlds/dungeons/generated")).unwrap();
    assert_eq!(level.file.block_m, None);
    let Some(Generator::Dungeon(params)) = level.file.generator.clone() else { panic!("a dungeon") };
    assert!(params.open_top);
    let exit = params.exit.expect("an exit");
    assert_eq!((exit.url.as_str(), exit.level.as_str(), exit.arrive), ("/w/atlas-home-39-154/ws", "", [200.0, 20.0, 4.0]));
}

/// Nobody climbs out of the open-topped crypt: from the spawn, over every place a body could stand (a
/// floor, an altar and its lantern, a wall), jumping as high and farther than a player can, the top of
/// the rock is never reached. With the real pools, whose walls and altars are the templates' own.
#[test]
fn level_the_generated_crypt_has_no_way_up_onto_the_rock() {
    use vox_core::movement::{JUMP_HEIGHT, RUN};
    let g = vox_core::moves::GRAVITY;
    let peak = vox_core::in_blocks(JUMP_HEIGHT);
    // how far a running jump goes, in blocks, to land `rise` over where it left (under it, less than 0)
    let reach = |rise: i32| {
        let down = ((peak - rise as f32) * vox_core::BLOCK_M).max(0.0);
        let t = (2.0 * JUMP_HEIGHT / g).sqrt() + (2.0 * down / g).sqrt();
        vox_core::in_blocks(RUN * t)
    };
    // the body is a box: its width at both ends is more reach along each axis
    let wide = 2 * vox_core::body::PLAYER_HALF.ceil() as i32;
    let rise = peak.floor() as i32;
    // the farthest any jump in the crypt goes: from the rock by its highest floor (6 up) to its lowest
    let far = reach(-12).ceil() as i32 + wide;
    for seed in 0..24 {
        let (d, _, w) = real_crypt(seed);
        let p = d.plan();
        let [sw, sd] = p.size;
        // the highest solid block's top in each column: the crypt is open, so that is where one stands
        // (or, over a crossing, the upper of two floors)
        let top: Vec<i32> = (0..sw * sd).map(|i| (0..p.top + 2).rev().find(|y| w.get([i % sw, *y, i / sw]) != 0).map_or(0, |y| y + 1)).collect();
        let at = |x: i32, z: i32| top[(z * sw + x) as usize];
        let air = p.air();
        let inside = |x: i32, z: i32| air.iter().any(|b| (b.min[0]..b.max[0]).contains(&x) && (b.min[2]..b.max[2]).contains(&z));
        let spawn = p.markers.iter().find(|m| m.kind == vox_core::generator::MarkerKind::Spawn).unwrap().at;
        let start = [spawn[0] as i32, spawn[2] as i32];
        let mut seen = std::collections::BTreeSet::from([start]);
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some([x, z]) = queue.pop_front() {
            let from = at(x, z);
            for dx in -far..=far {
                for dz in -far..=far {
                    let (tx, tz) = (x + dx, z + dz);
                    if tx < 0 || tz < 0 || tx >= sw || tz >= sd || seen.contains(&[tx, tz]) || at(tx, tz) > from + rise {
                        continue;
                    }
                    if (((dx.abs() - wide).max(0) as f32).hypot((dz.abs() - wide).max(0) as f32)) > reach(at(tx, tz) - from) {
                        continue;
                    }
                    // nothing on the way stands higher than the jump
                    let n = dx.abs().max(dz.abs()).max(1);
                    let clear = (1..n).all(|i| at(x + (dx * i) / n, z + (dz * i) / n) <= from + rise);
                    if clear {
                        assert!(inside(tx, tz), "seed {seed}: from {x},{z} (standing at {from}) up onto the rock at {tx},{tz} ({})", at(tx, tz));
                        seen.insert([tx, tz]);
                        queue.push_back([tx, tz]);
                    }
                }
            }
        }
        // the search did walk the crypt: it got to the goal
        let goal = p.markers.iter().find(|m| m.kind == vox_core::generator::MarkerKind::Goal).unwrap().at;
        assert!(seen.contains(&[goal[0] as i32, goal[2] as i32]), "seed {seed}: the goal was not reached");
    }
}

/// With the real pools (every room a template), every air cell of a room or corridor has air above
/// it to the top of the rock: the roofs of the templates are left out, not only the rock over them.
#[test]
fn level_the_generated_crypt_with_the_real_templates_is_open_to_the_sky() {
    for seed in 0..6 {
        let (d, _, w) = real_crypt(seed);
        let p = d.plan();
        // a plan that fell back to the straight line (about one seed in seven) has procedural rooms
        let line = p.attempt >= d.params().attempts;
        assert!(line || p.rooms.iter().all(|r| r.placement.is_some()), "seed {seed}: the pool gives every room a template");
        for b in p.air() {
            for z in b.min[2]..b.max[2] {
                for x in b.min[0]..b.max[0] {
                    for y in b.min[1]..b.max[1] {
                        if w.get([x, y, z]) != 0 {
                            continue;
                        }
                        for up in y..p.top {
                            assert_eq!(w.get([x, up, z]), 0, "seed {seed}: the air at {x},{y},{z} is roofed at {up}");
                        }
                    }
                }
            }
        }
    }
}

/// The exit with the real pools: it is a portal, all of its volume and the cells before and past it (as
/// many as a default-size player's half width reaches) are air, so a body can cross it, and the spawn
/// stands in front of it, outside its opening. Every seed gets one, the straight-line fallback's
/// included (its entrance room is made wide enough).
#[test]
fn level_the_generated_crypt_with_the_real_templates_has_an_exit_you_can_cross() {
    use vox_core::entity::{Axis, Component};
    use vox_core::generator::{Generator as _, MarkerKind};
    let clear = vox_core::body::PLAYER_HALF.ceil() as i32;
    let mut fell_back = 0;
    for seed in 0..100 {
        let (d, _, w) = real_crypt(seed);
        let marks = d.markers([0, 0]);
        let spawn = marks.iter().find(|m| m.kind == MarkerKind::Spawn).unwrap();
        let comps = vox_core::generator::to_components(&marks);
        let portals: Vec<_> = comps.iter().filter_map(|c| if let Component::Portal(p) = c { Some(p) } else { None }).collect();
        // the straight-line fallback (about one seed in seven) is checked like the rest
        fell_back += usize::from(d.plan().attempt >= d.params().attempts);
        assert_eq!(portals.len(), 1, "seed {seed}");
        let p = portals[0];
        assert_eq!((p.name.as_str(), p.level.as_str(), p.size), ("exit", "", [3.0, 4.0]));
        assert_eq!(p.travel(), Some((Some("/w/atlas-home-39-154/ws".to_string()), [200.0, 20.0, 4.0])));
        assert!(comps.iter().all(|c| c.validate().is_ok()));
        let (across, walk) = if p.axis == Axis::X { ([0, 1], [1, 0]) } else { ([1, 0], [0, 1]) };
        let (cx, cy, cz) = (p.at[0].floor() as i32, p.at[1] as i32, p.at[2].floor() as i32);
        for a in -1..=1 {
            for h in 0..4 {
                // before it, in it and past it
                for t in -clear..=clear {
                    let c = [cx + across[0] * a + walk[0] * t, cy + h, cz + across[1] * a + walk[1] * t];
                    assert_eq!(w.get(c), 0, "seed {seed}: the exit is blocked at {c:?} (t {t})");
                }
            }
            // and something to stand on under all of it
            assert_ne!(w.get([cx + across[0] * a, cy - 1, cz + across[1] * a]), 0, "seed {seed}: no floor under the exit");
        }
        let door = vox_core::portal::Door::from_portal(p, None, [0.0; 3]);
        let at = [spawn.at[0] as f32 + 0.5, spawn.at[1] as f32, spawn.at[2] as f32 + 0.5];
        assert!(!door.within(at), "seed {seed}: the spawn is in the exit's opening, latched at build");
        assert!((2.0..=4.0).contains(&door.side_of(at).abs()), "seed {seed}: the spawn is {} from the exit's plane", door.side_of(at));
        // the exit is in the entrance room
        let room = &d.plan().rooms[spawn.room as usize];
        assert!(room.contains([cx, cz]));
        // and not on the way out: each cell of a corridor that leaves the room is on the spawn's side of
        // the exit's plane, or too far across from its opening for a body to be in it
        let ax = if p.axis == Axis::X { [0.0, 1.0] } else { [1.0, 0.0] };
        for q in vox_core::generator::dungeon::room_ways(d.plan(), room).0 {
            let pt = [q[0] as f32 + 0.5, spawn.at[1] as f32, q[1] as f32 + 0.5];
            let off = ((pt[0] - p.at[0]) * ax[0] + (pt[2] - p.at[2]) * ax[1]).abs();
            assert!(door.side_of(pt) * door.side_of(at) > 0.0 || off >= 1.5 + vox_core::body::PLAYER_HALF - 1e-3, "seed {seed}: the way out at {q:?} runs through the exit ({off} across)");
        }
    }
    assert!(fell_back > 0, "no seed of 100 fell back to the line, so its exit went unchecked");
}

/// A player-sized box (a player's size at the default quarter-metre blocks, 2.4 across and 7.2 high)
/// walks, over air cells only, from the spawn to the goal room's altar: a flood fill over the places
/// the box can stand, in half-block steps, up as far as its step (2.1 blocks, so two) or down three.
#[test]
fn level_a_player_walks_the_generated_crypt_from_the_spawn_to_the_altar() {
    use std::collections::HashSet;
    use vox_core::generator::MarkerKind;
    let player = vox_core::body::Player::at(vox_core::Scale::Quarter);
    let (half, height, step) = (player.half, player.height.ceil() as i32, player.step_up.floor() as i32);
    assert_eq!((half, player.height, step), (1.2, 7.2, 2));
    for seed in 0..6 {
        let (d, _, w) = real_crypt(seed);
        let marks = vox_core::generator::Generator::markers(&d, [0, 0]);
        let at = |k: MarkerKind| marks.iter().find(|m| m.kind == k).unwrap().at;
        let (spawn, goal) = (at(MarkerKind::Spawn), at(MarkerKind::Goal));
        // the cells a box centred at half-blocks (`x2`, `z2`) with its feet at `y` overlaps
        let cells = |x2: i32, z2: i32| {
            let span = |v2: i32| ((v2 as f32 * 0.5 - half).floor() as i32)..=((v2 as f32 * 0.5 + half - 1e-3).floor() as i32);
            (span(x2), span(z2))
        };
        let free = |x2: i32, z2: i32, y: i32| {
            let (xs, zs) = cells(x2, z2);
            xs.into_iter().all(|x| zs.clone().all(|z| (y..y + height).all(|h| w.get([x, h, z]) == 0)))
        };
        let stand = |x2: i32, z2: i32, y: i32| {
            let (xs, zs) = cells(x2, z2);
            free(x2, z2, y) && xs.into_iter().any(|x| zs.clone().any(|z| w.get([x, y - 1, z]) != 0))
        };
        let start = (2 * spawn[0] as i32 + 1, 2 * spawn[2] as i32 + 1, spawn[1] as i32);
        assert!(stand(start.0, start.1, start.2), "seed {seed}: the spawn is not a place to stand");
        let mut seen = HashSet::from([start]);
        let mut queue = std::collections::VecDeque::from([start]);
        let mut reached = false;
        while let Some((x2, z2, y)) = queue.pop_front() {
            let (gx, gz) = (goal[0] as f32 + 0.5, goal[2] as f32 + 0.5);
            // the objective's radius is three blocks
            if ((x2 as f32 * 0.5 - gx).powi(2) + (z2 as f32 * 0.5 - gz).powi(2)).sqrt() <= 3.0 && (y - goal[1] as i32).abs() <= 1 {
                reached = true;
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (x2 + dx, z2 + dz);
                for ny in (y - 3..=y + step).rev() {
                    // the box is at the higher of the two heights while it moves over
                    if stand(nx, nz, ny) && free(nx, nz, y.max(ny)) {
                        if seen.insert((nx, nz, ny)) {
                            queue.push_back((nx, nz, ny));
                        }
                        break;
                    }
                }
            }
        }
        assert!(reached, "seed {seed}: a player cannot walk from the spawn {spawn:?} to the altar {goal:?} ({} places reached)", seen.len());
    }
}

/// Home's doorway to the Generated Crypt (planet.ron `entrances`): the landing tile puts one on dry
/// ground beside the hand-built Crypt's gate, and no other tile does.
#[test]
fn home_has_a_doorway_to_the_generated_crypt_beside_the_crypt_gate() {
    let worlds = worlds_dir();
    let home = Level::read_dir(&worlds.join("home")).unwrap();
    let (planet, _) = home.planet(&worlds).unwrap();
    let doors = planet.entrances_on([39, 154]);
    assert_eq!(doors.len(), 1, "one doorway on the landing tile");
    let d = &doors[0];
    assert_eq!(d.name, "dungeon-generated-0");
    assert!(matches!(&d.to, vox_core::entity::Dest::Dungeon { name, .. } if name == "generated"));
    assert!((d.at[0] - 200.5).abs() < 0.01 && (d.at[2] - 40.5).abs() < 0.01);
    // on the ground, not under it: the doorway's foot is one block above the natural column
    let col = planet.column(39 * 1024 + 200, 154 * 1024 + 40);
    assert!(col.water <= col.height, "dry land");
    assert_eq!(d.at[1], col.height as f32 + 1.0);
    assert!(planet.entrances_on([38, 154]).is_empty() && planet.entrances_on([40, 154]).is_empty());
}

/// Every one of Lanternford's people stands where a player could: air at their feet and head (a
/// character stands 7 blocks, 1.8 m, so 8 cells of air are checked) and something solid under them,
/// on the city's own blocks laid over the flattened ground (its floor, -1, is the ground's top).
#[test]
fn lanternfords_people_stand_on_its_ground_with_room_over_their_heads() {
    let city = Level::read_dir(&worlds_dir().join("lanternford")).unwrap();
    let palette = palette();
    let people: Vec<_> = city
        .components()
        .into_iter()
        .filter_map(|c| match c {
            Component::Agent(a) => Some(a),
            _ => None,
        })
        .collect();
    assert!(people.len() >= 40, "{} people", people.len());
    for a in &people {
        let c = a.home.map(|v| v.floor() as i32);
        let mut w = World::new(Bounds { lo: [c[0] - 2, c[1] - 3, c[2] - 2], hi: [c[0] + 3, c[1] + 10, c[2] + 3] }, palette.len() as u16);
        city.overlay(&mut w, &palette, [0, 0, 0]).unwrap();
        // the ground under the city is the planet's, flattened to the floor: at the floor or below
        let under = if c[1] - 1 <= -1 { 1 } else { w.get([c[0], c[1] - 1, c[2]]) };
        assert!(under != 0, "{} at {:?} stands on nothing", a.def, a.home);
        for dy in 0..8 {
            assert_eq!(w.get([c[0], c[1] + dy, c[2]]), 0, "{} at {:?}: a block {dy} up", a.def, a.home);
        }
    }
}
