//! The OAuth 2.1 authorization server (ADR 0015): apps act for a vox account with short access
//! tokens, never with its session or its password.
//!
//! The profile is narrow on purpose:
//!
//! - **Authorization code with PKCE (S256) only.** No implicit grant, no passwords, no client
//!   secrets: every client is public and proves itself with its verifier. Redirect URIs match
//!   exactly, as registered.
//! - **Clients are registered by the operators** (`--oauth-clients <file>`): first-party apps,
//!   which are allowed without a consent screen. Third-party apps are named by a Client ID Metadata
//!   Document (an https client id, fetched with SSRF guards: `cimd`) when the operators allow them
//!   (`--oauth-cimd-scope`), and each person allows an app on the site's consent page before its
//!   first code (`GET`/`POST /api/oauth/consent`).
//! - **One resource per token** (RFC 8707): the token's `aud` is the one API it is for, from the
//!   operators' list (`--oauth-resource`), so a token for one service is refused by another.
//! - **Access tokens** are JWTs (RFC 9068, `typ: at+jwt`), signed with Ed25519 (`EdDSA`), ten
//!   minutes long. `sub` is the account's URN (ADR 0010), never its row id or name. The signing
//!   key is derived from the directory's key over its own domain, so an access token's signature
//!   can never pass for a player token's, and the public half is at `GET /api/oauth/jwks`.
//! - **Refresh tokens** (`vr1_...`) are used once: each use answers a new pair and spends the old
//!   one. Using a spent one (a stolen copy, or the app's own after a thief's) revokes its whole
//!   family, as does replaying an authorization code. A family lasts at most 180 days, and a
//!   refresh token goes stale after 30 days unused.
//! - Only SHA-256 hashes of codes and refresh tokens are stored, as with sessions.
//!
//! Endpoints: `GET /.well-known/oauth-authorization-server` (RFC 8414), `GET
//! /auth/oauth/authorize`, `POST /api/oauth/token`, `POST /api/oauth/revoke` (RFC 7009) and `GET
//! /api/oauth/jwks`. The authorization answer carries `iss` (RFC 9207). Errors follow RFC 6749
//! section 5.2: `{"error": "...", "error_description": "..."}`.
//!
//! A browser that isn't signed in is sent to the site's `/oauth` page with the same query; it
//! signs in there and comes back here.

#[allow(unused_imports)]
use super::*;
use crate::cimd::{Cimd, ClientDocument};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::Signer;

mod introspect;
mod reads;
pub(super) use introspect::introspect;
pub(super) use reads::read;

/// How long an authorization code lasts, s.
const CODE_LIFETIME: u64 = 60;
/// How long an access token lasts, s.
pub const ACCESS_LIFETIME: u64 = 600;
/// A refresh token unused this long is refused, s.
const REFRESH_IDLE: u64 = 30 * 24 * 3600;
/// The longest a family of refresh tokens lasts from its first sign-in, s.
const FAMILY_MOST: u64 = 180 * 24 * 3600;
/// Starts every refresh token, so one is easy to spot (and to scrub from logs).
const REFRESH_PREFIX: &str = "vr1_";
/// Token and revocation requests one address may make in `WINDOW`.
const REQUESTS_PER_ADDRESS: u32 = 60;
/// Codes one account may be issued in `WINDOW`.
const CODES_PER_ACCOUNT: u32 = 30;
/// Mixed with the directory's key to make the access-token key: a different key from the one
/// that signs player tokens, with no second secret to keep.
const KEY_DOMAIN: &[u8] = b"vox oauth access token key v1\0";
/// The most a `state` may be, in bytes.
const STATE_MOST: usize = 512;

/// An app the operators registered.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct OAuthClient {
    pub client_id: String,
    /// what people see it called
    pub name: String,
    /// where codes may be sent, matched exactly
    pub redirect_uris: Vec<String>,
    /// the scopes it may ask for; a request without `scope` gets all of them
    pub scopes: Vec<String>,
    /// A first-party site of ours (vox.fail) signing in through the directory: it asks for no
    /// resource, and its codes are traded at `/api/oauth/session` for that site's session cookie,
    /// never for tokens.
    #[serde(default)]
    pub session: bool,
}

/// The resource a session client's codes are stored with, which no API can name (an API's
/// resource is an https URL).
const SESSION_RESOURCE: &str = "session";

/// The most signing keys listed at once: the one signing, the next, and the last one leaving.
pub const KEYS_MOST: usize = 4;

/// Where an access-token signing key comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthKey {
    /// The key derived from the directory's own seed (the default, and the key before any rotation).
    Seed,
    /// An Ed25519 seed from the operators' secret store.
    Given([u8; 32]),
}

impl OAuthKey {
    /// Reads a list of keys: `seed`, or 64 hex digits, separated by spaces or lines. The error
    /// names a key by its place only, never its text.
    pub fn parse_list(text: &str) -> Result<Vec<OAuthKey>, String> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| {
                if w == "seed" {
                    return Ok(OAuthKey::Seed);
                }
                let refused = || format!("key {} is neither `seed` nor 64 hex digits", i + 1);
                if w.len() != 64 || !w.is_ascii() {
                    return Err(refused());
                }
                let mut seed = [0u8; 32];
                for (j, byte) in seed.iter_mut().enumerate() {
                    *byte = u8::from_str_radix(&w[j * 2..j * 2 + 2], 16).map_err(|_| refused())?;
                }
                Ok(OAuthKey::Given(seed))
            })
            .collect()
    }
}

/// The server's settings, set once at start (`set_oauth`).
pub(super) struct OAuth {
    issuer: String,
    clients: Vec<OAuthClient>,
    resources: Vec<String>,
    /// The signing keys with their `kid`s: the first signs, all are published.
    keys: Vec<(String, SigningKey)>,
    /// Third-party apps named by a Client ID Metadata Document (A10), when the operators allow them.
    cimd: std::sync::OnceLock<Cimd>,
    /// The APIs that may introspect tokens (A7): each resource and its secret's SHA-256.
    introspect: std::sync::OnceLock<Vec<(String, [u8; 32])>>,
}

impl OAuth {
    fn client(&self, id: &str) -> Option<&OAuthClient> {
        self.clients.iter().find(|c| c.client_id == id)
    }

