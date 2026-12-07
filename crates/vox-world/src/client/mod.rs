//! A Vox world in the app: `--world ws://host:7780 [--name Sam]`.
//!
//! The world's blocks arrive in chunks and are drawn chunk by chunk. You walk (or fly) your
//! character around, first person by default, and build: break, place, pick, from the hotbar.
//! Edits show at once and are undone if the server refuses them (vox-core's [`View`]).
//! Everyone else in the world is drawn from their poses, played 100 ms behind.
//!
//! Controls are actions ([`crate::input`]): the keyboard and mouse or a gamepad, rebindable;
//! the HUD, quick wheel and menus are [`crate::hud`] and [`crate::menu`].
//!
//! The state is [`WorldClient`], here; its systems are in the child modules: `link` (the
//! connection), `receive` (what the server says), `chunks` (meshing), `avatar` (poses out and
//! in), `controls`, `camera`, `hud` (weather between keyframes, the status text), `commands`
//! (the control page's `world:...` commands).
//!
//! For automation the control page takes `world:place:x:y:z:block`, `world:remove:x:y:z`,
//! `world:goto:x:y:z`, `world:look:yaw:pitch` (degrees), `world:fly:on|off`, `world:slot:n`,
//! `world:click:left|right` (at the crosshair), `world:walk:x:y:seconds`, `world:jump`,
//! `world:time:<hours>|auto` and `world:clouds:<0-1>`.

mod avatar;
mod camera;
mod chunks;
mod commands;
mod controls;
mod far;
mod far_rings;
mod hud;
mod jobs;
mod link;
mod receive;
mod rings;
#[cfg(target_arch = "wasm32")]
mod web_link;

pub use avatar::*;
pub use camera::*;
pub use chunks::*;
pub use commands::*;
pub use controls::*;
pub use far::FarStore;
pub use far_rings::{FarDraw, FarRing, FarStats, far_rings, hide_far_chunks};
pub use hud::*;
pub use jobs::MeshBudget;
pub use link::*;
pub use receive::*;
pub use rings::{GRID_SIDE, RingGrid, RingKey, dirty_rings, fill, level_at, plan};

use std::collections::{HashMap, HashSet, VecDeque};
// the browser's link keeps its own channels (the desktop's are vox-link's)
#[cfg(target_arch = "wasm32")]
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use bevy::platform::time::Instant;
use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use serde::{Deserialize, Serialize};
use vox_core::{
    Chunk, ChunkKey, Why,
    body::Body,
    predict::View,
    ray::{self, Hit},
    weather::{Air, Climate, Weather},
    wire::{self, PROTOCOL, PackRef, ToClient, ToServer, VoicePacket},
};

use vox_core::moves::Falling;

use crate::pose::{self as net, Remote, Rig, Stream};
use crate::voice;
use crate::proto::{self, Pose};
use crate::pose::HZ;

/// How far you can build, in blocks from the eyes: 7.5 m (the server allows a little more).
const REACH: f32 = vox_core::in_blocks(7.5);
/// Eye height in blocks (the server's reach check uses the same).
const EYES: f32 = vox_core::body::EYES;
/// The player's box, in blocks.
const HALF_WIDTH: f32 = vox_core::body::PLAYER_HALF;
const HEIGHT: f32 = vox_core::body::PLAYER_HEIGHT;
/// Speeds in metres per second.
const WALK: f32 = 3.2;
const RUN: f32 = 6.0;
pub(crate) const FLY: f32 = 7.0;
/// A jump clears a block and a bit.
const JUMP_HEIGHT: f32 = 0.7;
/// Camera distance behind the head, metres.
const CAM_DIST: f32 = 3.4;
const POSE_EVERY: f64 = 1.0 / proto::POSE_HZ as f64;
/// The blocks on the bar when a world doesn't say otherwise.
const HOTBAR: [&str; 9] = ["grass", "dirt", "stone", "cobblestone", "bricks", "planks", "glass", "water_8", "lamp"];

enum Incoming {
    Status(String),
    Data(Vec<u8>),
}

/// What a load of packs is for (content-packs.md, steps 8 and 10).
enum Then {
    /// the world's own `Packs`: build its blocks, then take in the chunks held back
    Join(Vec<PackRef>),
    /// leaving a pack world for one with none: build the base blocks again
    Base,
    /// a portal's destination: go through once they are all here; stay where you are if not
    Travel(Box<(String, Option<String>, Arrival)>),
    /// a `Prepare`: have them ready; nothing waits for it
    Warm,
}

/// The one load of packs in progress. `loader` is none for [`Then::Base`], which has nothing to get.
struct PackJob {
    loader: Option<crate::packs::Loader>,
    then: Then,
}

/// The packs the blocks are built for now, and the merged names that came of them, so a rejoin
/// of a world with the same list needs no rebuild.
struct ActivePacks {
    refs: Vec<PackRef>,
    names: Vec<String>,
}

/// The link to the world server: vox-link's thread on the desktop, the page's WebSocket in
/// the browser (`web_link`). Either way the app queues bytes out and drains [`Incoming`].
#[cfg(not(target_arch = "wasm32"))]
struct Link(vox_link::Link<()>);

#[cfg(target_arch = "wasm32")]
struct Link {
    out: mpsc::Sender<Vec<u8>>,
    inbox: Mutex<mpsc::Receiver<Incoming>>,
    stop: Arc<AtomicBool>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Link {
    fn send(&self, bytes: Vec<u8>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.0.send(bytes);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self.out.send(bytes);
        }
    }

    fn drain(&self) -> Vec<Incoming> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.0
                .drain()
                .into_iter()
                .filter_map(|e| match e {
                    vox_link::Event::Status(s) => Some(Incoming::Status(s)),
                    vox_link::Event::Data(b, _) => Some(Incoming::Data(b)),
                    vox_link::Event::Text(_) | vox_link::Event::App(()) => None,
                })
                .collect()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.inbox.lock().unwrap_or_else(|e| e.into_inner()).try_iter().collect()
        }
    }
}

/// The first wait before a redial after a lost link, in seconds; each next one in a row is twice
/// as long (1, 2, 4, 8, 16).
const REDIAL_FIRST_S: f64 = 1.0;
/// Redials in a row (none of them yet at a Ready) before the client says why and stays.
const REDIAL_MOST: u32 = 5;
/// How long a connected client waits for the world's Ready before it joins again (vox-hdn.5). The
/// world sends Ready after the join's chunks; a slow link can take a while, so this is generous.
const NO_READY_S: f64 = 30.0;
/// A pause between two checks longer than this restarts the wait for Ready.
const NO_READY_GAP_S: f64 = 5.0;
/// The least time between two "moved back" notices (`corrected`). Each correction is still logged.
const CORRECT_NOTE_EVERY_S: f64 = 5.0;
/// How long after asking to respawn a correction is taken as the respawn, not a refused move.
const RESPAWN_ASK_S: f64 = 3.0;

/// Whether a world's Bye reason means the far end is done with us, so that trying again won't
/// help. The two retryable reasons are the server's: "say hello first" (`vox-server`'s
/// connection.rs, a Hello that came too late) and "the world is closing" (world.rs, a restart).
/// Every other reason is final: "you joined again from another place", a version mismatch, a full
/// world, too many witnesses, a sign-in refusal, and the refusals of joining or watching.
pub fn bye_is_final(why: &str) -> bool {
    !(why == "say hello first" || why == "the world is closing")
}

/// Opens a link to the world server at `url`, desktop or browser.
fn open_link(url: String) -> Link {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Link(vox_link::spawn("world link", link::WorldDial { url }))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        let (in_tx, in_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        web_link::open(url, out_rx, in_tx, stop.clone());
        Link { out: out_tx, inbox: Mutex::new(in_rx), stop }
    }
}

/// What may go out on a new link before its Hello. The server takes a Hello (or a Watch) first and
/// answers anything else with "say hello first" and a Bye. The one View a client sends on
/// connecting goes out raw, ahead of the Hello (`receive`).
fn allowed_before_hello(m: &ToServer) -> bool {
    matches!(m, ToServer::Hello { .. } | ToServer::Watch { .. })
}

/// How far ahead (seconds) of a crossing the prepared view looks: where you will be by then.
const PREPARE_LEAD: f32 = 3.0;
/// A prepared world is dropped this many seconds after its Prepare if no crossing came.
const PREPARED_FOR: f64 = 20.0;
/// A crossing keeps you walking on borrowed ground this long (seconds) waiting for the new world's
/// welcome; after that you wait for it as before.
const HELD_FOR: f64 = 6.0;
/// The most chunks a prepared world keeps (its watcher view is bounded far below this).
const PREPARED_CHUNKS_MOST: usize = 8192;

/// A world watched ahead of a crossing (ADR 0004: prepare early, connect and stream before
/// crossing). The server's `Prepare` opens a second link as a watcher; the chunks and far tiles it
/// sends are kept here, in the destination's own coordinates, until you cross (they become your
/// view), the doorways' echoes use them, or [`PREPARED_FOR`] passes.
pub(crate) struct Prepared {
    url: String,
    /// how that world meets this one (from the Prepare): where its view is centred
    frame: vox_core::travel::Frame,
    link: Link,
    /// the destination's blocks (empty until its welcome)
    world: vox_core::World,
    /// the destination's block names, in id order (id = index + 1)
    names: Vec<String>,
    settings: serde_json::Value,
    far: FarStore,
    /// chunks received, so a doorway's echo can tell when there is more to show
    chunks: u64,
    /// when the Prepare came (client seconds)
    since: f64,
    welcomed: bool,
}

/// A crossing that keeps what is on screen: the old world's chunks, moved through the frame, stand
/// for the new world's own until they arrive.
struct Crossing {
    /// whether there is ground to stand on in the new frame, so the body keeps moving (not the
    /// "Loading" pause) while the new link connects
    held: bool,
}

/// What the app should do to a chunk mesh entity after a crossing re-keyed the chunks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MeshAct {
    /// move it by this many metres (the chunk's mesh is in the old world's coordinates)
    Shift(Entity, Vec3),
    Despawn(Entity),
}

/// The whole number of chunks a frame moves the world by, when it only moves it (no turn, every
/// axis a multiple of a chunk): the only frames a chunk's blocks can be carried across unchanged.
pub(crate) fn chunk_shift(frame: &vox_core::travel::Frame) -> Option<[i32; 3]> {
    if !frame.valid() || frame.turn.abs() > 1e-6 {
        return None;
    }
    let mut shift = [0; 3];
    for i in 0..3 {
        let q = frame.offset[i] / vox_core::CHUNK as f32;
        if (q - q.round()).abs() > 1e-4 {
            return None;
        }
        shift[i] = q.round() as i32;
    }
    Some(shift)
}

/// The view a watcher of the far side sends: centred where the crossing will put you (where you
/// will be in [`PREPARE_LEAD`] seconds, carried through `frame`).
pub(crate) fn prepared_view(at: [f32; 3], velocity: [f32; 3], frame: &vox_core::travel::Frame, radius: u16, rings: u8, budget_kbps: u32) -> vox_core::wire::View {
    let ahead = [0, 1, 2].map(|i| at[i] + velocity[i] * PREPARE_LEAD);
    let there = frame.point(ahead);
    vox_core::wire::View { centre: ChunkKey::of(there.map(|v| v.floor() as i32)), radius, rings, budget_kbps }.sane()
}

/// Whether a world prepared at `since` has waited past its time.
fn prepared_expired(since: f64, now: f64) -> bool {
    now - since > PREPARED_FOR
}

/// Block ids of a world with names `from`, as ids in a world with names `to` (index = old id; 0 is
/// air). A name `to` lacks becomes `fallback`, so solid ground stays solid.
pub(crate) fn id_table(from: &[String], to: &[String], fallback: u16) -> Vec<u16> {
    std::iter::once(0)
        .chain(from.iter().map(|n| to.iter().position(|t| t == n).map_or(fallback, |i| i as u16 + 1)))
        .collect()
}

/// `c` with every block id looked up in `table` (an id past it is kept).
pub(crate) fn translate_chunk(c: &Chunk, table: &[u16]) -> Chunk {
    let mut out = Chunk::default();
    let n = vox_core::CHUNK;
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let id = c.get([x, y, z]);
                if id != 0 {
                    out.set([x, y, z], table.get(id as usize).copied().unwrap_or(id));
                }
            }
        }
    }
    out
}

/// Every chunk of `old` (and its states) put into `out` `shift` chunks over, its ids through
/// `table` if there is one: the same ground seen from the other side of a frame.
pub(crate) fn rekey_into(old: &vox_core::World, shift: [i32; 3], table: Option<&[u16]>, out: &mut vox_core::World) {
    for k in old.keys() {
        let Some(c) = old.chunk(k) else { continue };
        let nk = ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(shift[i])));
        out.put_chunk(nk, table.map_or_else(|| c.clone(), |t| translate_chunk(c, t)));
        if let Some(s) = old.states(k) {
            out.put_states(nk, s.clone());
        }
    }
}

/// Whether `world` has blocks at or below `pos` within three chunks: somewhere to land.
fn has_ground(world: &vox_core::World, pos: [f32; 3]) -> bool {
    let k = ChunkKey::of(pos.map(|v| v.floor() as i32));
    (0..3).any(|d| world.chunk(ChunkKey([k.0[0], k.0[1].saturating_sub(d), k.0[2]])).is_some_and(|c| !c.is_empty()))
}

/// What a player's pose message carries: where they stand in the world, which way they
/// face, and the pose itself.
#[derive(Serialize, Deserialize)]
struct Placed {
    at: [f32; 3],
    yaw: f32,
    pose: Pose,
}

/// A prop in your hand, taken from the block wheel's Props: Place puts it down (the server
/// judges it by the plot rules, as it does the editor's Basic mode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandProp {
    /// the prop's version hash, as the catalogue names it
    pub hash: [u8; 16],
    pub name: String,
}

/// Request numbers for props put down from your hand start here, so a refusal can be told from
/// the editor's (whose numbers count up from 1).
pub const HAND_REQUESTS: u32 = 0x8000_0000;

/// Someone else in the world.
struct Other {
    name: String,
    entity: Option<Entity>,
    stream: Stream,
    /// (tick, position, facing) from each pose
    places: VecDeque<(u64, Vec3, f32)>,
    /// a witness (`ToClient::Ghost`): drawn as a ghost, announced by no notice, left out of the
    /// control page's list and of `others_at`, so it never pushes anyone (witness.md section 4)
    ghost: bool,
    /// where this player's tile is from this one, in metres (`ToClient::Elsewhere`; zero on
    /// this tile): added to each pose's position (planet-edges.md)
    offset: Vec3,
}

/// The notice for a player who has joined. A witness's is taken back when its `Ghost` comes.
fn here_text(name: &str) -> String {
    format!("{name} is here")
}

/// How the camera follows you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamMode {
    /// Through your own eyes, the mouse (or right stick) looks round; the default.
    First,
    /// Close behind your shoulder, the mouse looks round.
    Behind,
    /// From high up at an angle (like Diablo), zooming in and out; the mouse points at things.
    Diablo,
}

impl CamMode {
    /// The next view, round the three.
    pub fn next(self) -> CamMode {
        match self {
            CamMode::First => CamMode::Behind,
            CamMode::Behind => CamMode::Diablo,
            CamMode::Diablo => CamMode::First,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::First => "View: first person",
            CamMode::Behind => "View: behind",
            CamMode::Diablo => "View: from above",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            CamMode::First => "first",
            CamMode::Behind => "behind",
            CamMode::Diablo => "diablo",
        }
    }
}

/// A fixed camera for a place in the world: while you're in its zone the camera moves there
/// and either looks at a point or follows you with its eyes.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub name: String,
    /// the zone, in blocks (inclusive)
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// where the camera stands and what it looks at, m (no look: it watches you)
    pub at: Vec3,
    pub look: Option<Vec3>,
}

