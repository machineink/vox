//! Light for a planet tile as it is made (docs/design/light.md, section 2.3, "At generation"): the
//! sky pass and the block pass of `vox_core::light` over every chunk of a tile's bounds, with the
//! two closures the server builds from its palette. The passes are pure; the caller decides which
//! thread runs them, and a tile must be lit before it is stored or sent.
//!
//! Deliberately not wired in (ruled by the supervisor on vox-lo1.14). `WorldState::open` makes a
//! planet tile's ground, and open runs synchronously in `Server::start`, before the listener binds
//! (main.rs). A pass there would delay the first connection by the whole tile: 1,024 blocks across
//! is 32 x 32 chunks in plan (CHUNK 32), times the tile's height. Bead vox-lo1.13 wires this through
//! the background pre-pass with its per-tick budget. Until then only the tests call it, which is why
//! dead code is allowed outside tests; vox-lo1.13 removes that allowance when it adds the call.

#![cfg_attr(not(test), allow(dead_code))]

use std::collections::HashMap;
use vox_core::light::{LightMap, block_pass, sky_pass};
use vox_core::world::{CHUNK, ChunkKey, World};

/// Every chunk key whose cells lie in `world.bounds`. A chunk with no blocks stored still needs
/// light: open air above the ground is a sky column of 15, and it is not in the world's chunks.
fn chunks_in_bounds(world: &World) -> Vec<ChunkKey> {
    let b = world.bounds;
    let span = |lo: i32, hi: i32| lo.div_euclid(CHUNK)..=hi.saturating_sub(1).div_euclid(CHUNK);
    let (xs, ys, zs) = (span(b.lo[0], b.hi[0]), span(b.lo[1], b.hi[1]), span(b.lo[2], b.hi[2]));
    let mut keys = Vec::new();
    for z in zs {
        for y in ys.clone() {
            for x in xs.clone() {
                keys.push(ChunkKey([x, y, z]));
            }
        }
    }
    keys
}

/// The light of every chunk in the world's bounds: the sky pass, then the block pass over the same
/// chunks. `solid` says which block ids stop light (`vox_core::light`); `emit` gives each id's
/// block light, 0 to 15. The same result as calling the two passes by hand over the same chunks,
/// which is what the test checks.
pub fn light_tile(world: &World, solid: &dyn Fn(u16) -> bool, emit: &dyn Fn(u16) -> u8) -> LightMap {
    let keys = chunks_in_bounds(world);
    let mut out = LightMap::default();
    sky_pass(world, solid, &keys, &mut out);
    block_pass(world, emit, solid, &keys, &mut out);
    out
}

