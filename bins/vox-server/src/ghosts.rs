//! The ghosts a neighbouring planet tile sends: the players near the edge between the two tiles,
//! as this tile shows them (docs/design/planet-edges.md, *Players across the edge*; bead E2b).
//!
//! The book keeps them apart from the world's players, so a ghost is never a player: it is not
//! counted by the status, `max_players`, the presence report or the idle check, and no script can
//! name or move it. Every message is checked as if a stranger sent it (the sender must be the
//! tile across one open edge, its ids and poses must be in range), and one failed check refuses
//! the whole message. A ghost goes when its neighbour says it has gone, when the link drops, when
//! its account joins this tile for real, or after two seconds of silence.
//!
//! Pure: no sockets and no `WorldState`. The world turns the [`Change`]s into messages.

// the world calls these from `ghosts.rs`'s users in later beads (E2c to E2e); until then only the
// tests do, so the module's items read as unused
#![allow(dead_code)]

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use vox_core::{
    Bounds,
    neighbour::{GHOST_AVATAR, GHOST_ID_BASE, GHOST_ID_LAST, GHOST_POSE_BLOB, Ghosts, MAX_GHOST_GONE, MAX_GHOSTS, MAX_NAME},
    terrain::{EDGES, TILE, Tile},
    world::{Bucket, CHUNK},
};

use crate::{MAX_VOICE_PER_SECOND, VOICE_BURST};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vox_core::{
        neighbour::{GhostPose, Intro},
        planet::{Params, Planet},
        terrain::tile_id,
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
}
