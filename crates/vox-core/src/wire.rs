//! The messages between a world server and its players, one per WebSocket binary message,
//! postcard-encoded.
//!
//! Joining: the player sends [`ToServer::Hello`]; the server answers [`ToClient::Welcome`],
//! every chunk with blocks in it, every entity ([`ToClient::Entities`] batches), then
//! [`ToClient::Ready`], then a [`ToClient::Joined`] for each player already there. From then on edits go out in one order to everyone
//! ([`ToClient::Edits`], numbered by `seq`); a refused edit is answered only to its sender.
//!
//! Poses are opaque to the server (the app's own pose format), apart from where the player
//! is, which edits are checked against.
//!
//! Voice ([`VoicePacket`], protocol 6) is one short ADPCM packet of speech, sent by a player
//! and passed on by the server to the players who may hear it. The server does not decode it.
//! Its messages are the last variants of [`ToServer`] and [`ToClient`].
//!
//! Entities ([`crate::entity`]) are the things placed in a world beside its blocks. Right
//! after the chunks, before [`ToClient::Ready`], the server sends every entity in
//! [`ToClient::Entities`] batches of at most [`ENTITIES_PER_MESSAGE`], so a player has them
//! all when `Ready` arrives. A change to an entity (placed, changed or removed)
//! takes the next edit number, so it shares `seq` with the edits and arrives in the same order
//! for everyone. A refused [`ToServer::Put`], [`ToServer::Remove`] or [`ToServer::Build`] (or a [`ToServer::Unbuild`]) is
//! answered with [`ToClient::EntityRefused`] to its sender only; an applied Put or Remove is
//! answered with [`ToClient::EntityDone`] to its sender only.

use crate::entity::{Component, EntityId, EntityWhy};
use crate::signed_pack::PackUse;
use crate::travel::{DoorState, Frame, Motion};
use crate::state::StateChange;
use crate::world::{Bounds, Cell, ChunkKey, Why};
use serde::{Deserialize, Serialize};

/// Bumped whenever these messages change in a way old players can't read. 6: travel by the
/// server (`Through`, `Travel`; `Notice` came after it); 7: voice (`ToServer::Voice`,
/// `ToClient::Voice`); 8: the ground's water in weather keyframes (`Keyframe::ground`); 9:
/// world entities (`ToServer::Put`, `Remove`, `Build`, `ToClient::Entities`,
/// `ToClient::EntityRefused`, `ToClient::EntityDone`); 10: quarter-metre blocks (every
/// position, size and level is at the new scale, so an older client must not come in); 11:
/// crossings carry motion and a frame (`ToServer::Through`'s `motion`, `ToClient::Travel`'s
/// `motion` and `frame`, `ToClient::Prepare`, `ToClient::DoorState`; ADR 0004); 12: streaming by
/// view radius (`ToServer::View`, `ToClient::FarTile`; docs/design/chunk-streaming.md); 13:
/// per-block state (`ToClient::ChunkState`, `ToClient::State`, `Keyframe::snow`;
/// docs/design/block-state.md); 14: box fills and rights (`ToServer::Fill`, `ToClient::FillDone`,
/// `ToClient::Rights`; docs/design/editor-camera-and-volumes.md); 15: content packs
/// (`ToClient::Packs`, `PackRef`, and a trailing `packs` list on `ToClient::Travel` and
/// `ToClient::Prepare`, of `PackSource`s, which changes their encoding, so this is a hard bump;
/// docs/design/content-packs.md section f); 16: respawning
/// (`ToServer::Respawn`; ADR 0008); 17: Component::Trigger, ToServer::Use, EntityWhy::NoSuchScript;
/// scripting, ADR 0003; and the block catalogue and signed packs: `Welcome` carries the world's
/// signed packs (`ToClient::Welcome`'s `signed_packs`; docs/design/signed-packs.md section 6),
/// `ToServer::UseBlock` (a lever, door or button used; docs/design/block-catalogue.md section 8),
/// the reserved players [`CIRCUIT_PLAYER`], [`REACTION_PLAYER`] and [`SCRIPT_PLAYER`], and `state::Kind::Charged`;
/// the editor's script upload (`ToServer::PutScript`, `ToClient::ScriptDone`; docs/design/scripting.md);
/// 18: `ToClient::Ghost`, a player who is a witness, drawn as a faint hollow ghost
/// (docs/design/witness.md), and `ToClient::Health`, a player's hearts in a world with damage on
/// (docs/design/health.md); `ToServer::Copy` and `ToServer::Paste`, a box read into the sender's
/// clipboard and written back from it, with `ToClient::CopyDone` (docs/design/copy-paste.md);
/// `ToClient::Elsewhere`, a player on the tile across an edge, placed by an offset
/// (docs/design/planet-edges.md); `ToClient::Agents`, the agents a player sees (Appear, Move,
/// Gone; docs/design/ai-navigation.md section 6) and `Component::Agent` in `ToClient::Entities`
/// join 18, as the 0.5 designs do; the palette gains the flowing water names `water_1` to
/// `water_8` at its end (docs/design/water.md), and the edits the water makes go out under
/// [`WATER_PLAYER`]. The 0.5 designs (health, char decay, copy-paste, planet edges) append to 18
/// rather than bumping again (docs/design/witness.md section 7). Sky and block light appends to 18
/// too (`ToClient::ChunkLight`, `ToClient::Light`, `LightChange`; docs/design/light.md section 2.6).
pub const PROTOCOL: u32 = 18;

/// The player number of the edits fire makes (a block burnt, a leaf gone to air). No real player
/// has it, so a client never takes such an edit for its own confirmation; it is logged as "fire".
/// Not `u32::MAX`: that is the server's number for a watcher (who is no player), so it must not
/// be taken for one.
pub const FIRE_PLAYER: u32 = u32::MAX - 1;
/// The player number of the edits a circuit makes (a door swapped open or shut by a lever's
/// network). Logged as "circuit". Like [`FIRE_PLAYER`], no real player has it.
pub const CIRCUIT_PLAYER: u32 = u32::MAX - 2;
/// The player number of the edits a reaction makes (a block burnt by a rule in
/// `data/reactions.json`). Logged as "reaction". Like [`FIRE_PLAYER`], no real player has it.
pub const REACTION_PLAYER: u32 = u32::MAX - 3;
/// The player number of the edits a script makes (docs/design/scripting.md). Logged under the
/// script's name. Like [`FIRE_PLAYER`], no real player has it.
pub const SCRIPT_PLAYER: u32 = u32::MAX - 4;
/// The player number of the edits the water makes (a flowing cell moves or fills, docs/design/water.md
/// section 6). Not logged: water is kept in the chunks, not the `edits` table. Like [`FIRE_PLAYER`],
/// no real player has it.
pub const WATER_PLAYER: u32 = u32::MAX - 5;
/// Most [`StateChange`]s in one [`ToClient::State`]. The receivers' cap: a longer one is refused
/// whole. (At most 13 bytes an entry, so this stays under [`MAX_MESSAGE`].)
pub const MAX_STATE_CHANGES: usize = 4096;
/// Most [`LightChange`]s in one [`ToClient::Light`]. The receivers' cap: a longer one is refused
/// whole. (At most 11 bytes an entry for cells within the world's bounds, so this stays under
/// [`MAX_MESSAGE`].)
pub const MAX_LIGHT_CHANGES: usize = 4096;

/// Most packs a world requires at once, and so most in one [`ToClient::Packs`] (or on a
/// [`ToClient::Travel`] or [`ToClient::Prepare`]). The receivers' cap: a longer list is refused
/// whole. (A [`PackRef`] is at most about 140 bytes and a [`PackSource`] about 110, so this stays
/// far under [`MAX_MESSAGE`].)
pub const MAX_PACKS: usize = 16;
/// Ids in the base's range: 0 is air, 1 to 2047 are base blocks, the expanded palette (content-packs.md section c).
/// The same numbers as [`crate::pack`], which owns them.
pub const PACK_BASE_IDS: u32 = crate::pack::offset(0) as u32;
/// Ids in one pack's range.
pub const PACK_RANGE: u32 = crate::pack::RANGE as u32;
/// Ranges a world may ever reserve.
pub const MAX_PACK_RANGES: u32 = crate::pack::MAX_RANGES as u32;

/// One pack a world requires (docs/design/content-packs.md section f). Block `i` of the pack
/// (in its `blocks.json` order) has server id `offset + i`. Block names are not sent: the
/// client reads them from the pack. Check a value from the network with [`PackRef::valid`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PackRef {
    /// 3 to 32 of `a-z`, `0-9` and `-`, not starting or ending with `-`
    pub id: String,
    /// 1 to 32 of `A-Z`, `a-z`, `0-9`, `.`, `+` and `-`
    pub version: String,
    /// BLAKE3-256 of the pack's `pack.json` bytes: 64 lowercase hex
    pub blake3: String,
    /// the first server id of the pack's range: `2048 + 255 * k` for `k` below [`MAX_PACK_RANGES`];
    /// 0 exactly when `count` is 0 (a pack that adds no blocks has no range to name)
    pub offset: u16,
    /// how many ids from `offset` the pack uses, 1 to [`PACK_RANGE`]; 0 for a pack of props alone
    /// (content-packs.md section f)
    pub count: u16,
}

