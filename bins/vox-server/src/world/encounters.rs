//! A generated dungeon's encounters: rooms fill with mobs when players come near them, the goal
//! room holds the boss, and the loot markers are chests that open once.
//!
//! Only a party's copy of a generated world (`cfg.instance`) has encounters, and only the open
//! that seeds it: a restart does not put the mobs again. The plan for each room is
//! `vox_core::generator::Encounters::plan_room` (C8), so the numbers are data
//! (`data/encounters.json`). A room wakes once; leaving and coming back does not fill it again.
//!
//! Units: the file's `activate_m` is metres and the markers' cells are blocks, so it is changed
//! with `cfg.scale().blocks(..)` before it is compared with a distance.
//!
//! The party is counted when a room wakes. A raid party comes through the doorway one ticket at a
//! time, so nothing wakes until [`WAKE_GRACE_S`] seconds after the first player (not a witness)
//! is seen, and everyone who has joined by then is counted together. A player who arrives later
//! than that finds rooms already planned for the party that was there: a known limit, not a bug
//! to chase here. Witnesses neither wake rooms nor count.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use vox_art::Rng;
use vox_core::entity::{Component, EntityId, PROP_UNITS_PER_BLOCK, Prop};
use vox_core::generator::{Encounters, Marker, MarkerKind};
use vox_core::loot::Loot;
use vox_core::wire::{EntityChange, ToClient};
use vox_format::level::Generator;
use vox_format::prop::Catalogue;

use super::*;

/// Most mobs (the boss and its minions included) one instance gets, whatever the party. The
/// agents' own cap (`agents::MAX_PLACED`) is 256 for the whole world.
const MOB_CAP: usize = 200;
/// Seconds, on the world's clock, after the first player is seen before any room wakes, so a party
/// that arrives one by one is counted together.
const WAKE_GRACE_S: f64 = 5.0;
/// A chest prop's state once it has been opened.
const CHEST_OPEN: u8 = 1;
/// What a player is told when the goal room wakes.
const BOSS_NOTICE: &str = "Something stirs...";

/// The files the encounters read, checked once (their tests are `vox-core`'s `encounter_*` and
/// `loot` tests, so a bad file is a bug in the build, not in a world).
struct Data {
    encounters: Encounters,
    loot: Loot,
    catalogue: Catalogue,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| Data {
        encounters: Encounters::from_json(include_str!("../../../../data/encounters.json")).expect("data/encounters.json checks"),
        loot: Loot::from_json(include_str!("../../../../data/loot.json"), crate::agents::trade::items()).expect("data/loot.json checks"),
        catalogue: Catalogue::decode(include_bytes!("../../../../data/props/catalogue.json")).expect("data/props/catalogue.json checks"),
    })
}

/// One room's cells (blocks) for the distance check.
struct Room {
    id: u32,
    cells: Vec<[i32; 3]>,
}

/// What a generated instance keeps to fill its rooms.
pub(crate) struct Encounter {
    pool: String,
    markers: Vec<Marker>,
    seed: u64,
    /// every room but the entrance, with the cells of its markers
    rooms: Vec<Room>,
    /// the rooms that have been filled
    activated: HashSet<u32>,
    /// the chests (entity, the Loot marker's tag) this made, and the ones opened
    chests: HashMap<EntityId, String>,
    opened: HashSet<EntityId>,
    /// mobs put so far, against `cap`
    placed: usize,
    /// the most mobs this instance gets ([`MOB_CAP`]; a test sets a small one)
    pub(crate) cap: usize,
    /// the world clock (seconds) when the first player was seen, which starts the grace
    first_seen: Option<f64>,
}

impl Encounter {
    /// The encounters of a party's copy of a generated dungeon, or none for any other world.
    pub(crate) fn open(cfg: &Config) -> Option<Encounter> {
        if !cfg.instance {
            return None;
        }
        let folder = cfg.seed_world.as_ref()?;
        let Some(Generator::Dungeon(params)) = folder.file.generator.as_ref() else { return None };
        let pool = params.pool.clone();
        data().encounters.pool(&pool)?;
        let markers = match folder.markers(&cfg.pools, Some(cfg.name.as_str())) {
            Ok(m) if !m.is_empty() => m,
            Ok(_) => return None,
            Err(e) => {
                tracing::warn!("{}: the encounters' markers are not made: {e}", cfg.name);
                return None;
            }
        };
        let mut ids: Vec<u32> = markers.iter().map(|m| m.room).collect();
        ids.sort_unstable();
        ids.dedup();
        // the entrance (a room with the Spawn marker) is left empty
        let rooms = ids
            .into_iter()
            .filter(|r| !markers.iter().any(|m| m.room == *r && m.kind == MarkerKind::Spawn))
            .map(|id| Room { id, cells: markers.iter().filter(|m| m.room == id).filter_map(|m| cell_of(m.at)).collect() })
            .collect();
        Some(Encounter { pool, markers, seed: u64::from(name_seed(&cfg.name)), rooms, activated: HashSet::new(), chests: HashMap::new(), opened: HashSet::new(), placed: 0, cap: MOB_CAP, first_seen: None })
    }
}

fn cell_of(at: [i64; 3]) -> Option<[i32; 3]> {
    Some([i32::try_from(at[0]).ok()?, i32::try_from(at[1]).ok()?, i32::try_from(at[2]).ok()?])
}

