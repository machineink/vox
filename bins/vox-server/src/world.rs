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

/// One line of the audit log (witness.md section 6): `witness <name> (account <n|guest>): <what>`.
/// It goes to stderr beside the join and leave lines; under test it is also kept for the tests.
fn audit(name: &str, account: Option<u64>, what: &str) {
    let who = account.map_or_else(|| "guest".to_string(), |a| a.to_string());
    let line = format!("witness {name} (account {who}): {what}");
    eprintln!("{line}");
    keep_audit(line);
}

#[cfg(test)]
thread_local! {
    /// The audit lines written on this thread (each test runs on its own), taken by `audit_lines`.
    static AUDIT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps an audit line for the tests; nothing is kept outside them.
#[cfg(test)]
fn keep_audit(line: String) {
    AUDIT.with(|a| a.borrow_mut().push(line));
}

#[cfg(not(test))]
fn keep_audit(_line: String) {}

/// The audit lines written on this thread since the last call, emptied.
#[cfg(test)]
fn audit_lines() -> Vec<String> {
    AUDIT.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

/// A place in blocks, as the audit lines write it.
fn at_text(at: [f32; 3]) -> String {
    format!("[{:.2}, {:.2}, {:.2}] blocks", at[0], at[1], at[2])
}

/// Text from the wire as an audit line takes it: control characters are stripped (a newline would
/// start a forged line), and it stops at 64 characters with `...` so one line stays one line.
fn audit_text(s: &str) -> String {
    const CAP: usize = 64;
    let clean: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
    let mut out: String = clean.iter().take(CAP).collect();
    if clean.len() > CAP {
        out.push_str("...");
    }
    out
}

/// Writes the count of paced lines held back, if there are any, and clears it. Called before the
/// next paced line and before a witness's leave line, so a count is never lost.
fn audit_flush(p: &mut Player) {
    let (last, more) = p.audit.unwrap_or((f64::NEG_INFINITY, 0));
    if more > 0 {
        audit(&p.name, p.account, &format!("({more} more)"));
        p.audit = Some((last, 0));
    }
}

/// A witness's teleport or crossing line, at most one a second (witness.md section 6): a line that
/// comes within a second of the last one is counted, and the count is written before the next line.
fn audit_paced(p: &mut Player, now: f64, what: &str) {
    let (last, more) = p.audit.unwrap_or((f64::NEG_INFINITY, 0));
    if now - last < 1.0 {
        p.audit = Some((last, more + 1));
        return;
    }
    audit_flush(p);
    audit(&p.name, p.account, what);
    p.audit = Some((now, 0));
}

/// Seconds until something `dist` blocks away is reached, closing on it at `closing` blocks a
/// second; None while not closing on it at all.
fn seconds_to(dist: f32, closing: f32) -> Option<f32> {
    (closing > 0.0).then(|| dist.max(0.0) / closing)
}

/// The closing speed a player on foot makes on a doorway or an edge: their speed towards it, and at
/// least a walk once they are moving towards it at all; 0 while standing still.
fn on_foot(closing: f32) -> f32 {
    if closing > STILL_BELOW { closing.max(WALK_SPEED) } else { 0.0 }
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

fn moved_by(p: [f32; 3], at: [i32; 3]) -> [f32; 3] {
    [p[0] + at[0] as f32, p[1] + at[1] as f32, p[2] + at[2] as f32]
}

/// The chunks at a planet tile's edge that a neighbour may send (its margin, ADR 0008 decision 7):
/// the four at each edge, 32 m, of the tile's own keys (which run -16..15 both ways). East is x
/// 12..15 and west -16..-13; south z 12..15 and north -16..-13. As (is x, lo, hi) for the margin facing
/// `d` (a step to a neighbour, as `EDGES`).
fn margin_span(d: [i32; 2]) -> (bool, i32, i32) {
    match d {
        [1, 0] => (true, 12, 15),
        [-1, 0] => (true, -16, -13),
        [0, 1] => (false, 12, 15),
        _ => (false, -16, -13),
    }
}

/// Whether the point `p` (x and z, in a tile's own keys) lies in the margin facing `d`.
fn in_margin(d: [i32; 2], p: [i64; 2]) -> bool {
    let (is_x, lo, hi) = margin_span(d);
    let v = if is_x { p[0] } else { p[1] };
    (i64::from(lo)..=i64::from(hi)).contains(&v)
}

/// Whether chunk `k` lies in a rectangle a neighbour asked for (`wants::holds` on its x and z).
fn in_want(rect: [[i32; 2]; 2], k: ChunkKey) -> bool {
    wants::holds(rect, [k.0[0], k.0[2]])
}

/// Whether the point `p` (x and z, in a tile's own keys) lies in `rect` (`[[x_lo, x_hi], [z_lo, z_hi]]`,
/// both ends inclusive). Not `wants::holds`: `border_in` works in keys that may sit a planet's width
/// off the tile (`wrap`), which an `i32` key cannot carry.
fn in_rect(rect: [[i32; 2]; 2], p: [i64; 2]) -> bool {
    (0..2).all(|ax| (i64::from(rect[ax][0])..=i64::from(rect[ax][1])).contains(&p[ax]))
}

/// The directions whose margins chunk `k` lies in (a corner chunk lies in two; none for a chunk
/// inside the tile).
fn margin_dirs(k: ChunkKey) -> Vec<[i32; 2]> {
    vox_core::terrain::EDGES
        .iter()
        .map(|(_, d)| *d)
        .filter(|d| {
            let (is_x, lo, hi) = margin_span(*d);
            let v = if is_x { k.0[0] } else { k.0[2] };
            (lo..=hi).contains(&v)
        })
        .collect()
}

/// Chunk `k` of the tile at `at`, in map chunk coordinates: the tile's origin in chunks plus its own
/// key. Borders are sent and received in these (`neighbour::Border`).
fn map_key(at: [i32; 2], k: ChunkKey) -> [i32; 3] {
    let c = vox_core::world::CHUNK;
    [at[0].saturating_mul(c).saturating_add(k.0[0]), k.0[1], at[1].saturating_mul(c).saturating_add(k.0[2])]
}

/// `v` taken to its nearest copy on a planet that wraps east to west every `span` blocks (in
/// `(-span/2, span/2]`), so a key across the wrap is next to the tile it belongs to.
fn wrap(v: i64, span: i64) -> i64 {
    let m = v.rem_euclid(span);
    if m > span / 2 { m - span } else { m }
}

/// The chunks in `lo..=hi` on x (or z) of a neighbour's database, read-only, as border chunks in
/// map keys (its origin `at`), and then the chunks in `rect` (the neighbour's own keys, both ends
/// inclusive: what this tile asked it for, `want_step`), read the same way as `want_in` reads them.
/// A chunk in both is sent twice, and `border_in` takes it once. None when there is no file (a tile
/// never made, or on another host).
fn read_margin(path: &std::path::Path, at: [i32; 2], is_x: bool, lo: i32, hi: i32, rect: Option<[[i32; 2]; 2]>) -> Result<Option<Vec<vox_core::neighbour::BorderChunk>>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let e = |e: rusqlite::Error| e.to_string();
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
    // a writer in its commit holds the file for a moment; wait that out rather than fail the read
    // ("database is locked"). Two seconds at most, once a minute per neighbour, on the world thread
    db.busy_timeout(std::time::Duration::from_secs(2)).map_err(e)?;
    // the two statements differ only in the column, which is a constant here, never input
    let sql = if is_x {
        "SELECT x, y, z, version, data FROM chunks WHERE x BETWEEN ?1 AND ?2"
    } else {
        "SELECT x, y, z, version, data FROM chunks WHERE z BETWEEN ?1 AND ?2"
    };
    let mut out = border_rows(&db, at, sql, params![lo, hi])?;
    // the rectangle is what this tile itself asked for (`asked`, from its own views), so the read is
    // bounded by that, not by anything the neighbour sends; `border_in` applies the caps after it
    if let Some(r) = rect {
        let sql = "SELECT x, y, z, version, data FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4";
        out.extend(border_rows(&db, at, sql, params![r[0][0], r[0][1], r[1][0], r[1][1]])?);
    }
    Ok(Some(out))
}

/// The rows of `sql` (`x, y, z, version, data` of the `chunks` table) as border chunks in map keys
/// (`at` is the tile's origin). The statement is a constant; its parameters are `p`.
fn border_rows(db: &rusqlite::Connection, at: [i32; 2], sql: &str, p: impl rusqlite::Params) -> Result<Vec<vox_core::neighbour::BorderChunk>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut q = db.prepare(sql).map_err(e)?;
    let rows = q
        .query_map(p, |r| Ok((r.get::<_, i32>(0)?, r.get::<_, i32>(1)?, r.get::<_, i32>(2)?, r.get::<_, u32>(3)?, r.get::<_, Vec<u8>>(4)?)))
        .map_err(e)?;
    let mut out = Vec::new();
    for row in rows {
        let (x, y, z, version, data) = row.map_err(e)?;
        let key = map_key(at, ChunkKey([x, y, z]));
        out.push(vox_core::neighbour::BorderChunk { key, version, data });
    }
    Ok(out)
}

/// Chunk `key` of a planet's tile, past the tile's own bounds: the ground the neighbouring tile makes
/// there (`Planet::chunk` takes keys past the tile and wraps east to west), with the places on that
/// neighbour laid over it, as the neighbour's own chunk has them. None where the chunk is empty, or
/// where the map has no tile (past its north or south edge).
fn borrowed_chunk(cfg: &Config, neighbour_chunks: &HashMap<ChunkKey, Chunk>, key: ChunkKey) -> Option<Chunk> {
    use vox_core::{terrain::TILE, world::CHUNK};
    // a neighbour's edit (over a link or read from its database) is the ground there, even when it
    // is air (an empty chunk), so a chunk made again after a trim keeps it
    if let Some(c) = neighbour_chunks.get(&key) {
        return Some(c.clone());
    }
    let t = cfg.tile.as_ref()?;
    let planet = t.planet.as_ref()?;
    // a tile's own bounds are -512..512 blocks round its centre, so a chunk falls in the tile its
    // block's offset in whole tiles from this one takes it to
    let tile_offset = |k: i32| (i64::from(k) * i64::from(CHUNK) + i64::from(TILE) / 2).div_euclid(i64::from(TILE));
    let (dx, dz) = (tile_offset(key.0[0]), tile_offset(key.0[2]));
    let [w, h] = planet.size.map(i64::from);
    let ny = i64::from(t.at[1]) + dz;
    if !(0..h).contains(&ny) {
        return None;
    }
    let neighbour = [(i64::from(t.at[0]) + dx).rem_euclid(w) as i32, ny as i32];
    let mut chunk = planet.chunk(t.at, key, &cfg.palette);
    // a place reaches this chunk when its footprint and blend margin do, in this tile's blocks; the
    // neighbour's origin is `dx` and `dz` tiles from this one's. An overlay decodes the level's zones,
    // so a place that can't reach the chunk is left out
    let reaches = |s: &vox_core::planet::PlaceShape| {
        let ox = i64::from(s.at[0]) + dx * i64::from(TILE);
        let oz = i64::from(s.at[2]) + dz * i64::from(TILE);
        let m = i64::from(s.blend);
        let (x0, x1) = (ox + i64::from(s.lo[0]) - m, ox + i64::from(s.hi[0]) + m);
        let (z0, z1) = (oz + i64::from(s.lo[1]) - m, oz + i64::from(s.hi[1]) + m);
        let size = i64::from(CHUNK);
        let (cx, cz) = (i64::from(key.0[0]) * size, i64::from(key.0[2]) * size);
        cx < x1 && cx + size > x0 && cz < z1 && cz + size > z0
    };
    let here: Vec<_> = cfg.places.iter().filter(|(s, _)| s.tile == neighbour && reaches(s)).collect();
    if !here.is_empty() {
        // a scratch world of just this chunk: an overlay writes only the cells inside its bounds
        let lo = key.0.map(|v| v.saturating_mul(CHUNK));
        let hi = key.0.map(|v| v.saturating_add(1).saturating_mul(CHUNK));
        let mut w = World::new(Bounds { lo, hi }, cfg.palette.len() as u16);
        w.put_chunk(key, chunk);
        for (shape, level) in here {
            // the neighbour's origin is `dx` (`dz`) tiles from this tile's, in blocks
            let x = i64::from(shape.at[0]) + dx * i64::from(TILE);
            let z = i64::from(shape.at[2]) + dz * i64::from(TILE);
            let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) else { continue };
            if let Err(err) = level.overlay(&mut w, &cfg.palette, [x, shape.at[1], z]) {
                eprintln!("place {}: {err}", shape.name);
            }
        }
        chunk = w.chunk(key)?.clone();
    }
    (!chunk.is_empty()).then_some(chunk)
}

