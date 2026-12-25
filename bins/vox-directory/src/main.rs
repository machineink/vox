//! Run the directory: `vox-directory [--listen 127.0.0.1:7700] [--db directory.db]
//! [--key directory.key] [--web web] [--assets assets] [--data data]
//! [--world "The Void=:7780"]... [--download "Windows=https://…"]... [--secure] [--behind-proxy]
//! [--public-url https://vox.fail] [--steam] [--instances-at http://127.0.0.1:7790]
//! [--release v0.3.0] [--packs-dir packs] [--pack-moderator "Sam Hill"]...`. With
//! `--instances-at`, portals to `dungeon:<name>` lead to raid parties' instances, made by that
//! `vox-host --instances`; `--instances-per-hour <n>` (1 to 1000, default 3) is how many copies a
//! party may open in an hour; `--solo-dungeons` (off by default) gives an account with no party a
//! party of one when it enters a dungeon. `--publishers <file>` serves the signed publisher list at
//! `/api/signed-packs/publishers`, checked with the built-in official key before it starts;
//! `--signed-packs-official-key <hex>` replaces that key (tests and local play).
//! `--support-bundle <out.zip>` writes a support bundle of the crash records beside the database
//! and this command line (secrets removed), and stops without reading or making the key.
//!
//! On vox.fail (see deploy/): `--secure --behind-proxy --public-url https://vox.fail --steam
//! --world "The Void=/w/7780/ws"`.
//!
//! Worlds: `--world "void=The Void=/w/7780/ws"` (the id is what the world's server calls it,
//! `vox-server --name void`; with just `"The Void=…"` it's the name in lower case without
//! "the"). World servers report who's there and fetch plots and portals with
//! `VOX_WORLD_SECRET`, the same on both sides.
//!
//! Operators: `vox-directory --db … admin own-world void "Sam Hill"` makes Sam the Void's
//! owner (who may issue its currency); `admin grant "Sam Hill" 50` gives authority.
//!
//! Content packs: `--packs-dir <path>` is where uploaded packs are kept (default `packs` next to
//! the database; the pack routes answer 503 until it is set, which `main` always does).
//! `--pack-moderator <name>` (repeat it) makes that account a pack moderator at each start; the
//! account must exist, or the flag is reported and skipped. `--witness <name>` (repeat it) makes
//! an account a witness (an unknown name is logged and skipped), and `--witness-tile <id>` (repeat it) lists an atlas tile witnesses may
//! enter; the witnesses are cleared and set again at each start.
//!
//! Site roles (B8): `--site-admin <name>` (repeat it) makes that account a site admin at each start
//! (an unknown name is logged and skipped); admins settle the rest at `/admin`.
//!
//! Verified email (B2): `--mail-webhook <url>` (https, or http on loopback) posts each message as
//! JSON to a service that sends it, with `VOX_MAIL_TOKEN` as its bearer; `--mail-cloudflare
//! <account id>` and `--mail-from <address>` (or `VOX_MAIL_CLOUDFLARE_ACCOUNT` and
//! `VOX_MAIL_FROM`) send through Cloudflare Email Service with `VOX_MAIL_TOKEN` as the API token;
//! `--mail-log` only logs them, codes included, for local play. With none, adding an email answers
//! 503.
//!
//! Passkeys (B3): `--passkey-rp <host>` (or `VOX_PASSKEY_RP`) turns them on, with that host as the
//! relying party id: pages at `https://<host>` may use them, and so may `--public-url` when its host
//! is the id or under it. An id that isn't a host name stops the directory starting. A passkey
//! works only for the id it was made for: pick the id for good (vox.directory once sign-in moves
//! there) before people make any.
//!
//! Signing in with Steam needs only `--steam` (and `--public-url`, where Steam sends people
//! back); with `VOX_STEAM_KEY` (a Steam Web API key) in the environment, new accounts take
//! their Steam name. Discord needs `VOX_DISCORD_CLIENT_ID` and `VOX_DISCORD_CLIENT_SECRET`
//! from a Discord application whose redirect is `<public url>/auth/discord/return`. Secrets
//! come from the environment so they don't show in the process list. The site's Report /
//! Suggest form files GitHub issues with `VOX_GITHUB_TOKEN` (a fine-grained token with Issues:
//! read and write on machineink/vox, or on `VOX_GITHUB_REPO`); without it the form says
//! reports are off.
//!
//! The signing key is made the first time and kept in `--key`; its public half is written
//! next to it (`directory.key.pub`) and served at `/api/key`. Start world servers with
//! `--directory-key directory.key.pub` so they let in the people who sign in here.
//! A world's address `:7780` means the same host as the page, that port.
//!
//! OAuth 2.1 (ADR 0015): `--oauth-clients <file>` turns the authorization server on with the apps
//! in that JSON file (`[{"client_id", "name", "redirect_uris": [...], "scopes": [...]}]`), and
//! `--oauth-resource <url>` (repeat it) names an API its tokens may be for. The issuer is
//! `--oauth-issuer`, else `--public-url`. Without the flags, the same come from the environment:
//! `VOX_OAUTH_CLIENTS` (the file's JSON text) and `VOX_OAUTH_RESOURCES` (URLs separated by
//! spaces), so a host can keep the apps it serves out of its args files. Access tokens are signed
//! with a key derived from the directory's own; `--oauth-keys <file>` or `VOX_OAUTH_KEYS` lists
//! others (`seed` for that derived one, or 64 hex digits each): the first signs, all are
//! published, which is how the key is rotated (deploy/README.md). Third-party apps (an MCP client,
//! say) sign in by Client ID Metadata Document, each with the person's consent, once the operators
//! name the scopes they may ask for: `--oauth-cimd-scope <scope>` (repeat it) or
//! `VOX_OAUTH_CIMD_SCOPES` (spaces between); `--oauth-cimd-allow-loopback` lets documents on
//! loopback http through, for local play only. APIs that want to know whether a token is still
//! live (signed out, revoked) ask `/api/oauth/introspect` (RFC 7662), each with its own secret:
//! `--oauth-introspect <file>` or `VOX_OAUTH_INTROSPECT` maps each resource URL to the SHA-256 of
//! its secret in hex (deploy/README.md).

