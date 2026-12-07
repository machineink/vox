//! Signing in from the desktop client with a Steam ticket (bead `vox-9re`).
//!
//! Steam issues a ticket for the `vox-directory` identity (`GetAuthTicketForWebApi`). The client
//! sends it to the directory as lower-case hex (`POST /api/steam/ticket`, docs/vox/README.md) and
//! gets the same launch token the site gives. A ticket works once, so every start asks Steam for
//! a fresh one. Neither the ticket nor the token is logged or put in an error message.
//!
//! The Steam SDK (the `steamworks` crate) is behind the `steam` cargo feature, off by default:
//! only the Steam build enables it (deploy/steam/README.md). Without it, signing in says so
//! plainly. Everything else here is plain Rust, tested with fakes and no Steam.
//!
//! Rich presence (bead L6a): while a player is in a world, their Steam friends get "In Vox: <world>"
//! as the `status` rich presence key. Steam shows that text in a friend's game info; the line in the
//! friends list itself is `steam_display`, which this client does not set. The mapping from the
//! world's name is plain Rust; the Steam calls are behind the `steam` feature. Presence is off unless
//! the player turns it on: `VOX_STEAM_PRESENCE=on` (`presence_asked`). Nothing sets it yet: the
//! launcher's presence switch (friends, in the directory) does not reach this variable. `start_presence` and
//! `add_presence` do the Steam calls only when it is on.

use std::time::Duration;

use serde_json::{Value, json};
use vox_core::auth;

/// The identity the directory checks tickets for. It must match `IDENTITY` in
/// `bins/vox-directory/src/tickets.rs`, and the ticket is asked for under this same name.
pub const IDENTITY: &str = "vox-directory";

/// Where a Steam ticket comes from. The real one asks the Steam client; tests use a fake.
pub trait TicketSource {
    /// A fresh Web API ticket for `identity`, as the bytes Steam gave.
    fn web_api_ticket(&self, identity: &str) -> Result<Vec<u8>, String>;
}

/// Lower-case hex of `bytes`, the form the directory takes.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The URL and JSON body of the exchange: `POST {directory}/api/steam/ticket` with `{"ticket": hex}`.
pub fn exchange_request(directory_base: &str, ticket_hex: &str) -> (String, Value) {
    (format!("{}/api/steam/ticket", directory_base.trim_end_matches('/')), json!({ "ticket": ticket_hex }))
}

/// The launch token in the directory's answer. The answer is the same JSON as `POST /api/token`
/// (`token`, `expires`, `name`, `character`, `worlds`); the token must be a readable `v1.` token.
pub fn token_from_answer(json: &Value) -> Result<String, String> {
    let token = json["token"]
        .as_str()
        .map(str::trim)
        .filter(|t| t.starts_with("v1."))
        .ok_or("the directory's answer had no sign-in token")?;
    if auth::peek(token).is_none() {
        return Err("the directory's sign-in token couldn't be read".into());
    }
    Ok(token.to_string())
}

/// What a failed answer says, readable: the directory's own message (`{"error": ...}`), else the
/// status. The body is never printed: a ticket is in the request, and the answer may echo it.
pub fn failure_text(status: u16, body: &Value) -> String {
    match body["error"].as_str().map(str::trim).filter(|e| !e.is_empty()) {
        Some(e) => e.to_string(),
        None => format!("the directory answered HTTP {status}"),
    }
}

/// Asks for a fresh ticket and exchanges it for a launch token. `post(url, body)` makes the call
/// and gives the JSON of a success, or the readable reason for a failure (see [`post_json`]).
pub fn sign_in(
    source: &dyn TicketSource,
    directory_base: &str,
    post: &dyn Fn(&str, &Value) -> Result<Value, String>,
) -> Result<String, String> {
    let bytes = source.web_api_ticket(IDENTITY)?;
    if bytes.is_empty() {
        return Err("Steam gave an empty ticket: try again".into());
    }
    let (url, body) = exchange_request(directory_base, &hex(&bytes));
    let answer = post(&url, &body)?;
    token_from_answer(&answer)
}

/// `POST`s `body` as JSON and reads the answer. A success gives its JSON; any other status gives
/// the directory's message (see [`failure_text`]). A transport error names no body.
pub fn post_json(url: &str, body: &Value) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let text = body.to_string();
    let mut r = agent
        .post(url)
        .header("Content-Type", "application/json")
        .send(text)
        .map_err(|e| format!("couldn't reach the directory ({e})"))?;
    let status = r.status().as_u16();
    let answer: Value = r
        .body_mut()
        .read_to_string()
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    if (200..300).contains(&status) { Ok(answer) } else { Err(failure_text(status, &answer)) }
}

