//! The desktop launcher's sign-in. A browser signs the launcher in once: the signed-in page asks
//! `POST /api/launcher/code` for a one-time code, which is sent to the launcher's loopback
//! listener. The launcher trades the code and its PKCE verifier at `POST /api/launcher/session`
//! for a device credential (`vl1_...`), and before each start trades that at `POST
//! /api/launcher/token` for a launch token, the same answer as `POST /api/token`. A Steam player gets
//! a device credential from a Steam ticket at `POST /api/launcher/steam` (`tickets::sign_in`), with
//! no browser.
//!
//! PKCE is why a code caught on its way to 127.0.0.1 is no use alone: the directory keeps only the
//! challenge (the SHA-256 of the verifier, base64url), and only the launcher holds the verifier.
//! As with sessions, only SHA-256 hashes of codes and credentials are stored, so a copy of the
//! database can't sign anyone in. A code is used once and lasts five minutes. A credential lasts
//! until its player revokes it or it goes unused for 180 days.
//!
//! A credential also reads the routes on the allow-list (`Directory::who_allowed`: the account, the
//! friends and crews, the character, the inventory and the bag's arrangement, the devices, the presence switch). Routes that can take over the account (the
//! password, the name, revoking a device) still take the session cookie only.

#[allow(unused_imports)]
use super::*;
use crate::tickets::sign_in;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};

/// How long a one-time code lasts, s.
const CODE_LIFETIME: u64 = 300;
/// Pending codes kept per account: making one more drops the oldest.
const CODES_PER_ACCOUNT: i64 = 5;
/// Devices an account may have signed in.
const DEVICES_PER_ACCOUNT: i64 = 20;
/// A device unused this long is forgotten.
const DEVICE_IDLE: u64 = 180 * 24 * 3600;
/// Starts every device credential, so one is easy to spot.
const PREFIX: &str = "vl1_";
/// Requests to exchange a code or trade a credential that one address may make in `WINDOW`
/// (the window sign-in tries use). Counted before the database is touched.
const REQUESTS_PER_ADDRESS: u32 = 30;
/// How often expired codes and long-idle devices are pruned, s.
const PRUNE_EVERY: u64 = 600;
/// A device's last use is written at most this often, s: a page that polls the friends list
/// doesn't write on every poll, and a device used at all stays in the list.
const TOUCH_EVERY: u64 = 3600;

fn signed_out() -> ApiError {
    ApiError(StatusCode::UNAUTHORIZED, "this launcher is signed out".into())
}

fn address_refused() -> ApiError {
    ApiError(StatusCode::TOO_MANY_REQUESTS, "too many launcher requests from this address: wait a few minutes".into())
}

fn couldnt_save() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "couldn't save".into())
}

/// The hash of the device credential a request carries (`Authorization: Bearer vl1_...`), when
/// it has the shape of one we issue.
fn credential(h: &HeaderMap) -> Option<String> {
    let v = h.get(header::AUTHORIZATION)?.to_str().ok()?;
    let cred = v.trim().strip_prefix("Bearer ")?.trim();
    let hex = cred.strip_prefix(PREFIX)?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sha(cred))
}

/// Equal bytes, compared without stopping at the first difference (the challenge is secret
/// enough to be worth not leaking a prefix of).
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Whether `verifier` is a PKCE verifier (43 to 128 of the unreserved characters) whose S256
/// challenge is `challenge`. Shared by the browser's code and the paired sign-in (`pairing`).
pub(crate) fn pkce_matches(verifier: &str, challenge: &str) -> bool {
    let shaped = (43..=128).contains(&verifier.len())
        && verifier.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b));
    let computed = B64.encode(Sha256::digest(verifier.as_bytes()).as_slice());
    shaped && same(computed.as_bytes(), challenge.as_bytes())
}

/// The launcher's name for itself: control characters out, then 1 to 64 characters left.
pub(crate) fn device_name(raw: &str) -> Res<String> {
    let device: String = raw.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if !(1..=64).contains(&device.chars().count()) {
        return Err(bad("the device needs a name of 1 to 64 characters"));
    }
    Ok(device)
}

/// Makes a device credential for `account`, named `device`, and returns it. At most
/// `DEVICES_PER_ACCOUNT` devices may be in use. Both sign-in routes use it; the Steam one runs it
/// inside the transaction that uses its ticket.
pub(crate) fn add_device(db: &Connection, account: u64, device: &str) -> Res<String> {
    let n: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM launcher_devices WHERE account = ?1 AND used >= ?2",
            params![account as i64, idle_since()],
            |r| r.get(0),
        )
        .unwrap_or(DEVICES_PER_ACCOUNT);
    if n >= DEVICES_PER_ACCOUNT {
        return Err(ApiError(StatusCode::CONFLICT, "too many devices; remove one on your account page".into()));
    }
    let credential = format!("{PREFIX}{}", random_hex(32));
    let t = now() as i64;
    db.execute(
        "INSERT INTO launcher_devices (hash, account, name, created, used) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![sha(&credential), account as i64, device, t, t],
    )
    .map_err(|_| couldnt_save())?;
    Ok(credential)
}

