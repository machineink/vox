//! Water's sweep on the server: the awake set of flowing cells, and the two passes a sim tick runs
//! over it (docs/design/water.md, sections 4 to 6). The rule is `vox_core::flow`, a pure function;
//! this module reads the world through it, keeps the awake set, and returns the tick's net block
//! changes for the caller to apply, as fire's and the reactions' steps do. It sends nothing.

// Nothing calls this module yet: the tick hook (water.md bead 4) wires it in. The allow goes then.
#![cfg_attr(not(test), allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet};

use vox_core::flow::{self, FULL, Fill, Pass, Weather};
use vox_core::world::{CHUNK, Cell, Chunk, ChunkKey, World};

use crate::sim::{Env, Rules, roll};

/// Most cells the awake set holds (section 6). A wake past it is not dropped for good: its chunk
/// goes on the rescan list, and `rescan` brings the chunk back when the set has room.
pub const MAX_AWAKE: usize = 32_768;

/// The six faces: what a change wakes (with the cell itself).
const FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
/// The sides and the cell below: where a source looks for water it can fill.
const SIDES: [[i32; 3]; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
const BELOW: [i32; 3] = [0, -1, 0];

/// The caps of one tick (`--water-cap`, `--water-changes`): cells a pass takes, and the net changes
/// a tick may reach (a pass ends at most five over its room; `flow::Pass::room`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub cells: usize,
    pub changes: usize,
}

/// The awake set and the rotating window over it.
#[derive(Clone, Debug, Default)]
pub struct Water {
    /// cells the next tick examines
    awake: BTreeSet<Cell>,
    /// chunks whose cells did not fit in `awake`; `rescan` puts them back when there is room
    rescan: BTreeSet<ChunkKey>,
    /// where the next pass's window starts (`flow::Outcome::next`)
    window: Option<Cell>,
}

impl Water {
    /// No cell is awake and no chunk waits for a rescan: a tick then does nothing.
    pub fn is_empty(&self) -> bool {
        self.awake.is_empty() && self.rescan.is_empty()
    }

    /// A block changed at `cell` (a player's edit, a reaction, a pass): wake it and its six faces.
    pub fn wake(&mut self, cell: Cell) {
        self.add(cell);
        for d in FACES {
            self.add(at(cell, d));
        }
    }

    /// Rebuild the awake set from the world. Open and a snapshot restore need this: neither keeps
    /// the set, so flowing water would otherwise stand still. Every flowing cell wakes, and every
    /// source with a fillable neighbour (section 6). A source on a flat sea with its chunks held
    /// wakes nothing, because nothing beside it is air or thin water.
    ///
    /// `stored` says which chunks the world keeps (a planet tile's edited chunks; every chunk of
    /// another world). Only those, and the chunks that hold flowing water, have their cells read: a
    /// planet tile's generated sea is inert until an edit wakes it (section 5), so a rebuild costs
    /// its palettes, not its cells. A generated chunk beside a stored one has the layer on that face
    /// read, because a stored air cell there can fill its source.
    pub fn rebuild(&mut self, world: &World, rules: &Rules, stored: &dyn Fn(ChunkKey) -> bool) {
        self.awake.clear();
        self.rescan.clear();
        self.window = None;
        let keys = world.keys();
        for &k in &keys {
            if stored(k) || holds(world, k, |b| is_flowing(rules, b)) {
                self.scan(world, rules, k);
            }
        }
        for &k in keys.iter().filter(|&&k| stored(k)) {
            for d in FACES {
                let n = ChunkKey(std::array::from_fn(|i| k.0[i] + d[i]));
                if !stored(n) && holds(world, n, |b| rules.water_level(b).is_some()) {
                    self.scan_face(world, rules, n, d);
                }
            }
        }
    }

