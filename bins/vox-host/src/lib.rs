//! vox-host: many worlds in one process, on one port, told apart by path.
//!
//! Each world is a [`vox_server::Server`] as it would be alone: its own thread, SQLite file and
//! snapshots. The host routes: `/w/<id>/ws` is a player's connection to world `<id>`, and
//! `/w/<id>/` its status. A world may also answer to an **alias**, the port it used to have
//! (`/w/7781/ws` for the yard), so levels whose portals say `":7781"` and clients already at
//! `wss://vox.fail/w/7780/ws` keep working unchanged. `GET /` lists the worlds.
//! `/w/<id>/link` is a neighbouring world's link to world `<id>` (see vox-server's
//! neighbours.rs); it reaches only a running world, and never starts one.
//!
//! **On demand** (with an idle time, [`Options::idle`]): a world starts when the first
//! connection for it arrives, and is saved and stopped once nobody has played in it or watched
//! it for that long; the next connection starts it again. Worlds marked `keep` (the entry
//! worlds, such as the Void) start with the host and never stop. Without an idle time every
//! world starts with the host and runs until it stops.
//!
//! **Instances** (with [`Options::instances`]): the directory asks for a private copy of a
//! dungeon for a raid party (`POST /api/host/instance`, with the world secret). The copy starts
//! from the dungeon's level (a template), lives in memory only, and is thrown away once it has
//! been empty for a while or its time is up. Who may enter is the directory's business: it
//! gives tickets for an instance only to its party.
//! With [`Instances::releases`], an instance may instead be a session of a released world,
//! started from a snapshot the host pinned (release.rs).
//!
//! Phases 1, 3 and 4 of `docs/design/world-network.md`.

// No unwrap and no bare prints outside tests: errors are handled, and logs go through tracing (G2).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::print_stdout, clippy::print_stderr))]

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, RwLock, Weak,
        OnceLock,
        atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{Path, State, ws::WebSocketUpgrade},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::future::join_all;
use serde::Deserialize;
use tokio::sync::Mutex;
use vox_core::planet::{PlaceShape, Planet};
use vox_format::level::Level;
use vox_server::{Config, FarCache, Server};

mod packs;
mod release;
pub mod shard;
mod warm;
pub use warm::DEFAULT_WARM_MAX;
use warm::{busy, now_ms, stop_over_budget, WARM_LEASE};

/// A world's seed, read from disk: a world folder (`data/worlds/<id>/`) or a JSON level file
/// (`data/levels/<id>.json`). Where both exist the folder is preferred (ADR 0008 decision 12).
#[derive(Clone)]
pub enum Seed {
    Json(String),
    Folder(Arc<Level>),
}

impl Seed {
    /// Put this seed where a new world is filled from. The other kind is cleared, so a config
    /// can't seed from both.
    pub fn into_config(self, cfg: &mut Config) {
        match self {
            Seed::Json(text) => {
                cfg.seed = Some(text);
                cfg.seed_world = None;
            }
            Seed::Folder(level) => {
                cfg.seed = None;
                cfg.seed_world = Some(level);
            }
        }
    }
}

/// Where world `id` is seeded from: `explicit` when a `=<path>` named one (a file or a folder),
/// else `<game>/worlds/<id>/` when that is a folder, else `<game>/levels/<id>.json`.
pub fn seed_path(game: &std::path::Path, id: &str, explicit: Option<&std::path::Path>) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    let folder = game.join("worlds").join(id);
    if folder.is_dir() { folder } else { game.join("levels").join(format!("{id}.json")) }
}