/// What a far tile column's build needs, cloned from the world before its thread starts
/// (`start_far_build`). One job makes every tile it is given, all in one (x, z) column, so the
/// planet is filled once for the column and not once per tile.
struct FarJob {
    /// the tiles to make, none empty, in the order they are handed back
    keys: Vec<TileKey>,
    /// the (x, z) of every tile in `keys`
    column: [i32; 2],
    /// the planet the tiles are made from, and the planet tile they are seen from (`at`), whose
    /// frame the far tiles' boxes are in
    planet: std::sync::Arc<vox_core::planet::Planet>,
    at: [i32; 2],
    /// the box the scratch world covers (`column_scratch`)
    scratch: Bounds,
    /// the world's own chunks in `scratch` inside its bounds (an absent one is air)
    own: Vec<(ChunkKey, Chunk)>,
    places: Vec<(vox_core::planet::PlaceShape, std::sync::Arc<vox_format::level::Level>)>,
    palette: Vec<String>,
    classes: vox_core::octree::Classes,
    chunk_y: std::ops::RangeInclusive<i32>,
    /// the host's far-tile cache and each tile's key in it, aligned with `keys`: None where the tile may
    /// not be cached (no cache, or an edit lies under it, see `far::CacheKey::new`)
    cache: Vec<Option<(far::FarCache, far::CacheKey)>>,
}

#[cfg(test)]
thread_local! {
    /// Tiles `build_far_column` built on this thread, not served from the cache. The cache tests count
    /// them; a column's build runs on the calling thread, so each test sees only its own.
    static FAR_TILES_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The map's rows in a planet tile's frame, as z from `north` up to `south` (exclusive). The map does
/// not wrap north and south (`planet::v_of` clamps them to its edge rows), so no far tile past them
/// is ground: the scratch box is cut to these rows.
fn planet_rows(size: [i32; 2], at: [i32; 2]) -> (i32, i32) {
    let tile = vox_core::terrain::TILE;
    (-tile / 2 - at[1] * tile, size[1] * tile - tile / 2 - at[1] * tile)
}

/// The highest block the planet's ground or water can reach, in its own frame. The ground's clamp
/// (`planet::ground`) is the usual top, but a place is laid at its own floor whatever the clamp, so
/// the top of a place counts too.
fn planet_top(planet: &vox_core::planet::Planet) -> i64 {
    let p = &planet.params;
    let clamp = i64::from(vox_core::terrain::SEA) + (i64::from(p.mountain_m) + i64::from(p.continent_m)) * 4 + 64;
    planet.places().iter().map(|s| i64::from(s.at[1]) + i64::from(s.floor)).fold(clamp, i64::max)
}

/// Whether far tile `key` is empty for sure, so it is inserted without being built: it lies wholly
/// above the planet's highest ground (`planet_top`), wholly below the world's floor or above its top,
/// or no row of the map reaches its z.
fn far_tile_is_empty(planet: &vox_core::planet::Planet, at: [i32; 2], bounds: Bounds, key: TileKey) -> bool {
    let lo = vox_core::octree::tile_origin(key).map(i64::from);
    let hi = lo.map(|v| v + i64::from(vox_core::octree::TILE_BLOCKS));
    let (north, south) = planet_rows(planet.size, at);
    let above_ground = lo[1] > planet_top(planet);
    let outside_y = hi[1] <= i64::from(bounds.lo[1]) || lo[1] >= i64::from(bounds.hi[1]);
    let no_rows = hi[2] <= i64::from(north) || lo[2] >= i64::from(south);
    above_ground || outside_y || no_rows
}

/// The box of a column's scratch world: the column's x and z (of its first key), cut to the map's
/// rows, and the y of its tiles together, cut to the world's height.
fn column_scratch(planet: &vox_core::planet::Planet, at: [i32; 2], keys: &[TileKey], bounds: Bounds) -> Bounds {
    use vox_core::octree::{TILE_BLOCKS, tile_origin};
    let origin = tile_origin(keys[0]);
    let (north, south) = planet_rows(planet.size, at);
    let y_lo = keys.iter().map(|k| tile_origin(*k)[1]).min().unwrap_or(bounds.lo[1]);
    let y_hi = keys.iter().map(|k| tile_origin(*k)[1].saturating_add(TILE_BLOCKS)).max().unwrap_or(bounds.hi[1]);
    Bounds {
        lo: [origin[0], y_lo.max(bounds.lo[1]), origin[2].max(north)],
        hi: [
            origin[0].saturating_add(TILE_BLOCKS),
            y_hi.min(bounds.hi[1]),
            origin[2].saturating_add(TILE_BLOCKS).min(south),
        ],
    }
}

/// Makes the far tiles of `job`, one after another, each handed to `done` as it is made. The ground
/// is made once over the scratch box: the planet's ground (the planet wraps east to west, so any x is
/// ground), the places that reach the box laid over it as their own tile has them, then the world's
/// own chunks. The same as `Tile::build` over a world filled that way, which the edge test checks.
/// Each tile is handed over as its encodings (`far::encode_tile`): its tree is dropped here, since a
/// tile past the world's bounds is held without one.
fn build_far_column(job: FarJob, mut done: impl FnMut(TileKey, far::Encodings)) {
    use vox_core::terrain::TILE;
    // a tile the host's cache holds is handed over as it is, so the planet is filled only for the rest
    let mut todo = Vec::new();
    for (i, &key) in job.keys.iter().enumerate() {
        match job.cache.get(i).and_then(Option::as_ref) {
            Some((cache, ck)) => match cache.get(ck) {
                Some(made) => done(key, (*made).clone()),
                None => todo.push(i),
            },
            None => todo.push(i),
        }
    }
    if todo.is_empty() {
        return;
    }
    let mut scratch = World::new(job.scratch, job.palette.len() as u16);
    // far tiles skip the deep caves (`Detail::Far`): no far tile shows them
    job.planet.fill_with(&mut scratch, job.at, &job.palette, vox_core::planet::Detail::Far);
    // a far tile's box is 1024 blocks in the tile's own frame, which the planet's tiles (1024 wide,
    // 512 blocks off, see `borrowed_chunk`) reach at offsets kx and kx + 1, and likewise in z
    let [w, h] = job.planet.size;
    let [kx, kz] = job.column;
    for dz in [kz, kz + 1] {
        for dx in [kx, kx + 1] {
            let neighbour = [(job.at[0] + dx).rem_euclid(w), job.at[1] + dz];
            if !(0..h).contains(&neighbour[1]) {
                continue;
            }
            for (shape, level) in job.places.iter().filter(|(s, _)| s.tile == neighbour) {
                let at = [shape.at[0] + dx * TILE, shape.at[1], shape.at[2] + dz * TILE];
                if let Err(err) = level.overlay(&mut scratch, &job.palette, at) {
                    eprintln!("place {}: {err}", shape.name);
                }
            }
        }
    }
    for (k, c) in job.own {
        scratch.put_chunk(k, c);
    }
    for i in todo {
        let key = job.keys[i];
        let tile = vox_core::octree::Tile::build(key, |k| scratch.chunk(k), job.chunk_y.clone(), &job.classes);
        let made = far::encode_tile(&tile);
        #[cfg(test)]
        FAR_TILES_BUILT.with(|n| n.set(n.get() + 1));
        if let Some((cache, ck)) = job.cache.get(i).and_then(Option::as_ref) {
            cache.put(ck.clone(), made.clone());
        }
        done(key, made);
    }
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

/// The solver's view of a world: each block, its wetness and its charge, as the states hold them.
struct CircuitView<'a> {
    world: &'a vox_core::world::World,
}

impl circuit::Grid for CircuitView<'_> {
    fn block(&self, c: [i32; 3]) -> u16 {
        self.world.get(c)
    }
    fn wet(&self, c: [i32; 3]) -> u16 {
        self.world.state(c, Kind::Wet)
    }
    fn charged(&self, c: [i32; 3]) -> u16 {
        self.world.state(c, Kind::Charged)
    }
}

