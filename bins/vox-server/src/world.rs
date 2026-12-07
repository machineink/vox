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
    pub(super) fn open(mut cfg: Config) -> Result<WorldState, String> {
        let e = |e: rusqlite::Error| e.to_string();
        // with a directory, Account triggers wait for its answers (B11b); read before `cfg` moves
        let directory = cfg.directory.is_some();
        let db = Connection::open(&cfg.db).map_err(e)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS chunks(x INTEGER, y INTEGER, z INTEGER, version INTEGER NOT NULL,
                 data BLOB NOT NULL, PRIMARY KEY(x, y, z));
             CREATE TABLE IF NOT EXISTS chunk_state(x INTEGER, y INTEGER, z INTEGER, data BLOB NOT NULL, PRIMARY KEY(x, y, z));
             CREATE TABLE IF NOT EXISTS edits(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, player TEXT NOT NULL,
                 account INTEGER, x INTEGER NOT NULL, y INTEGER NOT NULL, z INTEGER NOT NULL, old INTEGER NOT NULL, new INTEGER NOT NULL);",
        )
        .map_err(e)?;
        // a level may give its world's size (Limbo is far bigger than the rest), from its world
        // folder's world.ron or its JSON; read at every start, so a change to the seed's bounds
        // reaches a world already made
        let level_bounds = match &cfg.seed_world {
            Some(folder) => folder.bounds(),
            None => cfg.seed.as_deref().and_then(vox_core::level::bounds),
        };
        if cfg.tile.is_none()
            && let Some(b) = level_bounds
        {
            cfg.bounds = b;
        }
        // a planet's tile runs from 128 m (-512 blocks of 0.25 m) below the sea to 2 km (8192
        // blocks) above it, the tall sky the fall from orbit lands in (ADR 0008 decision 18); the
        // planet's ground stays inside
        if cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            cfg.bounds = vox_core::Bounds { lo: [-512, -512, -512], hi: [512, 8192, 512] };
        }
        // a log from before accounts were recorded gets the column (the table is kept as it is)
        crate::entities::ensure_account_column(&db, "edits")?;
        crate::entities::create_tables(&db)?;
        crate::agents::persist::create_table(&db)?;
        // a world saved at half-metre blocks is converted once, before anything reads it
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let converted = crate::rescale::migrate(&db, now)?;
        if let Some(what) = &converted {
            eprintln!("{}: {what}", cfg.name);
        }
        let meta = |k: &str| -> Option<String> {
            db.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0)).ok()
        };
        // the world keeps the palette it was made with (ids are stored in its chunks); new
        // blocks are added at the end
        let fresh = meta("palette").is_none();
        // the palette this code makes, before a saved one (below) takes its place: packs merge with
        // it, so a saved palette that is not its prefix is refused (`active.merged.names` check)
        let code_palette = cfg.palette.clone();
        if let Some(stored) = meta("palette") {
            let mut names: Vec<String> = serde_json::from_str(&stored).map_err(|e| e.to_string())?;
            for n in &cfg.palette {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
            cfg.palette = names;
            // the far field's classes are indexed by id, so they follow the palette the world keeps,
            // not the one the code lists now (main and host built them from the latter). Without a
            // blocks file (tests) the classes the caller set stay.
            if let Some(text) = cfg.blocks_json.as_deref()
                && let Ok(classes) = vox_core::octree::Classes::from_palette(&cfg.palette, text)
            {
                cfg.far_classes = classes;
            }
        }
        let mut seq: u64 = meta("seq").and_then(|s| s.parse().ok()).unwrap_or(0);
        let sim_tick: u64 = meta("sim_tick").and_then(|s| s.parse().ok()).unwrap_or(0);
        let script_tick: u64 = meta("script_tick").and_then(|s| s.parse().ok()).unwrap_or(0);
        let settings = match meta("settings") {
            Some(s) if !fresh => s,
            _ => match &cfg.tile {
                Some(t) => t.settings().to_string(),
                None => match (&cfg.seed_world, &cfg.seed) {
                    (Some(folder), _) => folder.settings_json(),
                    (None, seed) => seed.as_deref().map(vox_core::level::settings).unwrap_or_else(|| "{}".into()),
                },
            },
        };
        // a planet's tile takes its own `planet` and `atlas` keys on every open, so a change to the
        // planet (its places, say) reaches a world saved before it; the owner's other keys stay
        let settings = match cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
            Some(t) => with_tile_keys(&settings, t).unwrap_or(settings),
            None => settings,
        };
        // entities are read before the blocks: the Settings entity says which content packs the
        // world requires, and the packs decide how many block ids the world has
        let mut ents = Entities::load(&db)?;
        // scripts and trigger states load with the entities; their orphans are pruned once the
        // entities are final (below), and the pruning is written by the start's flush
        let mut scripts = entities::ScriptStore::load(&db)?;
        // a world not yet seeded with entities takes them from `settings` (see below), so its
        // required list is read from there
        let saved_packs = meta("packs");
        let required = if meta("entities_seeded").is_some() {
            packs::required(&settings_of(&ents).to_string())
        } else {
            packs::required(&settings)
        }
        .and_then(|r| packs::resolve(cfg.blocks_json.as_deref(), &code_palette, saved_packs.as_deref(), &r, cfg.packs.as_deref()))
        .map_err(|why| format!("{}: can't start: {why}", cfg.name))?;
        if let Some(active) = &required {
            // a signed pack's block saved by an earlier open is `<pack>:<name>` and is not in the
            // content merge (the saved palette holds the base and signed names only): this world
            // already used both kinds, so it gets the same refusal as a fresh open below, not the
            // palette mismatch that follows
            let merged: HashSet<&str> = active.merged.names.iter().map(String::as_str).collect();
            if cfg.palette.iter().any(|n| n.contains(':') && !merged.contains(n.as_str())) {
                return Err(format!("{}: can't start: a world can't use content packs and signed packs that add blocks together", cfg.name));
            }
            // pack ids sit after the base's, so the world's saved base names must be the base the
            // merge was made from (a stale name would take a pack's id)
            if !active.merged.names.starts_with(&cfg.palette) {
                return Err(format!("{}: can't start: the saved palette does not match blocks.json, so packs can't be merged", cfg.name));
            }
            // the far tiles' light classes cover pack blocks too (a placeholder is inert)
            // by name: a shape variant takes its base's class, and the names are the merged palette's
            // (the classes read the base file plus the packs' own entries: in the merged JSON a
            // variant's slot is a copy named for the variant, which would count as a base of its own)
            let classes_json = far_classes_json(cfg.blocks_json.as_deref(), &active.merged.blocks_json);
            cfg.far_classes = vox_core::octree::Classes::from_palette(&active.merged.names, &classes_json).unwrap_or_else(|why| {
                eprintln!("{}: the far field's block classes do not read ({why}): every block is solid there", cfg.name);
                vox_core::octree::Classes::default()
            });
        }
        // the names by id: the merged palette (holes are "") when the world has packs, else the base.
        // `cfg.palette` stays the base: it is what Welcome sends and the `palette` row keeps.
        let names: &[String] = required.as_ref().map_or(&cfg.palette, |a| &a.merged.names);
        // `kinds` is the highest reserved id, so a removed pack's saved ids still load; edits are
        // held to the defined ids (`WorldState::block_defined`)
        let mut world = World::new(cfg.bounds, names.len() as u16);
        let mut dirty = HashSet::new();
        // a planet's tile: its ground is made on every open and never stored, so it is not in
        // `dirty`. The stored chunks (only the ones changed) go over the ground and its places.
        if cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            planet_ground(&cfg, &mut world)?;
            if !fresh {
                load_chunks(&db, &mut world)?;
            }
        } else if fresh && let Some(t) = &cfg.tile {
            vox_core::terrain::fill(&mut world, t, names);
            dirty.extend(world.keys());
        } else if fresh {
            if let Some(folder) = &cfg.seed_world {
                folder.fill(&mut world, names).map_err(|e| e.to_string())?;
                dirty.extend(world.keys());
            } else if let Some(level) = &cfg.seed {
                vox_core::level::fill(&mut world, level, names)?;
                dirty.extend(world.keys());
            }
        } else {
            load_chunks(&db, &mut world)?;
        }
        // states after the chunks: a chunk put clears its states. A row that doesn't read is
        // logged and left out (it stays in the table), and the open goes on.
        {
            let mut q = db.prepare("SELECT x, y, z, data FROM chunk_state").map_err(e)?;
            let rows = q
                .query_map([], |r| Ok((ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]), r.get::<_, Vec<u8>>(3)?)))
                .map_err(e)?;
            for row in rows {
                let (k, data) = row.map_err(e)?;
                // states sit on blocks: a row for a chunk with no blocks has nothing to sit on
                // (its row stays; a later change to that chunk rewrites it)
                if world.chunk(k).is_none() {
                    eprintln!("{}: chunk {:?} has states but no blocks: left out", cfg.name, k.0);
                    continue;
                }
                match ChunkStates::decode(&data) {
                    Ok(s) => world.put_states(k, s),
                    Err(err) => eprintln!("{}: chunk {:?} has a bad state blob ({err}): left out", cfg.name, k.0),
                }
            }
        }
        // a planet's tile starts on its first place, standing on the place's floor; any other world
        // starts on the ground under (0, 0)
        let on_place = cfg.tile.as_ref().filter(|t| t.planet.is_some()).and_then(|t| cfg.places.iter().find(|(s, _)| s.tile == t.at));
        let spawn = match on_place {
            Some((s, _)) => [s.at[0] as f32 + 0.5, s.at[1].saturating_add(s.floor).saturating_add(1) as f32, s.at[2] as f32 + 0.5],
            None => match world.ground(0, 0, cfg.bounds.hi[1] - 1) {
                Some(y) => [0.5, y as f32, 0.5],
                None => [0.5, 0.0, 0.5],
            },
        };
        let set: serde_json::Value = serde_json::from_str(&settings).unwrap_or_default();
        let ground = ground_of(&set, cfg.block_size);
        // entities: a new world takes its seed level (or an atlas tile's settings); a world
        // from before entities existed takes its stored settings once; then the spawn. The
        // mark, not the map, says whether a world was seeded: an emptied world stays empty.
        let mut reseeded = false;
        if meta("entities_seeded").is_none() {
            reseeded = true;
            let mut seed = if !fresh {
                seed_from_settings(&settings)
            } else if let Some(t) = &cfg.tile {
                vec![Component::Settings(Settings { json: t.settings().to_string() })]
            } else if let Some(folder) = &cfg.seed_world {
                folder.components()
            } else if let Some(level) = &cfg.seed {
                vox_core::level::entities(level)?
            } else {
                Vec::new()
            };
            // a planet's tile also takes the entities of the places on it, moved to where they are
            if let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
                for (shape, level) in cfg.places.iter().filter(|(s, _)| s.tile == t.at) {
                    seed.extend(place_components(shape, level));
                }
            }
            seed.push(Component::Spawn(Spawn { at: spawn, yaw: 0.0 }));
            ents.seed(seed);
            // a fresh world seeded from a folder takes the folder's scripts with its triggers (the
            // same choice as the entities above: a tile takes its own settings, not a folder)
            if fresh && cfg.tile.is_none() && let Some(folder) = &cfg.seed_world {
                for source in folder.scripts.values() {
                    scripts.add_script(source.as_bytes()).map_err(|e| format!("{}: a level's script: {e}", cfg.name))?;
                }
            }
        }
        // a planet's tile takes each place's agents once, marked by `agents::places::mark`. A tile seeded
        // just now has them in its seed (above); a tile seeded before the place had agents gets them
        // put here. A place with no agents gets no mark, so agents added to its folder later still
        // reach the tile. The puts and the marks are written together (`write_place_marks`, below).
        let mut place_marks: Vec<String> = Vec::new();
        if let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
            for (shape, level) in cfg.places.iter().filter(|(s, _)| s.tile == t.at) {
                let mark = crate::agents::places::mark(&shape.name);
                if meta(mark.as_str()).is_some() || !level.components().iter().any(|c| matches!(c, Component::Agent(_))) {
                    continue;
                }
                if !reseeded {
                    for c in place_components(shape, level).into_iter().filter(|c| matches!(c, Component::Agent(_))) {
                        let next = seq + 1;
                        match ents.put(next, now, "place".into(), None, None, c) {
                            Some(_) => seq = next,
                            None => {
                                // no id is left. The place is marked all the same: the agents put so
                                // far are kept, and putting the whole place again at the next open
                                // would double them. A missing agent is better than two of one.
                                eprintln!("{}: no entity id is left for place {}'s agents: the rest are not put", cfg.name, shape.name);
                                break;
                            }
                        }
                    }
                }
                place_marks.push(mark);
            }
        }
        // a world seeded from a level folder takes the folder's later changes to its settings and
        // portals at this open (the orbit's `down` and the yard's `home` portal reached worlds made
        // before them). The folder's hash is kept in meta: the same level changes nothing, so an
        // owner's later edit stands. Settings keys are set (other stored keys stay); a portal goes over
        // the stored one of its name, or is added. Nothing is removed, so a portal the owner deleted
        // comes back when the level changes. The first open after this change takes the level's keys
        // once, since no world has a hash yet. A world seeded just now is not synced (its hash is
        // written by the flush at the end of the start).
        // content-pack `required` (above) is computed before this sync, so a level that newly requires
        // packs takes effect one open later.
        let mut level_hash: Option<String> = None;
        let mut pending_level_hash: Option<String> = None;
        if cfg.tile.is_none()
            && let Some(folder) = &cfg.seed_world
        {
            let hash = level_hash_of(folder);
            if fresh {
                // a world seeded just now has this level already, so nothing is taken. Its hash is
                // written by the flush at the end of the start, with its entities and scripts.
                pending_level_hash = Some(hash);
            } else if meta("level_hash").as_deref() != Some(hash.as_str()) {
                let level_set: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&folder.settings_json()).unwrap_or_default();
                let held = ents.map.iter().find_map(|(id, (_, c))| match c {
                    Component::Settings(s) => Some((*id, s.json.clone())),
                    _ => None,
                });
                let (id, json) = match held {
                    Some((id, json)) => (Some(id), json),
                    None => (None, "{}".to_string()),
                };
                let mut taken_keys: Vec<String> = Vec::new();
                if let Some((json, keys)) = with_level_keys(&json, &level_set) {
                    // checked as a stored entity is at load: a merged value that is too big is not
                    // taken, or the next open would skip the whole Settings entity
                    let merged = Component::Settings(Settings { json });
                    if let Err(why) = merged.validate() {
                        eprintln!("{}: the level's settings can't be taken ({why}): they are not taken", cfg.name);
                    } else {
                        let next = seq + 1;
                        if ents.put(next, now, "level".into(), None, id, merged).is_some() {
                            seq = next;
                            taken_keys = keys;
                        } else {
                            eprintln!("{}: no entity id is left for the level's settings: they are not taken", cfg.name);
                        }
                    }
                }
                let mut taken_portals: Vec<String> = Vec::new();
                let mut claimed: HashSet<EntityId> = HashSet::new();
                for c in folder.components() {
                    let Component::Portal(p) = &c else { continue };
                    // the stored portal of this name; a second one of the same name takes a second stored one
                    let held = ents.map.iter().find_map(|(id, (_, s))| match s {
                        Component::Portal(q) if q.name == p.name && !claimed.contains(id) => Some(*id),
                        _ => None,
                    });
                    if let Some(id) = held {
                        claimed.insert(id);
                    }
                    let stored = held.and_then(|id| ents.map.get(&id)).map(|(_, s)| s.clone());
                    // the directory's key on a portal it gave one stays
                    let mut want = p.clone();
                    if let Some(Component::Portal(q)) = &stored {
                        want.key = q.key;
                    }
                    let want = Component::Portal(want);
                    if stored.as_ref() == Some(&want) {
                        continue;
                    }
                    if let Err(why) = want.validate() {
                        eprintln!("{}: the level's portal {} can't be taken ({why}): it is not taken", cfg.name, p.name);
                        continue;
                    }
                    let next = seq + 1;
                    if ents.put(next, now, "level".into(), None, held, want).is_some() {
                        seq = next;
                        taken_portals.push(p.name.clone());
                    } else {
                        eprintln!("{}: no entity id is left for the level's portal {}: it is not taken", cfg.name, p.name);
                    }
                }
                if !taken_keys.is_empty() || !taken_portals.is_empty() {
                    eprintln!("{}: the level changed: settings keys {taken_keys:?} and portals {taken_portals:?} taken", cfg.name);
                }
                level_hash = Some(hash);
            }
        }
        // a planet's tile puts its `planet` and `atlas` keys into its Settings entity on every open
        // (a stored one may be from an older planet). The change is an edit like any other: it takes
        // the next edit number and is logged, so the next flush writes it.
        if let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
            let held = ents.map.iter().find_map(|(id, (_, c))| match c {
                Component::Settings(s) => Some((*id, s.json.clone())),
                _ => None,
            });
            let (id, json) = match held {
                Some((id, json)) => (Some(id), json),
                None => (None, "{}".to_string()),
            };
            if let Some(json) = with_tile_keys(&json, t) {
                let next = seq + 1;
                if ents.put(next, now, "settings".into(), None, id, Component::Settings(Settings { json })).is_some() {
                    seq = next;
                }
            }
        }
        // the packs the settings name are opened here, before the world runs: a fetch may take
        // seconds, and a pack that cannot be loaded stops the world (signed-packs.md section 6)
        let opened_settings = settings_of(&ents);
        let packs = crate::signed_packs::open_world(
            cfg.signed_packs.as_deref(),
            cfg.official_key.as_ref(),
            cfg.directory_url.as_deref(),
            &opened_settings.to_string(),
            &cfg.name,
            &crate::signed_packs::HttpsFetcher { allow_loopback: cfg.signed_packs_allow_loopback },
        )?;
        // a pack's blocks join the palette at its end, after every id the world has, so no older id
        // moves (signed-packs.md section 7; block-catalogue P4.9). The world's block count follows,
        // and the far field's classes, which are indexed by id, are read again for the longer palette.
        let added = crate::signed_packs::add_block_names(&mut cfg.palette, &packs)?;
        // content packs take their ids above the base (vox_core::pack); signed packs' blocks take the
        // ids after the palette. One world can't have both yet: they would claim the same ids.
        if added > 0 && required.is_some() {
            return Err(format!("{}: can't start: a world can't use content packs and signed packs that add blocks together", cfg.name));
        }
        if added > 0 {
            world.kinds = cfg.palette.len() as u16;
        }
        if added > 0
            && let Some(text) = cfg.blocks_json.as_deref()
            && let Ok(classes) = vox_core::octree::Classes::from_palette(&cfg.palette, text)
        {
            cfg.far_classes = classes;
        }
        scripts.prune(&ents, &required.as_ref().map_or_else(Vec::new, |a| a.required_ids()));
        let mut props = props::PropLibrary::load(&cfg.props);
        // a required pack's props are accepted too, under the pack's name; a pack not required has none
        for (id, dir) in required.iter().flat_map(|a| &a.prop_folders) {
            props.add_pack(id, dir);
        }
        props.index_all(ents.map.iter().map(|(id, (_, c))| (*id, c)));
        let climate = match meta("climate").and_then(|c| serde_json::from_str::<Climate>(&c).ok()) {
            Some(c) if !fresh => c.sane(),
            _ => Climate::from_settings(set.get("weather"), ground),
        };
        let mut weather = weather_from(climate, &set, name_seed(&cfg.name), cfg.tile.as_ref(), cfg.sky.as_ref());
        catch_up_planet(&mut weather, cfg.tile.as_ref(), meta("saved_at").and_then(|s| s.parse::<u64>().ok()), now);
        // a Build names blocks of the world's palette; only defined blocks go in (no placeholder
        // reaches vox-art), and only blocks a Build can lay: the base blocks and the signed packs'
        // (not the shape variants: the palette has hundreds of them, and vox-art takes at most 255)
        let build_palette = match &required {
            Some(a) => vox_graph::entity::build_palette(&build_blocks(packs::defined_blocks(&a.merged), cfg.blocks_json.as_deref())),
            None => {
                let named: Vec<(String, u16)> = cfg.palette.iter().enumerate().filter_map(|(i, n)| Some((n.clone(), u16::try_from(i + 1).ok()?))).collect();
                vox_graph::entity::build_palette(&build_blocks(named, cfg.blocks_json.as_deref()))
            }
        };
        if build_palette.is_none() {
            eprintln!("{}: Build is refused: vox-art does not take this world's block names (at most 255 blocks)", cfg.name);
        }
        // the names by id (the merged palette, holes "", for a world with content packs) and their rules
        let names: &[String] = required.as_ref().map_or(&cfg.palette, |a| &a.merged.names);
        let block_ids = block_ids_of(names);
        let rules_json = required.as_ref().map_or(cfg.blocks_json.as_deref(), |a| Some(a.merged.blocks_json.as_str()));
        let pack_defs: Vec<serde_json::Value> = packs.iter().flat_map(|p| p.blocks.iter().cloned()).collect();
        // the light's rules come from the same merged palette and pack blocks as the simulation's, so
        // a lamp a content pack adds lights its room (built here, where the merge is known)
        let light_rules = light::RulesIn {
            clear: cfg.far_classes.clone(),
            palette: names.to_vec(),
            blocks_json: rules_json.map(str::to_string),
            packs: pack_defs.clone(),
        };
        let mut rules = sim::Rules::from_palette_with(names, rules_json, &pack_defs);
        // the packs' circuit parts and reaction rows join the base files in pack order; a pack row
        // that does not check refuses the open, while a bad base file only logs (signed-packs.md section 7)
        let circuit_base = cfg.circuits_json.as_deref().unwrap_or(NO_CIRCUITS);
        let merged_circuits = crate::signed_packs::merged_circuits(circuit_base, &packs)?;
        let (circuit_rules, circuit_scan) = circuit_rules_for(&cfg, merged_circuits.as_deref())?;
        let merged_reactions = crate::signed_packs::merged_reactions(cfg.reactions_json.as_deref(), &packs)?;
        let reaction_table = reaction_table_for(&cfg, merged_reactions.as_deref(), &rules)?;
        // fire's wet thresholds come from the table's fire rows (`sim::WET_OUT_ROW`), else the constants
        rules.take_wet_thresholds(&reaction_table);
        let mut reactions = reactions::Reactions::default();
        let presses = works::Presses::from_palette(&cfg.palette);
        // the agents' cost tables read the same names and rules the sim does
        // a planet's tile takes the merged agent files of the places on it (`agents::places`); a folder
        // world takes its seed's; any other world has none
        let agent_files = match (&cfg.seed_world, cfg.tile.as_ref().filter(|t| t.planet.is_some())) {
            (Some(l), _) => l.agents.clone(),
            (None, Some(t)) => {
                let named: Vec<(&str, [i32; 2], &vox_format::level::AgentFiles)> =
                    cfg.places.iter().map(|(s, l)| (s.name.as_str(), s.tile, &l.agents)).collect();
                crate::agents::places::tile_files(&named, t.at, &cfg.name)
            }
            (None, None) => Default::default(),
        };
        let mut agents = crate::agents::tick::AgentWorld::new(agent_files, names, rules_json, &cfg.palette, &cfg.name);
        // the agents' clock and rows, kept by the last flush; rows no agent uses go at the next one
        agents.load_saved(&db)?;
        let sim_seed = name_seed(&cfg.name);
        // a fire that was burning when the world closed goes on: its states are woken here (the
        // end ticks are compared with the saved sim tick, so they still read right). A woken fire
        // has no igniter (the account that lit it is not kept), so `may_burn` keeps it out of every
        // plot's cells: the conservative choice. With fire off nothing burns: the saved fires are
        // put out here, and the chunks are saved with the next flush.
        let mut burning = Vec::new();
        let mut charged = Vec::new();
        for k in world.state_chunks() {
            let Some(states) = world.states(k) else { continue };
            for (idx, kind, value) in states.iter() {
                if kind == Kind::Burning && value != 0 {
                    burning.push(cell_at(k, idx));
                } else if kind == Kind::Charged && value != 0 {
                    charged.push(cell_at(k, idx));
                }
            }
        }
        let mut flora = flora::Flora::new();
        build_flora(&mut flora, &ents, &cfg.name);
        let mut fire = sim::Fire::new();
        let mut state_dirty = HashSet::new();
        {
            // (a block scope: the closure borrows `rules`, which moves into the state below)
            let skips = rules.root_skips();
            for cell in burning {
                // a woken fire's neighbours may now react (snow under it melts, ice beside it melts)
                reactions.wake(cell);
                // a block that burns wakes as a block; a Burning state on a plant's anchor (the ground
                // under its root, which has no burn rule) wakes as a plant. Anything else is stale.
                if cfg.fire && rules.burn(world.get(cell)).is_some() {
                    fire.wake(cell, None);
                } else if cfg.fire && flora.plant_at_anchor(cell, &world, &cfg.palette, &skips).is_some() {
                    fire.wake_plant(cell, None);
                } else if world.set_state(cell, Kind::Burning, 0).is_ok() {
                    state_dirty.insert(ChunkKey::of(cell));
                }
            }
            // `Charged` is derived: a stored charge is cleared here, and the first circuit tick solves
            // from the sources again (block-catalogue.md, section 8, "Persistence"). The clear is
            // saved by the flush in `open`, so a charge does not come back on the next open either.
            for cell in charged {
                if world.set_state(cell, Kind::Charged, 0).is_ok() {
                    state_dirty.insert(ChunkKey::of(cell));
                }
            }
        }
        // the far-tile cache's identity of this config: the palette and the classes are final here, after
        // the packs have joined them, and nothing later changes them (`far::identity`)
        let far_id = cfg
            .tile
            .as_ref()
            .and_then(|t| t.planet.as_deref())
            .map_or(0, |p| far::identity(p, cfg.bounds, &cfg.places, &cfg.palette, &cfg.far_classes));
        let mut s = WorldState {
            agents,
            cfg,
            db,
            world,
            seq,
            players: HashMap::new(),
            watchers: HashMap::new(),
            watcher_interest: HashMap::new(),
            watcher_far: HashMap::new(),
            far: far::FarField::default(),
            far_events: None,
            far_id,
            borrowed: HashMap::new(),
            light: Default::default(),
            light_versions: HashMap::new(),
            light_cols: light::Columns::default(),
            relights: light::Relights::default(),
            light_rules: light_rules.clone(),
            light_sends: std::collections::VecDeque::new(),
            neighbour_chunks: HashMap::new(),
            border_dirty: HashSet::new(),
            asked: HashMap::new(),
            asked_at: Instant::now(),
            want_from: HashMap::new(),
            air: crate::air::Air::default(),
            // a placeholder: `Server::start` puts in the one it shares with the link task
            links: Arc::new(neighbours::Links::new(String::new(), None)),
            ghosts: ghosts::Book::default(),
            exporter: ghosts::Exporter::default(),
            offline_at: None,
            offline_logged: HashSet::new(),
            encoded: std::cell::RefCell::new(HashMap::new()),
            streamed_at: Instant::now(),
            dirty,
            state_dirty,
            pending_states: BTreeSet::new(),
            clear_state_table: false,
            log: Vec::new(),
            spawn,
            settings,
            started: Instant::now(),
            last_flush: Instant::now(),
            weather,
            weather_at: Instant::now(),
            keyframe_at: Instant::now(),
            plots: Vec::new(),
            party_of: HashMap::new(),
            snaps: None,
            snap_prev: None,
            snap_changed: HashSet::new(),
            snap_full: true,
            last_snapshot: Instant::now(),
            trips: None,
            objective: None,
            reached: false,
            goals: None,
            entities: ents,
            scripts,
            props,
            editors: None,
            editor_cache: HashMap::new(),
            owner_asks: None,
            owners: OwnerChecks::new(directory),
            portals: None,
            portal_routes: HashMap::new(),
            held: Vec::new(),
            doors_at: Instant::now(),
            limbo_at: Instant::now(),
            health_at: Instant::now(),
            refunds_due: Vec::new(),
            last_keyed_commit: None,
            rules_now: None,
            door_urls: None,
            remote: None,
            applied: set,
            settings_unsaved: false,
            build_palette,
            packs: required,
            builds: VecDeque::new(),
            last_build: None,
            kept_away: HashMap::new(),
            kept_away_order: VecDeque::new(),
            net: Net::default(),
            plan: None,
            plan_at: Instant::now(),
            fire,
            rules,
            flora,
            sim_tick,
            script_tick,
            sim_at: Instant::now(),
            sim_seed,
            sim_expose: HashMap::new(),
            sim_env_override: None,
            sim_logged_at: 0,
            snow: snow::SnowSweep::new(),
            snow_logged_at: 0,
            wet: wet::WetSweep::new(),
            wet_logged_at: 0,
            wet_refused: 0,
            decay: decay::DecaySweep::new(),
            water: water::Water::default(),
            water_rain_from: None,
            circuit_rules,
            circuit_scan,
            reaction_table,
            reactions,
            circuit_timers: circuit::Timers::default(),
            circuit_refused: 0,
            circuit_noted: false,
            presses,
            button_timers: std::collections::BTreeMap::new(),
            signed_packs: packs,
            opened_settings,
            script_tick_saved: script_tick,
            script_vm: crate::scripting::Vm::new(crate::scripting::WORLD_MEMORY).map_err(|e| format!("the world's script VM: {e}"))?,
            script_index: crate::triggers::Index::default(),
            script_mirror: std::collections::BTreeMap::new(),
            script_insts: std::collections::BTreeMap::new(),
            script_carry: Vec::new(),
            script_seen: std::collections::BTreeMap::new(),
            script_failures: std::collections::BTreeMap::new(),
            script_log_at: Instant::now(),
            script_unsaved: 0,
            script_buckets: Default::default(),
            script_after: Vec::new(),
            script_after_next: 0,
            script_failed_calls: 0,
            script_slow: std::collections::HashMap::new(),
            script_budget: SCRIPT_TICK_BUDGET,
            pack_binds_refused: 0,
            block_ids,
            pending_level_hash,
        };
        // the entities are the source of truth: where the stored settings differ from them, the
        // world takes the entities' (a change made while it was closed)
        s.refresh_from_entities();
        if !place_marks.is_empty() || level_hash.is_some() {
            s.write_place_marks(&place_marks, level_hash.as_deref())?;
        }
        if fresh || s.settings_unsaved || !s.state_dirty.is_empty() || s.scripts.changed() {
            s.flush()?;
        }
        // a start that changed the packs row (a pack added, removed, upgraded or required again)
        // saves it now, so a world that is closed before its first flush still keeps it
        if let Some(a) = &s.packs {
            let row = a.row()?;
            if s.db.query_row("SELECT value FROM meta WHERE key = 'packs'", [], |r| r.get::<_, String>(0)).ok().as_deref() != Some(row.as_str()) {
                s.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('packs', ?1)", [row]).map_err(e)?;
            }
        }
        if let Some(dir) = s.cfg.snapshots.clone() {
            let snaps = vox_format::Snapshots::new(SnapStore::open(&dir, s.cfg.snapshot_oxen.as_deref())?);
            let latest = snaps.latest().map_err(|e| format!("snapshots: {e}"))?;
            // the last snapshot is a base only if nothing happened after it, and only if it holds
            // entities (one from before them doesn't, so the next snapshot is whole); entities
            // seeded now are not in any snapshot yet. A world just converted to quarter-metre
            // blocks has the same edit number as its last snapshot but none of its zones: the
            // next snapshot is whole, or untouched zones would keep half-metre blocks in it
            let predates = latest.as_ref().is_some_and(|m| !m.entities);
            s.snap_full = latest.as_ref().is_none_or(|m| m.seq != s.seq) || fresh || predates || reseeded || converted.is_some();
            s.snap_prev = latest;
            s.snaps = Some(snaps);
        }
        s.rebuild_reactions()?;
        Ok(s)
    }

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

    /// Writes the entities waiting (the places' agents put at open among them), the places' agent
    /// marks (`agents::places::mark`), the level's hash (`level_hash`) and the edit number in one transaction, so a place's agents
    /// and its mark are saved together or not at all. Only the entities and the number are written
    /// here; the rest of the state follows at the next flush. Nothing is forgotten until the commit.
    fn write_place_marks(&mut self, marks: &[String], level_hash: Option<&str>) -> Result<(), String> {
        let e = |e: rusqlite::Error| e.to_string();
        let t = self.db.transaction().map_err(e)?;
        self.entities.write(&t)?;
        if let Some(h) = level_hash {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('level_hash', ?1)", [h]).map_err(e)?;
        }
        for m in marks {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, '1')", [m.as_str()]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [self.seq.to_string()]).map_err(e)?;
        t.commit().map_err(e)?;
        self.entities.written();
        Ok(())
    }

    pub(super) fn save(&mut self) {
        if let Err(e) = self.flush() {
            eprintln!("couldn't save the world: {e}");
        }
        if self.last_snapshot.elapsed() >= self.cfg.snapshot_every
            && let Err(e) = self.snapshot()
        {
            eprintln!("couldn't take a snapshot: {e}");
        }
    }

    /// Write changed chunks, their states, the edit log and the meta rows in one transaction.
    pub(super) fn flush(&mut self) -> Result<(), String> {
        self.last_flush = Instant::now();
        // a trigger state whose entity has gone is dropped here, so its row is deleted in this
        // transaction (scripting.md, Persistence)
        let required = self.packs.as_ref().map_or_else(Vec::new, |a| a.required_ids());
        self.scripts.prune(&self.entities, &required);
        // a burning fire keeps the sim tick moving, so it is written too (the tick is in the meta rows)
        if self.dirty.is_empty() && self.state_dirty.is_empty() && self.log.is_empty() && !self.entities.changed() && !self.scripts.changed() && !self.settings_unsaved && !self.clear_state_table && self.fire.is_empty() && self.script_tick == self.script_tick_saved && !self.agents.unsaved() && self.seq > 0 && self.pending_level_hash.is_none() {
            return Ok(());
        }
        let e = |e: rusqlite::Error| e.to_string();
        let t = self.db.transaction().map_err(e)?;
        // a restore empties the table first, in this transaction; the rows below (for the chunks
        // that still hold states) are written after it
        if self.clear_state_table {
            t.execute("DELETE FROM chunk_state", []).map_err(e)?;
        }
        // a planet's tile keeps an emptied chunk as a row: its ground is made again on every open,
        // so only a row can say the chunk is air. Other worlds drop an empty chunk's row.
        let keep_empty = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
        for &k in self.dirty.iter() {
            match self.world.chunk(k) {
                Some(c) if keep_empty || !c.is_empty() => {
                    t.execute(
                        "INSERT OR REPLACE INTO chunks(x, y, z, version, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![k.0[0], k.0[1], k.0[2], c.version, c.encode()],
                    )
                    .map_err(e)?;
                }
                _ => {
                    t.execute("DELETE FROM chunks WHERE x = ?1 AND y = ?2 AND z = ?3", params![k.0[0], k.0[1], k.0[2]])
                        .map_err(e)?;
                }
            }
        }
        // a chunk whose blocks changed is looked at too: a block change clears its states, so its
        // row may have to go. A chunk with no states has no row.
        let state_keys: HashSet<ChunkKey> = self.dirty.union(&self.state_dirty).copied().collect();
        for &k in state_keys.iter() {
            match self.world.states(k).filter(|s| !s.is_empty()) {
                Some(s) => {
                    t.execute(
                        "INSERT OR REPLACE INTO chunk_state(x, y, z, data) VALUES (?1, ?2, ?3, ?4)",
                        params![k.0[0], k.0[1], k.0[2], s.encode()],
                    )
                    .map_err(e)?;
                }
                None => {
                    t.execute("DELETE FROM chunk_state WHERE x = ?1 AND y = ?2 AND z = ?3", params![k.0[0], k.0[1], k.0[2]])
                        .map_err(e)?;
                }
            }
        }
        for (seq, at, player, account, c, old, new) in self.log.iter() {
            let (seq, at) = (*seq, *at);
            t.execute(
                "INSERT OR REPLACE INTO edits(seq, at, player, account, x, y, z, old, new) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![seq as i64, at as i64, player, account.map(|a| a as i64), c[0], c[1], c[2], old, new],
            )
            .map_err(e)?;
        }
        let palette = serde_json::to_string(&self.cfg.palette).map_err(|e| e.to_string())?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('palette', ?1)", [palette]).map_err(e)?;
        // the packs row goes with the chunks, in this transaction: a pack left out of the list
        // keeps its range, and the ids in the chunks never lose their meaning
        if let Some(p) = &self.packs {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('packs', ?1)", [p.row()?]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [self.seq.to_string()]).map_err(e)?;
        // a world seeded just now: its level's hash comes with the seed (`open`), so a crash before this
        // commit seeds it again rather than keeping the hash without the seed
        if let Some(h) = &self.pending_level_hash {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('level_hash', ?1)", [h.as_str()]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('sim_tick', ?1)", [self.sim_tick.to_string()]).map_err(e)?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('script_tick', ?1)", [self.script_tick.to_string()]).map_err(e)?;
        // the wall time of this save: a planet's tile catches up its weather over the time closed (`catch_up_planet`)
        let saved_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('saved_at', ?1)", [saved_at.to_string()]).map_err(e)?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('settings', ?1)", [self.settings.clone()]).map_err(e)?;
        self.entities.write(&t)?;
        self.scripts.write(&t)?;
        let agents_written = self.agents.write(&t)?;
        t.commit().map_err(e)?;
        // forget what was written only now: a failed write keeps it for the next flush
        self.dirty.clear();
        self.state_dirty.clear();
        self.clear_state_table = false;
        self.log.clear();
        self.pending_level_hash = None;
        self.entities.written();
        self.scripts.written();
        self.agents.written(agents_written);
        self.script_tick_saved = self.script_tick;
        self.settings_unsaved = false;
        Ok(())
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

    /// Makes the directory's portals the keyed portal entities: a changed one is replaced, a new
    /// one added, one the directory dropped removed. Each change takes a new edit number and is
    /// logged like an edit; the changes come back for everyone to be told.
    pub(super) fn reconcile_portals(&mut self, portals: &[serde_json::Value]) -> Vec<EntityChange> {
        let mut wanted: std::collections::BTreeMap<i64, Component> = std::collections::BTreeMap::new();
        let mut routes = HashMap::new();
        for v in portals {
            // a portal without a valid key (or doorway) is left out
            if let Some((key, c, route)) = entities::from_directory(v)
                && !wanted.contains_key(&key)
            {
                wanted.insert(key, c);
                routes.insert(key, route);
            }
        }
        // where each keyed portal leads (for travel and for a destination change), as the list says
        self.portal_routes = routes;
        let (have, stale) = self.entities.keyed_portals(&wanted);
        let at = now_unix();
        let mut changes = Vec::new();
        for id in stale {
            // the edit number is taken only once the change is made, so none is skipped
            let seq = self.seq + 1;
            let left = self.entities.map.get(&id).map(|(_, old)| entities::zone_key(old));
            if let Some(old) = self.entities.remove(seq, at, "directory".into(), None, id) {
                self.props.index_change(id, Some(&old), None);
                self.script_sync(id);
                self.seq = seq;
                // the zone it leaves is changed for the next snapshot
                self.snap_changed.extend(left);
                changes.push(EntityChange { seq, entity: id, component: None });
            }
        }
        for (key, c) in wanted {
            let held = have.get(&key).copied();
            if held.and_then(|id| self.entities.map.get(&id)).is_some_and(|(_, old)| *old == c) {
                continue;
            }
            let seq = self.seq + 1;
            // the zones it leaves and enters are changed for the next snapshot
            let left = held.and_then(|id| self.entities.map.get(&id)).map(|(_, old)| entities::zone_key(old));
            let was = held.and_then(|id| self.entities.map.get(&id)).map(|(_, old)| old.clone());
            // None only when the id counter is spent: this portal is then not placed
            if let Some(id) = self.entities.put(seq, at, "directory".into(), None, held, c.clone()) {
                self.props.index_change(id, was.as_ref(), Some(&c));
                self.script_sync(id);
                self.seq = seq;
                self.snap_changed.extend(left);
                self.snap_changed.insert(entities::zone_key(&c));
                changes.push(EntityChange { seq, entity: id, component: Some(c) });
            }
        }
        // the entities changed: an Objective or Settings is taken up here too (the editor's Put
        // and Remove, when they land, call this the same way)
        self.refresh_from_entities();
        changes
    }

    /// Takes the entities' word for the objective and for what the Settings entity sets (the
    /// ground, the climate, the sun), so that a change made while the world was closed, or by a
    /// restore, is what the world runs. Only a setting that changed is rebuilt: a weather change
    /// restarts the weather, a floor change moves the ground, and nothing else touches the
    /// running simulation.
    pub(super) fn refresh_from_entities(&mut self) {
        // the triggers follow the entities too: a restore replaces them all at once
        self.script_sync_all();
        // the plants follow the settings and the paints; snapshot restore comes here too, after the
        // blocks it replaced, which clears the plant cache with them
        build_flora(&mut self.flora, &self.entities, &self.cfg.name);
        let objective = objective_of(&self.entities);
        if objective != self.objective {
            // a new place to reach is reached afresh
            self.reached = false;
            self.objective = objective;
        }
        let set = settings_of(&self.entities);
        let weather_changed = set.get("weather") != self.applied.get("weather");
        let floor_changed = set.get("floor") != self.applied.get("floor");
        let sun_changed =
            set.get("sky") != self.applied.get("sky") || set.get("time") != self.applied.get("time");
        let ground = ground_of(&set, self.cfg.block_size);
        if weather_changed {
            let climate = Climate::from_settings(set.get("weather"), ground);
            self.weather = weather_from(climate, &set, name_seed(&self.cfg.name), self.cfg.tile.as_ref(), self.cfg.sky.as_ref());
        } else if floor_changed && let Some(w) = &mut self.weather {
            w.climate.ground = ground;
        }
        if sun_changed && let Some(w) = &mut self.weather {
            w.sun = sun_for(&set);
        }
        // a world with no air (weather "none") has no climate: a floor change touches nothing
        if weather_changed || (floor_changed && self.weather.is_some()) {
            // open reads the stored climate back, so it must follow the settings too (players'
            // changes to it are stored the same way, see `ToServer::Climate`). Going to no air
            // leaves no climate to keep, so the stored one goes.
            match self.weather.as_ref().and_then(|w| serde_json::to_string(&w.climate).ok()) {
                Some(j) => {
                    let _ = self.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('climate', ?1)", [j]);
                }
                None => {
                    let _ = self.db.execute("DELETE FROM meta WHERE key = 'climate'", []);
                }
            }
            self.send_weather();
        }
        // the stored settings now say what was applied, so the next opening doesn't take a
        // change that is already in the entities as news (and overwrite a player's climate)
        let settings = set.to_string();
        if settings != self.settings {
            self.settings = settings;
            self.settings_unsaved = true;
        }
        self.applied = set;
    }

    /// Sends entity changes to everyone here (players and watchers), in `Entities` messages.
    pub(super) fn broadcast_entities(&mut self, changes: Vec<EntityChange>) {
        for batch in entities::batches(changes) {
            self.broadcast(&ToClient::Entities(batch), None);
        }
    }

    /// The world as a newcomer gets it: welcome, chunks, every entity (nearest `from` first),
    /// ready, weather, who's here. The entities come before `Ready` so a client has them all
    /// when it is told the world is complete. False if they couldn't keep up.
    /// With `interest` (a client that streams by view), only the chunks within its view, nearest
    /// first; without, every chunk, as before.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_world(&self, tx: &mpsc::Sender<Message>, you: u32, name: &str, names: bool, from: [f32; 3], interest: Option<&mut Interest>) -> bool {
        // a client that streams is told the radius it was granted, so it drops chunks where this
        // world forgets them
        let settings = match &interest {
            Some(i) => {
                let mut s: serde_json::Value = serde_json::from_str(&self.settings_now()).unwrap_or_else(|_| serde_json::json!({}));
                s["view_radius"] = serde_json::json!(i.radius());
                // the world's rings, not the view's: a client's rings can change later (its far
                // field is switched on), and what it was granted must still cover them
                s["view_rings"] = serde_json::json!(self.limits().rings.min(vox_core::wire::MAX_VIEW_RINGS));
                s.to_string()
            }
            None => self.settings_now(),
        };
        let mut ok = Self::send_to(
            tx,
            &ToClient::Welcome {
                you,
                world: self.cfg.name.clone(),
                palette: self.cfg.palette.clone(),
                block_size: self.cfg.block_size,
                bounds: self.cfg.bounds,
                spawn: self.spawn,
                settings,
                name: name.to_string(),
                // the world's resolved packs, as the client checks what it fetched against them
                // (packs.rs `to_use`; the list was checked when the world opened)
                signed_packs: self.signed_packs.iter().map(crate::signed_packs::to_use).collect(),
            },
        );
        // the packs' id ranges come before any chunk, so a client knows what a pack id is before it
        // meshes one. A world with no required pack sends nothing, as before packs existed.
        if let Some(a) = &self.packs {
            let required = a.refs();
            if !required.is_empty() {
                ok &= Self::send_to(tx, &ToClient::Packs { required });
            }
        }
        // a client that streams gets the nearest chunks now and the rest paced (`stream_chunks`): a
        // whole view (a planet tile at 16 chunks is about 9,000 chunks, each with its light) would not
        // fit the connection's queue, and a client on a slow link was dropped as fallen behind
        let keys = match interest {
            Some(i) => {
                i.queue(self.world.chunk_keys());
                i.take_first(JOIN_CHUNKS)
            }
            None => self.world.keys(),
        };
        for k in keys {
            if let Some(m) = self.chunk_message(k) {
                // a chunk's light (protocol 18) and then its states (protocol 13) come right after it
                let light = self.chunk_light_message(k);
                let states = self.chunk_state_message(k);
                ok &= Self::send_chunk(tx, &m, light.as_ref(), states.as_ref());
            }
        }
        for batch in entities::batches(self.entities.all_from(from)) {
            ok &= Self::send_to(tx, &ToClient::Entities(batch));
        }
        ok &= Self::send_to(tx, &ToClient::Ready);
        if let Some(w) = &self.weather {
            ok &= Self::send_to(tx, &ToClient::Weather(Box::new(w.keyframe())));
        }
        for p in self.players.values() {
            // a witness comes as `WITNESS_NAME` and a ghost, as it is announced to the others (witness.md
            // section 4); watchers get no names at all, as before
            let name = if !names {
                String::new()
            } else if p.witness {
                WITNESS_NAME.to_string()
            } else {
                p.name.clone()
            };
            ok &= Self::send_to(tx, &ToClient::Joined { player: p.id, name, avatar: p.avatar.clone() });
            if p.witness {
                ok &= Self::send_to(tx, &ToClient::Ghost { player: p.id });
            }
        }
        ok
    }

    /// Someone watching without playing: the world and what happens in it, no names.
    pub(super) fn watch(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, view: Option<View>) {
        let bye = |why: &str| {
            let _ = tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: why.into() }).into()));
        };
        if protocol != PROTOCOL {
            return bye(&format!("this world speaks version {PROTOCOL}; please update"));
        }
        // a prepared crossing (ADR 0004 decision 1) opens a watcher link too, and the client cannot
        // mark it (no wire change): each player here may hold one on top of the viewers, so the cap
        // is max_watchers + max_players
        if self.watchers.len() >= self.cfg.max_watchers + self.cfg.max_players {
            return bye("too many watching; try again soon");
        }
        // no player has this number: the watcher's own poses never come back to it
        let from = self.spawn;
        // a watcher sees round the centre its view gives (a crossing being prepared watches round
        // its arrival; ADR 0004 decision 2), else round the spawn; it can't send another view to
        // move it. Interest holds the centre to the world's chunks and a radius round them.
        let centre = view.map_or_else(|| ChunkKey::of(from.map(|v| v.floor() as i32)), |v| v.centre);
        let mut interest = view.map(|v| Interest::new(View { centre, ..v }, self.limits(), self.cfg.bounds));
        let far = view.map(|v| FarInterest::new(View { centre, ..v }, self.limits(), self.far_bounds()));
        if self.send_world(&tx, u32::MAX, "", false, from, interest.as_mut()) {
            self.watchers.insert(conn, tx);
            if let Some(i) = interest {
                self.watcher_interest.insert(conn, i);
            }
            if let Some(f) = far {
                self.watcher_far.insert(conn, f);
            }
        }
    }

    /// A player's join (the tests' form; the event loop calls `join_as` with the admitted witness flag).
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn join(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, view: Option<View>) {
        self.join_as(conn, tx, protocol, name, avatar, account, arrive, view, false);
    }

    /// `join`, or a witness's join (`witness`, witness.md section 3). A witness is announced to the
    /// others as `WITNESS_NAME` and a ghost (section 4), asks the directory for no rights, and counts
    /// against `max_witnesses`, not `max_players`.
    /// It is set before anything else reads the player, so no one sees it come in as a player.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn join_as(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, view: Option<View>, witness: bool) {
        let bye = |why: &str| {
            let _ = tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: why.into() }).into()));
        };
        if protocol != PROTOCOL {
            return bye(&format!("this world speaks version {PROTOCOL}; please update"));
        }
        if witness {
            if self.witnesses_here() >= self.cfg.max_witnesses {
                return bye("too many witnesses here");
            }
        } else if self.players_here() >= self.cfg.max_players {
            return bye("the world is full");
        }
        let id = conn as u32;
        // a world with no sign-in takes the name as it comes (`connection::admit`), so it is made
        // fit to show here: blank, all spaces or all control characters all become `player <id>`
        let name = crate::connection::clean(&name, 24);
        // the ids from GHOST_ID_BASE up are this world's ghosts' (ghosts.rs), so a connection that high
        // is refused rather than sharing an id with one
        if id >= vox_core::neighbour::GHOST_ID_BASE {
            return bye("this world is full");
        }
        let name = if name.is_empty() { format!("player {id}") } else { name };
        // the view is centred on where they really start (a fresh client guesses before it knows
        // the spawn), so what joining sends is what is round them
        let from = arrive.unwrap_or(self.spawn);
        let centre = ChunkKey::of(from.map(|v| v.floor() as i32));
        let mut interest = view.map(|v| Interest::new(View { centre, ..v }, self.limits(), self.cfg.bounds));
        let far = view.map(|v| FarInterest::new(View { centre, ..v }, self.limits(), self.far_bounds()));
        let ok = self.send_world(&tx, id, &name, true, from, interest.as_mut());
        if !ok {
            return;
        }
        // a player in a damage world starts at full health, and is told before anyone hears of them
        // (health.md section g); a witness takes no damage (health.md, decisions for 0.5.0)
        let health = (!witness && self.damage_here()).then(|| vox_core::health::Health::full(self.started.elapsed().as_secs_f64()));
        if let Some(h) = health {
            let _ = Self::send_to(&tx, &ToClient::Health { hp: h.hp(), max: vox_core::health::MAX_HP });
        }
        let health_told = health.map_or(0, |h| h.hp());
        if witness {
            // the others learn of it under `WITNESS_NAME`, never its real name, and draw it as a ghost
            // (witness.md section 4); the real name goes to the log only
            self.broadcast(&ToClient::Joined { player: id, name: WITNESS_NAME.to_string(), avatar: avatar.clone() }, None);
            self.broadcast(&ToClient::Ghost { player: id }, None);
            audit(&name, account, &format!("joined at {}", at_text(from)));
        } else {
            self.broadcast(&ToClient::Joined { player: id, name: name.clone(), avatar: avatar.clone() }, None);
            eprintln!("{name} joined ({} here)", self.players_here() + 1);
        }
        let bucket = Bucket::new(self.cfg.edit_rate, self.cfg.edit_rate);
        // Where they start, as far as move checks go: a ticket's arrival point, or for someone
        // signed in without one the spawn (a signed-in player coming through a portal brings a
        // ticket). Guests, who can't get tickets, and worlds without sign-in take the first
        // position as it is.
        let mut moves = vox_core::moves::Moves::default();
        let now = self.started.elapsed().as_secs_f64();
        let start = arrive.or_else(|| (account.is_some() && !self.cfg.trust_moves).then_some(self.spawn));
        if let Some(at) = start {
            moves.start(at, now);
        }
        let voice = Bucket::new(MAX_VOICE_PER_SECOND, VOICE_BURST);
        let edits = Bucket::new(EDIT_RATE, EDIT_RATE);
        let fill_cells = Bucket::new(FILL_CELLS_PER_MINUTE as f32 / 60.0, MAX_FILL_CELLS as f32);
        let uses = Bucket::new(USES_PER_SECOND, USES_PER_SECOND);
        // the builds this account kept before it left, if it is signed in and left with some
        let kept = match account {
            Some(a) => self.take_away(a),
            None => VecDeque::new(),
        };
        // a Limbo's way on is woken as a player arrives, so its respawn (`limbo_step`, `Respawn`) finds
        // the world up rather than stopped: those trips are sent at once, with no hold
        if is_limbo(&self.applied)
            && let Some(url) = respawn_of(&self.applied).url
        {
            self.wake_on_host(&url);
        }
        self.players.insert(conn, Player { id, name: name.clone(), avatar, tx, at: start, moves, corrected_at: -1.0, bucket, voice, account, witness, witness_dropped: HashMap::new(), audit: None, reported_at: None, edits, fill_cells, uses, pending: None, pending_fill: None, clipboard: None, kept, doors: HashMap::new(), interest, far, last_rights: None, joined_at: now, auto_sent: false, fell: false, struck_told: None, last_pose: None, velocity: [0.0; 3], prepared: HashMap::new(), health, health_told, fall: vox_core::health::Fall::default(), dead: false, breath: vox_core::health::Breath::full(), blob: Vec::new(), pose_n: 0 });
        // a signed-in account that joins here for real is no ghost here any more (ghosts.rs): a crossing
        // does not show the same account twice
        if let Some(a) = account {
            self.ghosts_account_joined(a);
        }
        // their rights, after the world (so after `Welcome`). A signed-in account whose role is not
        // known is asked of the directory now, so the answer (`editor_answer`) comes soon.
        // a witness is no editor: no role is asked of the directory and no rights are sent
        if !witness {
            let ask = account.filter(|&a| self.role_of(a).is_none());
            if let (Some(a), Some(asks)) = (ask, &self.editors) {
                let _ = asks.try_send(Asking { conn, account: a });
            }
            self.send_rights(conn, false);
        }
    }

    /// The players here, not counting witnesses (witness.md section 3): what `max_players` and the
    /// logs count.
    pub(super) fn players_here(&self) -> usize {
        self.players.values().filter(|p| !p.witness).count()
    }

    /// The names of the players here, sorted, for the status page. Witnesses are not named there
    /// (witness.md section 3).
    pub(super) fn player_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.players.values().filter(|p| !p.witness).map(|p| p.name.clone()).collect();
        names.sort();
        names
    }

    /// The witnesses here, counted against `max_witnesses`.
    fn witnesses_here(&self) -> usize {
        self.players.values().filter(|p| p.witness).count()
    }

    /// Send `conn` on to `url`, arriving at `arrive` moving as `motion` (both in the arriving
    /// world's frame) through `frame`: with a ticket from the directory when there is one.
    #[allow(clippy::too_many_arguments)]
    fn send_on(&self, conn: u64, account: Option<u64>, tx: &mpsc::Sender<Message>, url: String, arrive: [f32; 3], motion: Motion, frame: Frame) {
        // (turned into the far frame it may have grown past a limit by rounding: held again)
        let motion = motion.sane(self.cfg.block_size);
        match (&self.trips, account) {
            (Some(trips), Some(account)) => {
                let trip = Trip { conn, account, to: url.clone(), arrive, motion, frame };
                if trips.try_send(trip).is_err() {
                    // the directory is far behind: go on without a ticket
                    let _ = Self::send_to(tx, &ToClient::Travel { url, ticket: None, arrive, motion, frame, packs: Vec::new() });
                }
            }
            // no directory here, or a guest: no ticket to be had
            _ => {
                let _ = Self::send_to(tx, &ToClient::Travel { url, ticket: None, arrive, motion, frame, packs: Vec::new() });
            }
        }
    }

    /// Send `conn` on to Limbo (`cfg.limbo`), arriving at its floor: a respawn from elsewhere, or a
    /// fall out of the world. Nothing when this world has no Limbo.
    fn to_limbo(&self, conn: u64, account: Option<u64>, tx: &mpsc::Sender<Message>) {
        if let Some(url) = self.cfg.limbo.clone() {
            self.send_on(conn, account, tx, url, [0.0; 3], Motion::still(0.0), Frame::SAME);
        }
    }

    /// In Limbo, sends on each player who has waited `auto_s` since joining and has not been sent
    /// yet (ADR 0008 decision 15). Looked at once a second, so it costs next to nothing between.
    fn limbo_step(&mut self) {
        if self.limbo_at.elapsed().as_secs_f32() < 1.0 {
            return;
        }
        self.limbo_at = Instant::now();
        if !is_limbo(&self.applied) {
            return;
        }
        let r = respawn_of(&self.applied);
        let Some(url) = r.url.clone() else { return };
        let now = self.started.elapsed().as_secs_f64();
        let due: Vec<(u64, Option<u64>, mpsc::Sender<Message>)> = self
            .players
            .iter()
            .filter(|(_, p)| !p.auto_sent && now - p.joined_at >= r.auto_s)
            .map(|(conn, p)| (*conn, p.account, p.tx.clone()))
            .collect();
        for (conn, account, tx) in due {
            // marked first: the trip is asked once, whatever the directory's answer
            if let Some(p) = self.players.get_mut(&conn) {
                p.auto_sent = true;
            }
            self.send_on(conn, account, &tx, url.clone(), r.arrive, Motion::still(r.yaw), Frame::SAME);
        }
    }

    /// Whether damage is on here: the world's `"damage": true`, and not a Limbo (a Limbo never
    /// hurts, whatever its settings say, health.md section b).
    fn damage_here(&self) -> bool {
        vox_core::health::damage_on(&self.applied) && !is_limbo(&self.applied)
    }

    /// Takes `n` half-hearts from a player. Nothing when damage is off here or they have no health.
    /// Sends nothing: `health_flush` sends the change once a tick, so a burst of hits is one message.
    /// At 0 they die, once (`health_died`).
    fn hurt(&mut self, conn: u64, n: u8) {
        if !self.damage_here() {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get_mut(&conn) else { return };
        // a dead player takes no more hits until they are back (health.md d.1): a second hit in the
        // same tick does not send them again
        if p.dead {
            return;
        }
        let Some(h) = p.health.as_mut() else { return };
        h.hurt(n, now);
        if h.hp() > 0 {
            return;
        }
        p.dead = true;
        self.health_died(conn);
    }

    /// A player at 0 half-hearts goes the way a fall out of the world goes: to Limbo where this
    /// world has one (health.md d.2), or back to the spawn where it has none, at full health (d.3).
    fn health_died(&mut self, conn: u64) {
        // the 0 goes out first, so the client shows it before the trip or the respawn (d.1)
        self.health_flush();
        if self.cfg.limbo.is_some() {
            if let Some(p) = self.players.get(&conn) {
                let (account, tx) = (p.account, p.tx.clone());
                self.to_limbo(conn, account, &tx);
            }
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let spawn = self.spawn;
        let Some(p) = self.players.get_mut(&conn) else { return };
        p.moves.start(spawn, now);
        p.at = Some(spawn);
        let _ = Self::send_to(&p.tx, &ToClient::Correct { at: spawn });
        p.fall.reset();
        p.dead = false;
        p.breath = vox_core::health::Breath::full();
        if let Some(h) = p.health.as_mut() {
            h.heal(vox_core::health::MAX_HP);
        }
        // back at full health: sent now, not at the next tick
        self.health_flush();
    }

    /// Gives `n` half-hearts back to a player, up to full. Nothing when damage is off here or they
    /// have no health. Sends nothing (see `hurt`).
    fn heal(&mut self, conn: u64, n: u8) {
        if !self.damage_here() {
            return;
        }
        if let Some(h) = self.players.get_mut(&conn).and_then(|p| p.health.as_mut()) {
            h.heal(n);
        }
    }

    /// Once a second: the heat hurts each player standing in it (`in_heat`, health.md section c), then
    /// the breath of each player with their head under water runs down (`Breath::step`), and each
    /// player regenerates (`Health::regen`: after a quiet time, then one half-heart a few seconds).
    /// Looked at once a second, as `limbo_step` is; each step counts as one second.
    fn health_step(&mut self) {
        if self.health_at.elapsed().as_secs_f32() < 1.0 {
            return;
        }
        self.health_at = Instant::now();
        if !self.damage_here() {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        // who is in heat is worked out first: a hurt can send someone to Limbo (`health_died`), which
        // changes `players`
        let mut hot = Vec::new();
        for (conn, p) in self.players.iter() {
            let Some(at) = p.at else { continue };
            if p.health.is_some() && in_heat(&self.world, &self.rules, &mut self.flora, &self.cfg.palette, at) {
                hot.push(*conn);
            }
        }
        for conn in hot {
            self.hurt(conn, vox_core::health::HEAT_PER_SECOND);
        }
        // the head cell is 0.9 of a player's height above the feet (health.md section c). A player
        // out of breath loses the same half-heart a second as one in heat.
        let mut drowning = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(at) = p.at else { continue };
            if p.health.is_none() {
                continue;
            }
            let head = [at[0].floor() as i32, (at[1] + vox_core::body::PLAYER_HEIGHT * 0.9).floor() as i32, at[2].floor() as i32];
            let wet = self.rules.is_water(self.world.get(head));
            if p.breath.step(wet, 1.0) {
                drowning.push(*conn);
            }
        }
        for conn in drowning {
            self.hurt(conn, vox_core::health::HEAT_PER_SECOND);
        }
        for p in self.players.values_mut() {
            if let Some(h) = p.health.as_mut() {
                h.regen(now);
            }
        }
    }

    /// Sends each player whose half-hearts changed since they were last told one `Health` message
    /// (health.md section g). Called every tick, so a player is sent at most one a tick.
    fn health_flush(&mut self) {
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(h) = p.health else { continue };
            let hp = h.hp();
            if hp == p.health_told {
                continue;
            }
            p.health_told = hp;
            if !Self::send_to(&p.tx, &ToClient::Health { hp, max: vox_core::health::MAX_HP }) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// The address a doorway leads to, as the level or the directory gives it. `Err` is where it
    /// leads when that isn't an address (here, a dungeon, a route the directory hasn't given or
    /// gave as nowhere).
    fn door_target(&self, p: &Portal) -> Result<String, doors::Dest> {
        match &p.to {
            Dest::Here { .. } => Err(doors::Dest::Here),
            Dest::Dungeon { .. } => Err(doors::Dest::Dungeon),
            Dest::Url { url, .. } => Ok(url.clone()),
            Dest::World { .. } | Dest::Pair { .. } => match p.key.and_then(|k| self.portal_routes.get(&k)) {
                None => Err(doors::Dest::Unrouted),
                Some(r) => match &r.url {
                    None => Err(doors::Dest::Nowhere),
                    Some(u) => Ok(u.clone()),
                },
            },
        }
    }

    /// Where a doorway leads, as far as this world knows ([`doors::Dest`]). An address on this
    /// host (`":7781"`, `"/w/<id>/ws"`) is asked of the host; one on another host is what the
    /// directory said of it (unknown until it has said).
    fn door_dest(&self, p: &Portal) -> doors::Dest {
        match self.door_target(p) {
            Ok(url) => self.url_dest(&url),
            Err(dest) => dest,
        }
    }

    /// Where an address leads, as `door_dest` says (the edges' and the way down's are asked this way too).
    fn url_dest(&self, url: &str) -> doors::Dest {
        if url.starts_with(':') || url.starts_with('/') {
            return doors::name_of(url).map_or(doors::Dest::Unrouted, doors::Dest::World);
        }
        let fresh = self.remote.as_ref().filter(|(at, _)| at.elapsed() < REMOTE_STALE);
        match fresh.and_then(|(_, ways)| ways.get(url)) {
            Some(r) => doors::Dest::Remote(*r),
            None => doors::Dest::Unrouted,
        }
    }

    /// Hands the directory the whole addresses the doorways here lead to, when they change, and
    /// has the rules fetched at once so the answer on them comes soon (see `WorldState::door_urls`).
    fn share_door_urls(&mut self) {
        let Some(shared) = self.door_urls.clone() else { return };
        let mut urls: Vec<String> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => self.door_target(p).ok(),
                _ => None,
            })
            .filter(|u| !u.starts_with(':') && !u.starts_with('/') && u.len() <= DOOR_URL_MAX)
            .collect();
        urls.sort();
        urls.dedup();
        urls.truncate(DOOR_URLS_MAX);
        let mut held = shared.lock().unwrap_or_else(|e| e.into_inner());
        if *held == urls {
            return;
        }
        *held = urls;
        drop(held);
        if let Some(rules_now) = &self.rules_now {
            rules_now.notify_one();
        }
    }

    /// The doorway a trip names: the portal entity with that name, when it leads to another world
    /// (`travel` says which). A doorway within this world is no trip, and neither is one whose way
    /// is not known yet.
    fn trip_door(&self, portal: &str) -> Option<Door> {
        self.entities.map.values().find_map(|(_, c)| match c {
            Component::Portal(p) if p.name == portal => self.travel_of(p).filter(|(url, _)| url.is_some()).map(|(url, arrive)| Door::from_portal(p, url, arrive)),
            _ => None,
        })
    }

    /// Sends `conn` through `door`, from `at` on `side` (the side they are on), moving as `motion`,
    /// once they are in the doorway (or a script has put them there). What the doorway shows decides
    /// whether it lets them through now (decision 4); a world still waking holds them (`held`).
    fn go_through(&mut self, conn: u64, door: &Door, at: [f32; 3], side: f32, motion: Motion) {
        let Some((account, tx)) = self.players.get(&conn).map(|p| (p.account, p.tx.clone())) else { return };
        let arrive = door.carry(at, side);
        let frame = door.frame(side);
        let url = door.url.clone().unwrap_or_default();
        let dest = self.entities.map.values().find_map(|(_, c)| match c {
            Component::Portal(p) if p.name == door.name => Some(self.door_dest(p)),
            _ => None,
        });
        let who = self.who(account);
        let state = dest.as_ref().map_or(DoorState::Unknown, |d| doors::state(d, who, self.cfg.directory.is_some(), self.cfg.ways.as_deref()));
        match (state, dest) {
            (DoorState::Waking, Some(doors::Dest::World(name))) => {
                let text = state.line(&door.name).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                self.held.retain(|h| h.conn != conn);
                self.held.push(Held { conn, name, door: door.name.clone(), sill: door.at, reach: HOLD_NEAR.max(door.size[0] * 0.5 + vox_core::in_blocks(1.0)), url, arrive, motion: motion.through(&frame), frame, since: Instant::now() });
            }
            (s, _) if !s.lets_through() => {
                let text = s.line(&door.name).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                // and the state itself, so the client stops waiting for an answer
                self.tell_door(conn, &door.name, s);
            }
            _ => self.send_on(conn, account, &tx, url, arrive, motion.through(&frame), frame),
        }
    }

    /// Who a player is, for what doorways show them.
    fn who(&self, account: Option<u64>) -> doors::Who {
        doors::Who { signed_in: account.is_some(), in_party: account.is_some_and(|a| self.party_of.contains_key(&a)) }
    }

    /// Every player near a doorway is told what it shows, when that changes (ADR 0004 decision
    /// 12). Run every [`DOOR_CHECK`].
    fn check_doors(&mut self) {
        self.share_door_urls();
        self.check_edge_doors();
        let near: Vec<(String, [f32; 3], doors::Dest)> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => Some((p.name.clone(), p.at, self.door_dest(p))),
                _ => None,
            })
            .collect();
        if near.is_empty() {
            return;
        }
        let sign_in = self.cfg.directory.is_some();
        let ways = self.cfg.ways.clone();
        let whos: HashMap<u64, doors::Who> = self.players.iter().map(|(c, p)| (*c, self.who(p.account))).collect();
        for (conn, p) in self.players.iter_mut() {
            let Some(at) = p.at else { continue };
            let who = whos[conn];
            for (name, door_at, dest) in &near {
                let d2: f32 = (0..3).map(|i| (at[i] - door_at[i]).powi(2)).sum();
                if d2 > DOOR_NEAR * DOOR_NEAR {
                    continue;
                }
                let state = doors::state(dest, who, sign_in, ways.as_deref());
                if p.doors.get(name) != Some(&state) {
                    p.doors.insert(name.clone(), state);
                    let _ = Self::send_to(&p.tx, &ToClient::DoorState { portal: name.clone(), state });
                }
            }
        }
    }

    /// Tell `conn` what the doorway called `door` shows now, and remember it as sent.
    fn tell_door(&mut self, conn: u64, door: &str, state: DoorState) {
        if let Some(p) = self.players.get_mut(&conn) {
            p.doors.insert(door.to_string(), state);
            let _ = Self::send_to(&p.tx, &ToClient::DoorState { portal: door.to_string(), state });
        }
    }

    /// A held player's wait is over without a way: told so (the crossing's name as `shown_name` gives it).
    fn give_up(&mut self, h: &Held, tx: &mpsc::Sender<Message>) {
        let text = DoorState::Unlinked.line(shown_name(&h.door)).unwrap_or_default();
        let _ = Self::send_to(tx, &ToClient::Notice { text });
        self.tell_door(h.conn, &h.door, DoorState::Unlinked);
    }

    /// Whether a held player has walked off their crossing (`send_held`). A doorway's reach is from its
    /// sill in any direction. The way down's is up and down only: the client holds the height while it
    /// waits, so a sideways drift is no walk-off. An edge's is across it, from where they stood: a walk
    /// along the edge is no walk-off. It is measured from the sill, not the edge's line, because a witness
    /// is not checked for its position and may cross from well off the line. No position is walked off.
    fn walked_off(&self, h: &Held, at: Option<[f32; 3]>) -> bool {
        let Some(at) = at else { return true };
        if h.door == "edge:down" {
            return (at[1] - h.sill[1]).abs() > h.reach;
        }
        if let Some(edge) = h.door.strip_prefix("edge:") {
            let axis = if matches!(edge, "east" | "west") { 0 } else { 2 };
            return (at[axis] - h.sill[axis]).abs() > h.reach;
        }
        (0..3).map(|i| (at[i] - h.sill[i]).powi(2)).sum::<f32>() > h.reach * h.reach
    }

    /// Where the crossing `key` (`edge:<side>` or `edge:down`) leads, as far as this world knows. None
    /// for no such crossing, or one this world has closed.
    fn edge_dest(&self, key: &str) -> Option<doors::Dest> {
        if key == "edge:down" {
            let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
            let (url, _) = down_of(&settings)?;
            return Some(self.url_dest(&url));
        }
        let edge = key.strip_prefix("edge:")?;
        let (_, d) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge)?;
        let next = self.cfg.tile.as_ref()?.next(*d)?;
        if !self.edge_open(edge) {
            return None;
        }
        Some(self.url_dest(&format!("/w/{}/ws", next.id())))
    }

    /// Tells a player again what a crossing shows once the world there is up. A crossing (an edge or
    /// the way down) is not a doorway in the entities, so `check_doors` never looks at it: after a walk
    /// off, its `Unlinked` would stay, and the client would read the next try as closed. Only an
    /// `Unlinked` is refreshed, and only to a state that lets through (open, or unknown with no host).
    fn check_edge_doors(&mut self) {
        let ways = self.cfg.ways.clone();
        let sign_in = self.cfg.directory.is_some();
        let mut tell: Vec<(u64, String, DoorState)> = Vec::new();
        for (conn, p) in self.players.iter() {
            let who = self.who(p.account);
            for (key, state) in p.doors.iter() {
                if *state != DoorState::Unlinked || !key.starts_with("edge:") {
                    continue;
                }
                let Some(dest) = self.edge_dest(key) else { continue };
                let now = doors::state(&dest, who, sign_in, ways.as_deref());
                if now.lets_through() {
                    tell.push((*conn, key.clone(), now));
                }
            }
        }
        for (conn, key, state) in tell {
            self.tell_door(conn, &key, state);
        }
    }

    /// Players held at a waking doorway (or an edge, or the way down): sent on once the world there
    /// is up, or told the way closed if it went away or took too long. A way that is up sends them
    /// on at once, even if they have walked off in the meantime: that is a world that came up on
    /// this tick, and the trip was asked for. Otherwise a player who walked off is no longer waiting,
    /// and is told so (the state the client needs to stop waiting is `Unlinked`, which it reads as
    /// no longer waiting; a doorway shows its true state again at the next check if still near).
    fn send_held(&mut self) {
        if self.held.is_empty() {
            return;
        }
        let ways = self.cfg.ways.clone();
        for h in std::mem::take(&mut self.held) {
            let Some(p) = self.players.get(&h.conn) else { continue };
            let (at, account, tx) = (p.at, p.account, p.tx.clone());
            let way = ways.as_deref().map_or(doors::Way::Running, |w| w.way(&h.name));
            if way == doors::Way::Running {
                self.send_on(h.conn, account, &tx, h.url, h.arrive, h.motion, h.frame);
                continue;
            }
            if self.walked_off(&h, at) {
                self.tell_door(h.conn, &h.door, DoorState::Unlinked);
                continue;
            }
            match way {
                // gone, or too long: the way is closed (told as the doorway's state too, which
                // ends the client's wait)
                doors::Way::Absent => self.give_up(&h, &tx),
                _ if h.since.elapsed() >= HOLD_MOST => self.give_up(&h, &tx),
                // stopped: its start failed, or nothing has woken it since. Woken again (the host lets a
                // wake through only now and then, so asking each second costs next to nothing)
                doors::Way::Stopped => {
                    if let Some(w) = ways.as_deref() {
                        w.wake(&h.name);
                    }
                    self.held.push(h);
                }
                _ => self.held.push(h),
            }
        }
    }

    /// Sends `conn` on by a way that is not a doorway (`portal` is `edge:<side>` or `edge:down`) to
    /// `url`, as `go_through` does for a doorway: a world that is up takes them at once; a stopped
    /// one is woken, and a starting one (or one just woken) holds them at `sill` (`Held`, `reach`
    /// blocks) until it is up, told as the doorway's state `Waking` so the client waits. A world
    /// that is absent here, or an address on another host, is sent on as it always was.
    fn cross(&mut self, conn: u64, portal: &str, (sill, reach): ([f32; 3], f32), (url, arrive, motion, frame): (String, [f32; 3], Motion, Frame)) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        let name = local_name(&url);
        let ways = self.cfg.ways.clone();
        let way = match (name.as_deref(), ways.as_deref()) {
            (Some(name), Some(ways)) => match ways.way(name) {
                doors::Way::Stopped => {
                    ways.wake(name);
                    doors::Way::Starting
                }
                way => way,
            },
            _ => doors::Way::Running,
        };
        match name {
            Some(name) if way == doors::Way::Starting => {
                let text = DoorState::Waking.line(shown_name(portal)).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                self.tell_door(conn, portal, DoorState::Waking);
                self.held.retain(|h| h.conn != conn);
                self.held.push(Held { conn, name, door: portal.to_string(), sill, reach, url, arrive, motion, frame, since: Instant::now() });
            }
            _ => self.send_on(conn, account, &tx, url, arrive, motion, frame),
        }
    }

    /// Off this tile's `edge` (`east`, `west`, `south`, `north`) onto the next tile of the
    /// atlas, if there is one that way and they're really at that edge: they come out at the
    /// same place on the map, just inside the next tile, standing on its ground.
    fn over_edge(&mut self, conn: u64, edge: &str, motion: Motion) {
        let Some((_, d)) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        let witness = p.witness;
        let b = self.cfg.bounds;
        let (lo, hi) = ([b.lo[0] as f32, b.lo[2] as f32], [b.hi[0] as f32, b.hi[2] as f32]);
        let near = match d {
            [1, 0] => at[0] >= hi[0] - THROUGH_SLACK,
            [-1, 0] => at[0] <= lo[0] + THROUGH_SLACK,
            [0, 1] => at[2] >= hi[1] - THROUGH_SLACK,
            _ => at[2] <= lo[1] + THROUGH_SLACK,
        };
        if !self.cfg.trust_moves && !witness && !near {
            return;
        }
        let Some((url, arrive, frame)) = self.edge_way(edge, at) else { return };
        // an edge is a whole side: a held player is held until they step EDGE_HOLD_NEAR across it from
        // where they stood (the client does not pin them there, as it does at the bottom)
        self.cross(conn, &format!("edge:{edge}"), (at, EDGE_HOLD_NEAR), (url, arrive, motion, frame));
    }

    /// The crossing off this tile's `edge` from `at`: the next tile's address, the arrival point on it
    /// (the same place on the map, a step inside, on its ground) and the frame between the tiles. None
    /// when there is no tile that way, or the edge is closed.
    fn edge_way(&self, edge: &str, at: [f32; 3]) -> Option<(String, [f32; 3], Frame)> {
        let tile = self.cfg.tile.as_ref()?;
        let (_, d) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge)?;
        let next = tile.next(*d)?;
        if !self.edge_open(edge) {
            return None;
        }
        let b = self.cfg.bounds;
        let (lo, hi) = ([b.lo[0] as f32, b.lo[2] as f32], [b.hi[0] as f32, b.hi[2] as f32]);
        // a step (a metre) inside the next tile
        let t = vox_core::terrain::TILE as f32;
        let step = vox_core::in_blocks(1.0);
        let mut x = (at[0] - d[0] as f32 * t).clamp(lo[0] + step, hi[0] - step);
        let mut z = (at[2] - d[1] as f32 * t).clamp(lo[1] + step, hi[1] - step);
        if !x.is_finite() || !z.is_finite() {
            (x, z) = (0.5, 0.5);
        }
        let ground = next.height(x.floor() as i32, z.floor() as i32).max(vox_core::terrain::SEA) + 1;
        // the tiles share the map's heights and lie a tile apart: moved, not turned
        let frame = Frame::moved([-(d[0] as f32) * t, 0.0, -(d[1] as f32) * t]);
        Some((format!("/w/{}/ws", next.id()), [x, ground as f32, z], frame))
    }

    /// Off the bottom of this world (`edge:down`, ADR 0004 decision 8): the settings name the world
    /// below and the height there (`"down": {"url", "y"}`), and you arrive over the same place,
    /// still falling. Only near the bottom, unless this world takes positions on trust.
    fn over_down(&mut self, conn: u64, motion: Motion) {
        let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
        let Some((url, y)) = down_of(&settings) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        let witness = p.witness;
        if !at.iter().all(|v| v.is_finite()) {
            return;
        }
        let near = at[1] <= self.cfg.bounds.lo[1] as f32 + DOWN_SLACK.max(THROUGH_SLACK);
        if !self.cfg.trust_moves && !witness && !near {
            return;
        }
        let (arrive, frame) = down_way(y, at);
        // a falling player is held at the bottom, a block above it (`hold_for_answer` in the client),
        // so the hold's reach must cover the whole drop from the sill to there, and a walk-off from it;
        // a hold dropped mid-fall would send the crossing nowhere
        let reach = (at[1] - self.cfg.bounds.lo[1] as f32).max(0.0) + HOLD_NEAR;
        self.cross(conn, "edge:down", (at, reach), (url, arrive, motion.through(&frame), frame));
    }

    /// Tells each player who is about to reach a crossing to prepare it (ADR 0004 decision 1): a
    /// doorway with an address, an open atlas edge, or the way down, at most [`PREPARE_SECS`] away at
    /// their pace. The destination on this host is woken too, if it is stopped. Run with the door
    /// checks, once a second.
    fn check_prepare(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
        let down = down_of(&settings);
        let b = self.cfg.bounds;
        // doorways with an address they would be taken to (not a dungeon: that needs a ticket)
        let crossings: Vec<(String, String, Door)> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => {
                    let (url, arrive) = self.travel_of(p)?;
                    let url = url.filter(|u| !u.starts_with("dungeon:"))?;
                    Some((p.name.clone(), url.clone(), Door::from_portal(p, Some(url), arrive)))
                }
                _ => None,
            })
            .collect();
        // (player, what it is, the address, the frame), for those due now
        let mut orders: Vec<(u64, String, String, Frame)> = Vec::new();
        for (conn, p) in self.players.iter() {
            let Some(at) = p.at else { continue };
            if !at.iter().all(|v| v.is_finite()) {
                continue;
            }
            // a pose more than a second old says nothing about where they are heading now
            let v = match p.last_pose {
                Some((_, t)) if now - t <= POSE_STALE => p.velocity,
                _ => [0.0; 3],
            };
            let mut due: Vec<(String, String, Frame)> = Vec::new();
            for (name, url, door) in &crossings {
                let side = if door.side_of(at) < 0.0 { -1.0 } else { 1.0 };
                let across = if door.along_x { at[2] - door.at[2] } else { at[0] - door.at[0] };
                if across.abs() > door.size[0] * 0.5 + PREPARE_SIDE {
                    continue;
                }
                let normal = if door.along_x { v[0] } else { v[2] };
                let eta = seconds_to(door.side_of(at).abs(), on_foot(-side * normal));
                if eta.is_some_and(|s| s < PREPARE_SECS) {
                    due.push((format!("portal:{name}"), url.clone(), door.frame(side)));
                }
            }
            // the atlas's open edges: the line of the tile's edge, a whole side
            if self.cfg.tile.is_some() {
                for (edge, d) in vox_core::terrain::EDGES {
                    let (dist, closing) = match d {
                        [1, 0] => (b.hi[0] as f32 - at[0], v[0]),
                        [-1, 0] => (at[0] - b.lo[0] as f32, -v[0]),
                        [0, 1] => (b.hi[2] as f32 - at[2], v[2]),
                        _ => (at[2] - b.lo[2] as f32, -v[2]),
                    };
                    let eta = seconds_to(dist, on_foot(closing));
                    if eta.is_some_and(|s| s < PREPARE_SECS)
                        && let Some((url, _, frame)) = self.edge_way(edge, at)
                    {
                        due.push((format!("edge:{edge}"), url, frame));
                    }
                }
            }
            // the way down: the bottom of the world, falling at the fall's speed
            if let Some((url, y)) = &down {
                let eta = seconds_to(at[1] - b.lo[1] as f32, -v[1]);
                if eta.is_some_and(|s| s < PREPARE_SECS) {
                    let (_, frame) = down_way(*y, at);
                    due.push(("edge:down".into(), url.clone(), frame));
                }
            }
            orders.extend(due.into_iter().map(|(key, url, frame)| (*conn, key, url, frame)));
        }
        for (conn, key, url, frame) in orders {
            let Some(p) = self.players.get_mut(&conn) else { continue };
            if p.prepared.get(&key).is_some_and(|t| t.elapsed() < PREPARE_EVERY) {
                continue;
            }
            p.prepared.insert(key, Instant::now());
            let _ = Self::send_to(&p.tx, &ToClient::Prepare { url: url.clone(), ticket: None, frame, packs: Vec::new() });
            self.wake_on_host(&url);
        }
    }

    /// Starts the world at `url` when it is on this host and stopped (`Ways::wake`), so its start
    /// hides behind the approach (ADR 0004 decision 1). Nothing for an address on another host, or
    /// with no host to ask.
    fn wake_on_host(&self, url: &str) {
        let Some(ways) = self.cfg.ways.as_deref() else { return };
        let Some(name) = local_name(url) else { return };
        if ways.way(&name) == doors::Way::Stopped {
            ways.wake(&name);
        }
    }

    /// Is this tile's `edge` open? An edge the Settings entity no longer lists is closed; a world
    /// whose settings say nothing about edges stays open, as every world was before this rule.
    pub(super) fn edge_open(&self, edge: &str) -> bool {
        let closed = serde_json::from_str::<serde_json::Value>(&self.settings_now())
            .ok()
            .and_then(|s| s["atlas"]["edges"].as_array().map(|e| !e.iter().any(|x| x.as_str() == Some(edge))))
            .unwrap_or(false);
        !closed
    }

    /// Marks chunk `k` changed by an edit: saved at the next flush, and when it lies in a planet tile's
    /// margin, or in a rectangle a neighbour asked for (`want_in`), sent to the neighbours at the next
    /// tick (`send_border_edits`).
    pub(super) fn mark_dirty(&mut self, k: ChunkKey) {
        self.dirty.insert(k);
        if self.planet_tile().is_some() && (!margin_dirs(k).is_empty() || self.want_from.values().any(|r| in_want(*r, k))) {
            self.border_dirty.insert(k);
        }
    }

    /// This world's tile, when it is a planet's: only then are its margins and borders in use.
    pub(super) fn planet_tile(&self) -> Option<&vox_core::terrain::Tile> {
        self.cfg.tile.as_ref().filter(|t| t.planet.is_some())
    }

    /// Chunk `k` of this tile as a border chunk: its key in map chunk coordinates, its version, and
    /// its data. Air (or a chunk not in the world) has no data, which tells the neighbour to empty
    /// its copy.
    fn border_chunk(&self, at: [i32; 2], k: ChunkKey) -> vox_core::neighbour::BorderChunk {
        let c = self.world.chunk(k);
        let data = c.filter(|c| !c.is_empty()).map(|c| c.encode()).unwrap_or_default();
        vox_core::neighbour::BorderChunk { key: map_key(at, k), version: c.map_or(0, |c| c.version), data }
    }

    /// Queues the margin chunks `keys` to the neighbours they face, as borders (a corner chunk faces
    /// two), and each chunk to the neighbours whose asked rectangle holds it (`want_in`). `only` names
    /// one neighbour (a link that just came up); None sends to every neighbour. Queued with the links,
    /// so the order is kept and a neighbour not linked yet gets them later.
    fn send_borders(&self, keys: impl IntoIterator<Item = ChunkKey>, only: Option<&str>) {
        let Some(tile) = self.planet_tile() else { return };
        let mut to: HashMap<String, Vec<vox_core::neighbour::BorderChunk>> = HashMap::new();
        for k in keys {
            // a neighbour both ways is sent the chunk once
            let mut ids: Vec<String> = margin_dirs(k).into_iter().filter_map(|d| tile.next(d)).map(|n| n.id()).collect();
            ids.extend(self.want_from.iter().filter(|(_, r)| in_want(**r, k)).map(|(id, _)| id.clone()));
            ids.sort();
            ids.dedup();
            for id in ids {
                if only.is_some_and(|o| o != id) {
                    continue;
                }
                to.entry(id).or_default().push(self.border_chunk(tile.at, k));
            }
        }
        for (id, chunks) in to {
            for b in neighbours::split_border(tile.at, chunks) {
                // false: not a neighbour now, so there is nothing to send it to
                self.links.send_border(&id, b);
            }
        }
    }

    /// The margin chunks edited since the last tick go to the neighbours they face.
    fn send_border_edits(&mut self) {
        if self.border_dirty.is_empty() {
            return;
        }
        let keys: Vec<ChunkKey> = self.border_dirty.drain().collect();
        self.send_borders(keys, None);
    }

    /// The keys of the saved chunks in `rect` (this tile's own keys, both ends inclusive): what a
    /// neighbour that asks for `rect` is sent (`want_in`). Parameterised, as `margin_rows`.
    fn rect_rows(&self, rect: [[i32; 2]; 2]) -> Result<Vec<ChunkKey>, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut q = self
            .db
            .prepare("SELECT x, y, z FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4")
            .map_err(e)?;
        let rows = q
            .query_map(params![rect[0][0], rect[0][1], rect[1][0], rect[1][1]], |r| Ok(ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?])))
            .map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)
    }

    /// A `Want` a linked neighbour sent (neighbours.rs): the rectangle of this tile's chunks it asks
    /// for, and so the edits in it are sent to it as they are made (planet-edges E4d). A `Want` with no
    /// rectangle clears the last one. The sender must be the tile across one of this tile's edges, as
    /// the link names it, and `wants::sane` checks the rectangle; a refused `Want` is logged and changes
    /// nothing. A new rectangle sends the edits in it that are already made, saved or not yet saved.
    pub(super) fn want_in(&mut self, from: String, want: vox_core::neighbour::Want) {
        let Some(tile) = self.planet_tile().cloned() else {
            return eprintln!("{}: a want from {from} dropped: this world is not a planet's tile", self.cfg.name);
        };
        let named = vox_core::terrain::EDGES.iter().any(|(_, d)| tile.next(*d).is_some_and(|n| n.id() == from && n.at == want.from));
        if !named {
            return eprintln!("{}: a want from {from} dropped: it is not a neighbour's tile", self.cfg.name);
        }
        if want.rect.is_none() {
            self.want_from.remove(&from);
            return;
        }
        let Some(rect) = wants::sane(&want, want.from, &tile) else {
            return eprintln!("{}: a want from {from} dropped: its rectangle is not one this tile can send", self.cfg.name);
        };
        if self.want_from.get(&from) == Some(&rect) {
            return;
        }
        self.want_from.insert(from.clone(), rect);
        let mut keys: HashSet<ChunkKey> = match self.rect_rows(rect) {
            Ok(rows) => rows.into_iter().collect(),
            Err(err) => {
                eprintln!("{}: couldn't read the chunks {from} asked for: {err}", self.cfg.name);
                HashSet::new()
            }
        };
        keys.extend(self.dirty.iter().copied().filter(|k| in_want(rect, *k)));
        self.send_borders(keys, Some(&from));
    }

    /// The keys of the saved chunks in a planet tile's margins (the `chunks` table's rows there).
    fn margin_rows(&self) -> Result<Vec<ChunkKey>, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut q = self
            .db
            .prepare("SELECT x, y, z FROM chunks WHERE (x BETWEEN ?1 AND ?2) OR (x BETWEEN ?3 AND ?4) OR (z BETWEEN ?1 AND ?2) OR (z BETWEEN ?3 AND ?4)")
            .map_err(e)?;
        let rows = q.query_map(params![12, 15, -16, -13], |r| Ok(ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]))).map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)
    }

    /// A neighbour's link came up (neighbours.rs). If it is the tile across one of our edges, the
    /// edited chunks in the margin facing it go to it: the saved ones and any not saved yet.
    pub(super) fn link_up(&mut self, id: String) {
        eprintln!("{}: link up with {id}", self.cfg.name);
        // a new link starts from nothing: the neighbour holds none of this tile's players yet (ghosts.rs)
        self.exporter.forget_link(&id);
        // nothing is asked of it until `want_step` asks again on its next step. The edits kept from
        // the old rectangle go now: with nothing asked, `want_step` would not forget them.
        self.asked.remove(&id);
        let dirs: Vec<[i32; 2]> = match self.planet_tile() {
            Some(t) => vox_core::terrain::EDGES.iter().map(|&(_, d)| d).filter(|&d| t.next(d).is_some_and(|n| n.id() == id)).collect(),
            None => Vec::new(),
        };
        for d in dirs {
            self.forget_unasked(d, None);
        }
        if self.planet_tile().is_none() {
            return;
        }
        let mut keys: HashSet<ChunkKey> = self.dirty.iter().copied().collect();
        match self.margin_rows() {
            Ok(rows) => keys.extend(rows),
            Err(err) => eprintln!("{}: couldn't read the margins to send to {id}: {err}", self.cfg.name),
        }
        self.send_borders(keys, Some(&id));
    }

    /// A border a linked neighbour sent (neighbours.rs), or a neighbour's margin read from its
    /// database (`read_offline`). Its chunks become this tile's ground past the shared edge (the
    /// `borrowed` chunks, over the generated ground) once they pass: the sender is the tile across an
    /// open edge, the chunk lies in its margin facing this tile, and it lands just outside this tile's
    /// own bounds (within 4 chunks), or it lies in the rectangle this tile asked the sender for
    /// (`want_step`). Anything else is dropped with a log, never a panic.
    pub(super) fn border_in(&mut self, from: String, border: vox_core::neighbour::Border) {
        let Some(tile) = self.planet_tile().cloned() else {
            return eprintln!("{}: a border from {from} dropped: this world is not a planet's tile", self.cfg.name);
        };
        // the directions from this tile to the sender (two when a planet is two tiles across)
        let sides: Vec<[i32; 2]> = vox_core::terrain::EDGES
            .iter()
            .map(|(_, d)| *d)
            .filter(|d| tile.next(*d).is_some_and(|n| n.id() == from && n.at == border.from))
            .collect();
        if sides.is_empty() {
            return eprintln!("{}: a border from {from} dropped: it is not a neighbour's tile", self.cfg.name);
        }
        let c = i64::from(vox_core::world::CHUNK);
        let span = i64::from(tile.planet.as_ref().map_or(1, |p| p.size[0])) * c;
        let (sx0, sz0) = (i64::from(border.from[0]) * c, i64::from(border.from[1]) * c);
        let (ox, oz) = (i64::from(tile.at[0]) * c, i64::from(tile.at[1]) * c);
        let mut changed = Vec::new();
        let (mut dropped, mut over_cap) = (0usize, 0usize);
        // the chunk rows this tile has: nothing above or below them can ever be wanted
        let rows = chunk_y(self.cfg.bounds);
        // what this tile asked the sender for, in the sender's own keys (`wants::from_map` undoes the
        // map keys' wrap); None when it asked for nothing
        let asked = self.asked.get(&from).map(|r| wants::from_map(*r, border.from, tile.planet.as_ref().map(|p| p.size[0])));
        for bc in border.chunks {
            if !rows.contains(&bc.key[1]) {
                dropped += 1;
                continue;
            }
            // the chunk in the sender's own keys: in its margin facing us, which is the side we are
            // on from it, turned round
            let (sx, sz) = (wrap(i64::from(bc.key[0]) - sx0, span), i64::from(bc.key[2]) - sz0);
            let facing = sides.iter().any(|d| in_margin([-d[0], -d[1]], [sx, sz]));
            // a chunk the receiver asked for (`want_step`) is the rectangle's to say, not the margin's
            let asked_here = asked.is_some_and(|r| in_rect(r, [sx, sz]));
            // the chunk in this tile's keys, nearest copy across the wrap, just outside its bounds
            let (kx, kz) = (wrap(i64::from(bc.key[0]) - ox, span), i64::from(bc.key[2]) - oz);
            let near = |v: i64| (-20..=19).contains(&v);
            let outside = |v: i64| !(-16..=15).contains(&v);
            // and along the edge it must stay within the sender's own tile (a north neighbour can't
            // speak for the diagonal tile's ground)
            let own = |v: i64| (-16..=15).contains(&v);
            let along = sides.iter().all(|d| if d[0] != 0 { own(sz) } else { own(sx) });
            let fits = if asked_here {
                // the rectangle is the near part, and both axes stay on the sender's own tile
                own(sx) && own(sz)
            } else {
                facing && along && near(kx) && near(kz) && (outside(kx) || outside(kz))
            };
            if !fits {
                dropped += 1;
                continue;
            }
            let key = ChunkKey([kx as i32, bc.key[1], kz as i32]);
            // the same chunk again (a reconnect, or the offline read every minute) changes nothing:
            // checked before decoding, which is the costly part
            if self.neighbour_chunks.get(&key).is_some_and(|old| old.version == bc.version) {
                continue;
            }
            // empty data is air: the neighbour emptied the chunk
            let chunk = if bc.data.is_empty() {
                let mut air = Chunk::filled(0);
                air.version = bc.version;
                air
            } else {
                match Chunk::decode(&bc.data, bc.version) {
                    Ok(chunk) => chunk,
                    Err(err) => {
                        dropped += 1;
                        eprintln!("{}: a chunk from {from} is garbled and was dropped: {err}", self.cfg.name);
                        continue;
                    }
                }
            };
            if self.neighbour_chunks.len() >= NEIGHBOUR_CHUNKS_MOST && !self.neighbour_chunks.contains_key(&key) {
                over_cap += 1;
                continue;
            }
            self.encoded.borrow_mut().remove(&key);
            self.neighbour_chunks.insert(key, chunk.clone());
            self.borrowed.insert(key, Some(chunk));
            changed.push(key);
        }
        if dropped > 0 {
            eprintln!("{}: {dropped} chunk(s) from {from} were not in the margin facing this tile or in the rectangle it asked for, and were dropped", self.cfg.name);
        }
        if over_cap > 0 {
            eprintln!("{}: {over_cap} chunk(s) from {from} dropped: {NEIGHBOUR_CHUNKS_MOST} neighbours' chunks are kept at most", self.cfg.name);
        }
        // a view that was sent the old ground is sent the new one
        for k in changed {
            for i in self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut()) {
                i.resend(k);
            }
        }
    }

    /// Asks each linked neighbour for the chunks past its edge that this tile's views reach
    /// (planet-edges E4c). At most once a second: the union of the views' squares in the neighbour's
    /// region, rounded out and clamped to it (`wants.rs`), sent as a `Want` in map keys when it
    /// differs from what was last asked. A changed rectangle forgets what it no longer holds
    /// (`forget_unasked`). A neighbour whose link is down is not asked; its `asked` entry stays, for
    /// the offline read (E4e).
    pub(super) fn want_step(&mut self) {
        let Some(tile) = self.planet_tile().cloned() else { return };
        if self.asked_at.elapsed() < WANT_EVERY {
            return;
        }
        self.asked_at = Instant::now();
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        // a planet two tiles wide has the same neighbour on both sides: it is asked once, for the side
        // listed first (two-wide planets are not handled beyond this)
        let mut asked_ids: HashSet<String> = HashSet::new();
        for (_, d) in vox_core::terrain::EDGES {
            let Some(n) = tile.next(d) else { continue };
            let id = n.id();
            if !linked.contains(&id) || !asked_ids.insert(id.clone()) {
                continue;
            }
            let region = wants::region_of(d);
            let own = self
                .players
                .values()
                .filter_map(|p| p.interest.as_ref())
                .chain(self.watcher_interest.values())
                .filter_map(|i| i.reach_in(region))
                .reduce(wants::union)
                .map(|r| wants::round_out(r, wants::ROUND))
                .and_then(|r| wants::clamp(r, region));
            let asked = own.map(|r| wants::to_map(r, tile.at));
            if asked == self.asked.get(&id).copied() {
                continue;
            }
            // the wire's corners: `[lo, hi]`, each `[x, z]`
            let rect = asked.map(|r| [[r[0][0], r[1][0]], [r[0][1], r[1][1]]]);
            // false: not a neighbour now, or refused; the same rectangle is asked again next step
            if !self.links.put_want(&id, vox_core::neighbour::Want { from: tile.at, rect }) {
                continue;
            }
            match asked {
                Some(r) => self.asked.insert(id, r),
                None => self.asked.remove(&id),
            };
            self.forget_unasked(d, asked);
        }
    }

    /// Forgets the edited chunks past this tile's edge toward neighbour `d` that the rectangle `asked`
    /// (map keys; None: nothing) no longer holds, and that are not in that neighbour's margin (which
    /// it always sends). They go from `neighbour_chunks`, `borrowed` and the encodings, and a view
    /// that holds one is sent it again, so the ground there is made as this tile makes it. Only the
    /// neighbour's own edits are looked at: the generated ground does not depend on what is asked.
    fn forget_unasked(&mut self, d: [i32; 2], asked: Option<[[i32; 2]; 2]>) {
        let Some(tile) = self.planet_tile() else { return };
        let region = wants::region_of(d);
        let own = asked.map(|r| wants::from_map(r, tile.at, tile.planet.as_ref().map(|p| p.size[0])));
        // a tile's width in chunks, to take a key from this tile's keys to the neighbour's
        let per = i64::from(vox_core::terrain::TILE / vox_core::world::CHUNK);
        let gone: Vec<ChunkKey> = self
            .neighbour_chunks
            .keys()
            .copied()
            .filter(|k| {
                let key = [k.0[0], k.0[2]];
                let sender = [i64::from(k.0[0]) - i64::from(d[0]) * per, i64::from(k.0[2]) - i64::from(d[1]) * per];
                wants::holds(region, key) && !own.is_some_and(|r| wants::holds(r, key)) && !in_margin([-d[0], -d[1]], sender)
            })
            .collect();
        for k in &gone {
            self.neighbour_chunks.remove(k);
            self.borrowed.remove(k);
            self.encoded.borrow_mut().remove(k);
        }
        if gone.is_empty() {
            return;
        }
        for i in self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut()) {
            for k in &gone {
                if i.holds(*k) {
                    i.resend(*k);
                }
            }
        }
    }

    /// A neighbouring tile with no link up has its margin's edits read from its database, once and
    /// then every [`OFFLINE_EVERY`] (ADR 0008 decision 7). Read-only and parameterised, and only where
    /// the file exists; each read goes in as a border would (`border_in`), so it is checked the same
    /// way. A missing or locked database is logged once and is not an error.
    fn read_offline(&mut self) {
        let Some(dir) = self.cfg.tile_dir.clone() else { return };
        let Some(tile) = self.planet_tile().cloned() else { return };
        if self.offline_at.is_some_and(|t| t.elapsed() < OFFLINE_EVERY) {
            return;
        }
        self.offline_at = Some(Instant::now());
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        for (_, d) in vox_core::terrain::EDGES {
            let Some(n) = tile.next(d) else { continue };
            let id = n.id();
            if linked.contains(&id) {
                continue;
            }
            // the neighbour's margin facing us lies on the far side from `d`; what this tile asked it
            // for (`asked`, kept while the link is down) is read too, in its own keys
            let (is_x, lo, hi) = margin_span([-d[0], -d[1]]);
            let path = dir.join(format!("{}-{}.db", n.at[0], n.at[1]));
            let rect = self.asked.get(&id).map(|r| wants::from_map(*r, n.at, tile.planet.as_ref().map(|p| p.size[0])));
            match read_margin(&path, n.at, is_x, lo, hi, rect) {
                Ok(Some(chunks)) => self.border_in(id, vox_core::neighbour::Border { from: n.at, chunks }),
                Ok(None) => {
                    if self.offline_logged.insert(id.clone()) {
                        eprintln!("{}: no database for {id} to read its edges from ({})", self.cfg.name, path.display());
                    }
                }
                Err(err) => {
                    if self.offline_logged.insert(id.clone()) {
                        eprintln!("{}: couldn't read {id}'s database for its edges: {err}", self.cfg.name);
                    }
                }
            }
        }
    }

    /// Work out this world's neighbours (neighbours.rs) and hand them to the link task if they
    /// changed: the tiles over its open edges, and where its doorways lead.
    pub(super) fn send_plan(&mut self) {
        self.plan_at = Instant::now();
        let (Some(plan), Some(base)) = (&self.plan, &self.cfg.link_base) else { return };
        let tiles: Vec<String> = match &self.cfg.tile {
            Some(tile) => vox_core::terrain::EDGES
                .iter()
                .filter(|(name, _)| self.edge_open(name))
                .filter_map(|(_, d)| tile.next(*d))
                .map(|next| next.id())
                .collect(),
            None => Vec::new(),
        };
        let mut urls: Vec<String> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => self.travel_of(p)?.0,
                _ => None,
            })
            .collect();
        urls.sort();
        urls.dedup();
        let next = neighbours::plan(&tiles, &urls, base, self.cfg.link_hosted);
        plan.send_if_modified(|now| {
            let changed = *now != next;
            if changed {
                *now = next;
            }
            changed
        });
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

    /// What this world allows a view.
    fn limits(&self) -> interest::Limits {
        interest::Limits::new(self.cfg.view_radius_m, self.cfg.view_rings)
    }

    /// A chunk as a message, its encoding kept until the chunk changes.
    fn chunk_message(&self, key: ChunkKey) -> Option<ToClient> {
        // past a planet tile's bounds, the chunk is borrowed (`borrowed`); it is encoded and cached
        // as the tile's own are, which is safe because the same key always makes the same ground
        let c = match self.world.chunk(key) {
            Some(c) => c,
            None => match self.borrowed.get(&key) {
                Some(made) => made.as_ref()?,
                None => {
                    // queued, but its ground is not kept: a wanted chunk is not dropped (see
                    // `trim_borrowed`), so this is a backstop. Make it now rather than send nothing;
                    // it is not kept here (this is `&self`), and the next pass keeps it if a view wants it
                    let c = borrowed_chunk(&self.cfg, &self.neighbour_chunks, key)?;
                    return Some(ToClient::Chunk { key, version: c.version, data: c.encode() });
                }
            },
        };
        let mut cache = self.encoded.borrow_mut();
        let data = match cache.get(&key) {
            Some((v, data)) if *v == c.version => data.clone(),
            _ => {
                let data = c.encode();
                cache.insert(key, (c.version, data.clone()));
                data
            }
        };
        Some(ToClient::Chunk { key, version: c.version, data })
    }

    /// A chunk's states as a message, sent right after its `Chunk` when it has any (protocol 13).
    /// Not cached: a chunk has few states, and they change far less often than its blocks.
    fn chunk_state_message(&self, key: ChunkKey) -> Option<ToClient> {
        let s = self.world.states(key).filter(|s| !s.is_empty())?;
        Some(ToClient::ChunkState { key, data: s.encode() })
    }

    /// A chunk's light as a message, sent right after its `Chunk` (protocol 18, light.md 2.6). Nothing
    /// is sent when no pass has lit the chunk's current version, or when it is lit uniform open (sky 15,
    /// block 0): the client has no light for a chunk it was not sent, and it reads that as open, so the
    /// message would say nothing. Uniform dark (0, 0) is sent, because sealed rock must not read as open
    /// sky. Not cached: a chunk's light moves with its edits, and most of it is one byte.
    fn chunk_light_message(&self, key: ChunkKey) -> Option<ToClient> {
        let version = self.world.chunk(key)?.version;
        let light = self.light_of(key, version)?;
        if light.is_uniform() && light.get(0) == (15, 0) {
            return None;
        }
        let data = light.encode();
        // the message is the tag, the key (three varints of at most five bytes) and the blob's length
        // varint: under 32 bytes. A message past `MAX_MESSAGE` is not sent: the receiver's frame limit
        // would close the link. A blob that long (almost every cell a run of its own) is sent open.
        const HEADER: usize = 32;
        if data.len() + HEADER > wire::MAX_MESSAGE {
            eprintln!("light for {}: chunk {key:?} is too big for one message ({} bytes); it is sent open", self.cfg.name, data.len());
            return None;
        }
        Some(ToClient::ChunkLight { key, data })
    }

    /// A chunk to one player, then its light and its states if it has them. False if the player is gone.
    fn send_chunk(tx: &mpsc::Sender<Message>, m: &ToClient, light: Option<&ToClient>, states: Option<&ToClient>) -> bool {
        Self::send_to(tx, m) && light.is_none_or(|l| Self::send_to(tx, l)) && states.is_none_or(|s| Self::send_to(tx, s))
    }

    /// Edits to everyone who sees them: everything to those who don't stream by view, and to
    /// those who do, the edits in chunks within their view (not in one still queued, which will
    /// carry them).
    /// The palette name of the block at `c`: `None` for air, or for an id the palette does not have.
    fn block_name(&self, c: [i32; 3]) -> Option<&str> {
        let b = self.world.get(c);
        if b == 0 {
            return None;
        }
        self.cfg.palette.get(usize::from(b) - 1).map(String::as_str)
    }

    /// A `UseBlock` (protocol 17). Reach comes first, as an edit's (`Why::TooFar`). A block that is not
    /// usable (`works.rs`) does nothing and says nothing. A lever needs the build rights an edit
    /// needs; doors, gates and trapdoors do not (the lead's decision, P7.2). A door panel opens or
    /// shuts its whole grid of panels, each set to the used panel's new state. The changes are
    /// applied here as edits under `CIRCUIT_PLAYER` and returned for the broadcast.
    fn use_block(&mut self, account: Option<u64>, at: Option<[f32; 3]>, cell: [i32; 3]) -> Result<Vec<Applied>, Why> {
        if !self.cfg.bounds.contains(cell) {
            return Err(Why::Outside);
        }
        if !within_reach(at, cell) {
            return Err(Why::TooFar);
        }
        // A plate is never toggled by hand (the tick presses it). A button is pressed by a `Use`
        // only while circuits run, since only the circuit tick lets it up again; and a pressed one
        // is left to come up, so a second `Use` does not cancel another player's press.
        let block = self.world.get(cell);
        let button = self.presses.button(block);
        if self.presses.plate(block).is_some() || button.is_some_and(|(pressed, _)| pressed || !self.cfg.circuits) {
            return Ok(Vec::new());
        }
        let Some(name) = self.block_name(cell).map(str::to_string) else {
            return Ok(Vec::new());
        };
        let Some(target) = self.cfg.works.toggle_of(&name) else {
            return Ok(Vec::new());
        };
        if !self.cfg.works.usable_without_rights(&name) {
            let claimed = self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)));
            if claimed {
                return Err(Why::Claimed);
            }
        }
        // a palette name's id: 1-based, 0 is air
        let id_of = |n: &str| self.cfg.palette.iter().position(|p| p == n).and_then(|i| u16::try_from(i + 1).ok());
        let changes: Vec<([i32; 3], u16)> = match works::panel_open(&target) {
            Some(open) => works::door_grid(cell, |c| self.block_name(c))
                .into_iter()
                .filter_map(|c| {
                    let to = works::set_open(self.block_name(c)?, open)?;
                    let id = id_of(&to)?;
                    (id != self.world.get(c)).then_some((c, id))
                })
                .collect(),
            None => id_of(&target).map(|id| vec![(cell, id)]).unwrap_or_default(),
        };
        let mut applied = Vec::new();
        for (c, block) in changes {
            let Ok(old) = self.world.edit(c, block) else {
                continue;
            };
            self.flora.invalidate_column(c[0], c[2]);
            self.seq += 1;
            self.log.push((self.seq, now_unix(), "circuit".into(), None, c, old, block));
            self.reactions.wake(c);
            self.water_wake(c);
            self.dirty.insert(ChunkKey::of(c));
            self.light_queue_edit(c);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(c, |k| self.world.get(k), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(c)));
            applied.push(Applied { seq: self.seq, player: wire::CIRCUIT_PLAYER, id: 0, cell: c, block });
            // a pressed button goes up again by itself (`circuit_one` releases it when this is due)
            if self.presses.button_up(block).is_some() {
                self.button_timers.insert(c, self.sim_tick + works::BUTTON_TICKS);
            }
        }
        Ok(applied)
    }

    fn broadcast_edits(&mut self, applied: Vec<Applied>) {
        let everyone = self.players.values().all(|p| p.interest.is_none()) && self.watcher_interest.is_empty();
        if everyone {
            return self.broadcast(&ToClient::Edits(applied), None);
        }
        let mut gone = Vec::new();
        let for_view = |i: &mut Interest, me: u32| -> Vec<Applied> { i.edits_for(&applied, me) };
        for (conn, p) in self.players.iter_mut() {
            let mine = match p.interest.as_mut() {
                None => applied.clone(),
                Some(i) => for_view(i, p.id),
            };
            if !mine.is_empty() && !Self::send_to(&p.tx, &ToClient::Edits(mine)) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let mine = match self.watcher_interest.get_mut(conn) {
                None => applied.clone(),
                Some(i) => for_view(i, u32::MAX),
            };
            if !mine.is_empty() && !Self::send_to(tx, &ToClient::Edits(mine)) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// Set a cell's state (fire's burning, char, snow, a plant's char) and queue the change for
    /// the players who see its chunk. False, with nothing changed, when the value is already that,
    /// when the cell is air, or when the chunk is full (see `ChunkStates::set`).
    ///
    /// Rule: states exist only on non-air blocks. A plant's char and its snow sit on the ground
    /// block under the plant's root, never on the air above it (docs/design/block-state.md §2).
    pub(super) fn set_cell_state(&mut self, c: vox_core::world::Cell, kind: Kind, value: u16) -> bool {
        if self.world.get(c) == 0 || self.world.state(c, kind) == value {
            return false;
        }
        if self.world.set_state(c, kind, value).is_err() {
            return false;
        }
        self.state_dirty.insert(ChunkKey::of(c));
        // a key queued twice stays one key: the tick sends the value the state has then
        self.pending_states.insert((c, kind as u8));
        // a char is drawn on far tiles as a mood layer (char-decay-and-far-state.md, decision 4)
        if kind == Kind::Char {
            self.far.note_mood(c);
        }
        // a state change can start a reaction here or next to it (block-catalogue.md §9)
        self.reactions.wake(c);
        true
    }

    /// The fire's tick, run by the world thread on every `Tick` before the states go out. Each
    /// `sim::TICK_MS` of wall clock is one sim tick, at most four in a row, so a stall catches up
    /// over a few ticks rather than in one burst. Fire runs only while something burns, and snow
    /// (`snow_one`) and water (`water_one`) run on every tick they are on: each reads the weather.
    /// Char decay (`decay_one`) runs on every tick, with or without weather, as a burnt plant grows
    /// back with no weather at all.
    /// With all of them off nothing runs.
    ///
    /// Determinism: the rules are integers over the tick, the cell and the seed. The weather is
    /// floats, sampled once per chunk per tick and quantised by `Env::from_air`, so the guarantee
    /// is that the rules give the same changes for the same Env sequence (`sim::tests`), and two
    /// servers agree while they see the same weather.
    pub(super) fn sim_step(&mut self) {
        if !self.cfg.fire && !self.cfg.snow && !self.cfg.wet && !self.cfg.decay && !self.cfg.circuits && !self.cfg.reactions && !self.cfg.water {
            return;
        }
        let tick = Duration::from_millis(sim::TICK_MS);
        let (due, paid) = sim_ticks_due(self.sim_at.elapsed());
        self.sim_at += paid;
        // still behind after the catch-up: those ticks are not owed, so the clock starts over
        if self.sim_at.elapsed() >= tick {
            self.sim_at = Instant::now();
        }
        self.sim_run(due);
    }

    /// `ticks` sim ticks, without the clock: `sim_step` calls this, and the tests drive it.
    pub(super) fn sim_run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.sim_tick += 1;
            let tick = self.sim_tick;
            // lightning is rolled before the fire's tick, so a strike that lights a block is stepped
            // the same tick it is lit
            if self.cfg.fire {
                self.lightning_one(tick);
            }
            if !self.fire.is_empty() {
                self.sim_one(tick);
            }
            if self.cfg.snow {
                self.snow_one(tick);
            }
            if self.cfg.wet {
                self.wet_one(tick);
            }
            if self.cfg.decay {
                self.decay_one(tick);
            }
            if self.cfg.water {
                self.water_one(tick);
            }
            if self.cfg.circuits {
                self.circuit_one(tick);
            }
            // after the circuits, so a charge set this tick can light a cell in the same tick
            if self.cfg.reactions {
                self.reaction_one(tick);
            }
        }
    }

    /// The awake sets from the world as it is now, for a world that has just been opened or restored:
    /// neither keeps one, so the reactions waiting on their rolls would otherwise stop (see
    /// `Reactions::rebuild`), and the flowing water would stand still (`water::Water::rebuild`; open
    /// and a restore both come through here). With reactions off nothing runs, so the set stays empty.
    /// A planet's tile reads water only in its edited chunks (`edited_chunks`): its generated sea is
    /// inert until an edit wakes it (water.md section 5), and reading all of it took minutes.
    pub(super) fn rebuild_reactions(&mut self) -> Result<(), String> {
        self.water = water::Water::default();
        self.water_rain_from = None;
        if self.cfg.water {
            let planet = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
            let edited: Option<HashSet<ChunkKey>> = if planet { Some(self.edited_chunks()?.into_iter().collect()) } else { None };
            self.water.rebuild(&self.world, &self.rules, &|k| edited.as_ref().is_none_or(|e| e.contains(&k)));
        }
        if !self.cfg.reactions {
            self.reactions = reactions::Reactions::default();
            return Ok(());
        }
        let view = reactions::View { world: &self.world, palette: &self.cfg.palette, rules: &self.rules, table: &self.reaction_table };
        self.reactions.rebuild(&view);
        Ok(())
    }

    /// The reactions' tick (docs/design/block-catalogue.md §9), after the circuits. `Reactions::step`
    /// decides the awake cells from the world as it is now; the changes are applied here. A block
    /// change is an ordinary edit under `REACTION_PLAYER` (logged as "reaction"), as fire's and the
    /// circuit's are; a state is set as a state. A block change is refused inside a claimed plot, and
    /// a reaction lights a cell only when `--fire` is on and the plot allows it; both use the plot
    /// rule with no igniter (`may_burn`). A state change is not gated. A world with no awake cell
    /// does no work.
    fn reaction_one(&mut self, tick: u64) {
        if self.reactions.is_empty() {
            return;
        }
        let fire_on = self.cfg.fire;
        let changes = {
            let view = reactions::View { world: &self.world, palette: &self.cfg.palette, rules: &self.rules, table: &self.reaction_table };
            let plots = &self.plots;
            let ignite = |c: [i32; 3]| fire_on && may_burn(plots, c, None);
            let change = |c: [i32; 3]| may_burn(plots, c, None);
            let gate = reactions::Gate { ignite: &ignite, change: &change };
            self.reactions.step(&view, &mut self.fire, tick, self.sim_seed, self.cfg.reaction_cap, &gate)
        };
        let mut applied = Vec::new();
        let mut burnt = Vec::new();
        // block changes per chunk: a chunk changed by more than BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for change in changes {
            match change {
                reactions::Change::Block { cell, block } => {
                    let key = ChunkKey::of(cell);
                    // a block change clears the cell's states (`World::set`); wetness goes on with the
                    // block when the new one can hold it, so a dirt top that turns to mud stays wet
                    let wet = self.world.state(cell, Kind::Wet);
                    let Ok(old) = self.world.edit(cell, block) else { continue };
                    if wet > 0 && block != 0 && self.rules.soak_hold(block) > 0 {
                        self.set_cell_state(cell, Kind::Wet, wet);
                    }
                    self.flora.invalidate_column(cell[0], cell[2]);
                    self.seq += 1;
                    self.log.push((self.seq, now_unix(), "reaction".into(), None, cell, old, block));
                    self.dirty.insert(key);
                    self.light_queue_edit(cell);
                    let now_secs = self.started.elapsed().as_secs_f64();
                    self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
                    self.snap_changed.insert(vox_format::zone_of(key));
                    self.reactions.wake(cell);
                    self.water_wake(cell);
                    *per_chunk.entry(key).or_default() += 1;
                    // a block that became air may have been holding a prop up, as a burnt one may
                    if block == 0 && old != 0 {
                        burnt.push(cell);
                    }
                    applied.push(Applied { seq: self.seq, player: wire::REACTION_PLAYER, id: 0, cell, block });
                }
                // a refused state (a full chunk) is not lost: its cell stays awake while its condition holds
                reactions::Change::State { cell, kind, value } => {
                    self.set_cell_state(cell, kind, value);
                }
                reactions::Change::Ignite { cell, value } => {
                    if !self.kindle(cell, value) {
                        self.fire.forget(cell);
                    }
                }
            }
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        if !burnt.is_empty() {
            self.drop_unsupported("reaction", None, burnt);
        }
    }

    /// A block changed at `c` (a player's, a script's, a reaction's, fire's or a circuit's edit): the
    /// water wakes the cell and its six faces (`water::Water::wake`). With `--water off` nothing is kept.
    fn water_wake(&mut self, c: Cell) {
        if self.cfg.water {
            self.water.wake(c);
        }
    }

    /// The water's tick (docs/design/water.md, sections 4 to 6): two passes of the flow over the awake
    /// cells (`water::Water::step`), applied as edits under `WATER_PLAYER`. Not logged to the `edits`
    /// table: the chunks are the saved state. The weather is read once a tick at the world's centre,
    /// as one `Env` a tick, even when no water is awake: rain must be seen to start. Rain rescans the
    /// chunks holding flowing water when it starts, and every 120 ticks while it lasts, so settled
    /// pools take it (section 6).
    fn water_one(&mut self, tick: u64) {
        let env = {
            let b = self.world.bounds;
            let centre = [0, 1, 2].map(|i| b.lo[i].saturating_add(b.hi[i]) / 2);
            env_at(self.weather.as_ref(), self.sim_env_override, ChunkKey::of(centre), self.cfg.block_size)
        };
        let raining = env.rain_tenths > 0 && !env.snowing;
        if !raining {
            self.water_rain_from = None;
        } else if self.water_rain_from.is_none_or(|t| tick.saturating_sub(t) >= 120) {
            self.water.queue_flowing(&self.world, &self.rules);
            self.water_rain_from = Some(tick);
        }
        self.water.rescan(&self.world, &self.rules);
        if self.water.is_empty() {
            return;
        }
        self.sim_expose.clear();
        let caps = water::Caps { cells: self.cfg.water_cap, changes: self.cfg.water_changes };
        let changes = {
            let world = &self.world;
            let expose = std::cell::RefCell::new(&mut self.sim_expose);
            let exposed = |c: Cell| sim::exposed_in(world, c, &mut expose.borrow_mut());
            // the plot wall (docs/design/water.md, section 4): water does not flow from outside a
            // plot into it. A plot's own water, and water out of it, flow; this is not `may_burn`
            let plots = &self.plots;
            let enter = |from: Cell, to: Cell| !plots.iter().any(|pl| pl.holds(to) && !pl.holds(from));
            self.water.step(world, &self.rules, tick, self.sim_seed, env, &exposed, &enter, caps)
        };
        let mut applied = Vec::new();
        // block changes per chunk: a chunk changed by more than WATER_BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for (cell, block) in changes {
            let key = ChunkKey::of(cell);
            let Ok(_) = self.world.edit(cell, block) else { continue };
            self.flora.invalidate_column(cell[0], cell[2]);
            self.seq += 1;
            // as fire's changes: a changed cell may start a reaction beside it
            self.reactions.wake(cell);
            self.mark_dirty(key);
            self.light_queue_edit(cell);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(key));
            *per_chunk.entry(key).or_default() += 1;
            applied.push(Applied { seq: self.seq, player: wire::WATER_PLAYER, id: 0, cell, block });
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > WATER_BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
    }

    /// One tick of fire: `Fire::step` decides every change from the world as it is at the start
    /// of the tick, then the changes are applied in the order it returns. Block changes are
    /// ordinary edits made by the fire (logged as "fire", sent as `FIRE_PLAYER`) at the end of
    /// the tick: as `Edits`, or a chunk whole when it changed by more than `BULK_CHUNK`.
    fn sim_one(&mut self, tick: u64) {
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            let expose = &mut self.sim_expose;
            let mut exposed = |c: [i32; 3]| sim::exposed_in(world, c, expose);
            let plots = &self.plots;
            let may = |c: [i32; 3], account: Option<u64>| may_burn(plots, c, account);
            // the two plant closures share the flora cache, so the cell is borrowed for both. A
            // tick's answer for a cell is kept for the rest of the tick: the world does not change
            // while the tick decides (its changes are applied after).
            let flora = std::cell::RefCell::new(&mut self.flora);
            let palette = &self.cfg.palette;
            let skips = self.rules.root_skips();
            type Near = Vec<([i32; 3], Option<sim::Burn>)>;
            let mut near_memo: HashMap<[i32; 3], Near> = HashMap::new();
            let mut plants_near = |c: [i32; 3]| -> Near {
                if let Some(v) = near_memo.get(&c) {
                    return v.clone();
                }
                let anchors = flora.borrow_mut().plants_touching(c, world, palette, &skips);
                let v: Near = anchors
                    .into_iter()
                    .map(|a| {
                        let burn = flora.borrow_mut().plant_at_anchor(a, world, palette, &skips).and_then(|p| sim::plant_burn(p.species));
                        (a, burn)
                    })
                    .collect();
                near_memo.insert(c, v.clone());
                v
            };
            let mut plant_cells = |a: [i32; 3]| -> Option<(sim::Burn, std::sync::Arc<[[i32; 3]]>)> {
                let mut f = flora.borrow_mut();
                let p = f.plant_at_anchor(a, world, palette, &skips)?;
                Some((sim::plant_burn(p.species)?, p.cells.clone()))
            };
            self.fire.step(world, &self.rules, tick, self.sim_seed, self.cfg.fire_cap, &mut env, &mut exposed, &may, &mut plants_near, &mut plant_cells)
        };
        // the igniters of the blocks this tick's burnouts take to air: `step` has forgotten them
        let mut burnt_by: HashMap<[i32; 3], Option<u64>> = self.fire.take_burnt_air().into_iter().collect();
        let mut applied = Vec::new();
        let mut burnt = Vec::new();
        let mut refused = 0usize;
        // block changes per chunk: a chunk changed by more than BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for change in changes {
            match change {
                sim::Change::Burning { cell, value } => {
                    // refused (a full chunk): the fire is not kept either, so it is not burning
                    if !self.kindle(cell, value) {
                        self.fire.forget(cell);
                        refused += 1;
                    }
                }
                sim::Change::Char { cell, value } => {
                    if !self.set_cell_state(cell, Kind::Char, u16::from(value)) {
                        refused += 1;
                    }
                }
                sim::Change::PlantChar { cell, value } => {
                    if !self.set_cell_state(cell, Kind::PlantChar, u16::from(value)) {
                        refused += 1;
                    }
                }
                sim::Change::Clear { cell } => {
                    self.set_cell_state(cell, Kind::Burning, 0);
                }
                sim::Change::Block { cell, block } => {
                    let key = ChunkKey::of(cell);
                    let Ok(old) = self.world.edit(cell, block) else {
                        refused += 1;
                        continue;
                    };
                    // a fire that burns out takes back what its igniter added there: burning the
                    // leaves a player placed counts as breaking them. Fire lit by nobody charges nobody.
                    if let Some(Some(a)) = burnt_by.remove(&cell) {
                        self.net.count(a, old, block);
                    }
                    self.flora.invalidate_column(cell[0], cell[2]);
                    self.seq += 1;
                    self.log.push((self.seq, now_unix(), "fire".into(), None, cell, old, block));
                    self.reactions.wake(cell);
                    self.water_wake(cell);
                    self.mark_dirty(key);
                    self.light_queue_edit(cell);
                    let now_secs = self.started.elapsed().as_secs_f64();
                    self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
                    self.snap_changed.insert(vox_format::zone_of(key));
                    *per_chunk.entry(key).or_default() += 1;
                    if old != 0 {
                        burnt.push(cell);
                    }
                    applied.push(Applied { seq: self.seq, player: wire::FIRE_PLAYER, id: 0, cell, block });
                }
            }
        }
        // at most every 120 ticks (a minute): a full chunk would otherwise log every tick
        if refused > 0 && tick.saturating_sub(self.sim_logged_at) >= 120 {
            self.sim_logged_at = tick;
            eprintln!("{}: fire: {refused} change(s) refused at tick {tick} (a full chunk, or a block that would not change)", self.cfg.name);
        }
        // as a build does (`build_step`): a chunk changed by more than BULK_CHUNK goes out whole,
        // with its states; the rest go out as Edits, in order
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        // what fire burnt away may have been holding a prop up, as a player's edit may
        if !burnt.is_empty() {
            self.drop_unsupported("fire", None, burnt);
        }
    }

    /// The wetness's tick (docs/design/block-state.md §4): the sweep reads the same chunks as the
    /// snow sweep (wet.rs) and returns the wetness values that changed, applied as `Wet` states. As
    /// snow, a world with no weather has none to make or dry.
    fn wet_one(&mut self, tick: u64) {
        if self.weather.is_none() && self.sim_env_override.is_none() {
            return;
        }
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            let expose = &mut self.sim_expose;
            let mut exposed = |c: vox_core::world::Cell| sim::exposed_in(world, c, expose);
            self.wet.step(world, &self.rules, tick, self.sim_seed, &mut env, &mut exposed)
        };
        // wetness the sweep held back (a chunk past its wet limit), then the states a full chunk refuses
        let mut refused = self.wet.take_refused();
        for (cell, value) in changes {
            // a full chunk refuses its new wetness: the cell keeps what it had, and the sweep tries
            // again on its next read of the chunk
            if !self.set_cell_state(cell, Kind::Wet, value) {
                refused += 1;
            }
        }
        self.wet_refused += refused;
        if refused > 0 && tick.saturating_sub(self.wet_logged_at) >= 120 {
            self.wet_logged_at = tick;
            eprintln!("{}: wet: {refused} change(s) refused at tick {tick} (a full chunk)", self.cfg.name);
        }
    }

    /// The char decay's tick (docs/design/char-decay-and-far-state.md, C1 to C2): the sweep reads
    /// the chunks as the snow and wet sweeps do and returns the new `PlantChar` value of each burnt
    /// plant that changed. A value of 0 removes the state. Unlike snow and wetness this runs
    /// without weather, as a burnt plant grows back in a world with none.
    fn decay_one(&mut self, tick: u64) {
        for (cell, value) in self.decay.step(&self.world, tick, self.sim_seed) {
            // a full chunk refuses its value: the cell keeps what it had, and the passes this read
            // counted are not kept (a refused value is not retried before the chunk's next read)
            self.set_cell_state(cell, Kind::PlantChar, value);
        }
    }

    /// The circuit's tick (docs/design/block-catalogue.md §8), after wetness. The solver reads the
    /// blocks, their wetness and their charge as they are now, and its changes are applied as
    /// `Charged` states. A sink that is a door panel opens while its grid holds charge and shuts
    /// when it does not, by edits under `CIRCUIT_PLAYER`. A world with no circuit part in its
    /// palette has nothing to solve.
    ///
    /// Before the solve, the parts that read the world are settled, so a change counts in the same
    /// tick: a pressed button that is due goes up, a plate goes down while a player's feet are on it
    /// (`works::stands_on`) and up when none are, and a sensor is listed while a player is within
    /// `works::near_sensor`. Everything depends on the players' last poses and the tick only.
    fn circuit_one(&mut self, tick: u64) {
        if self.circuit_scan.is_empty() {
            return;
        }
        let CircuitScan { mut sources, sinks, plates, buttons, sensors } = self.circuit_parts();
        let mut applied = Vec::new();
        let mut released: HashSet<[i32; 3]> = HashSet::new();
        // a timer is kept only while its button is still pressed; a pressed button with none (a
        // world just opened) is released next tick
        self.button_timers.retain(|c, _| buttons.binary_search_by_key(c, |b| b.0).is_ok());
        for &(c, up) in &buttons {
            let due = *self.button_timers.entry(c).or_insert(tick + works::BUTTON_TICKS - 1);
            if due > tick {
                continue;
            }
            self.button_timers.remove(&c);
            if let Some(a) = self.circuit_swap(c, up) {
                applied.push(a);
                released.insert(c);
            }
        }
        // a witness presses nothing: its feet are not on a plate (witness.md section 3)
        let feet: Vec<[f32; 3]> = self.players.values().filter(|p| !p.witness).filter_map(|p| p.at).collect();
        for &(c, pressed, other) in &plates {
            let down = feet.iter().any(|f| works::stands_on(*f, c));
            if down == pressed {
                continue;
            }
            if let Some(a) = self.circuit_swap(c, other) {
                applied.push(a);
                if down {
                    sources.push(c);
                } else {
                    released.insert(c);
                }
            }
        }
        if !released.is_empty() {
            sources.retain(|c| !released.contains(c));
        }
        sources.extend(sensors.into_iter().filter(|c| feet.iter().any(|f| works::near_sensor(*f, *c))));
        let changes = circuit::solve(&CircuitView { world: &self.world }, &self.circuit_rules, &sources, tick, &mut self.circuit_timers);
        // The cap bounds the charges set this tick; clears always go, so no charge outlives its
        // source. A charge over the cap stays in the solver's reach, so the next tick sets it.
        let cap = self.cfg.circuit_cap;
        let mut charges = 0usize;
        let mut refused = 0usize;
        for change in changes {
            match change {
                circuit::Change::Charge { cell, strength } => {
                    if charges == cap {
                        continue;
                    }
                    charges += 1;
                    // a full chunk refuses the state: this cell stays uncharged (cells past it in another
                    // chunk can still charge); the solver offers it again
                    if !self.set_cell_state(cell, Kind::Charged, strength) {
                        refused += 1;
                    }
                }
                circuit::Change::Clear { cell } => {
                    self.set_cell_state(cell, Kind::Charged, 0);
                }
            }
        }
        if refused > 0 {
            self.circuit_refused += refused;
            if !self.circuit_noted {
                self.circuit_noted = true;
                eprintln!("{}: circuits: a charge was refused at tick {tick} (a full chunk); further refusals are not logged", self.cfg.name);
            }
        }
        // A door is one grid: it is open while any sink in it is charged. Each grid is done once.
        let mut done: HashSet<[i32; 3]> = HashSet::new();
        for &sink in &sinks {
            if done.contains(&sink) {
                continue;
            }
            let grid = works::door_grid(sink, |c| self.block_name(c));
            let open = sinks.iter().any(|s| grid.contains(s) && self.world.state(*s, Kind::Charged) > 0);
            for c in grid {
                done.insert(c);
                let Some(to) = self.block_name(c).and_then(|n| works::set_open(n, open)) else {
                    continue;
                };
                let Some(id) = self.cfg.palette.iter().position(|p| *p == to).and_then(|i| u16::try_from(i + 1).ok()) else {
                    continue;
                };
                if id == self.world.get(c) {
                    continue;
                }
                // the swap clears the cell's states; its charge is the solver's, so it is set again
                let charged = self.world.state(c, Kind::Charged);
                if let Some(a) = self.circuit_swap(c, id) {
                    applied.push(a);
                    if charged > 0 {
                        self.set_cell_state(c, Kind::Charged, charged);
                    }
                }
            }
        }
        if !applied.is_empty() {
            self.broadcast_edits(applied);
        }
    }

    /// One block swap the circuit makes (a door panel), as a player's edit is made: logged as
    /// "circuit", sent as `CIRCUIT_PLAYER`. None when the world refuses it.
    fn circuit_swap(&mut self, c: [i32; 3], block: u16) -> Option<Applied> {
        let old = self.world.edit(c, block).ok()?;
        self.flora.invalidate_column(c[0], c[2]);
        self.seq += 1;
        self.log.push((self.seq, now_unix(), "circuit".into(), None, c, old, block));
        self.reactions.wake(c);
        self.water_wake(c);
        self.dirty.insert(ChunkKey::of(c));
        self.light_queue_edit(c);
        let now_secs = self.started.elapsed().as_secs_f64();
        self.far.edit(c, |k| self.world.get(k), &self.cfg.far_classes, now_secs);
        self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(c)));
        Some(Applied { seq: self.seq, player: wire::CIRCUIT_PLAYER, id: 0, cell: c, block })
    }

    /// The cells the circuit tick lists: sources and generators (on while their block is their
    /// part), the logic parts (a clock of inverters runs with no source), the sinks that are door
    /// panels, the plates and pressed buttons (with the id they swap to), and the sensors (listed
    /// by the caller only while a player is near). Every list is sorted, so the solve does not
    /// depend on the order of the chunks.
    fn circuit_parts(&self) -> CircuitScan {
        let mut sources = Vec::new();
        let mut sinks = Vec::new();
        let mut plates = Vec::new();
        let mut buttons = Vec::new();
        let mut sensors = Vec::new();
        let size = vox_core::world::CHUNK;
        // the ids worth a look: the circuit parts, plates and buttons. A chunk whose palette has none
        // is skipped whole, and a cell is looked up only when its id is one. Without this every cell
        // of every chunk was read each tick: on a planet tile (about 17,000 chunks) a tick took longer
        // than the tick, so the world thread never caught up and its host stopped answering
        let mut wanted = vec![false; self.cfg.palette.len() + 1];
        for id in self.circuit_scan.iter().copied().chain(self.presses.ids()) {
            if let Some(w) = wanted.get_mut(usize::from(id)) {
                *w = true;
            }
        }
        let wanted_id = |id: u16| wanted.get(usize::from(id)).copied().unwrap_or(false);
        for key in self.world.chunk_keys() {
            let Some(chunk) = self.world.chunk(key) else {
                continue;
            };
            if chunk.is_empty() || !chunk.palette().any(wanted_id) {
                continue;
            }
            let origin = key.origin();
            for dy in 0..size {
                for dz in 0..size {
                    for dx in 0..size {
                        let c = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                        let block = chunk.get(c);
                        if !wanted_id(block) {
                            continue;
                        }
                        if let Some((pressed, other)) = self.presses.plate(block) {
                            plates.push((c, pressed, other));
                        }
                        if let Some(up) = self.presses.button_up(block) {
                            buttons.push((c, up));
                        }
                        let Some(part) = self.circuit_rules.part(block) else {
                            continue;
                        };
                        match part.kind {
                            circuit::PartKind::Sink => {
                                let door = usize::from(block)
                                    .checked_sub(1)
                                    .and_then(|i| self.cfg.palette.get(i))
                                    .is_some_and(|n| works::panel_open(n).is_some());
                                if door {
                                    sinks.push(c);
                                }
                            }
                            circuit::PartKind::Sensor => sensors.push(c),
                            circuit::PartKind::Conductor => {}
                            _ => sources.push(c),
                        }
                    }
                }
            }
        }
        sources.sort_unstable();
        sinks.sort_unstable();
        plates.sort_unstable_by_key(|p| p.0);
        buttons.sort_unstable_by_key(|b| b.0);
        sensors.sort_unstable();
        CircuitScan { sources, sinks, plates, buttons, sensors }
    }

    /// Light `cell` (a block, or a plant's anchor) with `value` as its `Burning` state. The snow on
    /// it goes too: a burning block holds none (docs/design/block-state.md §2). False when the
    /// state was refused, as `set_cell_state` is.
    fn kindle(&mut self, cell: vox_core::world::Cell, value: u16) -> bool {
        if !self.set_cell_state(cell, Kind::Burning, value) {
            return false;
        }
        self.set_cell_state(cell, Kind::Snow, 0);
        true
    }

    /// The snow's tick (docs/design/block-state.md §2): the sweep reads a few chunks (snow.rs) and
    /// returns the depths that changed, which are applied as `Snow` states. A world with no weather
    /// (and no test air) has no snow to make or melt, so it does nothing.
    fn snow_one(&mut self, tick: u64) {
        if self.weather.is_none() && self.sim_env_override.is_none() {
            return;
        }
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            // the same exposure cache as fire's, cleared above: a column is scanned once a tick
            let expose = &mut self.sim_expose;
            let mut exposed = |c: vox_core::world::Cell| sim::exposed_in(world, c, expose);
            self.snow.step(world, &self.rules, &mut self.flora, &self.cfg.palette, tick, self.sim_seed, &mut env, &mut exposed)
        };
        let mut refused = 0usize;
        for (cell, depth) in changes {
            // a full chunk refuses its new snow: the cell keeps what it had, and the sweep tries
            // again when it next reads the chunk
            if !self.set_cell_state(cell, Kind::Snow, depth) {
                refused += 1;
            }
        }
        if refused > 0 && tick.saturating_sub(self.snow_logged_at) >= 120 {
            self.snow_logged_at = tick;
            eprintln!("{}: snow: {refused} change(s) refused at tick {tick} (a full chunk)", self.cfg.name);
        }
    }

    /// Light the burnable blocks on the six faces of a placed `fire` block, for an igniter who may
    /// build in them (`may_burn`). Only the states are set here; the first changes come on the
    /// next tick. A player's edit calls this, and so do the tests.
    pub(super) fn ignite_around(&mut self, cell: [i32; 3], account: Option<u64>) {
        if !self.cfg.fire {
            return;
        }
        for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let nb = [cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]];
            if !may_burn(&self.plots, nb, account) {
                continue;
            }
            let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite(nb, account, &self.world, &self.rules, self.sim_tick, self.sim_seed) else {
                continue;
            };
            if !self.kindle(at, value) {
                self.fire.forget(at);
            }
        }
        // the grown plants that touch the fire block light too, at their anchors (the plot rule is
        // checked there, and a charred plant does not catch: `ignite_plant` refuses it)
        let anchors = {
            let skips = self.rules.root_skips();
            self.flora.plants_touching(cell, &self.world, &self.cfg.palette, &skips)
        };
        for anchor in anchors {
            if !may_burn(&self.plots, anchor, account) {
                continue;
            }
            let burn = {
                let skips = self.rules.root_skips();
                self.flora.plant_at_anchor(anchor, &self.world, &self.cfg.palette, &skips).and_then(|p| sim::plant_burn(p.species))
            };
            let Some(burn) = burn else { continue };
            let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite_plant(anchor, account, &self.world, &self.rules, burn, self.sim_tick, self.sim_seed) else {
                continue;
            };
            if !self.kindle(at, value) {
                self.fire.forget(at);
            }
        }
    }

    /// The lightning over a planet tile's centre now, in strikes per km² a minute; None when this
    /// world is not a planet's tile, or its air has no forcing (only a planet tile's air has one).
    fn tile_lightning(&self) -> Option<f32> {
        let tile = self.cfg.tile.as_ref().filter(|t| t.planet.is_some())?;
        let w = self.weather.as_ref()?;
        let f = w.forcing.as_ref()?;
        // a tile's own cells are centred on 0, so its centre is map (at * TILE, at * TILE)
        let centre = tile.at.map(|v| v.saturating_mul(vox_core::terrain::TILE));
        Some(f.sky.sky(centre[0], centre[1], f.t0 + w.time).lightning)
    }

    /// One second of lightning on a planet tile (`docs/design/planet.md`, "Severe weather in the
    /// game"; ADR 0008 decision 9). The expected strikes a second are the sky's lightning times the
    /// tile's area, at most `MAX_STRIKES`. Each strike lands on a seeded column in the tile's bounds,
    /// on its top block. A block that burns is lit with no starter, by the fire's own rules, and only
    /// where the plot rule lets anyone burn (`may_burn` with no account): a plot never burns from
    /// lightning. Runs only with fire on.
    fn lightning_one(&mut self, tick: u64) {
        if !tick.is_multiple_of(LIGHTNING_EVERY) {
            return;
        }
        let Some(lightning) = self.tile_lightning() else { return };
        let side_km = f64::from(vox_core::terrain::TILE) * f64::from(vox_core::BLOCK_M) / 1000.0;
        // `max` takes the other value for a NaN, so a NaN reading is no lightning
        let per_second = f64::from(lightning.max(0.0)) * side_km * side_km / 60.0;
        let (lo, hi) = (self.world.bounds.lo, self.world.bounds.hi);
        let span = |a: i32, b: i32| (i64::from(b) - i64::from(a)).clamp(1, i64::from(u32::MAX)) as u32;
        let (wx, wz) = (span(lo[0], hi[0]), span(lo[2], hi[2]));
        let seed = self.sim_seed;
        for strike in 0..MAX_STRIKES {
            // strike k happens with the part of a whole strike that is left over after k strikes
            let chance = (per_second - f64::from(strike)).clamp(0.0, 1.0);
            // compared with a 32-bit roll, so a chance far below one in 65,536 a second can still strike
            if u64::from(lightning_roll(seed, tick, strike, SALT_STRIKE)) >= (chance * 4_294_967_296.0) as u64 {
                continue;
            }
            let x = lo[0].saturating_add((lightning_roll(seed, tick, strike, SALT_COL_X) % wx) as i32);
            let z = lo[2].saturating_add((lightning_roll(seed, tick, strike, SALT_COL_Z) % wz) as i32);
            let Some(top) = self.world.ground(x, z, hi[1].saturating_sub(1)) else { continue };
            let cell = [x, top - 1, z];
            if may_burn(&self.plots, cell, None)
                && let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite(cell, None, &self.world, &self.rules, tick, seed)
                && !self.kindle(at, value)
            {
                self.fire.forget(at);
            }
            self.tell_struck(cell, tick);
        }
    }

    /// Tells each player within `LIGHTNING_NEAR` of a strike at `cell` that lightning struck nearby,
    /// at most once every `LIGHTNING_TELL_TICKS` ticks each: a storm strikes often, and one line
    /// each time would flood the chat.
    fn tell_struck(&mut self, cell: [i32; 3], tick: u64) {
        let c = cell.map(|v| v as f32 + 0.5);
        for p in self.players.values_mut() {
            // a witness is not struck-warned: it is not in the world's game (witness.md section 3)
            if p.witness {
                continue;
            }
            let Some(at) = p.at else { continue };
            let d2: f32 = (0..3).map(|i| (at[i] - c[i]).powi(2)).sum();
            if d2 > LIGHTNING_NEAR * LIGHTNING_NEAR || p.struck_told.is_some_and(|t| tick.saturating_sub(t) < LIGHTNING_TELL_TICKS) {
                continue;
            }
            p.struck_told = Some(tick);
            let _ = Self::send_to(&p.tx, &ToClient::Notice { text: "Lightning struck nearby".into() });
        }
    }

    /// The queued state changes, once per tick, to each player and watcher who sees the chunk each
    /// change is in: the same test as edits (`Interest::wants_edit`), and everyone without a view.
    /// Each change carries the state's value now, so a state a block change cleared since it was
    /// queued goes out as 0. At most `STATE_PER_TICK` keys a tick, in cell order. Nothing is sent
    /// when nothing is queued.
    pub(super) fn broadcast_states(&mut self) {
        if self.pending_states.is_empty() {
            return;
        }
        let keys: Vec<(vox_core::world::Cell, u8)> = self.pending_states.iter().take(STATE_PER_TICK).copied().collect();
        for key in &keys {
            self.pending_states.remove(key);
        }
        let changes: Vec<StateChange> = keys
            .iter()
            .filter_map(|&(cell, kind)| {
                let kind = Kind::from_u8(kind)?;
                Some(StateChange { cell, kind: kind as u8, value: self.world.state(cell, kind) })
            })
            .collect();
        let for_view = |i: &mut Interest, changes: &[StateChange]| -> Vec<StateChange> {
            let mut out = Vec::new();
            for ch in changes {
                let k = ChunkKey::of(ch.cell);
                if i.wants_edit(k) {
                    i.mark_sent(k);
                    out.push(*ch);
                }
            }
            out
        };
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let mine = match p.interest.as_mut() {
                None => changes.clone(),
                Some(i) => for_view(i, &changes),
            };
            if !mine.is_empty() && !Self::send_states(&p.tx, &mine) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let mine = match self.watcher_interest.get_mut(conn) {
                None => changes.clone(),
                Some(i) => for_view(i, &changes),
            };
            if !mine.is_empty() && !Self::send_states(tx, &mine) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// `changes` as `ToClient::State` messages, each at most the wire's cap. False if the player
    /// can't be sent them.
    fn send_states(tx: &mpsc::Sender<Message>, changes: &[StateChange]) -> bool {
        changes.chunks(wire::MAX_STATE_CHANGES).all(|part| Self::send_to(tx, &ToClient::State(part.to_vec())))
    }

    /// The light of the chunks a column has just lit, to everyone holding them. Without this a
    /// player who already has a chunk keeps the open light it was served with until something else
    /// resends the chunk, which is how the first build of this feature drew a lamp that lit nothing
    /// (the reviewer of bead `vox-lo1.30` found it). The blocks do not change, so only the light
    /// goes out, and a chunk whose light is uniform-open still sends nothing.
    fn broadcast_light(&mut self, keys: &[ChunkKey]) {
        let mut gone = Vec::new();
        for key in keys {
            let Some(m) = self.chunk_light_message(*key) else { continue };
            for (conn, p) in self.players.iter_mut() {
                let holds = p.interest.as_ref().is_none_or(|i| i.holds(*key));
                if holds && !Self::send_to(&p.tx, &m) {
                    gone.push(*conn);
                }
            }
            for (conn, tx) in &self.watchers {
                let holds = self.watcher_interest.get(conn).is_none_or(|i| i.holds(*key));
                if holds && !Self::send_to(tx, &m) {
                    gone.push(*conn);
                }
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// A whole chunk again (after a big build) to everyone who sees it.
    fn broadcast_chunk(&mut self, key: ChunkKey) {
        let Some(m) = self.chunk_message(key) else { return };
        let light = self.chunk_light_message(key);
        let states = self.chunk_state_message(key);
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let wanted = p.interest.as_mut().is_none_or(|i| {
                let w = i.wants_edit(key) || i.holds(key);
                if w {
                    i.mark_sent(key);
                }
                w
            });
            if wanted && !Self::send_chunk(&p.tx, &m, light.as_ref(), states.as_ref()) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let wanted = self.watcher_interest.get_mut(conn).is_none_or(|i| {
                let w = i.wants_edit(key) || i.holds(key);
                if w {
                    i.mark_sent(key);
                }
                w
            });
            if wanted && !Self::send_chunk(tx, &m, light.as_ref(), states.as_ref()) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// A planet tile's ground past its bounds, for the views that want it (ADR 0008 decision 6,
    /// docs/design/planet.md "Layer A"). A view whose wanted chunks past the bounds are all made and
    /// queued (`Interest::outside_done`) costs nothing here, so a tick with everyone standing still
    /// walks no view. The views that moved, or still wait for chunks, are walked once: their chunks
    /// not made yet are made, nearest any such view first, for as long as this tick's time lasts (at
    /// least one). Then each of those views is queued the made chunks it wants, which go out like the
    /// tile's own. With no view at all, nothing borrowed is kept. A tile with no planet has none of this.
    fn stream_borrowed(&mut self) {
        if !self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            return;
        }
        let bounds = self.cfg.bounds;
        let has_view = self.players.values().any(|p| p.interest.is_some()) || !self.watcher_interest.is_empty();
        if !has_view {
            self.forget_borrowed();
            return;
        }
        self.read_offline();
        // one walk per view that needs it: (centre, the chunks it wants past the bounds), or None for
        // a view that is done. In the same order as the views are visited below.
        let per_view: Vec<Option<(ChunkKey, Vec<ChunkKey>)>> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| (!i.outside_done()).then(|| (i.centre(), i.wanted_outside(bounds))))
            .collect();
        if per_view.iter().all(Option::is_none) {
            return;
        }
        let near = Self::nearest(per_view.iter().flatten().map(|(c, keys)| (*c, keys.as_slice())));
        let mut need: Vec<(i64, ChunkKey)> =
            near.iter().filter(|&(k, _)| !self.borrowed.contains_key(k)).map(|(k, d)| (*d, *k)).collect();
        need.sort_unstable();
        let started = Instant::now();
        for (n, (_, k)) in need.into_iter().enumerate() {
            // at least one is made each tick, so a view always gets some
            if n > 0 && started.elapsed() >= BORROWED_PER_TICK {
                break;
            }
            let c = borrowed_chunk(&self.cfg, &self.neighbour_chunks, k);
            self.borrowed.insert(k, c);
        }
        if self.borrowed.len() > BORROWED_MOST {
            let all = self.wanted_outside_all();
            self.trim_borrowed(BORROWED_MOST, &all);
        }
        // the made chunks with blocks, each view taking the ones it wants (`queue` skips what it
        // holds or has queued). A view is done once every chunk it wants is made; one the time ran
        // out before makes the view come round again next tick.
        let borrowed = &self.borrowed;
        let views = self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut());
        for (i, entry) in views.zip(per_view) {
            let Some((_, keys)) = entry else { continue };
            let ready: Vec<ChunkKey> = keys.iter().copied().filter(|k| matches!(borrowed.get(k), Some(Some(_)))).collect();
            if !ready.is_empty() {
                i.queue(ready);
            }
            i.set_outside_done(keys.iter().all(|k| borrowed.contains_key(k)));
        }
    }

    /// The distance from each chunk to the nearest view that wants it: `views` are each a view's
    /// centre and the chunks it wants.
    fn nearest<'a>(views: impl Iterator<Item = (ChunkKey, &'a [ChunkKey])>) -> HashMap<ChunkKey, i64> {
        let mut near: HashMap<ChunkKey, i64> = HashMap::new();
        for (c, keys) in views {
            for k in keys {
                let d = interest::dist2(*k, c);
                near.entry(*k).and_modify(|e| *e = (*e).min(d)).or_insert(d);
            }
        }
        near
    }

    /// Every view's wanted chunks past the bounds, with the distance to the nearest view: the set a
    /// trim must keep. Walks every view, so it is only taken when the cap is passed.
    fn wanted_outside_all(&self) -> HashMap<ChunkKey, i64> {
        let bounds = self.cfg.bounds;
        let lists: Vec<(ChunkKey, Vec<ChunkKey>)> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| (i.centre(), i.wanted_outside(bounds)))
            .collect();
        Self::nearest(lists.iter().map(|(c, keys)| (*c, keys.as_slice())))
    }

    /// Drops every borrowed chunk and its encoding: with no view, none is wanted.
    fn forget_borrowed(&mut self) {
        let mut encoded = self.encoded.borrow_mut();
        for (k, _) in self.borrowed.drain() {
            encoded.remove(&k);
        }
    }

    /// Drops the borrowed chunks no view wants (`wanted`: every view's chunks past the bounds, with
    /// their distances) until `most` are left, with their encodings; the farthest from every view go
    /// first. A wanted chunk is never dropped. A view that wants one again would make it again on
    /// every tick, and a queued key could be left with nothing to send. So above `most` only the
    /// unwanted go, and a cap below the wanted count drops what it can and no more.
    fn trim_borrowed(&mut self, most: usize, wanted: &HashMap<ChunkKey, i64>) {
        if self.borrowed.len() <= most {
            return;
        }
        let centres: Vec<ChunkKey> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| i.centre())
            .collect();
        let mut unwanted: Vec<(i64, ChunkKey)> = self
            .borrowed
            .keys()
            .filter(|k| !wanted.contains_key(*k))
            .map(|k| (centres.iter().map(|c| interest::dist2(*k, *c)).min().unwrap_or(i64::MAX), *k))
            .collect();
        unwanted.sort_unstable();
        let drop = self.borrowed.len() - most;
        for (_, k) in unwanted.into_iter().rev().take(drop) {
            self.borrowed.remove(&k);
            self.encoded.borrow_mut().remove(&k);
        }
    }

    /// The views the light follows: every player's and watcher's centre and radius. A client that sent no
    /// view has none, so the light does not follow it (its chunks are sent as the world is, open where
    /// no column is lit).
    fn light_views(&self) -> Vec<(ChunkKey, u16)> {
        self.players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| (i.centre(), i.radius()))
            .collect()
    }

    /// The light follows the players (docs/design/light.md, section 2.3a), driven from the tick. When a view
    /// has moved, the columns it wants are queued and the lit columns it has left are let go, with their
    /// light. Then the light thread is started if a column waits, and at most `LIGHT_FEED_PER_TICK` chunks
    /// are copied to it: the copy is the only light work on this thread. Returns the chunks copied. The
    /// light itself is lit on the thread and comes back as `Event::ColumnLit` (`column_lit`).
    pub(super) fn light_step(&mut self) -> usize {
        let b = self.world.bounds;
        if let Some(gone) = self.light_cols.set_views(self.light_views(), b) {
            for col in gone {
                for k in light::keys_of(col, b) {
                    self.light.remove(k);
                    self.light_versions.remove(&k);
                }
            }
        }
        if !self.light_cols.is_running() {
            if !self.light_cols.wants_worker() {
                return 0;
            }
            // without the event channel (the unit tests, which run no event loop) nothing can come back
            let Some(events) = self.far_events.clone() else { return 0 };
            let rules = self.light_rules.clone();
            let pass = self.light_cols.next_pass();
            match light::start(b, self.world.kinds, rules, pass, events, &self.cfg.name) {
                Ok(tx) => self.light_cols.attach(tx, pass),
                Err(e) => {
                    eprintln!("light for {}: {e}; the world serves open light", self.cfg.name);
                    self.light_cols.stop();
                    return 0;
                }
            }
        }
        match self.light_cols.feed(&self.world, b, light::LIGHT_FEED_PER_TICK, light::LIGHT_KEYS_PER_TICK) {
            Ok(n) => n,
            Err(()) => {
                eprintln!("light for {}: its thread stopped; the world serves open light", self.cfg.name);
                self.light_cols.stop();
                0
            }
        }
    }

    /// Queues the relight of the block that changed at `c` (the world already holds it). Nothing here
    /// waits for the light: the edit is applied and confirmed as it was, and the light follows at the
    /// tick's drain (`light_drain`).
    pub(super) fn light_queue_edit(&mut self, c: Cell) {
        self.relights.push_edit(c);
    }

    /// Queues the relight of a chunk a fill or a build changed in this batch (once per batch, light.md 2.9).
    pub(super) fn light_queue_chunk(&mut self, k: ChunkKey) {
        self.relights.push_chunk(k);
    }

    /// The light queue's drain, once a tick, after the tick's edits, scripts and circuits (light.md 2.4):
    /// it spends at most `LIGHT_CELLS_PER_TICK` cells and keeps the rest for the next tick. Nothing in
    /// it waits on a player.
    ///
    /// When a fill settles, every chunk its light moved goes to the players who hold it, once each, as
    /// `ChunkLight` (`broadcast_light`). The send is whole chunks, not `ToClient::Light` batches, on
    /// purpose: a chunk's light is 1,354 to 2,580 bytes measured (light.md 2.8), and a `LightChange` is
    /// about 14 bytes, so a chunk is worth 100 to 180 changed cells. A lamp in a room changes far more
    /// than that, so the batches would cost more bytes for every fill that matters. The cell-level diff
    /// would also need a second copy of every held chunk's light, which `vox_core::light` does not give us
    /// (its fill reports only the chunks it moved). Do not change this to batches without measuring.
    /// Settling, not each tick, is the send point: a chunk's light is served only once its version is
    /// marked, and that happens when the queue empties.
    pub(super) fn light_drain(&mut self) {
        if self.relights.is_empty() {
            return;
        }
        let moved = self.relights.drain(&self.world, &self.light_rules, &mut self.light, &mut self.light_versions);
        self.light_sends.extend(moved);
    }

    /// The chunks waiting to have their light sent, at most `LIGHT_SENDS_PER_TICK` a tick. A settled
    /// fill can move hundreds of chunks and each send encodes 32k cells once and the message again
    /// per holder, so sending them all at once would be unbounded work on the world thread — the
    /// shape of the two outages of 2026-12-04. Stale light draws fine, so the queue is simply paced.
    pub(super) fn light_send_step(&mut self) {
        if self.light_sends.is_empty() {
            return;
        }
        let n = self.light_sends.len().min(light::LIGHT_SENDS_PER_TICK);
        let batch: Vec<ChunkKey> = self.light_sends.drain(..n).collect();
        self.broadcast_light(&batch);
    }

    /// The light for chunk `k` if it is the version the pass lit it at, else None: an edit since then
    /// leaves the light stale, and a stale light is never served as the chunk's, nor written to a zone.
    pub(super) fn light_of(&self, k: ChunkKey, version: u32) -> Option<&vox_core::light::ChunkLight> {
        if self.light_versions.get(&k) != Some(&version) {
            return None;
        }
        self.light.get(k)
    }

    /// The light of cell `c` as the world serves it now. A chunk the pass lit is served from its light
    /// only while it is the version the pass lit (`light_versions`); an absent chunk only while it is
    /// still absent. Anything else, and any chunk no pass has lit, reads open: sky 15, block 0. Open
    /// first is the right way round for an old world, which is a little too bright and settles, where
    /// dark-then-brightening reads as a bug (light.md 2.5).
    #[cfg_attr(not(test), allow(dead_code))] // the wire's light is the next reader (its own bead)
    pub(super) fn light_at(&self, c: vox_core::world::Cell) -> (u8, u8) {
        let k = ChunkKey::of(c);
        let current = match self.world.chunk(k) {
            Some(ch) => self.light_versions.get(&k) == Some(&ch.version),
            None => !self.light_versions.contains_key(&k),
        };
        match self.light.get(k) {
            Some(l) if current => l.get(light::cell_index(c)),
            _ => (15, 0),
        }
    }

    /// A column's light, back on the world thread (`Event::ColumnLit`). A result from a thread that a restore
    /// dropped is ignored. A chunk is kept only while it is the version the thread copied: one the world has
    /// changed since reads open, and Relights owns its light. A column whose own chunks did not all still
    /// match is asked for again, so it is copied afresh and lit once more.
    pub(super) fn column_lit(&mut self, pass: u64, col: (i32, i32), chunks: Vec<(ChunkKey, u32, vox_core::light::ChunkLight)>, ok: bool) {
        if !self.light_cols.is_current(pass) {
            return;
        }
        let wanted = self.light_cols.finish(col);
        if !ok {
            eprintln!("light for {}: column {col:?} panicked; it serves open light", self.cfg.name);
            self.light_cols.fail(col);
            return;
        }
        // An empty answer is not a failure. A column whose chunks are all air has nothing to light:
        // `light_column` lights only the chunks that are really there (vox-core), and a chunk with
        // no light is served open, which is what air is. A panic on the worker comes back as no
        // answer at all, and is handled there.
        let mut again = false;
        let mut kept: Vec<ChunkKey> = Vec::new();
        for (k, v, l) in chunks {
            let kc = (k.0[0], k.0[2]);
            // a neighbour's chunk is kept only if its column is lit; the column's own only if it still wants it
            let take = if kc == col { wanted } else { self.light_cols.is_lit(kc) };
            if !take {
                continue;
            }
            let current = match self.world.chunk(k) {
                Some(c) => c.version == v,
                None => v == light::ABSENT,
            };
            if !current {
                again |= kc == col;
                continue;
            }
            self.light.insert(k, l);
            if v == light::ABSENT {
                self.light_versions.remove(&k);
            } else {
                self.light_versions.insert(k, v);
            }
            kept.push(k);
        }
        if !wanted {
            return;
        }
        if again {
            self.light_cols.requeue(col, self.world.bounds);
        } else {
            self.light_cols.mark_lit(col);
        }
        // the players holding these chunks were served open light while the column was owed
        if !kept.is_empty() {
            self.broadcast_light(&kept);
        }
    }

    /// Chunks queued for those who stream by view, paced to each one's budget, then the far tiles
    /// (see [`WorldState::stream_far`]). Run every tick; edits and poses never wait behind these.
    fn stream_step(&mut self) {
        let dt = self.streamed_at.elapsed().as_secs_f64();
        self.streamed_at = Instant::now();
        let now = self.started.elapsed().as_secs_f64();
        self.want_step();
        self.stream_borrowed();
        let waiting = self.players.values().any(|p| p.interest.as_ref().is_some_and(|i| i.has_pending()))
            || self.watcher_interest.values().any(|i| i.has_pending());
        if waiting {
            self.stream_chunks(dt);
        }
        self.stream_far(dt, now);
    }

    /// The chunks part of [`WorldState::stream_step`].
    fn stream_chunks(&mut self, dt: f64) {
        // a chunk's size as last encoded, or a guess for one not encoded yet: a chunk of one block
        // throughout (buried rock, most of a view) is a few bytes, anything else is taken as 2 KB.
        // What was really sent (the chunk, its light and its states) is charged after, so the pace
        // follows the real bytes whatever the guess.
        let sizes: HashMap<ChunkKey, usize> = self.encoded.borrow().iter().map(|(k, (_, d))| (*k, d.len())).collect();
        let (world, borrowed) = (&self.world, &self.borrowed);
        let size = |k: ChunkKey| {
            sizes.get(&k).copied().unwrap_or_else(|| {
                let c = world.chunk(k).or_else(|| borrowed.get(&k).and_then(Option::as_ref));
                if c.is_some_and(|c| c.heap_bytes() == 0) { UNIFORM_CHUNK_BYTES } else { GUESSED_CHUNK_BYTES }
            })
        };
        // a chunk is up to three messages (its blocks, light and states): never more than the
        // connection's queue has room for, with room kept for edits, poses and voice
        let most = |tx: &mpsc::Sender<Message>| (tx.capacity().saturating_sub(QUEUE_KEEP) / 3).min(CHUNKS_PER_TICK);
        let mut out: Vec<ChunkSends> = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            if let Some(i) = p.interest.as_mut() {
                let keys = i.take_paced_most(dt, size, most(&p.tx));
                if !keys.is_empty() {
                    out.push((p.tx.clone(), *conn, false, keys.into_iter().map(|k| (k, size(k))).collect()));
                }
            }
        }
        for (conn, i) in self.watcher_interest.iter_mut() {
            let Some(tx) = self.watchers.get(conn) else { continue };
            let keys = i.take_paced_most(dt, size, most(tx));
            if !keys.is_empty() {
                out.push((tx.clone(), *conn, true, keys.into_iter().map(|k| (k, size(k))).collect()));
            }
        }
        let mut gone = Vec::new();
        for (tx, conn, watcher, keys) in out {
            // the bytes sent past what the pace was charged (or, negative, short of it)
            let mut extra = 0i64;
            for (k, charged) in keys {
                let light = self.chunk_light_message(k);
                let states = self.chunk_state_message(k);
                let Some(m) = self.chunk_message(k) else { continue };
                let sent = [Some(&m), light.as_ref(), states.as_ref()].into_iter().flatten().map(payload_len).sum::<usize>();
                extra += sent as i64 - charged as i64;
                if !Self::send_chunk(&tx, &m, light.as_ref(), states.as_ref()) {
                    gone.push(conn);
                    break;
                }
            }
            let interest = if watcher { self.watcher_interest.get_mut(&conn) } else { self.players.get_mut(&conn).and_then(|p| p.interest.as_mut()) };
            if let Some(i) = interest {
                i.charge(extra as f64);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// Far tiles for those who stream by view (docs/design/far-field-octree.md). Every held tile
    /// anyone wants is touched first, so eviction leaves it alone. Then at most one tile not yet
    /// held is built, the nearest to its player's view centre (a build over [`far::SLOW_BUILD`]
    /// skips the next tick). Then each one's paced share goes out. A connection that can't keep up
    /// is left, as with chunks.
    fn stream_far(&mut self, dt: f64, now: f64) {
        if self.players.values().all(|p| p.far.is_none()) && self.watcher_far.is_empty() {
            return;
        }
        let tick = self.far.next_tick();
        let chunk_y = chunk_y(self.cfg.bounds);
        // the mood layers of the tiles whose chars changed, before they are sent. `now` is the clock
        // `edit` (`now_secs`) and `take_paced` use: `started.elapsed()` in `stream_step`.
        self.far.flush_mood(&self.world, chunk_y.clone(), &self.cfg.far_classes, now);
        for f in self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()) {
            f.touch_held(&mut self.far, tick);
        }
        if self.far.may_build() {
            let picked = {
                let interests: Vec<&FarInterest> =
                    self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()).collect();
                // the tie-break starts at a different player each tick
                far::pick_build(&interests, &self.far, tick as usize, now).map(|key| {
                    let mates = far::column_mates(&interests, &self.far, key, now);
                    // the distances are only needed for the planet caps (`make_room_under`, `make_room_remote`)
                    let dists = if self.far_held_cap().is_some() {
                        far::wanted_dists(&interests)
                    } else {
                        std::collections::HashMap::new()
                    };
                    (key, mates, dists)
                })
            };
            if let Some((key, mut mates, dists)) = picked {
                // on a planet world the held tiles are capped; a build with no room waits until the view moves
                let via_thread = self.far_events.is_some() && self.far_tile_is_remote(key);
                let room = match self.far_held_cap() {
                    None => true,
                    Some(_) if via_thread => self.far.make_room_remote(far::MAX_REMOTE_BYTES, key, &mut mates, &dists),
                    Some(cap) => self.far.make_room_under(cap, key, &mut mates, &dists),
                };
                if room {
                    if via_thread {
                        // past the world's own bounds: built on a thread, a few at once in the process. A
                        // tile not started now is still not held, so it is picked again next tick
                        self.start_far_build(key, mates, now);
                    } else {
                        let started = Instant::now();
                        let built = self.far.ensure(
                            key,
                            |k| self.world.chunk(k),
                            chunk_y.clone(),
                            &self.cfg.far_classes,
                            tick,
                        );
                        if built {
                            self.far.build_mood(key, &self.world, chunk_y.clone(), &self.cfg.far_classes);
                        }
                        self.far.note_build(started.elapsed());
                    }
                }
            }
        }
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(f) = p.far.as_mut() else { continue };
            let tiles = f.take_paced(dt, now, &mut self.far);
            if !Self::send_tiles(&p.tx, tiles) {
                gone.push(*conn);
            }
        }
        for (conn, f) in self.watcher_far.iter_mut() {
            let Some(tx) = self.watchers.get(conn) else { continue };
            let tiles = f.take_paced(dt, now, &mut self.far);
            if !Self::send_tiles(tx, tiles) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// The bounds far tiles are worked out in (`far::FarInterest`). On a planet tile they reach over
    /// the map round it (ADR 0008 decision 6): the planet wraps east to west, so any x is ground, and
    /// north and south are the map's edges, in this tile's blocks (its own bounds are -512..512 round
    /// its centre, see `planet_ground`). Other worlds keep their bounds.
    fn far_bounds(&self) -> Bounds {
        let Some(t) = self.cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return self.cfg.bounds };
        let (north, south) = planet_rows(t.size, t.at);
        Bounds { lo: [-(1 << 20), self.cfg.bounds.lo[1], north], hi: [1 << 20, self.cfg.bounds.hi[1], south] }
    }

    /// The most tree-held far tiles at once on a planet world (`far::MAX_HELD_PLANET_TILES`); None on
    /// other worlds. The remote tiles of a planet world are capped by bytes (`far::MAX_REMOTE_BYTES`).
    fn far_held_cap(&self) -> Option<usize> {
        self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()).then_some(far::MAX_HELD_PLANET_TILES)
    }

    /// The distance of each far tile the players and watchers want to their nearest (`far::wanted_dists`).
    fn far_dists(&self) -> std::collections::HashMap<TileKey, i64> {
        let interests: Vec<&FarInterest> =
            self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()).collect();
        far::wanted_dists(&interests)
    }

    /// Whether far tile `key` reaches past the world's own bounds on a planet tile. Its ground is then
    /// not all in the world's chunks, so it is built off the world thread (`start_far_build`).
    fn far_tile_is_remote(&self, key: TileKey) -> bool {
        if !self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            return false;
        }
        let b = self.cfg.bounds;
        let lo = vox_core::octree::tile_origin(key).map(i64::from);
        let hi = lo.map(|v| v + i64::from(vox_core::octree::TILE_BLOCKS));
        (0..3).any(|i| lo[i] < i64::from(b.lo[i]) || hi[i] > i64::from(b.hi[i]))
    }

    /// Starts the far tiles `key` and `mates` (the others in its (x, z) column that are wanted; see
    /// `far::column_mates`) on one thread, if they are past the world's own bounds (`far_tile_is_remote`).
    /// Tiles that are empty for sure are inserted here, empty, and not built. The world's chunks inside
    /// the job's box are cloned before the thread starts: where the world holds a chunk it is the
    /// ground, and where it holds none the chunk is air. The rest is made on the thread from the planet
    /// (`build_far_column`), and each tile comes back as `Event::FarBuilt`. An edit made after the clone
    /// is caught by `FarField::edit`, which drops that tile's build. A held remote tile due a rebuild is
    /// built the same way, and its result replaces the bytes it holds (`FarField::insert_remote`). Takes a
    /// process-wide build slot (`far::BuildSlot`); with none free nothing is started, and the tile is picked
    /// again later.
    fn start_far_build(&mut self, key: TileKey, mates: Vec<TileKey>, now: f64) {
        let Some(tile) = self.cfg.tile.clone() else { return };
        let Some(planet) = tile.planet.clone() else { return };
        let Some(events) = self.far_events.clone() else { return };
        let bounds = self.cfg.bounds;
        let mut keys = vec![key];
        keys.extend(mates.into_iter().filter(|k| self.far_tile_is_remote(*k)));
        let (empty, keys): (Vec<TileKey>, Vec<TileKey>) =
            keys.into_iter().partition(|k| far_tile_is_empty(&planet, tile.at, bounds, *k));
        let tick = self.far.current_tick();
        for k in empty {
            self.far.insert_built(k, vox_core::octree::Tile::new(k), tick);
        }
        if keys.is_empty() {
            return;
        }
        let Some(slot) = far::BuildSlot::take() else { return };

        let scratch = column_scratch(&planet, tile.at, &keys, bounds);
        let size = vox_core::world::CHUNK;
        let inside = |ck: ChunkKey| {
            (0..3).all(|i| {
                let v = ck.0[i] * size;
                v >= bounds.lo[i] && v + size <= bounds.hi[i]
            })
        };
        let (c0, c1) = (scratch.lo.map(|v| v.div_euclid(size)), scratch.hi.map(|v| v.div_euclid(size)));
        // only the chunks the world holds are cloned (an absent one is air, see `FarJob::own`). A planet's
        // box can have far more keys than the world has chunks, so the world's chunks are walked when there
        // are fewer than the box's keys: a hash lookup for each empty key would cost more than that walk.
        let box_keys: i64 = (0..3).map(|i| (i64::from(c1[i]) - i64::from(c0[i])).max(0)).product();
        let mut own = Vec::new();
        if box_keys <= self.world.chunk_count() as i64 {
            for x in c0[0]..c1[0] {
                for y in c0[1]..c1[1] {
                    for z in c0[2]..c1[2] {
                        let ck = ChunkKey([x, y, z]);
                        if let Some(c) = self.world.chunk(ck).filter(|_| inside(ck)) {
                            own.push((ck, c.clone()));
                        }
                    }
                }
            }
        } else {
            for ck in self.world.chunk_keys() {
                let in_box = (0..3).all(|i| ck.0[i] >= c0[i] && ck.0[i] < c1[i]);
                if let Some(c) = self.world.chunk(ck).filter(|_| in_box && inside(ck)) {
                    own.push((ck, c.clone()));
                }
            }
        }
        for &k in &keys {
            self.far.begin_build(k);
        }
        // a tile whose ground may hold edits (the world's own stored chunks in its box, or a neighbour's
        // edited chunks) is built by this world and never cached (`far::CacheKey::new`)
        let edited: Vec<ChunkKey> = own.iter().map(|(k, _)| *k).chain(self.neighbour_chunks.keys().copied()).collect();
        let cache: Vec<Option<(far::FarCache, far::CacheKey)>> = keys
            .iter()
            .map(|&k| {
                let shared = self.cfg.far_cache.as_ref()?;
                let ck = far::CacheKey::new(planet.seed, planet.size, self.far_id, tile.at, k, edited.iter().copied())?;
                Some((shared.clone(), ck))
            })
            .collect();
        let job = FarJob {
            column: [key[0], key[2]],
            keys: keys.clone(),
            planet,
            at: tile.at,
            scratch,
            own,
            places: self.cfg.places.clone(),
            palette: self.cfg.palette.clone(),
            classes: self.cfg.far_classes.clone(),
            chunk_y: chunk_y(bounds),
            cache,
        };
        let spawned = std::thread::Builder::new().name(format!("far-{}", self.cfg.name)).spawn(move || {
            // the slot is given back when this closure ends, however it ends
            let _slot = slot;
            let keys = job.keys.clone();
            let mut sent = 0;
            // a panic is caught, so each tile not made is reported and backs off rather than being left in flight
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                build_far_column(job, |key, made| {
                    sent += 1;
                    // the world has stopped when this fails, and nothing is left to hold the tile
                    let _ = events.blocking_send(Event::FarBuilt { key, made: Some(made) });
                })
            }));
            if ran.is_err() {
                for &key in &keys[sent..] {
                    let _ = events.blocking_send(Event::FarBuilt { key, made: None });
                }
            }
        });
        if let Err(err) = spawned {
            eprintln!("far tile {key:?}: couldn't start its build: {err}");
            for k in keys {
                self.far.build_failed(k, now);
            }
        }
    }

    /// One take of far tiles, in order. False if the connection couldn't keep up.
    fn send_tiles(tx: &mpsc::Sender<Message>, tiles: Vec<(TileKey, u8, Vec<u8>)>) -> bool {
        tiles.into_iter().all(|(key, depth, bytes)| Self::send_to(tx, &ToClient::FarTile { key, depth, bytes }))
    }

    pub(super) fn send_weather(&mut self) {
        self.keyframe_at = Instant::now();
        let Some(w) = &self.weather else { return };
        let m = ToClient::Weather(Box::new(w.keyframe()));
        self.broadcast(&m, None);
    }

    /// A player's `Put` or `Remove`: refused at once when they're over their edit rate or
    /// already waiting on the directory, otherwise judged now, or, for advanced rights not yet
    /// known, held while the directory answers (`editor_answer`).
    fn entity_edit(&mut self, conn: u64, id: u32, edit: Edit) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get_mut(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        if !p.edits.take(now) || p.pending.is_some() {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // a prop's owner comes from the server, like a portal's key: a new prop is stamped with the
        // account judging it, an existing one keeps the owner it has, so whatever owner the client
        // sent is overwritten (a page holds ids as JavaScript numbers, which lose a large id)
        let kept = match &edit {
            Edit::Put { entity: Some(id), .. } => match self.entities.map.get(id) {
                Some((_, Component::Prop(o))) => Some(o.owner),
                _ => None,
            },
            _ => None,
        };
        let judged = account.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        let old_trigger = match &edit {
            Edit::Put { entity: Some(id), .. } => self.entities.map.get(id).map(|(_, c)| c),
            _ => None,
        };
        let edit = stamp_trigger_owner(stamp_prop_owner(edit, judged, kept), judged, old_trigger);
        // a guest is judged as a builder, which the rules refuse; on a local `--editors-all`
        // world (no directory) a guest is an editor, judged as its local account (`guest_account`)
        let Some(account) = account else {
            let role = if self.cfg.editors_all { Role::Editor } else { Role::Builder };
            return self.apply_entity_edit(conn, id, edit, role);
        };
        if let Some(role) = self.role_of(account) {
            return self.apply_entity_edit(conn, id, edit, role);
        }
        // advanced rights are asked of the directory; the edit waits for the answer
        let asked = self.editors.as_ref().is_some_and(|asks| asks.try_send(Asking { conn, account }).is_ok());
        if !asked {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            // the role is set when the answer comes (see `Pending`)
            p.pending = Some(Pending { id, edit, role: Role::Builder });
        }
    }

    /// What a signed-in account may do without asking: everyone (`--editors-all`), builders
    /// (no directory to ask), or the answer kept for `EDITOR_CACHE`. None: ask the directory.
    fn role_of(&self, account: u64) -> Option<Role> {
        if self.cfg.editors_all {
            return Some(Role::Editor);
        }
        if self.editors.is_none() {
            return Some(Role::Builder);
        }
        self.editor_cache
            .get(&account)
            .filter(|(at, _)| at.elapsed() < EDITOR_CACHE)
            .map(|(_, editor)| if *editor { Role::Editor } else { Role::Builder })
    }

    /// The plots changed (the directory's rules). Each player is sent their rights again, but
    /// only those whose rights changed.
    fn set_plots(&mut self, plots: Vec<Plot>) {
        self.plots = plots;
        // a witness has no rights to send (witness.md section 3)
        let conns: Vec<u64> = self.players.iter().filter(|(_, p)| !p.witness).map(|(c, _)| *c).collect();
        for conn in conns {
            self.send_rights(conn, true);
        }
    }

    /// What `conn` may do with plots, as the client judges its previews (`ToClient::Rights`):
    /// whether they may edit any box, and each plot, with whether they build there. No account
    /// number goes out. Judged as the edits are (`apply_entity_edit`): a guest is its local
    /// account on an `--editors-all` world.
    fn rights_for(&self, account: Option<u64>, conn: u64) -> ToClient {
        // an answer no longer kept (EDITOR_CACHE) is not a change: what was last said stands, so a
        // rules poll after the cache expires does not tell an editor they are none
        let said = self.players.get(&conn).and_then(|p| match &p.last_rights {
            Some(ToClient::Rights { editor, .. }) => Some(*editor),
            _ => None,
        });
        let editor = self.cfg.editors_all
            || account.is_some_and(|a| match self.role_of(a) {
                Some(role) => role == Role::Editor,
                None => said.unwrap_or(false),
            });
        let judged = account.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        let plots = self
            .plots
            .iter()
            // a plot the client would refuse the whole list for (`wire::sane_rights`) is left out;
            // `holds` never matches it either
            .filter(|pl| pl.x0 <= pl.x1 && pl.z0 <= pl.z1)
            .take(wire::MAX_RIGHTS_PLOTS)
            .map(|pl| wire::PlotRect { x0: pl.x0, z0: pl.z0, x1: pl.x1, z1: pl.z1, mine: judged.is_some_and(|a| pl.builders.contains(&a)) })
            .collect();
        ToClient::Rights { editor, plots }
    }

    /// Sends `conn` its rights as they are now. With `only_changed`, only when they differ from
    /// what was last sent to them.
    fn send_rights(&mut self, conn: u64, only_changed: bool) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        let rights = self.rights_for(account, conn);
        if only_changed && p.last_rights.as_ref() == Some(&rights) {
            return;
        }
        if !Self::send_to(&tx, &rights) {
            return self.leave(conn);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.last_rights = Some(rights);
        }
    }

    /// The directory answered whether `account` may make advanced edits (`None`: it did not
    /// answer, which refuses the held edit). A held edit is then judged, as it would have been.
    fn editor_answer(&mut self, conn: u64, account: u64, editor: Option<bool>) {
        if let Some(e) = editor {
            self.editor_cache.retain(|_, (at, _)| at.elapsed() < EDITOR_CACHE);
            self.editor_cache.insert(account, (Instant::now(), e));
        }
        // the answer may change their rights, whether or not an edit waits on it
        self.send_rights(conn, false);
        // a fill or copy held for this answer is judged now (with the answer kept), or refused without one
        if let Some(held) = self.players.get_mut(&conn).and_then(|p| p.pending_fill.take()) {
            if editor.is_some() {
                match held {
                    HeldFill::Fill(id, min, max, block, mode) => self.start_fill(conn, id, min, max, block, mode),
                    HeldFill::Copy { id, min, max } => self.start_copy(conn, id, min, max),
                    HeldFill::Paste { id, at, turn, mirror, air, clip } => self.start_paste(conn, id, at, turn, mirror, air, Some(clip)),
                }
            } else if let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) {
                self.refuse_entity(conn, &tx, held.id(), EntityWhy::Unavailable);
            }
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        let Some(pending) = p.pending.take() else { return };
        let tx = p.tx.clone();
        match editor {
            None => self.refuse_entity(conn, &tx, pending.id, EntityWhy::Unavailable),
            Some(true) => self.apply_entity_edit(conn, pending.id, pending.edit, Role::Editor),
            Some(false) => self.apply_entity_edit(conn, pending.id, pending.edit, Role::Builder),
        }
    }

    /// Tells the sender their edit was refused, and no one else.
    fn refuse_entity(&mut self, conn: u64, tx: &mpsc::Sender<Message>, id: u32, why: EntityWhy) {
        if !Self::send_to(tx, &ToClient::EntityRefused { id, why }) {
            self.leave(conn);
        }
    }

    /// Keeps an uploaded script (`ToServer::PutScript`; scripting.md, How a script gets there). The
    /// source was checked by `judge`; it is compiled in the world's VM first, so a script that does
    /// not compile is not kept, and its error goes to the sender as a notice (the first line, with
    /// no paths in it). A kept script is answered with its name. Its cap is `entities::MAX_SCRIPTS`,
    /// the most `add_script` holds.
    fn store_script(&mut self, conn: u64, id: u32, source: &str) -> bool {
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return false };
        let hex: String = vox_format::script::hash(source.as_bytes()).0.iter().map(|b| format!("{b:02x}")).collect();
        if let Err(why) = self.script_vm.compile(&hex, source) {
            let shown: String = why.split_whitespace().filter(|w| !w.contains(['/', '\\'])).collect::<Vec<_>>().join(" ");
            let text: String = format!("your script was not kept: {shown}").chars().take(120).collect();
            let _ = Self::send_to(&tx, &ToClient::Notice { text });
            self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
            return false;
        }
        match self.scripts.add_script(source.as_bytes()) {
            Ok(hash) => {
                if !Self::send_to(&tx, &ToClient::ScriptDone { id, hash }) {
                    self.leave(conn);
                }
                true
            }
            Err(_) => {
                self.refuse_entity(conn, &tx, id, EntityWhy::TooMany);
                false
            }
        }
    }

    /// Checks an edit against the rules, then makes it. A player portal the directory keeps
    /// (a new one, which costs Authority, or a keyed one, moved, re-linked or removed) is held
    /// while the directory answers (`hold_for_directory`, `portal_answer`); anything else is
    /// made at once (`commit_edit`).
    fn apply_entity_edit(&mut self, conn: u64, id: u32, edit: Edit, role: Role) {
        let Some(p) = self.players.get(&conn) else { return };
        let (signed_in, at, tx) = (p.account, p.at, p.tx.clone());
        let judged = signed_in.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        if let Err(why) = self.judge(&edit, role, judged, at, self.view_of(conn)) {
            return self.refuse_entity(conn, &tx, id, why);
        }
        // only a signed-in player has a directory account to ask about portals
        if let Some(account) = signed_in {
            match self.directory_first(&edit, role, false) {
                Ok(None) => {}
                Ok(Some((call, body))) => return self.hold_for_directory(conn, Pending { id, edit, role }, account, call, body),
                Err(why) => return self.refuse_entity(conn, &tx, id, why),
            }
        }
        self.commit_edit(conn, id, edit);
    }

    /// The directory call a judged edit needs before the world may make it, if any: a new
    /// portal by a builder is charged (`Make`); a keyed portal is moved (`Update`, unless
    /// `moved` is already done), given another destination (`Link`), or removed (`Remove`).
    /// None: the world makes the edit alone. Errors refuse the edit: a destination the
    /// directory cannot hold for a keyed portal (see `keyed_call`).
    fn directory_first(&self, edit: &Edit, role: Role, moved: bool) -> Result<Option<(PortalCall, serde_json::Value)>, EntityWhy> {
        match edit {
            Edit::Put { entity: None, component: Component::Portal(p), .. } if role == Role::Builder => {
                // the directory charges a builder's portal and keeps its key, so it is asked
                // before it is placed; an editor's is free, and unkeyed
                Ok(Some((PortalCall::Make, make_body(p))))
            }
            Edit::Put { entity: Some(id), component: Component::Portal(new), .. } => match self.entities.map.get(id) {
                Some((_, Component::Portal(old))) if old.key.is_some() => {
                    // a player's portal belongs to its owner: an editor's change is refused here,
                    // not asked of the directory, which would refuse it for the owner check
                    if role == Role::Editor {
                        return Err(EntityWhy::NotYours);
                    }
                    let current = old.key.and_then(|k| self.portal_routes.get(&k)).and_then(|r| r.to.as_deref());
                    keyed_call(old, new, moved, current)
                }
                _ => Ok(None),
            },
            Edit::Remove { entity, .. } => match self.entities.map.get(entity) {
                Some((_, Component::Portal(p))) => match p.key {
                    // as above: an editor may not remove a player's portal
                    Some(_) if role == Role::Editor => Err(EntityWhy::NotYours),
                    Some(key) => Ok(Some((PortalCall::Remove, serde_json::json!({ "key": key })))),
                    None => Ok(None),
                },
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// Holds a judged edit while the directory answers a portal call (one held edit per player),
    /// and asks it. Without a directory, or when the question can't be queued, the edit is
    /// refused as unavailable.
    ///
    /// A `Make` carries an idempotency key built from the world, the account, the edit's id and
    /// its body (not the connection). The directory keeps the answer to a key for a day and gives
    /// it again for a repeat, so a retry of the same edit is charged once, on whatever connection
    /// it comes. The editor keeps its ids unique across reconnects and page reloads (`editor`). A
    /// client that retries with a new edit id, or the same id for another place, makes a new
    /// request, which the directory may charge again.
    fn hold_for_directory(&mut self, conn: u64, pending: Pending, account: u64, call: PortalCall, mut body: serde_json::Value) {
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return };
        let id = pending.id;
        if self.portals.is_none() {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if call == PortalCall::Make {
            // one request id per purchase: a repeat of the same request is answered, not charged
            // again, and a different request under the same edit id is a new one
            let key = idem_key(&self.cfg.name, account, id, &body);
            body["idem"] = serde_json::json!(key);
        }
        let asked = self.portals.as_ref().is_some_and(|asks| {
            asks.try_send(PortalAsk { conn: Some(conn), account, id, call, body }).is_ok()
        });
        if !asked {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.pending = Some(pending);
        }
    }

    /// Asks the directory to refund a portal's charge, for a portal the world did not place.
    /// Nobody waits for the answer; a failed refund is logged by the office.
    fn refund_portal(&mut self, account: u64, key: i64) {
        if !self.ask_refund(account, key) {
            // the queue is full: the tick tries once more (see `run`)
            self.refunds_due.push((account, key));
        }
    }

    fn ask_refund(&self, account: u64, key: i64) -> bool {
        self.portals.as_ref().is_some_and(|asks| {
            asks.try_send(PortalAsk { conn: None, account, id: 0, call: PortalCall::Refund, body: serde_json::json!({ "key": key }) }).is_ok()
        })
    }

    /// Where walking through a doorway leads: its own url and arrival, or for a keyed portal to
    /// a world or a pair, the url and arrival its rules row gives (None: no travel).
    fn travel_of(&self, p: &Portal) -> Option<(Option<String>, [f32; 3])> {
        match &p.to {
            Dest::World { .. } | Dest::Pair { .. } => {
                let route = self.portal_routes.get(&p.key?)?;
                Some((Some(route.url.clone()?), route.arrive))
            }
            _ => p.travel(),
        }
    }

    /// The directory answered a held portal call for `conn`'s edit. Refusals (no answer, a
    /// refused call) refuse the edit. A new portal the directory made is judged again as it
    /// stands now, and placed with its key (or refunded, when the rules no longer allow it). A
    /// moved keyed portal is then given its destination, if that changed, or is made here.
    fn portal_answer(&mut self, conn: u64, account: u64, id: u32, call: PortalCall, status: Option<u16>, body: serde_json::Value) {
        let Some(p) = self.players.get_mut(&conn) else {
            // they left while the directory answered: a portal it made is given back, unless the
            // charge is in use. A portal already placed under its key is kept (the retry that
            // reached the directory first placed it), and so is one whose edit still waits for its
            // own answer on another connection of the account: that answer places it, or refunds it
            if let (PortalCall::Make, Some(200), Some(key)) = (call, status, body["key"].as_i64()) {
                let placed = self.entities.map.values().any(|(_, c)| matches!(c, Component::Portal(p) if p.key == Some(key)));
                let waiting = self.players.values().any(|p| p.account == Some(account) && p.pending.as_ref().is_some_and(|q| q.id == id));
                if !placed && !waiting {
                    self.refund_portal(account, key);
                }
            }
            return;
        };
        let (tx, at) = (p.tx.clone(), p.at);
        let Some(Pending { id, edit, role }) = p.pending.take() else { return };
        let Some(status) = status else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        };
        if status != 200 {
            return self.refuse_entity(conn, &tx, id, portal_refusal(call, status));
        }
        match call {
            PortalCall::Make => {
                let Edit::Put { component: Component::Portal(mut made), .. } = edit else {
                    return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
                };
                // a reply with no key cannot be placed or refunded by key: the player is refused
                let Some(key) = body["key"].as_i64() else {
                    return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
                };
                // a rules fetch that came first has already placed this portal (its key is in
                // the list the directory keeps): it is placed, so nothing more is answered
                // (a retry after a reconnect gets the same key: the portal is not placed again,
                // but the sender is told the edit is done, or its page would wait for ever)
                let existing = self.entities.map.iter().find_map(|(e, (seq, c))| {
                    matches!(c, Component::Portal(p) if p.key == Some(key)).then_some((*e, *seq))
                });
                if let Some((entity, seq)) = existing {
                    if !Self::send_to(&tx, &ToClient::EntityDone { id, entity, seq }) {
                        self.leave(conn);
                    }
                    return;
                }
                // judged as the builder proposed it (with no key, as a new portal must be), now
                let proposed = Edit::Put { entity: None, expect: None, component: Component::Portal(made.clone()) };
                if let Err(why) = self.judge(&proposed, role, Some(account), at, self.view_of(conn)) {
                    self.refund_portal(account, key);
                    return self.refuse_entity(conn, &tx, id, why);
                }
                made.key = Some(key);
                if let Some(name) = body["name"].as_str() {
                    made.name = name.to_string();
                }
                if let Err(why) = Component::Portal(made.clone()).validate() {
                    self.refund_portal(account, key);
                    return self.refuse_entity(conn, &tx, id, why);
                }
                let placed = self.commit_edit(conn, id, Edit::Put { entity: None, expect: None, component: Component::Portal(made) });
                if !placed {
                    // no id was left for it: the charge is given back (the player was refused)
                    self.refund_portal(account, key);
                }
            }
            PortalCall::Update => match self.directory_first(&edit, role, true) {
                Ok(Some((next, next_body))) => self.hold_for_directory(conn, Pending { id, edit, role }, account, next, next_body),
                Ok(None) => self.commit_after_directory(conn, id, edit, role),
                Err(why) => self.refuse_entity(conn, &tx, id, why),
            },
            PortalCall::Link => self.commit_after_directory(conn, id, edit, role),
            PortalCall::Remove => {
                if body["removed"].as_bool() == Some(true) {
                    self.commit_after_directory(conn, id, edit, role);
                } else {
                    // the directory had no such portal: the list it keeps has already moved on
                    self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
                }
            }
            PortalCall::Refund => {}
        }
    }

    /// Judges an edit again, now the directory has answered (the place, the rights and the
    /// caps may all have changed while it was held), then makes it.
    fn commit_after_directory(&mut self, conn: u64, id: u32, edit: Edit, role: Role) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, at, tx) = (p.account, p.at, p.tx.clone());
        if let Err(why) = self.judge(&edit, role, account, at, self.view_of(conn)) {
            return self.refuse_entity(conn, &tx, id, why);
        }
        self.commit_edit(conn, id, edit);
    }

    /// Makes an edit the rules have passed: a new edit number (taken only once the change is
    /// made), the entity log, and the change to everyone. An Objective or Settings change is
    /// taken up by the running world. Returns whether it was made; when it was not (no id left
    /// for a new entity), the player has been refused.
    fn commit_edit(&mut self, conn: u64, id: u32, edit: Edit) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let (name, tx, account) = (p.name.clone(), p.tx.clone(), p.account);
        let by = name.clone();
        let seq = self.seq + 1;
        let when = now_unix();
        let keyed: bool;
        // the cells a prop stood in before this edit took it away or moved it: what stood on it
        // (on a table) may have lost its support
        let mut vacated: Vec<[i32; 3]> = Vec::new();
        let (change, zones, touched) = match edit {
            Edit::Put { entity, component, .. } => {
                let old = entity.and_then(|e| self.entities.map.get(&e)).map(|(_, c)| c.clone());
                keyed = matches!(component, Component::Portal(ref p) if p.key.is_some())
                    || matches!(old, Some(Component::Portal(ref p)) if p.key.is_some());
                let Some(eid) = self.entities.put(seq, when, name, account, entity, component.clone()) else {
                    // no id left to give a new entity
                    self.refuse_entity(conn, &tx, id, EntityWhy::TooMany);
                    return false;
                };
                self.props.index_change(eid, old.as_ref(), Some(&component));
                self.script_sync(eid);
                if let Some(Component::Prop(q)) = &old {
                    vacated = self.props.cells(q);
                }
                let mut zones = vec![entities::zone_key(&component)];
                zones.extend(old.as_ref().map(entities::zone_key));
                let touched = is_objective_or_settings(&component)
                    || is_biome_paint(&component)
                    || old.as_ref().is_some_and(|c| is_objective_or_settings(c) || is_biome_paint(c));
                (EntityChange { seq, entity: eid, component: Some(component) }, zones, touched)
            }
            Edit::Build { node } => return self.start_build(conn, id, node),
            Edit::Script { source } => return self.store_script(conn, id, &source),
            Edit::Remove { entity, .. } => {
                let Some(old) = self.entities.remove(seq, when, name, account, entity) else {
                    self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
                    return false;
                };
                self.props.index_change(entity, Some(&old), None);
                self.script_sync(entity);
                if let Component::Prop(q) = &old {
                    vacated = self.props.cells(q);
                }
                keyed = matches!(old, Component::Portal(ref p) if p.key.is_some());
                let touched = is_objective_or_settings(&old) || is_biome_paint(&old);
                (EntityChange { seq, entity, component: None }, vec![entities::zone_key(&old)], touched)
            }
        };
        self.seq = seq;
        if keyed {
            // the directory's list is about to change: its fetch is woken, and any list fetched
            // from now on (that began after this) is applied. The time is taken first, so a
            // fetch that begins after the wake is never older than it.
            self.last_keyed_commit = Some(Instant::now());
            if let Some(now) = &self.rules_now {
                now.notify_one();
            }
        }
        // the zones it was in and is in are changed for the next snapshot
        self.snap_changed.extend(zones);
        let done = ToClient::EntityDone { id, entity: change.entity, seq };
        self.broadcast_entities(vec![change]);
        // to the sender alone, after the change itself, so the page's `done` follows the
        // `entities` event that carries it
        if !Self::send_to(&tx, &done) {
            self.leave(conn);
        }
        if touched {
            self.refresh_from_entities();
        }
        // the same rule as for a broken block: what was held up by the prop that went (or moved
        // away) goes with it, as the player who did it
        if !vacated.is_empty() {
            self.drop_unsupported(&by, account, vacated);
        }
        true
    }

    /// The entity the edit is about, as the sender last saw it: it must exist, and `expect` must
    /// be the seq of its last change (`Changed` otherwise).
    fn held(&self, id: EntityId, expect: Option<u64>) -> Result<&Component, EntityWhy> {
        let seq = self.entities.seq_of(id).ok_or(EntityWhy::Changed)?;
        if expect != Some(seq) {
            return Err(EntityWhy::Changed);
        }
        self.entities.map.get(&id).map(|(_, c)| c).ok_or(EntityWhy::Changed)
    }

    /// The prop rules for an edit of `editing` (None for a new entity): whether the world accepts
    /// a prop's hash, whether its footprint is free, the cells it covers and whether it has a
    /// surface to stand on. The footprint check
    /// leaves out the entity being changed, so a prop may be turned or moved onto its own old cells.
    #[allow(clippy::type_complexity)]
    fn prop_rules(
        &self,
        editing: Option<EntityId>,
    ) -> (
        impl Fn(&[u8; 16]) -> bool + '_,
        impl Fn(&Prop) -> bool + '_,
        impl Fn(&Prop) -> Vec<[i32; 3]> + '_,
        impl Fn(&Prop) -> bool + '_,
    ) {
        let lib = &self.props;
        let known = move |hash: &[u8; 16]| lib.known(hash);
        let cells = move |p: &Prop| lib.cells(p);
        let free = move |p: &Prop| {
            // only the props near `p` (the index), not every prop in the world
            let others = lib
                .near(p)
                .into_iter()
                .filter(move |id| Some(*id) != editing)
                .filter_map(|id| match self.entities.map.get(&id) {
                    Some((_, Component::Prop(q))) => Some(q),
                    _ => None,
                });
            props::free(lib, p, others, |c| self.world.get(c) != 0)
        };
        let supported = move |p: &Prop| self.stands(p);
        (known, free, cells, supported)
    }

    /// Is this block water? The palette names it, as the terrain does (`vox_core::terrain`).
    fn is_water(&self, block: u16) -> bool {
        block != 0 && self.cfg.palette.get(usize::from(block) - 1).is_some_and(|n| n == "water")
    }

    /// The height below which the world is solid with no blocks (the Void's endless floor): the
    /// live Settings' `floor`, read as the client reads it, so both agree on what is ground.
    pub(crate) fn endless_floor(&self) -> Option<i32> {
        self.applied.get("floor").and_then(|v| v.as_i64()).map(|f| f as i32)
    }

    /// Does the prop stand on a surface it accepts, in the world as it is now? Blocks that hold a
    /// prop up are those that are neither air nor water, and the endless floor; a table is
    /// another prop.
    fn stands(&self, p: &Prop) -> bool {
        let floor = self.endless_floor();
        let solid = |c: [i32; 3]| {
            if floor.is_some_and(|f| c[1] < f) {
                return true;
            }
            let b = self.world.get(c);
            b != 0 && !self.is_water(b)
        };
        let water = |c: [i32; 3]| self.is_water(self.world.get(c));
        self.props.stands(p, &solid, &water, |id| match self.entities.map.get(&id) {
            Some((_, Component::Prop(q))) => Some(q),
            _ => None,
        })
    }

    /// Removes the props that have lost what they stood on, after blocks changed at `broken` (a
    /// cell that held a block: broken, replaced, or turned to water). A prop that no longer has any
    /// of its surfaces and leaned on one of those cells is removed as the player `by` made it
    /// go: the same entity log, edit number and broadcast as an editor's removal. The removed
    /// prop's own cells then count as broken, so what stood on it (on a table) goes too. Only
    /// props in the chunk columns around each cell are looked at. A prop already floating before
    /// (placed before this rule) is left alone, and so is an orphan (its hash is not in the
    /// catalogue, so it has no surfaces to lose). Nothing goes back to an inventory yet: there
    /// is none.
    pub(super) fn drop_unsupported(&mut self, by: &str, account: Option<u64>, broken: Vec<[i32; 3]>) {
        let mut changes = Vec::new();
        let mut broken = broken;
        while !broken.is_empty() {
            let cells: HashSet<[i32; 3]> = broken.drain(..).collect();
            // the props around any of the cells, once each
            let mut candidates: Vec<EntityId> = cells.iter().flat_map(|&c| self.props.around(c)).collect();
            candidates.sort_unstable();
            candidates.dedup();
            for id in candidates {
                let Some((_, Component::Prop(p))) = self.entities.map.get(&id) else { continue };
                if !self.props.leans_on(p, &cells) || self.stands(p) {
                    continue;
                }
                let p = p.clone();
                let seq = self.seq + 1;
                let Some(old) = self.entities.remove(seq, now_unix(), by.to_string(), account, id) else { continue };
                self.props.index_change(id, Some(&old), None);
                self.seq = seq;
                self.snap_changed.insert(entities::zone_key(&old));
                changes.push(EntityChange { seq, entity: id, component: None });
                broken.extend(self.props.cells(&p));
            }
        }
        if !changes.is_empty() {
            self.broadcast_entities(changes);
        }
    }

    /// Starts a build the rules have passed (`judge`): the node's recipe is expanded and checked
    /// (`expand_node`), and the build is queued for `build_step`. A refusal is answered to the
    /// builder alone. The build is made by the builder as ordinary edits are, so it is logged
    /// the same way. Returns whether it was started.
    fn start_build(&mut self, conn: u64, id: u32, node: EntityId) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // the slot is taken before the recipe is expanded, so a refused build costs it too
        self.last_build = Some(Instant::now());
        let blocks = match self.expand_node(node, account) {
            Ok(blocks) => blocks,
            Err(why) => {
                self.refuse_entity(conn, &tx, id, why);
                return false;
            }
        };
        self.builds.push_back(BuildJob {
            conn,
            id,
            node: Some(node),
            player,
            name,
            account,
            blocks: VecDeque::from(blocks),
            last_seq: self.seq,
            undo: None,
            changed: Vec::new(),
            left: 0,
        });
        true
    }

    /// Keeps a finished build for its builder's undo (`ToServer::Unbuild`): on their connection,
    /// while they are here. Builds go on when their builder leaves, so one that finishes after that
    /// is kept for the account instead, and so is one whose builder has come back on another
    /// connection meanwhile (the account's builds are on that one by then).
    fn keep_build(&mut self, conn: u64, account: Option<u64>, kept: KeptBuild) {
        let here = if self.players.contains_key(&conn) {
            Some(conn)
        } else {
            account.and_then(|a| self.players.iter().find(|(_, p)| p.account == Some(a)).map(|(c, _)| *c))
        };
        if let Some(p) = here.and_then(|c| self.players.get_mut(&c)) {
            Self::put_kept(&mut p.kept, kept);
        } else if let Some(a) = account {
            let mut list = self.take_away(a);
            Self::put_kept(&mut list, kept);
            self.keep_away(a, list);
        }
    }

    /// Adds a finished build to a player's kept list: once per build number, and at most
    /// `KEPT_BUILDS`, the oldest dropped first. Then the oldest go while the list holds more than
    /// `KEPT_CELLS_PER_PLAYER` cells, but never the newest build.
    fn put_kept(list: &mut VecDeque<KeptBuild>, kept: KeptBuild) {
        list.retain(|k| k.build != kept.build);
        list.push_back(kept);
        while list.len() > KEPT_BUILDS {
            list.pop_front();
        }
        while list.len() > 1 && list.iter().map(|k| k.changed.len()).sum::<usize>() > KEPT_CELLS_PER_PLAYER {
            list.pop_front();
        }
    }

    /// Takes the builds kept for an account that left (none if it has none).
    fn take_away(&mut self, account: u64) -> VecDeque<KeptBuild> {
        self.kept_away_order.retain(|&a| a != account);
        self.kept_away.remove(&account).unwrap_or_default()
    }

    /// Keeps an account's builds after it left. Two connections of one account can leave one after
    /// the other, so the builds are merged with those already kept (as a player's own list is, by
    /// `put_kept`: at most `KEPT_BUILDS`, the oldest dropped), not replaced. The accounts are
    /// bounded (`KEPT_ACCOUNTS`) and so are the cells they hold together (`KEPT_CELLS_AWAY`); the
    /// account that left longest ago goes first. The newest account is never the one dropped.
    fn keep_away(&mut self, account: u64, list: VecDeque<KeptBuild>) {
        if list.is_empty() {
            return;
        }
        let mut all = self.take_away(account);
        for k in list {
            Self::put_kept(&mut all, k);
        }
        self.kept_away.insert(account, all);
        self.kept_away_order.push_back(account);
        while self.kept_away_order.len() > 1 && (self.kept_away_order.len() > KEPT_ACCOUNTS || self.kept_away_cells() > KEPT_CELLS_AWAY) {
            let Some(old) = self.kept_away_order.pop_front() else { break };
            self.kept_away.remove(&old);
        }
    }

    /// How many cells the builds kept for accounts that left hold, in all.
    fn kept_away_cells(&self) -> usize {
        self.kept_away.values().flatten().map(|k| k.changed.len()).sum()
    }

    /// A build found these cells already holding the block it would put there, so it relies on
    /// them: they come out of every kept build (of every player, and of the accounts that left),
    /// so undoing the earlier build leaves them. A queued undo that has not reached them yet loses
    /// them as well, each counted as left, as a cell changed since is. A build with nothing left
    /// to undo is no longer kept.
    fn rely_on(&mut self, cells: &HashSet<[i32; 3]>) {
        for p in self.players.values_mut() {
            Self::forget_cells(&mut p.kept, cells);
        }
        // an account left with no build to undo is forgotten, so it does not hold a place in the order
        self.kept_away.retain(|_, list| {
            Self::forget_cells(list, cells);
            !list.is_empty()
        });
        self.kept_away_order.retain(|a| self.kept_away.contains_key(a));
        for job in self.builds.iter_mut() {
            let Some(u) = job.undo.as_mut() else { continue };
            let mut blocks = VecDeque::with_capacity(job.blocks.len());
            let mut expect = VecDeque::with_capacity(u.expect.len());
            for ((cell, old), want) in job.blocks.drain(..).zip(u.expect.drain(..)) {
                if cells.contains(&cell) {
                    u.left += 1;
                } else {
                    blocks.push_back((cell, old));
                    expect.push_back(want);
                }
            }
            job.blocks = blocks;
            u.expect = expect;
        }
    }

    fn forget_cells(list: &mut VecDeque<KeptBuild>, cells: &HashSet<[i32; 3]>) {
        for k in list.iter_mut() {
            k.changed.retain(|(c, _, _)| !cells.contains(c));
        }
        list.retain(|k| !k.changed.is_empty());
    }

    /// A player's `Unbuild`: queues the undo of one of their kept builds (`KeptBuild`), applied
    /// by `build_step` like a build. Refused as `TooFast` over their edit rate, as `Unavailable`
    /// while one of their builds or undos is still running, and as `Changed` when no such build
    /// is kept for them. The kept build is used up by its undo. A cell now in a plot the player
    /// has no part in is left as it is, as a build there would have been refused.
    fn start_unbuild(&mut self, conn: u64, id: u32, build: u32) {
        let now = self.started.elapsed().as_secs_f64();
        // an editor the owner has since removed (as far as the cache already knows; the directory
        // is not asked, so a plain revert never waits on it) may not undo their build either
        let revoked = self.players.get(&conn).and_then(|p| p.account).and_then(|a| self.role_of(a)) == Some(Role::Builder);
        let Some(p) = self.players.get_mut(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        if !p.edits.take(now) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        if revoked {
            return self.refuse_entity(conn, &tx, id, EntityWhy::NotYours);
        }
        if self.builds.iter().any(|j| j.conn == conn) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(i) = p.kept.iter().position(|k| k.build == build) else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
        };
        let Some(kept) = p.kept.remove(i) else { return };
        let (player, name, fill) = (p.id, p.name.clone(), kept.fill);
        let mut blocks = VecDeque::with_capacity(kept.changed.len());
        let mut expect = VecDeque::with_capacity(kept.changed.len());
        let mut left = 0;
        for (cell, old, new) in kept.changed {
            if self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a))) {
                left += 1;
                continue;
            }
            blocks.push_back((cell, old));
            expect.push_back(new);
        }
        self.builds.push_back(BuildJob {
            conn,
            id,
            // an undo of a fill is answered as one (`FillDone`); an undo of a build has no node
            node: if fill { None } else { Some(EntityId(0)) },
            player,
            name,
            account,
            blocks,
            last_seq: self.seq,
            undo: Some(Undo { expect, restored: 0, left }),
            changed: Vec::new(),
            left: 0,
        });
    }

    /// A box fill (`ToServer::Fill`, protocol 14), judged by `vox_core::edit::check_fill` and queued
    /// as a build with no node, so `build_step` applies it like a build and answers `FillDone`. The
    /// rules are docs/design/editor-camera-and-volumes.md, section 3. A fill of at most one batch is
    /// applied at once, so a click is not held behind other players' big jobs. A refusal goes to
    /// its sender alone.
    fn start_fill(&mut self, conn: u64, id: u32, min: [i32; 3], max: [i32; 3], block: u16, mode: edit::FillMode) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // a world that refuses building says so before anyone is asked for rights (see `building_allowed`)
        if !building_allowed(&self.applied) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        // a block no base or required pack defines (a hole, or a removed pack's) may not be placed
        let named = match mode {
            edit::FillMode::Replace { from } => [block, from],
            _ => [block, 0],
        };
        if named.iter().any(|b| !self.block_defined(*b)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        // who is judged, and as what; a held fill waits for the directory (see `rights_or_hold`)
        let held = HeldFill::Fill(id, min, max, block, mode);
        let Some((role, judged)) = self.rights_or_hold(conn, id, held) else { return };
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        // ids run to the highest reserved one; holes and removed packs' ids were refused above
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len };
        let (min, max, count) = match edit::check_fill(&check, min, max, block, mode) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time, as `start_unbuild` allows: checked before the rate, so a refusal here
        // costs no tokens. Per account when signed in, so one account's many connections still
        // queue one fill (each connection has its own buckets)
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, count as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // the cells the mode touches, each with the block it gets (Hollow clears its inside). A
        // Replace keeps only the cells holding `from`. Cells in a plot the account does not build
        // in are left out and counted, for an editor (a builder's were all checked above).
        // reserved up front: a full box is 262,144 cells, and growing by doubling would copy it
        let mut blocks: VecDeque<([i32; 3], u16)> = VecDeque::with_capacity(count as usize);
        let mut left = 0u32;
        for (cell, shell) in edit::fill_cells(min, max, mode) {
            if let edit::FillMode::Replace { from } = mode
                && self.world.get(cell) != from
            {
                continue;
            }
            if self.plots.iter().any(|pl| pl.holds(cell) && !judged.is_some_and(|a| pl.builders.contains(&a))) {
                left += 1;
                continue;
            }
            blocks.push_back((cell, if shell { block } else { 0 }));
        }
        if blocks.is_empty() {
            if !Self::send_to(&tx, &ToClient::FillDone { id, seq: self.seq, changed: 0, left }) {
                self.leave(conn);
            }
            return;
        }
        let small = blocks.len() <= FILL_AT_ONCE;
        let job = BuildJob { conn, id, node: None, player, name, account, blocks, last_seq: self.seq, undo: None, changed: Vec::new(), left };
        if small {
            self.builds.push_front(job);
            self.build_step();
        } else {
            self.builds.push_back(job);
        }
    }

    /// A copy (`ToServer::Copy`, protocol 18, docs/design/copy-paste.md, section 3): the box's blocks are
    /// read on the world thread into the sender's clipboard, which replaces the old one, and the sender
    /// is answered with `CopyDone`. Judged by `vox_core::edit::check_copy`. It writes nothing, so it
    /// needs no building right; it is paid for from the fill bucket as a fill is, so repeated full-box
    /// copies cannot starve the tick. It starts no job, but it waits while the account's job runs. A
    /// refusal goes to its sender alone.
    fn start_copy(&mut self, conn: u64, id: u32, a: [i32; 3], b: [i32; 3]) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        // who is judged, and as what; a held copy waits for the directory (see `rights_or_hold`)
        let Some((role, judged)) = self.rights_or_hold(conn, id, HeldFill::Copy { id, min: a, max: b }) else { return };
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len };
        let (min, max, volume) = match edit::check_copy(&check, a, b) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time per account, as `start_fill` allows
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, volume as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // a side is 1 to 64 (`fill_box`), so it fits a u8. The cells are read in `clip_index` order:
        // x outer, then z, then y, as the loops below walk them.
        let size: [u8; 3] = std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as u8);
        let mut cells: Vec<u16> = Vec::with_capacity(volume as usize);
        let mut solid = 0u32;
        for x in min[0]..=max[0] {
            for z in min[2]..=max[2] {
                for y in min[1]..=max[1] {
                    debug_assert_eq!(
                        edit::clip_index(size, [(x - min[0]) as u8, (y - min[1]) as u8, (z - min[2]) as u8]),
                        cells.len()
                    );
                    let block = self.world.get([x, y, z]);
                    solid += u32::from(block != 0);
                    cells.push(block);
                }
            }
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.clipboard = Some(Clipboard { size, cells });
        }
        if !Self::send_to(&tx, &ToClient::CopyDone { id, size, solid }) {
            self.leave(conn);
        }
    }

    /// A paste (`ToServer::Paste`, protocol 18, docs/design/copy-paste.md, sections 3 to 5): the clipboard
    /// is written at `at`, turned and mirrored, as one job, and answered with `FillDone` as a fill is. `clip`
    /// is the clipboard a held paste carried (`HeldFill::Paste`); None reads the sender's own now. Judged by
    /// `check_paste` and `rights_or_hold`, as a fill is; paid from the fill bucket, the solid cells when
    /// `air` is false (clipboard air writes nothing) and the whole box when it is true.
    #[allow(clippy::too_many_arguments)]
    fn start_paste(&mut self, conn: u64, id: u32, at: [i32; 3], turn: u8, mirror: bool, air: bool, clip: Option<Clipboard>) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // a world that refuses building says so before anyone is asked for rights (see `building_allowed`)
        if !building_allowed(&self.applied) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(clip) = clip.or_else(|| p.clipboard.clone()) else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
        };
        // who is judged, and as what; a held paste waits for the directory (see `rights_or_hold`)
        let held = HeldFill::Paste { id, at, turn, mirror, air, clip: clip.clone() };
        let Some((role, judged)) = self.rights_or_hold(conn, id, held) else { return };
        // a pack may have changed since the copy: every block the clipboard holds must still be defined
        let ids: BTreeSet<u16> = clip.cells.iter().copied().collect();
        if ids.iter().any(|b| !self.block_defined(*b)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len };
        let (min, max, count) = match edit::check_paste(&check, at, clip.size, turn) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time per account, as `start_fill` allows
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let solid = clip.cells.iter().filter(|&&b| b != 0).count();
        let cost = if air { count as usize } else { solid };
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, cost as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        let (table, unturned) = self.turned_ids(&ids, turn, mirror);
        if unturned > 0 {
            eprintln!("{}: a paste by {name} kept the id of {unturned} block(s) it could not turn", self.cfg.name);
        }
        // cells are walked in `clip_index` order (x, then z, then y), so each is read at its own index.
        // A cell in a plot the judged account does not build in is left out and counted, as `start_fill` does.
        let size = clip.size;
        let mut blocks: VecDeque<([i32; 3], u16)> = VecDeque::with_capacity(clip.cells.len());
        let mut left = 0u32;
        for x in 0..size[0] {
            for z in 0..size[2] {
                for y in 0..size[1] {
                    let local = [x, y, z];
                    let block = clip.cells[edit::clip_index(size, local)];
                    if block == 0 && !air {
                        continue;
                    }
                    let [dx, dy, dz] = edit::turn_cell(size, local, turn, mirror);
                    let cell = [at[0] + i32::from(dx), at[1] + i32::from(dy), at[2] + i32::from(dz)];
                    if self.plots.iter().any(|pl| pl.holds(cell) && !judged.is_some_and(|a| pl.builders.contains(&a))) {
                        left += 1;
                        continue;
                    }
                    blocks.push_back((cell, table.get(&block).copied().unwrap_or(block)));
                }
            }
        }
        if blocks.is_empty() {
            if !Self::send_to(&tx, &ToClient::FillDone { id, seq: self.seq, changed: 0, left }) {
                self.leave(conn);
            }
            return;
        }
        let small = blocks.len() <= FILL_AT_ONCE;
        let job = BuildJob { conn, id, node: None, player, name, account, blocks, last_seq: self.seq, undo: None, changed: Vec::new(), left };
        if small {
            self.builds.push_front(job);
            self.build_step();
        } else {
            self.builds.push_back(job);
        }
    }

    /// The id each block of a paste takes when it is turned and mirrored (docs/design/copy-paste.md,
    /// section 4): its variant's key turned by `turn_variant`, named again and looked up in this world's
    /// palette. A block that is not a variant keeps its id without a count. A variant whose turned form
    /// has no id here (a pack's names, or a turn the family has no key for) keeps its id and is counted,
    /// so the server's log says how many did not turn. The names are the merged palette's when packs are
    /// on, as `new` picks them, so the lookup agrees with `block_of`.
    fn turned_ids(&self, ids: &BTreeSet<u16>, turn: u8, mirror: bool) -> (HashMap<u16, u16>, u32) {
        let mut table: HashMap<u16, u16> = ids.iter().map(|&b| (b, b)).collect();
        // nothing turns with no turn and no mirror, so nothing is looked up
        if turn.is_multiple_of(4) && !mirror {
            return (table, 0);
        }
        let names: &[String] = self.packs.as_ref().map_or(&self.cfg.palette, |p| &p.merged.names);
        let mut unturned = 0u32;
        for &id in ids {
            // id 0 is air and has no name; an id past the names is not a block of this world
            let Some(name) = usize::from(id).checked_sub(1).and_then(|i| names.get(i)) else { continue };
            let Some(v) = vox_core::shape::variant_of_any(name, names) else { continue };
            let Some(key) = vox_core::shape::turn_variant(v.family, &v.key, turn, mirror) else {
                unturned += 1;
                continue;
            };
            match self.block_of(&vox_core::shape::variant_name(v.base, v.family, &key)) {
                Some(to) => {
                    table.insert(id, to);
                }
                None => unturned += 1,
            }
        }
        (table, unturned)
    }

    /// Who a box edit is judged as, or whether it is held. `Some((role, judged))` when the rights are
    /// known now: a guest is an editor only on a local `--editors-all` world (judged as its local
    /// account, see `guest_account`). A signed-in account whose rights are not known (the kept answer
    /// lasts EDITOR_CACHE) is asked of the directory, and `held` waits for the answer, which
    /// `editor_answer` judges. One held edit at a time, checked before asking, so a flood of edits
    /// cannot become a flood of directory calls. `None` when the edit was refused or is held; the
    /// refusal is already sent to its sender.
    fn rights_or_hold(&mut self, conn: u64, id: u32, held: HeldFill) -> Option<(Role, Option<u64>)> {
        let p = self.players.get(&conn)?;
        let (account, tx) = (p.account, p.tx.clone());
        let a = match account {
            None if self.cfg.editors_all => return Some((Role::Editor, Some(guest_account(conn)))),
            None => {
                self.refuse_entity(conn, &tx, id, EntityWhy::NotYours);
                return None;
            }
            Some(a) => a,
        };
        if let Some(role) = self.role_of(a) {
            return Some((role, Some(a)));
        }
        let free = self.players.get(&conn).is_some_and(|p| p.pending_fill.is_none());
        if !free {
            self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
            return None;
        }
        let asked = self.editors.as_ref().is_some_and(|asks| asks.try_send(Asking { conn, account: a }).is_ok());
        if !asked {
            self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
            return None;
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.pending_fill = Some(held);
        }
        None
    }

    /// Whether a box is in view of a player: a chunk of the box that their interest holds. A box of
    /// at most 64 cells a side covers at most 3 chunks an axis, so every chunk it covers is checked
    /// (27 at most). With no view, the box's nearest cell must be in reach, as an edit's is.
    fn box_in_view(&self, conn: u64, min: [i32; 3], max: [i32; 3]) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let at = p.at;
        let (lo, hi) = (ChunkKey::of(min).0, ChunkKey::of(max).0);
        let mut probes = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    probes.push(ChunkKey([x, y, z]));
                }
            }
        }
        match p.interest.as_ref() {
            Some(i) => probes.iter().any(|k| i.in_view(*k)),
            None => {
                let nearest = at.map(|a| [0, 1, 2].map(|i| (a[i].floor() as i32).clamp(min[i], max[i])));
                nearest.is_some_and(|c| within_reach(at, c))
            }
        }
    }

    /// Whether a player may place block `block`: air, or an id the base or a required pack
    /// defines. A world without packs leaves that to `World::check`, as it always did.
    fn block_defined(&self, block: u16) -> bool {
        block == 0 || self.packs.as_ref().is_none_or(|p| p.merged.is_defined(block))
    }

    /// The blocks a node's recipe builds, as (cell, block id), or why they can't be built: the
    /// node must be there, the world must have a palette vox-art takes, the recipe must expand
    /// (`Invalid`, or `TooBig` over the cap), and every cell must be inside the world and outside
    /// other people's plots.
    fn expand_node(&self, node: EntityId, account: Option<u64>) -> Result<Vec<([i32; 3], u16)>, EntityWhy> {
        if let Some((_, Component::BiomePaint(b))) = self.entities.map.get(&node) {
            return self.expand_regrow(b, account);
        }
        let Some((_, Component::Node(n))) = self.entities.map.get(&node) else { return Err(EntityWhy::Changed) };
        let Some((palette, ids)) = &self.build_palette else { return Err(EntityWhy::Unavailable) };
        let graph = vox_graph::entity::from_entity(node.0, n).map_err(|_| EntityWhy::Invalid)?;
        let cells = vox_graph::expand(&graph, palette).map_err(|error| match error {
            vox_graph::ExpandError::TooBig { .. } => EntityWhy::TooBig,
            vox_graph::ExpandError::Invalid(_) => EntityWhy::Invalid,
        })?;
        let mut blocks = Vec::with_capacity(cells.len());
        for (at, name) in cells {
            let block = *ids.get(&name).ok_or(EntityWhy::Invalid)?;
            if !self.block_defined(block) {
                return Err(EntityWhy::Invalid);
            }
            if !self.cfg.bounds.contains(at) {
                return Err(EntityWhy::Outside);
            }
            if self.plots.iter().any(|pl| pl.holds(at) && !account.is_some_and(|a| pl.builders.contains(&a))) {
                return Err(EntityWhy::NotYours);
            }
            blocks.push((at, block));
        }
        Ok(blocks)
    }

    /// A painted biome's regrow, as a build's blocks (`terrain::regrow`): its natural ground's
    /// top blocks made the biome's own, an atlas tile picking them as its generation would.
    /// Refused as `Invalid` for a biome the table doesn't know, `TooBig` over
    /// `MAX_REGROW_COLUMNS`, `Unavailable` when the palette has none of its top blocks; columns in
    /// other people's plots are left as they are, as a plot's builders own its ground.
    fn expand_regrow(&self, b: &vox_core::entity::BiomePaint, account: Option<u64>) -> Result<Vec<([i32; 3], u16)>, EntityWhy> {
        let biome = vox_core::biome::table().id(&b.biome).ok_or(EntityWhy::Invalid)?;
        let (seed, offset) = match &self.cfg.tile {
            Some(t) => (t.seed, [t.at[0].saturating_mul(vox_core::terrain::TILE), t.at[1].saturating_mul(vox_core::terrain::TILE)]),
            None => (0, [0, 0]),
        };
        let cells = vox_core::terrain::regrow(&self.world, b, biome, &self.cfg.palette, seed, offset).map_err(|why| match why {
            vox_core::terrain::RegrowWhy::TooBig => EntityWhy::TooBig,
            vox_core::terrain::RegrowWhy::NoBlocks => EntityWhy::Unavailable,
        })?;
        Ok(cells.into_iter().filter(|&(at, _)| !self.plots.iter().any(|pl| pl.holds(at) && !account.is_some_and(|a| pl.builders.contains(&a)))).collect())
    }

    /// Applies the next batch of the queued build at the front, once a tick: up to
    /// `BUILD_PER_TICK` blocks, each an ordinary edit made by the builder (a new edit number, a log
    /// row, a change to the chunk for the next save). Other players' edits made meanwhile are in the
    /// same order. A chunk this batch changes by more than `BULK_CHUNK` blocks is sent whole; the
    /// rest go out as `Applied`. When the last block is in, the builder is answered with
    /// `EntityDone` (a node's build or its undo), or `FillDone` (a box fill or its undo), if they
    /// are still here. A job with blocks left goes to the back of the queue, so jobs take turns:
    /// a big fill does not hold up a small one or another player's build. A batch is at most
    /// `BUILD_PER_TICK` cells looked at, changed or not.
    ///
    /// A build keeps going when its builder leaves; when the world closes
    /// mid-build, the blocks already applied are saved like any edit and the rest are lost, so
    /// the build is left part done.
    pub(super) fn build_step(&mut self) {
        let Some(mut job) = self.builds.pop_front() else { return };
        let mut made: Vec<(u64, [i32; 3], u16)> = Vec::new();
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        // cells that held a block and now hold another: props may have lost what they stood on
        let mut changed_cells: Vec<[i32; 3]> = Vec::new();
        // cells this build found already holding the block it would put there (see `rely_on`)
        let mut relied: HashSet<[i32; 3]> = HashSet::new();
        // cells looked at this tick, changed or skipped: a fill that changes nothing (clearing an
        // empty box) must not run all its cells in one tick either
        let mut examined = 0usize;
        while made.len() < BUILD_PER_TICK && examined < BUILD_PER_TICK {
            let Some((cell, block)) = job.blocks.pop_front() else { break };
            examined += 1;
            // an undo puts the old block back only where the cell still holds what the build put
            if let Some(u) = job.undo.as_mut()
                && u.expect.pop_front() != Some(self.world.get(cell))
            {
                u.left += 1;
                continue;
            }
            // nor does a build or its undo put a solid block where a prop has come to stand, as an
            // ordinary edit may not (Why::Blocked)
            if block != 0
                && self.props.covers_cell(cell, |id| match self.entities.map.get(&id) {
                    Some((_, Component::Prop(q))) => Some(q),
                    _ => None,
                })
            {
                match job.undo.as_mut() {
                    Some(u) => u.left += 1,
                    None => job.left += 1,
                }
                continue;
            }
            // a block already there is no change, as an ordinary edit refuses it
            let old = match self.world.edit(cell, block) {
                Ok(old) => old,
                Err(why) => {
                    if why == Why::NoChange && job.undo.is_none() {
                        relied.insert(cell);
                    }
                    continue;
                }
            };
            self.flora.invalidate_column(cell[0], cell[2]);
            match job.undo.as_mut() {
                Some(u) => u.restored += 1,
                None => job.changed.push((cell, old, block)),
            }
            if old != 0 {
                changed_cells.push(cell);
            }
            self.seq += 1;
            self.log.push((self.seq, now_unix(), job.name.clone(), job.account, cell, old, block));
            self.reactions.wake(cell);
            self.water_wake(cell);
            let key = ChunkKey::of(cell);
            self.mark_dirty(key);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(key));
            *per_chunk.entry(key).or_default() += 1;
            made.push((self.seq, cell, block));
        }
        // a fill or a build queues the chunks this batch changed, once each, never its cells (light.md 2.9)
        for k in per_chunk.keys().copied() {
            self.light_queue_chunk(k);
        }
        if !relied.is_empty() {
            self.rely_on(&relied);
        }
        if let Some(&(seq, _, _)) = made.last() {
            job.last_seq = seq;
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = made
            .iter()
            .filter(|(_, cell, _)| !bulk.contains(&ChunkKey::of(*cell)))
            // Id 0 is never a client's edit number (the client's `fresh_id` never returns 0), so a builder's
            // predicted edits, which the client drops by matching id, are not dropped by a build.
            .map(|&(seq, cell, block)| Applied { seq, player: job.player, id: 0, cell, block })
            .collect();
        if !applied.is_empty() {
            self.broadcast_edits(applied);
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        // after the blocks, so everyone sees the support go and then the prop
        if !changed_cells.is_empty() {
            self.drop_unsupported(&job.name, job.account, changed_cells);
        }
        if job.blocks.is_empty() {
            // counts are taken before `changed` may move into the kept build below
            let sat = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            let (changed, left) = match &job.undo {
                Some(u) => (sat(u.restored), sat(u.left)),
                None => (sat(job.changed.len()), job.left),
            };
            let fill = job.node.is_none();
            // a build that changed nothing has nothing to undo, and would take a kept slot
            if job.undo.is_none() && !job.changed.is_empty() {
                let kept = KeptBuild { build: job.id, changed: std::mem::take(&mut job.changed), fill };
                self.keep_build(job.conn, job.account, kept);
            }
            if let Some(tx) = self.players.get(&job.conn).map(|p| p.tx.clone()) {
                let sent = match job.node {
                    Some(entity) => {
                        let done = ToClient::EntityDone { id: job.id, entity, seq: job.last_seq };
                        let mut sent = Self::send_to(&tx, &done);
                        if let Some(u) = &job.undo {
                            let text = format!("Undid the build: {} blocks back; {} changed since were left", u.restored, u.left);
                            sent = sent && Self::send_to(&tx, &ToClient::Notice { text });
                        }
                        sent
                    }
                    None => {
                        let done = ToClient::FillDone { id: job.id, seq: job.last_seq, changed, left };
                        Self::send_to(&tx, &done)
                    }
                };
                if !sent {
                    self.leave(job.conn);
                }
            }
        } else {
            // to the back, not the front: each job takes one batch per turn, so a big fill does not
            // hold up the others (a one-block fill waits at most one batch per other running job)
            self.builds.push_back(job);
        }
    }

    /// The streamed view of `conn`, if it has sent one (`ToServer::View`). Entity edits are
    /// judged by it: a body that stands still (the editor's camera) reaches what it streams.
    fn view_of(&self, conn: u64) -> Option<&Interest> {
        self.players.get(&conn).and_then(|p| p.interest.as_ref())
    }

    /// The rules for an edit, in order: staleness, then `vox_core::edit`'s checks (rights,
    /// destinations, place, caps), then the world's own: the old place is in reach too (so a
    /// far entity cannot be dragged), and at most one Objective and one Settings. Reach is the
    /// player's streamed view when they have one, else 8 m from their eyes.
    pub(super) fn judge(&self, edit: &Edit, role: Role, account: Option<u64>, at: Option<[f32; 3]>, view: Option<&Interest>) -> Result<(), EntityWhy> {
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let ground = |c: [i32; 3]| self.world.get(c) != 0;
        let spawns = self.entities.map.values().filter(|(_, c)| matches!(c, Component::Spawn(_))).count();
        // in reach: a chunk of the player's view when they stream one (as a fill is checked), else
        // 8 m from their eyes
        let eight_m = edit::reach_from(at);
        let reach = |c: [i32; 3]| match view {
            Some(i) => i.in_view(ChunkKey::of(c)),
            None => eight_m(c),
        };
        match edit {
            Edit::Put { entity, expect, component } => {
                // the values first: the zone and plot helpers below read the component's position
                component.validate()?;
                // the packs are fixed until the world's next open (signed-packs.md section 6): a
                // Settings Put that names other packs is refused, whoever sends it. Refused as the
                // level's own settings are ("that's not yours"): packs are changed in the level file.
                if let Component::Settings(s) = component {
                    let new: serde_json::Value = serde_json::from_str(&s.json).unwrap_or_default();
                    if crate::signed_packs::packs_changed(&self.opened_settings, &new) {
                        return Err(EntityWhy::NotYours);
                    }
                }
                let old = match entity {
                    None => None,
                    Some(id) => Some(self.held(*id, *expect)?),
                };
                let zone = entities::zone_key(component);
                let (known_prop, footprint_free, prop_cells, prop_supported) = self.prop_rules(*entity);
                let props_in_plot = match component {
                    Component::Prop(p) => props_in_plot(&plots, &self.props, &self.entities, prop_cell(p.at)),
                    _ => 0,
                };
                let ctx = Ctx {
                    role,
                    account,
                    at,
                    bounds: self.cfg.bounds,
                    plots: &plots,
                    props_in_plot,
                    prop_footprint_free: &footprint_free,
                    prop_cells: &prop_cells,
                    known_prop: &known_prop,
                    prop_supported: &prop_supported,
                    zone_entities: self.entities.zone_count(zone),
                    moves_zone: old.is_some_and(|o| entities::zone_key(o) != zone),
                    plot_portals: plot_portals_at(&plots, component, &self.entities),
                    spawns,
                    ground: &ground,
                    reach: &reach,
                };
                edit::check_put(&ctx, old, component)?;
                // the script and the caps come after the place and the rights, so a refusal names the first thing wrong
                if let Component::Trigger(t) = component {
                    self.check_trigger(*entity, old, component, t)?;
                }
                // the placed agents' caps (ai-navigation.md section 8); the agent itself, moved or
                // changed, is not counted against them
                if matches!(component, Component::Agent(_)) {
                    let others = || self.entities.map.iter().filter(|(id, (_, c))| Some(**id) != *entity && matches!(c, Component::Agent(_)));
                    if others().count() >= crate::agents::MAX_PLACED
                        || others().filter(|(_, (_, c))| entities::zone_key(c) == zone).count() >= crate::agents::MAX_PLACED_ZONE
                    {
                        return Err(EntityWhy::TooMany);
                    }
                }
                // a tile's Settings may close its edges (see over_edge), but may name only the
                // ways this tile has; bad JSON is already refused by `validate` above
                if let Component::Settings(s) = component
                    && let Some(tile) = &self.cfg.tile
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s.json)
                    && let Some(field) = v.get("atlas").and_then(|a| a.get("edges"))
                {
                    // anything but a list would read as "says nothing" in over_edge, so every
                    // edge would quietly open: refuse it instead
                    let Some(edges) = field.as_array() else { return Err(EntityWhy::Invalid) };
                    let allowed: Vec<&str> = tile.edges();
                    let mut seen: Vec<&str> = Vec::new();
                    for e in edges {
                        match e.as_str() {
                            Some(n) if allowed.contains(&n) && !seen.contains(&n) => seen.push(n),
                            _ => return Err(EntityWhy::Invalid),
                        }
                    }
                }
                if let Some(from) = old.and_then(entities::position)
                    && !reach(cell_of(from))
                {
                    return Err(EntityWhy::TooFar);
                }
                if is_objective_or_settings(component) {
                    let kind = std::mem::discriminant(component);
                    if self.entities.map.iter().any(|(&other, (_, c))| Some(other) != *entity && std::mem::discriminant(c) == kind) {
                        return Err(EntityWhy::TooMany);
                    }
                }
                Ok(())
            }
            Edit::Build { node } => {
                // a build (a node, a painted biome's regrow) changes blocks: never where building
                // is off (Limbo)
                if !building_allowed(&self.applied) {
                    return Err(EntityWhy::Unavailable);
                }
                // advanced rights only, as every advanced edit; the node must be in reach (as a
                // Put of it would be), and a world starts one build per BUILD_EVERY
                if role != Role::Editor {
                    return Err(EntityWhy::NotYours);
                }
                match self.entities.map.get(node) {
                    None => return Err(EntityWhy::Changed),
                    Some((_, Component::Node(n))) if reach(n.at) => {}
                    Some((_, Component::Node(_))) => return Err(EntityWhy::TooFar),
                    // building a painted biome regrows the natural ground under it
                    // (`terrain::regrow`); its middle is measured at the editor's height, as
                    // placing it was (`edit::paint_cell`)
                    Some((_, Component::BiomePaint(b))) => {
                        let m = b.middle();
                        let y = at.map_or(0, |a| a[1].floor() as i32);
                        if !reach([m[0].floor() as i32, y, m[1].floor() as i32]) {
                            return Err(EntityWhy::TooFar);
                        }
                    }
                    Some(_) => return Err(EntityWhy::Invalid),
                }
                if self.last_build.is_some_and(|t| t.elapsed() < BUILD_EVERY) {
                    return Err(EntityWhy::TooFast);
                }
                Ok(())
            }
            // a script is the world's own code, so only an editor keeps one (scripting.md, How a
            // script gets there). Checked here, so a source that does not check is never compiled.
            Edit::Script { source } => {
                if role != Role::Editor {
                    return Err(EntityWhy::NotYours);
                }
                vox_format::script::check(source.as_bytes()).map_err(|_| EntityWhy::Invalid)?;
                let name = vox_format::script::hash(source.as_bytes()).0;
                if self.scripts.script(&name).is_none() && self.scripts.held().len() >= entities::MAX_SCRIPTS {
                    return Err(EntityWhy::TooMany);
                }
                Ok(())
            }
            Edit::Remove { entity, expect } => {
                let old = self.held(*entity, *expect)?;
                let (known_prop, footprint_free, prop_cells, prop_supported) = self.prop_rules(Some(*entity));
                let ctx = Ctx {
                    role,
                    account,
                    at,
                    bounds: self.cfg.bounds,
                    plots: &plots,
                    props_in_plot: 0,
                    prop_footprint_free: &footprint_free,
                    prop_cells: &prop_cells,
                    known_prop: &known_prop,
                    prop_supported: &prop_supported,
                    zone_entities: 0,
                    moves_zone: false,
                    plot_portals: 0,
                    spawns,
                    ground: &ground,
                    reach: &reach,
                };
                edit::check_remove(&ctx, old)
            }
        }
    }

    /// The world's own checks on a block: it is in the palette the required packs define, and the
    /// edit fits the world (bounds, and it is not already that block). Scripts use these too.
    pub(super) fn block_known(&self, cell: [i32; 3], block: u16) -> Result<(), Why> {
        // a pack's block that no required pack defines is refused as an unknown block
        let defined = block == 0 || self.packs.as_ref().is_none_or(|k| k.merged.is_defined(block));
        let known = if defined { self.world.check(cell, block) } else { Err(Why::NoSuchBlock) };
        known.map(|_| ())
    }

    /// A solid block may not go where a colliding prop stands (breaking one is not refused here: a
    /// prop that loses its support is removed after it, see `drop_unsupported`).
    pub(super) fn block_clear(&self, cell: [i32; 3], block: u16) -> Result<(), Why> {
        let in_prop = block != 0
            && self.props.covers_cell(cell, |id| match self.entities.map.get(&id) {
                Some((_, Component::Prop(q))) => Some(q),
                _ => None,
            });
        if in_prop { Err(Why::Blocked) } else { Ok(()) }
    }

    /// The block step of an edit, once it is allowed: makes the change, then the flora, the log, the
    /// chunks to save and send, the far field, and the broadcast. The player's own counting stays
    /// with the caller: scripts must not count.
    pub(super) fn apply_block_edit(&mut self, cell: [i32; 3], block: u16, by: Editor) -> Result<BlockEffects, Why> {
        let old = self.world.edit(cell, block)?;
        self.flora.invalidate_column(cell[0], cell[2]);
        self.seq += 1;
        let a = Applied { seq: self.seq, player: by.player, id: by.request, cell, block };
        self.log.push((self.seq, now_unix(), by.name.clone(), by.account, cell, old, block));
        // the cell and its neighbours may react now (a player's or a script's edit alike)
        self.reactions.wake(cell);
        self.water_wake(cell);
        // `mark_dirty`, inlined: a method would borrow all of self while the player is held
        let k = ChunkKey::of(cell);
        self.dirty.insert(k);
        self.light_queue_edit(cell);
        if self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) && (!margin_dirs(k).is_empty() || self.want_from.values().any(|r| in_want(*r, k))) {
            self.border_dirty.insert(k);
        }
        let now_secs = self.started.elapsed().as_secs_f64();
        self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
        self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(cell)));
        let lit_by = (block != 0 && block == self.rules.fire_block && self.cfg.fire).then_some((cell, by.account));
        let broke = (old != 0).then_some((by.name, by.account, cell));
        self.broadcast_edits(vec![a]);
        Ok(BlockEffects { old, broke, lit_by })
    }

    pub(super) fn message(&mut self, conn: u64, msg: ToServer) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get_mut(&conn) else { return };
        // a witness is a test presence (witness.md section 3): an allow-list, so a message kind not
        // named here is dropped; each kind is counted, and logged on its first drop
        if p.witness && !matches!(msg, ToServer::Pose { .. } | ToServer::Through { .. } | ToServer::View(_) | ToServer::Respawn) {
            let kind = to_server_kind(&msg);
            let n = p.witness_dropped.entry(kind).or_insert(0);
            *n += 1;
            if *n == 1 {
                audit(&p.name, p.account, &format!("{kind} dropped"));
            }
            return;
        }
        // a block that held something and was changed: who changed it, and where (props that
        // stood on it are dealt with once the player is no longer borrowed)
        let mut broke: Option<(String, Option<u64>, [i32; 3])> = None;
        // a fire block placed: the blocks round it are lit once the edit is made (`ignite_around`)
        let mut lit_by: Option<([i32; 3], Option<u64>)> = None;
        match msg {
            ToServer::Hello { .. } | ToServer::Watch { .. } => {}
            ToServer::UseBlock { id, cell } => {
                // a use takes the same rate budget as an edit
                let took = p.bucket.take(now);
                let (account, at) = (p.account, p.at);
                let done = if took { self.use_block(account, at, cell) } else { Err(Why::TooFast) };
                match done {
                    Err(why) => {
                        let sent = match self.players.get(&conn) {
                            Some(p) => Self::send_to(&p.tx, &ToClient::Refused { id: u32::from(id), why }),
                            None => true,
                        };
                        if !sent {
                            self.leave(conn);
                        }
                    }
                    Ok(applied) if !applied.is_empty() => self.broadcast_edits(applied),
                    Ok(_) => {}
                }
            }
            // a player uses a prop they aim at (protocol 17). It must be within reach of where the
            // player stands, as checked, and the player's own use rate must allow it; a refused Use
            // is dropped with no reply, as there is nothing for the client to fix. Reach is judged
            // first, so a far prop costs the player no token.
            ToServer::Use { prop } => {
                let spot = match self.entities.map.get(&prop) {
                    Some((_, Component::Prop(q))) => Some(q.at.map(|c| c as f32 / vox_core::entity::PROP_UNITS_PER_BLOCK as f32)),
                    _ => None,
                };
                let near = match (spot, p.at) {
                    (Some(s), Some(a)) => {
                        let eye = [a[0], a[1] + EYES, a[2]];
                        let d2: f32 = (0..3).map(|i| (s[i] - eye[i]).powi(2)).sum();
                        d2 <= REACH * REACH
                    }
                    _ => false,
                };
                if near && p.uses.take(now) {
                    self.script_index.use_prop(self.script_tick, prop, p.id);
                }
            }
            ToServer::Put { id, entity, expect, component } => {
                self.entity_edit(conn, id, Edit::Put { entity, expect, component });
            }
            ToServer::Remove { id, entity, expect } => {
                self.entity_edit(conn, id, Edit::Remove { entity, expect });
            }
            ToServer::Build { id, node } => self.entity_edit(conn, id, Edit::Build { node }),
            // an editor's script (protocol 17): rate limited and judged as an edit, then kept by `store_script`
            ToServer::PutScript { id, source } => self.entity_edit(conn, id, Edit::Script { source }),
            // a copy (protocol 18, docs/design/copy-paste.md): judged and read by `start_copy`
            ToServer::Copy { id, min, max } => self.start_copy(conn, id, min, max),
            // a paste (protocol 18, docs/design/copy-paste.md): the sender's clipboard, written by `start_paste`
            ToServer::Paste { id, at, turn, mirror, air } => self.start_paste(conn, id, at, turn, mirror, air, None),
            ToServer::Unbuild { id, build } => self.start_unbuild(conn, id, build),
            // a box fill (protocol 14): judged and queued by `start_fill`
            ToServer::Fill { id, min, max, block, mode } => self.start_fill(conn, id, min, max, block, mode),
            // ask to respawn (protocol 16, ADR 0008): on from Limbo once its wait has passed, or from
            // any other world to Limbo; rate limited like a doorway
            ToServer::Respawn => {
                if !p.bucket.take(now) {
                    return;
                }
                let (account, tx, joined) = (p.account, p.tx.clone(), p.joined_at);
                if is_limbo(&self.applied) {
                    let r = respawn_of(&self.applied);
                    if now - joined >= r.wait_s
                        && let Some(url) = r.url
                    {
                        self.send_on(conn, account, &tx, url, r.arrive, Motion::still(r.yaw), Frame::SAME);
                    }
                } else if self.cfg.limbo.is_some() {
                    self.to_limbo(conn, account, &tx);
                } else {
                    // no Limbo here: back to the spawn, and the moves check starts from there
                    p.moves.start(self.spawn, now);
                    p.at = Some(self.spawn);
                    let _ = Self::send_to(&tx, &ToClient::Correct { at: self.spawn });
                    // a respawn is a fresh start: no fall in progress, not dead, and full health (health.md d.3);
                    // the tick's `health_flush` sends the health
                    p.fall.reset();
                    p.dead = false;
                    p.breath = vox_core::health::Breath::full();
                    if let Some(h) = p.health.as_mut() {
                        h.heal(vox_core::health::MAX_HP);
                    }
                }
            }
            // where they are and how far they see: what comes into view is queued, nearest first;
            // a player who starts streaming only now is sent what's in view again
            ToServer::View(v) => {
                let (limits, bounds) = (self.limits(), self.cfg.bounds);
                let far_bounds = self.far_bounds();
                let Some(p) = self.players.get_mut(&conn) else { return };
                let changed = match p.interest.as_mut() {
                    Some(i) => i.set_view(v, limits, bounds),
                    None => {
                        p.interest = Some(Interest::new(v, limits, bounds));
                        true
                    }
                };
                // the far tiles follow the same view
                match p.far.as_mut() {
                    Some(f) => {
                        f.set_view(v, limits, far_bounds);
                    }
                    None => p.far = Some(FarInterest::new(v, limits, far_bounds)),
                }
                // the same view again: nothing new to queue
                if changed && let Some(i) = p.interest.as_mut() {
                    i.queue(self.world.chunk_keys());
                }
            }
            ToServer::Through { portal, side, motion } => {
                // a witness's crossing, and where it stood, at most one line a second (witness.md section 6);
                // logged before the rate check, so a crossing the bucket refuses is in the log too
                if p.witness {
                    let at = p.at.map_or_else(|| "no place yet".to_string(), at_text);
                    audit_paced(p, now, &format!("through {} from {at}", audit_text(&portal)));
                }
                if !p.bucket.take(now) {
                    return;
                }
                // how they say they move, held to what a player can do here
                let motion = motion.sane(self.cfg.block_size);
                if portal == "edge:down" {
                    return self.over_down(conn, motion);
                }
                if let Some(edge) = portal.strip_prefix("edge:") {
                    return self.over_edge(conn, edge, motion);
                }
                let at = p.at;
                let witness = p.witness;
                // a doorway within this world (no url) is not a trip; a world or pair doorway is
                // resolved by the directory, and `trip_door` finds only those that lead somewhere
                let Some((door, at)) = self.trip_door(&portal).zip(at) else { return };
                // they must be in the doorway (or as good as: a pose or two behind), unless this
                // world takes positions on trust
                let side = if side < 0 { -1.0 } else { 1.0 };
                if !self.cfg.trust_moves && !witness && !(door.within(at) && door.side_of(at).abs() <= THROUGH_SLACK) {
                    return;
                }
                self.go_through(conn, &door, at, side, motion);
            }
            ToServer::Climate(c) => {
                // no air here to change
                let Some(w) = &mut self.weather else { return };
                // a planet's tile takes its air from the planet's sky: a climate set here would not hold
                if w.forcing.is_some() {
                    return;
                }
                if !p.bucket.take(now) {
                    return;
                }
                let c = Climate { ground: w.climate.ground, ..c.sane() };
                eprintln!("{} changed the weather", p.name);
                w.climate = c;
                if let Ok(j) = serde_json::to_string(&c) {
                    let _ = self.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('climate', ?1)", [j]);
                }
                self.send_weather();
            }
            ToServer::Pose { at, blob } => {
                let b = self.cfg.bounds;
                // a witness goes anywhere (witness.md section 3): its moves are not checked, and it
                // reaches no objective; the bounds and the fall to Limbo are the same for it
                let witness = p.witness;
                // a fall 64 blocks under the floor goes to Limbo, once per fall, where this world has
                // one (a Limbo itself has no fall to take). Once they are back in bounds the next
                // fall counts again; until then the pose is corrected as any out-of-bounds one is.
                if at.iter().all(|v| v.is_finite())
                    && at[1] < (b.lo[1] - 64) as f32
                    && self.cfg.limbo.is_some()
                    && !is_limbo(&self.applied)
                    && !p.fell
                {
                    p.fell = true;
                    let (account, tx) = (p.account, p.tx.clone());
                    return self.to_limbo(conn, account, &tx);
                }
                // where they say they are must be somewhere they could have got to
                let inside = at.iter().all(|v| v.is_finite())
                    && (at[0] as i32) > b.lo[0] - 64
                    && (at[0] as i32) < b.hi[0] + 64
                    && (at[2] as i32) > b.lo[2] - 64
                    && (at[2] as i32) < b.hi[2] + 64
                    && (at[1] as i32) > b.lo[1] - 64
                    && (at[1] as i32) < b.hi[1] + 128;
                let checked = if !inside {
                    Err(p.moves.last().unwrap_or(self.spawn))
                } else if self.cfg.trust_moves || witness {
                    Ok(())
                } else {
                    // the world's falling, from the settings it runs on (the same numbers the client's
                    // body falls with), so a world that lets people fall faster is checked the same way
                    p.moves.set_falling(vox_core::moves::Falling::from_settings(&self.applied));
                    p.moves.check(at, now, self.cfg.block_size, self.spawn)
                };
                match checked {
                    Ok(()) => {
                        // the velocity from a baseline pose at least VELOCITY_MIN_DT old (`check_prepare` reads
                        // it); the baseline stays until then. A pose that jumps farther than the fastest plausible
                        // speed over PREPARE_SECS is a teleport (a correction, a doorway), not a velocity: the
                        // baseline moves to it and the velocity is zero.
                        let fastest = vox_core::in_blocks(vox_core::moves::Falling::from_settings(&self.applied).max_fall).max(FOOT_SPEED);
                        // a witness's teleport (witness.md section 6): a pose farther than a player could go over
                        // PREPARE_SECS from where it stood. Its moves are not checked, so this is only logged.
                        if let (true, Some(from)) = (witness, p.at) {
                            let jump = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                            if jump > fastest * PREPARE_SECS {
                                audit_paced(p, now, &format!("teleport from {} to {}", at_text(from), at_text(at)));
                            }
                        }
                        match p.last_pose {
                            Some((_, t)) if now - t < VELOCITY_MIN_DT => {}
                            Some((from, t)) => {
                                let dt = (now - t) as f32;
                                let jump = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                                p.velocity = if jump > fastest * PREPARE_SECS { [0.0; 3] } else { std::array::from_fn(|i| (at[i] - from[i]) / dt) };
                                p.last_pose = Some((at, now));
                            }
                            None => {
                                p.velocity = [0.0; 3];
                                p.last_pose = Some((at, now));
                            }
                        }
                        p.at = Some(at);
                        p.fell = false;
                        // a planet tile keeps the pose for its neighbours' ghosts (ghosts.rs, export_ghosts): a copy,
                        // since the blob moves into the broadcast below, and a count that says it changed
                        if self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
                            p.blob = blob.clone();
                            p.pose_n += 1;
                        }
                        // a fall onto a floor hurts (health.md section c): the drop from the highest point since the
                        // last floor, read from the server's blocks under the feet, never from the pose's own flags.
                        // Only a player with health keeps a fall (not a witness, not in a world with damage off). The
                        // moves check is not what this reads, so `--trust-moves` falls are counted too (section h).
                        let fell_by = if p.health.is_some() { p.fall.step(at[1], ground_under(&self.world, &self.rules, &mut self.flora, &self.cfg.palette, at), self.cfg.block_size) } else { 0 };
                        // a witness's pose goes to the others as a player's does; they draw it as a ghost (witness.md section 4)
                        let m = ToClient::Pose { player: p.id, blob };
                        self.broadcast(&m, Some(conn));
                        if !witness && !self.reached && self.objective.as_ref().is_some_and(|o| o.holds(at)) {
                            self.reach(None);
                        }
                        // after the pose is kept and shown: a fatal fall sends them to Limbo or the spawn (health.md d)
                        if fell_by > 0 {
                            self.hurt(conn, fell_by);
                        }
                    }
                    Err(back) => {
                        // not shown to anyone; they're told to go back
                        if now - p.corrected_at >= 0.5 {
                            p.corrected_at = now;
                            let tx = p.tx.clone();
                            let _ = Self::send_to(&tx, &ToClient::Correct { at: back });
                        }
                    }
                }
            }
            ToServer::Voice(packet) => {
                // only joined players get here (watchers are not in `players`); the shape and
                // the rate are checked before anything else is looked at
                if !p.voice.take(now) || !packet.valid() {
                    return;
                }
                let Some(at) = p.at else { return };
                let witness = p.witness;
                let sender = VoiceWho { id: p.id, at, account: p.account };
                let others: Vec<VoiceWho> = self
                    .players
                    .iter()
                    .filter(|(c, o)| **c != conn && !o.witness)
                    .map(|(_, o)| VoiceWho { id: o.id, at: o.at.unwrap_or([f32::NAN; 3]), account: o.account })
                    .collect();
                let audience: HashSet<u32> = voice_audience(&sender, &others, self.cfg.voice_radius, &self.party_of, packet.channel).into_iter().collect();
                // a nearby packet also reaches the neighbours whose edge the speaker is near (E3); a party
                // packet is this world's only, and a witness's is never heard across an edge
                if !witness && packet.channel == wire::VOICE_NEARBY {
                    self.export_voice(sender.id, at, &packet);
                }
                if audience.is_empty() {
                    return;
                }
                // relayed as they are: never kept, never logged. Encoded once; each recipient
                // gets a cheap clone of the same frame.
                let frame = Message::Binary(wire::encode(&ToClient::Voice { player: sender.id, packet }).into());
                for (c, o) in &self.players {
                    // a full queue drops the packet; speech is never worth waiting for
                    if *c != conn && !o.witness && audience.contains(&o.id) {
                        let _ = o.tx.try_send(frame.clone());
                    }
                }
            }
            ToServer::Edit { id, cell, block } => {
                // a world that refuses building answers before anything else is judged, and the
                // player's edit budget is not spent (see `building_allowed`)
                let checked = if !building_allowed(&self.applied) {
                    Err(Why::Outside)
                } else if !p.bucket.take(now) {
                    Err(Why::TooFast)
                } else {
                    Ok(())
                };
                // the player's fields, copied out: the checks and the edit below borrow all of `self`
                let (tx, account, at) = (p.tx.clone(), p.account, p.at);
                let by = Editor { name: p.name.clone(), account, player: p.id, request: id };
                let checked = checked.and_then(|_| {
                    // the world's own checks first (bounds, palette), then hand placing, reach, plots
                    let claimed = self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)));
                    // flowing water and sources are for editors; a builder may place `water_8` only
                    // (docs/design/water.md, section 6). A guest is an editor only on an editors-all world.
                    let editor = match account {
                        Some(a) => self.role_of(a) == Some(Role::Editor),
                        None => self.cfg.editors_all,
                    };
                    let hand_ok = editor || self.rules.hand_water(block);
                    self.block_known(cell, block).and_then(|_| {
                        if !hand_ok {
                            Err(Why::NoSuchBlock)
                        } else if !within_reach(at, cell) {
                            Err(Why::TooFar)
                        } else if claimed {
                            Err(Why::Claimed)
                        } else {
                            self.block_clear(cell, block)
                        }
                    })
                });
                match checked.and_then(|_| self.apply_block_edit(cell, block, by)) {
                    Err(why) => {
                        if !Self::send_to(&tx, &ToClient::Refused { id, why }) {
                            self.leave(conn);
                        }
                    }
                    Ok(fx) => {
                        if let Some(a) = account {
                            self.net.count(a, fx.old, block);
                        }
                        broke = fx.broke;
                        lit_by = fx.lit_by;
                    }
                }
            }
        }
        if let Some((by, account, cell)) = broke {
            self.drop_unsupported(&by, account, vec![cell]);
        }
        if let Some((cell, account)) = lit_by {
            self.ignite_around(cell, account);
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
    /// The block names by id: the packs' merged palette when packs are active (its holes are empty),
    /// else the palette.
    fn block_names(&self) -> &[String] {
        self.packs.as_ref().map_or(self.cfg.palette.as_slice(), |p| p.merged.names.as_slice())
    }

    /// Whether a trip through this portal can go anywhere: its travel answer has a url, as a
    /// `Through` reads it.
    fn portal_leads(&self, p: &Portal) -> bool {
        self.travel_of(p).is_some_and(|(url, _)| url.is_some())
    }

    /// The ids of the witnesses in this world (witness.md section 3).
    fn witnesses(&self) -> HashSet<u32> {
        self.players.values().filter(|p| p.witness).map(|p| p.id).collect()
    }

    /// The view a call of a trigger owned by `auth` reads, with the players it is given.
    fn script_view<'a>(&'a self, auth: &'a vox_core::trigger::Authority, players: &'a [(script_host::PlayerInfo, Option<[f32; 3]>)], boxed: Option<([i32; 3], [i32; 3])>) -> ScriptView<'a> {
        ScriptView { world: &self.world, state: self, players, entities: &self.entities, auth, tick: self.script_tick, time: self.script_time(), boxed, anchor: None }
    }

    /// The players as scripts see them, by id, each with its checked position (None until one is
    /// known).
    fn script_players(&self) -> Vec<(script_host::PlayerInfo, Option<[f32; 3]>)> {
        // a player with no known position yet is left out: a script would read it at the origin,
        // and the box scan counts it outside anyway
        // a witness is in this list only under `witness_triggers`, so that its box events and the
        // player they name can be found; the lists a script reads leave witnesses out (`players_inside`)
        let mut out: Vec<_> = self
            .players
            .values()
            .filter(|p| self.cfg.witness_triggers || !p.witness)
            .filter_map(|p| {
                let at = p.at?;
                // a witness is named `witness` to scripts too: under `witness_triggers` a script
                // can read its box events, but never the real name (witness.md section 4)
                let name = if p.witness { WITNESS_NAME.to_string() } else { p.name.clone() };
                Some((script_host::PlayerInfo { id: p.id, name, at: at.map(f64::from) }, Some(at)))
            })
            .collect();
        out.sort_by_key(|(p, _)| p.id);
        out
    }

    /// The time of day the world's `time` setting gives (15 when it has none), as the sun reads it.
    pub(crate) fn script_time(&self) -> f64 {
        settings_of(&self.entities).get("time").and_then(|v| v.as_f64()).unwrap_or(15.0)
    }

    /// Keeps the index in step with trigger `id` as the entities hold it now: added, replaced or
    /// removed. A trigger whose script changed loses its instance. Calls waiting for the trigger's
    /// old version are dropped with it.
    fn script_sync(&mut self, id: EntityId) {
        // a prop's pack bindings go first: they change even when the prop is no trigger
        self.pack_sync_prop(id);
        let new = match self.entities.map.get(&id) {
            Some((_, Component::Trigger(t))) => Some(t.clone()),
            _ => None,
        };
        let old = self.script_mirror.get(&id).cloned();
        if old == new {
            return;
        }
        if old.as_ref().map(|t| t.script) != new.as_ref().map(|t| t.script) {
            self.script_insts.remove(&id);
        }
        // a queued enter or leave survives an edit that leaves an enabled box (the index keeps them
        // too, since the players were already told); everything else queued for it was for what it was
        let boxed = |t: &vox_core::trigger::Trigger| t.enabled && matches!(t.watch, vox_core::trigger::Watch::Box { .. });
        let keeps = matches!((&old, &new), (Some(o), Some(n)) if boxed(o) && boxed(n));
        self.script_carry.retain(|e| e.trigger != id || (keeps && matches!(e.fire, crate::triggers::Fire::Enter | crate::triggers::Fire::Leave)));
        self.script_after.retain(|a| a.trigger != id);
        self.script_index.set_trigger(self.script_tick, id, new.as_ref());
        // an editor's Put that enables a switched-off trigger starts its failure window again, and a
        // removed trigger has none (scripting.md, Failure and switch-off)
        let reenabled = matches!((&old, &new), (Some(o), Some(n)) if !o.enabled && n.enabled);
        if reenabled || new.is_none() {
            self.script_index.forget_failures(id);
        }
        match new {
            Some(t) => {
                self.script_mirror.insert(id, t);
            }
            None => {
                // a removed trigger's failures go with it; a replaced one keeps its count
                self.script_failures.remove(&id);
                self.script_slow.remove(&id);
                self.script_mirror.remove(&id);
            }
        }
    }

    /// Brings every trigger into step with the entities: at open, and after a restore or a bulk
    /// change (`refresh_from_entities`). An instance whose script the world no longer holds is
    /// dropped, so it is never called again.
    fn script_sync_all(&mut self) {
        self.pack_load_check();
        let mut ids: std::collections::BTreeSet<EntityId> = self.script_mirror.keys().copied().collect();
        // props too: a pack trigger is bound to the props that match it, and one that is gone
        // loses its bindings (the bound props are listed as well)
        ids.extend(
            self.entities
                .map
                .iter()
                .filter(|(_, (_, c))| matches!(c, Component::Trigger(_) | Component::Prop(_)))
                .map(|(id, _)| *id),
        );
        ids.extend(self.packs.as_ref().map_or_else(Vec::new, |a| a.runtime.bindings.props()));
        for id in ids {
            self.script_sync(id);
        }
        let scripts = &self.scripts;
        self.script_insts.retain(|_, v| scripts.script(&v.0).is_some());
    }

    /// Checks a trigger's Put beyond its own values (scripting.md, Where it lives): its script is
    /// one the world holds, and the caps on triggers per zone, per world and on timers hold. `own`
    /// is the entity being replaced, which is not counted against itself.
    fn check_trigger(&self, own: Option<EntityId>, old: Option<&Component>, component: &Component, t: &vox_core::trigger::Trigger) -> Result<(), EntityWhy> {
        // a pause (the same trigger with `enabled` turned off, and nothing else) names the script it
        // already has, so the script is not checked again
        let pause = matches!(old, Some(Component::Trigger(o)) if o.enabled && !t.enabled && vox_core::trigger::Trigger { enabled: false, ..o.clone() } == *t);
        if !pause && self.scripts.script(&t.script).is_none() {
            return Err(EntityWhy::NoSuchScript);
        }
        let others: Vec<(&vox_core::trigger::Trigger, vox_format::ZoneKey)> = self
            .entities
            .map
            .iter()
            .filter(|(id, _)| Some(**id) != own)
            .filter_map(|(_, (_, c))| match c {
                Component::Trigger(o) => Some((o, entities::zone_key(c))),
                _ => None,
            })
            .collect();
        if others.len() >= MAX_TRIGGERS_PER_WORLD {
            return Err(EntityWhy::TooMany);
        }
        let zone = entities::zone_key(component);
        if others.iter().filter(|(_, z)| *z == zone).count() >= MAX_TRIGGERS_PER_ZONE {
            return Err(EntityWhy::TooMany);
        }
        let timers = |o: &vox_core::trigger::Trigger| matches!(o.watch, vox_core::trigger::Watch::Timer { .. });
        if timers(t) && others.iter().filter(|(o, _)| timers(o)).count() >= MAX_TIMERS_PER_WORLD {
            return Err(EntityWhy::TooMany);
        }
        Ok(())
    }

    /// Saves trigger `key`'s state: `data` when given (else the stored one) and `error` as its last
    /// error when given (else the stored one). Nothing is written when nothing changed, so a trigger
    /// that fails every tick does not dirty the store every tick.
    fn script_save(&mut self, key: &str, data: Option<&str>, error: Option<&str>) {
        let (old_data, old_error, off) = match self.scripts.state(key) {
            Some(s) => (Some(s.data.clone()), s.last_error.clone(), s.off.clone()),
            None => (None, None, None),
        };
        let data = data.map(str::to_owned).or(old_data).unwrap_or_else(|| "{}".to_owned());
        let error = error.map(str::to_owned).or(old_error);
        if self.scripts.state(key).is_some_and(|s| s.data == data && s.last_error == error) {
            return;
        }
        // counted, not logged per call: a full store would otherwise log on every tick (see script_step)
        if self.scripts.set_state(key, &data, error.as_deref(), off.as_deref()).is_err() {
            self.script_unsaved = self.script_unsaved.saturating_add(1);
        }
    }

    /// Makes trigger `id`'s instance from its script, and keeps it. The load runs under the tick's
    /// deadline like a call does.
    fn script_load(&mut self, id: EntityId, t: &vox_core::trigger::Trigger, deadline: Deadline) -> Result<(), crate::scripting::Failure> {
        let source = self.scripts.script(&t.script).ok_or_else(|| script_failure("no such script"))?;
        let hash: String = t.script.iter().map(|b| format!("{b:02x}")).collect();
        let (inst, _) = crate::scripting::Instance::load(&self.script_vm, &hash, source, crate::scripting::CALL_POINTS, deadline)?;
        self.script_insts.insert(id, (t.script, inst));
        Ok(())
    }

    /// The event a call is made for, or None when it can't be made (a player who is gone and no
    /// longer remembered). A player who has left is named from the last tick that saw them.
    fn script_event(&self, ev: &crate::triggers::Event, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) -> Option<script_host::Event> {
        // a signal names the channel its trigger watches, and the state it was sent with
        if let crate::triggers::Fire::Signal { state } = ev.fire {
            let channel = match self.script_mirror.get(&ev.trigger).map(|t| &t.watch) {
                Some(vox_core::trigger::Watch::Channel { channel }) => Some(*channel),
                _ => None,
            };
            return Some(script_host::Event { kind: script_host::Kind::Signal, tick: self.script_tick, player: None, prop: None, state: u8::try_from(state).ok(), channel, arg: None });
        }
        let who = |id: u32| {
            players
                .iter()
                .find(|(p, _)| p.id == id)
                .map(|(p, _)| p.clone())
                .or_else(|| self.script_seen.get(&id).cloned())
        };
        // a use names the prop it was raised for: the trigger's own watch (its prop)
        let prop = match (&ev.fire, self.script_mirror.get(&ev.trigger).map(|t| &t.watch)) {
            (crate::triggers::Fire::Use | crate::triggers::Fire::State { .. }, Some(vox_core::trigger::Watch::Prop { prop })) => Some(prop.0),
            // a pack's binding names the prop it is bound to
            (crate::triggers::Fire::Use | crate::triggers::Fire::State { .. }, None) => self.packs.as_ref().and_then(|a| a.runtime.bindings.pair(ev.trigger)).map(|(_, p)| p.0),
            _ => None,
        };
        let (kind, player) = match ev.fire {
            crate::triggers::Fire::Enter => (script_host::Kind::Enter, Some(who(ev.player?)?)),
            crate::triggers::Fire::Leave => (script_host::Kind::Leave, Some(who(ev.player?)?)),
            crate::triggers::Fire::Tick => (script_host::Kind::Tick, None),
            crate::triggers::Fire::Use => (script_host::Kind::Use, Some(who(ev.player?)?)),
            // a prop's state change names the state it changed to
            crate::triggers::Fire::State { to, .. } => {
                return Some(script_host::Event { kind: script_host::Kind::State, tick: self.script_tick, player: None, prop, state: Some(to), channel: None, arg: None });
            }
            // a signal was answered above
            crate::triggers::Fire::Signal { .. } => return None,
        };
        Some(script_host::Event { kind, tick: self.script_tick, player, prop, state: None, channel: None, arg: None })
    }

    /// Calls the trigger of `ev` (scripting.md, The call). Returns None when nothing ran (the
    /// trigger is off, or the event is one nothing raises yet), Some(true) when the tick's deadline
    /// refused the call so it must be put back, and Some(false) when a script ran (even if it
    /// failed). A refused call is not counted, since the deadline only defers it, unless it began
    /// with the whole tick to itself (`whole`).
    fn script_call(&mut self, ev: &crate::triggers::Event, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        // an event nothing calls yet (a use, a prop's state change) has no call: None
        let event = self.script_event(ev, players)?;
        let call = Call { trigger: ev.trigger, seq: ev.seq, depth: ev.depth, func: None, event };
        self.script_call_with(call, players, deadline, whole)
    }

    /// Calls `call`'s function of its trigger's instance (scripting.md, The call). The return is as
    /// `script_call`'s: None when nothing ran, Some(true) when the deadline put the call back, and
    /// Some(false) when a script ran (even if it failed).
    fn script_call_with(&mut self, call: Call, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        let id = call.trigger;
        if packs::is_binding(id) {
            return self.pack_call(call, players, deadline, whole);
        }
        let t = self.script_mirror.get(&id).filter(|t| t.enabled).cloned()?;
        // an Account trigger runs only while its owner is still an editor (scripting.md, Authority).
        // One that may not run yet is skipped, not failed: nothing ran, so its event is dropped
        if t.owner.is_some_and(|owner| !self.owners.runs(owner, Instant::now())) {
            return None;
        }
        let key = format!("e{}", id.0);
        if self.scripts.script(&t.script).is_none() {
            // a restore can drop a script a trigger still names: the trigger can never run again, so
            // it is switched off at once (scripting.md, Failure and switch-off), and its instance goes
            self.script_insts.remove(&id);
            self.script_count(id, &key, "no such script");
            self.script_switch_off(id, "its script is missing".to_owned());
            return Some(false);
        }
        if !self.script_insts.get(&id).is_some_and(|(hash, _)| *hash == t.script) {
            self.script_insts.remove(&id);
            if let Err(f) = self.script_load(id, &t, deadline) {
                // a script that does not load (a compile error, or an error in its top level) is
                // switched off at once: it would fail the same way on every call
                if let crate::scripting::FailureKind::Error(msg) = &f.kind {
                    let msg = msg.clone();
                    self.script_count(id, &key, &msg);
                    self.script_switch_off(id, switch_reason("would not compile", Some(&msg)));
                    return Some(false);
                }
                // a load is the first use of a script: if it ran out of the tick it is put back
                // like a call, unless it began the tick (then it is a failure)
                return Some(self.script_failed(id, &key, f, whole));
            }
        }
        let stored = self.scripts.state(&key).map_or_else(|| "{}".to_owned(), |s| s.data.clone());
        // whose rights judge the actions: the trigger's owner's, or the World's when nobody has changed it
        let auth = t.owner.map_or(vox_core::trigger::Authority::World, vox_core::trigger::Authority::Account);
        let view = self.script_view(&auth, players, box_of(&t));
        let input = script_host::Input {
            func: call.func.as_deref().unwrap_or(&t.func),
            name: &t.name,
            key: &key,
            params: &t.params,
            state: &stored,
            event: &call.event,
            sim_seed: self.sim_seed,
            sequence: call.seq,
            auth: &auth,
            queued: script_host::Queued {
                trigger: self.script_after.iter().filter(|a| a.trigger == id).count(),
                world: self.script_after.len(),
            },
        };
        let (_, inst) = self.script_insts.get(&id)?;
        match script_host::call(inst, &self.script_vm, &view, &input, crate::scripting::CALL_POINTS, deadline) {
            Ok((done, _)) => {
                // the call judged and spent its batch; the world's own checks are made again here, on
                // the world as it is now, so a refusal applies nothing and fails the call (scripting.md, Apply).
                // The rate the judge spent is not given back on a refusal: that is the conservative side.
                if let Err(msg) = self.script_check_apply(&done.actions) {
                    return Some(self.script_failed(id, &key, script_failure(&msg), whole));
                }
                if done.state != stored {
                    self.script_save(&key, Some(&done.state), None);
                }
                let inside: Vec<u32> = box_of(&t).map_or_else(Vec::new, |(min, max)| {
                    players.iter().filter(|(_, at)| at.is_some_and(|at| cell_in_box(at, min, max))).map(|(p, _)| p.id).collect()
                });
                self.script_apply(id, &t.name, call.depth, &auth, &done.actions, &inside);
                self.script_queue_after(id, &key, call.depth, done.after);
                Some(false)
            }
            Err(f) => Some(self.script_failed(id, &key, f, whole)),
        }
    }

    /// Queues the `vox.after` calls a call asked for, each due after its delay in ticks (scripting.md,
    /// The tick). Such a call is one event deeper than the call that asked. A call already at the
    /// deepest depth may not ask: its requests are dropped and count as a failure of the trigger.
    fn script_queue_after(&mut self, id: EntityId, key: &str, depth: u8, asked: Vec<script_host::After>) {
        if asked.is_empty() {
            return;
        }
        if depth >= crate::triggers::MAX_DEPTH {
            self.script_count(id, key, "an event chain went too deep");
            self.script_window(id, "an event chain went too deep");
            return;
        }
        for a in asked {
            // 0.1 s is one tick (`TICKS_PER_SECOND`); a request is at least one tick away
            let ticks = (a.seconds * crate::triggers::TICKS_PER_SECOND as f64).ceil().max(1.0) as u64;
            let seq = self.script_after_next;
            self.script_after_next += 1;
            self.script_after.push(ScriptAfter { trigger: id, due: self.script_tick + ticks, seq, depth: depth + 1, func: a.func, arg: a.arg });
        }
    }

    /// The index in `script_after` of the due call that is called first: the earliest due, then the
    /// lowest sequence number.
    fn script_after_due(&self, now: u64) -> Option<usize> {
        self.script_after.iter().enumerate().filter(|(_, a)| a.due <= now).min_by_key(|(_, a)| (a.due, a.seq)).map(|(i, _)| i)
    }

    /// Records a failed call (scripting.md, Failure and switch-off): counted per trigger, its
    /// message kept as the trigger's last error, and checked against the failure window and the
    /// memory rule. Returns true when the call is put back (the deadline refused it, and it did not
    /// begin the tick).
    fn script_failed(&mut self, id: EntityId, key: &str, f: crate::scripting::Failure, whole: bool) -> bool {
        if matches!(f.kind, crate::scripting::FailureKind::Deadline) && !whole {
            return true;
        }
        let msg = f.to_string();
        self.script_count(id, key, &msg);
        // a memory failure switches off the instance it blames, which may not be the one that ran
        // (scripting.md, Memory); the running call still counts toward its own window
        if let crate::scripting::FailureKind::Memory { blamed } = f.kind {
            let target = if packs::is_pack_trigger(id) {
                self.pack_instance_trigger(id, blamed)
            } else {
                self.script_instance_trigger(blamed)
            }
            .unwrap_or(id);
            self.script_switch_off(target, "out of memory".to_owned());
        }
        self.script_window(id, &msg);
        false
    }

    /// Counts one failure of trigger `id` and keeps `msg` as its last error. Counted and logged a
    /// minute (script_step), so a failing script cannot flood the log.
    fn script_count(&mut self, id: EntityId, key: &str, msg: &str) {
        let id = self.owner(id);
        let n = self.script_failures.entry(id).or_insert(0);
        *n = n.saturating_add(1);
        self.script_failed_calls = self.script_failed_calls.saturating_add(1);
        self.script_save(key, None, Some(msg));
    }

    /// Adds a failure of trigger `id` to its window (`triggers::Index::record_failure`). The fifth in
    /// the window switches it off with its last error as the reason.
    fn script_window(&mut self, id: EntityId, msg: &str) {
        let id = self.owner(id);
        if self.script_index.record_failure(self.script_tick, id) {
            self.script_switch_off(id, switch_reason("too many errors", Some(msg)));
        }
    }

    /// The trigger whose instance has VM id `blamed` (a memory failure's blame), if it still has one.
    fn script_instance_trigger(&self, blamed: u64) -> Option<EntityId> {
        self.script_insts.iter().find(|(_, (_, inst))| inst.id() == blamed).map(|(id, _)| *id)
    }

    /// The pack trigger of the same pack as pack trigger `id` whose instance has VM id `blamed`.
    /// Each pack has its own VM, so another pack's instance can carry the same id; only this
    /// pack's are searched (scripting.md, Memory).
    fn pack_instance_trigger(&self, id: EntityId, blamed: u64) -> Option<EntityId> {
        let a = self.packs.as_ref()?;
        let pack = a.runtime.triggers.iter().find(|p| p.id == id)?.pack();
        let mine = |t: &EntityId| a.runtime.triggers.iter().any(|p| p.id == *t && p.pack() == pack);
        a.runtime.insts.iter().find(|(t, inst)| inst.id() == blamed && mine(t)).map(|(t, _)| *t)
    }

    /// Switches trigger `id` off with `reason` (scripting.md, Failure and switch-off). It is put
    /// with `enabled: false` and `off` set, as the player "script", so it is stored, versioned,
    /// snapshotted and broadcast like any change. Its instance goes, and its index entry (`script_sync`).
    /// Its owner's players are told, and one line is logged. A trigger that is not enabled (or not a
    /// trigger) is left alone.
    fn script_switch_off(&mut self, id: EntityId, reason: String) {
        let id = self.owner(id);
        // a switched-off trigger starts with no strikes (`script_too_slow`)
        self.script_slow.remove(&id);
        if packs::is_pack_trigger(id) {
            self.pack_switch_off(id, reason);
            return;
        }
        let (was, owner, name, script) = match self.entities.map.get(&id) {
            Some((_, Component::Trigger(t))) if t.enabled => (t.clone(), t.owner, t.name.clone(), t.script),
            _ => return,
        };
        // the reason is cut to MAX_OFF by `switch_reason`; this keeps the Put valid whatever it was given
        let reason: String = reason.chars().take(vox_core::trigger::MAX_OFF).collect();
        let old = Component::Trigger(was.clone());
        let component = Component::Trigger(vox_core::trigger::Trigger { enabled: false, off: Some(reason.clone()), ..was });
        let seq = self.seq + 1;
        let Some(entity) = self.entities.put(seq, now_unix(), "script".to_owned(), None, Some(id), component.clone()) else { return };
        self.seq = seq;
        self.script_sync(entity);
        self.script_insts.remove(&entity);
        self.snap_changed.extend([entities::zone_key(&old), entities::zone_key(&component)]);
        self.broadcast_entities(vec![EntityChange { seq, entity, component: Some(component) }]);
        if let Some(owner) = owner {
            let text = format!("Trigger '{name}' was switched off: {reason}");
            for p in self.players.values().filter(|p| p.account == Some(owner)) {
                let _ = Self::send_to(&p.tx, &ToClient::Notice { text: text.clone() });
            }
        }
        let hash: String = script.iter().map(|b| format!("{b:02x}")).collect();
        eprintln!("{}: trigger '{name}' (script {hash}) was switched off: {reason}", self.cfg.name);
    }

    /// The directory's answer on whether `account`, an owner of Account triggers, is still an
    /// editor (`Event::Owner`). No answer changes nothing. A no switches their enabled triggers off
    /// (scripting.md, Authority); a yes is what lets their triggers run.
    fn owner_answer(&mut self, account: u64, editor: Option<bool>) {
        self.owner_answer_at(account, editor, Instant::now());
    }

    /// `owner_answer` with the clock given, so a test can run ten minutes at once.
    fn owner_answer_at(&mut self, account: u64, editor: Option<bool>, now: Instant) {
        let Some(editor) = editor else { return };
        if !self.owners.answer(account, editor, now) || editor {
            return;
        }
        let off: Vec<EntityId> = self.script_mirror.iter().filter(|(_, t)| t.enabled && t.owner == Some(account)).map(|(id, _)| *id).collect();
        for id in off {
            self.script_switch_off(id, "owner is no longer an editor".to_owned());
        }
    }

    /// One owner recheck step (B11b), once per `Event::Tick`. When a minute is up, the owners of the
    /// enabled Account triggers go to the owner task, which asks the directory off this thread (a
    /// full queue drops the batch, and the next minute asks again). An owner with no answer for ten
    /// minutes is logged once as paused. `now` is passed in so a test can run the clock on.
    pub(super) fn owner_step(&mut self, now: Instant) {
        if let Some(asks) = self.owner_asks.as_ref() {
            let owners = self.script_mirror.values().filter(|t| t.enabled).filter_map(|t| t.owner);
            if let Some(batch) = self.owners.due(now, owners) {
                let _ = asks.try_send(batch);
            }
        }
        for account in self.owners.newly_paused(now) {
            eprintln!("{}: no answer on whether account {account} is an editor for ten minutes; its triggers wait until one comes", self.cfg.name);
        }
    }

    /// One script step, once per `Event::Tick` (scripting.md, How events are found). The players'
    /// positions are scanned for boxes, then the events are called in order within the tick's 2 ms.
    /// While no trigger is enabled nothing runs, the script tick stands still, and the players are
    /// not even read.
    pub(super) fn script_step(&mut self) {
        if self.script_mirror.values().any(|t| t.enabled) || self.packs.as_ref().is_some_and(|a| !a.runtime.bindings.is_empty()) {
            let players = self.script_players();
            self.script_run(&players);
            self.script_remember(&players);
        }
        if self.script_log_at.elapsed() >= SCRIPT_LOG_EVERY {
            self.script_log_at = Instant::now();
            let dropped = self.script_index.take_dropped();
            if dropped > 0 {
                eprintln!("{dropped} script event(s) refused by a cap in the last minute");
            }
            let failed = std::mem::take(&mut self.script_failed_calls);
            if failed > 0 {
                eprintln!("{failed} script call(s) failed in the last minute (each is kept as its trigger's last error)");
            }
            let unsaved = std::mem::take(&mut self.script_unsaved);
            if unsaved > 0 {
                eprintln!("{unsaved} trigger state(s) not saved in the last minute: the state store refused them");
            }
            let refused = std::mem::take(&mut self.pack_binds_refused);
            if refused > 0 {
                eprintln!("{refused} pack trigger binding(s) refused in the last minute: a prop is not bound to its trigger (the cap is reached)");
            }
        }
    }

    /// The id of the block called `name` in this world (`air` is 0), from the map built at open.
    fn block_of(&self, name: &str) -> Option<u16> {
        if name == "air" {
            return Some(0);
        }
        self.block_ids.get(name).copied()
    }

    /// Checks a call's block and prop changes against the world as it is now, before any is applied
    /// (scripting.md, Apply): the palette and bounds (`block_known`), a solid block where a prop
    /// stands (`block_clear`), a prop that exists, a state in range. The batch's earlier block changes
    /// are followed, so a cell is checked as the apply will find it; a cell that already holds its
    /// block is not refused. Moves, doorways and objectives are left to their own bead (B10b5), so
    /// they pass here.
    fn script_check_apply(&self, actions: &[vox_core::trigger::Action]) -> Result<(), String> {
        use vox_core::trigger::Action;
        // the cells the batch has changed so far, as the apply will find them
        let mut now: HashMap<[i32; 3], u16> = HashMap::new();
        for a in actions {
            match a {
                Action::SetBlock { cell, name } => self.check_block_change(*cell, name, &mut now)?,
                Action::Fill { min, max, name } => {
                    for (cell, set) in script_fill_cells(*min, *max)? {
                        if set {
                            self.check_block_change(cell, name, &mut now)?;
                        }
                    }
                }
                Action::SetPropState { prop, state } => {
                    if !matches!(self.entities.map.get(prop), Some((_, Component::Prop(_)))) {
                        return Err(format!("prop {} is not in the world", prop.0));
                    }
                    prop_code(*state).ok_or_else(|| format!("prop state {state} is out of range"))?;
                }
                Action::ChannelSend { state, .. } => {
                    prop_code(*state).ok_or_else(|| format!("channel state {state} is out of range"))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// One block change a script asks for, checked as `script_check_apply` says. `now` holds the
    /// batch's earlier changes; a cell that already holds the block (after them) is no change.
    fn check_block_change(&self, cell: [i32; 3], name: &str, now: &mut HashMap<[i32; 3], u16>) -> Result<(), String> {
        let block = self.block_of(name).ok_or_else(|| format!("{name} is not a block of this world"))?;
        let held = match now.get(&cell) {
            Some(b) => Some(*b),
            None if self.world.bounds.contains(cell) => Some(self.world.get(cell)),
            None => None,
        };
        if held == Some(block) {
            return Ok(());
        }
        self.block_known(cell, block).map_err(|why| format!("the block at {cell:?} is refused: {why:?}"))?;
        self.block_clear(cell, block).map_err(|why| format!("the block at {cell:?} is refused: {why:?}"))?;
        now.insert(cell, block);
        Ok(())
    }

    /// Applies a judged, spent and checked batch in its order (scripting.md, Apply; B10b4). Blocks go
    /// through `apply_block_edit` as the trigger's script (`script:<name>`, the owner's account, and
    /// never `net.count`, which is the player's Authority accounting). Prop states and channel sends
    /// go through the same path a prop's change takes and raise their events one deeper than the
    /// call. Notices go to their players. Moves and doorways are `script_move` and `script_through`,
    /// objectives are `reach`, as a player's own are.
    fn script_apply(&mut self, id: EntityId, trigger: &str, depth: u8, auth: &vox_core::trigger::Authority, actions: &[vox_core::trigger::Action], inside: &[u32]) {
        use vox_core::trigger::{Action, Authority};
        let account = match auth {
            Authority::Account(a) => Some(*a),
            Authority::World | Authority::Pack { .. } => None,
        };
        let by = format!("script:{trigger}");
        let cause = crate::triggers::Cause::Call { raiser: id, depth };
        for a in actions {
            match a {
                Action::SetBlock { cell, name } => self.script_set_block(*cell, name, &by, account),
                Action::Fill { min, max, name } => {
                    // checked by `script_check_apply`, so the box is valid
                    if let Ok(cells) = script_fill_cells(*min, *max) {
                        for (cell, set) in cells {
                            if set {
                                self.script_set_block(cell, name, &by, account);
                            }
                        }
                    }
                }
                Action::SetPropState { prop, state } => {
                    if let Some(code) = prop_code(*state) {
                        self.script_set_prop(*prop, code, &by, account, cause);
                    }
                }
                Action::ChannelSend { channel, state } => {
                    if let Some(code) = prop_code(*state) {
                        self.script_channel(*channel, code, *state, &by, account, cause);
                    }
                }
                Action::Notice { text, player } => {
                    // control characters are stripped, as the judge reads the text
                    let text: String = text.chars().filter(|c| !c.is_control()).collect();
                    // with no player, the crowd inside the box (`inside`, empty for a trigger with no box)
                    let to: &[u32] = match player {
                        Some(p) => std::slice::from_ref(p),
                        None => inside,
                    };
                    for &p in to {
                        if let Some(tx) = self.players.values().find(|q| q.id == p).map(|q| q.tx.clone()) {
                            let _ = Self::send_to(&tx, &ToClient::Notice { text: text.clone() });
                        }
                    }
                }
                Action::Move { player, at } => self.script_move(*player, *at),
                Action::Through { player, portal } => self.script_through(*player, portal),
                // once until reset: a second complete is no change (and no second report)
                Action::ObjectiveComplete { name } => {
                    if !self.reached {
                        // control characters are stripped, as a notice's are: the name goes to everyone here
                        // a name of nothing but control characters is no name: the entity's is used
                        let name: Option<String> = name.as_ref().map(|n| n.chars().filter(|c| !c.is_control()).collect::<String>()).filter(|n| !n.is_empty());
                        self.reach(name.as_deref());
                    }
                }
                Action::ObjectiveReset => self.reached = false,
                // `hurt` and `heal` do nothing in a world with damage off, or for a witness (health.md e).
                // A player who left since the judge is skipped.
                Action::Damage { player, half_hearts } => {
                    if let Some(conn) = self.players.iter().find(|(_, q)| q.id == *player).map(|(c, _)| *c) {
                        self.hurt(conn, *half_hearts);
                    }
                }
                Action::Heal { player, half_hearts } => {
                    if let Some(conn) = self.players.iter().find(|(_, q)| q.id == *player).map(|(c, _)| *c) {
                        self.heal(conn, *half_hearts);
                    }
                }
            }
        }
    }

    /// A script's move (`vox.players.move`): the player is put at `at` as `Respawn` puts them at the
    /// spawn in a world with no Limbo, and their moves check starts from there. A player who left
    /// since the judge is skipped.
    fn script_move(&mut self, player: u32, at: [f32; 3]) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.values_mut().find(|q| q.id == player) else { return };
        p.moves.start(at, now);
        p.at = Some(at);
        let _ = Self::send_to(&p.tx, &ToClient::Correct { at });
        // a teleport is not a fall (health.md d)
        p.fall.reset();
        p.dead = false;
    }

    /// A script's trip (`vox.players.send_through`): the player goes through the named doorway from
    /// where they stand, on the side they are on, as a walk through it does. A player with no
    /// position yet, a name that is no trip, or a player not in the doorway is skipped. The doorway
    /// check holds even when positions are taken on trust: the arrival point is carried from where
    /// the player stands, so a player far off would arrive far off.
    fn script_through(&mut self, player: u32, portal: &str) {
        let Some((conn, at, velocity)) = self.players.iter().find(|(_, q)| q.id == player).map(|(c, q)| (*c, q.at, q.velocity)) else { return };
        let Some(at) = at else { return };
        let Some(door) = self.trip_door(portal) else { return };
        if !(door.within(at) && door.side_of(at).abs() <= THROUGH_SLACK) {
            return;
        }
        let side = if door.side_of(at) < 0.0 { -1.0 } else { 1.0 };
        // the server keeps no facing for a player, so yaw is 0; their speed carries over, held to
        // what a player can do, as a walk's motion is
        let motion = Motion { velocity, yaw: 0.0 }.sane(self.cfg.block_size);
        self.go_through(conn, &door, at, side, motion);
    }

    /// One block a script changes. A cell that already holds the block is left alone. The change is
    /// `apply_block_edit` without the player's counting, followed by what a broken block leaves
    /// (`drop_unsupported`) and a fire block placed (`ignite_around`), as a player's edit is.
    fn script_set_block(&mut self, cell: [i32; 3], name: &str, by: &str, account: Option<u64>) {
        let Some(block) = self.block_of(name) else { return };
        if self.world.bounds.contains(cell) && self.world.get(cell) == block {
            return;
        }
        let editor = Editor { name: by.to_owned(), account, player: SCRIPT_PLAYER, request: 0 };
        match self.apply_block_edit(cell, block, editor) {
            Ok(fx) => {
                if let Some((by, account, cell)) = fx.broke {
                    self.drop_unsupported(&by, account, vec![cell]);
                }
                if let Some((cell, account)) = fx.lit_by {
                    self.ignite_around(cell, account);
                }
            }
            // `check_block_change` passed it, so this does not happen; the cell is left as it is
            Err(why) => eprintln!("{}: a script's block at {cell:?} was refused after it was checked: {why:?}", self.cfg.name),
        }
    }

    /// A prop's state, changed by a script. It is stored, versioned and broadcast as a `Put` of the
    /// prop is (`commit_edit`), and the change raises `state` for the triggers watching the prop. No
    /// change is no edit and no event.
    fn script_set_prop(&mut self, prop: EntityId, state: u8, by: &str, account: Option<u64>, cause: crate::triggers::Cause) {
        let old = match self.entities.map.get(&prop) {
            Some((_, c @ Component::Prop(_))) => c.clone(),
            _ => return,
        };
        let Component::Prop(p) = &old else { return };
        let from = p.state;
        if from == state {
            return;
        }
        let component = Component::Prop(Prop { state, ..p.clone() });
        let seq = self.seq + 1;
        let Some(id) = self.entities.put(seq, now_unix(), by.to_owned(), account, Some(prop), component.clone()) else { return };
        self.seq = seq;
        self.props.index_change(id, Some(&old), Some(&component));
        self.script_sync(id);
        self.snap_changed.extend([entities::zone_key(&old), entities::zone_key(&component)]);
        self.broadcast_entities(vec![EntityChange { seq, entity: id, component: Some(component) }]);
        self.script_index.prop_state(self.script_tick, prop, from, state, cause);
    }

    /// `vox.channel.send`: every prop on `channel` takes `state` (the switch rule, props.md), then the
    /// channel's `signal` events are raised, one deeper than the call.
    fn script_channel(&mut self, channel: u16, code: u8, state: i64, by: &str, account: Option<u64>, cause: crate::triggers::Cause) {
        let props: Vec<EntityId> = self
            .entities
            .map
            .iter()
            .filter_map(|(id, (_, c))| match c {
                Component::Prop(p) if p.channel == Some(channel) => Some(*id),
                _ => None,
            })
            .collect();
        for id in props {
            self.script_set_prop(id, code, by, account, cause);
        }
        self.script_index.signal(self.script_tick, channel, state, cause);
    }

    /// Keeps the players a `leave` can still be named by (`script_event`): everyone present now,
    /// and each departed player a queued or carried event is about. A leave can wait behind the
    /// call cap for several ticks, so its player's name waits with it.
    fn script_remember(&mut self, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) {
        let mut named = self.script_index.queued_players();
        named.extend(self.script_carry.iter().filter_map(|e| e.player));
        let mut seen: std::collections::BTreeMap<u32, script_host::PlayerInfo> = players.iter().map(|(p, _)| (p.id, p.clone())).collect();
        for id in named {
            if let Some(p) = self.script_seen.get(&id) {
                seen.entry(id).or_insert_with(|| p.clone());
            }
        }
        self.script_seen = seen;
    }

    /// The pack trigger a call's id answers for: a binding's pack trigger, else the id itself.
    /// Failures, the failure window, the instance and a switch-off are per trigger, not per prop
    /// (content-packs.md, l).
    fn owner(&self, id: EntityId) -> EntityId {
        self.packs.as_ref().and_then(|a| a.runtime.bindings.pair(id)).map_or(id, |(t, _)| t)
    }

    /// A pack trigger by its id.
    fn pack_trig(&self, id: EntityId) -> Option<packs::PackTrig> {
        self.packs.as_ref()?.runtime.triggers.iter().find(|p| p.id == id).cloned()
    }

    /// The `trigger_state` key a trigger's last error is kept under: `p<pack>/<name>` for a pack's
    /// trigger, `e<id>` for an entity's.
    fn state_key(&self, id: EntityId) -> String {
        match self.pack_trig(id).filter(|_| packs::is_pack_trigger(id)) {
            Some(p) => p.key(),
            None => format!("e{}", id.0),
        }
    }

    /// Checks each pack trigger at start (content-packs.md, l): one whose script did not compile is
    /// off with its reason, as is one whose prop is not only its pack's. Each is switched off once
    /// (`pack_switch_off` keeps the first reason).
    fn pack_load_check(&mut self) {
        let Some(all) = self.packs.as_ref().map(|a| a.runtime.triggers.clone()) else { return };
        for pt in all {
            let t = pt.trigger();
            let reason = match pt.scripts.off.get(&t.name) {
                Some(why) => why.clone(),
                None if self.props.pack_only(&t.prop) != Some(pt.pack()) => "its prop is not only this pack's".to_owned(),
                None => continue,
            };
            self.pack_switch_off(pt.id, reason);
        }
    }

    /// Keeps the pack triggers' bindings to prop `prop` in step with the entity it is now: bound to
    /// each trigger whose `watch.prop` is its hash, that is not off at load, and that only its pack
    /// defines; unbound from the rest. A binding that stays keeps its queued events.
    fn pack_sync_prop(&mut self, prop: EntityId) {
        let Some(a) = self.packs.as_ref() else { return };
        let hash = match self.entities.map.get(&prop) {
            Some((_, Component::Prop(p))) => Some(p.prop),
            _ => None,
        };
        let mut want: Vec<(EntityId, Vec<vox_core::trigger::On>)> = Vec::new();
        if let Some(hash) = hash {
            let only = self.props.pack_only(&hash);
            for pt in &a.runtime.triggers {
                let t = pt.trigger();
                if t.prop == hash && !pt.scripts.off.contains_key(&t.name) && only == Some(pt.pack()) {
                    want.push((pt.id, t.on.clone()));
                }
            }
        }
        let have = a.runtime.bindings.triggers_of(prop);
        // a binding that goes takes its prop's state row with it, so a prop that is gone leaves none
        // (scripting.md, Persistence)
        let dropped: Vec<String> = have.iter().filter(|t| !want.iter().any(|(w, _)| w == *t)).filter_map(|t| self.pack_trig(*t)).map(|p| p.prop_key(prop)).collect();
        for key in dropped {
            self.scripts.remove_state(&key);
        }
        let Some(rt) = self.packs.as_mut().map(|a| &mut a.runtime) else { return };
        for t in have.iter().filter(|t| !want.iter().any(|(w, _)| w == *t)) {
            if let Some(vid) = rt.bindings.unbind(*t, prop) {
                self.script_index.set_prop_watch(vid, None);
                self.script_after.retain(|c| c.trigger != vid);
                self.script_carry.retain(|e| e.trigger != vid);
            }
        }
        for (t, on) in want.into_iter().filter(|(t, _)| !have.contains(t)) {
            match rt.bindings.bind(t, prop) {
                Ok(vid) => self.script_index.set_prop_watch(vid, Some((prop, on))),
                // counted, not logged per sync: a builder placing props past the cap would log every sync
                Err(_) => self.pack_binds_refused = self.pack_binds_refused.saturating_add(1),
            }
        }
    }

    /// Switches pack trigger `pt` off for every prop it is bound to (content-packs.md, l). The reason
    /// is kept in `trigger_state` under `p<pack>/<name>` (its off state, not an entity's), and its
    /// instance goes. A trigger already off keeps its first reason and is not logged again.
    fn pack_switch_off(&mut self, pt: EntityId, reason: String) {
        let Some(p) = self.pack_trig(pt) else { return };
        let key = p.key();
        if self.scripts.state(&key).is_some_and(|s| s.off.is_some()) || self.packs.as_ref().is_some_and(|a| a.runtime.off.contains(&pt)) {
            return;
        }
        let reason: String = reason.chars().filter(|c| !c.is_control()).take(vox_core::trigger::MAX_OFF).collect();
        let (data, error) = self.scripts.state(&key).map_or_else(|| ("{}".to_owned(), None), |s| (s.data.clone(), s.last_error.clone()));
        // the trigger stops in this run even when its state cannot be saved (the store is full);
        // the next start then retries the save, and the failure is counted
        let saved = self.scripts.set_state(&key, &data, error.as_deref(), Some(&reason)).is_ok();
        if !saved {
            self.script_unsaved = self.script_unsaved.saturating_add(1);
        }
        if let Some(rt) = self.packs.as_mut().map(|a| &mut a.runtime) {
            rt.insts.remove(&pt);
            rt.off.insert(pt);
        }
        if saved {
            eprintln!("{}: pack trigger '{key}' was switched off: {reason}", self.cfg.name);
        } else {
            eprintln!("{}: pack trigger '{key}' was switched off for this run, but its state could not be saved: {reason}", self.cfg.name);
        }
    }

    /// Calls the pack trigger bound by call `call.trigger` (content-packs.md, l; scripting.md, The
    /// call): in the pack's own VM, under the Pack authority, with the bound prop as the anchor. Its
    /// state is kept per prop; its failures and switch-off are per (pack, trigger). The return is as
    /// `script_call_with`'s.
    fn pack_call(&mut self, call: Call, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        let vid = call.trigger;
        let (pt_id, prop) = self.packs.as_ref()?.runtime.bindings.pair(vid)?;
        let pt = self.pack_trig(pt_id)?;
        let t = pt.trigger().clone();
        let pack_key = pt.key();
        // a switched-off trigger is skipped for every prop it is bound to
        let off_here = self.packs.as_ref().is_some_and(|a| a.runtime.off.contains(&pt_id));
        if off_here || self.scripts.state(&pack_key).is_some_and(|s| s.off.is_some()) {
            return None;
        }
        // the 16 m rule is measured from the bound prop (`ActionCtx::anchor`)
        let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
        let anchor = match self.entities.map.get(&prop) {
            Some((_, Component::Prop(p))) => p.at.map(|c| (f64::from(c) / per) as f32),
            _ => return None,
        };
        let key = pt.prop_key(prop);
        let Some(source) = pt.scripts.sources.get(&t.script) else {
            self.script_count(pt_id, &pack_key, "no such script");
            self.pack_switch_off(pt_id, "its script is missing".to_owned());
            return Some(false);
        };
        // one instance per trigger, made at its first call
        if !self.packs.as_ref()?.runtime.insts.contains_key(&pt_id) {
            let hash = vox_format::script::hash(source.as_bytes()).hex();
            match crate::scripting::Instance::load(&pt.scripts.vm, &hash, source, crate::scripting::CALL_POINTS, deadline) {
                Ok((inst, _)) => {
                    self.packs.as_mut()?.runtime.insts.insert(pt_id, inst);
                }
                Err(f) => {
                    if let crate::scripting::FailureKind::Error(msg) = &f.kind {
                        let msg = msg.clone();
                        self.script_count(pt_id, &pack_key, &msg);
                        self.pack_switch_off(pt_id, switch_reason("would not compile", Some(&msg)));
                        return Some(false);
                    }
                    return Some(self.script_failed(pt_id, &pack_key, f, whole));
                }
            }
        }
        let stored = self.scripts.state(&key).map_or_else(|| "{}".to_owned(), |s| s.data.clone());
        let auth = vox_core::trigger::Authority::Pack { pack: pt.pack().to_owned() };
        let mut view = self.script_view(&auth, players, None);
        view.anchor = Some(anchor);
        let input = script_host::Input {
            func: call.func.as_deref().unwrap_or(&t.func),
            name: &t.name,
            key: &key,
            params: &t.params,
            state: &stored,
            event: &call.event,
            sim_seed: self.sim_seed,
            sequence: call.seq,
            auth: &auth,
            queued: script_host::Queued {
                trigger: self.script_after.iter().filter(|a| a.trigger == vid).count(),
                world: self.script_after.len(),
            },
        };
        let inst = self.packs.as_ref()?.runtime.insts.get(&pt_id)?;
        match script_host::call(inst, &pt.scripts.vm, &view, &input, crate::scripting::CALL_POINTS, deadline) {
            Ok((done, _)) => {
                if let Err(msg) = self.script_check_apply(&done.actions) {
                    return Some(self.script_failed(pt_id, &pack_key, script_failure(&msg), whole));
                }
                if done.state != stored {
                    self.script_save(&key, Some(&done.state), None);
                }
                self.script_apply(vid, &t.name, call.depth, &auth, &done.actions, &[]);
                self.script_queue_after(vid, &pack_key, call.depth, done.after);
                Some(false)
            }
            Err(f) => Some(self.script_failed(pt_id, &pack_key, f, whole)),
        }
    }

    /// Switches trigger `id` off as too slow when the call that just ran ended `past` its tick's
    /// deadline (CPU time) by more than ten budgets, whether or not it began the tick. Returns true
    /// when it did, so the call is not put back. `id` may be a pack binding: the strikes are its
    /// owner's (`owner`), so the bindings of one pack trigger add up. Only called for a call that
    /// reached a script (`done` is Some): a call that did nothing cannot be the slow one.
    fn script_too_slow(&mut self, id: EntityId, past: std::time::Duration) -> bool {
        match overran(past, self.script_budget) {
            Overran::No => false,
            // so far over that no stall of the host or the machine explains it: off at once
            Overran::Far => {
                self.script_switch_off(id, "too slow".to_owned());
                true
            }
            // badly over: the call is dropped (not put back), and the owner takes a strike; the third
            // strike within the decay switches the trigger off (`triggers::Strikes`)
            Overran::Badly => {
                let owner = self.owner(id);
                let now = self.script_tick;
                if self.script_slow.len() >= SLOW_MAP_CAP && !self.script_slow.contains_key(&owner) {
                    // bounded: the owners whose strikes have all decayed go first, then the one
                    // struck longest ago
                    self.script_slow.retain(|_, s| s.settled(now).count > 0);
                    if self.script_slow.len() >= SLOW_MAP_CAP {
                        let oldest = self.script_slow.iter().min_by_key(|(_, s)| s.at).map(|(k, _)| *k);
                        if let Some(k) = oldest {
                            self.script_slow.remove(&k);
                        }
                    }
                }
                let strikes = self.script_slow.entry(owner).or_default().strike(now);
                if strikes >= crate::triggers::SLOW_STRIKES {
                    self.script_slow.remove(&owner);
                    self.script_switch_off(owner, "too slow".to_owned());
                }
                true
            }
        }
    }

    /// The timers, the boxes and the calls of one script tick (`script_step`).
    fn script_run(&mut self, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) {
        self.script_tick += 1;
        let now = self.script_tick;
        self.script_vm.new_tick();
        // each pack's VM has its own full GC once a tick (scripting.md, Memory)
        if let Some(a) = self.packs.as_ref() {
            for s in &a.scripts {
                s.vm.new_tick();
            }
        }
        let deadline = Deadline::after(self.script_budget);
        let at: Vec<(u32, Option<[f32; 3]>)> = players.iter().map(|(p, at)| (p.id, *at)).collect();
        self.script_index.advance(now);
        self.script_index.scan_boxes(now, &at);
        // the due `vox.after` calls go first (scripting.md, The tick, item 1). They share the call cap
        // and the deadline with the index's events; one put back waits for the next tick, as they do
        let mut calls = 0usize;
        let mut stopped = false;
        // the time each trigger's calls took this tick: the one that used the most in a streak of
        // ticks that ran out of budget is switched off (`triggers::Index::hogged`)
        let mut spent: Vec<(EntityId, std::time::Duration)> = Vec::new();
        while let Some(i) = self.script_after_due(now) {
            let a = self.script_after.remove(i);
            if stopped || calls >= crate::triggers::MAX_CALLS_PER_TICK || deadline.passed() {
                self.script_after.insert(i, a);
                stopped = true;
                break;
            }
            let whole = calls == 0;
            let event = script_host::Event { kind: script_host::Kind::After, tick: now, player: None, prop: None, state: None, channel: None, arg: a.arg.clone() };
            let call = Call { trigger: a.trigger, seq: a.seq, depth: a.depth, func: Some(a.func.clone()), event };
            let started = cpu_now();
            let done = self.script_call_with(call, players, deadline, whole);
            spent.push((self.owner(a.trigger), cpu_now().saturating_sub(started)));
            // a switched-off trigger's call is not put back, whatever the call returned
            if done.is_some() && self.script_too_slow(a.trigger, deadline.past()) {
                continue;
            }
            match done {
                None => {}
                Some(true) => {
                    self.script_after.insert(i, a);
                    stopped = true;
                    break;
                }
                Some(false) => calls += 1,
            }
        }
        // what the last tick put back is called first, then what the index holds; the index hands
        // out no more than the call cap, so the carried list stays short
        let mut queue = std::mem::take(&mut self.script_carry);
        if queue.len() < crate::triggers::MAX_CALLS_PER_TICK {
            queue.extend(self.script_index.drain(now));
        }
        let mut carry = Vec::new();
        for ev in queue {
            if stopped || calls >= crate::triggers::MAX_CALLS_PER_TICK || deadline.passed() {
                stopped = true;
                carry.push(ev);
                continue;
            }
            // only a call that reaches a script counts against the cap and the budget: one that
            // does not costs nothing, so the first call that does still began the tick whole
            let whole = calls == 0;
            let started = cpu_now();
            let done = self.script_call(&ev, players, deadline, whole);
            spent.push((self.owner(ev.trigger), cpu_now().saturating_sub(started)));
            if done.is_some() && self.script_too_slow(ev.trigger, deadline.past()) {
                continue;
            }
            match done {
                None => {}
                Some(true) => {
                    stopped = true;
                    carry.push(ev);
                }
                Some(false) => calls += 1,
            }
        }
        self.script_carry = carry;
        for (raiser, n) in self.script_index.take_failures() {
            let id = self.owner(raiser);
            let total = self.script_failures.entry(id).or_insert(0);
            *total = total.saturating_add(n);
            let key = self.state_key(id);
            self.script_save(&key, None, Some("an event chain went too deep"));
            // each one is in the window; the fifth switches the trigger off, and the rest then do nothing
            for _ in 0..n.min(crate::triggers::MAX_FAILURES as u32) {
                self.script_window(id, "an event chain went too deep");
            }
        }
        // the budget ran out when the tick ended at or past its deadline (`triggers::Index::hogged`)
        let out_of_time = deadline.passed();
        if let Some(id) = self.script_index.hogged(out_of_time, &spent) {
            self.script_switch_off(id, "too slow".to_owned());
        }
    }
}

// The world thread's tests, a file each, beside this module (vox-21n.18).
#[cfg(test)]
mod tests;