use std::io::Read;
use std::path::PathBuf;

use vox_directory::{Config, Directory, Discord, Reports, SteamTickets, SteamWebApi, Social, WorldInfo, load_or_make_key};

/// The servers' log (G2): tracing events to stderr, one line each with the time and level, at
/// `info` unless `RUST_LOG` says otherwise. The container's log and `vox-supervise` read stderr.
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    // `--features console` (docs/dev/profiling.md) adds tokio-console's layer. The filter goes on the
    // fmt layer only: a global filter would drop the tokio task events the console reads.
    #[cfg(feature = "console")]
    {
        use tracing_subscriber::{Layer, layer::SubscriberExt, util::SubscriberInitExt};
        let fmt = tracing_subscriber::fmt::layer().with_target(false).with_writer(std::io::stderr).with_filter(filter);
        let _ = tracing_subscriber::registry().with(console_subscriber::spawn()).with(fmt).try_init();
    }
    #[cfg(not(feature = "console"))]
    {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_writer(std::io::stderr).try_init();
    }
}

#[tokio::main]
async fn main() {
    init_logging();
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let all = |k: &str| -> Vec<String> { args.windows(2).filter(|w| w[0] == k).map(|w| w[1].clone()).collect() };
    let listen = arg("--listen").unwrap_or_else(|| "127.0.0.1:7700".into());
    let root = find_root();
    // a panic writes its crash record into the database's folder, beside the database
    let db_name = arg("--db").unwrap_or_else(|| "directory.db".into());
    vox_support::server::install_panic_hook(&vox_support::server::data_dir_of(std::path::Path::new(&db_name)));
    // the directory closed: a support bundle of that folder's crash records and this command line,
    // secrets removed (`--key` is one of them); it runs before the key is read or made
    if args.iter().any(|a| a == "--support-bundle") {
        let Some(out) = arg("--support-bundle") else {
            eprintln!("vox-directory: --support-bundle takes the file to write");
            std::process::exit(2);
        };
        let dir = vox_support::server::data_dir_of(std::path::Path::new(&db_name));
        let written = vox_support::server::bundle_bytes(&dir, vox_core::wire::PROTOCOL, &args)
            .and_then(|bytes| std::fs::write(&out, &bytes).map(|_| bytes.len()).map_err(|e| e.to_string()));
        match written {
            Ok(n) => println!("support bundle: {out} ({n} bytes)"),
            Err(e) => {
                eprintln!("vox-directory: can't write the support bundle: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let key_path = PathBuf::from(arg("--key").unwrap_or_else(|| "directory.key".into()));
    let key = load_or_make_key(&key_path).unwrap_or_else(|e| panic!("{e}"));
    let pub_path = PathBuf::from(format!("{}.pub", key_path.display()));
    let public = vox_core::auth::public_hex(&key.verifying_key());
    let _ = std::fs::write(&pub_path, format!("{public}\n"));
    let pair = |s: &str| s.split_once('=').map(|(a, b)| (a.trim().to_string(), b.trim().to_string()));
    let mut worlds: Vec<WorldInfo> = all("--world").iter().filter_map(|w| WorldInfo::parse(w)).collect();
    if worlds.is_empty() {
        worlds.push(WorldInfo {
            id: "limbo".into(),
            name: "Limbo".into(),
            url: ":7780".into(),
            about: "Where you wait before you spawn: an endless white space.".into(),
        });
    }
    // the tag shows on `GET /api/version`; anything that isn't a tag is left out, not shown as is
    let release = arg("--release").and_then(|tag| {
        let ok = tag.strip_prefix('v').is_some_and(|rest| {
            (1..=63).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        });
        if !ok {
            eprintln!("vox-directory: --release {tag} isn't a release tag (v then 1 to 63 letters, digits, dots, dashes or underscores); not shown");
        }
        ok.then_some(tag)
    });
    let cfg = Config {
        db: db_name.clone().into(),
        key,
        // the built site: apps/site/dist in the repository, web/ where the deployment copies it
        web: arg("--web").map(PathBuf::from).unwrap_or_else(|| {
            let built = root.join("apps/site/dist");
            if built.is_dir() { built } else { root.join("web") }
        }),
        assets: arg("--assets").map(PathBuf::from).unwrap_or_else(|| root.join("assets")),
        data: arg("--data").map(PathBuf::from).unwrap_or_else(|| root.join("data")),
        worlds,
        secure_cookies: args.iter().any(|a| a == "--secure"),
        downloads: all("--download").iter().filter_map(|d| pair(d)).collect(),
        behind_proxy: args.iter().any(|a| a == "--behind-proxy"),
        social: Social {
            public_url: arg("--public-url").unwrap_or_else(|| format!("http://{listen}")),
            steam: args.iter().any(|a| a == "--steam"),
            steam_key: env("VOX_STEAM_KEY"),
            discord: env("VOX_DISCORD_CLIENT_ID")
                .zip(env("VOX_DISCORD_CLIENT_SECRET"))
                .map(|(client_id, client_secret)| Discord { client_id, client_secret }),
            // sign-in from the game and the launcher: the publisher's Web API key (not VOX_STEAM_KEY)
            // and the apps' ids. VOX_STEAM_APP_ID (one id) still works when the list is unset.
            steam_tickets: env("VOX_STEAM_PUBLISHER_KEY")
                .zip(
                    env("VOX_STEAM_APP_IDS")
                        .or_else(|| env("VOX_STEAM_APP_ID"))
                        .and_then(|list| SteamTickets::parse_app_ids(&list)),
                )
                .map(|(key, app_ids)| SteamTickets { app_ids, verifier: std::sync::Arc::new(SteamWebApi::new(key)) }),
            sites: Default::default(),
        },
        world_secret: env("VOX_WORLD_SECRET"),
        report_every: 50,
        // the secret goes there in every request: https, or http to this machine only
        instance_host: arg("--instances-at").map(|h| {
            if !vox_directory::safe_instance_host(&h) {
                refuse(&format!("--instances-at {h}: use https, or http only to 127.0.0.1, ::1 or localhost"));
            }
            h
        }),
        // `--atlas earth=40x30[@seed]`, as given to vox-host (the seed is the host's business)
        atlases: all("--atlas")
            .iter()
            .filter_map(|a| {
                let (name, rest) = a.split_once('=')?;
                let dims = rest.split('@').next()?;
                let (w, h) = dims.split_once('x')?;
                Some((name.to_string(), [w.parse().ok()?, h.parse().ok()?]))
            })
            .collect(),
        // the site's Report / Suggest form files GitHub issues with this token (fine-grained,
        // Issues: read and write, on the one repository); VOX_GITHUB_REPO overrides where
        reports: env("VOX_GITHUB_TOKEN").map(|token| Reports::github(token, env("VOX_GITHUB_REPO"))),
        release,
    };
    let offered = cfg.social.offered();
    let public_url = cfg.social.public_url.clone();
    // packs live beside the database unless told otherwise
    let packs_dir = arg("--packs-dir").map(PathBuf::from).unwrap_or_else(|| cfg.db.parent().unwrap_or(std::path::Path::new("")).join("packs"));
    let dir = Directory::open(cfg).unwrap_or_else(|e| panic!("{e}"));
    // jobs for the operators, on the same database: `vox-directory --db … admin own-world void "Sam"`
    if let Some(i) = args.iter().position(|a| a == "admin") {
        let rest = &args[i + 1..];
        let done = match rest.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["own-world", world, name] => dir.own_world(world, name),
            ["grant", name, amount] => amount.parse().map_err(|_| "a whole number".to_string()).and_then(|a| dir.grant(name, a, "from the operators")),
            _ => Err("admin own-world <world id> <player name> | admin grant <player name> <authority>".into()),
        };
        match done {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // the signed publisher list (`--publishers`, served at /api/signed-packs/publishers): checked with the
    // official key before anything listens, so a bad file or no key refuses to start
    if let Some(path) = arg("--publishers") {
        let official = arg("--signed-packs-official-key")
            .map(|hex| vox_core::signed_pack::key_from_hex(&hex).map_err(|e| format!("--signed-packs-official-key: {e}")))
            .transpose()
            .unwrap_or_else(|e| refuse(&e))
            .unwrap_or_else(vox_core::signed_pack::official_key);
        let file = std::fs::File::open(&path).unwrap_or_else(|e| refuse(&format!("--publishers {path}: {e}")));
        // a little over the largest list, so a bigger file is said to be too big rather than read on
        let cap = vox_core::signed_pack::MAX_LIST_BYTES as u64 + 64;
        let mut bytes = Vec::new();
        file.take(cap + 1).read_to_end(&mut bytes).unwrap_or_else(|e| refuse(&format!("--publishers {path}: {e}")));
        if bytes.len() as u64 > cap {
            refuse(&format!("--publishers {path} is bigger than {} bytes", vox_core::signed_pack::MAX_LIST_BYTES));
        }
        dir.load_publishers(bytes, Some(official)).unwrap_or_else(|e| refuse(&e));
    }
    dir.set_packs_dir(packs_dir);
    // the dungeon copies a party may open in an hour (default 3; the M1 test rig raises it)
    if let Some(v) = arg("--instances-per-hour") {
        match v.parse::<i64>() {
            Ok(n) if (1..=1000).contains(&n) => dir.set_instances_per_hour(n),
            _ => refuse(&format!("--instances-per-hour {v}: a whole number from 1 to 1000")),
        }
    }
    // a player with no party may enter a dungeon alone, in a party of one (off: dungeons are for raid parties)
    dir.set_solo_dungeons(args.iter().any(|a| a == "--solo-dungeons"));
    // mail (B2): a webhook the operators run, Cloudflare Email Service, or (local play) the log;
    // none: the email routes answer 503
    let cloudflare_mail = arg("--mail-cloudflare").or_else(|| env("VOX_MAIL_CLOUDFLARE_ACCOUNT"));
    if let Some(url) = arg("--mail-webhook") {
        match vox_directory::email::WebhookMailer::new(&url, env("VOX_MAIL_TOKEN")) {
            Ok(m) => dir.set_mailer(std::sync::Arc::new(m)),
            Err(e) => refuse(&format!("--mail-webhook: {e}")),
        }
    } else if let Some(account) = cloudflare_mail {
        let from = arg("--mail-from").or_else(|| env("VOX_MAIL_FROM")).unwrap_or_else(|| refuse("Cloudflare mail needs --mail-from or VOX_MAIL_FROM"));
        match vox_directory::email::CloudflareMailer::new(&account, &from, env("VOX_MAIL_TOKEN")) {
            Ok(m) => {
                dir.set_mailer(std::sync::Arc::new(m));
                eprintln!("vox-directory: mail goes through Cloudflare Email Service");
            }
            Err(e) => refuse(&format!("Cloudflare mail: {e}")),
        }
    } else if args.iter().any(|a| a == "--mail-log") {
        dir.set_mailer(std::sync::Arc::new(vox_directory::email::LogMailer));
    }
    // passkeys (B3): the relying party id is for good, so it is named, never guessed from the URL
    if let Some(rp) = arg("--passkey-rp").or_else(|| env("VOX_PASSKEY_RP")) {
        match vox_directory::passkeys::Passkeys::new(&rp, &public_url) {
            Ok(p) => {
                dir.set_passkeys(p);
                eprintln!("vox-directory: passkeys on, for {rp}");
            }
            Err(e) => refuse(&format!("--passkey-rp: {e}")),
        }
    }
    for name in all("--site-admin") {
        match dir.add_site_admin(&name) {
            Ok(s) => eprintln!("vox-directory: {s}"),
            Err(e) => eprintln!("vox-directory: --site-admin {name}: {e}"),
        }
    }
    for name in all("--pack-moderator") {
        match dir.add_pack_moderator(&name) {
            Ok(s) => eprintln!("vox-directory: {s}"),
            Err(e) => eprintln!("vox-directory: --pack-moderator {name}: {e}"),
        }
    }
    // the witnesses are the flags of this start: the table is cleared, then filled (docs/design/witness.md, section 2)
    // the clear is the revocation: a directory that can't clear them must not start with old witnesses
    if let Err(e) = dir.clear_witnesses() {
        eprintln!("vox-directory: couldn't clear the witnesses ({e}); not starting");
        std::process::exit(1);
    }
    for name in all("--witness") {
        match dir.add_witness(&name) {
            Ok(s) => eprintln!("vox-directory: {s}"),
            // a typo leaves that name without a witness role, and the log says why; the directory
            // still starts, since one bad flag must not take the whole container down
            Err(e) => eprintln!("vox-directory: --witness {name}: {e}; skipped"),
        }
    }
    dir.set_witness_tiles(all("--witness-tile"));
    // the OAuth authorization server, when apps are registered (ADR 0015)
    // (the flags win over the environment; a value that doesn't parse stops the start, as a wrong
    // registration must not leave apps signing people in against the wrong rules)
    // The registrations are private (a secret in production), so a parse error names only where
    // it is, never the text around it.
    let from = if arg("--oauth-clients").is_some() { "--oauth-clients" } else { "VOX_OAUTH_CLIENTS" };
    let oauth_clients = match arg("--oauth-clients") {
        Some(path) => Some(std::fs::read_to_string(&path).unwrap_or_else(|e| refuse(&format!("--oauth-clients {path}: {e}")))),
        None => env("VOX_OAUTH_CLIENTS"),
    };
    if let Some(text) = oauth_clients {
        let clients: Vec<vox_directory::OAuthClient> = serde_json::from_str(&text).unwrap_or_else(|e| {
            refuse(&format!("{from}: not a list of apps ({:?} error at line {}, column {})", e.classify(), e.line(), e.column()))
        });
        let issuer = arg("--oauth-issuer").or_else(|| arg("--public-url")).unwrap_or_else(|| refuse(&format!("{from} needs --oauth-issuer or --public-url")));
        let mut resources = all("--oauth-resource");
        if resources.is_empty() {
            resources = env("VOX_OAUTH_RESOURCES").map(|v| v.split_whitespace().map(str::to_string).collect()).unwrap_or_default();
        }
        // the signing keys (rotation: deploy/README.md); the error names a key by place, never its text
        let keys = match arg("--oauth-keys") {
            Some(path) => Some(std::fs::read_to_string(&path).unwrap_or_else(|e| refuse(&format!("--oauth-keys {path}: {e}")))),
            None => env("VOX_OAUTH_KEYS"),
        };
        let keys = match keys {
            Some(text) => vox_directory::OAuthKey::parse_list(&text).unwrap_or_else(|e| refuse(&format!("OAuth signing keys: {e}"))),
            None => vec![vox_directory::OAuthKey::Seed],
        };
        let count = clients.len();
        dir.set_oauth_keys(&issuer, clients, resources, &keys).unwrap_or_else(|e| refuse(&format!("{from}: {e}")));
        // third-party apps by Client ID Metadata Document (A10): off unless scopes are named
        let mut cimd_scopes = all("--oauth-cimd-scope");
        if cimd_scopes.is_empty() {
            cimd_scopes = env("VOX_OAUTH_CIMD_SCOPES").map(|v| v.split_whitespace().map(str::to_string).collect()).unwrap_or_default();
        }
        if !cimd_scopes.is_empty() {
            dir.set_oauth_cimd(cimd_scopes, args.iter().any(|a| a == "--oauth-cimd-allow-loopback")).unwrap_or_else(|e| refuse(&format!("--oauth-cimd-scope: {e}")));
            eprintln!("OAuth: third-party apps may sign in by metadata document, with the person's consent");
        }
        // token introspection (A7): off unless the APIs' secrets are listed
        let introspect = match arg("--oauth-introspect") {
            Some(path) => Some(std::fs::read_to_string(&path).unwrap_or_else(|e| refuse(&format!("--oauth-introspect {path}: {e}")))),
            None => env("VOX_OAUTH_INTROSPECT"),
        };
        if let Some(text) = introspect {
            // nothing read from the secret's text is logged, not even how many entries it has
            dir.set_oauth_introspect(&text).unwrap_or_else(|e| refuse(&format!("OAuth introspection: {e}")));
            eprintln!("OAuth: the listed APIs may introspect tokens");
        }
        eprintln!("OAuth: tokens issued as {issuer}, for {count} app(s)");
    }
    // expired launcher codes and long-idle launcher devices are pruned on a timer, not per request
    dir.start_pruning();
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| panic!("can't listen on {listen}: {e}"));
    eprintln!("vox-directory on http://{listen}/ (public key {public}, in {})", pub_path.display());
    eprintln!("sign in with a password{}", offered.iter().map(|s| format!(", {s}")).collect::<String>());
    axum::serve(listener, dir.router().into_make_service_with_connect_info::<std::net::SocketAddr>())
        .with_graceful_shutdown(stop_asked())
        .await
        .expect("serve");
}

/// Ctrl-C, or SIGTERM (how systemd and Kubernetes ask a program to stop): either way, save
/// and stop.
async fn stop_asked() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Say why the directory won't start, and exit.
fn refuse(msg: &str) -> ! {
    eprintln!("vox-directory: {msg}");
    std::process::exit(1)
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// The project folder (holding web/, assets/ and data/): here, or above the executable.
fn find_root() -> PathBuf {
    let mut tries = vec![PathBuf::from(".")];
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(4) {
            tries.push(dir.to_path_buf());
        }
    }
    tries.into_iter().find(|p| p.join("data/characters.json").exists()).unwrap_or_else(|| PathBuf::from("."))
}