impl PackRef {
    /// Checks the lengths, characters and ranges a pack reference from the network must have.
    /// Nothing from a rejected reference may be used (not as a path, not as a hash).
    pub fn valid(&self) -> bool {
        let id = self.id.as_bytes();
        let id_ok = (3..=32).contains(&id.len())
            && id.iter().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
            && id[0] != b'-'
            && id[id.len() - 1] != b'-';
        let version_ok = (1..=32).contains(&self.version.len())
            && self.version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'));
        let hash_ok = self.blake3.len() == 64 && self.blake3.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let start = (self.offset as u32).wrapping_sub(PACK_BASE_IDS);
        let offset_ok = self.offset as u32 >= PACK_BASE_IDS
            && start.is_multiple_of(PACK_RANGE)
            && start / PACK_RANGE < MAX_PACK_RANGES;
        // a pack with no blocks has no range: `offset` 0 and `count` 0 go together, and `offset` 0
        // with blocks (or a range with none) is refused
        let range_ok = if self.count == 0 { self.offset == 0 } else { offset_ok && self.count as u32 <= PACK_RANGE };
        id_ok && version_ok && hash_ok && range_ok
    }
}

/// Where to fetch one pack a world requires, with no id range: the form on
/// [`ToClient::Travel`] and [`ToClient::Prepare`]. The ranges belong to the destination world's
/// own history, so only it knows them; it sends full [`PackRef`]s in [`ToClient::Packs`] after
/// the client joins. Check a value from the network with [`PackSource::valid`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PackSource {
    /// as [`PackRef::id`]
    pub id: String,
    /// as [`PackRef::version`]
    pub version: String,
    /// as [`PackRef::blake3`]
    pub blake3: String,
}

impl PackSource {
    /// Checks the lengths and characters, exactly as [`PackRef::valid`] does for these three
    /// fields. Nothing from a rejected value may be used (not as a path, not as a hash).
    pub fn valid(&self) -> bool {
        // a PackRef with a legal range, so one set of rules judges the shared fields
        PackRef { id: self.id.clone(), version: self.version.clone(), blake3: self.blake3.clone(), offset: PACK_BASE_IDS as u16, count: 1 }.valid()
    }
}

/// Whether a [`ToClient::Travel`] or [`ToClient::Prepare`] list is one to use: no longer than
/// [`MAX_PACKS`], every source valid, and no pack id twice and no hash twice.
pub fn sane_sources(v: &[PackSource]) -> bool {
    v.len() <= MAX_PACKS
        && v.iter().all(PackSource::valid)
        && v.iter().enumerate().all(|(i, a)| v[..i].iter().all(|b| a.id != b.id && a.blake3 != b.blake3))
}

/// Whether a [`ToClient::Packs`] list is one to use: no longer than [`MAX_PACKS`], every
/// reference valid, and no pack id twice and no range twice (a world refuses such a list). Packs
/// with no blocks (`count` 0) have no range, so they all share offset 0 and only their ids differ.
pub fn sane_packs(v: &[PackRef]) -> bool {
    v.len() <= MAX_PACKS
        && v.iter().all(PackRef::valid)
        && v.iter().enumerate().all(|(i, a)| v[..i].iter().all(|b| a.id != b.id && (a.count == 0 || a.offset != b.offset)))
}

/// Whether a [`ToClient::State`] is one to apply: no longer than [`MAX_STATE_CHANGES`].
pub fn sane_changes(v: &[StateChange]) -> bool {
    v.len() <= MAX_STATE_CHANGES
}

/// One cell's light, as sent in [`ToClient::Light`] (protocol 18): the sky light and the block
/// light, each 0 to 15 (docs/design/light.md section 2.6). Check it with [`LightChange::valid`].
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightChange {
    pub cell: Cell,
    pub sky: u8,
    pub block: u8,
}

impl LightChange {
    /// Both values are 0 to 15. A value past 15 would not fit a chunk's one byte of light.
    pub fn valid(&self) -> bool {
        self.sky <= 15 && self.block <= 15
    }
}

/// Whether a [`ToClient::Light`] is one to apply: no longer than [`MAX_LIGHT_CHANGES`] and every
/// change [`LightChange::valid`]. A list that fails is refused whole, as [`sane_changes`] refuses
/// a long [`ToClient::State`].
pub fn sane_light_changes(v: &[LightChange]) -> bool {
    v.len() <= MAX_LIGHT_CHANGES && v.iter().all(LightChange::valid)
}

/// Most plots in one [`ToClient::Rights`]. The receivers' cap: a longer list is refused whole.
/// (At most 21 bytes a plot, so this stays under [`MAX_MESSAGE`].)
pub const MAX_RIGHTS_PLOTS: usize = 1024;

/// A plot's columns, as the client may build in them: `lo` inclusive, `hi` exclusive, as
/// [`crate::edit::PlotArea`]. `mine` says the player builds there. No account numbers go on the
/// wire.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlotRect {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
    /// the player builds in this plot
    pub mine: bool,
}

/// Whether a [`ToClient::Rights`] is one to use: no longer than [`MAX_RIGHTS_PLOTS`], and every
/// plot's `lo` corner is not past its `hi` corner.
pub fn sane_rights(plots: &[PlotRect]) -> bool {
    plots.len() <= MAX_RIGHTS_PLOTS && plots.iter().all(|p| p.x0 <= p.x1 && p.z0 <= p.z1)
}

/// Whether a [`ToClient::Welcome`]'s packs are ones to use: at most [`crate::signed_pack::MAX_WORLD_PACKS`]
/// and each one passing [`PackUse::check`] (the receivers' cap; a list that fails is refused whole).
pub fn sane_signed_packs(packs: &[PackUse]) -> bool {
    crate::signed_pack::check_uses(packs).is_ok()
}

/// The most chunks of full detail a client may ask for round it, before the world's own limit
/// clamps it further (64 chunks: 512 m).
pub const MAX_VIEW_RADIUS: u16 = 64;
/// The most coarser rings beyond full detail a client may ask for.
pub const MAX_VIEW_RINGS: u8 = 8;
/// The deepest a far tile's octree goes (a 256 m tile down to quarter-metre blocks is 10 levels).
pub const MAX_FAR_DEPTH: u8 = 12;
/// A far tile's side, in blocks: 256 m.
pub const FAR_TILE: i32 = crate::whole_blocks(256.0);

/// Voice channel: heard by players near the speaker.
pub const VOICE_NEARBY: u8 = 0;
/// Voice channel: heard by the speaker's raid party.
pub const VOICE_PARTY: u8 = 1;
/// Samples in one voice packet (20 ms at 16 kHz).
pub const VOICE_SAMPLES: u16 = 320;
/// Bytes of ADPCM data in one voice packet (4 bits per sample).
pub const VOICE_BYTES: usize = 160;
/// Most entities in one [`ToClient::Entities`] message.
pub const ENTITIES_PER_MESSAGE: usize = 512;
/// Largest frame the world server accepts: `bins/vox-server` sets its WebSocket
/// `max_message_size` to this and refuses bigger frames. Senders batch to stay under it: the
/// server splits entities so that no [`ToClient::Entities`] goes over this.
pub const MAX_MESSAGE: usize = 64 * 1024;

/// One packet of speech: 320 samples of 4-bit ADPCM, with the decoder's starting state.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VoicePacket {
    /// [`VOICE_NEARBY`] or [`VOICE_PARTY`]
    pub channel: u8,
    /// the speaker's packet number, so the listener can spot gaps
    pub seq: u32,
    /// samples in this packet; must be [`VOICE_SAMPLES`]
    pub samples: u16,
    /// the predictor the decoder starts from
    pub pred: i16,
    /// the step index the decoder starts from (0..=88)
    pub index: u8,
    /// the 4-bit codes, two per byte; must be [`VOICE_BYTES`] long
    pub data: Vec<u8>,
}

