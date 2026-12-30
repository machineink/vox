//! vox-directory: where people sign in, make their character and go into a world.
//!
//! - Accounts: signed in with Steam or Discord ([`social`]), or a name and a password
//!   (Argon2id). A web session is a random cookie; the database keeps only its SHA-256.
//! - What players hold and do ([`game`]): authority (the currency every world shares, earned by
//!   playing and spent on feats), world currencies, the ledger, the inventory, plots, portals
//!   and raids; and the reports world servers send.
//! - Friends, groups and raid parties ([`people`]).
//! - Characters: one per account for now: which model, and what they wear (a hat, something
//!   on the face, something in the hand), from `data/characters.json` and
//!   `data/wardrobe.json`.
//! - Sign-in tokens: `POST /api/token` signs who you are and what you look like with the
//!   directory's Ed25519 key ([`vox_core::auth`]). World servers started with the
//!   directory's public key (`vox-server --directory-key`) let you in with it, with no call
//!   back here.
//! - The desktop launcher's sign-in (`launcher`): a browser signs it in once, and it keeps a
//!   device credential it trades for a launch token before each start. Devices are listed and
//!   revoked under `/api/launcher/devices` and `/api/launcher/revoke`. A launcher with no browser
//!   on its screen (SteamOS's Game Mode) signs in with a code allowed on a phone (`pairing`,
//!   `/api/launcher/pair*` and the `/pair` page).
//! - Content packs ([`packs`]): uploads checked by the pack rules, review by moderators, the gate
//!   on which worlds may require which, and the packs in the travel answer and the world list.
//! - Signing in from the game ([`tickets`]): `POST /api/steam/ticket` checks a Steam ticket with
//!   Steam's Web API and answers a token like `POST /api/token`.
//! - The web pages (`web/`): sign in or up, make your character, play in the browser (the
//!   WebAssembly client in `web/pkg`) or download the desktop client. The game's assets and
//!   data are served from here too, so the browser client can load them.
//!
//! The API speaks JSON. Writes need `Content-Type: application/json`, which a form on another
//! site can't send without asking first, and the session cookie is `SameSite=Lax`.

// No unwrap and no bare prints outside tests: errors are handled, and logs go through tracing (G2).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::print_stdout, clippy::print_stderr))]

mod alpha;
pub mod gate;
mod site;
mod entitlements;
mod listings;
mod releases;
mod sessions;
mod invites;
mod reviews;
mod identities;
pub mod passkeys;
pub mod email;
pub mod names;
pub mod workspaces;
pub mod cimd;
mod util;
mod state;
mod routes;
#[allow(unused_imports)]
pub use util::*;
#[allow(unused_imports)]
pub use state::*;
#[allow(unused_imports)]
pub use routes::*;

use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::SaltString,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, RawQuery, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower_http::services::{ServeDir, ServeFile};
use vox_core::auth::{self, Character, Claims, SigningKey};

pub mod game;
mod editors;
mod quests;
pub mod people;
mod rename;
mod launcher;
mod pairing;
mod presence;
pub mod oauth;
mod urn;
pub use oauth::{OAuthClient, OAuthKey};
pub mod packs;
mod rescale;
mod outfits;
mod retired;
mod bag;
pub mod reports;
mod support;
mod structures;
mod witness;
pub mod social;
pub mod tickets;
pub use social::{Discord, Sites, Social, name_from};
pub use tickets::{SteamTickets, SteamWebApi, TicketError, TicketVerifier, Verdict, Verified};
pub use reports::Reports;

const COOKIE: &str = "vox_session";
/// How long a web session lasts, s.
const SESSION: u64 = 30 * 24 * 3600;
/// Sign-in and sign-up attempts allowed per address (and per name) in `WINDOW`.
const ATTEMPTS: u32 = 10;
const WINDOW: Duration = Duration::from_secs(300);
/// Password hashes worked out at once.
const HASHING_AT_ONCE: usize = 4;
/// Addresses and names whose sign-in tries are counted at once.
const MAX_TRACKED: usize = 100_000;

/// A world people can go to.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct WorldInfo {
    /// what its server calls it (`vox-server --name void`): how its reports are matched up
    pub id: String,
    pub name: String,
    /// its WebSocket address (`ws://host:7780/ws`; `:7780` = this host, that port)
    pub url: String,
    #[serde(default)]
    pub about: String,
}