    /// Queue every chunk that holds a flowing id for a rescan: rain starting, and every 120 ticks
    /// while it lasts, so settled pools take rain (section 6). A chunk with no flowing id is not read.
    pub fn queue_flowing(&mut self, world: &World, rules: &Rules) {
        for k in world.chunk_keys() {
            let flowing = world
                .chunk(k)
                .is_some_and(|c| c.palette().any(|b| is_flowing(rules, b)));
            if flowing {
                self.rescan.insert(k);
            }
        }
    }

    /// Scan the queued chunks while the set has room. A chunk the set cannot take whole goes back
    /// on the list, so a later rescan finishes it.
    pub fn rescan(&mut self, world: &World, rules: &Rules) {
        let keys = std::mem::take(&mut self.rescan);
        for k in keys {
            if self.awake.len() >= MAX_AWAKE {
                self.rescan.insert(k);
                continue;
            }
            self.scan(world, rules, k);
        }
    }

    /// One sim tick: passes `2 * tick` and `2 * tick + 1`. The second reads the first's changes and
    /// takes the cells the first woke, so a fall moves one cell a pass. Returns the tick's net block
    /// changes, sorted by cell; the caller applies them to the world. `exposed` says whether rain
    /// reaches a cell (`sim::exposed_in`); `enter` is the plot wall (`from`, `to`).
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &World,
        rules: &Rules,
        tick: u64,
        seed: u32,
        env: Env,
        exposed: &dyn Fn(Cell) -> bool,
        enter: &dyn Fn(Cell, Cell) -> bool,
        caps: Caps,
    ) -> Vec<(Cell, u16)> {
        self.run(
            world,
            rules,
            tick,
            env,
            exposed,
            enter,
            caps,
            &|number, c, salt| roll(seed, number, c, salt),
        )
    }

    /// `step` with its dice given: `dice(pass number, cell, salt)`. The tests pass dice that never
    /// dry a film or rain, to check conservation exactly.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        world: &World,
        rules: &Rules,
        tick: u64,
        env: Env,
        exposed: &dyn Fn(Cell) -> bool,
        enter: &dyn Fn(Cell, Cell) -> bool,
        caps: Caps,
        dice: &dyn Fn(u64, Cell, u8) -> u8,
    ) -> Vec<(Cell, u16)> {
        // Snow is not rain: a falling snow does not top up water (wet.rs makes the same split).
        let weather = Weather {
            temp_dc: env.temp_dc,
            humidity: env.humidity,
            rain_tenths: if env.snowing { 0 } else { env.rain_tenths },
        };
        // this tick's blocks so far, over the world (which is untouched until the end)
        let mut over: BTreeMap<Cell, u16> = BTreeMap::new();
        for k in 0..2u64 {
            let number = 2 * tick + k;
            let net = over.iter().filter(|&(c, b)| world.get(*c) != *b).count();
            let room = caps.changes.saturating_sub(net);
            let out = {
                let look = |c: Cell| fill_at(world, rules, &over, c);
                let roll_here = |c: Cell, salt: u8| dice(number, c, salt);
                let pass = Pass {
                    look: &look,
                    dice: &roll_here,
                    enter,
                    exposed,
                    weather,
                    number,
                    cells: caps.cells,
                    room,
                    from: self.window,
                };
                flow::pass(&self.awake, &pass)
            };
            for (c, f) in &out.changes {
                // a flowing level the palette lacks (an old palette) is not written: the pass then
                // moves nothing there, so no volume is made or lost
                if let Some(b) = block_of(rules, *f) {
                    over.insert(*c, b);
                }
            }
            self.window = out.next;
            for c in &out.taken {
                if !out.stay.contains(c) && !out.wake.contains(c) {
                    self.awake.remove(c);
                }
            }
            for c in out.stay.iter().chain(out.wake.iter()) {
                self.add(*c);
            }
        }
        over.into_iter()
            .filter(|&(c, b)| world.get(c) != b)
            .collect()
    }

    /// Put `c` on the awake set, or its chunk on the rescan list when the set is full.
    fn add(&mut self, c: Cell) {
        if self.awake.len() < MAX_AWAKE || self.awake.contains(&c) {
            self.awake.insert(c);
        } else {
            self.rescan.insert(ChunkKey::of(c));
        }
    }

    /// Wake the flowing cells of chunk `k`, and the sources that have a fillable neighbour.
    fn scan(&mut self, world: &World, rules: &Rules, k: ChunkKey) {
        let Some(chunk) = world.chunk(k) else { return };
        // a chunk with no liquid id has nothing to wake; the palette may list stale ids, which only
        // makes this check more careful
        if !chunk.palette().any(|b| rules.water_level(b).is_some()) {
            return;
        }
        let o = k.origin();
        self.scan_cells(world, rules, chunk, o, o.map(|v| v + CHUNK));
    }

    /// `scan` for the layer of generated chunk `n` that faces the stored chunk on side `d` of it.
    /// The layer is one cell thick: a source further in has no stored neighbour.
    fn scan_face(&mut self, world: &World, rules: &Rules, n: ChunkKey, d: [i32; 3]) {
        let Some(chunk) = world.chunk(n) else { return };
        if !chunk.palette().any(|b| rules.water_level(b).is_some()) {
            return;
        }
        let mut lo = n.origin();
        let mut hi = lo.map(|v| v + CHUNK);
        for a in 0..3 {
            // `n` lies on side `d` of the stored chunk, so the face toward it is the near one
            match d[a] {
                1 => hi[a] = lo[a] + 1,
                -1 => lo[a] = hi[a] - 1,
                _ => {}
            }
        }
        self.scan_cells(world, rules, chunk, lo, hi);
    }

    /// Wake the cells in [lo, hi) that `chunk` holds (the chunk the cells lie in) and that are
    /// flowing water, or sources with a fillable neighbour.
    fn scan_cells(&mut self, world: &World, rules: &Rules, chunk: &Chunk, lo: Cell, hi: Cell) {
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    let c = [x, y, z];
                    if !world.bounds.contains(c) {
                        continue;
                    }
                    let b = chunk.get(c);
                    if rules.water_level(b).is_none() {
                        continue;
                    }
                    if !rules.water_source(b) || fillable_beside(world, rules, c) {
                        self.add(c);
                    }
                }
            }
        }
    }
}