/// Read the seed at `path`: a folder is read as a world folder, anything else as a JSON level.
/// The error names the path.
pub fn read_seed(path: &std::path::Path) -> Result<Seed, String> {
    if path.is_dir() {
        let level = Level::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Seed::Folder(Arc::new(level)))
    } else {
        std::fs::read_to_string(path).map(Seed::Json).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The config a world takes from the command line: what `vox-host` builds for each `--world`, for
/// each instance's template and for each atlas. The shared flags in `args` (`--max-players`,
/// `--max-watchers`, ...) go through here, so they reach every world the host makes. `db` is the
/// world's file (`:memory:` for none); call with the blocks file's text and the host's listen address.
pub fn hosted_config(db: impl Into<PathBuf>, palette: Vec<String>, blocks: &str, args: &[String], listen: &str) -> Result<Config, String> {
    // the far field's classes read the palette, so they are made before the palette moves into the config
    let far_classes = vox_core::octree::Classes::from_palette(&palette, blocks).unwrap_or_default();
    let mut cfg = Config::new(db, palette);
    cfg.block_size = vox_core::block_size(blocks)?;
    cfg.far_classes = far_classes;
    cfg.blocks_json = Some(blocks.to_string());
    vox_server::flags::apply(&mut cfg, args)?;
    vox_server::flags::listening(&mut cfg, listen, true);
    Ok(cfg)
}

/// A world's id: what goes in its path. Lower-case letters, digits, `-` and `_`, at most 64.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// One world to run: its id, the other names it answers to, its configuration, and whether it
/// always runs (`keep`) or only while it's used.
pub struct Spec {
    pub id: String,
    pub aliases: Vec<String>,
    pub cfg: Config,
    pub keep: bool,
}

/// How the host runs its worlds.
#[derive(Default)]
pub struct Options {
    /// stop a world (not a `keep` one) after this long unused; None: every world always runs
    pub idle: Option<Duration>,
    /// make instances when the directory asks; None: no instances here
    pub instances: Option<Instances>,
    /// big maps made of tiles, each tile a world made on its first visit
    pub atlases: Vec<Atlas>,
    /// this host's shard (`--shard`; shard.rs): it holds only the worlds of its shard. None: all.
    pub shard: Option<shard::Shard>,
}

/// What the operator's support bundle (`GET /api/host/support-bundle`) is built from: the folder
/// the crash records are in (the host's data folder), the world secret that guards the route, and
/// the command line this host was started with (its secrets are removed from the bundle).
pub struct Support {
    pub data: PathBuf,
    pub secret: String,
    pub args: Vec<String>,
}

/// A big map of tiles (`docs/design/world-network.md`, *The atlas*): tile `(i, j)` is the
/// world `atlas-<name>-<i>-<j>`, made the first time someone goes there, its ground generated
/// from the seed, kept in `<data>/atlas-<name>/<i>-<j>.db`, and stopped when idle like any.
pub struct Atlas {
    pub name: String,
    pub seed: u64,
    /// tiles east to west, north to south
    pub size: [i32; 2],
    /// what a tile's world is configured from (the shared flags); its name, database and
    /// ground are its own
    pub base: Config,
    /// where the tiles are kept
    pub data: PathBuf,
    /// snapshots next to each tile's database
    pub snapshots: bool,
    /// the planet this atlas maps, when it is one (a planet folder given as `--world`): the tiles
    /// take its ground and places, and `name`, `seed` and `size` come from it
    pub planet: Option<Arc<Planet>>,
    /// the places set into the planet's ground, each with its level, in the order `world.ron` lists them
    pub places: Vec<(PlaceShape, Arc<Level>)>,
    /// the tile a planet's names lead to: its first place's tile
    pub landing: Option<[i32; 2]>,
    /// the names that mean the landing tile: the planet's id and its old port (`@<port>`); empty
    /// for a plain atlas
    pub aliases: Vec<String>,
    /// keep the landing tile running with the worlds (`--keep <planet>`)
    pub keep: bool,
}

impl Atlas {
    /// The world for `id`, if it's one of this atlas's tiles. A planet's tiles take the planet's
    /// ground and places; the landing tile is kept when the atlas says so.
    fn world(&self, id: &str) -> Option<World> {
        let tile = match &self.planet {
            Some(p) => vox_core::terrain::Tile::of_planet(id, &self.name, p.clone())?,
            None => vox_core::terrain::Tile::from_id(id, &self.name, self.seed, self.size)?,
        };
        let dir = self.data.join(format!("atlas-{}", self.name));
        let mut cfg = self.base.clone();
        cfg.name = id.to_string();
        cfg.db = dir.join(format!("{}-{}.db", tile.at[0], tile.at[1]));
        cfg.tile_dir = Some(dir.clone());
        cfg.snapshots = self.snapshots.then(|| dir.join(format!("{}-{}.db.snapshots", tile.at[0], tile.at[1])));
        cfg.seed = None;
        cfg.seed_world = None;
        cfg.level = format!("atlas-{}", self.name);
        cfg.places = self.places.clone();
        let keep = self.keep && self.landing == Some(tile.at);
        cfg.tile = Some(tile);
        Some(World::new(id.to_string(), vec![], keep, None, cfg))
    }

    /// The file listing the tiles made on this atlas: `<data>/atlas-<name>.db`.
    fn list_path(&self) -> PathBuf {
        self.data.join(format!("atlas-{}.db", self.name))
    }

    /// Lists a tile as made. start.sh restores each listed tile from R2 after a restart, so a
    /// tile missing from the list would be lost with the disk.
    fn record(&self, id: &str) -> Result<(), String> {
        let db = rusqlite::Connection::open(self.list_path()).map_err(|e| e.to_string())?;
        db.execute("CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)", []).map_err(|e| e.to_string())?;
        let made = SystemTime::now().duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok()).unwrap_or(0);
        db.execute("INSERT OR IGNORE INTO tiles (id, made) VALUES (?1, ?2)", rusqlite::params![id, made]).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// The ids of the tiles in a tile list (`<data>/atlas-<name>.db`), in order. Opened read-only, so
/// a missing list is an error rather than a new empty one.
pub fn list_tiles(path: &std::path::Path) -> Result<Vec<String>, String> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut stmt = db.prepare("SELECT id FROM tiles ORDER BY id").map_err(|e| e.to_string())?;
    let ids = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    Ok(ids)
}

/// The tiles of a planet that keep no settlements (`docs/design/planet-settlements.md`, section 5):
/// the tiles made before settlements existed, which must not get a building cut at a stored chunk.
/// The table `settlement_skip` in the tile list is filled once, from the table `tiles`, the first
/// time it is made; later starts only read it, so a tile made after that is not skipped. A list
/// that can't be read is an error, and the caller turns settlements off rather than guess.
pub fn load_settlement_skip(path: &std::path::Path) -> Result<Vec<[i32; 2]>, String> {
    let mut db = rusqlite::Connection::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // the same table `Atlas::record` makes, so a fresh list is one this build can fill
    db.execute("CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)", []).map_err(|e| e.to_string())?;
    let existed: bool = db
        .query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'settlement_skip')", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if !existed {
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute("CREATE TABLE settlement_skip (i INTEGER, j INTEGER, PRIMARY KEY (i, j))", []).map_err(|e| e.to_string())?;
        let ids = {
            let mut stmt = tx.prepare("SELECT id FROM tiles").map_err(|e| e.to_string())?;
            stmt.query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        };
        for id in ids {
            match tile_of_id(&id) {
                Some([i, j]) => {
                    tx.execute("INSERT OR IGNORE INTO settlement_skip (i, j) VALUES (?1, ?2)", rusqlite::params![i, j]).map_err(|e| e.to_string())?;
                }
                None => tracing::warn!("vox-host: {}: the tile {id} has no tile index; it keeps no settlement skip", path.display()),
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    let mut stmt = db.prepare("SELECT i, j FROM settlement_skip ORDER BY i, j").map_err(|e| e.to_string())?;
    let tiles = stmt
        .query_map([], |r| Ok([r.get::<_, i32>(0)?, r.get::<_, i32>(1)?]))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(tiles)
}

/// The tile index an id names: `atlas-<name>-<i>-<j>` (`vox_core::terrain::tile_id`). The name may
/// hold dashes; the last two parts are the indices.
fn tile_of_id(id: &str) -> Option<[i32; 2]> {
    let mut parts = id.rsplitn(3, '-');
    let j = parts.next()?.parse().ok()?;
    let i = parts.next()?.parse().ok()?;
    Some([i, j])
}

/// Making instances of dungeons.
pub struct Instances {
    /// what an instance's world is configured from (the shared flags: sign-in, the directory);
    /// its name, level and seed are the instance's own, and it keeps nothing on disk
    pub base: Config,
    /// the dungeons' levels: a folder `<templates>/<template>/` (a world folder), else
    /// `<templates>/<template>.json`
    pub templates: PathBuf,
    /// what the directory shows to ask for one (the world secret)
    pub secret: String,
    /// an instance empty this long is thrown away
    pub idle: Duration,
    /// at most this many instances at once
    pub most: usize,
    /// players in one instance at most (a raid party's size)
    pub players: usize,
    /// where worlds' released snapshots are pinned (`<releases>/<world>/`, never pruned), and
    /// sessions of them started (release.rs). None: no releases here.
    pub releases: Option<PathBuf>,
}

/// How often idle worlds are looked for.
const IDLE_CHECK: Duration = Duration::from_secs(15);
/// The longest an instance may be asked to last.
const LONGEST_INSTANCE: Duration = Duration::from_secs(4 * 3600);

struct World {
    id: String,
    aliases: Vec<String>,
    keep: bool,
    /// an instance: thrown away when it stops, and stopped by this time at the latest
    ends: Option<Instant>,
    /// what it starts from, each time it starts
    cfg: Config,
    /// running, and when it was last in use; None: stopped
    slot: Mutex<Option<(Server, Instant)>>,
    /// an instance that has stopped: gone for good, never started again
    gone: AtomicBool,
    /// [`STOPPED`], [`STARTING`] or [`RUNNING`], for what doorways to it show (read without
    /// waiting on `slot`, which a start holds)
    state: AtomicU8,
    /// when a doorway last woke it: a wake is tried at most every [`WAKE_EVERY`] (players near a
    /// doorway look at it every second)
    woken: std::sync::Mutex<Option<Instant>>,
    /// unix ms until which a doorway's lease keeps it running (`HostWays::warm`); 0: none
    warm_until: AtomicU64,
}

/// The least time between two wakes of one world from its doorways.
const WAKE_EVERY: Duration = Duration::from_secs(30);
/// Puts a world back to stopped if its start doesn't finish (the connection that started it went
/// away and its future was dropped mid-start), so doorways don't show it waking for ever.
struct Starting<'a>(&'a AtomicU8, bool);

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        if !self.1 {
            self.0.store(STOPPED, Ordering::Release);
        }
    }
}