pub struct Config {
    /// SQLite file; `:memory:` keeps nothing
    pub db: PathBuf,
    /// signs the tokens; world servers check them with its public half
    pub key: SigningKey,
    /// the web pages (index.html, create.html, play.html, pkg/ for the browser client)
    pub web: PathBuf,
    /// the game's assets (models, portraits, shaders, block tiles) and data (blocks, levels)
    pub assets: PathBuf,
    pub data: PathBuf,
    pub worlds: Vec<WorldInfo>,
    /// mark the session cookie Secure (serve over HTTPS)
    pub secure_cookies: bool,
    /// where the desktop client can be downloaded (shown on the play page), if anywhere
    pub downloads: Vec<(String, String)>,
    /// behind Cloudflare (or another proxy): a visitor's address is in `CF-Connecting-IP`, or
    /// the last one in `X-Forwarded-For`, not the connection's
    pub behind_proxy: bool,
    /// signing in with Steam and Discord
    pub social: Social,
    /// what world servers show to report to the directory and fetch their rules (plots,
    /// portals); None: no reports
    pub world_secret: Option<String>,
    /// least time between one world's reports, s (60 in production; 0 in tests)
    pub report_every: u64,
    /// the host that makes instances of dungeons (`http://127.0.0.1:7790`, a `vox-host
    /// --instances`), asked with the world secret; None: no dungeons
    pub instance_host: Option<String>,
    /// big maps of tiles (`--atlas earth=40x30`): their tiles (`atlas-earth-<i>-<j>`) are worlds
    /// of this directory too, without each being listed
    pub atlases: Vec<(String, [i32; 2])>,
    /// where reports from the site's Report / Suggest form go (GitHub issues); None: the form
    /// is answered 503 and points people at GitHub themselves
    pub reports: Option<Reports>,
    /// the release tag this deployment runs (`--release v0.3.0`), shown by `GET /api/version`;
    /// None: not known
    pub release: Option<String>,
}

impl WorldInfo {
    /// A world from `id=Name=address` or `Name=address` (its id then its name in lower case,
    /// without "the", spaces as dashes: "The Void" is `void`).
    pub fn parse(spec: &str) -> Option<WorldInfo> {
        let parts: Vec<&str> = spec.splitn(3, '=').map(str::trim).collect();
        let (id, name, url) = match parts[..] {
            [id, name, url] => (id.to_string(), name, url),
            [name, url] => (world_id(name), name, url),
            _ => return None,
        };
        (!id.is_empty() && !name.is_empty() && !url.is_empty()).then(|| WorldInfo { id, name: name.into(), url: url.into(), about: String::new() })
    }
}

/// "The Void" → `void`, "Ember Isles" → `ember-isles`.
pub fn world_id(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let lower = lower.strip_prefix("the ").unwrap_or(&lower);
    lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}

/// Who you can be and what you can wear.
#[derive(Clone, Default)]
struct Catalogue {
    characters: Vec<Value>,
    wardrobe: Vec<Value>,
    /// body shape by model file name (data/body_fit.json); an empty object when the file is missing
    body_fit: Value,
    /// models by path
    models: Vec<String>,
    /// wardrobe item id → slot
    slots: HashMap<String, String>,
}