/// What one scan of the world finds for the circuit tick (`circuit_parts`), every list in cell order.
struct CircuitScan {
    sources: Vec<[i32; 3]>,
    sinks: Vec<[i32; 3]>,
    /// plate cells: (cell, whether it is pressed, the id of its other state)
    plates: Vec<([i32; 3], bool, u16)>,
    /// pressed button cells: (cell, the id of its released state)
    buttons: Vec<([i32; 3], u16)>,
    sensors: Vec<[i32; 3]>,
}

/// The circuits file a world reads when it has none: no parts.
const NO_CIRCUITS: &str = r#"{"version": 1, "conducts_tag": "conducts", "parts": []}"#;

/// The circuit's rules for a world, and the palette ids the tick scans for (every part but
/// conductors, which nothing lists). `merged` is the base file with the signed packs' parts in
/// (`signed_packs::merged_circuits`), or None for `cfg.circuits_json` alone. A base file that does
/// not read is logged and the world runs with no parts, so a bad file cannot stop it. Parts from
/// packs that do not check refuse the open, since the pack's own parts would be lost silently.
/// `data/blocks.json` names no conducting blocks, so none is passed.
fn circuit_rules_for(cfg: &Config, merged: Option<&str>) -> Result<(circuit::Rules, Vec<u16>), String> {
    let rules = match merged {
        Some(text) => circuit::Rules::from_json(text, &cfg.palette, &[])
            .map_err(|why| format!("{}: circuits: the packs' parts do not check: {why}", cfg.name))?,
        None => {
            let text = cfg.circuits_json.as_deref().unwrap_or(NO_CIRCUITS);
            circuit::Rules::from_json(text, &cfg.palette, &[]).unwrap_or_else(|why| {
                eprintln!("{}: circuits: {why}; the world runs with no circuit parts", cfg.name);
                circuit::Rules::from_json(NO_CIRCUITS, &[], &[]).expect("the empty circuits file reads")
            })
        }
    };
    let scan = (1..=cfg.palette.len())
        .filter_map(|i| u16::try_from(i).ok())
        .filter(|&id| rules.part(id).is_some_and(|p| !matches!(p.kind, circuit::PartKind::Conductor)))
        .collect();
    Ok((rules, scan))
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

/// The body of a directory `Make` call for a new portal: where, which way, how big, and where it
/// leads (a world by id, or a pair's key). Other destinations never reach here: the rules refuse
/// them for a builder first.
fn make_body(p: &Portal) -> serde_json::Value {
    let mut body = serde_json::json!({ "at": p.at, "axis": axis_name(p.axis), "size": p.size, "yaw": p.yaw });
    match &p.to {
        Dest::World { world } => body["to"] = serde_json::json!(world),
        Dest::Pair { key } => body["pair"] = serde_json::json!(key),
        _ => {}
    }
    body
}

/// The directory call a keyed portal's edit needs, after the rules have passed it: `Update`
/// when its place, axis, size or yaw changed (and `moved` is not yet done), else `Link` when its
/// destination changed, else None. `current` is the world the portal leads to now (its rules
/// row's `to`). A pair is `Link` to its other end. A world is the portal's own world: from a
/// pair it is `Link` with no pair, and otherwise no call. Any other world is `Unavailable` (make
/// a new portal for it).
fn keyed_call(old: &Portal, new: &Portal, moved: bool, current: Option<&str>) -> Result<Option<(PortalCall, serde_json::Value)>, EntityWhy> {
    let key = old.key.unwrap_or_default();
    let changed = old.at != new.at || old.axis != new.axis || old.size != new.size || old.yaw != new.yaw;
    if changed && !moved {
        let body = serde_json::json!({ "key": key, "at": new.at, "axis": axis_name(new.axis), "size": new.size, "yaw": new.yaw });
        return Ok(Some((PortalCall::Update, body)));
    }
    if old.to == new.to {
        return Ok(None);
    }
    let was_paired = matches!(old.to, Dest::Pair { .. });
    match &new.to {
        Dest::Pair { key: other } => Ok(Some((PortalCall::Link, serde_json::json!({ "key": key, "pair": other })))),
        Dest::World { world } if current == Some(world.as_str()) => {
            if was_paired { Ok(Some((PortalCall::Link, serde_json::json!({ "key": key, "pair": null })))) } else { Ok(None) }
        }
        _ => Err(EntityWhy::Unavailable),
    }
}

/// The account a guest's edits are judged as on a local `--editors-all` world (no directory).
/// A directory's accounts are small numbers counted up from one, so `u64::MAX - conn` never
/// matches a real one; the world only uses it to judge the edit and never sends it anywhere.
fn guest_account(conn: u64) -> u64 {
    u64::MAX - conn
}

/// A new prop is owned by the account placing it (`judged`), whatever owner the client named.
/// An edit of an existing prop keeps the owner that prop has (`kept`), so nobody hands a prop
/// over or takes one; `vox_core::edit` still checks the owner is unchanged.
fn stamp_prop_owner(mut edit: Edit, judged: Option<u64>, kept: Option<Option<u64>>) -> Edit {
    match (&mut edit, judged, kept) {
        (Edit::Put { entity: None, component: Component::Prop(p), .. }, Some(account), _) => p.owner = Some(account),
        (Edit::Put { entity: Some(_), component: Component::Prop(p), .. }, _, Some(owner)) => p.owner = owner,
        _ => {}
    }
    edit
}

/// A trigger's owner is the editor who last changed it, whatever owner the client named. This is
/// the owner rule `vox_core::edit::check_put` enforces (scripting.md, decision 8): a pause, or a
/// Put that changes nothing, keeps the owner the trigger has; any other change makes `judged` the
/// owner. It runs before the judge, so the owner that is checked is the one stored.
fn stamp_trigger_owner(mut edit: Edit, judged: Option<u64>, old: Option<&Component>) -> Edit {
    if let Edit::Put { component: Component::Trigger(t), .. } = &mut edit {
        // compare without the client's owner: it is replaced below
        let mut probe = t.clone();
        t.owner = match old {
            Some(Component::Trigger(o)) => {
                probe.owner = o.owner;
                let pausing = o.enabled && !probe.enabled && probe == vox_core::trigger::Trigger { enabled: false, ..o.clone() };
                if probe == *o || pausing { o.owner } else { judged }
            }
            _ => judged,
        };
    }
    edit
}

/// The name the directory's wire form gives an axis.
fn axis_name(a: Axis) -> &'static str {
    match a {
        Axis::X => "x",
        Axis::Z => "z",
    }
}

/// What a refused directory call says to the player: not enough Authority (the directory's 402)
/// is `CantAfford`, a portal not theirs or gone (403, 404) is `NotYours`, a request whose portal
/// was refunded (409, for a repeat of a `Make`) is `Changed`: the directory will not make it again,
/// so the player must not retry it. Anything else is `Unavailable`.
fn portal_refusal(call: PortalCall, status: u16) -> EntityWhy {
    match status {
        402 if call == PortalCall::Make => EntityWhy::CantAfford,
        409 if call == PortalCall::Make => EntityWhy::Changed,
        403 | 404 => EntityWhy::NotYours,
        _ => EntityWhy::Unavailable,
    }
}

