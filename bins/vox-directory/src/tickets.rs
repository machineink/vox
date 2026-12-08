//! Signing in from the game with a Steam ticket (`POST /api/steam/ticket`).
//!
//! The game asks Steam for a ticket for the publisher's app and sends it here as hex. Steam's
//! Web API says who it was issued to (`ISteamUserAuth/AuthenticateUserTicket`, through a
//! [`TicketVerifier`]), and that SteamID finds your account, or makes one, the way the site's
//! Steam sign-in does. The answer is the same launch token `POST /api/token` gives. Each ticket
//! works once: its hash is kept for a day, and a replay gets 409. Off unless the publisher's key
//! and the app ids are set (`VOX_STEAM_PUBLISHER_KEY`, `VOX_STEAM_APP_IDS`, a list). The launcher
//! trades a ticket for a device credential instead, at `POST /api/launcher/steam` (`launcher.rs`).

#[allow(unused_imports)]
use super::*;

use std::{
    fmt,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::social::Sites;

/// Longest ticket taken, in hex digits (Steam's are a few hundred).
const MAX_TICKET: usize = 2048;
/// How long a used ticket is remembered, s: a replay inside this is refused.
const REMEMBER: u64 = 24 * 3600;
/// Used tickets kept at most. Past this, sign-ins wait a moment rather than forget one.
const MAX_USED: i64 = 100_000;
/// The `identity` the game asks its ticket for (`GetAuthTicketForWebApi`), sent to Steam with
/// each ticket. The game must use this same string (docs/vox/README.md).
const IDENTITY: &str = "vox-directory";
/// Sign-ins one SteamID may make per window (the window is `WINDOW`, as for tries).
const STEAM_SIGN_INS: u32 = 30;

/// Why Steam didn't vouch for a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketError {
    /// Steam says no: a bad or used ticket, a ban, or a ticket for another app.
    Refused,
    /// Steam couldn't be asked, or its answer made no sense.
    Unavailable,
}

/// Who a ticket was issued to, and for which app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// the player's SteamID64, in decimal
    pub steam_id: String,
    pub app_id: u32,
}

/// What a verifier answers: a future, so the trait works behind `dyn` without a macro crate.
pub type Verdict<'a> = Pin<Box<dyn Future<Output = Result<Verified, TicketError>> + Send + 'a>>;

/// Asks Steam about a ticket. The real one is [`SteamWebApi`]; tests use a fake.
pub trait TicketVerifier: Send + Sync {
    /// Who `ticket` (hex) was issued to for `app_id`.
    fn verify<'a>(&'a self, app_id: u32, ticket: &'a str) -> Verdict<'a>;
}

/// Steam tickets from the game: the publisher's app and the verifier that asks Steam about them.
#[derive(Clone)]
pub struct SteamTickets {
    /// the apps tickets may be for (`VOX_STEAM_APP_IDS`); the game's own tickets are for the first
    pub app_ids: Vec<u32>,
    pub verifier: Arc<dyn TicketVerifier>,
}

impl SteamTickets {
    /// `VOX_STEAM_APP_IDS`: app numbers separated by commas. None unless every entry is a number,
    /// so a typo turns sign-in off rather than widening it.
    pub fn parse_app_ids(list: &str) -> Option<Vec<u32>> {
        list.split(',').map(|a| a.trim().parse::<u32>().ok()).collect()
    }
}

impl fmt::Debug for SteamTickets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SteamTickets").field("app_ids", &self.app_ids).finish_non_exhaustive()
    }
}

/// Steam's Web API, asked as the publisher. The key is the publisher's Web API key, not the
/// site's `VOX_STEAM_KEY`.
pub struct SteamWebApi {
    key: String,
    base: String,
    http: reqwest::Client,
}

impl SteamWebApi {
    pub fn new(key: String) -> SteamWebApi {
        SteamWebApi { key, base: Sites::default().steam_api, http: social::http() }
    }
}

/// When a Steam problem was last logged, for [`steam_trouble`].
static STEAM_TROUBLE: Mutex<Option<Instant>> = Mutex::new(None);

