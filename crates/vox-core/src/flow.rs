//! Water's flow rules: one pass over the awake cells, as integers, with no engine in it.
//!
//! The server, the tests and anything else run this same function (docs/design/water.md,
//! sections 3 and 4). A cell holds 0 to 8 eighths of a block; a source holds 8 and never loses
//! any. The pass works bottom up, in place, on an overlay of the cells it changed: the world is
//! only read through `look`, and the caller writes the net changes back. Nothing reads a clock,
//! and every collection is ordered, so the same input gives the same changes.

use crate::world::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// Eighths in a full cell. A source is always this full.
pub const FULL: u8 = 8;
/// Rain (tenths of mm/h) at or above this fills dips and tops up flowing water: 2.0 mm/h, the
/// same line as the puddles (`weather.rs`, `FILL_RAIN`).
pub const PUDDLE_TENTHS: u16 = 20;
/// Air at least this warm (tenths of a degree C, 15 C) and at most this humid dries a film
/// faster (the same test as `wet.rs`).
const WARM_DC: i16 = 150;
const WARM_HUMIDITY: u8 = 60;
/// The dice salts of this module's rolls (`sim::roll`). `wet.rs` uses 50 and 51; the reaction
/// rows use 100 and up; fire uses 3 and up.
pub const SALT_DRY: u8 = 60;
pub const SALT_RAIN: u8 = 61;
/// Chances out of 256: a film dries with `roll < 32` a pass, `roll < 96` when the air is warm;
/// rain adds an eighth with `roll < 24`.
const DRY_CHANCE: u8 = 32;
const DRY_WARM_CHANCE: u8 = 96;
const RAIN_CHANCE: u8 = 24;

/// What a cell holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Stone, glass, a stair, or the world's edge: anything that is not air or water. Water
    /// never enters a wall.
    Wall,
    Air,
    /// `level` eighths of flowing water (1 to 8), or a source (level 8, never changes).
    Water {
        level: u8,
        source: bool,
    },
}

impl Fill {
    /// Eighths held: 0 for air and walls, 8 for a source.
    fn volume(self) -> u8 {
        match self {
            Fill::Wall | Fill::Air => 0,
            Fill::Water { source: true, .. } => FULL,
            Fill::Water { level, .. } => level.min(FULL),
        }
    }

    fn is_wall(self) -> bool {
        matches!(self, Fill::Wall)
    }
}

/// The weather a pass reads: the three integers of the tick's `Env` (`sim.rs`), so the rule
/// takes no float.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weather {
    /// Tenths of a degree C.
    pub temp_dc: i16,
    /// Percent, 0 to 100.
    pub humidity: u8,
    /// Rain in tenths of mm/h.
    pub rain_tenths: u16,
}

/// One pass and everything it reads. The closures are the world's view: the caller builds them
/// from the chunks, the tick's rolls and the plots.
pub struct Pass<'a> {
    /// What a cell holds before this pass.
    pub look: &'a dyn Fn(Cell) -> Fill,
    /// A roll from 0 to 255 for a cell and a salt. The caller must make it differ between the
    /// passes of one tick (for example by folding `number` in with the cell and salt): two passes
    /// that see the same dice would give a rain gain twice in a tick.
    pub dice: &'a dyn Fn(Cell, u8) -> u8,
    /// Whether water may move from the first cell into the second (the plot wall).
    pub enter: &'a dyn Fn(Cell, Cell) -> bool,
    /// Whether rain reaches a cell (open to the sky).
    pub exposed: &'a dyn Fn(Cell) -> bool,
    pub weather: Weather,
    /// The pass's number, `2 * tick + k`. It turns the order in which a cell tries its
    /// sideways neighbours, so no direction always wins.
    pub number: u64,
    /// Most cells one pass takes.
    pub cells: usize,
    /// Changed cells the pass may reach before it stops taking cells. One cell can add up to
    /// six, so a pass ends at most five over this.
    pub room: usize,
    /// Where the window starts: the first cell the last pass did not take (`Outcome::next`).
    pub from: Option<Cell>,
}