impl Shot {
    fn from_json(v: &serde_json::Value) -> Option<Shot> {
        let v3 = |k: &str| -> Option<[f32; 3]> {
            let a = v.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let zone = v.get("zone")?;
        let z3 = |k: &str| -> Option<[f32; 3]> {
            let a = zone.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let (a, b) = (z3("from")?, z3("to")?);
        Some(Shot {
            name: v.get("name").and_then(|n| n.as_str()).unwrap_or("shot").to_string(),
            from: std::array::from_fn(|i| a[i].min(b[i])),
            to: std::array::from_fn(|i| a[i].max(b[i]) + 1.0),
            at: Vec3::from(v3("at")?),
            look: v3("look").map(Vec3::from),
        })
    }

    fn contains(&self, p: [f32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.from[i] && p[i] < self.to[i])
    }
}

/// What lights up near you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    Lamp,
    Fire,
}

/// A chunk's meshes.
#[derive(Component)]
pub struct ChunkMesh;

/// What you're standing as: your character hangs below this.
#[derive(Component)]
pub struct Walker;

#[derive(Component)]
pub struct WorldHud;

#[derive(Component)]
pub struct Crosshair;

/// How long to wait for the world to answer a trip through a portal, s.
const ASK_WITHIN: f64 = 5.0;
/// How long to wait at a waking doorway's sill: a little longer than the world holds us there.
const HELD_WITHIN: f64 = 95.0;
/// Most doorway states kept (a world's own doorways; a hostile world can't grow this).
const DOOR_STATES_MOST: usize = 256;
/// The most bytes of the link's messages kept while a load of packs runs (`receive::hold`).
const HELD_MAX: usize = 64 * 1024 * 1024;
/// Chunks held past the view's radius before they are dropped (the server forgets them there too).
const STREAM_KEEP_BEYOND: i64 = 2;
/// A watcher's radius, in chunks: 48 m.
const WATCH_RADIUS: u16 = 6;

/// A view's radius in chunks for `metres` of full detail.
pub fn stream_radius(metres: f32) -> u16 {
    ((vox_core::in_blocks(metres.max(0.0)) / vox_core::world::CHUNK as f32).ceil() as u16).clamp(1, vox_core::wire::MAX_VIEW_RADIUS)
}
/// Farther than this (blocks) from a waking doorway's sill, we've walked off: 3 m, or half its
/// width and a metre for a wide one, as the world's own limit on holding us (`HOLD_NEAR`).
const WALKED_OFF: f32 = vox_core::in_blocks(3.0);

/// The most session events kept between two drains (the desktop client's perf record takes them
/// once a second). The oldest goes first, so a long gap loses events, not the newest.
const STAT_EVENTS_MOST: usize = 64;

/// What the link did since the desktop client last folded it into its performance record
/// (`bins/vox-client/src/perf.rs`): bytes and messages in, mesh work, and the session's events.
/// The counters are bumped by `receive` and `chunks::remesh`; the reader resets them each second.
/// The avatar app never reads them: its events stop at the cap and the counters just add up.
/// Event times are `WorldClient::now()`, which may differ slightly from the reader's own clock.
#[derive(Default)]
pub struct LinkStats {
    /// the size of every data message the link took in
    pub bytes_in: u64,
    /// full chunks and light updates decoded this second
    pub chunks_in: u32,
    pub light_in: u32,
    /// time spent meshing chunks this second, in milliseconds
    pub mesh_ms: f32,
    /// chunks still waiting to be meshed at the last remesh (kept, not reset: a backlog is a level)
    pub mesh_backlog: u32,
    /// session events as (seconds since the session started, kind, text), oldest first
    pub events: Vec<(f64, &'static str, String)>,
}

#[derive(Resource)]
pub struct WorldClient {
    /// the server, if this app is in a world
    pub url: Option<String>,
    pub name: String,
    /// a sign-in token from the directory (`--token`, or `VOX_TOKEN`), for worlds that ask
    pub token: Option<String>,
    /// the host the sign-in token belongs to (where you started): portals to other hosts get no token
    token_host: Option<String>,
    link: Option<Link>,
    /// when the next redial is due (in [`WorldClient::now`]'s seconds), after a retryable Bye or a
    /// link that closed; `None` when none is pending (vox-hdn.4)
    redial_at: Option<f64>,
    /// redials in a row since the last Ready (see [`REDIAL_MOST`])
    redials: u32,
    /// when the link said Connected and no Ready has come since (in [`WorldClient::now`]'s seconds);
    /// `None` while the link is down or once the world said Ready (see [`NO_READY_S`])
    connected_at: Option<f64>,
    /// when `no_ready_check` last ran: a long gap (a hidden browser tab, a stall) restarts the wait,
    /// since the Ready may be sitting unread in the link's queue
    no_ready_seen: f64,
    pub status: String,
    pub you: Option<u32>,
    pub world: String,
    pub view: View,
    /// the server's block names, and its ids mapped to this app's palette
    names: Vec<String>,
    /// shared with the mesh jobs (`chunks::ChunkJob`), which map ids away from the world
    remap: std::sync::Arc<Vec<u16>>,
    /// this app's palette id that draws where the server's id is in no required range (1, stone,
    /// until a world's merged palette has a missing block: `use_merged_names`)
    missing: u16,
    block_size: f32,
    /// how this world falls (gravity, the terminal speed, the check's limit), from its settings
    /// (set in `apply_settings`); the server's move check reads the same settings
    pub falling: Falling,
    pub ready: bool,
    /// the new link's Hello (or Watch) is sent: until then only [`allowed_before_hello`] goes out
    /// on it. A held crossing keeps `ready` while the link connects, so this is what holds back
    /// the frame's Poses and Views.
    greeted: bool,
    /// (tests) what `send` took in, in order, whether or not a link was open to take it
    #[cfg(test)]
    sent: std::sync::Mutex<Vec<Vec<u8>>>,
    dirty: HashSet<ChunkKey>,
    /// Each chunk's sky and block light (protocol 18, docs/design/light.md section 2.7). A chunk
    /// with no entry reads **open** (sky 15, block 0), which is what the server serves while its
    /// pass has not landed, and what it sends nothing for (world.rs's `chunk_light_message`). An
    /// entry goes when its chunk goes.
    /// (shared, so a mesh job takes a chunk's light without copying it)
    light: HashMap<ChunkKey, std::sync::Arc<vox_core::light::ChunkLight>>,
    /// the load of packs in progress, if any
    pack_job: Option<PackJob>,
    /// the packs `Blocks` is built for (none: the base set)
    pack_active: Option<ActivePacks>,
    /// a Welcome came while `Blocks` holds a pack world's blocks: the base set goes back before
    /// the first chunk unless a `Packs` says otherwise
    pack_stale: bool,
    /// what the link said while a load of packs held it back, in order
    deferred: Vec<Incoming>,
    /// the order `remesh` meshes `dirty` in (kept here, not in a system's `Local`, so a reset
    /// of `dirty` in `welcome` also resets it)
    remesh: chunks::RemeshQueue,
    /// the mesh entity of each chunk that has faces (a chunk whose mesh came out with none has no
    /// entry: see `faces_or_job`)
    meshes: HashMap<ChunkKey, Entity>,
    /// chunks dropped past the view (`stream`) whose meshes `remesh` takes away first, ahead of
    /// any meshing, rather than in the queue's nearest-first order (they are the farthest)
    dropped: Vec<ChunkKey>,
    /// `world:` commands from the control page
    pub cmds: Vec<String>,
    hotbar: Vec<u16>,
    pub slot: usize,
    /// a prop in your hand instead of the slot's block; taking a block puts it away
    pub hand_prop: Option<HandProp>,
    /// the next request number for a prop from your hand
    hand_req: u32,
    walker: Option<Entity>,
    hud: Option<Entity>,
    /// lamps and fires (confirmed), for lighting the nearest
    pub lights: HashMap<[i32; 3], LightKind>,
    lamp_id: u16,
    fire_id: u16,
    /// by server id: water, fire and the like, which you walk through
    liquid: Vec<bool>,
    /// by server id: a water block's level, 1 to 8 (8 for the source `water`), 0 for not water
    /// (docs/design/water.md section 7); the mesher and the underwater tests read it
    water_level: Vec<u8>,
    /// the world's settings (its sky, its time), until the sky takes them
    settings: Option<serde_json::Value>,
    /// the settings as last applied (Welcome, or a live change), through `settings_key`: a
    /// Settings entity that matches this is not applied again
    settings_seen: Option<serde_json::Value>,
    /// a Limbo's respawn timing, from its settings (set in `apply_settings`); None outside a Limbo
    pub limbo: Option<LimboWait>,
    /// `world:time:` and `world:clouds:` for the sky
    pub sky_cmds: Vec<(String, String)>,
    /// the time of day (kept here for the state page)
    pub hours: f32,
    /// the air: from the server's keyframes, simulated here in between
    pub weather: Option<Weather>,
    weather_acc: f32,
    /// a copy of the weather being stepped on a worker thread (desktop), so a step (a couple of
    /// milliseconds) never holds up a frame; dropped (and so cancelled) when the weather is
    /// replaced
    #[cfg(not(target_arch = "wasm32"))]
    weather_task: Option<bevy::tasks::Task<Weather>>,
    /// an endless floor: everything below this block height is solid (the void)
    pub floor: Option<i32>,
    /// the editor's layer slice: cells above this block height are ignored by pointer rays (the
    /// pick and the cursor's ray); None outside the slice. Physics does not read it.
    pub pick_top: Option<i32>,
    // ---- the camera
    pub cam_mode: CamMode,
    /// how far the Diablo camera stands back, m (wanted and now)
    pub zoom: f32,
    zoom_now: f32,
    /// what the camera follows (smoothed), m
    focus: Option<Vec3>,
    pub shots: Vec<Shot>,
    /// the fixed shot in use (by `world:camera:fixed:<name>` or by being in its zone)
    pub shot: Option<usize>,
    forced_shot: Option<usize>,
    /// 0 = the follow camera, 1 = the fixed shot
    shot_blend: f32,
    /// the last shot used (blending out of it)
    last_shot: Option<usize>,
    /// where the camera is and which way it looks (last frame), m
    cam_at: Vec3,
    cam_dir: Vec3,
    /// which way "forward" is for walking, held while you keep walking through a camera change
    move_yaw: Option<f32>,
    /// walking to a point (clicked), in blocks
    goal: Option<Vec3>,
    /// the ray under the mouse (blocks), from the last camera
    pick: Option<(Vec3, Vec3)>,
    pub body: Body,
    spawn: [f32; 3],
    vy: f32,
    /// how fast you moved last frame, blocks a second (sent with a crossing)
    velocity: [f32; 3],
    /// chunks of full detail round you to ask the world for (from the device's profile)
    pub stream_radius: u16,
    /// the chunk the last view was centred on (None: none sent on this connection yet)
    last_view: Option<ChunkKey>,
    /// the editor view's focus (blocks) while the editor view is active: the view streams round
    /// it, not the body. None follows the body. Set by `editor::view` each frame, so the chunks
    /// you are looking at arrive while you orbit the far side of a plot.
    pub view_from: Option<[f32; 3]>,
    /// the radius this world granted (from its welcome): chunks are dropped where it forgets them
    pub granted_radius: Option<u16>,
    /// the rings this world granted (from its welcome): the far field asks for no more
    granted_rings: Option<u8>,
    /// the far field's tiles (the coarser rings), kept until the memory budget is full
    pub far: FarStore,
    /// coarser rings to ask for, and kilobits a second of them (0 when the far field is off)
    pub far_rings: u8,
    pub far_budget_kbps: u32,
    /// what each doorway here shows about where it leads, as the world last said (by name)
    pub door_states: HashMap<String, vox_core::travel::DoorState>,
    /// the doorway asked to go through, while its answer is awaited
    asked_door: Option<String>,
    /// which way the character faces, and the camera's turn and tilt (radians)
    yaw: f32,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub fly: bool,
    pub grounded: bool,
    /// the mouse is captured for looking (behind camera); the editor's pick reads it
    pub(crate) captured: bool,
    pub target: Option<Hit>,
    moving: bool,
    others: HashMap<u32, Other>,
    rig: Option<(Entity, Rig)>,
    started: Instant,
    last_pose: f64,
    pub edits: u64,
    pub refused: u64,
    notice: Option<(String, f64)>,
    /// when the last "moved back" notice was shown (`corrected`), on [`WorldClient::now`]'s clock
    corrected_note_at: f64,
    /// when this client last asked to respawn (`respawn`), for `corrected`
    respawn_asked_at: f64,
    /// a scripted walk (automation): stick direction until a time, and a jump to make
    auto: Option<(Vec2, f64)>,
    auto_jump: bool,
    // ---- portals
    /// this world's portals (from its settings), and a number that changes with each world
    pub portals: Vec<crate::portals::PortalDef>,
    /// on a tile of an atlas: the edges that lead on to the next tile (`east`, `west`, `south`,
    /// `north`), and `down` in a world whose settings name a way down (orbit's descent); walking up
    /// to one asks the world the way (`edge:<name>`)
    pub edges: Vec<String>,
    /// what the biome you're in does to the air where you stand: °C and humidity added
    /// (`crate::biomes`, set every frame; 0 where a world has no biomes)
    pub biome_shift: [f32; 2],
    /// this world's biomes: where they come from (its settings: an atlas tile's map, or one
    /// biome for a hand-built world, kept when the sky takes the settings) and the biomes
    /// painted over it (its `BiomePaint` entities, kept up by `crate::biomes::paint`)
    pub biomes: vox_core::biome::Lookup,
    pub portals_gen: u32,
    /// where the last arrival put you, until its doorway step is done or you have walked off:
    /// the step needs this world's portals, which can come after the Welcome (`step_out_after_arrival`)
    pub(crate) arrived_at: Option<[f32; 3]>,
    /// where to come out in the next world (going through a portal)
    arrival: Option<Arrival>,
    /// on the way to another world: the one you came from, when you left and where you stood
    /// (to go back to if the way turns out to be closed)
    travel: Option<(String, f64, [f32; 3])>,
    /// `travel`, kept past the new world's Welcome until it says Ready: its `Packs` come after
    /// the Welcome, and one that can't be had must still turn the trip back (`refuse_world`)
    back: Option<(String, f64, [f32; 3])>,
    /// a trip asked for and not yet answered: the arrival worked out here (the world's answer
    /// says where exactly) and when it was asked
    asked: Option<(Arrival, f64)>,
    /// the ticket for the world being travelled to: sent with the next hello only (it's good
    /// for that world, once)
    ticket: Option<String>,
    /// `world:portal:<name>`: go through that portal now
    pub portal_go: Option<String>,
    /// watching, not playing (the front page's live view): no avatar, no input, no HUD, and a
    /// camera that drifts round the spawn on its own
    pub watch: bool,
    /// voice packets from the server, for the voice plugin to play (see [`crate::voice::plugin`])
    pub(crate) voice_in: Vec<(u32, VoicePacket)>,
    /// how far nearby voice carries in this world, blocks (the server's `--voice-radius`, sent
    /// with the world's settings)
    pub voice_radius: f32,
    /// the player's rights here, as the server last said (`ToClient::Rights`, protocol 14). None until
    /// it says, and again after a new connection or world: the editor's previews judge with it (see
    /// [`WorldClient::judge_as`]).
    pub rights: Option<Rights>,
    /// this player's hearts, as the server last said (`ToClient::Health`, protocol 18): half-hearts
    /// left and the most. None until it says, and again after a new connection or world, and never
    /// set in a world with damage off (health.md section g)
    pub health: Option<(u8, u8)>,
    /// whether this world has damage on (its settings' `"damage": true`, `apply_settings`): flight is
    /// off here (`controls::fly_allowed`), as the server cannot tell a flight from a fall
    pub damage: bool,
    /// the world a Prepare named, watched ahead of the crossing (at most one)
    pub(crate) prepared: Option<Prepared>,
    /// set from a Travel to the world's Welcome when the scene on screen is kept through it
    crossing: Option<Crossing>,
    /// what the link did this second, for the session record (see [`LinkStats`])
    pub stats: LinkStats,
}

/// The editing rights the server gave this player (`ToClient::Rights`): whether they may edit any
/// box (`editor`), and their plots. The server never sends account numbers, so `mine` says the
/// player builds in a plot (see [`ME`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Rights {
    pub editor: bool,
    pub plots: Vec<vox_core::wire::PlotRect>,
}

/// The account the client judges its own edits as. The server never sends account numbers, so
/// this stands in for the player's: a plot the server says is theirs (`mine`) is judged as built in
/// by `ME`. The server stamps the real owner and makes the real call.
pub const ME: u64 = 1;

/// Coming out of a portal: where you stand (blocks) and which way you and the camera face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub cam_yaw: f32,
    pub zoom: f32,
    pub move_yaw: Option<f32>,
    /// still falling (or rising) as you were, blocks a second (ADR 0004)
    pub vy: f32,
}

impl Default for WorldClient {
    fn default() -> Self {
        WorldClient {
            url: None,
            falling: Falling::default(),
            name: String::new(),
            token: None,
            token_host: None,
            link: None,
            status: String::new(),
            you: None,
            world: String::new(),
            view: View::default(),
            names: Vec::new(),
            remap: Default::default(),
            missing: 1,
            block_size: vox_core::BLOCK_M,
            ready: false,
            greeted: false,
            redial_at: None,
            redials: 0,
            connected_at: None,
            no_ready_seen: 0.0,
            #[cfg(test)]
            sent: std::sync::Mutex::new(Vec::new()),
            dirty: HashSet::new(),
            pack_job: None,
            pack_active: None,
            pack_stale: false,
            deferred: Vec::new(),
            remesh: chunks::RemeshQueue::default(),
            meshes: HashMap::new(),
            dropped: Vec::new(),
            cmds: Vec::new(),
            hotbar: Vec::new(),
            slot: 0,
            hand_prop: None,
            hand_req: HAND_REQUESTS,
            walker: None,
            hud: None,
            lights: HashMap::new(),
            lamp_id: 0,
            fire_id: 0,
            settings: None,
            settings_seen: None,
            limbo: None,
            liquid: Vec::new(),
            water_level: Vec::new(),
            sky_cmds: Vec::new(),
            hours: 0.0,
            weather: None,
            weather_acc: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            weather_task: None,
            floor: None,
            pick_top: None,
            cam_mode: CamMode::First,
            zoom: 13.0,
            zoom_now: 13.0,
            focus: None,
            shots: Vec::new(),
            shot: None,
            forced_shot: None,
            shot_blend: 0.0,
            last_shot: None,
            cam_at: Vec3::ZERO,
            cam_dir: Vec3::NEG_Z,
            move_yaw: None,
            goal: None,
            pick: None,
            body: Body { pos: [0.5, 0.0, 0.5], half: HALF_WIDTH, height: HEIGHT },
            spawn: [0.5, 0.0, 0.5],
            vy: 0.0,
            velocity: [0.0; 3],
            door_states: HashMap::new(),
            light: HashMap::new(),
            stream_radius: stream_radius(crate::detail::Detail::default().view_m),
            last_view: None,
            view_from: None,
            granted_radius: None,
            granted_rings: None,
            far: FarStore::default(),
            far_rings: 0,
            far_budget_kbps: 0,
            asked_door: None,
            yaw: 0.0,
            cam_yaw: 0.0,
            cam_pitch: -0.25,
            fly: false,
            grounded: false,
            captured: false,
            target: None,
            moving: false,
            others: HashMap::new(),
            rig: None,
            started: Instant::now(),
            last_pose: 0.0,
            edits: 0,
            refused: 0,
            notice: None,
            corrected_note_at: f64::NEG_INFINITY,
            respawn_asked_at: f64::NEG_INFINITY,
            auto: None,
            auto_jump: false,
            portals: Vec::new(),
            edges: Vec::new(),
            biome_shift: [0.0, 0.0],
            biomes: vox_core::biome::Lookup::default(),
            portals_gen: 0,
            arrived_at: None,
            arrival: None,
            travel: None,
            back: None,
            asked: None,
            ticket: None,
            portal_go: None,
            watch: false,
            voice_in: Vec::new(),
            voice_radius: crate::voice::plugin::NEARBY_RADIUS,
            rights: None,
            health: None,
            damage: false,
            prepared: None,
            crossing: None,
            stats: LinkStats::default(),
        }
    }
}

impl WorldClient {
    pub fn new(url: Option<String>, name: String) -> Self {
        let token = std::env::args()
            .skip_while(|a| a != "--token")
            .nth(1)
            .or_else(|| std::env::var("VOX_TOKEN").ok())
            .filter(|t| !t.trim().is_empty());
        let url = url.map(|u| ws_url(&u));
        let token_host = url.as_deref().map(url_host);
        WorldClient { url, name, token, token_host, ..default() }
    }

    /// Watch instead of play: see [`WorldClient::watch`].
    pub fn watching(mut self, watch: bool) -> Self {
        self.watch = watch;
        self
    }

    /// With a sign-in token (for worlds that ask for one). `None` keeps the token from the
    /// command line or `VOX_TOKEN` that [`WorldClient::new`] read.
    pub fn with_token(mut self, token: Option<String>) -> Self {
        if token.is_some() {
            self.token = token;
        }
        self
    }

    /// The token the start chose, exactly: `None` means none. Unlike [`WorldClient::with_token`],
    /// this drops the one [`WorldClient::new`] read from the environment, so a launch code the
    /// client refused as expired (`launch::first_good`) is not sent to the world.
    pub fn with_start_token(mut self, token: Option<String>) -> Self {
        self.token = token;
        self
    }

