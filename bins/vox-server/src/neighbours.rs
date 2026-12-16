//! Neighbouring worlds and the links to them (ADR 0005, step 2; bead vox-7jh.1).
//!
//! A world's neighbours are the atlas tiles next to it whose edges are open, and the worlds its
//! doorways lead to on this same host (a relative url: `":7781"` or `"/w/<id>/ws"`). Each pair
//! keeps one WebSocket: the world whose id sorts lower dials (with `vox-link`, which reconnects
//! with backoff), the other answers on `/link`. Both ends prove they know the world secret
//! ([`vox_core::neighbour`]) without sending it, and a heartbeat shows the link is alive. Once
//! linked, planet tiles send each other the edited chunks in their 32 m border margin
//! (`Border`, ADR 0008 decision 7; the chunk part of vox-7jh.2).
//!
//! Only our own host's worlds are dialled: a whole address on another host is never a
//! neighbour, so a proof made from the secret is only ever offered to a world we run beside.
//!
//! The world thread works out the [`Target`]s (it owns the portals and settings) and hands
//! them over a `watch` channel; [`keep_links`], a task of its own, turns them into links, and
//! [`Links`] holds what is linked, for the status page and tests. The world thread stays the
//! single owner of the world's state.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{mpsc, watch};
use vox_core::neighbour::{self, AirMsg, Answer, Border, BorderChunk, Ghosts, Hail, LINK_PROTOCOL, LinkVoice, Side, Want};

/// How often the dialler pings, and how long without hearing from the far end counts as down.
const PING_EVERY: Duration = Duration::from_secs(5);
const SILENT: Duration = Duration::from_secs(15);
/// How long each step of the handshake may take.
const HANDSHAKE_WITHIN: Duration = Duration::from_secs(10);
/// After a refusal (a goodbye, a wrong proof, a silent link), how long before dialling again:
/// `vox-link` only backs off when it can't connect, and a refused hail connects every time.
const AFTER_REFUSAL: Duration = Duration::from_secs(5);
/// A world refused again and again is not going to take us soon (a neighbour only one side knows
/// about, say: on vox.fail, Limbo refused the islands every five seconds all day). Each refusal in
/// a row waits twice as long as the one before, up to this; linking again starts over.
const REFUSAL_WAIT_MOST: Duration = Duration::from_secs(300);
/// How often worlds known only by a url are looked up (their status page names them), and how
/// long a name found is trusted before it is looked up again.
const LOOKUP_EVERY: Duration = Duration::from_secs(5);
const LOOKUP_KEPT: Duration = Duration::from_secs(30);
/// How often the link task looks at its links (and sends what the world queued).
const STEP: Duration = Duration::from_millis(50);
/// The most borders queued for one neighbour. Each may be up to 4 MiB, so the queue is kept short;
/// past this the oldest is dropped (a neighbour that stays away must not fill memory).
const OUTBOX_MOST: usize = 256;
/// The most bytes queued for one neighbour, borders' data included. Past this the oldest go too.
const OUTBOX_BYTES: usize = 16 << 20;
/// The data one border may carry: a message's cap less a margin for its own encoding, so a border
/// split by [`split_border`] always fits a link message.
const BORDER_BYTES: usize = neighbour::MAX_BORDER_MESSAGE - (64 << 10);
/// What a chunk costs in a border beyond its data (its key, version and length).
const CHUNK_OVERHEAD: usize = 32;
/// The most border bytes one neighbour may send this world in one [`BORDER_WINDOW`]. A healthy
/// neighbour sends its edits only, so this is far above what a busy edge makes; a neighbour past it
/// is sending more than the margins can hold, and its borders are dropped until the window passes.
const BORDER_IN_BYTES: usize = 16 << 20;
/// The window [`BORDER_IN_BYTES`] is counted over.
const BORDER_WINDOW: Duration = Duration::from_secs(10);
/// The most border messages one step of a link sends. A border can be 4 MiB, so the lanes (ghosts,
/// voice and wants) go first and the borders follow a few at a time rather than all at once.
const BORDERS_PER_STEP: usize = 4;
/// The most voice packets queued for one neighbour. A speaker sends one every 20 ms, so this is two
/// seconds of one speaker; past it the oldest go.
const VOICE_LANE_MOST: usize = 100;
/// The most ghost, voice, want and air bytes one neighbour may send this world in one [`BORDER_WINDOW`].
/// Set from the measurements (design `planet-edges.md`, *Measured*: ten times one neighbour's worst
/// case per window). Past it these messages are dropped; the link stays up.
const LOSSY_IN_BYTES: usize = 128 << 20;

/// The bytes a border takes, as the outbox counts them.
fn border_size(b: &Border) -> usize {
    b.chunks.iter().map(|c| c.data.len() + CHUNK_OVERHEAD).sum()
}

/// What one neighbour has sent this world in the current window (see [`admit`]).
#[derive(Debug, Default, Clone, Copy)]
struct Budget {
    start: Option<Instant>,
    bytes: usize,
    refused: u64,
}

/// Counts a border of `bytes` from a neighbour against its budget at `now`. Admitted: it is counted,
/// and `Ok`. Refused (the window's bytes would pass [`BORDER_IN_BYTES`]): `Err` with whether it is
/// the first refusal in this window, so the caller logs once per window, not per border. A window
/// that has run its full length starts afresh with nothing counted.
fn admit(b: &mut Budget, now: Instant, bytes: usize) -> Result<(), bool> {
    admit_within(b, now, bytes, BORDER_IN_BYTES)
}

/// [`admit`] with its own most bytes per window (the lossy messages have a bigger one).
fn admit_within(b: &mut Budget, now: Instant, bytes: usize, most: usize) -> Result<(), bool> {
    let fresh = b.start.is_none_or(|s| now.duration_since(s) >= BORDER_WINDOW);
    if fresh {
        *b = Budget { start: Some(now), bytes: 0, refused: 0 };
    }
    if b.bytes.saturating_add(bytes) > most {
        b.refused += 1;
        return Err(b.refused == 1);
    }
    b.bytes += bytes;
    Ok(())
}

/// Splits edited chunks into borders a link message can carry: at most [`neighbour::MAX_BORDER_CHUNKS`]
/// chunks and [`BORDER_BYTES`] each. A chunk too big for any border is left out, with a log.
pub(crate) fn split_border(from: [i32; 2], chunks: Vec<BorderChunk>) -> Vec<Border> {
    let mut out = Vec::new();
    let mut cur: Vec<BorderChunk> = Vec::new();
    let mut bytes = 0usize;
    for c in chunks {
        let size = c.data.len() + CHUNK_OVERHEAD;
        if size > BORDER_BYTES {
            tracing::warn!("a chunk of {} bytes is too big for a border and was left out", c.data.len());
            continue;
        }
        if !cur.is_empty() && (cur.len() >= neighbour::MAX_BORDER_CHUNKS || bytes + size > BORDER_BYTES) {
            out.push(Border { from, chunks: std::mem::take(&mut cur) });
            bytes = 0;
        }
        bytes += size;
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(Border { from, chunks: cur });
    }
    out
}

