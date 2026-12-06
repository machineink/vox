//! Benchmark of the block-level A* (`vox_core::nav::find_path`) on the built-in worlds: how many
//! cells a search expands and how long it takes, for goals 8, 16, 32 and 64 m away from random
//! standable starts, at heuristic weights 1.0 and 1.2. The numbers set the search budgets in
//! `docs/design/ai-navigation.md`. Run it with `cargo run --release -p vox-core --example nav_bench`.
//!
//! Worlds: the levels `yard`, `islands` and the Crypt (`dungeons/crypt`), loaded as `octree_bench`
//! loads them, and the home planet's landing tile: tile (39, 154) of `Planet::new(7, [200, 200])`,
//! the yard place's tile in `data/worlds/home/world.ron`, built with `Planet::fill` over the tile's
//! middle 512 x 512 blocks and y from -128 to 256. `crypt_gate` is left out: a 17 x 13 block pad
//! holds no goal 8 m away. The old yard level and the Crypt are small too (about 26 x 18 m and
//! 12 x 12 m), so their long rows have few or no runs; the skipped column says how many.
//!
//! What it measures: the search as it stands, with no cache. Every cell a search touches is tested
//! with `standable` against `World::solid`, which counts every block that is not air as solid
//! (water and leaves too), so the numbers are the uncached cost the nav layer cache is meant to
//! remove. Starts are the lowest standable cell of a random column (floors, not roofs or
//! canopies). Expansions and times are over the searches that reached their goal; searches that
//! hit the node cap (an unreachable goal, such as another island) are counted apart, as they all
//! cost the cap. The cost of every cell is 1, and the agent is a player (`Size::PLAYER`,
//! `Moves::PLAYER`).
//!
//! With `--layers` it times only the nav layer builds instead: `nav::standable_box` over up to 64
//! chunks of each world that have standable cells, for a player, reading the blocks a row at a
//! time (`NavWorld::solid_run`, a chunk at a time), as the server's cache builds a layer.

use std::f32::consts::TAU;
use std::time::Instant;

use vox_art::Rng;
use vox_core::nav::{MAX_SEARCH_NODES, Moves, NavWorld, Search, Size, find_path, standable, standable_box};
use vox_core::planet::{Params, Planet};
use vox_core::{Bounds, CHUNK, Cell, ChunkKey, World, in_blocks, level, palette_names};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
const LEVELS: [(&str, &str); 3] = [
    ("yard", "levels/yard.json"),
    ("islands", "levels/islands.json"),
    ("crypt", "levels/dungeons/crypt.json"),
];
/// Random standable starts per world.
const STARTS: usize = 200;
/// Tries for one start before it is given up.
const TRIES: usize = 50;
const DISTANCES: [f32; 4] = [8.0, 16.0, 32.0, 64.0];
const WEIGHTS: [f32; 2] = [1.0, 1.2];
/// A goal is snapped to a standable cell this far (in cells) in x, y and z.
const SNAP: i32 = 4;
const PLANET_SEED: u64 = 7;
const PLANET_SIZE: [i32; 2] = [200, 200];
const LANDING_TILE: [i32; 2] = [39, 154];

/// The world as the grid asks about it: the block at a cell is solid or not.
struct Solid<'a>(&'a World);

impl NavWorld for Solid<'_> {
    fn solid(&self, c: Cell) -> bool {
        self.0.solid(c)
    }

    /// A chunk looked up once for each stretch of the run inside it.
    fn solid_run(&self, start: Cell, n: u32, out: &mut Vec<bool>) {
        let end = i64::from(start[0]) + i64::from(n);
        let mut x = i64::from(start[0]);
        while x < end {
            let at = [x as i32, start[1], start[2]];
            let k = ChunkKey::of(at);
            let stop = (i64::from(k.origin()[0]) + i64::from(CHUNK)).min(end);
            match self.0.chunk(k) {
                Some(ch) => out.extend((x..stop).map(|x| ch.get([x as i32, start[1], start[2]]) != 0)),
                None => out.extend((x..stop).map(|_| false)),
            }
            x = stop;
        }
    }
}