impl VoicePacket {
    /// Checks the sizes and ranges a packet from the network must have. Decoding and
    /// playing a packet that fails this is never safe, so reject it first.
    pub fn valid(&self) -> bool {
        self.channel <= VOICE_PARTY
            && self.samples == VOICE_SAMPLES
            && self.data.len() == VOICE_BYTES
            && self.index <= 88
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ToServer {
    Hello {
        protocol: u32,
        name: String,
        /// what the player looks like (opaque; passed on to the others)
        avatar: Vec<u8>,
        /// a sign-in token from the directory ([`crate::auth`]); a world that needs sign-in
        /// takes the player's name from it
        token: Option<String>,
    },
    /// Set `cell` to `block` (0 = air). `id` is the player's own number for it, echoed back.
    Edit { id: u32, cell: Cell, block: u16 },
    /// Where the player is (in blocks, feet) and their pose (opaque).
    Pose { at: [f32; 3], blob: Vec<u8> },
    /// Change the world's weather (its climate; the simulation takes it from there).
    Climate(crate::weather::Climate),
    /// Instead of `Hello`: watch the world without being in it (the front page's live view).
    /// A watcher gets the world, the edits, the weather and everyone's poses, but no names,
    /// is not a player, and may send nothing more. Added last, so older messages keep their
    /// numbers.
    Watch { protocol: u32 },
    /// Through the doorway called `portal` (to another world), from `side` (+1 from its +x/+z
    /// side, -1 the other), moving as `motion` says (the world holds it to what a player can
    /// do). The world checks you're there and answers [`ToClient::Travel`]. Added last, so older
    /// messages keep their numbers.
    Through { portal: String, side: i8, motion: Motion },
    /// A packet of speech from this player. Added last, so older messages keep their numbers.
    Voice(VoicePacket),
    /// Place entity `entity` (None: a new one) with `component`, or change it. `expect` is the
    /// seq of the last change to that entity the sender saw; an older one is refused as
    /// [`EntityWhy::Changed`]. Added last, so older messages keep their numbers.
    Put { id: u32, entity: Option<EntityId>, expect: Option<u64>, component: Component },
    /// Remove entity `entity`; `expect` as for [`ToServer::Put`]. Added last, so older messages
    /// keep their numbers.
    Remove { id: u32, entity: EntityId, expect: Option<u64> },
    /// Build the node `node` (the editor's build step). Added last, so older messages keep
    /// their numbers.
    Build { id: u32, node: EntityId },
    /// Undo the build the sender made as request `build` (its `id`): put back the blocks it
    /// changed, except those that have changed since. Answered with [`ToClient::EntityDone`]
    /// under `id` (then a [`ToClient::Notice`] with the counts), or refused. Added last, so older
    /// messages keep their numbers.
    Unbuild { id: u32, build: u32 },
    /// What to send me (protocol 12): the chunks of full detail within `radius` chunks of `centre`,
    /// `rings` coarser rings beyond from the far field, at most `budget_kbps` kilobits a second.
    /// Sent on joining and on crossing a chunk border. The world clamps it to its own limits
    /// ([`View::sane`] first). Until a player sends one, the world sends everything. Added last,
    /// so older messages keep their numbers.
    View(View),
    /// A box fill (protocol 14): every cell from `min` to `max` (inclusive corners, in any order)
    /// is set as `mode` ([`crate::edit::FillMode`]) says, with `block`. Answered with
    /// [`ToClient::FillDone`] under `id` when it ends, or refused with [`ToClient::EntityRefused`].
    /// Added last, so older messages keep their numbers.
    Fill { id: u32, min: Cell, max: Cell, block: u16, mode: crate::edit::FillMode },
    /// Ask to (re)spawn (protocol 16). In Limbo, go on to the world Limbo's settings name (once
    /// the wait has passed); elsewhere, go to Limbo (ADR 0008). Added last, so older messages keep
    /// their numbers.
    Respawn,
    /// Use the prop `prop` (protocol 17). The server checks the prop is within `edit::REACH` of
    /// the sender and the sender's use rate, then raises a `use` event for each trigger on it
    /// (docs/design/scripting.md, Wire). Added last, so older messages keep their numbers.
    Use { prop: EntityId },
    /// Use the block at `cell`, which the client says is block `id` (protocol 17): flip a lever,
    /// open a door, press a button. The server checks reach, rights and that the block is usable
    /// there. Added last, so older messages keep their numbers.
    UseBlock { id: u16, cell: Cell },
    /// Upload a script (protocol 17, docs/design/scripting.md, How a script gets there): the world
    /// checks it, compiles it once and keeps it. Answered under `id` with [`ToClient::ScriptDone`],
    /// or refused with [`ToClient::EntityRefused`]: `NotYours` for a player who is not an editor,
    /// `Invalid` for a script that does not check or compile, `TooMany` past the world's cap. Only
    /// an editor may send it, and it takes the sender's edit rate. Added last, so older messages
    /// keep their numbers.
    PutScript { id: u32, source: String },
    /// Copy the box from `min` to `max` (protocol 18, docs/design/copy-paste.md): the corners are
    /// inclusive and in any order, as a [`ToServer::Fill`]'s are. The world reads its blocks into the
    /// sender's clipboard (replacing any it had) and answers [`ToClient::CopyDone`] under `id`, or
    /// refuses with [`ToClient::EntityRefused`]. Added last, so older messages keep their numbers.
    Copy { id: u32, min: Cell, max: Cell },
    /// Paste the sender's clipboard with its lowest corner at `at` (protocol 18, copy-paste.md): `turn`
    /// is quarter turns clockwise seen from above (0 to 3), `mirror` flips it along x before the turn,
    /// and `air` says whether clipboard air clears the cells it covers (false leaves them alone). Done
    /// as one fill job, answered with [`ToClient::FillDone`] under `id`, or refused with
    /// [`ToClient::EntityRefused`]. Added last, so older messages keep their numbers.
    Paste { id: u32, at: Cell, turn: u8, mirror: bool, air: bool },
}

/// A player's view: see [`ToServer::View`].
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub centre: ChunkKey,
    /// chunks of full detail round `centre`
    pub radius: u16,
    /// coarser rings beyond, from the far field
    pub rings: u8,
    /// kilobits a second for chunks and far tiles; 0 is the world's own default
    pub budget_kbps: u32,
}

impl View {
    /// Within what any world allows ([`MAX_VIEW_RADIUS`], [`MAX_VIEW_RINGS`]); a world then
    /// clamps it to its own, smaller limits.
    pub fn sane(self) -> View {
        View { radius: self.radius.min(MAX_VIEW_RADIUS), rings: self.rings.min(MAX_VIEW_RINGS), ..self }
    }
}

/// An edit the server made.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Applied {
    /// the world's edit number: every player sees edits in this order
    pub seq: u64,
    pub player: u32,
    /// the player's own number for the edit
    pub id: u32,
    pub cell: Cell,
    pub block: u16,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ToClient {
    Welcome {
        you: u32,
        world: String,
        /// block names in id order (id = index + 1)
        palette: Vec<String>,
        block_size: f32,
        bounds: Bounds,
        /// where to start, in blocks (feet)
        spawn: [f32; 3],
        /// the world's own settings as JSON: its sky ("earth" or "void"), time of day, clouds
        settings: String,
        /// the name you go by here (from your sign-in, when the world checks it)
        name: String,
        /// the world's packs, resolved by the server: the versions and files every player uses.
        /// At most [`crate::signed_pack::MAX_WORLD_PACKS`]; see [`sane_signed_packs`]. Added last, so older
        /// messages keep their numbers.
        signed_packs: Vec<PackUse>,
    },
    Chunk { key: ChunkKey, version: u32, data: Vec<u8> },
    /// All the chunks have been sent.
    Ready,
    Edits(Vec<Applied>),
    Refused { id: u32, why: Why },
    Joined { player: u32, name: String, avatar: Vec<u8> },
    Left { player: u32 },
    Pose { player: u32, blob: Vec<u8> },
    /// The world's weather: all of it, on joining, every 15 seconds and when it changes.
    /// Players simulate it themselves in between.
    Weather(Box<crate::weather::Keyframe>),
    /// The server is closing this connection.
    Bye { why: String },
    /// You can't have got there: go back to `at` (blocks, feet). Added last, so older messages
    /// keep their numbers.
    Correct { at: [f32; 3] },
    /// Go through: connect to `url` (as a portal's url: `":7781"`, `"/w/7781/ws"` or whole),
    /// saying hello with `ticket` if there is one (it's for that world only, once, for a
    /// minute), and arrive at `arrive` (blocks, feet), which is where the world there puts you,
    /// moving as `motion` says (already in that world's frame). `frame` is how this world meets
    /// that one (a point here is `frame.point(p)` there).
    /// `packs` (protocol 15) are the packs the world there requires, so the client can fetch any
    /// it lacks before the hop; at most [`MAX_PACKS`] (see [`sane_sources`]).
    Travel { url: String, ticket: Option<String>, arrive: [f32; 3], motion: Motion, frame: Frame, packs: Vec<PackSource> },
    /// Something everyone here should know (a dungeon's objective reached), shown for a moment.
    Notice { text: String },
    /// Speech from `player`, passed on by the server. Added last, so older messages keep
    /// their numbers.
    Voice { player: u32, packet: VoicePacket },
    /// Changes to the world's entities, in `seq` order, at most [`ENTITIES_PER_MESSAGE`] to a
    /// message. Added last, so older messages keep their numbers.
    Entities(Vec<EntityChange>),
    /// A [`ToServer::Put`], [`ToServer::Remove`] or [`ToServer::Build`] that was refused; sent
    /// to its sender only. Added last, so older messages keep their numbers.
    EntityRefused { id: u32, why: EntityWhy },
    /// A [`ToServer::Put`] or [`ToServer::Remove`] was applied (a portal a Builder is charged
    /// for: when it was placed); sent to its sender only, after the [`ToClient::Entities`]
    /// that carries the change. `entity` and `seq` are the change's own. Added last, so older
    /// messages keep their numbers.
    EntityDone { id: u32, entity: EntityId, seq: u64 },
    /// A crossing is near (ADR 0004): `url` is where it leads, `frame` how that world meets this
    /// one, so the far side can be fetched and drawn in place before you get there. `ticket`,
    /// when there is one, lets you watch it ahead of time; the crossing itself still comes as a
    /// [`ToClient::Travel`]. `packs` (protocol 15) are as on [`ToClient::Travel`]. Added last, so
    /// older messages keep their numbers.
    Prepare { url: String, ticket: Option<String>, frame: Frame, packs: Vec<PackSource> },
    /// What the doorway called `portal` shows about where it leads: sent when it changes, and
    /// for every doorway checked so far after the welcome. Added last, so older messages keep
    /// their numbers.
    DoorState { portal: String, state: DoorState },
    /// Part of the far field (protocol 12): the octree of the 256 m tile `key` (in tiles: block
    /// position div [`FAR_TILE`]), down to `depth` levels, breadth first
    /// (docs/design/chunk-streaming.md §5). Sent under the same view and budget as chunks. A
    /// client checks it with [`far_tile_ok`] before reading `bytes`. Added last, so older
    /// messages keep their numbers.
    FarTile { key: [i32; 3], depth: u8, bytes: Vec<u8> },
    /// The per-block state of the chunk `key` (protocol 13, docs/design/block-state.md): after
    /// the [`ToClient::Chunk`] for it, and sent only for chunks that have any. `data` is
    /// [`crate::state::ChunkStates::encode`]. Added last, so older messages keep their numbers.
    ChunkState { key: ChunkKey, data: Vec<u8> },
    /// State changes, once per simulation tick, in the order they were made (protocol 13). At most
    /// [`MAX_STATE_CHANGES`]; see [`sane_changes`]. Added last, so older messages keep their
    /// numbers.
    State(Vec<StateChange>),
    /// A box fill ended (protocol 14): `changed` cells were written and `left` were not (cells in
    /// plots the sender may not build in). `seq` is the world's edit number for the fill, as
    /// [`ToClient::EntityDone`]'s is for its change. Sent to the sender only. Added last, so older
    /// messages keep their numbers.
    FillDone { id: u32, seq: u64, changed: u32, left: u32 },
    /// The sender's editing rights (protocol 14): whether they may edit any box (`editor`), and
    /// their plots, at most [`MAX_RIGHTS_PLOTS`] (see [`sane_rights`]). Sent after
    /// [`ToClient::Welcome`], and when the answer or the plots change. Added last, so older
    /// messages keep their numbers.
    Rights { editor: bool, plots: Vec<PlotRect> },
    /// The packs this world requires (protocol 15, docs/design/content-packs.md section f): sent
    /// after [`ToClient::Welcome`] and before any chunk. At most [`MAX_PACKS`]; see
    /// [`sane_packs`]. A client that lacks one refuses to join. Added last, so older messages
    /// keep their numbers.
    Packs { required: Vec<PackRef> },
    /// A [`ToServer::PutScript`] was kept: `hash` is the script's name (the first 16 bytes of its
    /// BLAKE3 hash, as zones and props are named), which a Trigger names. Sent to the sender only.
    /// Added last, so older messages keep their numbers.
    ScriptDone { id: u32, hash: [u8; 16] },
    /// `player` is a witness (protocol 18, docs/design/witness.md): drawn as a faint hollow ghost,
    /// not a body. Added last, so older messages keep their numbers.
    Ghost { player: u32 },
    /// The player's hearts (protocol 18, docs/design/health.md section g): `hp` of `max` half-hearts.
    /// Sent to that player only, after the welcome in a world with damage on, and each time `hp`
    /// changes; never sent when damage is off. Added last, so older messages keep their numbers.
    Health { hp: u8, max: u8 },
    /// The answer to a [`ToServer::Copy`] (protocol 18, docs/design/copy-paste.md): the clipboard's
    /// `size` and how many of its `solid` cells are not air. Sent to the sender only; the cells never
    /// return. Added last, so older messages keep their numbers.
    CopyDone { id: u32, size: [u8; 3], solid: u32 },
    /// `player` stands on the planet tile across an edge (protocol 18, docs/design/planet-edges.md).
    /// Their pose blob is in that tile's frame: their poses are placed at `at + offset`, where
    /// `offset` is in blocks. Never dropped: a missed offset would draw the player in the wrong
    /// place. Added last, so older messages keep their numbers.
    Elsewhere { player: u32, offset: [i32; 3] },
    /// The agents this player sees (protocol 18, docs/design/ai-navigation.md section 6): `Appear`,
    /// `Move` and `Gone` changes, at most [`MAX_AGENT_CHANGES`] (see [`sane_agents`]). Never
    /// dropped: an `Appear` or `Gone` is not re-sent. Added last, so older messages keep their
    /// numbers.
    Agents(Vec<AgentChange>),
    /// The light of the chunk `key` (protocol 18, docs/design/light.md section 2.6): after the
    /// [`ToClient::Chunk`] for it, and only when its light is not uniform-dark. `data` is
    /// [`crate::light::ChunkLight::encode`]; a client reads it with
    /// [`crate::light::ChunkLight::decode`], which checks it first. Added last, so older messages
    /// keep their numbers.
    ChunkLight { key: ChunkKey, data: Vec<u8> },
    /// Light changes once a fill settles (protocol 18). At most [`MAX_LIGHT_CHANGES`]; see
    /// [`sane_light_changes`]. Added last, so older messages keep their numbers.
    Light(Vec<LightChange>),
}

/// Most agent changes in one [`ToClient::Agents`]. The receivers' cap: a longer list is refused whole.
/// (At most 64 bytes of model and 32 characters of name a change, so this stays under [`MAX_MESSAGE`].)
pub const MAX_AGENT_CHANGES: usize = 256;

/// Units of an agent's position: `at` is in 1/16 of a block.
pub const AGENT_UNITS: i32 = 16;

/// What an agent looks like and does, as one player sees it. `id` is the agent's entity id
/// (`EntityId.0`); `at` is in 1/16 blocks ([`AGENT_UNITS`]), `yaw` in 256 steps of a full turn.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum AgentChange {
    /// the agent comes into view, with everything a client needs to draw it
    Appear { id: u32, look: crate::agent::Look, name: String, at: [i32; 3], yaw: u8 },
    /// the agent moved, turned or changed animation; `tick` is the world's tick it was made on
    Move { id: u32, at: [i32; 3], yaw: u8, anim: Anim, tick: u32 },
    /// the agent went out of view or was removed
    Gone { id: u32 },
}

