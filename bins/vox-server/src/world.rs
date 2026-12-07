//! The world thread's state at work: joining and leaving, messages, edits and their checks,
//! the weather, plots and portals from the directory, saving to SQLite.

#[allow(unused_imports)]
use super::*;
use crate::decay;
use crate::entities::{self, Entities};
use crate::flora;
use crate::ghosts;
use crate::light;
use crate::neighbours;
use crate::props;
use crate::reactions;
use crate::sim;
use crate::snow;
use crate::wants;
use crate::wet;
use crate::water;
use crate::works;
use vox_core::world::Cell;
use vox_core::edit::{self, Ctx, EYES, PlotArea, REACH, Role};
use vox_core::entity::{Axis, Component, Dest, EntityWhy, Portal, Prop, Settings, Spawn, prop_cell};
use vox_core::portal::Door;
use vox_core::circuit;
use vox_core::state::{ChunkStates, Kind, StateChange};
use vox_core::travel::{DoorState, Frame, Motion};
use crate::scripting::{Deadline, cpu_now};
mod audit;
use self::audit::*;
mod edit_helpers;
pub(crate) use self::edit_helpers::*;
mod circuits;
use self::circuits::*;
mod margin;
use self::margin::*;
mod far_build;
use self::far_build::*;
mod weather;
use self::weather::*;
mod tables;
use self::tables::*;
mod lightning;
use self::lightning::*;
mod flora_heat;
use self::flora_heat::*;
mod settings_rules;
use self::settings_rules::*;
mod voice;
pub(crate) use self::voice::*;
mod script_view;
pub(crate) use self::script_view::*;
mod open;
mod persist;
mod entities_sync;
mod join;
mod health;
mod sim_tick;
mod entity_edits;
mod builds;
mod edits;
mod message;
mod scripts;
mod stream;
mod far_send;
mod lighting;
mod neighbours_io;
mod crossing;

/// How often doorways are checked for the players near them.
const DOOR_CHECK: Duration = Duration::from_secs(1);
/// How near a doorway (blocks) a player is told what it shows: 24 m.
const DOOR_NEAR: f32 = vox_core::in_blocks(24.0);
/// An answer from the directory on doorways' addresses on other hosts older than this is no
/// answer: the directory can't be reached now, so those doorways are unknown (three rules
/// fetches at the default 30 s).
const REMOTE_STALE: Duration = Duration::from_secs(90);
/// Most addresses on other hosts asked about, and the longest (as the directory caps them).
const DOOR_URLS_MAX: usize = 64;
const DOOR_URL_MAX: usize = 512;
/// The longest a player is held at a waking doorway before the way counts as closed (the host's
/// slowest start, a big world loading, with room).
const HOLD_MOST: Duration = Duration::from_secs(90);
/// Farther than this (blocks) from the sill, a held player has walked away: 3 m.
const HOLD_NEAR: f32 = vox_core::in_blocks(3.0);
/// Farther than this (blocks) across an edge from where a held player stood at it, they have walked off:
/// 6 m. Generous on purpose: a step back from the edge is still waiting, and a walk along it is no walk-off.
const EDGE_HOLD_NEAR: f32 = vox_core::in_blocks(6.0);
use vox_core::wire::{EntityChange, View};
use crate::interest::{self, Interest};
use crate::far::{self, FarInterest};
use vox_core::octree::TileKey;

/// How often the owners of Account triggers are rechecked with the directory (scripting.md,
/// Authority). Once a minute is often enough to stop a revoked editor's triggers soon after.
const OWNER_CHECK_EVERY: Duration = Duration::from_secs(60);
/// How long an owner may go with no answer at all before the log says so. Their triggers wait
/// until an answer comes either way; this is only the log's line for the wait.
const OWNER_PAUSE_AFTER: Duration = Duration::from_secs(10 * 60);

/// What the directory has said about the owners of Account triggers (scripting.md, Authority;
/// B11b). An owner is in view while one of their triggers is enabled: each check sends the
/// batch of those owners, and an owner who drops out of the batches is forgotten, so one who
/// comes back starts unknown. An Account trigger runs only for an owner whose latest answer is
/// yes and no older than `OWNER_PAUSE_AFTER`; a world with no directory (local play) runs them all.
#[derive(Debug)]
pub(super) struct OwnerChecks {
    /// whether there is a directory to ask; without one every owner runs
    directory: bool,
    /// when the next batch is due; None until the first
    next_at: Option<Instant>,
    /// the owners in view, by account
    owners: std::collections::BTreeMap<u64, OwnerState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// no answer yet
    Unknown,
    /// an editor, as of this answer
    Yes(Instant),
    /// not an editor
    No,
}

#[derive(Debug, Clone, Copy)]
struct OwnerState {
    /// when the owner came into view: the start of the window with no answer, until a yes
    since: Instant,
    answer: Answer,
    /// whether the log has already said this owner is paused
    paused: bool,
}

impl OwnerState {
    /// When the directory last spoke for this owner: its yes, or when the owner came into view with
    /// no yes since. None after a no, which is an answer and not a silence.
    fn heard(&self) -> Option<Instant> {
        match self.answer {
            Answer::Unknown => Some(self.since),
            Answer::Yes(at) => Some(at),
            Answer::No => None,
        }
    }
}

/// Whether an owner has had no answer for `OWNER_PAUSE_AFTER` at `now`: no yes for that long, so
/// a yes that has gone stale pauses the owner's triggers as much as a first wait does.
fn waiting_out(o: &OwnerState, now: Instant) -> bool {
    o.heard().is_some_and(|at| now.duration_since(at) >= OWNER_PAUSE_AFTER)
}

