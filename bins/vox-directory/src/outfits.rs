//! Cats in outfits, given their outfit once (docs/design/wearable-outfits.md section 4.4).
//!
//! A cat used to be a cat in a coat: the character's model was `models/cat_<name>.glb` and the
//! coat came with the model. Now the coat is a body item (`outfit_<name>`) and its hat is
//! `<name>_hat`. Each account that was such a cat, and wears no body item, gets the outfit put
//! on and its hat too, if its hat place is empty, so nobody loses their look. The counter
//! [`MARK`] says it is done, so it runs once.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

/// The counter that records the migration (its value is 1 once done).
const MARK: &str = "outfits_from_cats";
/// The most things one character wears: one in each of six places.
const WEAR_MAX: usize = 6;

/// Puts each cat's outfit (and its hat) on the accounts that were that cat and wore no body item.
/// Returns how many characters changed. `wardrobe` is the catalogue's items (`wardrobe.json`).
pub(crate) fn migrate(db: &Connection, wardrobe: &[Value]) -> Result<usize, String> {
    let e = |e: rusqlite::Error| e.to_string();
    if db.query_row("SELECT value FROM counters WHERE name = ?1", [MARK], |r| r.get::<_, i64>(0)).optional().map_err(e)?.is_some() {
        return Ok(0);
    }
    let is = |id: &str, slot: &str| {
        wardrobe.iter().any(|i| i.get("id").and_then(Value::as_str) == Some(id) && i.get("slot").and_then(Value::as_str) == Some(slot))
    };
    // no outfit in this catalogue: nothing to put on, and the mark stays unset so a later run that
    // has the outfits does the work
    let has_outfit = wardrobe.iter().any(|i| i.get("slot").and_then(Value::as_str) == Some("body") && i.get("id").and_then(Value::as_str).is_some_and(|id| id.starts_with("outfit_")));
    if !has_outfit {
        return Ok(0);
    }
    // a pack's item (an id with '@') is not a built-in wardrobe id: that character is left alone
    let built_in = |id: &str| wardrobe.iter().any(|i| i.get("id").and_then(Value::as_str) == Some(id));
    let rows = {
        let mut q = db.prepare("SELECT account, model, wear FROM characters").map_err(e)?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)?
    };
    let tx = db.unchecked_transaction().map_err(e)?;
    let mut changed = 0;
    for (account, model, wear) in rows {
        let Some(name) = model.strip_prefix("models/cat_").and_then(|m| m.strip_suffix(".glb")) else { continue };
        // a wear that does not parse is left as it is
        let Ok(mut worn) = serde_json::from_str::<Vec<String>>(&wear) else { continue };
        if worn.iter().any(|w| !built_in(w)) {
            continue;
        }
        let outfit = format!("outfit_{name}");
        if !is(&outfit, "body") || worn.iter().any(|w| is(w.as_str(), "body")) {
            continue;
        }
        // no room for the outfit: leave the character as it is
        if worn.len() >= WEAR_MAX {
            continue;
        }
        worn.push(outfit);
        let hat = format!("{name}_hat");
        if worn.len() < WEAR_MAX && is(&hat, "hat") && !worn.iter().any(|w| is(w.as_str(), "hat")) {
            worn.push(hat);
        }
        let wear = serde_json::to_string(&worn).map_err(|e| e.to_string())?;
        tx.execute("UPDATE characters SET wear = ?2 WHERE account = ?1", params![account, wear]).map_err(e)?;
        changed += 1;
    }
    tx.execute("INSERT INTO counters (name, value) VALUES (?1, 1)", [MARK]).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's own wardrobe, so the slots are the real ones.
    const WARDROBE: &str = include_str!("../../../data/wardrobe.json");

    fn wardrobe() -> Vec<Value> {
        serde_json::from_str::<Value>(WARDROBE).unwrap()["items"].as_array().unwrap().clone()
    }

    fn make_db(rows: &[(i64, &str, &str)]) -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE characters (account INTEGER PRIMARY KEY, model TEXT NOT NULL, wear TEXT NOT NULL,
                 updated INTEGER NOT NULL);
             CREATE TABLE counters (name TEXT PRIMARY KEY, value INTEGER NOT NULL);",
        )
        .unwrap();
        for (account, model, wear) in rows {
            db.execute("INSERT INTO characters (account, model, wear, updated) VALUES (?1, ?2, ?3, 0)", params![account, model, wear]).unwrap();
        }
        db
    }

    fn wear(db: &Connection, account: i64) -> Vec<String> {
        let w: String = db.query_row("SELECT wear FROM characters WHERE account = ?1", [account], |r| r.get(0)).unwrap();
        serde_json::from_str(&w).unwrap()
    }

    #[test]
    fn a_chef_cat_gets_its_outfit_and_hat() {
        let db = make_db(&[(1, "models/cat_chef.glb", "[]")]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(wear(&db, 1), ["outfit_chef", "chef_hat"]);
    }

    #[test]
    fn a_cowboy_cat_keeps_its_hat_and_gets_only_the_outfit() {
        let db = make_db(&[(2, "models/cat_cowboy.glb", r#"["cowboy_hat"]"#)]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(wear(&db, 2), ["cowboy_hat", "outfit_cowboy"]);
    }

    #[test]
    fn a_cat_already_in_a_body_item_is_untouched() {
        let db = make_db(&[(3, "models/cat_chef.glb", r#"["outfit_pirate"]"#)]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(0));
        assert_eq!(wear(&db, 3), ["outfit_pirate"]);
    }

    #[test]
    fn a_plain_cat_is_untouched() {
        let db = make_db(&[(4, "models/cat.glb", "[]")]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(0));
        assert_eq!(wear(&db, 4), Vec::<String>::new());
    }

    #[test]
    fn a_wear_that_does_not_parse_is_skipped() {
        let db = make_db(&[(5, "models/cat_chef.glb", "not json")]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(0));
    }

    #[test]
    fn the_outfit_fits_within_six_things() {
        // five hats worn: the outfit fits as the sixth, the hat place is full so no hat is added
        let db = make_db(&[(6, "models/cat_chef.glb", r#"["halo","cone","wizard","beanie","yuzu"]"#)]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(wear(&db, 6), ["halo", "cone", "wizard", "beanie", "yuzu", "outfit_chef"]);
        // six things worn already: nothing is added
        let db = make_db(&[(7, "models/cat_chef.glb", r#"["halo","cone","wizard","beanie","yuzu","santa"]"#)]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(0));
        assert_eq!(wear(&db, 7).len(), 6);
    }

    fn marked(db: &Connection) -> i64 {
        db.query_row("SELECT COUNT(*) FROM counters WHERE name = ?1", [MARK], |r| r.get(0)).unwrap()
    }

    #[test]
    fn no_outfits_in_the_catalogue_leaves_the_mark_unset() {
        let db = make_db(&[(9, "models/cat_chef.glb", "[]")]);
        let without: Vec<Value> = wardrobe().into_iter().filter(|i| i.get("id").and_then(Value::as_str).is_none_or(|id| !id.starts_with("outfit_"))).collect();
        assert_eq!(migrate(&db, &without), Ok(0));
        assert_eq!(marked(&db), 0);
        assert_eq!(wear(&db, 9), Vec::<String>::new());
        // a later run with the outfits does the work, once
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(marked(&db), 1);
        assert_eq!(wear(&db, 9), ["outfit_chef", "chef_hat"]);
    }

    #[test]
    fn a_character_wearing_a_pack_item_is_skipped() {
        let db = make_db(&[(10, "models/cat_chef.glb", r#"["chef_hat@0a1b2c"]"#), (11, "models/cat_chef.glb", "[]")]);
        // only the built-in cat is given its outfit; the pack item's character is left as it is
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(wear(&db, 10), ["chef_hat@0a1b2c"]);
        assert_eq!(wear(&db, 11), ["outfit_chef", "chef_hat"]);
    }

    #[test]
    fn a_second_run_changes_nothing() {
        let db = make_db(&[(8, "models/cat_chef.glb", "[]")]);
        assert_eq!(migrate(&db, &wardrobe()), Ok(1));
        assert_eq!(migrate(&db, &wardrobe()), Ok(0));
        assert_eq!(wear(&db, 8), ["outfit_chef", "chef_hat"]);
    }
}
