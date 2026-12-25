//! The ghosts between neighbouring planet tiles (docs/design/planet-edges.md, *Players across the
//! edge*; beads E2b to E2d). Two halves:
//!
//! - [`Book`] is the receiving side: the ghosts a neighbour sends us, as this tile shows them.
//! - [`Exporter`] is the sending side: the players near the edge a neighbour shares with us, and
//!   what changed for them since the last message to it.
//!
//! The book keeps them apart from the world's players, so a ghost is never a player: it is not
//! counted by the status, `max_players`, the presence report or the idle check, and no script can
//! name or move it. Every message is checked as if a stranger sent it (the sender must be the
//! tile across one open edge, its ids and poses must be in range), and one failed check refuses
//! the whole message. A ghost goes when its neighbour says it has gone, when the link drops, when
//! its account joins this tile for real, or after two seconds of silence.
//!
//! The two halves are pure: neither opens a socket or touches `WorldState`. The world's part is in
//! `impl WorldState` at the end of this file: the export hook (E2d) gives the [`Exporter`] its
//! [`Candidate`]s and queues what it builds on the links; the import (E2e) turns the book's
//! [`Change`]s into the messages the players and watchers near a ghost are sent.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::{Duration, Instant},
};

use vox_core::{
    Bounds,
    neighbour::{GHOST_AVATAR, GHOST_ID_BASE, GHOST_ID_LAST, GHOST_POSE_BLOB, GhostPose, Ghosts, Intro, LinkVoice, MAX_GHOST_GONE, MAX_GHOSTS, MAX_GHOSTS_MESSAGE, MAX_NAME},
    terrain::{EDGES, TILE, Tile},
    wire::{self, ToClient, VOICE_NEARBY, VoicePacket},
    world::{Bucket, CHUNK},
};

use axum::extract::ws::Message;
use tokio::sync::mpsc;

use crate::{MAX_VOICE_PER_SECOND, VOICE_BURST, WorldState, world::{VoiceWho, voice_audience}};

/// A ghost is gone after this long with no pose. Its neighbour sends a pose each time the
/// player moves, so a player who stays put is still heard from in time.
const SILENT: Duration = Duration::from_secs(2);
/// How far from the shared edge a ghost may be, in blocks: 128 m (the same reach a player's
/// export uses), plus one chunk of slack.
const REACH: f32 = vox_core::in_blocks(128.0);
/// A player the neighbour was sent this long ago is sent its intro again with its next pose. Half of
/// [`SILENT`]: the neighbour drops a ghost after `SILENT` with no pose, and this sender cannot see
/// that, so it sends the intro early. An early intro costs one `Left` and one `Joined`; a late one
/// leaves the player invisible across the edge.
const STALE: Duration = Duration::from_secs(1);

/// The offset from `me`'s frame to the sender's, in blocks: `(sender - me) × TILE` on x and z,
/// with the x part taken to the nearest copy across a planet that wraps east to west (as
/// `world.rs`'s `wrap` does for chunk keys), and y 0. Adding it to a position in the sender's
/// blocks gives the same place in `me`'s blocks.
pub fn offset(sender: [i32; 2], me: [i32; 2], planet_tiles_wide: i32) -> [i32; 3] {
    let dx = wrap(i64::from(sender[0]) - i64::from(me[0]), i64::from(planet_tiles_wide));
    let dz = i64::from(sender[1]) - i64::from(me[1]);
    [blocks(dx), 0, blocks(dz)]
}

/// `v` taken to its nearest copy on a planet `span` tiles round, in `(-span/2, span/2]`. A copy
/// of `world.rs`'s `wrap`, which is private there.
fn wrap(v: i64, span: i64) -> i64 {
    if span <= 0 {
        return v;
    }
    let m = v.rem_euclid(span);
    if m > span / 2 { m - span } else { m }
}

