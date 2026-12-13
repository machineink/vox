use crate::world::*;
use vox_format::level::Level;

const BLOCKS: &str = include_str!("../../../../../data/blocks.json");
const YARD: &str = include_str!("../../../../../data/levels/yard.json");

/// The yard as a folder, with `change` applied to its JSON first.
fn yard_with(change: impl FnOnce(&mut serde_json::Value)) -> Arc<Level> {
    let mut v: serde_json::Value = serde_json::from_str(YARD).unwrap();
    change(&mut v);
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let levels = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/levels");
    let folder = Level::from_json_with_agents(&v.to_string(), &palette, &levels.join("yard.scripts"), &levels.join("yard.agents")).unwrap();
    Arc::new(folder)
}

/// Opens the world at `db` seeded from `level` (a folder), as a world that is started again
/// with the same database reads it.
fn open(db: &std::path::Path, level: &Arc<Level>) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db.to_str().unwrap(), palette);
    c.name = "synced".into();
    c.seed_world = Some(level.clone());
    WorldState::open(c).unwrap()
}

/// A new database path for one test, with nothing at it.
fn db_for(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-level-sync-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p
}

/// An owner's edit of one key of the Settings entity, saved (as an edit, with its own number).
fn owner_sets(s: &mut WorldState, key: &str, value: serde_json::Value) {
    let (id, json) = s
        .entities
        .map
        .iter()
        .find_map(|(id, (_, c))| match c {
            Component::Settings(st) => Some((*id, st.json.clone())),
            _ => None,
        })
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v[key] = value;
    s.seq += 1;
    let seq = s.seq;
    s.entities.put(seq, 0, "owner".into(), None, Some(id), Component::Settings(Settings { json: v.to_string() })).unwrap();
    s.flush().unwrap();
}

fn portal_named(s: &WorldState, name: &str) -> bool {
    s.entities.map.values().any(|(_, c)| matches!(c, Component::Portal(p) if p.name == name))
}

fn portal_count(s: &WorldState) -> usize {
    s.entities.map.values().filter(|(_, c)| matches!(c, Component::Portal(_))).count()
}

/// The yard with a new key in its settings and a new doorway.
fn yard_changed() -> Arc<Level> {
    yard_with(|v| {
        v["world"]["test_mark"] = serde_json::json!(1);
        v["world"]["portals"].as_array_mut().unwrap().push(serde_json::json!({
            "name": "new door", "at": [0, 0, 5], "level": "yard", "url": ":7781", "arrive": [1, 0, 1]
        }));
    })
}

#[test]
fn a_changed_level_reaches_a_saved_world() {
    let db = db_for("changed");
    let yard = yard_with(|_| {});
    let before = portal_count(&open(&db, &yard));
    // the owner's own key is in the stored settings before the level changes
    let mut s = open(&db, &yard);
    owner_sets(&mut s, "owner_mark", serde_json::json!(true));
    drop(s);

    let s = open(&db, &yard_changed());
    let set: serde_json::Value = serde_json::from_str(&s.settings_now()).unwrap();
    assert_eq!(set["test_mark"], serde_json::json!(1), "the level's new key is taken");
    assert_eq!(set["owner_mark"], serde_json::json!(true), "the owner's key stays");
    assert!(portal_named(&s, "new door"), "the level's new doorway is there");
    assert_eq!(portal_count(&s), before + 1, "nothing else is added or removed");
}

#[test]
fn an_owner_edit_stands_when_the_level_is_unchanged() {
    let db = db_for("owner");
    let mut s = open(&db, &yard_changed());
    // the owner sets the level's own key to another value, and the same level is opened again
    owner_sets(&mut s, "test_mark", serde_json::json!(2));
    let seq = s.seq;
    drop(s);

    let s = open(&db, &yard_changed());
    let set: serde_json::Value = serde_json::from_str(&s.settings_now()).unwrap();
    assert_eq!(set["test_mark"], serde_json::json!(2), "the level's old value is not put back");
    assert_eq!(s.seq, seq, "an open with the same level is no edit");
}

#[test]
fn a_fresh_seed_stores_the_level_hash() {
    let db = db_for("fresh");
    let yard = yard_with(|_| {});
    let s = open(&db, &yard);
    let stored: String = s.db.query_row("SELECT value FROM meta WHERE key = 'level_hash'", [], |r| r.get(0)).unwrap();
    assert_eq!(stored, level_hash_of(&yard));
    let seq = s.seq;
    drop(s);

    let s = open(&db, &yard);
    assert_eq!(s.seq, seq, "a reopen with the same level changes nothing");
}

/// The yard with one doorway named "new door" that arrives at `arrive`.
fn yard_with_door(arrive: [i32; 3]) -> Arc<Level> {
    yard_with(move |v| {
        v["world"]["portals"].as_array_mut().unwrap().push(serde_json::json!({
            "name": "new door", "at": [0, 0, 5], "level": "yard", "url": ":7781", "arrive": arrive
        }));
    })
}