/// The Steam sign-in for this start, when asked for: `--steam-sign-in`, or Steam started the game
/// (it sets `SteamAppId`). A failure is logged and gives `None`: the game starts as a guest.
pub fn sign_in_if_asked(args: &[String], directory_base: &str) -> Option<String> {
    let asked = args.iter().any(|a| a == "--steam-sign-in") || std::env::var_os("SteamAppId").is_some_and(|v| !v.is_empty());
    if !asked {
        return None;
    }
    let result = sdk::source().and_then(|source| sign_in(source.as_ref(), directory_base, &post_json));
    match result {
        Ok(token) => Some(token),
        Err(e) => {
            vox_world::note!("Steam sign-in failed, so you start as a guest: {e}");
            None
        }
    }
}

/// The rich presence key the status line is sent under (see the module doc). Steam also takes
/// localisation tokens in `steam_display`; this client sends plain text in `status`, so it needs no
/// partner-site strings.
#[cfg(any(feature = "steam", test))]
pub const STATUS_KEY: &str = "status";

/// The text before the world's name in the status line.
#[cfg(any(feature = "steam", test))]
const STATUS_PREFIX: &str = "In Vox: ";

/// The longest status line sent, in characters. This is our cap, not one checked against Steam's
/// own limit, and it keeps the friends list readable.
#[cfg(any(feature = "steam", test))]
const STATUS_MAX: usize = 64;

/// The status line for a player in `world`: the world's name as the server sends it in `ToClient::Welcome`. `None`
/// when there is no name to show, which clears the status. The name comes over the network, so
/// control characters go (a NUL would also make the Steam call panic) and the length is capped.
#[cfg(any(feature = "steam", test))]
pub fn status_line(world: &str) -> Option<String> {
    let name: String = world.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(format!("{STATUS_PREFIX}{name}").chars().take(STATUS_MAX).collect())
}

/// Whether the status must be sent to Steam: it was never sent, or it is not what was last sent.
/// `sent` is `None` before the first send, else the status that was sent (`None` = cleared).
#[cfg(any(feature = "steam", test))]
pub fn needs_send(sent: &Option<Option<String>>, now: &Option<String>) -> bool {
    sent.as_ref() != Some(now)
}

/// Whether the player has turned Steam presence on: `VOX_STEAM_PRESENCE=on` (any case, spaces
/// allowed). Any other value, or none, is off, so presence is off by default (decision 6).
pub fn presence_asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim().eq_ignore_ascii_case("on"))
}

/// The Steam client for the status, started by `start_presence` before the app is built. Without
/// the `steam` feature there is no Steam to tell, and this holds nothing.
#[cfg(feature = "steam")]
pub struct Presence(Option<steamworks::Client>);

/// Without the `steam` feature there is no Steam to tell.
#[cfg(not(feature = "steam"))]
pub struct Presence;

/// Starts the Steam client for the status when presence is `on` (the design's decision 6: off unless
/// the player turns it on). `main` calls it after the sign-in, which starts Steam and stops it again,
/// and before the app is built: Steam's library sets environment variables when it starts, and no
/// other thread of the app is running yet. A Steam that can't be reached is noted and presence stays off.
#[cfg(feature = "steam")]
pub fn start_presence(on: bool) -> Presence {
    if !on {
        return Presence(None);
    }
    match sdk::status_client() {
        Ok(client) => Presence(Some(client)),
        Err(e) => {
            vox_world::note!("[steam] no status in Steam: {e}");
            Presence(None)
        }
    }
}

/// Without the `steam` feature there is no Steam to tell.
#[cfg(not(feature = "steam"))]
pub fn start_presence(_on: bool) -> Presence {
    Presence
}

/// Adds the status to the client's app. Its one system runs every frame: it runs Steam's callbacks
/// and sends the status when it changes.
#[cfg(feature = "steam")]
pub fn add_presence(app: &mut bevy::prelude::App, presence: Presence) {
    if let Some(client) = presence.0 {
        app.insert_resource(SteamStatus { client, sent: None }).add_systems(bevy::prelude::Update, push_status);
    }
}

/// Without the `steam` feature there is no Steam to tell.
#[cfg(not(feature = "steam"))]
pub fn add_presence(_app: &mut bevy::prelude::App, _presence: Presence) {}

/// The Steam client the status is set through, kept for the whole run (Steam shuts down when it drops).
#[cfg(feature = "steam")]
#[derive(bevy::prelude::Resource)]
struct SteamStatus {
    client: steamworks::Client,
    /// what was last sent: `None` until the first send
    sent: Option<Option<String>>,
}