    pub fn active(&self) -> bool {
        self.url.is_some()
    }

    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Notes a session event for the performance record (`kind` is a kebab name of
    /// `vox_support::perf::EventKind`). The text is kept as given; the record scrubs it when it
    /// drains the event, so a path or a token never reaches a file.
    pub(crate) fn stat_event(&mut self, kind: &'static str, text: impl Into<String>) {
        let t = self.now();
        if self.stats.events.len() >= STAT_EVENTS_MOST {
            self.stats.events.remove(0);
        }
        self.stats.events.push((t, kind, text.into()));
    }

    /// Asks the world to respawn you (ADR 0008): from Limbo once its wait has passed, or from any
    /// other world to Limbo. The world refuses one that comes too soon.
    pub fn respawn(&mut self) {
        // a dead link (a goodbye, or a close, or a redial pending) can't carry it: rejoin instead,
        // and `receive` connects again to the same url on its next pass
        // (not a refused crossing: `travel_check` turns that back on its "Can't reach" status)
        if self.link.is_none() && self.travel.is_none() {
            crate::note!("[world] rejoining {} after a dead link", self.world);
            self.redial_at = None;
            self.redials = 0;
            self.status.clear();
            return;
        }
        self.respawn_asked_at = self.now();
        self.stat_event("respawn", "");
        self.send(&ToServer::Respawn);
    }

    /// The far end's Bye (`ToClient::Bye`). A crossing keeps its own rule (`travel_check` turns the
    /// trip back on "Can't reach"). Otherwise the link is gone: a final reason is shown and the
    /// client stays, and a retryable one schedules a redial ([`WorldClient::schedule_redial`]).
    pub(super) fn on_bye(&mut self, why: String) {
        self.stat_event("bye", why.clone());
        if self.travel.is_some() {
            self.status = format!("Can't reach the world: {why}");
            self.ready = false;
            return;
        }
        self.link = None;
        self.greeted = false;
        self.connected_at = None;
        self.ready = false;
        // what that socket said and the load it started are of no use to the next one
        self.pack_reset();
        if bye_is_final(&why) {
            self.redial_at = None;
            self.status = why;
        } else {
            self.schedule_redial(&why);
        }
    }

    /// The link ended after the far end's goodbye ("Closed", from vox-link and the browser). The
    /// Bye before it has normally dropped the link already, so this acts only on a link still up.
    pub(super) fn link_closed(&mut self) {
        if self.link.is_none() {
            return;
        }
        self.link = None;
        self.greeted = false;
        self.connected_at = None;
        if !self.crossing_scene() {
            self.ready = false;
        }
        if self.travel.is_some() {
            // as a drop during a crossing: `travel_check` turns back on "Reconnecting"
            if !self.status.starts_with("Can't reach") {
                self.status = "Reconnecting".into();
            }
        } else {
            self.pack_reset();
            self.schedule_redial("the connection closed");
        }
    }

    /// Schedules the next redial: [`REDIAL_FIRST_S`] doubled for each redial already tried in a
    /// row. After [`REDIAL_MOST`] of them the status says why, and nothing is scheduled.
    fn schedule_redial(&mut self, why: &str) {
        if self.redials >= REDIAL_MOST {
            self.redial_at = None;
            self.status = format!("Lost the world: {why}");
            return;
        }
        let wait = REDIAL_FIRST_S * f64::from(1u32 << self.redials);
        self.redial_at = Some(self.now() + wait);
        self.redials += 1;
        self.status = "Reconnecting".into();
    }

    /// The world said Ready: the link works, so the next lost link starts its redials afresh.
    pub(super) fn came_up(&mut self) {
        self.redials = 0;
        self.connected_at = None;
    }

    /// A connected link that has had no Ready for [`NO_READY_S`] (and no pack load running, which
    /// has its own time) is dropped and joined again, through the same redial cap as a lost link.
    /// Its input is off until Ready (`controls`), so it would otherwise stay frozen. A crossing is
    /// `travel_check`'s: it turns the trip back.
    pub(super) fn no_ready_check(&mut self, now: f64) {
        let gap = now - self.no_ready_seen;
        self.no_ready_seen = now;
        let Some(mut t) = self.connected_at else { return };
        if gap > NO_READY_GAP_S {
            t = now;
            self.connected_at = Some(now);
        }
        if self.link.is_none() || self.ready || now - t <= NO_READY_S || self.pack_job.is_some() {
            return;
        }
        if self.travel.is_some() {
            return;
        }
        self.link = None;
        self.greeted = false;
        self.connected_at = None;
        self.pack_reset();
        // welcomed after a portal but never ready: go back the way a refused world does
        // (`refuse_world`), so `travel_check` turns the trip round instead of losing the way back
        if let Some(back) = self.back.take() {
            crate::note!("[world] no Ready from {} in {NO_READY_S} s: going back", self.world);
            self.travel = Some(back);
            self.status = "Can't reach the world: no answer".into();
            return;
        }
        crate::note!("[world] no Ready from {} in {NO_READY_S} s: joining again", self.world);
        self.schedule_redial("no answer");
        if self.redial_at.is_some() {
            self.notice("The world did not answer: joining again");
        }
    }

    /// Uses the prop you aim at (`ToServer::Use`, scripting.md): the world checks it is within reach
    /// and raises its triggers' `use` events. The caller sends it once per press, never on a repeat.
    pub fn use_prop(&self, prop: vox_core::entity::EntityId) {
        self.send(&ToServer::Use { prop });
    }

    fn send(&self, m: &ToServer) {
        if !self.may_send(m) {
            return;
        }
        #[cfg(test)]
        self.sent.lock().unwrap_or_else(|e| e.into_inner()).push(wire::encode(m));
        if let Some(l) = &self.link {
            l.send(wire::encode(m));
        }
    }

    /// Whether `m` may go out on the link now: anything once it is greeted, else only what
    /// [`allowed_before_hello`] lets through.
    fn may_send(&self, m: &ToServer) -> bool {
        self.greeted || allowed_before_hello(m)
    }

    /// Sends one packet of your voice to the world (the caller checks [`Self::voice_ready`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn send_voice(&self, p: VoicePacket) {
        self.send(&ToServer::Voice(p));
    }

