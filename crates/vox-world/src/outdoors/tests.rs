use super::*;

#[test]
fn tiled_noise_matches_the_recorded_values() {
    // recorded before the move into vox_core::noise (bits, so any drift shows)
    let cases: [(f32, f32, f32, i32, u32); 5] = [
        (0.5, 0.25, 0.75, 4, 17),
        (-1.5, 2.3, -0.2, 8, 18),
        (7.9, 1.0, 3.4, 4, 17),
        (3.999, -0.5, 15.5, 16, 19),
        (12.25, 0.0, -7.125, 8, 0),
    ];
    let want: [u32; 5] = [1057046269, 1056042820, 1053806183, 1057305593, 1055362348];
    for ((x, y, z, p, s), bits) in cases.into_iter().zip(want) {
        assert_eq!(tiled_noise(x, y, z, p, s).to_bits(), bits, "at {:?}", (x, y, z, p, s));
    }
}

#[test]
fn the_swell_fades_out_where_full_detail_ends() {
    // with rings: from 0.6 of the full-detail reach to none at it
    assert_eq!(swell_fade_for(128.0, true), [76.8, 128.0]);
    assert_eq!(swell_fade_for(32.0, true), [19.2, 32.0]);
    // no rings: nothing flat to step to, so the fade is off (end not past start)
    assert_eq!(swell_fade_for(128.0, false), [0.0, 0.0]);
    let [a, b] = swell_fade_for(64.0, true);
    assert!(b > a, "the shader fades only when the end is past the start");
}

#[test]
fn a_night_prop_light_fades_with_the_lamps() {
    let full = prop_light_intensity(1.0, None, true, 1.0, 0.0);
    assert_eq!(full, PROP_LIGHT);
    // half the lamps' level gives half the light
    assert!((prop_light_intensity(1.0, None, true, 0.5, 0.0) - full * 0.5).abs() < 1e-3);
    // an always or state light (night false) is not scaled by the lamps
    assert_eq!(prop_light_intensity(1.0, None, false, 0.5, 0.0), full);
}

#[test]
fn the_planet_sun_follows_the_clock() {
    let p = Params::default();
    // time zero is the northern spring equinox: at the equator at noon the sun is overhead
    let noon = planet_sun(&p, 0.0, 12.0, 0.0);
    assert!(noon.y > 0.99, "{noon:?}");
    assert!(planet_sun(&p, 0.0, 0.0, 0.0).y < -0.99, "midnight is below the horizon");
    // at latitude 60 the noon sun is higher in local summer than in winter
    let year = f64::from(p.year_days) * f64::from(p.day_s);
    let summer = planet_sun(&p, 60.0, 12.0, year * 0.25);
    let winter = planet_sun(&p, 60.0, 12.0, year * 0.75);
    assert!(summer.y > winter.y + 0.5, "summer {summer:?} winter {winter:?}");
    assert!((noon.length() - 1.0).abs() < 1e-3 && (summer.length() - 1.0).abs() < 1e-3);
}

#[test]
fn a_world_over_a_planet_and_the_tile_below_share_the_hour() {
    let p = std::sync::Arc::new(Planet::new(7, [200, 200], Params::default()).unwrap());
    let over = [39 * TILE, 154 * TILE];
    let sky: std::sync::Arc<dyn vox_core::planet::PlanetWeather> = std::sync::Arc::new(vox_core::planet::Formula { planet: p.clone() });
    let tile = Source::Planet { planet: p.clone(), origin: over, sky: sky.clone() };
    let below = PlanetBelow { planet: p.clone(), sky, over };
    let t = 1_800_000_000.0;
    // orbit over the tile and a player at the tile's west edge: the same hour and sun
    let up = planet_clock(None, Some(&below), false, 30.0, -12.0, t).expect("orbit keeps the planet's clock");
    let down = planet_clock(Some(&tile), None, false, 0.0, 0.0, t).expect("the tile's clock");
    assert!((up.0 - down.0).abs() < 1e-4 && (up.1 - down.1).length() < 1e-4, "{up:?} {down:?}");
    // across the tile it is minutes, not hours, later: a tile is a 200th of the day
    let east = planet_clock(Some(&tile), None, false, (TILE - 1) as f32, 0.0, t).unwrap();
    assert!((east.0 - down.0).rem_euclid(24.0) < 24.0 / 200.0 + 1e-3, "{} {}", east.0, down.0);
    // an hour set by hand, or a world with its own time, has no planet clock
    assert!(planet_clock(None, Some(&below), true, 0.0, 0.0, t).is_none());
    assert!(planet_clock(None, None, false, 0.0, 0.0, t).is_none());
}

#[test]
fn the_planet_hour_grows_eastwards() {
    let p = Planet::new(7, [4, 3], Params::default()).unwrap();
    // map x -512 is map column 0; a quarter of the map east is six hours on
    assert!(planet_hour(&p, -512, 0.0).abs() < 1e-3);
    assert!((planet_hour(&p, 512, 0.0) - 6.0).abs() < 1e-3);
    // half the planet's day later it is noon there
    assert!((planet_hour(&p, -512, 720.0) - 12.0).abs() < 1e-3);
    // east of the last tile is the first tile again
    assert_eq!(planet_hour(&p, -512 + 4096, 0.0), planet_hour(&p, -512, 0.0));
}

