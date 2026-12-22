//! Waypoints (docs/design/waypoints.md): a player finds one by walking to it, and from any
//! waypoint they found may travel to any other they found in this world. Found waypoints are kept
//! per account in the world's database; a guest's last only while they are here.
//!
//! On a planet ("On the planet"), the waypoints are the places' (a shrine in each land biome, and
//! the yard's). Each tile holds its own places' waypoints as entities, put by name at every open;
//! what an account found is also kept by name in the planet's own database (`<data>/atlas-<id>.db`,
//! shared by its tiles), so a waypoint found on one tile is a destination from every other. A trip
//! to another tile goes by ticket, as a portal does.

use super::*;
use std::path::PathBuf;
use vox_core::entity::{FarWaypoint, Waypoint};

/// How often a player's poses are checked for a waypoint near them, seconds: poses come many times
/// a second, and a waypoint is found by standing near it, not by passing it at a run.
const FIND_EVERY: f64 = 0.25;

/// What a player has found: this world's waypoints by entity, and on a planet the names of those
/// found on any of its tiles.
pub(crate) struct Found {
    pub ids: BTreeSet<EntityId>,
    pub names: BTreeSet<String>,
    /// when their poses were last checked for a waypoint near them
    pub checked: f64,
    /// the one trip to a found waypoint from anywhere, allowed for `SPAWN_JUMP_S` after joining
    /// (choosing where to spawn), not yet taken
    pub spawn_jump: bool,
}

impl Found {
    pub(crate) fn new(ids: BTreeSet<EntityId>, names: BTreeSet<String>) -> Found {
        Found { ids, names, checked: f64::NEG_INFINITY, spawn_jump: true }
    }
}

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

/// The planet's own database, which its tiles share: `<data>/atlas-<id>.db` beside the tiles'
/// folder `<data>/atlas-<id>/` (vox-host's tile list). None off a planet.
pub(crate) fn planet_db_path(cfg: &Config) -> Option<PathBuf> {
    cfg.tile.as_ref().filter(|t| t.planet.is_some())?;
    cfg.tile_dir.as_ref().map(|d| d.with_extension("db"))
}

/// Opens the planet's database with the found names' table. Opened for each use (a join or a
/// find, both rare) rather than held: the host and the other tiles write it too.
pub(crate) fn open_planet(cfg: &Config) -> Option<Connection> {
    let db = Connection::open(planet_db_path(cfg)?).map_err(|e| tracing::warn!("{}: the planet's database: {e}", cfg.name)).ok()?;
    // another tile may be writing: wait a little rather than lose the find
    let _ = db.busy_timeout(std::time::Duration::from_secs(1));
    db.execute_batch("CREATE TABLE IF NOT EXISTS waypoints_found_planet(account INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY(account, name));")
        .map_err(|e| tracing::warn!("{}: the planet's found waypoints: {e}", cfg.name))
        .ok()?;
    Some(db)
}

/// The names of the waypoints `account` found anywhere on this world's planet (empty off one).
pub(crate) fn load_planet_found(cfg: &Config, account: u64) -> BTreeSet<String> {
    let (Some(db), Ok(account)) = (open_planet(cfg), i64::try_from(account)) else { return BTreeSet::new() };
    let Ok(mut q) = db.prepare("SELECT name FROM waypoints_found_planet WHERE account = ?1") else { return BTreeSet::new() };
    let Ok(rows) = q.query_map([account], |r| r.get::<_, String>(0)) else { return BTreeSet::new() };
    rows.filter_map(Result::ok).collect()
}

/// A planet's waypoint: its name, its tile, and where on that tile a traveller arrives facing `yaw`.
pub(crate) struct PlanetWaypoint {
    pub name: String,
    pub tile: [i32; 2],
    pub at: [f32; 3],
    pub yaw: f32,
}

/// Every waypoint the planet's places hold, moved to where each place is on its tile (empty off a
/// planet). A name the same as an earlier one's is left out: names are how tiles know them.
pub(crate) fn planet_waypoints(cfg: &Config) -> Vec<PlanetWaypoint> {
    if cfg.tile.as_ref().is_none_or(|t| t.planet.is_none()) {
        return Vec::new();
    }
    let mut out: Vec<PlanetWaypoint> = Vec::new();
    for (shape, level) in &cfg.places {
        for c in level.components() {
            if let Component::Waypoint(w) = c
                && !out.iter().any(|o| o.name == w.name)
            {
                out.push(PlanetWaypoint { name: w.name, tile: shape.tile, at: moved_by(w.at, shape.at), yaw: w.yaw });
            }
        }
    }
    out
}