/// The directory's request id for a portal this world asks it to make: 32 hex characters
/// from the world's name, the account, the edit id and the request's body (the canonical JSON of
/// the `Make`, whose object keys serde_json sorts). Hashed because the directory accepts at most
/// 64 characters of `[A-Za-z0-9._:-]` and a world's name can be long or hold other characters;
/// two 64-bit FNV-1a hashes with different offsets make a collision between two requests
/// practically impossible (and the directory also checks the world and account of a repeat).
/// The body is in it because the directory answers a repeat with the first portal, whatever the
/// repeat asks: the same id with another place is another purchase, so it needs its own id. The
/// connection is not in it: a retry after a reconnect resends the same body, so it is the same
/// request.
fn idem_key(world: &str, account: u64, id: u32, body: &serde_json::Value) -> String {
    let text = format!("{world}\u{0}{account}\u{0}{id}\u{0}{body}");
    let fnv = |offset: u64| text.bytes().fold(offset, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:016x}{:016x}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x6c62_272e_07bb_0142))
}

pub(super) fn within_reach(at: Option<[f32; 3]>, cell: [i32; 3]) -> bool {
    let Some(at) = at else { return false };
    let eye = [at[0], at[1] + EYES, at[2]];
    let d2: f32 = (0..3).map(|i| (cell[i] as f32 + 0.5 - eye[i]).powi(2)).sum();
    d2 <= REACH * REACH
}

/// The most blocks a report carries for one player, and the most a player's debt may be. The
/// directory pays for at most this many per report too (`EDITS_REPORTED_MOST` there), so the two
/// are kept equal on purpose. The debt cap keeps a long break spree to one report's worth of debt.
const EDITS_REPORTED_MOST: i64 = 4_800;

/// How far (in blocks) a player must go across, or up or down, between two reports to count as
/// having moved. A player standing still does not drift this far; a walk or a jump does.
const MOVED_ACROSS: f32 = 2.0;
const MOVED_UP: f32 = 1.0;

/// Accounts whose net the world keeps (a bound on memory). The account whose net became non-zero
/// longest ago is dropped first.
const NET_ACCOUNTS: usize = 4_096;

/// The blocks each signed-in account added net in this world: a block into air is +1, a block
/// broken to air is -1, and a replacement or no change is nothing. So placing and breaking the same
/// cell earns nothing, and a replacement is not a new block. Only non-zero values are stored. A
/// debt (negative) is kept until later placements pay it off, and it is kept across leaving and
/// rejoining: the account's, not the connection's.
#[derive(Default)]
pub(super) struct Net {
    by_account: HashMap<u64, i64>,
    /// the accounts stored, the one that became non-zero longest ago first
    order: VecDeque<u64>,
}

impl Net {
    fn get(&self, account: u64) -> i64 {
        self.by_account.get(&account).copied().unwrap_or(0)
    }

    /// Counts one accepted change to a block. Clamped to `EDITS_REPORTED_MOST` either way.
    pub(super) fn count(&mut self, account: u64, old: u16, block: u16) {
        let change = match (old, block) {
            (0, b) if b != 0 => 1,
            (o, 0) if o != 0 => -1,
            _ => 0,
        };
        if change != 0 {
            self.set(account, (self.get(account) + change).clamp(-EDITS_REPORTED_MOST, EDITS_REPORTED_MOST));
        }
    }

    /// Takes what a report owes an account: its positive net, which is then zero. A debt stays.
    pub(super) fn pay(&mut self, account: u64) -> i64 {
        let net = self.get(account);
        self.set(account, net.min(0));
        net.max(0)
    }

    fn set(&mut self, account: u64, value: i64) {
        if value == 0 {
            if self.by_account.remove(&account).is_some() {
                self.order.retain(|&a| a != account);
            }
            return;
        }
        if self.by_account.insert(account, value).is_none() {
            self.order.push_back(account);
            while self.order.len() > NET_ACCOUNTS {
                let Some(old) = self.order.pop_front() else { break };
                self.by_account.remove(&old);
            }
        }
    }
}

/// Did a player move between two reports? See `MOVED_ACROSS`.
fn moved(before: [f32; 3], now: [f32; 3]) -> bool {
    let across = ((now[0] - before[0]).powi(2) + (now[2] - before[2]).powi(2)).sqrt();
    across > MOVED_ACROSS || (now[1] - before[1]).abs() > MOVED_UP
}