#[test]
fn exposure_follows_the_light_but_not_all_of_it() {
    let ev = |h: f32| exposure_ev100(&sky_at(Style::Earth, h));
    // 17.7, not 18.2: by 18.2 the sun is below the horizon and the fill is already at its
    // night floor, so dusk and night would be the same input
    let (noon, dusk, night) = (ev(12.0), ev(17.7), ev(0.0));
    // what the exposure itself does to the picture: `Exposure::exposure` is exp2(-ev100)/1.2,
    // so a higher ev100 is a darker frame. Dusk and night must be stopped down against noon,
    // and this says so whatever the fill does (a test on the fill's own fall would pass even
    // with the sign reversed).
    let stop = |h: f32| 2f32.powf(-exposure_ev100(&sky_at(Style::Earth, h)));
    assert!(stop(17.7) < stop(12.0) && stop(0.0) < stop(12.0), "noon {} dusk {} night {}", stop(12.0), stop(17.7), stop(0.0));
    // noon keeps the default; dusk and night are stopped down, not compensated back to noon's grey
    assert!((noon - EXPOSURE_NOON_EV100).abs() < 1e-4, "noon keeps the default: {noon}");
    assert!(dusk > noon && night > noon, "ev100 noon {noon} dusk {dusk} night {night}");
    // the clamp: no ambient at all, and far more than any sky makes, stay within two stops
    let mut dark = sky_at(Style::Earth, 12.0);
    dark.ambient = 0.0;
    let mut bright_sky = sky_at(Style::Earth, 12.0);
    bright_sky.ambient = 1e9;
    for look in [dark, bright_sky] {
        let e = exposure_ev100(&look);
        assert!(e.is_finite() && (e - EXPOSURE_NOON_EV100).abs() <= 2.0, "clamped: {e}");
    }
    // Limbo keeps noon's value whatever its light
    assert_eq!(exposure_ev100(&sky_at(Style::Limbo, 12.0)), EXPOSURE_NOON_EV100);
}

#[test]
fn the_day() {
    let noon = sky_at(Style::Earth, 12.0);
    assert!(noon.sun.y > 0.8 && noon.night < 0.01 && noon.lux > 6000.0);
    let dusk = sky_at(Style::Earth, 18.2);
    assert!(dusk.horizon.x > dusk.horizon.z, "a warm horizon at dusk");
    let night = sky_at(Style::Earth, 0.0);
    assert!(night.night > 0.99 && night.lux < 200.0 && night.key.y > 0.2, "moonlight from above");
    // the sun rises in the east
    assert!(sky_at(Style::Earth, 7.0).sun.x > 0.5 && sky_at(Style::Earth, 17.0).sun.x < -0.5);
    assert!(noon.zenith.z > noon.zenith.x);
}

#[test]
fn the_yard_hour_and_clouds_match_in_both_files() {
    // data/levels/yard.json and data/worlds/yard/world.ron carry the same settings (the
    // one-time conversion compares them); at 17.6 the sun is about 4.9 degrees up, low enough for
    // a warm light and long shadows (docs/design/light.md 0.2)
    let base = crate::files::base();
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(base.join("data/levels/yard.json")).unwrap()).unwrap();
    assert_eq!(json["world"]["time"].as_f64(), Some(17.6));
    assert_eq!(json["world"]["clouds"].as_f64(), Some(0.25));
    let ron = std::fs::read_to_string(base.join("data/worlds/yard/world.ron")).unwrap();
    assert!(ron.contains("\"time\": 17.6,") && ron.contains("\"clouds\": 0.25,"), "world.ron must match yard.json");
    let alt = sky_at(Style::Earth, 17.6).sun.y.asin().to_degrees();
    assert!((alt - 4.9).abs() < 0.3, "sun {alt} degrees up");
}

#[test]
fn the_biome_air_tint_is_pushed_further() {
    // forest's air is [0.86, 0.95, 0.86] in data/biomes.json: 1 + (t - 1) * 1.25 is [0.825, 0.9375, 0.825]
    let f = biome_fog_tint(Vec3::new(0.86, 0.95, 0.86));
    assert!((f - Vec3::new(0.825, 0.9375, 0.825)).abs().max_element() < 1e-5, "{f:?}");
    assert_eq!(biome_fog_tint(Vec3::ONE), Vec3::ONE);
    assert_eq!(biome_fog_tint(Vec3::new(-2.0, 0.5, 0.5)).x, 0.0);
}

#[test]
fn limbo() {
    // endless white: bright pale light all round, no sun, no moons
    let v = sky_at(Style::Limbo, 16.5);
    assert_eq!(v.moons.iter().flatten().count(), 0);
    for d in [Vec3::Y, Vec3::X, Vec3::NEG_Y, Vec3::new(0.0, -0.3, 1.0).normalize()] {
        let c = sky_colour(&v, d);
        assert!(c.min_element() > 0.6 && c.max_element() < 1.6, "{d}: {c}");
    }
    // one white at every angle, so no horizon line shows
    for d in [Vec3::X, Vec3::Y, Vec3::NEG_Y, Vec3::new(0.0, -0.3, 1.0).normalize()] {
        assert!((sky_colour(&v, d) - sky_colour(&v, Vec3::X)).length() < 1e-4, "{d}");
    }
    assert_eq!(v.night, 0.0);
    // hazy, not clear: the floor dissolves in white, short of the earth's clear day
    assert!(v.visibility > 200.0 && v.visibility < sky_at(Style::Earth, 12.0).visibility, "{}", v.visibility);
    // the hour moves nothing visible: the same white at 3 and at 16.5
    assert_eq!(sky_at(Style::Limbo, 3.0).zenith, sky_at(Style::Limbo, 16.5).zenith);
    assert!(sky_at(Style::Limbo, 3.0).moons.iter().all(Option::is_none));
    assert_eq!(Style::parse("limbo"), Style::Limbo);
    // old worlds' settings say "void"
    assert_eq!(Style::parse("void"), Style::Limbo);
    assert_eq!(Style::parse("islands"), Style::Islands);
    assert_eq!(Style::parse("sea"), Style::Sea);
    assert_eq!(Style::parse("orbit"), Style::Orbit);
    assert_eq!(Style::parse("moon"), Style::Moon);
    assert_eq!(Style::parse("anything"), Style::Earth);
}

