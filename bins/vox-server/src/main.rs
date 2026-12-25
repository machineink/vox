//! Run a world: `vox-server [--listen 127.0.0.1:7780] [--db world.db] [--name limbo]
//! [--seed data/worlds/limbo | data/levels/limbo.json] [--blocks data/blocks.json] [--max-players 100] [--max-watchers 200] [--trust-moves]
//! [--voice-radius <blocks, default 64, which is 16 m>] [--view-radius <metres, 16 to 512, default 128>] [--view-rings <0 to 8, default 3>]
//! [--directory-key <hex or file> [--guests]] [--directory-url http://127.0.0.1:7700]
//! [--support-bundle <out.zip>: a bundle of the crash records beside the database and this command line, secrets removed; the world stays closed]
//! [--snapshots <dir> | --no-snapshots] [--snapshot-every <seconds>] [--oxen [<binary>]]
//! [--packs <folder of unpacked content packs>] [--fire off|on] [--fire-cap <1 to 4096: burning cells spreading per tick, default 256>] [--snow off|on] [--wet off|on] [--decay off|on]`.
//!
//! Snapshots (vox-format) go to `<db>.snapshots/` by default: the zones that changed (and their regions), every
//! five minutes and on closing, kept a week. With `--oxen` (or `VOX_OXEN=<binary>`; the
//! `oxen` command line must be installed) that folder is an Oxen repository with a commit per
//! snapshot, and history older than the week is squashed away daily; a folder of plain
//! snapshots from before is taken in as the first commit. With the world closed:
//! `vox-server --db world.db --list-snapshots`, `--restore <id|latest>`, or `--restore-at <unix
//! time>` (the snapshot before it plus the edits up to it). A restore first snapshots the world
//! as it is, so it can be undone. Also with the world closed, `--drop-pack <id>` makes air of a
//! removed content pack's range for good (docs/design/content-packs.md, d): it needs snapshots,
//! refuses a pack still required, and snapshots first.
//!
//! With `--directory-url` and `VOX_WORLD_SECRET` (the directory's too), the world reports who
//! is in it each minute (so players earn authority, and raids are won) and takes the plots and
//! portals players made at the directory. `--name` must be the world's id there.
//!
//! With `--directory-key`, players must sign in at the directory (vox-directory) and bring
//! its token; they go by the name in it. `--guests` lets people in without one too.
//!
//! Fire (docs/design/block-state.md) is on by default: a placed `fire` block lights the wood
//! round it, and fire spreads and burns out. `--fire off` turns it off; `--fire-cap` bounds the
//! work one tick does.
//!
//! Snow (docs/design/block-state.md §2) falls on exposed tops in cold snowfall and melts or blows off;
//! `--snow off` turns it off. Wetness (§4) wets exposed tops in rain; `--wet off` turns it off.
//! Char decay (docs/design/char-decay-and-far-state.md) lets a burnt plant grow back over time; `--decay off` keeps it charred.
//!
//! A new database is filled from the seed: a world folder (`--seed <folder>`, read with
//! `vox_format::level::Level::read_dir`) or a JSON level file. The default is `data/worlds/limbo/`
//! when that folder exists, else `data/levels/limbo.json`. After that the world is whatever its
//! players built. Ctrl-C (or SIGTERM) saves and stops. Put it behind TLS (a reverse proxy or Cloudflare)
//! for `wss://` on the internet.

