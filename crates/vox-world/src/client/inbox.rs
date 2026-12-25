//! What `receive` takes from the link this frame, and what waits for the next.
//!
//! The frame has a time share (the device's meshing budget). A burst of chunks (a join, a fast
//! walk) is taken in over several frames: what there is no time for waits, in order. Small
//! messages that depend on none of those chunks do not wait behind them ([`Class::Overtakes`]), so
//! a talk, a notice or a combat event is not seconds late while the world streams
//! (vox-1eg.16.136). They keep their order among themselves, and one frame takes at most
//! [`OVERTAKE_MOST`] of them or [`OVERTAKE_BYTES`], so a server cannot stall a frame with them.
//! While a pack loads everything is held (`WorldClient::holds`); nothing overtakes that. As with
//! the packs, only the link's data and its "Closed" wait: its other statuses are taken at once (a
//! reconnect's "Connected" must say hello, and a dropped link forgets the data).
//!
//! # The class of every `ToClient`
//!
//! **Barrier**: keeps its place, and nothing sent after it goes ahead of it.
//! - `Welcome`: a new world; it clears the players, agents, hearts, bag and drops.
//! - `Packs`: the blocks change; what follows is held until they are built.
//! - `Travel`: the way to another world; combat and the scene are reset.
//! - `Bye`: the link ends.
//! - `Correct`: the server moves you. It reads your hearts to tell a death from a refused move, so
//!   the hearts sent after a respawn must not be in first.
//! - `Arrived`: the server moves you (a waypoint trip).
//! - `Refused`, `EntityRefused`: takes a guess back off the confirmed blocks or entities, in order
//!   with the changes before it, and shows why in the one notice line. A world's law sends its own
//!   reason in a `Notice` right after, which must come last.
//! - (the link's "Closed" status, which follows the Bye)
//!
//! **Overtakes**: may go ahead of queued in-place messages. None reads blocks, light or entities,
//! and what one reads of another (a player before their pose, an agent before its talk) is sent in
//! this class too, so it stays in order.
//! - `Joined`, `Left`, `Ghost`, `Elsewhere`, `Pose`: other players, their spawn, mark, offset and
//!   places.
//! - `Voice`: a queue of speech packets.
//! - `Agents`: agents drawn at the places the server gives, not on the ground held here.
//! - `AgentActs`, `Talkable`, `Companions`, `Dialogue`, `DialogueEnd`, `Quests`: kept in
//!   `AgentViews`, beside the agents.
//! - `Combat`, `Shots`: kept in `ClientCombat` (cooldowns, health, events, shots).
//! - `Health`, `Inventory`, `Drops`: your hearts, bag and the loot near you, each placed by the
//!   server. A `Welcome` clears them, and is a barrier.
//! - `Notice`: a line of text.
//!
//! **InPlace**: keeps its place; only the messages above may pass it.
//! - `Chunk`, `ChunkState`, `ChunkLight`, `Light`, `FarTile`: the world itself, in order.
//! - `Edits`, `State`: changes to chunks that may still be queued.
//! - `FillDone`: ends a fill, after its edits.
//! - `Entities`: things standing on the ground (portals, props), and the settings.
//! - `EntityDone`: an answer that goes with the entity changes.
//! - `Waypoints`, `FarWaypoints`: the found waypoints, read against the entities.
//! - `Ready`: says the chunks and entities before it are all there.
//! - `Weather`: stepped against the world's biomes, which `Entities` can change.
//! - `Moved`: must pass neither `Ready` (one that comes before it is dropped, and with it the
//!   first answers of a join) nor `Correct` (it would be judged against the place you were moved
//!   from). So in a chunk burst that holds it back longer than the client's log of commands (2 s,
//!   `predict_move::RING_CAP`), its answers are older than the log and are ignored until the burst
//!   clears.
//! - `Rights`, `CopyDone`, `ScriptDone`, `TemplateSaved`: the editor's, in the order of its
//!   edits.
//! - `DoorState`, `Prepare`: about the doorways and the world beyond, not urgent.
//! - `Resume`: a token for the next connection, not urgent.