impl OwnerChecks {
    pub(super) fn new(directory: bool) -> OwnerChecks {
        OwnerChecks { directory, next_at: None, owners: std::collections::BTreeMap::new() }
    }

    /// The owners to ask now, when a batch is due at `now`: the distinct `owners` given (those of
    /// the enabled Account triggers). None when nothing is due, when there is no directory, or when
    /// no owner is in view.
    pub(super) fn due(&mut self, now: Instant, owners: impl IntoIterator<Item = u64>) -> Option<Vec<u64>> {
        if !self.directory || self.next_at.is_some_and(|at| now < at) {
            return None;
        }
        self.next_at = Some(now + OWNER_CHECK_EVERY);
        let set: std::collections::BTreeSet<u64> = owners.into_iter().collect();
        self.owners.retain(|account, _| set.contains(account));
        for account in &set {
            self.owners.entry(*account).or_insert(OwnerState { since: now, answer: Answer::Unknown, paused: false });
        }
        (!set.is_empty()).then(|| set.into_iter().collect())
    }

    /// Whether an Account trigger of `owner` may run at `now`: always with no directory, otherwise
    /// only with a yes as the latest answer that is not yet `OWNER_PAUSE_AFTER` old.
    pub(super) fn runs(&self, owner: u64, now: Instant) -> bool {
        !self.directory || self.owners.get(&owner).is_some_and(|o| matches!(o.answer, Answer::Yes(_)) && !waiting_out(o, now))
    }

    /// Whether `owner` has had no answer for `OWNER_PAUSE_AFTER` at `now`. Tests read it; the log
    /// takes its line from `newly_paused`.
    #[cfg(test)]
    pub(super) fn paused(&self, owner: u64, now: Instant) -> bool {
        self.owners.get(&owner).is_some_and(|o| waiting_out(o, now))
    }

    /// Records the directory's answer on `owner` (`editor`), if it is in view; true when it was.
    fn answer(&mut self, owner: u64, editor: bool, now: Instant) -> bool {
        let Some(o) = self.owners.get_mut(&owner) else { return false };
        o.answer = if editor { Answer::Yes(now) } else { Answer::No };
        // a fresh answer ends a pause, so the next silence is logged again
        o.paused = false;
        true
    }

    /// The owners who have just gone `OWNER_PAUSE_AFTER` with no answer, each once.
    fn newly_paused(&mut self, now: Instant) -> Vec<u64> {
        let mut out = Vec::new();
        for (account, o) in self.owners.iter_mut() {
            if !o.paused && waiting_out(o, now) {
                o.paused = true;
                out.push(*account);
            }
        }
        out
    }
}

/// The name a witness is announced under. Others never learn its real name (witness.md section 4):
/// it is drawn as a ghost, and the real name stays in the log.
const WITNESS_NAME: &str = "witness";
/// How far from a doorway's plane (blocks) a player may be and still go through it: their last
/// checked pose can be a step or two behind the client's.
const THROUGH_SLACK: f32 = vox_core::in_blocks(1.5);
/// How long before a crossing (seconds) a player is told to prepare it: a WebSocket's three round
/// trips and a join, with margin (ADR 0004 decision 1).
const PREPARE_SECS: f32 = 3.0;
/// A walker's pace, 3.2 m/s in blocks a second: the slowest that counts as heading for a doorway or
/// an edge once moving towards it.
const WALK_SPEED: f32 = vox_core::in_blocks(3.2);
/// Closing on a doorway or an edge slower than this (0.5 m/s, blocks a second) is standing still:
/// a pose that jitters a little must not look like walking up to it.
const STILL_BELOW: f32 = vox_core::in_blocks(0.5);
/// How far beside a doorway's opening (blocks) a player may be and still be heading through it: 2 m.
const PREPARE_SIDE: f32 = vox_core::in_blocks(2.0);
/// A crossing stays prepared for a player this long, so someone pacing by it is not sent the same
/// one again and again. Below the client's `PREPARED_FOR` (20 s, client/mod.rs): a player still
/// near the crossing is told again before the client drops the prepared world it holds.
const PREPARE_EVERY: Duration = Duration::from_secs(15);
/// The shortest span (seconds) a velocity is taken over. Poses closer together than this would read
/// as a speed of thousands of blocks a second, so the baseline pose stays until this has passed.
const VELOCITY_MIN_DT: f64 = 0.05;
/// The fastest a player moves on foot, in blocks a second (30 m/s). A world's fall can be faster (its
/// `max_fall`); the faster of the two is the most a pose may move in [`PREPARE_SECS`] and still count
/// as a move rather than a teleport.
const FOOT_SPEED: f32 = vox_core::in_blocks(30.0);
/// A velocity from a pose older than this (seconds) says nothing about now: the player is taken as
/// standing still.
const POSE_STALE: f64 = 1.0;
/// How far above the bottom (blocks) a player may be and still go down. A fast faller's last checked
/// pose lags the body: at 120 m/s poses come about every 0.05 s, so it can be about 50 blocks above
/// the body. Wider than the doorways' slack, so the way down is not refused to a real fall.
const DOWN_SLACK: f32 = vox_core::in_blocks(40.0);
/// The way down from a world (`"down": {"url", "y"}` in its settings, ADR 0004 decision 8): the url
/// to go on to and the height there, in blocks. None when there is none, or the height is not a
/// number. The settings' `"level"` (the name of the level below) is for the echo only: nothing here
/// reads it.
fn down_of(settings: &serde_json::Value) -> Option<(String, f32)> {
    let d = settings.get("down")?;
    let url = d.get("url")?.as_str()?.to_string();
    let y = d.get("y")?.as_f64()? as f32;
    y.is_finite().then_some((url, y))
}
/// The arrival point of a way down from `at` (blocks) to height `y`, over the same place, and the
/// frame that moves the world's coordinates there: straight down, no turn, no sideways shift.
fn down_way(y: f32, at: [f32; 3]) -> ([f32; 3], Frame) {
    // the landing tile's bounds are -512..512 blocks across: stay inside them
    let arrive = [at[0].clamp(-511.0, 511.0), y, at[2].clamp(-511.0, 511.0)];
    (arrive, Frame::moved([0.0, y - at[1], 0.0]))
}

