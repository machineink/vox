//! Verified email (ADR 0011 item 2, B2): an address an account has proved it can read, kept for
//! verification, recovery and security notices and nothing else.
//!
//! - **One address per account**, and a verified address belongs to one account (a unique index
//!   over verified addresses). Asking to verify an address another account holds looks the same as
//!   any other request and sends nothing, so asking tells nobody whose address it is.
//! - **A code, not a link** (the ADR says a one-time link; a code works the same on a phone and
//!   needs no page of ours to land on): six digits, kept only as a SHA-256 (with the address and the account
//!   mixed in), good for 15 minutes and five wrong tries, one pending address per account (a new
//!   request replaces it), and at most five requests an hour per account and per address. That is
//!   about 25 guesses an hour at one in a million, and it also means anyone can keep a known
//!   address from being verified by asking five times an hour: an accepted cost.
//! - **Asking is the same for every address.** The code is sent in the background and the answer,
//!   what `GET /api/email` shows afterwards and the way a wrong code fails are identical whether the
//!   address is free or another account's.
//! - **The mailer is the operators'** ([`Mailer`]): nothing is sent and the call answers 503 until
//!   one is set. `--mail-webhook <url>` posts `{to, subject, text}` as JSON with the bearer
//!   `VOX_MAIL_TOKEN` (https only, or http to loopback) to whatever service sends the mail;
//!   `--mail-cloudflare <account id>` with `--mail-from <address>` sends through Cloudflare Email
//!   Service's REST API (owner, 2026-12-08), `VOX_MAIL_TOKEN` being an API token with Email
//!   Sending: Edit (the same three from `VOX_MAIL_CLOUDFLARE_ACCOUNT` and `VOX_MAIL_FROM` when the
//!   flags are absent); `--mail-log` only logs the message (the code with it) for local play.
//!   Errors never repeat the service's address, the token or its answer.
//! - **Playing, inviting and publishing** need a verified address while the site setting
//!   `require_verified_email` is on ([`require`]; off by default): launch tokens (so turning it on
//!   takes up to a day to reach tokens already issued), friend and crew invites, and making,
//!   copying, versioning and opening structures or uploading packs.
//!
//! API (JSON, signed in): `GET /api/email` (what is held, without the code), `POST /api/email
//! {address}` (sends a code), `POST /api/email/verify {code}`.

#[allow(unused_imports)]
use super::*;
use std::{future::Future, pin::Pin, sync::Arc};

/// How long a code lasts, s.
const LIFETIME: u64 = 15 * 60;
/// Wrong codes allowed before the pending address is dropped.
const TRIES: i64 = 5;
/// Codes one account, and one address, may ask for in an hour.
const ASKS_PER_HOUR: i64 = 5;
const HOUR: u64 = 3600;

/// Sends mail. Implemented by the operators' choice of service, and by tests.
pub trait Mailer: Send + Sync {
    /// Sends `text` to `to`. Err: a short reason that names neither the address nor the service.
    fn send<'a>(&'a self, to: &'a str, subject: &'a str, text: &'a str) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
}

/// Logs the message: for local play only, since the code is in it.
pub struct LogMailer;

impl Mailer for LogMailer {
    fn send<'a>(&'a self, to: &'a str, subject: &'a str, text: &'a str) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            tracing::info!("vox-directory: mail to {to}: {subject}: {text}");
            Ok(())
        })
    }
}

/// Posts the message as JSON to a service the operators run.
pub struct WebhookMailer {
    url: String,
    token: Option<String>,
    http: reqwest::Client,
}

impl WebhookMailer {
    /// `url` must be https, or http to a loopback address (a mail service on the same machine).
    pub fn new(url: &str, token: Option<String>) -> Result<WebhookMailer, String> {
        let u = url::Url::parse(url).map_err(|_| "the mail webhook isn't a URL".to_string())?;
        let loopback = matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        if !(u.scheme() == "https" || (u.scheme() == "http" && loopback)) || !u.username().is_empty() || u.password().is_some() {
            return Err("the mail webhook is https (or http on loopback), without a user name".into());
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "couldn't start an HTTP client".to_string())?;
        Ok(WebhookMailer { url: url.to_string(), token: token.filter(|t| !t.trim().is_empty()), http })
    }
}

impl Mailer for WebhookMailer {
    fn send<'a>(&'a self, to: &'a str, subject: &'a str, text: &'a str) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            let mut req = self.http.post(&self.url).json(&json!({ "to": to, "subject": subject, "text": text }));
            if let Some(t) = &self.token {
                req = req.bearer_auth(t);
            }
            // reqwest's errors name the address: none is passed on
            let r = req.send().await.map_err(|_| "the mail service couldn't be reached".to_string())?;
            if r.status().is_success() { Ok(()) } else { Err(format!("the mail service answered {}", r.status().as_u16())) }
        })
    }
}

