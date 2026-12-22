//! The world thread's numbers and small shared helpers: doorways and holds, prepare and poses, streaming and build pacing, the sim's catch-up, borrowed ground (moved verbatim from world.rs, G2).

use super::*;

// Sizes below are in metres (`_M`): a world reads them in its own blocks through
// `WorldState::blocks` (docs/design/world-block-size.md).

/// How often doorways are checked for the players near them.
pub(super) const DOOR_CHECK: Duration = Duration::from_secs(1);
/// How near a doorway (blocks) a player is told what it shows: 24 m.
pub(super) const DOOR_NEAR_M: f32 = 24.0;
/// An answer from the directory on doorways' addresses on other hosts older than this is no
/// answer: the directory can't be reached now, so those doorways are unknown (three rules
/// fetches at the default 30 s).
pub(super) const REMOTE_STALE: Duration = Duration::from_secs(90);
/// Most addresses on other hosts asked about, and the longest (as the directory caps them).
pub(super) const DOOR_URLS_MAX: usize = 64;
pub(super) const DOOR_URL_MAX: usize = 512;
/// The longest a player is held at a waking doorway before the way counts as closed (the host's
/// slowest start, a big world loading, with room).
pub(super) const HOLD_MOST: Duration = Duration::from_secs(90);
/// Farther than this (blocks) from the sill, a held player has walked away: 3 m.
pub(super) const HOLD_NEAR_M: f32 = 3.0;
/// Farther than this (blocks) across an edge from where a held player stood at it, they have walked off:
/// 6 m. Generous on purpose: a step back from the edge is still waiting, and a walk along it is no walk-off.
pub(super) const EDGE_HOLD_NEAR_M: f32 = 6.0;
/// How near an edge (metres) a player must be for the tile across it to be warmed (`Ways::warm`), and
/// told the way is opening: 64 m, so it is ready before they reach it. Read in blocks through
/// `WorldState::blocks`.
pub(super) const WARM_NEAR_M: f32 = 64.0;

/// The name a witness is announced under. Others never learn its real name (witness.md section 4):
/// it is drawn as a ghost, and the real name stays in the log.
pub(super) const WITNESS_NAME: &str = "witness";
/// How far from a doorway's plane (blocks) a player may be and still go through it: their last
/// checked pose can be a step or two behind the client's.
pub(super) const THROUGH_SLACK_M: f32 = 1.5;
/// How long before a crossing (seconds) a player is told to prepare it: a WebSocket's three round
/// trips and a join, with margin (ADR 0004 decision 1).
pub(super) const PREPARE_SECS: f32 = 3.0;
/// A walker's pace, 3.2 m/s in blocks a second: the slowest that counts as heading for a doorway or
/// an edge once moving towards it.
pub(super) const WALK_SPEED_M: f32 = 3.2;
/// Closing on a doorway or an edge slower than this (0.5 m/s, blocks a second) is standing still:
/// a pose that jitters a little must not look like walking up to it.
pub(super) const STILL_BELOW_M: f32 = 0.5;
/// How far beside a doorway's opening (blocks) a player may be and still be heading through it: 2 m.
pub(super) const PREPARE_SIDE_M: f32 = 2.0;
/// A crossing stays prepared for a player this long, so someone pacing by it is not sent the same
/// one again and again. Below the client's `PREPARED_FOR` (20 s, crates/vox-world/src/client/prepared.rs): a player still
/// near the crossing is told again before the client drops the prepared world it holds.
pub(super) const PREPARE_EVERY: Duration = Duration::from_secs(15);
/// The shortest span (seconds) a velocity is taken over. Poses closer together than this would read
/// as a speed of thousands of blocks a second, so the baseline pose stays until this has passed.
pub(super) const VELOCITY_MIN_DT: f64 = 0.05;
/// The fastest a player moves on foot, in blocks a second (30 m/s). A world's fall can be faster (its
/// `max_fall`); the faster of the two is the most a pose may move in [`PREPARE_SECS`] and still count
/// as a move rather than a teleport.
pub(super) const FOOT_SPEED_M: f32 = 30.0;
/// A velocity from a pose older than this (seconds) says nothing about now: the player is taken as
/// standing still.
pub(super) const POSE_STALE: f64 = 1.0;
/// How far above the bottom (blocks) a player may be and still go down. A fast faller's last checked
/// pose lags the body: at 120 m/s poses come about every 0.05 s, so it can be about 50 blocks above
/// the body. Wider than the doorways' slack, so the way down is not refused to a real fall.
pub(super) const DOWN_SLACK_M: f32 = 40.0;
/// The way down from a world (`"down": {"url", "y"}` in its settings, ADR 0004 decision 8): the url
/// to go on to and the height there, in blocks. None when there is none, or the height is not a
/// number. The settings' `"level"` (the name of the level below) is for the echo only: nothing here
/// reads it.
pub(super) fn down_of(settings: &serde_json::Value) -> Option<(String, f32)> {
    let d = settings.get("down")?;
    let url = d.get("url")?.as_str()?.to_string();
    let y = d.get("y")?.as_f64()? as f32;
    y.is_finite().then_some((url, y))
}
/// The arrival point of a way down from `at` (blocks) to height `y`, over the same place, and the
/// frame that moves the world's coordinates there: straight down, no turn, no sideways shift.
pub(super) fn down_way(y: f32, at: [f32; 3]) -> ([f32; 3], Frame) {
    // the landing tile's bounds are -512..512 blocks across: stay inside them
    let arrive = [at[0].clamp(-511.0, 511.0), y, at[2].clamp(-511.0, 511.0)];
    (arrive, Frame::moved([0.0, y - at[1], 0.0]))
}