const STOPPED: u8 = 0;
const STARTING: u8 = 1;
const RUNNING: u8 = 2;

impl World {
    fn new(id: String, aliases: Vec<String>, keep: bool, ends: Option<Instant>, cfg: Config) -> World {
        World { id, aliases, keep, ends, cfg, slot: Mutex::new(None), gone: AtomicBool::new(false), state: AtomicU8::new(STOPPED), woken: std::sync::Mutex::new(None), warm_until: AtomicU64::new(0) }
    }

    /// What doorways to it show.
    fn way(&self) -> vox_server::doors::Way {
        use vox_server::doors::Way;
        if self.gone.load(Ordering::Acquire) {
            return Way::Absent;
        }
        match self.state.load(Ordering::Acquire) {
            RUNNING => Way::Running,
            STARTING => Way::Starting,
            _ => Way::Stopped,
        }
    }

    /// The world, started if it wasn't, and marked in use now.
    async fn ensure(&self) -> Result<Server, String> {
        let mut slot = self.slot.lock().await;
        if let Some((server, used)) = slot.as_mut() {
            *used = Instant::now();
            return Ok(server.clone());
        }
        if self.gone.load(Ordering::Acquire) {
            return Err("that instance is over".into());
        }
        let began = std::time::Instant::now();
        let cfg = self.cfg.clone();
        self.state.store(STARTING, Ordering::Release);
        let mut starting = Starting(&self.state, false);
        // its packs are in place before it opens; a failure returns here, and the guard puts it back to stopped
        packs::ready(&cfg).await?;
        // opening its database and loading its chunks is blocking work
        let server = tokio::task::spawn_blocking(move || Server::start(cfg)).await.map_err(|e| e.to_string())??;
        self.state.store(RUNNING, Ordering::Release);
        starting.1 = true;
        tracing::info!("vox-host: started {} in {} ms", self.id, began.elapsed().as_millis());
        *slot = Some((server.clone(), Instant::now()));
        Ok(server)
    }

    /// Stop it if nobody has used it for `idle`, or (an instance) its time is up. Returns
    /// whether it stopped.
    async fn stop_if_done(&self, idle: Duration) -> bool {
        let mut slot = self.slot.lock().await;
        let Some((server, used)) = slot.as_mut() else { return false };
        let over = self.ends.is_some_and(|e| Instant::now() >= e);
        if !over {
            if busy(server).await {
                *used = Instant::now();
                return false;
            }
            // a lease keeps an empty world running for its doorways (`HostWays::warm`)
            if used.elapsed() < idle || self.leased() {
                return false;
            }
        }
        let (server, _) = slot.take().expect("running");
        if self.ends.is_some() {
            self.gone.store(true, Ordering::Release);
        }
        // held while saving, so a connection arriving now waits and then starts it afresh
        self.state.store(STOPPED, Ordering::Release);
        server.shutdown().await;
        tracing::info!("vox-host: stopped {} ({})", self.id, if over { "its time is up" } else { "unused" });
        true
    }

    async fn stop(&self) {
        if let Some((server, _)) = self.slot.lock().await.take() {
            self.state.store(STOPPED, Ordering::Release);
            server.shutdown().await;
        }
    }

    async fn running(&self) -> Option<Server> {
        self.slot.lock().await.as_ref().map(|(s, _)| s.clone())
    }
}

/// The host as its worlds see it, without keeping it alive.
struct WeakHost {
    worlds: Weak<RwLock<Worlds>>,
    instances: Option<Weak<Instances>>,
    atlases: Weak<Vec<Atlas>>,
    warm_max: Arc<AtomicUsize>,
    shard: Option<shard::Shard>,
}

/// What a world asks its host about the others (ADR 0004 decision 12): whether a world by that
/// name is running, starting or stopped, and waking a stopped one.
struct HostWays {
    host: OnceLock<WeakHost>,
    /// worlds ask from their own threads; a wake runs on the host's runtime
    handle: tokio::runtime::Handle,
}

impl HostWays {
    fn host(&self) -> Option<Host> {
        let h = self.host.get()?;
        Some(Host {
            worlds: h.worlds.upgrade()?,
            instances: match &h.instances {
                Some(i) => Some(i.upgrade()?),
                None => None,
            },
            atlases: h.atlases.upgrade()?,
            support: None,
            warm_max: h.warm_max.clone(),
            shard: h.shard,
        })
    }
}

impl vox_server::doors::Ways for HostWays {
    fn way(&self, name: &str) -> vox_server::doors::Way {
        use vox_server::doors::Way;
        let Some(host) = self.host() else { return Way::Absent };
        // another shard's world is started by its own host; a doorway to it shows it running
        if !host.owns(name) {
            return Way::Running;
        }
        match host.world(name) {
            Some(w) => w.way(),
            // a tile not made yet is made (and started) on its first visit
            None if host.is_tile(name) => Way::Stopped,
            None => Way::Absent,
        }
    }