/// The cell a position (feet, in blocks) stands in.
fn cell_of(at: [f32; 3]) -> [i32; 3] {
    [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
}

/// Objective and Settings are the world's own: at most one of each, and a change to one is taken
/// up by the running world (`refresh_from_entities`).
fn is_objective_or_settings(c: &Component) -> bool {
    matches!(c, Component::Objective(_) | Component::Settings(_))
}

/// The props standing in the plot that `cell` is in (0 when `cell` is in no plot). Counted from
/// the props' columns (`PropLibrary::count_in`), so a Put costs its plot, not every entity.
fn props_in_plot(plots: &[PlotArea], props: &props::PropLibrary, ents: &Entities, cell: [i32; 3]) -> usize {
    let Some(plot) = plots.iter().find(|p| p.holds(cell[0], cell[2])) else { return 0 };
    props.count_in(plot.x0..plot.x1, plot.z0..plot.z1, |id| match ents.map.get(&id) {
        Some((_, Component::Prop(q))) => Some(q),
        _ => None,
    })
}

/// The keyed portals (the directory's player portals) already in the plot a new component
/// stands in: the cap a builder's new portal is checked against.
fn plot_portals_at(plots: &[PlotArea], c: &Component, ents: &entities::Entities) -> usize {
    let Some(at) = entities::position(c) else { return 0 };
    let cell = cell_of(at);
    let Some(plot) = plots.iter().find(|p| p.holds(cell[0], cell[2])) else { return 0 };
    ents.map
        .values()
        .filter(|(_, c)| matches!(c, Component::Portal(Portal { key: Some(_), .. })))
        .filter(|(_, c)| entities::position(c).is_some_and(|p| plot.holds(cell_of(p)[0], cell_of(p)[2])))
        .count()
}

/// A joined player as voice routing sees them. `at` is NaN for someone who has not reported
/// a position yet: they can still hear a party, but not what is nearby.
pub(super) struct VoiceWho {
    pub(super) id: u32,
    pub(super) at: [f32; 3],
    pub(super) account: Option<u64>,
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

/// The ground a settings' `floor` gives, scaled by the block size (as it always was).
fn ground_of(set: &serde_json::Value, block_size: f32) -> f32 {
    set.get("floor").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * block_size
}

/// The sun a settings' sky and time give: the earth's by the hour, a steady half for any other sky.
fn sun_for(set: &serde_json::Value) -> f32 {
    match set.get("sky").and_then(|v| v.as_str()) {
        Some("earth") | None => sun_at(set.get("time").and_then(|v| v.as_f64()).unwrap_or(15.0) as f32),
        _ => 0.5,
    }
}

/// The weather a world runs with `climate`: none when its settings say "none" (no air to
/// simulate or send), else the weather with the sun the settings give, the air settled before
/// anyone arrives. The settling is `VOX_WEATHER_PRESTEP` seconds (default 120, at most 3600): a
/// test knob, so a shot can start with the weather already in its state (`tools/dev/state_shots.sh`).
/// A planet's tile takes the planet's air over its grid (`planet_forcing`); other worlds keep one climate.
/// `sky` is the config's shared sky, if the host set one (see `planet_sky`).
fn weather_from(
    climate: Climate,
    set: &serde_json::Value,
    seed: u32,
    tile: Option<&vox_core::terrain::Tile>,
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> Option<Weather> {
    let airless = set.get("weather").and_then(|v| v.as_str()) == Some("none");
    (!airless).then(|| {
        let mut weather = Weather::new(climate, seed);
        weather.sun = sun_for(set);
        // before the first step: the targets are set and the air starts at them, as a new weather does
        if let Some(forcing) = tile.and_then(|t| planet_forcing(t, weather.origin, sky)) {
            weather.set_forcing(Some(forcing));
        }
        // one step: Weather::step cuts it into pieces of 2 s itself (exact in time, unlike
        // a loop of odd-sized steps, which leaves the clock a rounding short of its total)
        weather.step(prestep_secs());
        // the forcing's zero was set before the prestep moved the weather's clock on: put it back, so
        // the sky is read at the planet's time now (t0 + time), not a prestep ahead of the wall clock
        if let (Some(planet), Some(f)) = (tile.and_then(|t| t.planet.as_ref()), weather.forcing.as_mut()) {
            let unix_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            f.t0 = vox_core::planet::planet_time(&planet.params, unix_s) - weather.time;
        }
        weather
    })
}

/// A planet tile's forcing for its weather (`vox_core::weather::Forcing`): the planet's sky over the
/// grid, whose corner is the tile's origin plus the grid's origin (`origin`, in metres; a block is
/// `BLOCK_M`), and the planet's time now. None for a world that is not a planet's tile.
fn planet_forcing(
    tile: &vox_core::terrain::Tile,
    origin: [f32; 2],
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> Option<vox_core::weather::Forcing> {
    let planet = tile.planet.as_ref()?;
    let unix_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let grid = |m: f32| (m / vox_core::BLOCK_M).round() as i32;
    Some(vox_core::weather::Forcing {
        sky: planet_sky(planet, sky),
        // saturating, as `terrain.rs` does: the tile's index comes from its world id, and the sum must not wrap
        corner: [
            tile.at[0].saturating_mul(vox_core::terrain::TILE).saturating_add(grid(origin[0])),
            tile.at[1].saturating_mul(vox_core::terrain::TILE).saturating_add(grid(origin[1])),
        ],
        t0: vox_core::planet::planet_time(&planet.params, unix_s),
        every: 10.0,
    })
}

/// A planet tile's catch-up after it was closed (`Weather::catch_up`): the snow and puddles the
/// planet's weather would have left between `saved_at` (unix seconds, the save's wall time) and
/// `now`. Nothing for a world that is not a planet's tile, one with no air, or one saved before
/// `saved_at` was kept.
fn catch_up_planet(weather: &mut Option<Weather>, tile: Option<&vox_core::terrain::Tile>, saved_at: Option<u64>, now: u64) {
    let (Some(w), Some(planet), Some(saved)) = (weather.as_mut(), tile.and_then(|t| t.planet.as_ref()), saved_at) else { return };
    let at = |unix: u64| vox_core::planet::planet_time(&planet.params, unix as f64);
    w.catch_up(at(saved), at(now));
}

/// The planet's sky over a tile: the host's shared sky when the config has one (so a planet's tiles
/// hold one `Arc`), else the planet's own (`Formula`). A test puts its own sky in place
/// (`TEST_SKY`), read on the test's thread only.
fn planet_sky(
    planet: &std::sync::Arc<vox_core::planet::Planet>,
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> std::sync::Arc<dyn vox_core::planet::PlanetWeather> {
    if let Some(sky) = sky {
        return sky.clone();
    }
    #[cfg(test)]
    {
        if let Some(sky) = TEST_SKY.with(|s| s.borrow().clone()) {
            return sky;
        }
    }
    std::sync::Arc::new(vox_core::planet::Formula { planet: planet.clone() })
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

/// The seed of a world's weather: a hash of its name, so the same world always starts alike.
fn name_seed(name: &str) -> u32 {
    name.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}

/// The Env of chunk `k`: the air at its centre, read the way the client reads the air at a
/// position (blocks times `block_size` give metres), and quantised by `Env::from_air`. A world
/// with no weather (orbit) is dry. `over` (tests) replaces the air.
fn env_at(weather: Option<&Weather>, over: Option<sim::Env>, k: ChunkKey, block_size: f32) -> sim::Env {
    if let Some(e) = over {
        return e;
    }
    let Some(w) = weather else { return sim::Env::dry() };
    let o = k.origin();
    let mid = vox_core::world::CHUNK as f32 / 2.0;
    let at = [0usize, 1, 2].map(|i| (o[i] as f32 + mid) * block_size);
    let a = w.air(at);
    sim::Env::from_air(a.temperature, a.humidity, a.wind, a.rain)
}

/// The blocks JSON the far classes of a world with content packs read: the base file's blocks
/// (bases only, so a variant finds its base by name) and the merged list's pack blocks
/// (`<pack>:<name>`). Without a base file, the merged JSON as it is.
fn far_classes_json(base: Option<&str>, merged: &str) -> String {
    let parse = |t: &str| serde_json::from_str::<serde_json::Value>(t).ok();
    let (Some(mut b), Some(m)) = (base.and_then(parse), parse(merged)) else { return merged.to_string() };
    let packs: Vec<serde_json::Value> = m
        .get("blocks")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter(|e| e.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.contains(':'))).cloned().collect())
        .unwrap_or_default();
    if let Some(list) = b.get_mut("blocks").and_then(|v| v.as_array_mut()) {
        list.extend(packs);
    }
    b.to_string()
}

/// The blocks a Build may lay, from `(name, id)` pairs: the base blocks of `blocks_json` (by name)
/// and pack blocks (`<pack>:<name>`). Shape variants are left out: a Build lays whole blocks, and
/// vox-art takes at most 255 names. Without a blocks file (tests) every name is kept.
fn build_blocks(named: Vec<(String, u16)>, blocks_json: Option<&str>) -> Vec<(String, u16)> {
    let Some(bases) = blocks_json.and_then(|t| vox_core::palette_names(t).ok()) else { return named };
    named.into_iter().filter(|(n, _)| n.contains(':') || bases.iter().any(|b| b == n)).collect()
}

/// The reaction rows of a world, checked against the palette (with `air`) and the tags its blocks
/// have. `merged` is `data/reactions.json` with the signed packs' rows in (`signed_packs::merged_reactions`),
/// or None for `cfg.reactions_json` alone. A base file that does not check leaves the world with no
/// reactions, and the reason is noted once at open, as the circuits do. Pack rows that do not check
/// refuse the open.
fn reaction_table_for(cfg: &Config, merged: Option<&str>, rules: &sim::Rules) -> Result<vox_core::reaction::Table, String> {
    let empty = vox_core::reaction::Table { rows: Vec::new() };
    let Some(text) = merged.or(cfg.reactions_json.as_deref()) else { return Ok(empty) };
    let mut names = cfg.palette.clone();
    names.push("air".to_string());
    let mut tags: Vec<String> = Vec::new();
    for i in 0..cfg.palette.len() {
        let Ok(id) = u16::try_from(i + 1) else { break };
        for t in rules.tags(id) {
            if !tags.contains(t) {
                tags.push(t.clone());
            }
        }
    }
    match vox_core::reaction::Table::parse(text, &names, &tags) {
        Ok(table) => Ok(table),
        Err(e) if merged.is_some() => Err(format!("{}: reactions: the packs' rows do not check: {e}", cfg.name)),
        Err(e) => {
            eprintln!("{}: reactions: {e}; the world runs with no reactions", cfg.name);
            Ok(empty)
        }
    }
}

/// Lightning is rolled once a second of sim time (`sim::TICK_MS` is half a second, so every other tick).
const LIGHTNING_EVERY: u64 = 1000 / sim::TICK_MS;
/// Most strikes a second on a tile, so a storm cannot flood one tile's fire.
const MAX_STRIKES: i32 = 2;
/// A strike is told to players this near: 64 m, in blocks.
const LIGHTNING_NEAR: f32 = vox_core::in_blocks(64.0);
/// A player is told of a strike at most this often: 10 s of sim ticks.
const LIGHTNING_TELL_TICKS: u64 = 10_000 / sim::TICK_MS;
/// The salts of lightning's dice (`lightning_roll`), apart from the fire's, snow's and wet's.
const SALT_STRIKE: u8 = 160;
const SALT_COL_X: u8 = 161;
const SALT_COL_Z: u8 = 162;

/// A 32-bit seeded roll for lightning: strike `strike` (0 or 1 in a second) and `which` (its chance,
/// or its column x or z). Four of the sim's byte rolls, one for each byte, so it is as deterministic
/// as the fire's rolls. Four bytes, not two: a 16-bit roll could never strike at a chance below one
/// in 65,536 a second, and a weak storm's chance can be far below that.
fn lightning_roll(seed: u32, tick: u64, strike: i32, which: u8) -> u32 {
    (0..4).fold(0u32, |v, b| (v << 8) | u32::from(sim::roll(seed, tick, [strike, b, 0], which)))
}

/// The plot rule for fire (docs/design/block-state.md §4): fire never enters a cell in a plot its
/// igniter cannot build in. The same test the edit path makes (`Why::Claimed`).
fn may_burn(plots: &[Plot], cell: [i32; 3], account: Option<u64>) -> bool {
    !plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)))
}

/// The cell a state index sits at in chunk `k`. The index is the one `vox_core::world` keeps for
/// a chunk: y, then z, then x, each 0 to 31.
fn cell_at(k: ChunkKey, idx: u16) -> [i32; 3] {
    let i = i32::from(idx);
    let o = k.origin();
    let c = vox_core::world::CHUNK;
    [o[0] + i % c, o[1] + i / (c * c), o[2] + (i / c) % c]
}

/// Rebuilds the world's plants from its settings and its painted biomes. The entities are the
/// source of truth, as for the other settings; the plants are placed again on their next ask.
fn build_flora(flora: &mut flora::Flora, ents: &Entities, world_name: &str) {
    let paints = ents.map.values().filter_map(|(_, c)| match c {
        Component::BiomePaint(b) => Some(b),
        _ => None,
    });
    flora.rebuild(&settings_of(ents), world_name, paints);
}

/// A biome paint: the plants it grows depend on it (see `build_flora`).
fn is_biome_paint(c: &Component) -> bool {
    matches!(c, Component::BiomePaint(_))
}

/// The Settings entity's JSON (`{}` when there is none), read as `settings_now` reads it.
fn settings_of(ents: &Entities) -> serde_json::Value {
    let json = ents
        .map
        .values()
        .find_map(|(_, c)| match c {
            Component::Settings(s) => Some(s.json.as_str()),
            _ => None,
        })
        .unwrap_or("{}");
    serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}))
}

/// What a player with feet at `at` (blocks) stands on, for the fall tracker (health.md section c). The cell
/// under the feet is the one `health::floor_cell` names. A liquid there, or at the feet, is water. A block whose
/// top is at or above the feet is a floor, its height from the rules (a slab's top is 8 sixteenths). A grown
/// plant's trunk is a floor too (`trunk_under`). Anything else is air. No bounds test: a cell outside every chunk
/// reads as air (`World::get`), so nothing is held there.
fn ground_under(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], at: [f32; 3]) -> vox_core::health::Ground {
    use vox_core::health::{Ground, Under};
    let under = [at[0].floor() as i32, vox_core::health::floor_cell(at[1]), at[2].floor() as i32];
    let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    if rules.is_water(world.get(under)) || rules.is_water(world.get(feet)) {
        return Ground::Water;
    }
    match rules.floor_top(world.get(under)) {
        Some(top16) if vox_core::health::supported(at[1], Under::Solid { top16 }) => Ground::Floor,
        _ if trunk_under(world, rules, fl, palette, under, at[1]) => Ground::Floor,
        _ => Ground::Air,
    }
}