/// The name of the world at `url` when it is on this host (`:7781`, `/w/<name>/ws`): only those can
/// be asked about or woken from here. None for an address on another host.
fn local_name(url: &str) -> Option<String> {
    if !(url.starts_with(':') || url.starts_with('/')) {
        return None;
    }
    doors::name_of(url)
}

/// The name a crossing is shown by in a notice: a doorway's own name, or a plain phrase for an edge
/// or the way down, whose names are sides and keys (`edge:east`), which no player should read.
fn shown_name(door: &str) -> &str {
    match door {
        "edge:down" => "the world below",
        d if d.starts_with("edge:") => "the next tile",
        _ => door,
    }
}

/// The name of a message's kind, as `ToServer` names it, for the log of dropped witness messages.
/// Matched in full, so a new variant does not compile until it is named here.
fn to_server_kind(msg: &ToServer) -> &'static str {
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
        ToServer::Paste { .. } => "Paste",
    }
}

/// One connection's chunks this tick (`stream_chunks`): its queue, its id, whether it is a watcher,
/// and each chunk with the bytes the pace was charged for it.
type ChunkSends = (mpsc::Sender<Message>, u64, bool, Vec<(ChunkKey, usize)>);

/// What the chunk pace counts a chunk not yet encoded as: a chunk of one block throughout encodes
/// to a handful of bytes (two varints), anything else is guessed at 2 KB (`stream_chunks`).
const UNIFORM_CHUNK_BYTES: usize = 8;
const GUESSED_CHUNK_BYTES: usize = 2048;
/// The most chunks one view is sent in one tick (ten ticks a second), and the slots of the
/// connection's queue (`QUEUE`, 2,048) kept free of chunks for everything else. A view of mostly
/// uniform chunks is cheap in bytes, so the byte budget alone would put thousands on the queue at
/// once; this keeps a join to a few thousand chunks a second, which a client takes in over frames.
const CHUNKS_PER_TICK: usize = 512;
const QUEUE_KEEP: usize = 256;

/// The bytes of a chunk, light or state message's blob (what the pace counts), 0 for any other.
fn payload_len(m: &ToClient) -> usize {
    match m {
        ToClient::Chunk { data, .. } | ToClient::ChunkLight { data, .. } | ToClient::ChunkState { data, .. } => data.len(),
        _ => 0,
    }
}

/// How often a world starts a build (`ToServer::Build`): one per this long.
const BUILD_EVERY: Duration = Duration::from_secs(10);
/// The most chunks a streaming client is sent on joining, before `Ready`; the rest of its view
/// follows paced. Each chunk is up to three messages (the chunk, its light, its states), so this
/// leaves the connection's queue (`QUEUE`, 2,048) room for the welcome, the entities and the rest.
const JOIN_CHUNKS: usize = 400;
/// Blocks a build applies each tick (ticks come every 100 ms), so other players' edits
/// interleave with a big build.
const BUILD_PER_TICK: usize = 4_096;
/// A fill of at most this many blocks is applied in the message's own handling, one batch, so a
/// click is not held behind other players' big jobs (docs/design/editor-camera-and-volumes.md).
const FILL_AT_ONCE: usize = 64;
/// A chunk that one tick's batch changes by more than this many blocks is sent whole (`Chunk`)
/// rather than as a run of `Applied` entries.
const BULK_CHUNK: usize = 256;
/// How often the world works out its neighbours again (portals and settings change).
const PLAN_EVERY: Duration = Duration::from_secs(2);
/// Most state changes sent in one tick, world-wide (`broadcast_states`). The rest wait for the
/// next tick, in cell order, so a fire that changes many cells at once spreads over a few ticks
/// instead of one big message. Under the wire's cap (`wire::MAX_STATE_CHANGES`), so a tick is
/// one `State` per player.
const STATE_PER_TICK: usize = 2048;
/// Most `Applied` entries in one `Edits` message from fire. A tick's fire edits in chunks that are
/// not sent whole go out in several messages, in order.
const FIRE_EDITS_PER_MESSAGE: usize = 2048;
/// A chunk that one water tick changes by more than this many blocks is sent whole, as fire's
/// `BULK_CHUNK` is (docs/design/water.md, section 6). Set from a measured lake slab (the test
/// `a_flooded_chunk_is_measured`): its whole chunk message is 784 bytes and an edit 16 bytes at far
/// coordinates, so 49 edits would cost as much as the whole; 48 is the most that stays under it.
const WATER_BULK_CHUNK: usize = 48;
/// Most sim ticks one `sim_step` runs: a stall catches up over this many, and the rest is not owed.
const SIM_CATCH_UP: u32 = 4;
/// Most of a planet tile's borrowed chunks (the ground past its bounds, `WorldState::borrowed`)
/// kept once no view wants them. Past this, the unwanted ones farthest from every view are dropped;
/// a view that wants one again makes it again, so the cap costs time, not data. A wanted chunk is
/// never dropped (see `trim_borrowed`).
const BORROWED_MOST: usize = 8192;
/// Time a tick may spend making borrowed chunks. A tick is 100 ms and edits wait behind the same
/// tick, so this stays small; at least one chunk is made each tick, so a view always gets some.
const BORROWED_PER_TICK: Duration = Duration::from_millis(4);
/// How often a neighbouring tile with no link up has its database read for its margin's edits
/// (`read_offline`): at most this often, so a tile left stopped is read now and then, not per tick.
const OFFLINE_EVERY: Duration = Duration::from_secs(60);
/// How often a planet tile works out the chunks it asks each linked neighbour for (`want_step`). A
/// view that walks across an edge sends a new rectangle at most this often.
const WANT_EVERY: Duration = Duration::from_secs(1);
/// Most neighbours' edited chunks kept past a planet tile's edge (`neighbour_chunks`). The margins
/// hold few; this stops a neighbour sending more keys than there are in the margins.
const NEIGHBOUR_CHUNKS_MOST: usize = 8192;

