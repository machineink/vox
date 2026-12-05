//! Finds sights on a planet for a witness to visit (`docs/design/procgen.md`, pgn.27): the
//! highest peak, an arch, a cave mouth, a river near the sea, a lake, a forest cell and a meadow
//! cell with a deer. It prints one line per sight with its tile, its tile-local x and z and its
//! ground y, then a slope histogram. It prints and writes nothing else.
//!
//! Run it with `cargo run --release -p vox-core --example procgen_find -- --seed 7`. Flags, all
//! optional:
//!
//! - `--seed N` (default 7);
//! - `--size WxH` in tiles (default 200x200, as `Planet::new` takes it);
//! - `--tile I,J`, repeatable: the tiles to search (default the landing tile 39,154, the yard in
//!   `data/worlds/home`). A witness can only go to a point in its own tile, so the sights are
//!   looked for in these tiles only.
//!
//! Tile-local x and z run from -512 to 512 and are measured from the tile's centre, as the planet
//! numbers its blocks (`docs/design/planet.md`): map block `(i * TILE + x, j * TILE + z)`. The
//! ground y is the height of the top face of the block the sight stands on, in blocks (a block
//! is 0.25 m). For a lake or river that is the bed; the note after the line gives the water's top.
//!
//! The planet is built with `Params::default()` and the landing tile as its one legacy tile, as
//! `data/worlds/home/planet.ron` lists it (that tile keeps version 2's ground). The sights match
//! the served planet only while that file's numbers match the defaults, as the file says they do.
//! The served planet also lays the world folder's places over the landing tile (`set_places` in
//! `crates/vox-format/src/level.rs`). This finder does not lay them, so a sight near a place can
//! differ from what the server serves.
//!
//! How each sight is found. Heights and water come from `Planet::column` and `Planet::water_at`.
//! Arches and cave mouths are made in `vox-core` by functions that are not public, so they are
//! read back from the voxels `Planet::chunk` makes:
//!
//! - peak: the highest column of the tiles;
//! - arch: air at floor level (along x or along z) over a 48-block run, sampled every 4 blocks,
//!   with rock 30 blocks above it, and ground at both ends at least 12 blocks under the ridge. The
//!   sight is the tunnel's floor at the middle of the run. This is a heuristic: a long cave can
//!   match it too;
//! - cave mouth: air 8 or more blocks under the ground, with air running 8 blocks out to open
//!   ground at least 2 blocks lower, and ground 10 or more blocks higher behind it;
//! - river near the sea: a river column with sea water within 128 blocks, sampled every 4 blocks.
//!   The search reads only the tile's 32-block margin, so sea past it can be missed (a missed
//!   sight, never a wrong one);
//! - lake: the first column of a lake;
//! - forest: the first dry forest column;
//! - meadow deer: a meadow cell (256 blocks, as `wildlife` counts them) whose deer's home is a dry
//!   meadow column in the tiles.
//!
//! The first sight of each kind in tile order is printed, except the peak, which is the highest.

use std::collections::{BTreeSet, HashMap};
use std::process::ExitCode;

use vox_core::BLOCK_M;
use vox_core::biome;
use vox_core::planet::{Column, Params, Planet, WaterKind};
use vox_core::terrain::TILE;
use vox_core::wildlife;
use vox_core::world::{CHUNK, Chunk, ChunkKey};

/// The landing tile, the yard in `data/worlds/home`.
const LANDING: [i32; 2] = [39, 154];
/// A tile's half-side, in blocks.
const HALF: i32 = TILE / 2;
/// How far past a tile's edge the ground is read, so the tests can look over it.
const MARGIN: i32 = 32;
/// The read square's half-side, and its side, in blocks.
const SPAN: i32 = HALF + MARGIN;
const SIDE: i32 = 2 * SPAN;

/// The arch's tunnel reaches this far each way from its candidate (`arch.rs`).
const ARCH_REACH: i32 = 24;
/// The ground at both ends of an arch lies at least this far under the ridge.
const ARCH_DROP: i32 = 12;
/// Rock lies this far above an arch's floor, past its top (a tunnel is up to 28 high).
const ARCH_ROOF: i32 = 30;
/// A cave mouth's air runs this far out to the open ground.
const MOUTH_RUN: i32 = 8;
/// A cave mouth is at least this far under the ground, and rock stands this far behind it.
const MOUTH_DEPTH: i32 = 8;
const MOUTH_BACK: i32 = 10;
/// How far from a river column the sea counts as near, in blocks (32 m).
const SEA_NEAR: i32 = 128;
/// The sea search steps this many blocks: 65 x 65 = 4,225 columns per call, not 257 x 257 = 66,049.
const SEA_STEP: usize = 4;
/// The sampling step of the cells a tile holds, in blocks.
const CELL_STEP: usize = 64;

