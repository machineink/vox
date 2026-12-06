//! The world's side of the agents: what a world keeps for them (the live agents, the colliding
//! props' cells, a cost table per nav profile) and the step it runs each tick after its scripts
//! (`docs/design/ai-navigation.md`, sections 1, 3 and 8). The ground is the server's own rule for
//! what holds a prop up, plus the props (`ground::Ground`). The brains and searches are bounded
//! by counts; the layer builds past a tick's first stop when 1 ms of the thread's CPU clock has
//! gone on the agents (as scripts are timed), so how many layers are fresh on a tick can depend
//! on the machine's load. A stale layer still answers, so that changes how soon a path sees an
//! edit, never what a body can walk through.

use std::collections::BTreeMap;
use std::time::Duration;

use vox_core::body::Occupancy;
use vox_core::entity::Component;
use vox_core::nav::CostTable;
use vox_format::level::AgentFiles;

use rusqlite::{Connection, Transaction};
use vox_core::nav::NavWorld;

use super::Agents;
use super::ground::{Ground, water_id};
use super::persist::{self, Written};
use crate::WorldState;
use crate::scripting::cpu_now;

/// The agents' share of a tick's CPU time: layer builds past the first stop when the step has
/// used it.
const AGENT_BUDGET: Duration = Duration::from_millis(1);
/// The most nav layers built or rebuilt in one tick, however much time is left.
const MAX_LAYER_BUILDS: u32 = 8;
/// The rules text for a world that has none: every block costs 1.
const NO_RULES: &str = r#"{"blocks":[]}"#;

/// What a world keeps for its agents.
pub(crate) struct AgentWorld {
    pub(crate) agents: Agents,
    /// the cells of the colliding props, rebuilt when a prop changes
    props: Occupancy,
    /// each nav profile's cost of a block, by profile id
    costs: BTreeMap<String, CostTable>,
    /// the palette id of water (not ground), as `WorldState::is_water` names it
    water: Option<u16>,
    /// the world's seed for the agents' brains: the same world gives the same choices
    seed: u64,
    /// the endless floor the layers were built with: they are all built again when it changes
    floor: Option<i32>,
    /// agent steps the world has run, kept across restarts (the meta row `agent_tick`): the
    /// brains' and the steering's clock (the script tick stands still while no trigger runs, so
    /// it is not this)
    tick: u64,
    /// the clock as last written
    tick_saved: u64,
}

impl AgentWorld {
    /// The agents of a world whose agent files are `files`. `names` are its block names by id
    /// (with a content pack's, merged) and `rules_json` the block rules for them, for the cost
    /// tables; `palette` is the world's own palette, which names water; `name` seeds the brains.
    /// A profile whose cost table cannot be made costs 1 everywhere (logged).
    pub(crate) fn new(files: AgentFiles, names: &[String], rules_json: Option<&str>, palette: &[String], name: &str) -> Self {
        let agents = Agents::new(files);
        let mut costs = BTreeMap::new();
        for (id, profile) in agents.profiles() {
            match CostTable::from_palette(profile, names, rules_json.unwrap_or(NO_RULES)) {
                Ok(t) => {
                    costs.insert(id.clone(), t);
                }
                Err(e) => eprintln!("{name}: agent profile {id:?}: no cost table ({e}); every block costs 1"),
            }
        }
        // FNV-1a of the name: a seed that stays put across restarts
        let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        AgentWorld { agents, props: Occupancy::default(), costs, water: water_id(palette), seed, floor: None, tick: 0, tick_saved: 0 }
    }

    /// Reads what a flush kept (`persist`): the clock, and the agents' rows, which the agents use
    /// as they come alive.
    pub(crate) fn load_saved(&mut self, db: &Connection) -> Result<(), String> {
        self.tick = persist::load_tick(db)?;
        self.tick_saved = self.tick;
        self.agents.restore_from(persist::load(db)?);
        Ok(())
    }

    /// Is there anything for a flush to write? The clock moves on every step of a world with
    /// agents, so such a world writes at every flush (as one with a fire burning does); the rows
    /// of agents that did not change are skipped.
    pub(crate) fn unsaved(&self) -> bool {
        self.tick != self.tick_saved || self.agents.rows_gone()
    }