/// Sends through Cloudflare Email Service's REST API (`POST
/// /client/v4/accounts/{account}/email/sending/send`). The sending domain must be onboarded to
/// Email Sending in the same account; the Workers Free plan sends only to verified addresses.
pub struct CloudflareMailer {
    url: String,
    from: String,
    token: String,
    http: reqwest::Client,
}

impl CloudflareMailer {
    /// `account` is the Cloudflare account id (32 hex digits), `from` the sending address on an
    /// onboarded domain, `token` an API token with Email Sending: Edit.
    pub fn new(account: &str, from: &str, token: Option<String>) -> Result<CloudflareMailer, String> {
        Self::at("https://api.cloudflare.com", account, from, token)
    }

    /// The same, against another API address (https, or http on loopback): for tests.
    #[doc(hidden)]
    pub fn at(base: &str, account: &str, from: &str, token: Option<String>) -> Result<CloudflareMailer, String> {
        if account.len() != 32 || !account.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("the Cloudflare account id is 32 hex digits".into());
        }
        let from = from.trim();
        let plain = from.len() <= 254 && !from.chars().any(|c| c.is_control() || c.is_whitespace() || c == '<' || c == '>');
        if !plain || from.split('@').count() != 2 || from.starts_with('@') || !from.split('@').nth(1).is_some_and(|d| d.contains('.')) {
            return Err("the sending address is one plain address, such as noreply@example.com".into());
        }
        let token = token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or("VOX_MAIL_TOKEN (an API token with Email Sending: Edit) isn't set")?;
        // the same address rules as a webhook: https, or http on loopback
        let probe = WebhookMailer::new(base, None).map_err(|_| "the API address is https (or http on loopback)".to_string())?;
        Ok(CloudflareMailer { url: format!("{}/client/v4/accounts/{account}/email/sending/send", base.trim_end_matches('/')), from: from.to_string(), token, http: probe.http })
    }
}

impl Mailer for CloudflareMailer {
    fn send<'a>(&'a self, to: &'a str, subject: &'a str, text: &'a str) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            let body = json!({ "from": self.from, "to": to, "subject": subject, "text": text });
            // reqwest's errors name the address: none is passed on
            let r = self.http.post(&self.url).bearer_auth(&self.token).json(&body).send().await.map_err(|_| "the mail service couldn't be reached".to_string())?;
            let status = r.status().as_u16();
            let ok = r.status().is_success() && r.json::<Value>().await.ok().is_some_and(|v| v["success"] == json!(true));
            if ok { Ok(()) } else { Err(format!("the mail service answered {status}")) }
        })
    }
}

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

/// Makes the columns and tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let err = |e: rusqlite::Error| e.to_string();
    for column in ["email TEXT", "email_verified_at INTEGER"] {
        let name = column.split(' ').next().unwrap_or_default();
        let has: i64 = db.query_row("SELECT COUNT(*) FROM pragma_table_info('accounts') WHERE name = ?1", params![name], |r| r.get(0)).map_err(err)?;
        if has == 0 {
            db.execute_batch(&format!("ALTER TABLE accounts ADD COLUMN {column}")).map_err(err)?;
        }
    }
    db.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS accounts_email_verified ON accounts (email) WHERE email_verified_at IS NOT NULL;
         CREATE TABLE IF NOT EXISTS email_codes (
             account INTEGER PRIMARY KEY, address TEXT NOT NULL, hash TEXT NOT NULL, expires INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS email_asks (account INTEGER NOT NULL, address TEXT NOT NULL, at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS email_asks_at ON email_asks (at);
         CREATE INDEX IF NOT EXISTS email_asks_account ON email_asks (account, at);
         CREATE INDEX IF NOT EXISTS email_asks_address ON email_asks (address, at);",
    )
    .map_err(err)
}

/// An address as kept: trimmed, lower-cased, one `@`, plausible parts, nothing odd. Err: why.
pub(crate) fn clean(address: &str) -> Result<String, &'static str> {
    let a = address.trim().to_lowercase();
    let bad = Err("that doesn't look like an email address");
    if a.len() > 254 || a.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"' | ',' | ';' | '\\' | '(' | ')')) {
        return bad;
    }
    let Some((local, domain)) = a.split_once('@') else { return bad };
    let labels_ok = domain.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-'));
    if local.is_empty() || local.len() > 64 || local.starts_with('.') || local.ends_with('.') || local.contains("..") || domain.contains('@') || !domain.contains('.') || !labels_ok {
        return bad;
    }
    Ok(a)
}

fn digest(account: u64, address: &str, code: &str) -> String {
    sha(&format!("{account}:{address}:{code}"))
}

