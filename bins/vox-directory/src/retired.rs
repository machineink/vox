//! Characters the game no longer has: whoever was one becomes Blue, the main character, and keeps
//! what they wear. Runs at every start and changes nothing once nobody is left to change.

use rusqlite::{Connection, params};

/// The models that are gone (`scene_all` was the first main character, removed on 2026-12-30).
const RETIRED: [&str; 1] = ["models/scene_all.glb"];
/// Who they become.
const STAND_IN: &str = "models/blue.glb";

/// Gives every account whose character is gone the stand-in. Returns how many changed.
pub(crate) fn replace(db: &Connection) -> Result<usize, String> {
    let mut changed = 0;
    for model in RETIRED {
        changed += db.execute("UPDATE characters SET model = ?1 WHERE model = ?2", params![STAND_IN, model]).map_err(|e| e.to_string())?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retired_character_becomes_blue_and_keeps_what_they_wear() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE characters (account INTEGER PRIMARY KEY, model TEXT NOT NULL, wear TEXT NOT NULL, updated INTEGER NOT NULL);
             INSERT INTO characters VALUES (1, 'models/scene_all.glb', '[\"cowboy\"]', 0), (2, 'models/dog.glb', '[]', 0);",
        )
        .unwrap();
        assert_eq!(replace(&db).unwrap(), 1);
        let row = |id: i64| db.query_row("SELECT model, wear FROM characters WHERE account = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap();
        assert_eq!(row(1), ("models/blue.glb".into(), "[\"cowboy\"]".into()));
        assert_eq!(row(2), ("models/dog.glb".into(), "[]".into()));
        assert_eq!(replace(&db).unwrap(), 0, "a second start changes nothing");
    }

    #[test]
    fn the_catalogue_has_the_stand_in_and_nobody_retired() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../../../data/characters.json")).unwrap();
        let has = |m: &str| c["characters"].as_array().unwrap().iter().any(|c| c["model"] == m);
        assert!(has(STAND_IN));
        assert!(!RETIRED.iter().any(|m| has(m)));
    }
}
