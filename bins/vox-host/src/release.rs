//! Released worlds (vox.directory C4, ADR 0013): a world's snapshot pinned for good, and private
//! sessions started from one.
//!
//! - **Pinning** (`POST /api/host/release {world, root?}`, with the world secret): the snapshot of
//!   world `world` whose root is `root` (its latest without one) is copied from the world's snapshot
//!   folder into `<releases>/<world>/`, which nothing prunes; a world keeps its own snapshots only a
//!   week. Answers `{world, root, snapshot, taken_at}`; pinning again is no harm. The directory pins
//!   when a release is made, so the release's content is that root.
//! - **A session** (`POST /api/host/instance {id, world, release, minutes, players?}`): an instance
//!   configured as world `world` is (its palette, packs and bounds), kept in memory, and restored on
//!   start from the pinned snapshot with root `release`. Its own snapshots (a restore needs a store)
//!   go to `<releases>/.running/<id>.<n>/`, removed when it is gone, and all of them when the host
//!   starts. Players come in with the directory's tickets only (`Config::tickets_only`): a sign-in
//!   token is good on any world, and a session is private.
//!
//! Plain worlds only: not an atlas's tiles, and not instances. The source world's snapshots are read
//! as plain files, also when they are an Oxen repository (whose working folder holds the same files).

use super::*;
use vox_format::{DirStore, Hash, Manifest, Snapshots};

/// The folder under `<releases>` that sessions' own snapshots go to.
const RUNNING: &str = ".running";

/// A pin asked for.
#[derive(Deserialize)]
pub(crate) struct Pin {
    world: String,
    #[serde(default)]
    root: Option<String>,
}

/// A plain world by name (an alias too): its id and how it is configured.
fn source(host: &Host, world: &str) -> Option<(String, Config)> {
    if !valid_id(world) || host.is_tile(world) {
        return None;
    }
    let w = host.world(world).filter(|w| w.ends.is_none())?;
    Some((w.id.clone(), w.cfg.clone()))
}

fn authorised(h: &HeaderMap, secret: &str) -> bool {
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    given.is_some_and(|g| same(g.trim(), secret))
}

/// `POST /api/host/release`: pins a world's snapshot (see the module's notes).
pub(crate) async fn pin(State(host): State<Host>, h: HeaderMap, Json(p): Json<Pin>) -> Response {
    let Some(releases) = host.instances.as_ref().and_then(|i| i.releases.clone()) else { return StatusCode::NOT_FOUND.into_response() };
    if !host.instances.as_ref().is_some_and(|i| authorised(&h, &i.secret)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let root = match p.root.as_deref().map(Hash::from_hex).transpose() {
        Ok(r) => r,
        Err(_) => return (StatusCode::BAD_REQUEST, "not a snapshot's root").into_response(),
    };
    let Some((id, from)) = source(&host, &p.world).and_then(|(id, cfg)| Some((id, cfg.snapshots?))) else {
        return (StatusCode::NOT_FOUND, "no such world here, or it keeps no snapshots").into_response();
    };
    let to = releases.join(&id);
    match tokio::task::spawn_blocking(move || pin_from(&from, &to, root)).await {
        Ok(Ok(Some(m))) => Json(serde_json::json!({ "world": id, "root": m.root.hex(), "snapshot": m.id, "taken_at": m.taken_at })).into_response(),
        Ok(Ok(None)) => (StatusCode::NOT_FOUND, "no such snapshot of that world").into_response(),
        Ok(Err(e)) => {
            tracing::warn!("vox-host: can't pin a snapshot of {id}: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "that snapshot can't be pinned just now").into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Copies the snapshot with `root` (the latest without one) from `from` into `to`, unless `to` has it.
fn pin_from(from: &std::path::Path, to: &std::path::Path, root: Option<Hash>) -> Result<Option<Manifest>, vox_format::Error> {
    let to = Snapshots::new(DirStore::new(to));
    if let Some(r) = &root
        && let Some(m) = to.with_root(r)?
    {
        return Ok(Some(m));
    }
    let from = Snapshots::new(DirStore::new(from));
    let m = match &root {
        Some(r) => from.with_root(r)?,
        None => from.latest()?,
    };
    let Some(m) = m else { return Ok(None) };
    from.copy_to(&m, &to)?;
    Ok(Some(m))
}

/// What a session of a release starts from: world `world`'s configuration, in memory, restored from
/// its pinned snapshot with root `release`, in a copy of its own. `players` is capped at the world's
/// own limit. An error is the answer to give.
pub(crate) async fn session_config(host: &Host, releases: &std::path::Path, id: &str, world: Option<&str>, release: &str, players: Option<usize>) -> Result<Config, Box<Response>> {
    let root = Hash::from_hex(release).map_err(|_| Box::new((StatusCode::BAD_REQUEST, "not a release's root").into_response()))?;
    let Some((src, mut cfg)) = world.and_then(|w| source(host, w)) else {
        return Err(Box::new((StatusCode::NOT_FOUND, "no such world here").into_response()));
    };
    // a folder of its own even when asked twice at once (the second is thrown away, see `forget`)
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let scratch = releases.join(RUNNING).join(format!("{id}.{n}"));
    let pins = releases.join(&src);
    let into = scratch.clone();
    let copied = tokio::task::spawn_blocking(move || -> Result<Option<String>, vox_format::Error> {
        let pins = Snapshots::new(DirStore::new(pins));
        let Some(m) = pins.with_root(&root)? else { return Ok(None) };
        pins.copy_to(&m, &Snapshots::new(DirStore::new(into)))?;
        Ok(Some(m.id))
    })
    .await;
    let snapshot = match copied {
        Ok(Ok(Some(s))) => s,
        Ok(Ok(None)) => return Err(Box::new((StatusCode::NOT_FOUND, "that release isn't pinned here").into_response())),
        other => {
            if let Ok(Err(e)) = other {
                tracing::warn!("vox-host: can't copy release {release} of {src} for {id}: {e}");
            }
            let _ = std::fs::remove_dir_all(&scratch);
            return Err(Box::new((StatusCode::SERVICE_UNAVAILABLE, "that release can't be opened just now").into_response()));
        }
    };
    cfg.name = id.to_string();
    cfg.db = ":memory:".into();
    cfg.snapshots = Some(scratch);
    cfg.snapshot_oxen = None;
    cfg.start_from = Some(vox_server::Restore::Snapshot(snapshot));
    // private: players come in with the directory's tickets only, not on a sign-in token alone
    cfg.tickets_only = true;
    cfg.max_players = players.map_or(cfg.max_players, |p| p.clamp(1, cfg.max_players));
    Ok(cfg)
}

/// Removes a session's own snapshots, once it is gone (or was never started). Only a folder under
/// `.running` is touched: a dungeon's instance has none, and a world's are never removed here.
pub(crate) fn forget(cfg: &Config) {
    if let Some(d) = &cfg.snapshots
        && d.parent().and_then(|p| p.file_name()).is_some_and(|n| n == RUNNING)
    {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Sessions' snapshots left by a host that stopped: none of them runs now.
pub(crate) fn forget_all(releases: &std::path::Path) {
    let _ = std::fs::remove_dir_all(releases.join(RUNNING));
}