/// The histogram's buckets: rise per block of run, 0 to 3 each, then 4-7, 8-15 and 16 or more.
const BUCKETS: [&str; 7] = ["0", "1", "2", "3", "4-7", "8-15", "16+"];

/// One column as the search reads it: its ground, and the kind of water it holds, if any.
#[derive(Clone, Copy)]
struct Col {
    c: Column,
    wet: Option<WaterKind>,
}

/// The columns of a tile and a margin round it, read once.
struct Ground {
    cols: Vec<Col>,
}

impl Ground {
    fn new(planet: &Planet, tile: [i32; 2]) -> Ground {
        let mut cols = Vec::with_capacity((SIDE * SIDE) as usize);
        for lz in -SPAN..SPAN {
            for lx in -SPAN..SPAN {
                let (x, z) = (tile[0] * TILE + lx, tile[1] * TILE + lz);
                cols.push(Col {
                    c: planet.column(x, z),
                    wet: planet.water_at(x, z).map(|w| w.kind),
                });
            }
        }
        Ground { cols }
    }

    /// The column at tile-local `(lx, lz)`. Positions past the read square are clamped to its edge.
    fn at(&self, lx: i32, lz: i32) -> Col {
        let lx = lx.clamp(-SPAN, SPAN - 1);
        let lz = lz.clamp(-SPAN, SPAN - 1);
        self.cols[((lz + SPAN) * SIDE + lx + SPAN) as usize]
    }
}

/// The blocks of a tile: its chunks made on demand and kept for the tile's search.
struct Blocks<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
    palette: &'a [String],
    chunks: HashMap<[i32; 3], Chunk>,
}

impl<'a> Blocks<'a> {
    fn new(planet: &'a Planet, tile: [i32; 2], palette: &'a [String]) -> Blocks<'a> {
        Blocks {
            planet,
            tile,
            palette,
            chunks: HashMap::new(),
        }
    }

    /// The block id at tile-local `(x, y, z)`; 0 is air.
    fn id(&mut self, x: i32, y: i32, z: i32) -> u16 {
        let key = [
            x.div_euclid(CHUNK),
            y.div_euclid(CHUNK),
            z.div_euclid(CHUNK),
        ];
        let (planet, tile, palette) = (self.planet, self.tile, self.palette);
        let chunk = self
            .chunks
            .entry(key)
            .or_insert_with(|| planet.chunk(tile, ChunkKey(key), palette));
        chunk.get([
            x.rem_euclid(CHUNK),
            y.rem_euclid(CHUNK),
            z.rem_euclid(CHUNK),
        ])
    }

    fn air(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.id(x, y, z) == 0
    }

    fn solid(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.id(x, y, z) != 0
    }
}

/// The command line: the seed, the map's size in tiles, and the tiles to search.
type Args = (u64, [i32; 2], Vec<[i32; 2]>);

/// One place a witness can stand, as the search found it.
struct Sight {
    tile: [i32; 2],
    x: i32,
    z: i32,
    y: i32,
    note: String,
}

/// The first sight of each kind, across the tiles.
#[derive(Default)]
struct Finds {
    peak: Option<Sight>,
    arch: Option<Sight>,
    mouth: Option<Sight>,
    river: Option<Sight>,
    lake: Option<Sight>,
    forest: Option<Sight>,
    deer: Option<Sight>,
}

/// The palette the chunks are made with: the same names `Planet`'s golden check uses (water, snow,
/// and every ground block the biome table names), sorted, so a chunk's ids match its tests.
fn palette() -> Vec<String> {
    let mut names = vec!["water".to_string(), "snow".to_string()];
    for b in &biome::table().biomes {
        names.extend(b.ground.top.iter().cloned());
        names.push(b.ground.under.clone());
        names.push(b.ground.deep.clone());
    }
    names.sort();
    names.dedup();
    names
}