impl WorldState {
    /// Once a tick: wakes each room a player has come within `activate_m` of. A world with no
    /// encounters, or none left to wake, costs a test.
    pub(crate) fn encounters_step(&mut self) {
        let Some(mut enc) = self.encounters.take() else { return };
        if enc.activated.len() < enc.rooms.len() {
            self.wake_rooms(&mut enc);
        }
        self.encounters = Some(enc);
    }

    fn wake_rooms(&mut self, enc: &mut Encounter) {
        let Some(pool) = data().encounters.pool(&enc.pool) else { return };
        // live players on the floor: a witness is only a test presence, so it neither wakes rooms
        // nor counts toward the party
        let here: Vec<[f32; 3]> = self.players.values().filter(|p| !p.dead && !p.witness).filter_map(|p| p.at).collect();
        if here.is_empty() {
            // nobody here and nothing woken: the grace starts again with whoever comes next
            if enc.activated.is_empty() {
                enc.first_seen = None;
            }
            return;
        }
        let now = self.clock_s();
        if now - *enc.first_seen.get_or_insert(now) < WAKE_GRACE_S {
            return;
        }
        let party = u8::try_from(here.len()).unwrap_or(u8::MAX);
        let reach2 = self.cfg.scale().blocks(pool.activate_m).powi(2);
        let near = |c: &[i32; 3]| {
            let to = [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5];
            here.iter().any(|a| (0..3).map(|i| (a[i] - to[i]).powi(2)).sum::<f32>() <= reach2)
        };
        let waking: Vec<u32> = enc.rooms.iter().filter(|r| !enc.activated.contains(&r.id) && r.cells.iter().any(near)).map(|r| r.id).collect();
        for room in waking {
            enc.activated.insert(room);
            let Some(plan) = data().encounters.plan_room(&enc.pool, room, &enc.markers, party, enc.seed) else { continue };
            let mut changes = Vec::new();
            // the boss first, and the cap never refuses it (it still counts), so a dungeon of many
            // rooms whose goal room wakes last still has its boss
            for (i, agent) in plan.boss.iter().chain(plan.mobs.iter()).enumerate() {
                let is_boss = i == 0 && plan.boss.is_some();
                if enc.placed >= enc.cap && !is_boss {
                    break;
                }
                if let Some(change) = self.put_encounter(Component::Agent(agent.clone())) {
                    enc.placed += 1;
                    changes.push(change);
                }
            }
            let units = PROP_UNITS_PER_BLOCK;
            let hash = data().catalogue.props.get(&pool.chest_prop).map(|e| e.hash.0);
            for chest in &plan.chests {
                let Some(hash) = hash else { break };
                let at = [chest.at[0] * units + units / 2, chest.at[1] * units, chest.at[2] * units + units / 2];
                let prop = Prop { prop: hash, at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None };
                if let Some(change) = self.put_encounter(Component::Prop(prop)) {
                    enc.chests.insert(change.entity, chest.table.clone());
                    changes.push(change);
                }
            }
            self.broadcast_entities(changes);
            if plan.boss.is_some() {
                self.broadcast(&ToClient::Notice { text: BOSS_NOTICE.into() }, None);
            }
        }
    }

    /// Puts one entity the encounters made, as an edit nobody made: stored, indexed and shown. The
    /// change is returned for the caller to send with the room's others.
    fn put_encounter(&mut self, component: Component) -> Option<EntityChange> {
        if component.validate().is_err() {
            return None;
        }
        let seq = self.seq + 1;
        let entity = self.entities.put(seq, now_unix(), "encounter".into(), None, None, component.clone())?;
        self.seq = seq;
        self.props.index_change(entity, None, Some(&component));
        self.script_sync(entity);
        self.snap_changed.insert(entities::zone_key(&component));
        Some(EntityChange { seq, entity, component: Some(component) })
    }

    /// A player used `prop` (reach and rate already checked). A chest this made that is not yet
    /// open gives its loot to `conn` and opens; anything else, or a chest already open, does nothing.
    pub(crate) fn chest_used(&mut self, conn: u64, prop: EntityId) {
        // a witness or a dead player does not take a party's chest, nor a guest (who has no bag
        // to take the loot into)
        if self.players.get(&conn).is_none_or(|p| p.witness || p.dead || p.account.is_none()) {
            return;
        }
        let Some(enc) = self.encounters.as_ref() else { return };
        let Some(table) = enc.chests.get(&prop).cloned() else { return };
        if enc.opened.contains(&prop) {
            return;
        }
        let Some((_, Component::Prop(p))) = self.entities.map.get(&prop) else { return };
        let units = PROP_UNITS_PER_BLOCK as f32;
        let at = p.at.map(|c| c as f32 / units);
        // the draw depends on the chest and the instance only, so the same chest rolls the same way
        let mut rng = Rng::new(enc.seed ^ u64::from(prop.0).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let loot = data().loot.for_chest(&table).map(|t| t.roll(&mut rng)).unwrap_or_default();
        // a floor full of held drops cannot take the loot: the chest stays shut for a later use
        // rather than losing what it held
        if !self.drops.room_for(loot.len(), self.sim_tick) {
            return;
        }
        if let Some(enc) = self.encounters.as_mut() {
            enc.opened.insert(prop);
        }
        self.spawn_loot(&loot, at, &[conn]);
        self.script_set_prop(prop, CHEST_OPEN, "chest", None, crate::triggers::Cause::Fact);
    }
}