use std::sync::LazyLock;
use std::time::Duration;

use bevy::platform::time::Instant;
use vox_core::travel::{Frame, Motion};
use vox_core::wire::{ToClient, VoicePacket};
use vox_core::world::Bounds;

use super::Incoming;

/// Most messages that go ahead of queued ones in one frame.
pub(super) const OVERTAKE_MOST: usize = 256;
/// Once the messages that went ahead in a frame hold this many bytes, no more do.
pub(super) const OVERTAKE_BYTES: usize = 256 * 1024;

/// Where a message may be taken in, against the ones sent before it (see the module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Overtakes,
    InPlace,
    Barrier,
}

/// The class of `m`. No wildcard arm: a new message must be put in a class here.
pub(super) fn class(m: &ToClient) -> Class {
    use ToClient as M;
    match m {
        M::Welcome { .. } | M::Packs { .. } | M::Travel { .. } | M::Bye { .. } | M::Correct { .. } | M::Arrived { .. } | M::Refused { .. } | M::EntityRefused { .. } => Class::Barrier,
        M::Joined { .. }
        | M::Left { .. }
        | M::Ghost { .. }
        | M::Elsewhere { .. }
        | M::Pose { .. }
        | M::Voice { .. }
        | M::Agents(_)
        | M::AgentActs(_)
        | M::Talkable(_)
        | M::Companions(_)
        | M::Dialogue { .. }
        | M::DialogueEnd { .. }
        | M::Quests(_)
        | M::Combat(_)
        | M::Shots(_)
        | M::Health { .. }
        | M::Inventory { .. }
        | M::Drops(_)
        | M::Notice { .. } => Class::Overtakes,
        M::Chunk { .. }
        | M::ChunkState { .. }
        | M::ChunkLight { .. }
        | M::Light(_)
        | M::FarTile { .. }
        | M::Edits(_)
        | M::State(_)
        | M::FillDone { .. }
        | M::Entities(_)
        | M::EntityDone { .. }
        | M::Waypoints(_)
        | M::FarWaypoints(_)
        | M::Ready
        | M::Weather(_)
        | M::Moved { .. }
        | M::Rights { .. }
        | M::CopyDone { .. }
        | M::ScriptDone { .. }
        | M::TemplateSaved { .. }
        | M::DoorState { .. }
        | M::Prepare { .. }
        | M::Resume { .. } => Class::InPlace,
    }
}

/// The variant's number on the wire: postcard writes it first.
fn tag(b: &[u8]) -> Option<u32> {
    postcard::take_from_bytes::<u32>(b).ok().map(|(t, _)| t)
}

/// The tags of the messages that are not in place, and the last tag this build knows.
struct Tags {
    listed: Vec<(u32, Class)>,
    last: u32,
}