/// Logs a Steam problem at most once a minute: during an outage every sign-in would otherwise
/// write a line. It says what went wrong, never the URL or the key.
fn steam_trouble(what: &str) {
    let mut last = STEAM_TROUBLE.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
        *last = Some(Instant::now());
        tracing::info!("vox-directory: {what}");
    }
}

impl TicketVerifier for SteamWebApi {
    fn verify<'a>(&'a self, app_id: u32, ticket: &'a str) -> Verdict<'a> {
        Box::pin(async move {
            let url = format!("{}/ISteamUserAuth/AuthenticateUserTicket/v1/", self.base.trim_end_matches('/'));
            let app = app_id.to_string();
            // the key rides in the query: reqwest's errors name the URL, so no error is printed
            let r = self
                .http
                .get(url)
                .query(&[("key", self.key.as_str()), ("appid", app.as_str()), ("ticket", ticket), ("identity", IDENTITY)])
                .send()
                .await
                .map_err(|_| TicketError::Unavailable)?;
            // a non-success status may still carry Steam's error answer, which `answer` reads
            let status = r.status();
            if !status.is_success() {
                steam_trouble(&format!("Steam's Web API answered HTTP {}", status.as_u16()));
            }
            let body: Value = match r.json().await {
                Ok(b) => b,
                Err(_) => {
                    steam_trouble("Steam's Web API answer couldn't be read");
                    return Err(TicketError::Unavailable);
                }
            };
            let out = answer(&body, app_id);
            if let (Err(_), Some(code)) = (&out, body["response"]["error"]["errorcode"].as_i64()) {
                tracing::warn!("vox-directory: Steam refused a game ticket (error {code})");
            }
            out
        })
    }
}