    /// Writes the clock and the changed agents' rows inside the caller's transaction; pass the
    /// result to `written` once it has committed.
    pub(crate) fn write(&self, tx: &Transaction) -> Result<(u64, Written), String> {
        tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('agent_tick', ?1)", [self.tick.to_string()])
            .map_err(|e| e.to_string())?;
        Ok((self.tick, self.agents.write(tx, self.tick)?))
    }

    /// Records what `write` wrote. Call only after the transaction committed.
    pub(crate) fn written(&mut self, (tick, rows): (u64, Written)) {
        self.tick_saved = tick;
        self.agents.written(rows);
    }
}

#[cfg(test)]
impl AgentWorld {
    /// Do the agents take `c` for a colliding prop's cell?
    pub(crate) fn prop_at(&self, c: vox_core::Cell) -> bool {
        self.props.contains(c)
    }

    /// The agents' clock.
    pub(crate) fn clock(&self) -> u64 {
        self.tick
    }
}

impl WorldState {
    /// One agent step, right after the scripts each tick: the live agents follow the placed
    /// `Agent` entities, the props' cells follow the props, the awake agents think and move, then
    /// nav layers are built (one, more while the agents' time lasts, at most
    /// [`MAX_LAYER_BUILDS`]) and the layers whose blocks changed are marked for rebuilding.
    pub(crate) fn agent_step(&mut self) {
        let start = cpu_now();
        // rows read at open are checked against the ground, which needs the props first
        let restoring = self.agents.agents.restoring();
        if !restoring {
            let WorldState { agents: aw, entities, .. } = self;
            aw.agents.sync(placed(entities), &|_| false, aw.tick);
            // a world with no agents pays for the scan alone (not the time of day, which reads
            // the settings). The props' changes stay where they are (`Moved` is capped), so
            // agents placed later start from them.
            if aw.agents.len() == 0 {
                return;
            }
        }
        let hour = self.script_time();
        let floor = self.endless_floor();
        let WorldState { agents: aw, world, players, entities, props, .. } = self;
        // the floor is a setting, not a block: no chunk's version says it moved
        if floor != aw.floor {
            aw.floor = floor;
            aw.agents.clear_layers();
        }

        // a prop placed, moved or removed: the occupancy again, and the layers it reaches
        let moved = props.take_moved();
        if moved.all || !moved.cells.is_empty() {
            let mut occ = Occupancy::default();
            for (_, c) in entities.map.values() {
                if let Component::Prop(p) = c {
                    occ.extend(props.colliding_cells(p));
                }
            }
            aw.props = occ;
            if moved.all {
                aw.agents.clear_layers();
            } else {
                aw.agents.mark_stale_cells(moved.cells);
            }
        }
        let ground = Ground { world, water: aw.water, floor, props: &aw.props };
        if restoring {
            aw.agents.sync(placed(entities), &|c| ground.solid(c), aw.tick);
            if aw.agents.len() == 0 {
                return;
            }
        }
        aw.tick += 1;
        let tick = aw.tick;

        let mut seen: Vec<(u32, [f32; 3])> = players.values().filter_map(|p| Some((p.id, p.at?))).collect();
        seen.sort_by_key(|(id, _)| *id);
        let costs = &aw.costs;
        let cost = |profile: &vox_core::nav::Profile, c: vox_core::Cell| match costs.get(&profile.id) {
            Some(t) => t.cost(world.get(c)),
            None => Some(1.0),
        };
        // the step builds one layer itself
        aw.agents.step(&ground, &seen, cost, tick, aw.seed, hour);
        let mut built = 1;
        while built < MAX_LAYER_BUILDS && aw.agents.layers_waiting() && cpu_now().saturating_sub(start) < AGENT_BUDGET {
            let mut one = 1;
            aw.agents.rebuild_layers(&ground, &mut one);
            built += 1;
        }
        aw.agents.check_versions(|k| world.chunk(k).map(|c| c.version));
    }
}

/// The placed agents: each `Agent` entity's id, home and component.
fn placed(entities: &crate::entities::Entities) -> impl Iterator<Item = (vox_core::entity::EntityId, [f32; 3], &vox_core::agent::Agent)> {
    entities.map.iter().filter_map(|(id, (_, c))| match c {
        Component::Agent(a) => Some((*id, a.home, a)),
        _ => None,
    })
}
