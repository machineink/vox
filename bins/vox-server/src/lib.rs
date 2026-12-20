//! vox-server: one shared build space.
//!
//! Players connect a WebSocket to `/ws` and speak [`vox_core::wire`]. One thread owns the
//! world (the blocks, the players, the edit order) and everything goes through it, so every
//! player sees the same edits in the same order. Blocks and an edit log are kept in SQLite,
//! written every few seconds and on shutdown.
//!
//! - `GET /` — a short status (world, players, blocks, edits) as JSON.
//! - `GET /ws` — a player's connection.
//! - `GET /link` — a neighbouring world's link (with a world secret; see neighbours.rs).
//!
//! The rules (bounds, palette, reach, rate) are vox-core's, so the app predicts edits
//! with the same checks the server makes.
//!
//! With a directory (`directory_url` and `world_secret`), the world reports each minute who
//! is there (signed-in players: where they stand, how many blocks they added net, and whether
//! they moved since the last report), which is how players earn authority and raids are won,
//! and fetches its rules every half minute: the plots players claimed (only their builders may
//! change blocks inside one) and the portals they opened (kept as portal entities, which new
//! arrivals get with the rest).

// No unwrap and no bare prints outside tests: errors are handled, and logs go through tracing (G2).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::print_stdout, clippy::print_stderr))]

mod agents;
mod air;
// a player's bag in slots (wearable-outfits.md, section 6): read and arranged by the host's bag route
pub mod bag;
mod connection;
pub mod doors;
mod entities;
pub mod flags;
// the world's grown plants (vox_core::plants) as the server sees them: where each one stands and
// which blocks it fills. Only fire reads them (sim.rs and the world's fire steps)
mod flora;
mod far;
// the ghosts a neighbouring planet tile sends (docs/design/planet-edges.md, E2b): the book, its
// checks and its change list; the world reads them from E2d
mod ghosts;
mod interest;
// a planet tile's light as it is made: the sky and block passes over its chunks (light.md 2.3)
mod light;
mod neighbours;
pub mod shard;
// content packs: a world's required packs from --packs (docs/design/content-packs.md)
mod packs;
mod plot;
pub use plot::Plot;
pub mod required;
// the folder of signed packs and verified loading (signed-packs.md sections 4 and 6). A world
// opens its signed packs with it (`signed_packs::open_world`) and sends the resolved list in `Welcome`
mod signed_packs;
mod props;
mod reactions;
mod rescale;
// the world's Luau VM (ADR 0003); a spike, not yet wired into the world
mod script_host;
mod scripting;
// the event index of the scripts' triggers (scripting.md, How events are found); pure, not yet
// wired into the world (B10b1)
mod triggers;
// the fire rules and the scheduler's core (docs/design/block-state.md §3 and §4), run by the world
// thread (`world::sim_step`)
mod sim;
// snow on the tops of blocks and plants (docs/design/block-state.md §2), read by the world's sim tick
mod snow;
mod wet;
// char decay: how a burnt plant's state counts down and the ground grows back (decay.rs), run by
// the world's sim tick (`world::decay_one`)
mod decay;
// water's sweep (docs/design/water.md, section 6): the awake set of flowing cells and the two passes
// a tick runs over it, on the rule of `vox_core::flow`. The world's tick calls it (`water_one`).
mod water;
mod works;
mod snapshot;
mod world;
// the rectangles of chunks a planet tile asks its neighbour for (planet-edges.md, E4b): pure maths,
// used by the receiver's Want (E4c) and the sender's answer (E4d)
mod wants;
#[allow(unused_imports)]
pub use connection::*;
#[allow(unused_imports)]
pub use world::*;
pub use neighbours::Neighbour;
// the toggle table a Config holds; the binaries read data/works.json into it (see works.rs)
pub use works::Works;
pub use far::FarCache;
pub use snapshot::{Restore, SnapStore, list_snapshots, restore};
// the world format, so a host reads world folders with the same version this server writes them
pub use vox_format;

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use rusqlite::{Connection, params};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use vox_core::{
    Bounds, Chunk, ChunkKey, Why, World,
    edit::{MAX_FILL_CELLS, Role},
    entity::{Component, EntityId},
    weather::{Climate, Weather},
    wire::{self, Applied, MAX_MESSAGE, PROTOCOL, ToClient, ToServer},
    world::Bucket,
};

/// Messages waiting per player before they count as falling behind. A world is at most
/// 1024 chunks, all sent on joining.
const QUEUE: usize = 2048;
/// A pose blob is a skeleton's worth of joints; half of MAX_MESSAGE is generous.
const MAX_POSE_BLOB: usize = 32 * 1024;
/// Poses per second one connection may send (a client sends about 20).
const MAX_POSES_PER_SECOND: u32 = 60;
/// Voice packets per second one player may send (a talking client sends about 50), and the
/// burst allowed.
const MAX_VOICE_PER_SECOND: f32 = 60.0;
const VOICE_BURST: f32 = 100.0;
/// How long a new connection has to say hello.
const HELLO_WITHIN: Duration = Duration::from_secs(10);
/// Entity edits (`Put`, `Remove`) per second per player, and the burst allowed.
const EDIT_RATE: f32 = 10.0;
/// Uses of props (`ToServer::Use`) per second per player, and the burst allowed. A rate of its
/// own, so a player spamming `Use` cannot drain their edit rate or flood the trigger queue.
const USES_PER_SECOND: f32 = 4.0;
/// Cells a player's box fills may touch per minute, on average (one full-size fill, 64 × 64 × 64,
/// a minute); a small fill costs little of it and the bucket's burst is one full-size fill.
pub(crate) const FILL_CELLS_PER_MINUTE: u32 = 262_144;
/// How long a directory answer on advanced rights (world editors) is kept. Negative answers
/// are kept as long as positive ones: a newly granted editor waits up to this long for
/// advanced edits, and a revoked one keeps them up to this long. Failures (no answer, a non-200,
/// a timeout) are not kept at all, so the next edit asks again.
const EDITOR_CACHE: Duration = Duration::from_secs(5);
/// Rights questions waiting for the directory at most; past this an edit is refused.
const ASKS_QUEUED: usize = 256;
/// Owner rechecks (one batch a minute) waiting for the directory at most; past this a batch is
/// dropped and the next minute asks again.
const OWNER_CHECKS_QUEUED: usize = 4;
/// Player portal calls to the directory waiting at most; past this an edit is refused.
const PORTAL_ASKS_QUEUED: usize = 256;