/// Puts `want` (waypoints) by name, as a level's portals are put: a new one is added and a changed
/// one replaced in place, so who found it keeps it (found by entity id). Returns the names put.
pub(crate) fn take(ents: &mut crate::entities::Entities, seq: &mut u64, now: u64, want: impl IntoIterator<Item = Component>) -> Vec<String> {
    let mut taken = Vec::new();
    for c in want {
        let Component::Waypoint(w) = &c else { continue };
        let held = ents.map.iter().find_map(|(id, (_, s))| match s {
            Component::Waypoint(q) if q.name == w.name => Some((*id, q == w)),
            _ => None,
        });
        if held.is_some_and(|(_, same)| same) || c.validate().is_err() {
            continue;
        }
        let next = *seq + 1;
        let name = w.name.clone();
        if ents.put(next, now, "level".into(), None, held.map(|(id, _)| id), c).is_some() {
            *seq = next;
            taken.push(name);
        }
    }
    taken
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
        let _ = Self::send_to(&p.tx, &ToClient::Waypoints(self.found_now(&p.found.ids)));
    }

    /// Tells `conn` which waypoints it found on the planet's other tiles (`ToClient::FarWaypoints`),
    /// each where it is from this tile, the short way round east to west. Only on a planet's tile.
    pub(crate) fn send_far_waypoints(&self, conn: u64) {
        let Some(t) = self.cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let tile = vox_core::terrain::TILE;
        let far: Vec<FarWaypoint> = planet_waypoints(&self.cfg)
            .into_iter()
            .filter(|w| w.tile != t.at && p.found.names.contains(&w.name))
            .take(vox_core::wire::MAX_WAYPOINTS)
            .map(|w| {
                let dx = (w.tile[0] - t.at[0]).rem_euclid(t.size[0]);
                let dx = if dx > t.size[0] / 2 { dx - t.size[0] } else { dx };
                let dz = w.tile[1] - t.at[1];
                FarWaypoint { name: w.name, at: [w.at[0] + (dx * tile) as f32, w.at[1], w.at[2] + (dz * tile) as f32] }
            })
            .collect();
        let _ = Self::send_to(&p.tx, &ToClient::FarWaypoints(far));
    }

    /// After an accepted pose at `at`: a waypoint `conn` stands at and had not found is found now,
    /// kept for its account and told to it. At most every `FIND_EVERY` seconds. A witness finds
    /// nothing: it may travel to any waypoint anyway (`go_to`).
    pub(crate) fn find_waypoints(&mut self, conn: u64, at: [f32; 3], now: f64) {
        let Some(p) = self.players.get(&conn) else { return };
        if p.witness || now - p.found.checked < FIND_EVERY {
            return;
        }
        let new: Vec<(EntityId, String)> = waypoints(&self.entities).filter(|(id, w)| w.reaches(at, self.cfg.scale()) && !p.found.ids.contains(id)).map(|(id, w)| (id, w.name.clone())).collect();
        let account = p.account;
        let Some(p) = self.players.get_mut(&conn) else { return };
        p.found.checked = now;
        if new.is_empty() {
            return;
        }
        for (id, name) in &new {
            p.found.ids.insert(*id);
            p.found.names.insert(name.clone());
            tracing::info!("{} found the waypoint {name}", p.name);
        }
        if let Some(a) = account.and_then(|a| i64::try_from(a).ok()) {
            for (id, _) in &new {
                if let Err(e) = self.db.execute("INSERT OR IGNORE INTO waypoints_found(account, entity) VALUES (?1, ?2)", params![a, id.0]) {
                    tracing::warn!("couldn't keep a found waypoint: {e}");
                }
            }
            // on a planet, by name for every tile too
            if let Some(db) = open_planet(&self.cfg) {
                for (_, name) in &new {
                    if let Err(e) = db.execute("INSERT OR IGNORE INTO waypoints_found_planet(account, name) VALUES (?1, ?2)", params![a, name]) {
                        tracing::warn!("couldn't keep a found waypoint for the planet: {e}");
                    }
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
        let from = waypoints(&self.entities).find(|(id, w)| w.reaches(at, self.cfg.scale()) && (witness || p.found.ids.contains(id))).map(|(id, _)| id);
        // away from a waypoint, only the spawn jump: once, just after arriving
        let jump = from.is_none() && spawn_jump(p, now);
        if (from.is_none() && !jump) || from == Some(to) || !(witness || p.found.ids.contains(&to)) {
            return;
        }
        let (arrive, yaw, name) = (dest.at, dest.yaw, dest.name.clone());
        let Some(p) = self.players.get_mut(&conn) else { return };
        if jump {
            p.found.spawn_jump = false;
        }
        p.moves.start(arrive, now);
        p.at = Some(arrive);
        // no rewind across the trip, however short it was, and the walk starts again there
        p.history.clear();
        if let Some(w) = p.walk.as_mut() {
            w.place(arrive);
        }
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

    /// `ToServer::GoToFar`: `conn` travels to the planet's waypoint `name` on another tile, when it
    /// stands at a waypoint it found here and found `name` too (a witness goes to any). It is sent
    /// on as through a portal: by ticket to the tile, arriving at the waypoint facing its way.
    /// Anything else is dropped unanswered, as `go_to`'s refusals are.
    pub(crate) fn go_to_far(&mut self, conn: u64, name: &str, now: f64) {
        let Some(here) = self.cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        let at_one = waypoints(&self.entities).any(|(id, w)| w.reaches(at, self.cfg.scale()) && (p.witness || p.found.ids.contains(&id)));
        // away from a waypoint, only the spawn jump: once, just after arriving
        let jump = !at_one && spawn_jump(p, now);
        if p.dead || !(at_one || jump) {
            return;
        }
        let Some(dest) = planet_waypoints(&self.cfg).into_iter().find(|w| w.name == name && w.tile != here.at) else { return };
        if !(p.witness || p.found.names.contains(name)) {
            return;
        }
        let url = format!("/w/{}/ws", vox_core::terrain::tile_id(&here.atlas, dest.tile));
        let (account, tx) = (p.account, p.tx.clone());
        if jump && let Some(p) = self.players.get_mut(&conn) {
            p.found.spawn_jump = false;
        }
        let Some(p) = self.players.get(&conn) else { return };
        tracing::info!("{} travels to the waypoint {name} on tile {:?}", p.name, dest.tile);
        // a waypoint's yaw is the way the camera looks (0: -z); a motion's is the way the body
        // faces, forward `(sin, cos)` (0: +z), so the two are half a turn apart
        let yaw = std::f32::consts::PI + dest.yaw.to_radians();
        self.send_on(conn, account, &tx, url, dest.at, Motion::still(yaw), Frame::SAME);
    }

    /// `ToServer::GoWorld`: `conn` travels to the planet `name` from the Worlds menu (menus.md),
    /// arriving where that planet's doorway from the station leads. Not for the dead, nor from a
    /// dungeon (a world with an objective: a raid is left by finishing it or by respawning). From
    /// Limbo it is choosing where to spawn, so only once Limbo's wait has passed, as Respawn is.
    /// The trip is asked of the directory like a portal's, so a signed-in player gets a ticket and
    /// a guest goes without.
    pub(crate) fn go_world(&mut self, conn: u64, name: &str, now: f64) {
        let Some(way) = vox_core::travel::planet_way(name) else { return };
        if self.objective.is_some() {
            return;
        }
        let Some(p) = self.players.get(&conn) else { return };
        if p.dead || p.at.is_none() {
            return;
        }
        if is_limbo(&self.applied) && now - p.joined_at < respawn_of(&self.applied).wait_s {
            return;
        }
        let Some(at) = p.at else { return };
        tracing::info!("{} travels to {} from the menu", p.name, way.name);
        // as a doorway does: a world that is stopped is woken and the player held (a few blocks
        // round where they stand) until it is up, so a planet that takes a while to start is
        // waited for by the server rather than given up on by the client's shorter wait
        self.cross(conn, way.name, (at, self.blocks(HOLD_NEAR_M)), (way.url.to_string(), way.arrive, Motion::still(0.0), Frame::SAME));
    }
}

/// Whether `p` may still take the spawn jump at `now`: not taken, alive, and within
/// `SPAWN_JUMP_S` of joining this world.
fn spawn_jump(p: &Player, now: f64) -> bool {
    p.found.spawn_jump && !p.dead && now - p.joined_at <= vox_core::travel::SPAWN_JUMP_S
}
