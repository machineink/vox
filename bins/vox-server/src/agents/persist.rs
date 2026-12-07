//! Keeping agents across a restart (`docs/design/ai-navigation.md`, section 1, "Placed"): each live agent's
//! position and brain memory (`vox_core::brain::Mind`) as a row of `agent_state`, written in the
//! world's flush with the blocks, and the agents' clock as the meta row `agent_tick`. At open the
//! rows are read back as untrusted input and given to the agents as they come alive
//! (`Agents::sync`); a row whose entity is gone or is no longer an agent is deleted by the next
//! flush. The row of an agent whose def the agent files do not hold now is kept as it is, so a
//! world opened once without its agent files loses nothing.
//!
//! A row is written only when it changed since the last write. A mind saved under other brain
//! files (the `brains` column, a hash of their text) keeps its blackboard and starts its tree over.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use vox_core::brain::Mind;
use vox_core::entity::EntityId;
use vox_format::level::AgentFiles;

use super::Agents;

/// The most agent rows a world keeps; agents past it (by id) are not kept across a restart.
pub(crate) const MAX_ROWS: usize = 256;
/// The most bytes of a row's `def` or `brains` column read back.
const MAX_NAME_BYTES: usize = 64;
/// The most bytes of a row's `at` column read back.
const MAX_AT_BYTES: usize = 128;

/// One agent's row as read back, not yet checked against its entity.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedAgent {
    /// the id of its def when it was saved
    pub(crate) def: String,
    /// the hash of the brain files it was saved under (`brains_print`)
    pub(crate) brains: String,
    /// its feet, in blocks (finite)
    pub(crate) at: [f32; 3],
    /// its mind as `Mind::to_json` wrote it, checked when it is used
    pub(crate) mind: String,
}

/// The rows a flush wrote (Some: the row's hash) or deleted (None), for `Agents::written` once the
/// transaction has committed.
pub(crate) struct Written(Vec<(EntityId, Option<u64>)>);

