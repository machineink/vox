//! Signing the launcher in from another device: a short code the player types or scans on their
//! phone, for a launcher that can't use a browser on its own screen (SteamOS's Game Mode, a TV).
//! The device authorization grant's shape (RFC 8628), with the browser sign-in's PKCE kept.
//!
//! 1. The launcher makes a PKCE verifier and asks `POST /api/launcher/pair` with the challenge and
//!    its device name. It gets a secret `pair` (only it knows) and a `user_code` it shows, with the
//!    `/pair?code=...` address as a QR code.
//! 2. On a phone, the signed-in player opens that page: `POST /api/launcher/pair/look` names the
//!    device waiting under the code, and `POST /api/launcher/pair/approve` allows it (or refuses it,
//!    which ends the pairing). Both need the session cookie and JSON.
//! 3. The launcher polls `POST /api/launcher/pair/poll` with `pair` and its verifier: 202 while it
//!    waits, then the answer `POST /api/launcher/session` gives (a device credential and the name).
//!    The pairing is spent on that answer, or on any refusal once allowed.
//!
//! Only hashes of `pair` are stored, and the credential is made only for the holder of the
//! verifier, so a code seen over the player's shoulder signs nobody in. The user code is 8 letters
//! from 20 (about 2^34.6), lasts ten minutes, and a signed-in account may look up at most
//! `LOOKS_PER_ACCOUNT` of them in the rate window, so guessing someone's waiting code is hopeless.
//! The one real risk is a player approving a code someone else sent them; the page says to allow
//! only a code on their own screen, and a device credential can't change the password, the name or
//! the devices (`launcher.rs`).

#[allow(unused_imports)]
use super::*;
use crate::launcher::{add_device, account_name, device_name, pkce_matches};

/// How long a pairing waits for the player, s.
const LIFETIME: u64 = 600;
/// How often the launcher should poll, s (the answer tells it).
const INTERVAL: u64 = 5;
/// Letters a user code is made of: no vowels (no words), none that look like digits or each other.
const LETTERS: &[u8; 20] = b"BCDFGHJKLMNPQRSTVWXZ";
/// Letters in a user code.
const CODE_LEN: usize = 8;
/// Pairings one address may start in the rate window.
const STARTS_PER_ADDRESS: u32 = 10;
/// Polls one address may make in the rate window: one every `INTERVAL` for the window and room.
const POLLS_PER_ADDRESS: u32 = 120;
/// User codes one account may look up or answer in the rate window.
const LOOKS_PER_ACCOUNT: u32 = 20;

fn gone() -> ApiError {
    bad("that code has run out or was refused; start the sign-in again on the launcher")
}

fn couldnt_save() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "couldn't save".into())
}

/// A new user code: `CODE_LEN` letters, each from the system's randomness. A byte is used only
/// below 240 (twelve times 20), so every letter is equally likely.
fn user_code() -> String {
    let mut out = String::with_capacity(CODE_LEN);
    while out.len() < CODE_LEN {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).expect("random");
        for x in b {
            if x < 240 && out.len() < CODE_LEN {
                out.push(LETTERS[usize::from(x) % LETTERS.len()] as char);
            }
        }
    }
    out
}

/// A user code as typed: case, spaces and dashes don't matter. None when it can't be one.
fn typed_code(raw: &str) -> Option<String> {
    let code: String = raw.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase();
    (code.len() == CODE_LEN && code.bytes().all(|b| LETTERS.contains(&b))).then_some(code)
}

/// Forget pairings that have run out. Run with the launcher's prune.
pub(crate) fn prune(db: &Connection) {
    let _ = db.execute("DELETE FROM launcher_pairings WHERE expires < ?1", params![now() as i64]);
}

#[derive(Deserialize)]
pub(super) struct Start {
    challenge: String,
    device: String,
}

/// `POST /api/launcher/pair`: a pairing for a launcher that will poll. Needs no cookie.
pub(super) async fn start(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(r): Json<Start>,
) -> Res<Json<Value>> {
    if d.tried_up_to(&format!("lpair:{}", d.visitor(addr, &h)), STARTS_PER_ADDRESS) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many sign-ins from this address: wait a few minutes".into()));
    }
    json_only(&h)?;
    if r.challenge.len() != 43 || !r.challenge.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(bad("the challenge is 43 letters, digits, - or _"));
    }
    let device = device_name(&r.device)?;
    let pair = random_hex(32);
    let expires = now() + LIFETIME;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    // a fresh code until one is free: a clash among the few waiting at once is rare
    for _ in 0..8 {
        let code = user_code();
        let made = db.execute(
            "INSERT OR IGNORE INTO launcher_pairings (hash, user_code, challenge, device, expires) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![sha(&pair), code, r.challenge, device, expires as i64],
        );
        if made.map_err(|_| couldnt_save())? == 1 {
            return Ok(Json(json!({
                "pair": pair,
                "user_code": code,
                "path": format!("/pair?code={code}"),
                "expires": expires,
                "interval": INTERVAL,
            })));
        }
    }
    Err(couldnt_save())
}