    /// A registered app, or (when third-party apps are on) an app named by a document's URL. The
    /// second is only a name to match a code or refresh token against: the document itself is read
    /// at authorize, never at the token endpoint, so that endpoint fetches nothing.
    fn token_client(&self, id: &str) -> Option<OAuthClient> {
        if let Some(c) = self.client(id) {
            return Some(c.clone());
        }
        (self.cimd.get().is_some() && Cimd::is_document_id(id))
            .then(|| OAuthClient { client_id: id.to_string(), name: String::new(), redirect_uris: vec![], scopes: vec![], session: false })
    }

    /// The origin (`https://app.example`) a browser app calls from, when it is one of a client's
    /// redirect URIs' origins: such an app may read the token endpoint's answers.
    fn allowed_origin(&self, origin: &str) -> bool {
        self.clients.iter().flat_map(|c| &c.redirect_uris).any(|r| redirect_origin_is(r, origin))
            || self.cimd.get().is_some_and(|c| c.knows_redirect_origin(origin, redirect_origin_is))
    }
}

/// Is `r` an http(s) redirect URI on `origin`?
fn redirect_origin_is(r: &str, origin: &str) -> bool {
    url::Url::parse(r).is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.origin().ascii_serialization() == origin)
}

/// Is `s` an http(s) URL without a fragment, and https unless it is a loopback address?
pub(crate) fn web_url(s: &str) -> bool {
    let Ok(u) = url::Url::parse(s) else { return false };
    let loopback = matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    u.fragment().is_none() && u.username().is_empty() && u.password().is_none() && (u.scheme() == "https" || (u.scheme() == "http" && loopback))
}

/// Can `s` be a redirect URI? A web URL (above), or a native app's private-use scheme named
/// after a domain it owns (RFC 8252 section 7.1: `app.vox.pet:/callback`).
pub(crate) fn redirect_ok(s: &str) -> bool {
    if web_url(s) {
        return true;
    }
    let Ok(u) = url::Url::parse(s) else { return false };
    u.fragment().is_none()
        && u.scheme().contains('.')
        && !matches!(u.scheme(), "javascript" | "data" | "file" | "blob")
        && u.host().is_none()
}

/// A scope token (RFC 6749 section 3.3): printable ASCII but space, `"` and `\`.
fn scope_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b == 0x21 || (0x23..=0x5B).contains(&b) || (0x5D..=0x7E).contains(&b))
}

impl Directory {
    /// Turns the authorization server on: its issuer (the public URL, no trailing slash), the
    /// registered apps and the APIs tokens may be for. Without it the OAuth routes answer 404.
    /// Set once; a second call changes nothing. Tokens are signed with the key derived from the
    /// directory's seed; [`Directory::set_oauth_keys`] names others.
    pub fn set_oauth(&self, issuer: &str, clients: Vec<OAuthClient>, resources: Vec<String>) -> Result<(), String> {
        self.set_oauth_keys(issuer, clients, resources, &[OAuthKey::Seed])
    }

    /// [`Directory::set_oauth`] with the signing keys given: the first signs, and every one is
    /// listed in the JWKS, so tokens signed by a key stay good until it leaves the list
    /// (rotation: deploy/README.md).
    pub fn set_oauth_keys(&self, issuer: &str, clients: Vec<OAuthClient>, resources: Vec<String>, keys: &[OAuthKey]) -> Result<(), String> {
        let issuer = issuer.trim_end_matches('/').to_string();
        if !web_url(&issuer) || url::Url::parse(&issuer).is_ok_and(|u| u.query().is_some()) {
            return Err(format!("the OAuth issuer {issuer} must be an https URL with no query"));
        }
        if resources.is_empty() {
            return Err("name at least one --oauth-resource that tokens may be for".into());
        }
        for r in &resources {
            if !web_url(r) {
                return Err(format!("the OAuth resource {r} must be an https URL with no fragment"));
            }
        }
        let mut ids = std::collections::HashSet::new();
        for c in &clients {
            let id_ok = (1..=128).contains(&c.client_id.len()) && c.client_id.bytes().all(|b| b.is_ascii_graphic());
            if !id_ok || !ids.insert(c.client_id.clone()) {
                return Err(format!("OAuth client {:?}: ids are 1 to 128 printable characters, each once", c.client_id));
            }
            if c.name.trim().is_empty() || c.name.chars().any(char::is_control) {
                return Err(format!("OAuth client {}: give it a name", c.client_id));
            }
            if c.redirect_uris.is_empty() || !c.redirect_uris.iter().all(|r| redirect_ok(r)) {
                return Err(format!(
                    "OAuth client {}: redirect URIs are https (or http on loopback) or a private-use scheme like app.example:/cb",
                    c.client_id
                ));
            }
            if c.session && !c.redirect_uris.iter().all(|r| web_url(r)) {
                return Err(format!("OAuth client {}: a session client's redirect URIs are web pages", c.client_id));
            }
            // a session client gets no tokens, so it may list no scopes
            if (c.scopes.is_empty() && !c.session) || !c.scopes.iter().all(|s| scope_ok(s)) {
                return Err(format!("OAuth client {}: list its scopes", c.client_id));
            }
        }
        if keys.is_empty() || keys.len() > KEYS_MOST {
            return Err(format!("name 1 to {KEYS_MOST} OAuth signing keys"));
        }
        let mut signing: Vec<(String, SigningKey)> = Vec::new();
        for (i, k) in keys.iter().enumerate() {
            let seed = match k {
                OAuthKey::Given(seed) => *seed,
                OAuthKey::Seed => {
                    let mut seed = [0u8; 32];
                    seed.copy_from_slice(&Sha256::digest([KEY_DOMAIN, &self.0.key.to_bytes()].concat()));
                    seed
                }
            };
            let key = auth::key_from_seed(seed);
            let kid: String = Sha256::digest(key.verifying_key().as_bytes())[..8].iter().map(|x| format!("{x:02x}")).collect();
            if signing.iter().any(|(id, _)| *id == kid) {
                return Err(format!("OAuth signing key {} is listed twice", i + 1));
            }
            signing.push((kid, key));
        }
        let _ = self.0.oauth.set(OAuth { issuer, clients, resources, keys: signing, cimd: Default::default(), introspect: Default::default() });
        Ok(())
    }

    /// Lets third-party apps sign in by Client ID Metadata Document (A10), asking for at most
    /// `scopes`; each signs in only with the person's consent. Needs `set_oauth` first. Off until
    /// called, and a second call changes nothing. `allow_loopback` is for local play and tests.
    pub fn set_oauth_cimd(&self, scopes: Vec<String>, allow_loopback: bool) -> Result<(), String> {
        let o = self.oauth().ok_or("turn the OAuth server on first")?;
        if scopes.is_empty() || !scopes.iter().all(|s| scope_ok(s)) {
            return Err("name the scopes third-party apps may ask for".into());
        }
        let _ = o.cimd.set(Cimd::new(scopes, allow_loopback));
        Ok(())
    }