/// How an agent is animated: more appended later.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim {
    Idle,
    Walk,
    Run,
    Fall,
}

/// Whether a [`ToClient::Agents`] is one to use: no longer than [`MAX_AGENT_CHANGES`], every
/// `Appear`'s name at most [`crate::agent::MAX_NAME`] characters with no control characters, and
/// every character model at most [`crate::agent::MAX_MODEL`] bytes with no control characters.
/// A list that fails is refused whole.
pub fn sane_agents(v: &[AgentChange]) -> bool {
    fn clean(s: &str) -> bool {
        !s.chars().any(char::is_control)
    }
    v.len() <= MAX_AGENT_CHANGES
        && v.iter().all(|c| match c {
            AgentChange::Appear { name, look, .. } => {
                name.chars().count() <= crate::agent::MAX_NAME
                    && clean(name)
                    && match look {
                        crate::agent::Look::Character { model } => model.len() <= crate::agent::MAX_MODEL && clean(model),
                        _ => true,
                    }
            }
            _ => true,
        })
}

/// Whether a far tile from the network is one to read: not too deep, and no bigger than a frame.
pub fn far_tile_ok(depth: u8, bytes: &[u8]) -> bool {
    depth <= MAX_FAR_DEPTH && bytes.len() <= MAX_MESSAGE
}

/// A change to one entity: its new component, or `None` when it was removed.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EntityChange {
    /// the world's edit number for this change (shared with the edits)
    pub seq: u64,
    pub entity: EntityId,
    pub component: Option<Component>,
}

impl ToClient {
    /// May be dropped when a player can't keep up (a newer one will follow).
    pub fn droppable(&self) -> bool {
        // (a missed weather keyframe is made up by the next one)
        matches!(self, ToClient::Pose { .. } | ToClient::Weather(_) | ToClient::Voice { .. })
    }
}

pub fn encode<T: Serialize>(m: &T) -> Vec<u8> {
    postcard::to_stdvec(m).expect("encode")
}

