//! Characters the game no longer has: whoever was one becomes Blue, the main character, and keeps
//! what they wear. Runs at every start and changes nothing once nobody is left to change.

use rusqlite::{Connection, params};
use vox_dist::look::{STAND_IN, is_retired};

/// Gives every account whose character is gone the stand-in. Returns how many changed.
pub(crate) fn replace(db: &Connection) -> Result<usize, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let models: Vec<String> = {
        let mut q = db.prepare("SELECT DISTINCT model FROM characters").map_err(e)?;
        let rows = q.query_map([], |r| r.get(0)).map_err(e)?;
        rows.collect::<Result<_, _>>().map_err(e)?
    };
    let mut changed = 0;
    for model in models.iter().filter(|m| is_retired(m)) {
        changed += db.execute("UPDATE characters SET model = ?1 WHERE model = ?2", params![STAND_IN, model]).map_err(e)?;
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
             INSERT INTO characters VALUES (1, 'models/scene_all.glb', '[\"cowboy\"]', 0), (2, 'models/dog.glb', '[]', 0),
                 (3, 'models/senator_bob.glb', '[]', 0);",
        )
        .unwrap();
        assert_eq!(replace(&db).unwrap(), 2);
        let row = |id: i64| db.query_row("SELECT model, wear FROM characters WHERE account = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap();
        assert_eq!(row(1), ("models/blue.glb".into(), "[\"cowboy\"]".into()));
        assert_eq!(row(2), ("models/dog.glb".into(), "[]".into()));
        assert_eq!(row(3).0, "models/blue.glb");
        assert_eq!(replace(&db).unwrap(), 0, "a second start changes nothing");
    }
}
