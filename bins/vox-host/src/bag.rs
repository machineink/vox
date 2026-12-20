//! A player's bag for the directory (docs/design/wearable-outfits.md, section 6): `GET` and `PUT
//! /api/host/bag/{account}`, with the world secret, on the first planet's database
//! (`vox_server::bag` keeps and checks it). The edge refuses `/api/host/` from outside.

use std::path::PathBuf;
use std::time::Duration;

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

use crate::{Atlas, Host, bearer_is};

/// The account a bag route names: a number that fits the database's integer.
fn bag_account(s: &str) -> Option<i64> {
    s.parse::<u64>().ok().and_then(|a| i64::try_from(a).ok())
}

/// The database that keeps the bags: the first planet atlas's list file (`atlas-<name>.db`).
fn bag_db(host: &Host) -> Option<PathBuf> {
    host.atlases.iter().find(|a| a.planet.is_some()).map(Atlas::list_path)
}

/// Opens a bag database, waiting up to a second for a lock.
fn open_bag(path: &std::path::Path) -> rusqlite::Result<rusqlite::Connection> {
    let db = rusqlite::Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(1))?;
    Ok(db)
}

/// A player's bag (wearable-outfits.md, section 6): the planet's database, with the world secret.
/// The edge refuses `/api/host/` from outside.
pub(crate) async fn bag_read(State(host): State<Host>, Path(account): Path<String>, h: HeaderMap) -> Response {
    let Some(sup) = host.support.clone() else { return StatusCode::NOT_FOUND.into_response() };
    if !bearer_is(&h, &sup.secret) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(account) = bag_account(&account) else { return (StatusCode::BAD_REQUEST, "an account is a number").into_response() };
    let Some(path) = bag_db(&host) else { return StatusCode::NOT_FOUND.into_response() };
    // SQLite waits on the disk: it runs off the async workers
    match tokio::task::spawn_blocking(move || open_bag(&path).and_then(|db| vox_server::bag::read(&db, account))).await {
        Ok(Ok(bag)) => Json(bag).into_response(),
        Ok(Err(e)) => {
            tracing::warn!("vox-host: a bag could not be read: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The most bytes an arrangement may be (a `Layout` of 24 slots and 4 belt places is far under it).
const BAG_BODY_MOST: usize = 8 * 1024;

/// Stores an arrangement (`PUT`, the body is a `Layout`) after the server checks it; 400 with the
/// reason when it is refused. The body is parsed only after the bearer check, so a stranger sends
/// nothing the parser sees. The same guards as [`bag_read`].
pub(crate) async fn bag_put(State(host): State<Host>, Path(account): Path<String>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(sup) = host.support.clone() else { return StatusCode::NOT_FOUND.into_response() };
    if !bearer_is(&h, &sup.secret) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(account) = bag_account(&account) else { return (StatusCode::BAD_REQUEST, "an account is a number").into_response() };
    let Some(path) = bag_db(&host) else { return StatusCode::NOT_FOUND.into_response() };
    if body.len() > BAG_BODY_MOST {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let Ok(want) = serde_json::from_slice::<vox_server::bag::Layout>(&body) else {
        return (StatusCode::BAD_REQUEST, "an arrangement is a bag layout: slots, hand and belt").into_response();
    };
    let set = tokio::task::spawn_blocking(move || {
        let db = open_bag(&path).map_err(|e| vox_server::bag::BagError::Internal(e.to_string()))?;
        vox_server::bag::arrange(&db, account, &want)
    })
    .await;
    match set {
        Ok(Ok(bag)) => Json(bag).into_response(),
        Ok(Err(vox_server::bag::BagError::Refused(why))) => (StatusCode::BAD_REQUEST, why).into_response(),
        Ok(Err(vox_server::bag::BagError::Internal(e))) => {
            tracing::warn!("vox-host: a bag could not be arranged: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(e) => {
            tracing::warn!("vox-host: a bag arrangement did not finish: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}


#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode, header};
    use vox_core::planet::Planet;

    use super::{bag_put, bag_read};
    use crate::{Atlas, Host, Options, Support, hosted_config};

    /// The bag routes answer only with the world secret, and a host with no planet has no bags.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_bag_route_checks_the_secret_and_the_planet() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let dir = std::env::temp_dir().join(format!("vox-host-bag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let support = || Support { data: dir.clone(), secret: "s3cret".into(), args: Vec::new() };
        let mut good = HeaderMap::new();
        good.insert(header::AUTHORIZATION, header::HeaderValue::from_static("Bearer s3cret"));
        let mut bad = HeaderMap::new();
        bad.insert(header::AUTHORIZATION, header::HeaderValue::from_static("Bearer nope"));
        // no planet: nowhere to keep a bag
        let plain = Host::start(Vec::new(), Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap().with_support(Some(support()));
        let r = bag_read(State(plain.clone()), Path("1".into()), good.clone()).await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        plain.shutdown().await;
        let planet = Planet::new(7, [2, 1], vox_core::planet::Params::default()).unwrap();
        let base = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let home = Atlas { name: "home".into(), seed: 7, size: [2, 1], base, data: dir.clone(), snapshots: false, planet: Some(Arc::new(planet)), places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let options = Options { idle: Some(Duration::from_secs(60)), atlases: vec![home], ..Default::default() };
        let host = Host::start(Vec::new(), options).await.unwrap().with_support(Some(support()));
        let r = bag_read(State(host.clone()), Path("1".into()), bad.clone()).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        let r = bag_read(State(host.clone()), Path("-1".into()), good.clone()).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = bag_read(State(host.clone()), Path("1".into()), good.clone()).await;
        assert_eq!(r.status(), StatusCode::OK);
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["coins"], 0);
        // a layout of the wrong size is refused with the reason
        let empty = axum::body::Bytes::from(serde_json::to_vec(&vox_server::bag::Layout::default()).unwrap());
        let r = bag_put(State(host.clone()), Path("1".into()), good.clone(), empty.clone()).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains("slots"));
        // the bearer is checked before the body is read: a stranger gets 401 whatever the body is
        let garbage = axum::body::Bytes::from_static(b"\x00 not json at all");
        let r = bag_put(State(host.clone()), Path("1".into()), bad.clone(), garbage).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        // a body over 8 KB is refused with 413 before it is parsed
        let big = axum::body::Bytes::from(vec![b' '; 8 * 1024 + 1]);
        let r = bag_put(State(host.clone()), Path("1".into()), good.clone(), big).await;
        assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

}