pub(crate) fn account_name(db: &Connection, account: i64) -> Option<String> {
    db.query_row("SELECT name FROM accounts WHERE id = ?1", params![account], |r| r.get(0)).optional().ok().flatten()
}

/// Forget expired codes and devices unused for `DEVICE_IDLE`. Run by the timer `start_pruning`
/// starts, not by the requests: a flood of requests writes no more than the requests themselves.
fn prune(db: &Connection) {
    let _ = db.execute("DELETE FROM launcher_codes WHERE expires < ?1", params![now() as i64]);
    let _ = db.execute("DELETE FROM launcher_devices WHERE used < ?1", params![idle_since()]);
}

/// The oldest `used` a device may have and still count. Requests check it, so a device that
/// has gone idle is refused at once, before the timer's next prune.
fn idle_since() -> i64 {
    now().saturating_sub(DEVICE_IDLE) as i64
}

impl Directory {
    /// The account an allow-listed route is for: its session cookie, or else the device credential
    /// (`Authorization: Bearer vl1_...`). Only the allow-listed routes call this, and the rest read
    /// the cookie through `account`, so a stolen credential can't set a password, change the name or
    /// sign devices out (launcher-v2.md, "Signing in from the launcher"). A bearer header is never
    /// sent by a browser on its own, so this adds no cross-site request path.
    pub(crate) fn who_allowed(&self, h: &HeaderMap) -> Res<(u64, String)> {
        self.account_or_device(h).ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))
    }

    /// The account on an allow-listed route, if any (`who_allowed` without the 401).
    pub(crate) fn account_or_device(&self, h: &HeaderMap) -> Option<(u64, String)> {
        self.account(h).or_else(|| self.device_account(h))
    }

    /// The account a device credential belongs to, while the device is in use.
    fn device_account(&self, h: &HeaderMap) -> Option<(u64, String)> {
        let hash = credential(h)?;
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (device, account): (i64, i64) = db
            .query_row(
                "SELECT id, account FROM launcher_devices WHERE hash = ?1 AND used >= ?2",
                params![hash, idle_since()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten()?;
        let t = now();
        let _ = db.execute(
            "UPDATE launcher_devices SET used = ?1 WHERE id = ?2 AND used < ?3",
            params![t as i64, device, t.saturating_sub(TOUCH_EVERY) as i64],
        );
        Some((account as u64, account_name(&db, account)?))
    }

    /// Starts the prune timer: once at once, then every `PRUNE_EVERY`. `main` calls it once after
    /// opening the database; the tests don't, so nothing runs behind their backs.
    pub fn start_pruning(&self) {
        let d = self.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(PRUNE_EVERY));
            loop {
                // the first tick is at once: that is the prune at start
                every.tick().await;
                let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
                prune(&db);
                crate::pairing::prune(&db);
                oauth::prune(&db);
            }
        });
    }
}

#[derive(Deserialize)]
pub(super) struct CodeRequest {
    challenge: String,
    device: String,
}

/// `POST /api/launcher/code`: a one-time code for the signed-in browser to send to the launcher.
pub(super) async fn issue_code(State(d): State<Directory>, h: HeaderMap, Json(r): Json<CodeRequest>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (account, _) = d.account(&h).ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    if d.tried_up_to(&format!("lcode:{account}"), 20) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many sign-ins from the launcher: wait a few minutes".into()));
    }
    if r.challenge.len() != 43 || !r.challenge.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(bad("the challenge is 43 letters, digits, - or _"));
    }
    let device = device_name(&r.device)?;
    let code = random_hex(32);
    let expires = now() + CODE_LIFETIME;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    // keep the newest pending codes, one fewer than the most, so the one made now makes the most
    db.execute(
        "DELETE FROM launcher_codes WHERE account = ?1 AND hash IN (
             SELECT hash FROM launcher_codes WHERE account = ?1 ORDER BY expires DESC, rowid DESC LIMIT -1 OFFSET ?2)",
        params![account as i64, CODES_PER_ACCOUNT - 1],
    )
    .map_err(|_| couldnt_save())?;
    db.execute(
        "INSERT INTO launcher_codes (hash, account, challenge, device, expires) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![sha(&code), account as i64, r.challenge, device, expires as i64],
    )
    .map_err(|_| couldnt_save())?;
    Ok(Json(json!({ "code": code, "expires": expires })))
}

#[derive(Deserialize)]
pub(super) struct Exchange {
    code: String,
    verifier: String,
}