/// `tiles` tiles as blocks. The sender's tile is one the atlas names, so this is far from the
/// limit; the clamp costs nothing and keeps a bad number from wrapping.
fn blocks(tiles: i64) -> i32 {
    (tiles * i64::from(TILE)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// The direction from `me` to the tile `from` when that tile is across exactly one open edge of
/// `me` and says it is at `at`. A planet two tiles across has the same tile on two edges, and is
/// refused: one neighbour, one shared edge.
fn side_of(from: &str, at: [i32; 2], me: &Tile) -> Result<[i32; 2], String> {
    let open = me.edges();
    let sides: Vec<[i32; 2]> = EDGES
        .iter()
        .filter(|(name, d)| open.contains(name) && me.next(*d).is_some_and(|n| n.id() == from && n.at == at))
        .map(|(_, d)| *d)
        .collect();
    match sides.as_slice() {
        [d] => Ok(*d),
        [] => Err(format!("{from} is not the tile across an open edge")),
        _ => Err(format!("{from} is across two edges")),
    }
}

/// Within reach of the edge the sender shares with us. The sender lies at `d` from us, so the
/// shared edge is its side turned to us: its west edge when it is east of us (`d` = `[1, 0]`).
fn in_reach(at: [f32; 3], d: [i32; 2], b: Bounds) -> bool {
    let (axis, edge) = match d {
        [1, 0] => (0, b.lo[0]),
        [-1, 0] => (0, b.hi[0]),
        [0, 1] => (2, b.lo[2]),
        _ => (2, b.hi[2]),
    };
    (at[axis] - edge as f32).abs() <= REACH + CHUNK as f32
}

/// Within the sender's bounds with the slack a player's pose gets (`ToServer::Pose` in `world.rs`):
/// 64 blocks out on x and z, 64 below and 128 above on y.
fn in_sender_bounds(at: [f32; 3], b: Bounds) -> bool {
    at[0] > (b.lo[0] - 64) as f32
        && at[0] < (b.hi[0] + 64) as f32
        && at[2] > (b.lo[2] - 64) as f32
        && at[2] < (b.hi[2] + 64) as f32
        && at[1] > (b.lo[1] - 64) as f32
        && at[1] < (b.hi[1] + 128) as f32
}

/// What a pose costs in a message besides its blob and its intro's name and avatar: the id, the
/// account, the position and the lengths, rounded up. Counted against [`MAX_GHOSTS_MESSAGE`], which
/// the receiver checks on the encoded message, so a message with many first-time intros is cut
/// short and the rest wait for the next.
const POSE_BYTES: usize = 96;

/// What the world must do after a message. The world sends the messages: `Appeared` and `Moved`
/// to the players who should see the ghost, `Gone` as `Left` to those in `told`.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// a new ghost, with its local id, its name and avatar, and the offset from the sender's
    /// blocks to ours
    Appeared { ghost: u32, name: String, avatar: Vec<u8>, offset: [i32; 3] },
    /// a new pose, where the ghost is now in this tile's blocks
    Moved { ghost: u32, at: [f32; 3], blob: Vec<u8> },
    /// the ghost is gone; `told` are the connections that were shown it, in order
    Gone { ghost: u32, told: Vec<u64> },
}

/// One ghost this tile holds.
struct Ghost {
    /// its id in this tile's range (`GHOST_ID_BASE` up to `GHOST_ID_LAST`)
    local: u32,
    /// the sender's account; it stays on the link, and only checks a join here
    account: Option<u64>,
    name: String,
    avatar: Vec<u8>,
    /// when its last message came
    heard: Instant,
    /// its voice, held to the same rate as a player's
    voice: Bucket,
    /// the connections shown this ghost
    told: HashSet<u64>,
    /// the offset from the sender's blocks to ours, sent with `Elsewhere` when a player is shown it
    offset: [i32; 3],
}

/// The ghosts this tile holds, by neighbour and the neighbour's own id for them.
pub struct Book {
    ghosts: HashMap<(String, u32), Ghost>,
    /// the local ids in use
    used: HashSet<u32>,
    /// where the next search for a free local id starts
    next: u32,
    /// the neighbours whose refused message was logged since their link last dropped: a stranger
    /// that keeps sending bad messages is logged once, not each time
    refused: HashSet<String>,
}

impl Default for Book {
    fn default() -> Self {
        Book { ghosts: HashMap::new(), used: HashSet::new(), next: GHOST_ID_BASE, refused: HashSet::new() }
    }
}

impl Book {
    /// Checks and applies one `Ghosts` message from neighbour `from`, which this tile reads as
    /// `me`. `bounds` are the sender's bounds (every tile of a planet has the same). A message
    /// that fails any check changes nothing and says why.
    pub fn apply(&mut self, from: &str, g: &Ghosts, me: &Tile, bounds: Bounds, now: Instant) -> Result<Vec<Change>, String> {
        let Some(planet) = me.planet.as_ref() else {
            return Err("this world is not a planet's tile".into());
        };
        let d = side_of(from, g.from, me)?;
        let off = offset(g.from, me.at, planet.size[0]);
        if g.players.len() > MAX_GHOSTS || g.gone.len() > MAX_GHOST_GONE {
            return Err("too many ghosts in one message".into());
        }
        if g.gone.iter().any(|&id| id >= GHOST_ID_BASE) {
            return Err("a gone id is outside the sender's range".into());
        }
        let mut ids = HashSet::new();
        for p in &g.players {
            if p.id >= GHOST_ID_BASE {
                return Err(format!("ghost id {} is outside the sender's range", p.id));
            }
            if !ids.insert(p.id) {
                return Err(format!("ghost id {} is in the message twice", p.id));
            }
            if !p.at.iter().all(|v| v.is_finite()) {
                return Err(format!("ghost {} has a position that is not finite", p.id));
            }
            if !in_sender_bounds(p.at, bounds) {
                return Err(format!("ghost {} is outside the sender's world", p.id));
            }
            if !in_reach(p.at, d, bounds) {
                return Err(format!("ghost {} is not near the edge it faces", p.id));
            }
            if p.blob.len() > GHOST_POSE_BLOB {
                return Err(format!("ghost {} has a pose over {GHOST_POSE_BLOB} bytes", p.id));
            }
            if let Some(i) = &p.intro {
                if i.avatar.len() > GHOST_AVATAR {
                    return Err(format!("ghost {} has an avatar over {GHOST_AVATAR} bytes", p.id));
                }
                if i.name.chars().count() > MAX_NAME || i.name.chars().any(char::is_control) {
                    return Err(format!("ghost {} has a bad name", p.id));
                }
            }
        }
        // what this neighbour holds once its gone ids are removed, and the ones it adds: at most
        // MAX_GHOSTS from one neighbour
        let mut held: HashSet<u32> = self.ghosts.keys().filter(|(f, _)| f.as_str() == from).map(|(_, id)| *id).collect();
        for id in &g.gone {
            held.remove(id);
        }
        let fresh = g.players.iter().filter(|p| !held.contains(&p.id)).count();
        if held.len() + fresh > MAX_GHOSTS {
            return Err(format!("more than {MAX_GHOSTS} ghosts from {from}"));
        }

        let mut out = Vec::new();
        for id in &g.gone {
            out.extend(self.remove(from, *id));
        }
        for p in &g.players {
            let here = [p.at[0] + off[0] as f32, p.at[1] + off[1] as f32, p.at[2] + off[2] as f32];
            if let Some(i) = &p.intro {
                // an intro starts the ghost afresh, so a name or avatar change reaches the players
                // who had the old one
                out.extend(self.remove(from, p.id));
                // the ids are never all in use, so this only skips a ghost in the impossible case
                let Some(local) = self.alloc() else { continue };
                let ghost = Ghost {
                    local,
                    account: p.account,
                    name: i.name.clone(),
                    avatar: i.avatar.clone(),
                    heard: now,
                    voice: Bucket::new(MAX_VOICE_PER_SECOND, VOICE_BURST),
                    told: HashSet::new(),
                    offset: off,
                };
                self.ghosts.insert((from.to_string(), p.id), ghost);
                out.push(Change::Appeared { ghost: local, name: i.name.clone(), avatar: i.avatar.clone(), offset: off });
            }
            // a pose for a ghost this tile does not hold, with no intro, has nothing to name it by
            if let Some(gh) = self.ghosts.get_mut(&(from.to_string(), p.id)) {
                gh.heard = now;
                out.push(Change::Moved { ghost: gh.local, at: here, blob: p.blob.clone() });
            }
        }
        Ok(out)
    }

    /// Removes the ghosts that have been silent for [`SILENT`] at `now`.
    pub fn expire(&mut self, now: Instant) -> Vec<Change> {
        let mut stale: Vec<(String, u32)> = self
            .ghosts
            .iter()
            .filter(|(_, g)| now.saturating_duration_since(g.heard) >= SILENT)
            .map(|(k, _)| k.clone())
            .collect();
        stale.sort();
        stale.iter().filter_map(|(from, id)| self.remove(from, *id)).collect()
    }

    /// Removes every ghost from neighbour `from`: its link dropped.
    pub fn drop_link(&mut self, from: &str) -> Vec<Change> {
        self.refused.remove(from);
        let mut keys: Vec<(String, u32)> = self.ghosts.keys().filter(|(f, _)| f.as_str() == from).cloned().collect();
        keys.sort();
        keys.iter().filter_map(|(f, id)| self.remove(f, *id)).collect()
    }

    /// Removes every ghost of `account`, from any neighbour: that account joined this tile.
    pub fn drop_account(&mut self, account: u64) -> Vec<Change> {
        let mut keys: Vec<(String, u32)> = self.ghosts.iter().filter(|(_, g)| g.account == Some(account)).map(|(k, _)| k.clone()).collect();
        keys.sort();
        keys.iter().filter_map(|(f, id)| self.remove(f, *id)).collect()
    }

    /// True the first time a refused message from `from` is seen since its link last dropped; the
    /// world logs a refusal only then.
    pub fn first_refusal(&mut self, from: &str) -> bool {
        self.refused.insert(from.to_string())
    }

    /// The ghost with local id `local`, if this tile holds it.
    fn by_local_mut(&mut self, local: u32) -> Option<&mut Ghost> {
        self.ghosts.values_mut().find(|g| g.local == local)
    }

    /// The local id of neighbour `from`'s ghost `id`, if this tile holds it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn local_of(&self, from: &str, id: u32) -> Option<u32> {
        self.ghosts.get(&(from.to_string(), id)).map(|g| g.local)
    }

    /// Takes one of the voice tokens of neighbour `from`'s ghost `id` at `now` (seconds). Its local
    /// id and offset when it had one; `None` when the ghost is not held or its rate is spent.
    pub fn take_voice(&mut self, from: &str, id: u32, now: f64) -> Option<(u32, [i32; 3])> {
        let g = self.ghosts.get_mut(&(from.to_string(), id))?;
        g.voice.take(now).then_some((g.local, g.offset))
    }

    // the three below are used by the tests only: the world reaches a ghost by its local id and
    // edits its `told` set directly (`show_ghost`)
    /// Marks connection `conn` as shown ghost `id` of `from`. True when it was not shown it before.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn tell(&mut self, from: &str, id: u32, conn: u64) -> bool {
        self.ghosts.get_mut(&(from.to_string(), id)).is_some_and(|g| g.told.insert(conn))
    }

    /// Forgets connection `conn` on every ghost: it left this tile.
    pub fn leave(&mut self, conn: u64) {
        for g in self.ghosts.values_mut() {
            g.told.remove(&conn);
        }
    }

    /// The next free local id in this tile's range, or None when the range is full.
    fn alloc(&mut self) -> Option<u32> {
        let span = GHOST_ID_LAST - GHOST_ID_BASE + 1;
        let mut id = self.next;
        for _ in 0..span {
            if !self.used.contains(&id) {
                self.used.insert(id);
                self.next = if id >= GHOST_ID_LAST { GHOST_ID_BASE } else { id + 1 };
                return Some(id);
            }
            id = if id >= GHOST_ID_LAST { GHOST_ID_BASE } else { id + 1 };
        }
        None
    }

    /// Removes one ghost and frees its local id; its `Gone` says who was told of it.
    fn remove(&mut self, from: &str, id: u32) -> Option<Change> {
        let g = self.ghosts.remove(&(from.to_string(), id))?;
        self.used.remove(&g.local);
        let mut told: Vec<u64> = g.told.into_iter().collect();
        told.sort_unstable();
        Some(Change::Gone { ghost: g.local, told })
    }
}