/// The arch search: a floor under air, with rock 30 blocks above it, between two ends whose
/// ground lies 12 or more blocks under the ridge's.
fn arch(g: &Ground, b: &mut Blocks, tile: [i32; 2]) -> Option<Sight> {
    for lz in -HALF..HALF {
        for lx in -HALF..HALF {
            let h = g.at(lx, lz).c.height;
            for [ax, az] in [[1, 0], [0, 1]] {
                let (dx, dz) = (ax * ARCH_REACH, az * ARCH_REACH);
                let ends = g
                    .at(lx - dx, lz - dz)
                    .c
                    .height
                    .max(g.at(lx + dx, lz + dz).c.height);
                if ends + ARCH_DROP > h {
                    continue;
                }
                // the floor sits 2 blocks under the higher exit (`arch.rs`), and its centre
                // cell is air, so the search starts there
                for y in ends - 2..=h - ARCH_ROOF {
                    // a tunnel is open along its whole run, not only at the candidate
                    let open = (-ARCH_REACH..=ARCH_REACH)
                        .step_by(4)
                        .all(|k| b.air(lx + k * ax, y, lz + k * az));
                    if open
                        && b.air(lx, y, lz)
                        && b.solid(lx, y - 1, lz)
                        && b.solid(lx, y + ARCH_ROOF, lz)
                    {
                        let axis = if ax == 1 { "along x" } else { "along z" };
                        return Some(Sight {
                            tile,
                            x: lx,
                            z: lz,
                            y,
                            note: format!(", tunnel {axis}"),
                        });
                    }
                }
            }
        }
    }
    None
}

/// The cave mouth search: air under the ground, running out to open ground one way and backed by
/// rock the other.
fn mouth(g: &Ground, b: &mut Blocks, tile: [i32; 2]) -> Option<Sight> {
    for lz in -HALF..HALF {
        for lx in -HALF..HALF {
            let c = g.at(lx, lz).c.height;
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let out = g.at(lx + MOUTH_RUN * dx, lz + MOUTH_RUN * dz).c.height;
                let back = g.at(lx - MOUTH_RUN * dx, lz - MOUTH_RUN * dz).c.height;
                if back < out + MOUTH_BACK {
                    continue;
                }
                let top = (back - MOUTH_DEPTH).min(c - MOUTH_DEPTH);
                for y in out + 2..=top {
                    if !(b.air(lx, y, lz) && b.solid(lx, y - 1, lz)) {
                        continue;
                    }
                    if (1..=MOUTH_RUN).all(|k| b.air(lx + k * dx, y, lz + k * dz)) {
                        return Some(Sight {
                            tile,
                            x: lx,
                            z: lz,
                            y,
                            note: String::new(),
                        });
                    }
                }
            }
        }
    }
    None
}

/// Whether sea water lies within `SEA_NEAR` of tile-local `(lx, lz)`, sampled every `SEA_STEP`
/// blocks. Positions past the read square read its edge, which is nearer the tile's river than they
/// are, so a hit there is still sea within `SEA_NEAR`.
fn sea_near(g: &Ground, lx: i32, lz: i32) -> bool {
    let r = SEA_NEAR as usize;
    (0..=2 * r).step_by(SEA_STEP).any(|a| {
        (0..=2 * r).step_by(SEA_STEP).any(|b| {
            g.at(lx - SEA_NEAR + a as i32, lz - SEA_NEAR + b as i32).wet == Some(WaterKind::Sea)
        })
    })
}

/// The ground search for the peak, a river by the sea, a lake and a forest cell.
fn ground_sights(g: &Ground, tile: [i32; 2], f: &mut Finds, hist: &mut [usize; 7]) {
    let biome_forest = biome::table().id("forest");
    for lz in -HALF..HALF {
        for lx in -HALF..HALF {
            let col = g.at(lx, lz);
            // The top solid block is at index `height`, so its top face is one up.
            let sight = |note: String| Sight {
                tile,
                x: lx,
                z: lz,
                y: col.c.height + 1,
                note,
            };
            // Compare the sight's ground y (height + 1) with the peak's, so a column one block
            // higher than the printed peak still wins.
            if f.peak.as_ref().is_none_or(|p| col.c.height + 1 > p.y) {
                f.peak = Some(sight(String::new()));
            }
            let rise = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .map(|(dx, dz)| (g.at(lx + dx, lz + dz).c.height - col.c.height).abs())
                .max()
                .unwrap_or(0);
            hist[match rise {
                0..=3 => rise as usize,
                4..=7 => 4,
                8..=15 => 5,
                _ => 6,
            }] += 1;
            match col.wet {
                Some(WaterKind::Lake) if f.lake.is_none() => {
                    f.lake = Some(sight(format!(", water to y {}", col.c.water + 1)));
                }
                Some(WaterKind::River) if f.river.is_none() && sea_near(g, lx, lz) => {
                    f.river = Some(sight(format!(
                        ", a river within {SEA_NEAR} blocks of the sea, water to y {}",
                        col.c.water + 1
                    )));
                }
                None if f.forest.is_none() && Some(col.c.biome) == biome_forest => {
                    f.forest = Some(sight(String::new()));
                }
                _ => {}
            }
        }
    }
}

