//! Reactions: the rows of `data/reactions.json` (magma meets water, snow melts, ice melts, charge
//! ignites), run once per sim tick after the circuits. `vox_core::reaction` reads and checks the
//! rows. This module decides what they do and returns the changes; `world.rs` applies them, as it
//! applies fire's and the circuit's. The design is docs/design/block-catalogue.md, section 9 and
//! steps P8.3 to P8.7.
//!
//! The awake set: a cell is examined only while it is awake. A cell wakes when it or a cell one of
//! its checks reads changes (a block or a state; the `ten` cells, read both ways), and it sleeps
//! once it is examined with no row's conditions holding. A row whose conditions hold but whose roll fails keeps its cell awake, so a
//! melt with a chance of 64 gets its turns on later ticks instead of sleeping after one miss.
//!
//! Fire's two wet rows (`sim::owns_row`) are skipped here: fire goes out in wet and refuses to catch
//! on its own tick, and running the rows as well would apply each change twice.
//!
//! Determinism: every decision reads the world as it was at the start of the tick, the rows are
//! tried in file order, and the rolls are `sim::roll`, so the same seed and world give the same
//! changes. A cell whose target another change of the same tick already touched waits for a later
//! tick.

use std::collections::{BTreeSet, HashSet};
use std::ops::Bound::{Excluded, Unbounded};

use vox_core::reaction::{On, Outcome, Pred, Row, Table, Where, matches};
use vox_core::state::Kind;
use vox_core::world::{CHUNK, Cell, ChunkKey, World};

use crate::sim::{self, Fire, Rules};

/// Most cells the awake set holds. A wake past this drops the largest cells first (so the same
/// sequence of changes always keeps the same cells). A dropped cell wakes again on its next change.
/// The bound keeps the set's memory fixed; `--reaction-cap` bounds the work per tick.
pub const MAX_AWAKE: usize = 65_536;

/// The six faces.
const FACES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
/// The ten cells of a `ten` check: the same offsets as fire's `REACH` in `sim.rs`.
const TEN: [[i32; 3]; 10] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
    [1, 1, 0],
    [-1, 1, 0],
    [0, 1, 1],
    [0, 1, -1],
];

/// What `step` reads: the world, the palette (block `n` is `palette[n - 1]`; 0 is air), the block
/// rules and the checked table.
pub struct View<'a> {
    pub world: &'a World,
    pub palette: &'a [String],
    pub rules: &'a Rules,
    pub table: &'a Table,
}

/// One change a reaction makes. `world.rs` applies it: a block as an edit under
/// `wire::REACTION_PLAYER` (logged "reaction"), a state as a state, an ignite as fire's `kindle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Block { cell: Cell, block: u16 },
    State { cell: Cell, kind: Kind, value: u16 },
    Ignite { cell: Cell, value: u16 },
}

/// The plot rules a change must pass, asked of `world.rs` (which owns the plots). An ignite needs
/// `ignite` (fire is on and the plot allows it). A block change needs `change` (the plot allows it,
/// fire on or off). A state change needs neither: a state is not something a player built.
pub struct Gate<'a> {
    pub ignite: &'a dyn Fn(Cell) -> bool,
    pub change: &'a dyn Fn(Cell) -> bool,
}

/// The awake set and the rotating window over it.
#[derive(Clone, Debug, Default)]
pub struct Reactions {
    awake: BTreeSet<Cell>,
    /// the last cell a window examined; the next window starts after it
    window: Option<Cell>,
}

impl Reactions {
    /// No cell is awake: a tick then examines nothing.
    pub fn is_empty(&self) -> bool {
        self.awake.is_empty()
    }

    /// Wake `cell` and every cell whose checks can read it. A `near` check reads `TEN` from the
    /// checking cell, so a cell `c` reads `cell` when `cell - c` is a `TEN` offset: the checking
    /// cells are `cell` plus the negation of each offset, and `cell` plus each offset is added too
    /// (the faces are in both). Past `MAX_AWAKE` the largest cells are dropped.
    pub fn wake(&mut self, cell: Cell) {
        self.awake.insert(cell);
        for d in TEN {
            self.awake.insert(offset(cell, d));
            self.awake.insert(offset(cell, [-d[0], -d[1], -d[2]]));
        }
        while self.awake.len() > MAX_AWAKE {
            self.awake.pop_last();
        }
    }