/// A player near the edge, as the world gives it to the export.
pub struct Candidate<'a> {
    /// the player's connection number. `build` does not send it: a ghost is known by `id`.
    #[allow(dead_code)]
    pub conn: u64,
    /// its id on the wire: the connection number, below `GHOST_ID_BASE`
    pub id: u32,
    /// the player's account, if it is signed in; sent with each pose, so the receiver can drop the
    /// ghost when the account joins it for real
    pub account: Option<u64>,
    /// the display name; the intro sends it cut to `MAX_NAME` characters, without control characters
    pub name: &'a str,
    /// the avatar's bytes; the intro sends them only up to `GHOST_AVATAR`, otherwise none
    pub avatar: &'a [u8],
    /// where it stands, in the sender's blocks
    pub at: [f32; 3],
    /// its pose as the clients send it
    pub blob: &'a [u8],
    /// counts the player's pose changes: a pose is sent only when this moved
    pub pose_n: u64,
}

/// What each neighbour has been sent: for each player it holds, the pose count it holds it at and
/// when that was sent.
/// Only what was sent is kept, so a neighbour holds at most [`MAX_GHOSTS`] players, as its check
/// on a message wants.
#[derive(Default)]
pub struct Exporter {
    sent: HashMap<String, HashMap<u32, (u64, Instant)>>,
}

impl Exporter {
    /// The message for neighbour `to`, which lies at `d` from this tile (`from` is this tile):
    /// the players within [`REACH`] of the edge it shares with us, and not past it, that it does
    /// not hold yet (with an intro) or whose pose changed; and the players it holds that are no
    /// longer near, as `gone`. The caller never passes a witness. `None` when there is nothing to
    /// say.
    pub fn build<'a>(&mut self, to: &str, from: [i32; 2], d: [i32; 2], bounds: Bounds, players: impl Iterator<Item = Candidate<'a>>) -> Option<Ghosts> {
        self.build_at(to, from, d, bounds, players, Instant::now())
    }

    /// [`Exporter::build`] at `now`, so a test can run the clock. A player sent more than [`STALE`]
    /// before is sent its intro again with its next pose: the neighbour may have dropped it on its
    /// own silence check while this side saw nothing change.
    pub fn build_at<'a>(
        &mut self,
        to: &str,
        from: [i32; 2],
        d: [i32; 2],
        bounds: Bounds,
        players: impl Iterator<Item = Candidate<'a>>,
        now: Instant,
    ) -> Option<Ghosts> {
        // by id, so the cut to MAX_GHOSTS is the same every time
        let near: BTreeMap<u32, Candidate<'a>> = players
            .filter(|c| c.id < GHOST_ID_BASE && near_edge(c.at, d, bounds))
            .map(|c| (c.id, c))
            .collect();
        let sent = self.sent.entry(to.to_string()).or_default();
        let mut gone: Vec<u32> = sent.keys().filter(|id| !near.contains_key(id)).copied().collect();
        gone.sort_unstable();
        // past the cap the rest stay held, and go in a later message
        gone.truncate(MAX_GHOST_GONE);
        for id in &gone {
            sent.remove(id);
        }

        let mut out = Vec::new();
        let mut bytes = 0;
        for (id, c) in &near {
            if out.len() >= MAX_GHOSTS {
                break;
            }
            // one oversize pose is skipped, not the rest of the message: the players after it
            // still go, and a player never sent stays unsent until its blob fits
            if c.blob.len() > GHOST_POSE_BLOB {
                continue;
            }
            let intro = match sent.get(id) {
                Some((n, _)) if *n == c.pose_n => continue,
                // held, and sent within STALE: a pose only
                Some((_, when)) if now.saturating_duration_since(*when) < STALE => None,
                // new, or silent for STALE: its intro again
                known => {
                    if known.is_none() && sent.len() >= MAX_GHOSTS {
                        continue;
                    }
                    // the receiver refuses control characters in a name, and an avatar over its
                    // cap; neither is sent
                    Some(Intro {
                        name: c.name.chars().filter(|ch| !ch.is_control()).take(MAX_NAME).collect(),
                        avatar: if c.avatar.len() > GHOST_AVATAR { Vec::new() } else { c.avatar.to_vec() },
                    })
                }
            };
            let size = POSE_BYTES + c.blob.len() + intro.as_ref().map_or(0, |i| i.name.len() + i.avatar.len());
            if bytes + size > MAX_GHOSTS_MESSAGE {
                break;
            }
            bytes += size;
            sent.insert(*id, (c.pose_n, now));
            out.push(GhostPose { id: *id, account: c.account, at: c.at, blob: c.blob.to_vec(), intro });
        }
        if out.is_empty() && gone.is_empty() {
            return None;
        }
        Some(Ghosts { from, players: out, gone })
    }

    /// Forgets what neighbour `to` holds: its link dropped, so every player is new to it again.
    pub fn forget_link(&mut self, to: &str) {
        self.sent.remove(to);
    }
}

/// Within [`REACH`] of the edge the neighbour at `d` shares with us, and not past it. `d` is the
/// direction from us to the neighbour, so the edge is our high side for `[1, 0]` and `[0, 1]`, and
/// our low side otherwise.
fn near_edge(at: [f32; 3], d: [i32; 2], b: Bounds) -> bool {
    let (axis, edge, toward) = match d {
        [1, 0] => (0, b.hi[0], 1.0),
        [-1, 0] => (0, b.lo[0], -1.0),
        [0, 1] => (2, b.hi[2], 1.0),
        [0, -1] => (2, b.lo[2], -1.0),
        // the callers pass one of EDGES' directions; anything else has no edge, so no player is near it
        _ => {
            debug_assert!(EDGES.iter().any(|(_, e)| *e == d), "not an edge direction: {d:?}");
            return false;
        }
    };
    // how far inside our tile the player is from the edge: 0 at the edge, negative past it
    let dist = (edge as f32 - at[axis]) * toward;
    (0.0..=REACH).contains(&dist)
}

impl WorldState {
    /// The export (E2d): on each tick, every linked neighbour across an open edge of this planet tile
    /// is sent the players within reach of that edge, and the ones it holds that have left reach.
    /// Witnesses are never sent: a witness is a test presence, and its pose goes only to players of
    /// this tile. Nothing happens on a world that is not a planet tile, or for a neighbour not linked.
    pub(crate) fn export_ghosts(&mut self) {
        let Some(tile) = self.planet_tile() else { return };
        let from = tile.at;
        let bounds = self.cfg.bounds;
        // the linked neighbours first: most ticks have none, and then no edge is looked at
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        if linked.is_empty() {
            return;
        }
        // the neighbours across an open edge that are linked now, with the direction to each
        let mut to: Vec<(String, [i32; 2])> = Vec::new();
        for (edge, d) in EDGES {
            let Some(n) = tile.next(d) else { continue };
            let id = n.id();
            if linked.contains(&id) && self.edge_open(edge) {
                to.push((id, d));
            }
        }
        for (id, d) in to {
            let players = self.players.iter().filter(|(_, p)| !p.witness).filter_map(|(conn, p)| {
                let at = p.at?;
                Some(Candidate { conn: *conn, id: p.id, account: p.account, name: &p.name, avatar: &p.avatar, at, blob: &p.blob, pose_n: p.pose_n })
            });
            if let Some(g) = self.exporter.build(&id, from, d, bounds, players) {
                // false when the neighbour has just gone, or the message would be refused: then it did not
                // get what `build` recorded as sent, so every player is new to it again, with its intro
                if !self.links.put_ghosts(&id, g) {
                    self.exporter.forget_link(&id);
                }
            }
        }
    }
}

