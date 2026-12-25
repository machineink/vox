//! Witness mode's sign-in (`vox-client --witness`, docs/design/witness.md section 2): the witness
//! token comes from `VOX_WITNESS_TOKEN`, or from the directory, signed in with `--witness-login
//! <name>` and the password in `VOX_WITNESS_PASSWORD`. The password is never on the command line.
//!
//! The witness token is not saved: it is used for this start and then forgotten, and neither it nor
//! the password ever reaches the log. A witness token is not a player's token (the world reads it
//! only as a witness), so it never goes into `launch-code.txt`.
//!
//! Player mode (`--play-login <name>`, `VOX_PLAY_PASSWORD`) signs in the same way but asks for the
//! player's own launch token (`POST /api/token`), so a script runs as a normal player (a witness may
//! not enter a dungeon). It is not saved either, and neither it nor the password reaches the log.
//!
//! The choice and the reading of the directory's answer are pure and tested here. The two HTTP
//! calls are not tested (they need a directory); `tools/dev/` runs the real one.

use std::time::Duration;

use serde_json::{Value, json};

use crate::launch::MAX_LEN;

/// How long each call to the directory may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The most of an answer's body that is read. The directory's answers are a few hundred bytes; the
/// client's default is 10 MB, which is far more than a witness sign-in needs.
const MAX_ANSWER: u64 = 16 * 1024;

/// The most of an error's text that is shown, in characters.
const MAX_ERROR: usize = 200;

/// Where the witness token comes from, decided before any network call.
pub enum Source {
    /// `VOX_WITNESS_TOKEN`: used as it is.
    Token(String),
    /// `--witness-login` and `VOX_WITNESS_PASSWORD`: sign in to the directory first.
    Login { name: String, password: String },
    /// `--witness` with no directory and no token: a guest, as local play is (witness.md section 5).
    Guest,
}

/// The witness token the directory gave, with the name it signs in as.
pub struct Witness {
    pub token: String,
    pub expires: u64,
    pub name: String,
}

/// A witness token: the `w1.` prefix, then the characters a token is made of, within the size cap.
fn token_ok(token: &str) -> bool {
    token.starts_with("w1.") && token.len() <= MAX_LEN && token.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'))
}

/// Chooses the source of the witness token. `VOX_WITNESS_TOKEN` (if set and not empty) wins; else
/// `--witness-login` with `VOX_WITNESS_PASSWORD`; else, with a `--directory`, that is an error; else
/// (local play) a guest. The error text never carries a token or a password.
pub fn choose(env_token: Option<&str>, login: Option<&str>, env_password: Option<&str>, directory_given: bool) -> Result<Source, String> {
    if let Some(token) = env_token.map(str::trim).filter(|t| !t.is_empty()) {
        if !token_ok(token) {
            return Err("VOX_WITNESS_TOKEN is not a witness token (it starts with w1.)".into());
        }
        return Ok(Source::Token(token.to_string()));
    }
    match login.map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => match env_password.filter(|p| !p.is_empty()) {
            Some(password) => Ok(Source::Login { name: name.to_string(), password: password.to_string() }),
            None => Err("--witness-login needs VOX_WITNESS_PASSWORD in the environment (never on the command line)".into()),
        },
        None if directory_given => Err("--witness needs VOX_WITNESS_TOKEN, or --witness-login <name> with VOX_WITNESS_PASSWORD".into()),
        None => Ok(Source::Guest),
    }
}

/// The directory's address without a trailing `/`. It must be `https://`; plain `http://` is
/// allowed only for `127.0.0.1` and `localhost` (a local run). A userinfo part (`user@host`) is
/// refused, so the address cannot name a host other than the one it reads as.
pub fn directory_base(directory: &str) -> Result<String, String> {
    let base = directory.trim().trim_end_matches('/');
    let (plain, rest) = if let Some(rest) = base.strip_prefix("https://") {
        (false, rest)
    } else if let Some(rest) = base.strip_prefix("http://") {
        (true, rest)
    } else {
        return Err("the directory address must start with https://".into());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') || base.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("the directory address is not one this client can use".into());
    }
    if plain && !is_loopback(authority) {
        return Err("the directory must be https:// (plain http is only for 127.0.0.1 or localhost)".into());
    }
    Ok(base.to_string())
}