pub fn decode<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T, String> {
    postcard::from_bytes(b).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::FillMode;
    use crate::entity::{Axis, Dest, Portal, Spawn};

    fn pack(id: &str, k: u16) -> PackRef {
        PackRef { id: id.into(), version: "1.0.0".into(), blake3: "ab".repeat(32), offset: crate::pack::offset(k as usize) as u16, count: 5 }
    }

    fn source(id: &str) -> PackSource {
        PackSource { id: id.into(), version: "1.0.0".into(), blake3: format!("{:0>64}", id.len() * 7 + id.bytes().map(|b| b as usize).sum::<usize>()) }
    }

    fn spawn() -> Component {
        Component::Spawn(Spawn { at: [1.0, 2.0, 3.0], yaw: 90.0 })
    }

    #[test]
    fn round_trips() {
        let msgs = vec![
            ToClient::Welcome {
                you: 3,
                world: "yard".into(),
                palette: vec!["grass".into(), "stone".into()],
                block_size: crate::BLOCK_M,
                bounds: Bounds::default(),
                spawn: [0.5, 0.0, 0.5],
                settings: r#"{"sky":"void"}"#.into(),
                name: "Sam".into(),
                signed_packs: vec![
                    PackUse { name: "vox".into(), publisher: "ab".repeat(32), version: 3, id: "cd".repeat(32), urls: vec!["https://vox.fail/packs".into()] },
                    PackUse { name: "acme-castle".into(), publisher: "01".repeat(32), version: 1, id: "23".repeat(32), urls: vec![] },
                ],
            },
            ToClient::Chunk { key: ChunkKey([-1, 0, 2]), version: 9, data: vec![1, 2, 3] },
            ToClient::Ready,
            ToClient::Edits(vec![Applied { seq: 1 << 40, player: 2, id: 7, cell: [-5, 3, 100], block: 0 }]),
            ToClient::Refused { id: 4, why: Why::TooFar },
            ToClient::Joined { player: 1, name: "Ann".into(), avatar: vec![9] },
            ToClient::Left { player: 1 },
            ToClient::Pose { player: 1, blob: vec![0; 40] },
            ToClient::Bye { why: "full".into() },
            ToClient::Correct { at: [1.0, 2.0, 3.0] },
            ToClient::Travel {
                url: ":7781".into(),
                ticket: Some("t1.a.b".into()),
                arrive: [0.0, 0.0, 11.5],
                motion: Motion { velocity: [0.0, -40.0, 1.0], yaw: 1.5 },
                frame: Frame { offset: [4096.0, -8000.0, 0.0], turn: 0.5 },
                packs: vec![source("cave-stone")],
            },
            ToClient::Notice { text: "The altar: reached".into() },
            ToClient::Entities(vec![
                EntityChange { seq: 1 << 40, entity: EntityId(3), component: Some(spawn()) },
                EntityChange { seq: (1 << 40) | 1, entity: EntityId(4), component: None },
            ]),
            ToClient::EntityRefused { id: 5, why: EntityWhy::Changed },
            ToClient::EntityDone { id: 6, entity: EntityId(3), seq: (1 << 40) | 2 },
            ToClient::ScriptDone { id: 9, hash: [7; 16] },
            ToClient::Ghost { player: 4 },
            ToClient::Health { hp: 7, max: 20 },
            ToClient::CopyDone { id: 14, size: [2, 3, 4], solid: 17 },
            ToClient::Elsewhere { player: 4, offset: [-1024, 0, 2048] },
            ToClient::Prepare { url: "/w/sea/ws".into(), ticket: None, frame: Frame::moved([0.0, -8000.0, 0.0]), packs: vec![] },
            ToClient::Prepare { url: "/w/sea/ws".into(), ticket: None, frame: Frame::SAME, packs: vec![source("lunar-dust")] },
            ToClient::DoorState { portal: "Down Gate".into(), state: DoorState::Restricted(crate::travel::Restriction::Party) },
            ToClient::FarTile { key: [-1, 0, 3], depth: 6, bytes: vec![0xff, 3, 0, 1] },
            ToClient::ChunkState { key: ChunkKey([0, -2, 5]), data: vec![1, 2, 3] },
            ToClient::State(vec![
                StateChange { cell: [1, -2, 3], kind: 1, value: 40_000 },
                StateChange { cell: [1, -2, 3], kind: 9, value: 0 },
            ]),
            ToClient::FillDone { id: 8, seq: (1 << 40) | 3, changed: 4096, left: 12 },
            ToClient::Rights {
                editor: false,
                plots: vec![PlotRect { x0: -16, z0: 0, x1: 16, z1: 32, mine: true }, PlotRect { x0: 16, z0: 0, x1: 48, z1: 32, mine: false }],
            },
            ToClient::Packs { required: vec![] },
            ToClient::Packs { required: vec![pack("cave-stone", 0), pack("lunar-dust", 1)] },
            ToClient::Agents(vec![
                AgentChange::Appear { id: 7, look: crate::agent::Look::Character { model: "villager".into() }, name: "Mabel".into(), at: [16, -32, 8], yaw: 64 },
                AgentChange::Move { id: 7, at: [20, -32, 9], yaw: 65, anim: Anim::Walk, tick: 1234 },
                AgentChange::Gone { id: 7 },
            ]),
            ToClient::ChunkLight { key: ChunkKey([-1, 0, 2]), data: vec![0x0f, 0x10, 0xff, 0x00] },
            ToClient::Light(vec![LightChange { cell: [-5, 3, 100], sky: 15, block: 0 }, LightChange { cell: [0, 0, 0], sky: 0, block: 7 }]),
        ];
        for m in msgs {
            let back: ToClient = decode(&encode(&m)).unwrap();
            assert_eq!(back, m);
        }
        let m = ToServer::Hello { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![1], token: Some("w1.a.b".into()) };
        assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
        let m = ToServer::Through { portal: "yard".into(), side: -1, motion: Motion { velocity: [1.0, -2.0, 3.0], yaw: 0.25 } };
        assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
        let m = ToServer::Edit { id: 1, cell: [1, -2, 3], block: 5 };
        assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
        // an edit is small
        assert!(encode(&m).len() < 12);

        let msgs = vec![
            ToServer::Put { id: 1, entity: None, expect: None, component: spawn() },
            ToServer::Put { id: 2, entity: Some(EntityId(3)), expect: Some(1 << 40), component: spawn() },
            ToServer::Remove { id: 3, entity: EntityId(3), expect: None },
            ToServer::Build { id: 4, node: EntityId(9) },
            ToServer::Unbuild { id: 5, build: 4 },
            ToServer::View(View { centre: ChunkKey([-3, 0, 12]), radius: 16, rings: 3, budget_kbps: 4000 }),
            ToServer::Fill { id: 9, min: [-3, 0, 5], max: [2, 9, 40], block: 4, mode: FillMode::Solid },
            ToServer::Fill { id: 10, min: [2, 9, 40], max: [-3, 0, 5], block: 0, mode: FillMode::Hollow },
            ToServer::Fill { id: 11, min: [0, 0, 0], max: [7, 3, 7], block: 4, mode: FillMode::Walls },
            ToServer::Fill { id: 12, min: [0, 0, 0], max: [7, 3, 7], block: 4, mode: FillMode::Replace { from: 2 } },
            ToServer::Respawn,
            ToServer::Use { prop: EntityId(12) },
            ToServer::UseBlock { id: 65535, cell: [-3, 0, 12] },
            ToServer::UseBlock { id: 1, cell: [0, 0, 0] },
            ToServer::PutScript { id: 13, source: "print('hi')\n".into() },
            ToServer::Copy { id: 14, min: [-3, 0, 12], max: [4, 9, 40] },
            ToServer::Paste { id: 15, at: [-3, 0, 12], turn: 3, mirror: true, air: false },
        ];
        for m in msgs {
            assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
        }
    }

    #[test]
    fn a_full_batch_of_typical_portals_fits_one_message() {
        let portal = Component::Portal(Portal {
            name: "yard gate".into(),
            at: [0.0, 0.0, 11.5],
            axis: Axis::Z,
            size: [8.0, 16.0],
            yaw: 180.0,
            level: "void".into(),
            to: Dest::Url { url: ":7781".into(), arrive: [0.0, 0.0, -39.5] },
            key: Some(-1_234_567_890),
        });
        let batch: Vec<EntityChange> = (0..ENTITIES_PER_MESSAGE as u32)
            .map(|i| EntityChange { seq: (1 << 40) | i as u64, entity: EntityId(i), component: Some(portal.clone()) })
            .collect();
        let bytes = encode(&ToClient::Entities(batch.clone()));
        assert!(bytes.len() < MAX_MESSAGE, "a batch is {} bytes", bytes.len());
        assert_eq!(decode::<ToClient>(&bytes).unwrap(), ToClient::Entities(batch));
    }

    fn voice() -> VoicePacket {
        VoicePacket {
            channel: VOICE_PARTY,
            seq: 42,
            samples: VOICE_SAMPLES,
            pred: -300,
            index: 88,
            data: vec![0x5a; VOICE_BYTES],
        }
    }

    #[test]
    fn voice_round_trips_and_is_small() {
        let m = ToServer::Voice(voice());
        let bytes = encode(&m);
        assert_eq!(decode::<ToServer>(&bytes).unwrap(), m);
        assert!(bytes.len() < 200, "voice packet is {} bytes", bytes.len());

        let m = ToClient::Voice { player: 9, packet: voice() };
        let bytes = encode(&m);
        assert_eq!(decode::<ToClient>(&bytes).unwrap(), m);
        assert!(bytes.len() < 200, "voice packet is {} bytes", bytes.len());
        assert!(m.droppable());
    }

    #[test]
    fn voice_valid_rejects_bad_packets() {
        assert!(voice().valid());
        let mut p = voice();
        p.channel = 2;
        assert!(!p.valid());
        let mut p = voice();
        p.samples = VOICE_SAMPLES - 1;
        assert!(!p.valid());
        let mut p = voice();
        p.data.pop();
        assert!(!p.valid());
        let mut p = voice();
        p.index = 89;
        assert!(!p.valid());
    }

    #[test]
    fn old_variants_keep_their_first_byte() {
        // the variant index is the first byte postcard writes; old players rely on it
        assert_eq!(encode(&ToServer::Hello { protocol: PROTOCOL, name: String::new(), avatar: vec![], token: None })[0], 0);
        assert_eq!(encode(&ToServer::Edit { id: 0, cell: [0, 0, 0], block: 0 })[0], 1);
        assert_eq!(encode(&ToServer::Watch { protocol: PROTOCOL })[0], 4);
        assert_eq!(encode(&ToServer::Through { portal: String::new(), side: 1, motion: Motion::default() })[0], 5);
        assert_eq!(encode(&ToServer::Voice(voice()))[0], 6);
        assert_eq!(encode(&ToClient::Ready)[0], 2);
        assert_eq!(encode(&ToClient::Correct { at: [0.0; 3] })[0], 10);
        assert_eq!(encode(&ToClient::Travel { url: String::new(), ticket: None, arrive: [0.0; 3], motion: Motion::default(), frame: Frame::SAME, packs: vec![] })[0], 11);
        assert_eq!(encode(&ToClient::Notice { text: String::new() })[0], 12);
        assert_eq!(encode(&ToClient::Voice { player: 0, packet: voice() })[0], 13);
        assert_eq!(encode(&ToServer::Put { id: 0, entity: None, expect: None, component: spawn() })[0], 7);
        assert_eq!(encode(&ToServer::Remove { id: 0, entity: EntityId(0), expect: None })[0], 8);
        assert_eq!(encode(&ToServer::Build { id: 0, node: EntityId(0) })[0], 9);
        assert_eq!(encode(&ToServer::Unbuild { id: 0, build: 0 })[0], 10);
        assert_eq!(encode(&ToClient::Entities(vec![]))[0], 14);
        assert_eq!(encode(&ToClient::EntityRefused { id: 0, why: EntityWhy::Invalid })[0], 15);
        assert_eq!(encode(&ToClient::EntityDone { id: 0, entity: EntityId(0), seq: 0 })[0], 16);
        assert_eq!(encode(&ToClient::Prepare { url: String::new(), ticket: None, frame: Frame::SAME, packs: vec![] })[0], 17);
        assert_eq!(encode(&ToClient::DoorState { portal: String::new(), state: DoorState::Unknown })[0], 18);
        assert_eq!(encode(&ToClient::FarTile { key: [0; 3], depth: 0, bytes: vec![] })[0], 19);
        assert_eq!(encode(&ToServer::View(View { centre: ChunkKey([0; 3]), radius: 0, rings: 0, budget_kbps: 0 }))[0], 11);
        assert_eq!(encode(&ToClient::ChunkState { key: ChunkKey([0; 3]), data: vec![] })[0], 20);
        assert_eq!(encode(&ToClient::State(vec![]))[0], 21);
        assert_eq!(encode(&ToServer::Fill { id: 0, min: [0; 3], max: [0; 3], block: 0, mode: FillMode::Solid })[0], 12);
        assert_eq!(encode(&ToClient::FillDone { id: 0, seq: 0, changed: 0, left: 0 })[0], 22);
        assert_eq!(encode(&ToClient::Rights { editor: false, plots: vec![] })[0], 23);
        assert_eq!(encode(&ToServer::Respawn)[0], 13);
        assert_eq!(encode(&ToServer::Use { prop: EntityId(0) })[0], 14);
        assert_eq!(encode(&ToClient::Packs { required: vec![] })[0], 24);
        assert_eq!(encode(&ToServer::UseBlock { id: 0, cell: [0; 3] })[0], 15);
        assert_eq!(encode(&ToServer::PutScript { id: 0, source: String::new() })[0], 16);
        assert_eq!(encode(&ToClient::ScriptDone { id: 0, hash: [0; 16] })[0], 25);
        assert_eq!(encode(&ToClient::Ghost { player: 0 })[0], 26);
        assert_eq!(encode(&ToClient::Health { hp: 0, max: 0 })[0], 27);
        assert_eq!(encode(&ToServer::Copy { id: 0, min: [0; 3], max: [0; 3] })[0], 17);
        assert_eq!(encode(&ToServer::Paste { id: 0, at: [0; 3], turn: 0, mirror: false, air: false })[0], 18);
        assert_eq!(encode(&ToClient::CopyDone { id: 0, size: [0; 3], solid: 0 })[0], 28);
        assert_eq!(encode(&ToClient::Elsewhere { player: 0, offset: [0; 3] })[0], 29);
        assert_eq!(encode(&ToClient::Agents(vec![]))[0], 30);
        // light came after the agents on main, so it takes 31 and 32, not the 30 and 31 it had on
        // its own branch. Nothing before it moves.
        assert_eq!(encode(&ToClient::ChunkLight { key: ChunkKey([0; 3]), data: vec![] })[0], 31);
        assert_eq!(encode(&ToClient::Light(vec![]))[0], 32);
    }

    #[test]
    fn copy_and_paste_are_small() {
        // a copy or a paste is a few dozen bytes at most, and the answer under 20: no message
        // comes near `MAX_MESSAGE` (docs/design/copy-paste.md section 2)
        let paste = ToServer::Paste { id: u32::MAX, at: [i32::MIN, i32::MIN, i32::MIN], turn: 3, mirror: true, air: true };
        let copy = ToServer::Copy { id: u32::MAX, min: [i32::MIN; 3], max: [i32::MAX; 3] };
        let done = ToClient::CopyDone { id: u32::MAX, size: [64, 64, 64], solid: u32::MAX };
        assert!(encode(&paste).len() < 64, "a Paste is {} bytes", encode(&paste).len());
        assert!(encode(&copy).len() < 64, "a Copy is {} bytes", encode(&copy).len());
        assert!(encode(&done).len() < 20, "a CopyDone is {} bytes", encode(&done).len());
    }

    #[test]
    fn the_older_server_messages_keep_their_first_byte() {
        // the variants that the pins above do not reach: with the protocol 18 bump, nothing
        // before ChunkLight may move, so each of these is checked here too
        let welcome = ToClient::Welcome {
            you: 0,
            world: String::new(),
            palette: vec![],
            block_size: 0.0,
            bounds: Bounds::default(),
            spawn: [0.0; 3],
            settings: String::new(),
            name: String::new(),
            signed_packs: vec![],
        };
        assert_eq!(encode(&welcome)[0], 0);
        assert_eq!(encode(&ToClient::Chunk { key: ChunkKey([0; 3]), version: 0, data: vec![] })[0], 1);
        assert_eq!(encode(&ToClient::Edits(vec![]))[0], 3);
        assert_eq!(encode(&ToClient::Refused { id: 0, why: Why::TooFar })[0], 4);
        assert_eq!(encode(&ToClient::Joined { player: 0, name: String::new(), avatar: vec![] })[0], 5);
        assert_eq!(encode(&ToClient::Left { player: 0 })[0], 6);
        assert_eq!(encode(&ToClient::Pose { player: 0, blob: vec![] })[0], 7);
        assert_eq!(encode(&ToClient::Bye { why: String::new() })[0], 9);
    }

    #[test]
    fn pack_refs_from_the_network_are_held_to_limits() {
        assert!(pack("cave-stone", 0).valid());
        assert!(pack("abc", 63).valid(), "the last range");
        let good = pack("cave-stone", 0);
        let bad = |f: &dyn Fn(&mut PackRef)| {
            let mut p = good.clone();
            f(&mut p);
            assert!(!p.valid(), "{p:?}");
        };
        bad(&|p| p.id = "ab".into());
        bad(&|p| p.id = "a".repeat(33));
        bad(&|p| p.id = "-cave".into());
        bad(&|p| p.id = "cave-".into());
        bad(&|p| p.id = "Cave".into());
        bad(&|p| p.id = "../cave".into());
        bad(&|p| p.version = String::new());
        bad(&|p| p.version = "1".repeat(33));
        bad(&|p| p.version = "1/2".into());
        bad(&|p| p.blake3 = "ab".repeat(31));
        bad(&|p| p.blake3 = "AB".repeat(32));
        bad(&|p| p.blake3 = "zz".repeat(32));
        bad(&|p| p.offset = 0);
        bad(&|p| p.offset = PACK_BASE_IDS as u16 - 1);
        bad(&|p| p.offset = PACK_BASE_IDS as u16 + 1);
        bad(&|p| p.offset = crate::pack::offset(64) as u16);
        bad(&|p| p.offset = u16::MAX);
        bad(&|p| p.count = 256);
        // a pack with no blocks: offset 0 and count 0 together, never one without the other
        bad(&|p| p.count = 0);
        let props_only = PackRef { offset: 0, count: 0, ..good.clone() };
        assert!(props_only.valid());
        assert!(!PackRef { offset: crate::pack::offset(0) as u16, ..props_only.clone() }.valid(), "a range with no blocks");
        assert!(!PackRef { offset: 0, count: 1, ..props_only.clone() }.valid(), "blocks with no range");
        assert!(!PackRef { offset: 1, ..props_only }.valid());
    }

    #[test]
    fn a_pack_list_is_capped_and_has_no_repeats() {
        let list: Vec<PackRef> = (0..MAX_PACKS as u16).map(|k| pack(&format!("pack-{k}"), k)).collect();
        assert!(sane_packs(&[]));
        assert!(sane_packs(&list));
        let mut long = list.clone();
        long.push(pack("one-more", 16));
        assert!(!sane_packs(&long));
        assert!(!sane_packs(&[pack("same", 0), pack("same", 1)]), "one id twice");
        assert!(!sane_packs(&[pack("one-one", 0), pack("two-two", 0)]), "one range twice");
        assert!(!sane_packs(&[PackRef { count: 0, ..pack("none", 0) }]), "a range with no blocks");
    }

    #[test]
    fn packs_with_no_blocks_may_share_offset_zero() {
        let props = |id: &str| PackRef { offset: 0, count: 0, ..pack(id, 0) };
        assert!(sane_packs(&[props("props-one")]));
        assert!(sane_packs(&[props("props-one"), pack("cave-stone", 0), props("props-two")]));
        assert!(!sane_packs(&[props("props-one"), props("props-one")]), "one id twice");
        let m = ToClient::Packs { required: vec![props("props-one")] };
        assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
    }

    #[test]
    fn pack_sources_are_held_to_limits_and_have_no_repeats() {
        assert!(source("cave-stone").valid());
        for bad in [
            PackSource { id: "ab".into(), ..source("cave-stone") },
            PackSource { id: "../cave".into(), ..source("cave-stone") },
            PackSource { version: "1/2".into(), ..source("cave-stone") },
            PackSource { version: String::new(), ..source("cave-stone") },
            PackSource { blake3: "AB".repeat(32), ..source("cave-stone") },
            PackSource { blake3: "ab".repeat(31), ..source("cave-stone") },
        ] {
            assert!(!bad.valid(), "{bad:?}");
        }
        let list: Vec<PackSource> = (0..MAX_PACKS).map(|k| source(&format!("pack-{k}"))).collect();
        assert!(sane_sources(&[]));
        assert!(sane_sources(&list));
        let mut long = list.clone();
        long.push(source("one-more"));
        assert!(!sane_sources(&long));
        assert!(!sane_sources(&[source("same"), PackSource { blake3: "cd".repeat(32), ..source("same") }]), "one id twice");
        assert!(!sane_sources(&[source("one-one"), PackSource { id: "two-two".into(), ..source("one-one") }]), "one hash twice");
    }

    #[test]
    fn the_largest_packs_message_stays_a_frame() {
        let big = PackRef { id: "a".repeat(32), version: "9".repeat(32), blake3: "f".repeat(64), offset: u16::MAX, count: u16::MAX };
        let m = ToClient::Packs { required: vec![big.clone(); MAX_PACKS] };
        let bytes = encode(&m);
        assert!(bytes.len() < MAX_MESSAGE, "a full Packs is {} bytes", bytes.len());
        assert_eq!(decode::<ToClient>(&bytes).unwrap(), m);
        // Travel and Prepare carry the same list, without ranges
        let big_source = PackSource { id: big.id.clone(), version: big.version.clone(), blake3: big.blake3.clone() };
        let t = ToClient::Travel {
            url: "x".repeat(200),
            ticket: Some("t".repeat(2000)),
            arrive: [0.0; 3],
            motion: Motion::default(),
            frame: Frame::SAME,
            packs: vec![big_source.clone(); MAX_PACKS],
        };
        assert!(encode(&t).len() < MAX_MESSAGE);
        let p = ToClient::Prepare { url: "x".repeat(200), ticket: Some("t".repeat(2000)), frame: Frame::SAME, packs: vec![big_source; MAX_PACKS] };
        assert!(encode(&p).len() < MAX_MESSAGE);
        // a typical PackRef is under 100 bytes; the longest allowed is about 140
        assert!(encode(&pack("cave-stone", 0)).len() < 100);
        assert!(encode(&source("cave-stone")).len() < 100);
    }

    #[test]
    fn reserved_players_are_distinct_and_not_the_watchers() {
        assert_eq!(CIRCUIT_PLAYER, u32::MAX - 2);
        assert_eq!(REACTION_PLAYER, u32::MAX - 3);
        assert_eq!(SCRIPT_PLAYER, u32::MAX - 4);
        assert_eq!(WATER_PLAYER, u32::MAX - 5);
        let reserved = [FIRE_PLAYER, CIRCUIT_PLAYER, REACTION_PLAYER, SCRIPT_PLAYER, WATER_PLAYER];
        for (i, a) in reserved.iter().enumerate() {
            assert_ne!(*a, u32::MAX, "u32::MAX is the watchers' number");
            for b in &reserved[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn protocol_is_18_and_welcome_carries_signed_packs() {
        assert_eq!(PROTOCOL, 18);
        let pack = |i: usize| PackUse {
            name: format!("pack-{i}"),
            publisher: "ab".repeat(32),
            version: 2,
            id: "cd".repeat(32),
            urls: vec!["https://example.org/packs".into()],
        };
        let two = ToClient::Welcome {
            you: 1,
            world: "yard".into(),
            palette: vec![],
            block_size: crate::BLOCK_M,
            bounds: Bounds::default(),
            spawn: [0.0; 3],
            settings: "{}".into(),
            name: "Sam".into(),
            signed_packs: vec![pack(1), pack(2)],
        };
        let bytes = encode(&two);
        let ToClient::Welcome { signed_packs: packs, .. } = decode::<ToClient>(&bytes).unwrap() else { panic!("not a Welcome") };
        assert_eq!(packs, vec![pack(1), pack(2)]);
        // the packs are the last field, so a Welcome's first bytes are as before
        assert_eq!(bytes[0], 0);
    }

    #[test]
    fn light_changes_are_capped_and_held_to_fifteen() {
        let ok = LightChange { cell: [0; 3], sky: 15, block: 15 };
        assert!(sane_light_changes(&[]));
        assert!(sane_light_changes(&vec![ok; MAX_LIGHT_CHANGES]));
        assert!(!sane_light_changes(&vec![ok; MAX_LIGHT_CHANGES + 1]));
        // a value past 15 would spill into the other nibble of the chunk's byte
        assert!(!sane_light_changes(&[LightChange { sky: 16, ..ok }]));
        assert!(!sane_light_changes(&[LightChange { block: 16, ..ok }]));
        assert!(!sane_light_changes(&[LightChange { block: u8::MAX, ..ok }]));
        assert!(!sane_light_changes(&[ok, LightChange { sky: 200, ..ok }]), "one bad change refuses the list");
        // the largest a Light can be, with the biggest cells a world allows, stays a frame
        let far = LightChange { cell: [-((1 << 20) - 1), (1 << 20) - 1, -((1 << 20) - 1)], sky: 15, block: 15 };
        let bytes = encode(&ToClient::Light(vec![far; MAX_LIGHT_CHANGES]));
        assert!(bytes.len() < MAX_MESSAGE, "a full Light is {} bytes", bytes.len());
    }

    #[test]
    fn welcome_packs_are_capped_and_held_to_the_pack_rules() {
        let pack = PackUse {
            name: "vox".into(),
            publisher: "ab".repeat(32),
            version: 2,
            id: "cd".repeat(32),
            urls: vec!["https://example.org/packs".into()],
        };
        assert!(sane_signed_packs(&[]));
        let many = |n: usize| -> Vec<PackUse> { (0..n).map(|i| PackUse { name: format!("vox-p{i}"), ..pack.clone() }).collect() };
        assert!(sane_signed_packs(&many(crate::signed_pack::MAX_WORLD_PACKS)));
        assert!(!sane_signed_packs(&many(crate::signed_pack::MAX_WORLD_PACKS + 1)));
        assert!(!sane_signed_packs(&[pack.clone(), pack.clone()]), "a name twice is refused");
        assert!(!sane_signed_packs(&[PackUse { urls: vec!["http://example.org/packs".into()], ..pack.clone() }]), "http is refused");
        assert!(!sane_signed_packs(&[PackUse { publisher: "AB".repeat(32), ..pack.clone() }]), "keys are lower-case hex");
        assert!(!sane_signed_packs(&[PackUse { id: "cd".repeat(31), ..pack.clone() }]), "an id is 64 hex digits");
        assert!(!sane_signed_packs(&[PackUse { name: "Vox".into(), ..pack.clone() }]), "names are checked");
        assert!(!sane_signed_packs(&[PackUse { urls: vec![format!("https://a.org/{}", "x".repeat(300))], ..pack.clone() }]), "urls are capped in length");
        // the largest list a server may send stays a frame
        let url = format!("https://{}", "a".repeat(248));
        let big = PackUse { urls: vec![url; crate::signed_pack::MAX_REF_URLS], ..pack.clone() };
        let welcome = ToClient::Welcome {
            you: 0,
            world: String::new(),
            palette: vec![],
            block_size: crate::BLOCK_M,
            bounds: Bounds::default(),
            spawn: [0.0; 3],
            settings: String::new(),
            name: String::new(),
            signed_packs: vec![big; crate::signed_pack::MAX_WORLD_PACKS],
        };
        let bytes = encode(&welcome);
        assert!(bytes.len() < MAX_MESSAGE, "a full Welcome is {} bytes", bytes.len());
        assert_eq!(decode::<ToClient>(&bytes).unwrap(), welcome);
    }

    #[test]
    fn a_welcome_with_the_full_palette_fits_one_message() {
        // the palette a world sends is the base names and every shape variant, in id order (the
        // same list the server and the client build from data/blocks.json and data/shapes.json)
        let names = crate::palette_names_with(include_str!("../../../data/blocks.json"), include_str!("../../../data/shapes.json")).unwrap();
        let welcome = |palette: Vec<String>| ToClient::Welcome {
            you: 0,
            world: "void".into(),
            palette,
            block_size: crate::BLOCK_M,
            bounds: Bounds::default(),
            spawn: [0.0; 3],
            settings: String::new(),
            name: String::new(),
            signed_packs: vec![],
        };
        // n copies of the names, each copy's names told apart by a suffix
        let copies = |n: usize| -> Vec<String> { (0..n).flat_map(|k| names.iter().map(move |name| format!("{name}_{k}"))).collect() };
        let real = encode(&welcome(names.clone())).len();
        assert!(real < MAX_MESSAGE, "the full palette ({} names) is {real} bytes", names.len());
        // room to spare: twice the expanded palette
        let twice = encode(&welcome(copies(2))).len();
        assert!(twice < MAX_MESSAGE, "twice the palette ({} names) is {twice} bytes", names.len() * 2);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode::<ToServer>(&[250, 1, 2]).is_err());
        assert!(decode::<ToClient>(&[]).is_err());
    }

    #[test]
    fn truncated_voice_is_an_error() {
        // a cut-off packet must fail to decode, not come out as a short packet
        let bytes = encode(&ToServer::Voice(voice()));
        assert!(bytes.len() > 50);
        assert!(decode::<ToServer>(&bytes[..50]).is_err());

        let bytes = encode(&ToClient::Voice { player: 9, packet: voice() });
        assert!(bytes.len() > 50);
        assert!(decode::<ToClient>(&bytes[..50]).is_err());
    }

    #[test]
    fn voice_with_the_wrong_length_decodes_but_is_not_valid() {
        // the length is checked after decoding: the packet itself is well formed
        let mut p = voice();
        p.data = vec![0x5a; VOICE_BYTES + 100];
        let bytes = encode(&ToServer::Voice(p.clone()));
        let back: ToServer = decode(&bytes).unwrap();
        assert_eq!(back, ToServer::Voice(p.clone()));
        assert!(!p.valid());
    }

    #[test]
    fn state_changes_are_capped_and_fire_has_its_own_player() {
        let one = StateChange { cell: [0; 3], kind: 1, value: 1 };
        assert!(sane_changes(&vec![one; MAX_STATE_CHANGES]));
        assert!(!sane_changes(&vec![one; MAX_STATE_CHANGES + 1]));
        // the largest a State can be, with the biggest cells a world allows, stays a frame
        let far = StateChange { cell: [-((1 << 20) - 1), (1 << 20) - 1, -((1 << 20) - 1)], kind: 4, value: u16::MAX };
        let bytes = encode(&ToClient::State(vec![far; MAX_STATE_CHANGES]));
        assert!(bytes.len() < MAX_MESSAGE, "a full State is {} bytes", bytes.len());
        assert_ne!(FIRE_PLAYER, u32::MAX, "u32::MAX is the watchers' number");
    }

    #[test]
    fn state_messages_are_never_dropped() {
        // nothing re-sends a state change, so a full queue drops the player rather than the
        // change (world.rs `send_to`); a pose or a keyframe is made up by the next one
        let one = StateChange { cell: [0; 3], kind: 1, value: 1 };
        assert!(!ToClient::State(vec![one]).droppable());
        assert!(!ToClient::ChunkState { key: ChunkKey([0; 3]), data: vec![1] }.droppable());
        // a dropped Ghost would draw a witness as a body for the whole session
        assert!(!ToClient::Ghost { player: 1 }.droppable());
        // nothing re-sends a health that did not change, so a dropped one would leave the hearts wrong
        assert!(!ToClient::Health { hp: 0, max: 20 }.droppable());
        // a dropped Elsewhere would draw a player across the edge in the wrong place
        assert!(!ToClient::Elsewhere { player: 1, offset: [0; 3] }.droppable());
        // an Appear or Gone is never re-sent, so a dropped one would leave an agent wrong for good
        assert!(!ToClient::Agents(vec![AgentChange::Gone { id: 1 }]).droppable());
    }

    #[test]
    fn agents_are_checked() {
        use crate::agent::{Look, MAX_MODEL, MAX_NAME};
        let appear = |name: &str, model: &str| AgentChange::Appear {
            id: 1,
            look: Look::Character { model: model.into() },
            name: name.into(),
            at: [0; 3],
            yaw: 0,
        };
        assert!(sane_agents(&[]));
        assert!(sane_agents(&[appear("Mabel", "villager"), AgentChange::Move { id: 1, at: [1, 2, 3], yaw: 9, anim: Anim::Run, tick: 5 }]));
        assert!(!sane_agents(&vec![AgentChange::Gone { id: 1 }; MAX_AGENT_CHANGES + 1]));
        assert!(sane_agents(&vec![AgentChange::Gone { id: 1 }; MAX_AGENT_CHANGES]));
        // the name counts characters: 'é' is two bytes, so 32 of them are 64 bytes and still pass
        let accented = "é".repeat(MAX_NAME);
        assert!(sane_agents(&[appear(&accented, "villager")]));
        assert!(!sane_agents(&[appear(&"é".repeat(MAX_NAME + 1), "villager")]));
        assert!(!sane_agents(&[appear("Ma\nbel", "villager")]));
        assert!(!sane_agents(&[appear("Mabel", &"x".repeat(MAX_MODEL + 1))]));
        assert!(sane_agents(&[appear("Mabel", &"x".repeat(MAX_MODEL))]));
        // the largest legal message stays a frame
        let biggest = vec![appear(&"é".repeat(MAX_NAME), &"m".repeat(MAX_MODEL)); MAX_AGENT_CHANGES];
        assert!(sane_agents(&biggest));
        let bytes = encode(&ToClient::Agents(biggest));
        assert!(bytes.len() < MAX_MESSAGE, "a full Agents is {} bytes", bytes.len());
    }

    #[test]
    fn rights_are_capped_and_ordered() {
        let plot = PlotRect { x0: -8, z0: 0, x1: 8, z1: 8, mine: true };
        assert!(sane_rights(&[]));
        assert!(sane_rights(&[plot, PlotRect { x0: 4, z0: 4, x1: 4, z1: 4, mine: false }]));
        assert!(sane_rights(&vec![plot; MAX_RIGHTS_PLOTS]));
        assert!(!sane_rights(&vec![plot; MAX_RIGHTS_PLOTS + 1]));
        assert!(!sane_rights(&[PlotRect { x0: 9, ..plot }]), "x0 past x1");
        assert!(!sane_rights(&[PlotRect { z0: 9, ..plot }]), "z0 past z1");
        // the largest list stays a frame
        let far = PlotRect { x0: i32::MIN, z0: i32::MIN, x1: i32::MAX, z1: i32::MAX, mine: true };
        let bytes = encode(&ToClient::Rights { editor: true, plots: vec![far; MAX_RIGHTS_PLOTS] });
        assert!(bytes.len() < MAX_MESSAGE, "a full Rights is {} bytes", bytes.len());
    }

    #[test]
    fn a_view_and_a_far_tile_from_the_network_are_held_to_limits() {
        let huge = View { centre: ChunkKey([1, 2, 3]), radius: u16::MAX, rings: u8::MAX, budget_kbps: u32::MAX };
        let v = huge.sane();
        assert_eq!((v.radius, v.rings), (MAX_VIEW_RADIUS, MAX_VIEW_RINGS));
        assert_eq!(v.centre, huge.centre);
        let fine = View { centre: ChunkKey([0; 3]), radius: 8, rings: 2, budget_kbps: 2000 };
        assert_eq!(fine.sane(), fine);
        assert!(far_tile_ok(MAX_FAR_DEPTH, &[0; 16]));
        assert!(!far_tile_ok(MAX_FAR_DEPTH + 1, &[]));
        assert!(!far_tile_ok(4, &vec![0; MAX_MESSAGE + 1]));
        assert_eq!(FAR_TILE, 1024, "256 m of quarter-metre blocks");
    }
}