/// The name of the world at `url` when it is on this host (`:7781`, `/w/<name>/ws`): only those can
/// be asked about or woken from here. None for an address on another host.
pub(super) fn local_name(url: &str) -> Option<String> {
    if !(url.starts_with(':') || url.starts_with('/')) {
        return None;
    }
    doors::name_of(url)
}

/// The name a crossing is shown by in a notice: a doorway's own name, or a plain phrase for an edge
/// or the way down, whose names are sides and keys (`edge:east`), which no player should read.
pub(super) fn shown_name(door: &str) -> &str {
    match door {
        "edge:down" => "the world below",
        d if d.starts_with("edge:") => "the next tile",
        _ => door,
    }
}

/// The name of a message's kind, as `ToServer` names it, for the log of dropped witness messages.
/// Matched in full, so a new variant does not compile until it is named here.
pub(super) fn to_server_kind(msg: &ToServer) -> &'static str {
    match msg {
        ToServer::Hello { .. } => "Hello",
        ToServer::Edit { .. } => "Edit",
        ToServer::Pose { .. } => "Pose",
        ToServer::Climate(_) => "Climate",
        ToServer::Watch { .. } => "Watch",
        ToServer::Through { .. } => "Through",
        ToServer::Voice(_) => "Voice",
        ToServer::Put { .. } => "Put",
        ToServer::Remove { .. } => "Remove",
        ToServer::Build { .. } => "Build",
        ToServer::Unbuild { .. } => "Unbuild",
        ToServer::View(_) => "View",
        ToServer::Fill { .. } => "Fill",
        ToServer::Respawn => "Respawn",
        ToServer::Use { .. } => "Use",
        ToServer::UseBlock { .. } => "UseBlock",
        ToServer::PutScript { .. } => "PutScript",
        ToServer::Copy { .. } => "Copy",
        ToServer::SaveTemplate { .. } => "SaveTemplate",
        ToServer::Paste { .. } => "Paste",
        ToServer::GoTo { .. } => "GoTo",
        ToServer::Talk { .. } => "Talk",
        ToServer::Choose { .. } => "Choose",
        ToServer::TalkEnd { .. } => "TalkEnd",
        ToServer::GoToFar { .. } => "GoToFar",
        ToServer::GoWorld { .. } => "GoWorld",
        ToServer::Stamp { .. } => "Stamp",
        ToServer::Promote { .. } => "Promote",
        ToServer::Order { .. } => "Order",
        ToServer::Ability { .. } => "Ability",
        ToServer::EquipItem { .. } => "EquipItem",
        ToServer::UnequipItem { .. } => "UnequipItem",
        ToServer::UseItem { .. } => "UseItem",
        ToServer::DropItem { .. } => "DropItem",
        ToServer::Pickup { .. } => "Pickup",
        ToServer::Input { .. } => "Input",
    }
}

/// One connection's chunks this tick (`stream_chunks`): its queue, its id, whether it is a watcher,
/// and each chunk with the bytes the pace was charged for it.
pub(super) type ChunkSends = (mpsc::Sender<Message>, u64, bool, Vec<(ChunkKey, usize)>);

/// What the chunk pace counts a chunk not yet encoded as: a chunk of one block throughout encodes
/// to a handful of bytes (two varints), anything else is guessed at 2 KB (`stream_chunks`).
pub(super) const UNIFORM_CHUNK_BYTES: usize = 8;
pub(super) const GUESSED_CHUNK_BYTES: usize = 2048;
/// The most chunks one view is sent in one tick (ten ticks a second), and the slots of the
/// connection's queue (`QUEUE`, 2,048) kept free of chunks for everything else. A view of mostly
/// uniform chunks is cheap in bytes, so the byte budget alone would put thousands on the queue at
/// once; this keeps a join to a few thousand chunks a second, which a client takes in over frames.
pub(super) const CHUNKS_PER_TICK: usize = 512;
pub(super) const QUEUE_KEEP: usize = 256;