/// Runs Steam's callbacks, then sends the status when the world or the connection changes, not every
/// frame. Steam queues its callbacks until they are run (steamworks: "once per a frame"), so this runs
/// every frame, not only when the status changes.
#[cfg(feature = "steam")]
fn push_status(mut status: bevy::prelude::ResMut<SteamStatus>, w: bevy::prelude::Res<vox_world::client::WorldClient>) {
    status.client.run_callbacks();
    // a world's name is only ours once its Welcome has come (`you` is set then), and only while the
    // link is up: `ready` is cleared when the link closes, so a lost connection clears the status
    let live = w.ready && w.you.is_some();
    let now = if live { status_line(&w.world) } else { None };
    if !needs_send(&status.sent, &now) {
        return;
    }
    let friends = status.client.friends();
    let ok = match &now {
        Some(line) => friends.set_rich_presence(STATUS_KEY, Some(line)),
        None => {
            friends.clear_rich_presence();
            true
        }
    };
    if !ok {
        vox_world::note!("[steam] Steam refused the status line");
    }
    status.sent = Some(now);
}

#[cfg(feature = "steam")]
mod sdk {
    //! The real ticket source (feature `steam`): the Steam client, through the `steamworks`
    //! crate. The client must be running, and Steam's library must sit beside the program.

