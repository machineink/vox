use super::*;
use std::cell::Cell;

const SIZE: [i32; 2] = [4, 2];
/// tile [2,0,0] holds chunks x 64..96 (blocks 2048..3072) and so the chunk [64,0,0]
const TILE: TileKey = [2, 0, 0];
const AT: ChunkKey = ChunkKey([64, 0, 0]);
/// the identity and the world's tile on the planet (`at`) the tests key by
const ID: u128 = 1;
const FRAME: [i32; 2] = [0, 0];

/// A chunk of ground at y = 0, as `flat_chunk` makes it in the field's tests.
fn ground() -> Chunk {
    let mut c = Chunk::default();
    let o = AT.origin();
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            c.set([o[0] + x, 0, o[2] + z], 1);
        }
    }
    c
}

/// The encodings of tile `key` with `chunk` at [`AT`] (air where there is none).
fn made(key: TileKey, chunk: Option<&Chunk>) -> Encodings {
    let tile = Tile::build(key, |k| chunk.filter(|_| k == AT), -2..=5, &Classes::all_solid());
    encode_tile(&tile)
}

/// What a world does for one far tile: asks the cache under `key` (None when an edit lies under
/// the tile), and on a miss builds it and stores it under `key`. `builds` counts the builds.
fn ask(cache: &FarCache, key: Option<CacheKey>, builds: &Cell<u32>, chunk: Option<&Chunk>) -> Encodings {
    if let Some(k) = &key
        && let Some(hit) = cache.get(k)
    {
        return (*hit).clone();
    }
    builds.set(builds.get() + 1);
    let made = made(TILE, chunk);
    if let Some(k) = key {
        cache.put(k, made.clone());
    }
    made
}

fn sized(bytes: usize) -> Encodings {
    Encodings { empty: false, depths: vec![vec![0; bytes]] }
}

#[test]
fn two_worlds_sharing_the_host_cache_build_a_tile_once_per_key() {
    let cache = FarCache::host();
    let other = cache.clone();
    assert!(cache.same_as(&other), "the two worlds hold one cache");
    let c = ground();
    let builds = Cell::new(0);
    let key = |seed| CacheKey::new(seed, SIZE, ID, FRAME, TILE, []);

    let first = ask(&cache, key(7), &builds, Some(&c));
    let second = ask(&other, key(7), &builds, Some(&c));
    assert_eq!(builds.get(), 1, "the second world is served from the cache");
    assert_eq!(first.depths, second.depths);

    ask(&cache, key(8), &builds, Some(&c));
    assert_eq!(builds.get(), 2, "another planet's seed is another entry");
    ask(&cache, CacheKey::new(7, SIZE, ID, FRAME, [2, 0, 1], []), &builds, Some(&c));
    assert_eq!(builds.get(), 3, "another tile of the same planet is another entry");
}

#[test]
fn the_least_recently_used_entry_goes_first_past_the_cap() {
    let cache = FarCache::new(250);
    let key = |t: i32| CacheKey::new(1, SIZE, ID, FRAME, [t, 0, 0], []).unwrap();
    cache.put(key(0), sized(100));
    cache.put(key(1), sized(100));
    assert!(cache.get(&key(0)).is_some(), "0 is used now, so 1 is the oldest");
    cache.put(key(2), sized(100));
    assert_eq!(cache.bytes(), 200, "300 would pass the cap: one entry went");
    assert!(cache.get(&key(1)).is_none(), "1 was evicted");
    assert!(cache.get(&key(0)).is_some() && cache.get(&key(2)).is_some());

    cache.put(key(3), sized(251));
    assert!(cache.get(&key(3)).is_none(), "an entry past the whole cap is not held");
    assert_eq!(cache.bytes(), 200);
}