impl WorldState {
    /// The voice export (E3): a nearby packet from a player is put on the voice lane of each linked
    /// neighbour across an open edge that the speaker is within `voice_radius` of. The neighbour
    /// then reaches only the players within that radius of the speaker's place in its own blocks, so
    /// a speaker too far off is not sent at all and a listener too far off hears nothing. The caller
    /// never passes a party packet or a witness. Nothing happens on a world that is not a planet tile.
    pub(crate) fn export_voice(&mut self, speaker: u32, at: [f32; 3], packet: &VoicePacket) {
        let Some(tile) = self.planet_tile() else { return };
        let from = tile.at;
        let bounds = self.cfg.bounds;
        let radius = self.cfg.voice_radius;
        // the edges the speaker is near: cheap, so most packets stop here without touching the links
        let mut near: Vec<(&'static str, String)> = Vec::new();
        for (edge, d) in EDGES {
            let Some(n) = tile.next(d) else { continue };
            // the shared edge's coordinate in our blocks, the same as `near_edge` reads it
            let (axis, edge_at) = match d {
                [1, 0] => (0, bounds.hi[0]),
                [-1, 0] => (0, bounds.lo[0]),
                [0, 1] => (2, bounds.hi[2]),
                _ => (2, bounds.lo[2]),
            };
            if (at[axis] - edge_at as f32).abs() <= radius {
                near.push((edge, n.id()));
            }
        }
        if near.is_empty() {
            return;
        }
        // only a linked neighbour gets voice: a lane for one that is down would fill, then flush old
        // speech when its link came back, as `export_ghosts` does for poses
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        for (edge, id) in near {
            if linked.contains(&id) && self.edge_open(edge) {
                // a lane that refuses takes nothing: voice is never kept
                self.links.put_voice(&id, LinkVoice { from, id: speaker, at, packet: packet.clone() });
            }
        }
    }
}

impl WorldState {
    /// A neighbour's voice (E3): a nearby packet from one of its ghosts goes to the real players
    /// within `voice_radius` of the ghost's place in this tile's blocks, as a player's packet does.
    /// The sender must be the tile across one open edge, the speaker must be near that edge, and the
    /// ghost's own rate must allow it; a packet failing any of these, or not valid, is dropped without
    /// a word (voice is too frequent to log). Nothing happens on a world that is not a planet tile.
    pub(crate) fn ghost_voice_in(&mut self, from: String, v: LinkVoice) {
        let Some(tile) = self.planet_tile().cloned() else { return };
        if v.packet.channel != VOICE_NEARBY || !v.packet.valid() || !v.at.iter().all(|x| x.is_finite()) {
            return;
        }
        let bounds = self.cfg.bounds;
        let Ok(d) = side_of(&from, v.from, &tile) else { return };
        if !in_sender_bounds(v.at, bounds) || !in_reach(v.at, d, bounds) {
            return;
        }
        // the ghost must be one this tile holds: its pose came from the same neighbour and was accepted
        let now = self.started.elapsed().as_secs_f64();
        let Some((local, offset)) = self.ghosts.take_voice(&from, v.id, now) else { return };
        let here = [v.at[0] + offset[0] as f32, v.at[1] + offset[1] as f32, v.at[2] + offset[2] as f32];
        // a ghost has no account, so it is never in a party: only the nearby audience applies
        let sender = VoiceWho { id: local, at: here, account: None };
        let others: Vec<VoiceWho> = self
            .players
            .values()
            .filter(|o| !o.witness)
            .map(|o| VoiceWho { id: o.id, at: o.at.unwrap_or([f32::NAN; 3]), account: o.account })
            .collect();
        let audience: HashSet<u32> = voice_audience(&sender, &others, self.cfg.voice_radius, &self.party_of, VOICE_NEARBY).into_iter().collect();
        if audience.is_empty() {
            return;
        }
        // encoded once; each recipient gets a cheap clone. A full queue drops it: speech is never worth waiting for
        let frame = Message::Binary(wire::encode(&ToClient::Voice { player: local, packet: v.packet }).into());
        for o in self.players.values() {
            if !o.witness && audience.contains(&o.id) {
                let _ = o.tx.try_send(frame.clone());
            }
        }
    }
}

impl WorldState {
    /// A neighbour's ghosts (E2e): the book checks them and applies them, and each change goes to
    /// the players and watchers near the ghost. A refused message changes nothing; its reason is
    /// logged once per neighbour. Nothing happens on a world that is not a planet tile.
    pub(crate) fn ghosts_in(&mut self, from: String, g: Ghosts) {
        let Some(tile) = self.planet_tile().cloned() else { return };
        let bounds = self.cfg.bounds;
        match self.ghosts.apply(&from, &g, &tile, bounds, Instant::now()) {
            Ok(changes) => {
                for c in changes {
                    match c {
                        // a new ghost's pose comes right after it in the same message, and that pose
                        // is what shows it, so there is nothing to send for the intro alone
                        Change::Appeared { .. } => {}
                        Change::Moved { ghost, at, blob } => self.show_ghost(ghost, at, &blob),
                        Change::Gone { ghost, told } => self.hide_ghost(ghost, &told),
                    }
                }
            }
            Err(why) => {
                if self.ghosts.first_refusal(&from) {
                    tracing::warn!("{}: ghosts from {from} refused: {why}", self.cfg.name);
                }
            }
        }
    }

    /// The ghosts that have been silent for [`SILENT`] at `now` are gone (on each tick).
    pub(crate) fn ghosts_expire(&mut self, now: Instant) {
        for c in self.ghosts.expire(now) {
            if let Change::Gone { ghost, told } = c {
                self.hide_ghost(ghost, &told);
            }
        }
    }

    /// A neighbour's link dropped: its ghosts go.
    pub(crate) fn ghosts_link_down(&mut self, from: String) {
        for c in self.ghosts.drop_link(&from) {
            if let Change::Gone { ghost, told } = c {
                self.hide_ghost(ghost, &told);
            }
        }
    }

    /// `account` joined this tile for real: its ghosts here, from any neighbour, go, so one account
    /// is never shown twice when it crosses.
    pub(crate) fn ghosts_account_joined(&mut self, account: u64) {
        for c in self.ghosts.drop_account(account) {
            if let Change::Gone { ghost, told } = c {
                self.hide_ghost(ghost, &told);
            }
        }
    }

    /// Shows ghost `local` at `at` (in this tile's blocks) with its pose `blob`, to the connections
    /// near it. One that was not shown it gets `Joined` (its name and avatar; a watcher gets no
    /// name, as `broadcast` does for watchers), then `Elsewhere` with the offset, then the pose. One
    /// that was shown it and is no longer near gets `Left`, and is forgotten.
    fn show_ghost(&mut self, local: u32, at: [f32; 3], blob: &[u8]) {
        let near = self.ghost_audience(at);
        let Some(gh) = self.ghosts.by_local_mut(local) else { return };
        let fresh: Vec<u64> = near.iter().copied().filter(|c| !gh.told.contains(c)).collect();
        let mut left: Vec<u64> = gh.told.iter().copied().filter(|c| !near.contains(c)).collect();
        left.sort_unstable();
        for c in &fresh {
            gh.told.insert(*c);
        }
        for c in &left {
            gh.told.remove(c);
        }
        let (name, avatar, offset) = (gh.name.clone(), gh.avatar.clone(), gh.offset);
        for conn in fresh {
            let shown = if self.players.contains_key(&conn) { name.clone() } else { String::new() };
            self.send_conn(conn, &ToClient::Joined { player: local, name: shown, avatar: avatar.clone() });
            self.send_conn(conn, &ToClient::Elsewhere { player: local, offset });
        }
        for conn in left {
            self.send_conn(conn, &ToClient::Left { player: local });
        }
        let pose = ToClient::Pose { player: local, blob: blob.to_vec() };
        for conn in near {
            self.send_conn(conn, &pose);
        }
    }

    /// Ghost `local` is gone: `Left` to each connection that was shown it.
    fn hide_ghost(&mut self, local: u32, told: &[u64]) {
        for conn in told {
            self.send_conn(*conn, &ToClient::Left { player: local });
        }
    }

    /// The connections that see a ghost at `at`: the real players (not witnesses) within [`REACH`]
    /// of it on x and z, and every watcher. In ascending order, so the sends are the same each time.
    fn ghost_audience(&self, at: [f32; 3]) -> Vec<u64> {
        let reach2 = REACH * REACH;
        let mut out: Vec<u64> = self
            .players
            .iter()
            .filter(|(_, p)| !p.witness)
            .filter(|(_, p)| {
                p.at.is_some_and(|q| {
                    let (dx, dz) = (q[0] - at[0], q[2] - at[2]);
                    dx * dx + dz * dz <= reach2
                })
            })
            .map(|(conn, _)| *conn)
            .collect();
        out.extend(self.watchers.keys().copied());
        out.sort_unstable();
        out
    }