/// The moon's sky: black overhead and no glow at the horizon (no air), the planet hanging in it,
/// lit by the sun by day and dark at midnight.
#[test]
fn moon_sky_is_airless_with_its_planet_overhead() {
    let day = sky_at(Style::Moon, 12.0);
    assert_eq!(day.style, Style::Moon);
    assert!(day.night < 0.01 && day.lux > 10000.0);
    assert!(sky_colour(&day, Vec3::Y).length() < 0.01);
    assert_eq!(day.horizon, Vec3::ZERO);
    let planet = day.moons[0].expect("the planet in the sky");
    assert!(planet.dir.y > 0.3 && planet.radius > 0.05);
    let night = sky_at(Style::Moon, 0.0);
    assert!(night.night > 0.99 && night.lux < 1.0);
    // the shader's orbit sky, without a planet below
    assert_eq!(sky_uniform(&day, 0.0, Vec4::ZERO).misc.w, 4.0);
}

#[test]
fn the_islands() {
    // fog all round: the same colour everywhere give or take a little, never black, never
    // bright, with nothing to mark a horizon
    let v = sky_at(Style::Islands, 16.5);
    for d in [Vec3::Y, Vec3::X, Vec3::NEG_Y, Vec3::new(0.0, -0.3, 1.0).normalize()] {
        let c = sky_colour(&v, d);
        assert!(c.length() > 0.04 && c.length() < 0.2, "{d}: {c}");
    }
    assert_eq!(v.key, v.moons[0].unwrap().dir);
    let m = v.moons[0].unwrap();
    assert!(sky_colour(&v, m.dir).length() > sky_colour(&v, Vec3::Y).length() * 1.5);
}

#[test]
fn the_sea() {
    // darker than the islands overhead, the horizon lighter than the zenith, and the moon
    // low (so its light lies across the water) and the brightest thing in the sky
    let v = sky_at(Style::Sea, 0.0);
    let up = sky_colour(&v, Vec3::Y);
    assert!(up.length() < sky_colour(&sky_at(Style::Islands, 0.0), Vec3::Y).length());
    assert!(sky_colour(&v, Vec3::new(1.0, 0.02, 0.0).normalize()).length() > up.length());
    let m = v.moons[0].unwrap();
    assert!(m.dir.y > 0.05 && m.dir.y < 0.3, "{}", m.dir);
    assert_eq!(v.key, m.dir);
    assert!(sky_colour(&v, m.dir).length() > sky_colour(&v, Vec3::X).length() * 2.0);
}

#[test]
fn the_ambient_fill_is_pinned() {
    // docs/design/light.md 0.1: the dark worlds' fill is half what it was, so their moons key
    // something; a change to these numbers has to be made on purpose
    assert_eq!(sky_at(Style::Islands, 16.5).ambient, 350.0);
    assert_eq!(sky_at(Style::Sea, 0.0).ambient, 220.0);
    // earth: 250 + 550 * smooth(0, 0.5, sin(elevation)) (docs/design/light.md 0.1). Pinned by the
    // sun's elevation, not the clock: noon (72 degrees, sin 0.951) is 800; 5 degrees up (sin
    // 0.0872, smooth 0.0806) is 294.3; below the horizon is 250.
    let fill = |deg: f32| {
        let e = deg.to_radians();
        earth_with_sun(Vec3::new(e.cos(), e.sin(), 0.0)).ambient
    };
    assert!((fill(72.0) - 800.0).abs() < 1e-3, "noon {}", fill(72.0));
    assert!((fill(5.0) - 294.3).abs() < 0.5, "5 degrees up {}", fill(5.0));
    assert!((fill(-10.0) - 250.0).abs() < 1e-3, "night {}", fill(-10.0));
    assert!((sky_at(Style::Earth, 12.0).ambient - 800.0).abs() < 1e-3);
    assert!((sky_at(Style::Earth, 0.0).ambient - 250.0).abs() < 1e-3);
}

#[test]
fn in_orbit() {
    // the rim of the planet is 15.8 degrees below eye level, 250 km up
    let limb = orbit_limb(ORBIT_KM);
    assert!((limb.asin().to_degrees() + 15.8).abs() < 0.1, "{}", limb.asin().to_degrees());
    assert!(orbit_ground(Vec3::NEG_Y, ORBIT_KM).is_some_and(|n| (n - Vec3::Y).length() < 1e-4));
    assert!(orbit_ground(Vec3::X, ORBIT_KM).is_none());
    assert!(orbit_ground(Vec3::new(1.0, -0.25, 0.0).normalize(), ORBIT_KM).is_none(), "just above the rim");
    assert!(orbit_ground(Vec3::new(1.0, -0.3, 0.0).normalize(), ORBIT_KM).is_some(), "just below it");
    // by day: black overhead, the planet below lit, the sun far the brightest thing
    let day = sky_at(Style::Orbit, 12.0);
    assert!(day.night < 0.01 && day.lux > 10000.0);
    let up = sky_colour(&day, Vec3::Y);
    let down = sky_colour(&day, Vec3::NEG_Y);
    assert!(up.length() < 0.01 && down.length() > 0.1, "{up} {down}");
    assert!(sky_colour(&day, day.sun).length() > down.length() * 2.0);
    // at midnight the sun is behind the planet: night, the key light gone
    let night = sky_at(Style::Orbit, 0.0);
    assert!(night.night > 0.99 && night.lux < 1.0);
    assert!(sky_colour(&night, Vec3::NEG_Y).length() < down.length() * 0.2);
}

#[test]
fn water_numbers_follow_opacity() {
    // o is the opacity at 1 m: 1 - exp(-k) = o, so the default 0.55 is 0.8 per metre
    use crate::blocks::water_numbers;
    let n = water_numbers(0.55, 2);
    assert!((n.x - 0.7985).abs() < 1e-3, "{n}");
    assert_eq!((n.y, n.z, n.w), (0.35, 0.5, 2.0));
    // the level is the shader's table row: a phone's 0, a browser's 1, and nothing above 2
    assert_eq!(water_numbers(0.55, 0).w, 0.0);
    assert_eq!(water_numbers(0.55, 1).w, 1.0);
    assert_eq!(water_numbers(0.55, 9).w, 2.0);
    let hidden: f32 = 1.0 - (-n.x).exp();
    assert!((hidden - 0.55).abs() < 1e-4);
    // kept off 0 and 1
    assert!((water_numbers(1.0, 2).x - (-(0.02f32).ln())).abs() < 1e-4);
    assert!((water_numbers(0.0, 2).x - (-(0.98f32).ln())).abs() < 1e-4);
}

