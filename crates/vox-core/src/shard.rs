//! Which shard (one `vox-host` process) holds a planet's tile: a pure function, the same here and in
//! the edge Worker (`apps/edge/src/shard.ts`). Both read the same landing tiles
//! (`data/shards.json`) and are checked against the same cases (`data/shard_vectors.json`).
//!
//! A tile id is `atlas-<name>-<i>-<j>`. With `region > 0` the tile's region is its
//! `(i / region, j / region)`; a planet's landing tile's region lives on shard 0, and every other
//! region is placed by FNV-1a of `"<name>:<ri>:<rj>"`, modulo the shard count. With `region == 0` a
//! region is the whole planet, placed by FNV-1a of `"<name>"` (landing tile included), so no tile has
//! a neighbour on another shard. A planet's aliases (its port, such as `7781`, and its name, `home`:
//! the `aliases` of `data/shards.json`) go where its landing tile goes, since the host resolves them
//! to it. Anything else that is not a canonical tile id (`limbo`, `sea`, a dungeon instance, a
//! session) is shard 0.

use std::sync::OnceLock;

/// The landing tiles, `data/shards.json`: each planet's name and its landing tile's `[i, j]`.
const SHARDS_JSON: &str = include_str!("../../../data/shards.json");

/// Which shard holds the world `id`, out of `shards`, with regions `region` tiles on a side.
///
/// Shard 0 when `shards <= 1`, and for anything that is neither a tile id nor a planet's alias. A
/// planet's alias is placed as its landing tile. With `region == 0` a tile is placed by its planet's
/// name; otherwise a tile whose region holds its planet's landing tile is on shard 0, and any other by
/// the FNV-1a hash of its region's key, modulo `shards`.
pub fn shard_of(id: &str, shards: u32, region: u32) -> u32 {
    if shards <= 1 {
        return 0;
    }
    if let Some(at) = alias_of(id).and_then(|planet| landing_of(planet).map(|at| (planet, at))) {
        return place(at.0, at.1[0], at.1[1], shards, region);
    }
    let Some((name, i, j)) = parse_tile(id) else {
        return 0;
    };
    place(name, i, j, shards, region)
}

/// The shard of tile `(i, j)` of planet `name` (see [`shard_of`]).
fn place(name: &str, i: u32, j: u32, shards: u32, region: u32) -> u32 {
    if region == 0 {
        return fnv1a32(name.as_bytes()) % shards;
    }
    let here = region_of([i, j], region);
    if landing_of(name).is_some_and(|at| region_of(at, region) == here) {
        return 0;
    }
    fnv1a32(format!("{name}:{}:{}", here.0, here.1).as_bytes()) % shards
}

/// The planet a world alias stands for (`data/shards.json`'s `aliases`), if `id` is one.
fn alias_of(id: &str) -> Option<&'static str> {
    static ALIASES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALIASES
        .get_or_init(|| parse_aliases(SHARDS_JSON))
        .iter()
        .find(|(a, _)| a == id)
        .map(|(_, p)| p.as_str())
}

/// The `aliases` table of `data/shards.json`; empty if it does not parse (the tests catch that).
fn parse_aliases(text: &str) -> Vec<(String, String)> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(table) = value.get("aliases").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    table.iter().filter_map(|(a, p)| Some((a.clone(), p.as_str()?.to_string()))).collect()
}

/// The region `(i / region, j / region)` of a tile (`(0, 0)` for `region == 0`, never asked).
fn region_of(at: [u32; 2], region: u32) -> (u32, u32) {
    // checked_div is None exactly when region is 0, which is the whole planet.
    match (at[0].checked_div(region), at[1].checked_div(region)) {
        (Some(ri), Some(rj)) => (ri, rj),
        _ => (0, 0),
    }
}

/// A planet's landing tile, from `data/shards.json`, if it has one.
fn landing_of(name: &str) -> Option<[u32; 2]> {
    static LANDING: OnceLock<Vec<(String, [u32; 2])>> = OnceLock::new();
    LANDING
        .get_or_init(|| parse_landing(SHARDS_JSON))
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, at)| *at)
}

/// The `landing` table of `data/shards.json`. A table that does not parse is empty, which the
/// tests catch (they check the file's own four planets are there).
fn parse_landing(text: &str) -> Vec<(String, [u32; 2])> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(table) = value.get("landing").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    table
        .iter()
        .filter_map(|(name, at)| {
            let at = at.as_array()?;
            let i = u32::try_from(at.first()?.as_u64()?).ok()?;
            let j = u32::try_from(at.get(1)?.as_u64()?).ok()?;
            Some((name.clone(), [i, j]))
        })
        .collect()
}

