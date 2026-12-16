//! Lists, for each land biome, the tile nearest the landing tile where a waypoint shrine can stand
//! (docs/design/waypoints.md, "On the planet"). It prints and writes nothing: a person reads the
//! list and writes the places into `data/worlds/home/world.ron`.
//!
//! Run it with `cargo run --release -p vox-core --example waypoint_find -- --seed 7 --size 200x200 --from 39,154`.
//! For a planet other than Home, `--params JSON` gives its numbers (the fields of `planet.ron`, as
//! `planet_landing` takes them), and `--sectors N` splits the map round `--from` into N wedges and
//! picks a tile per biome in each, so a planet of one or two biomes still gets shrines spread out;
//! `--min-away N` (tiles, at least 4) keeps them further out.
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

/// What the command line asks for.
struct Opts {
    seed: u64,
    size: [i32; 2],
    from: [i32; 2],
    params: Params,
    sectors: i32,
    min_away: f32,
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(run) {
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

/// The flags; the defaults are Home's: seed 7, 200x200, the landing tile (39, 154), its numbers, one sector.
fn parse(args: impl IntoIterator<Item = String>) -> Result<Opts, String> {
    let mut o = Opts { seed: 7, size: [200, 200], from: [39, 154], params: Params::default(), sectors: 1, min_away: MIN_AWAY };
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let v = args.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--seed" => o.seed = v.parse().map_err(|_| format!("--seed {v}: not a whole number"))?,
            "--size" => o.size = pair(&v, 'x', "--size")?,
            "--from" => o.from = pair(&v, ',', "--from")?,
            "--params" => o.params = serde_json::from_str(&v).map_err(|e| format!("--params: {e}"))?,
            "--sectors" => o.sectors = v.parse().ok().filter(|n| (1..=16).contains(n)).ok_or(format!("--sectors {v}: 1 to 16"))?,
            "--min-away" => o.min_away = v.parse().ok().filter(|n: &f32| *n >= MIN_AWAY).ok_or(format!("--min-away {v}: {MIN_AWAY} tiles or more"))?,
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(o)
}

/// Which of `n` equal wedges round `from` the tile `t` lies in, the map wrapping east to west.
fn sector(t: [i32; 2], from: [i32; 2], width: i32, n: i32) -> usize {
    let dx = (t[0] - from[0]).rem_euclid(width);
    let dx = if dx > width / 2 { dx - width } else { dx };
    let a = (t[1] - from[1]) as f32;
    let turn = (a.atan2(dx as f32) / std::f32::consts::TAU).rem_euclid(1.0);
    ((turn * n as f32) as i32).clamp(0, n - 1) as usize
}

/// Tiles between `a` and `b`, the shorter way round east to west.
fn distance(a: [i32; 2], b: [i32; 2], width: i32) -> f32 {
    let dx = (a[0] - b[0]).rem_euclid(width);
    let dx = dx.min(width - dx);
    ((dx * dx + (a[1] - b[1]).pow(2)) as f32).sqrt()
}

fn run(o: Opts) -> Result<(), String> {
    let Opts { seed, size, from, params, sectors, min_away } = o;
    let planet = Planet::new(seed, size, params)?;
    let table = biome::table();
    let (ice_cap, mountain, alpine) = (table.id("ice_cap"), table.id("mountain"), table.id("alpine"));
    // the best tile so far for each biome in each sector: (distance, tile, centre height)
    let per = sectors as usize;
    let mut best: Vec<Option<(f32, [i32; 2], i32)>> = vec![None; table.biomes.len() * per];
    for j in 0..size[1] {
        for i in 0..size[0] {
            let (x, z) = (i * TILE, j * TILE);
            let centre = planet.natural_column(x, z);
            let b = centre.biome;
            let d = distance([i, j], from, size[0]);
            let slot = usize::from(b) * per + sector([i, j], from, size[0], sectors);
            if d < min_away || best[slot].is_some_and(|(bd, _, _)| bd <= d) {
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
            best[slot] = Some((d, [i, j], centre.height));
        }
    }
    println!("planet seed {seed}, {}x{} tiles, from tile ({},{})", size[0], size[1], from[0], from[1]);
    println!("biome          sector  tile         tiles away  height");
    for (k, b) in best.iter().enumerate() {
        let (name, sec) = (&table.biomes[k / per].id, k % per);
        match b {
            Some((d, t, h)) => println!("{name:<14} {sec:>6}  ({:>3},{:>3})   {d:>8.1}  {h:>6}", t[0], t[1]),
            // a biome the planet has none of, in no sector, is left out when there are sectors
            None if per == 1 => println!("{name:<14} {sec:>6}  none"),
            None => {}
        }
    }
    Ok(())
}
