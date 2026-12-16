use super::*;

/// A hash of every continent cell, in order.
fn fold(continent: &[i32]) -> u64 {
    continent
        .iter()
        .fold(0u64, |h, &c| mix(h.rotate_left(13) ^ (c as i64 as u64)))
}

#[test]
fn wnoise_repeats_every_period() {
    let period = 204_800; // 200 tiles
    for step in [1024, 512, 102_400, 64, 300, 7] {
        for v in (-5000i64..5000).step_by(977) {
            for u in (-300_000i64..300_000).step_by(4231) {
                let a = wnoise(7, 1, u, v, step, period);
                assert!((0..65536).contains(&a));
                assert_eq!(
                    a,
                    wnoise(7, 1, u + period, v, step, period),
                    "step {step} u {u} v {v}"
                );
                assert_eq!(
                    a,
                    wnoise(7, 1, u - period, v, step, period),
                    "step {step} u {u} v {v}"
                );
            }
        }
    }
}

#[test]
fn bad_sizes_are_refused() {
    let p = Params::default();
    assert!(Planet::new(7, [0, 1], p.clone()).is_err());
    assert!(Planet::new(7, [1, 100_001], p.clone()).is_err());
    assert!(Planet::new(7, [4097, 1], p.clone()).is_err());
    assert!(Planet::new(7, [4096, 1], p.clone()).is_err());
    assert!(Planet::new(7, [4096, 2], p).is_ok());
}

#[test]
fn land_share_and_build_time() {
    let started = std::time::Instant::now();
    let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
    println!("Planet::new(7, [200, 200]) took {:?}", started.elapsed());
    let n = planet.continent.len() as i64;
    let land = planet.continent.iter().filter(|&&c| c > SEA).count() as i64;
    // within 0.03 of 0.35, in thousandths
    assert!(
        (land * 1000 - 350 * n).abs() < 30 * n,
        "land cells {land} of {n}"
    );
}

#[test]
fn continents_are_pinned() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    let again = Planet::new(7, [64, 32], Params::default()).unwrap();
    assert_eq!(planet, again);
    let got = fold(&planet.continent);
    println!("golden continent hash (seed 7, 64x32 tiles): {got:#x}");
    // Pins today's output (VERSION 3). Changing the generator means raising VERSION and
    // this value together.
    const GOLDEN: u64 = 0x4f58_7a5b_2e2c_3d47;
    assert_eq!(got, GOLDEN);
}

#[test]
fn golden_is_the_pinned_values() {
    // the same pins as the module tests: continent here, map in `map`, climate in
    // `climate`, column in `ground`, sky in `sky`; then the water and the chunks (pgn.25)
    assert_eq!(
        golden(7, [64, 32]),
        [
            0x4f58_7a5b_2e2c_3d47,
            0x9914_af72_f74c_80db,
            0x756d_bc82_a3e3_442f,
            0xb5be_3a0f_c3c7_ed77,
            sky::GOLDEN,
            0xc807_6ccc_1a22_1246,
            0xea8f_c104_bec3_861e,
        ]
    );
}

#[test]
fn generator_4_golden_is_pinned() {
    // generator 4 (`tectonics`, `winds`): the continents, map, climate, ground and water
    // hashes. Changing what generator 4 makes means updating these, and only before a planet
    // made with it has been played on.
    let g = golden_with(
        7,
        [64, 32],
        &Params {
            generator: 4,
            ..Params::default()
        },
    );
    let pinned: [u64; 5] = [g[0], g[1], g[2], g[3], g[5]];
    assert_eq!(
        pinned,
        [
            0x1aca_f2c2_863b_1872,
            0xd86c_d7ac_3233_1507,
            0x8852_c859_2bae_6009,
            0x61c3_90a2_211f_4460,
            0x92df_186a_eee6_336d,
        ]
    );
}

