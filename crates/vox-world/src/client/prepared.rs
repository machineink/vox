//! A world watched ahead of a crossing (ADR 0004): the `Prepared` link and what it holds, the
//! crossing's hold on the old view, the view a watcher of the far side sends, and the helpers
//! that carry chunks and block ids from one world's names into another's.

use bevy::prelude::{Entity, Vec3};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_core::{Chunk, ChunkKey};

use super::{FarStore, Incoming, Link};

/// How far ahead (seconds) of a crossing the prepared view looks: where you will be by then.
const PREPARE_LEAD: f32 = 3.0;
/// A prepared world is dropped this many seconds after its Prepare if no crossing came.
pub(super) const PREPARED_FOR: f64 = 20.0;
/// A crossing keeps you walking on borrowed ground this long (seconds) waiting for the new world's
/// welcome; after that you wait for it as before.
pub(super) const HELD_FOR: f64 = 6.0;
/// The most chunks a prepared world keeps (its watcher view is bounded far below this).
pub(super) const PREPARED_CHUNKS_MOST: usize = 8192;

/// A world watched ahead of a crossing (ADR 0004: prepare early, connect and stream before
/// crossing). The server's `Prepare` opens a second link as a watcher; the chunks and far tiles it
/// sends are kept here, in the destination's own coordinates, until you cross (they become your
/// view), the doorways' echoes use them, or [`PREPARED_FOR`] passes.
pub(crate) struct Prepared {
    pub(super) url: String,
    /// how that world meets this one (from the Prepare): where its view is centred
    pub(super) frame: vox_core::travel::Frame,
    pub(super) link: Link,
    /// the destination's blocks (empty until its welcome)
    pub(super) world: vox_core::World,
    /// the destination's block names, in id order (id = index + 1)
    pub(super) names: Vec<String>,
    pub(super) settings: serde_json::Value,
    pub(super) far: FarStore,
    /// chunks received, so a doorway's echo can tell when there is more to show
    pub(super) chunks: u64,
    /// when the Prepare came (client seconds)
    pub(super) since: f64,
    pub(super) welcomed: bool,
    /// whether the watcher link is connected now: only a link that is up and welcomed is promoted
    /// at a crossing (a redial makes a new watcher on the server, welcomed again)
    pub(super) up: bool,
    /// whether the world requires content packs (a non-empty `Packs`): its chunks may hold pack block
    /// ids the pack's load has yet to name, and a promoted link would not send them again, so such a
    /// world is dialled as before
    pub(super) needs_packs: bool,
}

/// A crossing that keeps what is on screen: the old world's chunks, moved through the frame, stand
/// for the new world's own until they arrive.
pub(super) struct Crossing {
    /// whether there is ground to stand on in the new frame, so the body keeps moving (not the
    /// "Loading" pause) while the new link connects
    pub(super) held: bool,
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

/// How far ahead (seconds) of you the view looks while you walk or fly: the chunks in the way are
/// asked for first, and the server sends the nearest first (interest.rs sorts by the view's centre).
pub(super) const VIEW_LEAD_S: f32 = 1.0;
/// The most the view's centre leads the body, in chunks. Two chunks is the server's and the client's
/// `KEEP_BEYOND`, so the body's own chunks stay inside what is kept past the radius.
pub(super) const VIEW_LEAD_MOST: f32 = 2.0;
/// The least horizontal speed, in blocks a second, that leads the view: faster than a run (6 m/s).
/// A fall leads from the same speed downward, so a jump or a step off a ledge does not.
pub(super) const VIEW_LEAD_FROM_M: f32 = 6.5;
/// The most a fall leads the view down, as a share of the view's radius (and never less than
/// [`VIEW_LEAD_MOST`]): 4 chunks, 32 m, at the desktop's 16. A fall is up to 60 m/s
/// (`moves::TERMINAL_FALL`), so the ground below needs more lead than a walk, and chunks above a
/// falling body are air it has left. A quarter keeps the chunks round the body (three quarters of
/// the radius) in full detail.
pub(super) const VIEW_LEAD_FALL_SHARE: f32 = 0.25;

/// Whether a world prepared at `since` has waited past its time.
pub(super) fn prepared_expired(since: f64, now: f64) -> bool {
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
pub(super) fn has_ground(world: &vox_core::World, pos: [f32; 3]) -> bool {
    let k = ChunkKey::of(pos.map(|v| v.floor() as i32));
    (0..3).any(|d| world.chunk(ChunkKey([k.0[0], k.0[1].saturating_sub(d), k.0[2]])).is_some_and(|c| !c.is_empty()))
}

/// One thing a prepared world's watcher link brought in. Returns whether the far side said Bye.
/// "Connected" opens the view and the watch and marks the link up; any other status means the
/// socket is gone (vox-link redials, and the server makes a new watcher), so the link is not up and
/// not welcomed until the new watcher's Welcome, though the chunks held stay.
pub(super) fn take_prepared(p: &mut Prepared, m: Incoming, view: Option<wire::View>, far_cap: Option<usize>) -> bool {
    match m {
        Incoming::Status(s) if s == "Connected" => {
            p.up = true;
            if let Some(v) = view {
                p.link.send(wire::encode(&ToServer::View(v)));
            }
            p.link.send(wire::encode(&ToServer::Watch { protocol: PROTOCOL }));
        }
        Incoming::Status(_) => {
            p.up = false;
            p.welcomed = false;
        }
        Incoming::Data(b) => {
            let Ok(msg) = wire::decode::<ToClient>(&b) else { return false };
            match msg {
                ToClient::Welcome { palette, bounds, settings, .. } => {
                    p.world = vox_core::World::new(bounds, palette.len() as u16);
                    p.names = palette;
                    p.settings = serde_json::from_str(&settings).unwrap_or(serde_json::Value::Null);
                    p.welcomed = true;
                    p.needs_packs = false;
                }
                ToClient::Packs { required } if p.welcomed => p.needs_packs = !required.is_empty(),
                ToClient::Chunk { key, version, data } if p.welcomed && (p.world.chunk_count() < PREPARED_CHUNKS_MOST || p.world.chunk(key).is_some()) => {
                    if let Ok(c) = Chunk::decode(&data, version) {
                        p.world.put_chunk(key, c);
                        p.chunks += 1;
                    }
                }
                // only for a chunk the prepared world holds: states for ground it does not have
                // would wait in the store for a chunk that never comes
                ToClient::ChunkState { key, data } if p.welcomed && p.world.chunk(key).is_some() => {
                    if let Ok(st) = vox_core::state::ChunkStates::decode(&data) {
                        p.world.put_states(key, st);
                    }
                }
                // edits and state changes keep the held chunks current: a promoted link's server
                // does not send them again. For a chunk not held there is nothing to change, and
                // the chunk comes with the edit in it when it arrives.
                ToClient::Edits(list) if p.welcomed => {
                    for a in list {
                        if p.world.chunk(ChunkKey::of(a.cell)).is_some() {
                            p.world.set(a.cell, a.block);
                        }
                    }
                }
                ToClient::State(changes) if p.welcomed && wire::sane_changes(&changes) => {
                    for ch in &changes {
                        if p.world.chunk(ChunkKey::of(ch.cell)).is_some() {
                            p.world.apply_state_change(ch);
                        }
                    }
                }
                ToClient::FarTile { key, depth, bytes } if p.welcomed => {
                    if let Some(cap) = far_cap {
                        let _ = p.far.ingest(key, depth, &bytes, p.names.len() as u16, cap);
                    }
                }
                ToClient::Bye { .. } => return true,
                _ => {}
            }
        }
    }
    false
}
