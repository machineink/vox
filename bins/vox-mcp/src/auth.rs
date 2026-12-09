//! Who is asking: the bearer token, checked here against the directory's keys, the challenges
//! that send a client to sign in or to ask for more scope, and the RFC 9728 metadata that tells it
//! where to sign in.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use vox_oauth::{Claims, Refused};

use crate::{Mcp, tools};

/// The JWKS is fetched again for an unknown key at most this often.
const REFETCH_AFTER: std::time::Duration = std::time::Duration::from_secs(30);
/// The longest JWKS read.
const JWKS_MOST: usize = vox_oauth::JWKS_MOST;

/// `GET /.well-known/oauth-protected-resource[/<path>]`.
pub(crate) async fn metadata(State(m): State<Mcp>) -> Response {
    let cfg = &m.0.cfg;
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"))],
        Json(json!({
            "resource": cfg.resource,
            "authorization_servers": [cfg.issuer.trim_end_matches('/')],
            "scopes_supported": tools::SCOPES,
            "bearer_methods_supported": ["header"],
            "resource_name": "Vox",
            "resource_documentation": "https://github.com/machineink/vox/blob/main/docs/design/vox-directory-build.md",
        })),
    )
        .into_response()
}

/// A challenge: 401 to sign in (again), 403 for more scope. `scope` is what to ask for.
pub(crate) fn challenge(m: &Mcp, status: StatusCode, error: Option<&str>, scope: &str) -> Response {
    let mut v = format!("Bearer resource_metadata=\"{}\", scope=\"{scope}\"", m.0.metadata);
    if let Some(e) = error {
        v.push_str(&format!(", error=\"{e}\""));
    }
    let mut r = (status, Json(json!({ "error": error.unwrap_or("unauthorized") }))).into_response();
    if let Ok(v) = HeaderValue::from_str(&v) {
        r.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }
    r
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The request's token and what it says, or the answer to send instead (boxed: a response is
/// large, and this is the rare path).
pub(crate) async fn check(m: &Mcp, h: &HeaderMap) -> Result<(String, Claims), Box<Response>> {
    let all = tools::SCOPES.join(" ");
    let Some(value) = h.get(header::AUTHORIZATION) else {
        return Err(Box::new(challenge(m, StatusCode::UNAUTHORIZED, None, &all)));
    };
    let Some(token) = value.to_str().ok().and_then(vox_oauth::bearer) else {
        return Err(Box::new(challenge(m, StatusCode::UNAUTHORIZED, Some("invalid_request"), &all)));
    };
    let mut fetched = false;
    loop {
        let said = {
            let keys = m.0.keys.read().await;
            m.0.checker.check(&keys.jwks, token, now(), None)
        };
        match said {
            Ok(claims) => return Ok((token.to_string(), claims)),
            // a key the directory has since started signing with: fetch the keys once
            Err(Refused::UnknownKey) if !fetched => {
                fetched = true;
                if let Err(e) = refetch(m).await {
                    tracing::warn!("can't fetch the directory's keys: {e}");
                    return Err(Box::new((StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "the sign-in service can't be reached; try again shortly" }))).into_response()));
                }
            }
            Err(_) => return Err(Box::new(challenge(m, StatusCode::UNAUTHORIZED, Some("invalid_token"), &all))),
        }
    }
}

/// Fetches the directory's JWKS, unless it was fetched a moment ago.
async fn refetch(m: &Mcp) -> Result<(), String> {
    let mut keys = m.0.keys.write().await;
    if keys.fetched.is_some_and(|at| at.elapsed() < REFETCH_AFTER) {
        return Ok(());
    }
    keys.fetched = Some(Instant::now());
    let r = m.0.http.get(format!("{}/api/oauth/jwks", m.directory())).send().await.map_err(|e| format!("{}", e.without_url()))?;
    if !r.status().is_success() {
        return Err(format!("it answered {}", r.status()));
    }
    let body = r.bytes().await.map_err(|e| format!("{}", e.without_url()))?;
    if body.len() > JWKS_MOST {
        return Err("its JWKS is too long".into());
    }
    let text = std::str::from_utf8(&body).map_err(|_| "its JWKS isn't UTF-8".to_string())?;
    keys.jwks = vox_oauth::Jwks::parse(text)?;
    Ok(())
}