/// The sim ticks due after `behind`, the wall clock since the sim's clock was last brought up to
/// date: whole ticks, at most [`SIM_CATCH_UP`]. Returns the count and the time they account for,
/// so the caller moves the clock by that much and no more.
fn sim_ticks_due(behind: Duration) -> (u32, Duration) {
    let tick = Duration::from_millis(sim::TICK_MS);
    let whole = u32::try_from(behind.as_millis() / tick.as_millis()).unwrap_or(u32::MAX);
    let due = whole.min(SIM_CATCH_UP);
    (due, tick * due)
}

/// Puts the stored chunks (the `chunks` table) into `world`, each in place of what it had there.
fn load_chunks(db: &Connection, world: &mut World) -> Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut q = db.prepare("SELECT x, y, z, version, data FROM chunks").map_err(e)?;
    let rows = q
        .query_map([], |r| Ok((ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]), r.get::<_, u32>(3)?, r.get::<_, Vec<u8>>(4)?)))
        .map_err(e)?;
    for row in rows {
        let (k, version, data) = row.map_err(e)?;
        world.put_chunk(k, Chunk::decode(&data, version)?);
    }
    Ok(())
}

/// A planet's tile's ground as it is made on every open: the generated ground, with the places on
/// the tile laid over it. A restore makes it the same way before it puts a snapshot's chunks over it.
pub(super) fn planet_ground(cfg: &Config, world: &mut World) -> Result<(), String> {
    let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return Ok(()) };
    vox_core::terrain::fill(world, t, &cfg.palette);
    for (shape, level) in cfg.places.iter().filter(|(s, _)| s.tile == t.at) {
        level.overlay(world, &cfg.palette, shape.at).map_err(|err| format!("place {}: {err}", shape.name))?;
    }
    Ok(())
}

/// The Settings JSON with a planet tile's own `planet` and `atlas` keys put in; every other key
/// stays as the owner set it. None when both are already there, so nothing is written.
fn with_tile_keys(json: &str, tile: &vox_core::terrain::Tile) -> Option<String> {
    let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
    if !s.is_object() {
        s = serde_json::json!({});
    }
    let want = tile.settings();
    let obj = s.as_object_mut()?;
    let mut changed = false;
    for key in ["planet", "atlas"] {
        if let Some(v) = want.get(key)
            && obj.get(key) != Some(v)
        {
            obj.insert(key.to_string(), v.clone());
            changed = true;
        }
    }
    changed.then(|| s.to_string())
}

/// A level folder's hash: FNV-1a 64 over its settings JSON, then the wire bytes of each of its
/// components, as 16 hex digits. It covers the settings and the components only: not the blocks,
/// the bounds or the script files. An open stores it (`level_hash` in meta), so a change to the
/// settings or the components is seen at the next open of a world seeded from it.
fn level_hash_of(folder: &vox_format::level::Level) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(folder.settings_json().as_bytes());
    for c in folder.components() {
        feed(&wire::encode(&c));
    }
    format!("{h:016x}")
}

/// The stored Settings JSON with each top-level key of the level put in (the level's value wins;
/// other stored keys stay), and the keys that changed. None when none changed, so nothing is
/// written.
fn with_level_keys(json: &str, level: &serde_json::Map<String, serde_json::Value>) -> Option<(String, Vec<String>)> {
    let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
    if !s.is_object() {
        s = serde_json::json!({});
    }
    let obj = s.as_object_mut()?;
    let mut taken = Vec::new();
    for (k, v) in level {
        if obj.get(k) != Some(v) {
            obj.insert(k.clone(), v.clone());
            taken.push(k.clone());
        }
    }
    (!taken.is_empty()).then(|| (s.to_string(), taken))
}