/// Is the cell under the feet the trunk of a grown plant (`plants::Part::Trunk`)? Plants are not blocks, so
/// the block read in `ground_under` says air for them. Only a cell that a plant's box touches is looked at, and
/// only then is that plant grown again (`plants::grow` and `plants::cells`, about 2,000 cells). A pose on bare
/// air is the common case, so this costs nothing there. Nothing is cached: a plant follows its column's blocks.
fn trunk_under(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], under: vox_core::world::Cell, feet_y: f32) -> bool {
    use vox_core::health::{Under, supported};
    if !supported(feet_y, Under::Solid { top16: 16 }) {
        return false;
    }
    let skips = rules.root_skips();
    fl.plants_touching(under, world, palette, &skips).into_iter().any(|anchor| {
        let Some(p) = fl.plant_at_anchor(anchor, world, palette, &skips) else { return false };
        let cells = vox_core::plants::cells(&p.placed, &vox_core::plants::grow(&p.placed));
        cells.get(&under) == Some(&vox_core::plants::Part::Trunk)
    })
}

/// Is a player with feet at `at` (blocks) in heat (health.md section c, "Fire and heat")? Water at the feet or
/// the head puts the fire out, so that is never heat. Otherwise it is heat when the feet, the head or the cell
/// under the feet is a `heat` block (magma, a hearth), the cell under the feet burns, a burning block is beside
/// the feet or the head, or a burning plant's flame (the cell above its anchor, its root) is in the body box.
/// Plants are looked up only for the body's own cells, so this costs nothing where no plant grows near.
fn in_heat(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], at: [f32; 3]) -> bool {
    use vox_core::body::{PLAYER_HALF, PLAYER_HEIGHT};
    use vox_core::world::Cell;
    let [x, y, z] = at;
    let feet: Cell = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
    let head: Cell = [feet[0], (y + PLAYER_HEIGHT).floor() as i32, feet[2]];
    let under: Cell = [feet[0], vox_core::health::floor_cell(y), feet[2]];
    if rules.is_water(world.get(feet)) || rules.is_water(world.get(head)) {
        return false;
    }
    let tagged_heat = |c: Cell| rules.tags(world.get(c)).iter().any(|t| t == "heat");
    let burning = |c: Cell| world.state(c, Kind::Burning) != 0;
    if tagged_heat(feet) || tagged_heat(head) || tagged_heat(under) || burning(under) {
        return true;
    }
    let beside = [[-1, 0], [1, 0], [0, -1], [0, 1]];
    if [feet, head].iter().any(|c| beside.iter().any(|d| burning([c[0] + d[0], c[1], c[2] + d[1]]))) {
        return true;
    }
    // a burning plant: its anchor is the ground block under the root, and the flame is the root's cell, so the
    // body box reaches a flame when it covers the cell above a burning anchor. The anchors are looked up for
    // each cell of the body box (a plant's root can be up to a block from the feet).
    let body = [[x - PLAYER_HALF, y, z - PLAYER_HALF], [x + PLAYER_HALF, y + PLAYER_HEIGHT, z + PLAYER_HALF]];
    let in_body = |c: Cell| (0..3).all(|i| body[0][i] < c[i] as f32 + 1.0 && body[1][i] > c[i] as f32);
    let skips = rules.root_skips();
    let lo = [(x - PLAYER_HALF).floor() as i32, feet[1], (z - PLAYER_HALF).floor() as i32];
    let hi = [(x + PLAYER_HALF).floor() as i32, head[1], (z + PLAYER_HALF).floor() as i32];
    let mut anchors: Vec<Cell> = Vec::new();
    for bx in lo[0]..=hi[0] {
        for by in lo[1]..=hi[1] {
            for bz in lo[2]..=hi[2] {
                anchors.extend(fl.plants_touching([bx, by, bz], world, palette, &skips));
            }
        }
    }
    anchors.sort();
    anchors.dedup();
    anchors.into_iter().any(|a| burning(a) && in_body([a[0], a[1] + 1, a[2]]))
}

/// May players build here? Only a Settings `"build": false` says no (Limbo, a place to wait and
/// not to build, ADR 0008 decision 13). Any other value, or none, leaves building on.
fn building_allowed(applied: &serde_json::Value) -> bool {
    !matches!(applied.get("build"), Some(serde_json::Value::Bool(false)))
}

/// What a Limbo sends players on to: its Settings' `respawn` (ADR 0008 decisions 14 to 16).
#[derive(Debug, Clone, PartialEq)]
struct Respawn {
    /// the world to go on to (`:7784`); None: no respawn is possible
    url: Option<String>,
    /// where they arrive, in the arriving world's blocks
    arrive: [f32; 3],
    /// which way they face on arrival, radians (`Motion::still` takes radians)
    yaw: f32,
    /// seconds after joining before a `Respawn` is taken
    wait_s: f64,
    /// seconds after joining before the respawn is automatic
    auto_s: f64,
}

/// Whether the applied settings make this world a Limbo (`"limbo": true`).
fn is_limbo(applied: &serde_json::Value) -> bool {
    matches!(applied.get("limbo"), Some(serde_json::Value::Bool(true)))
}

/// A Limbo's respawn settings, with safe defaults: wait 5 s, automatic after 60 s, arrive at the
/// origin, facing 0. A wait or an automatic time that is negative or not a number counts as
/// missing. An angle may be any finite number (it is turned into a facing as it is).
fn respawn_of(applied: &serde_json::Value) -> Respawn {
    let r = applied.get("respawn");
    let num = |k: &str| r.and_then(|r| r.get(k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
    let time = |k: &str, default: f64| num(k).filter(|v| *v >= 0.0).unwrap_or(default);
    let arrive = r
        .and_then(|r| r.get("arrive"))
        .and_then(|v| v.as_array())
        .and_then(|a| {
            // finite as f32 too: 1e300 is a finite f64 but an infinite f32
            let v: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).filter(|x| (*x as f32).is_finite()).collect();
            (a.len() == 3 && v.len() == 3).then(|| [v[0] as f32, v[1] as f32, v[2] as f32])
        })
        .unwrap_or([0.0; 3]);
    let url = r
        .and_then(|r| r.get("url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    Respawn { url, arrive, yaw: num("yaw").unwrap_or(0.0).to_radians() as f32, wait_s: time("wait_s", 5.0), auto_s: time("auto_s", 60.0) }
}

/// The world's objective, from its Objective entity (the first, if there are two).
fn objective_of(ents: &Entities) -> Option<Objective> {
    ents.map.values().find_map(|(_, c)| match c {
        Component::Objective(o) => Some(Objective { name: o.name.clone(), at: o.at, radius: o.radius.min(vox_core::in_blocks(32.0)) }),
        _ => None,
    })
}

/// The entities a world from before entities takes from its stored settings. A stored value
/// that doesn't seed (a malformed objective, say) is logged and left out, and the rest is
/// seeded, so the world still opens: first all of it, then without the objective, then without
/// the portals too, and at last with no settings entity (the world then reads its defaults).
fn seed_from_settings(settings: &str) -> Vec<Component> {
    let mut world: serde_json::Map<String, serde_json::Value> = serde_json::from_str(settings).unwrap_or_default();
    for drop in [None, Some("objective"), Some("portals")] {
        if let Some(key) = drop {
            world.remove(key);
        }
        match vox_core::level::entities(&serde_json::json!({ "world": world }).to_string()) {
            Ok(list) => return list,
            Err(why) => eprintln!("stored settings don't seed entities (without {drop:?}): {why}"),
        }
    }
    Vec::new()
}

fn finite(p: [f32; 3]) -> bool {
    p.iter().all(|v| v.is_finite())
}

/// Who hears a packet from `sender` on `channel`, as player ids. Nearby: everyone within
/// `radius` blocks (3D, inclusive). Party: everyone whose account is in the sender's raid
/// party, at any distance; a guest has no party, so a guest's party packet goes nowhere.
/// The sender never hears their own packet, and an unknown channel reaches nobody.
pub(super) fn voice_audience(sender: &VoiceWho, others: &[VoiceWho], radius: f32, party_of: &HashMap<u64, u32>, channel: u8) -> Vec<u32> {
    match channel {
        wire::VOICE_NEARBY => {
            if !finite(sender.at) {
                return Vec::new();
            }
            let r2 = radius * radius;
            others
                .iter()
                .filter(|o| o.id != sender.id && finite(o.at))
                .filter(|o| {
                    let d = [o.at[0] - sender.at[0], o.at[1] - sender.at[1], o.at[2] - sender.at[2]];
                    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r2
                })
                .map(|o| o.id)
                .collect()
        }
        wire::VOICE_PARTY => {
            let Some(party) = sender.account.and_then(|a| party_of.get(&a)) else { return Vec::new() };
            others
                .iter()
                .filter(|o| o.id != sender.id && o.account.and_then(|a| party_of.get(&a)) == Some(party))
                .map(|o| o.id)
                .collect()
        }
        _ => Vec::new(),
    }
}

// The scripts' triggers (scripting.md, "How events are found" and "The call"; B10b1). The index
// (`triggers.rs`) and the VM (`scripting.rs`) are fed here; actions are judged and applied later.

/// Thread CPU time the scripts may take in one tick, shared by all its calls (scripting.md, Budgets).
const SCRIPT_TICK_BUDGET: std::time::Duration = std::time::Duration::from_millis(2);

/// The budget the tests that are not about timing give their world (`WorldState::script_budget`):
/// a debug build can spend more than 2 ms of CPU on a first compile, which says nothing about a trigger.
#[cfg(test)]
const ROOMY_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);
/// Most triggers one zone holds, and most in the world (scripting.md, Where it lives).
const MAX_TRIGGERS_PER_ZONE: usize = 64;
const MAX_TRIGGERS_PER_WORLD: usize = 256;
/// Most of the world's triggers that are timers (scripting.md, Budgets).
const MAX_TIMERS_PER_WORLD: usize = 64;
/// Most players or props one host read returns (scripting.md, Host API).
const MAX_HOST_RESULTS: usize = 64;
/// How often refused script events are logged.
const SCRIPT_LOG_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Rate buckets kept at once: one per authority for block cells. A new key past the cap is refused
/// while every kept bucket still owes tokens; a bucket that has refilled is dropped first (it is the
/// same as a fresh one), so the map does not stay full for good.
const MAX_SCRIPT_BUCKETS: usize = 256;
/// Notice buckets kept at once: one per player who has been sent a script's notice. Pruned as
/// `MAX_SCRIPT_BUCKETS` is.
const MAX_NOTICE_BUCKETS: usize = 256;

/// The world as a script call reads it (scripting.md, Host API). It borrows the world for one call:
/// the reads, the judge of a call's actions, and the rate buckets `spend` takes from. The actions a
/// call asks for are not in here.
struct ScriptView<'a> {
    world: &'a World,
    /// the world itself, for what the judge takes from it (packs, props, plots, portals, buckets)
    state: &'a WorldState,
    players: &'a [(script_host::PlayerInfo, Option<[f32; 3]>)],
    entities: &'a Entities,
    /// whose rights judge the call's actions (scripting.md, Authority)
    auth: &'a vox_core::trigger::Authority,
    tick: u64,
    time: f64,
    /// the box of the trigger being called, if it watches one
    boxed: Option<([i32; 3], [i32; 3])>,
    /// the bound prop's position, for a pack trigger: its 16 m rule is measured from it
    anchor: Option<[f32; 3]>,
}

impl ScriptView<'_> {
    /// The name of block `id`. Block 0 is air, and `names[i]` is block `i + 1`; a hole in the merged
    /// palette (an empty name) is no block.
    fn block_name(&self, id: u16) -> Option<&str> {
        if id == 0 {
            return Some("air");
        }
        self.state.block_names().get(usize::from(id) - 1).map(String::as_str).filter(|n| !n.is_empty())
    }

    /// The id of the block called `name`: the inverse of `block_name`.
    fn block_id(&self, name: &str) -> Option<u16> {
        self.state.block_of(name)
    }

    /// A prop as the judge sees it: its position in blocks, and whether only a pack defines it.
    fn prop_spot(&self, id: vox_core::entity::EntityId) -> Option<vox_core::trigger::PropSpot> {
        match self.entities.map.get(&id) {
            Some((_, Component::Prop(p))) => {
                let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
                // only the Pack authority's own pack counts: a prop only another pack defines is not
                // one this pack's trigger may watch
                let only_pack = matches!(self.auth, vox_core::trigger::Authority::Pack { pack }
                    if self.state.props.pack_only(&p.prop) == Some(pack.as_str()));
                Some(vox_core::trigger::PropSpot {
                    at: p.at.map(|c| (f64::from(c) / per) as f32),
                    only_pack,
                })
            }
            _ => None,
        }
    }
}