    fn warm(&self, name: &str) {
        let Some(host) = self.host() else { return };
        let Some(w) = host.world_or_tile(name) else { return };
        // an instance is made only by the directory and keeps its own time, so it gets no lease
        if w.ends.is_none() {
            let until = now_ms().saturating_add(u64::try_from(WARM_LEASE.as_millis()).unwrap_or(u64::MAX));
            w.warm_until.store(until, Ordering::Release);
        }
        // a stopped world starts as a wake does, and is throttled the same way
        self.wake(name);
    }

    fn wake(&self, name: &str) {
        let Some(host) = self.host() else { return };
        // an instance is made only by the directory, for a party; nothing else is woken twice
        let Some(w) = host.world_or_tile(name).filter(|w| w.ends.is_none() && w.way() == vox_server::doors::Way::Stopped) else { return };
        {
            let mut woken = w.woken.lock().unwrap_or_else(|e| e.into_inner());
            if woken.is_some_and(|t| t.elapsed() < WAKE_EVERY) {
                return;
            }
            *woken = Some(Instant::now());
        }
        self.handle.spawn(async move {
            if let Err(e) = w.ensure().await {
                tracing::warn!("vox-host: couldn't wake {}: {e}", w.id);
            }
        });
    }
}

/// The worlds by name (ids and aliases), and in the order they came.
#[derive(Default)]
struct Worlds {
    order: Vec<Arc<World>>,
    names: HashMap<String, Arc<World>>,
}

/// The worlds. Clone it freely; [`Host::shutdown`] saves and stops them all.
#[derive(Clone)]
pub struct Host {
    worlds: Arc<RwLock<Worlds>>,
    instances: Option<Arc<Instances>>,
    atlases: Arc<Vec<Atlas>>,
    support: Option<Arc<Support>>,
    warm_max: Arc<AtomicUsize>,
    shard: Option<shard::Shard>,
}

impl Host {
    /// Gives the host its operator's support route (`GET /api/host/support-bundle`), when `support`
    /// is Some. Set it before [`Host::router`]; the route is not in a router made before.
    pub fn with_support(mut self, support: Option<Support>) -> Host {
        self.support = support.map(Arc::new);
        self
    }

    /// Sets the warm budget (`--warm-max`), read at each check, so it may be set after the start.
    pub fn with_warm_max(self, n: usize) -> Host {
        self.warm_max.store(n, Ordering::Relaxed);
        self
    }