/// Does chunk `k` hold a block that `pred` accepts? Its palette is read, not its cells; the palette
/// may list stale ids, which only makes the answer more careful.
fn holds(world: &World, k: ChunkKey, pred: impl Fn(u16) -> bool) -> bool {
    world.chunk(k).is_some_and(|c| c.palette().any(pred))
}

/// Is `b` flowing water (a liquid with a level, not a source)?
fn is_flowing(rules: &Rules, b: u16) -> bool {
    rules.water_level(b).is_some() && !rules.water_source(b)
}

/// Whether a source at `c` has a neighbour it can fill: a side or the cell below that is air or
/// flowing water under full. Above does not count (section 6): a surface source would wake every
/// surface cell of a sea.
fn fillable_beside(world: &World, rules: &Rules, c: Cell) -> bool {
    SIDES
        .iter()
        .chain(std::iter::once(&BELOW))
        .any(|d| fillable(world_fill(world, rules, at(c, *d))))
}

fn fillable(f: Fill) -> bool {
    match f {
        Fill::Air => true,
        Fill::Water { level, source } => !source && level < FULL,
        Fill::Wall => false,
    }
}

/// What a cell holds in the world. Outside the world's bounds is a wall, so water stops at a tile's
/// edge (flow's rule 4).
fn world_fill(world: &World, rules: &Rules, c: Cell) -> Fill {
    if !world.bounds.contains(c) {
        return Fill::Wall;
    }
    fill_of(rules, world.get(c))
}