    /// The link is up and you are in the world, so voice can be sent.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn voice_ready(&self) -> bool {
        // (a watcher is not a player: the server would drop its voice and disconnect it)
        self.ready && self.link.is_some() && !self.watch
    }

    /// In a world with every chunk that has arrived drawn (nothing waiting to be meshed): what
    /// a screenshot waits for, as meshing a big world takes many frames on a slow renderer.
    pub fn settled(&self) -> bool {
        self.ready && self.dirty.is_empty() && self.remesh.idle()
    }

    /// New air (a keyframe from the server, or none in a new world). A step still running on
    /// the old air is dropped, so it can't come back over this.
    pub(crate) fn set_weather(&mut self, wx: Option<Weather>) {
        self.weather = wx;
        self.weather_acc = 0.0;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.weather_task = None;
        }
    }

    /// Where you stand (blocks, feet) and which way the camera faces (`cam_yaw`, the
    /// -Z-forward convention [`crate::voice::mix`] uses; the character's own `yaw` is the
    /// model's +Z convention and lags the view in third person).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn listener(&self) -> ([f32; 3], f32) {
        (self.body.pos, self.cam_yaw)
    }

    /// Where a player was last seen (blocks, feet), from their newest pose. Poses carry
    /// metres, so this divides by the block size to match [`WorldClient::listener`].
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn place_of(&self, player: u32) -> Option<[f32; 3]> {
        let size = if self.block_size > 0.0 { self.block_size } else { vox_core::BLOCK_M };
        self.others.get(&player)?.places.back().map(|(_, at, _)| (*at / size).to_array())
    }

    /// Queues a voice packet from the server. The oldest go first when the queue is full.
    pub(crate) fn push_voice(&mut self, player: u32, packet: VoicePacket) {
        if self.voice_in.len() >= voice::plugin::VOICE_QUEUE_MAX {
            self.voice_in.remove(0);
        }
        self.voice_in.push((player, packet));
    }

    pub fn notice(&mut self, s: impl Into<String>) {
        let at = self.now();
        self.notice = Some((s.into(), at));
    }

    /// The server puts you at `at` (blocks, feet): `ToClient::Correct`. Mostly a refused move
    /// (the move check), but the same message also carries a death or a respawn in a world with
    /// no Limbo, and a script's teleport; it has no reason in it (protocol 18). Every one is
    /// logged. The player is told "moved back" at most once every [`CORRECT_NOTE_EVERY_S`], and
    /// not when they have just died or asked to respawn (the health and the ask say why).
    pub(super) fn corrected(&mut self, at: [f32; 3], now: f64) {
        // a place that is not a number would put the body nowhere: keep where you are
        if !at.iter().all(|v| v.is_finite()) {
            return;
        }
        let from = self.body.pos;
        let d = from.iter().zip(at.iter()).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt();
        self.stat_event("correction", format!("{d:.1} blocks"));
        self.body.pos = at;
        self.vy = 0.0;
        self.goal = None;
        crate::note!("[world] moved {d:.1} blocks by the server");
        let dead = matches!(self.health, Some((0, _)));
        let asked = now - self.respawn_asked_at < RESPAWN_ASK_S;
        if !dead && !asked && now - self.corrected_note_at >= CORRECT_NOTE_EVERY_S {
            self.corrected_note_at = now;
            self.notice("Moved back: the world did not accept that move");
        }
    }

    /// This app's palette id for a server block id.
    fn local(&self, id: u16) -> u16 {
        if id == 0 { 0 } else { self.remap.get(id as usize).copied().unwrap_or(self.missing) }
    }

    /// This app's palette id for a server block id (public for the far field's colour table).
    pub fn local_id(&self, id: u16) -> u16 {
        self.local(id)
    }

    /// The world's settings, once, when they've just arrived.
    pub fn take_settings(&mut self) -> Option<serde_json::Value> {
        self.settings.take()
    }

    /// The world's settings, changed while you are in it: the outdoors system applies them
    /// as it does on joining (it takes them with [`Self::take_settings`]).
    pub fn set_settings(&mut self, s: serde_json::Value) {
        self.biomes.source = vox_core::biome::Source::from_settings(&s);
        self.settings = Some(s);
    }

    /// Applies a world's settings: the endless floor, the fixed cameras, the block bar and
    /// voice range. On joining (`join`) it also sets the camera's starting angle and zoom. A
    /// live change leaves the camera where you have it, and keeps the hotbar slot in range.
    pub fn apply_settings(&mut self, set: &serde_json::Value, join: bool) {
        self.falling = Falling::from_settings(set);
        self.damage = vox_core::health::damage_on(set);
        // a live change that keeps the same respawn timing keeps the time you arrived
        let kept = self.limbo.filter(|_| !join);
        self.limbo = LimboWait::from_settings(set, self.now()).map(|fresh| match kept {
            Some(old) if old.wait_s == fresh.wait_s && old.auto_s == fresh.auto_s => old,
            _ => fresh,
        });
        self.floor = set.get("floor").and_then(|v| v.as_i64()).map(|f| f as i32);
        self.shots = set
            .get("cameras")
            .and_then(|v| v.as_array())
            .map(|l| l.iter().filter_map(Shot::from_json).collect())
            .unwrap_or_default();
        // the last world's shots are gone; a live change may also have shortened the list
        self.shot = None;
        self.last_shot = None;
        self.forced_shot = None;
        if join {
            self.shot_blend = 0.0;
        }
        if join || set.get("voice_radius").is_some() {
            self.voice_radius = crate::voice::plugin::radius_from(set.get("voice_radius"));
        }
        if join && let Some(c) = set.get("camera") {
            if let Some(y) = c.get("yaw").and_then(|v| v.as_f64()) {
                self.cam_yaw = (y as f32).to_radians();
            }
            if let Some(p) = c.get("pitch").and_then(|v| v.as_f64()).filter(|p| p.is_finite()) {
                self.cam_pitch = (p as f32).to_radians().clamp(-1.45, 1.3);
            }
            if let Some(z) = c.get("zoom").and_then(|v| v.as_f64()) {
                self.zoom = (z as f32).clamp(4.0, 45.0);
                self.zoom_now = self.zoom;
            }
        }
        // a world may choose its own block bar
        let names: Vec<String> = set
            .get("hotbar")
            .and_then(|v| v.as_array())
            .map(|l| l.iter().filter_map(|n| n.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let ids: Vec<u16> = names.iter().filter_map(|n| self.block_id(n)).take(9).collect();
        if !ids.is_empty() {
            self.hotbar = ids;
            if join {
                self.slot = 0;
            }
        }
        self.slot = self.slot.min(self.hotbar.len().saturating_sub(1));
    }

    /// A Settings entity changed while you are in the world. Applied unless it matches what
    /// you have (`settings_key`), which is what a world's Welcome already gave you. Returns
    /// whether it was applied.
    pub fn apply_live_settings(&mut self, new: serde_json::Value) -> bool {
        let key = settings_key(&new);
        if self.settings_seen.as_ref() == Some(&key) {
            return false;
        }
        self.apply_settings(&new, false);
        self.set_settings(new);
        self.settings_seen = Some(key);
        true
    }

    fn light_kind(&self, id: u16) -> Option<LightKind> {
        if id == 0 {
            None
        } else if id == self.lamp_id {
            Some(LightKind::Lamp)
        } else if id == self.fire_id {
            Some(LightKind::Fire)
        } else {
            None
        }
    }

    pub fn block_size(&self) -> f32 {
        self.block_size
    }

    /// Where you'd come out after turning by `turn` (radians) and moving to `pos` (blocks):
    /// everything about the view turned with you, so walking on carries on the same way.
    pub fn arrival(&self, pos: [f32; 3], turn: f32) -> Arrival {
        Arrival {
            pos,
            yaw: self.yaw + turn,
            cam_yaw: self.cam_yaw + turn,
            zoom: self.zoom,
            move_yaw: self.move_yaw.map(|y| y + turn),
            vy: self.vy,
        }
    }

    /// Step out of a portal in this world, facing away from the doorway you came out of (so
    /// the world is in front of you and walking on doesn't take you straight back).
    pub fn arrive(&mut self, a: Arrival) {
        self.body.pos = a.pos;
        self.vy = if a.vy.is_finite() { a.vy } else { 0.0 };
        self.yaw = a.yaw;
        self.cam_yaw = a.cam_yaw;
        self.zoom = a.zoom;
        self.zoom_now = a.zoom;
        self.move_yaw = a.move_yaw;
        self.arrived_at = Some(a.pos);
        if let Some(away) = away_from_doorway(&self.portals, Vec3::from(a.pos), a.cam_yaw) {
            self.cam_yaw = away;
            self.yaw = away + std::f32::consts::PI;
            // still walking: on, away from it
            self.move_yaw = a.move_yaw.map(|_| away);
            self.arrived_at = None;
        }
        // the place you were walking to is in the world you left
        if self.goal.is_some() {
            self.goal = None;
        }
        self.focus = None;
    }

    /// The doorway step for an arrival whose portals came after its Welcome (`arrive` found none
    /// then): once they are known, step out of the doorway you stand in onto the side you face
    /// (`step_out`). The facing stays. Only while you are still where you came out; after that you
    /// walk on as you are.
    pub(crate) fn step_out_after_arrival(&mut self) {
        let Some(at) = self.arrived_at.take() else { return };
        let pos = self.body.pos;
        // 1 m: a walk away from the sill is not the arrival any more
        if (pos[0] - at[0]).hypot(pos[2] - at[2]) > vox_core::in_blocks(1.0) {
            return;
        }
        if let Some(p) = step_out(&self.portals, Vec3::from(pos), self.cam_yaw) {
            self.body.pos = p.to_array();
        }
    }

    /// Go through a portal to another world (another server): come out at `a`.
    pub fn travel(&mut self, url: &str, a: Arrival) {
        let url = ws_url(&portal_url(self.url.as_deref(), url));
        if let Some(back) = self.url.clone() {
            if self.travel.is_none() {
                self.travel = Some((back, self.now(), self.body.pos));
            }
        }
        // the path only: the host is another server's, and stays out of the log
        let path = url.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or(String::new(), |(_, p)| format!("/{p}"));
        crate::note!("[world] through a portal to {path}");
        self.stat_event("travel-start", path.clone());
        self.url = Some(url);
        self.back = None;
        self.pack_reset();
        self.link = None;
        self.greeted = false;
        self.connected_at = None;
        self.status.clear();
        // nothing goes out until the new world has said hello (a pose first would be refused); a
        // crossing that holds ground keeps you moving while the link connects
        self.ready = self.crossing.as_ref().is_some_and(|c| c.held);
        self.arrival = Some(a);
    }

    /// Into the doorway `portal` (to another world) from `side`: ask this world the way. It
    /// checks we're there and answers with where to go and a ticket for it
    /// ([`WorldClient::travelled`]). Not in a world (nothing to ask): straight there.
    pub fn through(&mut self, portal: &str, side: f32, url: &str, a: Arrival) {
        if !self.ready || self.asked.is_some() || self.travel_pending() {
            if self.link.is_none() {
                self.travel(url, a);
            }
            return;
        }
        // how we move, so the world there starts us moving the same (the world holds it to what
        // a player can do)
        let motion = vox_core::travel::Motion { velocity: self.velocity, yaw: self.yaw };
        self.send(&ToServer::Through { portal: portal.into(), side: if side < 0.0 { -1 } else { 1 }, motion });
        self.asked = Some((a, self.now()));
        self.asked_door = Some(portal.to_string());
    }

    /// The view to send: centred on where you are (or are about to arrive), the radius the device
    /// asks for, a small one when only watching.
    pub fn view_now(&self) -> vox_core::wire::View {
        // an arrival still wins: its place is where the world will put us, before the view moves
        let at = self.arrival.as_ref().map_or_else(|| self.view_from.unwrap_or(self.body.pos), |a| a.pos);
        let asked = if self.watch { WATCH_RADIUS } else { self.stream_radius };
        let radius = self.granted_radius.map_or(asked, |g| asked.min(g.max(1)));
        let rings = self.granted_rings.map_or(self.far_rings, |g| self.far_rings.min(g));
        vox_core::wire::View { centre: ChunkKey::of(at.map(|v| v.floor() as i32)), radius, rings, budget_kbps: self.far_budget_kbps }
    }

    /// A new connection: the next view goes out before the hello, and the world there says what
    /// it grants.
    pub fn forget_view(&mut self) {
        self.last_view = None;
    }

    /// The role, account and plots the editor's previews judge an edit with. With no rights from
    /// the server yet this is the Editor with no plots, as before the server spoke, so nothing is
    /// refused on a guess. With rights: a Builder unless the player may edit any box, and each plot
    /// lists [`ME`] as its builder when the server says it is theirs.
    pub fn judge_as(&self) -> (vox_core::edit::Role, Option<u64>, Vec<vox_core::edit::PlotArea>) {
        let Some(r) = &self.rights else {
            return (vox_core::edit::Role::Editor, Some(ME), Vec::new());
        };
        let role = if r.editor { vox_core::edit::Role::Editor } else { vox_core::edit::Role::Builder };
        let plots = r
            .plots
            .iter()
            .map(|p| vox_core::edit::PlotArea {
                x0: p.x0,
                z0: p.z0,
                x1: p.x1,
                z1: p.z1,
                builders: if p.mine { vec![ME] } else { Vec::new() },
            })
            .collect();
        (role, Some(ME), plots)
    }

    /// The world's welcome said what radius and rings it grants (`view_radius` and `view_rings`
    /// in its settings). A world that says neither grants what the device asks for.
    pub fn grant(&mut self, settings: &serde_json::Value) {
        let g = settings["view_radius"].as_u64().map(|r| r.min(vox_core::wire::MAX_VIEW_RADIUS as u64) as u16);
        let rings = settings["view_rings"].as_u64().map(|r| r.min(vox_core::wire::MAX_VIEW_RINGS as u64) as u8);
        if g != self.granted_radius || rings != self.granted_rings {
            self.granted_radius = g;
            self.granted_rings = rings;
            self.last_view = None;
        }
    }

    /// The rings this world granted, if it said (see [`WorldClient::grant`]).
    pub fn granted_rings(&self) -> Option<u8> {
        self.granted_rings
    }

    /// Streaming, each frame: once you are in a new chunk, the view to send the world (None while
    /// in the same one), and the chunks now past the radius and two more are dropped (their
    /// meshes go with the next remesh).
    pub fn stream(&mut self) -> Option<vox_core::wire::View> {
        let v = self.view_now();
        if self.last_view == Some(v.centre) {
            return None;
        }
        self.last_view = Some(v.centre);
        let keep = (v.radius as i64 + STREAM_KEEP_BEYOND).pow(2);
        let c = v.centre.0;
        let gone = self.view.confirmed.drop_chunks(|k| (0..3).map(|i| (k.0[i] as i64 - c[i] as i64).pow(2)).sum::<i64>() <= keep);
        // a chunk's light goes with the chunk: it is of no use without the blocks, and it is the
        // larger of the two when a chunk is dense
        for k in &gone {
            self.light.remove(k);
        }
        self.dropped.extend(gone);
        Some(v)
    }

    /// Put back at `to` (blocks) by something that won't let you on, no longer falling.
    pub fn bump(&mut self, to: [f32; 3]) {
        if to.iter().all(|v| v.is_finite()) {
            self.body.pos = to;
            self.vy = self.vy.max(0.0);
        }
    }

    /// What the doorway called `portal` shows, as the world says. A name that isn't plain or
    /// short is ignored, and past [`DOOR_STATES_MOST`] doorways new ones are.
    pub fn door_state(&mut self, portal: String, state: vox_core::travel::DoorState) {
        if portal.is_empty() || portal.chars().count() > 64 || portal.chars().any(char::is_control) {
            return;
        }
        if self.door_states.len() >= DOOR_STATES_MOST && !self.door_states.contains_key(&portal) {
            return;
        }
        self.door_states.insert(portal, state);
    }

    /// The world's answer to [`WorldClient::through`]: go to `url` with `ticket`, coming out at
    /// `arrive` (where the world there will put us), still falling as `motion` says. `frame` (how
    /// the two worlds meet) keeps the scene through the crossing (vox-81l.3): when the frame only
    /// moves the world by whole chunks, the chunks and meshes you have are moved through it and
    /// stand for the new world's until it sends its own; a world watched ahead of time
    /// ([`WorldClient::prepare`]) is your view from the first frame. A frame that isn't sane is not
    /// used. Returns what to do to the chunk meshes. `packs` are the packs the world there requires:
    /// the hop waits for them, and the scene is not carried (its ids would be the old palette's).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn travelled(
        &mut self,
        local: &crate::blocks::Palette,
        url: &str,
        ticket: Option<String>,
        arrive: [f32; 3],
        motion: vox_core::travel::Motion,
        frame: vox_core::travel::Frame,
        packs: Vec<vox_core::wire::PackSource>,
    ) -> Vec<MeshAct> {
        if !arrive.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        let frame = frame.valid().then_some(frame);
        self.asked_door = None;
        let mut a = match self.asked.take() {
            Some((a, _)) => a,
            None => self.arrival(arrive, 0.0),
        };
        a.pos = arrive;
        a.vy = motion.sane(self.block_size).velocity[1];
        // the packs the world there requires come first: the hop waits for them, and a pack that
        // can't be had leaves you here (`pack_step`)
        if !packs.is_empty() {
            if !vox_core::wire::sane_sources(&packs) {
                crate::note!("[world] a travel with a list of packs that is not sane: staying");
                self.notice("The way is closed");
                return Vec::new();
            }
            self.crossing = None;
            self.prepared = None;
            let wants = packs.iter().map(crate::packs::Want::from).collect();
            self.start_pack_job(wants, Then::Travel(Box::new((url.to_string(), ticket, a))));
            return Vec::new();
        }
        self.ticket = ticket;
        // a world prepared for another address is not the one we're crossing to
        let target = ws_url(&portal_url(self.url.as_deref(), url));
        let prepared = self.prepared.take().filter(|p| p.welcomed && p.url == target);
        let mut acts = Vec::new();
        self.crossing = None;
        if let Some(frame) = frame {
            acts = self.carry_scene(local, &frame, prepared, arrive);
        }
        self.travel(url, a);
        if self.crossing.as_ref().is_some_and(|c| c.held) {
            self.arrive_held(a);
        }
        acts
    }

    /// Carry the scene through `frame`: the old world's chunks, meshes and lights moved by whole
    /// chunks when the frame allows, the prepared world's chunks and far tiles laid over them.
    /// Sets `crossing` when anything is kept; otherwise the world is left as it was.
    fn carry_scene(&mut self, local: &crate::blocks::Palette, frame: &vox_core::travel::Frame, prepared: Option<Prepared>, arrive: [f32; 3]) -> Vec<MeshAct> {
        let shift = chunk_shift(frame);
        if shift.is_none() && prepared.is_none() {
            return Vec::new();
        }
        let old_names = self.names.clone();
        let (names, bounds) = match &prepared {
            Some(p) => (p.names.clone(), p.world.bounds),
            None => (old_names.clone(), self.view.confirmed.bounds),
        };
        let mut world = vox_core::World::new(bounds, names.len() as u16);
        let mut acts = Vec::new();
        if let Some(s) = shift {
            let table = (names != old_names).then(|| id_table(&old_names, &names, 1));
            rekey_into(&self.view.confirmed, s, table.as_deref(), &mut world);
            let by = Vec3::from(s.map(|v| (v * vox_core::CHUNK) as f32)) * self.block_size;
            // a mesh still being made was made from the old coordinates: it is made again, shifted
            let running = self.remesh.cancel();
            self.dirty.extend(running);
            let shifted = |k: ChunkKey| ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(s[i])));
            self.dropped = self.dropped.drain(..).map(shifted).collect();
            let moved: HashMap<ChunkKey, Entity> = self.meshes.drain().map(|(k, e)| (shifted(k), e)).collect();
            acts.extend(moved.values().map(|&e| MeshAct::Shift(e, by)));
            self.meshes = moved;
            let cells = s.map(|v| v.saturating_mul(vox_core::CHUNK));
            self.lights = self.lights.drain().map(|(c, k)| ([0, 1, 2].map(|i| c[i].saturating_add(cells[i])), k)).collect();
            self.dirty = self.dirty.drain().map(|k| ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(s[i])))).collect();
        } else {
            // the meshes are of the old world, in its coordinates: nothing of them can stay
            acts.extend(self.meshes.drain().map(|(_, e)| MeshAct::Despawn(e)));
            self.lights.clear();
            self.dirty.clear();
            self.dropped.clear();
        }
        self.remesh.reset();
        self.far.clear();
        if let Some(p) = prepared {
            if names != old_names {
                self.set_palette(names, local);
            }
            // the destination's own chunks replace the borrowed ground; they need meshes
            for k in p.world.keys() {
                let Some(c) = p.world.chunk(k) else { continue };
                self.note_chunk_lights(k, c);
                world.put_chunk(k, c.clone());
                if let Some(st) = p.world.states(k) {
                    world.put_states(k, st.clone());
                }
                self.dirty.insert(k);
                for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                    self.dirty.insert(ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(d[i]))));
                }
            }
            self.far = p.far;
        }
        self.view = View::new(world);
        let held = has_ground(&self.view.confirmed, arrive);
        crate::note!("[world] crossing keeps {} chunks ({})", self.view.confirmed.chunk_count(), if held { "walking on" } else { "no ground yet" });
        self.crossing = Some(Crossing { held });
        acts
    }

    /// You carry on through a crossing that holds ground: where the world will put you, the way
    /// you were facing, still moving. (Not the doorway turn-away of [`WorldClient::arrive`]: that
    /// reads the doorways of the world you left.)
    fn arrive_held(&mut self, a: Arrival) {
        self.body.pos = a.pos;
        self.vy = if a.vy.is_finite() { a.vy } else { 0.0 };
        self.yaw = a.yaw;
        self.cam_yaw = a.cam_yaw;
        self.zoom = a.zoom;
        self.zoom_now = a.zoom;
        self.move_yaw = a.move_yaw;
        self.arrived_at = Some(a.pos);
        self.goal = None;
        self.focus = None;
    }

    /// `Prepare`: a crossing is near. Open a second link to `url`, as a watcher, to stream the far
    /// side before you get there. Only while in a world, and once for each address; one at a
    /// time (a Prepare for another address replaces it).
    pub(crate) fn prepare(&mut self, url: &str, frame: vox_core::travel::Frame) {
        if !self.ready || self.watch || self.travel.is_some() || !frame.valid() {
            return;
        }
        let url = ws_url(&portal_url(self.url.as_deref(), url));
        if self.url.as_deref() == Some(url.as_str()) || self.prepared.as_ref().is_some_and(|p| p.url == url) {
            return;
        }
        // the path only, as above
        let path = url.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or(String::new(), |(_, p)| format!("/{p}"));
        crate::note!("[world] preparing {path}");
        self.prepared = Some(Prepared {
            link: open_link(url.clone()),
            url,
            frame,
            world: vox_core::World::default(),
            names: Vec::new(),
            settings: serde_json::Value::Null,
            far: FarStore::default(),
            chunks: 0,
            since: self.now(),
            welcomed: false,
        });
    }

    /// How many chunks the world prepared at `url` has sent, if one is.
    pub(crate) fn prepared_chunks(&self, url: &str) -> Option<u64> {
        self.prepared.as_ref().filter(|p| p.welcomed && p.url == url).map(|p| p.chunks)
    }

    /// The part of the world prepared at `url` inside `region` (x and z), with the ids and names it
    /// came with, and its settings: what a doorway's echo is built from. None when nothing there
    /// has blocks.
    pub(crate) fn prepared_echo(&self, url: &str, region: vox_core::Bounds) -> Option<(vox_core::World, Vec<String>, serde_json::Value)> {
        let p = self.prepared.as_ref().filter(|p| p.welcomed && p.url == url)?;
        let mut part = vox_core::World::new(p.world.bounds, p.names.len() as u16);
        let n = vox_core::CHUNK;
        for k in p.world.keys() {
            let o = k.origin();
            let inside = (0..3).step_by(2).all(|i| o[i].saturating_add(n) > region.lo[i] && o[i] < region.hi[i]);
            if let (true, Some(c)) = (inside, p.world.chunk(k)) {
                part.put_chunk(k, c.clone());
            }
        }
        (part.chunk_count() > 0).then(|| (part, p.names.clone(), p.settings.clone()))
    }

    /// Whether a portal's packs are being fetched: the trip is decided, but not started.
    pub(crate) fn travel_pending(&self) -> bool {
        matches!(&self.pack_job, Some(PackJob { then: Then::Travel(_), .. }))
    }

    /// At an edge of a tile that leads on: ask the world the way over it. Once per trip: an
    /// unanswered ask waits (see [`WorldClient::travel_check`]).
    pub fn edge_check(&mut self) {
        if self.edges.is_empty() || !self.ready || self.travel.is_some() || self.asked.is_some() {
            return;
        }
        let (b, p) = (self.view.confirmed.bounds, self.body.pos);
        let at = |e: &str| match e {
            "east" => p[0] >= b.hi[0] as f32 - vox_core::in_blocks(0.5),
            "west" => p[0] <= b.lo[0] as f32 + vox_core::in_blocks(0.5),
            "south" => p[2] >= b.hi[2] as f32 - vox_core::in_blocks(0.5),
            "north" => p[2] <= b.lo[2] as f32 + vox_core::in_blocks(0.5),
            // the bottom of a world with a way down (`"down"` in its settings), within 16 metres: a
            // fall is fast, so the ask goes out well before the bottom (the world takes it from 40)
            "down" => p[1] <= b.lo[1] as f32 + vox_core::in_blocks(16.0),
            _ => false,
        };
        if let Some(e) = self.edges.iter().find(|e| at(e)).cloned() {
            let a = self.arrival(p, 0.0);
            self.through(&format!("edge:{e}"), 1.0, "", a);
        }
    }

    /// Asked the way down and not yet answered: hold the body a block above the bottom, so it does
    /// not fall past the reset (`controls`) while the world decides. Its velocity stays, so the
    /// crossing carries on at the same speed.
    pub fn hold_for_answer(&mut self) {
        if self.asked_door.as_deref() != Some("edge:down") {
            return;
        }
        let lo = self.view.confirmed.bounds.lo[1] as f32;
        if self.body.pos[1] < lo + 1.0 {
            self.body.pos[1] = lo + 1.0;
        }
    }

    /// The way through a portal was closed (no world answered): go back where you were.
    pub fn travel_check(&mut self) {
        // asked the way and no answer: this world didn't let us through. A waking doorway holds
        // us at its sill until the world there is up (the world tells us if it gives up)
        let state = self.asked_door.as_ref().and_then(|d| self.door_states.get(d)).copied();
        let waking = state == Some(vox_core::travel::DoorState::Waking);
        let within = if waking { HELD_WITHIN } else { ASK_WITHIN };
        // the world turned us away (the doorway shows closed), or we walked off from a waking
        // one (the world stops holding us then too): no longer waiting
        let turned_away = state.is_some_and(|s| !s.lets_through() && !waking);
        // measured from the sill's middle, with the world's own reach (more for a wide doorway)
        let walked_off = waking
            && self.asked_door.as_ref().and_then(|d| self.portals.iter().find(|p| &p.name == d)).is_some_and(|p| {
                let reach = WALKED_OFF.max(p.size.x * 0.5 + vox_core::in_blocks(1.0));
                (Vec3::from(self.body.pos) - p.at).length_squared() > reach * reach
            });
        if self.asked.is_some() && (turned_away || walked_off) {
            self.asked = None;
            self.asked_door = None;
        }
        if let Some((_, at)) = self.asked
            && self.now() - at > within
        {
            self.asked = None;
            self.asked_door = None;
            if !waking {
                self.notice("The way is closed");
            }
        }
        let Some((back, at, pos)) = self.travel.clone() else { return };
        // walking on borrowed ground only so long: the new world is slow to answer, wait for it
        if self.now() - at > HELD_FOR && self.ready && self.crossing.as_ref().is_some_and(|c| c.held) {
            self.ready = false;
            if let Some(c) = self.crossing.as_mut() {
                c.held = false;
            }
        }
        // nobody there (the link says so at once), or no welcome for a long while
        let refused = self.status.starts_with("Can't reach") || self.status.starts_with("Reconnecting");
        if !refused && self.now() - at < 20.0 {
            return;
        }
        self.travel = None;
        // what was carried is of the other world; the one we go back to starts afresh
        self.crossing = None;
        let a = self.arrival(pos, 0.0);
        crate::note!("[world] the way is closed ({}): back to {back}", self.status);
        self.url = Some(back);
        self.pack_reset();
        self.link = None;
        self.greeted = false;
        self.connected_at = None;
        self.status.clear();
        self.ready = false;
        self.arrival = Some(a);
        self.notice("The way is closed");
    }

    pub fn travelling(&self) -> bool {
        self.travel.is_some()
    }

    /// Whether a way through a doorway is asked for and not yet answered, or its packs are still being
    /// fetched. A `through` now would not send a new ask (or would start a trip to no url), so a
    /// caller that needs its own ask out checks this first and then looks again after `through`.
    pub fn ask_open(&self) -> bool {
        self.asked.is_some() || self.travel_pending()
    }

    /// Solid to walk into (water and fire aren't; the endless floor is).
    pub(crate) fn stands_on(&self, c: [i32; 3]) -> bool {
        if self.floor.is_some_and(|f| c[1] < f) {
            return true;
        }
        let b = self.view.get(c);
        b != 0 && !self.liquid.get(b as usize).copied().unwrap_or(false)
    }

    /// Something the mouse or crosshair stops at (any block, or the endless floor).
    fn solid_at(&self, c: [i32; 3]) -> bool {
        self.floor.is_some_and(|f| c[1] < f) || self.view.solid(c)
    }

    /// What a pointer's ray stops at: [`WorldClient::solid_at`], except that nothing above the
    /// editor's layer slice (`pick_top`) is solid, so a pick sees the layer you are working on.
    pub fn pick_solid_at(&self, c: [i32; 3]) -> bool {
        !self.pick_top.is_some_and(|t| c[1] > t) && self.solid_at(c)
    }

    /// How the biome you're standing in changes moving (`vox_core::biome::rules`): its speed
    /// on the block under your feet, and its gravity.
    pub fn biome_rules(&self) -> vox_core::biome::Rules {
        let [x, y, z] = self.body.pos.map(|v| v.floor() as i32);
        let h = self.biomes.height(x, z).unwrap_or(y - 1);
        let Some(here) = self.biomes.at(x, z, h) else { return vox_core::biome::Rules::default() };
        let below = self.view.get([x, y - 1, z]);
        let ground = (below != 0).then(|| self.block_name(below));
        vox_core::biome::rules(here, ground)
    }

    /// The air where you are.
    pub fn air(&self) -> Option<Air> {
        let p = Vec3::from(self.body.pos) * self.block_size + Vec3::Y * 1.6;
        let [dt, dh] = self.biome_shift;
        self.weather.as_ref().map(|w| {
            let mut a = w.air(p.to_array());
            // the biome you're in: colder in the tundra, drier in the desert (where most of the
            // rain misses), wetter in a swamp
            a.temperature += dt;
            a.dew_point += dt;
            a.humidity = (a.humidity + dh).clamp(0.0, 1.3);
            a.rain *= (1.0 + 2.0 * dh).clamp(0.0, 1.5);
            a
        })
    }

    /// Ask the server to change the weather.
    fn set_climate(&mut self, c: Climate) {
        self.send(&ToServer::Climate(c));
        if let Some(w) = &mut self.weather {
            w.climate = Climate { ground: w.climate.ground, ..c.sane() };
        }
    }

    fn climate(&self) -> Climate {
        self.weather.as_ref().map_or_else(Climate::default, |w| w.climate)
    }

    pub fn block_name(&self, id: u16) -> &str {
        if id == 0 { "air" } else { self.names.get(id as usize - 1).map_or("?", |s| s.as_str()) }
    }

    fn block_id(&self, name: &str) -> Option<u16> {
        if name == "air" {
            return Some(0);
        }
        self.names.iter().position(|n| n == name).map(|i| i as u16 + 1)
    }

    /// Put `block` in your hand: its hotbar slot if it has one, else in place of the block in
    /// the current slot.
    pub fn pick_block(&mut self, block: u16) {
        if block == 0 || self.liquid.get(block as usize).copied().unwrap_or(false) {
            return;
        }
        self.hand_prop = None;
        if let Some(i) = self.hotbar.iter().position(|b| *b == block) {
            self.slot = i;
        } else if self.slot < self.hotbar.len() {
            self.hotbar[self.slot] = block;
        } else {
            self.hotbar.push(block);
            self.slot = self.hotbar.len() - 1;
        }
    }

    /// Put the prop in your hand down standing in `cell` (on the floor of it, in the middle),
    /// facing `yaw` steps. The server places it or refuses it ([`Self::hand_refused`]); the prop
    /// stays in your hand either way, for the next.
    pub fn put_prop(&mut self, cell: [i32; 3], yaw: u8) {
        let Some(hand) = &self.hand_prop else { return };
        let u = vox_core::entity::PROP_UNITS_PER_BLOCK;
        let at = [
            cell[0].saturating_mul(u).saturating_add(u / 2),
            cell[1].saturating_mul(u),
            cell[2].saturating_mul(u).saturating_add(u / 2),
        ];
        let prop = vox_core::entity::Prop { prop: hand.hash, at, yaw, variant: 0, state: 0, channel: None, text: None, owner: None };
        let id = self.hand_req;
        self.hand_req = self.hand_req.checked_add(1).unwrap_or(HAND_REQUESTS);
        self.send(&ToServer::Put { id, entity: None, expect: None, component: vox_core::entity::Component::Prop(prop) });
    }

    /// The server refused request `id`: if it was a prop from your hand, say why and return
    /// true; otherwise (the editor's) false.
    pub fn hand_refused(&mut self, id: u32, why: &vox_core::entity::EntityWhy) -> bool {
        if id < HAND_REQUESTS {
            return false;
        }
        let text: String = format!("Can't put that here: {why}").chars().filter(|c| !c.is_control()).take(120).collect();
        self.notice(text);
        true
    }

    /// Where everyone else is (blocks, feet) and their number, from their newest poses: for
    /// the emote wheel's targets.
    pub fn others_at(&self) -> Vec<(u32, Vec3)> {
        let size = if self.block_size > 0.0 { self.block_size } else { vox_core::BLOCK_M };
        self.others.iter().filter(|(_, o)| !o.ghost).filter_map(|(id, o)| o.places.back().map(|(_, at, _)| (*id, *at / size))).collect()
    }

    /// A stick's direction (x right, y up the screen) on the ground, as walking reads it: up
    /// the screen is the way the camera looks.
    pub fn ground_dir(&self, stick: Vec2) -> Vec3 {
        let d = self.cam_dir;
        let yaw = if d.x.abs() + d.z.abs() > 1e-3 { (-d.x).atan2(-d.z) } else { self.cam_yaw };
        let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        fwd * stick.y + right * stick.x
    }

    /// Turn to face `at` (blocks). Nothing when it is where you stand.
    pub fn face(&mut self, at: Vec3) {
        let (dx, dz) = (at.x - self.body.pos[0], at.z - self.body.pos[2]);
        if (dx * dx + dz * dz).is_finite() && dx * dx + dz * dz > 1e-6 {
            self.yaw = dx.atan2(dz);
        }
    }

    /// Water, lava and the like: not for holding.
    pub fn is_liquid(&self, block: u16) -> bool {
        self.liquid.get(block as usize).copied().unwrap_or(false)
    }

    /// A block's water level (docs/design/water.md section 3): 1 to 8 for flowing water, 8 for
    /// the source, 0 for anything that is not water.
    pub fn water_level(&self, block: u16) -> u8 {
        self.water_level.get(block as usize).copied().unwrap_or(0)
    }

    /// How far `eye` (in blocks) is below the surface of the water it is in, in metres; None when
    /// it is not under water (docs/design/water.md sections 7 and 8). The surface of a cell is
    /// `0.88 * level / 8` of a block above its foot, as the mesher draws it, or a full block when
    /// water stands above the cell. Only the cell the eye is in counts: a surface above the eye
    /// is air to it.
    pub fn depth_below_surface(&self, eye: Vec3) -> Option<f32> {
        let c = eye.floor();
        let at = [c.x as i32, c.y as i32, c.z as i32];
        let level = self.water_level(self.view.get(at));
        if level == 0 {
            return None;
        }
        // the same formula as `blocks::water_surface`, which is private to the mesher
        let top = if self.water_level(self.view.get([at[0], at[1] + 1, at[2]])) > 0 {
            1.0
        } else {
            0.88 * f32::from(level) / 8.0
        };
        let below = c.y + top - eye.y;
        (below > 0.0).then_some(below * vox_core::BLOCK_M)
    }

    /// The blocks in the hotbar, by slot.
    pub fn hotbar(&self) -> &[u16] {
        &self.hotbar
    }

    /// Put `block` in hotbar slot `i` (0 to 8).
    pub fn set_hotbar(&mut self, i: usize, block: u16) {
        if i >= 9 || block == 0 {
            return;
        }
        while self.hotbar.len() <= i {
            self.hotbar.push(block);
        }
        self.hotbar[i] = block;
    }

    /// Every block this world defines, by id (1 up). A hole in the merged palette (a name of
    /// `""`: an id in no required pack's range) is not a block, so every list built from this
    /// (the wheel, Inventory, the editor's lists and fills) leaves it out.
    pub fn block_ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.names.iter().enumerate().filter(|(_, n)| !n.is_empty()).map(|(i, _)| i as u16 + 1)
    }

    /// The highest id the palette runs to, holes included (0 before a Welcome): what an id must
    /// stay within, as against [`Self::block_ids`], which lists only the defined ones.
    pub fn block_span(&self) -> u16 {
        u16::try_from(self.names.len()).unwrap_or(u16::MAX)
    }

    /// Takes the world's merged names (the Welcome's base names, then each required pack's names
    /// at its offset, holes `""`: `vox_core::pack::Merged::names`) in place of the Welcome's, once
    /// `local` is the palette rebuilt for them (`blocks::Blocks::rebuild`). The block kinds,
    /// `block_ids()` and the map to this app's ids follow. Without it the Welcome's names stand.
    pub fn use_merged_names(&mut self, names: Vec<String>, local: &crate::blocks::Palette) {
        self.view.confirmed.kinds = u16::try_from(names.len()).unwrap_or(u16::MAX);
        self.remap = std::sync::Arc::new(remap_of(&names, local));
        self.liquid = liquid_of(&names, local);
        self.water_level = water_level_of(&names, local);
        self.missing = local.missing().unwrap_or(1);
        self.names = names;
    }

    pub fn selected(&self) -> u16 {
        self.hotbar.get(self.slot).copied().unwrap_or(1)
    }

    /// Everyone else in the world as (their number, their name), by name: for the voice HUD
    /// (who is speaking) and the menu's per-player mute. A witness (a ghost) is not listed: it is
    /// not a player here (witness.md section 4).
    pub fn others_named(&self) -> Vec<(u32, String)> {
        let mut v: Vec<(u32, String)> = self.others.iter().filter(|(_, o)| !o.ghost).map(|(id, o)| (*id, o.name.clone())).collect();
        v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        v
    }

    /// A test's other player, by number and name (no entity, no poses).
    #[cfg(test)]
    pub(crate) fn add_other_for_test(&mut self, player: u32, name: &str) {
        self.others.insert(player, Other { name: name.into(), entity: None, stream: Stream::default(), places: VecDeque::new(), ghost: false, offset: Vec3::ZERO });
    }

    /// A test's world with the expanded base blocks and pack `cave-stone`'s two (`rock` and `vein`,
    /// ids 2048 and 2049), its names merged as a `Packs` would leave them: the ids after the base's
    /// names and before 2048 are holes. Also the palette rebuilt for them.
    #[cfg(test)]
    pub(crate) fn merged_for_test() -> (WorldClient, crate::blocks::Palette) {
        use vox_core::pack::{PackBlocks, RangeTable, merge};
        let base = include_str!("../../../../data/blocks.json");
        let names = vox_core::palette_names_with(base, include_str!("../../../../data/shapes.json")).unwrap();
        let table = RangeTable::default().with_required(&["cave-stone"]).unwrap();
        let pack = PackBlocks::parse("cave-stone", r#"{"blocks":[{"name":"rock","top":"rock"},{"name":"vein","top":"rock"}]}"#).unwrap();
        let merged = merge(base, &names, &table, &[pack]).unwrap();
        let local = crate::blocks::Palette::merged(&merged).unwrap();
        let mut w = WorldClient::new(None, "me".into());
        w.use_merged_names(merged.names, &local);
        (w, local)
    }

    pub fn players(&self) -> Vec<String> {
        let mut v: Vec<String> = self.others.values().filter(|o| !o.ghost).map(|o| o.name.clone()).collect();
        v.sort();
        v
    }

    /// `ToClient::Joined`: a player is here. Says so, and returns the entity they replaced (if
    /// any) for the caller to despawn.
    pub(crate) fn joined(&mut self, player: u32, name: String, entity: Entity) -> Option<Entity> {
        self.notice(here_text(&name));
        let old = self.others.insert(player, Other { name, entity: Some(entity), stream: Stream::default(), places: VecDeque::new(), ghost: false, offset: Vec3::ZERO });
        old.and_then(|o| o.entity)
    }

    /// `ToClient::Left`: a player is gone. Returns their entity to despawn. A witness leaves
    /// without a word: nobody was told it came.
    pub(crate) fn left(&mut self, player: u32) -> Option<Entity> {
        let o = self.others.remove(&player)?;
        if !o.ghost {
            self.notice(format!("{} left", o.name));
        }
        o.entity
    }

    /// `ToClient::Ghost`: the player is a witness. Its "is here" notice goes, if it is still the one
    /// showing (a `Ghost` in the same batch as its `Joined` comes straight after it). Returns the
    /// entity to mark with `GhostLook`.
    pub(crate) fn ghost(&mut self, player: u32) -> Option<Entity> {
        let o = self.others.get_mut(&player)?;
        o.ghost = true;
        let here = here_text(&o.name);
        let entity = o.entity;
        if self.notice.as_ref().is_some_and(|(s, _)| *s == here) {
            self.notice = None;
        }
        entity
    }

    /// `ToClient::Elsewhere`: the player stands on the tile across an edge, `offset` blocks from
    /// this tile (protocol 18, docs/design/planet-edges.md). Their poses are placed at that offset
    /// from now on. It is kept in metres, as the poses are. An unknown player changes nothing.
    pub(crate) fn elsewhere(&mut self, player: u32, offset: [i32; 3]) {
        let size = if self.block_size > 0.0 { self.block_size } else { vox_core::BLOCK_M };
        let m = Vec3::new(offset[0] as f32, offset[1] as f32, offset[2] as f32) * size;
        if !m.is_finite() {
            return;
        }
        if let Some(o) = self.others.get_mut(&player) {
            o.offset = m;
        }
    }

    /// The light of the cell `c` (blocks): sky and block, each 0 to 15. A chunk this client has no
    /// light for is open (sky 15, block 0), as [`WorldClient::light`] says.
    pub fn light_at(&self, c: [i32; 3]) -> (u8, u8) {
        let k = ChunkKey::of(c);
        match self.light.get(&k) {
            Some(l) => l.get(vox_core::light::cell_index(c)),
            None => (15, 0),
        }
    }

    /// The light of a chunk, if this client has it (`None`: the chunk is open).
    pub fn light_of(&self, k: ChunkKey) -> Option<&vox_core::light::ChunkLight> {
        self.light.get(&k).map(|l| &**l)
    }

    /// Take a chunk's light from the server. A face reads the light of the cell in front of it, so
    /// the chunk is remeshed when it has faces, and so is each neighbour with faces whose side
    /// against this chunk now reads other light. A chunk with no faces (buried rock, most of a
    /// view) is not: light cannot give it any.
    pub(crate) fn chunk_light(&mut self, k: ChunkKey, l: vox_core::light::ChunkLight) {
        let old = self.light.insert(k, std::sync::Arc::new(l)).unwrap_or_else(|| std::sync::Arc::new(vox_core::light::ChunkLight::uniform(15, 0)));
        if self.faces_or_job(k) {
            self.dirty.insert(k);
        }
        let Some(new) = self.light.get(&k) else { return };
        let changed: Vec<ChunkKey> = chunks::SIDES
            .iter()
            .enumerate()
            .filter(|&(side, _)| chunks::side_light_differs(&old, new, side))
            .map(|(_, d)| ChunkKey([0, 1, 2].map(|i| k.0[i].saturating_add(d[i]))))
            .collect();
        for j in changed {
            if self.faces_or_job(j) {
                self.dirty.insert(j);
            }
        }
    }

    /// Whether chunk `k`'s last mesh had faces, or a mesh of it is being made: what a change of
    /// light (or a neighbour's arrival) can alter. A held chunk is always one of: waiting in
    /// `dirty`, being made, meshed with faces (`meshes`), or meshed with none.
    pub(crate) fn faces_or_job(&self, k: ChunkKey) -> bool {
        self.meshes.contains_key(&k) || self.remesh.running(k)
    }

    /// Light changes from the server, once a fill settles. A change for a chunk this client does
    /// not hold is dropped; each chunk a change moves is remeshed.
    pub(crate) fn light_changes(&mut self, changes: &[vox_core::wire::LightChange]) -> usize {
        let mut dropped = 0;
        for ch in changes {
            let k = ChunkKey::of(ch.cell);
            if self.view.confirmed.chunk(k).is_none() {
                dropped += 1;
                continue;
            }
            // a chunk with no light yet is open, so a change to it starts from open
            let l = std::sync::Arc::make_mut(self.light.entry(k).or_insert_with(|| std::sync::Arc::new(vox_core::light::ChunkLight::uniform(15, 0))));
            let i = vox_core::light::cell_index(ch.cell);
            if l.get(i) != (ch.sky, ch.block) {
                l.set(i, ch.sky, ch.block);
                // this chunk's faces, and a neighbour's on the side this cell lies against
                let mut touched = vec![k];
                for (side, d) in chunks::SIDES.iter().enumerate() {
                    if chunks::on_side(ch.cell, side) {
                        touched.push(ChunkKey([0, 1, 2].map(|a| k.0[a].saturating_add(d[a]))));
                    }
                }
                for t in touched {
                    if self.faces_or_job(t) {
                        self.dirty.insert(t);
                    }
                }
            }
        }
        dropped
    }

    /// A chunk's blocks were replaced: its light is no longer that chunk's, so it goes back to open
    /// until the server sends the new one (`broadcast_chunk` sends light only when it is current).
    pub(crate) fn chunk_replaced(&mut self, k: ChunkKey) {
        self.light.remove(&k);
    }

    fn mark(&mut self, c: [i32; 3]) {
        self.dirty.extend(ChunkKey::touched(c));
    }

    /// The meshed chunks and their mesh entities. A remesh gives a chunk a new entity, so a
    /// view of the chunk (the icicles) can tell it has changed.
    pub fn chunk_meshes(&self) -> impl Iterator<Item = (ChunkKey, Entity)> + '_ {
        self.meshes.iter().map(|(k, e)| (*k, *e))
    }

    /// Whether the body stands in the box `min..=max`: one of its cells is one the body occupies.
    /// A place there would put a block on the player, which `edit` refuses too. Only the body's
    /// few cells are tested, so a big box costs no more than a small one.
    pub fn stands_in(&self, min: [i32; 3], max: [i32; 3]) -> bool {
        self.body.blocked(&|c| (0..3).all(|i| c[i] >= min[i] && c[i] <= max[i]), self.body.pos)
    }

    /// Whether `cell` is within reach of your eye. If not, says so and returns false.
    fn reach_ok(&mut self, cell: [i32; 3]) -> bool {
        let eye = [self.body.pos[0], self.body.pos[1] + EYES, self.body.pos[2]];
        let d2: f32 = (0..3).map(|i| (cell[i] as f32 + 0.5 - eye[i]).powi(2)).sum();
        if d2 > (REACH + vox_core::in_blocks(0.25)).powi(2) {
            self.notice(Why::TooFar.to_string());
            return false;
        }
        true
    }

    /// Make an edit: shown now, sent to the server.
    fn edit(&mut self, cell: [i32; 3], block: u16) {
        if block != 0 && self.body.blocked(&|c| c == cell, self.body.pos) {
            return self.notice("You're standing there");
        }
        if !self.reach_ok(cell) {
            return;
        }
        match self.view.edit(cell, block) {
            Ok(id) => {
                self.send(&ToServer::Edit { id, cell, block });
                self.mark(cell);
                self.edits += 1;
            }
            Err(why) => self.notice(why.to_string()),
        }
    }

    /// The message that uses the block at `cell`: the server's id for the block there. None when
    /// it is out of reach (said, as an edit is) or there is no block.
    fn use_message(&mut self, cell: [i32; 3]) -> Option<ToServer> {
        if !self.reach_ok(cell) {
            return None;
        }
        let id = self.view.get(cell);
        (id != 0).then_some(ToServer::UseBlock { id, cell })
    }

    /// Use the block at `cell` (a door, a lever): sent to the server, which checks the rest.
    /// Nothing is shown here; the server's edits and states say what changed.
    pub fn use_block(&mut self, cell: [i32; 3]) {
        if let Some(m) = self.use_message(cell) {
            self.send(&m);
        }
    }

    fn connect(&mut self) {
        let Some(url) = self.url.clone() else { return };
        self.link = Some(open_link(url));
        self.greeted = false;
        self.connected_at = None;
        // a connect supersedes a redial that was waiting
        self.redial_at = None;
        self.status = "Connecting".into();
    }

    /// The lamps and fires of chunk `key` (`c`, as this world's ids say) are lights; its old ones
    /// are not.
    fn note_chunk_lights(&mut self, key: ChunkKey, c: &Chunk) {
        let o = key.origin();
        self.lights.retain(|l, _| ChunkKey::of(*l) != key);
        if c.is_empty() {
            return;
        }
        let n = vox_core::CHUNK;
        for y in 0..n {
            for z in 0..n {
                for x in 0..n {
                    let cell = [o[0] + x, o[1] + y, o[2] + z];
                    if let Some(k) = self.light_kind(c.get(cell)) {
                        self.lights.insert(cell, k);
                    }
                }
            }
        }
    }

    /// The server's block names (`palette`, id = index + 1) and what follows from them: its ids
    /// mapped to this app's palette, the block bar, the liquids.
    fn set_palette(&mut self, palette: Vec<String>, local: &crate::blocks::Palette) {
        self.remap = std::sync::Arc::new(remap_of(&palette, local));
        self.missing = local.missing().unwrap_or(1);
        self.names = palette;
        self.block_size = local.size;
        self.hotbar = HOTBAR.iter().filter_map(|n| self.block_id(n)).collect();
        for i in 1..=self.names.len() as u16 {
            if self.hotbar.len() >= 9 {
                break;
            }
            if !self.hotbar.contains(&i) {
                self.hotbar.push(i);
            }
        }
        self.slot = self.slot.min(self.hotbar.len().saturating_sub(1));
        self.lamp_id = self.block_id("lamp").unwrap_or(0);
        self.fire_id = self.block_id("fire").unwrap_or(0);
        self.liquid = liquid_of(&self.names, local);
        self.water_level = water_level_of(&self.names, local);
    }

    /// Whether a crossing is carrying the scene (set by `travelled`, until the new world's Welcome
    /// takes it with [`WorldClient::take_crossing`]).
    pub(crate) fn crossing_scene(&self) -> bool {
        self.crossing.is_some()
    }

    /// The crossing a Welcome ends: None for a world entered afresh, else whether the body was
    /// moving on held ground meanwhile.
    pub(crate) fn take_crossing(&mut self) -> Option<bool> {
        self.crossing.take().map(|c| c.held)
    }

    /// A Welcome: start over with this world. `crossing` (from [`WorldClient::take_crossing`]) says
    /// the scene was carried through a crossing: the view and its meshes stay (their ids are
    /// carried over to this world's palette), and with `Some(true)` so does the body.
    #[allow(clippy::too_many_arguments)]
    fn welcome(
        &mut self,
        you: u32,
        world: String,
        palette: Vec<String>,
        block_size: f32,
        bounds: vox_core::Bounds,
        spawn: [f32; 3],
        local: &crate::blocks::Palette,
        crossing: Option<bool>,
    ) {
        // a prop in your hand is this world's to judge; a new one starts with blocks
        self.hand_prop = None;
        // what this world's doorways show, the world says again
        self.door_states.clear();
        // the last world's rights are not this one's; the server says them again after Welcome
        self.rights = None;
        // and its hearts: the server says them again, if this world has damage
        self.health = None;
        self.you = Some(you);
        self.world = world;
        // the last world's air stays behind: this one sends its own, or has none (orbit)
        self.set_weather(None);
        if crossing.is_some() {
            // the same ground, as this world names its blocks
            if palette != self.names {
                let table = id_table(&self.names, &palette, 1);
                let mut v = vox_core::World::new(bounds, palette.len() as u16);
                rekey_into(&self.view.confirmed, [0; 3], Some(&table), &mut v);
                self.view.confirmed = v;
            }
            self.view.confirmed.bounds = bounds;
            self.view.confirmed.kinds = palette.len() as u16;
        } else {
            self.view = View::new(vox_core::World::new(bounds, palette.len() as u16));
        }
        if (block_size - local.size).abs() > 1e-4 {
            crate::note!("[world] the world's blocks are {block_size} m, this app's {} m", local.size);
        }
        self.set_palette(palette, local);
        let spawn = if spawn.iter().all(|v| v.is_finite()) { spawn } else { [0.0, 8.0, 0.0] };
        self.spawn = spawn;
        if crossing != Some(true) {
            self.body.pos = spawn;
            // start facing away from the camera, into the world
            self.yaw = std::f32::consts::PI;
            self.cam_yaw = 0.0;
            self.vy = 0.0;
        }
        self.ready = crossing == Some(true);
        if crossing.is_none() {
            self.dirty.clear();
            self.dropped.clear();
            self.remesh.reset();
            self.lights.clear();
        }
    }
}