/// The entities of a planet's place, as they stand on its tile: moved by the place's origin
/// `shape.at`. Its Settings and Spawn stay out: the tile's own settings stand, and its spawn is the
/// place's floor (see `open`). Portals, objectives and props move, and so do placed agents (their
/// home; the agent files and the once-only mark are in `agents::places`). A node or a biome paint
/// is left out with a note: a node names its parent by entity id, and a paint is on the 4 m cell
/// grid, so neither moves by a whole number here yet.
fn place_components(shape: &vox_core::planet::PlaceShape, level: &vox_format::level::Level) -> Vec<Component> {
    let at = shape.at;
    let mut out = Vec::new();
    for c in level.components() {
        let moved = match c {
            Component::Portal(mut p) => {
                p.at = moved_by(p.at, at);
                Component::Portal(p)
            }
            Component::Objective(mut o) => {
                o.at = moved_by(o.at, at);
                Component::Objective(o)
            }
            Component::Prop(mut p) => {
                // a prop's position is in 5 cm units, so the origin is scaled to them
                let units = vox_core::entity::PROP_UNITS_PER_BLOCK;
                p.at = std::array::from_fn(|i| p.at[i].saturating_add(at[i].saturating_mul(units)));
                Component::Prop(p)
            }
            Component::Agent(mut a) => {
                a.home = moved_by(a.home, at);
                Component::Agent(a)
            }
            Component::Settings(_) | Component::Spawn(_) => continue,
            other => {
                eprintln!("place {}: a {} is left out (not moved onto a tile)", shape.name, other.name());
                continue;
            }
        };
        out.push(moved);
    }
    out
}

/// Drop a removed content pack's range from a world (closed): its cells become air for good
/// (`--drop-pack`, docs/design/content-packs.md, d). The work is `WorldState::drop_pack`.
pub fn drop_pack(cfg: Config, id: &str) -> Result<String, String> {
    WorldState::open(cfg)?.drop_pack(id)
}

impl WorldState {
    /// The players a world reports to the directory, one entry per signed-in account (its
    /// connections together): where it stands (an active connection's position, else any), the
    /// blocks it added net since the last report (`Net::pay`: a debt stays, to be paid off by later
    /// placements), and whether it moved since the last report (`active` if any connection did:
    /// presence pays only for that).
    fn report_players(&mut self) -> Vec<serde_json::Value> {
        let mut seen: HashMap<u64, (Option<[f32; 3]>, bool)> = HashMap::new();
        for p in self.players.values_mut() {
            // a witness is a test presence: nothing is paid for it and the directory never hears of it
            // (witness.md section 3)
            if p.witness {
                continue;
            }
            let Some(a) = p.account else { continue };
            // the first report after joining has nothing to compare with: not active yet
            let moved_now = match (p.at, p.reported_at) {
                (Some(now), Some(before)) => moved(before, now),
                _ => false,
            };
            p.reported_at = p.at;
            let (at, active) = seen.entry(a).or_insert((None, false));
            if moved_now || at.is_none() {
                *at = p.at;
            }
            *active |= moved_now;
        }
        seen.into_iter()
            .map(|(a, (at, active))| {
                let edits = self.net.pay(a);
                serde_json::json!({ "account": a, "at": at, "edits": edits, "active": active })
            })
            .collect()
    }

