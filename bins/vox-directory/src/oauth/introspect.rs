//! Token introspection (RFC 7662, task A7): an API that can't check access tokens itself asks
//! the directory whether one is live. Each API (resource) that may ask has its own secret; the
//! operators list the secrets' SHA-256 (`--oauth-introspect <file>` or `VOX_OAUTH_INTROSPECT`, a
//! JSON object of resource URL to 64 hex digits), so the directory never holds them. An API sends
//! `Authorization: Bearer <its secret>` and learns only about tokens meant for it: any other token
//! answers `{"active": false}`, the same as a forged or expired one.
//!
//! A token is live when its signature, issuer, audience and expiry hold (no leeway here) and the
//! sign-in it came from (its `sid`, the refresh token family) is still live: signing an app out on
//! `/apps`, revoking its refresh token, or a replayed refresh token revoking its family, ends its
//! tokens here at once rather than after their ten minutes.

use super::*;

/// The most APIs that may ask.
const CALLERS_MOST: usize = 16;

impl Directory {
    /// Lets the APIs in `text` (resource URL to the SHA-256 of its secret, in hex) introspect
    /// tokens. Errors name an entry by its place, never its text.
    pub fn set_oauth_introspect(&self, text: &str) -> Result<usize, String> {
        let o = self.oauth().ok_or("turn the OAuth server on first")?;
        let list: serde_json::Map<String, Value> =
            serde_json::from_str(text).map_err(|e| format!("not an object of resource URL to secret hash ({:?} error at line {}, column {})", e.classify(), e.line(), e.column()))?;
        if list.is_empty() || list.len() > CALLERS_MOST {
            return Err(format!("name 1 to {CALLERS_MOST} APIs"));
        }
        let mut callers = Vec::new();
        for (i, (resource, hash)) in list.iter().enumerate() {
            if !o.resources.iter().any(|r| r == resource) {
                return Err(format!("entry {}: not one of the resources tokens are issued for", i + 1));
            }
            let hash = hash.as_str().and_then(unhex32).ok_or_else(|| format!("entry {}: the secret's SHA-256 is 64 hex digits", i + 1))?;
            if callers.iter().any(|(_, h): &(String, [u8; 32])| *h == hash) {
                return Err(format!("entry {}: every API needs its own secret", i + 1));
            }
            callers.push((resource.clone(), hash));
        }
        let n = callers.len();
        let _ = o.introspect.set(callers);
        Ok(n)
    }
}

fn unhex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The resource whose secret this is. Every entry is compared, whatever matches.
pub(super) fn caller<'a>(callers: &'a [(String, [u8; 32])], secret: &str) -> Option<&'a str> {
    let presented: [u8; 32] = Sha256::digest(secret.as_bytes()).into();
    let mut found = None;
    for (resource, hash) in callers {
        if same(hash, &presented) {
            found = Some(resource.as_str());
        }
    }
    found
}

pub(super) fn refuse_caller() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer")), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(json!({ "error": "invalid_client", "error_description": "send this API's introspection secret as a bearer token" })),
    )
        .into_response()
}

pub(super) fn answer(v: Value) -> Response {
    ([(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], Json(v)).into_response()
}

/// `POST /api/oauth/introspect`: `token=<access token>` from an API with its secret.
pub(crate) async fn introspect(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let Some(callers) = o.introspect.get() else { return not_on() };
    if d.tried_up_to(&format!("otoken:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        return oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests from this address: wait a few minutes").into_response();
    }
    let secret = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(vox_oauth::bearer);
    let Some(resource) = secret.and_then(|s| caller(callers, s)) else { return refuse_caller() };
    let f = match form(&h, &body) {
        Ok(f) => f,
        Err(e) => return e.into_response(),
    };
    let Some(token) = f.get("token").filter(|t| !t.is_empty()) else {
        return oerr(StatusCode::BAD_REQUEST, "invalid_request", "send the token").into_response();
    };
    answer(live(&d, o, resource, token).map(|l| l.said).unwrap_or_else(|| json!({ "active": false })))
}

/// The sign-in a token came from, read once its signature has been checked.
fn sid_of(token: &str) -> Option<String> {
    let claims: Value = serde_json::from_slice(&B64.decode(token.split('.').nth(1)?).ok()?).ok()?;
    claims.get("sid")?.as_str().map(str::to_string)
}

/// A live token: what introspection says of it, and whose it is.
pub(super) struct Live {
    pub(super) said: Value,
    pub(super) account: u64,
    pub(super) scopes: Vec<String>,
}

/// What a live token says, or None.
pub(super) fn live(d: &Directory, o: &OAuth, resource: &str, token: &str) -> Option<Live> {
    let keys: Vec<Value> = o
        .keys
        .iter()
        .map(|(kid, key)| json!({"kty": "OKP", "crv": "Ed25519", "alg": "EdDSA", "kid": kid, "x": B64.encode(key.verifying_key().as_bytes())}))
        .collect();
    let jwks = vox_oauth::Jwks::parse(&json!({ "keys": keys }).to_string()).ok()?;
    let t = now();
    let claims = vox_oauth::Checker::new(o.issuer.clone(), resource).check(&jwks, token, t, None).ok()?;
    // the checker allows a minute's leeway for clocks elsewhere; this is the clock that issued it
    if claims.exp <= t {
        return None;
    }
    let client = claims.client_id.as_deref()?;
    let family = sid_of(token)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let account = urn::account_of(&db, &claims.sub)?;
    let held: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM oauth_refresh
             WHERE family = ?1 AND account = ?2 AND client = ?3 AND resource = ?4 AND used = 0 AND expires > ?5",
            params![family, account as i64, client, resource, t as i64],
            |r| r.get(0),
        )
        .ok()?;
    if held == 0 {
        return None;
    }
    let mut v = json!({
        "active": true,
        "token_type": "Bearer",
        "scope": claims.scopes.join(" "),
        "client_id": client,
        "sub": claims.sub,
        "aud": resource,
        "iss": o.issuer,
        "exp": claims.exp,
    });
    if let Some(iat) = claims.iat {
        v["iat"] = json!(iat);
    }
    if let Some(jti) = claims.jti {
        v["jti"] = json!(jti);
    }
    Some(Live { said: v, account, scopes: claims.scopes })
}