#[derive(Clone)]
pub struct Config {
    /// SQLite file; `:memory:` keeps nothing
    pub db: PathBuf,
    pub name: String,
    /// block names from `data/blocks.json`, in id order
    pub palette: Vec<String>,
    /// a block's side in metres: 0.25, or 0.5 when the world folder's `block_m` says so (set on open)
    pub block_size: f32,
    /// a level file to fill a new world from
    pub seed: Option<String>,
    /// a world folder to fill a new world from (`data/worlds/<id>/`, read with
    /// `vox_format::level::Level::read_dir`); wins over `seed` when both are set
    pub seed_world: Option<std::sync::Arc<vox_format::level::Level>>,
    pub bounds: Bounds,
    /// the templates a generated world's rooms and places come from (`data/templates`, read by the host)
    pub pools: vox_core::generator::TemplatePools,
    /// where an editor's `SaveTemplate` writes template folders (None: saving is refused)
    pub templates_out: Option<std::path::PathBuf>,
    /// this world is a copy of its level made for one party (a dungeon's instance): a generated
    /// level takes a seed of its own from the world's name
    pub instance: bool,
    pub max_players: usize,
    /// take players' positions as they say (test and automation worlds); otherwise moves
    /// faster than a player can go are sent back
    pub trust_moves: bool,
    /// where snapshots go (a folder; see vox-format): every `snapshot_every` and on shutdown,
    /// kept `keep_snapshots` seconds. None: no snapshots.
    pub snapshots: Option<PathBuf>,
    /// the `oxen` binary: snapshots are then commits in an Oxen repository (history older than
    /// `keep_snapshots` squashed away) instead of plain files. None: plain files.
    pub snapshot_oxen: Option<PathBuf>,
    pub snapshot_every: Duration,
    pub keep_snapshots: u64,
    /// how many may watch at once without playing (the front page's live view); a prepared
    /// crossing's link is a watcher too, so the cap in force is this plus `max_players` (`watch`)
    pub max_watchers: usize,
    /// edits per second per player (and the burst allowed)
    pub edit_rate: f32,
    /// how far (blocks) speech carries to players nearby; must be finite and above zero
    pub voice_radius: f32,
    pub flush_every: Duration,
    /// the directory's public key: players must bring a sign-in token it signed, and go by
    /// the name in it. None: anyone may join under any name (a private or test world).
    pub directory: Option<vox_core::auth::VerifyingKey>,
    /// with a directory: also let people in without signing in, as guests
    pub guests: bool,
    /// the level it was made from (`void`), which portals to it show as their echo
    pub level: String,
    /// a tile of an atlas: a new world is filled with its generated ground (not `seed`), and its
    /// edges lead to the next tiles (`edge:east` and so on, through the directory like portals)
    pub tile: Option<vox_core::terrain::Tile>,
    /// the folder holding this atlas's tile databases (`<dir>/<i>-<j>.db`). A neighbouring tile with
    /// no link up has its margin's edits read from there, so the ground past the edge shows them
    /// (ADR 0008 decision 7). None: not read.
    pub tile_dir: Option<PathBuf>,
    /// the directory to report to and take plots and portals from (`http://127.0.0.1:7700`),
    /// with the secret it shares with its worlds
    pub directory_url: Option<String>,
    pub world_secret: Option<String>,
    pub report_every: Duration,
    pub rules_every: Duration,
    /// the folder of accepted props: `catalogue.json` and each prop's `<hash>.voxp` (see props.rs)
    pub props: PathBuf,
    /// the folder of signed packs a world's references load from (signed_packs.rs). None: no folder (an
    /// in-memory world). Set by `flags::apply`: `--signed-packs <dir>`, else `<db>.signed-packs` beside the database.
    pub signed_packs: Option<PathBuf>,
    /// the official key that signs the official packs (`vox`, `vox-textures`): the built-in key
    /// (`vox_core::signed_pack::official_key`) by default. None skips the defaults, and a world that lists
    /// packs does not open. `flags::apply` overrides it with `--signed-packs-official-key <hex>` (tests and
    /// local play with another key).
    pub official_key: Option<[u8; 32]>,
    /// `--signed-packs-allow-loopback`: the packs' fetching may reach loopback addresses, over http too
    /// (local play; packs.rs, signed-packs.md section 10). Set by `flags::apply`.
    pub signed_packs_allow_loopback: bool,
    /// every signed-in player is an editor (advanced edits), with no question to the directory,
    /// and so is every guest (judged as a local account, see `world::guest_account`). For local
    /// play and tests only: a live world asks the directory who may edit, and a world with a
    /// directory refuses this flag. Without it, guests may not edit.
    pub editors_all: bool,
    /// local names a guest may use to be a witness (`--witnesses`; docs/design/witness.md section 2).
    /// Only with no directory key: a name is no proof, so a directory refuses this. Empty: none.
    pub witnesses: Vec<String>,
    /// `--no-witness`: this world refuses witness tokens and tickets. Worlds take witnesses by default.
    pub no_witness: bool,
    /// only tickets let players in (and witnesses): a private session (vox-host's releases), where a
    /// sign-in token alone, good on any world, is not enough. False: tokens too.
    pub tickets_only: bool,
    /// how many witnesses may be in the world at once (`--max-witnesses`); they are not counted
    /// in `max_players` (witness.md section 3)
    pub max_witnesses: usize,
    /// `--witness-triggers`: a witness's position raises box events (enter, leave) for the world's
    /// scripts, as a player's does. Off: a witness sets off nothing (witness.md section 3).
    pub witness_triggers: bool,
    /// what the host knows about its worlds, for what doorways show ([`doors`]); `vox-host` sets
    /// it. None (a plain `vox-server`): doorways to other worlds show their unchecked look.
    pub ways: Option<Arc<dyn doors::Ways>>,
    /// how far round a player (metres) chunks are sent at full detail, at most, when the player
    /// streams by view (docs/design/chunk-streaming.md)
    pub view_radius_m: f32,
    /// coarser rings beyond, at most
    pub view_rings: u8,
    /// which block ids let light through (glass, liquid, flame), for the far tiles' octrees; read
    /// from `data/blocks.json` in the same order as `palette`. The default says none do.
    pub far_classes: vox_core::octree::Classes,
    /// the host's far-tile cache (`far::FarCache`): a planet tile's far tiles over generated ground
    /// alone are read from it and stored in it, shared with the host's other worlds. None: each world
    /// builds its own. Set by `vox-host`.
    pub far_cache: Option<far::FarCache>,
    /// where this world's host answers, for dialling its neighbours (`ws://127.0.0.1:7790`): a
    /// lone server's own `--listen`, a host's. None: no links to neighbours. Links also need
    /// `world_secret`, which both ends prove they know.
    pub link_base: Option<String>,
    /// the host is a `vox-host`: a doorway's `":7781"` is the alias of a world on `link_base`
    /// (`/w/7781/link`), not another server on that port of this machine
    pub link_hosted: bool,
    /// `(n, N, R)` when a `vox-host` shard holds this world (`--shard n --shards N --shard-region R`;
    /// shard.rs): the neighbours on other shards are not linked or read here. None: not sharded.
    pub shard: Option<shard::Shard>,
    /// fire (docs/design/block-state.md §3): burning blocks spread and burn out, and a placed
    /// `fire` block lights the blocks round it. Off: no fire at all.
    pub fire: bool,
    /// most burning cells that spread in one tick; the rest wait their turn (`sim::Fire::step`)
    pub fire_cap: usize,
    /// snow (docs/design/block-state.md §2): cold snowfall builds up on exposed tops and warm air or
    /// a gust takes it off. Off: no snow is made or melted. A world with no weather has none.
    pub snow: bool,
    /// wetness (docs/design/block-state.md §4): rain wets exposed tops, dry air dries them, and wet
    /// ground does not catch fire. Off: no wetness is made or dried. A world with no weather has none.
    pub wet: bool,
    /// char decay (docs/design/char-decay-and-far-state.md, decision 1): a burnt plant's char counts
    /// down and its ground grows back, on every tick, with or without weather. Off: a burnt plant
    /// stays charred.
    pub decay: bool,
    /// circuits (docs/design/block-catalogue.md §8): charge runs from the sources through the
    /// conductors and sinks take it, a door panel opening while it is charged. Off: no circuit is
    /// solved. A world with no circuit part in its palette has nothing to solve.
    pub circuits: bool,
    /// most `Charged` states one circuit tick sets (`--circuit-cap`); the rest are set on a later
    /// tick, in cell order, as the solver's charge is the same then
    pub circuit_cap: usize,
    /// the text of `data/circuits.json`; None reads as a file with no parts
    pub circuits_json: Option<String>,
    /// reactions (docs/design/block-catalogue.md §9): the rows of `data/reactions.json` run after the
    /// circuits on the awake cells. Off: no reaction runs. A world with no awake cell does no work.
    pub reactions: bool,
    /// most awake cells one tick examines (`--reaction-cap`); the rest wait their turn, in a rotating window
    pub reaction_cap: usize,
    /// the text of `data/reactions.json`; None reads as a table with no rows
    pub reactions_json: Option<String>,
    /// water (docs/design/water.md): flowing water moves, one cell a pass, two passes a tick. Off: no
    /// flowing water moves (sources stay put, as they do now).
    pub water: bool,
    /// most cells one pass takes (`--water-cap`); the rest wait for the next pass, in a rotating window
    pub water_cap: usize,
    /// most net block changes one tick makes (`--water-changes`); a pass stops taking cells past it
    pub water_changes: usize,
    /// `data/blocks.json`'s text, for the burn rules (`sim::Rules`). None: the built-in defaults.
    pub blocks_json: Option<String>,
    /// the toggle pairs and free bases a `Use` acts on (`data/works.json`, see `works.rs`)
    pub works: works::Works,
    /// Limbo's url (`:7780`), where a player goes to respawn from any other world and where a fall
    /// out of the world sends them (ADR 0008). None: no Limbo; a fall puts you back where you last stood, a Respawn at the spawn.
    pub limbo: Option<String>,
    /// a planet's hand-made places and their levels (ADR 0008 decision 5, `docs/design/planet.md`).
    /// A planet's tile lays those whose tile is its own, over its generated ground (see `world`).
    /// Empty: none.
    pub places: Vec<(vox_core::planet::PlaceShape, std::sync::Arc<vox_format::level::Level>)>,
    /// `--packs`: a folder of unpacked content packs, each in a folder named by the BLAKE3 of its
    /// `pack.json` (see packs.rs). None: a world that requires packs does not start.
    pub packs: Option<PathBuf>,
    /// a planet's sky (`vox_core::planet::PlanetWeather`), read for the air a planet's tile is forced
    /// by. `vox-host` makes one for each planet atlas and sets it in the atlas's base config, so every
    /// tile of the planet reads the same sky. None: each tile makes its own from its planet (`world`).
    pub sky: Option<std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
    /// restored on start, before anyone is let in: a session of a released world (vox-host) starts
    /// from the release's snapshot, copied into its own `snapshots`. None: as it was saved.
    pub start_from: Option<Restore>,
}

