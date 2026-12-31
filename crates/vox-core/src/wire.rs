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

use crate::movement::MoveCmd;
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
/// too (`ToClient::ChunkLight`, `ToClient::Light`, `LightChange`; docs/design/light.md section 2.6),
/// and so do waypoints (`GoTo`, `GoToFar`, `Waypoints`, `Arrived`, `FarWaypoints`; waypoints.md), and agents that act and talk (`AgentActs`, `Talk`, `Dialogue`, ...; ai-navigation.md).
/// 19: `Welcome.block_size` is binding, 0.25 or 0.5 m (`crate::Scale`): a world may have half-metre
/// blocks, and the client measures its body, reach and speeds in that world's blocks
/// (docs/design/world-block-size.md). An 18 client would play such a world at the wrong scale.
/// 20: crossings keep the prepared socket (`ToServer::Promote`) and a world's resume token
/// (`ToClient::Resume`, `Hello`'s `resume`); docs/design/crossings-and-shards.md. `Hello` changes
/// encoding, so this is a hard bump.
/// 21: the server builds each player's look. The `avatar` bytes of `ToClient::Joined` (and of a
/// ghost's intro) are a [`Look`] made from the verified token's character, not what the client's
/// `Hello` said (ADR 0022 decision 6). A 20 client would read them as its old hello and show no one.
/// 22: the M1 messages: `ToServer::Ability` and `ToClient::Combat`, `Shots` (combat); `ToClient::Inventory`,
/// `Drops` and `ToServer::EquipItem`, `UnequipItem`, `UseItem`, `DropItem`, `Pickup` (items);
/// `ToClient::Quests`; and authoritative movement: `ToServer::Input` (the player's move commands,
/// numbered from `first`) and `ToClient::Moved` (where the server's body for the player is after
/// a command, for the client to reconcile). A 21 client would not know them, so it must not come in.
/// 23: characters have fifteen joints (docs/design/humanoids.md). A pose names a character's parts by
/// number, so a 22 client, whose models have ten, would draw everyone's limbs wrong or not at all.
pub const PROTOCOL: u32 = 23;

/// What a player looks like to others: the model and what they wear, built by the server from
/// the sign-in token ([`crate::auth::Character`]) and sent as the opaque `avatar` bytes of
/// [`ToClient::Joined`]. Ids are the game's own (`models/blue.glb`, `cowboy`) or a pack's
/// (`<pack>:<item>@<pack hash>`); a client draws a pack's only if it has that exact pack.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Look {
    pub model: String,
    pub wear: Vec<String>,
}

/// An encoded [`Look`] is at most this many bytes (below the ghost intro's `GHOST_AVATAR`).
pub const LOOK_MAX: usize = 960;

impl Look {
    pub fn of(c: &crate::auth::Character) -> Look {
        Look { model: c.model.clone(), wear: c.wear.clone() }
    }

    pub fn encode(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_default()
    }

    /// A look from bytes of the network, or `None` if they are not one or break a rule: a model
    /// that is not a `.glb` under the assets folder (no `..`, no leading `/`) or a pack's id, more
    /// than [`crate::auth::WEAR_MAX`] worn ids, or an id over [`crate::auth::WORN_ID_MAX`] bytes
    /// or with a control character.
    pub fn decode(bytes: &[u8]) -> Option<Look> {
        if bytes.len() > LOOK_MAX {
            return None;
        }
        let l: Look = postcard::from_bytes(bytes).ok()?;
        let id_ok = |s: &str| s.len() <= crate::auth::WORN_ID_MAX && !s.chars().any(char::is_control);
        let model_ok = id_ok(&l.model)
            && (pack_model_ok(&l.model) || (l.model.ends_with(".glb") && !l.model.contains("..") && !l.model.starts_with('/') && !l.model.contains('\\')));
        (model_ok && l.wear.len() <= crate::auth::WEAR_MAX && l.wear.iter().all(|w| id_ok(w) && !w.is_empty())).then_some(l)
    }

    /// What a world without sign-in may show of a player who sent `bytes` in their hello: the
    /// model they named, if it is allowed, and nothing worn (nothing vouches for the rest).
    pub fn from_guest(bytes: &[u8]) -> Look {
        match Look::decode(bytes) {
            Some(l) if !l.model.contains('@') => Look { model: l.model, wear: Vec::new() },
            _ => Look::default(),
        }
    }
}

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