/// `POST /api/launcher/session`: the code and its verifier, for a device credential. Needs no
/// session cookie: the launcher isn't a browser.
pub(super) async fn exchange(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(x): Json<Exchange>,
) -> Res<Json<Value>> {
    if d.tried_up_to(&format!("lsession:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        return Err(address_refused());
    }
    json_only(&h)?;
    let v = &x.verifier;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let row: Option<(i64, String, String, i64)> = db
        .query_row(
            "SELECT account, challenge, device, expires FROM launcher_codes WHERE hash = ?1",
            params![sha(&x.code)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten();
    // a code is used once, whatever the answer below
    let _ = db.execute("DELETE FROM launcher_codes WHERE hash = ?1", params![sha(&x.code)]);
    let (account, challenge, device, _) = row
        .filter(|r| r.3 as u64 > now())
        .ok_or_else(|| bad("that sign-in has run out; try again from the launcher"))?;
    // checked after the code is spent, so any answer uses the code up
    if !(43..=128).contains(&v.len()) || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b)) {
        return Err(bad("the verifier is 43 to 128 letters, digits, . _ ~ or -"));
    }
    if !pkce_matches(v, &challenge) {
        return Err(bad("that sign-in doesn't match; try again from the launcher"));
    }
    let name = account_name(&db, account).ok_or_else(couldnt_save)?;
    let credential = add_device(&db, account as u64, &device)?;
    Ok(Json(json!({ "credential": credential, "name": name })))
}

#[derive(Deserialize)]
pub(super) struct SteamSignIn {
    ticket: String,
    /// the Steam app the ticket is for (the launcher's `steam.json`); must be in `VOX_STEAM_APP_IDS`
    app: u32,
    device: String,
    /// an alpha code, asked for only while the site's `alpha_gate` is on and the account is new
    #[serde(default)]
    alpha: Option<String>,
    /// `YYYY-MM`, asked for only while the site's `age_gate` is on and the account is new
    #[serde(default)]
    birth_month: Option<String>,
}

/// `POST /api/launcher/steam` with `{"ticket": "<hex>", "app": <id>, "device": "<name>"}`: a Steam
/// ticket traded for a device credential, so a Steam player is signed in without the browser. The
/// answer is the one `POST /api/launcher/session` gives. The name is checked before Steam is asked.
pub(super) async fn steam_sign_in(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(r): Json<SteamSignIn>,
) -> Res<Json<Value>> {
    let device = device_name(&r.device)?;
    let (_, name, credential) = sign_in(&d, addr, &h, &r.ticket, r.app, Some(&device), crate::gate::Entry::from_body(&d, &h, r.alpha.clone(), r.birth_month.clone())).await?;
    let credential = credential.ok_or_else(couldnt_save)?;
    Ok(Json(json!({ "credential": credential, "name": name })))
}

/// `POST /api/launcher/token`: the device credential, for a launch token a day long.
pub(super) async fn credential_token(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap) -> Res<Json<Value>> {
    if d.tried_up_to(&format!("ltoken-ip:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
        return Err(address_refused());
    }
    let hash = credential(&h).ok_or_else(signed_out)?;
    let found = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row(
            "SELECT id, account FROM launcher_devices WHERE hash = ?1 AND used >= ?2",
            params![hash, idle_since()],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let (device, account) = found.ok_or_else(signed_out)?;
    if d.tried_up_to(&format!("ltoken:{device}"), 60) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many launches from this launcher: wait a few minutes".into()));
    }
    let name = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = db.execute("UPDATE launcher_devices SET used = ?1 WHERE id = ?2", params![now() as i64, device]);
        account_name(&db, account)
    };
    let name = name.ok_or_else(signed_out)?;
    launch_token(&d, account as u64, name)
}

/// `GET /api/launcher/devices`: the account's launchers, newest first.
pub(super) async fn devices(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (account, _) = d.who_allowed(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut q = db
        .prepare("SELECT id, name, created, used FROM launcher_devices WHERE account = ?1 AND used >= ?2 ORDER BY created DESC, id DESC")
        .map_err(|_| couldnt_save())?;
    let rows = q
        .query_map(params![account as i64, idle_since()], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "name": r.get::<_, String>(1)?,
                "created": r.get::<_, i64>(2)?,
                "used": r.get::<_, i64>(3)?,
            }))
        })
        .map_err(|_| couldnt_save())?;
    let list: Vec<Value> = rows.filter_map(Result::ok).collect();
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
pub(super) struct Revoke {
    id: i64,
}

/// `POST /api/launcher/revoke`: forget one of the account's devices. Another account's device,
/// or none, is left alone and the answer is the same.
pub(super) async fn revoke(State(d): State<Directory>, h: HeaderMap, Json(r): Json<Revoke>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (account, _) = d.account(&h).ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.execute("DELETE FROM launcher_devices WHERE id = ?1 AND account = ?2", params![r.id, account as i64])
        .map_err(|_| couldnt_save())?;
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/launcher/signout`: the launcher forgets its own credential.
pub(super) async fn sign_out(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let hash = credential(&h).ok_or_else(signed_out)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.execute("DELETE FROM launcher_devices WHERE hash = ?1", params![hash]).map_err(|_| couldnt_save())?;
    Ok(Json(json!({ "ok": true })))
}