impl Config {
    /// The world's block size as a [`vox_core::Scale`] (0.25 m unless the world folder said 0.5).
    pub fn scale(&self) -> vox_core::Scale { vox_core::Scale::of(self.block_size).unwrap_or_default() }

    pub fn new(db: impl Into<PathBuf>, palette: Vec<String>) -> Self {
        Config {
            db: db.into(),
            name: "world".into(),
            palette,
            block_size: vox_core::BLOCK_M,
            seed: None,
            seed_world: None,
            bounds: Bounds::default(),
            pools: Default::default(),
            templates_out: None,
            instance: false,
            max_players: 100,
            trust_moves: false,
            snapshots: None,
            snapshot_oxen: None,
            snapshot_every: Duration::from_secs(300),
            keep_snapshots: vox_format::store::KEEP_SECS,
            max_watchers: 200,
            edit_rate: 20.0,
            voice_radius: vox_core::in_blocks(16.0),
            flush_every: Duration::from_secs(3),
            directory: None,
            guests: false,
            level: String::new(),
            tile: None,
            tile_dir: None,
            directory_url: None,
            world_secret: None,
            report_every: Duration::from_secs(60),
            rules_every: Duration::from_secs(30),
            editors_all: false,
            witnesses: Vec::new(),
            no_witness: false,
            tickets_only: false,
            max_witnesses: 4,
            witness_triggers: false,
            props: PathBuf::from("data/props"),
            signed_packs: None,
            official_key: Some(vox_core::signed_pack::official_key()),
            signed_packs_allow_loopback: false,
            ways: None,
            view_radius_m: 128.0,
            // four: the desktop profiles ask for four (2 km at 128 m); browsers ask for three
            view_rings: 4,
            far_classes: vox_core::octree::Classes::all_solid(),
            far_cache: None,
            link_base: None,
            link_hosted: false,
            shard: None,
            fire: true,
            fire_cap: 256,
            snow: true,
            wet: true,
            decay: true,
            circuits: true,
            circuit_cap: 4096,
            circuits_json: None,
            reactions: true,
            reaction_cap: 4096,
            reactions_json: None,
            water: true,
            water_cap: 2048,
            water_changes: 1024,
            blocks_json: None,
            works: works::Works::builtin(),
            limbo: None,
            places: Vec::new(),
            packs: None,
            sky: None,
            start_from: None,
        }
    }
}

/// What `GET /` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub world: String,
    pub players: Vec<String>,
    pub blocks: usize,
    pub seq: u64,
    /// how many are watching without playing
    pub watchers: usize,
    /// how many witnesses are here (not named: docs/design/witness.md). They count as use, so a
    /// host's idle stop does not close a world under a running witness script
    pub witnesses: usize,
}

impl Status {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({ "world": self.world, "players": self.players, "blocks": self.blocks, "seq": self.seq })
    }
}

enum Event {
    Join { conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, motion: Option<vox_core::travel::Motion>, view: Option<vox_core::wire::View>, witness: bool, resume: Option<vox_core::resume::ResumeBody> },
    Watch { conn: u64, tx: mpsc::Sender<Message>, protocol: u32, view: Option<vox_core::wire::View> },
    /// a watcher's socket becomes a player's (`ToServer::Promote`, admitted as a `Hello` is): it keeps
    /// the chunks and far tiles it was sent
    Promote { conn: u64, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, motion: Option<vox_core::travel::Motion>, witness: bool },
    Msg { conn: u64, msg: ToServer },
    Leave { conn: u64 },
    Tick,
    Status(oneshot::Sender<Status>),
    /// who's here for the directory (and start counting edits again)
    Report(oneshot::Sender<serde_json::Value>),
    /// the directory's plots, portals and raid parties (lists of account ids), its answer on the
    /// doorways' addresses on other hosts (None: it gave none), and when the fetch that got them
    /// began (a portal list that began before the world's last keyed-portal change predates it,
    /// and is not applied)
    Rules(Vec<Plot>, Vec<serde_json::Value>, Vec<Vec<u64>>, Option<HashMap<String, doors::Remote>>, Instant),
    /// the directory's answer for a trip: where to go, and the ticket (if it gave one)
    Ticket { conn: u64, url: String, ticket: Option<String>, arrive: [f32; 3], motion: vox_core::travel::Motion, frame: vox_core::travel::Frame, door: Option<String>, refused: Option<String> },
    /// the directory's answer on whether an account may make advanced edits (None: no answer,
    /// which refuses the edit)
    Editor { conn: u64, account: u64, editor: Option<bool> },
    /// the directory's answer on whether the owner of Account triggers is still an editor (None:
    /// no answer, which changes nothing; scripting.md, Authority)
    Owner { account: u64, editor: Option<bool> },
    /// the directory's answer to a player's portal call (`status` None: no answer in time)
    Portal { conn: u64, account: u64, id: u32, call: PortalCall, status: Option<u16>, body: serde_json::Value },
    /// a far tile built off the world thread (`world.rs`, `start_far_build`); None if the build
    /// panicked
    FarBuilt { key: vox_core::octree::TileKey, made: Option<far::Encodings> },
    /// a column's light, lit off the world thread (`light.rs`, `Worker`): its chunks with the version each
    /// was copied at (`light::ABSENT` for air the world does not hold). An empty list means it panicked.
    /// `pass` is the light thread's generation (`Columns::pass`).
    ColumnLit { pass: u64, col: (i32, i32), chunks: Vec<(vox_core::world::ChunkKey, u32, vox_core::light::ChunkLight)>, ok: bool },
    /// a border a linked neighbour sent over its link (neighbours.rs)
    Border { from: String, border: vox_core::neighbour::Border },
    /// a neighbour's link came up (neighbours.rs)
    LinkUp { id: String },
    /// a neighbour's link went down, if it was up (neighbours.rs)
    // the four below are read by the world in later beads (`ghosts.rs`, `wants.rs`); until then the
    // world drops them, so their fields are never read
    #[allow(dead_code)]
    LinkDown { id: String },
    /// ghosts a neighbour sent over its link (neighbours.rs; the world reads them in `ghosts.rs`)
    #[allow(dead_code)]
    Ghosts { from: String, ghosts: vox_core::neighbour::Ghosts },
    /// a voice packet a neighbour relayed from a player near the edge (neighbours.rs)
    #[allow(dead_code)]
    LinkVoice { from: String, voice: vox_core::neighbour::LinkVoice },
    /// a neighbour's want for chunks (neighbours.rs; the world reads it in `wants.rs`)
    #[allow(dead_code)]
    Want { from: String, want: vox_core::neighbour::Want },
    /// a neighbour's air at the shared edge (neighbours.rs; the world reads it in `air.rs`, E5c)
    Air { from: String, air: vox_core::neighbour::AirMsg },
    Shutdown,
}

/// A player's entity edit waiting for the directory to say whether they may make advanced
/// edits.
#[derive(Debug)]
pub(crate) enum Edit {
    /// place entity `entity` (None: a new one) as `component`
    Put { entity: Option<EntityId>, expect: Option<u64>, component: Component },
    /// remove entity `entity`
    Remove { entity: EntityId, expect: Option<u64> },
    /// build the node `node`: its recipe's blocks are applied a tick at a time (`world.rs`)
    Build { node: EntityId },
    /// keep a script: its source is checked and compiled, then stored by its name (`store_script`)
    Script { source: String },
}

/// A build accepted and not yet finished: the blocks still to apply, in order, and who asked
/// for it. The blocks are made by `player` (their name goes in the edit log), as ordinary edits
/// are. A build keeps going when its builder leaves; the answer is then sent to nobody.
#[derive(Debug)]
pub(crate) struct BuildJob {
    /// the builder's connection and request id, for the answer
    pub conn: u64,
    pub id: u32,
    /// the node built (its entity id, for the answer); None for a box fill, answered with
    /// `FillDone` instead of `EntityDone`
    pub node: Option<EntityId>,
    /// the builder's player id and name, as their edits are made
    pub player: u32,
    pub name: String,
    /// the builder's directory account, when signed in (logged with their edits)
    pub account: Option<u64>,
    /// blocks left to apply: their cells and block ids, in order
    pub blocks: VecDeque<([i32; 3], u16)>,
    /// the edit number of the last block applied (or the number at the start, if none was)
    pub last_seq: u64,
    /// set when the job undoes a build (`ToServer::Unbuild`): then `blocks` holds the old blocks
    /// to put back and this the rest of what to check; None for a build
    pub undo: Option<Undo>,
    /// every block a build changed, as (cell, old, new), kept for its undo (not filled for an undo)
    pub changed: Vec<([i32; 3], u16, u16)>,
    /// cells a fill skipped: a prop in the way (an undo counts its skips in `undo.left` instead)
    pub left: u32,
    /// a builder's fill or stamp by hand in play (`vox_core::edit::hand_fill`), which they may undo
    pub hand: bool,
}