/// Read off one of each, so the tags are the wire's own and the classes are [`class`]'s: a queued
/// chunk need not be decoded every frame to learn what it is.
static TAGS: LazyLock<Tags> = LazyLock::new(|| {
    use ToClient as M;
    let s = String::new;
    let of = |m: &ToClient| tag(&vox_core::wire::encode(m));
    let listed = [
        M::Welcome { you: 0, world: s(), palette: Vec::new(), block_size: 0.0, bounds: Bounds::default(), spawn: [0.0; 3], settings: s(), name: s(), signed_packs: Vec::new() },
        M::Packs { required: Vec::new() },
        M::Travel { url: s(), ticket: None, arrive: [0.0; 3], motion: Motion::default(), frame: Frame::SAME, packs: Vec::new() },
        M::Bye { why: s() },
        M::Correct { at: [0.0; 3] },
        M::Arrived { at: [0.0; 3], yaw: 0.0 },
        M::Refused { id: 0, why: vox_core::world::Why::Outside },
        M::EntityRefused { id: 0, why: vox_core::entity::EntityWhy::NotYours },
        M::Joined { player: 0, name: s(), avatar: Vec::new() },
        M::Left { player: 0 },
        M::Ghost { player: 0 },
        M::Elsewhere { player: 0, offset: [0; 3] },
        M::Pose { player: 0, blob: Vec::new() },
        M::Voice { player: 0, packet: VoicePacket { channel: 0, seq: 0, samples: 0, pred: 0, index: 0, data: Vec::new() } },
        M::Agents(Vec::new()),
        M::AgentActs(Vec::new()),
        M::Talkable(Vec::new()),
        M::Companions(Vec::new()),
        M::Dialogue { agent: 0, line: s(), choices: Vec::new() },
        M::DialogueEnd { agent: 0 },
        M::Quests(Vec::new()),
        M::Combat(Vec::new()),
        M::Shots(Vec::new()),
        M::Health { hp: 0, max: 0 },
        M::Inventory { coins: 0, bag: Vec::new(), equipped: Vec::new() },
        M::Drops(Vec::new()),
        M::Notice { text: s() },
    ]
    .iter()
    .filter_map(|m| Some((of(m)?, class(m))))
    .collect();
    // the last variant: one appended after it is a barrier until it is listed here
    let last = of(&M::Moved { seq: 0, at: [0.0; 3], vy: 0.0, move_v: [0.0; 2], grounded: false }).unwrap_or(0);
    Tags { listed, last }
});

/// The class of an undecoded message. One this build does not know is a barrier.
pub(super) fn class_of(b: &[u8]) -> Class {
    let Some(t) = tag(b) else { return Class::InPlace };
    let tags = &*TAGS;
    if t > tags.last {
        return Class::Barrier;
    }
    tags.listed.iter().find(|(l, _)| *l == t).map_or(Class::InPlace, |(_, c)| *c)
}

/// One frame's intake.
pub(super) struct Intake {
    since: Instant,
    share: Duration,
    handled: usize,
    /// the share is spent: what is in place waits
    deferring: bool,
    /// how many messages went ahead of waiting ones, and their bytes
    ahead: usize,
    bytes: usize,
    /// a barrier or a message over the cap waits: nothing after it goes ahead
    shut: bool,
}

impl Intake {
    pub(super) fn new(share: Duration) -> Self {
        Intake { since: Instant::now(), share, handled: 0, deferring: false, ahead: 0, bytes: 0, shut: false }
    }

    /// Whether `m`, the next in order, waits for a later frame. Asked once for each message the
    /// packs do not hold, in the order sent. The first is always taken, so a share of nothing
    /// still gets on.
    pub(super) fn waits(&mut self, m: &Incoming) -> bool {
        let data = match m {
            Incoming::Data(b) => Some(b.as_slice()),
            Incoming::Status(s) if s == "Closed" => None,
            // taken at once, whatever waits
            Incoming::Status(_) => {
                self.handled += 1;
                return false;
            }
        };
        if self.deferring || (self.handled > 0 && self.since.elapsed() >= self.share) {
            self.deferring = true;
            if !data.is_some_and(|b| self.goes_ahead(b)) {
                // "Closed" ends what the link said
                self.shut |= data.is_none();
                return true;
            }
        }
        self.handled += 1;
        false
    }

    fn goes_ahead(&mut self, b: &[u8]) -> bool {
        if self.shut {
            return false;
        }
        match class_of(b) {
            Class::InPlace => false,
            Class::Barrier => {
                self.shut = true;
                false
            }
            Class::Overtakes if self.ahead >= OVERTAKE_MOST || self.bytes >= OVERTAKE_BYTES => {
                // the rest wait behind this one, so their order holds
                self.shut = true;
                false
            }
            Class::Overtakes => {
                self.ahead += 1;
                self.bytes = self.bytes.saturating_add(b.len());
                true
            }
        }
    }
}

#[cfg(test)]
mod tests;