    /// Check the ids and aliases, then start the worlds that start now: all of them without an
    /// idle time, only the `keep` ones with one (the rest start when first asked for, and stop
    /// after the idle time unused). If one can't start, the ones already started are stopped
    /// again (and saved) and the error names the world. Call from inside a tokio runtime.
    pub async fn start(specs: Vec<Spec>, options: Options) -> Result<Host, String> {
        let mut seen = HashSet::new();
        // an atlas's aliases (a planet's id and its old port) name its landing tile, so they count
        // as names of worlds too
        let names = specs.iter().flat_map(|s| std::iter::once(&s.id).chain(&s.aliases)).chain(options.atlases.iter().flat_map(|a| a.aliases.iter()));
        for n in names {
            if !valid_id(n) {
                return Err(format!("\"{n}\" can't name a world: lower-case letters, digits, - and _ only"));
            }
            if !seen.insert(n.clone()) {
                return Err(format!("two worlds are called \"{n}\""));
            }
        }
        let idle = options.idle;
        let shard = options.shard;
        // every world (and every tile and instance made later) can ask the host about the
        // others, for what its doorways show; the host is filled in once it exists
        let ways = Arc::new(HostWays { host: OnceLock::new(), handle: tokio::runtime::Handle::current() });
        let dyn_ways: Arc<dyn vox_server::doors::Ways> = ways.clone();
        let mut worlds = Worlds::default();
        // a world of another shard is not made here (shard.rs)
        for mut s in specs.into_iter().filter(|s| shard::owned(&s.id, shard)) {
            s.cfg.ways = Some(dyn_ways.clone());
            s.cfg.shard = shard;
            let w = Arc::new(World::new(s.id, s.aliases, s.keep || idle.is_none(), None, s.cfg));
            for n in std::iter::once(&w.id).chain(&w.aliases) {
                worlds.names.insert(n.clone(), w.clone());
            }
            worlds.order.push(w);
        }
        for a in &options.atlases {
            if !a.name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) || a.name.is_empty() || a.size.iter().any(|&n| !(1..=100_000).contains(&n)) {
                return Err(format!("atlas \"{}\": a name of lower-case letters and digits, and a size of 1 to 100000 tiles each way", a.name));
            }
        }
        let mut atlases = options.atlases;
        // one far-tile cache for the whole host: its entries are keyed by planet, so planets never mix
        let far_cache = FarCache::host();
        for a in &mut atlases {
            a.base.ways = Some(dyn_ways.clone());
            a.base.shard = shard;
            a.base.far_cache = Some(far_cache.clone());
            // one sky for a planet's tiles: each tile would otherwise make its own from the planet
            // (`vox_server` world.rs, `planet_sky`); the sky's values are the same either way
            if let Some(p) = &a.planet {
                a.base.sky = Some(Arc::new(vox_core::planet::Formula { planet: p.clone() }));
            }
        }
        let instances = options.instances.map(|mut i| {
            i.base.ways = Some(dyn_ways.clone());
            i.base.shard = shard;
            if let Some(r) = &i.releases {
                release::forget_all(r);
            }
            Arc::new(i)
        });
        let host = Host { worlds: Arc::new(RwLock::new(worlds)), instances, atlases: Arc::new(atlases), support: None, warm_max: Arc::new(AtomicUsize::new(DEFAULT_WARM_MAX)), shard };
        let _ = ways.host.set(WeakHost {
            worlds: Arc::downgrade(&host.worlds),
            instances: host.instances.as_ref().map(Arc::downgrade),
            atlases: Arc::downgrade(&host.atlases),
            warm_max: host.warm_max.clone(),
            shard,
        });
        // a planet's landing tile, when it is kept, is made now and kept with the worlds below
        let kept: Vec<String> = host.atlases.iter().filter(|a| a.keep).filter_map(|a| a.landing.map(|at| vox_core::terrain::tile_id(&a.name, at))).collect();
        for id in kept {
            host.world_or_tile(&id);
        }
        for w in host.all().into_iter().filter(|w| w.keep) {
            // a world whose packs can't be had stays stopped, with its reason logged; the others start
            if let Err(e) = packs::ready(&w.cfg).await {
                tracing::warn!("vox-host: \"{}\" not started: {e}", w.id);
                continue;
            }
            if let Err(e) = w.ensure().await {
                host.shutdown().await;
                return Err(format!("world \"{}\": {e}", w.id));
            }
        }
        if idle.is_some() || host.instances.is_some() {
            let instance_idle = host.instances.as_ref().map(|i| i.idle);
            tokio::spawn(look_after(Arc::downgrade(&host.worlds), idle, instance_idle, host.warm_max.clone()));
        }
        Ok(host)
    }

    /// The routes: `/w/<name>/ws`, `/w/<name>/link`, `/w/<name>/`, `GET /` listing the worlds, and (with
    /// instances) `POST /api/host/instance` for the directory.
    pub fn router(&self) -> Router {
        let mut r = Router::new().route("/", get(list)).route("/w/{name}/", get(status)).route("/w/{name}/ws", get(connect)).route("/w/{name}/link", get(link));
        if self.instances.is_some() {
            r = r.route("/api/host/instance", post(make_instance)).route("/api/host/release", post(release::pin));
        }
        if self.support.is_some() {
            r = r.route("/api/host/support-bundle", get(support_bundle)).route("/api/host/stats", get(host_stats));
        }
        // liveness for the front end and the operator; it says nothing about the worlds
        r = r.route("/healthz", get(healthz));
        r.with_state(self.clone())
    }

    /// The ids of the worlds, in the order they were given (instances after).
    pub fn ids(&self) -> Vec<String> {
        self.all().iter().map(|w| w.id.clone()).collect()
    }

    /// The ids of the worlds running now.
    pub async fn running(&self) -> Vec<String> {
        let mut out = Vec::new();
        for w in self.all() {
            if w.running().await.is_some() {
                out.push(w.id.clone());
            }
        }
        out
    }

    /// Save every running world and stop them, all at once.
    pub async fn shutdown(&self) {
        join_all(self.all().iter().map(|w| w.stop())).await;
    }

    fn all(&self) -> Vec<Arc<World>> {
        self.worlds.read().unwrap_or_else(|e| e.into_inner()).order.clone()
    }

    /// The name a request means: an alias of an atlas (a planet's id, or its old port) leads to
    /// its landing tile. Any other name is itself.
    fn resolve(&self, name: &str) -> String {
        self.atlases
            .iter()
            .find(|a| a.aliases.iter().any(|n| n == name))
            .and_then(|a| a.landing.map(|at| vox_core::terrain::tile_id(&a.name, at)))
            .unwrap_or_else(|| name.to_string())
    }

    fn world(&self, name: &str) -> Option<Arc<World>> {
        let name = self.resolve(name);
        self.worlds.read().unwrap_or_else(|e| e.into_inner()).names.get(&name).cloned()
    }

    /// A world by name, or (the first time it's asked for) a tile of an atlas, made now. A tile
    /// made here is added to its atlas's list.
    fn world_or_tile(&self, name: &str) -> Option<Arc<World>> {
        let name = self.resolve(name);
        // a tile of another shard is never made here
        if !self.owns(&name) {
            return None;
        }
        if let Some(w) = self.world(&name) {
            return Some(w);
        }
        let (atlas, made) = self.atlases.iter().find_map(|a| Some((a, a.world(&name)?)))?;
        if let Some(dir) = made.cfg.db.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let w = {
            let mut ws = self.worlds.write().unwrap_or_else(|e| e.into_inner());
            // asked for twice at once: the first one made it
            if let Some(w) = ws.names.get(&name) {
                return Some(w.clone());
            }
            let w = Arc::new(made);
            ws.names.insert(name.clone(), w.clone());
            ws.order.push(w.clone());
            w
        };
        // outside the lock: it's a file write
        if let Err(e) = atlas.record(&name) {
            tracing::warn!("vox-host: couldn't list tile {name}: {e}");
        }
        Some(w)
    }

    /// Is this the name of an atlas's tile (made or not)?
    fn is_tile(&self, name: &str) -> bool {
        let name = self.resolve(name);
        self.owns(&name) && self.atlases.iter().any(|a| vox_core::terrain::Tile::from_id(&name, &a.name, a.seed, a.size).is_some())
    }
}

/// Every so often: stop what's unused (worlds after `idle`, instances after `instance_idle` or
/// when their time is up), then hold the warm budget, and forget stopped instances. Ends with the host.
async fn look_after(worlds: Weak<RwLock<Worlds>>, idle: Option<Duration>, instance_idle: Option<Duration>, warm_max: Arc<AtomicUsize>) {
    let every = [idle, instance_idle].into_iter().flatten().min().unwrap_or(IDLE_CHECK).min(IDLE_CHECK);
    loop {
        tokio::time::sleep(every).await;
        let Some(worlds) = worlds.upgrade() else { break };
        let all = worlds.read().unwrap_or_else(|e| e.into_inner()).order.clone();
        for w in all.iter().cloned() {
            let limit = if w.ends.is_some() { instance_idle } else if w.keep { None } else { idle };
            let Some(limit) = limit else { continue };
            if w.stop_if_done(limit).await && w.ends.is_some() {
                let mut ws = worlds.write().unwrap_or_else(|e| e.into_inner());
                ws.order.retain(|o| !Arc::ptr_eq(o, &w));
                ws.names.remove(&w.id);
                drop(ws);
                release::forget(&w.cfg);
            }
        }
        // without idle-stop nothing is ever stopped for being unused, so the budget does nothing
        if idle.is_some() {
            stop_over_budget(&all, warm_max.load(Ordering::Relaxed)).await;
        }
    }
}

/// Starts `w` (`World::ensure`) on a task of its own. Dropping the handle does not stop it: a client
/// that gives up waiting (its request is dropped) must not cancel the start, or the world goes back
/// to stopped and the next client starts it all over. The start still ends by its own guard.
fn start_detached(w: Arc<World>) -> tokio::task::JoinHandle<Result<Server, String>> {
    tokio::spawn(async move { w.ensure().await })
}