/// What an undo of a build carries beside its queue of old blocks.
#[derive(Debug)]
pub(crate) struct Undo {
    /// the block the build put in each queued cell, in the queue's order: the old block goes back
    /// only where the cell still holds this
    pub expect: VecDeque<u16>,
    /// cells restored so far
    pub restored: usize,
    /// cells left as they are: changed since, or in a plot the builder has no part in now
    pub left: usize,
}

/// A finished build kept for its builder's session, so it can be undone.
#[derive(Debug)]
pub(crate) struct KeptBuild {
    /// the client's number for the build (its edit id)
    pub build: u32,
    /// the blocks it changed: cell, the block before, the block it put there
    pub changed: Vec<([i32; 3], u16, u16)>,
    /// a box fill rather than a node's build: its undo is answered with `FillDone`
    pub fill: bool,
    pub hand: bool, // see `BuildJob::hand`: undone by a builder as well as an editor
}

/// Builds kept per connection for undo, the oldest dropped first. A build is up to 32,768
/// blocks, so this bounds what one connection holds.
pub(crate) const KEPT_BUILDS: usize = 8;

/// Cells all of one player's kept builds may hold together. Each is 16 bytes, so this is 8 MB.
/// Without it, eight fills of up to 262,144 cells (`KEPT_BUILDS`) would hold 32 MB for one
/// player. The newest build is never dropped for it, even when it alone is over.
pub(crate) const KEPT_CELLS_PER_PLAYER: usize = 1 << 19;

/// Signed-in accounts whose kept builds are kept after they leave (`WorldState::kept_away`), at
/// most this many; the one that left longest ago goes first.
pub(crate) const KEPT_ACCOUNTS: usize = 1024;

/// Cells all of those kept builds may hold together. Each is 16 bytes, so this is about 32 MB:
/// without it, `KEPT_ACCOUNTS` builds of `KEPT_BUILDS` blocks of 32,768 would be gigabytes.
pub(crate) const KEPT_CELLS_AWAY: usize = 1 << 21;

/// A box edit held while the directory answers on rights, with what it needs to be judged again
/// (`editor_answer` calls the matching `start_*`).
pub(crate) enum HeldFill {
    /// request number, corners, block, mode
    Fill(u32, [i32; 3], [i32; 3], u16, vox_core::edit::FillMode),
    /// request number and corners: a copy is judged by role as a fill is (docs/design/copy-paste.md, section 3)
    Copy { id: u32, min: [i32; 3], max: [i32; 3] },
    /// request number, the paste's place, turn, mirror and air, and the clipboard as it was when the
    /// paste arrived: a copy sent while the directory is asked must not change what is pasted
    Paste { id: u32, at: [i32; 3], turn: u8, mirror: bool, air: bool, clip: Clipboard, hand: bool },
}

impl HeldFill {
    /// The request number the edit is refused under.
    pub(crate) fn id(&self) -> u32 {
        match self {
            HeldFill::Fill(id, ..) | HeldFill::Copy { id, .. } | HeldFill::Paste { id, .. } => *id,
        }
    }
}

/// What a player copied (`ToServer::Copy`, docs/design/copy-paste.md, section 1): the box's size and
/// its blocks in `edit::clip_index` order. The ids are this world's palette's, so it means nothing in
/// another world. It lives on the player's connection and is dropped with the player.
#[derive(Debug, Clone)]
pub(crate) struct Clipboard {
    pub size: [u8; 3],
    pub cells: Vec<u16>,
}

/// An edit held while the directory answers, with the request id to refuse it under, and the
/// role it is judged as. A held edit for advanced rights (`editor_answer`) has no role yet: the
/// directory's answer sets it, so the placeholder there is never read.
#[derive(Debug)]
pub(crate) struct Pending {
    pub id: u32,
    pub edit: Edit,
    pub role: Role,
}

/// A directory call about a player's portal: a new one is charged (`Make`), a keyed one is moved
/// (`Update`), given another destination (`Link`) or removed (`Remove`); `Refund` gives a charge
/// back for a portal that was not placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortalCall {
    Make,
    Update,
    Link,
    Remove,
    Refund,
}

/// A call for the directory's portal endpoints. `conn` is the player waiting for the answer
/// (None: nobody waits, as for a refund). `id` is the edit the call is for (its number, echoed in
/// the answer so a late answer can tell whether the same edit is still waiting); 0 for a refund.
pub(crate) struct PortalAsk {
    pub conn: Option<u64>,
    pub account: u64,
    pub id: u32,
    pub call: PortalCall,
    /// the call's fields (the world and the account are added when it is sent)
    pub body: serde_json::Value,
}

/// A question for the directory: may this account make advanced edits here? The answer comes
/// back as [`Event::Editor`] for this connection.
pub(crate) struct Asking {
    pub conn: u64,
    pub account: u64,
}

/// A trip through a portal to ask the directory a ticket for: who, where to (the portal's url),
/// arriving where, moving how (arriving world's frame), how the worlds meet, and the doorway it is through.
pub(crate) struct Trip {
    pub conn: u64,
    pub account: u64,
    pub to: String,
    pub arrive: [f32; 3],
    pub motion: vox_core::travel::Motion,
    pub frame: vox_core::travel::Frame,
    pub door: Option<String>,
}

/// Trips waiting for the directory at most; past this a player goes on without a ticket.
const TRIPS_QUEUED: usize = 256;

/// A running world. Clone it freely; [`Server::shutdown`] saves and stops it.
#[derive(Clone)]
pub struct Server {
    tx: mpsc::Sender<Event>,
    /// who may join: the directory's key, and whether guests may too
    gate: Arc<Gate>,
    thread: Arc<Mutex<Option<JoinHandle<()>>>>,
    next_conn: Arc<AtomicU64>,
    /// the neighbours and which are linked
    links: Arc<neighbours::Links>,
    /// the task that keeps the links (`neighbours::keep_links`), if this world links; `shutdown` waits for it
    keeper: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    /// the world's stats, published by its thread every ten seconds (`Server::stats`)
    stats: Arc<Mutex<Option<Stats>>>,
}