/// Most commands one [`ToServer::Input`] carries.
pub const MAX_INPUT_CMDS: usize = 16;

/// The flags a [`MoveCmd`] may hold (jump, run, fly, up, down).
const MOVE_FLAGS: u8 = MoveCmd::JUMP | MoveCmd::RUN | MoveCmd::FLY | MoveCmd::UP | MoveCmd::DOWN;

/// Whether a [`ToServer::Input`] is one to act on: at most [`MAX_INPUT_CMDS`] commands, each with
/// only known flags and a direction `quantise` could have made (no -128, a length of at most 128
/// 127ths: rounding may take 127 a little over). That a sequence runs on from the last one is
/// judged later; a list that fails here is dropped whole.
pub fn sane_input(cmds: &[MoveCmd]) -> bool {
    cmds.len() <= MAX_INPUT_CMDS
        && cmds.iter().all(|c| {
            let [x, z] = c.dir.map(i32::from);
            c.flags & !MOVE_FLAGS == 0 && x > -128 && z > -128 && x * x + z * z <= 128 * 128
        })
}

/// The player's feet (x, y, z, in metres) at the head of a pose blob: its first 12 bytes, three
/// little-endian `f32`s, as postcard writes the client's `Placed.at`. `None` if the blob is shorter
/// or any of the three is not finite (the blob comes from the network).
pub fn pose_blob_at(blob: &[u8]) -> Option<[f32; 3]> {
    let head = blob.get(..12)?;
    let part = |i: usize| f32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let at = [part(0), part(4), part(8)];
    at.iter().all(|v| v.is_finite()).then_some(at)
}