    use std::{
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    use super::TicketSource;

    /// The answer, once Steam has given one (or refused): the ticket's bytes, or why not.
    type Slot = Arc<Mutex<Option<Result<Vec<u8>, String>>>>;

    /// How long Steam may take to answer, s, before the sign-in gives up.
    const WAIT: Duration = Duration::from_secs(15);

    struct SteamTicketSource {
        app_id: u32,
    }

    impl TicketSource for SteamTicketSource {
        fn web_api_ticket(&self, identity: &str) -> Result<Vec<u8>, String> {
            // one client per ticket: Steam is asked at each start, and the client shuts down with it
            let client = steamworks::Client::init_app(self.app_id)
                .map_err(|_| "Steam isn't running: start Steam, then start Vox again".to_string())?;
            let got: Slot = Arc::new(Mutex::new(None));
            let sink = Arc::clone(&got);
            // Steam answers in a callback, after a later `run_callbacks`; the handle must stay alive
            let _callback = client.register_callback(move |t: steamworks::TicketForWebApiResponse| {
                // the buffer is fixed-size: only the first `ticket_len` bytes are the ticket
                let bytes = usize::try_from(t.ticket_len).ok().and_then(|n| t.ticket.get(..n)).map(<[u8]>::to_vec);
                let v = match (t.result, bytes) {
                    (Ok(()), Some(b)) if !b.is_empty() => Ok(b),
                    _ => Err("Steam didn't give a ticket: try again".to_string()),
                };
                *sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
            });
            let _ticket = client.user().authentication_session_ticket_for_webapi(identity);
            let started = Instant::now();
            loop {
                client.run_callbacks();
                if let Some(v) = got.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    return v;
                }
                if started.elapsed() > WAIT {
                    return Err("Steam didn't give a ticket in time: try again".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    /// The app's number: `VOX_STEAM_APP_ID`, else Steam's `SteamAppId` (set when Steam starts the
    /// game), else `steam_appid.txt` in the working folder or beside the program (a local run).
    fn app_id() -> Result<u32, String> {
        let text = std::env::var("VOX_STEAM_APP_ID")
            .or_else(|_| std::env::var("SteamAppId"))
            .ok()
            .or_else(|| {
                let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("steam_appid.txt")));
                [std::env::current_dir().ok().map(|d| d.join("steam_appid.txt")), beside]
                    .into_iter()
                    .flatten()
                    .find_map(|p| std::fs::read_to_string(p).ok())
            })
            .unwrap_or_default();
        text.trim()
            .parse::<u32>()
            .map_err(|_| "no Steam app id: set VOX_STEAM_APP_ID, or put steam_appid.txt beside vox-client".to_string())
    }

    pub fn source() -> Result<Box<dyn TicketSource>, String> {
        Ok(Box::new(SteamTicketSource { app_id: app_id()? }))
    }

    /// A Steam client for the rich presence, for the whole run (the same app id as the sign-in).
    pub fn status_client() -> Result<steamworks::Client, String> {
        steamworks::Client::init_app(app_id()?).map_err(|_| "Steam isn't running: start Steam, then start Vox again".to_string())
    }
}

/// Without the `steam` feature there is no Steam to ask: signing in says so.
#[cfg(not(feature = "steam"))]
mod sdk {
    use super::TicketSource;

    pub fn source() -> Result<Box<dyn TicketSource>, String> {
        Err("this build can't sign in with Steam (it was built without the steam feature)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use vox_core::auth::{Character, Claims};

    /// A fake Steam: hands out `bytes` and counts how often it was asked.
    struct Fake {
        bytes: Result<Vec<u8>, String>,
        asked: Cell<u32>,
    }

    impl Fake {
        fn giving(bytes: &[u8]) -> Fake {
            Fake { bytes: Ok(bytes.to_vec()), asked: Cell::new(0) }
        }
    }

    impl TicketSource for Fake {
        fn web_api_ticket(&self, identity: &str) -> Result<Vec<u8>, String> {
            assert_eq!(identity, IDENTITY);
            self.asked.set(self.asked.get() + 1);
            self.bytes.clone()
        }
    }

    fn token() -> String {
        let claims = Claims {
            account: 7,
            name: "Sam".into(),
            character: Character { model: "models/judge.glb".into(), wear: vec![] },
            issued: 0,
            expires: 86_400,
        };
        auth::sign(&claims, &auth::key_from_seed([3; 32]))
    }

    fn answer(token: &str) -> Value {
        json!({ "token": token, "expires": 86_400, "name": "Sam", "character": {}, "worlds": {} })
    }

    #[test]
    fn a_ticket_is_lower_case_hex() {
        assert_eq!(hex(&[0xAB, 0x0f, 0xff, 0x00]), "ab0fff00");
        assert_eq!(hex(&[]), "");
        let big: Vec<u8> = (0..=255).collect();
        let h = hex(&big);
        assert_eq!(h.len(), 512);
        assert!(h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    }

    #[test]
    fn the_exchange_is_posted_to_the_directory() {
        let (url, body) = exchange_request("https://vox.fail/", "dead01");
        assert_eq!(url, "https://vox.fail/api/steam/ticket");
        assert_eq!(body, json!({ "ticket": "dead01" }));
        assert_eq!(exchange_request("http://127.0.0.1:7700", "00").0, "http://127.0.0.1:7700/api/steam/ticket");
    }

    #[test]
    fn a_good_exchange_gives_the_token() {
        let t = token();
        let source = Fake::giving(&[0xde, 0xad, 0xbe, 0xef]);
        let seen = RefCell::new(None);
        let post = |url: &str, body: &Value| {
            *seen.borrow_mut() = Some((url.to_string(), body.clone()));
            Ok(answer(&t))
        };
        assert_eq!(sign_in(&source, "https://vox.fail", &post), Ok(t.clone()));
        let (url, body) = seen.borrow().clone().expect("posted");
        assert_eq!(url, "https://vox.fail/api/steam/ticket");
        assert_eq!(body, json!({ "ticket": "deadbeef" }));
    }

    #[test]
    fn every_start_asks_steam_for_a_fresh_ticket() {
        let t = token();
        let source = Fake::giving(&[1, 2]);
        let post = |_: &str, _: &Value| Ok(answer(&t));
        sign_in(&source, "https://vox.fail", &post).expect("first");
        sign_in(&source, "https://vox.fail", &post).expect("second");
        assert_eq!(source.asked.get(), 2);
    }

    #[test]
    fn the_directory_refusals_surface_as_readable_errors() {
        let source = Fake::giving(&[0xca, 0xfe]);
        for (what, message) in [
            ("401", "Steam didn't accept that ticket"),
            ("409", "that ticket was already used"),
            ("503", "Steam couldn't be asked: try again in a moment"),
            ("400", "make your character first"),
        ] {
            let post = |_: &str, _: &Value| -> Result<Value, String> { Err(message.to_string()) };
            let err = sign_in(&source, "https://vox.fail", &post).expect_err(what);
            assert_eq!(err, message, "{what}");
            assert!(!err.contains("cafe"), "the ticket must not appear: {err}");
        }
    }

    #[test]
    fn failures_without_a_message_name_the_status() {
        assert_eq!(failure_text(500, &Value::Null), "the directory answered HTTP 500");
        assert_eq!(failure_text(401, &json!({ "error": "  " })), "the directory answered HTTP 401");
        assert_eq!(failure_text(401, &json!({ "error": "Steam didn't accept that ticket" })), "Steam didn't accept that ticket");
    }

    #[test]
    fn an_answer_without_a_token_is_an_error() {
        assert!(token_from_answer(&json!({})).is_err());
        assert!(token_from_answer(&json!({ "token": 5 })).is_err());
        assert!(token_from_answer(&json!({ "token": "not-a-token" })).is_err());
        assert!(token_from_answer(&json!({ "token": "v1.!!!.x" })).is_err());
        assert!(token_from_answer(&answer(&token())).is_ok());
    }

    #[test]
    fn a_steam_failure_stops_before_the_directory_is_asked() {
        let source = Fake { bytes: Err("Steam isn't running".into()), asked: Cell::new(0) };
        let post = |_: &str, _: &Value| -> Result<Value, String> { panic!("the directory must not be asked") };
        assert_eq!(sign_in(&source, "https://vox.fail", &post), Err("Steam isn't running".into()));
        let empty = Fake::giving(&[]);
        assert!(sign_in(&empty, "https://vox.fail", &post).is_err());
    }

    /// A one-shot directory on this machine: it answers the next request with `status` and `body`.
    fn serve_once(status: &'static str, body: &'static str) -> String {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else { return };
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            // the request ends with its JSON body, which ends with a brace
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.contains(&b'}') {
                match s.read(&mut buf) {
                    Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(reply.as_bytes());
        });
        format!("http://{addr}")
    }

    #[test]
    fn the_post_reads_the_directorys_answer() {
        let (url, body) = exchange_request(&serve_once("401 Unauthorized", r#"{"error":"Steam didn't accept that ticket"}"#), "c0ffee00");
        assert_eq!(post_json(&url, &body), Err("Steam didn't accept that ticket".into()));

        let (url, body) = exchange_request(&serve_once("503 Service Unavailable", "busy"), "c0ffee00");
        assert_eq!(post_json(&url, &body), Err("the directory answered HTTP 503".into()));

        let (url, body) = exchange_request(&serve_once("200 OK", r#"{"token":"v1.x.y"}"#), "c0ffee00");
        assert_eq!(post_json(&url, &body), Ok(json!({ "token": "v1.x.y" })));
    }

    #[test]
    fn an_unreachable_directory_names_no_ticket() {
        // a port nothing listens on: bind one, then let it go
        let port = std::net::TcpListener::bind("127.0.0.1:0").expect("bind").local_addr().expect("addr").port();
        let (url, body) = exchange_request(&format!("http://127.0.0.1:{port}"), "c0ffee00");
        let err = post_json(&url, &body).expect_err("nothing listens");
        assert!(err.starts_with("couldn't reach the directory"), "{err}");
        assert!(!err.contains("c0ffee00"), "{err}");
    }

    #[test]
    fn presence_is_off_unless_turned_on() {
        assert!(presence_asked(Some("on")));
        assert!(presence_asked(Some(" ON ")));
        assert!(!presence_asked(None));
        assert!(!presence_asked(Some("")));
        assert!(!presence_asked(Some("off")));
        assert!(!presence_asked(Some("1")));
        assert!(!presence_asked(Some("true")));
    }

    #[test]
    fn the_status_line_names_the_world() {
        assert_eq!(status_line("limbo").as_deref(), Some("In Vox: limbo"));
        assert_eq!(status_line("  home  ").as_deref(), Some("In Vox: home"));
        assert_eq!(STATUS_KEY, "status");
    }

    #[test]
    fn no_name_means_no_status() {
        assert_eq!(status_line(""), None);
        assert_eq!(status_line("   "), None);
        assert_eq!(status_line("\0\n\t"), None);
    }

    #[test]
    fn control_characters_never_reach_steam() {
        // a NUL would make the SDK's string call panic, and a line break would split the status
        let line = status_line("li\0mbo\r\nx").expect("named");
        assert_eq!(line, "In Vox: limbox");
        assert!(!line.chars().any(|c| c.is_control()));
    }

    #[test]
    fn a_long_name_is_capped_on_a_character_boundary() {
        let long = "a".repeat(200);
        let line = status_line(&long).expect("named");
        assert_eq!(line.chars().count(), STATUS_MAX);
        assert!(line.starts_with(STATUS_PREFIX));
        // multi-byte names are cut by characters, not bytes
        let accents = "\u{e9}".repeat(200);
        let line = status_line(&accents).expect("named");
        assert_eq!(line.chars().count(), STATUS_MAX);
    }

    #[test]
    fn the_status_is_sent_once_and_again_on_change() {
        let limbo = status_line("limbo");
        // never sent: send (even a clear, the first time)
        assert!(needs_send(&None, &limbo));
        assert!(needs_send(&None, &None));
        // the same as last time: nothing to send
        assert!(!needs_send(&Some(limbo.clone()), &limbo));
        assert!(!needs_send(&Some(None), &None));
        // a new world, or leaving one: send
        assert!(needs_send(&Some(limbo.clone()), &status_line("home")));
        assert!(needs_send(&Some(limbo), &None));
        assert!(needs_send(&Some(None), &status_line("home")));
    }
}
