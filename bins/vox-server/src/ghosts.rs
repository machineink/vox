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
//! The two halves are pure: neither opens a socket or touches `WorldState`. The one part that reads
//! the world is the export hook (`impl WorldState`, E2d): it gives the [`Exporter`] its
//! [`Candidate`]s from the players and queues what it builds on the links. Turning the [`Change`]s
//! into messages is E2e.

// the export (E2d) is called from `Event::Tick`; the book's side is called from the world only in
// later beads (E2e), so until then only the tests call its items and they read as unused
#![allow(dead_code)]

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::{Duration, Instant},
};

use vox_core::{
    Bounds,
    neighbour::{GHOST_AVATAR, GHOST_ID_BASE, GHOST_ID_LAST, GHOST_POSE_BLOB, GhostPose, Ghosts, Intro, MAX_GHOST_GONE, MAX_GHOSTS, MAX_GHOSTS_MESSAGE, MAX_NAME},
    terrain::{EDGES, TILE, Tile},
    world::{Bucket, CHUNK},
};

use crate::{MAX_VOICE_PER_SECOND, VOICE_BURST, WorldState};

/// A ghost is gone after this long with no pose. Its neighbour sends a pose each time the
/// player moves, so a player who stays put is still heard from in time.
const SILENT: Duration = Duration::from_secs(2);
/// How far from the shared edge a ghost may be, in blocks: 128 m (the same reach a player's
/// export uses), plus one chunk of slack.
const REACH: f32 = vox_core::in_blocks(128.0);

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
    /// where it is, in this tile's blocks
    at: [f32; 3],
    blob: Vec<u8>,
    /// when its last message came
    heard: Instant,
    /// its voice, held to the same rate as a player's (E3 spends it)
    voice: Bucket,
    /// the connections shown this ghost
    told: HashSet<u64>,
}

/// The ghosts this tile holds, by neighbour and the neighbour's own id for them.
pub struct Book {
    ghosts: HashMap<(String, u32), Ghost>,
    /// the local ids in use
    used: HashSet<u32>,
    /// where the next search for a free local id starts
    next: u32,
}

impl Default for Book {
    fn default() -> Self {
        Book { ghosts: HashMap::new(), used: HashSet::new(), next: GHOST_ID_BASE }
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
                    at: here,
                    blob: p.blob.clone(),
                    heard: now,
                    voice: Bucket::new(MAX_VOICE_PER_SECOND, VOICE_BURST),
                    told: HashSet::new(),
                };
                self.ghosts.insert((from.to_string(), p.id), ghost);
                out.push(Change::Appeared { ghost: local, name: i.name.clone(), avatar: i.avatar.clone(), offset: off });
            }
            // a pose for a ghost this tile does not hold, with no intro, has nothing to name it by
            if let Some(gh) = self.ghosts.get_mut(&(from.to_string(), p.id)) {
                gh.at = here;
                gh.blob = p.blob.clone();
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

    /// The local id of neighbour `from`'s ghost `id`, if this tile holds it.
    pub fn local_of(&self, from: &str, id: u32) -> Option<u32> {
        self.ghosts.get(&(from.to_string(), id)).map(|g| g.local)
    }

    /// Marks connection `conn` as shown ghost `id` of `from`. True when it was not shown it before.
    pub fn tell(&mut self, from: &str, id: u32, conn: u64) -> bool {
        self.ghosts.get_mut(&(from.to_string(), id)).is_some_and(|g| g.told.insert(conn))
    }

    /// Forgets that `conn` was shown ghost `id` of `from` (it left that player's reach).
    pub fn untell(&mut self, from: &str, id: u32, conn: u64) {
        if let Some(g) = self.ghosts.get_mut(&(from.to_string(), id)) {
            g.told.remove(&conn);
        }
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

/// What each neighbour has been sent: for each player it holds, the pose count it holds it at.
/// Only what was sent is kept, so a neighbour holds at most [`MAX_GHOSTS`] players, as its check
/// on a message wants.
#[derive(Default)]
pub struct Exporter {
    sent: HashMap<String, HashMap<u32, u64>>,
}

impl Exporter {
    /// The message for neighbour `to`, which lies at `d` from this tile (`from` is this tile):
    /// the players within [`REACH`] of the edge it shares with us, and not past it, that it does
    /// not hold yet (with an intro) or whose pose changed; and the players it holds that are no
    /// longer near, as `gone`. The caller never passes a witness. `None` when there is nothing to
    /// say.
    pub fn build<'a>(
        &mut self,
        to: &str,
        from: [i32; 2],
        d: [i32; 2],
        bounds: Bounds,
        players: impl Iterator<Item = Candidate<'a>>,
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
                Some(n) if *n == c.pose_n => continue,
                Some(_) => None,
                None => {
                    if sent.len() >= MAX_GHOSTS {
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
            sent.insert(*id, c.pose_n);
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
    fn a_pose_is_kept_only_on_a_planet_tile() {
        use tokio::sync::mpsc;
        const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
        // a world that is not a planet tile: the same pose is not kept. The moves check is off, as
        // it is for test worlds, so the pose is accepted and the test is about the hook alone.
        let mut c = Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
        c.trust_moves = true;
        let mut s = WorldState::open(c).unwrap();
        let b = s.cfg.bounds;
        let view = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let (tx, _rx) = mpsc::channel(16_384);
        s.join_as(1, tx, PROTOCOL, "Sam".into(), vec![], None, Some([b.hi[0] as f32 - 20.0, 64.0, 0.0]), Some(view), false);
        let at = s.players.get(&1).unwrap().at.unwrap();
        // moved a little, so the pose is taken: its `at` shows it was accepted
        let moved = [at[0] - 0.5, at[1], at[2]];
        s.message(1, ToServer::Pose { at: moved, blob: vec![1, 2, 3] });
        let p = s.players.get(&1).unwrap();
        assert_eq!(p.at, Some(moved));
        assert_eq!((p.pose_n, p.blob.is_empty()), (0, true));
    }
}
