//! The world's weather: ground, sun, the planet's forcing and sky, the prestep (moved verbatim from world.rs, G2).

use super::*;

/// The ground a settings' `floor` gives, scaled by the block size (as it always was).
pub(super) fn ground_of(set: &serde_json::Value, block_size: f32) -> f32 {
    set.get("floor").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * block_size
}

/// The sun a settings' sky and time give: the earth's by the hour, a steady half for any other sky.
pub(super) fn sun_for(set: &serde_json::Value) -> f32 {
    match set.get("sky").and_then(|v| v.as_str()) {
        Some("earth") | None => sun_at(set.get("time").and_then(|v| v.as_f64()).unwrap_or(15.0) as f32),
        _ => 0.5,
    }
}

/// The weather a world runs with `climate`: none when its settings say "none" (no air to
/// simulate or send), else the weather with the sun the settings give, the air settled before
/// anyone arrives. The settling is `VOX_WEATHER_PRESTEP` seconds (default 120, at most 3600): a
/// test knob, so a shot can start with the weather already in its state (`tools/dev/state_shots.sh`).
/// A planet's tile takes the planet's air over its grid (`planet_forcing`); other worlds keep one climate.
/// `sky` is the config's shared sky, if the host set one (see `planet_sky`).
pub(super) fn weather_from(
    climate: Climate,
    set: &serde_json::Value,
    seed: u32,
    tile: Option<&vox_core::terrain::Tile>,
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> Option<Weather> {
    let airless = set.get("weather").and_then(|v| v.as_str()) == Some("none");
    (!airless).then(|| {
        let mut weather = Weather::new(climate, seed);
        weather.sun = sun_for(set);
        // before the first step: the targets are set and the air starts at them, as a new weather does
        if let Some(forcing) = tile.and_then(|t| planet_forcing(t, weather.origin, sky)) {
            weather.set_forcing(Some(forcing));
        }
        // one step: Weather::step cuts it into pieces of 2 s itself (exact in time, unlike
        // a loop of odd-sized steps, which leaves the clock a rounding short of its total)
        weather.step(prestep_secs());
        // the forcing's zero was set before the prestep moved the weather's clock on: put it back, so
        // the sky is read at the planet's time now (t0 + time), not a prestep ahead of the wall clock
        if let (Some(planet), Some(f)) = (tile.and_then(|t| t.planet.as_ref()), weather.forcing.as_mut()) {
            let unix_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            f.t0 = vox_core::planet::planet_time(&planet.params, unix_s) - weather.time;
        }
        weather
    })
}

/// A planet tile's forcing for its weather (`vox_core::weather::Forcing`): the planet's sky over the
/// grid, whose corner is the tile's origin plus the grid's origin (`origin`, in metres; a block is
/// `BLOCK_M`), and the planet's time now. None for a world that is not a planet's tile.
pub(super) fn planet_forcing(
    tile: &vox_core::terrain::Tile,
    origin: [f32; 2],
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> Option<vox_core::weather::Forcing> {
    let planet = tile.planet.as_ref()?;
    let unix_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let grid = |m: f32| (m / vox_core::BLOCK_M).round() as i32;
    Some(vox_core::weather::Forcing {
        sky: planet_sky(planet, sky),
        // saturating, as `terrain.rs` does: the tile's index comes from its world id, and the sum must not wrap
        corner: [
            tile.at[0].saturating_mul(vox_core::terrain::TILE).saturating_add(grid(origin[0])),
            tile.at[1].saturating_mul(vox_core::terrain::TILE).saturating_add(grid(origin[1])),
        ],
        t0: vox_core::planet::planet_time(&planet.params, unix_s),
        every: 10.0,
    })
}

/// A planet tile's catch-up after it was closed (`Weather::catch_up`): the snow and puddles the
/// planet's weather would have left between `saved_at` (unix seconds, the save's wall time) and
/// `now`. Nothing for a world that is not a planet's tile, one with no air, or one saved before
/// `saved_at` was kept.
pub(super) fn catch_up_planet(weather: &mut Option<Weather>, tile: Option<&vox_core::terrain::Tile>, saved_at: Option<u64>, now: u64) {
    let (Some(w), Some(planet), Some(saved)) = (weather.as_mut(), tile.and_then(|t| t.planet.as_ref()), saved_at) else { return };
    let at = |unix: u64| vox_core::planet::planet_time(&planet.params, unix as f64);
    w.catch_up(at(saved), at(now));
}

/// The planet's sky over a tile: the host's shared sky when the config has one (so a planet's tiles
/// hold one `Arc`), else the planet's own (`Formula`). A test puts its own sky in place
/// (`TEST_SKY`), read on the test's thread only.
pub(super) fn planet_sky(
    planet: &std::sync::Arc<vox_core::planet::Planet>,
    sky: Option<&std::sync::Arc<dyn vox_core::planet::PlanetWeather>>,
) -> std::sync::Arc<dyn vox_core::planet::PlanetWeather> {
    if let Some(sky) = sky {
        return sky.clone();
    }
    #[cfg(test)]
    {
        if let Some(sky) = TEST_SKY.with(|s| s.borrow().clone()) {
            return sky;
        }
    }
    std::sync::Arc::new(vox_core::planet::Formula { planet: planet.clone() })
}