    fn oauth(&self) -> Option<&OAuth> {
        self.0.oauth.get()
    }

    /// Where a first-party site signs in when the directory is on another host (ADR 0009): each
    /// session client's authorize endpoint, id and redirect. A page whose origin is a redirect's
    /// and not the issuer's sends its visitors there; the directory's own pages sign in here.
    pub(crate) fn sign_in_through(&self) -> Vec<Value> {
        let Some(o) = self.oauth() else { return vec![] };
        o.clients
            .iter()
            .filter(|c| c.session)
            .flat_map(|c| {
                c.redirect_uris.iter().map(|r| {
                    json!({ "authorize": format!("{}/auth/oauth/authorize", o.issuer), "client_id": c.client_id, "redirect_uri": r })
                })
            })
            .collect()
    }

    /// The public half of the key signing access tokens now, for checking tokens in tests and tools.
    pub fn oauth_public_key(&self) -> Option<[u8; 32]> {
        self.oauth().map(|o| o.keys[0].1.verifying_key().to_bytes())
    }
}

/// Makes the tables the server keeps.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS oauth_codes (
             hash TEXT PRIMARY KEY, client TEXT NOT NULL, account INTEGER NOT NULL, redirect TEXT NOT NULL,
             challenge TEXT NOT NULL, scope TEXT NOT NULL, resource TEXT NOT NULL, expires INTEGER NOT NULL,
             used INTEGER NOT NULL DEFAULT 0, family TEXT);
         CREATE TABLE IF NOT EXISTS oauth_refresh (
             hash TEXT PRIMARY KEY, family TEXT NOT NULL, client TEXT NOT NULL, account INTEGER NOT NULL,
             scope TEXT NOT NULL, resource TEXT NOT NULL, started INTEGER NOT NULL, expires INTEGER NOT NULL,
             used INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS oauth_consents (
             account INTEGER NOT NULL, client TEXT NOT NULL, scope TEXT NOT NULL, sends_to TEXT NOT NULL, granted INTEGER NOT NULL,
             PRIMARY KEY (account, client));
         CREATE INDEX IF NOT EXISTS oauth_refresh_family ON oauth_refresh (family);
         CREATE INDEX IF NOT EXISTS oauth_refresh_expires ON oauth_refresh (expires);",
    )
    .map_err(|e| e.to_string())
}

/// Forget expired codes and refresh tokens (run with the launcher's prune). A spent code is kept
/// until it expires, so a replay within its minute still revokes what it made.
pub(super) fn prune(db: &Connection) {
    let t = now() as i64;
    let _ = db.execute("DELETE FROM oauth_codes WHERE expires < ?1", params![t]);
    let _ = db.execute("DELETE FROM oauth_refresh WHERE expires < ?1", params![t]);
}

/// An OAuth error answer (RFC 6749 section 5.2).
struct OErr(StatusCode, &'static str, &'static str);

impl IntoResponse for OErr {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1, "error_description": self.2 }))).into_response()
    }
}

fn oerr(status: StatusCode, error: &'static str, description: &'static str) -> OErr {
    OErr(status, error, description)
}

fn invalid_grant(description: &'static str) -> OErr {
    oerr(StatusCode::BAD_REQUEST, "invalid_grant", description)
}

fn not_on() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "OAuth isn't offered here" }))).into_response()
}

/// A query or form body's pairs, or None when a name comes twice (RFC 6749 section 3.1: no
/// parameter may be sent more than once).
fn pairs(s: &str) -> Option<HashMap<String, String>> {
    pairs_but(s, &[])
}

/// As `pairs`, but the names in `repeatable` may come more than once (the first is kept):
/// `resource` may legally repeat (RFC 8707), and is refused later with an error for the app.
fn pairs_but(s: &str, repeatable: &[&str]) -> Option<HashMap<String, String>> {
    let mut m = HashMap::new();
    for (k, v) in url::form_urlencoded::parse(s.as_bytes()) {
        let k = k.into_owned();
        if m.contains_key(&k) {
            if repeatable.contains(&k.as_str()) {
                continue;
            }
            return None;
        }
        m.insert(k, v.into_owned());
    }
    Some(m)
}

/// How many times `name` appears in a query: `resource` may legally come more than once, which
/// this server refuses.
fn count(s: &str, name: &str) -> usize {
    url::form_urlencoded::parse(s.as_bytes()).filter(|(k, _)| k == name).count()
}

/// Equal bytes, compared without stopping at the first difference.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// `GET /.well-known/oauth-authorization-server`: what this server does (RFC 8414).
pub(super) async fn metadata(State(d): State<Directory>) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let mut scopes: Vec<&str> = o.clients.iter().filter(|c| !c.session).flat_map(|c| c.scopes.iter().map(String::as_str)).collect();
    if let Some(c) = o.cimd.get() {
        scopes.extend(c.allowed_scopes().iter().map(String::as_str));
    }
    scopes.sort_unstable();
    scopes.dedup();
    let i = &o.issuer;
    let mut meta = json!({
        "issuer": i,
        "authorization_endpoint": format!("{i}/auth/oauth/authorize"),
        "token_endpoint": format!("{i}/api/oauth/token"),
        "revocation_endpoint": format!("{i}/api/oauth/revoke"),
        "jwks_uri": format!("{i}/api/oauth/jwks"),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": scopes,
        "authorization_response_iss_parameter_supported": true,
        "client_id_metadata_document_supported": o.cimd.get().is_some(),
    });
    // introspection (A7) is for the APIs the operators listed, so it is named only when on
    if o.introspect.get().is_some() {
        meta["introspection_endpoint"] = json!(format!("{i}/api/oauth/introspect"));
    }
    Json(meta).into_response()
}

/// `GET /api/oauth/jwks`: the key access tokens are signed with.
pub(super) async fn jwks(State(d): State<Directory>) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let keys: Vec<Value> = o
        .keys
        .iter()
        .map(|(kid, key)| json!({"kty": "OKP", "crv": "Ed25519", "alg": "EdDSA", "use": "sig", "kid": kid, "x": B64.encode(key.verifying_key().as_bytes())}))
        .collect();
    Json(json!({ "keys": keys })).into_response()
}

