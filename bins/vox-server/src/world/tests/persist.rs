//! The scripts and trigger states kept in the world's SQLite (scripting.md, Persistence):
//! they reopen as they were, orphans go, the caps hold, and an old database opens.

use crate::world::*;
use crate::entities::{MAX_LAST_ERROR, MAX_SCRIPTS, MAX_STATE_DATA, MAX_STATES};
use vox_core::trigger::{MAX_OFF, On, Trigger, Watch};

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-persist-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

fn open(db: &str) -> WorldState {
    let mut c = Config::new(db, vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

fn trigger(name: &str, owner: Option<u64>, enabled: bool) -> Trigger {
    Trigger {
        name: name.into(),
        watch: Watch::Box { min: [0, 0, 0], max: [1, 1, 1] },
        on: vec![On::Enter],
        script: [0; 16],
        func: "on_enter".into(),
        params: "{}".into(),
        owner,
        enabled,
        off: None,
    }
}

/// A trigger entity, as the world holds it (no edit number of its own).
fn put_trigger(s: &mut WorldState, name: &str) -> EntityId {
    s.entities.put(1, 0, "t".into(), None, None, Component::Trigger(trigger(name, Some(7), true))).unwrap()
}

fn row_count(path: &str, key: &str) -> i64 {
    let c = rusqlite::Connection::open(path).unwrap();
    c.query_row("SELECT COUNT(*) FROM trigger_state WHERE key = ?1", [key], |r| r.get(0)).unwrap()
}

#[test]
fn persist_keeps_scripts_trigger_states_and_the_script_tick() {
    let path = db("keeps");
    let source = b"function on_enter() end\n";
    let (id, name);
    {
        let mut s = open(&path);
        id = put_trigger(&mut s, "door");
        name = s.scripts.add_script(source).unwrap();
        s.scripts.set_state(&format!("e{}", id.0), "{\"n\":2}", Some("bad call"), Some("ran out of time")).unwrap();
        s.scripts.set_state("p1/bell/3", "{}", None, None).unwrap();
        s.script_tick = 7;
        s.flush().unwrap();
    }
    let s = open(&path);
    assert_eq!(s.scripts.script(&name), Some("function on_enter() end\n"));
    assert_eq!(name, vox_format::script::hash(source).0, "the name is the hash of the source");
    assert_eq!(
        s.scripts.state(&format!("e{}", id.0)),
        Some(&entities::TriggerState {
            data: "{\"n\":2}".into(),
            last_error: Some("bad call".into()),
            off: Some("ran out of time".into()),
        })
    );
    assert!(s.scripts.state("p1/bell/3").is_some(), "a pack's state was dropped");
    assert_eq!(s.script_tick, 7, "the script tick was not kept");
}

#[test]
fn persist_prunes_orphans_at_each_flush_and_at_open() {
    let path = db("orphans");
    let (gone, kept);
    {
        let mut s = open(&path);
        gone = put_trigger(&mut s, "gone");
        kept = put_trigger(&mut s, "kept");
        s.scripts.set_state(&format!("e{}", gone.0), "{}", None, None).unwrap();
        s.scripts.set_state(&format!("e{}", kept.0), "{}", None, None).unwrap();
        s.scripts.set_state("p2/x/9", "{}", None, None).unwrap();
        s.flush().unwrap();
        // the entity goes: its row is pruned by the flush that writes the removal
        s.entities.remove(2, 0, "t".into(), None, gone);
        s.flush().unwrap();
        assert!(s.scripts.state(&format!("e{}", gone.0)).is_none(), "the orphan was kept in memory");
        assert_eq!(row_count(&path, &format!("e{}", gone.0)), 0, "the orphan's row was kept");
    }
    {
        let s = open(&path);
        assert!(s.scripts.state(&format!("e{}", kept.0)).is_some(), "a live trigger's state was pruned");
        assert!(s.scripts.state("p2/x/9").is_some(), "a pack's row was pruned");
    }
    // a row whose entity was never there is pruned at open, and its row is deleted then
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute("INSERT OR REPLACE INTO trigger_state(key, data, last_error, off) VALUES ('e999', '{}', NULL, NULL)", []).unwrap();
    }
    let s = open(&path);
    assert!(s.scripts.state("e999").is_none(), "an orphan survived the open");
    assert_eq!(row_count(&path, "e999"), 0, "an orphan's row survived the open");
}

#[test]
fn persist_caps_hold_for_states_scripts_and_error_text() {
    let path = db("caps");
    let mut s = open(&path);
    for i in 0..MAX_STATES {
        s.scripts.set_state(&format!("p1/t/{i}"), "{}", None, None).unwrap();
    }
    assert!(s.scripts.set_state("p1/t/extra", "{}", None, None).is_err(), "a row past the cap was kept");
    assert!(s.scripts.state("p1/t/extra").is_none());
    s.scripts.set_state("p1/t/0", "{\"again\":1}", None, None).unwrap();
    assert_eq!(s.scripts.state("p1/t/0").unwrap().data, "{\"again\":1}", "an existing row could not change");

    let big = "d".repeat(MAX_STATE_DATA + 1);
    assert!(s.scripts.set_state("p1/t/0", &big, None, None).is_err(), "data over 4 KiB was kept");
    s.scripts.set_state("p1/t/0", &"d".repeat(MAX_STATE_DATA), None, None).unwrap();

    s.scripts.set_state("p1/t/0", "{}", Some(&"e".repeat(MAX_LAST_ERROR + 50)), None).unwrap();
    assert_eq!(s.scripts.state("p1/t/0").unwrap().last_error.as_ref().unwrap().chars().count(), MAX_LAST_ERROR);
    assert!(s.scripts.set_state("p1/t/0", "{}", None, Some(&"o".repeat(MAX_OFF + 1))).is_err(), "an off reason over the cap was kept");

    for i in 0..MAX_SCRIPTS {
        s.scripts.add_script(format!("-- script {i}\n").as_bytes()).unwrap();
    }
    assert!(s.scripts.add_script(b"-- one too many\n").is_err(), "a script past the cap was kept");
    assert!(s.scripts.add_script(b"-- script 0\n").is_ok(), "a script already held was refused");
    assert!(s.scripts.add_script(b"a\0b").is_err(), "a script with a NUL was kept");
    assert!(s.scripts.add_script(&vec![b'a'; vox_format::script::MAX_SCRIPT + 1]).is_err(), "a script over the size cap was kept");
}

#[test]
fn persist_an_old_database_without_the_tables_opens() {
    let path = db("old");
    drop(open(&path));
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("DROP TABLE scripts; DROP TABLE trigger_state;").unwrap();
    }
    {
        let mut s = open(&path);
        assert!(s.scripts.state("p1/a/1").is_none());
        s.scripts.set_state("p1/a/1", "{}", None, None).unwrap();
        s.flush().unwrap();
    }
    let s = open(&path);
    assert!(s.scripts.state("p1/a/1").is_some(), "the new table did not keep its row");
}