#[test]
fn an_edit_under_a_tile_keeps_it_out_of_the_cache() {
    assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [AT]).is_none(), "a chunk inside the tile");
    assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [ChunkKey([96, 0, 0])]).is_some(), "the next tile's chunk is not under it");
    assert!(CacheKey::new(7, SIZE, ID, FRAME, TILE, [ChunkKey([63, 0, 0])]).is_some(), "the chunk before it is not under it");

    let cache = FarCache::host();
    let builds = Cell::new(0);
    let pure = CacheKey::new(7, SIZE, ID, FRAME, TILE, []).unwrap();
    let ground_only = ask(&cache, Some(pure.clone()), &builds, Some(&ground()));
    assert_eq!(builds.get(), 1);

    // the same tile with an edit in it: its world builds its own, and the cache is not read or written
    // a whole layer, so the edit shows at every depth (one voxel can vanish in the coarser encodings)
    let mut edited = ground();
    let o = AT.origin();
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            edited.set([o[0] + x, 3, o[2] + z], 2);
        }
    }
    let own = ask(&cache, CacheKey::new(7, SIZE, ID, FRAME, TILE, [AT]), &builds, Some(&edited));
    assert_eq!(builds.get(), 2, "the edited tile was built, not served");
    assert_ne!(own.depths, ground_only.depths, "it carries the edit");
    let still = cache.get(&pure).expect("the pure entry is still held");
    assert_eq!(still.depths, ground_only.depths, "the edit did not replace it");
}

#[test]
fn a_tile_is_keyed_by_its_planet_tile_not_by_its_own_key() {
    // the same tile key [0,0,0] seen from worlds on other tiles: other ground, so another key
    let seen = |frame: [i32; 2]| CacheKey::new(7, SIZE, ID, frame, [0, 0, 0], []).unwrap();
    assert_ne!(seen([0, 0]), seen([1, 0]), "a world one planet tile east has other ground");
    assert_ne!(seen([0, 0]), seen([0, 1]), "a world one row south has other ground");
    assert_eq!(seen([0, 0]), seen([SIZE[0], 0]), "a lap of the map east is the same ground");
    // the same planet tile, reached from two worlds' frames, is one key
    assert_eq!(seen([1, 0]), CacheKey::new(7, SIZE, ID, FRAME, [1, 0, 0], []).unwrap());
    assert_eq!(seen([1, 0]), CacheKey::new(7, SIZE, ID, [2, 0], [-1, 0, 0], []).unwrap());
}

#[test]
fn the_identity_changes_with_the_planet_its_places_its_palette_and_its_classes() {
    use vox_core::planet::{Params, PlaceShape, Planet};
    let planet = Planet::new(7, SIZE, Params::default()).unwrap();
    let mut taller = Params::default();
    taller.mountain_m += 1;
    let taller = Planet::new(7, SIZE, taller).unwrap();
    let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
    let names: Vec<String> = vec!["stone".into(), "dirt".into()];
    let level = std::sync::Arc::new(vox_format::level::Level::from_json(r#"{"name": "a place", "boxes": []}"#, &names).unwrap());
    let shape = PlaceShape {
        name: "hut".into(),
        tile: [0, 0],
        at: [0, 0, 0],
        lo: [0, 0],
        hi: [8, 8],
        floor: 0,
        blend: 0,
        biome: "meadow".into(),
    };
    let solid = Classes::all_solid();
    let base = identity(&planet, bounds, &[], &names, &solid);
    assert_eq!(base, identity(&planet, bounds, &[], &names, &solid), "the same config has the same identity");
    assert_ne!(base, identity(&taller, bounds, &[], &names, &solid), "other params: other ground");
    let shorter = Bounds { hi: [1 << 20, 2048, 1 << 20], ..bounds };
    assert_ne!(base, identity(&planet, shorter, &[], &names, &solid), "other heights: other chunks");
    assert_ne!(base, identity(&planet, bounds, &[(shape, level)], &names, &solid), "a place laid over the ground");
    assert_ne!(base, identity(&planet, bounds, &[], &["stone".to_string()], &solid), "another palette");
    assert_ne!(base, identity(&planet, bounds, &[], &names, &Classes::new(vec![true])), "other classes");
}

#[test]
fn the_identity_changes_with_the_landform_switch_and_the_legacy_tiles() {
    use vox_core::planet::{Params, Planet};
    let names: Vec<String> = vec!["stone".into(), "dirt".into()];
    let solid = Classes::all_solid();
    let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
    let make = |params: Params| Planet::new(7, SIZE, params).unwrap();
    // the landform switch is on by default (pgn.24), so the base is the switch off
    let flat = Params { landform_permille: 0, ..Params::default() };
    let base = identity(&make(flat), bounds, &[], &names, &solid);
    assert_ne!(base, identity(&make(Params::default()), bounds, &[], &names, &solid), "the landform switch: other ground");
    // against the same switches, so only the legacy list differs
    let legacy = Params { legacy: vec![[0, 0]], ..Params::default() };
    assert_ne!(identity(&make(Params::default()), bounds, &[], &names, &solid), identity(&make(legacy), bounds, &[], &names, &solid), "a legacy tile: other ground");
}