/// The borders queued for one neighbour, each with its bytes (see [`OUTBOX_BYTES`]).
#[derive(Default)]
struct Queue {
    items: VecDeque<(Border, usize)>,
    bytes: usize,
}

/// What one neighbour's lanes hold. They go out ahead of the borders (see [`Links::drain`]): the
/// ghosts are one message, merged as newer ones come in; the voice packets are a ring; the want and
/// the air are the latest one.
#[derive(Default)]
struct Lanes {
    ghosts: Option<Ghosts>,
    voice: VecDeque<LinkVoice>,
    /// when the voice lane last logged a drop (one line a window)
    voice_dropped: Option<Instant>,
    want: Option<Want>,
    air: Option<AirMsg>,
}

/// One message a link sends, as [`Links::drain`] hands them out. A dialler sends it as a [`Hail`],
/// a listener as an [`Answer`].
enum Out {
    Border(Border),
    Ghosts(Ghosts),
    Voice(LinkVoice),
    Want(Want),
    Air(AirMsg),
}

impl Out {
    fn hail(self) -> Hail {
        match self {
            Out::Border(b) => Hail::Border(b),
            Out::Ghosts(g) => Hail::Ghosts(g),
            Out::Voice(v) => Hail::Voice(v),
            Out::Want(w) => Hail::Want(w),
            Out::Air(a) => Hail::Air(a),
        }
    }

    fn answer(self) -> Answer {
        match self {
            Out::Border(b) => Answer::Border(b),
            Out::Ghosts(g) => Answer::Ghosts(g),
            Out::Voice(v) => Answer::Voice(v),
            Out::Want(w) => Answer::Want(w),
            Out::Air(a) => Answer::Air(a),
        }
    }
}

/// Whether the far end would take `m`: a round trip through the decoder it uses. The far end ends
/// the link on a message it refuses, so a message that would fail is never queued.
fn would_pass(m: &Answer) -> bool {
    neighbour::decode_answer(&neighbour::encode(m)).is_ok()
}

/// A newer ghost message merged into a waiting one (see [`Links::put_ghosts`]): the newer poses
/// replace the waiting ones by id; a gone id takes its pose out; a newer pose brings its id back
/// from gone. Then the caps: the poses at the front go while there are too many or the message is
/// too big for the far end. A replaced pose keeps its place, so the front is the oldest by first
/// arrival, not strictly by last update; that is harmless at these caps. None when even the gone
/// ids alone would be refused.
fn merge_ghosts(mut old: Ghosts, new: Ghosts) -> Option<Ghosts> {
    old.from = new.from;
    for id in new.gone {
        old.players.retain(|p| p.id != id);
        if !old.gone.contains(&id) {
            old.gone.push(id);
        }
    }
    for p in new.players {
        old.gone.retain(|&id| id != p.id);
        match old.players.iter_mut().find(|q| q.id == p.id) {
            Some(q) => {
                // `intro` is sent once (the exporter does not repeat it), so a newer pose without
                // one keeps the waiting pose's intro, or the ghost would show anonymous for good
                let intro = p.intro.clone().or(q.intro.take());
                *q = neighbour::GhostPose { intro, ..p };
            }
            None => old.players.push(p),
        }
    }
    while old.gone.len() > neighbour::MAX_GHOST_GONE {
        old.gone.remove(0);
    }
    loop {
        if old.players.len() <= neighbour::MAX_GHOSTS && would_pass(&Answer::Ghosts(old.clone())) {
            return Some(old);
        }
        if old.players.is_empty() {
            return None;
        }
        old.players.remove(0);
    }
}

/// A world this one meets: its id when known (an atlas tile), or a status page that names it
/// (a doorway's url may be an alias, such as a port), and where its `/link` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub id: Option<String>,
    pub status: Option<String>,
    pub link: String,
}

/// The targets for a world: `tiles` are the ids of the atlas tiles over its open edges, `urls`
/// its doorways' destinations. `base` is where this world's host answers (`ws://127.0.0.1:7790`);
/// `hosted` says the host is a `vox-host`, where `":7781"` is the alias of a world on the same
/// base, not another server on that port. Destinations that aren't relative (another host, a
/// dungeon, somewhere in this world) are left out, and so are worlds another shard holds (`shard`).
pub(crate) fn plan(tiles: &[String], urls: &[String], base: &str, hosted: bool, shard: Option<crate::shard::Shard>) -> Vec<Target> {
    let base = base.trim_end_matches('/');
    let http = |ws: &str| ws.replacen("wss://", "https://", 1).replacen("ws://", "http://", 1);
    let mut out: Vec<Target> = tiles.iter().filter(|t| neighbour::valid_world(t) && crate::shard::owned(t, shard)).map(|t| Target { id: Some(t.clone()), status: None, link: format!("{base}/w/{t}/link") }).collect();
    for url in urls {
        let t = if let Some(port) = url.strip_prefix(':') {
            if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) || !crate::shard::owned(port, shard) {
                continue;
            }
            if hosted {
                Target { id: None, status: Some(format!("{}/w/{port}/", http(base))), link: format!("{base}/w/{port}/link") }
            } else {
                // another server on this machine: the same scheme and host, that port
                let Some((scheme, host)) = scheme_host(base) else { continue };
                Target { id: None, status: Some(format!("{}{host}:{port}/", http(scheme))), link: format!("{scheme}{host}:{port}/link") }
            }
        } else if let Some(name) = url.strip_prefix("/w/").and_then(|r| r.strip_suffix("/ws")) {
            if !neighbour::valid_world(name) || !crate::shard::owned(name, shard) {
                continue;
            }
            Target { id: None, status: Some(format!("{}/w/{name}/", http(base))), link: format!("{base}/w/{name}/link") }
        } else {
            continue;
        };
        out.push(t);
    }
    out.dedup();
    out
}

/// `ws://127.0.0.1:7790/x` as (`ws://`, `127.0.0.1`), `ws://[::1]:7790` as (`ws://`, `[::1]`).
fn scheme_host(base: &str) -> Option<(&str, &str)> {
    let i = base.find("://")? + 3;
    let (scheme, rest) = base.split_at(i);
    let end = if rest.starts_with('[') { rest.find(']')? + 1 } else { rest.find([':', '/']).unwrap_or(rest.len()) };
    Some((scheme, &rest[..end])).filter(|(_, h)| !h.is_empty())
}

/// A neighbour as the status page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neighbour {
    pub world: String,
    /// this world dials it (its id sorts after ours); otherwise it dials us
    pub dials: bool,
    pub linked: bool,
    /// borders received from it over its link since this world started
    pub borders_in: u64,
    /// ghosts, voice packets, wants and air received from it and let through (see [`LOSSY_IN_BYTES`])
    pub lossy_in: u64,
}

#[derive(Debug, Default)]
struct Entry {
    dials: bool,
    linked: bool,
    /// which link set `linked` (a listener that ends late mustn't mark a newer link down)
    link: u64,
    borders_in: u64,
    lossy_in: u64,
}