/// The rate buckets the scripts draw on (scripting.md, Block edits and Notices): one per authority
/// for block cells (`None` is the World's), one world-wide for cells, and one per player for notices.
/// They are sized as a player's own, so a script cannot outrun a player.
#[derive(Default)]
pub(crate) struct ScriptBuckets {
    authority: std::collections::BTreeMap<Option<u64>, Kept>,
    world: Option<Kept>,
    notices: std::collections::BTreeMap<u32, Kept>,
}

/// A rate bucket, when it was last taken from, and how long it takes to refill to its burst. Once
/// `refill` seconds have passed since `last`, it holds its burst: the same as a fresh one.
#[derive(Clone)]
struct Kept {
    bucket: Bucket,
    last: f64,
    refill: f64,
}

impl Kept {
    fn new(bucket: Bucket, refill: f64) -> Kept {
        Kept { bucket, last: f64::NEG_INFINITY, refill }
    }

    /// Whether it still owes tokens at `now` (so it must be kept in its map).
    fn owing(&self, now: f64) -> bool {
        now - self.last < self.refill
    }

    /// Takes `n` tokens at `now`, all or none, as `Bucket::take_n` does.
    fn take_n(&mut self, now: f64, n: f32) -> bool {
        self.last = now;
        self.bucket.take_n(now, n)
    }
}

impl ScriptBuckets {
    /// Takes `cells` block cells from `who`'s bucket and the world's, and `notices` (a count per
    /// player) from each player's. All or none: when any bucket lacks the room, nothing is taken.
    pub(crate) fn take(&mut self, now: f64, who: Option<u64>, cells: u64, notices: &std::collections::BTreeMap<u32, u32>) -> Result<(), vox_core::trigger::Denied> {
        use vox_core::trigger::Denied;
        // a bucket that has refilled is the same as a fresh one, so it goes first: a full map then
        // holds only buckets that still owe tokens
        self.authority.retain(|_, k| k.owing(now));
        self.notices.retain(|_, k| k.owing(now));
        // copies, kept only once every one of them has had the room
        let mut kept_cells = None;
        if cells > 0 {
            let new_key = usize::from(!self.authority.contains_key(&who));
            if self.authority.len() + new_key > MAX_SCRIPT_BUCKETS {
                return Err(Denied::Rate);
            }
            let mut auth = self.authority.get(&who).cloned().unwrap_or_else(cell_bucket);
            let mut world = self.world.clone().unwrap_or_else(cell_bucket);
            let n = cells as f32;
            if !auth.take_n(now, n) || !world.take_n(now, n) {
                return Err(Denied::Rate);
            }
            kept_cells = Some((auth, world));
        }
        // every player not yet in the map needs a new key, counted before any is made
        let new_people = notices.keys().filter(|id| !self.notices.contains_key(id)).count();
        if self.notices.len() + new_people > MAX_NOTICE_BUCKETS {
            return Err(Denied::Rate);
        }
        let mut people = Vec::with_capacity(notices.len());
        for (&id, &n) in notices {
            let mut b = self.notices.get(&id).cloned().unwrap_or_else(notice_bucket);
            if !b.take_n(now, n as f32) {
                return Err(Denied::Rate);
            }
            people.push((id, b));
        }
        if let Some((auth, world)) = kept_cells {
            self.authority.insert(who, auth);
            self.world = Some(world);
        }
        self.notices.extend(people);
        Ok(())
    }
}

/// Block cells: a player's fill rate and burst (`FILL_CELLS_PER_MINUTE`, `MAX_FILL_CELLS`). The
/// bucket is full again `burst / rate` seconds after its last take.
fn cell_bucket() -> Kept {
    let rate = FILL_CELLS_PER_MINUTE as f32 / 60.0;
    Kept::new(Bucket::new(rate, MAX_FILL_CELLS as f32), f64::from(MAX_FILL_CELLS as f32) / f64::from(rate))
}

/// Notices: 2 a second to any one player, all scripts together (scripting.md, Limits). Its burst is
/// 2, so it is full again 1 second after its last take.
fn notice_bucket() -> Kept {
    Kept::new(Bucket::new(2.0, 2.0), 1.0)
}

/// A `vox.after` call waiting for its due tick (scripting.md, The tick, item 1). Kept in the world
/// only: a restart drops it, as the document says.
pub(crate) struct ScriptAfter {
    trigger: EntityId,
    /// the script tick it is called at, or after
    due: u64,
    /// the enqueue sequence number: the second part of its order, and part of its seed
    seq: u64,
    /// the event's depth: one deeper than the call that asked for it
    depth: u8,
    /// the global function of the trigger's script to call (`vox.after`'s `fn`)
    func: String,
    arg: Option<script_host::Arg>,
}

/// What one call is made for: the trigger, the event's sequence number and depth, the function to
/// call (`None`: the trigger's own) and the event.
struct Call {
    trigger: EntityId,
    seq: u64,
    depth: u8,
    func: Option<String>,
    event: script_host::Event,
}