    /// Rebuild the awake set from the world. Open and a snapshot restore need this: neither keeps an
    /// awake set, so a cell that was waiting on its roll would otherwise never be examined again.
    /// A cell joins the set when some row's `when` and `near` both hold: the check `step` makes,
    /// without the roll. So a dry dirt top does not wake at open, and a saturated one does. Rows
    /// `sim::owns_row` names are skipped, as in `step`. Past `MAX_AWAKE` the largest cells are
    /// dropped, as `wake`.
    pub fn rebuild(&mut self, view: &View) {
        self.awake.clear();
        self.window = None;
        let rows: Vec<&Row> = view.table.rows.iter().filter(|r| !sim::owns_row(&r.id)).collect();
        // no row to run (an empty table, or fire's rows alone): no cell can change, so none waits
        if rows.is_empty() {
            return;
        }
        // A row names a block (or a tag) in its `when`, or it is state-only. A block row reads only
        // the cells of a block some block row names. A state-only row reads only the cells its chunk
        // lists in its states: `Table::parse` refuses a state-only `when` with min 0, so a cell with
        // no state never matches one, and no row reads every cell.
        let block_rows: Vec<&Row> = rows.iter().copied().filter(|r| r.when.block.is_some()).collect();
        let state_rows: Vec<&Row> = rows.iter().copied().filter(|r| r.when.block.is_none()).collect();
        // the block ids a block row's `when` can match, by name and tags (its state is not read here)
        let candidate: Vec<bool> = (0..=view.palette.len())
            .map(|i| {
                let Ok(id) = u16::try_from(i) else { return false };
                let (name, tags) = (block_name(view.palette, id), view.rules.tags(id));
                block_rows.iter().any(|r| matches(&Pred { block: r.when.block.clone(), state: None }, name, tags, |_| 0))
            })
            .collect();
        // chunks with blocks, and chunks with states (a state can sit on air)
        let mut keys: Vec<ChunkKey> = view.world.keys();
        keys.extend(view.world.state_chunks());
        keys.sort();
        keys.dedup();
        // An id the table does not know is not skipped: the full check decides.
        let may_match = |id: u16| candidate.get(usize::from(id)).copied().unwrap_or(true);
        for key in keys {
            let origin = key.origin();
            let chunk = view.world.chunk(key);
            // A block row can match a cell only through a candidate id, and every id a chunk holds is
            // in its palette. So a chunk whose palette holds no candidate is skipped without a cell
            // read. An absent chunk is all air: it is read only when air is a candidate.
            let reads = match chunk {
                Some(c) => c.palette().any(may_match),
                None => may_match(0),
            };
            if !block_rows.is_empty() && reads {
                for x in 0..CHUNK {
                    for y in 0..CHUNK {
                        for z in 0..CHUNK {
                            let cell = offset(origin, [x, y, z]);
                            let id = chunk.map_or(0, |c| c.get(cell));
                            if !may_match(id) {
                                continue;
                            }
                            if block_rows.iter().any(|r| near_matched(view, r, cell).is_some()) {
                                self.keep(cell);
                            }
                        }
                    }
                }
            }
            // the state-only rows: the cells this chunk lists in its states, each once
            if let Some(states) = view.world.states(key).filter(|_| !state_rows.is_empty()) {
                let mut cells: Vec<Cell> = states.iter().map(|(idx, _, _)| cell_in(origin, idx)).collect();
                cells.sort();
                cells.dedup();
                for cell in cells {
                    if state_rows.iter().any(|r| near_matched(view, r, cell).is_some()) {
                        self.keep(cell);
                    }
                }
            }
        }
    }

    /// Add a cell found by `rebuild`. Past `MAX_AWAKE` the largest cell goes, as in `wake`.
    fn keep(&mut self, cell: Cell) {
        self.awake.insert(cell);
        while self.awake.len() > MAX_AWAKE {
            self.awake.pop_last();
        }
    }

    /// The next `cap` awake cells in cell order, after the last window's end and wrapping to the
    /// start. Every awake cell is returned within `len / cap` windows if the set does not change.
    fn next_window(&mut self, cap: usize) -> Vec<Cell> {
        let cells: Vec<Cell> = match self.window {
            None => self.awake.iter().take(cap).copied().collect(),
            Some(w) => self
                .awake
                .range((Excluded(w), Unbounded))
                .chain(self.awake.range(..=w))
                .take(cap)
                .copied()
                .collect(),
        };
        if let Some(&last) = cells.last() {
            self.window = Some(last);
        }
        cells
    }

    /// One tick: examine the window's cells and return their changes. A cell whose conditions held
    /// for no row leaves the awake set. `gate` holds the plot rules (see [`Gate`]).
    pub fn step(
        &mut self,
        view: &View,
        fire: &mut Fire,
        tick: u64,
        seed: u32,
        cap: usize,
        gate: &Gate,
    ) -> Vec<Change> {
        let cells = self.next_window(cap);
        let mut changes = Vec::new();
        let mut touched: HashSet<Cell> = HashSet::new();
        for cell in cells {
            let mut held = false;
            for row in &view.table.rows {
                // fire owns its wet rows: it puts out and refuses fire itself (`sim::owns_row`)
                if sim::owns_row(&row.id) {
                    continue;
                }
                let Some(matched) = near_matched(view, row, cell) else { continue };
                // a row whose conditions hold keeps the cell awake even when its actions would change
                // nothing (a charged wire beside charred planks: `ignite` returns None). The cost is
                // examinations, bounded by the cap and `MAX_AWAKE`; the cell sleeps once its conditions stop.
                held = true;
                if sim::roll(seed, tick, cell, row.salt) >= row.chance {
                    continue;
                }
                // the first row whose conditions hold and whose roll passes decides the cell
                let targets: Vec<Vec<Cell>> = row.then.iter().map(|a| targets_of(a.on, cell, &matched)).collect();
                let all: Vec<Cell> = targets.iter().flatten().copied().collect();
                if !all.iter().any(|c| touched.contains(c)) {
                    for (action, cells) in row.then.iter().zip(&targets) {
                        for &target in cells {
                            if let Some(change) = act(view, fire, &action.outcome, target, tick, seed, gate) {
                                changes.push(change);
                            }
                        }
                    }
                    touched.extend(all);
                }
                break;
            }
            if !held {
                self.awake.remove(&cell);
            }
        }
        changes
    }
}