#[test]
fn water_deep_colour_is_the_tint_times_the_deep_tint() {
    // the tint is sRGB: 0.5 and 0.25 are about 0.2140 and 0.0509 in linear light, and the
    // deep colour multiplies the linear value (0.35, 0.6, 0.8)
    let (shallow, deep) = crate::blocks::water_colours([0.5, 1.0, 0.25]);
    assert!((shallow - Vec4::new(0.2140, 1.0, 0.0509, 1.0)).abs().max_element() < 1e-3, "{shallow}");
    assert!((deep - Vec4::new(0.0749, 0.6, 0.0407, 1.0)).abs().max_element() < 1e-3, "{deep}");
}

#[test]
fn a_worlds_water() {
    use serde_json::json;
    assert_eq!(water_look(None), WaterLook::default());
    let dark = json!({"colour": [0.07, 0.11, 0.13], "swell": 0.75, "opacity": 0.93});
    assert_eq!(water_look(Some(&dark)), WaterLook { tint: [0.07, 0.11, 0.13], swell: 0.75, opacity: 0.93 });
    // nonsense is clamped or ignored, never passed to the shader
    let silly = json!({"colour": [4, -1, 0.5], "swell": 900, "opacity": -2});
    assert_eq!(water_look(Some(&silly)), WaterLook { tint: [1.0, 0.0, 0.5], swell: 3.0, opacity: 0.0 });
    let short = json!({"colour": [0.1, 0.2], "swell": "high"});
    assert_eq!(water_look(Some(&short)), WaterLook::default());
}

#[test]
fn fog_stops_where_the_far_field_ends() {
    // desktop: 128 m full detail, 3 rings: the last ring reaches 1024 m
    assert_eq!(fog_visibility(450.0, 128.0, 3, true), 450.0, "Limbo's haze is shorter, so it stays");
    assert_eq!(fog_visibility(5000.0, 128.0, 3, true), 1024.0);
    // browser: 64 m, 3 rings: 512 m
    assert_eq!(fog_visibility(5000.0, 64.0, 3, true), 512.0);
    // phone: 32 m, 2 rings: 128 m
    assert_eq!(fog_visibility(450.0, 32.0, 2, true), 128.0);
    // far field off: 1.5 times full detail
    assert_eq!(fog_visibility(5000.0, 128.0, 3, false), 192.0);
    assert_eq!(fog_visibility(100.0, 128.0, 3, false), 100.0);
    // a ring count past the shader's cap of 8 does not overflow
    assert_eq!(fog_visibility(f32::INFINITY, 16.0, 200, true), 16.0 * 256.0);
    // desktop now: 128 m, 4 rings: 2048 m, which the thinned day haze (520 m x 6) reaches
    assert_eq!(fog_visibility(520.0 * EARTH_HAZE_THIN, 128.0, 4, true), 2048.0);
}

#[test]
fn clear_air_fogs_only_at_the_far_edge() {
    // clear weather: no fog until 60 per cent of the way, full at the end
    match earth_falloff(2048.0, 1.0, true) {
        FogFalloff::Linear { start, end } => {
            assert_eq!(end, 2048.0);
            assert!((start - 2048.0 * EDGE_START).abs() < 1e-3);
        }
        f => panic!("{f:?}"),
    }
    // a blizzard (15 per cent of sight left) pulls the start nearly to the camera
    match earth_falloff(300.0, 0.15, true) {
        FogFalloff::Linear { start, end } => assert!(end == 300.0 && start < 30.0, "{start}"),
        f => panic!("{f:?}"),
    }
    // the haze setting keeps the old exponential haze
    assert!(matches!(earth_falloff(520.0, 1.0, false), FogFalloff::Exponential { .. }));
    // nonsense never reaches the renderer as NaN or an inverted range
    for (vis, weather) in [(f32::NAN, 1.0), (f32::INFINITY, 1.0), (0.0, 1.0), (100.0, f32::NAN), (100.0, 9.0)] {
        match earth_falloff(vis, weather, true) {
            FogFalloff::Linear { start, end } => assert!(start.is_finite() && end.is_finite() && start <= end, "{vis} {weather}"),
            f => panic!("{f:?}"),
        }
    }
}

#[test]
fn fog_baked_in_rows_is_the_same_as_all_at_once() {
    use vox_core::weather::{Climate, Weather};
    let detail = fog_detail();
    let mut fog = Weather::new(Climate::preset("fog", 0.0).unwrap(), 3);
    fog.step(60.0);
    let centre = Vec3::new(5.0, 12.0, -3.0);
    let whole = bake_fog(&fog, Style::Sea, &detail, 7.0, centre);
    let mut rows = Vec::new();
    while rows.len() < whole.len() {
        let k = rows.len() / (VOL[0] * VOL[1]);
        bake_fog_rows(&fog, Style::Sea, &detail, 7.0, centre, k..k + FOG_ROWS_PER_FRAME, &mut rows);
    }
    assert_eq!(rows, whole);
    // rows past the end add nothing
    bake_fog_rows(&fog, Style::Sea, &detail, 7.0, centre, VOL[2]..VOL[2] + 4, &mut rows);
    assert_eq!(rows.len(), whole.len());
}