#[derive(Deserialize)]
pub(super) struct Look {
    user_code: String,
}

/// The signed-in account answering a code, within its lookup budget.
fn answerer(d: &Directory, h: &HeaderMap) -> Res<u64> {
    json_only(h)?;
    let (account, _) = d.account(h).ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    if d.tried_up_to(&format!("lpairlook:{account}"), LOOKS_PER_ACCOUNT) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many codes tried: wait a few minutes".into()));
    }
    Ok(account)
}

/// `POST /api/launcher/pair/look`: the device waiting under a code, for the page to name it.
pub(super) async fn look(State(d): State<Directory>, h: HeaderMap, Json(r): Json<Look>) -> Res<Json<Value>> {
    answerer(&d, &h)?;
    let code = typed_code(&r.user_code).ok_or_else(|| bad("a code is 8 letters"))?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let device: String = db
        .query_row(
            "SELECT device FROM launcher_pairings WHERE user_code = ?1 AND expires >= ?2 AND account IS NULL",
            params![code, now() as i64],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .ok_or_else(gone)?;
    Ok(Json(json!({ "device": device })))
}

#[derive(Deserialize)]
pub(super) struct Answer {
    user_code: String,
    allow: bool,
}

/// `POST /api/launcher/pair/approve`: the signed-in player allows the device (its next poll gets a
/// credential for this account) or refuses it (the pairing goes).
pub(super) async fn approve(State(d): State<Directory>, h: HeaderMap, Json(r): Json<Answer>) -> Res<Json<Value>> {
    let account = answerer(&d, &h)?;
    let code = typed_code(&r.user_code).ok_or_else(|| bad("a code is 8 letters"))?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let t = now() as i64;
    let changed = if r.allow {
        // only a pairing nobody has answered: a second account can't take one over
        db.execute(
            "UPDATE launcher_pairings SET account = ?1 WHERE user_code = ?2 AND expires >= ?3 AND account IS NULL",
            params![account as i64, code, t],
        )
    } else {
        db.execute(
            "DELETE FROM launcher_pairings WHERE user_code = ?1 AND expires >= ?2 AND account IS NULL",
            params![code, t],
        )
    }
    .map_err(|_| couldnt_save())?;
    if changed == 0 {
        return Err(gone());
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub(super) struct Poll {
    pair: String,
    verifier: String,
}

/// `POST /api/launcher/pair/poll`: 202 `{"waiting": true}` until the player answers; then a device
/// credential and the name, as `POST /api/launcher/session` answers, once.
pub(super) async fn poll(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(p): Json<Poll>,
) -> Res<(StatusCode, Json<Value>)> {
    if d.tried_up_to(&format!("lpoll:{}", d.visitor(addr, &h)), POLLS_PER_ADDRESS) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "polling too fast: wait a few minutes".into()));
    }
    json_only(&h)?;
    let hash = sha(&p.pair);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let row: Option<(Option<i64>, String, String)> = db
        .query_row(
            "SELECT account, challenge, device FROM launcher_pairings WHERE hash = ?1 AND expires >= ?2",
            params![hash, now() as i64],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (account, challenge, device) = row.ok_or_else(gone)?;
    let Some(account) = account else {
        return Ok((StatusCode::ACCEPTED, Json(json!({ "waiting": true }))));
    };
    // allowed: the pairing is spent whatever the answer below, so a wrong verifier can't retry
    let _ = db.execute("DELETE FROM launcher_pairings WHERE hash = ?1", params![hash]);
    if !pkce_matches(&p.verifier, &challenge) {
        return Err(bad("that sign-in doesn't match; try again from the launcher"));
    }
    let name = account_name(&db, account).ok_or_else(couldnt_save)?;
    let credential = add_device(&db, account as u64, &device)?;
    Ok((StatusCode::OK, Json(json!({ "credential": credential, "name": name }))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_codes_use_the_plain_letters() {
        for _ in 0..200 {
            let c = user_code();
            assert_eq!(c.len(), CODE_LEN);
            assert!(c.bytes().all(|b| LETTERS.contains(&b)), "{c}");
        }
    }

    #[test]
    fn typed_codes_ignore_case_spaces_and_dashes() {
        assert_eq!(typed_code("bcdf-ghjk").as_deref(), Some("BCDFGHJK"));
        assert_eq!(typed_code(" BCDF GHJK ").as_deref(), Some("BCDFGHJK"));
        assert_eq!(typed_code("BCDFGHJ"), None);
        assert_eq!(typed_code("BCDFGHJA"), None);
        assert_eq!(typed_code("BCDFGHJK1"), None);
    }
}
