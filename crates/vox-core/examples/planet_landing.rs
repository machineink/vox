//! Lists candidate tiles for a planet's landing place, the yard in `data/worlds/home`
//! (ADR 0008 decision 5, `docs/design/planet.md`, "Places"). It prints and writes nothing: a
//! person reads the list and picks the tile for the place's `tile` in `world.ron`.
//!
//! Run it with `cargo run --release -p vox-core --example planet_landing -- --seed 7 --size 200x200`.
//! Flags, all optional:
//!
//! - `--seed N` (default 7);
//! - `--size WxH` in tiles (default 200x200, as `Planet::new` takes it);
//! - `--params JSON`: the planet's numbers as JSON (the fields of `planet.ron`, such as
//!   `'{"temp_offset_dc": 250, "biome_swap": [["meadow", "cinder"]]}'`), for a planet other than
//!   Home; the rest are the defaults;
//! - `--biomes A,B` the centre biomes a candidate may have (default `meadow,forest`);
//! - `--span N` the side of the middle square whose flatness is measured, in blocks (default 128;
//!   a place as wide as a tile wants about 960), still 16 x 16 columns, and every one must be dry;
//! - `--any-latitude` takes every row, not only 25 to 50 degrees;
//! - `--height I,J X,Z` prints the natural ground at block (X, Z) of tile (I, J) instead of the
//!   list: the height, the water, the biome, and whether it is ice or river. Use it to set a
//!   place's `y` in `world.ron` (`y` = height minus the place's `floor`), as the planet's own
//!   rule does when `y` is left out.
//!
//! A tile's centre is its block (0, 0), which is map block `(i * TILE, j * TILE)`. A candidate
//! has a meadow or forest centre, is not ice and not in a river, and lies between 25 and 50
//! degrees of latitude either way. Its flatness is the height range over the middle 128 x 128
//! blocks of the tile, sampled every 8 blocks (16 x 16 columns). The candidates are sorted by
//! that range, flattest first, and the first 20 are printed.

use std::process::ExitCode;

use vox_core::BLOCK_M;
use vox_core::biome;
use vox_core::planet::{Params, Planet};
use vox_core::terrain::TILE;

/// What the command line asks for: the list, or one column's ground.
struct Opts {
    params: Params,
    biomes: Vec<String>,
    span: i32,
    any_latitude: bool,
}

enum Mode {
    List,
    /// The tile and the offset in it, as `(i, j)` and `(x, z)`.
    Height { tile: [i32; 2], at: [i32; 2] },
}

/// How many tiles are printed.
const SHOW: usize = 20;
/// The latitude band, in millidegrees, either way from the equator.
const LAT_MIN_MDEG: i32 = 25_000;
const LAT_MAX_MDEG: i32 = 50_000;

/// One tile that passes the rules.
struct Candidate {
    tile: [i32; 2],
    /// The centre column's natural height, in blocks.
    height: i32,
    biome: String,
    /// The height range over the sampled columns, in blocks.
    range: i32,
    /// The latitude at the centre row, in degrees (north is positive).
    lat_deg: f32,
}

