//! A player's bag for the directory (docs/design/wearable-outfits.md, section 6): `GET` and `PUT
//! /api/host/bag/{account}`, with the world secret, on the host's bag database `<data>/bags.db`,
//! which every world of this host keeps bags in (`vox_server::bag` reads and checks it). The edge
//! refuses `/api/host/` from outside.

use std::path::{Path as FilePath, PathBuf};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use vox_server::bag::BagError;

use crate::{Host, bag_imports, bag_path, bearer_is};

/// The account a bag route names: a number that fits the database's integer.
fn bag_account(s: &str) -> Option<i64> {
    s.parse::<u64>().ok().and_then(|a| i64::try_from(a).ok())
}

/// Runs one look at the bag database off the async workers (SQLite waits on the disk), with the
/// older files an account's bag is copied from the first time, and answers for it. 404 where the
/// data folder is not there, so there is no place for a bag.
async fn on_bags(data: PathBuf, f: impl FnOnce(&FilePath, &[PathBuf]) -> Result<vox_server::bag::Bag, BagError> + Send + 'static) -> Response {
    let done = tokio::task::spawn_blocking(move || data.is_dir().then(|| f(&bag_path(&data), &bag_imports(&data)))).await;
    match done {
        Ok(Some(Ok(bag))) => Json(bag).into_response(),
        Ok(Some(Err(BagError::Refused(why)))) => (StatusCode::BAD_REQUEST, why).into_response(),
        Ok(Some(Err(BagError::Internal(e)))) => {
            tracing::warn!("vox-host: a bag could not be read or arranged: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::warn!("vox-host: a bag request did not finish: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// A player's bag (wearable-outfits.md, section 6), with the world secret. The edge refuses
/// `/api/host/` from outside.
pub(crate) async fn bag_read(State(host): State<Host>, Path(account): Path<String>, h: HeaderMap) -> Response {
    let Some(sup) = host.support.clone() else { return StatusCode::NOT_FOUND.into_response() };
    if !bearer_is(&h, &sup.secret) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(account) = bag_account(&account) else { return (StatusCode::BAD_REQUEST, "an account is a number").into_response() };
    on_bags(sup.data.clone(), move |bags, imports| vox_server::bag::read_at(bags, imports, account)).await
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
    if body.len() > BAG_BODY_MOST {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let Ok(want) = serde_json::from_slice::<vox_server::bag::Layout>(&body) else {
        return (StatusCode::BAD_REQUEST, "an arrangement is a bag layout: slots, hand and belt").into_response();
    };
    on_bags(sup.data.clone(), move |bags, imports| vox_server::bag::arrange_at(bags, imports, account, &want)).await
}


#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode, header};

    use super::{bag_put, bag_read};
    use crate::{Host, Options, Support};

    /// The bag routes answer only with the world secret, work with or without a planet (the bags
    /// are in `<data>/bags.db`), and copy an old planet's bag and arrangement the first time.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_bag_route_checks_the_secret_and_reads_the_hosts_bags() {
        let dir = std::env::temp_dir().join(format!("vox-host-bag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a planet's database as the shop and the page left it before bags.db
        {
            let db = rusqlite::Connection::open(dir.join("atlas-home.db")).unwrap();
            let mut want = vox_server::bag::Layout { slots: vec![None; vox_server::bag::SLOTS], hand: None, belt: vec![None; vox_server::bag::BELT] };
            want.belt[1] = Some("carrot".into());
            db.execute_batch(
                "CREATE TABLE player_bag(account INTEGER NOT NULL, item TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(account, item));
                 CREATE TABLE player_bag_layout(account INTEGER PRIMARY KEY, layout TEXT NOT NULL);
                 INSERT INTO player_bag VALUES (7, 'carrot', 3), (7, 'coin_copper', 55);",
            )
            .unwrap();
            db.execute("INSERT INTO player_bag_layout VALUES (7, ?1)", [serde_json::to_string(&want).unwrap()]).unwrap();
        }
        let support = |data: std::path::PathBuf| Support { data, secret: "s3cret".into(), args: Vec::new() };
        let mut good = HeaderMap::new();
        good.insert(header::AUTHORIZATION, header::HeaderValue::from_static("Bearer s3cret"));
        let mut bad = HeaderMap::new();
        bad.insert(header::AUTHORIZATION, header::HeaderValue::from_static("Bearer nope"));
        let start = || Host::start(Vec::new(), Options { idle: Some(Duration::from_secs(60)), ..Default::default() });
        // no data folder: nowhere to keep a bag
        let nowhere = start().await.unwrap().with_support(Some(support(dir.join("not-there"))));
        let r = bag_read(State(nowhere.clone()), Path("1".into()), good.clone()).await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        nowhere.shutdown().await;
        // a host with no planet of its own still has bags.db
        let host = start().await.unwrap().with_support(Some(support(dir.clone())));
        let r = bag_read(State(host.clone()), Path("1".into()), bad.clone()).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        let r = bag_read(State(host.clone()), Path("-1".into()), good.clone()).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let json = |r: axum::response::Response| async move {
            assert_eq!(r.status(), StatusCode::OK);
            let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()
        };
        let new = json(bag_read(State(host.clone()), Path("1".into()), good.clone()).await).await;
        assert_eq!(new["coins"], 100, "an account's first touch gives the starter coins");
        let old = json(bag_read(State(host.clone()), Path("7".into()), good.clone()).await).await;
        assert_eq!((&old["coins"], &old["belt"][1]["id"], &old["belt"][1]["count"]), (&55.into(), &"carrot".into(), &3.into()));
        assert!(dir.join("bags.db").is_file());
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