/// Writes `at` over the first 12 bytes of a pose blob (see [`pose_blob_at`]), so the server can
/// put the body it simulated into a pose it relays. `false`, and the blob left as it was, if it
/// is shorter.
pub fn set_pose_blob_at(blob: &mut [u8], at: [f32; 3]) -> bool {
    let Some(head) = blob.get_mut(..12) else { return false };
    for (i, v) in at.into_iter().enumerate() {
        head[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    true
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
        /// a world's resume token from [`ToClient::Resume`], sent only to the world that gave it,
        /// with the sign-in token. A field added in protocol 20 (`Hello` changed encoding).
        resume: Option<String>,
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
    /// Travel to waypoint `to` from the one the sender stands at, both found (protocol 18,
    /// docs/design/waypoints.md): answered with [`ToClient::Arrived`], or not at all. Added last.
    GoTo { to: EntityId },
    /// Talk to the agent `agent` (protocol 18, ai-navigation.md section 5): sent only for an agent
    /// named in [`ToClient::Talkable`], so an older world is never sent one. Answered with
    /// [`ToClient::Dialogue`], or dropped (too far, too fast, no dialogue). Added last.
    Talk { agent: u32 },
    /// Answer the agent `agent` with the choice at `choice` of the last [`ToClient::Dialogue`]'s
    /// choices. Added last.
    Choose { agent: u32, choice: u8 },
    /// Stop talking to the agent `agent`. Added last.
    TalkEnd { agent: u32 },
    /// As `GoTo`, to the found waypoint `name` on another planet tile: answered with `Travel`. Last.
    GoToFar { name: String },
    /// Stamp the stock blueprint `blueprint` (`vox_core::blueprint`, build-prefabs-and-drag.md
    /// section 2) with its lowest corner at `at`, turned and mirrored as a [`ToServer::Paste`] is,
    /// with `slots[i]` the block for its slot `i`. The world expands it itself and runs it as a paste
    /// by hand: answered with [`ToClient::FillDone`] under `id`, or [`ToClient::EntityRefused`]
    /// (`Invalid` for an unknown blueprint or a bad slot). `copies` side by side along its x (1 for
    /// one; more only for a blueprint that stretches, up to 64 blocks). Added last.
    Stamp { id: u32, blueprint: String, at: Cell, turn: u8, mirror: bool, slots: Vec<u16>, copies: u8 },
    /// Travel to the planet `name` (one of [`crate::travel::PLANET_WAYS`]) from the Worlds menu
    /// (docs/design/menus.md): answered with `Travel`, as a doorway is, or not at all (unknown
    /// name, dead, in Limbo or a dungeon, too fast). Added last.
    GoWorld { name: String },
    /// On a watcher's socket (after [`ToServer::Watch`]), the one message a watcher may send: become
    /// a player here as [`ToServer::Hello`] would, keeping what the watcher was sent. `token` is the
    /// crossing's ticket (as `Hello`'s token). Added last, so older messages keep their numbers.
    Promote { protocol: u32, name: String, avatar: Vec<u8>, token: Option<String> },
    /// Save the sender's clipboard (their last [`ToServer::Copy`]) as the template `name` in the
    /// world host's template folder (docs/design/world-generators.md, step 6): editors only, and
    /// only where the host allows it (`--templates-out`). `ground` is 0 pad, 1 terrace, 2 stilts,
    /// 3 ignore; `anchors` are placed inside the box, in its own blocks. Answered with
    /// [`ToClient::TemplateSaved`] under `id`, or [`ToClient::EntityRefused`]. Added last.
    SaveTemplate { id: u32, name: String, tags: Vec<String>, ground: u8, anchors: Vec<WireAnchor> },
    /// An order to a tame animal the sender owns ([`ORDER_STAY`], [`ORDER_FOLLOW`], [`ORDER_SCOUT`]):
    /// dropped unless the animal is theirs and within [`ORDER_REACH_M`], and rate limited like a talk.
    /// Answered by a fresh [`ToClient::Companions`]. Added last.
    Order { agent: u32, order: u8 },
    /// Use the ability `id` (docs/design/combat.md): `aim` is the point aimed at, in blocks; `target`
    /// is an agent id for an ability that needs one; `seq` is echoed in the answering
    /// [`CombatEvent::Refused`]. Checked with [`sane_ability`]. Added last.
    Ability { id: String, aim: [f32; 3], target: Option<u32>, seq: u16 },
    /// Put the bag's item `item` on (into its slot). Dropped unless the bag holds it and it can be
    /// worn or held; answered by a fresh [`ToClient::Inventory`]. `item` is checked with
    /// [`sane_item_id`]. Added last.
    EquipItem { item: String },
    /// Take off what is in equipment slot `slot` (`Slot::code`). Nothing is taken off unless [`sane_slot`] holds and names a slot; the bag is sent back either way.
    /// Answered by a fresh [`ToClient::Inventory`]. Added last.
    UnequipItem { slot: u8 },
    /// Use one of the bag's items `item`: a healing consumable, used only when the player is hurt. Answered by a fresh [`ToClient::Inventory`].
    /// `item` is checked with [`sane_item_id`]. Added last.
    UseItem { item: String },
    /// Drop `count` of the bag's items `item` in front of the sender. Checked with
    /// [`sane_drop_item`]: a clean id and a count above zero. Added last.
    DropItem { item: String, count: u16 },
    /// Pick up the drop `drop`, if it is near enough. Added last.
    Pickup { drop: u32 },
    /// The player's move commands, numbered from `first` (one more for each next one), at most
    /// [`MAX_INPUT_CMDS`]; checked with [`sane_input`]. The server counts these
    /// per connection, its own count per second in the poses' window. Answered by [`ToClient::Moved`]. Added last.
    Input { first: u32, cmds: Vec<MoveCmd> },
}

/// A named point in a saved template (see [`ToServer::SaveTemplate`]): `kind` is 0 door, 1 road,
/// 2 corridor, 3 spawn; `facing` is 0 north, 1 east, 2 south, 3 west.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct WireAnchor {
    pub name: String,
    pub kind: u8,
    pub at: [i32; 3],
    pub facing: u8,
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
        /// a block's side in metres: 0.25 or 0.5 (`crate::Scale::of`); the client refuses others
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
    /// Every waypoint this player found here, after the welcome and on each find (protocol 18,
    /// docs/design/waypoints.md); at most [`MAX_WAYPOINTS`]. Added last.
    Waypoints(Vec<EntityId>),
    /// A [`ToServer::GoTo`] was taken: you are at `at` (feet, blocks) facing `yaw` (degrees). Added last.
    Arrived { at: [f32; 3], yaw: f32 },
    /// What agents near this player say and do (protocol 18, docs/design/ai-navigation.md
    /// section 6): a bubble or a clip, from the `say`, `emote` and `animate` nodes of their brains.
    /// Sent only to players within 16 m of the agent, at most [`MAX_AGENT_ACTS`] (see
    /// [`sane_agent_acts`]). Droppable: a missed bubble is not worth holding up the chunks for.
    /// Added last, so older messages keep their numbers, and an older client, which cannot read
    /// it, skips it as it skips any message it cannot decode.
    AgentActs(Vec<AgentAct>),
    /// The agents among those this player was shown that can be talked to ([`ToServer::Talk`]),
    /// sent with their `Appear` ([`sane_talkable`]); an older world never sends it. Added last.
    Talkable(Vec<u32>),
    /// What the agent `agent` says to this player, and the answers offered (at most
    /// [`crate::dialogue::MAX_CHOICES`]; none: the player closes it to end the talk). Sent to that
    /// player only; see [`sane_dialogue`]. Added last.
    Dialogue { agent: u32, line: String, choices: Vec<String> },
    /// The talk with the agent `agent` is over. Added last.
    DialogueEnd { agent: u32 },
    /// The waypoints found on the planet's other tiles, after the welcome; at most [`MAX_WAYPOINTS`]. Last.
    FarWaypoints(Vec<crate::entity::FarWaypoint>),
    /// A resume token for this world (protocol 20, docs/design/crossings-and-shards.md section 5):
    /// the player sends it back in [`ToServer::Hello`]'s `resume`. A newer one replaces an older one.
    /// Added last, so older messages keep their numbers.
    Resume { token: String },
    /// The template asked for by [`ToServer::SaveTemplate`] under `id` is written. Added last.
    TemplateSaved { id: u32 },
    /// The tame animals the player owns here, at most [`MAX_COMPANIONS`], sent when the list or
    /// a state changes (docs/design/ai-navigation.md, orders). Added last.
    Companions(Vec<Companion>),
    /// What happened in a fight, in order; at most [`MAX_COMBAT_EVENTS`], checked with
    /// [`sane_combat`] (a list that fails is refused whole). Added last.
    Combat(Vec<CombatEvent>),
    /// The shots in flight near the player; at most [`MAX_SHOTS_SENT`], checked with
    /// [`sane_shots`]. Droppable: the next list replaces it. Added last.
    Shots(Vec<ShotState>),
    /// What the player has: a full snapshot, sent on joining and after every change. `equipped`
    /// pairs a slot with an item id; checked with [`sane_inventory`] (one that fails is refused
    /// whole). Added last.
    Inventory { coins: u32, bag: Vec<ItemStack>, equipped: Vec<(u8, String)> },
    /// Drops near the player appearing and going; at most [`MAX_DROP_CHANGES`], checked with
    /// [`sane_drops`]. Not droppable: a missed `Appear` or `Gone` is not sent again. Added last.
    Drops(Vec<DropChange>),
    /// The quests the player has, with the step each is on and a marker for it; at most
    /// [`MAX_QUESTS`], checked with [`sane_quests`]. Sent when the list changes. Added last.
    Quests(Vec<QuestView>),
    /// Where the server's simulation of the player's body is after the command numbered `seq`:
    /// `at` in blocks (feet, as in [`ToClient::Correct`]); `vy` and `move_v` (x, z), blocks a second,
    /// are the `MoveState` fields copied unconverted; and whether it is `grounded`. Droppable: the next one replaces it. Added last.
    Moved { seq: u32, at: [f32; 3], vy: f32, move_v: [f32; 2], grounded: bool },
}
/// Most waypoints a [`ToClient::Waypoints`] lists.
pub const MAX_WAYPOINTS: usize = 256;

mod agents;
pub use agents::*;
mod combat;
pub use combat::*;
mod items;
pub use items::*;
mod quests;
pub use quests::*;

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
        matches!(self, ToClient::Pose { .. } | ToClient::Weather(_) | ToClient::Voice { .. } | ToClient::AgentActs(_) | ToClient::Shots(_) | ToClient::Moved { .. })
    }
}

pub fn encode<T: Serialize>(m: &T) -> Vec<u8> {
    postcard::to_stdvec(m).expect("encode")
}

pub fn decode<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T, String> {
    postcard::from_bytes(b).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;

/// A model named `<pack>:<item>@<64 hex>`: letters, digits, `_` and `-` around the `:`, and a
/// BLAKE3 hash. Anything else with an `@` in it is not a pack model (and is never a path).
fn pack_model_ok(m: &str) -> bool {
    let Some((name, hash)) = m.rsplit_once('@') else { return false };
    let Some((pack, item)) = name.split_once(':') else { return false };
    let word = |s: &str| (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    word(pack) && word(item) && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
