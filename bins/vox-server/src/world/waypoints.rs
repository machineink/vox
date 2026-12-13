//! Waypoints (docs/design/waypoints.md): a player finds one by walking to it, and from any
//! waypoint they found may travel to any other they found in this world. Found waypoints are kept
//! per account in the world's database; a guest's last only while they are here.

use super::*;
use vox_core::entity::Waypoint;

/// How often a player's poses are checked for a waypoint near them, seconds: poses come many times
/// a second, and a waypoint is found by standing near it, not by passing it at a run.
const FIND_EVERY: f64 = 0.25;

/// The found waypoints' table. Player progress, not world content: a snapshot or a restore leaves
/// it alone, and a waypoint removed since is skipped where it is read.
pub(crate) fn create_table(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS waypoints_found(account INTEGER NOT NULL, entity INTEGER NOT NULL, PRIMARY KEY(account, entity));")
        .map_err(|e| e.to_string())
}

/// The waypoints `account` found here, as stored.
pub(crate) fn load_found(db: &Connection, account: u64) -> BTreeSet<EntityId> {
    let Ok(account) = i64::try_from(account) else { return BTreeSet::new() };
    let Ok(mut q) = db.prepare("SELECT entity FROM waypoints_found WHERE account = ?1") else { return BTreeSet::new() };
    let Ok(rows) = q.query_map([account], |r| r.get::<_, u32>(0)) else { return BTreeSet::new() };
    rows.filter_map(Result::ok).map(EntityId).collect()
}

/// The waypoint entities, by id.
fn waypoints(entities: &crate::entities::Entities) -> impl Iterator<Item = (EntityId, &Waypoint)> {
    entities.map.iter().filter_map(|(id, (_, c))| match c {
        Component::Waypoint(w) => Some((*id, w)),
        _ => None,
    })
}

impl WorldState {
    /// The waypoints a player has found that are still waypoints here, at most `MAX_WAYPOINTS`.
    fn found_now(&self, found: &BTreeSet<EntityId>) -> Vec<EntityId> {
        found
            .iter()
            .copied()
            .filter(|id| matches!(self.entities.map.get(id), Some((_, Component::Waypoint(_)))))
            .take(vox_core::wire::MAX_WAYPOINTS)
            .collect()
    }

    /// Tells `conn` which waypoints it has found (`ToClient::Waypoints`).
    pub(crate) fn send_waypoints(&self, conn: u64) {
        let Some(p) = self.players.get(&conn) else { return };
        let _ = Self::send_to(&p.tx, &ToClient::Waypoints(self.found_now(&p.found)));
    }

    /// After an accepted pose at `at`: a waypoint `conn` stands at and had not found is found now,
    /// kept for its account and told to it. At most every `FIND_EVERY` seconds. A witness finds
    /// nothing: it may travel to any waypoint anyway (`go_to`).
    pub(crate) fn find_waypoints(&mut self, conn: u64, at: [f32; 3], now: f64) {
        let Some(p) = self.players.get(&conn) else { return };
        if p.witness || now - p.found_checked < FIND_EVERY {
            return;
        }
        let new: Vec<(EntityId, String)> = waypoints(&self.entities).filter(|(id, w)| w.reaches(at, self.cfg.scale()) && !p.found.contains(id)).map(|(id, w)| (id, w.name.clone())).collect();
        let account = p.account;
        let Some(p) = self.players.get_mut(&conn) else { return };
        p.found_checked = now;
        if new.is_empty() {
            return;
        }
        for (id, name) in &new {
            p.found.insert(*id);
            tracing::info!("{} found the waypoint {name}", p.name);
        }
        if let Some(a) = account.and_then(|a| i64::try_from(a).ok()) {
            for (id, _) in &new {
                if let Err(e) = self.db.execute("INSERT OR IGNORE INTO waypoints_found(account, entity) VALUES (?1, ?2)", params![a, id.0]) {
                    tracing::warn!("couldn't keep a found waypoint: {e}");
                }
            }
        }
        self.send_waypoints(conn);
    }

    /// `ToServer::GoTo`: `conn` travels to waypoint `to` when it stands at a waypoint it found and
    /// has found `to` too (a witness goes to any). The move check starts again there, it is no
    /// fall, and the player is told with `ToClient::Arrived`. Anything else is dropped unanswered:
    /// the client only offers trips it may take.
    pub(crate) fn go_to(&mut self, conn: u64, to: EntityId, now: f64) {
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        if p.dead {
            return;
        }
        let witness = p.witness;
        let Some((_, Component::Waypoint(dest))) = self.entities.map.get(&to) else { return };
        let from = waypoints(&self.entities).find(|(id, w)| w.reaches(at, self.cfg.scale()) && (witness || p.found.contains(id))).map(|(id, _)| id);
        let Some(from) = from else { return };
        if from == to || !(witness || p.found.contains(&to)) {
            return;
        }
        let (arrive, yaw, name) = (dest.at, dest.yaw, dest.name.clone());
        let Some(p) = self.players.get_mut(&conn) else { return };
        p.moves.start(arrive, now);
        p.at = Some(arrive);
        // poses already on their way from where they were are not answered with a Correct (they
        // are dropped, as within any half second after a correction): the client is moving them
        p.corrected_at = now;
        // a trip is not a speed: the next pose starts the velocity again (`check_prepare`)
        p.last_pose = None;
        p.velocity = [0.0; 3];
        // a teleport is not a fall (health.md d)
        p.fall.reset();
        tracing::info!("{} travelled to the waypoint {name}", p.name);
        // the view follows when the client sends it from there
        let _ = Self::send_to(&p.tx, &ToClient::Arrived { at: arrive, yaw });
    }
}