impl Server {
    /// Open (or create) the world and start its thread. Call from inside a tokio runtime.
    pub fn start(cfg: Config) -> Result<Server, String> {
        // as flags.rs refuses it: every account an editor is for local play only
        if cfg.editors_all && (cfg.directory_url.is_some() || cfg.directory.is_some()) {
            return Err("editors_all is for local play and tests; not with a directory".into());
        }
        // as flags.rs refuses it: a witness named by a guest's name is for local play only
        if !cfg.witnesses.is_empty() && (cfg.directory_url.is_some() || cfg.directory.is_some()) {
            return Err("witnesses is for local play and tests; not with a directory".into());
        }
        // a directory key without an address and secret: no owner check can be made, so Account
        // triggers wait for ever (fail closed); say so once, as the answers never come
        let keyed = cfg.directory.is_some();
        let gate = Arc::new(Gate { key: cfg.directory, guests: cfg.guests, witnesses: cfg.witnesses.clone(), no_witness: cfg.no_witness, tickets_only: cfg.tickets_only, world: cfg.name.clone(), secret: cfg.world_secret.clone(), used: Mutex::new(HashMap::new()) });
        let office = match (&cfg.directory_url, &cfg.world_secret) {
            (Some(u), Some(s)) => Some((u.trim_end_matches('/').to_string(), s.clone(), cfg.name.clone())),
            _ => None,
        };
        if keyed && office.is_none() {
            tracing::warn!("{}: a directory key but no directory address and world secret; Account triggers will not run", cfg.name);
        }
        let (trip_tx, trip_rx) = mpsc::channel(TRIPS_QUEUED);
        let (goal_tx, goal_rx) = mpsc::channel(GOALS_QUEUED);
        let (ask_tx, ask_rx) = mpsc::channel(ASKS_QUEUED);
        let (portal_tx, portal_rx) = mpsc::channel(PORTAL_ASKS_QUEUED);
        let (owner_tx, owner_rx) = mpsc::channel(OWNER_CHECKS_QUEUED);
        // woken when the directory has changed its portals, so the rules are fetched at once
        let rules_now = Arc::new(Notify::new());
        // the whole addresses on other hosts the doorways here lead to (see `WorldState::door_urls`)
        let door_urls = Arc::new(Mutex::new(Vec::new()));
        let link = match (&cfg.directory_url, &cfg.world_secret) {
            (Some(u), Some(s)) => Some((u.trim_end_matches('/').to_string(), s.clone(), cfg.name.clone(), cfg.report_every, cfg.rules_every)),
            _ => None,
        };
        // named after the world, so a host running many can tell them apart
        let thread_name = format!("world-{}", cfg.name);
        // links to neighbours need the secret (both ends prove they know it) and an address to
        // dial them from
        let linking = cfg.world_secret.is_some() && cfg.link_base.is_some();
        let links = Arc::new(neighbours::Links::new(cfg.name.clone(), cfg.world_secret.clone().filter(|_| linking)));
        let mut state = WorldState::open(cfg)?;
        if let Some(which) = state.cfg.start_from.clone() {
            state.restore(&which)?;
        }
        // the link task and the world share one set of links (its outbox is what borders go through)
        state.links = links.clone();
        let plan = linking.then(|| {
            let (plan_tx, plan_rx) = watch::channel(Vec::new());
            state.plan = Some(plan_tx);
            // the first plan now, so a neighbour dialling at once finds us knowing it
            state.send_plan();
            plan_rx
        });
        if office.is_some() {
            state.trips = Some(trip_tx);
            state.goals = Some(goal_tx);
            state.editors = Some(ask_tx);
            state.owner_asks = Some(owner_tx);
            state.portals = Some(portal_tx);
            state.rules_now = Some(rules_now.clone());
            state.door_urls = Some(door_urls.clone());
        }
        let (tx, rx) = mpsc::channel(4096);
        state.far_events = Some(tx.clone());
        let stats = Arc::new(Mutex::new(None));
        let run_stats = stats.clone();
        let thread = std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || state.run(rx, run_stats))
            .map_err(|e| e.to_string())?;
        let ticker = tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                if ticker.send(Event::Tick).await.is_err() {
                    break;
                }
            }
        });
        if let Some(link) = link {
            tokio::spawn(directory_link(tx.clone(), link, rules_now.clone(), door_urls.clone()));
        }
        let keeper = plan.map(|plan| tokio::spawn(neighbours::keep_links(links.clone(), plan, tx.clone())));
        if let Some((url, secret, world)) = office {
            tokio::spawn(objective_reached(goal_rx, url.clone(), secret.clone(), world.clone()));
            tokio::spawn(editor_office(tx.clone(), ask_rx, url.clone(), secret.clone(), world.clone()));
            tokio::spawn(portal_office(tx.clone(), portal_rx, rules_now, url.clone(), secret.clone(), world.clone()));
            tokio::spawn(connection::owner_office(tx.clone(), owner_rx, url.clone(), secret.clone(), world.clone()));
            tokio::spawn(ticket_office(tx.clone(), trip_rx, url, secret, world));
        }
        Ok(Server { tx, gate, thread: Arc::new(Mutex::new(Some(thread))), next_conn: Arc::new(AtomicU64::new(1)), links, keeper: Arc::new(Mutex::new(keeper)), stats })
    }

    pub fn router(&self) -> Router {
        Router::new()
            .route("/", get(status_page))
            .route("/ws", get(connect))
            .route("/link", get(link))
            // behind a Cloudflare Tunnel, worlds share one address and are told apart by path
            // (vox.fail/w/7780/ws), which the tunnel passes on as it is
            .route("/w/{port}/", get(status_page))
            .route("/w/{port}/ws", get(connect))
            .route("/w/{port}/link", get(link))
            .with_state(self.clone())
    }

    /// Take a player's (or watcher's) WebSocket, as `GET /ws` does. For a host that routes
    /// connections to worlds itself (`vox-host`).
    pub fn accept(&self, ws: WebSocketUpgrade) -> Response {
        let server = self.clone();
        ws.max_message_size(MAX_MESSAGE).on_upgrade(move |socket| run_connection(server, socket))
    }

    /// This world's pages under `prefix` (`/w/void`): `<prefix>/` its status and `<prefix>/ws`
    /// a player's connection. For a host running several worlds on one port (`vox-host`).
    pub fn mount(&self, prefix: &str) -> Router {
        Router::new()
            .route(&format!("{prefix}/"), get(status_page))
            .route(&format!("{prefix}/ws"), get(connect))
            .route(&format!("{prefix}/link"), get(link))
            .with_state(self.clone())
    }

    /// Take a neighbouring world's link, as `GET /link` does. For `vox-host`.
    pub fn accept_link(&self, ws: WebSocketUpgrade) -> Response {
        let (links, tx) = (self.links.clone(), self.tx.clone());
        ws.max_message_size(vox_core::neighbour::MAX_BORDER_MESSAGE).on_upgrade(move |socket| neighbours::listen(links, tx, socket))
    }

    /// This world's neighbours (atlas tiles over open edges, doorways' worlds on this host),
    /// and which are linked now.
    pub fn neighbours(&self) -> Vec<Neighbour> {
        self.links.list()
    }

    /// Queue a border for neighbour `to`, sent over its link once it is up. False when `to` is
    /// not a neighbour now. The world thread queues its own margins through the same links; this
    /// is for tests and the host.
    pub fn send_border(&self, to: &str, border: vox_core::neighbour::Border) -> bool {
        self.links.send_border(to, border)
    }

    /// Queue ghosts for neighbour `to`, sent over its link ahead of the borders. False when `to` is
    /// not a neighbour now, or the message would be refused. For tests and the host; the world
    /// queues its own in a later step.
    pub fn send_ghosts(&self, to: &str, g: vox_core::neighbour::Ghosts) -> bool {
        self.links.put_ghosts(to, g)
    }

    /// The world's latest stats (published about every ten seconds). None until the first one, which
    /// comes at the world's first tick. Read on any thread; it does not wait for the world.
    pub fn stats(&self) -> Option<Stats> {
        self.stats.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub async fn status(&self) -> Option<Status> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(Event::Status(tx)).await.ok()?;
        rx.await.ok()
    }

    /// Save everything and stop. Players are disconnected. Its links go down and stay down: no
    /// neighbour's link comes up again while this world winds down (`Links::stop`), and the task
    /// that dials them has ended when this returns.
    pub async fn shutdown(&self) {
        self.links.stop();
        let _ = self.tx.send(Event::Shutdown).await;
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(t) = thread {
            let _ = tokio::task::spawn_blocking(move || t.join()).await;
        }
        // the link task ends once the world's thread has (its channel closes); a stuck one is not waited for
        let keeper = self.keeper.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(k) = keeper {
            let _ = tokio::time::timeout(Duration::from_secs(5), k).await;
        }
    }
}