/// A Limbo's respawn timing (ADR 0008 decisions 14 and 15): when you arrived, and the seconds from
/// then until a respawn may be asked for (`wait_s`) and until it is automatic (`auto_s`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimboWait {
    pub since: f64,
    pub wait_s: f64,
    pub auto_s: f64,
}

impl LimboWait {
    /// From a world's settings, as you arrive at `now` (in [`WorldClient::now`]'s seconds). None
    /// unless the settings say `"limbo": true`, as the server reads them. `wait_s` and `auto_s`
    /// come from `respawn` (5 and 60 when missing); a value that is not a finite, non-negative
    /// number counts as missing, as it does on the server.
    pub fn from_settings(set: &serde_json::Value, now: f64) -> Option<LimboWait> {
        if !matches!(set.get("limbo"), Some(serde_json::Value::Bool(true))) {
            return None;
        }
        let r = set.get("respawn");
        let time = |k: &str, default: f64| {
            r.and_then(|r| r.get(k))
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(default)
        };
        Some(LimboWait { since: now, wait_s: time("wait_s", 5.0), auto_s: time("auto_s", 60.0) })
    }

    /// Seconds still to wait before a respawn may be asked for, at `now`.
    pub fn wait_left(&self, now: f64) -> f64 {
        (self.wait_s - (now - self.since)).max(0.0)
    }

