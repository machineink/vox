//! What agents remember about players (docs/design/ai-navigation.md section 5, "Memory"): a
//! dialogue's `remember` and `forget` effects set flags kept per agent def and account in the
//! world's own database, table `agent_memory`, written in the world's flush. Guests are kept in
//! memory for their visit only. A row unused for [`EXPIRE_SECS`] is deleted at open, and a world
//! keeps at most [`MAX_ROWS`] rows, the least recently used dropped first. The rows are not part of
//! the world's snapshots: restoring blocks does not undo what NPCs remember. Rows name accounts by
//! id, never by name.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, params};
use vox_core::dialogue::{MAX_FLAGS, is_name};

/// A row unused this long is deleted at open: 180 days.
pub(crate) const EXPIRE_SECS: u64 = 180 * 24 * 3600;
/// The most rows a world keeps; past it the least recently used go first.
pub(crate) const MAX_ROWS: usize = 65_536;
/// The most bytes of a row's flags column read back (32 flags of 32 bytes, as JSON).
const MAX_FLAGS_BYTES: usize = 4096;

/// Who an agent remembers: an account, or a guest for this visit (by player id).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Who {
    Account(u64),
    Guest(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    flags: BTreeSet<String>,
    /// unix seconds it was last used
    used: u64,
}

/// The rows a flush wrote or deleted, for [`Memory::written`] once its transaction has committed.
pub(crate) struct MemoryWritten(Vec<(String, u64)>);

/// The memory of a world's agents.
#[derive(Default)]
pub(crate) struct Memory {
    rows: BTreeMap<(String, u64), Row>,
    /// accounts' rows changed since the last flush (or dropped: no longer in `rows`)
    dirty: BTreeSet<(String, u64)>,
    guests: BTreeMap<(String, u32), BTreeSet<String>>,
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub(crate) fn create_table(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_memory(def TEXT NOT NULL, account INTEGER NOT NULL, flags TEXT NOT NULL,
             used INTEGER NOT NULL, PRIMARY KEY(def, account));",
    )
    .map_err(|e| e.to_string())
}