#[test]
fn fog_from_the_weather() {
    use vox_core::weather::{Climate, Weather};
    let detail = fog_detail();
    assert_eq!(detail.len(), VOL[0] * VOL[1] * VOL[2]);
    let mean = |b: &[u8]| b.iter().map(|v| *v as f32).sum::<f32>() / b.len() as f32;
    let mut clear = Weather::new(Climate::preset("clear", 0.0).unwrap(), 3);
    clear.step(60.0);
    let mut fog = Weather::new(Climate::preset("fog", 0.0).unwrap(), 3);
    fog.step(60.0);
    let a = bake_fog(&clear, Style::Earth, &detail, 0.0, Vec3::new(0.0, 12.0, 0.0));
    let b = bake_fog(&fog, Style::Earth, &detail, 0.0, Vec3::new(0.0, 12.0, 0.0));
    assert!(mean(&b) > mean(&a) * 5.0 + 1.0, "fog is thicker than clear air: {} {}", mean(&a), mean(&b));
    // Limbo always has its mist, thicker low down
    let v = bake_fog(&clear, Style::Limbo, &detail, 0.0, Vec3::new(0.0, 12.0, 0.0));
    let [nx, ny, _] = VOL;
    let layer = |y: usize| (0..VOL[2]).map(|k| (0..nx).map(|i| v[(k * ny + y) * nx + i] as f32).sum::<f32>()).sum::<f32>();
    assert!(layer(0) > layer(ny - 1));
    // the detail drifts with the wind
    assert_ne!(bake_fog(&fog, Style::Earth, &detail, 0.0, Vec3::new(0.0, 12.0, 0.0)), bake_fog(&fog, Style::Earth, &detail, 30.0, Vec3::new(0.0, 12.0, 0.0)));
}

#[test]
fn halves() {
    for v in [0.0f32, 1.0, -2.5, 0.5, 65504.0, 1e-3, 3.25] {
        let back = half_to_f32(f16_bits(v));
        assert!((back - v).abs() <= v.abs() * 1e-3 + 1e-4, "{v} -> {back}");
    }
    assert_eq!(f16_bits(1e9), 0x7c00);
}

fn half_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    if e == 0 { s * m * 2f32.powi(-24) } else { s * (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

#[test]
fn the_cube() {
    let img = sky_cube(&sky_at(Style::Earth, 12.0), 8);
    let d = img.data.as_ref().unwrap();
    assert_eq!(d.len(), 8 * 8 * 6 * 8);
    let px = |face: usize, x: usize, y: usize, ch: usize| {
        let o = ((face * 64) + y * 8 + x) * 8 + ch * 2;
        half_to_f32(u16::from_le_bytes([d[o], d[o + 1]]))
    };
    // straight up is blue; looking down is dark ground
    assert!(px(2, 4, 4, 2) > px(2, 4, 4, 0));
    assert!(px(3, 4, 4, 1) < px(2, 4, 4, 1));
}

#[test]
fn planet_cover_blends_here_and_upwind() {
    // the grid and the planet agree: that cover
    assert!((planet_cover(0.5, 0.5, 0.5) - 0.5).abs() < 1e-6);
    // the grid's cover and the planet's here halve, then the upwind half: 0.25 with no cloud upwind
    assert!((planet_cover(1.0, 0.0, 0.0) - 0.25).abs() < 1e-6);
    // no cloud here, a full sky upwind: half
    assert!((planet_cover(0.0, 0.0, 1.0) - 0.5).abs() < 1e-6);
    assert_eq!(planet_cover(2.0, 2.0, 2.0), 1.0);
    assert_eq!(planet_cover(0.0, 0.0, 0.0), 0.0);
}

#[test]
fn cumulus_fills_the_clear_sky() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(with_cumulus(0.3, 0.0), 0.3));
    assert!(near(with_cumulus(0.0, 0.4), 0.4));
    assert!((with_cumulus(0.5, 0.5) - 0.75).abs() < 1e-6);
    assert_eq!(with_cumulus(1.0, 0.6), 1.0);
    assert!(near(with_cumulus(0.3, f32::NAN), 0.3));
    assert_eq!(with_cumulus(2.0, 2.0), 1.0);
}

#[test]
fn upwind_is_back_along_the_wind() {
    // still air: the column itself, and a NaN wind is still too
    assert_eq!(upwind_column(100, 100, [0.0, 0.0]), [100, 100]);
    assert_eq!(upwind_column(100, 100, [f32::NAN, 0.0]), [100, 100]);
    // blowing to +x at 10 m/s: 2000 m back is 8000 blocks to -x
    assert_eq!(upwind_column(100, 100, [10.0, 0.0]), [100 - 8000, 100]);
    // blowing to +z (south) at 5 m/s: 8000 blocks to -z
    assert_eq!(upwind_column(0, 0, [0.0, 5.0]), [0, -8000]);
}

#[test]
fn storms_and_blizzards_cut_the_sight() {
    assert_eq!(visibility_factor(0.0, 0.0), 1.0);
    assert!((visibility_factor(0.0, 1.0) - 0.15).abs() < 1e-6);
    assert!((visibility_factor(1.0, 0.0) - 0.6).abs() < 1e-6);
    assert!((visibility_factor(1.0, 1.0) - 0.09).abs() < 1e-6);
    // a blizzard cuts more than a storm of the same strength
    assert!(visibility_factor(0.0, 0.5) < visibility_factor(0.5, 0.0));
    // out-of-range inputs are held to 0..1
    let f = visibility_factor(9.0, -3.0);
    assert!((f - 0.6).abs() < 1e-6);
}

#[test]
fn the_sky_blends_between_100_and_20_km() {
    // the orbit's above 100 km, the earth's below 20, half and half midway
    assert_eq!(orbit_weight(250.0), 1.0);
    assert_eq!(orbit_weight(100.0), 1.0);
    assert!((orbit_weight(60.0) - 0.5).abs() < 1e-6);
    assert_eq!(orbit_weight(20.0), 0.0);
    assert_eq!(orbit_weight(2.0), 0.0);
    let (earth, orbit) = (earth_at(12.0), orbit_at(12.0));
    let top = altitude_look(earth, orbit, 250.0);
    assert_eq!(top.style, Style::Orbit);
    assert_eq!(top.zenith, orbit.zenith);
    let low = altitude_look(earth, orbit, 2.0);
    assert_eq!(low.style, Style::Earth);
    assert_eq!(low.zenith, earth.zenith);
    // between: the colours, the light and the haze lie between the two, and the style is the
    // one with the larger weight
    let mid = altitude_look(earth, orbit, 60.0);
    assert!(mid.zenith.z > orbit.zenith.z && mid.zenith.z < earth.zenith.z);
    assert!(mid.visibility > earth.visibility && mid.visibility < orbit.visibility);
    let (a, b) = (earth.lux.min(orbit.lux), earth.lux.max(orbit.lux));
    assert!(mid.lux > a && mid.lux < b);
    assert_eq!(altitude_look(earth, orbit, 80.0).style, Style::Orbit);
    assert_eq!(altitude_look(earth, orbit, 40.0).style, Style::Earth);
    assert_eq!(mid.altitude_km, 60.0);
}