/// An answer for a request whose app or redirect URI can't be trusted: shown in the browser,
/// never sent on (RFC 6749 section 4.1.2.1).
fn refuse_here(description: &str) -> Response {
    (StatusCode::BAD_REQUEST, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], format!("This sign-in link is broken: {description}"))
        .into_response()
}

/// The URL that sends the browser back to the app at `redirect` with `extra` added to its query,
/// and `state` and `iss` (RFC 9207).
fn back_url(redirect: &str, state: Option<&str>, issuer: &str, extra: &[(&str, &str)]) -> Option<String> {
    let mut u = url::Url::parse(redirect).ok()?;
    {
        let mut q = u.query_pairs_mut();
        for (k, v) in extra {
            q.append_pair(k, v);
        }
        if let Some(s) = state {
            q.append_pair("state", s);
        }
        q.append_pair("iss", issuer);
    }
    HeaderValue::from_str(u.as_str()).ok()?;
    Some(u.into())
}

/// Sends the browser back to the app: [`back_url`] as a redirect.
fn back_to(redirect: &str, state: Option<&str>, issuer: &str, extra: &[(&str, &str)]) -> Response {
    let Some(to) = back_url(redirect, state, issuer, extra).and_then(|u| HeaderValue::from_str(&u).ok()) else {
        return refuse_here("the redirect URI");
    };
    (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
}

/// An app as the authorize step sees it: registered by the operators, or a third party named by a
/// metadata document.
struct Party {
    id: String,
    name: String,
    redirect_uris: Vec<String>,
    scopes: Vec<String>,
    session: bool,
    /// from a document: it signs in only with the person's consent
    third_party: bool,
    uri: Option<String>,
}

impl Party {
    fn registered(c: &OAuthClient) -> Party {
        Party {
            id: c.client_id.clone(),
            name: c.name.clone(),
            redirect_uris: c.redirect_uris.clone(),
            scopes: c.scopes.clone(),
            session: c.session,
            third_party: false,
            uri: None,
        }
    }

    fn document(c: &ClientDocument) -> Party {
        Party {
            id: c.client_id.clone(),
            name: c.name.clone(),
            redirect_uris: c.redirect_uris.clone(),
            scopes: c.scopes.clone(),
            session: false,
            third_party: true,
            uri: c.client_uri.clone(),
        }
    }
}

/// An authorize request that checked out.
struct Request {
    party: Party,
    redirect: String,
    state: Option<String>,
    challenge: String,
    scope: Vec<String>,
    resource: String,
}

/// Why an authorize request can't go on: shown here when the app or its redirect can't be
/// trusted, else sent back to the app.
enum Refusal {
    Here(String),
    Back { error: &'static str, description: &'static str, redirect: String, state: Option<String> },
}

impl Refusal {
    fn answer(self, o: &OAuth) -> Response {
        match self {
            Refusal::Here(why) => refuse_here(&why),
            Refusal::Back { error, description, redirect, state } => {
                back_to(&redirect, state.as_deref(), &o.issuer, &[("error", error), ("error_description", description)])
            }
        }
    }

    /// For the consent page's calls: what to tell the person.
    fn said(&self) -> String {
        match self {
            Refusal::Here(why) => format!("This sign-in link is broken: {why}"),
            Refusal::Back { description, .. } => format!("This sign-in link is broken: {description}"),
        }
    }
}

/// Third-party documents fetched per address in `WINDOW`.
const DOCUMENT_REQUESTS_PER_ADDRESS: u32 = 30;

/// Checks everything in an authorize query but who is signed in: the app (registered, or read
/// from its metadata document), its redirect, the PKCE challenge, scope and resource.
async fn check_request(d: &Directory, o: &OAuth, visitor: &str, raw: &str) -> Result<Request, Refusal> {
    let Some(q) = pairs_but(raw, &["resource"]) else { return Err(Refusal::Here("a parameter comes twice".into())) };
    let get = |k: &str| q.get(k).map(String::as_str).filter(|v| !v.is_empty());
    let id = get("client_id").ok_or_else(|| Refusal::Here("this app isn't known here".into()))?;
    let party = if let Some(c) = o.client(id) {
        Party::registered(c)
    } else if let Some(cimd) = o.cimd.get().filter(|_| Cimd::is_document_id(id)) {
        if d.tried_up_to(&format!("ocimd:{visitor}"), DOCUMENT_REQUESTS_PER_ADDRESS) {
            return Err(Refusal::Here("too many sign-ins from this address: wait a few minutes".into()));
        }
        let doc = cimd.resolve(id).await.map_err(Refusal::Here)?;
        Party::document(&doc)
    } else {
        return Err(Refusal::Here("this app isn't known here".into()));
    };
    let Some(redirect) = get("redirect_uri").filter(|r| party.redirect_uris.iter().any(|x| x == r)) else {
        return Err(Refusal::Here("the app's redirect URI isn't one it registered".into()));
    };
    // from here on, problems go back to the app
    let state = get("state");
    let back = |error: &'static str, description: &'static str, state: Option<&str>| Refusal::Back {
        error,
        description,
        redirect: redirect.to_string(),
        state: state.map(String::from),
    };
    if state.is_some_and(|s| s.len() > STATE_MOST) {
        return Err(back("invalid_request", "state is too long", None));
    }
    if get("response_type") != Some("code") {
        return Err(back("unsupported_response_type", "only response_type=code", state));
    }
    if get("code_challenge_method") != Some("S256") {
        return Err(back("invalid_request", "PKCE with code_challenge_method=S256 is required", state));
    }
    let challenge = get("code_challenge").unwrap_or_default();
    if challenge.len() != 43 || !challenge.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(back("invalid_request", "code_challenge is 43 base64url characters", state));
    }
    let scope: Vec<String> = match get("scope") {
        None => party.scopes.clone(),
        Some(s) => {
            let mut seen = std::collections::HashSet::new();
            let wanted: Vec<&str> = s.split(' ').filter(|t| !t.is_empty() && seen.insert(*t)).collect();
            if wanted.is_empty() || !wanted.iter().all(|w| party.scopes.iter().any(|c| c == w)) {
                return Err(back("invalid_scope", "this app may not ask for that", state));
            }
            wanted.into_iter().map(String::from).collect()
        }
    };
    let resource = if party.session {
        // a site signing in for a session: no tokens, so no API to name
        if count(raw, "resource") != 0 {
            return Err(back("invalid_target", "this app signs in for a session and names no resource", state));
        }
        SESSION_RESOURCE.to_string()
    } else {
        if count(raw, "resource") != 1 {
            return Err(back("invalid_target", "name exactly one resource", state));
        }
        match get("resource").filter(|r| o.resources.iter().any(|x| x == r)) {
            Some(r) => r.to_string(),
            None => return Err(back("invalid_target", "tokens aren't issued for that resource", state)),
        }
    };
    Ok(Request { redirect: redirect.to_string(), state: state.map(String::from), challenge: challenge.to_string(), scope, resource, party })
}