/// The block light each palette block gives off, by block id: `[id]` for id 1 to `names.len()`,
/// and 0 at `[0]` (air). The strength is the block's `glow` in `data/blocks.json` (the same number
/// the far field's colour table keeps as its alpha, `vox-world::blocks::block_colours_with`),
/// rounded to the nearest whole level and held to 0 to 15, the light's range. A block with no
/// `glow`, or with a `glow` that is not a number, gives none.
///
/// `rules_json` and `pack_defs` are read as `sim::Rules::from_palette_with` reads them: a name
/// with no entry of its own takes its shape base's (a stair of a lamp glows as the lamp does).
pub fn emit_table(names: &[String], rules_json: Option<&str>, pack_defs: &[serde_json::Value]) -> Vec<u8> {
    let parsed: Option<serde_json::Value> = rules_json.and_then(|t| serde_json::from_str(t).ok());
    let base: &[serde_json::Value] = parsed
        .as_ref()
        .and_then(|v| v.get("blocks"))
        .and_then(|b| b.as_array())
        .map_or(&[], |a| a.as_slice());
    // the first entry with a name wins, as the palette's own reader takes it
    let mut by_name: HashMap<&str, &serde_json::Value> = HashMap::new();
    for b in base.iter().chain(pack_defs) {
        if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
            by_name.entry(name).or_insert(b);
        }
    }
    let bases: Vec<String> = by_name.keys().map(|k| (*k).to_string()).collect();
    let mut out = vec![0u8; names.len() + 1];
    for (i, name) in names.iter().enumerate() {
        let base = if by_name.contains_key(name.as_str()) {
            name.as_str()
        } else {
            vox_core::shape::base_of_any(name, &bases).unwrap_or(name.as_str())
        };
        let glow = by_name.get(base).and_then(|e| e.get("glow")).and_then(|g| g.as_f64()).unwrap_or(0.0);
        // a NaN or infinite glow is no light (`clamp` alone would keep a NaN)
        out[i + 1] = if glow.is_finite() { glow.round().clamp(0.0, 15.0) as u8 } else { 0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::world::{Bounds, Cell};

    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

    const STONE: u16 = 1;
    const LAMP: u16 = 2;
    const GLASS: u16 = 3;

    /// A small world of 2 x 2 x 2 chunks: a stone floor under y = 0, a lamp in the air (or none), a
    /// glass block (clear, so it does not stop light) and a stone roof over one column.
    fn small_world(lamp: bool) -> World {
        let mut w = World::new(Bounds { lo: [0, -32, 0], hi: [64, 32, 64] }, 3);
        for x in 0..64 {
            for z in 0..64 {
                for y in -32..0 {
                    w.set([x, y, z], STONE);
                }
            }
        }
        if lamp {
            w.set([10, 5, 10], LAMP);
        }
        w.set([20, 0, 20], GLASS);
        for y in 10..12 {
            w.set([40, y, 40], STONE);
        }
        w
    }

    fn keys() -> Vec<ChunkKey> {
        let mut k = Vec::new();
        for z in 0..2 {
            for y in -1..1 {
                for x in 0..2 {
                    k.push(ChunkKey([x, y, z]));
                }
            }
        }
        k
    }

    /// The local index of a cell in its chunk, as `vox_core::world` numbers them.
    fn local(c: Cell) -> u16 {
        let l = |v: i32| v.rem_euclid(CHUNK) as u16;
        (l(c[1]) * CHUNK as u16 + l(c[2])) * CHUNK as u16 + l(c[0])
    }

    fn at(map: &LightMap, c: Cell) -> (u8, u8) {
        map.get(ChunkKey::of(c)).expect("a chunk in the bounds is lit").get(local(c))
    }

    #[test]
    fn light_tile_light_equals_the_full_passes_over_the_same_blocks() {
        let world = small_world(true);
        let solid = |id: u16| id == STONE;
        let emit = |id: u16| if id == LAMP { 9 } else { 0 };
        let tile = light_tile(&world, &solid, &emit);

        // the same two passes by hand, over the same chunks
        let mut full = LightMap::default();
        sky_pass(&world, &solid, &keys(), &mut full);
        block_pass(&world, &emit, &solid, &keys(), &mut full);
        for k in keys() {
            assert_eq!(tile.get(k), full.get(k), "chunk {k:?} differs from the full passes");
        }
        assert_eq!(tile.len(), keys().len(), "every chunk of the bounds is lit, stored or not");

        // the lamp lights its neighbour at 8, and open air above the floor is full daylight
        assert_eq!(at(&tile, [10, 5, 10]).1, 9);
        assert_eq!(at(&tile, [11, 5, 10]).1, 8);
        assert_eq!(at(&tile, [10, 20, 10]).0, 15, "open sky over a column with no roof");
        // the roof blocks the sky, and the open air beside it lights the cell under it, one step down
        assert_eq!(at(&tile, [40, 10, 40]).0, 0, "the roof cuts the sky");
        assert_eq!(at(&tile, [40, 9, 40]).0, 14, "under the roof, one step from the open air beside it");
        assert_eq!(at(&tile, [40, 12, 40]).0, 15, "above the roof");
    }

    #[test]
    fn light_tile_without_emitters_has_no_block_light_anywhere() {
        let world = small_world(false);
        let solid = |id: u16| id == STONE;
        let emit = |_: u16| 0u8;
        let tile = light_tile(&world, &solid, &emit);
        for k in keys() {
            let l = tile.get(k).expect("a chunk in the bounds is lit");
            for i in 0..(CHUNK * CHUNK * CHUNK) as u16 {
                assert_eq!(l.get(i).1, 0, "block light in chunk {k:?} at cell {i}");
            }
        }
    }

    #[test]
    fn emit_table_reads_glow_from_the_real_block_file() {
        let names = vox_core::palette_names(BLOCKS).unwrap();
        let table = emit_table(&names, Some(BLOCKS), &[]);
        assert_eq!(table.len(), names.len() + 1);
        assert_eq!(table[0], 0, "air never glows");
        let of = |name: &str| table[names.iter().position(|n| n == name).unwrap() + 1];
        // data/blocks.json: lamp "glow": 6.0, magma 7.0, stone has none
        assert_eq!(of("lamp"), 6);
        assert_eq!(of("magma"), 7);
        assert_eq!(of("stone"), 0);
    }

    #[test]
    fn emit_table_rounds_and_clamps_glow_into_a_nibble() {
        let json = r#"{"blocks":[
            {"name":"dim","glow":2.4},
            {"name":"half","glow":2.5},
            {"name":"bright","glow":40.0},
            {"name":"bad","glow":"lots"},
            {"name":"negative","glow":-3.0},
            {"name":"plain"}
        ]}"#;
        let names: Vec<String> = ["dim", "half", "bright", "bad", "negative", "plain", "unknown"].map(String::from).to_vec();
        assert_eq!(emit_table(&names, Some(json), &[]), vec![0, 2, 3, 15, 0, 0, 0, 0]);
    }
}