#[test]
fn the_re_entry_glow_peaks_at_70_km() {
    assert_eq!(reentry_glow(30.0), 0.0);
    assert_eq!(reentry_glow(40.0), 0.0);
    assert!((reentry_glow(70.0) - 1.0).abs() < 1e-6);
    assert_eq!(reentry_glow(120.0), 0.0);
    assert_eq!(reentry_glow(200.0), 0.0);
    assert!(reentry_glow(55.0) > 0.0 && reentry_glow(55.0) < 1.0);
    assert!(reentry_glow(95.0) > 0.0 && reentry_glow(95.0) < 1.0);
    // the look carries it
    assert!((altitude_look(earth_at(12.0), orbit_at(12.0), 70.0).glow - 1.0).abs() < 1e-6);
}

#[test]
fn the_rim_closes_in_as_you_come_down() {
    // 2 km up the planet's edge is only 1.4 degrees below eye level
    let limb = orbit_limb(2.0);
    assert!((limb.asin().to_degrees() + 1.44).abs() < 0.05, "{}", limb.asin().to_degrees());
    assert!(orbit_limb(2.0) > orbit_limb(100.0) && orbit_limb(100.0) > orbit_limb(250.0));
    assert!(orbit_ground(Vec3::new(1.0, -0.03, 0.0).normalize(), 2.0).is_some(), "below the rim");
    assert!(orbit_ground(Vec3::new(1.0, -0.02, 0.0).normalize(), 2.0).is_none(), "above the rim");
    assert!(orbit_ground(Vec3::NEG_Y, 2.0).is_some_and(|n| (n - Vec3::Y).length() < 1e-4));
}

#[test]
fn a_tiles_map_fades_with_the_height_over_the_ground() {
    assert_eq!(tile_map_weight(0.0), 0.0);
    assert_eq!(tile_map_weight(TILE_MAP_GONE_M), 0.0);
    assert_eq!(tile_map_weight(TILE_MAP_FULL_M), 1.0);
    assert_eq!(tile_map_weight(2000.0), 1.0);
    let mut last = 0.0;
    for m in (200..=600).step_by(20) {
        let w = tile_map_weight(m as f32);
        assert!(w >= last, "{m} m: {w} after {last}");
        last = w;
    }
    assert!(tile_map_weight(400.0) > 0.4 && tile_map_weight(400.0) < 0.6);
}

#[test]
fn the_haze_reaches_further_the_higher_you_are() {
    // on the ground, and up to where the map starts to show, it is the weather's
    assert_eq!(height_visibility(520.0, 0.0), 520.0);
    assert_eq!(height_visibility(520.0, TILE_MAP_GONE_M), 520.0);
    let mut last = 520.0;
    for m in (200..=3000).step_by(100) {
        let v = height_visibility(520.0, m as f32);
        assert!(v >= last);
        last = v;
    }
    // from 2 km up the ground below is seen: well past the distance to it
    assert!(height_visibility(520.0, 2000.0) > 10_000.0);
}

#[test]
fn the_map_stays_below_you_until_the_rings_are_built() {
    // nothing missing: the height alone decides, as before
    for a in [0.0, 150.0, 400.0, 800.0] {
        assert_eq!(tile_map_weight_with(a, 0.0), tile_map_weight(a));
    }
    // on the ground with a quarter or more of the rings missing, the map fills their holes in full
    assert_eq!(tile_map_weight_with(5.0, 0.25), 1.0);
    assert_eq!(tile_map_weight_with(5.0, 1.0), 1.0);
    // a few missing: some of it
    assert!((tile_map_weight_with(5.0, 0.1) - 0.4).abs() < 1e-6);
    // never less than the height's weight, and nonsense counts as none missing
    assert_eq!(tile_map_weight_with(800.0, 0.05), 1.0);
    assert_eq!(tile_map_weight_with(5.0, f32::NAN), tile_map_weight(5.0));
    assert_eq!(tile_map_weight_with(5.0, -3.0), tile_map_weight(5.0));
}

#[test]
fn a_tile_hangs_over_itself() {
    use serde_json::json;
    let below = vox_core::biome::planet_below(&json!({
        "planet_below": {"seed": 7, "size": [200, 200], "version": 3, "over": [39, 154]}
    }))
    .unwrap();
    let src = Source::Planet { planet: below.planet.clone(), origin: [39 * TILE, 154 * TILE], sky: below.sky.clone() };
    let tile = src.planet_below().unwrap();
    assert_eq!(tile.over, below.over);
    assert!(std::sync::Arc::ptr_eq(&tile.planet, &below.planet));
    assert!(Source::One(vox_core::biome::table().id("sea").unwrap()).planet_below().is_none());
}