fn stored_portal(s: &WorldState, name: &str) -> Portal {
    s.entities
        .map
        .values()
        .find_map(|(_, c)| match c {
            Component::Portal(p) if p.name == name => Some(p.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_changed_key_is_replaced_whole() {
    let db = db_for("replaced");
    drop(open(&db, &yard_with(|v| v["world"]["respawn"] = serde_json::json!({"at": [1, 2, 3], "extra": true}))));
    let s = open(&db, &yard_with(|v| v["world"]["respawn"] = serde_json::json!({"at": [4, 5, 6]})));
    let set: serde_json::Value = serde_json::from_str(&s.settings_now()).unwrap();
    assert_eq!(set["respawn"], serde_json::json!({"at": [4, 5, 6]}), "the level's object replaces the stored one whole");
}

#[test]
fn a_same_name_portal_is_replaced_and_keeps_its_key() {
    let db = db_for("portal_key");
    drop(open(&db, &yard_with_door([1, 0, 1])));
    // the directory gave the stored doorway a key
    let mut s = open(&db, &yard_with_door([1, 0, 1]));
    let (id, mut p) = s
        .entities
        .map
        .iter()
        .find_map(|(id, (_, c))| match c {
            Component::Portal(p) if p.name == "new door" => Some((*id, p.clone())),
            _ => None,
        })
        .unwrap();
    p.key = Some(77);
    s.seq += 1;
    let seq = s.seq;
    s.entities.put(seq, 0, "owner".into(), None, Some(id), Component::Portal(p)).unwrap();
    s.flush().unwrap();
    let count = portal_count(&s);
    drop(s);

    let s = open(&db, &yard_with_door([2, 0, 2]));
    let stored = stored_portal(&s, "new door");
    assert_eq!(stored.key, Some(77), "the directory's key stays");
    let want = yard_with_door([2, 0, 2]).components().into_iter().find_map(|c| match c {
        Component::Portal(p) if p.name == "new door" => Some(p),
        _ => None,
    });
    assert_eq!(Some(stored.to), want.map(|p| p.to), "the level's new contents are there");
    assert_eq!(portal_count(&s), count, "a same-name portal is replaced, not added");
}

#[test]
fn a_level_with_settings_too_big_for_an_entity_is_not_taken() {
    let db = db_for("too_big");
    // the owner's stored settings are near the cap; a level key of the same size would take the
    // merge past it (a level's own settings are checked on their own, so each part is under)
    let mut s = open(&db, &yard_with(|_| {}));
    owner_sets(&mut s, "owner_big", serde_json::json!("y".repeat(10_000)));
    drop(s);
    let big = "x".repeat(10_000);
    let s = open(&db, &yard_with(move |v| v["world"]["huge"] = serde_json::json!(big)));
    let set: serde_json::Value = serde_json::from_str(&s.settings_now()).unwrap();
    assert!(set.get("huge").is_none(), "the level's settings past the cap are not taken");
    assert_eq!(set["owner_big"].as_str().map(str::len), Some(10_000), "the owner's key stays");
    drop(s);
    // the world's Settings entity is still there and loads
    let s = open(&db, &yard_with(|_| {}));
    assert!(serde_json::from_str::<serde_json::Value>(&s.settings_now()).is_ok());
}

#[test]
fn a_world_from_before_entities_takes_the_level_once() {
    let db = db_for("legacy");
    let s = open(&db, &yard_with(|_| {}));
    // the rows and marks of entities are removed, as a world from before them has none
    s.db.execute_batch("DELETE FROM entities; DELETE FROM entity_edits; DELETE FROM meta WHERE key IN ('entities_seeded', 'level_hash');").unwrap();
    drop(s);

    let s = open(&db, &yard_changed());
    let set: serde_json::Value = serde_json::from_str(&s.settings_now()).unwrap();
    assert_eq!(set["test_mark"], serde_json::json!(1), "the level's key is taken once");
    assert!(portal_named(&s, "new door"), "the level's doorway is taken once");
}

/// The waypoints of `s`: id, name and place.
fn waypoints_of(s: &WorldState) -> Vec<(EntityId, String, [f32; 3])> {
    s.entities
        .map
        .iter()
        .filter_map(|(id, (_, c))| match c {
            Component::Waypoint(w) => Some((*id, w.name.clone(), w.at)),
            _ => None,
        })
        .collect()
}

/// A level's new waypoint reaches a saved world, and a moved one is replaced in place: the same
/// entity, so who found it keeps it (docs/design/waypoints.md).
#[test]
fn a_levels_waypoints_reach_a_saved_world_by_name() {
    let db = db_for("waypoints");
    let with_well = |at: [f32; 3]| yard_with(move |v| v["world"]["waypoints"] = serde_json::json!([{"name": "Well", "at": at}]));
    drop(open(&db, &yard_with(|_| {})));
    let s = open(&db, &with_well([4.5, 1.0, 4.5]));
    let first = waypoints_of(&s);
    assert_eq!(first.iter().map(|(_, n, at)| (n.as_str(), *at)).collect::<Vec<_>>(), [("Well", [4.5, 1.0, 4.5])]);
    drop(s);
    let s = open(&db, &with_well([8.5, 1.0, 4.5]));
    let moved = waypoints_of(&s);
    assert_eq!(moved, vec![(first[0].0, "Well".to_string(), [8.5, 1.0, 4.5])], "the same entity, moved");
}