impl Memory {
    /// Reads the rows back as untrusted input: rows past [`EXPIRE_SECS`] at `now` are deleted, as
    /// are the least recently used past [`MAX_ROWS`]; a row that does not read is skipped. Flags
    /// that are not names, and those past [`MAX_FLAGS`], are dropped.
    pub(crate) fn load(db: &Connection, now: u64) -> Result<Memory, String> {
        let e = |e: rusqlite::Error| e.to_string();
        db.execute("DELETE FROM agent_memory WHERE used < ?1", [now.saturating_sub(EXPIRE_SECS) as i64]).map_err(e)?;
        db.execute(
            "DELETE FROM agent_memory WHERE rowid NOT IN (SELECT rowid FROM agent_memory ORDER BY used DESC LIMIT ?1)",
            [MAX_ROWS as i64],
        )
        .map_err(e)?;
        let mut q = db
            .prepare("SELECT def, account, CASE WHEN length(flags) <= ?1 THEN flags END, used FROM agent_memory")
            .map_err(e)?;
        let rows = q
            .query_map([MAX_FLAGS_BYTES as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?))
            })
            .map_err(e)?;
        let mut m = Memory::default();
        for row in rows {
            let Ok((def, account, Some(flags), used)) = row else { continue };
            let (Ok(account), Ok(used)) = (u64::try_from(account), u64::try_from(used)) else { continue };
            let Ok(list) = serde_json::from_str::<Vec<String>>(&flags) else { continue };
            if def.len() > vox_core::agent::MAX_ID {
                continue;
            }
            let flags: BTreeSet<String> = list.into_iter().filter(|f| is_name(f)).take(MAX_FLAGS).collect();
            m.rows.insert((def, account), Row { flags, used });
        }
        Ok(m)
    }

    /// Does the agent def `def` remember `flag` about `who`?
    pub(crate) fn has(&self, def: &str, who: Who, flag: &str) -> bool {
        match who {
            Who::Account(a) => self.rows.get(&(def.to_string(), a)).is_some_and(|r| r.flags.contains(flag)),
            Who::Guest(g) => self.guests.get(&(def.to_string(), g)).is_some_and(|f| f.contains(flag)),
        }
    }

    /// Remembers (`on`) or forgets `flag` about `who` for the def `def`, at `now`. A flag past
    /// [`MAX_FLAGS`] is not kept. A new account row past [`MAX_ROWS`] drops the least recently
    /// used one first.
    pub(crate) fn set(&mut self, def: &str, who: Who, flag: &str, on: bool, now: u64) {
        let flags = match who {
            Who::Account(a) => {
                let key = (def.to_string(), a);
                if !self.rows.contains_key(&key)
                    && self.rows.len() >= MAX_ROWS
                    && let Some(oldest) = self.rows.iter().min_by_key(|(_, r)| r.used).map(|(k, _)| k.clone())
                {
                    self.rows.remove(&oldest);
                    self.dirty.insert(oldest);
                }
                self.dirty.insert(key.clone());
                let row = self.rows.entry(key).or_default();
                row.used = now;
                &mut row.flags
            }
            Who::Guest(g) => self.guests.entry((def.to_string(), g)).or_default(),
        };
        if !on {
            flags.remove(flag);
        } else if flags.len() < MAX_FLAGS {
            flags.insert(flag.to_string());
        }
    }

    /// Forgets a guest's flags: they have left.
    pub(crate) fn forget_guest(&mut self, player: u32) {
        self.guests.retain(|(_, g), _| *g != player);
    }

    /// Are there rows to write?
    pub(crate) fn unsaved(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// Writes the changed rows (and deletes the dropped ones) inside the caller's transaction.
    pub(crate) fn write(&self, tx: &Transaction) -> Result<MemoryWritten, String> {
        let e = |e: rusqlite::Error| e.to_string();
        for key in &self.dirty {
            match self.rows.get(key) {
                Some(row) => {
                    let flags = serde_json::to_string(&row.flags).map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT OR REPLACE INTO agent_memory(def, account, flags, used) VALUES (?1, ?2, ?3, ?4)",
                        params![key.0, key.1 as i64, flags, row.used as i64],
                    )
                    .map_err(e)?;
                }
                None => {
                    tx.execute("DELETE FROM agent_memory WHERE def = ?1 AND account = ?2", params![key.0, key.1 as i64]).map_err(e)?;
                }
            }
        }
        Ok(MemoryWritten(self.dirty.iter().cloned().collect()))
    }

    /// Records what `write` wrote. Call only after the transaction committed.
    pub(crate) fn written(&mut self, w: MemoryWritten) {
        for key in w.0 {
            self.dirty.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        create_table(&db).unwrap();
        db
    }

    fn flush(m: &mut Memory, db: &mut Connection) {
        let tx = db.transaction().unwrap();
        let w = m.write(&tx).unwrap();
        tx.commit().unwrap();
        m.written(w);
    }

    #[test]
    fn agent_memory_is_kept_for_accounts_and_not_for_guests() {
        let mut conn = db();
        let mut m = Memory::default();
        m.set("villager", Who::Account(7), "met", true, 1000);
        m.set("villager", Who::Guest(3), "met", true, 1000);
        assert!(m.has("villager", Who::Account(7), "met"));
        assert!(m.has("villager", Who::Guest(3), "met"));
        assert!(!m.has("smith", Who::Account(7), "met"), "per def");
        flush(&mut m, &mut conn);
        assert!(!m.unsaved());
        let back = Memory::load(&conn, 2000).unwrap();
        assert!(back.has("villager", Who::Account(7), "met"));
        assert!(!back.has("villager", Who::Guest(3), "met"), "guests are not saved");
        m.forget_guest(3);
        assert!(!m.has("villager", Who::Guest(3), "met"));
    }

    #[test]
    fn agent_memory_forgets_and_expires() {
        let mut conn = db();
        let mut m = Memory::default();
        m.set("villager", Who::Account(1), "met", true, 1000);
        m.set("villager", Who::Account(1), "quest", true, 1000);
        m.set("villager", Who::Account(1), "met", false, 1000);
        m.set("villager", Who::Account(2), "met", true, 1000 + EXPIRE_SECS);
        flush(&mut m, &mut conn);
        let back = Memory::load(&conn, 1001 + EXPIRE_SECS).unwrap();
        assert!(!back.has("villager", Who::Account(1), "quest"), "unused for 180 days: gone");
        assert!(back.has("villager", Who::Account(2), "met"));
        let n: i64 = conn.query_row("SELECT count(*) FROM agent_memory", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "the expired row is deleted");
    }

    #[test]
    fn agent_memory_caps_flags_and_skips_bad_rows() {
        let mut conn = db();
        let mut m = Memory::default();
        for i in 0..MAX_FLAGS + 5 {
            m.set("villager", Who::Account(1), &format!("f{i}"), true, 1000);
        }
        flush(&mut m, &mut conn);
        conn.execute("INSERT INTO agent_memory VALUES ('villager', 2, 'not json', 1000)", []).unwrap();
        conn.execute("INSERT INTO agent_memory VALUES ('villager', 3, '[\"Bad Flag\",\"ok\"]', 1000)", []).unwrap();
        let back = Memory::load(&conn, 1000).unwrap();
        assert_eq!(back.rows[&("villager".to_string(), 1)].flags.len(), MAX_FLAGS);
        assert!(!back.rows.contains_key(&("villager".to_string(), 2)));
        assert!(back.has("villager", Who::Account(3), "ok") && !back.has("villager", Who::Account(3), "Bad Flag"));
    }
}