fn new_code() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("random");
    format!("{:06}", u64::from_le_bytes(b) % 1_000_000)
}

/// Does `account` hold a verified address?
pub(crate) fn verified(db: &Connection, account: u64) -> bool {
    db.query_row("SELECT email_verified_at IS NOT NULL FROM accounts WHERE id = ?1", params![account as i64], |r| r.get::<_, bool>(0)).unwrap_or(false)
}

/// The gate on playing, inviting and publishing: with `require_verified_email` on, an account
/// without a verified address is refused (403). With it off, nothing is asked.
pub(crate) fn require(d: &Directory, account: u64) -> Res<()> {
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if d.setting_bool_in(&db, "require_verified_email") && !verified(&db, account) {
        return Err(ApiError(StatusCode::FORBIDDEN, "verify your email first".into()));
    }
    Ok(())
}

impl Directory {
    /// Sets how mail goes out (once). Until then the email routes answer 503.
    pub fn set_mailer(&self, mailer: Arc<dyn Mailer>) {
        let _ = self.0.mailer.set(mailer);
    }
}

/// `GET /api/email`: what the account holds: its address (once verified, or the one waiting for a
/// code) and whether it is verified. Never the code.
pub(super) async fn show(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let held: (Option<String>, Option<i64>) =
        db.query_row("SELECT email, email_verified_at FROM accounts WHERE id = ?1", params![me as i64], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?;
    let waiting: Option<String> = db
        .query_row("SELECT address FROM email_codes WHERE account = ?1 AND expires > ?2", params![me as i64, now() as i64], |r| r.get(0))
        .optional()
        .map_err(oops)?;
    Ok(Json(json!({ "address": held.0.filter(|_| held.1.is_some()), "verified": held.1.is_some(), "waiting_for_code": waiting })))
}

#[derive(Deserialize)]
pub(super) struct Ask {
    address: String,
}

/// `POST /api/email {address}`: sends a code to the address. The answer is the same whether or not
/// the address is another account's.
pub(super) async fn ask(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Ask>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let mailer = d.0.mailer.get().cloned().ok_or_else(|| ApiError(StatusCode::SERVICE_UNAVAILABLE, "email isn't set up here".into()))?;
    let address = clean(&b.address).map_err(bad)?;
    let code = new_code();
    // decide and record under the lock; send after it is released
    let send = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let since = (now() - HOUR) as i64;
        let _ = db.execute("DELETE FROM email_asks WHERE at < ?1", params![since]);
        let by_account: i64 = db.query_row("SELECT COUNT(*) FROM email_asks WHERE account = ?1 AND at >= ?2", params![me as i64, since], |r| r.get(0)).map_err(oops)?;
        let by_address: i64 = db.query_row("SELECT COUNT(*) FROM email_asks WHERE address = ?1 AND at >= ?2", params![address, since], |r| r.get(0)).map_err(oops)?;
        if by_account >= ASKS_PER_HOUR || by_address >= ASKS_PER_HOUR {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many codes asked for: wait an hour".into()));
        }
        db.execute("INSERT INTO email_asks (account, address, at) VALUES (?1, ?2, ?3)", params![me as i64, address, now() as i64]).map_err(oops)?;
        let taken: bool = db
            .query_row("SELECT 1 FROM accounts WHERE email = ?1 AND email_verified_at IS NOT NULL AND id != ?2", params![address, me as i64], |_| Ok(()))
            .optional()
            .map_err(oops)?
            .is_some();
        // A taken address is recorded just the same, with a hash nobody can match, so what the account
        // sees afterwards (`GET /api/email`) and what a code does are the same either way.
        let hash = if taken { digest(me, &address, &format!("taken:{}", new_code())) } else { digest(me, &address, &code) };
        db.execute(
            "INSERT INTO email_codes (account, address, hash, expires, tries) VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT (account) DO UPDATE SET address = excluded.address, hash = excluded.hash, expires = excluded.expires, tries = 0",
            params![me as i64, address, hash, (now() + LIFETIME) as i64],
        )
        .map_err(oops)?;
        !taken
    };
    if send {
        // Sent in the background and always answered the same, so how long the mail service takes, or
        // whether it fails, can't tell a free address from a taken one. A failure is logged; the
        // person asks again.
        let text = format!("Your Vox code is {code}. It works for 15 minutes. If you didn't ask for it, ignore this message.");
        tokio::spawn(async move {
            if let Err(why) = mailer.send(&address, "Your Vox code", &text).await {
                tracing::warn!("vox-directory: couldn't send a code: {why}");
            }
        });
    }
    Ok(Json(json!({ "sent": true })))
}

#[derive(Deserialize)]
pub(super) struct Verify {
    code: String,
}