/// The name and `(i, j)` of a canonical tile id, `atlas-<name>-<i>-<j>`. The name is `[a-z0-9]+`.
fn parse_tile(id: &str) -> Option<(&str, u32, u32)> {
    let mut parts = id.split('-');
    if parts.next()? != "atlas" {
        return None;
    }
    let name = parts.next()?;
    let i = parse_index(parts.next()?)?;
    let j = parse_index(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    plain.then_some((name, i, j))
}

/// A tile index: decimal digits only, no sign, no leading zero (so one tile has one id), within u32.
fn parse_index(s: &str) -> Option<u32> {
    let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits || (s.len() > 1 && s.starts_with('0')) {
        return None;
    }
    s.parse::<u32>().ok()
}

/// FNV-1a, 32-bit: the hash the Worker computes with `Math.imul`, byte for byte.
fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: &str = include_str!("../../../data/shard_vectors.json");

    #[test]
    fn one_shard_or_none_is_shard_zero() {
        assert_eq!(shard_of("atlas-ember-3-3", 0, 16), 0);
        assert_eq!(shard_of("atlas-ember-3-3", 1, 16), 0);
    }

    #[test]
    fn non_tiles_are_shard_zero() {
        for id in ["limbo", "sea", "orbit", "7780", "7783", "atlas-home-1", "atlas-home--1-2"] {
            assert_eq!(shard_of(id, 4, 16), 0, "{id}");
        }
    }

    #[test]
    fn only_canonical_tile_ids_parse() {
        assert_eq!(parse_tile("atlas-home-39-154"), Some(("home", 39, 154)));
        assert_eq!(parse_tile("atlas-h2-0-0"), Some(("h2", 0, 0)));
        assert_eq!(parse_tile("atlas-home-4294967295-0"), Some(("home", 4_294_967_295, 0)));
        for bad in [
            "atlas-home-4294967296-0",
            "atlas-home-99999999999-1",
            "atlas-home-+1-0",
            "atlas-home-01-0",
            "atlas-home--1-2",
            "atlas-Home-1-2",
            "atlas-home-1-2-",
            "atlas--1-2",
            "atlas-home-1",
            "atlas-home-1-",
            "atlas-home-a-2",
            "xatlas-home-1-2",
            "",
        ] {
            assert_eq!(parse_tile(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_landing_table_has_the_four_planets() {
        let mut names: Vec<String> = parse_landing(SHARDS_JSON).into_iter().map(|(n, _)| n).collect();
        names.sort();
        assert_eq!(names, ["ember", "home", "lumen", "moon"]);
        assert_eq!(landing_of("home"), Some([39, 154]));
    }

    #[test]
    fn a_landing_region_is_shard_zero() {
        // home's landing tile is (39, 154); with 16-tile regions its region is (2, 9).
        assert_eq!(shard_of("atlas-home-39-154", 4, 16), 0);
        assert_eq!(shard_of("atlas-home-32-144", 4, 16), 0);
        assert_eq!(shard_of("atlas-home-47-159", 4, 16), 0);
    }

    #[test]
    fn region_zero_is_the_whole_planet() {
        for s in [2, 3, 4] {
            let home = shard_of("atlas-home-39-154", s, 0);
            assert_eq!(shard_of("atlas-home-1-2", s, 0), home);
            assert_eq!(shard_of("7781", s, 0), home, "the alias goes with its landing tile");
            assert_eq!(shard_of("home", s, 0), home);
            assert_eq!(shard_of("atlas-earth-1-2", s, 0), shard_of("atlas-earth-9-9", s, 0));
        }
    }

    #[test]
    fn aliases_go_with_their_landing_tile() {
        for (alias, tile) in [("7781", "atlas-home-39-154"), ("ember", "atlas-ember-51-25"), ("7785", "atlas-lumen-29-22"), ("moon", "atlas-moon-0-19")] {
            for region in [0, 4, 16] {
                assert_eq!(shard_of(alias, 4, region), shard_of(tile, 4, region), "{alias} {region}");
            }
        }
    }

    #[test]
    fn fnv1a_matches_its_published_values() {
        // The 32-bit FNV-1a test values: "" and "a".
        assert_eq!(fnv1a32(b""), 0x811c_9dc5);
        assert_eq!(fnv1a32(b"a"), 0xe40c_292c);
    }

    #[test]
    fn every_shared_vector_holds() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(VECTORS).expect("data/shard_vectors.json parses");
        assert!(cases.len() >= 20, "at least 20 vectors, found {}", cases.len());
        for case in &cases {
            let id = case["id"].as_str().expect("id");
            let shards = u32::try_from(case["shards"].as_u64().expect("shards")).expect("u32");
            let region = u32::try_from(case["region"].as_u64().expect("region")).expect("u32");
            let want = u32::try_from(case["shard"].as_u64().expect("shard")).expect("u32");
            assert_eq!(shard_of(id, shards, region), want, "{id} shards={shards} region={region}");
        }
    }
}