/// What a pass did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Net changes, sorted by cell. A cell that changed and changed back is not here.
    pub changes: Vec<(Cell, Fill)>,
    /// Cells awake for the next pass: each change and its six neighbours.
    pub wake: BTreeSet<Cell>,
    /// Taken cells that must stay awake: waiting for a roll, for rain that is falling, or a cell
    /// that gave water this pass (its gradient may not be closed yet).
    pub stay: BTreeSet<Cell>,
    /// The cells this pass took, in the order it worked. The caller drops them from the awake
    /// set unless `wake` or `stay` keeps them. Cells not taken stay awake.
    pub taken: Vec<Cell>,
    /// The first cell not taken: the next pass's `from`. `None` when every awake cell was taken.
    pub next: Option<Cell>,
}

/// The order a pass works in: bottom up (y), then z, then x.
fn order(c: Cell) -> (i32, i32, i32) {
    (c[1], c[2], c[0])
}

/// The four sideways directions (x, z).
const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
/// The six faces.
const FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Cells come from the world's own range, far from i32's ends, so the sum cannot wrap (release
/// builds wrap on wasm32).
fn add(c: Cell, d: [i32; 3]) -> Cell {
    [c[0] + d[0], c[1] + d[1], c[2] + d[2]]
}

/// Flowing water of `v` eighths (air when empty).
fn flowing(v: u8) -> Fill {
    if v == 0 {
        Fill::Air
    } else {
        Fill::Water {
            level: v.min(FULL),
            source: false,
        }
    }
}

/// The pass's view: the world as `look` gives it, with this pass's own writes on top.
struct Field<'p, 'a> {
    p: &'p Pass<'a>,
    over: BTreeMap<Cell, Fill>,
    stay: BTreeSet<Cell>,
}

impl Field<'_, '_> {
    fn at(&self, c: Cell) -> Fill {
        match self.over.get(&c) {
            Some(f) => *f,
            None => (self.p.look)(c),
        }
    }

    /// `c` now holds `v` eighths of flowing water (air when 0). Never called on a source or a wall.
    fn put(&mut self, c: Cell, v: u8) {
        self.over.insert(c, flowing(v));
    }

    /// One cell's turn: rain or drying, then down, then sideways.
    fn cell(&mut self, c: Cell) {
        let p = self.p;
        // Any write to `c` before its turn came from a neighbour earlier in this pass: it has
        // received water this pass.
        let received = self.over.contains_key(&c);
        let here = self.at(c);
        let Fill::Water { source, .. } = here else {
            // Air and walls hold nothing to move.
            return;
        };
        // A source is always full and gives without losing any; `v` is what it can give.
        let mut v = here.volume();

        // 1. Rain and evaporation. A source is full, so neither applies to it.
        if (p.exposed)(c) && p.weather.rain_tenths >= PUDDLE_TENTHS {
            // Rain tops up flowing water below full; it never starts water (air is not here).
            if v < FULL {
                self.stay.insert(c);
                if (p.dice)(c, SALT_RAIN) < RAIN_CHANCE {
                    v += 1;
                }
            }
        } else if v == 1 && FACES.iter().all(|d| self.at(add(c, *d)).volume() <= 1) {
            // A film that no neighbour holds more than one eighth of dries. It waits (stays awake)
            // until a roll says it has. Rain falling on it stops this, which is the branch above.
            let warm = p.weather.temp_dc >= WARM_DC && p.weather.humidity <= WARM_HUMIDITY;
            let chance = if warm { DRY_WARM_CHANCE } else { DRY_CHANCE };
            if (p.dice)(c, SALT_DRY) < chance {
                v = 0;
            } else {
                self.stay.insert(c);
            }
        }

        // 2. Down: one cell a pass. What lands below waits for the next pass, because the cell
        //    below has already had its turn in this one. That is what makes a fall visible.
        // A cell that gave water stays awake for the next pass even when its own volume ends
        // where it began: a neighbour may hand the water back in this pass, which leaves no
        // change to wake the donor, and the gradient would then never be closed.
        let mut gave = false;
        let below = add(c, [0, -1, 0]);
        if v > 0 && (p.enter)(c, below) {
            let down = self.at(below);
            let room = match down {
                Fill::Wall => 0,
                Fill::Air => FULL,
                Fill::Water { .. } => FULL - down.volume(),
            };
            let m = v.min(room);
            if m > 0 {
                self.put(below, down.volume() + m);
                gave = true;
                if !source {
                    v -= m;
                }
            }
        }

        // 3. Sideways, but only from a cell that rests on a wall or on a full cell. A cell with
        //    air under it has already fallen (or may not fall: it waits, and does not spread).
        let under = self.at(below);
        let supported = under.is_wall() || under.volume() == FULL;
        // A cell that received water this pass does not pass it on until the next pass. Without
        // this, a front would run several cells in one pass towards the cells the window has yet
        // to reach (+x, +z), not the one cell a pass that section 4 describes.
        if v > 0 && supported && !received {
            let turn = (p.number % 4) as usize;
            for k in 0..SIDES.len() {
                let s = SIDES[(turn + k) % SIDES.len()];
                let n = add(c, [s[0], 0, s[1]]);
                let there = self.at(n);
                if there.is_wall() || !(p.enter)(c, n) {
                    continue;
                }
                let nv = there.volume();
                // Only a cell with less than we hold, and only half the difference: a settled
                // surface slopes by at most one eighth from cell to cell.
                if nv >= v {
                    continue;
                }
                let m = (v - nv) / 2;
                if m == 0 {
                    continue;
                }
                self.put(n, nv + m);
                gave = true;
                if !source {
                    v -= m;
                }
            }
        }

        // 4. The cell's own volume. A source keeps its eight.
        if !source && v != here.volume() {
            self.put(c, v);
        }
        if gave {
            self.stay.insert(c);
        }
    }
}

/// One pass over the awake cells. The window starts at `p.from` and wraps; it takes cells in
/// bottom-up order until it has taken `p.cells` or the tick's room is used. `awake` is not
/// changed: the caller applies the outcome.
pub fn pass(awake: &BTreeSet<Cell>, p: &Pass<'_>) -> Outcome {
    let mut sorted: Vec<Cell> = awake.iter().copied().collect();
    sorted.sort_by_key(|c| order(*c));
    let n = sorted.len();
    let mut out = Outcome::default();
    if n == 0 {
        return out;
    }
    let start = p
        .from
        .map_or(0, |f| sorted.partition_point(|x| order(*x) < order(f)) % n);
    let mut field = Field {
        p,
        over: BTreeMap::new(),
        stay: BTreeSet::new(),
    };
    for i in 0..n {
        let c = sorted[(start + i) % n];
        if out.taken.len() >= p.cells || field.over.len() >= p.room {
            out.next = Some(c);
            break;
        }
        field.cell(c);
        out.taken.push(c);
    }
    for (&c, &f) in &field.over {
        if f != (p.look)(c) {
            out.changes.push((c, f));
            out.wake.insert(c);
            out.wake.extend(FACES.iter().map(|d| add(c, *d)));
        }
    }
    out.stay = field.stay;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: Fill = Fill::Water {
        level: 8,
        source: true,
    };

    fn flow(level: u8) -> Fill {
        Fill::Water {
            level,
            source: false,
        }
    }

    /// A test world: the cells in `map` (air elsewhere), and walls outside `bounds`.
    #[derive(Clone, Default)]
    struct Scene {
        map: BTreeMap<Cell, Fill>,
        bounds: Option<(Cell, Cell)>,
    }

    impl Scene {
        fn look(&self, c: Cell) -> Fill {
            let outside = self
                .bounds
                .is_some_and(|(lo, hi)| (0..3).any(|i| c[i] < lo[i] || c[i] > hi[i]));
            if outside {
                return Fill::Wall;
            }
            self.map.get(&c).copied().unwrap_or(Fill::Air)
        }

        /// Every cell of the box `lo..=hi` becomes `f`.
        fn paint(&mut self, lo: Cell, hi: Cell, f: Fill) {
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        self.map.insert([x, y, z], f);
                    }
                }
            }
        }

        fn volume(&self) -> u32 {
            self.map.values().map(|f| u32::from(f.volume())).sum()
        }

        fn level(&self, c: Cell) -> u8 {
            self.look(c).volume()
        }
    }

    /// A closed basin: a floor at y = 0 and walls round the square `lo..=hi` in x and z, up to y = 6.
    fn basin(lo: i32, hi: i32) -> Scene {
        let mut s = Scene::default();
        s.paint([lo - 1, 0, lo - 1], [hi + 1, 0, hi + 1], Fill::Wall);
        s.paint([lo - 1, 1, lo - 1], [hi + 1, 6, lo - 1], Fill::Wall);
        s.paint([lo - 1, 1, hi + 1], [hi + 1, 6, hi + 1], Fill::Wall);
        s.paint([lo - 1, 1, lo - 1], [lo - 1, 6, hi + 1], Fill::Wall);
        s.paint([hi + 1, 1, lo - 1], [hi + 1, 6, hi + 1], Fill::Wall);
        s
    }

    fn water_cells(s: &Scene) -> BTreeSet<Cell> {
        s.map
            .iter()
            .filter(|(_, f)| f.volume() > 0)
            .map(|(c, _)| *c)
            .collect()
    }

    /// Every pair of water cells side by side differs by at most one eighth.
    fn settled(s: &Scene) -> bool {
        s.map.iter().all(|(c, f)| {
            f.volume() == 0
                || SIDES.iter().all(|d| {
                    let n = add(*c, [d[0], 0, d[1]]);
                    let nv = s.look(n).volume();
                    nv == 0 || f.volume().abs_diff(nv) <= 1
                })
        })
    }

    /// Settled, and the only awake cells left are films waiting for a dry roll. With `no_dice`
    /// a film waits for ever, as the rules say, so the awake set need not be empty.
    fn at_rest(r: &Run) -> bool {
        settled(&r.scene)
            && r.awake.iter().all(|c| {
                r.scene.level(*c) == 1 && FACES.iter().all(|d| r.scene.level(add(*c, *d)) <= 1)
            })
    }

    /// A hash of the water in a scene, in cell order, for the golden test.
    fn digest(s: &Scene) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |x: u64| {
            h ^= x;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        for (c, f) in &s.map {
            if *f == Fill::Air {
                continue;
            }
            for v in c {
                eat(*v as i64 as u64);
            }
            eat(match f {
                Fill::Wall => 1,
                Fill::Air => 0,
                Fill::Water { level, source } => 2 + u64::from(*level) * 2 + u64::from(*source),
            });
        }
        h
    }

    fn no_dice(_: Cell, _: u8) -> u8 {
        255
    }

    fn all_enter(_: Cell, _: Cell) -> bool {
        true
    }

    fn dry_air(_: Cell) -> bool {
        false
    }

    /// Runs passes over a scene with the given knobs and carries the awake set between them,
    /// as the server does.
    struct Run {
        scene: Scene,
        awake: BTreeSet<Cell>,
        number: u64,
        dice: fn(Cell, u8) -> u8,
        weather: Weather,
        exposed: fn(Cell) -> bool,
        enter: fn(Cell, Cell) -> bool,
        cells: usize,
        room: usize,
        from: Option<Cell>,
    }

    impl Run {
        fn new(scene: Scene, awake: impl IntoIterator<Item = Cell>) -> Run {
            Run {
                scene,
                awake: awake.into_iter().collect(),
                number: 0,
                dice: no_dice,
                weather: Weather::default(),
                exposed: dry_air,
                enter: all_enter,
                cells: usize::MAX,
                room: usize::MAX,
                from: None,
            }
        }

        fn pass(&mut self) -> Outcome {
            let look = |c: Cell| self.scene.look(c);
            let p = Pass {
                look: &look,
                dice: &self.dice,
                enter: &self.enter,
                exposed: &self.exposed,
                weather: self.weather,
                number: self.number,
                cells: self.cells,
                room: self.room,
                from: self.from,
            };
            let out = pass(&self.awake, &p);
            for (c, f) in &out.changes {
                self.scene.map.insert(*c, *f);
            }
            for c in &out.taken {
                self.awake.remove(c);
            }
            self.awake.extend(out.wake.iter().copied());
            self.awake.extend(out.stay.iter().copied());
            self.number += 1;
            self.from = out.next;
            out
        }
    }

    #[test]
    fn flow_conserves_volume_in_a_closed_basin() {
        let mut s = basin(0, 4);
        s.paint([0, 1, 0], [4, 1, 4], flow(2));
        s.map.insert([2, 2, 2], flow(8));
        let before = s.volume();
        assert_eq!(before, 58);
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        for _ in 0..2000 {
            if at_rest(&r) {
                break;
            }
            r.pass();
            assert_eq!(r.scene.volume(), before);
        }
        // Running to the end also checks that the basin settles with its volume kept.
        assert!(at_rest(&r), "the basin never settled");
    }

    #[test]
    fn flow_settles_a_basin_to_one_eighth_steps_and_empties_the_awake_set() {
        // Two full cells in one corner: an uneven start, so the rules have work to do. A uniform
        // basin is settled already and would prove nothing.
        let mut s = basin(0, 4);
        s.map.insert([0, 1, 0], flow(8));
        s.map.insert([0, 2, 0], flow(8));
        let before = s.volume();
        assert_eq!(before, 16);
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        for _ in 0..2000 {
            if at_rest(&r) {
                break;
            }
            r.pass();
        }
        assert!(
            settled(&r.scene),
            "neighbours differ by more than one eighth"
        );
        assert!(
            at_rest(&r),
            "a settled basin still has {} awake cells",
            r.awake.len()
        );
        assert_eq!(r.scene.volume(), before);
        assert!(r.scene.level([2, 1, 0]) > 0, "the water did not spread");
    }

    #[test]
    fn flow_falls_one_cell_a_pass_down_a_shaft() {
        let mut s = Scene::default();
        s.map.insert([0, 0, 0], Fill::Wall);
        s.map.insert([0, 10, 0], flow(8));
        let mut r = Run::new(s, [[0, 10, 0]]);
        for k in 1..=9 {
            r.pass();
            let y = 10 - k;
            assert_eq!(r.scene.look([0, y, 0]), flow(8), "after pass {k}");
            assert_eq!(
                r.scene.look([0, y + 1, 0]),
                Fill::Air,
                "above it after pass {k}"
            );
        }
        // On the floor after nine passes: it spreads only from the pass after it lands.
        assert_eq!(r.scene.look([0, 1, 0]), flow(8));
        assert_eq!(r.scene.look([1, 1, 0]), Fill::Air);
    }

    #[test]
    fn flow_source_reaches_seven_cells_on_a_flat_floor() {
        let mut s = Scene::default();
        s.paint([-12, 0, -12], [12, 0, 12], Fill::Wall);
        s.map.insert([0, 1, 0], SOURCE);
        let mut r = Run::new(s, [[0, 1, 0]]);
        for _ in 0..200 {
            r.pass();
        }
        assert_eq!(r.scene.look([0, 1, 0]), SOURCE, "a source never changes");
        for d in 1..=7 {
            assert_eq!(
                r.scene.level([d, 1, 0]),
                (8 - d) as u8,
                "level {d} cells out from the source"
            );
        }
        assert_eq!(r.scene.level([8, 1, 0]), 0, "water past seven cells");
        let far = water_cells(&r.scene)
            .into_iter()
            .filter(|c| c[1] == 1)
            .map(|c| c[0].abs() + c[2].abs())
            .max()
            .unwrap_or(0);
        assert_eq!(
            far, 7,
            "the reach is seven cells, by a walk along the floor"
        );
        assert!(r.awake.is_empty(), "a settled flood still has awake cells");
    }

    #[test]
    fn flow_a_front_moves_one_cell_a_pass_on_a_flat_floor() {
        // Water a cell takes in a pass is not passed on until the next, so the reach (in steps
        // along x and z) after pass k is at most k.
        let mut s = Scene::default();
        s.paint([-12, 0, -12], [12, 0, 12], Fill::Wall);
        s.map.insert([0, 1, 0], SOURCE);
        let mut r = Run::new(s, [[0, 1, 0]]);
        for k in 1..=12 {
            r.pass();
            let reach = water_cells(&r.scene)
                .iter()
                .map(|c| c[0].abs() + c[2].abs())
                .max()
                .unwrap_or(0);
            assert!(reach <= k, "after pass {k} water is {reach} steps out");
        }
        assert!(
            water_cells(&r.scene)
                .iter()
                .any(|c| c[0].abs() + c[2].abs() >= 3),
            "the front did not reach three steps in twelve passes"
        );
    }

    #[test]
    fn flow_does_not_rise_into_a_column_joined_by_a_low_channel() {
        // A pool at x = 0 (y 1 to 5), dammed on its east side above the floor, a channel at
        // y = 1 to x = 4, and a far column at x = 4 that is air above the channel.
        let mut s = Scene::default();
        s.paint([-1, 0, -1], [5, 0, 1], Fill::Wall);
        s.paint([-1, 1, -1], [-1, 6, 1], Fill::Wall);
        s.paint([5, 1, -1], [5, 6, 1], Fill::Wall);
        s.paint([-1, 1, -1], [5, 6, -1], Fill::Wall);
        s.paint([-1, 1, 1], [5, 6, 1], Fill::Wall);
        s.paint([1, 2, 0], [1, 6, 0], Fill::Wall);
        s.paint([0, 1, 0], [0, 5, 0], flow(8));
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        for _ in 0..400 {
            r.pass();
        }
        assert_eq!(
            r.scene.look([4, 2, 0]),
            Fill::Air,
            "the far column's cell above the channel"
        );
        assert!(
            r.scene.level([4, 1, 0]) > 0,
            "water should run along the channel to the far column"
        );
        assert!(
            water_cells(&r.scene).iter().all(|c| c[1] <= 1 || c[0] == 0),
            "water rose above the channel"
        );
    }

    #[test]
    fn flow_stays_in_the_bounds_and_out_of_stone() {
        let mut s = Scene {
            bounds: Some(([0, 0, -1], [4, 5, 1])),
            ..Scene::default()
        };
        s.paint([0, 0, -1], [4, 0, 1], Fill::Wall);
        s.map.insert([2, 1, 0], Fill::Wall);
        s.map.insert([0, 1, 0], flow(8));
        let mut r = Run::new(s, [[0, 1, 0]]);
        for _ in 0..300 {
            r.pass();
        }
        assert_eq!(r.scene.level([2, 1, 0]), 0, "water in a stone block");
        assert_eq!(r.scene.look([2, 1, 0]), Fill::Wall);
        assert!(
            water_cells(&r.scene)
                .iter()
                .all(|c| (0..=4).contains(&c[0])),
            "water past the world's edge"
        );
        assert_eq!(r.scene.volume(), 8, "a closed box keeps its water");
    }

    #[test]
    fn flow_does_not_enter_a_plot_from_outside_and_leaves_it_freely() {
        // The plot is x >= 5. Water may leave it but not come in.
        fn plot_wall(from: Cell, to: Cell) -> bool {
            !(to[0] >= 5 && from[0] < 5)
        }
        let mut s = Scene::default();
        s.paint([0, 0, -2], [10, 0, 2], Fill::Wall);
        s.map.insert([4, 1, 0], SOURCE);
        let mut r = Run::new(s, [[4, 1, 0]]);
        r.enter = plot_wall;
        for _ in 0..200 {
            r.pass();
        }
        assert!(
            water_cells(&r.scene).iter().all(|c| c[0] < 5),
            "water came into the plot"
        );

        let mut s = Scene::default();
        s.paint([0, 0, -2], [10, 0, 2], Fill::Wall);
        s.map.insert([6, 1, 0], flow(8));
        let mut r = Run::new(s, [[6, 1, 0]]);
        r.enter = plot_wall;
        for _ in 0..40 {
            r.pass();
        }
        assert!(r.scene.level([4, 1, 0]) > 0, "water did not leave the plot");
    }

    #[test]
    fn flow_is_deterministic_and_does_not_depend_on_the_awake_order() {
        let mut s = basin(0, 4);
        s.paint([0, 1, 0], [2, 1, 2], flow(3));
        s.map.insert([3, 4, 3], flow(8));
        let mut a = Run::new(s.clone(), water_cells(&s));
        // `pass` takes the awake set as a sorted set, so the order it was built in cannot reach
        // it. The two runs must still agree pass by pass.
        let mut b = Run::new(s.clone(), water_cells(&s));
        for _ in 0..50 {
            let oa = a.pass();
            let ob = b.pass();
            assert_eq!(oa, ob);
        }
        assert_eq!(a.scene.map, b.scene.map);
    }

    #[test]
    fn flow_golden_over_two_hundred_passes() {
        let mut s = basin(0, 6);
        s.paint([0, 1, 0], [6, 1, 6], flow(1));
        s.paint([3, 1, 3], [3, 1, 3], SOURCE);
        s.map.insert([1, 4, 1], flow(8));
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        r.weather = Weather {
            temp_dc: 100,
            humidity: 80,
            rain_tenths: 0,
        };
        r.dice = |c, salt| ((c[0] * 7 + c[2] * 13) as u8).wrapping_add(salt);
        for _ in 0..200 {
            r.pass();
        }
        assert_eq!(
            digest(&r.scene),
            GOLDEN,
            "the digest is {:#x}; re-pin GOLDEN only for a rule change",
            digest(&r.scene)
        );
    }

    /// Pinned from the first run of `flow_golden_over_two_hundred_passes`. A change here changes
    /// every flood in every world.
    const GOLDEN: u64 = 0x19d8_f884_1d63_8904;

    #[test]
    fn flow_cell_cap_takes_at_most_its_cap_and_still_settles() {
        // The settling test's uneven start on a wider basin, so the window has to rotate.
        let mut s = basin(0, 9);
        s.map.insert([0, 1, 0], flow(8));
        s.map.insert([0, 2, 0], flow(8));
        let before = s.volume();
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        r.cells = 16;
        let mut capped = false;
        for _ in 0..8000 {
            let out = r.pass();
            assert!(out.taken.len() <= 16);
            assert_eq!(r.scene.volume(), before);
            capped |= out.next.is_some();
            if at_rest(&r) {
                break;
            }
        }
        assert!(
            capped,
            "the cap never stopped a pass, so the test shows nothing"
        );
        assert!(at_rest(&r), "a capped basin never settled");
    }

    #[test]
    fn flow_change_cap_stops_a_pass_at_its_room_plus_five() {
        // A checkerboard of full cells: each one spills into its four air neighbours, so one
        // pass has far more than 64 changes to make.
        let mut s = basin(0, 19);
        for x in 0..=19 {
            for z in 0..=19 {
                if (x + z) % 2 == 0 {
                    s.map.insert([x, 1, z], flow(8));
                }
            }
        }
        let before = s.volume();
        let awake = water_cells(&s);
        let mut r = Run::new(s, awake);
        r.room = 64;
        let first = r.pass();
        assert!(
            first.changes.len() <= 64 + 5,
            "{} changes",
            first.changes.len()
        );
        assert!(first.next.is_some(), "the pass should stop early");
        for _ in 0..8000 {
            r.pass();
            if r.awake.is_empty() {
                break;
            }
        }
        assert!(
            r.awake.is_empty(),
            "a basin with a change cap never settled"
        );
        assert_eq!(r.scene.volume(), before);
    }

    #[test]
    fn flow_a_film_dries_on_a_dry_roll_and_waits_otherwise() {
        let mut s = Scene::default();
        s.map.insert([0, 0, 0], Fill::Wall);
        s.map.insert([0, 1, 0], flow(1));
        let mut r = Run::new(s.clone(), [[0, 1, 0]]);
        r.dice = |_, salt| if salt == SALT_DRY { 0 } else { 255 };
        r.pass();
        assert_eq!(
            r.scene.look([0, 1, 0]),
            Fill::Air,
            "a film on a dry roll should have dried"
        );
        // The cell that changed is awake for one more pass, then it is air and drops out.
        r.pass();
        assert!(r.awake.is_empty(), "a dried cell stayed awake");

        let mut r = Run::new(s, [[0, 1, 0]]);
        r.pass();
        assert_eq!(
            r.scene.look([0, 1, 0]),
            flow(1),
            "a film with no dry roll changed"
        );
        assert!(
            r.awake.contains(&[0, 1, 0]),
            "a waiting film dropped out of the awake set"
        );
    }

    #[test]
    fn flow_warm_dry_air_dries_a_film_faster() {
        let mut s = Scene::default();
        s.map.insert([0, 0, 0], Fill::Wall);
        s.map.insert([0, 1, 0], flow(1));
        fn half(_: Cell, salt: u8) -> u8 {
            if salt == SALT_DRY { 50 } else { 255 }
        }
        let mut cool = Run::new(s.clone(), [[0, 1, 0]]);
        cool.dice = half;
        cool.weather = Weather {
            temp_dc: 100,
            humidity: 80,
            rain_tenths: 0,
        };
        cool.pass();
        assert_eq!(
            cool.scene.look([0, 1, 0]),
            flow(1),
            "50 is not below the cool chance"
        );

        let mut warm = Run::new(s, [[0, 1, 0]]);
        warm.dice = half;
        warm.weather = Weather {
            temp_dc: 150,
            humidity: 60,
            rain_tenths: 0,
        };
        warm.pass();
        assert_eq!(
            warm.scene.look([0, 1, 0]),
            Fill::Air,
            "50 is below the warm chance"
        );
    }

    #[test]
    fn flow_rain_tops_up_a_pool_and_never_dries_a_film() {
        let mut s = Scene::default();
        s.map.insert([0, 0, 0], Fill::Wall);
        s.map.insert([0, 1, 0], flow(3));
        s.map.insert([0, 1, 1], flow(1));
        s.map.insert([0, 2, 0], Fill::Air);
        let mut r = Run::new(s, [[0, 1, 0], [0, 1, 1], [0, 2, 0]]);
        r.exposed = |_| true;
        r.weather = Weather {
            temp_dc: 150,
            humidity: 60,
            rain_tenths: 25,
        };
        r.dice = |_, _| 0;
        // Before: a pool of 3 and a film of 1. Rain adds an eighth to each (the film is not
        // dried by a dry roll while rain falls); the pass then only moves water, so the total is 6.
        r.pass();
        assert_eq!(
            r.scene.volume(),
            6,
            "rain should add exactly one eighth to each cell it reached"
        );
        assert_eq!(
            r.scene.look([0, 2, 0]),
            Fill::Air,
            "rain started water in the air"
        );
        assert!(
            r.awake.contains(&[0, 1, 0]),
            "a pool in rain should stay awake"
        );
    }

    #[test]
    fn flow_rain_below_the_puddle_line_and_full_cells_do_nothing() {
        let mut s = Scene::default();
        s.map.insert([0, 0, 0], Fill::Wall);
        s.map.insert([0, 1, 0], flow(3));
        s.map.insert([5, 1, 0], flow(8));
        s.map.insert([5, 0, 0], Fill::Wall);
        let before = s.volume();
        let mut r = Run::new(s, [[0, 1, 0], [5, 1, 0]]);
        r.exposed = |_| true;
        r.weather = Weather {
            temp_dc: 150,
            humidity: 60,
            rain_tenths: 19,
        };
        r.dice = |_, _| 0;
        let out = r.pass();
        // The pool spills a sliver sideways, as any gradient does; the total only moves by rain.
        assert_eq!(
            r.scene.volume(),
            before,
            "rain under the puddle line added water"
        );
        assert!(!out.changes.is_empty());
    }

    #[test]
    fn flow_a_settled_pool_with_no_rain_drops_out() {
        let mut s = basin(0, 1);
        s.paint([0, 1, 0], [1, 1, 1], flow(3));
        let mut r = Run::new(s, [[0, 1, 0], [1, 1, 0], [0, 1, 1], [1, 1, 1]]);
        r.dice = |_, _| 0;
        for _ in 0..3 {
            r.pass();
        }
        assert!(
            r.awake.is_empty(),
            "a settled pool with no rain stayed awake"
        );
    }

    #[test]
    fn flow_a_pool_in_rain_stays_awake_even_on_a_no_roll() {
        let mut s = basin(0, 1);
        s.paint([0, 1, 0], [1, 1, 1], flow(3));
        let mut r = Run::new(s, [[0, 1, 0]]);
        r.exposed = |_| true;
        r.weather = Weather {
            temp_dc: 150,
            humidity: 60,
            rain_tenths: 25,
        };
        r.pass();
        assert!(r.awake.contains(&[0, 1, 0]), "a pool in rain dropped out");
    }
}