/// `POST /api/email/verify {code}`: proves the address. Wrong codes count; at five the pending
/// address is dropped and a new code must be asked for.
pub(super) async fn verify(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Verify>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let typed: String = b.code.chars().filter(|c| !c.is_whitespace()).collect();
    let wrong = || ApiError(StatusCode::BAD_REQUEST, "that code isn't right, or it has run out".into());
    if typed.len() != 6 || !typed.bytes().all(|c| c.is_ascii_digit()) {
        return Err(wrong());
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let row: Option<(String, String, i64, i64)> = db
        .query_row("SELECT address, hash, expires, tries FROM email_codes WHERE account = ?1", params![me as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(oops)?;
    let Some((address, hash, expires, tries)) = row else { return Err(wrong()) };
    if expires as u64 <= now() || tries >= TRIES {
        let _ = db.execute("DELETE FROM email_codes WHERE account = ?1", params![me as i64]);
        return Err(wrong());
    }
    if digest(me, &address, &typed) != hash {
        let _ = db.execute("UPDATE email_codes SET tries = tries + 1 WHERE account = ?1", params![me as i64]);
        return Err(wrong());
    }
    crate::site::atomically(&db, || {
        db.execute("DELETE FROM email_codes WHERE account = ?1", params![me as i64]).map_err(oops)?;
        // the unique index is the last word: two accounts can't both verify one address
        db.execute("UPDATE accounts SET email = ?1, email_verified_at = ?2 WHERE id = ?3", params![address, now() as i64, me as i64])
            .map_err(|_| ApiError(StatusCode::CONFLICT, "that address belongs to another account".into()))?;
        Ok(())
    })?;
    Ok(Json(json!({ "address": address, "verified": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_cleaned_and_odd_ones_refused() {
        assert_eq!(clean("  Sam.Hill@Example.COM ").unwrap(), "sam.hill@example.com");
        assert_eq!(clean("a+tag@sub.example.co").unwrap(), "a+tag@sub.example.co");
        for bad in [
            "", "plain", "@example.com", "a@", "a@b", "a@@example.com", "a b@example.com", "a@exa mple.com", "a@example..com", ".a@example.com", "a.@example.com",
            "a..b@example.com", "a@-example.com", "a@example-.com", "<a@example.com>", "a,b@example.com", "\"a\"@example.com", "a@exa\u{7}mple.com", "a@exa\nmple.com",
        ] {
            assert!(clean(bad).is_err(), "{bad:?}");
        }
        assert!(clean(&format!("{}@example.com", "a".repeat(65))).is_err());
        assert!(clean(&format!("a@{}.com", "b".repeat(64))).is_err());
        assert!(clean(&format!("a@{}.com", "b".repeat(250))).is_err());
    }

    #[test]
    fn codes_are_six_digits_and_the_hash_binds_account_and_address() {
        let c = new_code();
        assert!(c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(digest(1, "a@x.com", "123456"), digest(2, "a@x.com", "123456"));
        assert_ne!(digest(1, "a@x.com", "123456"), digest(1, "b@x.com", "123456"));
        assert_ne!(digest(1, "a@x.com", "123456"), digest(1, "a@x.com", "123457"));
    }

    #[test]
    fn cloudflare_settings_are_checked() {
        let acct = "0123456789abcdef0123456789abcdef";
        let t = || Some("token".to_string());
        assert!(CloudflareMailer::new(acct, "noreply@vox.directory", t()).is_ok());
        assert!(CloudflareMailer::at("http://127.0.0.1:9", acct, "noreply@vox.directory", t()).is_ok());
        assert!(CloudflareMailer::new("abc", "noreply@vox.directory", t()).is_err());
        assert!(CloudflareMailer::new(acct, "noreply@vox.directory", None).is_err());
        assert!(CloudflareMailer::new(acct, "noreply@vox.directory", Some("  ".into())).is_err());
        assert!(CloudflareMailer::at("http://10.0.0.1", acct, "noreply@vox.directory", t()).is_err());
        for bad in ["", "nobody", "@vox.directory", "a@b@c.d", "Vox <noreply@vox.directory>", "a@nodot", "a@b.c\r\nBcc: x@y.z"] {
            assert!(CloudflareMailer::new(acct, bad, t()).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_webhook_address_is_checked() {
        assert!(WebhookMailer::new("https://mail.example/send", None).is_ok());
        assert!(WebhookMailer::new("http://127.0.0.1:9000/send", Some("t".into())).is_ok());
        for bad in ["http://mail.example/send", "ftp://x/y", "https://user:pw@mail.example/", "not a url", "http://10.0.0.1/"] {
            assert!(WebhookMailer::new(bad, None).is_err(), "{bad}");
        }
    }
}