struct Player {
    id: u32,
    name: String,
    avatar: Vec<u8>,
    tx: mpsc::Sender<Message>,
    /// where they stand, as checked (only positions they could have reached count)
    at: Option<[f32; 3]>,
    moves: vox_core::moves::Moves,
    /// when they were last told to go back (at most twice a second)
    corrected_at: f64,
    bucket: Bucket,
    /// voice packets they may still send
    voice: Bucket,
    /// their directory account, when signed in
    account: Option<u64>,
    /// a witness (admitted by a `w1.` token, a `wt1.` ticket or a listed local name; witness.md
    /// section 2). Its messages are limited to an allow-list (`world.rs` `message`), and its moves
    /// and crossings are not checked (witness.md section 3).
    witness: bool,
    /// messages a witness sent that were dropped, per kind (`ToServer` variant name): each kind is
    /// logged on its first drop only (witness.md section 3)
    witness_dropped: HashMap<&'static str, u64>,
    /// the pace of a witness's teleport and crossing lines (witness.md section 6): when the last one
    /// was written, and how many were skipped since (at most one a second)
    audit: Option<(f64, u32)>,
    /// where they stood at the last report: a player who has not moved since is not active
    reported_at: Option<[f32; 3]>,
    /// entity edits they may still make (a rate of their own, apart from block edits)
    edits: Bucket,
    /// cells of box fills they may still touch (`FILL_CELLS_PER_MINUTE`), a fill's cost in cells
    fill_cells: Bucket,
    /// uses of props they may still make (`USES_PER_SECOND`)
    uses: Bucket,
    /// the entity edit held while the directory answers on advanced rights (one at a time)
    pending: Option<Pending>,
    /// a box fill held while the directory answers on their rights (one at a time): its request
    /// number, corners, block and mode, judged again when the answer comes (`editor_answer`)
    pending_fill: Option<HeldFill>,
    /// what they last copied (`ToServer::Copy`), for a paste; None until their first copy
    clipboard: Option<Clipboard>,
    /// their last finished builds, oldest first, for `ToServer::Unbuild` (kept for their account
    /// when they leave, see `WorldState::kept_away`)
    kept: VecDeque<KeptBuild>,
    /// what each doorway near them shows, as last sent to them (by portal name)
    doors: HashMap<String, vox_core::travel::DoorState>,
    /// what they are sent, when they stream by view; None: everything
    interest: Option<interest::Interest>,
    /// the far tiles they are sent, with the same view as `interest` (none without a view)
    far: Option<far::FarInterest>,
    /// the rights last sent to them (`ToClient::Rights`): a plot change sends them again only
    /// when they differ
    last_rights: Option<ToClient>,
    /// when they joined, in seconds since the world started: a Limbo's respawn waits from here
    joined_at: f64,
    /// sent on from Limbo by its automatic respawn already (once per visit)
    auto_sent: bool,
    /// fell out of the world and sent to Limbo for it; cleared once they are back in bounds
    fell: bool,
    /// the sim tick they were last told of a lightning strike near them (`tell_struck`)
    struck_told: Option<u64>,
    /// where and when (seconds since the world started) their last accepted pose was: the next one
    /// gives the velocity from it
    last_pose: Option<([f32; 3], f64)>,
    /// their velocity from their last two accepted poses, blocks a second (`check_prepare` reads it
    /// while the pose is fresh)
    velocity: [f32; 3],
    /// when (seconds since the world started) each crossing was last prepared for them, by target (`check_prepare`)
    prepared: HashMap<String, f64>,
    /// half-hearts, in a world with damage on (`world.rs` `damage_here`); None for a witness and
    /// in a world where damage is off
    health: Option<vox_core::health::Health>,
    /// the half-hearts last sent to them: `health_flush` sends a message only when they change
    health_told: u8,
    /// the highest point since they last stood on something or were in water (a fall)
    fall: vox_core::health::Fall,
    fly: vox_core::rules::FlyWatch, // flight (`laws.rs`, `Verb::Fly`)
    /// dead from damage and sent on once already: a second hit before they are back does not send
    /// them again (`world.rs` `hurt`)
    dead: bool,
    /// breath under water (health.md section c, "Drowning"); stepped once a second by `health_step`
    breath: vox_core::health::Breath,
    /// the pose blob they last sent, kept on a planet tile for the neighbours' ghosts (`ghosts.rs`);
    /// empty elsewhere
    blob: Vec<u8>,
    /// counts their accepted poses: a neighbour is sent a new pose when this moved (`ghosts.rs`)
    pose_n: u64,
    /// the waypoints they found (docs/design/waypoints.md): read for their account on joining
    found: world::waypoints::Found,
}

/// A player held at a waking doorway's sill until the world it leads to is up (ADR 0004
/// decision 4): sent on then, or told the way closed.
struct Held {
    conn: u64,
    /// the destination's name, as its host knows it
    name: String,
    /// the doorway, for the notice, and its sill: walking away gives up the wait
    door: String,
    sill: [f32; 3],
    /// how far (blocks) from the sill's middle still counts as at the doorway: more for a wide one
    reach: f32,
    url: String,
    arrive: [f32; 3],
    motion: vox_core::travel::Motion,
    frame: vox_core::travel::Frame,
    since: Instant,
}

/// One block edit in the log: (seq, at, player name, account, cell, old, new).
type BlockEdit = (u64, u64, String, Option<u64>, [i32; 3], u16, u16);