    pub(super) fn run(mut self, mut rx: mpsc::Receiver<Event>) {
        while let Some(ev) = rx.blocking_recv() {
            match ev {
                Event::Join { conn, tx, protocol, name, avatar, account, arrive, view, witness } => {
                    // a witness holds one place: a new connection of its account (a guest, of its name)
                    // replaces the live one, which is told why and dropped; it is never refused
                    if witness && protocol == PROTOCOL {
                        let old: Vec<u64> = self
                            .players
                            .iter()
                            .filter(|(_, p)| p.witness && p.account == account && (account.is_some() || p.name == name))
                            .map(|(c, _)| *c)
                            .collect();
                        for c in old {
                            if let Some(p) = self.players.get(&c) {
                                let _ = p.tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: "you joined again from another place".into() }).into()));
                            }
                            self.leave(c);
                        }
                    }
                    self.join_as(conn, tx, protocol, name, avatar, account, arrive, view, witness);
                }
                Event::Msg { conn, msg } => self.message(conn, msg),
                Event::Watch { conn, tx, protocol, view } => self.watch(conn, tx, protocol, view),
                Event::Leave { conn } => self.leave(conn),
                Event::Tick => {
                    self.send_border_edits();
                    self.export_air();
                    self.export_ghosts();
                    self.ghosts_expire(Instant::now());
                    let behind = self.weather_at.elapsed().as_secs_f32();
                    if behind >= WEATHER_STEP {
                        if let Some(w) = &mut self.weather {
                            w.step(behind.min(5.0));
                        }
                        self.weather_at = Instant::now();
                    }
                    if self.weather.is_some() && self.keyframe_at.elapsed().as_secs_f32() >= KEYFRAME_EVERY {
                        self.send_weather();
                    }
                    if self.last_flush.elapsed() >= self.cfg.flush_every {
                        self.save();
                    }
                    self.build_step();
                    self.light_step();
                    self.sim_step();
                    self.script_step();
                    self.agent_step();
                    self.agent_send();
                    self.owner_step(Instant::now());
                    // the light follows the tick's edits: one drain, after all of them (light.md 2.4)
                    self.light_drain();
                    self.light_send_step();
                    self.light_send_step();
                    self.broadcast_states();
                    self.stream_step();
                    self.limbo_step();
                    self.health_step();
                    self.health_flush();
                    if self.doors_at.elapsed() >= DOOR_CHECK {
                        self.doors_at = Instant::now();
                        self.check_doors();
                        self.send_held();
                        self.check_prepare();
                    }
                    if self.plan_at.elapsed() >= PLAN_EVERY {
                        self.send_plan();
                    }
                    // a refund that could not be queued is tried once more, here
                    for (account, key) in std::mem::take(&mut self.refunds_due) {
                        if !self.ask_refund(account, key) {
                            eprintln!("couldn't refund portal {key} to account {account}: the directory's queue is full twice");
                        }
                    }
                }
                Event::Status(reply) => {
                    let players = self.player_names();
                    let _ = reply.send(Status {
                        world: self.cfg.name.clone(),
                        players,
                        blocks: self.world.count(),
                        seq: self.seq,
                        watchers: self.watchers.len(),
                        witnesses: self.players.len() - self.players_here(),
                    });
                }
                Event::Report(reply) => {
                    let players = self.report_players();
                    let _ = reply.send(serde_json::json!({
                        "world": self.cfg.name, "level": self.cfg.level, "spawn": self.spawn, "players": players,
                    }));
                }
                Event::Rules(plots, portals, parties, ways, started) => {
                    self.set_plots(plots);
                    // an answer that came without the directory's `ways` (an older one) is no answer
                    if let Some(ways) = ways {
                        self.remote = Some((started, ways));
                    }
                    // a list fetched before this world last changed a keyed portal predates that
                    // change, and would undo it: it is not applied, and the fetch the change woke
                    // brings the portals up to date
                    if !self.last_keyed_commit.is_some_and(|t| started < t) {
                        let changes = self.reconcile_portals(&portals);
                        self.broadcast_entities(changes);
                    }
                    // rebuilt whole, so a party the directory dropped stops applying. Parties come
                    // from the directory's rules, fetched every `rules_every` (default 30 s), so a
                    // new party can take up to that long to be able to talk.
                    self.party_of.clear();
                    for (i, party) in parties.iter().enumerate() {
                        for &account in party {
                            self.party_of.entry(account).or_insert(i as u32);
                        }
                    }
                }
                Event::Ticket { conn, url, ticket, arrive, motion, frame } => {
                    if let Some(p) = self.players.get(&conn) {
                        let _ = Self::send_to(&p.tx, &ToClient::Travel { url, ticket, arrive, motion, frame, packs: Vec::new() });
                    }
                }
                Event::Editor { conn, account, editor } => self.editor_answer(conn, account, editor),
                Event::Owner { account, editor } => self.owner_answer(account, editor),
                Event::Portal { conn, account, id, call, status, body } => self.portal_answer(conn, account, id, call, status, body),
                Event::FarBuilt { key, made: Some(made) } => {
                    let tick = self.far.current_tick();
                    let now = self.started.elapsed().as_secs_f64();
                    let dists = self.far_dists();
                    self.far.insert_remote(key, made, tick, now, far::MAX_REMOTE_BYTES, &dists);
                }
                Event::ColumnLit { pass, col, chunks, ok } => self.column_lit(pass, col, chunks, ok),
                Event::FarBuilt { key, made: None } => {
                    eprintln!("far tile {key:?}: its build panicked; it is not asked for again for a minute");
                    let now = self.started.elapsed().as_secs_f64();
                    self.far.build_failed(key, now);
                }
                Event::Border { from, border } => self.border_in(from, border),
                Event::LinkUp { id } => self.link_up(id),
                Event::Ghosts { from, ghosts } => self.ghosts_in(from, ghosts),
                Event::LinkDown { id } => {
                    // a neighbour that went away asks for nothing (`want_in`)
                    self.want_from.remove(&id);
                    self.ghosts_link_down(id)
                }
                Event::LinkVoice { from, voice } => self.ghost_voice_in(from, voice),
                Event::Want { from, want } => self.want_in(from, want),
                Event::Air { from, air } => self.air_in(from, air),
                Event::Shutdown => break,
            }
        }
        for p in self.players.values() {
            let _ = p.tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: "the world is closing".into() }).into()));
        }
        self.save();
        // closing: always a snapshot of what was built
        if let Err(e) = self.snapshot() {
            eprintln!("couldn't take a snapshot: {e}");
        }
    }

    /// Queue a message for one player; a player who can't keep up with reliable messages
    /// is dropped. Returns false if they were.
    pub(super) fn send_to(tx: &mpsc::Sender<Message>, m: &ToClient) -> bool {
        let bytes = wire::encode(m);
        // postcard writes an enum's variant index as a varint, which is its first byte while
        // ToClient has fewer than 128 variants, so the kind of a message can be read back from
        // its encoding; an empty message has no kind (0)
        let kind = bytes.first().copied().unwrap_or(0);
        match tx.try_send(Message::Binary(bytes.into())) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                // a dropped Pose or Weather is made up by the next one; anything else is lost
                // for good (and a caller that checks the result drops the player), so the log
                // says why
                if !m.droppable() {
                    eprintln!("a client fell behind: its queue of {} is full; a message of kind {kind} was lost", tx.max_capacity());
                }
                m.droppable()
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }

    pub(super) fn broadcast(&mut self, m: &ToClient, except: Option<u64>) {
        let mut gone = Vec::new();
        for (conn, p) in &self.players {
            if Some(*conn) != except && !Self::send_to(&p.tx, m) {
                gone.push(*conn);
            }
        }
        // watchers see everything players see, but not who anyone is
        let anonymous;
        let w = match m {
            ToClient::Joined { player, avatar, .. } => {
                anonymous = ToClient::Joined { player: *player, name: String::new(), avatar: avatar.clone() };
                &anonymous
            }
            _ => m,
        };
        for (conn, tx) in &self.watchers {
            if !Self::send_to(tx, w) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// Someone stands at the objective, or a script completes it: it's reached (once), everyone here
    /// is told, and the directory hears who was here. `name` is the script's name for it, which wins
    /// over the entity's; with neither there is nothing to reach.
    pub(super) fn reach(&mut self, name: Option<&str>) {
        let Some(name) = name.map(str::to_owned).or_else(|| self.objective.as_ref().map(|o| o.name.clone())) else { return };
        self.reached = true;
        let mut c = name.chars();
        let name = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
        eprintln!("{name} reached");
        self.broadcast(&ToClient::Notice { text: format!("{name}: reached") }, None);
        // a witness's account is not one of the goals' (witness.md section 3)
        let here: Vec<u64> = self.players.values().filter(|p| !p.witness).filter_map(|p| p.account).collect();
        if let Some(goals) = &self.goals
            && !here.is_empty()
        {
            let _ = goals.try_send(here);
        }
    }

    /// The settings a new arrival gets: the world's Settings entity (its portals and objective
    /// are entities of their own, sent with the rest).
    pub(super) fn settings_now(&self) -> String {
        let json = self
            .entities
            .map
            .values()
            .find_map(|(_, c)| match c {
                Component::Settings(s) => Some(s.json.as_str()),
                _ => None,
            })
            .unwrap_or("{}");
        let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(obj) = s.as_object_mut() {
            // how far nearby voice carries here, so clients fade voices over the same distance
            obj.insert("voice_radius".into(), serde_json::json!(self.cfg.voice_radius));
        }
        s.to_string()
    }

    pub(super) fn leave(&mut self, conn: u64) {
        // the player's inside-sets are not touched here: the next script step's box scan finds the
        // player missing from `players` and raises `leave` for each box they were told is theirs
        self.watchers.remove(&conn);
        self.watcher_interest.remove(&conn);
        self.watcher_far.remove(&conn);
        // a connection shown a ghost is no longer shown it once it has left (ghosts.rs)
        self.ghosts.leave(conn);
        if let Some(mut p) = self.players.remove(&conn) {
            // what they were told of the agents is forgotten (`agent_send`)
            self.agents.forget_player(p.id);
            // a witness's leaving is written to its own audit log; the count is of players (witness.md section 3)
            if p.witness {
                audit_flush(&mut p);
                audit(&p.name, p.account, "left");
            } else {
                eprintln!("{} left ({} here)", p.name, self.players_here());
            }
            // a signed-in player's kept builds wait for their account: a reconnect can undo them
            if let Some(account) = p.account {
                let mut list = self.take_away(account);
                for k in std::mem::take(&mut p.kept) {
                    Self::put_kept(&mut list, k);
                }
                self.keep_away(account, list);
            }
            // a witness's leaving is told to the others as a player's is: they drop its ghost (section 4)
            self.broadcast(&ToClient::Left { player: p.id }, None);
        }
    }
}

/// Who makes a block edit, as the block step needs them: the log keeps `name` and `account`; the
/// broadcast names `player` and the player's own number for the edit, `request`.
pub(super) struct Editor {
    pub name: String,
    pub account: Option<u64>,
    pub player: u32,
    pub request: u32,
}

/// What a block edit leaves for the caller once the player is no longer borrowed: the block that
/// was there, a block that held something (`drop_unsupported`), and a fire block placed
/// (`ignite_around`).
pub(super) struct BlockEffects {
    pub old: u16,
    pub broke: Option<(String, Option<u64>, [i32; 3])>,
    pub lit_by: Option<([i32; 3], Option<u64>)>,
}

/// The chunk heights a world's bounds cover (lo inclusive, hi exclusive, in blocks).
fn chunk_y(bounds: Bounds) -> std::ops::RangeInclusive<i32> {
    let c = vox_core::world::CHUNK;
    bounds.lo[1].div_euclid(c)..=(bounds.hi[1] - 1).div_euclid(c)
}

#[cfg(test)]
mod far_measure {
    use super::*;

    /// Two worlds on one planet share the host's far-tile cache: a generated tile is built once, and the
    /// second world is handed the same encodings. With no key (an edit lies under the tile) it is built
    /// again and nothing is stored.
    #[test]
    fn two_worlds_sharing_a_far_cache_build_a_generated_tile_once() {
        let planet = std::sync::Arc::new(vox_core::planet::Planet::new(7, [4, 3], vox_core::planet::Params::default()).unwrap());
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
        let palette = vox_core::palette_names(&text).unwrap();
        let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
        let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
        let (at, key): ([i32; 2], TileKey) = ([0, 1], [0, 0, 0]);
        let scratch = column_scratch(&planet, at, &[key], bounds);
        let job = |cache: Vec<Option<(far::FarCache, far::CacheKey)>>| FarJob {
            column: [key[0], key[2]],
            keys: vec![key],
            planet: planet.clone(),
            at,
            scratch,
            own: Vec::new(),
            places: Vec::new(),
            palette: palette.clone(),
            classes: classes.clone(),
            chunk_y: chunk_y(bounds),
            cache,
        };
        let run = |j: FarJob| {
            let mut out = Vec::new();
            build_far_column(j, |k, m| {
                assert_eq!(k, key);
                out = m.depths;
            });
            out
        };
        let built = || FAR_TILES_BUILT.with(std::cell::Cell::get);
        let shared = far::FarCache::host();
        let id = far::identity(&planet, bounds, &[], &palette, &classes);
        let keyed = || vec![far::CacheKey::new(planet.seed, planet.size, id, at, key, []).map(|ck| (shared.clone(), ck))];
        FAR_TILES_BUILT.with(|n| n.set(0));
        let first = run(job(keyed()));
        let second = run(job(keyed()));
        assert_eq!(built(), 1, "the second world is served from the cache");
        assert_eq!(first, second, "the same encodings");
        assert!(far::CacheKey::new(planet.seed, planet.size, id, at, key, [ChunkKey([0, 0, 0])]).is_none(), "an edit under the tile: no key");
        run(job(vec![None]));
        assert_eq!(built(), 2, "without a key the tile is built, not served");
    }

    /// A far tile is keyed by its planet tile, not its own key: two worlds one planet tile apart make other
    /// ground (so other encodings), and a tile that is the same planet tile in another world's frame makes
    /// the same ground (the planet wraps east to west, `Planet::u_of`), so it shares the entry.
    #[test]
    fn a_far_tile_is_made_from_its_planet_tile() {
        let planet = std::sync::Arc::new(vox_core::planet::Planet::new(7, [4, 3], vox_core::planet::Params::default()).unwrap());
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
        let palette = vox_core::palette_names(&text).unwrap();
        let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
        let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
        let id = far::identity(&planet, bounds, &[], &palette, &classes);
        // the encodings of far tile `key` of a world on tile `at`, built with no cache
        let made = |at: [i32; 2], key: TileKey| {
            let job = FarJob {
                column: [key[0], key[2]],
                keys: vec![key],
                planet: planet.clone(),
                at,
                scratch: column_scratch(&planet, at, &[key], bounds),
                own: Vec::new(),
                places: Vec::new(),
                palette: palette.clone(),
                classes: classes.clone(),
                chunk_y: chunk_y(bounds),
                cache: vec![None],
            };
            let mut out = Vec::new();
            build_far_column(job, |_, m| out = m.depths);
            out
        };
        let key = |at: [i32; 2], tile: TileKey| far::CacheKey::new(planet.seed, planet.size, id, at, tile, []).unwrap();
        // tile [0,0,0] of a world on tile [0,1] is planet tile (0, 1); on [1,1] it is (1, 1)
        assert_ne!(key([0, 1], [0, 0, 0]), key([1, 1], [0, 0, 0]), "the same local key, another planet tile");
        assert_ne!(made([0, 1], [0, 0, 0]), made([1, 1], [0, 0, 0]), "the same local key, other ground");
        // tile [-1,0,0] of a world on [1,1] is planet tile (0, 1), the same as tile [0,0,0] of one on [0,1]
        assert_eq!(key([0, 1], [0, 0, 0]), key([1, 1], [-1, 0, 0]), "the same planet tile, from another frame");
        assert_eq!(made([0, 1], [0, 0, 0]), made([1, 1], [-1, 0, 0]), "the same planet tile, the same encodings");
    }

    /// A measurement, not a check: the far tiles of one planet column (seed 7, a 200 x 200 map, tile
    /// [39, 154], where the yard stands), for the tile's neighbours to the west, east, north and south.
    /// The yard's own column is `[0, 0]`. It prints each tile's encoded bytes at each depth 1 to 9
    /// (what a remote tile is held as, `far::encode_tile`), the total, and the time. A
    /// column's first time includes its fill, and no places are laid (the yard's level is not read
    /// here). Run in release:
    /// `cargo test -p vox-server --release measure_planet_column -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement: cargo test -p vox-server --release measure_planet_column -- --ignored --nocapture"]
    fn measure_planet_column() {
        let planet = std::sync::Arc::new(
            vox_core::planet::Planet::new(7, [200, 200], vox_core::planet::Params::default()).unwrap(),
        );
        let at = [39, 154];
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
        let palette = vox_core::palette_names(&text).unwrap();
        let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
        // an assumed world height: from below the ocean floor to above the planet's top
        let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
        for kz in [-1, 0, 1] {
            for kx in [-1, 0, 1, 2] {
                let keys: Vec<TileKey> = (-1..=2)
                    .map(|ky| [kx, ky, kz])
                    .filter(|k| !far_tile_is_empty(&planet, at, bounds, *k))
                    .collect();
                if keys.is_empty() {
                    eprintln!("column {kx},{kz}: every tile empty");
                    continue;
                }
                let job = FarJob {
                    column: [kx, kz],
                    keys: keys.clone(),
                    planet: planet.clone(),
                    at,
                    scratch: column_scratch(&planet, at, &keys, bounds),
                    own: Vec::new(),
                    places: Vec::new(),
                    palette: palette.clone(),
                    classes: classes.clone(),
                    chunk_y: chunk_y(bounds),
                    cache: vec![None; keys.len()],
                };
                let started = Instant::now();
                let mut last = started;
                build_far_column(job, |key, made| {
                    let now = Instant::now();
                    let sizes: Vec<usize> = made.depths.iter().map(Vec::len).collect();
                    eprintln!(
                        "far tile {key:?}: bytes at depth 1..=9 {sizes:?}, {} in all, in {:?}",
                        made.total_bytes(),
                        now - last
                    );
                    last = now;
                });
                eprintln!("column {kx},{kz}: {} tiles in {:?}", keys.len(), started.elapsed());
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// A test's sky for the planet tiles it opens (see `planet_sky`).
    static TEST_SKY: std::cell::RefCell<Option<std::sync::Arc<dyn vox_core::planet::PlanetWeather>>> = const { std::cell::RefCell::new(None) };
}

/// The seconds `weather_from` settles the air for: `VOX_WEATHER_PRESTEP`, 120 when unset or not
/// a number, held to 0 to 3600 (an hour). The step runs once, when the world starts, so the
/// cap keeps a typo from holding up the first connection (`vox-host` starts worlds lazily).
fn prestep_secs() -> f32 {
    parse_prestep(std::env::var("VOX_WEATHER_PRESTEP").ok().as_deref())
}

/// [`prestep_secs`]'s reading of the variable's text (`None` when unset).
fn parse_prestep(text: Option<&str>) -> f32 {
    text.and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(120.0, |v| v.clamp(0.0, 3600.0))
}


// The world thread's tests, a file each, beside this module (vox-21n.18).
#[cfg(test)]
mod tests;