async fn connect(State(host): State<Host>, Path(name): Path<String>, ws: WebSocketUpgrade) -> Response {
    let Some(w) = host.world_or_tile(&name) else { return StatusCode::NOT_FOUND.into_response() };
    let started = match start_detached(w.clone()).await {
        Ok(started) => started,
        Err(e) => Err(e.to_string()),
    };
    match started {
        Ok(server) => server.accept(ws),
        // a stopped instance is gone, not asleep: it doesn't start again
        Err(_) if w.gone.load(Ordering::Acquire) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::warn!("vox-host: can't start {}: {e}", w.id);
            (StatusCode::SERVICE_UNAVAILABLE, "that world can't be opened just now").into_response()
        }
    }
}

/// A neighbour's link to a world. Only a running world takes one: a link that started its
/// neighbours would wake them in a chain across a whole atlas, and keep idle worlds from
/// stopping. The dialler tries again (with backoff) until the world is running.
async fn link(State(host): State<Host>, Path(name): Path<String>, ws: WebSocketUpgrade) -> Response {
    let Some(w) = host.world(&name) else { return StatusCode::NOT_FOUND.into_response() };
    match w.running().await {
        Some(server) => server.accept_link(ws),
        None => (StatusCode::SERVICE_UNAVAILABLE, "that world isn't running").into_response(),
    }
}