/// Times `standable_box` over up to 64 of the world's chunks that hold a standable cell for a
/// player, and prints one row.
fn layers(name: &str, world: &World) {
    let w = Solid(world);
    let mut micros = Vec::new();
    let mut standing = 0usize;
    for k in world.keys() {
        if micros.len() >= 64 {
            break;
        }
        let t0 = Instant::now();
        let Some(cells) = standable_box(&w, Size::PLAYER, k.origin(), [CHUNK; 3]) else { continue };
        let us = t0.elapsed().as_secs_f64() * 1e6;
        let n = cells.iter().filter(|s| **s).count();
        if n > 0 {
            standing += n;
            micros.push(us);
        }
    }
    let runs = micros.len();
    println!(
        "| {name} | {runs} | {} | {} | {} | {} |",
        standing.checked_div(runs).unwrap_or(0),
        pct(&mut micros, 0.5),
        pct(&mut micros, 0.95),
        pct(&mut micros, 1.0)
    );
}

/// The searches run for one distance and one weight.
struct Row {
    metres: f32,
    weight: f32,
    skipped: usize,
    runs: usize,
    found: usize,
    partial: usize,
    capped: usize,
    none: usize,
    /// Expansions and times of the searches that reached their goal.
    expanded: Vec<f64>,
    micros: Vec<f64>,
    /// Times of the searches that hit the node cap.
    capped_micros: Vec<f64>,
}

fn span(lo: i32, hi: i32) -> u32 {
    (i64::from(hi) - i64::from(lo)).clamp(1, i64::from(u32::MAX)) as u32
}

/// The box the starts are drawn from: the bounds of a bounded world, or the chunks it has loaded
/// (a level with no bounds, such as the sea or the islands).
fn extent(world: &World, bounds: Bounds) -> Bounds {
    if bounds.lo[0] != i32::MIN {
        return bounds;
    }
    let keys = world.keys();
    let Some(first) = keys.first() else {
        return Bounds { lo: [0; 3], hi: [0; 3] };
    };
    let mut lo = first.origin();
    let mut hi = lo.map(|v| v + CHUNK);
    for k in &keys {
        let o = k.origin();
        for i in 0..3 {
            lo[i] = lo[i].min(o[i]);
            hi[i] = hi[i].max(o[i] + CHUNK);
        }
    }
    Bounds { lo, hi }
}

/// Up to `STARTS` standable cells: a random x and z in `ext`, then the lowest standable cell of
/// that column (a floor, where an agent walks, rather than a roof or a tree top). A start gets
/// `TRIES` tries, then it is dropped.
fn starts(w: &Solid, ext: Bounds, rng: &mut Rng) -> Vec<Cell> {
    let mut out = Vec::new();
    for _ in 0..STARTS {
        for _ in 0..TRIES {
            let x = ext.lo[0] + rng.below(span(ext.lo[0], ext.hi[0])) as i32;
            let z = ext.lo[2] + rng.below(span(ext.lo[2], ext.hi[2])) as i32;
            let found = (ext.lo[1]..ext.hi[1]).find(|&y| standable(w, Size::PLAYER, [x, y, z]));
            if let Some(y) = found {
                out.push([x, y, z]);
                break;
            }
        }
    }
    out
}

/// The standable cell nearest `target` within `SNAP` cells in each axis (ties go to the smaller
/// cell), or `None`.
fn snap(w: &Solid, target: Cell) -> Option<Cell> {
    let mut best: Option<(i64, Cell)> = None;
    for dy in -SNAP..=SNAP {
        for dz in -SNAP..=SNAP {
            for dx in -SNAP..=SNAP {
                let c = [target[0] + dx, target[1] + dy, target[2] + dz];
                if standable(w, Size::PLAYER, c) {
                    let d = i64::from(dx * dx + dy * dy + dz * dz);
                    if best.is_none_or(|b| (d, c) < b) {
                        best = Some((d, c));
                    }
                }
            }
        }
    }
    best.map(|(_, c)| c)
}