    /// Sends `m` to connection `conn`, a player or a watcher. One whose queue has closed or is too
    /// far behind is left, as `broadcast` does.
    fn send_conn(&mut self, conn: u64, m: &ToClient) {
        let tx: Option<mpsc::Sender<Message>> = self.players.get(&conn).map(|p| p.tx.clone()).or_else(|| self.watchers.get(&conn).cloned());
        let Some(tx) = tx else { return };
        if !Self::send_to(&tx, m) {
            self.leave(conn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::{Config, neighbours::Links};
    use vox_core::{
        neighbour::{Hail, encode},
        planet::{Params, Planet},
        terrain::tile_id,
        wire::{PROTOCOL, ToServer, View},
        ChunkKey,
    };

    fn planet(wide: i32) -> Arc<Planet> {
        Arc::new(Planet::new(7, [wide, 3], Params::default()).unwrap())
    }

    fn tile(p: &Arc<Planet>, at: [i32; 2]) -> Tile {
        Tile::of_planet(&tile_id("earth", at), "earth", p.clone()).unwrap()
    }

    fn id_of(at: [i32; 2]) -> String {
        tile_id("earth", at)
    }

    /// a pose with no intro
    fn pose(id: u32, account: Option<u64>, at: [f32; 3]) -> GhostPose {
        GhostPose { id, account, at, blob: vec![1, 2, 3], intro: None }
    }

    /// a pose with an intro, the first time a ghost is shown
    fn named(id: u32, account: Option<u64>, at: [f32; 3]) -> GhostPose {
        GhostPose { intro: Some(Intro { name: "Sam".into(), avatar: vec![4] }), ..pose(id, account, at) }
    }

    fn msg(from: [i32; 2], players: Vec<GhostPose>) -> Ghosts {
        Ghosts { from, players, gone: vec![] }
    }

    fn gone_of(changes: &[Change]) -> Vec<(u32, Vec<u64>)> {
        changes
            .iter()
            .filter_map(|c| match c {
                Change::Gone { ghost, told } => Some((*ghost, told.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn offsets_across_the_wrap() {
        // a 4 × 3 planet: tile 0 lies east of tile 3, and tile 3 west of tile 0
        assert_eq!(offset([0, 1], [3, 1], 4), [1024, 0, 0]);
        assert_eq!(offset([3, 1], [0, 1], 4), [-1024, 0, 0]);
        assert_eq!(offset([2, 1], [1, 1], 4), [1024, 0, 0]);
        assert_eq!(offset([1, 1], [2, 1], 4), [-1024, 0, 0]);
        assert_eq!(offset([1, 2], [1, 1], 4), [0, 0, 1024]);
        assert_eq!(offset([0, 0], [3, 1], 4), [1024, 0, -1024]);
        // and a pose across the wrap lands where it is in the receiver's blocks
        let p = planet(4);
        let me = tile(&p, [3, 1]);
        let mut book = Book::default();
        let now = Instant::now();
        let changes = book.apply(&id_of([0, 1]), &msg([0, 1], vec![named(1, None, [-500.0, 64.0, 7.0])]), &me, Bounds::default(), now).unwrap();
        assert!(matches!(&changes[0], Change::Appeared { offset: [1024, 0, 0], .. }), "{changes:?}");
        assert!(matches!(&changes[1], Change::Moved { at, .. } if *at == [524.0, 64.0, 7.0]), "{changes:?}");
    }

    #[test]
    fn ghosts_from_a_stranger_are_refused() {
        let b = Bounds::default();
        let now = Instant::now();
        let mut book = Book::default();
        let p = planet(4);
        let me = tile(&p, [1, 1]);
        let east = id_of([2, 1]);
        let near = [-500.0, 0.0, 0.0];
        let mut refuse = |from: &str, g: Ghosts| book.apply(from, &g, &me, b, now).is_err();
        // the wrong tile, a tile that is not a neighbour, and a diagonal one
        assert!(refuse(&east, msg([2, 0], vec![named(1, None, near)])));
        assert!(refuse(&id_of([0, 0]), msg([0, 0], vec![named(1, None, near)])));
        assert!(refuse(&id_of([2, 2]), msg([2, 2], vec![named(1, None, near)])));
        // a pose off the shared edge (612 blocks from it), or not a number
        assert!(refuse(&east, msg([2, 1], vec![named(1, None, [100.0, 0.0, 0.0])])));
        assert!(refuse(&east, msg([2, 1], vec![named(1, None, [f32::NAN, 0.0, 0.0])])));
        // too many, in one message
        let many = (1..=MAX_GHOSTS as u32 + 1).map(|id| named(id, None, near)).collect();
        assert!(refuse(&east, msg([2, 1], many)));
        // an oversize pose, an avatar over its cap, an id outside the sender's range
        let big = GhostPose { blob: vec![0; GHOST_POSE_BLOB + 1], ..named(1, None, near) };
        assert!(refuse(&east, msg([2, 1], vec![big])));
        let fat = GhostPose { intro: Some(Intro { name: "Sam".into(), avatar: vec![0; GHOST_AVATAR + 1] }), ..named(1, None, near) };
        assert!(refuse(&east, msg([2, 1], vec![fat])));
        assert!(refuse(&east, msg([2, 1], vec![named(GHOST_ID_BASE, None, near)])));
        let mut gone_high = msg([2, 1], vec![]);
        gone_high.gone = vec![GHOST_ID_BASE];
        assert!(refuse(&east, gone_high));
        // the same id twice
        assert!(refuse(&east, msg([2, 1], vec![named(1, None, near), named(1, None, near)])));
        assert!(book.ghosts.is_empty(), "a refused message changes nothing");
        // and a good one from the same tile is taken
        assert!(book.apply(&east, &msg([2, 1], vec![named(1, None, near)]), &me, b, now).is_ok());
        assert!(book.local_of(&east, 1).is_some());
    }

    #[test]
    fn a_tile_across_two_edges_is_refused() {
        // two tiles across, the tile east of tile 0 is also west of it
        let p = planet(2);
        let me = tile(&p, [0, 1]);
        let mut book = Book::default();
        let g = msg([1, 1], vec![named(1, None, [-500.0, 0.0, 0.0])]);
        assert!(book.apply(&id_of([1, 1]), &g, &me, Bounds::default(), Instant::now()).is_err());
    }

    #[test]
    fn a_ghost_is_dropped_by_silence_link_and_account() {
        let b = Bounds::default();
        let p = planet(4);
        let me = tile(&p, [1, 1]);
        let (east, south) = (id_of([2, 1]), id_of([1, 2]));
        let t0 = Instant::now();
        let mut book = Book::default();
        // two ghosts from the east, one with account 9; one from the south, also account 9
        let made = book.apply(&east, &msg([2, 1], vec![named(1, Some(9), [-500.0, 0.0, 0.0]), named(2, None, [-400.0, 0.0, 0.0])]), &me, b, t0).unwrap();
        assert_eq!(made.iter().filter(|c| matches!(c, Change::Appeared { .. })).count(), 2);
        book.apply(&south, &msg([1, 2], vec![named(7, Some(9), [0.0, 0.0, -500.0])]), &me, b, t0).unwrap();
        let local = |book: &Book, from: &str, id: u32| book.local_of(from, id).unwrap();
        let (l1, l2, l7) = (local(&book, &east, 1), local(&book, &east, 2), local(&book, &south, 7));
        for l in [l1, l2, l7] {
            assert!((GHOST_ID_BASE..=GHOST_ID_LAST).contains(&l), "{l}");
        }
        // the ghost from the south was told of nobody; the one from the east was shown to 5
        assert!(book.tell(&east, 1, 5));
        assert!(!book.tell(&east, 1, 5));
        // an account joining drops its ghosts, from any neighbour, with who was told of them
        // (the keys sort, so the south's ghost comes first)
        assert_eq!(gone_of(&book.drop_account(9)), vec![(l7, vec![]), (l1, vec![5])]);
        assert_eq!(book.local_of(&east, 1), None);
        assert!(book.local_of(&east, 2).is_some());
        // silence: a ghost heard at t0 is gone at 2 s; one heard at 1 s is not
        book.apply(&east, &msg([2, 1], vec![named(3, None, [-300.0, 0.0, 0.0])]), &me, b, t0).unwrap();
        let l3 = local(&book, &east, 3);
        assert!(book.expire(t0 + Duration::from_millis(1900)).is_empty());
        book.apply(&east, &msg([2, 1], vec![pose(2, None, [-400.0, 0.0, 0.0])]), &me, b, t0 + Duration::from_secs(1)).unwrap();
        assert_eq!(gone_of(&book.expire(t0 + Duration::from_secs(2))), vec![(l3, vec![])]);
        assert_eq!(book.local_of(&east, 2), Some(l2));
        // a message's own gone ids take a ghost away, and a link drop takes the rest
        let mut bye = msg([2, 1], vec![]);
        bye.gone = vec![2];
        assert_eq!(gone_of(&book.apply(&east, &bye, &me, b, t0).unwrap()), vec![(l2, vec![])]);
        book.apply(&east, &msg([2, 1], vec![named(4, None, [-300.0, 0.0, 0.0])]), &me, b, t0).unwrap();
        assert_eq!(gone_of(&book.drop_link(&east)).len(), 1);
        assert!(book.used.is_empty(), "every local id is freed");
        assert!(book.ghosts.is_empty());
    }

    #[test]
    fn the_export_sends_who_is_near_and_who_left() {
        const SAM: &[u8] = &[4];
        const POSE: &[u8] = &[1, 2, 3];
        let b = Bounds::default(); // the east edge is at x = 512 blocks
        let d = [1, 0];
        let (me, to) = ([1, 1], id_of([2, 1]));
        let cand = |id: u32, x: f32, pose_n: u64, blob: &'static [u8]| Candidate {
            conn: u64::from(id),
            id,
            account: Some(u64::from(id) + 100),
            name: "Sam",
            avatar: SAM,
            at: [x, 0.0, 0.0],
            blob,
            pose_n,
        };
        let mut ex = Exporter::default();
        // in reach (x = 500 is 12 blocks, 3 m, inside the edge at 512), out of it (x = -100 is 612
        // blocks from it), and past the edge (x = 520)
        let g = ex.build(&to, me, d, b, vec![cand(1, 500.0, 1, POSE), cand(2, -100.0, 1, POSE), cand(3, 520.0, 1, POSE)].into_iter()).unwrap();
        assert_eq!(g.from, me);
        assert_eq!(g.players.len(), 1, "{g:?}");
        assert_eq!(g.players[0].id, 1);
        assert_eq!(g.players[0].account, Some(101));
        assert_eq!(g.players[0].intro, Some(Intro { name: "Sam".into(), avatar: vec![4] }));
        assert!(g.gone.is_empty());
        // the same pose again: nothing
        assert!(ex.build(&to, me, d, b, vec![cand(1, 500.0, 1, POSE)].into_iter()).is_none());
        // a new pose: the pose only, no intro
        let g = ex.build(&to, me, d, b, vec![cand(1, 500.0, 2, &[9])].into_iter()).unwrap();
        assert_eq!((g.players.len(), g.players[0].intro.is_none(), g.players[0].blob.as_slice()), (1, true, &[9][..]));
        assert!(g.gone.is_empty());
        // it walks out of reach: gone, and nothing else
        let g = ex.build(&to, me, d, b, vec![cand(1, -100.0, 2, POSE)].into_iter()).unwrap();
        assert_eq!((g.players.len(), g.gone.as_slice()), (0, &[1][..]));
        // back in reach, it is new again, with its intro
        let g = ex.build(&to, me, d, b, vec![cand(1, 500.0, 3, POSE)].into_iter()).unwrap();
        assert!(g.players[0].intro.is_some());
        // it leaves the world: gone; then nothing to say
        let g = ex.build(&to, me, d, b, std::iter::empty()).unwrap();
        assert_eq!(g.gone, vec![1]);
        assert!(ex.build(&to, me, d, b, std::iter::empty()).is_none());
        // a link that drops is forgotten: the same player comes with its intro again
        assert!(ex.build(&to, me, d, b, vec![cand(1, 500.0, 3, POSE)].into_iter()).unwrap().players[0].intro.is_some());
        ex.forget_link(&to);
        assert!(ex.build(&to, me, d, b, vec![cand(1, 500.0, 3, POSE)].into_iter()).unwrap().players[0].intro.is_some());

        // at most MAX_GHOSTS players a message; the rest wait for a free place
        let mut ex = Exporter::default();
        let many: Vec<Candidate> = (1..=MAX_GHOSTS as u32 + 6).map(|id| cand(id, 500.0, 1, POSE)).collect();
        let g = ex.build(&to, me, d, b, many.into_iter()).unwrap();
        assert_eq!(g.players.len(), MAX_GHOSTS);
        let again: Vec<Candidate> = (1..=MAX_GHOSTS as u32 + 6).map(|id| cand(id, 500.0, 1, POSE)).collect();
        assert!(ex.build(&to, me, d, b, again.into_iter()).is_none());

        // a message full of first-time intros stays under the cap the receiver checks on the
        // encoded message, so the rest wait
        const BIG: &[u8] = &[0; GHOST_AVATAR];
        const BLOB: &[u8] = &[0; GHOST_POSE_BLOB];
        let mut ex = Exporter::default();
        let fat: Vec<Candidate> = (1..=MAX_GHOSTS as u32)
            .map(|id| Candidate { avatar: BIG, blob: BLOB, ..cand(id, 500.0, 1, POSE) })
            .collect();
        let g = ex.build(&to, me, d, b, fat.into_iter()).unwrap();
        assert!(!g.players.is_empty() && g.players.len() < MAX_GHOSTS, "{}", g.players.len());
        assert!(encode(&Hail::Ghosts(g)).len() <= MAX_GHOSTS_MESSAGE);
    }

    #[test]
    fn the_export_skips_what_it_cannot_send_and_sends_the_rest() {
        const POSE: &[u8] = &[1, 2, 3];
        const SAM: &[u8] = &[4];
        const OVER: &[u8] = &[0; GHOST_POSE_BLOB + 1];
        const FAT: &[u8] = &[0; GHOST_AVATAR + 1];
        let b = Bounds::default();
        let d = [1, 0];
        let (me, to) = ([1, 1], id_of([2, 1]));
        let cand = |id: u32, x: f32, blob: &'static [u8]| Candidate {
            conn: u64::from(id),
            id,
            account: None,
            name: "Sam",
            avatar: SAM,
            at: [x, 0.0, 0.0],
            blob,
            pose_n: 1,
        };

        // an oversize pose at a low id does not end the message: the player after it is sent
        let mut ex = Exporter::default();
        let g = ex.build(&to, me, d, b, vec![cand(1, 500.0, OVER), cand(2, 500.0, POSE)].into_iter()).unwrap();
        assert_eq!(g.players.iter().map(|p| p.id).collect::<Vec<_>>(), vec![2]);
        assert!(g.gone.is_empty());

        // a name is cut to MAX_NAME characters, and its control characters are dropped
        let mut ex = Exporter::default();
        let long = format!("S\u{7}a{}", "x".repeat(40));
        let named = Candidate { name: &long, ..cand(1, 500.0, POSE) };
        let g = ex.build(&to, me, d, b, vec![named].into_iter()).unwrap();
        let intro = g.players[0].intro.clone().unwrap();
        assert_eq!(intro.name, format!("Sa{}", "x".repeat(MAX_NAME - 2)));
        assert_eq!(intro.name.chars().count(), MAX_NAME);

        // an avatar over GHOST_AVATAR is sent empty, and the pose still goes
        let mut ex = Exporter::default();
        let fat = Candidate { avatar: FAT, ..cand(1, 500.0, POSE) };
        let g = ex.build(&to, me, d, b, vec![fat].into_iter()).unwrap();
        assert_eq!(g.players.len(), 1);
        assert_eq!(g.players[0].intro.as_ref().map(|i| i.avatar.len()), Some(0));

        // a player whose id is in the witness range is never a ghost to send
        let mut ex = Exporter::default();
        assert!(ex.build(&to, me, d, b, vec![cand(GHOST_ID_BASE, 500.0, POSE)].into_iter()).is_none());
        assert!(ex.sent[&to].is_empty());

        // waves of players that come and go: the held set never passes MAX_GHOSTS, so `gone`
        // stays within MAX_GHOST_GONE, and the second wave's `gone` is the whole first wave
        let mut ex = Exporter::default();
        for wave in 0..4u32 {
            let crowd: Vec<Candidate> = (1..=200u32).map(|i| cand(wave * 1000 + i, 500.0, POSE)).collect();
            if let Some(g) = ex.build(&to, me, d, b, crowd.into_iter()) {
                assert!(g.players.len() <= MAX_GHOSTS && g.gone.len() <= MAX_GHOST_GONE);
                if wave == 1 {
                    assert_eq!(g.gone.len(), MAX_GHOSTS);
                }
            }
            assert!(ex.sent[&to].len() <= MAX_GHOSTS);
        }
    }

    #[test]
    fn a_player_silent_for_a_second_comes_back_with_its_intro() {
        const SAM: &[u8] = &[4];
        const POSE: &[u8] = &[1, 2, 3];
        let b = Bounds::default();
        let d = [1, 0];
        let (me, to) = ([1, 1], id_of([2, 1]));
        let cand = |pose_n: u64| Candidate { conn: 1, id: 1, account: None, name: "Sam", avatar: SAM, at: [500.0, 0.0, 0.0], blob: POSE, pose_n };
        let intro = |g: Option<Ghosts>| g.map(|g| g.players[0].intro.is_some());
        let t0 = Instant::now();
        let mut ex = Exporter::default();
        assert_eq!(intro(ex.build_at(&to, me, d, b, vec![cand(1)].into_iter(), t0)), Some(true));
        // a new pose 0.5 s on: a pose only; the same pose again: nothing
        assert_eq!(intro(ex.build_at(&to, me, d, b, vec![cand(2)].into_iter(), t0 + Duration::from_millis(500))), Some(false));
        assert!(ex.build_at(&to, me, d, b, vec![cand(2)].into_iter(), t0 + Duration::from_millis(900)).is_none());
        // silent for 3 s, then a pose changes: the intro again
        assert_eq!(intro(ex.build_at(&to, me, d, b, vec![cand(3)].into_iter(), t0 + Duration::from_secs(3))), Some(true));
    }

    /// A world of tile [1, 1] of a 4 × 3 planet, as `world.rs`'s `tile_world` (private there). Its
    /// east neighbour is tile [2, 1].
    fn export_world() -> WorldState {
        const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
        let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        let tile = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", planet).unwrap();
        let mut c = Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
        c.name = tile.id();
        c.tile = Some(tile);
        c.view_radius_m = 32.0;
        c.snow = false;
        c.wet = false;
        c.fire = false;
        WorldState::open(c).unwrap()
    }

    #[test]
    fn export_sends_a_near_player_to_a_linked_neighbour_only() {
        use tokio::sync::mpsc;
        let mut s = export_world();
        // a view, as a client that streams sends: a join without one is sent every chunk of the planet
        let view = || View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let east = tile_id("earth", [2, 1]);
        // a real link to the east tile, as the link task would leave it
        s.links = Arc::new(Links::new(s.cfg.name.clone(), Some("s".into())));
        s.links.set_for_test([east.clone()].into_iter());
        let link = s.links.up_for_test(&east).expect("the east tile is a neighbour");
        let b = s.cfg.bounds;
        // a player 20 blocks inside the east edge, signed in; its pose is kept as a planet tile keeps it
        let (tx, _near) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Sam".into(), vec![9, 9], Some(7), Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view()), false);
        // the poses come as a player sends them, so the server's own hook keeps them on a planet tile
        let at = s.players.get(&1).unwrap().at.unwrap();
        s.message(1, ToServer::Pose { at, blob: vec![1, 2, 3] });
        assert_eq!(s.players.get(&1).map(|p| (p.pose_n, p.blob.clone())), Some((1, vec![1, 2, 3])));
        s.message(1, ToServer::Pose { at, blob: vec![4, 5] });
        assert_eq!(s.players.get(&1).map(|p| (p.pose_n, p.blob.clone())), Some((2, vec![4, 5])));
        // a second player far west, out of reach of the east edge
        let (tx, _far) = mpsc::channel(16_384);
        s.join_as(2, tx, PROTOCOL, "Far".into(), vec![], None, Some([b.lo[0] as f32 + 20.0, 64.0, 0.0]), Some(view()), false);
        s.export_ghosts();
        let g = s.links.take_ghosts_for_test(&east).expect("the near player is sent east");
        assert_eq!(g.from, [1, 1]);
        assert_eq!(g.players.len(), 1, "only the near player: {g:?}");
        let p = &g.players[0];
        assert_eq!(p.id, 1);
        assert_eq!(p.account, Some(7));
        assert_eq!(p.blob, vec![4, 5]);
        assert_eq!(p.intro.as_ref().map(|i| i.name.as_str()), Some("Sam"));
        // once a witness, the player is never sent: the neighbour it was sent to before is told it is gone
        s.players.get_mut(&1).unwrap().witness = true;
        s.export_ghosts();
        let g = s.links.take_ghosts_for_test(&east).expect("the player sent before is told it is gone");
        assert!(g.players.is_empty(), "a witness is not a ghost: {g:?}");
        assert_eq!(g.gone, vec![1]);
        // a neighbour that is not linked is sent nothing
        s.players.get_mut(&1).unwrap().witness = false;
        assert!(s.links.down_for_test(&east, link));
        s.export_ghosts();
        assert!(s.links.take_ghosts_for_test(&east).is_none(), "an unlinked neighbour is sent nothing");
    }

    #[test]
    fn a_pose_is_kept_on_every_world_but_exported_only_from_a_planet_tile() {
        const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
        // not a planet tile: the pose is kept (the fast tick sends it on) and never exported; moves are not checked
        let mut c = Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
        c.trust_moves = true;
        let mut s = WorldState::open(c).unwrap();
        let (tx, _rx) = mpsc::channel(16_384);
        let view = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        s.join_as(1, tx, PROTOCOL, "Sam".into(), vec![], None, Some([s.cfg.bounds.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view), false);
        let at = s.players.get(&1).unwrap().at.unwrap();
        let moved = [at[0] - 0.5, at[1], at[2]];
        s.message(1, ToServer::Pose { at: moved, blob: vec![1, 2, 3] });
        let p = s.players.get(&1).unwrap();
        assert_eq!((p.at, p.pose_n, p.blob.clone()), (Some(moved), 1, vec![1, 2, 3]));
        s.links = Arc::new(Links::new(s.cfg.name.clone(), Some("s".into())));
        s.links.set_for_test(["east".to_string()].into_iter());
        s.links.up_for_test("east").expect("a neighbour");
        s.export_ghosts();
        assert!(s.links.take_ghosts_for_test("east").is_none(), "nothing is exported off a planet tile");
    }

    /// The ghost messages a connection was sent, in order: those about a ghost id, from the top of
    /// the range (anything else, such as a real player's join, is not one of them).
    fn ghost_msgs(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Message::Binary(b) = m {
                let m: ToClient = vox_core::wire::decode(&b).unwrap();
                let about_ghost = match &m {
                    ToClient::Joined { player, .. } | ToClient::Left { player } | ToClient::Pose { player, .. } | ToClient::Elsewhere { player, .. } => {
                        *player >= GHOST_ID_BASE
                    }
                    _ => false,
                };
                if about_ghost {
                    out.push(m);
                }
            }
        }
        out
    }

    #[test]
    fn a_pose_in_reach_is_shown_as_a_player_across_the_edge() {
        use tokio::sync::mpsc;
        let mut s = export_world();
        let b = s.cfg.bounds;
        let view = || View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let east = tile_id("earth", [2, 1]);
        // a player 20 blocks inside our east edge, and a watcher
        let (tx, mut near) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Me".into(), vec![], None, Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view()), false);
        let (wtx, mut watch) = mpsc::channel(16_384);
        s.watch(9, wtx, PROTOCOL, Some(view()));
        while near.try_recv().is_ok() {}
        while watch.try_recv().is_ok() {}
        // Sam stands 12 blocks inside the east tile's west edge: 524 blocks in our frame, 12 past
        // our east edge and 32 from the player, so in reach
        s.ghosts_in(east.clone(), msg([2, 1], vec![named(1, Some(7), [-500.0, 64.0, 0.0])]));
        let local = s.ghosts.local_of(&east, 1).expect("the ghost is held");
        assert!(local >= GHOST_ID_BASE);
        assert_eq!(
            ghost_msgs(&mut near),
            vec![
                ToClient::Joined { player: local, name: "Sam".into(), avatar: vec![4] },
                ToClient::Elsewhere { player: local, offset: [1024, 0, 0] },
                ToClient::Pose { player: local, blob: vec![1, 2, 3] },
            ]
        );
        // a watcher gets the same, with no name
        assert_eq!(
            ghost_msgs(&mut watch),
            vec![
                ToClient::Joined { player: local, name: String::new(), avatar: vec![4] },
                ToClient::Elsewhere { player: local, offset: [1024, 0, 0] },
                ToClient::Pose { player: local, blob: vec![1, 2, 3] },
            ]
        );
        // at the east tile's west edge, 1024 blocks in ours: 532 from the player, past REACH (512
        // blocks, 128 m), so the player is told it is gone and the watcher only gets the pose
        s.ghosts_in(east.clone(), msg([2, 1], vec![pose(1, Some(7), [0.0, 64.0, 0.0])]));
        assert_eq!(ghost_msgs(&mut near), vec![ToClient::Left { player: local }]);
        assert_eq!(ghost_msgs(&mut watch), vec![ToClient::Pose { player: local, blob: vec![1, 2, 3] }]);
        // back in reach: shown again, with the name it had
        s.ghosts_in(east.clone(), msg([2, 1], vec![pose(1, Some(7), [-500.0, 64.0, 0.0])]));
        assert_eq!(
            ghost_msgs(&mut near),
            vec![
                ToClient::Joined { player: local, name: "Sam".into(), avatar: vec![4] },
                ToClient::Elsewhere { player: local, offset: [1024, 0, 0] },
                ToClient::Pose { player: local, blob: vec![1, 2, 3] },
            ]
        );
        // a watcher who leaves is forgotten: it is not sent the next pose
        while watch.try_recv().is_ok() {}
        s.leave(9);
        while near.try_recv().is_ok() {}
        s.ghosts_in(east.clone(), msg([2, 1], vec![pose(1, Some(7), [-480.0, 64.0, 0.0])]));
        assert!(ghost_msgs(&mut watch).is_empty());
        assert_eq!(ghost_msgs(&mut near), vec![ToClient::Pose { player: local, blob: vec![1, 2, 3] }]);
    }

    #[test]
    fn a_ghost_that_expired_comes_back_with_its_intro() {
        use tokio::sync::mpsc;
        const SAM: &[u8] = &[4];
        const POSE: &[u8] = &[1, 2, 3];
        let mut s = export_world();
        let b = s.cfg.bounds;
        let view = || View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let east = tile_id("earth", [2, 1]);
        let me = tile_id("earth", [1, 1]);
        let (tx, mut near) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Me".into(), vec![], None, Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view()), false);
        while near.try_recv().is_ok() {}
        // the sender's side (tile [2, 1]): Sam stands 12 blocks inside its west edge, facing us
        let sam = |pose_n: u64| Candidate { conn: 5, id: 1, account: None, name: "Sam", avatar: SAM, at: [-500.0, 64.0, 0.0], blob: POSE, pose_n };
        let mut ex = Exporter::default();
        let t0 = Instant::now();
        let first = ex.build_at(&me, [2, 1], [-1, 0], b, vec![sam(1)].into_iter(), t0).unwrap();
        s.ghosts_in(east.clone(), first);
        let local = s.ghosts.local_of(&east, 1).expect("the ghost is held");
        assert_eq!(ghost_msgs(&mut near).len(), 3);
        // Sam goes quiet for 3 s: the ghost expires here, and the player shown it is told
        s.ghosts_expire(t0 + Duration::from_secs(3));
        assert_eq!(ghost_msgs(&mut near), vec![ToClient::Left { player: local }]);
        assert_eq!(s.ghosts.local_of(&east, 1), None);
        // its next pose carries the intro, so it is shown again, not dropped as a bare pose
        let back = ex.build_at(&me, [2, 1], [-1, 0], b, vec![sam(2)].into_iter(), t0 + Duration::from_secs(3)).unwrap();
        assert!(back.players[0].intro.is_some());
        s.ghosts_in(east.clone(), back);
        let again = s.ghosts.local_of(&east, 1).expect("the ghost is back");
        assert_eq!(
            ghost_msgs(&mut near),
            vec![
                ToClient::Joined { player: again, name: "Sam".into(), avatar: vec![4] },
                ToClient::Elsewhere { player: again, offset: [1024, 0, 0] },
                ToClient::Pose { player: again, blob: vec![1, 2, 3] },
            ]
        );
    }

    #[test]
    fn a_real_join_drops_the_ghost_of_its_account() {
        use tokio::sync::mpsc;
        let mut s = export_world();
        let b = s.cfg.bounds;
        let view = || View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let east = tile_id("earth", [2, 1]);
        let (tx, mut near) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Me".into(), vec![], None, Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view()), false);
        s.ghosts_in(east.clone(), msg([2, 1], vec![named(1, Some(7), [-500.0, 64.0, 0.0])]));
        let local = s.ghosts.local_of(&east, 1).expect("the ghost is held");
        while near.try_recv().is_ok() {}
        // account 7 joins this tile for real: its ghost goes, and the player who was shown it is told
        let (tx2, _rx2) = mpsc::channel(16_384);
        s.join_as(2, tx2, PROTOCOL, "Sam".into(), vec![], Some(7), None, Some(view()), false);
        assert_eq!(s.ghosts.local_of(&east, 1), None);
        assert_eq!(ghost_msgs(&mut near), vec![ToClient::Left { player: local }]);
    }

    #[test]
    fn a_ghost_is_not_a_player_and_a_link_down_takes_it() {
        use tokio::sync::mpsc;
        let mut s = export_world();
        let b = s.cfg.bounds;
        let view = || View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let east = tile_id("earth", [2, 1]);
        let (tx, _rx) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Me".into(), vec![], None, Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view()), false);
        s.ghosts_in(east.clone(), msg([2, 1], vec![named(1, None, [-500.0, 64.0, 0.0])]));
        assert!(s.ghosts.local_of(&east, 1).is_some());
        // a ghost is in the book only: not in the players, so not counted or named anywhere
        assert_eq!(s.players.len(), 1);
        assert!(s.players.keys().all(|c| *c < u64::from(GHOST_ID_BASE)));
        // what `status` and the limit count: the real players only
        assert_eq!((s.players_here(), s.player_names()), (1, vec!["Me".to_string()]));
        // the link drops: the ghost goes
        s.ghosts_link_down(east.clone());
        assert_eq!(s.ghosts.local_of(&east, 1), None);
        assert_eq!(s.players.len(), 1);
    }

    #[test]
    fn a_join_in_the_ghost_range_is_refused() {
        use tokio::sync::mpsc;
        let mut s = export_world();
        let (tx, mut rx) = mpsc::channel(16_384);
        s.join_as(u64::from(GHOST_ID_BASE), tx, PROTOCOL, "Me".into(), vec![], None, None, None, false);
        assert!(s.players.is_empty());
        match rx.try_recv() {
            Ok(Message::Binary(b)) => assert!(matches!(vox_core::wire::decode::<ToClient>(&b), Ok(ToClient::Bye { .. }))),
            other => panic!("expected a Bye, got {other:?}"),
        }
    }
}