struct WorldState {
    /// the packs this world opened with, in load order (`vox` first), sent in `Welcome`
    signed_packs: Vec<signed_packs::Resolved>,
    /// the world's Settings as they were when it opened. `signed_packs` is compared against these, not the
    /// live Settings, so a Settings entity removed while the world runs cannot change the packs.
    opened_settings: serde_json::Value,
    cfg: Config,
    db: Connection,
    world: World,
    /// the agents (NPCs and automata): ticked after the scripts (`agents::tick`)
    agents: agents::tick::AgentWorld,
    seq: u64,
    players: HashMap<u64, Player>,
    /// connections watching without playing: they get what everyone sees, names left out
    watchers: HashMap<u64, mpsc::Sender<Message>>,
    /// what each watcher that streams by view is sent (others get everything)
    watcher_interest: HashMap<u64, interest::Interest>,
    /// the neighbours and their links, shared with the link task (`Server::start` sets it)
    links: Arc<neighbours::Links>,
    /// the ghosts the neighbouring tiles send, as this tile shows them (`ghosts.rs`). Never in
    /// `players`; the world reads them from E2e on
    #[allow(dead_code)]
    ghosts: ghosts::Book,
    /// what each linked neighbour has been sent of this tile's players (`ghosts.rs`, `export_ghosts`)
    exporter: ghosts::Exporter,
    /// a planet tile's neighbours' edited chunks past this tile's edge, in this tile's keys: kept
    /// (not saved), and made into the ground there before the generated one (`borrowed_chunk`)
    neighbour_chunks: HashMap<ChunkKey, Chunk>,
    /// this tile's chunks edited since the last tick that lie in a margin: sent to the neighbours they
    /// face (`send_border_edits`)
    border_dirty: HashSet<ChunkKey>,
    /// the rectangle of chunks last asked of each linked neighbour, in map chunk coordinates
    /// (`want_step`, `wants.rs`). Kept while the link is down, so an offline read takes it (E4e);
    /// `link_up` clears it, so the next step asks again
    asked: HashMap<String, [[i32; 2]; 2]>,
    /// when the wants were last worked out (`want_step`: once a second)
    asked_at: Instant,
    /// the rectangle each linked neighbour asked this tile for, in this tile's own keys: the edits in
    /// it go to that neighbour as they change (`want_in`, `send_borders`)
    want_from: HashMap<String, [[i32; 2]; 2]>,
    /// the air across the planet's edges (air.rs, E5c): when it was last sent, and the neighbours
    /// whose refused air is already logged
    air: air::Air,
    /// when the neighbours' databases were last read for their margins (no link up), and which
    /// neighbours' trouble with that was logged (once each)
    offline_at: Option<Instant>,
    offline_logged: HashSet<String>,
    /// the far tiles each watcher with a view is sent (same view as `watcher_interest`)
    watcher_far: HashMap<u64, far::FarInterest>,
    /// the far field: the octrees of the tiles somebody wants, kept up to date by edits
    far: far::FarField,
    /// the world's own channel, so a far tile built on a thread can come back to it (`Event::FarBuilt`).
    /// None only where no server runs the world (the unit tests): a far tile is then built here
    far_events: Option<mpsc::Sender<Event>>,
    /// this world's identity for the host's far-tile cache (`far::identity`), read once it opens; 0 when
    /// it is not a planet tile. Keys every cached far tile this world asks for (`far::CacheKey::new`).
    far_id: u128,
    /// a planet tile's ground beyond its own bounds, made for the views that want it (`world.rs`,
    /// `stream_borrowed`): None where the ground is empty. Never saved, and never edited (edits
    /// beyond the bounds are refused), so a chunk here is what the neighbouring tile makes.
    borrowed: HashMap<ChunkKey, Option<Chunk>>,
    /// each chunk's light from the background pass (`light.rs`), which reads open until the pass lights it
    light: vox_core::light::LightMap,
    /// the version each chunk in `light` was lit at: its light is good only while the chunk is still that
    /// version (`WorldState::light_of`). A zone written with light takes only the light that is good.
    light_versions: HashMap<ChunkKey, u32>,
    /// the columns the players' views want lit, and the light thread that lights them (`light::Columns`,
    /// docs/design/light.md 2.3a); a column is lit where a player can see it
    light_cols: light::Columns,
    /// the relights the world owes its edits (`light::Relights`, light.md 2.4): every block change queues
    /// one here, and the tick drains it once, spending at most `LIGHT_CELLS_PER_TICK` cells
    relights: light::Relights,
    /// what the light's rules are built from: the merged palette and its packs' blocks, so a pack's
    /// lamp lights its room. Built once at `open`, where the merged palette is known.
    light_rules: light::RulesIn,
    /// chunks whose light has moved and has still to go out, paced by `LIGHT_SENDS_PER_TICK`
    light_sends: std::collections::VecDeque<vox_core::world::ChunkKey>,
    /// chunks' encoded bytes with the version they were encoded at, so many players joining
    /// costs copies, not encoding (a chunk that changed is encoded again)
    encoded: std::cell::RefCell<HashMap<ChunkKey, (u32, Vec<u8>)>>,
    /// when queued chunks were last sent
    streamed_at: Instant,
    dirty: HashSet<ChunkKey>,
    /// chunks whose per-block states changed and are not written yet (a block change marks its
    /// chunk in `dirty`, which also rewrites its states)
    state_dirty: HashSet<ChunkKey>,
    /// state changes made since the last tick, as (cell, kind) keys: a key queued twice is sent
    /// once, at the value the state has when it is sent (`broadcast_states`)
    pending_states: BTreeSet<(vox_core::world::Cell, u8)>,
    /// the `chunk_state` table is emptied by the next flush (a snapshot restore asks for it; the
    /// flag clears only once that flush has committed)
    clear_state_table: bool,
    /// edits not written yet
    log: Vec<BlockEdit>,
    spawn: [f32; 3],
    /// the world's settings (JSON: sky, time), from its seed level when it was made
    settings: String,
    started: Instant,
    last_flush: Instant,
    /// the air over the world, stepped twice a second and sent every 15; none where there's
    /// no air (`"weather": "none"`: orbit)
    weather: Option<Weather>,
    weather_at: Instant,
    keyframe_at: Instant,
    /// claimed plots, from the directory
    plots: Vec<Plot>,
    /// which raid party each signed-in account is in (index into the directory's list); an
    /// account listed in two parties keeps the first
    party_of: HashMap<u64, u32>,
    /// snapshots: the store, the last one taken, zones changed since, and whether the next
    /// one must hold every zone (no usable last one)
    snaps: Option<vox_format::Snapshots<SnapStore>>,
    snap_prev: Option<vox_format::Manifest>,
    snap_changed: HashSet<vox_format::ZoneKey>,
    snap_full: bool,
    last_snapshot: Instant,
    /// where trips go to get a ticket from the directory (None: no directory; players go on
    /// without one)
    trips: Option<mpsc::Sender<Trip>>,
    /// the place to reach (the world's Objective entity, see `refresh_from_entities`), and
    /// whether it has been; reaching it ends a raid on the dungeon
    objective: Option<Objective>,
    reached: bool,
    /// where "the objective was reached, by these accounts" goes (to the directory)
    goals: Option<mpsc::Sender<Vec<u64>>>,
    /// the world's entities (doorways, spawn, objective, settings), written with the blocks
    entities: entities::Entities,
    /// the world's scripts and trigger states (scripting.md, Persistence), written with the entities
    scripts: entities::ScriptStore,
    /// the props the world accepts, read when it opened (props.rs)
    props: props::PropLibrary,
    /// where questions on advanced rights go (to the directory); None: no directory to ask
    editors: Option<mpsc::Sender<Asking>>,
    /// where player portal calls go (to the directory); None: no directory, so no player portals
    portals: Option<mpsc::Sender<PortalAsk>>,
    /// where each keyed portal leads (its rules row), by key, rebuilt on every rules fetch
    portal_routes: HashMap<i64, entities::Route>,
    /// refunds that could not be queued, tried once more on the next tick
    refunds_due: Vec<(u64, i64)>,
    /// when a keyed portal was last made, moved, linked or removed here (the directory has
    /// changed its list): a rules fetch that began before it is not applied to the portals
    last_keyed_commit: Option<Instant>,
    /// players held at waking doorways
    held: Vec<Held>,
    /// when doorways were last checked for the players near them
    doors_at: Instant,
    /// the newest resume token each account was given, and when tokens were last sent (resume.rs)
    resumes: ResumeBook,
    resume_at: Instant,
    /// when a Limbo last looked for players whose automatic respawn is due (once a second)
    limbo_at: Instant,
    /// when player health last regenerated (once a second, `health_step`)
    health_at: Instant,
    /// woken after a keyed-portal change here, so the rules are fetched again at once and the
    /// fetch that follows is one that began after the change (None: no directory)
    rules_now: Option<Arc<Notify>>,
    /// the whole addresses on other hosts that doorways here lead to, which the rules request
    /// asks the directory about; set when they change, with `rules_now` woken (None: no directory)
    door_urls: Option<Arc<Mutex<Vec<String>>>>,
    /// the directory's answer on those addresses, and when the fetch that got it began; None
    /// until it has answered
    remote: Option<(Instant, HashMap<String, doors::Remote>)>,
    /// the directory's answers on advanced rights, by account, with when they came
    editor_cache: HashMap<u64, (Instant, bool)>,
    /// where the owners of Account triggers go for a recheck with the directory, one batch a minute
    /// (B11b; None: no directory to ask)
    owner_asks: Option<mpsc::Sender<Vec<u64>>>,
    /// what the directory has said about those owners (B11b)
    owners: world::OwnerChecks,
    /// the settings the ground, climate and sun were last built from
    applied: serde_json::Value,
    /// the world's palette as a vox-art palette (one colour each, in block id order) and each
    /// name's block id, made once at open. None when the palette is not one vox-art takes, and
    /// then builds are refused.
    build_palette: Option<(vox_art::Palette, HashMap<String, u16>)>,
    /// the merged palette and the ranges behind it (packs.rs), when the world holds or has held
    /// packs. None: the base palette alone, and every edit is judged by `World::check` as before.
    /// With packs, an edit may name only an id the base or a required pack defines.
    packs: Option<packs::Active>,
    /// builds accepted and not finished, the first being applied
    builds: VecDeque<BuildJob>,
    /// when the last build was started (one per ten seconds per world; a build that is refused
    /// after expansion still counts, so the expansion itself is limited too)
    last_build: Option<Instant>,
    /// the kept builds of signed-in players who have left, by account, so that a reconnect can undo
    /// them (`kept_away_order` lists the accounts, the one that left longest ago first)
    kept_away: HashMap<u64, VecDeque<KeptBuild>>,
    kept_away_order: VecDeque<u64>,
    /// the blocks each signed-in account added net here (see `world::Net`). Kept by account, not by
    /// connection, so a debt survives leaving and rejoining, and several connections share it.
    net: world::Net,
    /// the settings moved on from what `meta('settings')` holds, so the next flush writes them
    /// (a flush with nothing else dirty would otherwise skip them)
    settings_unsaved: bool,
    /// where the world's neighbours go to the link task (None: no links), and when they were
    /// last worked out
    plan: Option<watch::Sender<Vec<neighbours::Target>>>,
    plan_at: Instant,
    /// the fires (sim.rs): the burning cells, and the block rules they burn by (from the palette
    /// and blocks.json, read once at open)
    fire: sim::Fire,
    rules: sim::Rules,
    /// what the world's laws allow (`vox_core::rules`): checked on every block edit
    laws: vox_core::rules::Rules,
    /// who broke what (`world/laws.rs`): fines owed and flags raised, by account (a guest: `guest_account`)
    standing: HashMap<u64, vox_core::rules::Standing>,
    /// when each connection was last told of a law, so a held button does not flood
    law_notices: HashMap<u64, f64>,
    /// what the last called law hook answered (`laws.rs`, `scripts.rs`)
    hook_verdict: Option<script_host::verdict::HookVerdict>,
    /// the grown plants of this world (flora.rs), rebuilt with the settings and the biome paints
    flora: flora::Flora,
    /// the sim tick: one per `sim::TICK_MS`, kept in `meta` as `sim_tick` (the `Burning` states'
    /// end ticks are compared against it, so the two are saved together)
    sim_tick: u64,
    /// the script tick, kept in `meta` as `script_tick` beside the sim tick; it advances only while
    /// a trigger is enabled (world.rs `script_step`), so a world with none is not written for it
    script_tick: u64,
    /// the script tick as `flush` last wrote it (a tick that moved since is saved)
    script_tick_saved: u64,
    /// the world's Luau VM (scripting.md, The VMs): every trigger's instance is made in it
    script_vm: scripting::Vm,
    /// the event index of the triggers (triggers.rs), kept in step with the entities by `script_sync`
    script_index: triggers::Index,
    /// each trigger as the index holds it (enabled or not), by entity; what `script_sync` compares
    script_mirror: std::collections::BTreeMap<vox_core::entity::EntityId, vox_core::trigger::Trigger>,
    /// each trigger's instance, with the hash of the script it was made from
    script_insts: std::collections::BTreeMap<vox_core::entity::EntityId, ([u8; 16], scripting::Instance)>,
    /// events taken from the index but not called this tick (the deadline or the call cap); they
    /// are called first next tick
    script_carry: Vec<triggers::Event>,
    /// the players as the last tick saw them: a player who has left still has a name and a place
    /// for the `leave` event
    script_seen: std::collections::BTreeMap<u32, script_host::PlayerInfo>,
    /// the failures each trigger has had since the world opened (B11a turns them into switch-off)
    script_failures: std::collections::BTreeMap<vox_core::entity::EntityId, u32>,
    /// when refused script events were last logged (a line a minute)
    script_log_at: Instant,
    /// trigger states the store refused since the last log line (counted, logged a minute)
    script_unsaved: u64,
    /// the rate buckets the scripts' block cells and notices draw on (world.rs, `ScriptBuckets`)
    script_buckets: std::cell::RefCell<world::ScriptBuckets>,
    /// the `vox.after` calls waiting for their due tick (world.rs, `ScriptAfter`), and the sequence
    /// number the next one is given
    script_after: Vec<world::ScriptAfter>,
    script_after_next: u64,
    /// refused calls since the last log line (counted, logged a minute)
    script_failed_calls: u64,
    /// each trigger owner's strikes for calls that overran their tick badly (`world::overran`), by
    /// the owner the call's trigger answers for (`world::owner`); a third switches it off
    script_slow: std::collections::HashMap<vox_core::entity::EntityId, triggers::Strikes>,
    /// the CPU time a script tick may spend (`world::SCRIPT_TICK_BUDGET`, 2 ms); a test may give
    /// its own, so that it does not depend on how long a debug build takes to compile
    script_budget: std::time::Duration,
    /// pack trigger bindings refused since the last log line (counted, logged a minute): a prop
    /// past its trigger's or the world's cap (`pack_sync_prop`)
    pack_binds_refused: u64,
    /// block ids by palette name (`WorldState::block_of`), built at open: packs and the palette do
    /// not change after that (the only writes are in the constructor, `packs: required`)
    block_ids: HashMap<String, u16>,
    /// the level folder's hash, for a world seeded just now: the flush at the end of the start
    /// writes it with the entities, chunks and scripts, so the seed is committed as one (`world::open`)
    pending_level_hash: Option<String>,
    /// when the next sim tick is due (`sim_step` advances it by one tick at a time)
    sim_at: Instant,
    /// the seed the fire's dice are rolled from: the world's name, as the weather's is
    sim_seed: u32,
    /// the exposure cache of this tick (`sim::exposed_in`): cleared every tick
    sim_expose: HashMap<(i32, i32), i32>,
    /// a test's weather in place of the world's air (None: the world's own)
    sim_env_override: Option<sim::Env>,
    /// the tick a problem was last logged at (fire's refusals are logged at most every 120 ticks)
    sim_logged_at: u64,
    /// the snow sweep (snow.rs): the chunks it reads next, so every chunk is read in turn
    snow: snow::SnowSweep,
    /// the tick snow's refusals were last logged at (every 120 ticks, as fire's)
    snow_logged_at: u64,
    /// the wetness sweep (wet.rs): the same chunk rotation as snow's
    wet: wet::WetSweep,
    /// the tick wetness's refusals were last logged at (every 120 ticks)
    wet_logged_at: u64,
    /// the wetness changes refused in all (a full chunk), for the tests and the log
    wet_refused: usize,
    /// the char decay sweep (decay.rs): the same chunk rotation as snow's
    decay: decay::DecaySweep,
    /// the circuit's rules (block-catalogue.md §8), read at open against the palette
    circuit_rules: vox_core::circuit::Rules,
    /// the palette ids the circuit tick scans for; empty: the palette has no circuit part, so no tick runs
    circuit_scan: Vec<u16>,
    /// the reaction rows (block-catalogue.md §9), checked at open against the palette and its tags
    reaction_table: vox_core::reaction::Table,
    /// the awake cells the reactions examine (`reactions.rs`)
    reactions: reactions::Reactions,
    /// the solver's memory between ticks: the pending logic outputs and the last solve's charge
    circuit_timers: vox_core::circuit::Timers,
    /// the charges refused in all (a full chunk), for the tests
    circuit_refused: usize,
    /// whether a refused charge has been logged (once per world)
    circuit_noted: bool,
    /// the palette ids of plates and buttons, read once at open (`works.rs`)
    presses: works::Presses,
    /// pressed buttons waiting to be released: cell -> the sim tick they go up. In memory only: a
    /// reopened world releases them (block-catalogue.md §8, "Persistence")
    button_timers: std::collections::BTreeMap<[i32; 3], u64>,
    /// the awake flowing cells and the chunks waiting for a rescan (`water.rs`, docs/design/water.md);
    /// in memory only, rebuilt on open and after a restore (`rebuild_reactions`)
    water: water::Water,
    /// the tick the rain's rescan of the flowing chunks was last made, while it rains (`water_one`);
    /// None when it does not rain
    water_rain_from: Option<u64>,
}