/// Whether `authority` (`host` or `host:port`) is this machine's loopback by name or address.
fn is_loopback(authority: &str) -> bool {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => authority,
    };
    host == "127.0.0.1" || host == "localhost"
}

/// The witness token in the directory's answer to `POST /api/witness/token`, which is
/// `{token, expires, name}`. Each field must be there and well formed; a missing or wrong one is an
/// error, and the error names the field, never its value.
pub fn parse_answer(json: &Value) -> Result<Witness, String> {
    let token = json["token"].as_str().map(str::trim).filter(|t| token_ok(t)).ok_or("the directory's answer had no witness token")?;
    let expires = json["expires"].as_u64().filter(|e| *e > 0).ok_or("the directory's answer had no expiry time")?;
    let name = json["name"].as_str().map(str::trim).filter(|n| !n.is_empty() && !n.chars().any(char::is_control)).ok_or("the directory's answer had no name")?;
    Ok(Witness { token: token.to_string(), expires, name: name.to_string() })
}

/// Error text as the terminal shows it: control characters (an escape, a newline) are stripped, so
/// the directory's words cannot write over the log, and it stops at `MAX_ERROR` characters.
fn clean_text(s: &str) -> String {
    let clean: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
    let mut out: String = clean.iter().take(MAX_ERROR).collect();
    if clean.len() > MAX_ERROR {
        out.push_str("...");
    }
    out
}

/// The directory's JSON answer, read at most `MAX_ANSWER` bytes. A body that is too big, or is not
/// JSON, reads as nothing (the callers then report the status).
fn read_json(body: &mut ureq::Body) -> Value {
    body.with_config().limit(MAX_ANSWER).read_to_string().ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// Ends the directory session that the sign-in opened (`POST /api/signout`, which deletes the
/// session row). Best effort: the witness token is all the witness needs, and a failed call changes
/// nothing it does, so its result is not looked at.
fn sign_out(agent: &ureq::Agent, base: &str, cookie: &str) {
    let _ = agent.post(&endpoint(base, "/api/signout")).header("Cookie", format!("vox_session={cookie}")).send_empty();
}

/// The value of the `vox_session` cookie in the directory's `Set-Cookie` lines (`vox_session=<hex>;
/// Path=/; ...`). Other cookies are skipped, and a value that is not letters and digits is refused.
pub fn session_cookie<'a>(set_cookies: impl IntoIterator<Item = &'a str>) -> Option<String> {
    set_cookies.into_iter().find_map(|line| {
        let value = line.split(';').next()?.trim().strip_prefix("vox_session=")?;
        (!value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| value.to_string())
    })
}

/// Signs in as `name` and asks for the witness token. Two calls: `POST /api/signin` (its session
/// cookie is kept for the second call), then `POST /api/witness/token`; then the session is signed
/// out (`POST /api/signout`, best effort). No redirect is followed.
/// The errors are the directory's own messages or a plain reason; neither carries the password or
/// a token.
pub fn fetch(base: &str, name: &str, password: &str) -> Result<Witness, String> {
    parse_answer(&with_session(base, name, password, "/api/witness/token")?)
}

/// The address of one of the directory's calls: the checked `base` and the call's path. The password
/// and the tokens go only to addresses made here, from the directory the caller gave.
fn endpoint(base: &str, path: &str) -> String {
    format!("{base}{path}")
}

