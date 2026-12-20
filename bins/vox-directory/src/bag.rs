//! The player's bag on the inventory (docs/design/wearable-outfits.md, section 6): the directory
//! asks the worlds' host for it (`GET /api/host/bag/{account}`, world secret) and passes the page's
//! arrangement on (`PUT /api/inventory/bag`), refused while the player is in a world.

use std::time::Duration;

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use crate::{ApiError, Directory, Res, bad, now};

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

fn oops<E>(_: E) -> ApiError {
    no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again")
}

/// The bag (wearable-outfits.md, section 6): the host answers within this long or not at all, so
/// the inventory never waits on it for long.
const BAG_WAIT: Duration = Duration::from_secs(3);
/// A player reported in a world this recently may not rearrange their bag: the world would be
/// changing items it is holding.
const BAG_IDLE: u64 = 120;
/// The most an arrangement may weigh, serialised.
const BAG_MOST: usize = 4 * 1024;

/// A player's bag as the host reads it, or `None` when there is no host or it can't answer in
/// time. The inventory's items are shown either way.
pub(crate) async fn host_bag(d: &Directory, account: u64) -> Option<Value> {
    let host = d.0.instance_host.clone()?;
    let secret = d.0.world_secret.clone()?;
    let r = d.0.http.get(format!("{host}/api/host/bag/{account}")).bearer_auth(&secret).timeout(BAG_WAIT).send().await.ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    r.json::<Value>().await.ok()
}

/// Arranges a player's bag on the host (`PUT /api/inventory/bag`). The body is the layout the host
/// reads: `slots` (24), `hand` and `belt` (4). Refused while the player is in a world.
pub(crate) async fn set_bag(State(d): State<Directory>, h: HeaderMap, Json(body): Json<Value>) -> Res<Json<Value>> {
    // on the launcher's allow-list too: arranging the bag cannot take over the account
    let (id, _) = d.who_allowed(&h)?;
    let since = now().saturating_sub(BAG_IDLE) as i64;
    let there: Option<i64> = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT at FROM whereabouts WHERE account = ?1 AND at > ?2 LIMIT 1", params![id as i64, since], |r| r.get(0))
            .optional()
            .map_err(oops)?
    };
    if there.is_some() {
        return Err(no(StatusCode::CONFLICT, "Leave the world first: your bag is in use."));
    }
    let (Some(host), Some(secret)) = (d.0.instance_host.clone(), d.0.world_secret.clone()) else {
        return Err(no(StatusCode::NOT_FOUND, "there are no bags here"));
    };
    if !body.is_object() {
        return Err(bad("an arrangement is an object"));
    }
    if body.to_string().len() > BAG_MOST {
        return Err(no(StatusCode::PAYLOAD_TOO_LARGE, "that arrangement is too large"));
    }
    let r = d
        .0
        .http
        .put(format!("{host}/api/host/bag/{id}"))
        .bearer_auth(&secret)
        .timeout(BAG_WAIT)
        .json(&body)
        .send()
        .await
        .map_err(|_| no(StatusCode::BAD_GATEWAY, "the bag can't be reached just now"))?;
    match r.status().as_u16() {
        200 => {
            let bag = r.json::<Value>().await.map_err(|_| no(StatusCode::BAD_GATEWAY, "the bag can't be read just now"))?;
            Ok(Json(bag))
        }
        // the host's sentence says why; it is shown as it is, capped
        400 => {
            let text: String = r.text().await.unwrap_or_default().chars().take(200).collect();
            let why = if text.trim().is_empty() { "the bag refused that arrangement".to_string() } else { text };
            Err(bad(why))
        }
        // a host that cannot read the arrangement (wrong type or content) is the player's refusal too
        415 | 422 => Err(bad("the bag refused that arrangement")),
        _ => Err(no(StatusCode::BAD_GATEWAY, "the bag can't be changed just now")),
    }
}