fn main() -> ExitCode {
    let result = parse(std::env::args().skip(1)).and_then(|(seed, size, mode, opts)| match mode {
        Mode::List => run(seed, size, &opts),
        Mode::Height { tile, at } => height(seed, size, tile, at, &opts),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("planet_landing: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Two whole numbers joined by a comma, as `I,J`.
fn pair(v: &str, flag: &str) -> Result<[i32; 2], String> {
    let (a, b) = v.split_once(',').ok_or(format!("{flag} {v}: expected I,J"))?;
    let a = a.parse().map_err(|_| format!("{flag} {v}: not a whole number"))?;
    let b = b.parse().map_err(|_| format!("{flag} {v}: not a whole number"))?;
    Ok([a, b])
}

/// The seed, size and mode from the command line; the defaults are 7, 200x200 and the list.
fn parse(args: impl IntoIterator<Item = String>) -> Result<(u64, [i32; 2], Mode, Opts), String> {
    let mut opts = Opts { params: Params::default(), biomes: vec!["meadow".into(), "forest".into()], span: 128, any_latitude: false };
    let mut seed = 7u64;
    let mut size = [200, 200];
    let mut mode = Mode::List;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--seed" => {
                let v = args.next().ok_or("--seed needs a value")?;
                seed = v.parse().map_err(|_| format!("--seed {v}: not a whole number"))?;
            }
            "--size" => {
                let v = args.next().ok_or("--size needs a value, WxH")?;
                let (w, h) = v.split_once('x').ok_or(format!("--size {v}: expected WxH"))?;
                size = [
                    w.parse().map_err(|_| format!("--size {v}: width isn't a whole number"))?,
                    h.parse().map_err(|_| format!("--size {v}: height isn't a whole number"))?,
                ];
            }
            "--height" => {
                let tile = args.next().ok_or("--height needs a tile, I,J, and an offset, X,Z")?;
                let at = args.next().ok_or("--height needs an offset, X,Z, after the tile")?;
                mode = Mode::Height { tile: pair(&tile, "--height")?, at: pair(&at, "--height")? };
            }
            "--params" => {
                let v = args.next().ok_or("--params needs JSON")?;
                opts.params = serde_json::from_str(&v).map_err(|e| format!("--params: {e}"))?;
            }
            "--biomes" => {
                let v = args.next().ok_or("--biomes needs a list, A,B")?;
                opts.biomes = v.split(',').map(str::to_string).collect();
            }
            "--span" => {
                let v = args.next().ok_or("--span needs a number of blocks")?;
                opts.span = v.parse().map_err(|_| format!("--span {v}: not a whole number"))?;
                if !(16..=TILE).contains(&opts.span) {
                    return Err(format!("--span {v}: 16 to {TILE}"));
                }
            }
            "--any-latitude" => opts.any_latitude = true,
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok((seed, size, mode, opts))
}

/// Prints the natural ground of one column: the planet's own ground with no place set in it,
/// which is what a place's `y` is measured from.
fn height(seed: u64, size: [i32; 2], tile: [i32; 2], at: [i32; 2], opts: &Opts) -> Result<(), String> {
    if tile[0] < 0 || tile[1] < 0 || tile[0] >= size[0] || tile[1] >= size[1] {
        return Err(format!("tile {},{} is off the {}x{} map", tile[0], tile[1], size[0], size[1]));
    }
    let planet = Planet::new(seed, size, opts.params.clone())?;
    let x = tile[0] * TILE + at[0];
    let z = tile[1] * TILE + at[1];
    let c = planet.natural_column(x, z);
    let name = biome::table().get(c.biome).id.clone();
    println!("planet seed {seed}, tile ({},{}) at ({},{}) is map block ({x},{z})", tile[0], tile[1], at[0], at[1]);
    println!(
        "height {} blocks ({:.2} m), water {}, biome {name}, ice {}, river {}",
        c.height,
        c.height as f32 * BLOCK_M,
        c.water,
        c.ice,
        c.river
    );
    Ok(())
}

fn run(seed: u64, size: [i32; 2], opts: &Opts) -> Result<(), String> {
    let planet = Planet::new(seed, size, opts.params.clone())?;
    let table = biome::table();
    let wanted: Vec<_> = opts.biomes.iter().map(|n| table.id(n).ok_or(format!("--biomes: no biome {n}"))).collect::<Result<_, _>>()?;
    let half = opts.span / 2;
    let step = opts.span / 16;

    let mut found: Vec<Candidate> = Vec::new();
    let mut in_band = 0usize;
    for j in 0..size[1] {
        // the centre row of the tile; latitude depends on the row only
        let z = j * TILE;
        let lat = planet.latitude_mdeg(z);
        if !opts.any_latitude && !(LAT_MIN_MDEG..=LAT_MAX_MDEG).contains(&lat.abs()) {
            continue;
        }
        for i in 0..size[0] {
            in_band += 1;
            let x = i * TILE;
            let centre = planet.column(x, z);
            let biome_ok = wanted.contains(&centre.biome);
            if centre.ice || centre.river || !biome_ok {
                continue;
            }
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            let mut wet = false;
            for a in 0..16 {
                for b in 0..16 {
                    let c = planet.column(x - half + step * a, z - half + step * b);
                    wet |= c.water > c.height || c.river;
                    lo = lo.min(c.height);
                    hi = hi.max(c.height);
                }
            }
            if wet {
                continue;
            }
            found.push(Candidate {
                tile: [i, j],
                height: centre.height,
                biome: table.get(centre.biome).id.clone(),
                range: hi - lo,
                lat_deg: lat as f32 / 1000.0,
            });
        }
    }

    found.sort_by_key(|c| (c.range, c.tile[0], c.tile[1]));
    println!(
        "planet seed {seed}, {}x{} tiles, {in_band} tiles in the latitude band, {} pass the biome, ice and river rules",
        size[0],
        size[1],
        found.len()
    );
    if found.is_empty() {
        println!("no tile passes; try another seed");
    }
    println!("tile          height (m)     biome   range  latitude");
    for c in found.iter().take(SHOW) {
        println!(
            "({:>4},{:>4})  {:>5} ({:>6.2})  {:<7} {:>5}  {:>7.1}",
            c.tile[0],
            c.tile[1],
            c.height,
            c.height as f32 * BLOCK_M,
            c.biome,
            c.range,
            c.lat_deg
        );
    }
    println!("heights and ranges are in blocks; range is over the middle {0} x {0} blocks, sampled every {1}", opts.span, step);
    Ok(())
}