#[test]
fn the_planet_below_is_homes_own_map() {
    use serde_json::json;
    let below = vox_core::biome::planet_below(&json!({
        "planet_below": {"seed": 7, "size": [200, 200], "version": 3, "over": [39, 154]}
    }))
    .unwrap();
    assert_eq!(below.over, [39 * TILE, 154 * TILE]);
    let map = planet_map(&below.planet, below.sky.as_ref(), below.over[0], 0.0);
    assert_eq!(map.len(), MAP_N * MAP_N * 4);
    // the yard is meadow, and the texel under the station is the ground at its own sample point
    let ground = below.planet.natural_column(below.over[0], below.over[1]);
    assert_eq!(vox_core::biome::table().get(ground.biome).id, "meadow");
    let span = Vec2::new((200 * TILE) as f32, (200 * TILE) as f32) * vox_core::BLOCK_M / 1000.0;
    let over_z_km = below.over[1] as f32 * vox_core::BLOCK_M / 1000.0;
    let (i, j) = map_texel(map_uv(Vec2::ZERO, over_z_km, span));
    assert_eq!(i, MAP_N / 2);
    let (x, z) = (below.over[0], (j as i64 * 200 * i64::from(TILE) / MAP_N as i64) as i32);
    let at = (j * MAP_N + i) * 4;
    assert_eq!(map[at..at + 3], map_colour(&below.planet.natural_column(x, z)));
    // the whole map is there: water and land both
    let texel = |i: usize, j: usize| &map[(j * MAP_N + i) * 4..][..3];
    let sea = map_colour(&Column { height: SEA - 40, water: SEA, biome: vox_core::biome::table().id("sea").unwrap(), river: false, ice: false });
    assert!((0..MAP_N).any(|i| (0..MAP_N).any(|j| texel(i, j) == sea)), "no sea on the map");
    let distinct: std::collections::HashSet<&[u8]> = (0..MAP_N).flat_map(|j| (0..MAP_N).map(move |i| (i, j))).map(|(i, j)| texel(i, j)).collect();
    assert!(distinct.len() > 8, "{} colours", distinct.len());
    // the map's north and south edge rows are ice all along, so what the clamp repeats past them is
    let ice = map_colour(&Column { height: SEA + 10, water: 0, biome: vox_core::biome::table().id("ice_cap").unwrap(), river: false, ice: true });
    assert!((0..MAP_N).all(|i| texel(i, 0) == ice && texel(i, MAP_N - 1) == ice), "the edge rows are not all ice");
    // settings that name no planet, or another version of it, give none
    assert!(vox_core::biome::planet_below(&json!({})).is_none());
    assert!(vox_core::biome::planet_below(&json!({"planet_below": {"seed": 7, "size": [200, 200], "version": 1, "over": [0, 0]}})).is_none());
}

#[test]
fn the_map_repeats_east_west_and_clamps_north_south() {
    let span = Vec2::new(51.2, 51.2);
    let half = 0.5 / MAP_N as f32;
    // the station's point: column MAP_N/2, and the row of its distance from the north edge
    let uv = map_uv(Vec2::ZERO, 38.4, span);
    assert!((uv.x - (0.5 + half)).abs() < 1e-6 && (uv.y - (0.75 + half)).abs() < 1e-6);
    assert_eq!(map_texel(uv), (MAP_N / 2, MAP_N * 3 / 4));
    // a whole span east or west is the same texel: u repeats
    for k in [-3.0, -1.0, 1.0, 7.0] {
        let there = map_texel(map_uv(Vec2::new(5.0 + k * span.x, 0.0), 38.4, span));
        assert_eq!(there, map_texel(map_uv(Vec2::new(5.0, 0.0), 38.4, span)), "{k} spans east");
    }
    // past the north or south end, v clamps to the first or last row, whatever u
    let north = map_texel(map_uv(Vec2::new(3.0, -500.0), 38.4, span));
    assert_eq!(north.1, 0);
    let south = map_texel(map_uv(Vec2::new(3.0, 500.0), 38.4, span));
    assert_eq!(south.1, MAP_N - 1);
    // and a span south is not the same row as here: v does not repeat
    assert_ne!(map_texel(map_uv(Vec2::new(0.0, 51.2), 10.0, span)).1, map_texel(map_uv(Vec2::new(0.0, 0.0), 10.0, span)).1);
}

#[test]
fn the_globe_maps_the_whole_planet_onto_the_map() {
    let (span, lat0) = (140.0, 12.0);
    let up = Vec3::Y;
    // under the station: its own column, and the row of its latitude
    let (i, j) = map_texel(globe_uv(up, lat0, span));
    assert_eq!(i, MAP_N / 2);
    let expect = ((span / 2.0 - lat0) / span * MAP_N as f32) as usize;
    assert!(j.abs_diff(expect) <= 1, "{j} vs {expect}");
    // the station's row agrees with the planet's own rows for the yard's tile
    let below = vox_core::biome::planet_below(&serde_json::json!({
        "planet_below": {"seed": 7, "size": [200, 200], "version": 3, "over": [39, 154]}
    }))
    .unwrap();
    let z = below.over[1];
    let lat = below.planet.latitude_mdeg(z) as f32 / 1000.0;
    let (_, jz) = map_texel(globe_uv(up, lat, f32::from(below.planet.params.lat_span_deg)));
    let row = (i64::from(z) * MAP_N as i64 / (200 * i64::from(TILE))) as usize;
    assert!(jz.abs_diff(row) <= 1, "{jz} vs {row}");
    // 90 degrees east of a station on the equator: a quarter
    // of the way round, to the east
    let (i, _) = map_texel(globe_uv(Vec3::X, 0.0, span));
    assert_eq!(i, MAP_N / 2 + MAP_N / 4);
    let (i, _) = map_texel(globe_uv(-Vec3::X, 0.0, span));
    assert_eq!(i, MAP_N / 2 - MAP_N / 4);
    // the far side of the planet is half a map round: the columns wrap
    let (i, _) = map_texel(globe_uv(Vec3::new(1e-4, -1.0, 0.0), 0.0, span));
    assert!(i == MAP_N - 1 || i == 0, "{i}");
    // north of the span's north edge, and south of its south, is the first and last row: ice
    let north = Vec3::new(0.0, 80f32.to_radians().cos(), -80f32.to_radians().sin());
    assert_eq!(map_texel(globe_uv(north, 0.0, span)).1, 0);
    assert_eq!(map_texel(globe_uv(Vec3::new(north.x, north.y, -north.z), 0.0, span)).1, MAP_N - 1);
    // inside it the rows run north to south
    let inside = Vec3::new(0.0, 30f32.to_radians().cos(), -30f32.to_radians().sin());
    let j = map_texel(globe_uv(inside, 0.0, span)).1;
    assert!(j > 0 && j < MAP_N / 2, "{j}");
    // the globe takes over with altitude, and only there
    assert_eq!(globe_weight(10.0), 0.0);
    assert_eq!(globe_weight(250.0), 1.0);
    assert!(globe_weight(70.0) > 0.0 && globe_weight(70.0) < 1.0);
}

