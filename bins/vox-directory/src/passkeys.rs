//! Passkeys (ADR 0011 item 1, B3): WebAuthn credentials as a way into an account, checked by
//! `webauthn-rs` (the owner's choice, 2026-12-09).
//!
//! - **Off unless set up** (`set_passkeys`, from `--passkey-rp <host>` or `VOX_PASSKEY_RP`). The
//!   relying party id is a host; pages at `https://<id>` may use passkeys, and so may the site's
//!   public address when its host is the id or under it (local play: `localhost`). A passkey works
//!   only for the id it was made for, so changing it later strands every passkey made before.
//! - **Added while signed in**, at most `MOST` per account. A credential already registered (to
//!   anyone) is refused, as the library asks.
//! - **Sign-in without a name**: the passkey is discoverable, and names its account by a random
//!   handle (`passkey_users`), never by the account's id or name. The handle and the credential
//!   must both lead to the same account.
//! - **The ceremony's state stays here**, in memory, for `PENDING_FOR`, at most `PENDING_MAX` at
//!   once, and is used once; the browser holds only its id.
//! - A passkey is a way in like a linked site (`identities::methods`): the last way in can't be
//!   removed. Adding and removing are in the audit log.
//!
//! API (JSON): signed in, `POST /api/passkeys/register/start {name?}` and
//! `POST /api/passkeys/register/finish {ceremony, credential}`, `GET /api/passkeys`,
//! `POST /api/passkeys/remove {id}`; signed out, `POST /api/passkeys/signin/start` and
//! `POST /api/passkeys/signin/finish {ceremony, credential}`, which signs the browser in.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::extract::ConnectInfo;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Url, Uuid, Webauthn,
    WebauthnBuilder,
};

#[allow(unused_imports)]
use super::*;

/// How long a ceremony may take, from its start to its finish.
const PENDING_FOR: Duration = Duration::from_secs(300);
/// Ceremonies waiting at once; past this, a new one waits (refusing beats running out of memory).
const PENDING_MAX: usize = 10_000;
/// Passkeys one account may hold.
pub const MOST: i64 = 16;
/// A passkey's name, in characters.
const NAME_MAX: usize = 40;

/// A ceremony that has started and not yet finished.
enum Pending {
    Register { account: u64, name: String, state: PasskeyRegistration },
    SignIn(DiscoverableAuthentication),
}

/// The relying party and the ceremonies under way.
pub struct Passkeys {
    webauthn: Webauthn,
    pending: Mutex<HashMap<String, (Instant, Pending)>>,
}

impl Passkeys {
    /// Passkeys for relying party `rp_id` (a host, such as `vox.directory`), used from `https://<rp_id>`
    /// and from `public_url` (the site's address as browsers see it) when its host is the id or under it.
    pub fn new(rp_id: &str, public_url: &str) -> Result<Passkeys, String> {
        let bad = || format!("the relying party {rp_id:?} isn't a host name");
        if rp_id.is_empty() || rp_id.len() > 253 || !rp_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            return Err(bad());
        }
        let home = Url::parse(&format!("https://{rp_id}")).map_err(|_| bad())?;
        let mut builder = WebauthnBuilder::new(rp_id, &home).map_err(|_| bad())?.rp_name("Vox");
        // the public address too, when it is under the id (a port of its own, http on localhost)
        if let Ok(url) = Url::parse(public_url) {
            let fits = url.domain().is_some_and(|d| d == rp_id || d.ends_with(&format!(".{rp_id}")));
            if fits && url.origin() != home.origin() {
                builder = builder.append_allowed_origin(&url);
            }
        }
        let webauthn = builder.build().map_err(|_| "passkeys couldn't be set up".to_string())?;
        Ok(Passkeys { webauthn, pending: Mutex::new(HashMap::new()) })
    }

    /// Keeps `p` for `PENDING_FOR`: its id, or `None` when too many are waiting.
    fn hold(&self, p: Pending) -> Option<String> {
        let mut m = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, (at, _)| at.elapsed() < PENDING_FOR);
        if m.len() >= PENDING_MAX {
            return None;
        }
        let id = random_hex(16);
        m.insert(id.clone(), (Instant::now(), p));
        Some(id)
    }

    /// The ceremony `id`, taken (it can be finished once), if it hasn't run out.
    fn take(&self, id: &str) -> Option<Pending> {
        let mut m = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        m.remove(id).filter(|(at, _)| at.elapsed() < PENDING_FOR).map(|(_, p)| p)
    }
}

impl Directory {
    /// Turns passkeys on (once). Until then their routes answer 404 and sign-in doesn't offer them.
    pub fn set_passkeys(&self, p: Passkeys) {
        let _ = self.0.passkeys.set(p);
    }

    /// The ways to sign in here besides a name and password: the sites, and passkeys when on.
    pub(crate) fn offered(&self) -> Vec<&'static str> {
        let mut v = self.0.social.offered();
        if self.0.passkeys.get().is_some() {
            v.push("passkey");
        }
        v
    }

    fn passkeys(&self) -> Res<&Passkeys> {
        self.0.passkeys.get().ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "passkeys aren't on here".into()))
    }
}