/// A snapshot names the world's scripts, and a restore puts them back: a script removed after
/// the snapshot comes back, one added after it goes. The rows follow, and a reopen keeps them.
#[test]
fn snapshot_keeps_scripts_through_a_restore() {
    let dir = std::env::temp_dir().join(format!("vox-snap-scripts-{}", std::process::id())).join("restore");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("w.db");
    let cfg = || {
        let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
        c.name = "unit".into();
        c.snapshots = Some(dir.join("snaps"));
        c
    };
    let rows = || -> i64 {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.query_row("SELECT COUNT(*) FROM scripts", [], |r| r.get(0)).unwrap()
    };
    let mut s = WorldState::open(cfg()).unwrap();
    let a = s.scripts.add_script(b"-- a\n").unwrap();
    s.flush().unwrap();
    s.snapshot().unwrap();
    let first = s.snap_prev.clone().expect("a snapshot");
    assert_eq!(first.scripts, vec![vox_format::Hash(a)], "the snapshot names the script");
    // `a` is removed after the snapshot, and written
    s.scripts.replace_scripts(&std::collections::BTreeMap::new()).unwrap();
    s.flush().unwrap();
    assert_eq!(rows(), 0, "the removed script's row was kept");
    // `b` is added after the snapshot
    let b = s.scripts.add_script(b"-- b\n").unwrap();
    s.flush().unwrap();
    assert_eq!(rows(), 1);
    s.restore(&Restore::Snapshot(first.id.clone())).unwrap();
    assert_eq!(s.scripts.held(), vec![a], "the removed script came back and the added one went");
    assert!(s.scripts.script(&b).is_none());
    assert_eq!(rows(), 1, "the table holds the restored set");
    drop(s);
    let s = WorldState::open(cfg()).unwrap();
    assert_eq!(s.scripts.held(), vec![a], "a reopened world keeps the restored scripts");
}
