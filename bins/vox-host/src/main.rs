//! Run many worlds on one port: `vox-host [--listen 127.0.0.1:7790] [--data /var/lib/vox]
//! --world <id>[=<seed level>][@<alias>] … [--blocks data/blocks.json]` plus the flags every
//! world takes (`--directory-key`, `--guests`, `--directory-url`, `--max-players`,
//! `--max-watchers`, `--trust-moves`, `--no-snapshots`, `--oxen`, `--snapshot-every`; see
//! `vox_server::flags`), which apply to every world.
//!
//! `--packs <folder>`: where the content packs the worlds require are kept, each in a folder named
//! by its BLAKE3. A pack that is missing there is fetched from `--directory-url` with
//! `VOX_WORLD_SECRET` before the world starts (`GET /api/world/pack/<blake3>`); a world whose
//! packs can't be had stays stopped, with the reason logged, and the others run.
//!
//! `--idle-stop <minutes>` (at least 1): worlds start when someone first connects and are saved and stopped
//! after that long with nobody playing or watching. `--keep <id>` (repeatable) names worlds that
//! start with the host and never stop, such as Limbo. Without `--idle-stop` every world
//! starts with the host.
//!
//! `--warm-max <n>` (3, at least 1; with `--idle-stop`): how many worlds may run with nobody in them
//! at once. A player near a planet tile's edge keeps the tile across it running for two minutes (a
//! lease, renewed while they stay near; `HostWays::warm`). Past `n`, the unused world whose lease
//! ends first is stopped (a world with no lease counts as ended at once), so the tiles nobody has
//! asked for lately give way first.
//!
//! `--instances <folder>`: make private copies of dungeons for raid parties when the directory
//! asks (`POST /api/host/instance`, with `VOX_WORLD_SECRET`; keep `/api/` off the public
//! address). A dungeon's level is `<folder>/<name>.json`, `data/levels/dungeons` by default
//! (`--instances` alone). An instance keeps nothing on disk and is gone once it has been empty
//! for `--instance-idle <minutes>` (5) or its time is up. At most `--instances-most` (50) at
//! once, `--instance-players` (8, a party) in each.
//! `--releases <folder>` (with `--instances`): worlds' released snapshots are pinned there when the
//! directory asks (`POST /api/host/release`), never pruned, and sessions start from them (an
//! instance of the world in memory, capped at its `--max-players`). See release.rs.
//!
//! `--atlas <name>=<width>x<height>[@<seed>]` (repeatable): a big map of tiles, each tile a world
//! 256 m across (`/w/atlas-<name>-<i>-<j>/ws`, `0-0` the north-west corner), made the first
//! time someone goes there with its ground generated from the seed, and kept in
//! `<data>/atlas-<name>/`. Walking off a tile's edge goes on to the next one. With
//! `--idle-stop`, tiles nobody is in stop like any world.
//!
//! Each `--world` is one world: `<id>` is its name (for the directory too) and its path,
//! `/w/<id>/ws`; it is kept in `<data>/<id>.db`, with snapshots in `<data>/<id>.db.snapshots/`,
//! the same files `vox-server --db /var/lib/vox/<id>.db` uses, so worlds move over as they are.
//! A new world is filled from its seed: the world folder `data/worlds/<id>/` when that exists,
//! else the level `data/levels/<id>.json`. `=<path>` names another (a folder or a JSON file).
//! `@<alias>` is another name for its path, usually its old port, so
//! `/w/7781/ws` still reaches the yard:
//!
//!     vox-host --listen 127.0.0.1:7790 --data /var/lib/vox \
//!       --world limbo@7780 --world yard@7781 --world islands@7782 --world sea@7783 --world orbit@7784
//!
//! A `--world` whose folder is a planet (its `world.ron` has a generator, such as `data/worlds/home`)
//! is not one world but a map of tiles: its id and `@<port>` lead to the landing tile (the first
//! place's), and the other tiles are made on their first visit, as with `--atlas`. `--keep <id>`
//! keeps the landing tile running. The tiles made are listed in `<data>/atlas-<id>.db`;
//! `vox-host --list-tiles <path.db>` prints that list, one id a line.
//!
//! `--shard <n> --shards <N> [--shard-region <R>]` (R 16 by default, 0 for a whole planet; or the env
//! `VOX_SHARD`, `VOX_SHARDS`, `VOX_SHARD_REGION` when the flags are absent): this host holds only the
//! worlds and tiles of shard `n` (`vox_core::shard::shard_of`, shard.rs); the others are passed on to
//! their own host. `N` of 1 or none means no sharding. Several hosts, one per shard, run one planet.
//!
//! `--shard-warm <base-url>` (or `VOX_SHARD_WARM`): where a request reaches the host of any shard
//! (the front end that routes `/w/<id>/…` by shard, such as `https://vox.fail`). With it, a doorway's
//! warm request for another shard's world is sent there as `POST <base-url>/w/<id>/warm` (once per
//! world every 30 s, nobody waits), so a crossing finds that world running. Without it such a
//! request does nothing. `POST /w/<id>/warm` is the route a shard answers for its own worlds (204); it
//! needs `Authorization: Bearer <VOX_WORLD_SECRET>` (else 404, nothing started), so `--shard-warm`
//! needs `VOX_WORLD_SECRET` too.
//!
//! `--support-bundle <out.zip>` writes a support bundle of the data folder's crash records and this
//! command line, secrets removed, and stops (the worlds stay closed). With `VOX_WORLD_SECRET` set,
//! `GET /api/host/support-bundle` (with `Authorization: Bearer <secret>`) returns the same bundle,
//! and `GET /api/host/stats` each running world's streaming and light queues (no names). `GET /healthz`
//! answers `ok` with no secret.
//!
//! Ctrl-C (or SIGTERM) saves every world and stops.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use vox_host::{Atlas, Host, Instances, Options, Seed, Spec, read_seed, seed_path};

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
    // start.sh asks this for each planet's tile list; it reads no worlds
    if let Some(list) = arg("--list-tiles") {
        match vox_host::list_tiles(Path::new(&list)) {
            Ok(ids) => ids.iter().for_each(|id| println!("{id}")),
            Err(e) => {
                eprintln!("vox-host: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let listen = arg("--listen").unwrap_or_else(|| "127.0.0.1:7790".into());
    let data_dir = PathBuf::from(arg("--data").unwrap_or_else(|| ".".into()));
    // a panic writes its crash record into the data folder (docs/design/support-bundles.md, S5)
    vox_support::server::install_panic_hook(&data_dir);
    // the host closed: a support bundle of the data folder's crash records and this command line
    if args.iter().any(|a| a == "--support-bundle") {
        let Some(out) = arg("--support-bundle") else {
            eprintln!("vox-host: --support-bundle takes the file to write");
            std::process::exit(2);
        };
        let written = vox_support::server::bundle_bytes(&data_dir, vox_core::wire::PROTOCOL, &args)
            .and_then(|bytes| std::fs::write(&out, &bytes).map(|_| bytes.len()).map_err(|e| e.to_string()));
        match written {
            Ok(n) => println!("support bundle: {out} ({n} bytes)"),
            Err(e) => {
                eprintln!("vox-host: can't write the support bundle: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // the operator's route (GET /api/host/support-bundle) is guarded by the world secret, as the
    // instances route is; without one there is no route
    let support = std::env::var("VOX_WORLD_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|secret| vox_host::Support { data: data_dir.clone(), secret, args: args.clone() });
    let game = find_data();
    let blocks_path = arg("--blocks").map(PathBuf::from).unwrap_or_else(|| game.join("blocks.json"));
    let blocks = std::fs::read_to_string(&blocks_path).unwrap_or_else(|e| panic!("can't read {}: {e}", blocks_path.display()));
    // data/shapes.json beside blocks.json adds the shape variants; without it there are none
    let shapes_path = blocks_path.with_file_name("shapes.json");
    let palette = match std::fs::read_to_string(&shapes_path) {
        Ok(shapes) => vox_core::palette_names_with(&blocks, &shapes).expect("block palette"),
        Err(_) => {
            eprintln!("vox-host: no {}: the palette has no shape variants", shapes_path.display());
            vox_core::palette_names(&blocks).expect("block palette")
        }
    };

    // data/circuits.json and data/works.json beside blocks.json, as vox-server reads them: every
    // world this host makes gets the same rules
    let circuits_path = blocks_path.with_file_name("circuits.json");
    let circuits: Option<String> = match std::fs::read_to_string(&circuits_path) {
        Ok(text) => Some(text),
        Err(_) => {
            eprintln!("vox-host: no {}: the worlds have no circuit parts", circuits_path.display());
            None
        }
    };
    // data/reactions.json beside blocks.json, as vox-server reads it: the same rows for every world
    let reactions_path = blocks_path.with_file_name("reactions.json");
    let reactions: Option<String> = match std::fs::read_to_string(&reactions_path) {
        Ok(text) => Some(text),
        Err(_) => {
            eprintln!("vox-host: no {}: the worlds have no reactions", reactions_path.display());
            None
        }
    };
    let works_path = blocks_path.with_file_name("works.json");
    let works = match std::fs::read_to_string(&works_path) {
        Ok(text) => vox_server::Works::parse(&text).unwrap_or_else(|e| {
            eprintln!("vox-host: {e}");
            std::process::exit(2);
        }),
        Err(_) => {
            eprintln!("vox-host: no {}: the worlds have no toggles", works_path.display());
            vox_server::Works::default()
        }
    };
    // the templates generated worlds draw their rooms and places from (data/templates)
    let pools = vox_format::template::load_pools(&game.join("templates"));
    // where editors may save templates (`--templates-out <dir>`); off unless given, since it writes files
    let templates_out = arg("--templates-out").map(PathBuf::from);
    // the planets' databases that hold bags from before bags.db, read once for every world's config
    let bag_imports = vox_host::bag_imports(&data_dir);
    let configure = |db: PathBuf, pal: Vec<String>| {
        let mut cfg = vox_host::world_base(&data_dir, db, pal, &blocks, &args, &listen, &bag_imports);
        cfg.circuits_json = circuits.clone();
        cfg.reactions_json = reactions.clone();
        cfg.works = works.clone();
        cfg.pools = pools.clone();
        cfg.templates_out = templates_out.clone();
        cfg
    };

    let worlds: Vec<String> = args.windows(2).filter(|w| w[0] == "--world").map(|w| w[1].clone()).collect();
    if worlds.is_empty() && !args.iter().any(|a| a == "--atlas") {
        eprintln!("vox-host: name at least one world: --world limbo@7780 (or an --atlas)");
        std::process::exit(2);
    }
    let keep: Vec<String> = args.windows(2).filter(|w| w[0] == "--keep").map(|w| w[1].clone()).collect();
    let idle = arg("--idle-stop").map(|m| {
        // at least a minute: a world remembers which tickets were used only while it runs, and
        // a ticket lasts a minute, so a world can't stop and start again within one's life
        let m: f64 = m.parse().ok().filter(|m: &f64| m.is_finite() && *m >= 1.0).unwrap_or_else(|| panic!("--idle-stop takes minutes, at least 1"));
        std::time::Duration::from_secs_f64(m * 60.0)
    });
    // the warm budget: how many worlds may run with nobody in them (see the module doc)
    let warm_max = arg("--warm-max").map_or(vox_host::DEFAULT_WARM_MAX, |v| v.parse().ok().filter(|n: &usize| *n > 0).unwrap_or_else(|| panic!("--warm-max takes a number, at least 1")));
    let mut specs = Vec::new();
    // a planet is a map of tiles (an atlas), not a world: see the module doc
    let mut planets: Vec<Atlas> = Vec::new();
    // the planets whose tiles read templates saved after the start (needs --templates-out)
    let mut reloads: Vec<vox_host::Reload> = Vec::new();
    for w in &worlds {
        let (id, seed, alias) = parse_world(w).unwrap_or_else(|e| panic!("--world {w}: {e}"));
        // a world folder (data/worlds/<id>/) is preferred over the JSON level; `=<path>` names either
        let seed = seed_path(&game, &id, seed.map(PathBuf::from).as_deref());
        let read = read_seed(&seed);
        if let Ok(Seed::Folder(level)) = &read
            && matches!(level.file.generator, Some(vox_format::level::Generator::Planet { .. }))
        {
            // the planet's ground and places come from its folder (`Level::planet`); its tiles
            // are made from them, and its id and port lead to the landing tile
            let (mut planet, placed) = level.planet(&game.join("worlds")).unwrap_or_else(|e| panic!("vox-host: the planet \"{id}\" doesn't make: {e}"));
            // the tiles made before settlements existed keep none (planet-settlements.md, section 5);
            // set before the planet is shared. The skip list does not change the map. If it can't
            // be read, settlements are off for this planet: a building must never be cut at a stored chunk.
            match vox_host::load_settlement_skip(&data_dir.join(format!("atlas-{id}.db"))) {
                Ok(tiles) => {
                    if let Err(e) = planet.set_settlement_skip(tiles) {
                        tracing::warn!("vox-host: the planet \"{id}\": {e}; it makes no settlements");
                    }
                }
                Err(e) => {
                    tracing::warn!("vox-host: the planet \"{id}\": its tile list doesn't read ({e}); it makes no settlements");
                    planet.params.settlement_permille = 0;
                }
            }
            // generator 5: the tiles made when it was first used keep no village (step 8), so no edit
            // sits under ground a village pads. A list that can't be read turns the villages off.
            if planet.params.generator >= 5 {
                match vox_host::load_village_skip(&data_dir.join(format!("atlas-{id}.db"))) {
                    Ok(tiles) => {
                        if let Err(e) = planet.set_village_skip(tiles) {
                            tracing::warn!("vox-host: the planet \"{id}\": {e}");
                        }
                    }
                    Err(e) => {
                        tracing::warn!("vox-host: the planet \"{id}\": its tile list doesn't read ({e}); it makes no villages");
                        planet.params.vocabulary.places.clear();
                    }
                }
            }
            // templates set on the planet's ground (planet.ron `sites`), from data/templates
            // with what editors have saved (`--templates-out`) laid over them, as a later tile will read them
            let site_pools = templates_out.as_ref().map_or_else(|| pools.clone(), |dir| pools.merged(&vox_format::template::load_pools(dir)));
            for why in planet.set_sites(&site_pools) {
                tracing::warn!("vox-host: the planet \"{id}\": {why}");
            }
            let planet = Arc::new(planet);
            if let Some(dir) = &templates_out {
                reloads.push(vox_host::Reload::new(id.clone(), pools.clone(), dir.clone(), planet.clone()));
            }
            // `planet.places()` and `placed` are in the same order: `Level::planet` sets them in turn
            let places: Vec<(vox_core::planet::PlaceShape, Arc<vox_format::level::Level>)> =
                planet.places().iter().cloned().zip(placed).map(|(shape, (_, lvl))| (shape, Arc::new(lvl))).collect();
            let landing = places.first().map(|(shape, _)| shape.tile);
            let mut base = vox_host::planet_base(&data_dir, &id, palette.clone(), &blocks, &args, &listen, &bag_imports);
            // every tile has the planet's block size (world.ron's `block_m`; Tempest's are half a metre)
            base.block_size = level.file.scale().unwrap_or_else(|e| panic!("vox-host: the planet \"{id}\": {e}")).block_m();
            let snapshots = base.snapshots.is_some();
            planets.push(Atlas {
                name: id.clone(),
                seed: planet.seed,
                size: planet.size,
                base,
                data: data_dir.clone(),
                snapshots,
                planet: Some(planet),
                places,
                landing,
                aliases: std::iter::once(id.clone()).chain(alias).collect(),
                keep: keep.contains(&id),
            });
            continue;
        }
        // the shared flags (caps, snapshots, ...) reach every world this way, instances and tiles too
        let mut cfg = configure(data_dir.join(format!("{id}.db")), palette.clone());
        cfg.name = id.clone();
        match read {
            Ok(s) => s.into_config(&mut cfg),
            // a world folder that is there but won't read is a broken checkout, not a missing
            // level: a new world made from nothing would never be seeded again, so stop here
            Err(e) if seed.is_dir() => panic!("vox-host: the world folder for \"{id}\" doesn't read: {e}"),
            Err(e) => eprintln!("vox-host: no seed for \"{id}\" ({e}): a new world there starts empty"),
        }
        cfg.level = seed.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let keep = keep.contains(&id);
        let aliases = world_aliases(&id, alias);
        specs.push(Spec { id, aliases, cfg, keep });
    }

    if let Some(k) = keep.iter().find(|k| !worlds.iter().any(|w| parse_world(w).is_ok_and(|(id, ..)| &id == *k))) {
        panic!("--keep {k}: there's no --world {k}");
    }
    let instances = args.iter().position(|a| a == "--instances").map(|i| {
        let dir = args.get(i + 1).filter(|v| !v.starts_with("--")).map_or_else(
            || {
                // world folders when converted (data/worlds/dungeons), else the JSON levels
                let folders = game.join("worlds/dungeons");
                if folders.is_dir() { folders } else { game.join("levels/dungeons") }
            },
            PathBuf::from,
        );
        let secret = std::env::var("VOX_WORLD_SECRET").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| panic!("--instances needs VOX_WORLD_SECRET (the directory's)"));
        let base = configure(":memory:".into(), palette.clone());
        let minutes = |k: &str, d: f64| arg(k).map_or(d, |v| v.parse().ok().filter(|m: &f64| m.is_finite() && *m >= 1.0).unwrap_or_else(|| panic!("{k} takes minutes, at least 1")));
        let count = |k: &str, d: usize| arg(k).map_or(d, |v| v.parse().ok().filter(|n| *n > 0).unwrap_or_else(|| panic!("{k} takes a number")));
        Instances {
            base,
            templates: dir,
            secret,
            idle: std::time::Duration::from_secs_f64(minutes("--instance-idle", 5.0) * 60.0),
            most: count("--instances-most", 50),
            players: count("--instance-players", 8),
            releases: arg("--releases").map(PathBuf::from),
        }
    });
    let mut atlases = planets;
    atlases.extend(args
        .windows(2)
        .filter(|w| w[0] == "--atlas")
        .map(|w| {
            let a = &w[1];
            let (name, rest) = a.split_once('=').unwrap_or_else(|| bad_atlas(a));
            let (dims, seed) = rest.split_once('@').map_or((rest, "1"), |(d, s)| (d, s));
            let (wd, ht) = dims.split_once('x').unwrap_or_else(|| bad_atlas(a));
            let n = |s: &str| s.parse::<i32>().ok().filter(|n| *n > 0).unwrap_or_else(|| bad_atlas(a));
            let base = configure(data_dir.join(format!("atlas-{name}.db")), palette.clone());
            let snapshots = base.snapshots.is_some();
            Atlas { name: name.into(), seed: seed.parse().unwrap_or_else(|_| bad_atlas(a)), size: [n(wd), n(ht)], base, data: data_dir.clone(), snapshots, planet: None, places: Vec::new(), landing: None, aliases: Vec::new(), keep: false }
        }));
    let shard = vox_host::shard::from_args(&args, |k| std::env::var(k).ok()).unwrap_or_else(|e| {
        eprintln!("vox-host: {e}");
        std::process::exit(2);
    });
    // the front end that reaches the other shards' hosts: set, a doorway's warm request for their worlds goes there
    let shard_warm = arg("--shard-warm").or_else(|| std::env::var("VOX_SHARD_WARM").ok()).filter(|u| !u.trim().is_empty());
    if let Some(u) = &shard_warm
        && !(u.starts_with("http://") || u.starts_with("https://"))
    {
        eprintln!("vox-host: --shard-warm takes a base URL (http:// or https://), not {u}");
        std::process::exit(2);
    }
    // the other shard's warm route answers only the world secret, which a shard always has
    let shard_warm_secret = support.as_ref().map(|s| s.secret.clone());
    if shard_warm.is_some() && shard_warm_secret.is_none() {
        eprintln!("vox-host: --shard-warm needs VOX_WORLD_SECRET, which the other shard's warm route asks for");
        std::process::exit(2);
    }
    let host = Host::start(specs, Options { idle, instances, atlases, shard, shard_warm, shard_warm_secret }).await.unwrap_or_else(|e| panic!("vox-host: {e}")).with_warm_max(warm_max).with_support(support).with_reloads(reloads);
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| panic!("can't listen on {listen}: {e}"));
    let names = if host.ids().is_empty() { "no worlds yet (an atlas's tiles are made when visited)".to_string() } else { host.ids().join(", ") };
    eprintln!("vox-host: {names} on {listen} (ws://{listen}/w/<id>/ws), saved in {}", data_dir.display());
    if let Some(idle) = idle {
        let running = host.running().await;
        let running = if running.is_empty() { "nothing yet".to_string() } else { running.join(", ") };
        eprintln!("vox-host: running {running}; the others start when asked for and stop after {} s unused", idle.as_secs());
    }
    let stop = host.clone();
    // axum::serve leaves Nagle's batching on; a pose sent behind an unacked one would wait for its ACK.
    let listener = axum::serve::ListenerExt::tap_io(listener, |s| {
        let _ = s.set_nodelay(true);
    });
    axum::serve(listener, host.router())
        .with_graceful_shutdown(async move {
            stop_asked().await;
            eprintln!("saving…");
            stop.shutdown().await;
        })
        .await
        .expect("server");
}

fn bad_atlas(a: &str) -> ! {
    panic!("--atlas {a}: <name>=<width>x<height>[@<seed>], such as earth=40x30@7")
}

/// The names a world answers to besides its id: its `@<alias>`, and for Limbo the old name
/// `void`, kept for one release so old links and clients still reach it (ADR 0008).
fn world_aliases(id: &str, alias: Option<String>) -> Vec<String> {
    let mut out: Vec<String> = alias.into_iter().collect();
    if id == "limbo" {
        out.push("void".into());
    }
    out
}

/// `<id>[=<seed>][@<alias>]`.
fn parse_world(s: &str) -> Result<(String, Option<String>, Option<String>), String> {
    let (rest, alias) = match s.rsplit_once('@') {
        Some((r, a)) => (r, Some(a.to_string())),
        None => (s, None),
    };
    let (id, seed) = match rest.split_once('=') {
        Some((i, f)) if !f.is_empty() => (i, Some(f.to_string())),
        Some(_) => return Err("an empty seed level".into()),
        None => (rest, None),
    };
    if !vox_host::valid_id(id) {
        return Err(format!("\"{id}\" can't name a world: lower-case letters, digits, - and _ only"));
    }
    Ok((id.to_string(), seed, alias))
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

/// The `data` folder: next to the working directory, or next to the executable.
fn find_data() -> PathBuf {
    let mut tries = vec![PathBuf::from("data")];
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(4) {
            tries.push(dir.join("data"));
        }
    }
    tries.into_iter().find(|p| Path::new(p).join("blocks.json").exists()).unwrap_or_else(|| PathBuf::from("data"))
}

#[cfg(test)]
mod tests {
    use super::{parse_world, world_aliases};

    #[test]
    fn limbo_answers_to_void() {
        assert_eq!(world_aliases("limbo", Some("7780".into())), vec!["7780".to_string(), "void".to_string()]);
        assert_eq!(world_aliases("limbo", None), vec!["void".to_string()]);
        assert_eq!(world_aliases("yard", Some("7781".into())), vec!["7781".to_string()]);
        assert!(world_aliases("yard", None).is_empty());
    }

    #[test]
    fn world_flags() {
        let p = |s: &str| parse_world(s).unwrap();
        assert_eq!(p("void"), ("void".into(), None, None));
        assert_eq!(p("yard@7781"), ("yard".into(), None, Some("7781".into())));
        assert_eq!(p("crypt=levels/crypt.json"), ("crypt".into(), Some("levels/crypt.json".into()), None));
        assert_eq!(p("crypt=levels/crypt.json@9000"), ("crypt".into(), Some("levels/crypt.json".into()), Some("9000".into())));
        assert!(parse_world("Void").is_err());
        assert!(parse_world("x=").is_err());
        assert!(parse_world("../x").is_err());
    }
}