/// The bytes of a chunk, light or state message's blob (what the pace counts), 0 for any other.
pub(super) fn payload_len(m: &ToClient) -> usize {
    match m {
        ToClient::Chunk { data, .. } | ToClient::ChunkLight { data, .. } | ToClient::ChunkState { data, .. } => data.len(),
        _ => 0,
    }
}

/// How often a world starts a build (`ToServer::Build`): one per this long.
pub(super) const BUILD_EVERY: Duration = Duration::from_secs(10);
/// The most chunks a streaming client is sent on joining, before `Ready`; the rest of its view
/// follows paced. Each chunk is up to three messages (the chunk, its light, its states), so this
/// leaves the connection's queue (`QUEUE`, 2,048) room for the welcome, the entities and the rest.
pub(super) const JOIN_CHUNKS: usize = 400;
/// Room a promoted watcher's queue keeps free while its held chunks' light and states are sent
/// again (`promote`): past this the rest are queued to stream whole, paced, so the connection is never dropped for it.
pub(super) const PROMOTE_QUEUE_RESERVE: usize = 256;
/// Blocks a build applies each tick (ticks come every 100 ms), so other players' edits
/// interleave with a big build.
pub(super) const BUILD_PER_TICK: usize = 4_096;
/// A fill of at most this many blocks is applied in the message's own handling, one batch, so a
/// click is not held behind other players' big jobs (docs/design/editor-camera-and-volumes.md).
pub(super) const FILL_AT_ONCE: usize = 64;
/// A chunk that one tick's batch changes by more than this many blocks is sent whole (`Chunk`)
/// rather than as a run of `Applied` entries.
pub(super) const BULK_CHUNK: usize = 256;
/// How often the world works out its neighbours again (portals and settings change).
pub(super) const PLAN_EVERY: Duration = Duration::from_secs(2);
/// Most state changes sent in one tick, world-wide (`broadcast_states`). The rest wait for the
/// next tick, in cell order, so a fire that changes many cells at once spreads over a few ticks
/// instead of one big message. Under the wire's cap (`wire::MAX_STATE_CHANGES`), so a tick is
/// one `State` per player.
pub(super) const STATE_PER_TICK: usize = 2048;
/// Most `Applied` entries in one `Edits` message from fire. A tick's fire edits in chunks that are
/// not sent whole go out in several messages, in order.
pub(super) const FIRE_EDITS_PER_MESSAGE: usize = 2048;
/// A chunk that one water tick changes by more than this many blocks is sent whole, as fire's
/// `BULK_CHUNK` is (docs/design/water.md, section 6). Set from a measured lake slab (the test
/// `a_flooded_chunk_is_measured`): its whole chunk message is 784 bytes and an edit 16 bytes at far
/// coordinates, so 49 edits would cost as much as the whole; 48 is the most that stays under it.
pub(super) const WATER_BULK_CHUNK: usize = 48;
/// Most sim ticks one `sim_step` runs: a stall catches up over this many, and the rest is not owed.
pub(super) const SIM_CATCH_UP: u32 = 4;
/// Most of a planet tile's borrowed chunks (the ground past its bounds, `WorldState::borrowed`)
/// kept once no view wants them. Past this, the unwanted ones farthest from every view are dropped;
/// a view that wants one again makes it again, so the cap costs time, not data. A wanted chunk is
/// never dropped (see `trim_borrowed`).
pub(super) const BORROWED_MOST: usize = 8192;
/// Time a tick may spend making borrowed chunks. A tick is 100 ms and edits wait behind the same
/// tick, so this stays small; at least one chunk is made each tick, so a view always gets some.
pub(super) const BORROWED_PER_TICK: Duration = Duration::from_millis(4);
/// How much a walker's heading pulls the borrowed ground ahead of it first (`front_first_key`): a chunk
/// one chunk straight ahead sorts as if it were this many chunks squared nearer. With 2, a chunk three
/// chunks ahead comes before one two chunks behind; with 0 the order is plain distance.
pub(super) const HEAD_BIAS: f64 = 2.0;
/// How often a neighbouring tile with no link up has its database read for its margin's edits
/// (`read_offline`): at most this often, so a tile left stopped is read now and then, not per tick.
pub(super) const OFFLINE_EVERY: Duration = Duration::from_secs(60);
/// How often a planet tile works out the chunks it asks each linked neighbour for (`want_step`). A
/// view that walks across an edge sends a new rectangle at most this often.
pub(super) const WANT_EVERY: Duration = Duration::from_secs(1);
/// Most neighbours' edited chunks kept past a planet tile's edge (`neighbour_chunks`). The margins
/// hold few; this stops a neighbour sending more keys than there are in the margins.
pub(super) const NEIGHBOUR_CHUNKS_MOST: usize = 8192;

impl WorldState {
    /// `metres` in this world's blocks (0.25 or 0.5 m each; docs/design/world-block-size.md).
    pub(super) fn blocks(&self, metres: f32) -> f32 {
        self.cfg.scale().blocks(metres)
    }
}