/// Saves a one-minute code for `account` and the URL that sends it to the app. Err: the error
/// and its description, to send back to the app.
fn issue_code(d: &Directory, o: &OAuth, account: u64, r: &Request) -> Result<String, (&'static str, &'static str)> {
    if d.tried_up_to(&format!("ocode:{account}"), CODES_PER_ACCOUNT) {
        return Err(("temporarily_unavailable", "too many sign-ins: wait a few minutes"));
    }
    let code = random_hex(32);
    let saved = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.execute(
            "INSERT INTO oauth_codes (hash, client, account, redirect, challenge, scope, resource, expires)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![sha(&code), r.party.id, account as i64, r.redirect, r.challenge, r.scope.join(" "), r.resource, (now() + CODE_LIFETIME) as i64],
        )
    };
    if saved.is_err() {
        return Err(("server_error", "couldn't save the sign-in"));
    }
    back_url(&r.redirect, r.state.as_deref(), &o.issuer, &[("code", &code)]).ok_or(("server_error", "the redirect URI"))
}

/// Where a request sends the person, as the consent page says it (an origin, or `scheme:` for a
/// private-use scheme). What was allowed is tied to it: an app that moves its redirect asks again.
fn sends_to(redirect: &str) -> String {
    url::Url::parse(redirect).map(|u| if u.has_host() { u.origin().ascii_serialization() } else { format!("{}:", u.scheme()) }).unwrap_or_default()
}

