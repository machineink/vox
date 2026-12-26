//! The world server's settings (`Config`) and their defaults. The binaries and `flags::apply` fill
//! it in; a world reads it when it opens.

use std::{path::PathBuf, sync::Arc, time::Duration};

use vox_core::Bounds;

use crate::{Restore, doors, far, shard, works};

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
    /// beats a second of the fast tick (`Event::Fast`), beside the 100 ms one (`--fast-hz`, 10 to 60)
    pub fast_hz: u32,
    /// take players' positions as they say (test and automation worlds); otherwise moves
    /// faster than a player can go are sent back
    pub trust_moves: bool,
    /// the server's own walk is where players are, not their poses (`--authoritative-moves`, which the
    /// server's flags leave on; a bare `Config` has it off; world/walk.rs says what is still open). Ignored with
    /// `trust_moves`; witnesses and guests in worlds without sign-in keep the old path.
    pub authoritative_moves: bool,
    /// step a walk for players the server does not own, only to measure it against their poses
    /// (`--shadow-walk`, off by default, since it costs the world a walk a player and gives them nothing). Ignored for owned players.
    pub shadow_walk: bool,
    /// the directory makes a one-player party for a signed-in player who goes through a dungeon
    /// doorway alone (vox-directory `--solo-dungeons`): the doorway then shows open to every
    /// signed-in player, so the trip is asked of the directory, which still decides (`--solo-dungeons`)
    pub solo_dungeons: bool,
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
    /// the database that keeps players' bags and equipment (`inventory.rs`): vox-host sets one
    /// `bags.db` for every world it runs, so an instance's loot outlives it. None: the planet's
    /// database on a planet tile, else the world's own.
    pub bag_db: Option<PathBuf>,
    /// older databases to copy an account's bag from the first time it is touched in `bag_db`
    /// (the planets' `atlas-*.db`, where bags used to be kept)
    pub bag_import: Vec<PathBuf>,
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
            fast_hz: 25,
            trust_moves: false,
            authoritative_moves: false,
            shadow_walk: false,
            solo_dungeons: false,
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
            bag_db: None,
            bag_import: Vec::new(),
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