/// A place in a world to reach: a dungeon's objective.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Objective {
    pub name: String,
    /// blocks (feet)
    pub at: [f32; 3],
    /// how near counts, blocks
    pub radius: f32,
}

impl Objective {
    fn holds(&self, p: [f32; 3]) -> bool {
        (0..3).map(|i| (p[i] - self.at[i]).powi(2)).sum::<f32>() <= self.radius * self.radius
    }
}

/// Objectives reached waiting for the directory at most.
const GOALS_QUEUED: usize = 16;

/// Steps and keyframes of the weather, s.
const WEATHER_STEP: f32 = 0.5;
const KEYFRAME_EVERY: f32 = 15.0;

/// How strongly the sun heats the ground at a time of day (0 at night, 1 at noon).
fn sun_at(hours: f32) -> f32 {
    let phase = (hours - 6.0) / 24.0 * std::f32::consts::TAU;
    (phase.sin() * 0.88).clamp(0.0, 1.0)
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Asking the directory about player portals for the world thread (a charge, a change or a
/// removal of one, a refund). Each call runs on its own task, so one slow answer holds nobody
/// up, and gives up after five seconds (no answer). The answer goes back to the player as
/// `Event::Portal`. A refund has no one waiting: a failed one is only logged.
async fn portal_office(tx: mpsc::Sender<Event>, mut asks: mpsc::Receiver<PortalAsk>, rules_now: Arc<Notify>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(5)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory for portals: {e}"),
    };
    while let Some(mut ask) = asks.recv().await {
        let (http, tx, rules_now, url, secret, world) = (http.clone(), tx.clone(), rules_now.clone(), url.clone(), secret.clone(), world.clone());
        tokio::spawn(async move {
            let path = match ask.call {
                PortalCall::Make => "portal",
                PortalCall::Update => "portal/update",
                PortalCall::Link => "portal/link",
                PortalCall::Remove => "portal/remove",
                PortalCall::Refund => "portal/refund",
            };
            // the world and the account are the world's own words, not the player's
            ask.body["world"] = serde_json::json!(world);
            ask.body["account"] = serde_json::json!(ask.account);
            // a refund that got no 200 is asked once more after a second: a charge given back
            // by a directory that was briefly away must not be lost
            let mut attempts = 0;
            let (status, reply) = loop {
                attempts += 1;
                let got = http.post(format!("{url}/api/world/{path}")).bearer_auth(&secret).json(&ask.body).send().await;
                let (status, reply) = match got {
                    Ok(r) => {
                        let status = r.status().as_u16();
                        (Some(status), r.json::<serde_json::Value>().await.unwrap_or(serde_json::Value::Null))
                    }
                    Err(e) => {
                        tracing::warn!("can't reach the directory for a portal: {e}");
                        (None, serde_json::Value::Null)
                    }
                };
                if ask.call == PortalCall::Refund && attempts == 1 && status != Some(200) {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                break (status, reply);
            };
            // the directory's list has changed (or, for a refund, its charge): the world fetches
            // the rules now rather than at its next time, so a new portal can be walked through
            let changed = match ask.call {
                PortalCall::Refund => status == Some(200) && reply["refunded"].as_bool() == Some(true),
                _ => status == Some(200),
            };
            if changed {
                rules_now.notify_one();
            }
            match ask.conn {
                Some(conn) => {
                    let _ = tx.send(Event::Portal { conn, account: ask.account, id: ask.id, call: ask.call, status, body: reply }).await;
                }
                None => {
                    if ask.call == PortalCall::Refund && !changed {
                        tracing::info!("the directory didn't refund portal {} to account {} ({status:?})", ask.body["key"], ask.account);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests;
