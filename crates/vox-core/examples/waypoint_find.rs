//! Lists, for each land biome, the tile nearest the landing tile where a waypoint shrine can stand
//! (docs/design/waypoints.md, "On the planet"). It prints and writes nothing: a person reads the
//! list and writes the places into `data/worlds/home/world.ron`.
//!
//! Run it with `cargo run --release -p vox-core --example waypoint_find -- --seed 7 --size 200x200 --from 39,154`.
//!
//! A tile passes for a biome when it is at least `MIN_AWAY` tiles from `--from`, the 5 x 5 columns
//! sampled every 64 blocks over its middle 256 x 256 blocks (64 m) are all that biome, none is in a river or under water, and none but
//! the ice cap's is ice; when the shrine's 48 x 48 blocks round the centre vary by at most
//! `FLAT` blocks (`FLAT_STEEP` in the mountain and alpine biomes); and when no settlement's pad or blend comes within `CLEAR` blocks of the centre,
//! so the shrine moves no settlement. Of those, the tile nearest `--from` (the map wraps east to
//! west) is printed, with the centre's natural height.

use std::process::ExitCode;

use vox_core::biome;
use vox_core::planet::{Params, Planet, settlements};
use vox_core::terrain::TILE;

/// The most the shrine's ground may vary, in blocks: anywhere, and in the mountains.
const FLAT: i32 = 6;
const FLAT_STEEP: i32 = 24;
/// The nearest a waypoint may be, in tiles: nearer than a kilometre, walk.
const MIN_AWAY: f32 = 4.0;
/// How far from the centre no settlement may come, in blocks: the shrine's half-width and its blend.
const CLEAR: i32 = 64;

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(|(seed, size, from)| run(seed, size, from)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("waypoint_find: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Two whole numbers joined by `sep`.
fn pair(v: &str, sep: char, flag: &str) -> Result<[i32; 2], String> {
    let (a, b) = v.split_once(sep).ok_or(format!("{flag} {v}: expected two numbers joined by {sep}"))?;
    let num = |s: &str| s.parse::<i32>().map_err(|_| format!("{flag} {v}: not a whole number"));
    Ok([num(a)?, num(b)?])
}

/// The seed, size and starting tile; the defaults are 7, 200x200 and the landing tile (39, 154).
fn parse(args: impl IntoIterator<Item = String>) -> Result<(u64, [i32; 2], [i32; 2]), String> {
    let (mut seed, mut size, mut from) = (7u64, [200, 200], [39, 154]);
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let v = args.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--seed" => seed = v.parse().map_err(|_| format!("--seed {v}: not a whole number"))?,
            "--size" => size = pair(&v, 'x', "--size")?,
            "--from" => from = pair(&v, ',', "--from")?,
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok((seed, size, from))
}

/// Tiles between `a` and `b`, the shorter way round east to west.
fn distance(a: [i32; 2], b: [i32; 2], width: i32) -> f32 {
    let dx = (a[0] - b[0]).rem_euclid(width);
    let dx = dx.min(width - dx);
    ((dx * dx + (a[1] - b[1]).pow(2)) as f32).sqrt()
}

fn run(seed: u64, size: [i32; 2], from: [i32; 2]) -> Result<(), String> {
    let planet = Planet::new(seed, size, Params::default())?;
    let table = biome::table();
    let (ice_cap, mountain, alpine) = (table.id("ice_cap"), table.id("mountain"), table.id("alpine"));
    // the best tile so far for each biome: (distance, tile, centre height)
    let mut best: Vec<Option<(f32, [i32; 2], i32)>> = vec![None; table.biomes.len()];
    for j in 0..size[1] {
        for i in 0..size[0] {
            let (x, z) = (i * TILE, j * TILE);
            let centre = planet.natural_column(x, z);
            let b = centre.biome;
            let d = distance([i, j], from, size[0]);
            if d < MIN_AWAY || best[usize::from(b)].is_some_and(|(bd, _, _)| bd <= d) {
                continue;
            }
            let whole = (0..25).all(|k| {
                let c = planet.natural_column(x - 128 + 64 * (k % 5), z - 128 + 64 * (k / 5));
                c.biome == b && !c.river && c.water <= c.height && (!c.ice || Some(b) == ice_cap)
            });
            if !whole {
                continue;
            }
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            for k in 0..49 {
                let h = planet.natural_column(x - 24 + 8 * (k % 7), z - 24 + 8 * (k / 7)).height;
                lo = lo.min(h);
                hi = hi.max(h);
            }
            let steep = Some(b) == mountain || Some(b) == alpine;
            if hi - lo > if steep { FLAT_STEEP } else { FLAT } {
                continue;
            }
            let steps = 2 * CLEAR / 16 + 1;
            if (0..steps * steps).any(|k| settlements::in_settlement(&planet, x - CLEAR + 16 * (k % steps), z - CLEAR + 16 * (k / steps))) {
                continue;
            }
            best[usize::from(b)] = Some((d, [i, j], centre.height));
        }
    }
    println!("planet seed {seed}, {}x{} tiles, from tile ({},{})", size[0], size[1], from[0], from[1]);
    println!("biome          tile         tiles away  height");
    for (id, b) in best.iter().enumerate() {
        let name = &table.biomes[id].id;
        match b {
            Some((d, t, h)) => println!("{name:<14} ({:>3},{:>3})   {d:>8.1}  {h:>6}", t[0], t[1]),
            None => println!("{name:<14} none"),
        }
    }
    Ok(())
}