pub(crate) fn create_table(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_state(entity INTEGER PRIMARY KEY, def TEXT NOT NULL, brains TEXT NOT NULL,
             at TEXT NOT NULL, mind TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// The agents' clock as last saved (0 for a world that never saved one).
pub(crate) fn load_tick(db: &Connection) -> Result<u64, String> {
    let v: Option<String> = db
        .query_row("SELECT value FROM meta WHERE key = 'agent_tick'", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(v.and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// Reads up to [`MAX_ROWS`] rows, lowest entity first. A row that can't be read, or whose columns
/// are too long or whose position is not three finite numbers, is skipped and named on stderr.
pub(crate) fn load(db: &Connection) -> Result<BTreeMap<EntityId, SavedAgent>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut out = BTreeMap::new();
    // a column too long is not read at all: NULL, then skipped (length() counts characters, at
    // most the bytes, so the byte check below still applies)
    let mut q = db
        .prepare(
            "SELECT entity,
                 CASE WHEN length(def) <= ?1 THEN def END, CASE WHEN length(brains) <= ?1 THEN brains END,
                 CASE WHEN length(at) <= ?2 THEN at END, CASE WHEN length(mind) <= ?3 THEN mind END
             FROM agent_state ORDER BY entity",
        )
        .map_err(e)?;
    let caps = params![MAX_NAME_BYTES as i64, MAX_AT_BYTES as i64, vox_core::brain::MAX_MIND_BYTES as i64];
    let rows = q
        .query_map(caps, |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(e)?;
    for row in rows {
        let (entity, def, brains, at, mind) = match row {
            Ok(r) => r,
            Err(why) => {
                tracing::warn!("an agent's state can't be read ({why}): skipped");
                continue;
            }
        };
        let Ok(id) = u32::try_from(entity) else {
            tracing::warn!("agent state {entity} has no such entity: skipped");
            continue;
        };
        let (Some(def), Some(brains), Some(at), Some(mind)) = (def, brains, at, mind) else {
            tracing::warn!("agent state {id} is too long: skipped");
            continue;
        };
        if def.len() > MAX_NAME_BYTES || brains.len() > MAX_NAME_BYTES || at.len() > MAX_AT_BYTES || mind.len() > vox_core::brain::MAX_MIND_BYTES {
            tracing::warn!("agent state {id} is too long: skipped");
            continue;
        }
        let Some(at) = position(&at) else {
            tracing::warn!("agent state {id} has no position: skipped");
            continue;
        };
        if out.len() >= MAX_ROWS {
            tracing::info!("the world has more than {MAX_ROWS} agent states: the rest are left out");
            break;
        }
        out.insert(EntityId(id), SavedAgent { def, brains, at, mind });
    }
    Ok(out)
}

/// `[x, y, z]`, three finite numbers.
fn position(text: &str) -> Option<[f32; 3]> {
    let v: [f64; 3] = serde_json::from_str(text).ok()?;
    let at = v.map(|x| x as f32);
    at.iter().all(|x| x.is_finite()).then_some(at)
}

/// A hash of the agent files' brain trees (FNV-1a over each path and text, in path order), as hex:
/// a saved mind's running nodes are kept only under the same trees.
pub(crate) fn brains_print(files: &AgentFiles) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (path, text) in files.sources.iter().filter(|(p, _)| p.starts_with("agents/brains/")) {
        for b in path.bytes().chain([0]).chain(text.bytes()).chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// FNV-1a of a row's columns: what tells a changed row from the one written.
fn row_hash(cols: &[&str]) -> u64 {
    cols.iter().flat_map(|c| c.bytes().chain([0])).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl Agents {
    /// Takes the rows read at open: each is used by the agent of its entity as it comes alive.
    pub(crate) fn restore_from(&mut self, rows: BTreeMap<EntityId, SavedAgent>) {
        self.written = rows.iter().map(|(id, r)| (*id, row_hash(&[&r.def, &r.brains, &at_text(r.at), &r.mind]))).collect();
        self.restore = rows;
    }

    /// Are rows read at open still waiting for their agents (the first sync after open)?
    pub(crate) fn restoring(&self) -> bool {
        !self.restore.is_empty()
    }

    /// Are there rows to delete (agents gone since the last write)? A changed agent shows as
    /// the agents' clock moving on, which the caller checks.
    pub(crate) fn rows_gone(&self) -> bool {
        self.written.keys().any(|id| !self.live.contains_key(id) && !self.restore.contains_key(id) && !self.parked.contains_key(id))
    }

    /// Writes the changed rows of the first [`MAX_ROWS`] live agents (by id) and deletes the rows
    /// of agents gone, inside the caller's transaction. Rows read at open and not used yet, and
    /// those parked by `sync`, are left alone. `now` is the agents' clock. A mind that would not
    /// read back (a blackboard over the trigger state rule's bytes, say) is written as no mind,
    /// so the agent comes back at its place with its def's blackboard. Nothing is forgotten here:
    /// call `written` after the commit.
    pub(crate) fn write(&self, tx: &Transaction, now: u64) -> Result<Written, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut out = Vec::new();
        let mut kept = std::collections::BTreeSet::new();
        for (id, live) in self.live.iter().take(MAX_ROWS) {
            kept.insert(*id);
            let at = at_text(live.mover.at());
            let mut mind = live.mind.to_json();
            if let Err(why) = Mind::from_json(&mind, now) {
                tracing::warn!("agent {}: its mind can't be kept ({why}): it is saved without one", id.0);
                mind.clear();
            }
            let hash = row_hash(&[&live.def, &self.brains, &at, &mind]);
            if self.written.get(id) == Some(&hash) {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO agent_state(entity, def, brains, at, mind) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id.0, live.def, self.brains, at, mind],
            )
            .map_err(e)?;
            out.push((*id, Some(hash)));
        }
        for id in self.written.keys() {
            if !kept.contains(id) && !self.restore.contains_key(id) && !self.parked.contains_key(id) {
                tx.execute("DELETE FROM agent_state WHERE entity = ?1", params![id.0]).map_err(e)?;
                out.push((*id, None));
            }
        }
        Ok(Written(out))
    }

    /// Records what `write` wrote. Call only after the transaction committed.
    pub(crate) fn written(&mut self, w: Written) {
        for (id, hash) in w.0 {
            match hash {
                Some(h) => self.written.insert(id, h),
                None => self.written.remove(&id),
            };
        }
    }
}

/// A position as the `at` column holds it.
fn at_text(at: [f32; 3]) -> String {
    serde_json::to_string(&at).unwrap_or_else(|_| "[0,0,0]".into())
}