/// This world's neighbours and which are linked, shared by the link task, the `/link` handler
/// and the status page.
pub(crate) struct Links {
    pub world: String,
    /// None: no links (no world secret, or nowhere to dial from)
    pub secret: Option<String>,
    table: Mutex<BTreeMap<String, Entry>>,
    /// the borders queued for each neighbour, sent when its link is up
    outbox: Mutex<HashMap<String, Queue>>,
    /// the borders each neighbour has sent in the current window (see [`admit`])
    budgets: Mutex<HashMap<String, Budget>>,
    /// the ghosts, voice, wants and air each neighbour has sent in the current window (see [`LOSSY_IN_BYTES`])
    lossy: Mutex<HashMap<String, Budget>>,
    /// the lanes each neighbour is owed (see [`Lanes`])
    lanes: Mutex<HashMap<String, Lanes>>,
    /// set by [`Links::stop`] (under `table`): no link comes up again
    stopped: AtomicBool,
    next: AtomicU64,
}

impl Links {
    pub fn new(world: String, secret: Option<String>) -> Links {
        Links { world, secret, table: Mutex::new(BTreeMap::new()), outbox: Mutex::default(), budgets: Mutex::default(), lossy: Mutex::default(), lanes: Mutex::default(), stopped: AtomicBool::new(false), next: AtomicU64::new(1) }
    }

    /// The world is stopping (`Server::shutdown`): no link comes up from now on, so a neighbour that
    /// dials this world while it winds down is refused, and its link is not counted as up (its
    /// `LinkUp` would clear what that neighbour was asked for, `want_step`). Set under the table's
    /// lock, so `up` cannot pass the check and then set the link after it.
    pub fn stop(&self) {
        let _t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        self.stopped.store(true, Ordering::Relaxed);
    }

    fn stopping(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    pub fn list(&self) -> Vec<Neighbour> {
        let t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        t.iter().map(|(w, e)| Neighbour { world: w.clone(), dials: e.dials, linked: e.linked, borders_in: e.borders_in, lossy_in: e.lossy_in }).collect()
    }

    /// Queue `b` for neighbour `to`, sent over its link as soon as it is up. False when `to` is
    /// not a neighbour now (nothing is queued for a world we don't link to).
    pub fn send_border(&self, to: &str, b: Border) -> bool {
        let known = self.table.lock().unwrap_or_else(|e| e.into_inner()).contains_key(to);
        if !known {
            return false;
        }
        let size = border_size(&b);
        let mut o = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
        let q = o.entry(to.to_string()).or_default();
        // the oldest go first, past the count or the bytes
        while !q.items.is_empty() && (q.items.len() >= OUTBOX_MOST || q.bytes + size > OUTBOX_BYTES) {
            if let Some((_, old)) = q.items.pop_front() {
                q.bytes -= old;
            }
            tracing::warn!("{}: the border queue to {to} is full; dropped its oldest", self.world);
        }
        q.bytes += size;
        q.items.push_back((b, size));
        true
    }

    /// The next border queued for `to`, if any.
    fn next_border(&self, to: &str) -> Option<Border> {
        let mut o = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
        let q = o.get_mut(to)?;
        let (b, size) = q.items.pop_front()?;
        q.bytes -= size;
        Some(b)
    }

    fn is_neighbour(&self, to: &str) -> bool {
        self.table.lock().unwrap_or_else(|e| e.into_inner()).contains_key(to)
    }

    /// Queue ghosts for `to`, sent ahead of its borders. A newer message merges into the one waiting
    /// (see [`merge_ghosts`]). False when `to` is not a neighbour, or the message would be refused.
    pub fn put_ghosts(&self, to: &str, g: Ghosts) -> bool {
        if !self.is_neighbour(to) || !would_pass(&Answer::Ghosts(g.clone())) {
            return false;
        }
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        let l = lanes.entry(to.to_string()).or_default();
        let merged = match &l.ghosts {
            None => Some(g),
            Some(old) => merge_ghosts(old.clone(), g),
        };
        match merged {
            Some(m) => {
                l.ghosts = Some(m);
                true
            }
            None => false,
        }
    }

    /// Queue a voice packet for `to`, sent ahead of its borders. When the lane is full the oldest
    /// packet goes. False when `to` is not a neighbour, or the packet would be refused.
    // nothing queues voice until the world relays it (a later bead); until then only the tests call this
    #[allow(dead_code)]
    pub fn put_voice(&self, to: &str, v: LinkVoice) -> bool {
        if !self.is_neighbour(to) || !would_pass(&Answer::Voice(v.clone())) {
            return false;
        }
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        let l = lanes.entry(to.to_string()).or_default();
        if l.voice.len() >= VOICE_LANE_MOST {
            l.voice.pop_front();
            // one line a window, as the borders' budget logs
            if l.voice_dropped.is_none_or(|t| t.elapsed() >= BORDER_WINDOW) {
                l.voice_dropped = Some(Instant::now());
                tracing::warn!("{}: the voice lane to {to} is full; dropped its oldest packet", self.world);
            }
        }
        l.voice.push_back(v);
        true
    }

    /// Queue a want for `to`; the latest one replaces the one waiting. False when `to` is not a
    /// neighbour, or the want would be refused.
    // nothing queues wants until the world asks for chunks (a later bead); until then only the tests call this
    #[allow(dead_code)]
    pub fn put_want(&self, to: &str, w: Want) -> bool {
        if !self.is_neighbour(to) || !would_pass(&Answer::Want(w.clone())) {
            return false;
        }
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.entry(to.to_string()).or_default().want = Some(w);
        true
    }

    /// The ghosts waiting for `to`, if any; they are taken.
    fn take_ghosts(&self, to: &str) -> Option<Ghosts> {
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.get_mut(to)?.ghosts.take()
    }

    /// The voice packets waiting for `to`, oldest first; they are taken.
    fn take_voice(&self, to: &str) -> Vec<LinkVoice> {
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.get_mut(to).map(|l| l.voice.drain(..).collect()).unwrap_or_default()
    }

    /// The want waiting for `to`, if any; it is taken.
    fn take_want(&self, to: &str) -> Option<Want> {
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.get_mut(to)?.want.take()
    }

    /// Queue the air for `to`; the latest one replaces the one waiting (the air is sent every few
    /// seconds, and an old strip is worth less than the next). False when `to` is not a neighbour,
    /// or the message would be refused.
    pub fn put_air(&self, to: &str, a: AirMsg) -> bool {
        if !self.is_neighbour(to) || !would_pass(&Answer::Air(a.clone())) {
            return false;
        }
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.entry(to.to_string()).or_default().air = Some(a);
        true
    }

    /// The air waiting for `to`, if any; it is taken.
    pub(crate) fn take_air(&self, to: &str) -> Option<AirMsg> {
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.get_mut(to)?.air.take()
    }

    /// What goes out to `to` now: the ghosts, the voice packets, the want and the air first (a pose
    /// must not wait behind a border), then at most [`BORDERS_PER_STEP`] borders. Both loops of a link
    /// send this, so the order is in one place.
    fn drain(&self, to: &str) -> Vec<Out> {
        let mut out = Vec::new();
        out.extend(self.take_ghosts(to).map(Out::Ghosts));
        out.extend(self.take_voice(to).into_iter().map(Out::Voice));
        out.extend(self.take_want(to).map(Out::Want));
        out.extend(self.take_air(to).map(Out::Air));
        for _ in 0..BORDERS_PER_STEP {
            match self.next_border(to) {
                Some(b) => out.push(Out::Border(b)),
                None => break,
            }
        }
        out
    }

    /// Counts a ghost, voice, want or air message of `bytes` from `from` against its lossy budget. False
    /// past it: the message is dropped, the link is not.
    fn admit_lossy(&self, from: &str, bytes: usize) -> bool {
        let mut budgets = self.lossy.lock().unwrap_or_else(|e| e.into_inner());
        match admit_within(budgets.entry(from.to_string()).or_default(), Instant::now(), bytes, LOSSY_IN_BYTES) {
            Ok(()) => true,
            Err(first) => {
                if first {
                    tracing::warn!("{}: {from} sent more than {} MiB of ghosts, voice, wants and air in {}s; the rest are dropped until the window passes", self.world, LOSSY_IN_BYTES >> 20, BORDER_WINDOW.as_secs());
                }
                false
            }
        }
    }

    /// A ghost, voice, want or air came in from `from` over its link and passed its budget.
    fn heard_lossy(&self, from: &str) {
        let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = t.get_mut(from) {
            e.lossy_in += 1;
        }
    }

    /// May a border `b` from neighbour `from` reach the world now? Refused ones are dropped, which
    /// the world only learns of as missing chunks. They come back when the neighbour next sends its
    /// margin: on a link-up (each side sends its margins when a link comes up), or when it edits
    /// them again. A link that stays up is not resynced by the window passing.
    fn admit_border(&self, from: &str, b: &Border) -> bool {
        let mut budgets = self.budgets.lock().unwrap_or_else(|e| e.into_inner());
        match admit(budgets.entry(from.to_string()).or_default(), Instant::now(), border_size(b)) {
            Ok(()) => true,
            Err(first) => {
                if first {
                    tracing::warn!("{}: {from} sent more than {} MiB of borders in {}s; the rest are dropped until the window passes", self.world, BORDER_IN_BYTES >> 20, BORDER_WINDOW.as_secs());
                }
                false
            }
        }
    }

    /// A border came in from `from` over its link.
    fn heard_border(&self, from: &str) {
        let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = t.get_mut(from) {
            e.borders_in += 1;
        }
    }

    /// Drops what waits for `id` on its lanes (ghosts, voice, want). Called when its link comes up or
    /// goes down: a pose queued while the link was down must not go out on the next link, where it
    /// could bring back a ghost the exporter has since forgotten.
    fn clear_lanes(&self, id: &str) {
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.remove(id);
    }

    /// The neighbours now: new ones are added (not linked), gone ones forgotten.
    fn set(&self, ids: impl Iterator<Item = String>) {
        let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = BTreeMap::new();
        for id in ids {
            let e = t.remove(&id).unwrap_or_default();
            let dials = self.world < id;
            next.insert(id, Entry { dials, ..e });
        }
        *t = next;
        // a gone neighbour's queue and budget go with it
        let mut o = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
        o.retain(|id, _| t.contains_key(id));
        let mut b = self.budgets.lock().unwrap_or_else(|e| e.into_inner());
        b.retain(|id, _| t.contains_key(id));
        let mut lossy = self.lossy.lock().unwrap_or_else(|e| e.into_inner());
        lossy.retain(|id, _| t.contains_key(id));
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        lanes.retain(|id, _| t.contains_key(id));
    }

    /// May `from` dial us? Only a neighbour whose id sorts before ours: one link per pair.
    fn listens_for(&self, from: &str) -> bool {
        let t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        t.get(from).is_some_and(|e| !e.dials)
    }

    /// `id`'s link is up; returns its number (for [`Links::down`]), or None if `id` is no longer
    /// a neighbour.
    fn up(&self, id: &str) -> Option<u64> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if self.stopping() {
            return None;
        }
        let e = t.get_mut(id)?;
        e.linked = true;
        e.link = n;
        drop(t);
        self.clear_lanes(id);
        Some(n)
    }