/// What a cell holds during a step: this tick's block where a pass changed it, else the world's.
fn fill_at(world: &World, rules: &Rules, over: &BTreeMap<Cell, u16>, c: Cell) -> Fill {
    if !world.bounds.contains(c) {
        return Fill::Wall;
    }
    fill_of(rules, over.get(&c).copied().unwrap_or_else(|| world.get(c)))
}

/// The flow view of a block: air, flowing water or a source, and anything else a wall.
fn fill_of(rules: &Rules, b: u16) -> Fill {
    if b == 0 {
        return Fill::Air;
    }
    match rules.water_level(b) {
        Some(level) => Fill::Water {
            level,
            source: rules.water_source(b),
        },
        None => Fill::Wall,
    }
}

/// The block a flow change writes: air, or the `water_N` that holds N eighths. A source is never
/// written by the flow (its volume is kept), so it has no block here.
fn block_of(rules: &Rules, f: Fill) -> Option<u16> {
    match f {
        Fill::Air => Some(0),
        Fill::Water {
            level,
            source: false,
        } => rules.block_for_level(level),
        Fill::Water { source: true, .. } | Fill::Wall => None,
    }
}

fn at(c: Cell, d: [i32; 3]) -> Cell {
    [c[0] + d[0], c[1] + d[1], c[2] + d[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::palette_names;
    use vox_core::world::Bounds;

    const BLOCKS: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/blocks.json"
    ));
    const SEED: u32 = 7;
    const CAPS: Caps = Caps {
        cells: 2048,
        changes: 1024,
    };

    fn names() -> Vec<String> {
        palette_names(BLOCKS).unwrap()
    }

    fn id(name: &str) -> u16 {
        (names().iter().position(|n| n == name).unwrap() + 1) as u16
    }

    fn rules() -> Rules {
        Rules::from_palette(&names(), Some(BLOCKS))
    }

    fn world(lo: Cell, hi: Cell) -> World {
        World::new(Bounds { lo, hi }, names().len() as u16)
    }

    /// Fill the box [lo, hi) with `block`.
    fn fill(w: &mut World, lo: Cell, hi: Cell, block: u16) {
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    w.set([x, y, z], block);
                }
            }
        }
    }

    /// The eighths in the box [lo, hi): a flowing block holds its level, a source eight.
    fn volume(w: &World, rules: &Rules, lo: Cell, hi: Cell) -> u32 {
        let mut v = 0;
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    v += rules.water_level(w.get([x, y, z])).map_or(0, u32::from);
                }
            }
        }
        v
    }

    /// One tick in dry air with no rain, applied to the world. Returns the number of blocks changed.
    fn tick(w: &mut World, s: &mut Water, rules: &Rules, t: u64) -> usize {
        let changes = s.step(
            w,
            rules,
            t,
            SEED,
            Env::dry(),
            &|_| false,
            &|_, _| true,
            CAPS,
        );
        apply(w, &changes);
        changes.len()
    }

    fn apply(w: &mut World, changes: &[(Cell, u16)]) {
        for (c, b) in changes {
            w.set(*c, *b);
        }
    }

    #[test]
    fn a_flat_sea_wakes_no_source() {
        let rules = rules();
        let mut w = world([0, 0, 0], [64, 8, 64]);
        fill(&mut w, [0, 0, 0], [64, 1, 64], id("stone"));
        fill(&mut w, [0, 1, 0], [64, 2, 64], id("water"));
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        assert!(
            s.is_empty(),
            "every source has water or the bounds beside it, and air only above"
        );
    }

    #[test]
    fn rebuild_wakes_a_source_with_air_beside_it_and_every_flowing_cell() {
        let rules = rules();
        let mut w = world([0, 0, 0], [64, 8, 64]);
        fill(&mut w, [0, 0, 0], [64, 1, 64], id("stone"));
        w.set([10, 1, 10], id("water"));
        w.set([30, 1, 30], id("water_8"));
        // a source inside a 3 by 3 block of sources on a stone floor: nothing beside it can be filled
        fill(&mut w, [49, 1, 49], [52, 2, 52], id("water"));
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        assert!(
            s.awake.contains(&[10, 1, 10]),
            "a source with air beside it"
        );
        assert!(s.awake.contains(&[30, 1, 30]), "a flowing cell");
        assert!(
            !s.awake.contains(&[50, 1, 50]),
            "a source with only sources and stone beside it"
        );
    }

    #[test]
    fn a_fall_moves_one_cell_a_tick_down_a_shaft_and_lands() {
        let rules = rules();
        let stone = id("stone");
        let mut w = world([0, 0, 0], [8, 8, 8]);
        fill(&mut w, [0, 0, 0], [8, 1, 8], stone);
        // a one-cell shaft with stone on every side
        for y in 1..8 {
            for (x, z) in [(3, 4), (5, 4), (4, 3), (4, 5)] {
                w.set([x, y, z], stone);
            }
        }
        w.set([4, 5, 4], id("water_8"));
        let mut s = Water::default();
        s.wake([4, 5, 4]);
        tick(&mut w, &mut s, &rules, 0);
        assert_eq!(
            w.get([4, 3, 4]),
            id("water_8"),
            "two cells down in one tick: one a pass"
        );
        assert_eq!(w.get([4, 5, 4]), 0);
        tick(&mut w, &mut s, &rules, 1);
        assert_eq!(
            w.get([4, 1, 4]),
            id("water_8"),
            "on the floor after two more cells"
        );
        for _ in 0..4 {
            tick(&mut w, &mut s, &rules, 2);
        }
        assert_eq!(
            volume(&w, &rules, [0, 0, 0], [8, 8, 8]),
            8,
            "a fall keeps its eighths"
        );
        assert!(
            s.is_empty(),
            "a settled parcel on a floor drops out of the awake set"
        );
    }

    /// 128 eighths over the 64 cells of an 8 by 8 floor: a settled basin holds two in every cell.
    fn basin() -> (World, Rules) {
        let rules = rules();
        let mut w = world([0, 0, 0], [8, 8, 8]);
        fill(&mut w, [0, 0, 0], [8, 1, 8], id("stone"));
        fill(&mut w, [2, 1, 2], [6, 2, 6], id("water_8"));
        (w, rules)
    }

    #[test]
    fn a_basin_keeps_its_volume_and_comes_to_rest() {
        let (mut w, rules) = basin();
        let before = volume(&w, &rules, [0, 0, 0], [8, 8, 8]);
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        // no film dries and no rain falls: flow must then conserve every eighth. A thin film with
        // no roll that dries it stays awake (flow.rs), so the awake set need not empty here; the
        // changes must stop.
        let no_dry = |_: u64, _: Cell, _: u8| -> u8 { 255 };
        let mut quiet = 0;
        for t in 0..60 {
            let changes = s.run(
                &w,
                &rules,
                t,
                Env::dry(),
                &|_| false,
                &|_, _| true,
                CAPS,
                &no_dry,
            );
            quiet = if changes.is_empty() { quiet + 1 } else { 0 };
            apply(&mut w, &changes);
        }
        assert!(quiet >= 10, "the basin is still changing after 60 ticks");
        assert_eq!(
            volume(&w, &rules, [0, 0, 0], [8, 8, 8]),
            before,
            "no eighth is made or lost"
        );
        for x in 0..8 {
            for z in 0..8 {
                let here = rules.water_level(w.get([x, 1, z])).unwrap_or(0);
                if x < 7 {
                    let east = rules.water_level(w.get([x + 1, 1, z])).unwrap_or(0);
                    assert!(
                        here.abs_diff(east) <= 1,
                        "neighbours differ by one eighth at most"
                    );
                }
                if z < 7 {
                    let north = rules.water_level(w.get([x, 1, z + 1])).unwrap_or(0);
                    assert!(
                        here.abs_diff(north) <= 1,
                        "neighbours differ by one eighth at most"
                    );
                }
            }
        }
    }

    #[test]
    fn a_basin_with_its_rolls_empties_the_awake_set() {
        let (mut w, rules) = basin();
        let before = volume(&w, &rules, [0, 0, 0], [8, 8, 8]);
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        // the real rolls dry the thin films that wait (about 3 to 8 ticks each), so the set drains
        let mut t = 0;
        while !s.is_empty() && t < 400 {
            tick(&mut w, &mut s, &rules, t);
            t += 1;
        }
        assert!(s.is_empty(), "a settled basin drops out of the awake set");
        assert!(
            volume(&w, &rules, [0, 0, 0], [8, 8, 8]) <= before,
            "only dried films lose eighths"
        );
    }

    #[test]
    fn water_stops_at_the_bounds() {
        let rules = rules();
        let mut w = world([0, 0, 0], [8, 8, 8]);
        fill(&mut w, [0, 0, 0], [8, 1, 8], id("stone"));
        w.set([0, 1, 4], id("water_8"));
        let mut s = Water::default();
        s.wake([0, 1, 4]);
        for t in 0..20 {
            tick(&mut w, &mut s, &rules, t);
        }
        assert_eq!(w.get([-1, 1, 4]), 0, "nothing is written outside the world");
        // thin films may dry in this warm air, so only "no more than it had" is checked
        assert!(
            volume(&w, &rules, [0, 0, 0], [8, 8, 8]) <= 8,
            "water is not made at the edge"
        );
    }

    #[test]
    fn a_step_is_the_same_from_the_same_input() {
        let rules = rules();
        let mut w = world([0, 0, 0], [16, 8, 16]);
        fill(&mut w, [0, 0, 0], [16, 1, 16], id("stone"));
        fill(&mut w, [4, 1, 4], [7, 2, 7], id("water_8"));
        let mut a = Water::default();
        a.rebuild(&w, &rules, &|_| true);
        let mut b = a.clone();
        for t in 0..10 {
            let ca = a.step(
                &w,
                &rules,
                t,
                SEED,
                Env::dry(),
                &|_| false,
                &|_, _| true,
                CAPS,
            );
            let cb = b.step(
                &w,
                &rules,
                t,
                SEED,
                Env::dry(),
                &|_| false,
                &|_, _| true,
                CAPS,
            );
            assert_eq!(ca, cb);
            for (c, blk) in &ca {
                w.set(*c, *blk);
            }
        }
    }

    #[test]
    fn a_cell_cap_leaves_a_window_for_the_next_pass() {
        let rules = rules();
        let mut w = world([0, 0, 0], [32, 8, 32]);
        fill(&mut w, [0, 0, 0], [32, 1, 32], id("stone"));
        fill(&mut w, [0, 1, 0], [8, 2, 8], id("water_3"));
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        assert!(s.awake.len() > 16);
        let caps = Caps {
            cells: 16,
            changes: 1024,
        };
        s.step(
            &w,
            &rules,
            0,
            SEED,
            Env::dry(),
            &|_| false,
            &|_, _| true,
            caps,
        );
        assert!(
            s.window.is_some(),
            "a pass that stops at its cap leaves the rest for later"
        );
    }

    #[test]
    fn a_change_cap_stops_the_tick_near_its_room() {
        let rules = rules();
        let mut w = world([0, 0, 0], [24, 8, 24]);
        fill(&mut w, [0, 0, 0], [24, 1, 24], id("stone"));
        // a column of 400 flowing cells over the floor: every one of them falls at once
        fill(&mut w, [0, 5, 0], [20, 6, 20], id("water_8"));
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| true);
        let caps = Caps {
            cells: 2048,
            changes: 64,
        };
        let changes = s.step(
            &w,
            &rules,
            0,
            SEED,
            Env::dry(),
            &|_| false,
            &|_, _| true,
            caps,
        );
        assert!(!changes.is_empty());
        assert!(
            changes.len() <= 64 + 5,
            "a pass overshoots its room by at most five: {}",
            changes.len()
        );
    }

    #[test]
    fn queue_flowing_queues_only_the_chunks_with_a_flowing_id() {
        let rules = rules();
        let mut w = world([0, 0, 0], [64, 8, 64]);
        fill(&mut w, [0, 0, 0], [64, 1, 64], id("stone"));
        w.set([10, 1, 10], id("water_2"));
        let mut s = Water::default();
        s.queue_flowing(&w, &rules);
        assert!(
            s.rescan.contains(&ChunkKey([0, 0, 0])),
            "the chunk with water_2"
        );
        assert!(
            !s.rescan.contains(&ChunkKey([1, 0, 0])),
            "a stone chunk is not read"
        );
    }

    #[test]
    fn a_wake_past_the_cap_is_rescanned_when_there_is_room() {
        let rules = rules();
        let mut w = world([0, 0, 0], [64, 8, 64]);
        fill(&mut w, [0, 0, 0], [64, 1, 64], id("stone"));
        w.set([10, 1, 10], id("water_3"));
        let mut s = Water::default();
        // the set is full with cells far from the water
        for i in 0..MAX_AWAKE as i32 {
            s.awake.insert([1000 + i % 256, 0, 1000 + i / 256]);
        }
        s.wake([10, 1, 10]);
        assert!(!s.awake.contains(&[10, 1, 10]), "a full set takes no more");
        assert!(
            s.rescan.contains(&ChunkKey::of([10, 1, 10])),
            "its chunk waits on the rescan list"
        );
        s.awake.clear();
        s.rescan(&w, &rules);
        assert!(
            s.awake.contains(&[10, 1, 10]),
            "the rescan finds the flowing cell once there is room"
        );
        assert!(s.rescan.is_empty());
    }

    /// A planet tile's sea: a large body of plain sources, a shore with air beside its edge (x 64 and
    /// on), and no flowing cell. Nothing in it is stored, so none of it wakes at open; a stored
    /// chunk wakes its sources that have air beside them.
    fn generated_sea() -> World {
        let mut w = world([0, 0, 0], [128, 8, 128]);
        fill(&mut w, [0, 0, 0], [128, 1, 128], id("stone"));
        fill(&mut w, [0, 1, 0], [64, 4, 128], id("water"));
        w
    }

    #[test]
    fn a_generated_sea_wakes_nothing_when_nothing_is_stored() {
        let rules = rules();
        let w = generated_sea();
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| false);
        assert!(s.is_empty(), "generated sources are inert until an edit wakes them");
    }

    #[test]
    fn a_stored_sea_wakes_its_source_with_air_beside_it() {
        let rules = rules();
        let w = generated_sea();
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|k| k == ChunkKey([1, 0, 0]));
        assert!(s.awake.contains(&[63, 1, 0]), "a stored source with air at x 64");
        assert!(!s.awake.contains(&[10, 1, 10]), "a source inside the sea wakes nothing");
    }

    #[test]
    fn a_stored_air_cell_wakes_the_generated_source_beside_it() {
        let rules = rules();
        let w = generated_sea();
        let mut s = Water::default();
        // the air chunk at x 64 is stored; the sea beside it is generated
        s.rebuild(&w, &rules, &|k| k == ChunkKey([2, 0, 0]));
        assert!(s.awake.contains(&[63, 1, 0]), "the layer on the stored face is read");
    }

    #[test]
    fn a_generated_flowing_cell_still_wakes() {
        let rules = rules();
        let mut w = generated_sea();
        w.set([10, 1, 10], id("water_3"));
        let mut s = Water::default();
        s.rebuild(&w, &rules, &|_| false);
        assert!(s.awake.contains(&[10, 1, 10]), "a flowing cell wakes wherever it is");
        assert!(!s.awake.contains(&[20, 1, 20]), "a source far from it does not");
    }
}
