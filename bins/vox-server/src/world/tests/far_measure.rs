use crate::world::*;

/// Two worlds on one planet share the host's far-tile cache: a generated tile is built once, and the
/// second world is handed the same encodings. With no key (an edit lies under the tile) it is built
/// again and nothing is stored.
#[test]
fn two_worlds_sharing_a_far_cache_build_a_generated_tile_once() {
    let planet = std::sync::Arc::new(vox_core::planet::Planet::new(7, [4, 3], vox_core::planet::Params::default()).unwrap());
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    let palette = vox_core::palette_names(&text).unwrap();
    let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
    let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
    let (at, key): ([i32; 2], TileKey) = ([0, 1], [0, 0, 0]);
    let scratch = column_scratch(&planet, at, &[key], bounds);
    let job = |cache: Vec<Option<(far::FarCache, far::CacheKey)>>| FarJob {
        column: [key[0], key[2]],
        keys: vec![key],
        planet: planet.clone(),
        at,
        scratch,
        own: Vec::new(),
        places: Vec::new(),
        palette: palette.clone(),
        classes: classes.clone(),
        chunk_y: chunk_y(bounds),
        cache,
    };
    let run = |j: FarJob| {
        let mut out = Vec::new();
        build_far_column(j, |k, m| {
            assert_eq!(k, key);
            out = m.depths;
        });
        out
    };
    let built = || FAR_TILES_BUILT.with(std::cell::Cell::get);
    let shared = far::FarCache::host();
    let id = far::identity(&planet, bounds, &[], &palette, &classes);
    let keyed = || vec![far::CacheKey::new(planet.seed, planet.size, id, at, key, []).map(|ck| (shared.clone(), ck))];
    FAR_TILES_BUILT.with(|n| n.set(0));
    let first = run(job(keyed()));
    let second = run(job(keyed()));
    assert_eq!(built(), 1, "the second world is served from the cache");
    assert_eq!(first, second, "the same encodings");
    assert!(far::CacheKey::new(planet.seed, planet.size, id, at, key, [ChunkKey([0, 0, 0])]).is_none(), "an edit under the tile: no key");
    run(job(vec![None]));
    assert_eq!(built(), 2, "without a key the tile is built, not served");
}

/// A far tile is keyed by its planet tile, not its own key: two worlds one planet tile apart make other
/// ground (so other encodings), and a tile that is the same planet tile in another world's frame makes
/// the same ground (the planet wraps east to west, `Planet::u_of`), so it shares the entry.
#[test]
fn a_far_tile_is_made_from_its_planet_tile() {
    let planet = std::sync::Arc::new(vox_core::planet::Planet::new(7, [4, 3], vox_core::planet::Params::default()).unwrap());
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    let palette = vox_core::palette_names(&text).unwrap();
    let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
    let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
    let id = far::identity(&planet, bounds, &[], &palette, &classes);
    // the encodings of far tile `key` of a world on tile `at`, built with no cache
    let made = |at: [i32; 2], key: TileKey| {
        let job = FarJob {
            column: [key[0], key[2]],
            keys: vec![key],
            planet: planet.clone(),
            at,
            scratch: column_scratch(&planet, at, &[key], bounds),
            own: Vec::new(),
            places: Vec::new(),
            palette: palette.clone(),
            classes: classes.clone(),
            chunk_y: chunk_y(bounds),
            cache: vec![None],
        };
        let mut out = Vec::new();
        build_far_column(job, |_, m| out = m.depths);
        out
    };
    let key = |at: [i32; 2], tile: TileKey| far::CacheKey::new(planet.seed, planet.size, id, at, tile, []).unwrap();
    // tile [0,0,0] of a world on tile [0,1] is planet tile (0, 1); on [1,1] it is (1, 1)
    assert_ne!(key([0, 1], [0, 0, 0]), key([1, 1], [0, 0, 0]), "the same local key, another planet tile");
    assert_ne!(made([0, 1], [0, 0, 0]), made([1, 1], [0, 0, 0]), "the same local key, other ground");
    // tile [-1,0,0] of a world on [1,1] is planet tile (0, 1), the same as tile [0,0,0] of one on [0,1]
    assert_eq!(key([0, 1], [0, 0, 0]), key([1, 1], [-1, 0, 0]), "the same planet tile, from another frame");
    assert_eq!(made([0, 1], [0, 0, 0]), made([1, 1], [-1, 0, 0]), "the same planet tile, the same encodings");
}

/// A measurement, not a check: the far tiles of one planet column (seed 7, a 200 x 200 map, tile
/// [39, 154], where the yard stands), for the tile's neighbours to the west, east, north and south.
/// The yard's own column is `[0, 0]`. It prints each tile's encoded bytes at each depth 1 to 9
/// (what a remote tile is held as, `far::encode_tile`), the total, and the time. A
/// column's first time includes its fill, and no places are laid (the yard's level is not read
/// here). Run in release:
/// `cargo test -p vox-server --release measure_planet_column -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: cargo test -p vox-server --release measure_planet_column -- --ignored --nocapture"]
fn measure_planet_column() {
    let planet = std::sync::Arc::new(
        vox_core::planet::Planet::new(7, [200, 200], vox_core::planet::Params::default()).unwrap(),
    );
    let at = [39, 154];
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    let palette = vox_core::palette_names(&text).unwrap();
    let classes = vox_core::octree::Classes::from_blocks_json(&text).unwrap();
    // an assumed world height: from below the ocean floor to above the planet's top
    let bounds = Bounds { lo: [-(1 << 20), -1024, -(1 << 20)], hi: [1 << 20, 3072, 1 << 20] };
    for kz in [-1, 0, 1] {
        for kx in [-1, 0, 1, 2] {
            let keys: Vec<TileKey> = (-1..=2)
                .map(|ky| [kx, ky, kz])
                .filter(|k| !far_tile_is_empty(&planet, at, bounds, *k))
                .collect();
            if keys.is_empty() {
                eprintln!("column {kx},{kz}: every tile empty");
                continue;
            }
            let job = FarJob {
                column: [kx, kz],
                keys: keys.clone(),
                planet: planet.clone(),
                at,
                scratch: column_scratch(&planet, at, &keys, bounds),
                own: Vec::new(),
                places: Vec::new(),
                palette: palette.clone(),
                classes: classes.clone(),
                chunk_y: chunk_y(bounds),
                cache: vec![None; keys.len()],
            };
            let started = Instant::now();
            let mut last = started;
            build_far_column(job, |key, made| {
                let now = Instant::now();
                let sizes: Vec<usize> = made.depths.iter().map(Vec::len).collect();
                eprintln!(
                    "far tile {key:?}: bytes at depth 1..=9 {sizes:?}, {} in all, in {:?}",
                    made.total_bytes(),
                    now - last
                );
                last = now;
            });
            eprintln!("column {kx},{kz}: {} tiles in {:?}", keys.len(), started.elapsed());
        }
    }
}