    /// Link `n` to `id` is down (a newer link, if there is one, stays up). True when that ended the
    /// neighbour's link, so the world is told (`LinkDown`).
    fn down(&self, id: &str, n: u64) -> bool {
        let ended = {
            let mut t = self.table.lock().unwrap_or_else(|e| e.into_inner());
            match t.get_mut(id) {
                Some(e) if e.link == n && e.linked => {
                    e.linked = false;
                    true
                }
                _ => false,
            }
        };
        if ended {
            self.clear_lanes(id);
        }
        ended
    }
}

/// A number used once in a handshake, so a proof can't be replayed: from the operating system's
/// random source. None when there is none: that handshake is given up rather than run with a
/// guessable nonce.
fn nonce() -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    getrandom::fill(&mut out).ok()?;
    Some(out)
}

fn binary(m: &Answer) -> Message {
    Message::Binary(neighbour::encode(m).into())
}

/// Tell the world something a link brought. Never waits: the link task must keep answering its
/// far end, so a full queue drops the message (with a log).
fn tell(me: &str, world: &mpsc::Sender<crate::Event>, ev: crate::Event) {
    if let Err(mpsc::error::TrySendError::Full(_)) = world.try_send(ev) {
        tracing::warn!("{me}: the world's queue is full; dropped a message from a neighbour");
    }
}

/// The listening end of a link (`GET /link`): check the hail, prove ourselves, check the
/// dialler's proof, then answer pings until it goes quiet, closes, or this world stops.
/// Most handshakes not yet proved at once, across every world in this process: a hail that
/// can't prove itself holds a socket for up to the handshake's time limit, so they are capped.
const UNPROVED_MOST: usize = 32;
static UNPROVED: AtomicUsize = AtomicUsize::new(0);

/// One handshake counted in [`UNPROVED`] while it lasts.
struct Unproved;

impl Unproved {
    fn take() -> Option<Unproved> {
        let n = UNPROVED.fetch_add(1, Ordering::AcqRel);
        if n >= UNPROVED_MOST {
            UNPROVED.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Unproved)
    }
}