/// The deer search: each meadow cell in the tile is asked for its animals, and a deer whose home
/// is a dry meadow column in the tile is a sight.
fn deer(planet: &Planet, tile: [i32; 2]) -> Option<Sight> {
    let meadow = biome::table().id("meadow")?;
    let deer = wildlife::species("deer")?;
    let permille = u32::from(planet.params.wildlife_permille);
    let origin = [tile[0] * TILE, tile[1] * TILE];
    let mut cells = BTreeSet::new();
    for z in (-HALF..HALF).step_by(CELL_STEP) {
        for x in (-HALF..HALF).step_by(CELL_STEP) {
            cells.insert(wildlife::cell_of(origin[0] + x, origin[1] + z));
        }
    }
    for cell in cells {
        let mid = [
            cell[0] * wildlife::CELL + wildlife::CELL / 2,
            cell[1] * wildlife::CELL + wildlife::CELL / 2,
        ];
        if planet.column(mid[0], mid[1]).biome != meadow {
            continue;
        }
        for a in wildlife::animals_in_cell(planet.seed, cell, meadow, permille) {
            if a.kind != deer {
                continue;
            }
            let [hx, hz] = wildlife::home(&a);
            let (lx, lz) = (hx - origin[0], hz - origin[1]);
            if !(-HALF..HALF).contains(&lx) || !(-HALF..HALF).contains(&lz) {
                continue;
            }
            let col = planet.column(hx, hz);
            if col.biome == meadow && planet.water_at(hx, hz).is_none() {
                return Some(Sight {
                    tile,
                    x: lx,
                    z: lz,
                    y: col.height + 1,
                    note: format!(", a deer in meadow cell {},{}", cell[0], cell[1]),
                });
            }
        }
    }
    None
}