// Calls to `near_matched` on this thread. The cost test reads it: a rebuild over terrain must make
// none, so the count says how many cells were looked at, without timing anything.
#[cfg(test)]
thread_local! {
    static NEAR_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The cells `row`'s neighbourhood check finds, when the cell's own condition and the check both
/// hold; `None` otherwise. The matched cells are those that hold the row's predicate.
fn near_matched(view: &View, row: &Row, cell: Cell) -> Option<Vec<Cell>> {
    #[cfg(test)]
    NEAR_CALLS.with(|n| n.set(n.get() + 1));
    if !pred_holds(view, &row.when, cell) {
        return None;
    }
    let around: Vec<Cell> = match row.near.at {
        Where::SelfCell => vec![cell],
        Where::Faces => FACES.iter().map(|d| offset(cell, *d)).collect(),
        Where::Above => vec![offset(cell, [0, 1, 0])],
        Where::Below => vec![offset(cell, [0, -1, 0])],
        Where::Ten => TEN.iter().map(|d| offset(cell, *d)).collect(),
    };
    let matched: Vec<Cell> = around.into_iter().filter(|c| pred_holds(view, &row.near.pred, *c)).collect();
    let need = usize::from(row.near.count.max(1));
    (matched.len() >= need).then_some(matched)
}

/// The cells an action with `on` changes: the decided cell, the matched neighbours, or the cell
/// below the decided cell.
fn targets_of(on: On, cell: Cell, matched: &[Cell]) -> Vec<Cell> {
    match on {
        On::Cell => vec![cell],
        On::Near => matched.to_vec(),
        On::Below => vec![offset(cell, [0, -1, 0])],
    }
}

/// One outcome at one target cell, or `None` when it would change nothing (or may not happen).
fn act(
    view: &View,
    fire: &mut Fire,
    outcome: &Outcome,
    cell: Cell,
    tick: u64,
    seed: u32,
    gate: &Gate,
) -> Option<Change> {
    match outcome {
        Outcome::SetBlock(name) => {
            let block = block_id(view.palette, name)?;
            // a block in a claimed plot is the player's: a reaction may not change it
            if !(gate.change)(cell) {
                return None;
            }
            (view.world.get(cell) != block).then_some(Change::Block { cell, block })
        }
        Outcome::SetState(kind, value) => {
            (view.world.state(cell, *kind) != *value).then_some(Change::State { cell, kind: *kind, value: *value })
        }
        Outcome::Clear(kind) => {
            // fire keeps its own record of what burns, so a cleared fire is forgotten there too
            if *kind == Kind::Burning {
                fire.forget(cell);
            }
            (view.world.state(cell, *kind) != 0).then_some(Change::State { cell, kind: *kind, value: 0 })
        }
        Outcome::Ignite => {
            if !(gate.ignite)(cell) {
                return None;
            }
            match fire.ignite(cell, None, view.world, view.rules, tick, seed) {
                Some(sim::Change::Burning { cell, value }) => Some(Change::Ignite { cell, value }),
                _ => None,
            }
        }
    }
}

/// Whether `pred` holds at `cell`: its block (or tag), and its state range.
fn pred_holds(view: &View, pred: &Pred, cell: Cell) -> bool {
    let id = view.world.get(cell);
    matches(pred, block_name(view.palette, id), view.rules.tags(id), |k| view.world.state(cell, k))
}

/// The name of block `id`; air is `"air"`, which is not in the palette.
fn block_name(palette: &[String], id: u16) -> &str {
    if id == 0 {
        return "air";
    }
    palette.get(usize::from(id) - 1).map_or("", String::as_str)
}

/// The id of the block named `name` (`"air"` is 0), or `None` when the palette has no such block.
fn block_id(palette: &[String], name: &str) -> Option<u16> {
    if name == "air" {
        return Some(0);
    }
    palette.iter().position(|p| p == name).and_then(|i| u16::try_from(i + 1).ok())
}

/// The cell at index `idx` of the chunk at `origin`: `y*1024 + z*32 + x`, as `vox_core::state` numbers
/// a chunk's states.
fn cell_in(origin: Cell, idx: u16) -> Cell {
    let i = i32::from(idx);
    offset(origin, [i % CHUNK, i / (CHUNK * CHUNK), (i / CHUNK) % CHUNK])
}

/// `c` moved by `d`.
fn offset(c: Cell, d: [i32; 3]) -> Cell {
    [c[0] + d[0], c[1] + d[1], c[2] + d[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Plot, WorldState};

    const BLOCKS: &str = include_str!("../../../data/blocks.json");
    const REACTIONS: &str = include_str!("../../../data/reactions.json");
    const CIRCUITS: &str = include_str!("../../../data/circuits.json");

    /// A database path under the temp dir (TMPDIR is set for the acceptance run).
    fn db(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("vox-reaction-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("{name}.db"));
        let _ = std::fs::remove_file(&p);
        p.to_str().unwrap().to_string()
    }

    /// A world with the real palette, burn rules and reaction rows, and fire, snow, wet and
    /// circuits as the defaults have them.
    fn open(name: &str) -> WorldState {
        open_at(&db(name))
    }

    /// The world at `path`, opened as it is (a reopen keeps what was saved). Every test world has
    /// the name "unit", so they all have one seed.
    fn open_at(path: &str) -> WorldState {
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let mut c = Config::new(path.to_string(), palette);
        c.name = "unit".into();
        c.blocks_json = Some(BLOCKS.into());
        c.reactions_json = Some(REACTIONS.into());
        WorldState::open(c).unwrap()
    }

    fn id(s: &WorldState, name: &str) -> u16 {
        if name == "air" {
            return 0;
        }
        (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
    }

    /// Place `name` at `cell` and wake it, as a player's edit does.
    fn place(s: &mut WorldState, cell: Cell, name: &str) {
        let block = id(s, name);
        s.world.set(cell, block);
        s.reactions.wake(cell);
    }

    #[test]
    fn reactions_magma_with_water_above_becomes_obsidian() {
        let mut s = open("magma_above");
        let cell = [4, 10, 4];
        place(&mut s, cell, "magma");
        place(&mut s, [4, 11, 4], "water");
        s.sim_run(20);
        assert_eq!(s.world.get(cell), id(&s, "obsidian"));
    }

    #[test]
    fn reactions_magma_with_water_beside_becomes_basalt() {
        let mut s = open("magma_beside");
        let cell = [4, 10, 4];
        place(&mut s, cell, "magma");
        place(&mut s, [5, 10, 4], "water");
        s.sim_run(20);
        assert_eq!(s.world.get(cell), id(&s, "basalt"));
    }

    #[test]
    fn reactions_no_water_no_change() {
        let mut s = open("no_water");
        let cell = [4, 10, 4];
        place(&mut s, cell, "magma");
        s.sim_run(50);
        assert_eq!(s.world.get(cell), id(&s, "magma"));
        assert!(s.reactions.is_empty(), "a cell whose conditions never held stayed awake");
    }

    /// Give `cell` a `Wet` value of `value` and wake it, as the wet sweep's change does.
    fn wet(s: &mut WorldState, cell: Cell, value: u16) {
        assert!(s.world.set_state(cell, Kind::Wet, value).is_ok(), "the wet state was refused");
        s.reactions.wake(cell);
    }

    /// Rain at 1 mm/h over air at 10 C, as `wet.rs` tests it. The sweep holds a top at its soak
    /// under rain; in dry air it dries a sixteenth a tick, faster than a roll of 1 in 16 turns a top.
    fn rain() -> sim::Env {
        sim::Env { temp_dc: 100, humidity: 90, wind_dms: [0, 0], rain_tenths: 10, snowing: false }
    }

    #[test]
    fn reactions_saturated_dirt_top_turns_to_mud_and_keeps_its_wet() {
        let mut s = open("dirt_sat");
        // the saturation a dirt top reaches: its soak (0.6) times 16 in blocks.json
        let sat = s.rules.soak_hold(id(&s, "dirt"));
        assert_eq!(sat, 10, "dirt's soak is 0.6, so 10 sixteenths");
        let cell = [4, 10, 4];
        place(&mut s, cell, "dirt");
        wet(&mut s, cell, u16::from(sat));
        s.sim_env_override = Some(rain());
        s.sim_run(400);
        assert_eq!(s.world.get(cell), id(&s, "sodden_dirt"), "a saturated dirt top did not turn to mud");
        assert_eq!(s.world.state(cell, Kind::Wet), u16::from(sat), "the turn lost the cell's wetness");
    }

    #[test]
    fn reactions_dirt_below_saturation_and_grass_at_saturation_do_not_turn() {
        let mut s = open("dirt_not_sat");
        let (dirt, grass) = ([4, 10, 4], [8, 10, 4]);
        place(&mut s, dirt, "dirt");
        wet(&mut s, dirt, 9);
        place(&mut s, grass, "grass");
        wet(&mut s, grass, 10);
        s.sim_run(300);
        assert_eq!(s.world.get(dirt), id(&s, "dirt"), "dirt below saturation turned");
        assert_eq!(s.world.get(grass), id(&s, "grass"), "grass at saturation turned");
    }

    #[test]
    fn reactions_placed_mud_never_changes() {
        let mut s = open("mud_stays");
        let (wet_mud, dry_mud) = ([4, 10, 4], [8, 10, 4]);
        place(&mut s, wet_mud, "mud");
        wet(&mut s, wet_mud, 10);
        place(&mut s, dry_mud, "mud");
        s.sim_run(400);
        assert_eq!(s.world.get(wet_mud), id(&s, "mud"), "a placed mud block turned");
        assert_eq!(s.world.get(dry_mud), id(&s, "mud"), "a dry placed mud block changed");
    }

    #[test]
    fn reactions_sodden_dirt_dries_back_to_dirt_only_at_wet_zero() {
        let mut s = open("sodden_dries");
        let cell = [4, 10, 4];
        place(&mut s, cell, "sodden_dirt");
        wet(&mut s, cell, 10);
        s.sim_env_override = Some(rain());
        s.sim_run(200);
        assert_eq!(s.world.get(cell), id(&s, "sodden_dirt"), "sodden dirt dried while still wet");
        assert_eq!(s.world.state(cell, Kind::Wet), 10, "rain did not hold the sodden top at its soak");
        // dry air: the sweep dries it a sixteenth a tick; the change to 0 wakes the cell, and the row fires
        s.sim_env_override = Some(sim::Env::dry());
        s.sim_run(400);
        assert_eq!(s.world.get(cell), id(&s, "dirt"), "dry sodden dirt did not go back to dirt");
    }

    #[test]
    fn reactions_same_seed_same_mud_turns() {
        let layout = |s: &mut WorldState| {
            for x in 0..8 {
                place(s, [x, 10, 0], "dirt");
                wet(s, [x, 10, 0], 10);
            }
        };
        let mut a = open("mud_seed_a");
        let mut b = open("mud_seed_b");
        layout(&mut a);
        layout(&mut b);
        a.sim_env_override = Some(rain());
        b.sim_env_override = Some(rain());
        a.sim_run(60);
        b.sim_run(60);
        assert!((0..8).any(|x| a.world.get([x, 10, 0]) == id(&a, "sodden_dirt")), "no dirt turned in 60 ticks");
        for x in 0..8 {
            let cell = [x, 10, 0];
            assert_eq!(a.world.get(cell), b.world.get(cell), "cell {cell:?} differs");
            assert_eq!(a.world.state(cell, Kind::Wet), b.world.state(cell, Kind::Wet), "wet at {cell:?} differs");
        }
    }

    #[test]
    fn reactions_same_seed_same_result() {
        // two worlds with the same name (so the same seed) and the same ice and fire layout; each
        // fire block is face-adjacent to its ice, so the ice melts on its rolls
        let layout = |s: &mut WorldState| {
            for x in 0..8 {
                place(s, [x, 10, 0], "ice");
                place(s, [x, 10, 1], "fire");
            }
        };
        let mut a = open("seed_a");
        let mut b = open("seed_b");
        layout(&mut a);
        layout(&mut b);
        a.sim_run(30);
        b.sim_run(30);
        assert!((0..8).any(|x| a.world.get([x, 10, 0]) == id(&a, "water")), "no ice melted in 30 ticks");
        for x in 0..8 {
            let cell = [x, 10, 0];
            assert_eq!(a.world.get(cell), b.world.get(cell), "cell {cell:?} differs");
        }
    }

    #[test]
    fn reactions_ice_by_fire_in_a_claimed_plot_does_not_melt() {
        let mut s = open("ice_plot");
        s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
        let (inside, outside) = ([4, 10, 4], [20, 10, 20]);
        place(&mut s, inside, "ice");
        place(&mut s, [4, 10, 5], "fire");
        place(&mut s, outside, "ice");
        place(&mut s, [20, 10, 21], "fire");
        s.sim_run(60);
        assert_eq!(s.world.get(inside), id(&s, "ice"), "a reaction melted ice in a claimed plot");
        assert_eq!(s.world.get(outside), id(&s, "water"), "ice outside a plot did not melt");
    }

    #[test]
    fn reactions_wake_reaches_the_cells_a_ten_check_reads() {
        // a `ten` check at c reads c + d for each TEN offset d, so a change at x must wake c = x - d
        let mut r = Reactions::default();
        let x = [10, 10, 10];
        r.wake(x);
        for d in TEN {
            let reader = offset(x, [-d[0], -d[1], -d[2]]);
            assert!(r.awake.contains(&reader), "a ten check at {reader:?} reads {x:?} (offset {d:?}) and was not woken");
        }
    }

    #[test]
    fn reactions_cap_one_examines_every_awake_cell_in_n_windows() {
        let mut r = Reactions::default();
        let cells: Vec<Cell> = (0..5).map(|i| [i * 3, 0, 0]).collect();
        for c in &cells {
            r.awake.insert(*c);
        }
        let mut seen = Vec::new();
        for _ in 0..cells.len() {
            seen.extend(r.next_window(1));
        }
        seen.sort();
        assert_eq!(seen, cells, "a window missed an awake cell");
        // the window goes on round: the next one is the first cell again
        assert_eq!(r.next_window(1), vec![cells[0]]);
    }

    #[test]
    fn reactions_awake_set_is_bounded() {
        let mut r = Reactions::default();
        for i in 0..(MAX_AWAKE as i32 + 100) {
            r.wake([i, 0, 0]);
        }
        assert_eq!(r.awake.len(), MAX_AWAKE);
        assert!(r.awake.contains(&[0, 0, 0]), "the smallest cell was dropped");
    }

    #[test]
    fn reactions_quiet_world_examines_nothing() {
        let mut s = open("quiet");
        assert!(s.reactions.is_empty());
        s.sim_run(100);
        assert!(s.reactions.is_empty());
        assert!(s.log.is_empty(), "a quiet world changed a block");
    }

    #[test]
    fn reactions_run_with_fire_snow_wet_and_circuits_off() {
        let mut s = open("all_off");
        s.cfg.fire = false;
        s.cfg.snow = false;
        s.cfg.wet = false;
        s.cfg.circuits = false;
        let cell = [4, 10, 4];
        place(&mut s, cell, "ice");
        place(&mut s, [5, 10, 4], "fire");
        s.sim_run(60);
        assert_eq!(s.world.get(cell), id(&s, "water"), "a reaction did not run with the others off");
    }

    #[test]
    fn reactions_ice_next_to_fire_block_becomes_water() {
        let mut s = open("ice_fire");
        let cell = [4, 10, 4];
        place(&mut s, cell, "dense_ice");
        place(&mut s, [4, 10, 5], "fire");
        s.sim_run(60);
        assert_eq!(s.world.get(cell), id(&s, "water"));
    }

    #[test]
    fn reactions_snow_under_fire_becomes_air_and_ground_below_is_wet() {
        let mut s = open("snow_fire");
        let (ground, snow) = ([4, 9, 4], [4, 10, 4]);
        place(&mut s, ground, "stone");
        place(&mut s, snow, "snow");
        place(&mut s, [4, 11, 4], "fire");
        // checked on the tick the snow goes: the reactions run last in a tick, and the wetness sweep
        // dries an exposed top again on later ticks
        let mut melted = false;
        for _ in 0..200 {
            s.sim_run(1);
            if s.world.get(snow) == 0 {
                melted = true;
                break;
            }
        }
        assert!(melted, "the snow did not melt");
        assert_eq!(s.world.state(ground, Kind::Wet), 8, "the ground below is not Wet 8");
    }

    #[test]
    fn reactions_charged_wire_next_to_planks_ignites_them() {
        let mut s = open("charge_planks");
        s.cfg.fire = true;
        let (wire, planks) = ([4, 10, 4], [5, 10, 4]);
        place(&mut s, wire, "wire");
        place(&mut s, planks, "planks");
        s.set_cell_state(wire, Kind::Charged, 5);
        let mut lit = false;
        for _ in 0..200 {
            s.sim_run(1);
            if s.world.state(planks, Kind::Burning) > 0 {
                lit = true;
                break;
            }
        }
        assert!(lit, "the charged wire did not light the planks");
    }

    #[test]
    fn reactions_charged_wire_in_a_claimed_plot_does_not_ignite() {
        let mut s = open("charge_plot");
        s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
        let (wire, planks) = ([4, 10, 4], [5, 10, 4]);
        place(&mut s, wire, "wire");
        place(&mut s, planks, "planks");
        s.set_cell_state(wire, Kind::Charged, 5);
        s.sim_run(200);
        assert_eq!(s.world.state(planks, Kind::Burning), 0, "a reaction lit a claimed plot");
        assert!(!s.fire.contains(planks));
    }

    /// Magma under water, and snow over ground beside a hearth (`fire`, which never burns): rows
    /// that melt or change over several ticks, on cells the test places.
    fn melts(s: &mut WorldState) {
        place(s, [4, 10, 4], "magma");
        place(s, [4, 11, 4], "water");
        place(s, [8, 10, 0], "ice");
        place(s, [8, 10, 1], "fire");
        place(s, [0, 9, 9], "stone");
        place(s, [0, 10, 9], "snow");
        place(s, [0, 10, 10], "fire");
    }

    /// The blocks of the box the tests place their cells in, in cell order.
    fn box_blocks(s: &WorldState) -> Vec<u16> {
        let mut out = Vec::new();
        for x in -1..12 {
            for y in 8..13 {
                for z in -1..12 {
                    out.push(s.world.get([x, y, z]));
                }
            }
        }
        out
    }

    /// Every chunk's states, encoded, in chunk order.
    fn state_bytes(s: &WorldState) -> Vec<(vox_core::world::ChunkKey, Vec<u8>)> {
        let mut keys = s.world.state_chunks();
        keys.sort();
        keys.into_iter().map(|k| (k, s.world.states(k).unwrap().encode())).collect()
    }

    #[test]
    fn reactions_600_ticks_same_seed_give_the_same_states_and_blocks() {
        let mut a = open("det_600_a");
        let mut b = open("det_600_b");
        for s in [&mut a, &mut b] {
            melts(s);
            place(s, [12, 10, 4], "wire");
            place(s, [13, 10, 4], "planks");
            s.set_cell_state([12, 10, 4], Kind::Charged, 5);
        }
        a.sim_run(600);
        b.sim_run(600);
        assert_eq!(a.world.get([8, 10, 0]), id(&a, "water"), "the ice did not melt in 600 ticks");
        assert_eq!(a.world.get([4, 10, 4]), id(&a, "obsidian"), "the magma did not harden in 600 ticks");
        assert_eq!(box_blocks(&a), box_blocks(&b), "the blocks differ");
        assert_eq!(state_bytes(&a), state_bytes(&b), "the states differ");
    }

    /// Save and reopen at tick 300, with the blocks, states and sim tick kept. This restarts after
    /// the melts have settled; `reactions_restart_at_tick_one_continues_identically` restarts while
    /// they are still waiting on their rolls.
    #[test]
    fn reactions_restart_in_the_middle_continues_identically() {
        let mut straight = open("restart_straight");
        melts(&mut straight);
        straight.sim_run(600);

        let path = db("restart_reopened");
        let mut first = open_at(&path);
        melts(&mut first);
        first.sim_run(300);
        first.dirty.extend(first.world.keys());
        first.flush().unwrap();
        drop(first);
        let mut second = open_at(&path);
        second.sim_run(300);

        assert_eq!(box_blocks(&straight), box_blocks(&second), "the blocks differ after a restart");
        assert_eq!(state_bytes(&straight), state_bytes(&second), "the states differ after a restart");
    }

    /// Save and reopen at tick 1, while the ice and the snow are still waiting on their 64/256 rolls
    /// (the magma's row rolls 255, so it has acted by then). The reopened world rebuilds its awake
    /// set at open, and continues as the straight run does. A charged wire is left out: `Charged` is
    /// cleared on open by design, and the test world has no circuits to solve it again.
    #[test]
    fn reactions_restart_at_tick_one_continues_identically() {
        let mut straight = open("restart1_straight");
        melts(&mut straight);
        straight.sim_run(600);

        let path = db("restart1_reopened");
        let mut first = open_at(&path);
        melts(&mut first);
        first.sim_run(1);
        first.dirty.extend(first.world.keys());
        first.flush().unwrap();
        drop(first);
        let mut second = open_at(&path);
        for (cell, name) in [([8, 10, 0], "ice"), ([0, 10, 9], "snow")] {
            if second.world.get(cell) == id(&second, name) {
                assert!(second.reactions.awake.contains(&cell), "the {name} at {cell:?} was not woken at open");
            }
        }
        second.sim_run(599);

        assert_eq!(box_blocks(&straight), box_blocks(&second), "the blocks differ after a restart at tick 1");
        assert_eq!(state_bytes(&straight), state_bytes(&second), "the states differ after a restart at tick 1");
    }

    #[test]
    fn reactions_open_wakes_only_the_cells_a_row_matches() {
        let path = db("open_matches");
        let mut first = open_at(&path);
        place(&mut first, [4, 10, 4], "magma");
        place(&mut first, [4, 11, 4], "water");
        place(&mut first, [5, 10, 4], "stone");
        first.dirty.extend(first.world.keys());
        first.flush().unwrap();
        drop(first);
        let second = open_at(&path);
        let awake: Vec<Cell> = second.reactions.awake.iter().copied().collect();
        assert_eq!(awake, vec![[4, 10, 4]], "the open woke other cells than the magma");
    }

    #[test]
    fn reactions_open_wakes_a_saturated_dirt_top_and_no_dry_dirt() {
        let path = db("open_dirt");
        let mut first = open_at(&path);
        let sat = [4, 10, 4];
        for x in 0..8 {
            for z in 0..8 {
                place(&mut first, [x, 10, z], "dirt");
            }
        }
        first.set_cell_state(sat, Kind::Wet, 10);
        first.dirty.extend(first.world.keys());
        first.flush().unwrap();
        drop(first);
        let second = open_at(&path);
        assert_eq!(second.reactions.awake.iter().copied().collect::<Vec<Cell>>(), vec![sat], "open woke other than the saturated dirt top");
    }

    /// Fill chunk `k` (along x) with stone.
    fn stone_chunk(s: &mut WorldState, k: i32) {
        let stone = id(s, "stone");
        for x in 0..CHUNK {
            for y in 0..CHUNK {
                for z in 0..CHUNK {
                    s.world.set([k * CHUNK + x, y, z], stone);
                }
            }
        }
    }

    /// Terrain of no candidate block and no state: rebuild makes no row check on any cell. Counted,
    /// not timed, so it does not depend on the machine.
    #[test]
    fn reactions_rebuild_runs_no_row_on_stone_terrain() {
        let mut s = open("rebuild_stone");
        for k in 0..8 {
            stone_chunk(&mut s, k);
        }
        NEAR_CALLS.with(|n| n.set(0));
        let mut r = Reactions::default();
        r.rebuild(&View { world: &s.world, palette: &s.cfg.palette, rules: &s.rules, table: &s.reaction_table });
        assert!(r.is_empty(), "stone terrain woke a cell at open");
        assert_eq!(NEAR_CALLS.with(|n| n.get()), 0, "rebuild ran a row on a cell of stone");
    }

    /// A paletted chunk of stone, water and air has no candidate id, so rebuild skips it: no row runs
    /// on any of its cells. A magma under water in the next chunk still wakes, so the rebuild did run.
    #[test]
    fn reactions_rebuild_skips_a_paletted_chunk_with_no_candidate() {
        let mut s = open("rebuild_skip_palette");
        stone_chunk(&mut s, 0);
        let (water, magma) = (id(&s, "water"), id(&s, "magma"));
        for x in 0..8 {
            s.world.set([x, 10, 4], water);
        }
        s.world.set([8, 10, 4], 0);
        let magma_cell = [36, 10, 4];
        s.world.set(magma_cell, magma);
        s.world.set([36, 11, 4], water);
        NEAR_CALLS.with(|n| n.set(0));
        let mut r = Reactions::default();
        r.rebuild(&View { world: &s.world, palette: &s.cfg.palette, rules: &s.rules, table: &s.reaction_table });
        let awake: Vec<Cell> = r.awake.iter().copied().collect();
        assert_eq!(awake, vec![magma_cell], "rebuild woke the wrong cells");
        let calls = NEAR_CALLS.with(|n| n.get());
        assert!(calls > 0 && calls < 100, "rebuild made {calls} row checks; expected a few");
    }

    /// Rebuild checks a candidate block's cells and a state's cells, and no other: a magma under water
    /// wakes, a charged wire beside planks wakes, and a charged wire beside stone does not. The count is
    /// a few checks, not the 32768 cells of the stone chunk.
    #[test]
    fn reactions_rebuild_checks_candidate_and_state_cells_only() {
        let mut s = open("rebuild_reads");
        stone_chunk(&mut s, 0);
        let (magma_id, water_id, wire_id, planks_id, stone_id) =
            (id(&s, "magma"), id(&s, "water"), id(&s, "wire"), id(&s, "planks"), id(&s, "stone"));
        let (magma, wire, wire_far) = ([4, 10, 4], [40, 10, 4], [72, 10, 4]);
        s.world.set(magma, magma_id);
        s.world.set([4, 11, 4], water_id);
        s.world.set(wire, wire_id);
        s.world.set([41, 10, 4], planks_id);
        s.world.set(wire_far, wire_id);
        s.world.set([73, 10, 4], stone_id);
        assert!(s.world.set_state(wire, Kind::Charged, 5).is_ok());
        assert!(s.world.set_state(wire_far, Kind::Charged, 5).is_ok());
        NEAR_CALLS.with(|n| n.set(0));
        let mut r = Reactions::default();
        r.rebuild(&View { world: &s.world, palette: &s.cfg.palette, rules: &s.rules, table: &s.reaction_table });
        let awake: Vec<Cell> = r.awake.iter().copied().collect();
        assert_eq!(awake, vec![magma, wire], "rebuild woke the wrong cells");
        let calls = NEAR_CALLS.with(|n| n.get());
        assert!(calls > 0 && calls < 100, "rebuild made {calls} row checks; expected a few");
    }

    #[test]
    fn reactions_rebuild_with_no_rows_wakes_nothing() {
        let mut s = open("rebuild_no_rows");
        place(&mut s, [4, 10, 4], "magma");
        place(&mut s, [4, 11, 4], "water");
        let empty = vox_core::reaction::Table { rows: Vec::new() };
        let view = View { world: &s.world, palette: &s.cfg.palette, rules: &s.rules, table: &empty };
        let mut r = Reactions::default();
        r.rebuild(&view);
        assert!(r.is_empty(), "an empty table woke a cell at open");
    }

    #[test]
    fn reactions_open_with_no_candidate_blocks_wakes_nothing() {
        let path = db("open_no_candidates");
        let mut first = open_at(&path);
        place(&mut first, [4, 10, 4], "stone");
        place(&mut first, [5, 10, 4], "planks");
        place(&mut first, [6, 10, 4], "water");
        place(&mut first, [7, 10, 4], "fire");
        first.dirty.extend(first.world.keys());
        first.flush().unwrap();
        drop(first);
        let second = open_at(&path);
        assert!(second.reactions.is_empty(), "a world with no candidate block woke a cell at open");
    }

    #[test]
    fn reactions_never_write_charged() {
        // the real circuits, with no source: nothing may hold charge after 600 ticks, and the
        // reaction rows (planks and wire beside each other) must not set it
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let mut c = Config::new(db("never_charged"), palette);
        c.name = "unit".into();
        c.blocks_json = Some(BLOCKS.into());
        c.circuits_json = Some(CIRCUITS.into());
        c.reactions_json = Some(REACTIONS.into());
        let mut s = WorldState::open(c).unwrap();
        for x in 0..4 {
            place(&mut s, [x, 10, 4], "wire");
            place(&mut s, [x, 10, 5], "planks");
        }
        s.sim_run(600);
        for x in 0..4 {
            for z in 4..6 {
                assert_eq!(s.world.state([x, 10, z], Kind::Charged), 0, "a cell holds Charged");
            }
        }
    }

    /// Dirt as fire leaves it under a plant that burned on grass: `Char` 255 and `PlantChar` 255.
    fn scorch(s: &mut WorldState, cell: Cell) {
        place(s, cell, "dirt");
        s.set_cell_state(cell, Kind::Char, 255);
        s.set_cell_state(cell, Kind::PlantChar, 255);
    }

    #[test]
    fn reactions_scorched_dirt_beside_grass_greens_and_loses_its_states() {
        let mut s = open("green_one");
        let cell = [4, 10, 4];
        place(&mut s, [5, 10, 4], "grass");
        scorch(&mut s, cell);
        s.sim_run(4000);
        assert_eq!(s.world.get(cell), id(&s, "grass"), "scorched dirt beside grass did not green");
        assert_eq!(s.world.state(cell, Kind::Char), 0, "the green kept Char");
        assert_eq!(s.world.state(cell, Kind::PlantChar), 0, "the green kept PlantChar");
    }

    #[test]
    fn reactions_scorched_dirt_with_no_grass_beside_stays() {
        let mut s = open("green_none");
        let cell = [4, 10, 4];
        scorch(&mut s, cell);
        s.sim_run(4000);
        assert_eq!(s.world.get(cell), id(&s, "dirt"), "scorched dirt with no grass beside it turned");
        assert_eq!(s.world.state(cell, Kind::Char), 255);
    }

    #[test]
    fn reactions_clean_dirt_beside_grass_does_not_green() {
        let mut s = open("green_clean");
        let cell = [4, 10, 4];
        place(&mut s, [5, 10, 4], "grass");
        place(&mut s, cell, "dirt");
        s.sim_run(4000);
        assert_eq!(s.world.get(cell), id(&s, "dirt"), "dirt with no Char turned to grass");
    }

    #[test]
    fn reactions_scorched_row_greens_from_the_grass_end_in() {
        // grass at x 3; scorched dirt at x 4, 5, 6. Each cell only sees grass once the one before it is
        // green, so the first ticks they read as grass must not go back toward the far end.
        let mut s = open("green_row");
        place(&mut s, [3, 10, 4], "grass");
        for x in 4..=6 {
            scorch(&mut s, [x, 10, 4]);
        }
        let mut first: [Option<u32>; 3] = [None; 3];
        for tick in 1..=12_000u32 {
            s.sim_run(1);
            for (i, x) in (4..=6).enumerate() {
                if first[i].is_none() && s.world.get([x, 10, 4]) == id(&s, "grass") {
                    first[i] = Some(tick);
                }
            }
            if first.iter().all(Option::is_some) {
                break;
            }
        }
        let [a, b, c] = first.map(|t| t.unwrap_or_else(|| panic!("a scorched cell did not green in 12,000 ticks: {first:?}")));
        assert!(a <= b && b <= c, "the row did not green from the edge in: x4 {a}, x5 {b}, x6 {c}");
    }

    #[test]
    fn reactions_saturated_scorched_dirt_does_not_turn_to_mud() {
        // no grass beside it, so only the mud row could change it; under rain it is saturated
        let mut s = open("scorch_wet");
        let cell = [4, 10, 4];
        scorch(&mut s, cell);
        wet(&mut s, cell, 10);
        s.sim_env_override = Some(rain());
        s.sim_run(400);
        assert_eq!(s.world.get(cell), id(&s, "dirt"), "saturated scorched dirt turned to mud");
        assert_eq!(s.world.state(cell, Kind::Char), 255, "the cell lost its Char");
    }

    #[test]
    fn reactions_scorched_dirt_in_a_claimed_plot_keeps_its_ground() {
        let mut s = open("green_plot");
        s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
        let cell = [4, 10, 4];
        place(&mut s, [5, 10, 4], "grass");
        scorch(&mut s, cell);
        s.sim_run(4000);
        assert_eq!(s.world.get(cell), id(&s, "dirt"), "a reaction greened scorched dirt in a claimed plot");
    }

    #[test]
    fn reactions_600_ticks_same_seed_give_the_same_scorched_patch() {
        let layout = |s: &mut WorldState| {
            place(s, [0, 10, 0], "grass");
            for x in 1..=8 {
                scorch(s, [x, 10, 0]);
            }
        };
        let mut a = open("green_det_a");
        let mut b = open("green_det_b");
        layout(&mut a);
        layout(&mut b);
        a.sim_run(600);
        b.sim_run(600);
        assert!((1..=8).any(|x| a.world.get([x, 10, 0]) == id(&a, "grass")), "no scorched dirt greened in 600 ticks");
        for x in 0..=8 {
            let cell = [x, 10, 0];
            assert_eq!(a.world.get(cell), b.world.get(cell), "cell {cell:?} differs");
            for k in [Kind::Char, Kind::PlantChar] {
                assert_eq!(a.world.state(cell, k), b.world.state(cell, k), "{k:?} at {cell:?} differs");
            }
        }
    }
}