/// A world's status, without starting it.
async fn status(State(host): State<Host>, Path(name): Path<String>) -> Response {
    // the planet's name shows as its landing tile's
    let name = host.resolve(&name);
    let Some(w) = host.world(&name) else {
        // a tile nobody has been to yet: there, but not made
        if host.is_tile(&name) {
            return Json(serde_json::json!({ "world": name, "running": false })).into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    };
    let stopped = || Json(serde_json::json!({ "world": w.id, "running": false })).into_response();
    let Some(server) = w.running().await else { return stopped() };
    match server.status().await {
        Some(s) => Json(serde_json::json!({
            "world": s.world, "players": s.players, "blocks": s.blocks, "seq": s.seq, "running": true,
        }))
        .into_response(),
        None => stopped(),
    }
}

async fn list(State(host): State<Host>) -> Json<serde_json::Value> {
    let mut worlds = Vec::new();
    for w in host.all() {
        let s = match w.running().await {
            Some(server) => server.status().await,
            None => None,
        };
        worlds.push(serde_json::json!({
            "id": w.id,
            "aliases": w.aliases,
            "keep": w.keep,
            "instance": w.ends.is_some(),
            "running": s.is_some(),
            "players": s.as_ref().map_or(0, |s| s.players.len()),
        }));
    }
    Json(serde_json::json!({ "worlds": worlds }))
}

#[derive(Deserialize)]
struct Make {
    /// the instance's id (the directory makes it: `<template>-<random>`)
    id: String,
    /// the dungeon it's a copy of; or, for a session of a released world, `world` and `release`
    #[serde(default)]
    template: Option<String>,
    /// a session's world (release.rs)
    #[serde(default)]
    world: Option<String>,
    /// the root of the world's pinned snapshot a session starts from
    #[serde(default)]
    release: Option<String>,
    /// a session's players at most (capped at its world's); a dungeon's are the host's
    /// `--instance-players`
    #[serde(default)]
    players: Option<usize>,
    /// how long it may last
    minutes: u32,
    /// make it if it isn't there (false: only say whether it is; 410 if not)
    #[serde(default = "yes")]
    make: bool,
}

fn yes() -> bool {
    true
}

/// The directory asks for an instance. Already there: fine. Otherwise it's made from the
/// template and started, unless the directory only asked whether it's there (`make: false`:
/// 410 Gone, so it can count a fresh copy against the party's limit before asking again).
async fn make_instance(State(host): State<Host>, h: HeaderMap, Json(m): Json<Make>) -> Response {
    let Some(inst) = &host.instances else { return StatusCode::NOT_FOUND.into_response() };
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !given.is_some_and(|g| same(g.trim(), &inst.secret)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !valid_id(&m.id) || m.template.as_deref().is_some_and(|t| !valid_id(t)) {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    if let Some(w) = host.world(&m.id) {
        return if w.ends.is_some() {
            Json(serde_json::json!({ "id": m.id, "made": false })).into_response()
        } else {
            (StatusCode::CONFLICT, "that's a world, not an instance").into_response()
        };
    }
    if !m.make {
        return (StatusCode::GONE, "not here").into_response();
    }
    let cfg = match (&m.template, &m.release, &inst.releases) {
        (Some(template), None, _) => match dungeon(inst, &m.id, template) {
            Ok(cfg) => cfg,
            Err(r) => return *r,
        },
        (None, Some(release), Some(releases)) => match release::session_config(&host, releases, &m.id, m.world.as_deref(), release, m.players).await {
            Ok(cfg) => cfg,
            Err(r) => return *r,
        },
        (None, Some(_), None) => return (StatusCode::NOT_FOUND, "no releases here").into_response(),
        _ => return (StatusCode::BAD_REQUEST, "a template or a release").into_response(),
    };
    let what = m.template.clone().or(m.world.clone()).unwrap_or_default();
    let lasts = Duration::from_secs(u64::from(m.minutes) * 60).min(LONGEST_INSTANCE);
    let w = Arc::new(World::new(m.id.clone(), vec![], false, Some(Instant::now() + lasts), cfg));
    {
        let mut ws = host.worlds.write().unwrap_or_else(|e| e.into_inner());
        // asked twice at once: the first one made it
        let refused = if ws.names.contains_key(&m.id) {
            Some(Json(serde_json::json!({ "id": m.id, "made": false })).into_response())
        } else if ws.order.iter().filter(|o| o.ends.is_some()).count() >= inst.most {
            Some((StatusCode::SERVICE_UNAVAILABLE, "no room for another instance just now").into_response())
        } else {
            ws.names.insert(m.id.clone(), w.clone());
            ws.order.push(w.clone());
            None
        };
        if let Some(r) = refused {
            drop(ws);
            release::forget(&w.cfg);
            return r;
        }
    }
    if let Err(e) = w.ensure().await {
        {
            let mut ws = host.worlds.write().unwrap_or_else(|e| e.into_inner());
            ws.order.retain(|o| !Arc::ptr_eq(o, &w));
            ws.names.remove(&m.id);
        }
        release::forget(&w.cfg);
        tracing::warn!("vox-host: can't start instance {}: {e}", m.id);
        return (StatusCode::SERVICE_UNAVAILABLE, "that world can't be opened just now").into_response();
    }
    tracing::info!("vox-host: made instance {} of {what} for {} min", m.id, lasts.as_secs() / 60);
    Json(serde_json::json!({ "id": m.id, "made": true })).into_response()
}

/// What a dungeon's instance starts from: the host's instance config and the dungeon's level, in
/// memory. An error is the answer to give.
fn dungeon(inst: &Instances, id: &str, template: &str) -> Result<Config, Box<Response>> {
    // a world folder first (ADR 0008 decision 12), else the JSON level; the template is a valid
    // id (checked by the caller), so neither path leaves the templates folder
    let folder = inst.templates.join(template);
    let path = if folder.is_dir() { folder } else { inst.templates.join(format!("{template}.json")) };
    let seed = match read_seed(&path) {
        Ok(s) => s,
        Err(e) => {
            // a broken folder looks like a missing dungeon to the directory, so say which here
            if path.is_dir() {
                tracing::info!("vox-host: dungeon {template}: {e}");
            }
            return Err(Box::new((StatusCode::NOT_FOUND, "no such dungeon").into_response()));
        }
    };
    let mut cfg = inst.base.clone();
    cfg.name = id.to_string();
    cfg.db = ":memory:".into();
    cfg.snapshots = None;
    seed.into_config(&mut cfg);
    cfg.level = template.to_string();
    cfg.max_players = inst.players;
    Ok(cfg)
}

/// The operator's support bundle (docs/design/support-bundles.md, step S5): the host's crash
/// records and its command line with the secrets removed, as a zip. Guarded by the world secret
/// like the other `/api/host` routes; the edge refuses `/api/host/` from outside. Nothing of a
/// world's players is in it.
async fn support_bundle(State(host): State<Host>, h: HeaderMap) -> Response {
    let Some(sup) = host.support.clone() else { return StatusCode::NOT_FOUND.into_response() };
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !given.is_some_and(|g| same(g.trim(), &sup.secret)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    // reading the folder is file work: it runs off the async workers
    let built = tokio::task::spawn_blocking(move || vox_support::server::bundle_bytes(&sup.data, vox_core::wire::PROTOCOL, &sup.args)).await;
    match built {
        Ok(Ok(bytes)) => (
            [(header::CONTENT_TYPE, "application/zip"), (header::CONTENT_DISPOSITION, "attachment; filename=\"vox-host-support.zip\"")],
            bytes,
        )
            .into_response(),
        Ok(Err(e)) => {
            tracing::warn!("vox-host: the support bundle could not be made: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The running worlds' stats (`Server::stats`), as `{"worlds": [...]}`, guarded by the world secret like
/// the support bundle. A world that has just started may not be listed yet: its stats come at its first
/// tick. Nothing names a player; see `vox_server::Stats`.
async fn host_stats(State(host): State<Host>, h: HeaderMap) -> Response {
    let Some(sup) = host.support.clone() else { return StatusCode::NOT_FOUND.into_response() };
    let given = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !given.is_some_and(|g| same(g.trim(), &sup.secret)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut worlds = Vec::new();
    for w in host.all() {
        if let Some(s) = w.running().await
            && let Some(st) = s.stats()
        {
            worlds.push(st.to_json());
        }
    }
    Json(serde_json::json!({ "worlds": worlds })).into_response()
}

/// Liveness: `200 ok` while the process answers. A load balancer or the operator's check reads this.
async fn healthz() -> &'static str {
    "ok"
}

/// Compare two secrets in time that doesn't depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first start copies the tiles made so far into `settlement_skip`; a tile made after that
    /// is not added, on this start or the next (planet-settlements.md, section 5).
    #[test]
    fn settlement_skip_copies_the_made_tiles_once() {
        let dir = std::env::temp_dir().join(format!("vox-host-skip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atlas-home.db");
        let made = |id: &str| {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute("CREATE TABLE IF NOT EXISTS tiles (id TEXT PRIMARY KEY, made INTEGER NOT NULL)", []).unwrap();
            db.execute("INSERT OR IGNORE INTO tiles (id, made) VALUES (?1, 0)", [id]).unwrap();
        };
        made("atlas-home-0-0");
        made("atlas-home-3-1");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        made("atlas-home-2-2");
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        assert_eq!(load_settlement_skip(&path).unwrap(), vec![[0, 0], [3, 1]]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A list that doesn't exist yet gets an empty skip list, and a tile made after that is not
    /// copied in. A file that isn't a database is an error (the caller then keeps settlements off).
    #[test]
    fn settlement_skip_of_a_fresh_or_broken_list() {
        let dir = std::env::temp_dir().join(format!("vox-host-skip-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atlas-home.db");
        assert!(load_settlement_skip(&path).unwrap().is_empty());
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute("INSERT INTO tiles (id, made) VALUES ('atlas-home-1-1', 0)", []).unwrap();
        }
        assert!(load_settlement_skip(&path).unwrap().is_empty());
        let broken = dir.join("atlas-broken.db");
        std::fs::write(&broken, "not a database").unwrap();
        assert!(load_settlement_skip(&broken).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tile_ids_give_their_indices() {
        assert_eq!(tile_of_id("atlas-home-3-1"), Some([3, 1]));
        assert_eq!(tile_of_id("atlas-my-world-12-0"), Some([12, 0]));
        assert_eq!(tile_of_id("atlas-home-x-1"), None);
        assert_eq!(tile_of_id("atlas-home"), None);
    }

    #[test]
    fn ids() {
        for ok in ["void", "yard", "7781", "crypt-2", "a_b"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", "Void", "../x", "a/b", "a b", "a~b", &"x".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    /// The tiles of an atlas (and so of a planet) all hold the host's one far-tile cache.
    #[tokio::test(flavor = "multi_thread")]
    async fn tiles_share_one_far_cache() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let dir = std::env::temp_dir().join(format!("vox-host-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let atlas = Atlas { name: "earth".into(), seed: 1, size: [2, 1], base, data: dir.clone(), snapshots: false, planet: None, places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let options = Options { idle: Some(Duration::from_secs(60)), atlases: vec![atlas], ..Default::default() };
        let host = Host::start(Vec::new(), options).await.unwrap();
        let a = host.world_or_tile("atlas-earth-0-0").expect("tile 0,0");
        let b = host.world_or_tile("atlas-earth-1-0").expect("tile 1,0");
        let (ca, cb) = (a.cfg.far_cache.as_ref().expect("a cache"), b.cfg.far_cache.as_ref().expect("a cache"));
        assert!(ca.same_as(cb), "two tiles of one host, one cache");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The tiles of a planet all hold the host's one sky (`Config::sky`), and a plain atlas has none.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_host_shares_one_sky() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let dir = std::env::temp_dir().join(format!("vox-host-sky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let planet = Planet::new(7, [2, 1], vox_core::planet::Params::default()).unwrap();
        let base = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let home = Atlas { name: "home".into(), seed: 7, size: [2, 1], base: base.clone(), data: dir.clone(), snapshots: false, planet: Some(Arc::new(planet)), places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let plain = Atlas { name: "earth".into(), seed: 1, size: [2, 1], base, data: dir.clone(), snapshots: false, planet: None, places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let options = Options { idle: Some(Duration::from_secs(60)), atlases: vec![home, plain], ..Default::default() };
        let host = Host::start(Vec::new(), options).await.unwrap();
        let a = host.world_or_tile("atlas-home-0-0").expect("tile 0,0");
        let b = host.world_or_tile("atlas-home-1-0").expect("tile 1,0");
        let (sa, sb) = (a.cfg.sky.as_ref().expect("a planet's sky"), b.cfg.sky.as_ref().expect("a planet's sky"));
        assert!(Arc::ptr_eq(sa, sb), "two tiles of one planet, one sky");
        let c = host.world_or_tile("atlas-earth-0-0").expect("a plain tile");
        assert!(c.cfg.sky.is_none(), "a plain atlas has no planet sky");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A start is not cancelled by the request that asked for it: the handle is dropped before the
    /// world is up (a client that gave up), and the world still comes up for the next client.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_start_outlives_the_request_that_asked() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let cfg = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let spec = Spec { id: "wake".into(), aliases: vec![], cfg, keep: false };
        let host = Host::start(vec![spec], Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        let w = host.world("wake").expect("the world");
        assert_eq!(w.way(), vox_server::doors::Way::Stopped);
        drop(start_detached(w.clone()));
        let deadline = Instant::now() + Duration::from_secs(60);
        while w.way() != vox_server::doors::Way::Running {
            assert!(Instant::now() < deadline, "the start was cancelled with the request");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(w.running().await.is_some());
        host.shutdown().await;
    }

    #[test]
    fn secrets() {
        assert!(same("s3cret", "s3cret"));
        assert!(!same("s3cret", "s3creT") && !same("s3cret", "s3cre") && !same("", "x"));
    }

    /// A world folder is preferred over the JSON level when it is there; with no folder, or an
    /// explicit path, the JSON (or the path named) is read as before.
    #[test]
    fn seed_folder_is_preferred() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        const YARD: &str = include_str!("../../../data/levels/yard.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let game = std::env::temp_dir().join(format!("vox-host-seed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("levels")).unwrap();
        std::fs::write(game.join("levels/yard.json"), YARD).unwrap();

        // no folder yet: the JSON level
        assert_eq!(seed_path(&game, "yard", None), game.join("levels/yard.json"));
        assert!(matches!(read_seed(&seed_path(&game, "yard", None)), Ok(Seed::Json(_))));

        // a folder is there: it is preferred
        // the yard places a villager: its folder is made with the agent files beside the JSON
        let levels = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/levels");
        Level::from_json_with_agents(YARD, &palette, &levels.join("yard.scripts"), &levels.join("yard.agents"))
            .unwrap()
            .write_dir(&game.join("worlds/yard"))
            .unwrap();
        assert_eq!(seed_path(&game, "yard", None), game.join("worlds/yard"));
        let mut cfg = hosted_config(":memory:", palette.clone(), BLOCKS, &[], "127.0.0.1:7790").unwrap();
        read_seed(&seed_path(&game, "yard", None)).unwrap().into_config(&mut cfg);
        assert!(cfg.seed_world.is_some() && cfg.seed.is_none(), "the folder seeds the world");

        // an explicit path wins over the folder
        let explicit = game.join("levels/yard.json");
        assert_eq!(seed_path(&game, "yard", Some(&explicit)), explicit);

        // a folder that doesn't read is an error that names it
        std::fs::write(game.join("worlds/yard/world.ron"), "not ron").unwrap();
        let err = read_seed(&seed_path(&game, "yard", None)).err().expect("a bad folder");
        assert!(err.contains("world.ron"), "{err}");
        let _ = std::fs::remove_dir_all(&game);
    }

    /// The production flags (deploy/docker/host.args) reach a normal world and a dungeon instance:
    /// the instance keeps the shared watcher cap and takes its own party size for players.
    #[tokio::test(flavor = "multi_thread")]
    async fn shared_caps_reach_every_world() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        const SHAPES: &str = include_str!("../../../data/shapes.json");
        const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-4, -1, -4], "to": [4, -1, 4] } ] }"#;
        let args: Vec<String> = ["vox-host", "--max-players", "24", "--max-watchers", "20"].map(String::from).to_vec();
        let palette = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
        let listen = "127.0.0.1:7790";
        let dir = std::env::temp_dir().join(format!("vox-host-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("crypt.json"), LEVEL).unwrap();

        let mut void = hosted_config(":memory:", palette.clone(), BLOCKS, &args, listen).unwrap();
        void.name = "void".into();
        void.seed = Some(LEVEL.into());
        let spec = Spec { id: "void".into(), aliases: vec![], cfg: void, keep: true };
        let base = hosted_config(":memory:", palette, BLOCKS, &args, listen).unwrap();
        let instances = Instances { base, templates: dir.clone(), secret: "s3cret".into(), idle: Duration::from_secs(60), most: 2, players: 8, releases: None };
        let host = Host::start(vec![spec], Options { idle: None, instances: Some(instances), ..Default::default() }).await.unwrap();

        let normal = host.world("void").expect("the void");
        assert_eq!((normal.cfg.max_players, normal.cfg.max_watchers), (24, 20));
        let headers = HeaderMap::from_iter([(header::AUTHORIZATION, "Bearer s3cret".parse().unwrap())]);
        let made = Make { id: "crypt-a1".into(), template: Some("crypt".into()), world: None, release: None, players: None, minutes: 60, make: true };
        let resp = make_instance(State(host.clone()), headers, Json(made)).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let inst = host.world("crypt-a1").expect("the instance");
        assert_eq!(inst.cfg.max_watchers, 20, "instances keep the shared watcher cap");
        assert_eq!(inst.cfg.max_players, 8, "a party's size is the instance's own");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