    /// Seconds until the respawn is automatic, at `now`.
    pub fn auto_left(&self, now: f64) -> f64 {
        (self.auto_s - (now - self.since)).max(0.0)
    }

    /// Whether a respawn may be asked for at `now`.
    pub fn may_respawn(&self, now: f64) -> bool {
        self.wait_left(now) <= 0.0
    }
}

/// The map from server ids to this app's palette ids (index 0 is air). A base name this app
/// lacks falls back to stone, as it always has. A hole, and a pack block this palette lacks, take
/// the missing block, so a pack block is never drawn as stone; stone stands in only for
/// a palette with no missing block (the base set).
fn remap_of(names: &[String], local: &crate::blocks::Palette) -> Vec<u16> {
    // one index for the whole list: `Palette::id` scans every def, and a world with packs has up
    // to about 16k names (this runs on the main thread in the browser)
    let index = local.index();
    let stone = index.get("stone").copied().unwrap_or(1);
    let missing = local.missing().unwrap_or(stone);
    let id = |n: &String| {
        if n.is_empty() {
            return missing;
        }
        index.get(n.as_str()).copied().unwrap_or(if n.contains(':') { missing } else { stone })
    };
    std::iter::once(0).chain(names.iter().map(id)).collect()
}

/// Which server ids are liquid or flame, by id (index 0 is air).
fn liquid_of(names: &[String], local: &crate::blocks::Palette) -> Vec<bool> {
    let index = local.index();
    std::iter::once(false)
        .chain(names.iter().map(|n| index.get(n.as_str()).and_then(|i| local.def(*i)).is_some_and(|d| d.liquid || d.flame)))
        .collect()
}

/// Each server id's water level, by id (index 0 is air); see [`WorldClient::water_level`].
fn water_level_of(names: &[String], local: &crate::blocks::Palette) -> Vec<u8> {
    let index = local.index();
    std::iter::once(0)
        .chain(names.iter().map(|n| index.get(n.as_str()).and_then(|i| local.def(*i)).map_or(0, crate::blocks::water_level)))
        .collect()
}

/// A world's settings as the Settings entity holds them: without the keys the server merges
/// into a Welcome's copy (`voice_radius`, `portals`), so the two compare equal when nothing
/// changed.
fn settings_key(v: &serde_json::Value) -> serde_json::Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("voice_radius");
        o.remove("portals");
    }
    v
}

/// The camera yaw (-Z forward, radians) facing straight away from the doorway `pos` (blocks)
/// is standing in or just out of, if it is at one: out of the side it's on, or, right on the
/// sill, the side `facing` (the yaw it came out with) looks to. `None` away from every doorway.
fn away_from_doorway(portals: &[crate::portals::PortalDef], pos: Vec3, facing: f32) -> Option<f32> {
    // how far out of a doorway still counts as coming out of it (blocks: 2 m)
    const NEAR: f32 = vox_core::in_blocks(2.0);
    let (p, d) = portals
        .iter()
        .filter(|p| p.within(pos))
        .map(|p| (p, p.side_of(pos)))
        .filter(|(_, d)| d.abs() <= NEAR)
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    let n = p.normal();
    let ahead = Vec3::new(-facing.sin(), 0.0, -facing.cos());
    let sign = if d.abs() > 1e-3 { d.signum() } else if ahead.dot(n) >= 0.0 { 1.0 } else { -1.0 };
    let out = n * sign;
    // -Z forward: forward is (-sin yaw, 0, -cos yaw)
    Some((-out.x).atan2(-out.z))
}

/// How far out of a doorway's plane `step_out` puts you (blocks): half a metre. The body is then
/// clearly on the side it faces, not left on the plane, where the next step would count as a
/// crossing back.
const STEP: f32 = vox_core::in_blocks(0.5);

/// Where to stand to be out of the doorway you are in, on the side you face, keeping the facing:
/// `pos` moved along the doorway's normal to `STEP` on the faced side. Only for someone in a
/// doorway's opening within 2 m of its plane (as `away_from_doorway`) and behind the plane for
/// the way they face. `None` when already out on the faced side, when facing along the plane, or
/// away from every doorway. `side_of` is the signed distance along `normal()`: positive on the
/// side the normal points to, so `want` (the sign of `ahead · normal`) is the side you face.
pub(crate) fn step_out(portals: &[crate::portals::PortalDef], pos: Vec3, facing: f32) -> Option<Vec3> {
    // how far out of a doorway still counts as coming out of it (blocks: 2 m)
    const NEAR: f32 = vox_core::in_blocks(2.0);
    let (p, side) = portals
        .iter()
        .filter(|p| p.within(pos))
        .map(|p| (p, p.side_of(pos)))
        .filter(|(_, d)| d.abs() <= NEAR)
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    let n = p.normal();
    // forward for yaw `y` is (-sin y, 0, -cos y), as in `away_from_doorway`
    let ahead = Vec3::new(-facing.sin(), 0.0, -facing.cos());
    let along = ahead.dot(n);
    if along.abs() < 1e-3 {
        return None;
    }
    let want = along.signum();
    if side * want >= STEP {
        return None;
    }
    Some(pos + n * (want * STEP - side))
}