/// Has `account` allowed this third-party app every scope asked for, sending to where it sends now?
fn consented(d: &Directory, account: u64, r: &Request) -> bool {
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let granted: Option<(String, String)> = db
        .query_row("SELECT scope, sends_to FROM oauth_consents WHERE account = ?1 AND client = ?2", params![account as i64, r.party.id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
        .ok()
        .flatten();
    granted.is_some_and(|(g, to)| to == sends_to(&r.redirect) && r.scope.iter().all(|s| g.split(' ').any(|x| x == s)))
}

/// Remembers that `account` allowed the app these scopes, sending to where this request sends. What
/// was allowed before is kept only if it was for the same place.
fn consent_to(d: &Directory, account: u64, r: &Request) -> bool {
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let to = sends_to(&r.redirect);
    let before: Option<(String, String)> = db
        .query_row("SELECT scope, sends_to FROM oauth_consents WHERE account = ?1 AND client = ?2", params![account as i64, r.party.id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
        .ok()
        .flatten();
    let kept = before.filter(|(_, was)| *was == to).map(|(scope, _)| scope).unwrap_or_default();
    let mut all: Vec<&str> = kept.split(' ').filter(|s| !s.is_empty()).collect();
    for s in &r.scope {
        if !all.contains(&s.as_str()) {
            all.push(s);
        }
    }
    db.execute(
        "INSERT INTO oauth_consents (account, client, scope, sends_to, granted) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account, client) DO UPDATE SET scope = excluded.scope, sends_to = excluded.sends_to, granted = excluded.granted",
        params![account as i64, r.party.id, all.join(" "), to, now() as i64],
    )
    .is_ok()
}

/// `GET /auth/oauth/authorize`: a signed-in browser gets a one-minute code sent to the app. A
/// third-party app's first sign-in goes to the consent page first.
pub(super) async fn authorize(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, RawQuery(raw): RawQuery) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let raw = raw.unwrap_or_default();
    let req = match check_request(&d, o, &d.visitor(addr, &h), &raw).await {
        Ok(r) => r,
        Err(why) => return why.answer(o),
    };
    let fail = |error: &str, description: &str| back_to(&req.redirect, req.state.as_deref(), &o.issuer, &[("error", error), ("error_description", description)]);
    let prompt_none = pairs_but(&raw, &["resource"]).is_some_and(|q| q.get("prompt").map(String::as_str) == Some("none"));
    let Some((account, _)) = d.account(&h) else {
        if prompt_none {
            return fail("login_required", "sign in first");
        }
        // the site's page signs the browser in and comes back here with the same query
        let Ok(to) = HeaderValue::from_str(&format!("/oauth?{raw}")) else { return refuse_here("the query") };
        return (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response();
    };
    if req.party.third_party && !consented(&d, account, &req) {
        if prompt_none {
            return fail("consent_required", "the person hasn't allowed this app yet");
        }
        // the site's page asks, and its answer comes from /api/oauth/consent
        let Ok(to) = HeaderValue::from_str(&format!("/consent?{raw}")) else { return refuse_here("the query") };
        return (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response();
    }
    match issue_code(&d, o, account, &req) {
        Ok(url) => match HeaderValue::from_str(&url) {
            Ok(to) => (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response(),
            Err(_) => refuse_here("the redirect URI"),
        },
        Err((error, description)) => fail(error, description),
    }
}

/// `GET /api/oauth/consent?<the authorize query>`: what the consent page shows about a
/// third-party app: who it is, where it sends the person, and what it asks to do.
pub(super) async fn consent_info(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, RawQuery(raw): RawQuery) -> Res<Json<Value>> {
    let Some(o) = d.oauth() else { return Err(ApiError(StatusCode::NOT_FOUND, "OAuth isn't offered here".into())) };
    d.who(&h)?;
    let req = check_request(&d, o, &d.visitor(addr, &h), &raw.unwrap_or_default()).await.map_err(|why| bad(why.said()))?;
    if !req.party.third_party {
        return Err(bad("this app doesn't need your say-so"));
    }
    let host = url::Url::parse(&req.party.id).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    Ok(Json(json!({
        "client_id": req.party.id,
        "name": req.party.name,
        "host": host,
        "client_uri": req.party.uri,
        "sends_to": sends_to(&req.redirect),
        "scopes": req.scope,
    })))
}

#[derive(Deserialize)]
pub(super) struct ConsentAnswer {
    /// the authorize query the page was opened with
    query: String,
    allow: bool,
}

/// `POST /api/oauth/consent`: the person's answer. Allowed: the app's scopes are remembered and
/// the answer is the URL that sends the browser back to the app with its code. Denied: the URL
/// that sends it back with `access_denied`. The query is checked again, as the app sent it.
pub(super) async fn consent_answer(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, Json(b): Json<ConsentAnswer>) -> Res<Json<Value>> {
    let Some(o) = d.oauth() else { return Err(ApiError(StatusCode::NOT_FOUND, "OAuth isn't offered here".into())) };
    json_only(&h)?;
    let (account, _) = d.who(&h)?;
    let req = check_request(&d, o, &d.visitor(addr, &h), &b.query).await.map_err(|why| bad(why.said()))?;
    if !req.party.third_party {
        return Err(bad("this app doesn't need your say-so"));
    }
    let to = if !b.allow {
        back_url(&req.redirect, req.state.as_deref(), &o.issuer, &[("error", "access_denied"), ("error_description", "the person said no")])
    } else {
        if !consent_to(&d, account, &req) {
            return Err(ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into()));
        }
        match issue_code(&d, o, account, &req) {
            Ok(url) => Some(url),
            Err((_, description)) => return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, description.into())),
        }
    };
    let to = to.ok_or_else(|| bad("the redirect URI can't be used"))?;
    Ok(Json(json!({ "redirect": to })))
}

/// The CORS headers a browser app's call gets, when it calls from one of the registered origins.
fn with_cors(o: &OAuth, h: &HeaderMap, mut r: Response) -> Response {
    let origin = h.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if let Some(v) = origin.filter(|x| o.allowed_origin(x)).and_then(|x| HeaderValue::from_str(x).ok()) {
        r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    r.headers_mut().insert(header::VARY, HeaderValue::from_static("Origin"));
    r
}

/// The answer to a browser's CORS preflight for the token and revocation endpoints: allowed for
/// a registered origin (POST with a Content-Type, no credentials), and for any other origin an
/// answer without the CORS headers, which the browser takes as a refusal.
pub(super) async fn preflight(State(d): State<Directory>, h: HeaderMap) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let mut r = StatusCode::NO_CONTENT.into_response();
    let origin = h.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin.is_some_and(|x| o.allowed_origin(x)) {
        let hs = r.headers_mut();
        hs.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("POST"));
        hs.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("Content-Type"));
        hs.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
    }
    with_cors(o, &h, r)
}

/// A form body's pairs, after checking its type. Err: the error answer.
fn form(h: &HeaderMap, body: &[u8]) -> Result<HashMap<String, String>, OErr> {
    let typed = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/x-www-form-urlencoded"));
    if !typed {
        return Err(oerr(StatusCode::BAD_REQUEST, "invalid_request", "send application/x-www-form-urlencoded"));
    }
    let body = std::str::from_utf8(body).map_err(|_| oerr(StatusCode::BAD_REQUEST, "invalid_request", "the body isn't UTF-8"))?;
    pairs(body).ok_or_else(|| oerr(StatusCode::BAD_REQUEST, "invalid_request", "a parameter comes twice"))
}

/// Signs an access token (RFC 9068) for `account` (by its URN), in the sign-in `family` (`sid`,
/// which introspection checks is still live; it is no credential: only a refresh token is).
fn access_token(o: &OAuth, sub: &str, client: &str, scope: &str, resource: &str, family: &str) -> String {
    let t = now();
    let (kid, key) = &o.keys[0];
    let header = json!({ "alg": "EdDSA", "typ": "at+jwt", "kid": kid });
    let claims = json!({
        "iss": o.issuer, "sub": sub, "aud": resource, "client_id": client, "scope": scope,
        "iat": t, "exp": t + ACCESS_LIFETIME, "jti": random_hex(16), "sid": family,
    });
    let input = format!("{}.{}", B64.encode(header.to_string()), B64.encode(claims.to_string()));
    let sig = key.sign(input.as_bytes());
    format!("{input}.{}", B64.encode(sig.to_bytes()))
}

/// A new access token and refresh token in `family`, saved. Err: the error answer.
#[allow(clippy::too_many_arguments)]
fn issue(o: &OAuth, db: &Connection, account: i64, client: &str, scope: &str, resource: &str, family: &str, started: u64) -> Result<Value, OErr> {
    let gone = || invalid_grant("that account is gone");
    let exists: bool = db.query_row("SELECT COUNT(*) FROM accounts WHERE id = ?1", params![account], |r| r.get::<_, i64>(0)).map_err(|_| gone())? > 0;
    if !exists {
        return Err(gone());
    }
    let sub = urn::user(db, account as u64).ok_or_else(|| oerr(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "couldn't save"))?;
    let refresh = format!("{REFRESH_PREFIX}{}", random_hex(32));
    let expires = (now() + REFRESH_IDLE).min(started + FAMILY_MOST);
    db.execute(
        "INSERT INTO oauth_refresh (hash, family, client, account, scope, resource, started, expires)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![sha(&refresh), family, client, account, scope, resource, started as i64, expires as i64],
    )
    .map_err(|_| oerr(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "couldn't save"))?;
    Ok(json!({
        "access_token": access_token(o, &sub, client, scope, resource, family),
        "token_type": "Bearer",
        "expires_in": ACCESS_LIFETIME,
        "refresh_token": refresh,
        "scope": scope,
    }))
}

/// Checks a code for `client` and spends it: the account, scope and resource it was issued for,
/// and the code. Err: the error answer.
fn spend_code<'a>(
    db: &Connection,
    client: &OAuthClient,
    get: &dyn Fn(&str) -> Option<&'a str>,
) -> Result<(i64, String, String, &'a str), OErr> {
    let code = get("code").ok_or_else(|| oerr(StatusCode::BAD_REQUEST, "invalid_request", "send the code"))?;
    let row: Option<CodeRow> = db
        .query_row(
            "SELECT client, account, redirect, challenge, scope, resource, expires, used, family FROM oauth_codes WHERE hash = ?1",
            params![sha(code)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (owner, account, redirect, challenge, scope, resource, expires, used, family) =
        row.ok_or_else(|| invalid_grant("that code isn't good"))?;
    if used != 0 {
        // a code comes back: whoever used it first may not be the app (RFC 9700 4.4.1)
        if let Some(f) = family {
            revoke_family(db, &f);
        }
        return Err(invalid_grant("that code was used already"));
    }
    // spent now, whatever the answer below
    let _ = db.execute("UPDATE oauth_codes SET used = 1 WHERE hash = ?1", params![sha(code)]);
    if expires as u64 <= now() || owner != client.client_id {
        return Err(invalid_grant("that code isn't good"));
    }
    if get("redirect_uri") != Some(redirect.as_str()) {
        return Err(invalid_grant("redirect_uri doesn't match the one the code was sent to"));
    }
    let verifier = get("code_verifier").unwrap_or_default();
    if !(43..=128).contains(&verifier.len()) || !verifier.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b)) {
        return Err(invalid_grant("code_verifier is 43 to 128 letters, digits, . _ ~ or -"));
    }
    if !same(B64.encode(Sha256::digest(verifier.as_bytes())).as_bytes(), challenge.as_bytes()) {
        return Err(invalid_grant("code_verifier doesn't match"));
    }
    Ok((account, scope, resource, code))
}