/// Signs in as `name`, then `POST`s `{}` to `path` with the session and gives the JSON answer; the
/// session is signed out as soon as the call is over, whatever it said.
fn with_session(base: &str, name: &str, password: &str, path: &str) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let signin_body = json!({ "name": name, "password": password }).to_string();
    let mut signin = agent
        .post(&endpoint(base, "/api/signin"))
        .header("Content-Type", "application/json")
        .send(signin_body)
        .map_err(|e| format!("couldn't reach the directory ({e})"))?;
    let status = signin.status().as_u16();
    if !(200..300).contains(&status) {
        let answer = read_json(signin.body_mut());
        return Err(crate::steam::failure_text(status, &answer));
    }
    let cookie = {
        let lines: Vec<&str> = signin.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).collect();
        session_cookie(lines)
    }
    .ok_or("the directory did not give a session")?;
    let token_call = agent
        .post(&endpoint(base, path))
        .header("Content-Type", "application/json")
        .header("Cookie", format!("vox_session={cookie}"))
        .send(String::from("{}"));
    // the session is closed as soon as the token call is over, whatever it said
    sign_out(&agent, base, &cookie);
    let mut token = token_call.map_err(|e| format!("couldn't reach the directory ({e})"))?;
    let status = token.status().as_u16();
    let answer = read_json(token.body_mut());
    if !(200..300).contains(&status) {
        return Err(crate::steam::failure_text(status, &answer));
    }
    Ok(answer)
}

/// The player's launch token and name in the directory's answer to `POST /api/token`: the token
/// must be a readable `v1.` token (`steam::token_from_answer`), and the name a plain one.
pub fn parse_player_answer(json: &Value) -> Result<(String, String), String> {
    let token = crate::steam::token_from_answer(json)?;
    let name = json["name"].as_str().map(str::trim).filter(|n| !n.is_empty() && !n.chars().any(char::is_control)).ok_or("the directory's answer had no name")?;
    Ok((token, name.to_string()))
}

/// Signs in as the player `name` and asks for the launch token: `POST /api/signin`, then
/// `POST /api/token` (the session is signed out after). The errors carry neither the password nor
/// the token.
pub fn fetch_player(base: &str, name: &str, password: &str) -> Result<(String, String), String> {
    parse_player_answer(&with_session(base, name, password, "/api/token")?)
}

/// What player mode signs in with: the player's token and name from the directory. The password
/// comes from `VOX_PLAY_PASSWORD`, never the command line; without it this is an error.
pub fn start_player(login: &str, env_password: Option<&str>, directory: &str) -> Result<(String, String), String> {
    let name = login.trim();
    if name.is_empty() {
        return Err("--play-login needs a name".into());
    }
    let Some(password) = env_password.filter(|p| !p.is_empty()) else {
        return Err("--play-login needs VOX_PLAY_PASSWORD in the environment (never on the command line)".into());
    };
    let base = directory_base(directory)?;
    let (token, signed_in) = fetch_player(&base, name, password).map_err(|e| clean_text(&e))?;
    // the name stays out of the log (a support bundle may carry it); the token never goes in
    vox_world::note!("[witness] signed in as a player for a script run");
    Ok((token, signed_in))
}

