//! Lists the settlement sites of the planet's tiles near the landing tile, for a witness to visit
//! (`docs/design/planet-settlements.md`, "As seen"). It plans the sites as the server does: the
//! home planet's seed, size and numbers from `data/worlds/home/planet.ron` (the landing tile is
//! legacy, and `settlement_permille` is 1000). It prints each site's tile, kind, footprint centre
//! in the tile's local blocks, and pad level, then the first few of each kind.
//!
//! Run it with `cargo run -q -p vox-core --example settlement_find`. It takes no flags. It prints
//! and writes nothing else.
//!
//! Coordinates. A site's footprint is in map blocks (`Site::min` and `Site::max`). A tile `[i, j]`
//! covers `i * TILE - 512 .. i * TILE + 512` in x, and the same in z. So the tile-local centre is
//! the footprint centre minus `i * TILE` and `j * TILE`: the x and z a witness's `goto` or `land`
//! takes on that tile (the tile's centre is 0 0). `pad_y` is in map blocks, as `Site::pad_y` says.
//! Only the planet's ground and water are read; the world folder's places are not laid here, so a
//! site near a place may differ from what the served planet shows.

use std::process::ExitCode;

use vox_core::planet::settlements::{Kind, Site, plan};
use vox_core::planet::{Params, Planet};
use vox_core::terrain::TILE;

/// The landing tile, the yard in `data/worlds/home`.
const LANDING: [i32; 2] = [39, 154];
/// The search reaches this many tiles each way from the landing tile.
const REACH: i32 = 3;
/// The planet's seed and size, as `data/worlds/home` gives them.
const SEED: u64 = 7;
const SIZE: [i32; 2] = [200, 200];
/// How many sites of each kind are printed.
const FIRST: usize = 3;

/// The kinds in the order they are printed.
const KINDS: [(Kind, &str); 4] = [
    (Kind::House, "house"),
    (Kind::Well, "well"),
    (Kind::Cabin, "cabin"),
    (Kind::Ruin, "ruin"),
];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("settlement_find: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    // The served planet lists the landing tile as legacy, and turns settlements on at the design's
    // density (data/worlds/home/planet.ron). Without either, no site would be planned.
    let params = Params {
        legacy: vec![LANDING],
        settlement_permille: 1000,
        ..Params::default()
    };
    let planet = Planet::new(SEED, SIZE, params)?;

    let mut sites: Vec<Site> = Vec::new();
    for j in (LANDING[1] - REACH)..=(LANDING[1] + REACH) {
        for i in (LANDING[0] - REACH)..=(LANDING[0] + REACH) {
            sites.extend(plan(&planet, [i, j]));
        }
    }

    println!(
        "settlement sites on tiles {}..={} x {}..={} (landing tile {},{}), seed {SEED}, {} sites",
        LANDING[0] - REACH,
        LANDING[0] + REACH,
        LANDING[1] - REACH,
        LANDING[1] + REACH,
        LANDING[0],
        LANDING[1],
        sites.len()
    );
    for (kind, name) in KINDS {
        println!("  {name}: {}", sites.iter().filter(|s| s.kind == kind).count());
    }

    for (kind, name) in KINDS {
        println!("first {FIRST} {name}s:");
        for s in sites.iter().filter(|s| s.kind == kind).take(FIRST) {
            println!("{}", line(s));
        }
    }
    Ok(())
}

/// One site as a line: its tile, the tile id a witness starts in, its centre in tile-local
/// blocks, its size, its pad level and its door side.
fn line(s: &Site) -> String {
    let [i, j] = s.tile;
    let cx = (s.min[0] + s.max[0]) / 2 - i * TILE;
    let cz = (s.min[1] + s.max[1]) / 2 - j * TILE;
    let w = s.max[0] - s.min[0];
    let d = s.max[1] - s.min[1];
    format!(
        "  atlas-home-{i}-{j}  {:?}  local x {cx} z {cz}  footprint {w}x{d}  pad_y {}  door {}",
        s.kind, s.pad_y, s.door
    )
}