/// The chunks `GOLDEN_CHUNKS` lists hold what their search said: some with caves (the planet
/// with the cave switch at 0 differs there), one or more with a cave mouth, and some with an arch.
#[test]
fn golden_chunks_hold_caves_a_mouth_and_an_arch() {
    let p = Planet::new(7, [64, 32], Params::default()).unwrap();
    let q = Planet::new(
        7,
        [64, 32],
        Params {
            cave_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let palette = golden_palette();
    let (mut caves, mut mouths, mut arches) = (0, 0, 0);
    for (tile, key) in GOLDEN_CHUNKS {
        let [kx, ky, kz] = key;
        let (x0, y0, z0) = (
            tile[0] * TILE + kx * CHUNK,
            ky * CHUNK,
            tile[1] * TILE + kz * CHUNK,
        );
        if !p
            .arches_near(
                [x0, y0, z0],
                [x0 + CHUNK - 1, y0 + CHUNK - 1, z0 + CHUNK - 1],
            )
            .is_empty()
        {
            arches += 1;
        }
        let with = p.chunk(tile, ChunkKey(key), &palette);
        let without = q.chunk(tile, ChunkKey(key), &palette);
        if with != without {
            caves += 1;
        }
        for lz in 0..CHUNK {
            for lx in 0..CHUNK {
                for ly in 0..CHUNK {
                    let cell = [lx, ly, lz];
                    if without.get(cell) != 0
                        && with.get(cell) == 0
                        && y0 + ly >= p.column(x0 + lx, z0 + lz).height - 2
                    {
                        mouths += 1;
                    }
                }
            }
        }
    }
    assert!(caves >= 4, "{caves} chunks with caves");
    assert!(mouths >= 1, "no chunk with a cave mouth");
    assert!(arches >= 4, "{arches} chunks with an arch");
}

/// Finds the chunks `GOLDEN_CHUNKS` lists: a sweep of the golden planet's tiles and chunks,
/// printing each chunk with caves (against the same planet with the cave switch at 0), one
/// with a cave mouth (a carved cell at most 2 blocks under its column's top), and each arch.
/// Slow, so it is ignored: `cargo test -p vox-core golden_chunks_search -- --ignored --nocapture`.
#[test]
#[ignore = "a search for GOLDEN_CHUNKS; run by hand"]
fn golden_chunks_search() {
    let p = Planet::new(7, [64, 32], Params::default()).unwrap();
    let q = Planet::new(
        7,
        [64, 32],
        Params {
            cave_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let palette = golden_palette();
    let t = i64::from(TILE);
    for tj in (0..32).step_by(2) {
        for ti in (0..64).step_by(2) {
            for kz in (-16..16).step_by(2) {
                for kx in (-16..16).step_by(2) {
                    // the chunks round the ground under this chunk column's middle
                    let mx = (i64::from(ti) * t + i64::from(kx) * 32 + 16) as i32;
                    let mz = (i64::from(tj) * t + i64::from(kz) * 32 + 16) as i32;
                    let ks = p.column(mx, mz).height.div_euclid(32);
                    for ky in ks - 3..=ks + 1 {
                        let key = ChunkKey([kx, ky, kz]);
                        let tile = [ti, tj];
                        let x0 = (i64::from(ti) * t + i64::from(kx) * 32) as i32;
                        let z0 = (i64::from(tj) * t + i64::from(kz) * 32) as i32;
                        let y0 = ky * 32;
                        let arch = !p
                            .arches_near([x0, y0, z0], [x0 + 31, y0 + 31, z0 + 31])
                            .is_empty();
                        let with = p.chunk(tile, key, &palette);
                        let without = q.chunk(tile, key, &palette);
                        let caves = with != without;
                        let mut mouth = false;
                        if caves {
                            'cells: for lz in 0..CHUNK {
                                for lx in 0..CHUNK {
                                    let col = p.column(x0 + lx, z0 + lz);
                                    for ly in 0..CHUNK {
                                        let y = y0 + ly;
                                        let cell = [lx, ly, lz];
                                        if without.get(cell) != 0
                                            && with.get(cell) == 0
                                            && y >= col.height - 2
                                        {
                                            mouth = true;
                                            break 'cells;
                                        }
                                    }
                                }
                            }
                        }
                        if arch || caves {
                            println!(
                                "tile {tile:?} key {:?} arch {arch} caves {caves} mouth {mouth} empty {}",
                                key.0,
                                with.is_empty()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn latitude_runs_from_north_to_south_edge() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    // the north edge is row v = 0 (z = -512); the south edge is the last row
    assert_eq!(planet.latitude_mdeg(-512), 70_000);
    let south = planet.height() as i32 - 512 - 1;
    assert_eq!(planet.latitude_mdeg(south), -70_000);
}

#[test]
fn east_edge_wraps_to_west() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    assert_eq!(planet.u_of(-512), 0);
    assert_eq!(planet.u_of(-513), planet.width() - 1);
    assert_eq!(planet.cell_of(-512, -512), (0, 0));
    assert_eq!(
        planet.cell_of(-513, 100_000),
        (planet.grid[0] - 1, planet.grid[1] - 1)
    );
}

#[test]
fn params_sane_clamps_the_new_fields() {
    let huge = Params {
        landform_permille: u16::MAX,
        cave_permille: u16::MAX,
        lake_permille: u16::MAX,
        wildlife_permille: u16::MAX,
        legacy: (0..257).map(|i| [i, 0]).collect(),
        legacy_blend: i32::MAX,
        ..Params::default()
    }
    .sane();
    assert_eq!(huge.landform_permille, 1000);
    assert_eq!(huge.cave_permille, 1000);
    assert_eq!(huge.lake_permille, 1000);
    assert_eq!(huge.wildlife_permille, 1000);
    assert_eq!(huge.legacy.len(), 256);
    assert_eq!(huge.legacy.last(), Some(&[255, 0]));
    assert_eq!(huge.legacy_blend, 1024);
    let negative = Params {
        legacy_blend: -5,
        ..Params::default()
    }
    .sane();
    assert_eq!(negative.legacy_blend, 0);
    // the defaults switch the new features on (procgen pgn.24); no legacy list
    let d = Params::default();
    let switches = (d.landform_permille, d.cave_permille, d.lake_permille, d.wildlife_permille);
    assert_eq!(switches, (1000, 300, 1000, 1000));
    assert!(d.legacy.is_empty());
    assert_eq!(d.legacy_blend, 512);
}

/// A planet's own biomes: every swapped biome is gone from its map and its swap is there, and
/// an unknown name refuses the planet.
#[test]
fn biome_swap_replaces_biomes() {
    let swap = vec![("meadow".to_string(), "cinder".to_string()), ("forest".to_string(), "cinder".to_string())];
    let p = Planet::new(7, [16, 16], Params { biome_swap: swap, ..Params::default() }).unwrap();
    let t = crate::biome::table();
    let (meadow, forest, cinder) = (t.id("meadow").unwrap(), t.id("forest").unwrap(), t.id("cinder").unwrap());
    let mut seen_cinder = false;
    for x in (0..16 * TILE).step_by(97) {
        for z in (0..16 * TILE).step_by(89) {
            let b = p.column(x, z).biome;
            assert!(b != meadow && b != forest, "{x},{z}: a swapped biome is left");
            seen_cinder |= b == cinder;
        }
    }
    assert!(seen_cinder, "no cinder where Home has meadows and forests");
    let bad = Params { biome_swap: vec![("meadow".into(), "no_such".into())], ..Params::default() };
    assert!(Planet::new(7, [16, 16], bad).is_err());
}

/// The temperature offset moves the whole climate: a hotter planet is hotter everywhere.
#[test]
fn temp_offset_moves_the_climate() {
    let home = Planet::new(7, [16, 16], Params::default()).unwrap();
    let hot = Planet::new(7, [16, 16], Params { temp_offset_dc: 200, ..Params::default() }).unwrap();
    for cy in 0..home.grid[1] {
        for cx in 0..home.grid[0] {
            assert_eq!(hot.temperature_dc(cx, cy), home.temperature_dc(cx, cy) + 200, "cell {cx},{cy}");
        }
    }
}

/// A planet's look reaches its tiles' settings, over the defaults, but never the keys a tile
/// works out itself.
#[test]
fn look_goes_into_tile_settings() {
    let mut p = Planet::new(7, [4, 4], Params::default()).unwrap();
    let look = serde_json::json!({"sky": "islands", "time": 0.0, "planet": "no", "atlas": 1, "relief": 2, "biomes": 3});
    p.set_look(look.as_object().unwrap().clone());
    let t = crate::terrain::Tile::of_planet("atlas-x-1-2", "x", std::sync::Arc::new(p)).unwrap();
    let s = t.settings();
    assert_eq!(s["sky"], "islands");
    assert_eq!(s["time"], 0.0);
    assert_eq!(s["atlas"]["tile"], serde_json::json!([1, 2]));
    assert_eq!(s["planet"]["seed"], 7);
    assert!(s["relief"].is_object() && s.get("biomes").is_none());
}

#[test]
fn sane_clamps_huge_numbers() {
    let huge = Params {
        land_permille: u16::MAX,
        plates: u16::MAX,
        mountain_m: u16::MAX,
        continent_m: u16::MAX,
        ocean_m: u16::MAX,
        erosion_passes: u16::MAX,
        river_cells: u32::MAX,
        tilt_deg: u16::MAX,
        lat_span_deg: u16::MAX,
        ice_rows: u16::MAX,
        day_s: u32::MAX,
        year_days: u32::MAX,
        epoch: u64::MAX,
        systems: u16::MAX,
        system_days: u16::MAX,
        storm_permille: u16::MAX,
        landform_permille: u16::MAX,
        cave_permille: u16::MAX,
        lake_permille: u16::MAX,
        wildlife_permille: u16::MAX,
        legacy: (0..257).map(|i| [i, 0]).collect(),
        legacy_blend: i32::MAX,
        settlement_permille: u16::MAX,
        settlement_skip: (0..3).map(|i| [i, 0]).collect(),
        temp_offset_dc: i16::MAX,
        biome_swap: (0..40).map(|_| ("meadow".to_string(), "forest".to_string())).collect(),
        moons: vec![moons::MoonSpec::default(); 5],
        sun_tide_cm: u16::MAX,
        station: Some(super::station::StationSpec { alt_km: u16::MAX, period_s: u32::MAX, span_m: u32::MAX, ..Default::default() }),
        generator: u16::MAX,
        sites: vec![Default::default(); 99],
        cities: vec![Default::default(); 99],
        vocabulary: super::settlements::villages::Vocabulary { places: vec![Default::default(); 20], farmstead: u16::MAX, ..Default::default() },
        village_skip: (0..5000).map(|i| [i, 0]).collect(),
        entrances: vec![Default::default(); 99],
    };
    let s = huge.sane();
    assert_eq!(s.temp_offset_dc, 600);
    assert_eq!(s.biome_swap.len(), MAX_BIOME_SWAP);
    assert_eq!(s.generator, 5);
    assert!(s.entrances.is_empty(), "an entrance with no name is dropped");
    assert!(s.vocabulary.places.is_empty(), "a village list too long to keep whole turns the villages off");
    assert_eq!(s.village_skip.len(), 4096);
    assert_eq!(s.vocabulary.farmstead, 1000);
    assert_eq!(s.settlement_permille, 1000);
    assert_eq!(s.settlement_skip.len(), 3);
    assert_eq!(s.moons.len(), moons::MAX_MOONS);
    assert_eq!(s.sun_tide_cm, 2000);
    let st = s.station.as_ref().expect("the station is kept");
    assert_eq!((st.alt_km, st.period_s, st.span_m), (2000, 86_400, 50_000));
    assert_eq!(s.land_permille, 1000);
    assert_eq!(s.plates, 200);
    assert_eq!(s.mountain_m, 9000);
    assert_eq!(s.continent_m, 2000);
    assert_eq!(s.ocean_m, 11_000);
    assert_eq!(s.erosion_passes, 200);
    assert_eq!(s.river_cells, 1_000_000);
    assert_eq!(s.tilt_deg, 90);
    assert_eq!(s.lat_span_deg, 180);
    assert_eq!(s.ice_rows, 1000);
    assert_eq!(s.day_s, 86_400);
    assert_eq!(s.year_days, 3650);
    assert_eq!(s.epoch, 32_503_680_000);
    assert_eq!(s.systems, 256);
    assert_eq!(s.system_days, 365);
    assert_eq!(s.storm_permille, 1000);
    let tiny = Params { day_s: 0, year_days: 0, systems: 0, system_days: 0, ..Params::default() }.sane();
    assert_eq!((tiny.day_s, tiny.year_days, tiny.systems, tiny.system_days), (10, 1, 3, 1));
    assert_eq!(Params::default().clone().sane(), Params::default());
}

#[test]
fn an_entrance_names_a_dungeon_or_a_world_and_stands_on_dry_ground() {
    use super::sites::EntranceSpec;
    let e = |d: &str, w: &str| EntranceSpec { dungeon: d.into(), world: w.into(), ..Default::default() };
    assert!(e("crypt", "").valid() && e("", "town").valid());
    assert!(!e("", "").valid() && !e("crypt", "town").valid() && !e("a/b", "").valid());
    assert!(!EntranceSpec { at: [600, 0], ..e("crypt", "") }.valid());
    // a planet drops the invalid ones and keeps the ones that can stand
    let p = Params { entrances: vec![e("crypt", ""), e("", "")], ..Params::default() }.sane();
    assert_eq!(p.entrances.len(), 1);
}