use std::path::{Path, PathBuf};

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
    // the database's name is read first: a panic's crash record goes in its folder, beside it
    let db = arg("--db").unwrap_or_else(|| "world.db".into());
    vox_support::server::install_panic_hook(&vox_support::server::data_dir_of(Path::new(&db)));
    let listen = arg("--listen").unwrap_or_else(|| "127.0.0.1:7780".into());
    let data = find_data();
    let blocks_path = arg("--blocks").map(PathBuf::from).unwrap_or_else(|| data.join("blocks.json"));
    let blocks = std::fs::read_to_string(&blocks_path)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", blocks_path.display()));
    // data/shapes.json beside blocks.json adds the shape variants; without it there are none
    let shapes_path = blocks_path.with_file_name("shapes.json");
    let palette = match std::fs::read_to_string(&shapes_path) {
        Ok(shapes) => vox_core::palette_names_with(&blocks, &shapes).expect("block palette"),
        Err(_) => {
            eprintln!("vox-server: no {}: the palette has no shape variants", shapes_path.display());
            vox_core::palette_names(&blocks).expect("block palette")
        }
    };
    // the far field's classes read the palette, so they are made before the palette moves into the config
    let far_classes = vox_core::octree::Classes::from_palette(&palette, &blocks).unwrap_or_default();
    let mut cfg = vox_server::Config::new(db.clone(), palette);
    cfg.block_size = vox_core::block_size(&blocks).expect("block palette");
    cfg.blocks_json = Some(blocks.clone());
    // data/circuits.json and data/works.json beside blocks.json. A missing file is noted: no circuit
    // parts, or no toggles. A works file that does not parse stops the server rather than run without it.
    let circuits_path = blocks_path.with_file_name("circuits.json");
    cfg.circuits_json = match std::fs::read_to_string(&circuits_path) {
        Ok(text) => Some(text),
        Err(_) => {
            eprintln!("vox-server: no {}: the world has no circuit parts", circuits_path.display());
            None
        }
    };
    // data/reactions.json beside blocks.json: the rows the sim runs after the circuits. A missing
    // file is noted: the world runs with no reactions.
    let reactions_path = blocks_path.with_file_name("reactions.json");
    cfg.reactions_json = match std::fs::read_to_string(&reactions_path) {
        Ok(text) => Some(text),
        Err(_) => {
            eprintln!("vox-server: no {}: the world has no reactions", reactions_path.display());
            None
        }
    };
    let works_path = blocks_path.with_file_name("works.json");
    cfg.works = match std::fs::read_to_string(&works_path) {
        Ok(text) => vox_server::Works::parse(&text).unwrap_or_else(|e| {
            eprintln!("vox-server: {e}");
            std::process::exit(2);
        }),
        Err(_) => {
            eprintln!("vox-server: no {}: the world has no toggles", works_path.display());
            vox_server::Works::default()
        }
    };
    cfg.far_classes = far_classes;
    cfg.name = arg("--name").unwrap_or_else(|| "limbo".into());
    // a new world starts as Limbo, the first world everyone enters
    let seed = arg("--seed").map(PathBuf::from).unwrap_or_else(|| {
        let folder = data.join("worlds/limbo");
        if folder.is_dir() { folder } else { data.join("levels/limbo.json") }
    });
    if seed.is_dir() {
        match vox_format::level::Level::read_dir(&seed) {
            Ok(folder) => cfg.seed_world = Some(std::sync::Arc::new(folder)),
            Err(e) => {
                eprintln!("vox-server: can't read the world folder {}: {e}", seed.display());
                std::process::exit(2);
            }
        }
    } else {
        cfg.seed = std::fs::read_to_string(&seed).ok();
    }
    cfg.level = seed.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if let Err(e) = vox_server::flags::apply(&mut cfg, &args) {
        eprintln!("vox-server: {e}");
        std::process::exit(2);
    }
    vox_server::flags::listening(&mut cfg, &listen, false);
    // one world alone may put its snapshots anywhere
    if let (Some(dir), Some(_)) = (arg("--snapshots"), &cfg.snapshots) {
        cfg.snapshots = Some(PathBuf::from(dir));
    }
    // the world closed: a support bundle of this folder's crash records and this command line
    // (secrets removed; no world data), then stop
    if args.iter().any(|a| a == "--support-bundle") {
        let Some(out) = arg("--support-bundle") else {
            eprintln!("vox-server: --support-bundle takes the file to write");
            std::process::exit(2);
        };
        let dir = vox_support::server::data_dir_of(Path::new(&db));
        let written = vox_support::server::bundle_bytes(&dir, vox_core::wire::PROTOCOL, &args)
            .and_then(|bytes| std::fs::write(&out, &bytes).map(|_| bytes.len()).map_err(|e| e.to_string()));
        match written {
            Ok(n) => println!("support bundle: {out} ({n} bytes)"),
            Err(e) => {
                eprintln!("vox-server: can't write the support bundle: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // the world closed: list or restore snapshots, then stop
    if args.iter().any(|a| a == "--list-snapshots") {
        let dir = cfg.snapshots.clone().unwrap_or_else(|| panic!("no snapshots for an in-memory world"));
        for (id, at, holds) in vox_server::list_snapshots(&dir, cfg.snapshot_oxen.as_deref()).unwrap_or_else(|e| panic!("{e}")) {
            println!("{id}  taken {at}  {holds}");
        }
        return;
    }
    match vox_server::flags::drop_pack(&args) {
        Ok(None) => {}
        Ok(Some(_)) if args.iter().any(|a| a.starts_with("--restore")) => {
            eprintln!("vox-server: --drop-pack and --restore-at are separate runs: give one");
            std::process::exit(2);
        }
        Ok(Some(id)) => {
            match vox_server::drop_pack(cfg, &id) {
                Ok(what) => println!("{what}"),
                Err(e) => {
                    eprintln!("can't drop pack: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Err(e) => {
            eprintln!("vox-server: {e}");
            std::process::exit(2);
        }
    }
    let restore = arg("--restore")
        .map(vox_server::Restore::Snapshot)
        .or_else(|| arg("--restore-at").map(|t| vox_server::Restore::At(t.parse().unwrap_or_else(|_| panic!("--restore-at takes a unix time")))));
    if let Some(which) = restore {
        match vox_server::restore(cfg, which) {
            Ok(what) => println!("{what}"),
            Err(e) => {
                eprintln!("can't restore: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let db = cfg.db.clone();
    let server = vox_server::Server::start(cfg).unwrap_or_else(|e| panic!("can't open {}: {e}", db.display()));
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .unwrap_or_else(|e| panic!("can't listen on {listen}: {e}"));
    if let Some(s) = server.status().await {
        eprintln!("vox-server: world \"{}\" ({} blocks) on ws://{listen}/ws, saved in {}", s.world, s.blocks, db.display());
    }
    let stop = server.clone();
    // axum::serve leaves Nagle's batching on; a pose sent behind an unacked one would wait for its ACK.
    let listener = axum::serve::ListenerExt::tap_io(listener, |s| {
        let _ = s.set_nodelay(true);
    });
    axum::serve(listener, server.router())
        .with_graceful_shutdown(async move {
            stop_asked().await;
            eprintln!("saving…");
            stop.shutdown().await;
        })
        .await
        .expect("server");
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
    tries.into_iter().find(|p| p.join("blocks.json").exists()).unwrap_or_else(|| PathBuf::from("data"))
}