pub(crate) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS passkey_users (account INTEGER PRIMARY KEY, handle TEXT NOT NULL UNIQUE);
         CREATE TABLE IF NOT EXISTS passkeys (
             id INTEGER PRIMARY KEY, account INTEGER NOT NULL, cred TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
             passkey TEXT NOT NULL, created INTEGER NOT NULL, used INTEGER);
         CREATE INDEX IF NOT EXISTS passkeys_account ON passkeys (account);",
    )
    .map_err(|e| e.to_string())
}

/// How many passkeys an account holds.
pub(crate) fn count(db: &Connection, account: u64) -> i64 {
    db.query_row("SELECT COUNT(*) FROM passkeys WHERE account = ?1", params![account as i64], |r| r.get(0)).unwrap_or(0)
}

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn busy() -> ApiError {
    ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into())
}

/// The same answer for every way a sign-in can fail, so it says nothing about which.
fn refused() -> ApiError {
    ApiError(StatusCode::UNAUTHORIZED, "that passkey didn't sign you in".into())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The account's handle (made the first time), the id its passkeys carry instead of anything about it.
fn handle(db: &Connection, account: u64) -> Res<Uuid> {
    let kept: Option<String> = db.query_row("SELECT handle FROM passkey_users WHERE account = ?1", params![account as i64], |r| r.get(0)).optional().map_err(oops)?;
    if let Some(h) = kept {
        return Uuid::parse_str(&h).map_err(oops);
    }
    let h = Uuid::new_v4();
    db.execute("INSERT INTO passkey_users (account, handle) VALUES (?1, ?2)", params![account as i64, h.to_string()]).map_err(oops)?;
    Ok(h)
}

/// A name for a passkey: no control characters, at most `NAME_MAX`, "Passkey" when blank.
fn label(raw: Option<&str>) -> String {
    let n: String = raw.unwrap_or_default().chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    let n = n.trim();
    if n.is_empty() { "Passkey".into() } else { n.to_string() }
}

#[derive(Deserialize, Default)]
pub(super) struct Start {
    name: Option<String>,
}

/// `POST /api/passkeys/register/start {name?}`: the options for the browser's `create()`.
pub(super) async fn register_start(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Start>) -> Res<Json<Value>> {
    json_only(&h)?;
    let pk = d.passkeys()?;
    let (me, name) = d.who(&h)?;
    if d.tried_up_to(&format!("passkey-add:{me}"), 20) {
        return Err(busy());
    }
    let (user, exclude) = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        if count(&db, me) >= MOST {
            return Err(ApiError(StatusCode::CONFLICT, format!("you have {MOST} passkeys: remove one first")));
        }
        let user = handle(&db, me)?;
        let mut st = db.prepare("SELECT passkey FROM passkeys WHERE account = ?1").map_err(oops)?;
        let held: Vec<String> = st.query_map(params![me as i64], |r| r.get(0)).map_err(oops)?.flatten().collect();
        // the account's own passkeys: an authenticator that holds one says so rather than make another
        let exclude = held.iter().filter_map(|j| serde_json::from_str::<Passkey>(j).ok()).map(|p| p.cred_id().clone()).collect::<Vec<_>>();
        (user, exclude)
    };
    let (options, state) = pk.webauthn.start_passkey_registration(user, &name, &name, Some(exclude)).map_err(oops)?;
    let ceremony = pk.hold(Pending::Register { account: me, name: label(b.name.as_deref()), state }).ok_or_else(busy)?;
    Ok(Json(json!({ "ceremony": ceremony, "options": options })))
}

#[derive(Deserialize)]
pub(super) struct Registered {
    ceremony: String,
    credential: RegisterPublicKeyCredential,
}

/// `POST /api/passkeys/register/finish {ceremony, credential}`: keeps the new passkey.
pub(super) async fn register_finish(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Registered>) -> Res<Json<Value>> {
    json_only(&h)?;
    let pk = d.passkeys()?;
    let (me, _) = d.who(&h)?;
    let Some(Pending::Register { account, name, state }) = pk.take(&b.ceremony) else {
        return Err(bad("that took too long: try again"));
    };
    if account != me {
        return Err(bad("that took too long: try again"));
    }
    let passkey = pk.webauthn.finish_passkey_registration(&b.credential, &state).map_err(|_| bad("your device's answer didn't check out"))?;
    let cred = hex(passkey.cred_id());
    let stored = serde_json::to_string(&passkey).map_err(oops)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let id = crate::site::atomically(&db, || {
        if count(&db, me) >= MOST {
            return Err(ApiError(StatusCode::CONFLICT, format!("you have {MOST} passkeys: remove one first")));
        }
        let known: i64 = db.query_row("SELECT COUNT(*) FROM passkeys WHERE cred = ?1", params![cred], |r| r.get(0)).map_err(oops)?;
        if known > 0 {
            return Err(ApiError(StatusCode::CONFLICT, "that passkey is already registered".into()));
        }
        db.execute(
            "INSERT INTO passkeys (account, cred, name, passkey, created) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![me as i64, cred, name, stored, now() as i64],
        )
        .map_err(oops)?;
        let id = db.last_insert_rowid();
        let urn = crate::urn::user(&db, me).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "passkey.add", &urn, &name)?;
        Ok(id)
    })?;
    Ok(Json(json!({ "id": id, "name": name })))
}