/// The world's palette ids as this app's ids, by name, with air (0) first. A name this app does
/// not have becomes stone, so the block shows up instead of vanishing.
#[cfg(test)]
pub(crate) fn remap_palette(local: &crate::blocks::Palette, names: &[String]) -> Vec<u16> {
    remap_of(names, local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remap_palette_by_name() {
        let local = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
        // a Welcome palette in another order, with a name this app does not have
        let names: Vec<String> = ["dirt", "no-such-block", "stone", "grass"].iter().map(|s| s.to_string()).collect();
        let remap = remap_palette(&local, &names);
        let stone = local.id("stone").unwrap();
        assert_eq!(remap, vec![0, local.id("dirt").unwrap(), stone, stone, local.id("grass").unwrap()]);
        // air stays air, whatever the palette says
        assert_eq!(remap[0], 0);
    }

    /// A client with no light for a chunk reads it open, as the server serves it until its pass
    /// lands and as `chunk_light_message` relies on when it sends nothing (docs/design/light.md 2.7).
    #[test]
    fn a_chunk_with_no_light_reads_open() {
        let w = WorldClient::new(None, "test".into());
        assert_eq!(w.light_at([5, 7, 9]), (15, 0));
        assert!(w.light_of(ChunkKey::of([5, 7, 9])).is_none());
    }

    #[test]
    fn a_chunk_light_message_is_kept_and_remeshes_its_chunk() {
        let mut w = WorldClient::new(None, "test".into());
        let k = ChunkKey([0, 0, 0]);
        // a chunk with faces (one with none is not remeshed: chunks.rs's job tests)
        w.meshes.insert(k, Entity::PLACEHOLDER);
        let mut l = vox_core::light::ChunkLight::uniform(0, 0);
        l.set(vox_core::light::cell_index([1, 2, 3]), 9, 4);
        w.chunk_light(k, l);
        assert_eq!(w.light_at([1, 2, 3]), (9, 4));
        assert_eq!(w.light_at([0, 0, 0]), (0, 0), "the rest of a dark chunk stays dark");
        assert!(w.dirty.contains(&k), "the chunk is remeshed");
    }

    #[test]
    fn new_blocks_put_a_chunk_back_to_open() {
        let mut w = WorldClient::new(None, "test".into());
        let k = ChunkKey([0, 0, 0]);
        w.chunk_light(k, vox_core::light::ChunkLight::uniform(0, 0));
        assert_eq!(w.light_at([1, 1, 1]), (0, 0));
        // the server sends a chunk's light only when it is current for that version, so the light
        // this client holds is not the new blocks' light
        w.chunk_replaced(k);
        assert_eq!(w.light_at([1, 1, 1]), (15, 0));
    }

    #[test]
    fn a_light_change_for_a_chunk_this_client_hasnt_is_dropped() {
        let mut w = WorldClient::new(None, "test".into());
        let change = vox_core::wire::LightChange { cell: [1, 2, 3], sky: 4, block: 5 };
        assert_eq!(w.light_changes(&[change]), 1, "dropped: no such chunk here");
        assert!(w.dirty.is_empty());
        assert_eq!(w.light_at([1, 2, 3]), (15, 0));
    }

    #[test]
    fn respawn_limbo_wait_reads_its_settings_with_defaults() {
        let limbo = serde_json::json!({ "limbo": true, "respawn": { "wait_s": 3, "auto_s": 30 } });
        let w = LimboWait::from_settings(&limbo, 10.0).unwrap();
        assert_eq!((w.since, w.wait_s, w.auto_s), (10.0, 3.0, 30.0));
        let bare = LimboWait::from_settings(&serde_json::json!({ "limbo": true }), 0.0).unwrap();
        assert_eq!((bare.wait_s, bare.auto_s), (5.0, 60.0), "missing: the defaults");
        let bad = serde_json::json!({ "limbo": true, "respawn": { "wait_s": -1, "auto_s": "soon" } });
        let bad = LimboWait::from_settings(&bad, 0.0).unwrap();
        assert_eq!((bad.wait_s, bad.auto_s), (5.0, 60.0), "negative or not a number: the defaults");
        assert!(LimboWait::from_settings(&serde_json::json!({ "limbo": "yes" }), 0.0).is_none(), "only true is a Limbo");
        assert!(LimboWait::from_settings(&serde_json::json!({}), 0.0).is_none());
    }

    #[test]
    fn respawn_is_asked_after_the_wait_and_automatic_after_auto() {
        let w = LimboWait { since: 10.0, wait_s: 5.0, auto_s: 60.0 };
        assert!(!w.may_respawn(14.9), "too soon");
        assert!(w.may_respawn(15.0));
        assert_eq!(w.auto_left(20.0), 50.0);
        assert_eq!(w.auto_left(100.0), 0.0, "never negative");
    }

    #[test]
    fn only_the_two_server_reasons_are_retryable() {
        assert!(!bye_is_final("say hello first"));
        assert!(!bye_is_final("the world is closing"));
        assert!(bye_is_final("you joined again from another place"));
        assert!(bye_is_final("this world speaks version 18"));
        assert!(bye_is_final(""), "an empty reason is final: nothing says to try again");
        assert!(bye_is_final("the world is closing soon"), "the match is exact");
    }

    #[test]
    fn a_retryable_bye_drops_the_link_and_schedules_a_redial() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        assert!(w.link.is_some());
        let before = w.now();
        w.on_bye("say hello first".into());
        assert!(w.link.is_none() && !w.ready && !w.greeted);
        let at = w.redial_at.expect("a redial is due");
        assert!((before + REDIAL_FIRST_S..=w.now() + REDIAL_FIRST_S).contains(&at), "{at}");
        assert_eq!(w.status, "Reconnecting");
        assert_eq!(w.redials, 1);
    }

    #[test]
    fn redials_double_and_the_sixth_in_a_row_says_why_and_stays() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        for n in 0..REDIAL_MOST {
            let before = w.now();
            w.on_bye("the world is closing".into());
            let wait = w.redial_at.expect("a redial") - before;
            let want = REDIAL_FIRST_S * f64::from(1u32 << n);
            assert!((wait - want).abs() < 0.5, "redial {n} waits {wait}, want {want}");
            assert_eq!(w.redials, n + 1);
        }
        w.on_bye("the world is closing".into());
        assert!(w.redial_at.is_none(), "no redial after the last");
        assert_eq!(w.status, "Lost the world: the world is closing");
        assert!(w.link.is_none());
    }

    #[test]
    fn a_final_bye_says_why_and_does_not_redial() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        w.on_bye("you joined again from another place".into());
        assert!(w.link.is_none() && w.redial_at.is_none() && w.redials == 0);
        assert_eq!(w.status, "you joined again from another place");
    }

    #[test]
    fn a_correction_moves_the_body_and_notices_once_every_five_seconds() {
        let mut w = WorldClient::new(None, "test".into());
        w.body.pos = [10.0, 2.0, 10.0];
        w.vy = -3.0;
        w.goal = Some(Vec3::new(11.0, 2.0, 11.0));
        w.corrected([4.0, 2.0, 4.0], 100.0);
        assert_eq!(w.body.pos, [4.0, 2.0, 4.0]);
        assert_eq!((w.vy, w.goal), (0.0, None));
        let (text, _) = w.notice.take().expect("the first correction is noticed");
        assert_eq!(text, "Moved back: the world did not accept that move");

        // a second one within 5 s still moves the body, but the player is not told again
        w.corrected([3.0, 2.0, 4.0], 102.0);
        assert_eq!(w.body.pos, [3.0, 2.0, 4.0]);
        assert!(w.notice.is_none(), "no second notice within 5 s");
        w.corrected([2.0, 2.0, 4.0], 104.9);
        assert!(w.notice.is_none(), "still within 5 s of the last notice");

        // 5 s after the last notice, the next correction is noticed again
        w.corrected([1.0, 2.0, 4.0], 105.0);
        assert_eq!(w.body.pos, [1.0, 2.0, 4.0]);
        assert!(w.notice.is_some(), "noticed again after 5 s");
    }

    #[test]
    fn a_death_or_an_asked_respawn_is_not_called_a_refused_move() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.health = Some((0, 20));
        w.corrected([1.0, 2.0, 3.0], 100.0);
        assert_eq!(w.body.pos, [1.0, 2.0, 3.0]);
        assert!(w.notice.is_none(), "a death moves you without a 'moved back'");
        w.health = Some((20, 20));
        w.respawn_asked_at = 200.0;
        w.corrected([4.0, 2.0, 3.0], 201.0);
        assert!(w.notice.is_none(), "the respawn you asked for");
        w.corrected([5.0, 2.0, 3.0], 210.0);
        assert!(w.notice.is_some(), "later, a correction is a refused move again");
    }

    #[test]
    fn a_correction_to_a_place_that_is_not_a_number_changes_nothing() {
        let mut w = WorldClient::new(None, "test".into());
        w.body.pos = [1.0, 2.0, 3.0];
        w.vy = -1.0;
        w.corrected([f32::NAN, 2.0, 3.0], 50.0);
        w.corrected([1.0, f32::INFINITY, 3.0], 50.0);
        assert_eq!(w.body.pos, [1.0, 2.0, 3.0]);
        assert_eq!(w.vy, -1.0);
        assert!(w.notice.is_none(), "no notice for a refused place");
    }

    #[test]
    fn a_ready_world_starts_the_redials_afresh() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        for _ in 0..3 {
            w.on_bye("say hello first".into());
        }
        assert_eq!(w.redials, 3);
        w.came_up();
        assert_eq!(w.redials, 0);
        let before = w.now();
        w.on_bye("say hello first".into());
        let wait = w.redial_at.unwrap() - before;
        assert!((wait - REDIAL_FIRST_S).abs() < 0.5, "back to the first wait: {wait}");
    }

    #[test]
    fn respawn_on_a_dead_link_rejoins_so_connect_runs() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.on_bye("say hello first".into());
        assert!(w.link.is_none() && w.redial_at.is_some());
        w.respawn();
        assert!(w.redial_at.is_none() && w.redials == 0);
        // the same condition `receive` connects on: no link, and no status to wait on
        assert!(w.link.is_none() && w.status.is_empty());
        assert!(w.url.is_some(), "the same world's url");
        // and a final reason is cleared the same way
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.on_bye("you joined again from another place".into());
        w.respawn();
        assert!(w.status.is_empty() && w.link.is_none());
    }

    #[test]
    fn a_connected_world_that_never_says_ready_is_joined_again_after_30_s() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
        let t0 = w.connected_at.expect("Connected starts the wait");
        tick(&mut w, t0, t0 + NO_READY_S - 1.0);
        assert!(w.link.is_some(), "not yet: 29 s");
        tick(&mut w, t0 + NO_READY_S - 1.0, t0 + NO_READY_S + 1.0);
        assert!(w.link.is_none() && w.connected_at.is_none() && !w.greeted);
        assert!(w.redial_at.is_some(), "a redial is scheduled");
        assert_eq!(w.redials, 1);
        assert_eq!(w.status, "Reconnecting");
    }

    #[test]
    fn no_ready_wait_is_not_run_while_a_pack_load_or_a_crossing_holds_the_link() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
        let t0 = w.connected_at.unwrap();
        w.start_pack_job(Vec::new(), Then::Base);
        tick(&mut w, t0, t0 + NO_READY_S + 1.0);
        assert!(w.link.is_some() && w.redial_at.is_none() && w.connected_at.is_some(), "a load has its own time");
        w.pack_job = None;
        w.travel = Some(("ws://127.0.0.1:8/".into(), t0, [0.0; 3]));
        tick(&mut w, t0 + NO_READY_S + 1.0, t0 + 2.0 * NO_READY_S + 2.0);
        assert!(w.link.is_some() && w.redial_at.is_none(), "a crossing is travel_check's");
    }

    /// Runs the check once a second from `from` to `to`, as the frame loop does.
    fn tick(w: &mut WorldClient, from: f64, to: f64) {
        let mut t = from;
        while t <= to {
            w.no_ready_check(t);
            t += 1.0;
        }
    }

    #[test]
    fn a_long_pause_restarts_the_wait_and_a_welcomed_portal_trip_goes_back() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
        let t0 = w.connected_at.unwrap();
        w.no_ready_check(t0);
        // a hidden tab: no pass for 40 s; the Ready may be waiting unread, so the wait starts again
        w.no_ready_check(t0 + 40.0);
        assert!(w.link.is_some() && w.connected_at == Some(t0 + 40.0));
        // welcomed after a portal (the way back kept in `back`) and never ready: turn round
        w.back = Some(("ws://127.0.0.1:8/".into(), t0, [0.0; 3]));
        tick(&mut w, t0 + 41.0, t0 + 72.0);
        assert!(w.link.is_none() && w.travel.is_some() && w.back.is_none());
        assert!(w.status.starts_with("Can't reach") && w.redial_at.is_none(), "{}", w.status);
    }

    #[test]
    fn ready_before_30_s_clears_the_wait() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Connected".into());
        let t0 = w.connected_at.unwrap();
        w.came_up();
        assert!(w.connected_at.is_none());
        w.ready = true;
        w.no_ready_check(t0 + NO_READY_S + 1.0);
        assert!(w.link.is_some() && w.redial_at.is_none(), "no change at 31 s");
    }

    #[test]
    fn a_closed_link_redials_once_and_a_second_closed_changes_nothing() {
        let mut w = WorldClient::new(Some("ws://127.0.0.1:9/".into()), "me".into());
        w.connect();
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Closed".into());
        assert!(w.link.is_none() && !w.ready && !w.greeted);
        assert!(w.redial_at.is_some());
        assert_eq!(w.status, "Reconnecting");
        let at = w.redial_at;
        receive::on_status(&mut w, &crate::LocalAvatar::default(), "Closed".into());
        assert_eq!((w.redial_at, w.redials, w.status.as_str()), (at, 1, "Reconnecting"));
    }

    #[test]
    fn coming_out_of_a_doorway_faces_away_from_it() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let portals = crate::portals::parse(&serde_json::json!({ "portals": [
            { "name": "north", "at": [0, 0, 0], "axis": "z", "size": [4, 6], "level": "yard", "arrive": [0, 0, 0] },
            { "name": "east", "at": [20, 0, 0], "axis": "x", "size": [4, 6], "level": "sea", "arrive": [0, 0, 0] },
        ]}));
        let same = |a: f32, b: f32| ((a - b + PI).rem_euclid(2.0 * PI) - PI).abs() < 1e-4;
        // out on the +z side of a doorway across z: facing +z, whichever way you looked
        let y = away_from_doorway(&portals, Vec3::new(0.5, 0.0, 1.5), 0.3).unwrap();
        assert!(same(y, PI), "{y}");
        // out on the -z side: facing -z
        assert!(same(away_from_doorway(&portals, Vec3::new(-1.0, 0.0, -0.8), 2.0).unwrap(), 0.0));
        // a doorway across x, out on its +x side: facing +x (yaw -pi/2 with -Z forward)
        assert!(same(away_from_doorway(&portals, Vec3::new(21.0, 0.0, 0.5), 0.0).unwrap(), -FRAC_PI_2));
        // right on the sill: the side you were already looking to
        assert!(same(away_from_doorway(&portals, Vec3::new(0.0, 0.0, 0.0), PI - 0.2).unwrap(), PI));
        assert!(same(away_from_doorway(&portals, Vec3::new(0.0, 0.0, 0.0), 0.2).unwrap(), 0.0));
        // nowhere near one, or beside its frame: as you were
        assert_eq!(away_from_doorway(&portals, Vec3::new(10.0, 0.0, 10.0), 0.0), None);
        assert_eq!(away_from_doorway(&portals, Vec3::new(5.0, 0.0, 1.0), 0.0), None, "beside the opening");
    }

    #[test]
    fn step_out_moves_a_player_behind_the_plane_to_the_side_they_face() {
        use std::f32::consts::FRAC_PI_2;
        // an east-west doorway at x = 0, 4 blocks wide; facing east (yaw -PI/2) is facing through it
        let portals = crate::portals::parse(&serde_json::json!({ "portals": [
            { "name": "east", "at": [0, 0, 0], "axis": "x", "size": [4, 6], "level": "islands", "arrive": [0, 0, 0] },
        ]}));
        let east = -FRAC_PI_2;
        // 0.37 blocks behind the plane, facing through: out on the side you face, same height and place
        let behind = Vec3::new(-0.37, 0.5, 0.5);
        let p = step_out(&portals, behind, east).expect("behind the plane");
        assert!((p.x - STEP).abs() < 1e-5, "{p}");
        assert!((p.y - behind.y).abs() < 1e-6 && (p.z - behind.z).abs() < 1e-6, "{p}");
        // a metre out on the side you face: already out, nothing to do
        assert_eq!(step_out(&portals, Vec3::new(vox_core::in_blocks(1.0), 0.5, 0.5), east), None);
        // facing along the plane (north): nothing to decide
        assert_eq!(step_out(&portals, behind, 0.0), None);
        // nowhere near the doorway: nothing
        assert_eq!(step_out(&portals, Vec3::new(10.0, 0.0, 10.0), east), None);
    }

    #[test]
    fn step_out_after_arrival_moves_once_and_keeps_the_facing() {
        use std::f32::consts::FRAC_PI_2;
        let mut w = WorldClient {
            portals: crate::portals::parse(&serde_json::json!({ "portals": [
                { "name": "east", "at": [0, 0, 0], "axis": "x", "size": [4, 6], "level": "islands", "arrive": [0, 0, 0] },
            ]})),
            ..Default::default()
        };
        let east = -FRAC_PI_2;
        w.body.pos = [-0.37, 0.5, 0.5];
        w.cam_yaw = east;
        w.yaw = 0.3;
        w.move_yaw = Some(east);
        w.arrived_at = Some([-0.37, 0.5, 0.5]);
        w.step_out_after_arrival();
        assert!((w.body.pos[0] - STEP).abs() < 1e-5, "{:?}", w.body.pos);
        assert_eq!((w.body.pos[1], w.body.pos[2]), (0.5, 0.5));
        assert_eq!((w.cam_yaw, w.yaw, w.move_yaw), (east, 0.3, Some(east)), "the facing is kept");
        assert_eq!(w.arrived_at, None, "done once");
        // a second call does nothing, even with the arrival set again
        let after = w.body.pos;
        w.step_out_after_arrival();
        assert_eq!(w.body.pos, after);
        // (a metre out, not the step's own edge: a body exactly at STEP can move by float noise)
        let out = [vox_core::in_blocks(1.0), 0.5, 0.5];
        w.body.pos = out;
        w.arrived_at = Some(out);
        w.step_out_after_arrival();
        assert_eq!(w.body.pos, out, "already out: no step");
    }

    fn armed() -> BuildRepeat {
        let mut r = BuildRepeat::default();
        r.step((false, false), (false, false), 0.0, 0.0);
        r
    }

    /// Voice compares where you stand with where others were seen: both must be in blocks
    /// (poses carry metres), and the listener faces where the camera faces.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn voice_positions_are_in_blocks_and_the_listener_follows_the_camera() {
        let mut w = WorldClient::new(None, "Sam".into());
        w.body.pos = [100.0, 0.0, 100.0];
        w.cam_yaw = 1.25;
        w.yaw = 3.0; // the character's own heading must not matter
        let mut places = VecDeque::new();
        // one block away from the listener: poses are in metres, so scale the listener's place
        let m = vox_core::BLOCK_M;
        places.push_back((1, Vec3::new(101.0 * m, 0.0, 100.0 * m), 0.0));
        w.others.insert(7, Other { name: "Ann".into(), entity: None, stream: Stream::default(), places, ghost: false, offset: Vec3::ZERO });
        assert_eq!(w.place_of(7), Some([101.0, 0.0, 100.0]));
        assert_eq!(w.place_of(8), None);
        let (at, yaw) = w.listener();
        assert_eq!(at, [100.0, 0.0, 100.0]);
        assert_eq!(yaw, 1.25);
    }

    #[test]
    fn holding_break_repeats_while_the_aim_stays_put() {
        let mut r = armed();
        assert_eq!(r.step((true, false), (true, false), 1.0, 0.0), (true, false));
        assert_eq!(r.step((true, false), (false, false), 1.1, 0.0), (false, false), "not before the first delay");
        assert_eq!(r.step((true, false), (false, false), 1.31, 0.0), (true, false));
        assert_eq!(r.step((true, false), (false, false), 1.54, 0.01), (true, false), "small wobbles are fine");
    }

    #[test]
    fn looking_round_while_holding_breaks_nothing_more() {
        let mut r = armed();
        assert_eq!(r.step((true, false), (true, false), 1.0, 0.0), (true, false));
        r.step((true, false), (false, false), 1.1, 0.05);
        r.step((true, false), (false, false), 1.2, 0.05);
        for t in [1.4, 1.7, 2.0, 3.0] {
            assert_eq!(r.step((true, false), (false, false), t, 0.0), (false, false), "swept away at {t}");
        }
        // a new press works again
        r.step((false, false), (false, false), 3.1, 0.0);
        assert_eq!(r.step((true, false), (true, false), 3.2, 0.3), (true, false));
    }

    #[test]
    fn a_button_held_on_arrival_does_nothing_until_let_go() {
        let mut r = BuildRepeat::default();
        assert_eq!(r.step((true, false), (true, false), 0.0, 0.0), (false, false));
        assert_eq!(r.step((true, false), (false, false), 1.0, 0.0), (false, false));
        r.step((false, false), (false, false), 1.1, 0.0);
        assert_eq!(r.step((false, true), (false, true), 1.2, 0.0), (false, true));
    }

    #[test]
    fn urls() {
        assert_eq!(ws_url("ws://h:7780"), "ws://h:7780/ws");
        assert_eq!(ws_url("ws://h:7780/ws"), "ws://h:7780/ws");
        assert_eq!(ws_url("http://h:7780/"), "ws://h:7780/ws");
        assert_eq!(ws_url("https://w.example"), "wss://w.example/ws");
        assert_eq!(ws_url("h:7780"), "ws://h:7780/ws");
    }

    #[test]
    fn facing_matches_the_stage_camera() {
        // no turn, no tilt: looking down -z, like the stage camera at the character
        let f = facing(0.0, 0.0);
        assert!((f - Vec3::NEG_Z).length() < 1e-6);
        // tilted down: looking down
        assert!(facing(0.0, -0.5).y < 0.0);
        // a quarter turn left
        assert!((facing(std::f32::consts::FRAC_PI_2, 0.0) - Vec3::NEG_X).length() < 1e-6);
    }

    #[test]
    fn under_water_by_level_and_depth() {
        let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
        // id 2 is a level-3 cell; id 3 a source
        w.water_level = vec![0, 0, 3, 8];
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        w.view.confirmed.set([0, 0, 0], 2);
        // its surface is 0.88 * 3 / 8 = 0.33 of a block up
        let below = w.depth_below_surface(Vec3::new(0.5, 0.2, 0.5)).expect("under the surface");
        assert!((below - 0.13 * vox_core::BLOCK_M).abs() < 1e-5, "{below}");
        assert_eq!(w.depth_below_surface(Vec3::new(0.5, 0.5, 0.5)), None, "above a level-3 surface");
        assert_eq!(w.depth_below_surface(Vec3::new(0.5, 1.5, 0.5)), None, "in the air above");
        assert_eq!(w.depth_below_surface(Vec3::new(0.5, -0.5, 0.5)), None, "in the cell below");
        // water above the cell makes it full: its surface is the block's top
        w.view.confirmed.set([0, 1, 0], 3);
        let full = w.depth_below_surface(Vec3::new(0.5, 0.9, 0.5)).expect("under a full cell");
        assert!((full - 0.1 * vox_core::BLOCK_M).abs() < 1e-5, "{full}");
    }

    #[test]
    fn use_block_sends_the_server_id_in_reach_only() {
        let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
        w.names = vec!["planks_door_n_shut_l".into(), "stone".into()];
        w.remap = std::sync::Arc::new(vec![0, 1, 2]);
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        w.view.confirmed.set([2, 0, 0], 2);
        w.view.confirmed.set([60, 0, 0], 1);
        assert_eq!(w.use_message([60, 0, 0]), None, "too far sends nothing");
        assert_eq!(w.use_message([2, 0, 0]), Some(ToServer::UseBlock { id: 2, cell: [2, 0, 0] }), "the server's id");
        assert_eq!(w.use_message([0, 5, 0]), None, "air is not used");
    }

    #[test]
    fn merged_names_with_a_hole_list_only_defined_ids() {
        let (w, local) = WorldClient::merged_for_test();
        let base = vox_core::palette_names_with(include_str!("../../../../data/blocks.json"), include_str!("../../../../data/shapes.json")).unwrap();
        let n = base.len() as u16;
        let ids: Vec<u16> = w.block_ids().collect();
        assert_eq!(ids.len(), base.len() + 2, "the expanded base and the pack's two");
        assert!(ids.contains(&1) && ids.contains(&n) && ids.contains(&2048) && ids.contains(&2049));
        assert!(!ids.contains(&(n + 1)) && !ids.contains(&2047) && !ids.contains(&2050), "holes are not blocks");
        assert_eq!(w.block_span(), 2302, "the span runs to the end of the pack's range");
        assert_eq!(w.view.confirmed.kinds, 2302, "the world's kinds follow the merged names");
        assert_eq!(w.block_name(2048), "cave-stone:rock");
        // the map to this app's ids: a pack block to its own def, a hole and an id in no range
        // to the missing block
        let missing = local.missing().unwrap();
        assert_eq!(w.local(2048), local.id("cave-stone:rock").unwrap());
        assert_eq!(w.local(n + 1), missing);
        assert_eq!(w.local(9999), missing);
        assert_eq!(w.local(0), 0);
    }

    #[test]
    fn commands_and_prediction() {
        let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
        w.names = vec!["grass".into(), "stone".into()];
        w.remap = std::sync::Arc::new(vec![0, 1, 3]);
        w.hotbar = vec![1, 2];
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        w.view.confirmed.set([0, -1, 0], 1);
        // place next to you, not in you
        run_command(&mut w, "place:2:0:0:stone");
        assert_eq!(w.view.get([2, 0, 0]), 2);
        assert_eq!(w.local(w.view.get([2, 0, 0])), 3);
        run_command(&mut w, "place:0:1:0:stone");
        assert_eq!(w.view.get([0, 1, 0]), 0, "inside the player");
        run_command(&mut w, "remove:0:-1:0");
        assert_eq!(w.view.get([0, -1, 0]), 0);
        assert_eq!(w.view.pending(), 2);
        run_command(&mut w, "place:60:0:0:stone");
        assert_eq!(w.view.pending(), 2, "out of reach");
        run_command(&mut w, "slot:2");
        assert_eq!(w.selected(), 2);
        run_command(&mut w, "look:90:-30");
        assert!((w.cam_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    fn settings_world() -> WorldClient {
        let mut w = WorldClient::new(None, "me".into());
        w.names = vec!["grass".into(), "dirt".into(), "stone".into()];
        w
    }

    #[test]
    fn a_welcome_clears_the_hearts_and_damage_comes_from_the_settings() {
        let pal = palette();
        let mut w = settings_world();
        w.health_said(9, 20);
        assert_eq!(w.health, Some((9, 20)));
        w.welcome(7, "b".into(), vec!["grass".into(), "dirt".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, None);
        assert_eq!(w.health, None, "the last world's hearts are not this one's");
        assert!(!w.damage, "no setting: damage off, as before");
        w.apply_settings(&serde_json::json!({"damage": true}), true);
        assert!(w.damage);
        w.apply_settings(&serde_json::json!({"damage": "yes"}), false);
        assert!(!w.damage, "only true turns damage on");
    }

    #[test]
    fn falling_comes_from_the_settings_on_join_and_live() {
        let mut w = settings_world();
        w.apply_settings(&serde_json::json!({}), true);
        assert_eq!(w.falling, Falling::default());
        assert!(w.apply_live_settings(serde_json::json!({"falling": {"terminal": 120.0}})));
        assert_eq!(w.falling, Falling { gravity: 22.0, terminal: 120.0, max_fall: 130.0 });
    }

    #[test]
    fn settings_key_drops_only_the_keys_the_server_merges() {
        let s = serde_json::json!({"floor": -3, "voice_radius": 20.0, "portals": [], "sky": "dusk"});
        assert_eq!(settings_key(&s), serde_json::json!({"floor": -3, "sky": "dusk"}));
    }

    #[test]
    fn unchanged_settings_after_welcome_are_not_applied_again() {
        let mut w = settings_world();
        // what Welcome gives: the merged copy, with voice_radius and portals
        let welcome = serde_json::json!({"floor": -3, "hotbar": ["stone"], "voice_radius": 20.0, "portals": []});
        w.apply_settings(&welcome, true);
        w.settings_seen = Some(settings_key(&welcome));
        // the Settings entity itself has the same json, without the merged keys
        let entity = serde_json::json!({"floor": -3, "hotbar": ["stone"]});
        assert!(!w.apply_live_settings(entity), "identical: skipped");
        assert!(w.settings.is_none(), "nothing handed to the outdoors system");
    }

    #[test]
    fn changed_hotbar_is_applied_and_slot_stays_in_range() {
        let mut w = settings_world();
        w.hotbar = vec![1, 2, 3, 1, 2, 3];
        w.slot = 5;
        assert!(w.apply_live_settings(serde_json::json!({"hotbar": ["stone"]})));
        assert_eq!(w.hotbar(), &[3]);
        assert_eq!(w.slot, 0);

        w.hotbar = vec![1, 2, 3];
        w.slot = 2;
        assert!(w.apply_live_settings(serde_json::json!({"hotbar": ["grass", "dirt"]})));
        assert_eq!(w.hotbar(), &[1, 2]);
        assert_eq!(w.slot, 1);
    }

    #[test]
    fn live_change_without_voice_radius_keeps_it_and_the_camera() {
        let mut w = settings_world();
        w.voice_radius = 20.0;
        w.cam_yaw = 1.0;
        w.cam_pitch = -0.3;
        w.zoom = 13.0;
        assert!(w.apply_live_settings(serde_json::json!({"floor": 0, "camera": {"yaw": 90.0, "zoom": 30.0}})));
        assert_eq!(w.floor, Some(0), "applied");
        assert_eq!(w.voice_radius, 20.0, "not in the change, so unchanged");
        assert_eq!(w.cam_yaw, 1.0);
        assert_eq!(w.cam_pitch, -0.3);
        assert_eq!(w.zoom, 13.0);

        assert!(w.apply_live_settings(serde_json::json!({"voice_radius": 8.0})));
        assert_eq!(w.voice_radius, 8.0);
    }

    #[test]
    fn walking_200_m_keeps_the_chunks_held_bounded() {
        let mut w = WorldClient::default();
        w.stream_radius = 4;
        // a line of chunks with blocks in them, 100 chunks (800 m) long
        let mut c = vox_core::world::Chunk::default();
        c.set([0, 0, 0], 1);
        for x in -10..90 {
            w.view.confirmed.put_chunk(ChunkKey([x, 0, 0]), c.clone());
        }
        assert!(w.stream().is_some(), "the first view goes out");
        assert!(w.stream().is_none(), "the same chunk: nothing to send");
        // a metre at a time, east, 200 m
        let mut sent = 0;
        let mut most = 0;
        for step in 0..=200 {
            w.body.pos = [vox_core::in_blocks(step as f32), 0.0, 0.0];
            if let Some(v) = w.stream() {
                sent += 1;
                assert_eq!(v.centre, ChunkKey::of(w.body.pos.map(|p| p.floor() as i32)));
                assert_eq!(v.radius, 4);
            }
            most = most.max(w.view.confirmed.chunk_count());
        }
        // 200 m is 800 blocks, 25 chunks: a view each
        assert_eq!(sent, 25);
        // at most the radius and two more each way along the line
        assert!(most <= 2 * (4 + 2) + 1, "{most}");
        assert!(w.view.confirmed.chunk_count() <= 2 * (4 + 2) + 1, "{}", w.view.confirmed.chunk_count());
        assert!(w.view.confirmed.chunk(ChunkKey([0, 0, 0])).is_none(), "far behind: dropped");
        assert!(w.dropped.contains(&ChunkKey([0, 0, 0])), "its mesh goes at the next remesh");
    }

    #[test]
    fn a_world_that_grants_less_is_asked_for_no_more() {
        let mut w = WorldClient::default();
        w.stream_radius = 16;
        w.grant(&serde_json::json!({ "view_radius": 4 }));
        assert_eq!(w.view_now().radius, 4);
        w.grant(&serde_json::json!({ "view_radius": 1000 }));
        assert_eq!(w.view_now().radius, 16, "never more than the device asks");
        w.grant(&serde_json::json!({}));
        assert_eq!(w.view_now().radius, 16, "a world that says nothing");
    }

    #[test]
    fn a_world_that_grants_fewer_rings_is_asked_for_no_more() {
        let mut w = WorldClient { far_rings: 3, ..Default::default() };
        assert_eq!(w.view_now().rings, 3);
        w.grant(&serde_json::json!({ "view_rings": 1 }));
        assert_eq!(w.granted_rings(), Some(1));
        assert_eq!(w.view_now().rings, 1, "the grant is the most asked");
        w.far_rings = 0;
        assert_eq!(w.view_now().rings, 0, "a device with no far field asks for none");
        w.far_rings = 3;
        w.grant(&serde_json::json!({ "view_rings": 99 }));
        assert_eq!(w.granted_rings(), Some(vox_core::wire::MAX_VIEW_RINGS), "clamped to what any world allows");
        assert_eq!(w.view_now().rings, 3, "never more than the device asks");
        w.grant(&serde_json::json!({}));
        assert_eq!(w.granted_rings(), None, "a world that says nothing");
        assert_eq!(w.view_now().rings, 3);
    }

    #[test]
    fn the_starting_client_decides_the_token() {
        let kept = WorldClient { token: Some("from the environment".into()), ..Default::default() };
        assert_eq!(kept.with_token(None).token.as_deref(), Some("from the environment"), "with_token keeps it");
        let cleared = WorldClient { token: Some("expired".into()), ..Default::default() };
        assert_eq!(cleared.with_start_token(None).token, None, "None means no token");
        let set = WorldClient::default().with_start_token(Some("new".into()));
        assert_eq!(set.token.as_deref(), Some("new"));
    }

    #[test]
    fn a_devices_view_in_metres_is_chunks() {
        assert_eq!(stream_radius(128.0), 16);
        assert_eq!(stream_radius(64.0), 8);
        assert_eq!(stream_radius(0.0), 1);
        let mut w = WorldClient::default();
        w.watch = true;
        assert_eq!(w.view_now().radius, WATCH_RADIUS);
    }

    #[test]
    fn judge_as_is_the_editor_with_no_plots_until_the_server_speaks() {
        use vox_core::edit::{PlotArea, Role};
        let mut w = WorldClient::default();
        assert_eq!(w.judge_as(), (Role::Editor, Some(ME), Vec::<PlotArea>::new()));
        // a builder's rights: one plot of theirs, one that is not, and no edit of any box
        w.rights = Some(Rights {
            editor: false,
            plots: vec![
                vox_core::wire::PlotRect { x0: 0, z0: 0, x1: 10, z1: 10, mine: true },
                vox_core::wire::PlotRect { x0: 10, z0: 0, x1: 20, z1: 10, mine: false },
            ],
        });
        let (role, account, plots) = w.judge_as();
        assert_eq!(role, Role::Builder);
        assert_eq!(account, Some(ME));
        assert_eq!(
            plots,
            vec![
                PlotArea { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![ME] },
                PlotArea { x0: 10, z0: 0, x1: 20, z1: 10, builders: vec![] },
            ]
        );
        w.rights = Some(Rights { editor: true, plots: vec![] });
        assert_eq!(w.judge_as().0, Role::Editor);
    }

    #[test]
    fn view_from_moves_the_centre_off_the_body_while_set() {
        let mut w = WorldClient::default();
        w.body.pos = [0.5, 0.0, 0.5];
        assert_eq!(w.view_now().centre, ChunkKey::of([0, 0, 0]));
        // the editor view's focus, 200 blocks away on x: the centre is that chunk
        w.view_from = Some([200.5, 40.0, -70.5]);
        assert_eq!(w.view_now().centre, ChunkKey::of([200, 40, -71]));
        assert_eq!(w.view_now().radius, w.stream_radius, "the radius is the same as on the body");
        // cleared (play mode): the body's chunk again
        w.view_from = None;
        assert_eq!(w.view_now().centre, ChunkKey::of([0, 0, 0]));
    }

    #[test]
    fn view_from_loses_to_an_arrival() {
        let mut w = WorldClient { view_from: Some([200.5, 0.0, 0.5]), ..Default::default() };
        let a = w.arrival([10.5, 0.0, 10.5], 0.0);
        w.arrival = Some(a);
        assert_eq!(w.view_now().centre, ChunkKey::of([10, 0, 10]), "the arrival is where the world puts us");
        w.arrival = None;
        assert_eq!(w.view_now().centre, ChunkKey::of([200, 0, 0]), "after it, the view's focus again");
    }

    fn palette() -> crate::blocks::Palette {
        crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
    }

    /// A client in a world of two blocks with one solid chunk at `key`.
    fn crossing_client(key: ChunkKey) -> WorldClient {
        let mut w = WorldClient::new(Some("ws://h:7780/w/a/ws".into()), "me".into());
        w.names = vec!["grass".into(), "dirt".into()];
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        let mut c = Chunk::default();
        c.set([1, 2, 3], 1);
        w.view.confirmed.put_chunk(key, c);
        w.ready = true;
        w
    }

    #[test]
    fn only_a_frame_that_moves_by_whole_chunks_carries_chunks() {
        use vox_core::travel::Frame;
        // an atlas edge: a tile over
        assert_eq!(chunk_shift(&Frame::moved([-1024.0, 0.0, 0.0])), Some([-32, 0, 0]));
        assert_eq!(chunk_shift(&Frame::moved([0.0, 0.0, 1024.0])), Some([0, 0, 32]));
        assert_eq!(chunk_shift(&Frame::SAME), Some([0, 0, 0]));
        // the way down from orbit: 40060 is not a multiple of 32
        assert_eq!(chunk_shift(&Frame::moved([0.0, -40060.0, 0.0])), None);
        // turned, or not a number
        assert_eq!(chunk_shift(&Frame { offset: [64.0, 0.0, 0.0], turn: 0.5 }), None);
        assert_eq!(chunk_shift(&Frame::moved([f32::NAN, 0.0, 0.0])), None);
    }

    #[test]
    fn rekeying_moves_a_chunk_and_its_states_by_the_shift_and_looks_ids_up() {
        let mut old = vox_core::World::new(vox_core::Bounds::default(), 2);
        let mut c = Chunk::default();
        c.set([1, 2, 3], 1);
        old.put_chunk(ChunkKey([30, 1, -4]), c);
        let mut st = vox_core::state::ChunkStates::new();
        st.set(7, vox_core::state::Kind::Char, 9).unwrap();
        old.put_states(ChunkKey([30, 1, -4]), st.clone());
        let mut out = vox_core::World::new(vox_core::Bounds::default(), 2);
        rekey_into(&old, [-32, 0, 1], None, &mut out);
        assert!(out.chunk(ChunkKey([30, 1, -4])).is_none());
        assert_eq!(out.chunk(ChunkKey([-2, 1, -3])).map(|c| c.get([1, 2, 3])), Some(1));
        assert_eq!(out.states(ChunkKey([-2, 1, -3])), Some(&st));
        // the other world names its blocks in another order: grass is 2 there; a block it lacks is the fallback
        let table = id_table(&["grass".to_string(), "ice".to_string()], &["dirt".to_string(), "grass".to_string()], 1);
        assert_eq!(table, vec![0, 2, 1]);
        let mut named = vox_core::World::new(vox_core::Bounds::default(), 2);
        rekey_into(&old, [0; 3], Some(&table), &mut named);
        assert_eq!(named.get([30 * 32 + 1, 32 + 2, -4 * 32 + 3]), 2);
    }

    #[test]
    fn the_prepared_view_is_centred_where_the_crossing_puts_you() {
        use vox_core::travel::Frame;
        // standing at x = 1000, walking east at 10 blocks a second; the next tile is 1024 over
        let v = prepared_view([1000.0, 5.0, 0.0], [10.0, 0.0, 0.0], &Frame::moved([-1024.0, 0.0, 0.0]), 8, 3, 500);
        // 3 s on is x = 1030, which is x = 6 there
        assert_eq!(v.centre, ChunkKey::of([6, 5, 0]));
        assert_eq!((v.radius, v.rings, v.budget_kbps), (8, 3, 500));
        // a request over what any world allows is brought down
        let big = prepared_view([0.0; 3], [0.0; 3], &Frame::SAME, 1000, 100, 0);
        assert_eq!((big.radius, big.rings), (vox_core::wire::MAX_VIEW_RADIUS, vox_core::wire::MAX_VIEW_RINGS));
    }

    #[test]
    fn a_prepared_world_expires_after_its_time_without_a_crossing() {
        assert!(!prepared_expired(10.0, 10.0 + PREPARED_FOR));
        assert!(prepared_expired(10.0, 10.1 + PREPARED_FOR));
    }

    #[test]
    fn a_welcome_after_an_aligned_crossing_keeps_the_carried_chunks_and_the_body() {
        use vox_core::travel::{Frame, Motion};
        let pal = palette();
        let mut w = crossing_client(ChunkKey([30, 0, 0]));
        w.meshes.insert(ChunkKey([30, 0, 0]), Entity::PLACEHOLDER);
        w.lights.insert([30 * 32 + 1, 2, 3], LightKind::Lamp);
        // across the east edge: the tile you came from is 1024 blocks west there
        let acts = w.travelled(&pal, "/w/b/ws", None, [-50.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
        assert_eq!(acts, vec![MeshAct::Shift(Entity::PLACEHOLDER, Vec3::new(-1024.0 * w.block_size(), 0.0, 0.0))]);
        assert_eq!(w.url.as_deref(), Some("ws://h:7780/w/b/ws"));
        assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_none());
        assert!(w.view.confirmed.chunk(ChunkKey([-2, 0, 0])).is_some(), "the same ground, re-keyed");
        assert!(w.meshes.contains_key(&ChunkKey([-2, 0, 0])) && !w.meshes.contains_key(&ChunkKey([30, 0, 0])));
        assert_eq!(w.lights.get(&[-63, 2, 3]), Some(&LightKind::Lamp));
        assert!(w.ready, "ground to walk on: no loading pause");
        assert_eq!(w.body.pos, [-50.0, 5.0, 2.0]);
        // the walk goes on while the link connects
        w.body.pos = [-49.0, 5.0, 2.0];
        let held = w.take_crossing();
        assert_eq!(held, Some(true));
        w.welcome(7, "b".into(), vec!["grass".into(), "dirt".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, held);
        assert!(w.view.confirmed.chunk(ChunkKey([-2, 0, 0])).is_some(), "the welcome does not start the view over");
        assert_eq!(w.body.pos, [-49.0, 5.0, 2.0], "nor put the body at the spawn");
        assert!(w.ready);
        assert!(w.meshes.contains_key(&ChunkKey([-2, 0, 0])));
    }

    #[test]
    fn a_welcome_with_other_block_names_translates_the_carried_chunks() {
        use vox_core::travel::{Frame, Motion};
        let pal = palette();
        let mut w = crossing_client(ChunkKey([0, 0, 0]));
        w.travelled(&pal, "/w/b/ws", None, [1.0, 5.0, 1.0], Motion::default(), Frame::SAME, Vec::new());
        let held = w.take_crossing();
        w.welcome(7, "b".into(), vec!["dirt".into(), "grass".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, held);
        assert_eq!(w.view.get([1, 2, 3]), 2, "grass is the second block there");
    }

    #[test]
    fn a_prepared_world_is_laid_in_over_the_carried_ground_with_its_palette() {
        use vox_core::travel::{Frame, Motion};
        let pal = palette();
        // an atlas edge: the tile you stand on is carried a tile west; the next tile is the prepared one
        let mut w = crossing_client(ChunkKey([30, 0, 0]));
        let mut next = vox_core::World::new(vox_core::Bounds::default(), 2);
        let mut c = Chunk::default();
        c.set([1, 2, 3], 1);
        next.put_chunk(ChunkKey([5, 0, 0]), c);
        w.prepared = Some(Prepared {
            url: "ws://h:7780/w/b/ws".into(),
            frame: Frame::moved([-1024.0, 0.0, 0.0]),
            link: open_link("ws://127.0.0.1:9/w/b/ws".into()),
            world: next,
            // in the prepared world's names, dirt is 1 and grass 2: the carried grass (1 here) must become 2
            names: vec!["dirt".into(), "grass".into()],
            settings: serde_json::Value::Null,
            far: FarStore::default(),
            chunks: 1,
            since: 0.0,
            welcomed: true,
        });
        w.travelled(&pal, "/w/b/ws", None, [-50.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
        assert!(w.prepared.is_none(), "the prepared world is taken by the crossing");
        assert_eq!(w.names, vec!["dirt".to_string(), "grass".to_string()]);
        assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_none());
        // the carried chunk, re-keyed from 30 to -2, with its grass translated
        assert_eq!(w.view.confirmed.get([-2 * 32 + 1, 2, 3]), 2);
        // the prepared chunk, laid in at 5 with its own dirt
        assert_eq!(w.view.confirmed.get([5 * 32 + 1, 2, 3]), 1);
    }

    #[test]
    fn a_crossing_with_no_ground_waits_as_before_and_an_unaligned_one_keeps_nothing() {
        use vox_core::travel::{Frame, Motion};
        let pal = palette();
        // aligned, but nothing under the arrival point: the scene is kept, the body waits
        let mut w = crossing_client(ChunkKey([30, 0, 0]));
        w.travelled(&pal, "/w/b/ws", None, [500.0, 5.0, 2.0], Motion::default(), Frame::moved([-1024.0, 0.0, 0.0]), Vec::new());
        assert!(!w.ready);
        assert_eq!(w.take_crossing(), Some(false));
        // the way down: not a whole number of chunks, and nothing prepared: the old way
        let mut w = crossing_client(ChunkKey([30, 0, 0]));
        let acts = w.travelled(&pal, "/w/b/ws", None, [0.0, 5.0, 0.0], Motion::default(), Frame::moved([0.0, -40060.0, 0.0]), Vec::new());
        assert!(acts.is_empty() && w.take_crossing().is_none() && !w.ready);
        assert!(w.view.confirmed.chunk(ChunkKey([30, 0, 0])).is_some());
    }
}