impl script_host::Host for ScriptView<'_> {
    fn tick(&self) -> u64 {
        self.tick
    }

    fn time_of_day(&self) -> f64 {
        self.time
    }

    fn block(&self, at: vox_core::world::Cell) -> Option<String> {
        if !self.world.bounds.contains(at) {
            return None;
        }
        self.block_name(self.world.get(at)).map(str::to_owned)
    }

    fn count(&self, min: vox_core::world::Cell, max: vox_core::world::Cell, name: &str) -> u64 {
        let mut n = 0;
        for x in min[0]..=max[0] {
            for y in min[1]..=max[1] {
                for z in min[2]..=max[2] {
                    let c = [x, y, z];
                    if self.world.bounds.contains(c) && self.block_name(self.world.get(c)) == Some(name) {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn players_inside(&self) -> Vec<script_host::PlayerInfo> {
        let Some((min, max)) = self.boxed else { return Vec::new() };
        // a witness is never listed to a script (witness.md section 3); its box events may still
        // fire under `witness_triggers`, which is why it can be in `players` at all
        let witnesses = self.state.witnesses();
        self.players
            .iter()
            .filter(|(p, at)| !witnesses.contains(&p.id) && at.is_some_and(|at| cell_in_box(at, min, max)))
            .take(MAX_HOST_RESULTS)
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn players_near(&self, at: [f64; 3], radius: f64) -> Vec<script_host::PlayerInfo> {
        let r2 = radius * radius;
        let witnesses = self.state.witnesses();
        self.players
            .iter()
            .filter(|(pi, p)| !witnesses.contains(&pi.id) && p.is_some_and(|p| dist2(p.map(f64::from), at) <= r2))
            .take(MAX_HOST_RESULTS)
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn players_scan(&self) -> u64 {
        self.players.len() as u64
    }

    fn prop(&self, id: u32) -> Option<script_host::PropInfo> {
        match self.entities.map.get(&vox_core::entity::EntityId(id)) {
            Some((_, Component::Prop(p))) => Some(prop_info(id, p)),
            _ => None,
        }
    }

    fn props_find(&self, filter: &script_host::PropFilter) -> Vec<script_host::PropInfo> {
        self.entities
            .map
            .iter()
            .filter_map(|(id, (_, c))| match c {
                Component::Prop(p) => Some(prop_info(id.0, p)),
                _ => None,
            })
            .filter(|p| filter.channel.is_none_or(|ch| p.channel == Some(ch)))
            .filter(|p| filter.near.is_none_or(|(c, r)| dist2(p.at, c) <= r * r))
            .take(MAX_HOST_RESULTS)
            .collect()
    }

    fn entities_scan(&self) -> u64 {
        self.entities.map.len() as u64
    }

    /// Phase one (scripting.md, Host API): the whole batch judged under `auth` by `check_batch`, over
    /// the world's own state. The rate is asked by `spend`, so `rate_ok` says yes here.
    fn judge(&self, auth: &vox_core::trigger::Authority, actions: &[vox_core::trigger::Action]) -> Result<(), (usize, vox_core::trigger::Denied)> {
        let plots: Vec<vox_core::edit::PlotArea> = self.state.plots.iter().map(Plot::area).collect();
        let block_defined = |name: &str| self.block_id(name).is_some_and(|id| self.state.block_defined(id));
        // standing room reads any block but air as solid, as the entity judge does (`WorldState::judge`):
        // glass and water count too, so standing room here is never looser than the server's own check
        let ground = |c: vox_core::world::Cell| self.world.bounds.contains(c) && self.world.get(c) != 0;
        let block_at = |c: vox_core::world::Cell| self.block_name(self.world.get(c)).unwrap_or("").to_owned();
        let solid = |name: &str| self.block_id(name).is_some_and(|id| id != 0);
        let prop = |id: vox_core::entity::EntityId| self.prop_spot(id);
        let player = |id: u32| self.players.iter().find(|(p, _)| p.id == id).and_then(|(_, at)| *at);
        let portal = |name: &str| self.entities.map.values().any(|(_, c)| matches!(c, Component::Portal(p) if p.name == name && self.state.portal_leads(p)));
        let rate_ok = |_: &vox_core::trigger::Action| true;
        let ctx = vox_core::trigger::ActionCtx {
            bounds: self.world.bounds,
            plots: &plots,
            block_defined: &block_defined,
            ground: &ground,
            block_at: &block_at,
            solid: &solid,
            prop: &prop,
            // an entity's trigger is bound to no prop (its anchor is None); a pack's call has its prop's
            anchor: self.anchor,
            player: &player,
            portal: &portal,
            box_trigger: self.boxed.is_some(),
            rate_ok: &rate_ok,
        };
        vox_core::trigger::check_batch(auth, actions, &ctx)
    }

    /// Phase two: the rate asked once for a judged batch, all or none (`Denied::Rate` refuses it, and
    /// charges nothing). A crowd notice (no player) is one for each player inside the box.
    fn spend(&self, spend: &script_host::Spend) -> Result<(), vox_core::trigger::Denied> {
        use vox_core::trigger::{Authority, Denied};
        let who = match self.auth {
            Authority::World => None,
            Authority::Account(id) => Some(*id),
            // a pack edits no blocks, so a judged batch from it has no cells to charge
            Authority::Pack { .. } if spend.cells > 0 => return Err(Denied::NotAllowed),
            Authority::Pack { .. } => None,
        };
        let mut to: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
        for n in &spend.notices {
            match n {
                Some(id) => *to.entry(*id).or_insert(0) += 1,
                None => {
                    let Some((min, max)) = self.boxed else { return Err(Denied::NoPlayer) };
                    for (p, at) in self.players {
                        if at.is_some_and(|at| cell_in_box(at, min, max)) {
                            *to.entry(p.id).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        let now = self.state.started.elapsed().as_secs_f64();
        self.state.script_buckets.borrow_mut().take(now, who, spend.cells, &to)
    }
}

/// A prop as a script sees it: its position in blocks (the entity keeps 5 cm units).
fn prop_info(id: u32, p: &Prop) -> script_host::PropInfo {
    let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
    script_host::PropInfo { id, state: p.state, variant: p.variant, channel: p.channel, at: p.at.map(|c| f64::from(c) / per) }
}

/// Whether a player's checked position is inside `min..=max` in blocks (scripting.md: `min <=
/// floor(at) <= max`). A position that is not finite is outside.
fn cell_in_box(at: [f32; 3], min: [i32; 3], max: [i32; 3]) -> bool {
    (0..3).all(|i| {
        let a = f64::from(at[i]);
        a.is_finite() && {
            let f = a.floor();
            f >= f64::from(min[i]) && f <= f64::from(max[i])
        }
    })
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// The box a trigger watches, if it watches one.
fn box_of(t: &vox_core::trigger::Trigger) -> Option<([i32; 3], [i32; 3])> {
    match t.watch {
        vox_core::trigger::Watch::Box { min, max } => Some((min, max)),
        _ => None,
    }
}

/// The player number of the edits a script makes: `wire::SCRIPT_PLAYER`, apart from every other
/// reserved number (fire, circuits, reactions, watchers).
const SCRIPT_PLAYER: u32 = wire::SCRIPT_PLAYER;

/// The block ids by palette name, the first id for a name. A hole (an empty name) is no block.
fn block_ids_of(names: &[String]) -> HashMap<String, u16> {
    let mut ids = HashMap::new();
    for (i, n) in names.iter().enumerate() {
        if let (false, Ok(id)) = (n.is_empty(), u16::try_from(i + 1)) {
            ids.entry(n.clone()).or_insert(id);
        }
    }
    ids
}

/// A prop or channel state a script gave, as a prop's code: 0 to `MAX_PROP_CODE`, or none.
fn prop_code(state: i64) -> Option<u8> {
    u8::try_from(state).ok().filter(|s| *s <= vox_core::entity::MAX_PROP_CODE)
}

/// The cells of a fill's box, each with whether it gets the block (solid mode, as the judge reads
/// them). A box that is not valid is refused.
fn script_fill_cells(min: [i32; 3], max: [i32; 3]) -> Result<Vec<([i32; 3], bool)>, String> {
    let (lo, hi) = vox_core::edit::fill_box(min, max).ok_or_else(|| "a fill's box is not valid".to_owned())?;
    Ok(vox_core::edit::fill_cells(lo, hi, vox_core::edit::FillMode::Solid).collect())
}

/// A switch-off's reason: `head`, and the message in brackets when there is one. The message is cut
/// first, so the whole stays within `MAX_OFF` characters (scripting.md, Failure and switch-off), and
/// control characters are left out, as the trigger's own text may not have them.
fn switch_reason(head: &str, message: Option<&str>) -> String {
    let Some(message) = message else { return head.to_owned() };
    let message: String = message.chars().filter(|c| !c.is_control()).collect();
    let room = vox_core::trigger::MAX_OFF.saturating_sub(head.chars().count() + " ()".len());
    let cut: String = message.chars().take(room).collect();
    format!("{head} ({cut})")
}

/// How far a call ended past its tick's deadline (scripting.md, Budgets: "too slow"). A
/// straight-line stretch has no interrupt point, so the meter cannot stop it; this bounds what it
/// may cost. A call only a little over is the hog rule's business (`triggers::Index::hogged`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Overran {
    No,
    /// more than ten budgets past (20 ms at 2 ms): a strike (`triggers::Strikes`)
    Badly,
    /// more than a hundred budgets past (200 ms): "too slow" at once
    Far,
}

/// The most owners whose strikes are kept at once (`script_too_slow`).
const SLOW_MAP_CAP: usize = 1024;

fn overran(past: std::time::Duration, budget: std::time::Duration) -> Overran {
    if past > budget.saturating_mul(100) {
        Overran::Far
    } else if past > budget.saturating_mul(10) {
        Overran::Badly
    } else {
        Overran::No
    }
}

/// Whether a call ended badly past its deadline (more than ten budgets).
#[cfg(test)]
fn overran_badly(past: std::time::Duration, budget: std::time::Duration) -> bool {
    overran(past, budget) != Overran::No
}

/// A failure a call did not get to run into: a load that could not start, or no script.
fn script_failure(msg: &str) -> crate::scripting::Failure {
    crate::scripting::Failure { kind: crate::scripting::FailureKind::Error(msg.to_owned()), gc: std::time::Duration::ZERO }
}

impl WorldState {
}

// The world thread's tests, a file each, beside this module (vox-21n.18).
#[cfg(test)]
mod tests;