/// Tempest's moons as docs/design/moons.md gives them, on a small planet.
fn moon_planet() -> Planet {
    use vox_core::planet::MoonSpec;
    let params = Params {
        moons: vec![
            MoonSpec { name: "Lantern".into(), period_mday: 8_000, incl_deg: 6, start_permille: 120, radius_mdeg: 900, colour: [226, 232, 244], tide_cm: 80, ..MoonSpec::default() },
            MoonSpec { name: "Ember".into(), period_mday: 1_700, incl_deg: 14, start_permille: 610, radius_mdeg: 260, colour: [255, 150, 110], tide_cm: 30, ..MoonSpec::default() },
        ],
        sun_tide_cm: 20,
        ..Params::default()
    };
    Planet::new(7, [4, 3], params).unwrap()
}

#[test]
fn a_planet_without_moons_keeps_its_sky() {
    let p = Planet::new(7, [4, 3], Params::default()).unwrap();
    assert!(planet_moons(&p, 0, 0, 12_345.0).is_none());
}

#[test]
fn a_planets_moons_rise_and_set_and_light_the_night() {
    let p = moon_planet();
    let day = f64::from(p.params.day_s);
    let (mut up, mut down, mut keyed) = (0, 0, 0);
    for k in 0..400 {
        let t = f64::from(k) * day * 0.137;
        let m = planet_moons(&p, 0, 0, t).expect("a planet with moons");
        assert!(m.tide_m <= 0.0 && m.tide_m >= -2.0, "tide {}", m.tide_m);
        for (moon, lit) in m.moons.iter().zip(m.lit) {
            assert!((0.0..=1.0).contains(&lit));
            match moon {
                Some(moon) => {
                    up += 1;
                    assert!((moon.dir.length() - 1.0).abs() < 1e-3 && moon.dir.y >= -moon.radius);
                }
                None => down += 1,
            }
        }
        let hour = planet_hour(&p, 0, t);
        let lat = p.latitude_mdeg(0) as f32 / 1000.0;
        let look = with_moons(earth_with_sun(planet_sun(&p.params, lat, hour, t)), &m);
        if look.night > 0.9 && look.key != look.sun {
            keyed += 1;
            assert!(look.moons.iter().flatten().any(|moon| moon.dir == look.key), "the key light is a moon that is up");
        }
        assert!(look.lux.is_finite() && look.lux > 0.0);
    }
    assert!(up > 100 && down > 100, "{up} up, {down} down");
    assert!(keyed > 10, "moonlit nights: {keyed}");
}

#[test]
fn the_sea_style_keeps_its_light_but_shows_the_real_moons() {
    let p = moon_planet();
    let m = planet_moons(&p, 0, 0, 5_000.0).unwrap();
    let sea = sea_at(23.0);
    let look = with_moons(sea, &m);
    assert_eq!(look.lux, sea.lux);
    assert_eq!(look.moons, m.moons.map(|o| o.map(|moon| Moon { glow: moon.glow * (1.0 - 0.8 * (1.0 - sea.night)), ..moon })));
    // the other styles keep their own moons
    let islands = islands_at(2.0);
    assert_eq!(with_moons(islands, &m), islands);
}

#[test]
fn the_water_shader_knows_where_the_sea_is() {
    // water.wesl lowers the open tops at the sea's surface: `terrain::SEA` plus a source's 0.88
    let src = include_str!("../../../../assets/shaders/water.wesl");
    let line = src.lines().find(|l| l.starts_with("const SEA_SURFACE: f32 = ")).expect("SEA_SURFACE in water.wesl");
    let v: f32 = line.trim_start_matches("const SEA_SURFACE: f32 = ").trim_end_matches(';').parse().unwrap();
    assert_eq!(v, SEA as f32 + 0.88);
}

#[test]
fn topdown_sky_hides_the_dome_only_below_thirty_degrees_of_pitch() {
    let down = |deg: f32| -deg.to_radians().sin();
    // Diablo's own tilts: 38 degrees close in, 62 far out
    assert!(topdown_sky(down(38.0), false));
    assert!(topdown_sky(down(62.0), false));
    assert!(topdown_sky(down(90.0), false));
    // shallower than 30 degrees, level, or looking up: the sky is on the screen
    assert!(!topdown_sky(down(29.0), false));
    assert!(!topdown_sky(down(0.0), false));
    assert!(!topdown_sky(down(-20.0), false));
}

#[test]
fn topdown_sky_keeps_the_dome_where_it_draws_the_planet_and_on_bad_input() {
    let steep = -0.9;
    assert!(!topdown_sky(steep, true), "orbit, the moon and the fall from space keep their dome");
    assert!(!topdown_sky(f32::NAN, false));
    assert!(!topdown_sky(f32::NEG_INFINITY, false));
}

#[test]
fn topdown_sky_keeps_the_dome_while_the_planets_map_is_drawn() {
    // a planet tile draws its map below you only above TILE_MAP_GONE_M
    assert!(map_below_shown(true, Some(TILE_MAP_GONE_M + 1.0)));
    assert!(!map_below_shown(true, Some(TILE_MAP_GONE_M)));
    assert!(!map_below_shown(true, Some(2.0)));
    // the descent world has no ground height and always draws it
    assert!(map_below_shown(true, None));
    // no planet below: nothing to keep
    assert!(!map_below_shown(false, None));
    assert!(!map_below_shown(false, Some(1000.0)));
    // so a steep camera keeps the dome exactly then
    let steep = -0.9;
    assert!(!topdown_sky(steep, map_below_shown(true, None)));
    assert!(!topdown_sky(steep, map_below_shown(true, Some(500.0))));
    assert!(topdown_sky(steep, map_below_shown(true, Some(50.0))));
}