/// The value at `p` (0 to 1) of the sorted values, nearest rank.
fn pct(v: &mut [f64], p: f64) -> String {
    if v.is_empty() {
        return "-".into();
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    format!("{:.0}", v[i])
}

fn share(part: usize, runs: usize) -> String {
    if runs == 0 { "-".into() } else { format!("{:.1}", part as f64 * 100.0 / runs as f64) }
}

/// Runs every search for one world and prints its table.
fn run(name: &str, world: &World, ext: Bounds) {
    let w = Solid(world);
    let mut rng = Rng::new(1);
    let starts = starts(&w, ext, &mut rng);
    let mut rows: Vec<Row> = DISTANCES
        .iter()
        .flat_map(|&metres| WEIGHTS.iter().map(move |&weight| (metres, weight)))
        .map(|(metres, weight)| Row {
            metres,
            weight,
            skipped: 0,
            runs: 0,
            found: 0,
            partial: 0,
            capped: 0,
            none: 0,
            expanded: Vec::new(),
            micros: Vec::new(),
            capped_micros: Vec::new(),
        })
        .collect();

    for &s in &starts {
        for (di, &metres) in DISTANCES.iter().enumerate() {
            // One direction per start and distance, shared by both weights.
            let theta = rng.unit() * TAU;
            let r = in_blocks(metres);
            let target = [
                s[0] + (theta.cos() * r).round() as i32,
                s[1],
                s[2] + (theta.sin() * r).round() as i32,
            ];
            let goal = snap(&w, target).filter(|&g| g != s);
            let Some(goal) = goal else {
                for wi in 0..WEIGHTS.len() {
                    rows[di * WEIGHTS.len() + wi].skipped += 1;
                }
                continue;
            };
            for (wi, &weight) in WEIGHTS.iter().enumerate() {
                let search = Search { max_nodes: MAX_SEARCH_NODES, heuristic_weight: weight };
                let t0 = Instant::now();
                let res = find_path(&w, Size::PLAYER, Moves::PLAYER, |_| Some(1.0), s, goal, search);
                let us = t0.elapsed().as_secs_f64() * 1e6;
                let row = &mut rows[di * WEIGHTS.len() + wi];
                row.runs += 1;
                match res {
                    Some(p) if !p.partial => {
                        row.found += 1;
                        row.expanded.push(f64::from(p.expanded));
                        row.micros.push(us);
                    }
                    Some(p) => {
                        row.partial += 1;
                        if p.expanded >= MAX_SEARCH_NODES {
                            row.capped += 1;
                            row.capped_micros.push(us);
                        }
                    }
                    None => row.none += 1,
                }
            }
        }
    }

    println!("\n### {name}: {} starts, {} chunks\n", starts.len(), world.keys().len());
    println!(
        "| distance (m) | weight | skipped | runs | found % | partial % | capped % | expanded p50 | p95 | max | time us p50 | p95 | max | capped time us p50 |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for row in &mut rows {
        println!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            row.metres,
            row.weight,
            row.skipped,
            row.runs,
            share(row.found, row.runs),
            share(row.partial, row.runs),
            share(row.capped, row.runs),
            pct(&mut row.expanded, 0.5),
            pct(&mut row.expanded, 0.95),
            pct(&mut row.expanded, 1.0),
            pct(&mut row.micros, 0.5),
            pct(&mut row.micros, 0.95),
            pct(&mut row.micros, 1.0),
            pct(&mut row.capped_micros, 0.5),
        );
        if row.none > 0 {
            println!("(distance {} m, weight {}: {} searches returned no path)", row.metres, row.weight, row.none);
        }
    }
}

fn load_level(file: &str, names: &[String]) -> Result<(World, Bounds), String> {
    let text = std::fs::read_to_string(format!("{DIR}/{file}")).map_err(|e| e.to_string())?;
    // A level without "bounds" (islands, sea) has blocks anywhere, so it is read whole.
    let bounds = level::bounds(&text).unwrap_or_else(level::everywhere);
    let mut world = World::new(bounds, names.len() as u16);
    level::apply(&text, names, bounds, |c, b| {
        world.set(c, b);
    })?;
    Ok((world, bounds))
}

fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_else(|| "unknown (no /proc/cpuinfo)".into())
}

fn main() {
    let blocks = std::fs::read_to_string(format!("{DIR}/blocks.json")).expect("data/blocks.json");
    let names = palette_names(&blocks).expect("the palette");
    let only_layers = std::env::args().any(|a| a == "--layers");
    if only_layers {
        println!("\n### Layer builds (player size)\n");
        println!("| world | chunks | standable cells a chunk | time us p50 | p95 | max |");
        println!("|---|---|---|---|---|---|");
    }

    for (name, file) in LEVELS {
        match load_level(file, &names) {
            Ok((world, _)) if only_layers => layers(name, &world),
            Ok((world, bounds)) => {
                let ext = extent(&world, bounds);
                run(name, &world, ext);
            }
            Err(e) => println!("skipped {name}: {e}"),
        }
    }

    match Planet::new(PLANET_SEED, PLANET_SIZE, Params::default()) {
        Ok(planet) => {
            let bounds = Bounds { lo: [256, -128, 256], hi: [768, 256, 768] };
            let mut world = World::new(bounds, names.len() as u16);
            planet.fill(&mut world, LANDING_TILE, &names);
            if only_layers {
                layers("home planet, landing tile", &world);
            } else {
                run("home planet, landing tile", &world, bounds);
            }
        }
        Err(e) => println!("skipped home planet: {e}"),
    }

    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    println!("\nbuild profile: {profile}");
    println!("cpu: {}", cpu_model());
}
