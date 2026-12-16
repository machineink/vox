//! The tiles of a planet that keep no settlements or villages: lists filled once from the tiles already
//! made, so a building is never cut at a stored chunk (`docs/design/planet-settlements.md` section 5,
//! `docs/design/world-generators.md` step 8).

/// The tiles of a planet that keep no settlements (`docs/design/planet-settlements.md`, section 5):
/// the tiles made before settlements existed, which must not get a building cut at a stored chunk.
/// The table `settlement_skip` in the tile list is filled once, from the table `tiles`, the first
/// time it is made; later starts only read it, so a tile made after that is not skipped. A list
/// that can't be read is an error, and the caller turns settlements off rather than guess.
pub fn load_settlement_skip(path: &std::path::Path) -> Result<Vec<[i32; 2]>, String> {
    load_skip(path, "settlement_skip")
}

/// The tiles of a planet that keep no villages or towns (generator 5, `docs/design/world-generators.md`
/// step 8): every tile made when generator 5 was first used, so the ground under a player's edit
/// never changes. The table `village_skip` is filled once from the table `tiles`, as
/// [`load_settlement_skip`] fills its own; a tile made after that may gain a village, and keeps it.
pub fn load_village_skip(path: &std::path::Path) -> Result<Vec<[i32; 2]>, String> {
    load_skip(path, "village_skip")
}

/// The tiles in `table` (`settlement_skip` or `village_skip`), made once from the table `tiles`.
fn load_skip(path: &std::path::Path, table: &str) -> Result<Vec<[i32; 2]>, String> {
    let mut db =
        rusqlite::Connection::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // the same table `Atlas::record` makes, so a fresh list is one this build can fill
    db.execute(
        "CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)",
        [],
    )
    .map_err(|e| e.to_string())?;
    let existed: bool = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !existed {
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            &format!("CREATE TABLE {table} (i INTEGER, j INTEGER, PRIMARY KEY (i, j))"),
            [],
        )
        .map_err(|e| e.to_string())?;
        let ids = {
            let mut stmt = tx
                .prepare("SELECT id FROM tiles")
                .map_err(|e| e.to_string())?;
            stmt.query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };
        for id in ids {
            match tile_of_id(&id) {
                Some([i, j]) => {
                    tx.execute(
                        &format!("INSERT OR IGNORE INTO {table} (i, j) VALUES (?1, ?2)"),
                        rusqlite::params![i, j],
                    )
                    .map_err(|e| e.to_string())?;
                }
                None => tracing::warn!(
                    "vox-host: {}: the tile {id} has no tile index; it keeps no settlement skip",
                    path.display()
                ),
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    let mut stmt = db
        .prepare(&format!("SELECT i, j FROM {table} ORDER BY i, j"))
        .map_err(|e| e.to_string())?;
    let tiles = stmt
        .query_map([], |r| Ok([r.get::<_, i32>(0)?, r.get::<_, i32>(1)?]))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(tiles)
}

/// The tile index an id names: `atlas-<name>-<i>-<j>` (`vox_core::terrain::tile_id`). The name may
/// hold dashes; the last two parts are the indices.
fn tile_of_id(id: &str) -> Option<[i32; 2]> {
    let mut parts = id.rsplitn(3, '-');
    let j = parts.next()?.parse().ok()?;
    let i = parts.next()?.parse().ok()?;
    Some([i, j])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first start copies the tiles made so far into `settlement_skip`; a tile made after that
    /// is not added, on this start or the next (planet-settlements.md, section 5).
    #[test]
    fn settlement_skip_copies_the_made_tiles_once() {
        let dir = std::env::temp_dir().join(format!("vox-host-skip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atlas-home.db");
        let made = |id: &str| {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute(
                "CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)",
                [],
            )
            .unwrap();
            db.execute(
                "INSERT OR IGNORE INTO tiles (id, made) VALUES (?1, 0)",
                [id],
            )
            .unwrap();
        };
        made("atlas-home-0-0");
        made("atlas-home-3-1");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        made("atlas-home-2-2");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The village list is its own table: tiles made after the settlement list was filled, but before
    /// generator 5 first read its own, are in it (their edits are protected), and a tile made after
    /// that is not.
    #[test]
    fn village_skip_is_filled_once_apart_from_the_settlement_list() {
        let dir = std::env::temp_dir().join(format!("vox-host-vskip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atlas-home.db");
        let made = |id: &str| {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute(
                "CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)",
                [],
            )
            .unwrap();
            db.execute(
                "INSERT OR IGNORE INTO tiles (id, made) VALUES (?1, 0)",
                [id],
            )
            .unwrap();
        };
        made("atlas-home-0-0");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0]]);
        made("atlas-home-3-1");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0]]);
        assert_eq!(load_village_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        made("atlas-home-2-2");
        assert_eq!(load_village_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A list that doesn't exist yet gets an empty skip list, and a tile made after that is not
    /// copied in. A file that isn't a database is an error (the caller then keeps settlements off).
    #[test]
    fn settlement_skip_of_a_fresh_or_broken_list() {
        let dir = std::env::temp_dir().join(format!("vox-host-skip-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atlas-home.db");
        assert!(load_settlement_skip(&path).unwrap().is_empty());
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute(
                "INSERT INTO tiles (id, made) VALUES ('atlas-home-1-1', 0)",
                [],
            )
            .unwrap();
        }
        assert!(load_settlement_skip(&path).unwrap().is_empty());
        let broken = dir.join("atlas-broken.db");
        std::fs::write(&broken, "not a database").unwrap();
        assert!(load_settlement_skip(&broken).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tile_ids_give_their_indices() {
        assert_eq!(tile_of_id("atlas-home-3-1"), Some([3, 1]));
        assert_eq!(tile_of_id("atlas-my-world-12-0"), Some([12, 0]));
        assert_eq!(tile_of_id("atlas-home-x-1"), None);
        assert_eq!(tile_of_id("atlas-home"), None);
    }
}