impl Drop for Unproved {
    fn drop(&mut self) {
        UNPROVED.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(crate) async fn listen(links: Arc<Links>, world: mpsc::Sender<crate::Event>, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    // too many unproved at once: this one waits for another day (the dialler retries)
    let Some(unproved) = Unproved::take() else {
        let _ = sink.send(binary(&Answer::Bye { why: "busy".into() })).await;
        let _ = sink.close().await;
        return;
    };
    let me = links.world.clone();
    let refuse = async |sink: &mut futures_util::stream::SplitSink<WebSocket, Message>, from: &str, why: String| {
        if !from.is_empty() {
            tracing::warn!("{me}: refused a link from {from}: {why}");
        }
        let _ = sink.send(binary(&Answer::Bye { why })).await;
        let _ = sink.close().await;
    };
    let Some(secret) = links.secret.clone() else {
        return refuse(&mut sink, "", "this world keeps no links".into()).await;
    };
    if links.stopping() {
        return refuse(&mut sink, "", "this world is stopping".into()).await;
    }
    let mut next_hail = async || -> Option<Result<Hail, String>> {
        loop {
            match tokio::time::timeout(HANDSHAKE_WITHIN, stream.next()).await.ok()?? {
                Ok(Message::Binary(b)) => {
                    // refused before it is decoded: nothing this long is a hail, and no border is sent
                    // before the link is proved
                    if b.len() > neighbour::MAX_LINK_MESSAGE {
                        return Some(Err(format!("a message of {} bytes before the link is proved", b.len())));
                    }
                    return Some(neighbour::decode_hail(&b));
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    };
    let (from, theirs) = match next_hail().await {
        Some(Ok(Hail::Hello { protocol, from, nonce })) => {
            if protocol != LINK_PROTOCOL {
                return refuse(&mut sink, &from, format!("this world speaks link protocol {LINK_PROTOCOL}, not {protocol}")).await;
            }
            (from, nonce)
        }
        Some(Err(why)) => return refuse(&mut sink, "", why).await,
        _ => return refuse(&mut sink, "", "say hello first".into()).await,
    };
    if !links.listens_for(&from) {
        return refuse(&mut sink, &from, format!("not a neighbour of {me} that dials it")).await;
    }
    let Some(ours) = nonce() else {
        return refuse(&mut sink, &from, "no random source here".into()).await;
    };
    let challenge = Answer::Challenge { world: me.clone(), nonce: ours, proof: neighbour::proof(&secret, Side::Listener, &theirs, &me, &from) };
    if sink.send(binary(&challenge)).await.is_err() {
        return;
    }
    match next_hail().await {
        Some(Ok(Hail::Proof { proof })) if neighbour::same(&proof, &neighbour::proof(&secret, Side::Dialler, &ours, &from, &me)) => {}
        _ => return refuse(&mut sink, &from, "wrong proof".into()).await,
    }
    // proved: no longer counted against the cap
    drop(unproved);
    // counted up before the dialler hears `Linked`: a world that stops meanwhile refuses here, so the
    // dialler never learns it linked (it would count the link up and clear what it asked for)
    let Some(n) = links.up(&from) else { return refuse(&mut sink, &from, "this world is stopping".into()).await };
    if sink.send(binary(&Answer::Linked)).await.is_err() {
        links.down(&from, n);
        return;
    }
    tracing::info!("{me}: linked with {from}");
    tell(&me, &world, crate::Event::LinkUp { id: from.clone() });
    let mut heard = Instant::now();
    loop {
        if world.is_closed() || heard.elapsed() > SILENT {
            break;
        }
        // what the world queued for this neighbour goes out first
        let mut gone = false;
        for o in links.drain(&from) {
            if sink.send(binary(&o.answer())).await.is_err() {
                gone = true;
                break;
            }
        }
        if gone {
            break;
        }
        match tokio::time::timeout(STEP, stream.next()).await {
            Err(_) => {}
            Ok(Some(Ok(Message::Binary(b)))) => match neighbour::decode_hail(&b) {
                Ok(Hail::Ping { t }) => {
                    heard = Instant::now();
                    if sink.send(binary(&Answer::Pong { t })).await.is_err() {
                        break;
                    }
                }
                Ok(Hail::Border(border)) => {
                    heard = Instant::now();
                    if links.admit_border(&from, &border) {
                        links.heard_border(&from);
                        tell(&me, &world, crate::Event::Border { from: from.clone(), border });
                    }
                }
                Ok(Hail::Ghosts(ghosts)) => {
                    heard = Instant::now();
                    if links.admit_lossy(&from, b.len()) {
                        links.heard_lossy(&from);
                        tell(&me, &world, crate::Event::Ghosts { from: from.clone(), ghosts });
                    }
                }
                Ok(Hail::Voice(voice)) => {
                    heard = Instant::now();
                    if links.admit_lossy(&from, b.len()) {
                        links.heard_lossy(&from);
                        tell(&me, &world, crate::Event::LinkVoice { from: from.clone(), voice });
                    }
                }
                Ok(Hail::Want(want)) => {
                    heard = Instant::now();
                    if links.admit_lossy(&from, b.len()) {
                        links.heard_lossy(&from);
                        tell(&me, &world, crate::Event::Want { from: from.clone(), want });
                    }
                }
                Ok(Hail::Air(air)) => {
                    heard = Instant::now();
                    if links.admit_lossy(&from, b.len()) {
                        links.heard_lossy(&from);
                        tell(&me, &world, crate::Event::Air { from: from.clone(), air });
                    }
                }
                // nothing else is spoken once linked
                _ => break,
            },
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => break,
            Ok(Some(Ok(_))) => {}
        }
    }
    if links.down(&from, n) {
        tell(&me, &world, crate::Event::LinkDown { id: from.clone() });
    }
    tracing::info!("{me}: link with {from} down");
    let _ = sink.close().await;
}

/// The dialling side's `vox-link` setup: one address, and what was queued while disconnected is
/// thrown away (each connection starts with a fresh hello).
struct To(String);

impl vox_link::Dial<()> for To {
    fn address(&mut self, _: &dyn Fn(())) -> Result<String, String> {
        Ok(self.0.clone())
    }
    fn drop_stale(&self) -> bool {
        true
    }
}

#[derive(Debug, PartialEq)]
enum Phase {
    /// not connected (or connecting)
    Away,
    /// hello sent with this nonce
    Hailed([u8; 32]),
    /// our proof sent
    Proved,
    Linked(u64),
}

/// One link this world dials.
struct Dialler {
    link: vox_link::Link<()>,
    url: String,
    phase: Phase,
    heard: Instant,
    pinged: Instant,
}

impl Dialler {
    fn start(me: &str, id: &str, url: &str) -> Dialler {
        let link = vox_link::spawn(&format!("link-{me}-{id}"), To(url.to_string()));
        Dialler { link, url: url.to_string(), phase: Phase::Away, heard: Instant::now(), pinged: Instant::now() }
    }

    /// Handle what has arrived and ping when due. Returns Some(why) when the link should be
    /// dropped and dialled again after [`AFTER_REFUSAL`].
    fn step(&mut self, links: &Links, world: &mpsc::Sender<crate::Event>, id: &str, secret: &str, clock: Instant) -> Option<String> {
        let me = &links.world;
        for ev in self.link.drain() {
            match ev {
                vox_link::Event::Status(s) if s == "Connected" => {
                    let Some(n) = nonce() else { return Some("no random source here".into()) };
                    self.link.send(neighbour::encode(&Hail::Hello { protocol: LINK_PROTOCOL, from: me.clone(), nonce: n }));
                    self.phase = Phase::Hailed(n);
                    self.heard = Instant::now();
                }
                vox_link::Event::Status(_) => self.lost(links, world, id),
                vox_link::Event::Data(b, _) => {
                    // before the link is up an answer is short; checked before it is decoded
                    if !matches!(self.phase, Phase::Linked(_)) && b.len() > neighbour::MAX_LINK_MESSAGE {
                        return Some(format!("a {}-byte answer before the link is up", b.len()));
                    }
                    let answer = match neighbour::decode_answer(&b) {
                        Ok(a) => a,
                        Err(e) => return Some(format!("a garbled answer ({e})")),
                    };
                    self.heard = Instant::now();
                    match (answer, &self.phase) {
                        (Answer::Challenge { world, nonce: theirs, proof }, Phase::Hailed(ours)) => {
                            // the listener must be the world we meant, and know the secret
                            if world != id || !neighbour::same(&proof, &neighbour::proof(secret, Side::Listener, ours, &world, me)) {
                                return Some(format!("{world} couldn't prove it is our neighbour"));
                            }
                            self.link.send(neighbour::encode(&Hail::Proof { proof: neighbour::proof(secret, Side::Dialler, &theirs, me, &world) }));
                            self.phase = Phase::Proved;
                        }
                        (Answer::Linked, Phase::Proved) => {
                            let Some(n) = links.up(id) else { return Some("no longer a neighbour".into()) };
                            tracing::info!("{me}: linked with {id}");
                            tell(me, world, crate::Event::LinkUp { id: id.to_string() });
                            self.phase = Phase::Linked(n);
                            self.pinged = Instant::now();
                        }
                        (Answer::Pong { .. }, Phase::Linked(_)) => {}
                        (Answer::Border(border), Phase::Linked(_)) => {
                            if links.admit_border(id, &border) {
                                links.heard_border(id);
                                tell(me, world, crate::Event::Border { from: id.to_string(), border });
                            }
                        }
                        (Answer::Ghosts(ghosts), Phase::Linked(_)) => {
                            if links.admit_lossy(id, b.len()) {
                                links.heard_lossy(id);
                                tell(me, world, crate::Event::Ghosts { from: id.to_string(), ghosts });
                            }
                        }
                        (Answer::Voice(voice), Phase::Linked(_)) => {
                            if links.admit_lossy(id, b.len()) {
                                links.heard_lossy(id);
                                tell(me, world, crate::Event::LinkVoice { from: id.to_string(), voice });
                            }
                        }
                        (Answer::Want(want), Phase::Linked(_)) => {
                            if links.admit_lossy(id, b.len()) {
                                links.heard_lossy(id);
                                tell(me, world, crate::Event::Want { from: id.to_string(), want });
                            }
                        }
                        (Answer::Air(air), Phase::Linked(_)) => {
                            if links.admit_lossy(id, b.len()) {
                                links.heard_lossy(id);
                                tell(me, world, crate::Event::Air { from: id.to_string(), air });
                            }
                        }
                        (Answer::Bye { why }, _) => return Some(why),
                        (a, _) => return Some(format!("{a:?} out of turn")),
                    }
                }
                vox_link::Event::Text(_) | vox_link::Event::App(()) => {}
            }
        }
        if self.phase != Phase::Away && self.heard.elapsed() > SILENT {
            return Some("silent".into());
        }
        if matches!(self.phase, Phase::Linked(_)) {
            for o in links.drain(id) {
                self.link.send(neighbour::encode(&o.hail()));
            }
        }
        if matches!(self.phase, Phase::Linked(_)) && self.pinged.elapsed() >= PING_EVERY {
            self.pinged = Instant::now();
            let t = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.link.send(neighbour::encode(&Hail::Ping { t }));
        }
        None
    }

    /// The connection went: if it was linked, it's down (vox-link dials again by itself).
    fn lost(&mut self, links: &Links, world: &mpsc::Sender<crate::Event>, id: &str) {
        if let Phase::Linked(n) = self.phase {
            if links.down(id, n) {
                tell(&links.world, world, crate::Event::LinkDown { id: id.to_string() });
            }
            tracing::info!("{}: link with {id} down", links.world);
        }
        self.phase = Phase::Away;
    }
}

/// How long to wait before dialling a world that has refused us `times` in a row, and whether the
/// refusal is worth a log line. The first wait is [`AFTER_REFUSAL`] and each one after it doubles,
/// up to [`REFUSAL_WAIT_MOST`]. Only the refusals that change the wait are logged, so a neighbour
/// that never takes us writes a handful of lines rather than one every five seconds.
fn refusal_wait(times: u32) -> (Duration, bool) {
    let step = times.saturating_sub(1).min(16);
    let wait = AFTER_REFUSAL.saturating_mul(1u32 << step);
    if wait < REFUSAL_WAIT_MOST {
        return (wait, true);
    }
    // at the cap: said only the first time, when the try before it was still below
    (REFUSAL_WAIT_MOST, wait / 2 < REFUSAL_WAIT_MOST)
}

/// What a status page said a world is called: its id (None: no answer, or not a world id), and
/// when it was asked.
struct Lookup {
    id: Option<String>,
    at: Instant,
    asking: bool,
}

/// Keep the links to this world's neighbours, as `plan` says they are, until the world stops
/// (`world` closes). Dials the neighbours whose ids sort after ours; the others dial us.
pub(crate) async fn keep_links(links: Arc<Links>, plan: watch::Receiver<Vec<Target>>, world: mpsc::Sender<crate::Event>) {
    let Some(secret) = links.secret.clone() else { return };
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(2)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("{}: no links to neighbours: {e}", links.world),
    };
    let lookups: Arc<Mutex<HashMap<String, Lookup>>> = Arc::default();
    let mut dialling: HashMap<String, Dialler> = HashMap::new();
    let mut wait_until: HashMap<String, Instant> = HashMap::new();
    // refusals in a row, by world, for the wait between tries (see `refusal_wait`)
    let mut refusals: HashMap<String, u32> = HashMap::new();
    let mut looked = None::<Instant>;
    let clock = Instant::now();
    let mut every = tokio::time::interval(STEP);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // a stopping world (`Links::stop`) ends this loop too: its diallers stop with it, so no link is
    // dialled from a world that is going down
    while !world.is_closed() && !links.stopping() {
        every.tick().await;
        let targets = plan.borrow().clone();
        // worlds known by a url: ask their status pages what they're called, now and then
        if looked.is_none_or(|t: Instant| t.elapsed() >= LOOKUP_EVERY) {
            looked = Some(Instant::now());
            let mut l = lookups.lock().unwrap_or_else(|e| e.into_inner());
            l.retain(|url, _| targets.iter().any(|t| t.status.as_ref() == Some(url)));
            for url in targets.iter().filter(|t| t.id.is_none()).filter_map(|t| t.status.clone()) {
                let due = l.get(&url).is_none_or(|k| !k.asking && (k.id.is_none() || k.at.elapsed() >= LOOKUP_KEPT));
                if !due {
                    continue;
                }
                let had = l.get(&url).and_then(|k| k.id.clone());
                l.insert(url.clone(), Lookup { id: had, at: Instant::now(), asking: true });
                let (http, lookups) = (http.clone(), lookups.clone());
                tokio::spawn(async move {
                    let got = match http.get(&url).send().await {
                        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok(),
                        _ => None,
                    };
                    let id = got.and_then(|v| v["world"].as_str().map(String::from)).filter(|w| neighbour::valid_world(w));
                    let mut l = lookups.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(k) = l.get_mut(&url) {
                        *k = Lookup { id, at: Instant::now(), asking: false };
                    }
                });
            }
        }
        // the neighbours now, by id, with where each answers
        let mut want: BTreeMap<String, String> = BTreeMap::new();
        {
            let l = lookups.lock().unwrap_or_else(|e| e.into_inner());
            for t in &targets {
                let id = t.id.clone().or_else(|| l.get(t.status.as_ref()?)?.id.clone());
                if let Some(id) = id.filter(|id| *id != links.world) {
                    want.entry(id).or_insert_with(|| t.link.clone());
                }
            }
        }
        links.set(want.keys().cloned());
        // links to worlds no longer neighbours (or now somewhere else) are dropped
        dialling.retain(|id, d| want.get(id) == Some(&d.url));
        wait_until.retain(|id, _| want.contains_key(id));
        refusals.retain(|id, _| want.contains_key(id));
        // a link that came up is a fresh start: the next refusal waits from the beginning again
        for (id, d) in &dialling {
            if matches!(d.phase, Phase::Linked(_)) {
                refusals.remove(id);
            }
        }
        for (id, url) in want.iter().filter(|(id, _)| links.world < **id) {
            if !dialling.contains_key(id) && wait_until.get(id).is_none_or(|t| Instant::now() >= *t) {
                dialling.insert(id.clone(), Dialler::start(&links.world, id, url));
            }
        }
        let mut dropped = Vec::new();
        for (id, d) in dialling.iter_mut() {
            if let Some(why) = d.step(&links, &world, id, &secret, clock) {
                d.lost(&links, &world, id);
                let times = refusals.entry(id.clone()).and_modify(|n| *n = n.saturating_add(1)).or_insert(1);
                let (wait, say) = refusal_wait(*times);
                if say {
                    tracing::warn!("{}: link to {id} refused: {why} (trying again in {} s)", links.world, wait.as_secs());
                }
                dropped.push((id.clone(), wait));
            }
        }
        for (id, wait) in dropped {
            dialling.remove(&id);
            wait_until.insert(id, Instant::now() + wait);
        }
    }
    // dropping the diallers stops their threads
    for (id, mut d) in dialling {
        d.lost(&links, &world, &id);
    }
}

// the tests in `ghosts.rs` drive a real `Links` through these four; production keeps them private
#[cfg(test)]
impl Links {
    pub(crate) fn take_ghosts_for_test(&self, to: &str) -> Option<Ghosts> {
        self.take_ghosts(to)
    }

    pub(crate) fn set_for_test(&self, ids: impl Iterator<Item = String>) {
        self.set(ids);
    }

    pub(crate) fn up_for_test(&self, id: &str) -> Option<u64> {
        self.up(id)
    }

    pub(crate) fn down_for_test(&self, id: &str, n: u64) -> bool {
        self.down(id, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_that_keeps_refusing_is_dialled_less_and_less() {
        // the first few tries are quick, and each is said once
        assert_eq!(refusal_wait(1), (Duration::from_secs(5), true));
        assert_eq!(refusal_wait(2), (Duration::from_secs(10), true));
        assert_eq!(refusal_wait(3), (Duration::from_secs(20), true));
        // then the wait reaches its cap and stays there; only the one that reaches it is said, so
        // a neighbour that never takes us writes a handful of lines, not one every five seconds
        assert_eq!(refusal_wait(6), (Duration::from_secs(160), true));
        assert_eq!(refusal_wait(7), (REFUSAL_WAIT_MOST, true));
        assert_eq!(refusal_wait(8), (REFUSAL_WAIT_MOST, false));
        assert_eq!(refusal_wait(100), (REFUSAL_WAIT_MOST, false));
        // and nothing overflows, however long it goes on
        assert_eq!(refusal_wait(u32::MAX), (REFUSAL_WAIT_MOST, false));
    }

    #[test]
    fn neighbours_are_only_on_this_host() {
        let tiles = vec!["atlas-earth-1-0".to_string()];
        let urls: Vec<String> = [":7781", "/w/yard/ws", "wss://elsewhere.example/w/x/ws", "dungeon:crypt", ":x", "/w/../ws", ":"].map(String::from).to_vec();
        let hosted = plan(&tiles, &urls, "ws://127.0.0.1:7790", true, None);
        assert_eq!(
            hosted,
            vec![
                Target { id: Some("atlas-earth-1-0".into()), status: None, link: "ws://127.0.0.1:7790/w/atlas-earth-1-0/link".into() },
                Target { id: None, status: Some("http://127.0.0.1:7790/w/7781/".into()), link: "ws://127.0.0.1:7790/w/7781/link".into() },
                Target { id: None, status: Some("http://127.0.0.1:7790/w/yard/".into()), link: "ws://127.0.0.1:7790/w/yard/link".into() },
            ]
        );
        // a lone server: `:7781` is the server on that port of this machine
        let lone = plan(&[], &[":7781".into()], "ws://127.0.0.1:7780", false, None);
        assert_eq!(lone, vec![Target { id: None, status: Some("http://127.0.0.1:7781/".into()), link: "ws://127.0.0.1:7781/link".into() }]);
        let v6 = plan(&[], &[":7781".into()], "ws://[::1]:7780/", false, None);
        assert_eq!(v6[0].link, "ws://[::1]:7781/link");
    }

    #[test]
    fn the_lower_id_dials() {
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set(["atlas-earth-0-0".to_string(), "atlas-earth-2-0".to_string()].into_iter());
        assert!(l.listens_for("atlas-earth-0-0"));
        assert!(!l.listens_for("atlas-earth-2-0"), "we dial that one");
        assert!(!l.listens_for("yard"), "not a neighbour");
        let n = l.up("atlas-earth-0-0").unwrap();
        let m = l.up("atlas-earth-0-0").unwrap();
        l.down("atlas-earth-0-0", n);
        assert!(l.list()[0].linked, "the newer link stays up");
        l.down("atlas-earth-0-0", m);
        assert!(!l.list()[0].linked);
    }

    /// A ghost pose of connection `id` at `x`, with a small blob and no intro.
    fn pose(id: u32, x: f32) -> vox_core::neighbour::GhostPose {
        vox_core::neighbour::GhostPose { id, account: None, at: [x, 0.0, 0.0], blob: vec![1; 8], intro: None }
    }

    /// A voice packet of connection `id`: a valid packet of silence.
    fn voice(id: u32) -> LinkVoice {
        let packet = vox_core::wire::VoicePacket {
            channel: vox_core::wire::VOICE_NEARBY,
            seq: id,
            samples: vox_core::wire::VOICE_SAMPLES,
            pred: 0,
            index: 0,
            data: vec![0; vox_core::wire::VOICE_BYTES],
        };
        LinkVoice { from: [0, 1], id, at: [0.0, 0.0, 0.0], packet }
    }

    #[test]
    fn lanes_are_latest_wins() {
        let to = "atlas-earth-0-0";
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set([to.to_string()].into_iter());
        assert!(!l.put_ghosts("yard", Ghosts { from: [0, 1], players: vec![pose(5, 1.0)], gone: vec![] }), "not a neighbour");
        // a newer message replaces pose 5 and takes pose 6 out of the waiting message
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(5, 1.0), pose(6, 1.0)], gone: vec![] }));
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(5, 2.0)], gone: vec![6] }));
        let g = l.take_ghosts(to).unwrap();
        assert_eq!(g.players.len(), 1);
        assert_eq!(g.players[0].at[0], 2.0, "the newer pose replaces the older one");
        assert_eq!(g.gone, vec![6]);
        assert!(l.take_ghosts(to).is_none(), "the lane holds one message, taken once");
        // an intro is sent once: a newer pose without one keeps the waiting pose's intro
        let intro = vox_core::neighbour::Intro { name: "Sam".into(), avatar: vec![2; 4] };
        let mut named = pose(7, 1.0);
        named.intro = Some(intro.clone());
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![named], gone: vec![] }));
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(7, 3.0)], gone: vec![] }));
        let g = l.take_ghosts(to).unwrap();
        assert_eq!(g.players.len(), 1);
        assert_eq!(g.players[0].at[0], 3.0, "the newer pose's place");
        assert_eq!(g.players[0].intro, Some(intro), "the intro it replaces is kept");
        // the voice lane is a ring: when it is full the oldest packet goes
        for id in 0..=VOICE_LANE_MOST as u32 {
            assert!(l.put_voice(to, voice(id)));
        }
        let v = l.take_voice(to);
        assert_eq!(v.len(), VOICE_LANE_MOST);
        assert_eq!(v[0].id, 1, "packet 0 was the oldest and went");
        // the want is the latest one
        assert!(l.put_want(to, Want { from: [0, 1], rect: Some([[0, 0], [1, 1]]) }));
        assert!(l.put_want(to, Want { from: [0, 1], rect: Some([[2, 2], [3, 3]]) }));
        assert_eq!(l.take_want(to).unwrap().rect, Some([[2, 2], [3, 3]]));
        assert!(l.take_want(to).is_none());
    }

    #[test]
    fn air_is_latest_wins_and_goes_before_borders() {
        let to = "atlas-earth-0-0";
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set([to.to_string()].into_iter());
        let air = |x: f32| AirMsg { from: [0, 1], strip: vox_core::weather::Strip { n: 1, ny: 1, cell: [8.0, 5.0, 8.0], fields: vec![x; 7] } };
        assert!(!l.put_air("yard", air(1.0)), "not a neighbour");
        assert!(l.put_air(to, air(1.0)));
        assert!(l.put_air(to, air(2.0)), "the newer strip replaces the waiting one");
        assert_eq!(l.take_air(to).unwrap().strip.fields[0], 2.0);
        assert!(l.take_air(to).is_none(), "taken once");
        // the air leaves ahead of the borders, after the lanes before it
        assert!(l.send_border(to, border_of(100)));
        assert!(l.put_air(to, air(3.0)));
        let out = l.drain(to);
        assert!(matches!(out.first(), Some(Out::Air(_))), "the air lane goes before the borders");
        assert!(matches!(out.get(1), Some(Out::Border(_))));
        // a link change drops the waiting air with the other lanes
        assert!(l.put_air(to, air(4.0)));
        let n = l.up(to).unwrap();
        assert!(l.take_air(to).is_none(), "cleared at link-up");
        assert!(l.put_air(to, air(5.0)));
        assert!(l.down(to, n));
        assert!(l.take_air(to).is_none(), "and at link-down");
    }

    #[test]
    fn lanes_are_cleared_when_the_link_changes() {
        let to = "atlas-earth-0-0";
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set([to.to_string()].into_iter());
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(5, 1.0)], gone: vec![] }));
        assert!(l.put_want(to, Want { from: [0, 1], rect: None }));
        let n = l.up(to).unwrap();
        assert!(l.take_ghosts(to).is_none(), "what waited while the link was down is dropped at link-up");
        assert!(l.take_want(to).is_none());
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(5, 1.0)], gone: vec![] }));
        assert!(l.down(to, n));
        assert!(l.take_ghosts(to).is_none(), "and at link-down");
    }

    #[test]
    fn poses_do_not_wait_behind_borders() {
        let to = "atlas-earth-0-0";
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set([to.to_string()].into_iter());
        for _ in 0..OUTBOX_MOST {
            assert!(l.send_border(to, border_of(100)));
        }
        assert!(l.put_ghosts(to, Ghosts { from: [0, 1], players: vec![pose(5, 1.0)], gone: vec![] }));
        let first = l.drain(to);
        assert!(matches!(first.first(), Some(Out::Ghosts(_))), "the ghost lane goes first");
        assert_eq!(first.len(), 1 + BORDERS_PER_STEP, "then at most four borders");
        assert!(first[1..].iter().all(|o| matches!(o, Out::Border(_))));
        assert_eq!(l.drain(to).len(), BORDERS_PER_STEP, "the next step sends the next four");
    }

    #[test]
    fn nonces_differ() {
        assert_ne!(nonce().unwrap(), nonce().unwrap());
    }

    /// A border of `n` bytes of data (one chunk, with its overhead counted by `border_size`).
    fn border_of(n: usize) -> Border {
        Border { from: [0, 1], chunks: vec![BorderChunk { key: [0, 0, 0], version: 0, data: vec![0; n - CHUNK_OVERHEAD] }] }
    }

    #[test]
    fn a_window_admits_up_to_its_budget_then_refuses() {
        let t0 = Instant::now();
        let mut b = Budget::default();
        let half = BORDER_IN_BYTES / 2;
        assert_eq!(admit(&mut b, t0, half), Ok(()));
        assert_eq!(admit(&mut b, t0, half), Ok(()), "exactly the budget is admitted");
        assert_eq!(admit(&mut b, t0, 1), Err(true), "the first refusal in a window is marked");
        assert_eq!(admit(&mut b, t0 + Duration::from_secs(9), 1), Err(false), "still the same window");
        assert_eq!(b.bytes, BORDER_IN_BYTES, "refused borders are not counted");
    }

    #[test]
    fn a_full_window_starts_afresh() {
        let t0 = Instant::now();
        let mut b = Budget::default();
        assert_eq!(admit(&mut b, t0, BORDER_IN_BYTES), Ok(()));
        assert!(admit(&mut b, t0 + Duration::from_secs(9), 1).is_err());
        // ten seconds on, the count is back to nothing, and the first refusal is marked again
        assert_eq!(admit(&mut b, t0 + BORDER_WINDOW, 1), Ok(()));
        assert_eq!(b.bytes, 1);
        assert_eq!(admit(&mut b, t0 + BORDER_WINDOW, BORDER_IN_BYTES), Err(true));
    }

    #[test]
    fn a_neighbour_over_its_budget_does_not_use_up_another() {
        let l = Links::new("atlas-earth-1-0".into(), Some("s".into()));
        l.set(["atlas-earth-0-0".to_string(), "atlas-earth-2-0".to_string()].into_iter());
        let big = border_of(BORDER_IN_BYTES / 2 + 1);
        assert!(l.admit_border("atlas-earth-0-0", &big));
        assert!(!l.admit_border("atlas-earth-0-0", &big), "over the window's budget");
        assert!(l.admit_border("atlas-earth-2-0", &big), "the other neighbour has its own budget");
        // a neighbour that goes is forgotten, with its count
        l.set(["atlas-earth-2-0".to_string()].into_iter());
        assert!(!l.budgets.lock().unwrap().contains_key("atlas-earth-0-0"));
    }
}