/// What witness mode signs in with for this start. `Ok(Some((token, name)))` gives the token and,
/// when the directory gave one, the name; `Ok(None)` is a guest; `Err` is a reason to stop (exit 2).
pub fn start(env_token: Option<&str>, login: Option<&str>, env_password: Option<&str>, directory_given: bool, directory: &str) -> Result<Option<(String, Option<String>)>, String> {
    match choose(env_token, login, env_password, directory_given)? {
        Source::Guest => Ok(None),
        Source::Token(token) => Ok(Some((token, None))),
        Source::Login { name, password } => {
            let base = directory_base(directory)?;
            let w = fetch(&base, &name, &password).map_err(|e| clean_text(&e))?;
            // the name stays out of the log (a support bundle may carry it); the token never goes in
            vox_world::note!("[witness] signed in for a witness token, good until {}", w.expires);
            Ok(Some((w.token, Some(w.name))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "w1.abc-_.def~ghi";

    #[test]
    fn witness_login_env_token_wins_over_a_login() {
        match choose(Some(GOOD), Some("Sam"), Some("pw"), true) {
            Ok(Source::Token(t)) => assert_eq!(t, GOOD),
            _ => panic!("the env token should win"),
        }
        // and it needs no password and no directory
        assert!(matches!(choose(Some(GOOD), None, None, false), Ok(Source::Token(_))));
    }

    #[test]
    fn witness_login_an_empty_env_token_is_unset() {
        assert!(matches!(choose(Some("  "), Some("Sam"), Some("pw"), true), Ok(Source::Login { .. })));
        assert!(matches!(choose(Some(""), None, None, false), Ok(Source::Guest)));
    }

    #[test]
    fn witness_login_an_env_token_must_be_a_witness_token() {
        // a player's token is refused, and the error does not carry it
        let player = "v1.abc.def";
        match choose(Some(player), None, None, false) {
            Err(e) => assert!(!e.contains(player) && e.contains("w1.")),
            _ => panic!("a v1 token is not a witness token"),
        }
        assert!(choose(Some("w1.a b"), None, None, false).is_err());
        assert!(choose(Some("w1.a/b"), None, None, false).is_err());
    }

    #[test]
    fn witness_login_needs_the_password_from_the_environment() {
        match choose(None, Some("Sam"), None, true) {
            Err(e) => assert!(e.contains("VOX_WITNESS_PASSWORD")),
            _ => panic!("a login with no password is an error"),
        }
        // an empty password is no password
        assert!(choose(None, Some("Sam"), Some(""), true).is_err());
        match choose(None, Some("Sam"), Some("pw"), true) {
            Ok(Source::Login { name, password }) => {
                assert_eq!(name, "Sam");
                assert_eq!(password, "pw");
            }
            _ => panic!("a name and a password are a login"),
        }
        // the name is trimmed; a blank name is no name
        assert!(matches!(choose(None, Some("  Sam "), Some("pw"), true), Ok(Source::Login { name, .. }) if name == "Sam"));
        assert!(choose(None, Some("  "), Some("pw"), true).is_err());
    }

    #[test]
    fn witness_login_neither_source_is_an_error_when_a_directory_is_named() {
        assert!(choose(None, None, None, true).is_err());
        // a password alone is not a login
        assert!(choose(None, None, Some("pw"), true).is_err());
    }

    #[test]
    fn witness_login_neither_source_without_a_directory_is_a_guest() {
        // local play (witness.md section 5): no directory, no accounts, a guest named by --name
        assert!(matches!(choose(None, None, None, false), Ok(Source::Guest)));
        assert!(matches!(choose(None, None, Some("pw"), false), Ok(Source::Guest)));
    }

    #[test]
    fn witness_login_the_directory_must_be_https_except_loopback() {
        for ok in ["https://vox.fail", "https://vox.fail/", "http://127.0.0.1:7700", "http://localhost", "http://localhost:7700/", "https://127.0.0.1:7700"] {
            assert!(directory_base(ok).is_ok(), "{ok} should be allowed");
        }
        assert_eq!(directory_base("https://vox.fail/").as_deref(), Ok("https://vox.fail"));
        for bad in [
            "http://vox.fail",
            "http://127.0.0.1.evil.example",
            "http://localhost.evil.example",
            "http://localhost@evil.example",
            "https://user@vox.fail",
            "https://",
            "http://",
            "ftp://vox.fail",
            "vox.fail",
            "",
            "https://vox.fail/x y",
        ] {
            assert!(directory_base(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn witness_login_a_good_answer_gives_the_token_name_and_expiry() {
        let answer = json!({ "token": GOOD, "expires": 1_800_000_000u64, "name": " Sam " });
        let w = parse_answer(&answer).unwrap_or_else(|e| panic!("a good answer: {e:?}"));
        assert_eq!(w.token, GOOD);
        assert_eq!(w.expires, 1_800_000_000);
        assert_eq!(w.name, "Sam");
        // fields the answer does not need are ignored
        let extra = json!({ "token": GOOD, "expires": 5, "name": "Sam", "other": 1 });
        assert!(parse_answer(&extra).is_ok());
    }

    #[test]
    fn witness_login_an_answer_missing_a_field_is_refused() {
        assert!(parse_answer(&json!({ "expires": 5, "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 5 })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 5, "name": "" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 5, "name": "  " })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 5, "name": "Sa\u{7}m" })).is_err());
        assert!(parse_answer(&json!({})).is_err());
        assert!(parse_answer(&Value::Null).is_err());
    }

    #[test]
    fn witness_login_an_answer_with_a_wrong_expiry_is_refused() {
        assert!(parse_answer(&json!({ "token": GOOD, "expires": "1800000000", "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": -1, "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 0, "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": GOOD, "expires": 1.5, "name": "Sam" })).is_err());
    }

    #[test]
    fn witness_login_an_answer_with_the_wrong_prefix_is_refused() {
        // a player's token, and the witness-ticket prefix, are not witness tokens
        for wrong in ["v1.abc.def", "wt1.abc.def", "W1.abc.def", "w1abc.def", " ", ""] {
            let answer = json!({ "token": wrong, "expires": 5, "name": "Sam" });
            assert!(parse_answer(&answer).is_err(), "{wrong:?} should be refused");
        }
        // and a token with characters a header or a log line should not carry
        assert!(parse_answer(&json!({ "token": "w1.a b", "expires": 5, "name": "Sam" })).is_err());
        assert!(parse_answer(&json!({ "token": "w1.a\nb", "expires": 5, "name": "Sam" })).is_err());
    }

    #[test]
    fn witness_login_error_text_is_cleaned_and_capped() {
        // an escape and a newline from the directory's words are stripped, so they cannot write over the log
        assert_eq!(clean_text("no\u{1b}[31m way\nnow"), "no[31m waynow");
        let long = "y".repeat(500);
        let shown = clean_text(&long);
        assert_eq!(shown, format!("{}...", "y".repeat(MAX_ERROR)), "a long error stops at the cap");
        assert_eq!(clean_text("short"), "short");
    }

    #[test]
    fn witness_login_session_cookie_is_read_from_set_cookie() {
        let lines = [
            "other=1; Path=/",
            "vox_session=0a1B2c; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000; Secure",
        ];
        assert_eq!(session_cookie(lines).as_deref(), Some("0a1B2c"));
        assert_eq!(session_cookie(["vox_session=abc; Path=/"]).as_deref(), Some("abc"));
    }

    #[test]
    fn witness_login_a_missing_or_odd_session_cookie_is_refused() {
        assert_eq!(session_cookie(Vec::<&str>::new()), None);
        assert_eq!(session_cookie(["other=1; Path=/"]), None);
        assert_eq!(session_cookie(["vox_session=; Path=/"]), None);
        assert_eq!(session_cookie(["vox_session=a b; Path=/"]), None);
        assert_eq!(session_cookie(["vox_session=a%20b; Path=/"]), None);
    }

    #[test]
    fn witness_login_player_mode_needs_the_password_from_the_environment() {
        let err = start_player("Sam", None, "https://vox.fail").unwrap_err();
        assert!(err.contains("VOX_PLAY_PASSWORD"), "{err}");
        assert!(start_player("Sam", Some(""), "https://vox.fail").is_err(), "an empty password is none");
        assert!(start_player("  ", Some("pw"), "https://vox.fail").unwrap_err().contains("needs a name"));
    }

    #[test]
    fn witness_login_every_call_goes_to_the_directory_given() {
        let base = directory_base("http://127.0.0.1:7700/").unwrap();
        assert_eq!(endpoint(&base, "/api/signin"), "http://127.0.0.1:7700/api/signin");
        assert_eq!(endpoint(&base, "/api/token"), "http://127.0.0.1:7700/api/token");
        assert_eq!(endpoint(&base, "/api/signout"), "http://127.0.0.1:7700/api/signout");
    }

    #[test]
    fn witness_login_player_mode_refuses_a_plain_http_directory_before_any_call() {
        assert!(start_player("Sam", Some("pw"), "http://example.com").is_err());
    }

    #[test]
    fn witness_login_a_witness_token_is_not_a_player_token() {
        // the player's answer must hold a v1. token: a witness token is refused, and the error does not carry it
        let err = parse_player_answer(&json!({ "token": GOOD, "expires": 5, "name": "Sam" })).unwrap_err();
        assert!(!err.contains(GOOD), "{err}");
        assert!(parse_player_answer(&json!({ "expires": 5, "name": "Sam" })).is_err());
    }
}