/// `GET /api/passkeys`: the account's passkeys, and whether one may be removed.
pub(super) async fn list(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    d.passkeys()?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db.prepare("SELECT id, name, created, used FROM passkeys WHERE account = ?1 ORDER BY id").map_err(oops)?;
    let rows: Vec<Value> = st
        .query_map(params![me as i64], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "created": r.get::<_, i64>(2)?, "used": r.get::<_, Option<i64>>(3)? }))
        })
        .map_err(oops)?
        .flatten()
        .collect();
    Ok(Json(json!({ "passkeys": rows, "most": MOST, "may_remove": crate::identities::methods(&db, me) > 1 })))
}

#[derive(Deserialize)]
pub(super) struct Remove {
    id: i64,
}

/// `POST /api/passkeys/remove {id}`: takes a passkey off the account, unless it is the only way in.
pub(super) async fn remove(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Remove>) -> Res<Json<Value>> {
    json_only(&h)?;
    d.passkeys()?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::site::atomically(&db, || {
        let name: Option<String> = db
            .query_row("SELECT name FROM passkeys WHERE id = ?1 AND account = ?2", params![b.id, me as i64], |r| r.get(0))
            .optional()
            .map_err(oops)?;
        let Some(name) = name else {
            return Err(ApiError(StatusCode::NOT_FOUND, "that isn't one of your passkeys".into()));
        };
        // checked inside the transaction, under the same hold of the connection as the delete
        if crate::identities::methods(&db, me) <= 1 {
            return Err(ApiError(StatusCode::CONFLICT, "that's the only way you can sign in: add another first".into()));
        }
        db.execute("DELETE FROM passkeys WHERE id = ?1 AND account = ?2", params![b.id, me as i64]).map_err(oops)?;
        let urn = crate::urn::user(&db, me).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "passkey.remove", &urn, &name)
    })?;
    Ok(Json(json!({ "removed": b.id })))
}

/// `POST /api/passkeys/signin/start`: the options for the browser's `get()`, for any passkey made here.
pub(super) async fn signin_start(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap) -> Res<Json<Value>> {
    json_only(&h)?;
    let pk = d.passkeys()?;
    if d.tried_up_to(&format!("passkey:{}", d.visitor(addr, &h)), 30) {
        return Err(busy());
    }
    let (mut options, state) = pk.webauthn.start_discoverable_authentication().map_err(oops)?;
    // asked from a button, not offered in the name field's autofill: the browser shows its own chooser
    options.mediation = None;
    let ceremony = pk.hold(Pending::SignIn(state)).ok_or_else(busy)?;
    Ok(Json(json!({ "ceremony": ceremony, "options": options })))
}

#[derive(Deserialize)]
pub(super) struct Asserted {
    ceremony: String,
    credential: PublicKeyCredential,
}

/// `POST /api/passkeys/signin/finish {ceremony, credential}`: signs the browser in to the passkey's account.
pub(super) async fn signin_finish(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(b): Json<Asserted>,
) -> Res<Response> {
    json_only(&h)?;
    let pk = d.passkeys()?;
    if d.tried_up_to(&format!("passkey:{}", d.visitor(addr, &h)), 30) {
        return Err(busy());
    }
    let Some(Pending::SignIn(state)) = pk.take(&b.ceremony) else {
        return Err(bad("that took too long: try again"));
    };
    let (user, cred) = pk.webauthn.identify_discoverable_authentication(&b.credential).map_err(|_| refused())?;
    let cred = hex(cred);
    let (account, name) = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        // the credential, and the handle it says it is for, must lead to the same account
        let row: Option<(i64, i64, String)> = db
            .query_row(
                "SELECT p.id, p.account, p.passkey FROM passkeys p JOIN passkey_users u ON u.account = p.account
                 WHERE p.cred = ?1 AND u.handle = ?2",
                params![cred, user.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(oops)?;
        let (row_id, account, stored) = row.ok_or_else(refused)?;
        let mut passkey: Passkey = serde_json::from_str(&stored).map_err(oops)?;
        let result = pk.webauthn.finish_discoverable_authentication_v2(&b.credential, state, &passkey).map_err(|_| refused())?;
        // a newer counter and backup state, kept so a cloned key's older counter shows
        passkey.update_credential(&result);
        let stored = serde_json::to_string(&passkey).map_err(oops)?;
        db.execute("UPDATE passkeys SET passkey = ?1, used = ?2 WHERE id = ?3", params![stored, now() as i64, row_id]).map_err(oops)?;
        let name: String = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![account], |r| r.get(0)).map_err(oops)?;
        (account as u64, name)
    };
    Ok(([(header::SET_COOKIE, d.session(account)), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], Json(json!({ "name": name }))).into_response())
}
