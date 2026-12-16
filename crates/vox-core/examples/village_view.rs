//! Draws a tile of Home from above under generator 3 and under generator 5, side by side, for the
//! settlement planner's before and after (`docs/design/world-generators.md`, step 8). It plans
//! with Home's numbers (seed 7, 200 by 200 tiles, the landing tile legacy, settlements full) and
//! no template pools, so the buildings are the city generator's procedural ones.
//!
//! `cargo run --release -p vox-core --example village_view -- <i> <j> <out.ppm>` draws tile `[i, j]`.
//! `cargo run --release -p vox-core --example village_view -- find` lists the sampled tiles that
//! take a village or a town under generator 5. Colours are made from the block's name and the
//! height, so the picture shows the pads, roads and buildings, not the textures.

use std::collections::HashMap;
use vox_core::generator::TemplatePools;
use vox_core::planet::{Params, Planet};
use vox_core::terrain::TILE;
use vox_core::world::{CHUNK, Chunk, ChunkKey};

/// Blocks to a pixel.
const STEP: i32 = 2;

fn home(generator: u16, palette_skip: bool) -> Planet {
    let _ = palette_skip;
    let params = Params {
        generator,
        legacy: vec![[39, 154]],
        settlement_permille: 1000,
        ..Params::default()
    };
    let mut p = Planet::new(7, [200, 200], params).expect("home's size");
    p.set_sites(&TemplatePools::default());
    p
}

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string("data/blocks.json").expect("run from the repository root");
    let v: serde_json::Value = serde_json::from_str(&text).expect("blocks.json reads");
    let mut names = vec!["water".to_string(), "snow".to_string()];
    names.extend(
        v["blocks"]
            .as_array()
            .expect("blocks")
            .iter()
            .filter_map(|b| b["name"].as_str().map(str::to_string)),
    );
    names
}

fn colour(name: &str, shade: i32) -> [u8; 3] {
    let h = name.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let base = match name {
        "grass" => [96, 150, 70],
        "water" => [50, 90, 170],
        "gravel" => [190, 180, 160],
        "cobblestone" => [140, 140, 150],
        "planks" => [170, 125, 80],
        "bricks" => [170, 70, 55],
        _ => [
            90 + (h & 0x3f) as i32,
            90 + ((h >> 8) & 0x3f) as i32,
            90 + ((h >> 16) & 0x3f) as i32,
        ],
    };
    let k = 100 + shade.clamp(-40, 40);
    [0, 1, 2].map(|i| ((base[i] * k / 100).clamp(0, 255)) as u8)
}

/// The tile as a `side` by `side` picture, top down: the topmost block of each column.
fn draw(p: &Planet, tile: [i32; 2], palette: &[String]) -> (usize, Vec<u8>) {
    let side = (TILE / STEP) as usize;
    let mut chunks: HashMap<[i32; 3], Chunk> = HashMap::new();
    let mut img = vec![0u8; side * side * 3];
    let half = CHUNK / 2;
    let _ = half;
    for pz in 0..side {
        for px in 0..side {
            let (lx, lz) = (px as i32 * STEP - TILE / 2, pz as i32 * STEP - TILE / 2);
            let (mx, mz) = (tile[0] * TILE + lx, tile[1] * TILE + lz);
            let col = p.column(mx, mz);
            let top = col.height.max(col.water);
            let (kx, kz) = (lx.div_euclid(CHUNK), lz.div_euclid(CHUNK));
            let mut found = None;
            // from well above the ground (a roof) down to the ground
            for y in (col.height - 2..=col.height + 40).rev() {
                let key = [kx, y.div_euclid(CHUNK), kz];
                let chunk = chunks
                    .entry(key)
                    .or_insert_with(|| p.chunk(tile, ChunkKey(key), palette));
                let id = chunk.get([
                    lx.rem_euclid(CHUNK),
                    y.rem_euclid(CHUNK),
                    lz.rem_euclid(CHUNK),
                ]);
                if id != 0 {
                    found = Some((id, y));
                    break;
                }
            }
            let rgb = match found {
                Some((id, y)) => colour(
                    palette.get(usize::from(id) - 1).map_or("", |s| s.as_str()),
                    (y - top) * 3 + (y - 120) / 2,
                ),
                None => colour("water", 0),
            };
            let o = (pz * side + px) * 3;
            img[o..o + 3].copy_from_slice(&rgb);
        }
    }
    (side, img)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let five = home(5, false);
    if args.first().map(String::as_str) == Some("find") {
        for b in 0..20 {
            for a in 0..20 {
                let t = [5 + 10 * a, 10 + 9 * b];
                for v in five.villages_on(t) {
                    println!(
                        "{t:?} {} {:?}..{:?} level {}",
                        v.role, v.min, v.max, v.level
                    );
                }
            }
        }
        return;
    }
    let tile = [args[0].parse().expect("i"), args[1].parse().expect("j")];
    let palette = palette();
    let three = home(3, false);
    let (side, a) = draw(&three, tile, &palette);
    let (_, b) = draw(&five, tile, &palette);
    // generator 3 on the left, generator 5 on the right, a white line between
    let w = side * 2 + 4;
    let mut out = vec![255u8; w * side * 3];
    for z in 0..side {
        out[z * w * 3..z * w * 3 + side * 3].copy_from_slice(&a[z * side * 3..(z + 1) * side * 3]);
        out[(z * w + side + 4) * 3..(z * w + w) * 3]
            .copy_from_slice(&b[z * side * 3..(z + 1) * side * 3]);
    }
    let mut ppm = format!("P6\n{w} {side}\n255\n").into_bytes();
    ppm.extend(out);
    std::fs::write(&args[2], ppm).expect("write the picture");
}