/// What Steam's answer says: the SteamID, if the ticket is good for `app_id` and its owner isn't
/// banned by VAC or by the publisher. Answers as Steam documents them: `response.params`
/// (`result`, `steamid`, `vacbanned`, `publisherbanned`), or `response.error`.
pub(crate) fn answer(body: &Value, app_id: u32) -> Result<Verified, TicketError> {
    if !body["response"]["error"].is_null() {
        return Err(TicketError::Refused);
    }
    let p = &body["response"]["params"];
    if p["result"].as_str() != Some("OK") {
        return Err(TicketError::Refused);
    }
    if p["vacbanned"].as_bool() == Some(true) || p["publisherbanned"].as_bool() == Some(true) {
        return Err(TicketError::Refused);
    }
    let steam_id = p["steamid"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
        .ok_or(TicketError::Refused)?;
    // the ticket was checked against the app asked for; an answer that names another app is refused
    let app = match p["appid"].as_u64() {
        Some(a) => u32::try_from(a).map_err(|_| TicketError::Refused)?,
        None => app_id,
    };
    if app != app_id {
        return Err(TicketError::Refused);
    }
    Ok(Verified { steam_id: steam_id.to_string(), app_id: app })
}

/// The body of `POST /api/steam/ticket`.
#[derive(Deserialize)]
pub(super) struct TicketIn {
    ticket: String,
    /// an alpha code, asked for only while the site's `alpha_gate` is on and the account is new
    #[serde(default)]
    alpha: Option<String>,
    /// `YYYY-MM`, asked for only while the site's `age_gate` is on and the account is new
    #[serde(default)]
    birth_month: Option<String>,
}

/// The answer when Steam tickets aren't set up (`VOX_STEAM_PUBLISHER_KEY`, `VOX_STEAM_APP_IDS`).
pub(crate) fn not_set_up() -> ApiError {
    ApiError(StatusCode::SERVICE_UNAVAILABLE, "signing in with a Steam ticket isn't set up here".into())
}

/// `POST /api/steam/ticket` with `{"ticket": "<hex>"}`: the launch token for the account linked
/// to that Steam player (made the first time, as on the site). The game names no app, so its
/// tickets are for the first app listed in `VOX_STEAM_APP_IDS`.
pub(super) async fn steam_ticket(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(t): Json<TicketIn>,
) -> Res<Json<Value>> {
    let app = d.0.social.steam_tickets.as_ref().and_then(|c| c.app_ids.first().copied()).ok_or_else(not_set_up)?;
    let (account, name, _) = sign_in(&d, addr, &h, &t.ticket, app, None, crate::gate::Entry::from_body(&d, &h, t.alpha.clone(), t.birth_month.clone())).await?;
    launch_token(&d, account, name)
}

/// Signs in the Steam player behind a ticket for `app`, which must be listed in `VOX_STEAM_APP_IDS`:
/// the ticket is checked with Steam and used once, and the account it links to is made the first
/// time, as the site's Steam sign-in does. With `device` (the launcher's name for itself), the
/// answer also carries a new device credential, made in the same transaction. The answer is the
/// account, its name and the credential if one was made.
pub(crate) async fn sign_in(
    d: &Directory,
    addr: SocketAddr,
    h: &HeaderMap,
    ticket: &str,
    app: u32,
    device: Option<&str>,
    entry: crate::gate::Entry,
) -> Res<(u64, String, Option<String>)> {
    let Some(cfg) = d.0.social.steam_tickets.clone() else {
        return Err(not_set_up());
    };
    json_only(h)?;
    let who = format!("ticket:{}", d.visitor(addr, h));
    // only failures count (as a limit should): a visitor over the limit waits
    if d.over_tries(&who) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let refuse = |status: StatusCode, msg: &str| {
        d.tried(&who);
        ApiError(status, msg.into())
    };
    // hex has no case: the same ticket in upper case is the same ticket, so it is hashed and
    // sent to Steam in lower case
    let lower = ticket.to_ascii_lowercase();
    let ticket = lower.as_str();
    if ticket.is_empty() || ticket.len() > MAX_TICKET || ticket.len() % 2 == 1 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(refuse(StatusCode::BAD_REQUEST, "a Steam ticket is an even number of hex digits, at most 2048"));
    }
    // only the listed apps: Steam is never asked about an app the directory doesn't name
    if !cfg.app_ids.contains(&app) {
        return Err(refuse(StatusCode::BAD_REQUEST, "that Steam app isn't set up for sign-in here"));
    }
    let hash = sha(ticket);
    let cut = now().saturating_sub(REMEMBER) as i64;
    let seen = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT COUNT(*) FROM steam_tickets WHERE hash = ?1 AND at >= ?2", params![hash, cut], |r| r.get::<_, i64>(0))
            .map(|n| n > 0)
            .unwrap_or(false)
    };
    if seen {
        return Err(refuse(StatusCode::CONFLICT, "that ticket was already used"));
    }
    let verified = match cfg.verifier.verify(app, ticket).await {
        Ok(v) if v.app_id == app => v,
        // Steam couldn't be asked: the ticket is not refused, so it is not counted against the address
        Err(TicketError::Unavailable) => {
            return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "Steam couldn't be asked: try again in a moment".into()));
        }
        _ => return Err(refuse(StatusCode::UNAUTHORIZED, "Steam didn't accept that ticket")),
    };
    // a SteamID with many good tickets in one window is refused for a while (new tickets, one
    // player: the launch token is for one account)
    if d.tried_up_to(&format!("steamok:{}", verified.steam_id), STEAM_SIGN_INS) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many sign-ins for that account: wait a few minutes".into()));
    }
    let steam_name = d.steam_name(&verified.steam_id).await;
    let busy = || ApiError(StatusCode::SERVICE_UNAVAILABLE, "busy: try again in a moment".into());
    let (account, name, credential) = {
        // one transaction: the ticket is recorded only with the account it signs in
        let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(tx) = db.transaction() else { return Err(busy()) };
        let _ = tx.execute("DELETE FROM steam_tickets WHERE at < ?1", params![cut]);
        let kept: i64 = tx.query_row("SELECT COUNT(*) FROM steam_tickets", [], |r| r.get(0)).unwrap_or(i64::MAX);
        if kept >= MAX_USED {
            return Err(busy());
        }
        // the primary key is the lock: of two requests with one ticket, only one gets in
        match tx.execute("INSERT INTO steam_tickets (hash, at) VALUES (?1, ?2)", params![hash, now() as i64]) {
            Ok(_) => {}
            Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => {
                return Err(refuse(StatusCode::CONFLICT, "that ticket was already used"));
            }
            Err(_) => return Err(busy()),
        }
        let account = match d.link(&tx, "steam", &verified.steam_id, &steam_name, "Steam player", None, &entry) {
            Ok(a) => a,
            Err(crate::social::LinkError::Refused(crate::gate::Refused::Code)) => return Err(refuse(StatusCode::FORBIDDEN, "creating an account needs an alpha code")),
            Err(crate::social::LinkError::Refused(crate::gate::Refused::Age)) => return Err(refuse(StatusCode::FORBIDDEN, crate::gate::NO)),
            Err(crate::social::LinkError::Refused(crate::gate::Refused::Birth)) => return Err(refuse(StatusCode::BAD_REQUEST, "enter your birth month")),
            // no session here, so nothing to be linked to another account
            Err(crate::social::LinkError::Elsewhere) => return Err(busy()),
            Err(crate::social::LinkError::Busy) => return Err(busy()),
        };
        let name: String = tx.query_row("SELECT name FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).map_err(|_| busy())?;
        // the device is made in this transaction too: a device refused for the limit leaves the ticket unused
        let credential = match device {
            Some(label) => Some(crate::launcher::add_device(&tx, account, label)?),
            None => None,
        };
        tx.commit().map_err(|_| busy())?;
        (account, name, credential)
    };
    Ok((account, name, credential))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_good_answer_gives_the_steamid() {
        let body = json!({ "response": { "params": {
            "result": "OK", "steamid": "76561197960287930", "ownersteamid": "76561197960287930",
            "vacbanned": false, "publisherbanned": false } } });
        assert_eq!(answer(&body, 480), Ok(Verified { steam_id: "76561197960287930".into(), app_id: 480 }));
    }

    #[test]
    fn an_answer_that_names_another_app_is_refused() {
        let body = json!({ "response": { "params": { "result": "OK", "steamid": "7656119", "appid": 730 } } });
        assert_eq!(answer(&body, 480), Err(TicketError::Refused));
        let same = json!({ "response": { "params": { "result": "OK", "steamid": "7656119", "appid": 480 } } });
        assert_eq!(answer(&same, 480).map(|v| v.app_id), Ok(480));
    }

    #[test]
    fn an_error_or_a_failed_result_is_refused() {
        let error = json!({ "response": { "error": { "errorcode": 102, "errordesc": "Invalid ticket" } } });
        assert_eq!(answer(&error, 480), Err(TicketError::Refused));
        let fail = json!({ "response": { "params": { "result": "Fail", "steamid": "7656119" } } });
        assert_eq!(answer(&fail, 480), Err(TicketError::Refused));
        let none = json!({});
        assert_eq!(answer(&none, 480), Err(TicketError::Refused));
    }

    #[test]
    fn a_banned_owner_is_refused() {
        let vac = json!({ "response": { "params": { "result": "OK", "steamid": "7656119", "vacbanned": true, "publisherbanned": false } } });
        assert_eq!(answer(&vac, 480), Err(TicketError::Refused));
        let pub_ban = json!({ "response": { "params": { "result": "OK", "steamid": "7656119", "vacbanned": false, "publisherbanned": true } } });
        assert_eq!(answer(&pub_ban, 480), Err(TicketError::Refused));
    }

    #[test]
    fn a_steamid_must_be_digits() {
        for bad in ["", "7656 119", "7656119x", "123456789012345678901"] {
            let body = json!({ "response": { "params": { "result": "OK", "steamid": bad } } });
            assert_eq!(answer(&body, 480), Err(TicketError::Refused), "{bad:?}");
        }
    }
}