/// `POST /api/oauth/session`: a session client's code and verifier for a session cookie on the
/// host this is sent to (vox.fail signing in through vox.directory, ADR 0009). The page that
/// sends it must be the redirect URI's origin: a code traded from anywhere else could sign a
/// browser in as someone it didn't choose (login CSRF), so a missing or other `Origin` is refused.
pub(super) async fn session(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    if d.tried_up_to(&format!("otoken:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        return oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests from this address: wait a few minutes").into_response();
    }
    let spent = form(&h, &body).and_then(|f| {
        let get = |k: &str| f.get(k).map(String::as_str).filter(|v| !v.is_empty());
        let client = get("client_id")
            .and_then(|id| o.client(id))
            .filter(|c| c.session)
            .ok_or_else(|| oerr(StatusCode::UNAUTHORIZED, "invalid_client", "this app doesn't sign in for sessions"))?;
        let origin = h.get(header::ORIGIN).and_then(|v| v.to_str().ok());
        let from_its_page = get("redirect_uri")
            .and_then(|r| url::Url::parse(r).ok())
            .is_some_and(|u| origin == Some(u.origin().ascii_serialization().as_str()));
        if !from_its_page {
            return Err(oerr(StatusCode::FORBIDDEN, "invalid_request", "send this from the app's own page"));
        }
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (account, _, resource, _) = spend_code(&db, client, &get)?;
        if resource != SESSION_RESOURCE {
            return Err(invalid_grant("that code isn't good"));
        }
        let exists: i64 = db.query_row("SELECT COUNT(*) FROM accounts WHERE id = ?1", params![account], |r| r.get(0)).unwrap_or(0);
        if exists == 0 {
            return Err(invalid_grant("that account is gone"));
        }
        Ok(account)
    });
    match spent {
        // the lock is dropped: making the session takes it again
        Ok(account) => (StatusCode::NO_CONTENT, [(header::SET_COOKIE, d.session(account as u64)), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))]).into_response(),
        Err(e) => e.into_response(),
    }
}

/// One app's row for the apps page: its client id, its scopes, and when.
type AppRow = (String, String, i64);

/// `GET /api/me/apps`: the apps signed in as this account (A9): each app holding a live refresh
/// token, what it may do, and since when. Third-party apps the person allowed are listed too, by the
/// name their document gave. Apps no longer registered are listed by their id, so they can still
/// be signed out.
pub(super) async fn my_apps(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (account, _) = d.who(&h)?;
    let fail = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into());
    let (rows, allowed): (Vec<AppRow>, Vec<AppRow>) = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let mut st = db
            .prepare("SELECT client, scope, started FROM oauth_refresh WHERE account = ?1 AND used = 0 AND expires > ?2")
            .map_err(fail)?;
        let rows = st.query_map(params![account as i64, now() as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).and_then(|rows| rows.collect()).map_err(fail)?;
        // third-party apps the person allowed: listed even with no live sign-in, so the allowing can be taken back
        let mut st = db.prepare("SELECT client, scope, granted FROM oauth_consents WHERE account = ?1").map_err(fail)?;
        let allowed = st.query_map(params![account as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).and_then(|rows| rows.collect()).map_err(fail)?;
        (rows, allowed)
    };
    // one entry per app: every scope any of its sign-ins holds, and the earliest start
    let mut apps: std::collections::BTreeMap<String, (std::collections::BTreeSet<String>, i64)> = Default::default();
    for (client, scope, started) in rows.into_iter().chain(allowed) {
        let e = apps.entry(client).or_insert_with(|| (Default::default(), started));
        e.0.extend(scope.split(' ').filter(|s| !s.is_empty()).map(String::from));
        e.1 = e.1.min(started);
    }
    let o = d.oauth();
    let list: Vec<Value> = apps
        .into_iter()
        .map(|(id, (scopes, since))| {
            let name = o
                .and_then(|o| o.client(&id).map(|c| c.name.clone()).or_else(|| o.cimd.get().and_then(|c| c.name_if_cached(&id))))
                .unwrap_or_else(|| id.clone());
            json!({ "client_id": id, "name": name, "scopes": scopes, "since": since })
        })
        .collect();
    Ok(Json(json!({ "apps": list })))
}

#[derive(Deserialize)]
pub(super) struct SignOutApp {
    client_id: String,
}

/// `POST /api/me/apps/sign-out`: signs an app out of this account: its refresh tokens, unspent
/// codes and (for a third-party app) the person's consent go. Its access tokens still pass until they expire (at most ten minutes).
pub(super) async fn sign_out_app(State(d): State<Directory>, h: HeaderMap, Json(b): Json<SignOutApp>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (account, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let fail = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into());
    let gone = db
        .execute("DELETE FROM oauth_refresh WHERE account = ?1 AND client = ?2", params![account as i64, b.client_id])
        .map_err(fail)?;
    db.execute("UPDATE oauth_codes SET used = 1 WHERE account = ?1 AND client = ?2", params![account as i64, b.client_id]).map_err(fail)?;
    // a third-party app asks again next time
    let allowed = db.execute("DELETE FROM oauth_consents WHERE account = ?1 AND client = ?2", params![account as i64, b.client_id]).map_err(fail)?;
    Ok(Json(json!({ "signed_out": gone + allowed > 0 })))
}

/// Forget every refresh token of `family`: a spent code or refresh token came back.
fn revoke_family(db: &Connection, family: &str) {
    let _ = db.execute("DELETE FROM oauth_refresh WHERE family = ?1", params![family]);
}