/// The arch and mouth searches read the voxels, so they run only while their kind is missing.
fn block_sights(planet: &Planet, g: &Ground, palette: &[String], tile: [i32; 2], f: &mut Finds) {
    let mut b = Blocks::new(planet, tile, palette);
    if f.arch.is_none() {
        f.arch = arch(g, &mut b, tile);
    }
    if f.mouth.is_none() {
        f.mouth = mouth(g, &mut b, tile);
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(|(seed, size, tiles)| run(seed, size, &tiles)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("procgen_find: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Two whole numbers joined by a comma, as `I,J`.
fn pair(v: &str, flag: &str) -> Result<[i32; 2], String> {
    let (a, b) = v
        .split_once(',')
        .ok_or(format!("{flag} {v}: expected I,J"))?;
    let a = a
        .parse()
        .map_err(|_| format!("{flag} {v}: not a whole number"))?;
    let b = b
        .parse()
        .map_err(|_| format!("{flag} {v}: not a whole number"))?;
    Ok([a, b])
}

/// The seed, size and tiles from the command line; the defaults are 7, 200x200 and the landing tile.
fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut seed = 7u64;
    let mut size = [200, 200];
    let mut tiles = Vec::new();
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--seed" => {
                let v = args.next().ok_or("--seed needs a value")?;
                seed = v
                    .parse()
                    .map_err(|_| format!("--seed {v}: not a whole number"))?;
            }
            "--size" => {
                let v = args.next().ok_or("--size needs a value, WxH")?;
                let (w, h) = v
                    .split_once('x')
                    .ok_or(format!("--size {v}: expected WxH"))?;
                size = [
                    w.parse()
                        .map_err(|_| format!("--size {v}: width isn't a whole number"))?,
                    h.parse()
                        .map_err(|_| format!("--size {v}: height isn't a whole number"))?,
                ];
            }
            "--tile" => {
                let v = args.next().ok_or("--tile needs a tile, I,J")?;
                tiles.push(pair(&v, "--tile")?);
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if tiles.is_empty() {
        tiles.push(LANDING);
    }
    Ok((seed, size, tiles))
}

fn run(seed: u64, size: [i32; 2], tiles: &[[i32; 2]]) -> Result<(), String> {
    for t in tiles {
        if t[0] < 0 || t[1] < 0 || t[0] >= size[0] || t[1] >= size[1] {
            return Err(format!(
                "tile {},{} is off the {}x{} map",
                t[0], t[1], size[0], size[1]
            ));
        }
    }
    // The served planet lists the landing tile as legacy (data/worlds/home/planet.ron); without
    // it the sights would be read from ground the server does not serve.
    let params = Params {
        legacy: vec![LANDING],
        ..Params::default()
    };
    let planet = Planet::new(seed, size, params)?;
    let palette = palette();
    let mut f = Finds::default();
    let mut hist = [0usize; 7];
    for &tile in tiles {
        let g = Ground::new(&planet, tile);
        ground_sights(&g, tile, &mut f, &mut hist);
        block_sights(&planet, &g, &palette, tile, &mut f);
        if f.deer.is_none() {
            f.deer = deer(&planet, tile);
        }
    }

    let listed: Vec<String> = tiles
        .iter()
        .map(|t| format!("({},{})", t[0], t[1]))
        .collect();
    println!(
        "planet seed {seed}, searched {} tile(s): {}",
        tiles.len(),
        listed.join(" ")
    );
    let lines = [
        ("highest peak", &f.peak),
        ("arch", &f.arch),
        ("cave mouth", &f.mouth),
        ("river by sea", &f.river),
        ("lake", &f.lake),
        ("forest", &f.forest),
        ("meadow deer", &f.deer),
    ];
    for (label, sight) in lines {
        match sight {
            Some(s) => println!(
                "{label:<13} tile ({},{})  x {:>5}  z {:>5}  ground y {:>4} ({:.2} m){}",
                s.tile[0],
                s.tile[1],
                s.x,
                s.z,
                s.y,
                s.y as f32 * BLOCK_M,
                s.note
            ),
            None => println!("{label:<13} none in these tiles"),
        }
    }

    let total: usize = hist.iter().sum();
    println!("slope histogram: rise per block of run, over {total} columns");
    for (name, n) in BUCKETS.iter().zip(hist) {
        println!(
            "  {name:>5}  {n:>9}  {:>6.2} %",
            100.0 * n as f64 / total.max(1) as f64
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Args, String> {
        parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_are_the_landing_tile() {
        let (seed, size, tiles) = args(&[]).unwrap();
        assert_eq!((seed, size), (7, [200, 200]));
        assert_eq!(tiles, vec![LANDING]);
    }

    #[test]
    fn flags_are_read() {
        let (seed, size, tiles) = args(&[
            "--seed", "9", "--size", "64x32", "--tile", "1,2", "--tile", "3,4",
        ])
        .unwrap();
        assert_eq!((seed, size), (9, [64, 32]));
        assert_eq!(tiles, vec![[1, 2], [3, 4]]);
    }

    #[test]
    fn bad_values_are_refused() {
        assert!(args(&["--tile", "1"]).is_err());
        assert!(args(&["--tile", "1,x"]).is_err());
        assert!(args(&["--size", "10"]).is_err());
        assert!(args(&["--seed"]).is_err());
        assert!(args(&["--nope"]).is_err());
    }

    #[test]
    fn off_map_tiles_are_refused_before_any_planet_is_built() {
        assert!(run(7, [10, 10], &[[10, 0]]).is_err());
        assert!(run(7, [10, 10], &[[-1, 0]]).is_err());
    }

    /// A flat ground with one column a block higher than the rest: the peak must be that column,
    /// with its ground y one above its height (12, for a height of 11).
    /// On the landing tile of the default planet (where the acceptance run finds a deer) the deer
    /// search is repeatable, and the deer stands in its tile, on a dry meadow column.
    #[test]
    fn deer_search_is_repeatable_on_the_landing_tile() {
        let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
        let meadow = biome::table().id("meadow").unwrap();
        let a = deer(&planet, LANDING).expect("a deer on the landing tile");
        let b = deer(&planet, LANDING).expect("a deer on the landing tile");
        assert_eq!((a.x, a.z, a.y), (b.x, b.z, b.y));
        assert!((-HALF..HALF).contains(&a.x) && (-HALF..HALF).contains(&a.z));
        let (x, z) = (LANDING[0] * TILE + a.x, LANDING[1] * TILE + a.z);
        assert_eq!(planet.column(x, z).biome, meadow);
        assert!(planet.water_at(x, z).is_none());
    }

    #[test]
    fn peak_is_the_highest_column() {
        let flat = Col {
            c: Column {
                height: 10,
                water: 10,
                biome: 0,
                river: false,
                ice: false,
            },
            wet: None,
        };
        let mut g = Ground {
            cols: vec![flat; (SIDE * SIDE) as usize],
        };
        g.cols[(SPAN * SIDE + SPAN) as usize] = Col {
            c: Column {
                height: 11,
                ..flat.c
            },
            wet: None,
        };
        let mut f = Finds::default();
        let mut hist = [0usize; 7];
        ground_sights(&g, [0, 0], &mut f, &mut hist);
        let peak = f.peak.expect("a peak");
        assert_eq!((peak.x, peak.z, peak.y), (0, 0, 12));
    }
}