impl Catalogue {
    fn load(data: &std::path::Path) -> Catalogue {
        let read = |f: &str, k: &str| -> Vec<Value> {
            std::fs::read_to_string(data.join(f))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get(k).and_then(|a| a.as_array()).cloned())
                .unwrap_or_default()
        };
        let characters = read("characters.json", "characters");
        let wardrobe = read("wardrobe.json", "items");
        let body_fit = std::fs::read_to_string(data.join("body_fit.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let models = characters.iter().filter_map(|c| c.get("model")?.as_str().map(String::from)).collect();
        let slots = wardrobe
            .iter()
            .filter_map(|i| Some((i.get("id")?.as_str()?.to_string(), i.get("slot")?.as_str()?.to_string())))
            .collect();
        Catalogue { characters, wardrobe, body_fit, models, slots }
    }

    /// A character as asked for, if it's one you can be (ADR 0022). A bare id is one of the game's
    /// own; `pack:item@hash` is a pack's, and `pack_item` says what the directory knows of it:
    /// `(pack id, item, pack hash, "wardrobe" | "character")` gives its slot if the pack with that
    /// hash is approved and holds the item, else `None`. One item per slot, six slots.
    fn check(&self, c: &Character, pack_item: &dyn Fn(&str, &str, &str, &str) -> Option<String>) -> Result<Character, String> {
        use vox_dist::look::{WEAR_MAX, WornId};
        let model_ok = self.models.contains(&c.model)
            || matches!(WornId::parse(&c.model), Some(WornId::Pack { pack, item, hash }) if pack_item(pack, item, hash, "character").is_some());
        if !model_ok {
            return Err("pick one of the characters".into());
        }
        if c.wear.len() > WEAR_MAX {
            return Err(format!("you can wear at most {WEAR_MAX} things, one in each place"));
        }
        let mut wear: Vec<String> = Vec::new();
        let mut used = Vec::new();
        for w in &c.wear {
            let slot = match WornId::parse(w) {
                Some(WornId::Builtin(id)) => self.slots.get(id).cloned(),
                Some(WornId::Pack { pack, item, hash }) => pack_item(pack, item, hash, "wardrobe"),
                None => None,
            }
            .ok_or_else(|| "one of the things you picked isn't available".to_string())?;
            if used.contains(&slot) {
                return Err(format!("one {slot} at a time"));
            }
            used.push(slot);
            wear.push(w.clone());
        }
        Ok(Character { model: c.model.clone(), wear })
    }
}

impl Directory {
    /// How many dungeon copies a party may open in an hour, 1 to 1000 (`--instances-per-hour`).
    /// Unset it is `game::INSTANCES_PER_HOUR`; a test rig raises it so one party can open many.
    pub fn set_instances_per_hour(&self, n: i64) {
        self.0.instances_per_hour.store(n.clamp(1, 1000), std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether an account with no party gets a one-member party when it enters a dungeon
    /// (`--solo-dungeons`). Off unless set: dungeons are for raid parties.
    pub fn set_solo_dungeons(&self, on: bool) {
        self.0.solo_dungeons.store(on, std::sync::atomic::Ordering::Relaxed);
    }
}

struct Inner {
    db: Mutex<Connection>,
    key: SigningKey,
    catalogue: Catalogue,
    worlds: Vec<WorldInfo>,
    secure: bool,
    downloads: Vec<(String, String)>,
    behind_proxy: bool,
    social: Social,
    http: reqwest::Client,
    world_secret: Option<String>,
    report_every: u64,
    instance_host: Option<String>,
    atlases: Vec<(String, [i32; 2])>,
    reports: Option<Reports>,
    /// the signed publisher list, as the file was given (checked by `load_publishers`); set once
    /// at start, read by `GET /api/signed-packs/publishers`
    publishers: std::sync::OnceLock<Vec<u8>>,
    /// the release tag this deployment runs, shown by `GET /api/version`
    release: Option<String>,
    /// how mail goes out (`set_mailer`); unset: the email routes answer 503
    mailer: std::sync::OnceLock<Arc<dyn email::Mailer>>,
    /// the least age to make an account, by country (`data/consent_ages.json`, B6)
    ages: gate::Ages,
    /// the OAuth authorization server's settings (`set_oauth`); unset: its routes answer 404
    oauth: std::sync::OnceLock<oauth::OAuth>,
    /// passkeys' relying party and ceremonies (`set_passkeys`); unset: their routes answer 404
    passkeys: std::sync::OnceLock<passkeys::Passkeys>,
    /// copies of dungeons a party may open in an hour (`set_instances_per_hour`); a test rig raises it
    instances_per_hour: std::sync::atomic::AtomicI64,
    /// a lone account entering a dungeon gets a party of one (`set_solo_dungeons`); off by default
    solo_dungeons: std::sync::atomic::AtomicBool,
    /// the tiles the operators let witnesses into (`--witness-tile`), set at start (`witness.rs`)
    witness_tiles: Mutex<Vec<String>>,
    /// each account's last world from the worlds' reports, for friends to see (`presence.rs`)
    presence: Mutex<HashMap<u64, presence::Seen>>,
    /// where content packs are kept (`set_packs_dir`); unset: the pack routes answer 503
    packs_dir: std::sync::OnceLock<PathBuf>,
    /// held while a pack is unpacked, since `unpack` wants its folder to itself
    packs_busy: tokio::sync::Mutex<()>,
    /// reports sent lately, by who sent them (see `reports::Limiter`)
    sent: Mutex<reports::Limiter>,
    /// support bundles sent lately, by who sent them (see `support::admit`)
    support_sent: Mutex<reports::Limiter>,
    /// one-time grants for a person's own bundle (see `support::grant`), by grant
    support_grants: Mutex<std::collections::HashMap<String, support::Grant>>,
    tries: Mutex<HashMap<String, (u32, Instant)>>,
    /// password hashes being worked out at once (each takes about 19 MB and a core)
    hashing: tokio::sync::Semaphore,
    /// a password hash checked when a name doesn't exist, so failing takes as long either way
    dummy: String,
}

#[derive(Clone)]
pub struct Directory(Arc<Inner>, Arc<(PathBuf, PathBuf, PathBuf)>);

struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

fn bad(s: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, s.into())
}

type Res<T> = Result<T, ApiError>;