/// `POST /api/oauth/token`: a code and its verifier, or a refresh token, for tokens.
pub(super) async fn token(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let answer = if d.tried_up_to(&format!("otoken:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests from this address: wait a few minutes").into_response()
    } else {
        match form(&h, &body).and_then(|f| grant(&d, o, &f)) {
            Ok(v) => Json(v).into_response(),
            Err(e) => e.into_response(),
        }
    };
    // RFC 6749 section 5.1: token answers (and their errors) are never cached
    let mut answer = answer;
    answer.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer.headers_mut().insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    with_cors(o, &h, answer)
}

/// A saved code: client, account, redirect, challenge, scope, resource, expires, used, family.
type CodeRow = (String, i64, String, String, String, String, i64, i64, Option<String>);
/// A saved refresh token: family, client, account, scope, resource, started, expires, used.
type RefreshRow = (String, String, i64, String, String, i64, i64, i64);

fn grant(d: &Directory, o: &OAuth, f: &HashMap<String, String>) -> Result<Value, OErr> {
    let get = |k: &str| f.get(k).map(String::as_str).filter(|v| !v.is_empty());
    let client = get("client_id")
        .and_then(|id| o.token_client(id))
        .ok_or_else(|| oerr(StatusCode::UNAUTHORIZED, "invalid_client", "this app isn't known here"))?;
    let client = &client;
    if client.session {
        return Err(oerr(StatusCode::BAD_REQUEST, "unauthorized_client", "this app signs in for a session, not for tokens"));
    }
    match get("grant_type") {
        Some("authorization_code") => {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            let (account, scope, resource, code) = spend_code(&db, client, &get)?;
            if get("resource").is_some_and(|r| r != resource) {
                return Err(oerr(StatusCode::BAD_REQUEST, "invalid_target", "the code is for another resource"));
            }
            let family = random_hex(16);
            let _ = db.execute("UPDATE oauth_codes SET family = ?1 WHERE hash = ?2", params![family, sha(code)]);
            issue(o, &db, account, &client.client_id, &scope, &resource, &family, now())
        }
        Some("refresh_token") => {
            let token = get("refresh_token").ok_or_else(|| oerr(StatusCode::BAD_REQUEST, "invalid_request", "send the refresh_token"))?;
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            let row: Option<RefreshRow> = db
                .query_row(
                    "SELECT family, client, account, scope, resource, started, expires, used FROM oauth_refresh WHERE hash = ?1",
                    params![sha(token)],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
                )
                .optional()
                .ok()
                .flatten();
            let (family, owner, account, scope, resource, started, expires, used) =
                row.ok_or_else(|| invalid_grant("that refresh token isn't good"))?;
            if owner != client.client_id {
                return Err(invalid_grant("that refresh token isn't good"));
            }
            if used != 0 {
                // a spent refresh token comes back: one of the two holders is a thief, so neither
                // keeps the sign-in (RFC 9700 4.14.2)
                revoke_family(&db, &family);
                return Err(invalid_grant("that refresh token was used already: sign in again"));
            }
            let _ = db.execute("UPDATE oauth_refresh SET used = 1 WHERE hash = ?1", params![sha(token)]);
            if expires as u64 <= now() {
                return Err(invalid_grant("that sign-in has run out: sign in again"));
            }
            if get("resource").is_some_and(|r| r != resource) {
                return Err(oerr(StatusCode::BAD_REQUEST, "invalid_target", "the refresh token is for another resource"));
            }
            // a narrower scope may be asked for, never a wider one
            let scope = match get("scope") {
                None => scope,
                Some(s) => {
                    let had: Vec<&str> = scope.split(' ').collect();
                    let mut seen = std::collections::HashSet::new();
                    let wanted: Vec<&str> = s.split(' ').filter(|t| !t.is_empty() && seen.insert(*t)).collect();
                    if wanted.is_empty() || !wanted.iter().all(|w| had.contains(w)) {
                        return Err(oerr(StatusCode::BAD_REQUEST, "invalid_scope", "only scopes the sign-in already has"));
                    }
                    wanted.join(" ")
                }
            };
            issue(o, &db, account, &client.client_id, &scope, &resource, &family, started as u64)
        }
        _ => Err(oerr(StatusCode::BAD_REQUEST, "unsupported_grant_type", "authorization_code or refresh_token")),
    }
}

/// `POST /api/oauth/revoke` (RFC 7009): an app signs out by revoking its refresh token, which
/// takes its whole family with it. Unknown tokens get the same answer. Access tokens can't be
/// revoked; they run out within ten minutes.
pub(super) async fn revoke(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let answer = if d.tried_up_to(&format!("otoken:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests from this address: wait a few minutes").into_response()
    } else {
        match form(&h, &body) {
            Err(e) => e.into_response(),
            Ok(f) => match f.get("client_id").and_then(|id| o.token_client(id)) {
                None => oerr(StatusCode::UNAUTHORIZED, "invalid_client", "this app isn't known here").into_response(),
                Some(client) => {
                    if let Some(token) = f.get("token").filter(|t| t.starts_with(REFRESH_PREFIX)) {
                        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
                        let family: Option<String> = db
                            .query_row(
                                "SELECT family FROM oauth_refresh WHERE hash = ?1 AND client = ?2",
                                params![sha(token), client.client_id],
                                |r| r.get(0),
                            )
                            .optional()
                            .ok()
                            .flatten();
                        if let Some(f) = family {
                            revoke_family(&db, &f);
                        }
                    }
                    (StatusCode::OK, Json(json!({}))).into_response()
                }
            },
        }
    };
    with_cors(o, &h, answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uris() {
        assert!(redirect_ok("https://app.example/cb"));
        assert!(redirect_ok("http://127.0.0.1:8123/cb"));
        assert!(redirect_ok("app.example.pets:/oauth"));
        assert!(!redirect_ok("http://app.example/cb"), "plain http off loopback");
        assert!(!redirect_ok("https://app.example/cb#frag"));
        assert!(!redirect_ok("https://user@app.example/cb"));
        assert!(!redirect_ok("myapp:/cb"), "a private-use scheme names a domain");
        assert!(!redirect_ok("javascript:alert(1)"));
        assert!(!redirect_ok("not a url"));
    }

    #[test]
    fn scopes_and_pairs() {
        assert!(scope_ok("vox:profile"));
        assert!(!scope_ok("two words"));
        assert!(!scope_ok("quote\""));
        assert!(!scope_ok(""));
        assert!(pairs("a=1&b=2").is_some());
        assert!(pairs("a=1&a=2").is_none());
        assert_eq!(pairs_but("resource=a&resource=b", &["resource"]).unwrap()["resource"], "a");
        assert_eq!(count("resource=a&resource=b&x=1", "resource"), 2);
    }
}
