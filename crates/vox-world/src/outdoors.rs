//! A world's sky and light, in one of five styles the world chooses (its level's `"world":
//! {"sky": …}`):
//!
//! - **earth:** a sun that moves with the time of day, blue overhead, a warm horizon at dusk,
//!   clouds drifting on the wind, stars and moonlight at night.
//! - **limbo:** the white place before you spawn: an endless polished floor (`shaders/floor.wesl`)
//!   going into white fog that is the sky's own white, so no horizon shows; no moons.
//! - **islands:** fog without end in every direction, dark, with three moons (a great pale one,
//!   a red one, a small cold one) veiled behind it; lit by the pale moon and by fire.
//! - **sea:** a storm at night over open water: a sky black overhead and slate at the horizon,
//!   one low moon breaking through and laying a cold path across the waves.
//! - **orbit:** 250 km up: black space full of stars and a hard white sun; the planet below,
//!   its edge 15.8° under eye level (where the horizon really is from that height), turning
//!   slowly beneath with clouds, oceans that catch the sun, and cities on the night side; a
//!   thin blue line of atmosphere along its rim. As the clock runs you pass into its shadow.
//!
//! With a `"planet_below"` setting (the orbit world: the planet home, and the tile the station
//! hangs over) the sky follows the true altitude, in km ([`vox_core::travel::descent_altitude_km`]
//! falling from the station): the orbit look above 100 km, the earth look below 20 km and a blend
//! between ([`altitude_look`]), with a re-entry glow round the faller from about 120 to 40 km
//! ([`reentry_glow`]). The planet drawn from orbit is home's own map (land, sea, ice and biomes
//! from its natural ground) with its weather's cloud cover, in a texture made once ([`planet_map`]).
//! On a planet tile the altitude is the height over sea level, and the tile's own planet is drawn
//! below you from higher than [`TILE_MAP_GONE_M`] over the ground (in full from [`TILE_MAP_FULL_M`]),
//! with the haze reaching further as you rise ([`height_visibility`]), so the fall from orbit shows
//! the same ground across the crossing. Worlds without either are unchanged.
//!
//! A world can also set how its water looks (`"water": {"colour": [r, g, b], "swell": metres,
//! "opacity": 0-1}`): the colour it's tinted, how high its swell rolls, and how much it hides
//! what's under it (see `shaders/water.wesl`).
//!
//! Either way the same sky (without its small detail) is drawn into an environment map, so the
//! whole sky lights the world softly and shows in glass, metal and water; haze takes the
//! horizon's colour and reaches as far as the weather lets you see; the nearest lamps, fires and
//! props' lights light up (lamps and prop lights when they are on, fires always, flickering). The weather is made visible too
//! ([`weather_look`]): a volume of fog baked from the simulation round the camera (High
//! quality), rain or snow, and flames and water moving with the wind.
//!
//! The time: `world:time:16.5` (hours), `world:time:auto` (a day every 24 minutes; in Limbo nothing
//! visible changes). `world:clouds:0.6`. On a planet tile the planet's clock sets the time and the
//! sun instead (wall time, the place's longitude and latitude, and the season, as ADR 0008 says):
//! `world:time:<hours>` sets the hour by hand for testing, and `world:time:auto` gives it back to
//! the clock.

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, FogVolume, NotShadowCaster, NotShadowReceiver, VolumetricFog, VolumetricLight},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
    shader::ShaderRef,
};

use crate::{FillLight, KeyLight, RimLight, WorldRender as Studio};
use crate::detail::Detail;
use crate::client::{LightKind, WorldClient};
use crate::props::{PropCache, light_spots};
use crate::entities::WorldEntities;
use vox_core::noise::value_noise_periodic;
use vox_core::weather::Weather;
use vox_core::biome::{PlanetBelow, Source};
use vox_core::planet::{Column, Params, Planet, PlanetWeather, Sky, declination_deg, planet_time};
use vox_core::terrain::{SEA, TILE};
use vox_core::travel::descent_altitude_km;

/// Faces of the sky cube used for lighting, in pixels.
const ENV_SIZE: u32 = 64;
/// Lamps, fires and prop lights lit at once: the nearest ones.
const LIGHTS: usize = 12;
/// Light a prop light of power 1 gives (candela). A lamp is power 3, as the lamps' 90 000 is.
const PROP_LIGHT: f32 = 30_000.0;
/// The lamp's and the fire's colours; a prop's colour name resolves to one of them (or warm white).
pub(crate) const LAMP_RGB: [f32; 3] = [1.0, 0.78, 0.5];
pub(crate) const FIRE_RGB: [f32; 3] = [1.0, 0.52, 0.18];

/// How a pool light is driven each frame: a lamp or a fire, or a prop's light (its power, the
/// flicker phase if its prop flickers, and whether it is on after dark, so it fades with the lamps).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drive {
    Fire,
    Lamp,
    Prop { power: f32, flicker: Option<f32>, night: bool },
}

/// A prop light's brightness (candela) at clock time `clock`: its power, times its flicker, and for
/// a light that is on after dark, times the lamps' level, so it fades in and out with the lamps.
/// Always and state lights are not scaled by the lamps.
fn prop_light_intensity(power: f32, flicker: Option<f32>, night: bool, lamps_lit: f32, clock: f64) -> f32 {
    let base = PROP_LIGHT * power * flicker.map_or(1.0, |phase| crate::props::flicker(clock, phase));
    if night { base * lamps_lit } else { base }
}
/// A day in real seconds when the clock runs.
const DAY: f32 = 24.0 * 60.0;
const SKY_RADIUS: f32 = 450.0;

/// The sky shader's inputs (`shaders/sky.wesl`).
#[derive(ShaderType, Debug, Clone, Copy, Default, PartialEq)]
pub struct SkyUniform {
    /// towards the sun
    pub sun: Vec4,
    pub zenith: Vec4,
    pub horizon: Vec4,
    pub ground: Vec4,
    pub sun_colour: Vec4,
    /// x: night (0-1), y: cloud cover (0-1), z: cloud brightness, w: style (0 earth, 1 fog, 2 Limbo, 3 orbit)
    pub misc: Vec4,
    /// three moons: direction and angular radius (radians); colour and glow
    pub moon_a: Vec4,
    pub moon_b: Vec4,
    pub moon_c: Vec4,
    pub moon_a_colour: Vec4,
    pub moon_b_colour: Vec4,
    pub moon_c_colour: Vec4,
    /// x, z: the wind (m/s) the clouds drift on; w: how grey the clouds are (rain)
    pub wind: Vec4,
    /// x: the altitude (km) the planet is seen from, y: the re-entry glow (0-1)
    pub orbit: Vec4,
    /// the planet's map texture: x: 1 when there is one, y, z: the km it spans east and south,
    /// w: the km from its north edge to the point the station hangs over
    pub map: Vec4,
    /// the planet's map drawn as the whole globe: x: the latitude (degrees) of the point the
    /// station hangs over, y: the latitudes the map spans (degrees), z: how much of the globe
    /// mapping there is against the true-scale one (0-1, [`globe_weight`])
    pub globe: Vec4,
    /// x: how much of the planet below the earth look draws where there is a map (1 in the orbit's
    /// descent; on a planet's tile [`tile_map_weight`]); y: the km east of the map's rolled column
    /// the eye is (0 in the orbit's descent)
    pub tile: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub sky: SkyUniform,
    /// the planet's map (`planet_map`), drawn on the planet in orbit; none: the procedural planet
    #[texture(1)]
    #[sampler(2)]
    pub map: Option<Handle<Image>>,
}

impl Material for SkyMaterial {
    /// The dome's depth is 0 (infinity), see `shaders/sky.wesl`.
    fn vertex_shader() -> ShaderRef {
        "shaders/sky.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
pub struct SkyDome;

/// Limbo's endless floor (`shaders/floor.wesl`).
pub type FloorMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, FloorExt>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct FloorExt {
    /// seam spacing (m), seam strength, ripple strength
    #[uniform(100)]
    pub params: Vec4,
}

impl bevy::pbr::MaterialExtension for FloorExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/floor.wesl".into()
    }
}

/// Rain or snow round the camera (`shaders/rain.wesl`).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct RainMaterial {
    /// how hard (0-1), snow (0/1), wind x, wind z
    #[uniform(0)]
    pub params: Vec4,
}

impl Material for RainMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/rain.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
pub struct EndlessFloor;

#[derive(Component)]
pub struct RainRig;

#[derive(Component)]
pub struct FogBox;

/// Three open cylinders round the camera (radius 2.5, 5 and 9 m, 16 m tall), seen from inside
/// and out; uv in metres round and up; the colour's red says which (0, 0.5, 1).
fn rain_mesh() -> Mesh {
    let mut pos = Vec::new();
    let mut nrm = Vec::new();
    let mut uv = Vec::new();
    let mut col = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for (layer, r) in [2.5f32, 5.0, 9.0].into_iter().enumerate() {
        let segs = 28;
        let base = pos.len() as u32;
        for i in 0..=segs {
            let a = i as f32 / segs as f32 * TAU;
            let (x, z) = (a.cos() * r, a.sin() * r);
            for y in [-8.0f32, 8.0] {
                pos.push([x, y, z]);
                nrm.push([a.cos(), 0.0, a.sin()]);
                uv.push([a * r, y + 8.0]);
                col.push([layer as f32 / 2.0, 1.0, 1.0, 1.0]);
            }
        }
        for i in 0..segs as u32 {
            let (a, b, c, d) = (base + i * 2, base + i * 2 + 1, base + i * 2 + 2, base + i * 2 + 3);
            idx.extend_from_slice(&[a, c, b, b, c, d, a, b, c, b, d, c]);
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(bevy::mesh::Indices::U32(idx))
}

#[derive(Component)]
pub struct PoolLight;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Earth,
    /// Limbo: an endless white space, the place before you spawn
    Limbo,
    /// floating islands in dark fog
    Islands,
    /// a storm at night over the open sea
    Sea,
    /// in orbit, 250 km above the planet
    Orbit,
}

impl Style {
    pub fn parse(s: &str) -> Style {
        match s {
            // "void" is the old name: worlds saved before the rename still say it
            "limbo" | "void" => Style::Limbo,
            "islands" => Style::Islands,
            "sea" => Style::Sea,
            "orbit" => Style::Orbit,
            _ => Style::Earth,
        }
    }
}

#[derive(Resource)]
pub struct Outdoors {
    /// time of day in hours
    pub hours: f32,
    /// the clock runs
    pub running: bool,
    pub clouds: f32,
    pub style: Style,
    dome: Option<(Entity, Handle<SkyMaterial>)>,
    env: Option<Handle<Image>>,
    /// what the environment map was last drawn for
    env_for: Option<(Style, f32, Vec3, f32)>,
    pool: Vec<Entity>,
    /// what each pool light shows, from the last pick (None: off)
    drive: Vec<Option<Drive>>,
    last_pick: f32,
    set_up: bool,
    /// the volume of fog (at High quality), its density texture (baked from the weather) and
    /// fine detail to go with it
    volume: Option<Entity>,
    density: Option<Handle<Image>>,
    detail: Vec<f32>,
    last_bake: f32,
    baked_at: Vec3,
    /// the next fog texture, a few rows a frame ([`FOG_ROWS_PER_FRAME`])
    fog_bake: Option<FogBake>,
    /// the endless floor (Limbo) and the rain round the camera
    floor: Option<Entity>,
    rain: Option<(Entity, Handle<RainMaterial>)>,
    /// clouds set by hand (`world:clouds:`) instead of by the weather
    clouds_set: bool,
    /// the world's water: its tint, its swell (m; 0: none), how opaque it is
    pub water: WaterLook,
    /// the dips in its natural ground, if it has them (`docs/design/ground-relief.md`)
    pub relief: Option<vox_core::relief::Relief>,
    /// the hour was set by hand (`world:time:<hours>`), so a planet's clock does not set it;
    /// `time:auto` clears it
    hand_time: bool,
    /// the sun the planet's clock gave this frame (None: the hour gives the sun)
    sun: Option<Vec3>,
    /// a planet's tile: the planet's sky over the player, and when it was taken (real seconds);
    /// None off a planet's tile
    planet_sky: Option<(f32, PlanetSky)>,
    /// the planet a world hangs over, from its `"planet_below"` setting, and its map texture
    /// (made once, when first wanted)
    below: Option<PlanetBelow>,
    below_tex: Option<Handle<Image>>,
    /// `below` is this planet tile's own planet (from its biome source), not a settings' block
    on_tile: bool,
    /// the last map made, with what it was made from (seed, size, parameters, the column it is
    /// rolled to), kept across worlds
    map_made: Option<MapKey>,
    /// the true altitude this frame (km): in a world with a planet below, from how far you have
    /// fallen; on a planet's tile, the height over sea level; none otherwise
    altitude_km: Option<f32>,
    /// the player's brightness in stops (`[display] brightness`, -2 to 2), taken off the sky's EV100:
    /// a positive value is brighter, since a higher EV100 is a darker frame
    pub brightness: f32,
}

impl Default for Outdoors {
    fn default() -> Self {
        Outdoors {
            hours: 16.5,
            running: false,
            clouds: 0.45,
            style: Style::Earth,
            dome: None,
            env: None,
            env_for: None,
            pool: Vec::new(),
            drive: Vec::new(),
            last_pick: f32::NEG_INFINITY,
            set_up: false,
            volume: None,
            density: None,
            detail: Vec::new(),
            last_bake: f32::NEG_INFINITY,
            baked_at: Vec3::ZERO,
            fog_bake: None,
            floor: None,
            rain: None,
            clouds_set: false,
            water: WaterLook::default(),
            relief: None,
            hand_time: false,
            sun: None,
            planet_sky: None,
            below: None,
            below_tex: None,
            on_tile: false,
            map_made: None,
            altitude_km: None,
            brightness: 0.0,
        }
    }
}

impl Outdoors {
    /// `time:<hours>` or `time:auto`; `clouds:<0-1>`.
    pub fn command(&mut self, verb: &str, arg: &str) -> Option<String> {
        match verb {
            "time" if arg == "auto" => {
                self.running = true;
                self.hand_time = false;
                Some("Time goes by".into())
            }
            "time" => {
                let h: f32 = arg.parse().ok()?;
                self.hours = h.rem_euclid(24.0);
                self.running = false;
                self.hand_time = true;
                Some(format!("Time: {:02}:{:02}", self.hours as u32, (self.hours.fract() * 60.0) as u32))
            }
            "clouds" => {
                self.clouds = arg.parse::<f32>().ok()?.clamp(0.0, 1.0);
                self.clouds_set = true;
                Some(format!("Clouds: {:.0}%", self.clouds * 100.0))
            }
            _ => None,
        }
    }
}

impl Outdoors {
    /// The sky now: a planet's sun (earth only) when the clock gives one, else the hour's. Where
    /// there is an altitude, the orbit and earth looks blended for it ([`altitude_look`]).
    pub fn sky(&self) -> SkyLook {
        if let Some(alt) = self.altitude_km
            && matches!(self.style, Style::Earth | Style::Orbit)
        {
            let (earth, orbit) = match self.sun {
                Some(sun) => (earth_with_sun(sun), orbit_with_sun(sun, alt)),
                None => (earth_at(self.hours), orbit_with_sun(day_sun(self.hours), alt)),
            };
            return altitude_look(earth, orbit, alt);
        }
        match self.sun {
            Some(sun) if self.style == Style::Earth => earth_with_sun(sun),
            _ => sky_at(self.style, self.hours),
        }
    }
}

/// What a made planet map was made from, and its image ([`Outdoors::map_made`]).
type MapKey = ((u64, [i32; 2], vox_core::planet::Params, i32), Handle<Image>);

/// A moon: towards it, its angular radius (radians), colour and glow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moon {
    pub dir: Vec3,
    pub radius: f32,
    pub colour: Vec3,
    pub glow: f32,
}

/// The light and sky for a style and time of day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyLook {
    pub style: Style,
    /// towards the sun
    pub sun: Vec3,
    pub zenith: Vec3,
    pub horizon: Vec3,
    pub ground: Vec3,
    /// the key light's colour and strength in lux (the sun, or a moon at night)
    pub light: Vec3,
    pub lux: f32,
    /// towards the key light
    pub key: Vec3,
    /// 0 by day, 1 at night
    pub night: f32,
    /// the environment map's strength, cd/m²
    pub ambient: f32,
    /// how far you can see through the haze, metres
    pub visibility: f32,
    pub moons: [Option<Moon>; 3],
    /// the altitude (km) the planet is seen from: [`ORBIT_KM`] in orbit, 0 for the other styles
    /// until [`altitude_look`] sets it
    pub altitude_km: f32,
    /// the re-entry glow round you, 0-1 ([`reentry_glow`])
    pub glow: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Unix seconds now, for the planet's clock. The browser's clock on wasm, where
/// `std::time::SystemTime` does not work.
#[cfg(target_arch = "wasm32")]
pub(crate) fn wall_unix_s() -> f64 {
    js_sys::Date::now() / 1000.0
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wall_unix_s() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// What the planet's sky gives over the player: its sky there, and its cloud cover 2 km upwind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetSky {
    pub here: Sky,
    pub cloud_upwind: f32,
}

/// How far upwind the cloud layer looks for the weather coming, m.
pub const UPWIND_M: f32 = 2000.0;

/// The cloud cover the local grid gives from its air's humidity (0-1), more as the air nears
/// saturation. The same rule off a planet, so the two agree.
pub fn humidity_cover(humidity: f32) -> f32 {
    ((humidity - 0.4) * 1.6).clamp(0.05, 1.0)
}

/// A planet tile's cloud cover (0-1): the local grid's cover over the player and the planet's cloud
/// there, half each; then the mean of that and the planet's cloud `UPWIND_M` upwind, since the sky
/// shader has one cover value for the whole cloud layer. The weather coming shows before it reaches
/// the grid.
pub fn planet_cover(local: f32, sky_here: f32, sky_upwind: f32) -> f32 {
    let here = 0.5 * (local + sky_here);
    (0.5 * (here + sky_upwind)).clamp(0.0, 1.0)
}

/// The map column `UPWIND_M` back along the wind from column (x, z), in blocks (`wind` is where it
/// blows to, m/s, as `Climate::wind` gives it). A still wind samples the column itself.
pub fn upwind_column(x: i32, z: i32, wind: [f32; 2]) -> [i32; 2] {
    let speed = wind[0].hypot(wind[1]);
    // a NaN wind also counts as still
    if speed.is_nan() || speed <= 0.01 {
        return [x, z];
    }
    // the metres back, as blocks, along the wind: the wind's direction times that distance
    let back = UPWIND_M / vox_core::BLOCK_M / speed;
    [x.saturating_sub((wind[0] * back).round() as i32), z.saturating_sub((wind[1] * back).round() as i32)]
}

/// The share of the air's sight left under a storm and a blizzard (0-1): a blizzard at full
/// strength leaves 15%, a storm 60%, and both multiply.
pub fn visibility_factor(storm: f32, blizzard: f32) -> f32 {
    (1.0 - 0.85 * blizzard.clamp(0.0, 1.0)) * (1.0 - 0.4 * storm.clamp(0.0, 1.0))
}

/// The planet's sky over the player (`Outdoors::planet_sky`), sampled again once the last sample
/// is half a second old. `PlanetWeather::sky` is a few microseconds, and the frame needs it for the
/// cover, the haze and the rain. `sky` is the source's (made with the planet). `now` is real seconds.
fn sample_planet_sky(
    cache: &mut Option<(f32, PlanetSky)>,
    planet: &std::sync::Arc<Planet>,
    sky: &std::sync::Arc<dyn PlanetWeather>,
    origin: [i32; 2],
    pos: [f32; 3],
    now: f32,
) -> PlanetSky {
    if let Some((_, s)) = cache.as_ref().filter(|(at, _)| now - *at < 0.5) {
        return *s;
    }
    let t = planet_time(&planet.params, wall_unix_s());
    // the same map column the clock reads for the sun
    let x = origin[0].saturating_add(pos[0].floor() as i32);
    let z = origin[1].saturating_add(pos[2].floor() as i32);
    let here = sky.sky(x, z, t);
    let [ux, uz] = upwind_column(x, z, here.climate.wind());
    let s = PlanetSky { here, cloud_upwind: sky.sky(ux, uz, t).cloud };
    *cache = Some((now, s));
    s
}

/// The hour and the sun from a planet's clock (ADR 0008; docs/design/planet.md "The clock"), or None
/// for a world with its own time or an hour set by hand. On a planet's tile it is the planet's
/// clock at the player's column (`origin` plus the body's x); a world hanging over a planet (orbit's
/// `planet_below`) takes the clock over the tile it hangs above, read at that tile's west corner, so
/// the fall down lands within minutes of the hour it left (at most 7 on a 200-tile planet, across
/// the tile) rather than at orbit's own fixed hour (the 2026-12-06 playtest).
pub fn planet_clock(source: Option<&Source>, below: Option<&PlanetBelow>, hand_time: bool, body_x: f32, body_z: f32, unix_s: f64) -> Option<(f32, Vec3)> {
    if hand_time {
        return None;
    }
    let (planet, x, z) = match (source, below) {
        (Some(Source::Planet { planet, origin, .. }), _) => (planet, origin[0].saturating_add(body_x.floor() as i32), origin[1].saturating_add(body_z.floor() as i32)),
        (_, Some(b)) => (&b.planet, b.over[0], b.over[1]),
        _ => return None,
    };
    let t = planet_time(&planet.params, unix_s);
    let hour = planet_hour(planet, x, t);
    let lat = planet.latitude_mdeg(z) as f32 / 1000.0;
    Some((hour, planet_sun(&planet.params, lat, hour, t)))
}

/// The local solar hour (0..24, noon 12) at map column `x` at planet time `t`. The planet's day
/// sets the time of day, and the hour grows eastwards, a whole day round the map (`planet::sky`).
pub fn planet_hour(planet: &Planet, x: i32, t: f64) -> f32 {
    let width = f64::from(planet.size[0]) * f64::from(TILE);
    let day = (t / f64::from(planet.params.day_s)).rem_euclid(1.0);
    let east = planet.u_of(x) as f64 / width;
    ((day + east).rem_euclid(1.0) * 24.0) as f32
}

/// The sun's direction from latitude `lat_deg` (north positive) at local solar hour `local_hour`
/// and planet time `t`: a unit vector, y up, east +x, south +z (the map's north is -z, as its rows
/// count south). Display only, so plain `f32` trigonometry is fine here.
pub fn planet_sun(params: &Params, lat_deg: f32, local_hour: f32, t: f64) -> Vec3 {
    let dec = declination_deg(params, t).to_radians();
    let lat = lat_deg.to_radians();
    // the hour angle: 0 at noon, a full turn a day
    let h = (local_hour - 12.0) / 24.0 * TAU;
    let east = -dec.cos() * h.sin();
    let north = lat.cos() * dec.sin() - lat.sin() * dec.cos() * h.cos();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
    Vec3::new(east, up, -north).normalize()
}

pub fn sky_at(style: Style, hours: f32) -> SkyLook {
    match style {
        Style::Earth => earth_at(hours),
        Style::Limbo => limbo_at(hours),
        Style::Islands => islands_at(hours),
        Style::Sea => sea_at(hours),
        Style::Orbit => orbit_at(hours),
    }
}

/// The sun rises in the east (+x) at 6, is highest at noon, sets in the west at 18, and
/// stands a little to the south (+z, behind the camera's starting view).
fn earth_at(hours: f32) -> SkyLook {
    earth_with_sun(day_sun(hours))
}

/// The sun's direction at `hours` for the worlds that keep their own clock (earth and orbit).
fn day_sun(hours: f32) -> Vec3 {
    let phase = (hours - 6.0) / 24.0 * TAU;
    Vec3::new(phase.cos(), phase.sin() * 0.88, 0.42).normalize()
}

/// The earth sky with the sun at `sun` (a unit vector, y up). Its colours follow the sun's height,
/// so dawn and dusk come where the sun really is (a planet's, from its latitude and season).
fn earth_with_sun(sun: Vec3) -> SkyLook {
    let alt = sun.y;
    let low = 1.0 - smooth(0.0, 0.32, alt);
    let dusk = low * smooth(-0.22, 0.02, alt);
    let night = 1.0 - smooth(-0.24, -0.02, alt);
    // a warmer horizon and a less saturated zenith than the engine's stock sky, so the air reads
    // as air and the sky stops competing with cloth and emissives (docs/design/light.md 0.3)
    let day_zen = Vec3::new(0.30, 0.46, 0.78);
    let day_hor = Vec3::new(0.72, 0.78, 0.86);
    let dusk_zen = Vec3::new(0.18, 0.22, 0.5);
    let dusk_hor = Vec3::new(1.1, 0.48, 0.22);
    let night_zen = Vec3::new(0.005, 0.009, 0.028);
    let night_hor = Vec3::new(0.022, 0.032, 0.07);
    let zenith = day_zen.lerp(dusk_zen, dusk).lerp(night_zen, night);
    let horizon = day_hor.lerp(dusk_hor, dusk).lerp(night_hor, night);
    let ground = horizon * Vec3::new(0.32, 0.31, 0.29);
    let warm = Vec3::new(1.0, 0.5, 0.26);
    let white = Vec3::new(1.0, 0.95, 0.87);
    let sun_light = warm.lerp(white, smooth(0.02, 0.4, alt));
    let sun_lux = 6500.0 * smooth(-0.03, 0.2, alt);
    // the moon: opposite the sun, dim and blue
    let moon_lux = 160.0 * night;
    let moon_dir = Vec3::new(-sun.x, (-sun.y).max(0.25), -sun.z).normalize();
    let (light, lux, key) =
        if sun_lux >= moon_lux { (sun_light, sun_lux, sun) } else { (Vec3::new(0.55, 0.66, 1.0), moon_lux, moon_dir) };
    let moon = (night > 0.05).then_some(Moon { dir: moon_dir, radius: 0.03, colour: Vec3::new(0.9, 0.92, 1.0), glow: night });
    SkyLook {
        style: Style::Earth,
        sun,
        zenith,
        horizon,
        ground,
        light,
        lux,
        key,
        night,
        // the fill follows the sun's height, not the clock: 800 at noon, about 294 with the sun 5
        // degrees up, and 250 at night. The floor is 250, not 450, so a night is darker than a sunny
        // afternoon; the first draft's 450 floor could not reach dusk (docs/design/light.md 0.1).
        ambient: 250.0 + 550.0 * smooth(0.0, 0.5, alt),
        visibility: 520.0 - 260.0 * night,
        moons: [moon, None, None],
        altitude_km: 0.0,
        glow: 0.0,
    }
}

/// Limbo: an endless white space, the place before you spawn. The floor goes into white fog
/// that is the sky's own white, so no horizon shows. No sun and no moons: the light is soft and
/// comes from everywhere, a little more from high up. The hour moves nothing visible.
fn limbo_at(_hours: f32) -> SkyLook {
    // one white for the sky, the horizon and the ground, so the floor and the fog meet the sky
    // with no line between them
    let white = Vec3::new(0.97, 0.97, 0.98);
    SkyLook {
        style: Style::Limbo,
        sun: Vec3::NEG_Y,
        zenith: white,
        horizon: white,
        ground: white,
        light: Vec3::new(1.0, 0.98, 0.95),
        lux: 2400.0,
        key: Vec3::new(0.25, 0.92, 0.3).normalize(),
        night: 0.0,
        ambient: 1400.0,
        // the floor dissolves into the white by about 250 m, short of the sky's far edge
        visibility: 250.0,
        moons: [None, None, None],
        altitude_km: 0.0,
        glow: 0.0,
    }
}

/// How high orbit is: 250 km above a planet the Earth's size.
pub use vox_core::travel::ORBIT_KM;
const PLANET_KM: f32 = 6371.0;
/// Below this altitude (km) the sky is the earth's, and the planet is no longer drawn.
pub const AIR_KM: f32 = 20.0;
/// Above this altitude (km) the sky is the orbit's.
pub const SPACE_KM: f32 = 100.0;

/// The height of the planet's rim below eye level at `alt_km`, as `dir.y` (sine of the dip):
/// -0.272 at 250 km (the planet's edge 15.8° down), nearly level at 2 km. Everything below it is
/// the planet.
pub fn orbit_limb(alt_km: f32) -> f32 {
    let h = 1.0 + alt_km / PLANET_KM;
    -(1.0 - 1.0 / (h * h)).sqrt()
}

/// Where a look in direction `dir` from `alt_km` up meets the planet, as the surface's up there (a
/// unit vector from the planet's centre), or None if it goes past into space.
pub fn orbit_ground(dir: Vec3, alt_km: f32) -> Option<Vec3> {
    let h = 1.0 + alt_km / PLANET_KM;
    let b = h * dir.y;
    let disc = b * b - (h * h - 1.0);
    if disc < 0.0 || b >= 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    Some((Vec3::new(0.0, h, 0.0) + dir * t).normalize())
}

/// How much of the sky is the orbit's at `alt_km`: 1 from 100 km up, 0 from 20 km down, a
/// smoothstep between.
pub fn orbit_weight(alt_km: f32) -> f32 {
    smooth(AIR_KM, SPACE_KM, alt_km)
}

/// The re-entry glow round a faller at `alt_km`, 0-1: none above 120 km or below 40 km, its peak at
/// 70 km. It builds from 40 km up to the peak and fades slowly towards 120.
pub fn reentry_glow(alt_km: f32) -> f32 {
    smooth(40.0, 70.0, alt_km) * (1.0 - smooth(70.0, 120.0, alt_km))
}

/// The sky at `alt_km` from the earth look and the orbit look for the same sun: the orbit look
/// above 100 km, the earth look below 20 km, a blend between (colours, light, ambient, haze,
/// night). The style is the one with the larger weight, so the shader draws that sky; it still
/// draws the planet below while there is one to see (above [`AIR_KM`]).
pub fn altitude_look(earth: SkyLook, orbit: SkyLook, alt_km: f32) -> SkyLook {
    let w = orbit_weight(alt_km);
    let mut look = if w >= 1.0 {
        orbit
    } else if w <= 0.0 {
        earth
    } else {
        mix_looks(&earth, &orbit, w)
    };
    look.altitude_km = alt_km;
    look.glow = reentry_glow(alt_km);
    look
}

/// `a` towards `b` by `w` (0-1). The haze's reach is mixed as a ratio (a straight mix of 500 m and
/// 20 km would keep it in the thousands for most of the way), the moons are the larger weight's.
fn mix_looks(a: &SkyLook, b: &SkyLook, w: f32) -> SkyLook {
    let v = |x: Vec3, y: Vec3| x.lerp(y, w);
    let f = |x: f32, y: f32| x + (y - x) * w;
    let dom = if w >= 0.5 { b } else { a };
    SkyLook {
        style: dom.style,
        sun: v(a.sun, b.sun).try_normalize().unwrap_or(a.sun),
        zenith: v(a.zenith, b.zenith),
        horizon: v(a.horizon, b.horizon),
        ground: v(a.ground, b.ground),
        light: v(a.light, b.light),
        lux: f(a.lux, b.lux),
        key: v(a.key, b.key).try_normalize().unwrap_or(a.key),
        night: f(a.night, b.night),
        ambient: f(a.ambient, b.ambient),
        visibility: (f(a.visibility.ln(), b.visibility.ln())).exp(),
        moons: dom.moons,
        altitude_km: f(a.altitude_km, b.altitude_km),
        glow: 0.0,
    }
}

/// Orbit: no air, so the sky is black and the sun white and hard; the day goes round with the
/// clock as on the ground, but it's night only while the planet is between you and the sun.
fn orbit_at(hours: f32) -> SkyLook {
    orbit_with_sun(day_sun(hours), ORBIT_KM)
}

/// The orbit sky with the sun at `sun`, seen from `alt_km` up (the planet's rim moves with it).
fn orbit_with_sun(sun: Vec3, alt_km: f32) -> SkyLook {
    // the planet covers everything below its rim: the sun sets behind it there
    let limb = orbit_limb(alt_km);
    let night = 1.0 - smooth(limb - 0.03, limb + 0.01, sun.y);
    // how much of the planet below is in daylight
    let below = smooth(-0.6, 0.5, sun.y);
    let moon_dir = Vec3::new(-0.62, 0.38, -0.69).normalize();
    let moon = Moon { dir: moon_dir, radius: 0.016, colour: Vec3::new(0.95, 0.94, 0.9), glow: 0.2 };
    SkyLook {
        style: Style::Orbit,
        sun,
        zenith: Vec3::new(0.0004, 0.0005, 0.0009),
        // the rim of the atmosphere, lit blue by day
        horizon: Vec3::new(0.06, 0.14, 0.34) * (0.08 + 0.92 * (1.0 - night)),
        // the planet, seen as a whole: blue, cloud-flecked, dark on its night side
        ground: Vec3::new(0.09, 0.14, 0.24) * (0.03 + below),
        light: Vec3::new(1.0, 0.98, 0.95),
        lux: 14000.0 * (1.0 - night),
        // on the night side the planet's glow lights from below, faintly
        key: if night < 0.5 { sun } else { Vec3::new(0.2, -0.9, 0.3).normalize() },
        night,
        ambient: 260.0 + 340.0 * below,
        visibility: 20000.0,
        moons: [Some(moon), None, None],
        altitude_km: alt_km,
        glow: 0.0,
    }
}

/// Texels across the planet's map texture, each way.
pub const MAP_N: usize = 256;

/// A map colour (linear, before the shader's lighting) for a biome by its id in `data/biomes.json`.
fn biome_albedo(id: &str) -> [f32; 3] {
    match id {
        "deep_ocean" => [0.016, 0.055, 0.17],
        "sea" => [0.03, 0.1, 0.26],
        "beach" => [0.5, 0.42, 0.25],
        "ice_cap" => [0.85, 0.9, 0.95],
        "tundra" => [0.45, 0.47, 0.42],
        "alpine" => [0.7, 0.72, 0.75],
        "mountain" => [0.3, 0.28, 0.26],
        "meadow" => [0.16, 0.3, 0.09],
        "forest" => [0.07, 0.18, 0.06],
        "jungle" => [0.05, 0.22, 0.07],
        "savanna" => [0.4, 0.36, 0.14],
        "desert" => [0.55, 0.42, 0.22],
        "swamp" => [0.12, 0.2, 0.1],
        "ash_wastes" => [0.14, 0.12, 0.12],
        _ => [0.3, 0.3, 0.3],
    }
}

/// The colour of a natural map column on the planet (0-255 each): its biome's, ice caps white,
/// rivers the sea's, land a little darker low and lighter high.
pub fn map_colour(c: &Column) -> [u8; 3] {
    let id = vox_core::biome::table().get(c.biome).id.as_str();
    let water = matches!(id, "sea" | "deep_ocean");
    let rgb = if c.ice {
        biome_albedo("ice_cap")
    } else if c.river && !water {
        biome_albedo("sea")
    } else {
        biome_albedo(id)
    };
    let shade = if water || c.ice { 1.0 } else { 0.8 + 0.4 * ((c.height - SEA) as f32 / 900.0).clamp(0.0, 1.0) };
    rgb.map(|v| ((v * shade).clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The planet's map as an RGBA texture ([`MAP_N`] square) of the whole map: each texel the colour
/// of the natural ground at its map column ([`map_colour`]) and in alpha the weather's cloud cover
/// there at planet time `t`. East to west the map wraps, so the columns are rolled to put `over_x`
/// (the tile corner the station hangs over, in blocks) at column `MAP_N/2`, and the sampler
/// repeats. North to south the rows run from the map's north edge (row `j` is at z = `j` * height /
/// `MAP_N`, not rolled) and the sampler clamps: past either end the planet is the edge row's
/// colour, ice (see [`map_uv`]).
pub fn planet_map(planet: &Planet, sky: &dyn PlanetWeather, over_x: i32, t: f64) -> Vec<u8> {
    let w = i64::from(planet.size[0]) * i64::from(TILE);
    let h = i64::from(planet.size[1]) * i64::from(TILE);
    let n = MAP_N as i64;
    let mut out = Vec::with_capacity(MAP_N * MAP_N * 4);
    for j in 0..n {
        // both bounded by the map's size: they fit an i32
        let z = (j * h / n) as i32;
        for i in 0..n {
            let x = (i64::from(over_x) + (i - n / 2) * w / n).rem_euclid(w) as i32;
            let [r, g, b] = map_colour(&planet.natural_column(x, z));
            let cloud = sky.sky(x, z, t).cloud.clamp(0.0, 1.0);
            out.extend_from_slice(&[r, g, b, (cloud * 255.0).round() as u8]);
        }
    }
    out
}

/// Texture coordinates on the planet's map ([`planet_map`]) for a point `off_km` (east, south) from
/// the station's sub-point, where the station is `over_z_km` from the map's north edge and the map
/// spans `span_km` (east, south). Texel `i` holds the point `(i - MAP_N/2) / MAP_N` of the span
/// east of the station, and texel `j` the point `j / MAP_N` of the span south of the north edge;
/// a texel's centre is `+ 0.5` of it, hence the half texel. The shader does the same sum.
pub fn map_uv(off_km: Vec2, over_z_km: f32, span_km: Vec2) -> Vec2 {
    let half = 0.5 / MAP_N as f32;
    Vec2::new(off_km.x / span_km.x + 0.5 + half, (over_z_km + off_km.y) / span_km.y + half)
}

/// The texel a point of the map's texture coordinates falls in, as the sampler addresses it: `u`
/// repeats (the planet wraps east to west), `v` clamps to the first and last rows (past the map's
/// north and south ends it is ice).
pub fn map_texel(uv: Vec2) -> (usize, usize) {
    let n = MAP_N as i64;
    let i = ((uv.x * MAP_N as f32).floor() as i64).rem_euclid(n);
    let j = ((uv.y * MAP_N as f32).floor() as i64).clamp(0, n - 1);
    (i as usize, j as usize)
}

/// Below this altitude (km) the planet's map is drawn at true scale ([`map_uv`]); above
/// [`SPACE_KM`] it is the whole globe ([`globe_uv`]); between, the two blend.
pub const GLOBE_LOW_KM: f32 = 40.0;

/// How much of the globe mapping ([`globe_uv`]) the planet shows at `alt_km` against the true-scale
/// one: 0 below [`GLOBE_LOW_KM`], 1 above [`SPACE_KM`], smooth between, where the re-entry glow is
/// strongest and hides the change. The shader reads it from the uniform.
pub fn globe_weight(alt_km: f32) -> f32 {
    smooth(GLOBE_LOW_KM, SPACE_KM, alt_km)
}

/// Texture coordinates on the planet's map ([`planet_map`]) when the map is the whole planet: its
/// rows span the latitudes +`span_deg`/2 (top) to -`span_deg`/2 and its columns the 360 degrees of
/// longitude round. `n` is a point of the drawn sphere as a unit vector in the station's frame (y
/// up from the planet's centre through the station, east +x, south +z) and `station_lat_deg` the
/// latitude the station hangs at. Longitude 0 is the station's column, which the texture is rolled
/// to put at `MAP_N/2`. Past the span the sampler's clamp gives the edge rows: ice. The shader does
/// the same sum.
pub fn globe_uv(n: Vec3, station_lat_deg: f32, span_deg: f32) -> Vec2 {
    let (s, c) = station_lat_deg.to_radians().sin_cos();
    // the planet's axis is the station's up turned towards north (-z) by its latitude
    let lat = (s * n.y - c * n.z).clamp(-1.0, 1.0).asin().to_degrees();
    // the angle east of the station's meridian
    let lon = n.x.atan2(c * n.y + s * n.z).to_degrees();
    let half = 0.5 / MAP_N as f32;
    Vec2::new(lon / 360.0 + 0.5 + half, (span_deg * 0.5 - lat) / span_deg + half)
}

/// The map as an image the sky shader samples: linear filtered, repeating east to west and
/// clamped north to south.
fn map_image(data: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d { width: MAP_N as u32, height: MAP_N as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// The dark sea: a storm at night. Black cloud overhead, slate at the horizon where the
/// spray hangs, and one moon low in a break in the cloud, its light lying across the water in
/// a cold path (it's the key light, so the waves catch it).
fn sea_at(hours: f32) -> SkyLook {
    let turn = hours / 24.0 * TAU * 0.25;
    let yaw = 0.9 + turn;
    let pitch = 0.17f32;
    let dir = Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
    let moon = Moon { dir, radius: 0.11, colour: Vec3::new(0.86, 0.9, 1.0), glow: 1.6 };
    SkyLook {
        style: Style::Sea,
        sun: Vec3::NEG_Y,
        zenith: Vec3::new(0.012, 0.015, 0.021),
        horizon: Vec3::new(0.052, 0.064, 0.074),
        ground: Vec3::new(0.02, 0.027, 0.031),
        light: Vec3::new(0.72, 0.8, 0.95),
        lux: 520.0,
        key: dir,
        night: 1.0,
        // 220, not 900: the dark sea was filled about twice as brightly as a sunny afternoon, so its
        // moon could not key the water (docs/design/light.md 0.1)
        ambient: 220.0,
        visibility: 120.0,
        moons: [Some(moon), None, None],
        altitude_km: 0.0,
        glow: 0.0,
    }
}

/// Floating islands in dark fog: no sun, three moons that drift slowly round with the clock.
fn islands_at(hours: f32) -> SkyLook {
    let turn = hours / 24.0 * TAU * 0.25;
    let at = |yaw: f32, pitch: f32| {
        let y = yaw + turn;
        Vec3::new(y.sin() * pitch.cos(), pitch.sin(), -y.cos() * pitch.cos())
    };
    // the great pale moon ahead and up, the red one low to the left, the cold one behind
    let pale = Moon { dir: at(0.35, 0.52), radius: 0.16, colour: Vec3::new(0.92, 0.88, 0.8), glow: 1.0 };
    let red = Moon { dir: at(-1.15, 0.2), radius: 0.075, colour: Vec3::new(1.0, 0.32, 0.18), glow: 1.2 };
    let cold = Moon { dir: at(2.6, 0.75), radius: 0.04, colour: Vec3::new(0.45, 0.9, 1.0), glow: 1.4 };
    SkyLook {
        style: Style::Islands,
        sun: Vec3::NEG_Y,
        // fog in every direction, going on for ever: slate blue, darker overhead, brightest in
        // the band at eye level where the moonlight lies in it, and a sea of fog below
        zenith: Vec3::new(0.026, 0.03, 0.044),
        horizon: Vec3::new(0.07, 0.076, 0.094),
        ground: Vec3::new(0.05, 0.056, 0.07),
        light: Vec3::new(0.78, 0.84, 1.0),
        lux: 420.0,
        key: pale.dir,
        night: 1.0,
        // 350, not 1600: the islands were filled about twice as brightly as a sunny afternoon, so
        // their pale moon (the key light) could not key anything (docs/design/light.md 0.1)
        ambient: 350.0,
        visibility: 95.0,
        moons: [Some(pale), Some(red), Some(cold)],
        altitude_km: 0.0,
        glow: 0.0,
    }
}

fn angle(a: Vec3, b: Vec3) -> f32 {
    a.dot(b).clamp(-1.0, 1.0).acos()
}

/// Value noise that repeats every `period` cells across x and z.
fn tiled_noise(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    value_noise_periodic(x, y, z, period, seed)
}

/// The fog volume's texture: texels across x, up, across z.
pub const VOL: [usize; 3] = [64, 16, 64];
/// Its densest (what 255 means), per metre.
const VOL_MAX: f32 = 0.12;
/// The fog's absorption and scattering (their sum turns extinction into density).
const FOG_ABSORB: f32 = 0.06;
const FOG_SCATTER: f32 = 0.6;

/// Fine detail for the fog: billowing noise, flattened so it lies in layers, tiling across x
/// and z, VOL in size, 0-1.
pub fn fog_detail() -> Vec<f32> {
    let [nx, ny, nz] = VOL;
    let mut d = Vec::with_capacity(nx * ny * nz);
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let (fx, fy, fz) = (x as f32 / nx as f32, y as f32 / ny as f32, z as f32 / nz as f32);
                let mut n = 0.0;
                let mut amp = 0.5;
                for (o, period) in [4, 8, 16].into_iter().enumerate() {
                    let p = period as f32;
                    n += amp * tiled_noise(fx * p, fy * p * 0.5 + o as f32 * 7.0, fz * p, period, 17 + o as u32);
                    amp *= 0.5;
                }
                d.push(smooth(0.3, 0.8, n / 0.875));
            }
        }
    }
    d
}

fn detail_at(detail: &[f32], x: f32, y: f32, z: f32) -> f32 {
    let [nx, ny, nz] = VOL;
    let (i0, j0, k0) = (x.floor() as i32, y.floor().clamp(0.0, (ny - 1) as f32) as i32, z.floor() as i32);
    let (fx, fz) = (x - x.floor(), z - z.floor());
    let at = |i: i32, k: i32| detail[(k.rem_euclid(nz as i32) as usize * ny + j0 as usize) * nx + i.rem_euclid(nx as i32) as usize];
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(at(i0, k0), at(i0 + 1, k0), fx), l(at(i0, k0 + 1), at(i0 + 1, k0 + 1), fx), fz)
}

/// The fog volume: a box this big round the camera, m. (Bevy's volumetric fog lights a
/// volume as if light crossed all of it and only inside the sun's shadow cascades, so it is
/// kept near; the distance fog carries on beyond.)
pub const FOG_BOX: Vec3 = Vec3::new(64.0, 24.0, 64.0);

/// Rows (along z) of the fog texture baked each frame. A whole texture took about 9 ms, twice
/// a second, which dropped a frame each time; 4 of 64 rows is about 0.6 ms a frame, and a
/// texture is done in 16 frames (a quarter of a second at 60 fps), well inside the half second
/// between bakes.
const FOG_ROWS_PER_FRAME: usize = 4;

/// A fog texture being baked: for the moment and place it was started, rows so far.
struct FogBake {
    t: f32,
    centre: Vec3,
    data: Vec<u8>,
}

/// How thick the fog is (per metre) at each texel of the box round `centre`, from the
/// weather: cloud and fog water (Kunkel: extinction 0.11 LWC^0.88 per metre), haze as the air
/// nears saturation, and for Limbo a standing mist, thicker low down; all broken
/// up by detail that stays put in the world and drifts with the wind, and thinning to nothing
/// at the box's sides and top so it never shows an edge. Bytes, 255 = VOL_MAX.
pub fn bake_fog(wx: &Weather, style: Style, detail: &[f32], t: f32, centre: Vec3) -> Vec<u8> {
    let [nx, ny, nz] = VOL;
    let mut out = Vec::with_capacity(nx * ny * nz);
    bake_fog_rows(wx, style, detail, t, centre, 0..nz, &mut out);
    out
}

/// Rows `rows` (along z) of [`bake_fog`], appended to `out`: baking every row in order, in any
/// number of calls, gives the same bytes as one [`bake_fog`].
fn bake_fog_rows(wx: &Weather, style: Style, detail: &[f32], t: f32, centre: Vec3, rows: std::ops::Range<usize>, out: &mut Vec<u8>) {
    let [nx, ny, nz] = VOL;
    let period = [wx.nx as f32 * wx.cell[0], wx.nz as f32 * wx.cell[2]];
    let wind = wx.climate.wind();
    for k in rows.start.min(nz)..rows.end.min(nz) {
        let fz = (k as f32 + 0.5) / nz as f32;
        for j in 0..ny {
            let up = (j as f32 + 0.5) / ny as f32;
            for i in 0..nx {
                let fx = (i as f32 + 0.5) / nx as f32;
                let p = centre + (Vec3::new(fx, up, fz) - 0.5) * FOG_BOX;
                let lwc = wx.cloud_at(p.to_array());
                let rh = wx.humidity_at(p.to_array());
                let height = (p.y - wx.climate.ground).max(0.0);
                let mut beta = 0.11 * lwc.max(0.0).powf(0.88) + 0.02 * smooth(0.82, 1.0, rh);
                if style == Style::Limbo {
                    // a thin glow everywhere (about 1 km to see through) and thicker along the floor
                    beta += 0.003 + 0.012 * (-height / 6.0).exp();
                }
                // the detail, in its own repeating texels, carried along by the wind
                let dx = ((p.x - wind[0] * t - wx.origin[0]) / period[0]).rem_euclid(1.0) * VOL[0] as f32;
                let dz = ((p.z - wind[1] * t - wx.origin[1]) / period[1]).rem_euclid(1.0) * VOL[2] as f32;
                let d = detail_at(detail, dx, (height / 2.0).min((VOL[1] - 1) as f32), dz);
                let edge = smooth(0.0, 0.22, fx.min(1.0 - fx)) * smooth(0.0, 0.22, fz.min(1.0 - fz)) * smooth(0.0, 0.3, 1.0 - up);
                let beta = beta * (0.3 + 1.4 * d) * edge;
                let dens = beta / (FOG_ABSORB + FOG_SCATTER);
                out.push(((dens / VOL_MAX).clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
    }
}

fn volume_image(data: Vec<u8>) -> Image {
    let [nx, ny, nz] = VOL;
    let mut img = Image::new(
        Extent3d { width: nx as u32, height: ny as u32, depth_or_array_layers: nz as u32 },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// The sky's colour looking along `dir`, without clouds, stars or drifting fog banks: the
/// shader's sky, for the environment map.
pub fn sky_colour(look: &SkyLook, dir: Vec3) -> Vec3 {
    let e = dir.y;
    let mut c = if e >= 0.0 {
        look.horizon.lerp(look.zenith, e.max(0.0).powf(0.45))
    } else {
        look.horizon.lerp(look.ground, (-e * 5.0).clamp(0.0, 1.0))
    };
    if look.style == Style::Limbo {
        // Limbo: one white, so the same at every angle (its zenith, horizon and ground match)
        c = if e >= 0.0 {
            look.horizon.lerp(look.zenith, smooth(0.0, 1.0, e))
        } else {
            look.horizon.lerp(look.ground, smooth(0.0, 0.5, -e))
        };
    } else if look.style == Style::Earth {
        let towards = dir.dot(look.sun).max(0.0);
        c += look.light * (1.0 - look.night) * (towards.powf(10.0) * 0.35 + towards.powf(300.0) * 2.0);
    } else if look.style == Style::Orbit {
        let towards = dir.dot(look.sun).max(0.0);
        match orbit_ground(dir, look.altitude_km) {
            Some(n) => {
                // the ground: lit where the sun is up over it, bluer and brighter as the
                // look grazes the atmosphere towards the rim
                let day = smooth(-0.1, 0.25, n.dot(look.sun));
                let graze = (1.0 - (-dir.dot(n)).clamp(0.0, 1.0)).powi(3);
                c = Vec3::new(0.09, 0.14, 0.24) * (0.02 + 1.3 * day);
                c = c.lerp(Vec3::new(0.25, 0.45, 0.9) * (0.1 + 0.9 * day), graze * 0.7);
            }
            None => {
                let above = e - orbit_limb(look.altitude_km);
                c = look.zenith + look.horizon * (-above / 0.015).exp();
                // the sun, unsoftened by any air
                c += look.light * (1.0 - look.night) * (towards.powf(800.0) * 2.0 + towards.powf(60.0) * 0.04);
            }
        }
    } else {
        // fog without end (islands, sea): darker overhead, a sea of fog below, brightest at eye level
        c = if e >= 0.0 {
            look.horizon.lerp(look.zenith, smooth(0.0, 0.9, e))
        } else {
            look.horizon.lerp(look.ground, smooth(0.0, 0.6, -e))
        };
    }
    // the fog veils the moons
    let veil = match look.style {
        Style::Earth => 1.0,
        Style::Islands => 0.12,
        Style::Sea => 0.5,
        Style::Orbit => 1.0,
        Style::Limbo => 0.18,
    };
    for m in look.moons.iter().flatten() {
        // the planet hides what's behind it
        if look.style == Style::Orbit && orbit_ground(dir, look.altitude_km).is_some() {
            break;
        }
        let a = angle(dir, m.dir);
        c += m.colour * m.glow * 0.08 * (-a / (m.radius * 2.5)).exp();
        if a < m.radius {
            c += m.colour * 1.2 * veil;
        }
    }
    c
}

/// A cube of the sky, faces in wgpu's order (+x, -x, +y, -y, +z, -z), half floats.
pub fn sky_cube(look: &SkyLook, size: u32) -> Image {
    let n = size as usize;
    let mut data = Vec::with_capacity(n * n * 6 * 8);
    for face in 0..6 {
        for y in 0..n {
            for x in 0..n {
                let u = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let dir = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                }
                .normalize();
                let c = sky_colour(look, dir);
                for ch in [c.x, c.y, c.z, 1.0] {
                    data.extend_from_slice(&f16_bits(ch).to_le_bytes());
                }
            }
        }
    }
    let mut img = Image::new(
        Extent3d { width: size, height: size, depth_or_array_layers: 6 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}

/// f32 to IEEE half-float bits (round to nearest; enough for colours).
fn f16_bits(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = b & 0x7f_ffff;
    if v.is_nan() {
        return 0x7e00;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (man | 0x80_0000) >> (1 - exp);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    let h = sign as u32 | ((exp as u32) << 10) | (man >> 13);
    (h + ((man >> 12) & 1)) as u16
}

/// The sky dome: a big sphere seen from inside.
pub fn dome_mesh() -> Mesh {
    let mut mesh = Mesh::from(Sphere::new(SKY_RADIUS).mesh().uv(48, 24));
    // seen from inside: turn every triangle round
    if let Some(bevy::mesh::Indices::U32(idx)) = mesh.indices_mut() {
        idx.chunks_mut(3).for_each(|t| t.swap(1, 2));
    }
    mesh
}

/// How a world's water looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterLook {
    /// the colour at no depth, sRGB, each 0-1; the shader uses it as it is, not multiplied with a
    /// tile
    pub tint: [f32; 3],
    /// metres from the calm surface to a crest (0: none, at most 3)
    pub swell: f32,
    /// how much it hides what's under it at 1 m deep (0-1)
    pub opacity: f32,
}

impl Default for WaterLook {
    fn default() -> Self {
        WaterLook { tint: crate::blocks::WATER_TINT, swell: 0.0, opacity: crate::blocks::WATER_OPACITY }
    }
}

/// Where the water's swell fades out, as metres from the camera: from 0.6 of `view_m` (the reach
/// of full detail) to none at `view_m`. Beyond full detail the water is flat ring water (the far
/// field), so the swell must be gone there or the surface steps. With no rings there is no
/// flat water to step to, so the fade is off (0, 0) and the swell stays as it was.
pub fn swell_fade_for(view_m: f32, rings: bool) -> [f32; 2] {
    if rings { [0.6 * view_m, view_m] } else { [0.0, 0.0] }
}

/// A world's `"water"` setting, or the usual clear water when it says nothing; nonsense is
/// clamped or left out.
pub fn water_look(v: Option<&serde_json::Value>) -> WaterLook {
    let mut look = WaterLook::default();
    let num = |k: &str| v.and_then(|v| v.get(k)).and_then(|h| h.as_f64()).map(|h| h as f32).filter(|h| h.is_finite());
    if let Some(c) = v.and_then(|v| v.get("colour")).and_then(|c| c.as_array()).filter(|c| c.len() == 3) {
        let rgb: Vec<f32> = c.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite()).collect();
        if rgb.len() == 3 {
            look.tint = [rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)];
        }
    }
    if let Some(h) = num("swell") {
        look.swell = h.clamp(0.0, 3.0);
    }
    if let Some(o) = num("opacity") {
        look.opacity = o.clamp(0.0, 1.0);
    }
    look
}

pub fn sky_uniform(look: &SkyLook, clouds: f32, wind: Vec4) -> SkyUniform {
    let v = |c: Vec3| c.extend(1.0);
    let moon = |m: &Option<Moon>| m.map_or((Vec4::ZERO, Vec4::ZERO), |m| (m.dir.extend(m.radius), m.colour.extend(m.glow)));
    let (a, ac) = moon(&look.moons[0]);
    let (b, bc) = moon(&look.moons[1]);
    let (c, cc) = moon(&look.moons[2]);
    let style = match look.style {
        Style::Earth => 0.0,
        Style::Islands | Style::Sea => 1.0,
        Style::Limbo => 2.0,
        Style::Orbit => 3.0,
    };
    SkyUniform {
        sun: look.sun.extend(0.0),
        zenith: v(look.zenith),
        horizon: v(look.horizon),
        ground: v(look.ground),
        sun_colour: v(look.light),
        misc: Vec4::new(look.night, if style > 0.0 { 0.0 } else { clouds }, 1.0 - look.night * 0.85, style),
        moon_a: a,
        moon_b: b,
        moon_c: c,
        moon_a_colour: ac,
        moon_b_colour: bc,
        moon_c_colour: cc,
        wind,
        orbit: Vec4::new(look.altitude_km, look.glow, 0.0, 0.0),
        // set by `update` when the world has a map texture
        map: Vec4::ZERO,
        globe: Vec4::ZERO,
        tile: Vec4::new(1.0, 0.0, 0.0, 0.0),
    }
}

/// Height over the local ground (m) above which a planet's tile draws the planet's own map below it
/// in full, and below which it draws none (the real far field and chunks are there).
pub const TILE_MAP_FULL_M: f32 = 600.0;
pub const TILE_MAP_GONE_M: f32 = 200.0;

/// How much of the planet's map a planet's tile draws below you at `agl_m` metres over the local
/// ground: 0 under [`TILE_MAP_GONE_M`], 1 over [`TILE_MAP_FULL_M`], smooth between.
pub fn tile_map_weight(agl_m: f32) -> f32 {
    smooth(TILE_MAP_GONE_M, TILE_MAP_FULL_M, agl_m)
}

/// The haze's visibility (m) when you are `agl_m` over the local ground: the same under
/// [`TILE_MAP_GONE_M`], then growing with height, so the ground far below is seen through the air
/// and not lost in a haze a few hundred metres deep. It follows the cap [`fog_visibility`] puts on
/// the haze (which hides the far field's last ring), because that cap would close in on the ground
/// the map is drawn for.
pub fn height_visibility(vis: f32, agl_m: f32) -> f32 {
    vis + 12.0 * (agl_m - TILE_MAP_GONE_M).max(0.0)
}

/// The haze's visibility in metres, held to where the far field ends. With far tiles drawn the
/// last ring reaches `view_m * 2^lod_rings`, so the haze must not stop short of it; with them
/// off, the haze stops at 1.5 times full detail. A cap only ever makes the haze thicker.
pub fn fog_visibility(vis: f32, view_m: f32, lod_rings: u8, far: bool) -> f32 {
    let reach = if far { view_m * 2f32.powi(i32::from(lod_rings.min(8))) } else { view_m * 1.5 };
    vis.min(reach)
}

/// The optional world resources [`update`] reads. Grouped here because a system takes at most
/// sixteen parameters.
#[derive(SystemParam)]
pub struct FrameExtras<'w> {
    prop_cache: Option<Res<'w, PropCache>>,
    entities: Option<Res<'w, WorldEntities>>,
    /// the app's own Detail; the avatar app has none, so the haze is not capped there
    detail: Option<Res<'w, Detail>>,
}

/// How far a biome's air tint is pushed from white. It was 1.0 (the tint as `data/biomes.json`
/// gives it, applied once); it is 1.25, so walking from meadow into forest turns the air green and
/// into ash wastes bronze (docs/design/light.md 0.4).
const BIOME_FOG_STRENGTH: f32 = 1.25;

/// A biome's air tint with its distance from white multiplied by [`BIOME_FOG_STRENGTH`]. Clamped
/// at zero, so a tint in the data cannot make the air negative.
fn biome_fog_tint(tint: Vec3) -> Vec3 {
    (Vec3::ONE + (tint - Vec3::ONE) * BIOME_FOG_STRENGTH).max(Vec3::ZERO)
}

/// The camera's exposure in EV100 at noon: Bevy's own default, so a noon sky looks as it always did.
const EXPOSURE_NOON_EV100: f32 = bevy::camera::Exposure::EV100_BLENDER;
/// The sky's ambient light at noon (`earth_with_sun`: 250 + 550 when the sun is high).
const AMBIENT_NOON: f32 = 800.0;
/// Stops of exposure per stop of ambient light. Ambient, not the key light, drives it: the key is
/// the sun until it sets and then the moon (`earth_with_sun` takes the larger), so the key's lux jumps
/// from 5 to 150 within the hour after sunset, while ambient falls smoothly. Half a stop per stop
/// keeps dusk and night darker than noon after the tonemapper, which lifts dim values.
const EXPOSURE_SLOPE: f32 = 0.5;

/// The camera's exposure (EV100) for a sky. Less ambient light, a higher EV100, so a darker image:
/// the reverse of a camera stopping down for bright light, on purpose (see [`EXPOSURE_SLOPE`]). Noon's
/// value is Bevy's default. The result is held within two stops of noon's: a guard for an ambient of
/// 0 or a huge one, which no sky makes (the bound is reached at a sixteenth of noon's ambient).
/// Limbo keeps noon's value: its one white is authored as it is, with no sun to follow.
pub fn exposure_ev100(look: &SkyLook) -> f32 {
    if look.style == Style::Limbo {
        return EXPOSURE_NOON_EV100;
    }
    let ambient = look.ambient.max(1.0);
    (EXPOSURE_NOON_EV100 + EXPOSURE_SLOPE * (AMBIENT_NOON / ambient).log2())
        .clamp(EXPOSURE_NOON_EV100 - 2.0, EXPOSURE_NOON_EV100 + 2.0)
}

/// The world's three directional lights, by their marks. A named query for the same reason as
/// [`GradedCameras`]: [`update`] is at Bevy's limit of sixteen parameters, and the inline form
/// trips clippy's complex-type lint (which it did before this alias, on the line below).
type StudioLights<'w, 's> =
    Query<'w, 's, (Entity, &'static mut DirectionalLight, &'static mut Transform, Has<KeyLight>, Has<FillLight>, Has<RimLight>)>;

/// The cameras whose exposure and grade follow the sky: a named query, so [`update`] stays inside
/// Bevy's limit of sixteen system parameters and clippy's complex-type lint. The grade is optional
/// because the Low level carries none (`bins/vox-client/src/lib.rs`).
type GradedCameras<'w, 's> =
    Query<'w, 's, (&'static mut bevy::camera::Exposure, Option<&'static mut bevy::render::view::ColorGrading>), (With<SkyGrade>, With<crate::WorldCamera>)>;

/// Marks a camera whose exposure and colour grade follow the sky ([`exposure_ev100`], [`grade_for`]).
/// The avatar app's camera does not carry it, so its look does not change.
#[derive(Component, Debug, Default)]
pub struct SkyGrade;

/// A colour grade for a sky style: lift, gamma and gain on the shadows, midtones and highlights, and
/// saturation after the tonemapper. Bevy applies these in the tonemapping pass it already runs, so
/// the grade costs no extra pass or texture (a 3D LUT would need one of each). Kept close to neutral:
/// the values are a few hundredths, which is a grade, not a filter.
pub fn grade_for(style: Style) -> bevy::render::view::ColorGrading {
    use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
    // (shadow lift, midtone gamma, highlight gain, saturation after tonemapping)
    let (lift, gamma, gain, saturation) = match style {
        Style::Earth => (0.0, 1.0, 1.0, 1.04),
        // the one white: left as it is
        Style::Limbo => (0.0, 1.0, 1.0, 1.0),
        // the dark fog lifts its blacks a little, so the islands do not sink into black
        Style::Islands => (0.02, 1.0, 0.98, 0.95),
        // a storm: the midtones a little darker (gamma below 1 darkens them), and grey
        Style::Sea => (0.0, 0.95, 0.97, 0.9),
        Style::Orbit => (0.0, 1.0, 1.0, 1.05),
    };
    let section = |lift: f32, gamma: f32, gain: f32| ColorGradingSection { lift, gamma, gain, ..default() };
    ColorGrading {
        global: ColorGradingGlobal { post_saturation: saturation, ..default() },
        shadows: section(lift, 1.0, 1.0),
        midtones: section(0.0, gamma, 1.0),
        highlights: section(0.0, 1.0, gain),
    }
}

/// Every frame in a world: the clock, the key light, the sky dome, the environment map, the
/// haze, and the lamps and fires.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut out: ResMut<Outdoors>,
    mut w: ResMut<WorldClient>,
    mut studio: ResMut<Studio>,
    real: Res<Time<Real>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut images: ResMut<Assets<Image>>,
    mut sky_mats: ResMut<Assets<SkyMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut lights: StudioLights,
    cams: Query<(Entity, &Transform), (With<crate::WorldCamera>, Without<DirectionalLight>, Without<SkyDome>, Without<PoolLight>)>,
    mut domes: Query<&mut Transform, (With<SkyDome>, Without<DirectionalLight>, Without<PoolLight>)>,
    mut pool: Query<(&mut PointLight, &mut Transform, &mut Visibility), (With<PoolLight>, Without<DirectionalLight>, Without<SkyDome>)>,
    extras: FrameExtras,
    biome: Option<Res<crate::biomes::BiomeHere>>,
    mut graded: GradedCameras,
    mut commands: Commands,
) {
    if !w.active() {
        return;
    }
    studio.outdoors = true;
    for (verb, arg) in std::mem::take(&mut w.sky_cmds) {
        match out.command(&verb, &arg) {
            Some(msg) => w.notice(msg),
            None => w.notice(format!("world:{verb}:{arg}?")),
        }
    }
    // the world's own settings, when they arrive; a new world's time is its own, not a hand one
    if let Some(s) = w.take_settings() {
        out.hand_time = false;
        out.style = Style::parse(s.get("sky").and_then(|v| v.as_str()).unwrap_or("earth"));
        if let Some(h) = s.get("time").and_then(|v| v.as_f64()) {
            out.hours = (h as f32).rem_euclid(24.0);
        }
        // a recording (VOX_TIME=<hours>, native only) keeps its hour through every world it
        // crosses, so a fall can be filmed by day whatever the wall clock says
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(h) = std::env::var("VOX_TIME").ok().and_then(|v| v.parse::<f32>().ok()).filter(|h| h.is_finite()) {
            out.hours = h.rem_euclid(24.0);
            out.hand_time = true;
        }
        if let Some(c) = s.get("clouds").and_then(|v| v.as_f64()) {
            out.clouds = (c as f32).clamp(0.0, 1.0);
        }
        out.water = water_look(s.get("water"));
        out.relief = vox_core::relief::Relief::from_settings(&s, &w.world);
        // the water's look is pushed with the waves (below): do it now
        out.last_bake = f32::NEG_INFINITY;
        // a half-made fog texture is for the old world's air
        out.fog_bake = None;
        out.planet_sky = None;
        // the planet this world hangs over, if it says so; its map is made when first drawn
        let below = vox_core::biome::planet_below(&s);
        // the same planet again (settings sent again, an editor's change): its map is kept, since
        // making it is tens of thousands of column samples
        let same = matches!((&out.below, &below), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(&a.planet, &b.planet) && a.over == b.over);
        out.below = below;
        out.on_tile = false;
        if !same {
            out.below_tex = None;
        }
    }
    // a planet's tile hangs over its own planet: the sky draws that planet's map below you from
    // high up. (A settings' "planet_below", above, is the orbit world's way to have one.)
    match w.biomes.source.as_ref().and_then(Source::planet_below) {
        Some(t) if out.below.is_none() || out.on_tile => {
            let same = matches!(&out.below, Some(a) if std::sync::Arc::ptr_eq(&a.planet, &t.planet) && a.over == t.over);
            if !same {
                out.below = Some(t);
                out.below_tex = None;
            }
            out.on_tile = true;
        }
        None if out.on_tile => {
            out.below = None;
            out.below_tex = None;
            out.on_tile = false;
        }
        _ => {}
    }
    // a planet's tile: its clock sets the hour and the sun, from wall time, the place's longitude
    // and latitude and the season (ADR 0008; docs/design/planet.md "The clock"). It overwrites
    // the settings' time above, so that is ignored there. `world:time` by hand overrides it.
    let clock = planet_clock(w.biomes.source.as_ref(), out.below.as_ref(), out.hand_time, w.body.pos[0], w.body.pos[2], wall_unix_s());
    // a planet's tile: the planet's sky over the player (its cloud, storms and blizzards), sampled
    // at most twice a second; off a planet's tile there is none
    let planet_sky = match &w.biomes.source {
        Some(Source::Planet { planet, origin, sky }) => {
            Some(sample_planet_sky(&mut out.planet_sky, planet, sky, *origin, w.body.pos, real.elapsed_secs()))
        }
        _ => {
            out.planet_sky = None;
            None
        }
    };
    match clock {
        Some((hour, sun)) => {
            out.hours = hour;
            out.sun = Some(sun);
        }
        None => {
            out.sun = None;
            if out.running {
                out.hours = (out.hours + real.delta_secs() / DAY * 24.0).rem_euclid(24.0);
            }
        }
    }
    // the true altitude: falling from the station over a planet, or the height over sea level on a
    // planet's tile; hand-built worlds have none and look as they always did
    out.altitude_km = if out.on_tile {
        Some((w.body.pos[1] - SEA as f32) * vox_core::BLOCK_M / 1000.0)
    } else if out.below.is_some() {
        Some(descent_altitude_km(w.body.pos[1]))
    } else {
        None
    };
    // on a planet's tile: the height over the ground under you (m), which says how much of the
    // planet's map to draw below and how far the haze reaches
    let agl_m = match &w.biomes.source {
        Some(src @ Source::Planet { .. }) if out.on_tile => {
            let ground = src.height(w.body.pos[0].floor() as i32, w.body.pos[2].floor() as i32).unwrap_or(SEA);
            Some((w.body.pos[1] - ground as f32) * vox_core::BLOCK_M)
        }
        _ => None,
    };
    let mut look = out.sky();
    // the biome you're in tints the sky and the haze, and changes the light and how far you see
    if let Some(b) = biome.as_deref() {
        let fog = biome_fog_tint(b.fog);
        look.zenith *= b.sky;
        look.horizon *= b.sky * fog;
        look.ground *= fog;
        look.lux *= b.light;
        look.visibility *= b.haze;
    }
    // the exposure and the grade follow the sky as it is now (biome included). A camera without the
    // grade (the browser and mobile levels) keeps none, so it pays nothing new for it.
    let ev100 = exposure_ev100(&look) - out.brightness;
    let grade = grade_for(look.style);
    for (mut exposure, colour) in &mut graded {
        if exposure.ev100 != ev100 {
            exposure.ev100 = ev100;
        }
        if let Some(mut c) = colour
            && *c != grade
        {
            *c = grade.clone();
        }
    }
    w.hours = out.hours;
    let Ok((cam, cam_t)) = cams.single() else { return };
    // ---- once: the dome, the light pool, the key light's shadow reach
    if !out.set_up {
        out.set_up = true;
        let mesh = dome_mesh();
        let mat = sky_mats.add(SkyMaterial { sky: sky_uniform(&look, out.clouds, Vec4::ZERO), map: None });
        let dome = commands
            .spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(cam_t.translation),
                NotShadowCaster,
                NotShadowReceiver,
                SkyDome,
                crate::NoBevel,
                Name::new("sky"),
            ))
            .id();
        out.dome = Some((dome, mat));
        for _ in 0..LIGHTS {
            let e = commands
                .spawn((
                    PointLight { intensity: 0.0, range: 10.0, radius: 0.15, shadow_maps_enabled: false, ..default() },
                    Transform::default(),
                    Visibility::Hidden,
                    PoolLight,
                ))
                .id();
            out.pool.push(e);
        }
        for (e, _, _, key, _, _) in &lights {
            if key {
                commands.entity(e).insert(
                    CascadeShadowConfigBuilder {
                        num_cascades: 3,
                        minimum_distance: 0.1,
                        first_cascade_far_bound: 7.0,
                        maximum_distance: 70.0,
                        overlap_proportion: 0.25,
                    }
                    .build(),
                );
            }
        }
    }
    // ---- the key light (the sun or a moon); the studio's fill and rim off
    let shadows = studio.shadows && studio.level >= crate::Level::Medium;
    for (_, mut l, mut t, key, fill, rim) in &mut lights {
        if key {
            l.illuminance = look.lux;
            l.color = Color::linear_rgb(look.light.x, look.light.y, look.light.z);
            l.shadow_maps_enabled = shadows;
            l.shadow_depth_bias = 0.04;
            l.shadow_normal_bias = 1.6;
            *t = Transform::from_translation(look.key * 50.0).looking_at(Vec3::ZERO, Vec3::Y);
        } else if (fill || rim) && l.illuminance != 0.0 {
            l.illuminance = 0.0;
        }
    }
    let amb = if !studio.env_maps {
        // no light from the sky's environment map: flat ambient light in its place
        look.ambient * 0.6
    } else if look.style == Style::Limbo {
        55.0
    } else {
        30.0 + 50.0 * (1.0 - look.night)
    };
    if ambient.brightness != amb {
        ambient.brightness = amb;
        ambient.color = Color::linear_rgb(look.horizon.x, look.horizon.y, look.horizon.z).mix(&Color::WHITE, 0.5);
    }
    // ---- the planet's map, made once for a world that hangs over one (a few hundred milliseconds
    // at most; the planet itself was made with the settings)
    // (on a planet's tile only once you are high enough to see it; the one made for the orbit's
    // descent is the same map, so the crossing keeps it instead of making it again)
    if out.below_tex.is_none()
        && agl_m.is_none_or(|a| a > TILE_MAP_GONE_M)
        && let Some(b) = out.below.clone()
    {
        let key = (b.planet.seed, b.planet.size, b.planet.params.clone(), b.over[0]);
        out.below_tex = match &out.map_made {
            Some((k, h)) if *k == key => Some(h.clone()),
            _ => {
                let t = planet_time(&b.planet.params, wall_unix_s());
                let h = images.add(map_image(planet_map(&b.planet, b.sky.as_ref(), b.over[0], t)));
                out.map_made = Some((key, h.clone()));
                Some(h)
            }
        };
    }
    // ---- the dome follows the camera; its colours follow the time
    if let Some((dome, mat)) = &out.dome {
        if let Ok(mut t) = domes.get_mut(*dome) {
            t.translation = cam_t.translation;
        }
        // clouds from the weather (unless set by hand): more as the air nears saturation, grey
        // with rain; they drift on the wind
        let (cover, wind) = match w.weather.as_ref() {
            Some(wx) => {
                let c = wx.climate;
                let cover = if out.clouds_set {
                    out.clouds
                } else {
                    match planet_sky {
                        // a planet's tile: the local grid's cover over the player (from the air there,
                        // not the base climate) blended with the planet's sky
                        Some(s) => {
                            let rh = w.air().map_or(c.humidity, |a| a.humidity);
                            planet_cover(humidity_cover(rh), s.here.cloud, s.cloud_upwind)
                        }
                        None => humidity_cover(c.humidity),
                    }
                };
                let wv = c.wind();
                let grey = smooth(0.95, 1.15, c.humidity);
                (cover, Vec4::new(wv[0], wv[1], 0.0, grey))
            }
            None => (out.clouds, Vec4::ZERO),
        };
        let mut u = sky_uniform(&look, cover, wind);
        if let (Some(b), Some(_)) = (&out.below, &out.below_tex) {
            // how far the map reaches, km: all of it, each tile 256 m across
            let km = |tiles: i32| tiles as f32 * TILE as f32 * vox_core::BLOCK_M / 1000.0;
            // w: how far the station is from the map's north edge
            u.map = Vec4::new(1.0, km(b.planet.size[0]), km(b.planet.size[1]), b.over[1] as f32 * vox_core::BLOCK_M / 1000.0);
            let lat = b.planet.latitude_mdeg(b.over[1]) as f32 / 1000.0;
            u.globe = Vec4::new(lat, f32::from(b.planet.params.lat_span_deg), globe_weight(u.orbit.x), 0.0);
            // on a planet's tile the eye is where you stand, not at the tile's corner; the map
            // is only drawn while you are high enough (the material is not touched each frame
            // you walk on the ground)
            u.tile = Vec4::ZERO;
            match agl_m {
                None => u.tile.x = 1.0,
                Some(a) if tile_map_weight(a) > 0.0 => {
                    let km = vox_core::BLOCK_M / 1000.0;
                    u.map.w += w.body.pos[2] * km;
                    u.tile = Vec4::new(tile_map_weight(a), w.body.pos[0] * km, 0.0, 0.0);
                }
                Some(_) => {}
            }
        }
        if sky_mats.get(mat).is_some_and(|m| m.sky != u || m.map != out.below_tex)
            && let Some(mut m) = sky_mats.get_mut(mat)
        {
            m.sky = u;
            m.map = out.below_tex.clone();
        }
    }
    // ---- the environment map, redrawn when the sky has changed enough (about every 6 game
    // minutes: 0.1 h, or the sun 0.025 rad, about as far)
    let stale = match out.env_for {
        None => true,
        // the sun too: a planet's season moves it when the hour has not changed
        // the altitude's blend too: a fall changes the sky without the hour moving
        Some((st, h, s, o)) => {
            st != out.style
                || (out.hours - h).abs() > 0.1
                || look.sun.distance(s) > 0.025
                || (orbit_weight(look.altitude_km) - o).abs() > 0.04
        }
    };
    if stale && studio.env_maps {
        let cube = sky_cube(&look, ENV_SIZE);
        let handle = match &out.env {
            Some(h) => {
                if let Some(mut img) = images.get_mut(h) {
                    *img = cube;
                }
                h.clone()
            }
            None => images.add(cube),
        };
        commands.entity(cam).insert(bevy::light::GeneratedEnvironmentMapLight {
            environment_map: handle.clone(),
            intensity: look.ambient,
            ..default()
        });
        out.env = Some(handle);
        out.env_for = Some((out.style, out.hours, look.sun, orbit_weight(look.altitude_km)));
    }
    let volumetric = out.volume.is_some();
    // ---- haze: the horizon's colour, warmed by the sun when looking towards it; as far as
    // the weather lets you see (the fog volume, when there is one, does the near fog itself)
    // the re-entry glow warms the haze (the sky shader draws the glow itself)
    let h = look.horizon.lerp(Vec3::new(1.0, 0.4, 0.12), look.glow * 0.5);
    let sun_haze = match look.style {
        Style::Islands | Style::Sea => look.light * 0.06,
        Style::Limbo | Style::Orbit => look.light * 0.0,
        Style::Earth => look.light * (1.0 - look.night) * 0.4,
    };
    let air_vis = w.air().map_or(f32::INFINITY, |a| a.visibility);
    let mut vis = if volumetric { look.visibility.max(220.0) } else { look.visibility.min(air_vis.max(25.0)) };
    // a storm or a blizzard overhead cuts how far you see, before the detail's cap (which only ever
    // makes the haze thicker)
    if let Some(s) = planet_sky {
        vis *= visibility_factor(s.here.storm, s.here.blizzard);
    }
    // the app's own Detail (the avatar app has none: no cap there)
    if let Some(d) = extras.detail.as_deref() {
        vis = fog_visibility(vis, d.view_m, d.lod_rings, d.far);
    }
    // high over a planet's ground the air does not hide it (see `height_visibility`)
    if let Some(a) = agl_m {
        vis = height_visibility(vis, a);
    }
    // under water: the world's deep colour, thinning with the depth below the surface, and the
    // view shorter the deeper the eye is (docs/design/water.md section 8). The visibility only
    // ever lowers the fog's reach, so the detail's and the weather's caps still apply.
    let h = if let Some(m) = w.depth_below_surface(cam_t.translation / w.block_size()) {
        vis = vis.min((22.0 - 1.75 * m).max(8.0));
        let deep = crate::blocks::water_colours(out.water.tint).1;
        let k_c = crate::blocks::water_numbers(out.water.opacity, 0).y;
        Vec3::new(deep.x, deep.y, deep.z) * (-k_c * m).exp() * (1.0 - 0.7 * look.night)
    } else {
        h
    };
    commands.entity(cam).insert(DistanceFog {
        color: Color::linear_rgb(h.x, h.y, h.z),
        directional_light_color: Color::linear_rgba(sun_haze.x, sun_haze.y, sun_haze.z, 0.5),
        directional_light_exponent: if look.style == Style::Earth { 24.0 } else { 6.0 },
        // the other styles' fog closes in like a wall; earth's haze thickens gently with distance
        falloff: if look.style == Style::Earth {
            FogFalloff::from_visibility(vis)
        } else {
            FogFalloff::from_visibility_squared(vis)
        },
    });
    // ---- the nearest lamps (after dark), fires (always) and prop lights (while on), in blocks
    let now = real.elapsed_secs();
    let lamps_lit = smooth(0.25, 0.8, look.night.max(1.0 - smooth(-0.02, 0.12, look.sun.y)));
    let size = w.block_size();
    if now - out.last_pick > 0.4 {
        out.last_pick = now;
        let me = Vec3::from(w.body.pos);
        // (squared distance, place in blocks, colour, drive) for each light that could show. A
        // block light is measured from its block's centre; a fire or a lamp is only placed higher.
        let mut near: Vec<(f32, Vec3, Color, Drive)> = Vec::new();
        for (c, k) in w.lights.iter().filter(|(_, k)| **k == LightKind::Fire || lamps_lit > 0.01) {
            let fire = *k == LightKind::Fire;
            let lift = if fire { 0.9 } else { 0.5 };
            let centre = IVec3::from(*c).as_vec3() + 0.5;
            let placed = centre + Vec3::Y * (lift - 0.5);
            let (rgb, drive) = if fire { (FIRE_RGB, Drive::Fire) } else { (LAMP_RGB, Drive::Lamp) };
            near.push((centre.distance_squared(me), placed, Color::srgb(rgb[0], rgb[1], rgb[2]), drive));
        }
        if let (Some(cache), Some(entities)) = (&extras.prop_cache, &extras.entities) {
            for spot in light_spots(cache, entities, lamps_lit) {
                let at = spot.at / size;
                let [r, g, b] = spot.rgb;
                let drive = Drive::Prop { power: spot.power, flicker: spot.flicker, night: spot.night };
                near.push((at.distance_squared(me), at, Color::srgb(r, g, b), drive));
            }
        }
        near.retain(|(d, _, _, _)| *d < vox_core::in_blocks(40.0).powi(2));
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut drive = Vec::with_capacity(out.pool.len());
        for (i, e) in out.pool.iter().enumerate() {
            let shown = near.get(i);
            drive.push(shown.map(|n| n.3));
            let Ok((mut l, mut t, mut v)) = pool.get_mut(*e) else { continue };
            match shown {
                Some((_, at, colour, d)) => {
                    t.translation = *at * size;
                    l.color = *colour;
                    l.range = if *d == Drive::Fire { 10.0 } else { 9.0 };
                    if *v != Visibility::Inherited {
                        *v = Visibility::Inherited;
                    }
                }
                None => {
                    if *v != Visibility::Hidden {
                        *v = Visibility::Hidden;
                    }
                    l.intensity = 0.0;
                }
            }
        }
        out.drive = drive;
    }
    // brightness every frame, so fires and flickering prop lights flicker
    let clock = real.elapsed_secs_f64();
    for (i, e) in out.pool.iter().enumerate() {
        let Ok((mut l, t, v)) = pool.get_mut(*e) else { continue };
        if *v == Visibility::Hidden {
            continue;
        }
        l.intensity = match out.drive.get(i).copied().flatten() {
            Some(Drive::Fire) => {
                let p = t.translation;
                let f = 0.78 + 0.14 * (now * 9.0 + p.x * 3.1).sin() + 0.08 * (now * 23.0 + p.z * 1.7 + i as f32).sin();
                32_000.0 * f
            }
            Some(Drive::Lamp) => 90_000.0 * lamps_lit,
            Some(Drive::Prop { power, flicker, night }) => prop_light_intensity(power, flicker, night, lamps_lit, clock),
            None => 0.0,
        };
    }
}

/// The weather made visible: a volume of fog baked from it (High quality), rain or snow round
/// the camera, flames leaning and water running with the wind, and Limbo's endless floor.
#[allow(clippy::too_many_arguments)]
pub fn weather_look(
    mut out: ResMut<Outdoors>,
    w: Res<WorldClient>,
    studio: Res<Studio>,
    real: Res<Time<Real>>,
    blocks: Res<crate::blocks::Blocks>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut flames: ResMut<Assets<crate::blocks::FlameMaterial>>,
    mut waters: ResMut<Assets<crate::blocks::WaterMaterial>>,
    mut floors: ResMut<Assets<FloorMaterial>>,
    mut rains: ResMut<Assets<RainMaterial>>,
    detail: Option<Res<Detail>>,
    cams: Query<(Entity, &Transform), (With<crate::WorldCamera>, Without<EndlessFloor>, Without<RainRig>, Without<FogBox>)>,
    keys: Query<(Entity, Has<KeyLight>), With<DirectionalLight>>,
    mut placed: Query<(&mut Transform, Has<EndlessFloor>, Has<RainRig>), Without<crate::WorldCamera>>,
    mut commands: Commands,
) {
    if !w.active() || !w.ready {
        return;
    }
    let Ok((cam, cam_t)) = cams.single() else { return };
    let look = out.sky();
    let now = real.elapsed_secs();
    let size = w.block_size();
    let air = w.air();
    let wind = air.map_or(Vec2::ZERO, |a| Vec2::new(a.wind[0], a.wind[2]));
    // ---- the endless floor
    match (w.floor, out.floor) {
        (Some(f), None) => {
            let mat = floors.add(FloorMaterial {
                base: StandardMaterial {
                    base_color: Color::srgb(0.86, 0.86, 0.89),
                    perceptual_roughness: 0.08,
                    reflectance: 0.55,
                    ..default()
                },
                extension: FloorExt { params: Vec4::new(4.0, 0.22, 0.05, 0.0) },
            });
            let e = commands
                .spawn((
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(1600.0, 1600.0).subdivisions(8))),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(cam_t.translation.x, f as f32 * size, cam_t.translation.z),
                    EndlessFloor,
                    crate::NoBevel,
                    Name::new("endless floor"),
                ))
                .id();
            out.floor = Some(e);
        }
        (None, Some(e)) => {
            commands.entity(e).try_despawn();
            out.floor = None;
        }
        _ => {}
    }
    // ---- rain or snow round the camera
    // a planet's storm shows as rain before the local grid has it, and falls as the planet's kind
    // (its snow flag) where the planet's rain is the heavier; the local air's temperature decides
    // the rest, and the planet's flag decides when there is no local air
    let planet_here = out.planet_sky.map(|(_, s)| s.here);
    let local_rain = air.map_or(0.0, |a| a.rain);
    let planet_rain = planet_here.map_or(0.0, |s| s.rain);
    let rain = local_rain.max(planet_rain);
    let snow = match (air, planet_here) {
        (_, Some(s)) if planet_rain > local_rain => s.snow,
        (Some(a), _) => a.temperature < 0.5,
        (None, Some(s)) => s.snow,
        (None, None) => false,
    };
    if rain > 0.15 && out.rain.is_none() {
        let mat = rains.add(RainMaterial { params: Vec4::ZERO });
        let e = commands
            .spawn((
                Mesh3d(meshes.add(rain_mesh())),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(cam_t.translation),
                NotShadowCaster,
                NotShadowReceiver,
                RainRig,
                crate::NoBevel,
                Name::new("rain"),
            ))
            .id();
        out.rain = Some((e, mat));
    }
    if let Some((_, mat)) = &out.rain {
        let p = Vec4::new((rain / 8.0).clamp(0.0, 1.0) * (rain > 0.1) as i32 as f32, snow as i32 as f32, wind.x, wind.y);
        if rains.get(mat).is_some_and(|m| m.params != p) {
            if let Some(mut m) = rains.get_mut(mat) {
                m.params = p;
            }
        }
    }
    for (mut t, floor, rig) in &mut placed {
        if floor {
            if let Some(f) = w.floor {
                t.translation = Vec3::new(cam_t.translation.x, f as f32 * size, cam_t.translation.z);
            }
        } else if rig {
            t.translation = cam_t.translation;
        }
    }
    // ---- flames lean and water runs with the wind (four times a second)
    if now - out.last_bake.max(0.0) > 0.25 || out.last_bake < 0.0 {
        let fp = Vec4::new(3.2, wind.x, wind.y, 0.0);
        if flames.get(&blocks.flame).is_some_and(|m| m.params != fp) {
            if let Some(mut m) = flames.get_mut(&blocks.flame) {
                m.params = fp;
            }
        }
        let speed = wind.length();
        let dir = if speed > 0.05 { wind / speed } else { Vec2::new(0.8, 0.6) };
        let wp = Vec4::new((0.5 + speed / 5.0).clamp(0.4, 2.5), 1.0, dir.x, dir.y);
        // the swell rolls higher in a gale, never less than two thirds of the world's own
        let lift = out.water.swell * (0.67 + (speed / 12.0).min(1.0) * 0.33);
        let [r, g, b] = out.water.tint;
        let tint = Color::srgba(r, g, b, 1.0);
        let (shallow, deep) = crate::blocks::water_colours(out.water.tint);
        // the app's own level (`Detail::water`); no Detail means the desktop's, as `Detail::of` says
        let numbers = crate::blocks::water_numbers(out.water.opacity, Detail::of(detail.as_deref()).water);
        // the swell fades out where full-detail water ends: the reach of the view, in metres (a
        // metre's change is too small to see, so the material is not touched for less)
        let view = w.view_now();
        let fade = Vec2::from(swell_fade_for(f32::from(view.radius) * vox_core::CHUNK as f32 * vox_core::BLOCK_M, view.rings > 0));
        let changed = waters.get(&blocks.water).is_some_and(|m| {
            m.extension.waves != wp
                || m.extension.swell.x != lift
                || m.extension.shallow != shallow
                || m.extension.deep != deep
                || m.extension.numbers != numbers
                || m.base.base_color != tint
                || (m.extension.swell_fade - fade).abs().max_element() > 1.0
        });
        if changed && let Some(mut m) = waters.get_mut(&blocks.water) {
            m.extension.waves = wp;
            m.extension.swell.x = lift;
            m.extension.swell_fade = fade;
            m.extension.shallow = shallow;
            m.extension.deep = deep;
            m.extension.numbers = numbers;
            m.base.base_color = tint;
        }
    }
    // ---- the fog volume, baked from the weather twice a second (High quality)
    let Some(wx) = w.weather.as_ref() else { return };
    let foggy = !matches!(out.style, Style::Earth | Style::Orbit) || air.is_some_and(|a| a.visibility < 3000.0 || a.humidity > 0.9);
    let want = foggy && studio.level == crate::Level::High;
    let span = FOG_BOX;
    let floor_y = wx.climate.ground.max(cam_t.translation.y - 8.0);
    let centre = Vec3::new(cam_t.translation.x, floor_y + span.y * 0.5, cam_t.translation.z);
    // the texture was baked round where the box was then; slide it so the fog stays put
    let offset = (centre - out.baked_at) / span;
    // the fog shines by the light it scatters (Bevy's fog takes no light from the sky, so
    // that's scaled up to stand for it): Limbo glows white all through
    let (colour, light_i, asym) = match out.style {
        // the sky's own white, so fog and sky meet without a seam
        Style::Limbo => (Color::linear_rgb(0.97, 0.97, 0.98), 18.0, 0.3),
        Style::Islands => (Color::srgb(0.66, 0.7, 0.82), 3.0, 0.55),
        Style::Sea => (Color::srgb(0.55, 0.62, 0.68), 2.4, 0.6),
        Style::Orbit => (Color::srgb(0.0, 0.0, 0.0), 0.0, 0.5),
        Style::Earth => (Color::srgb(0.92, 0.93, 0.96), 2.6, 0.5),
    };
    let ambient_i = 0.0;
    if out.detail.is_empty() {
        out.detail = fog_detail();
    }
    match (want, out.volume) {
        (true, None) => {
            let tex = images.add(volume_image(bake_fog(wx, out.style, &out.detail, now, centre)));
            out.density = Some(tex.clone());
            out.last_bake = now;
            out.baked_at = centre;
            let e = commands
                .spawn((
                    FogVolume {
                        fog_color: colour,
                        density_factor: VOL_MAX,
                        density_texture: Some(tex),
                        density_texture_offset: offset,
                        absorption: FOG_ABSORB,
                        scattering: FOG_SCATTER,
                        scattering_asymmetry: asym,
                        light_intensity: light_i,
                        ..default()
                    },
                    Transform::from_translation(centre).with_scale(span),
                    FogBox,
                    Name::new("fog"),
                ))
                .id();
            out.volume = Some(e);
            commands.entity(cam).insert(VolumetricFog {
                ambient_color: Color::linear_rgb(look.horizon.x, look.horizon.y, look.horizon.z),
                ambient_intensity: ambient_i,
                jitter: 0.0,
                step_count: 40,
            });
            for (e, key) in &keys {
                if key {
                    commands.entity(e).insert(VolumetricLight);
                }
            }
            for e in &out.pool {
                commands.entity(*e).insert(VolumetricLight);
            }
        }
        (false, Some(v)) => {
            commands.entity(v).try_despawn();
            out.volume = None;
            out.fog_bake = None;
            commands.entity(cam).remove::<VolumetricFog>();
            for (e, _) in &keys {
                commands.entity(e).remove::<VolumetricLight>();
            }
            for e in &out.pool {
                commands.entity(*e).remove::<VolumetricLight>();
            }
        }
        (true, Some(v)) => {
            // a new texture every half second, baked a few rows a frame; the one on screen is
            // kept (and slid to stay put) until the new one is whole
            let o = &mut *out;
            if o.fog_bake.is_none() && now - o.last_bake > 0.5 {
                o.last_bake = now;
                o.fog_bake = Some(FogBake { t: now, centre, data: Vec::with_capacity(VOL[0] * VOL[1] * VOL[2]) });
            }
            let mut done = None;
            if let Some(b) = &mut o.fog_bake {
                let k = b.data.len() / (VOL[0] * VOL[1]);
                bake_fog_rows(wx, o.style, &o.detail, b.t, b.centre, k..k + FOG_ROWS_PER_FRAME, &mut b.data);
                if b.data.len() == VOL[0] * VOL[1] * VOL[2] {
                    done = o.fog_bake.take();
                }
            }
            if let Some(b) = done {
                o.baked_at = b.centre;
                if let Some(h) = &o.density
                    && let Some(mut img) = images.get_mut(h)
                {
                    img.data = Some(b.data);
                }
            }
            // where the texture on screen was baked may have just changed
            let offset = (centre - out.baked_at) / span;
            commands.entity(v).insert((
                Transform::from_translation(centre).with_scale(span),
                FogVolume {
                    fog_color: colour,
                    density_factor: VOL_MAX,
                    density_texture: out.density.clone(),
                    density_texture_offset: offset,
                    absorption: FOG_ABSORB,
                    scattering: FOG_SCATTER,
                    scattering_asymmetry: asym,
                    light_intensity: light_i,
                    ..default()
                },
            ));
            commands.entity(cam).insert(VolumetricFog {
                ambient_color: Color::linear_rgb(look.horizon.x, look.horizon.y, look.horizon.z),
                ambient_intensity: ambient_i,
                jitter: 0.0,
                step_count: 40,
            });
        }
        _ => {}
    }
}

/// The world's ground relief, and the water on the ground where you are, handed to the block
/// material when they change (a new world, the weather, or the blocks' material made after the
/// settings came).
pub fn relief_to_blocks(
    out: Res<Outdoors>,
    w: Res<WorldClient>,
    blocks: Option<Res<crate::blocks::Blocks>>,
    mut mats: ResMut<Assets<crate::blocks::BlockMaterial>>,
) {
    let Some(blocks) = blocks else { return };
    let (dip, at) = match out.relief {
        Some(r) => (
            vox_core::relief::MAX_DIP * r.amount,
            UVec4::new(r.seed, r.origin[0] as u32, r.origin[1] as u32, vox_core::relief::VERSION),
        ),
        None => (0.0, UVec4::ZERO),
    };
    // wet: rain falling now, or water left on the ground
    let water = match w.air() {
        Some(a) => {
            let rain = if a.rain.is_finite() { a.rain.max(0.0) } else { 0.0 };
            let fill = if a.puddles.is_finite() { a.puddles.clamp(0.0, 1.0) } else { 0.0 };
            let wet = (fill * 5.0 + (rain / 1.5).min(1.0) * 0.6).min(1.0);
            Vec4::new(fill, wet, if a.temperature < 0.0 { 1.0 } else { 0.0 }, rain.min(50.0))
        }
        None => Vec4::ZERO,
    };
    // snow cover on the ground where you are: the exposed tops of blocks go white under it
    let snow = w.air().map_or(0.0, |a| if a.snow.is_finite() { a.snow.clamp(0.0, 1.0) } else { 0.0 });
    // the daylight the sky gives the cells' sky light (`block.wesl`, `max(sky * daylight, block)`): 1 by
    // day, 0 at night, fading through dusk with the sun, where the block light does not fade
    let daylight = (1.0 - out.sky().night).clamp(0.0, 1.0);
    // small changes wait, so the material isn't sent again every frame as puddles creep
    let stale = mats.get(&blocks.world_solid).is_some_and(|m| {
        let e = &m.extension;
        // (the rain rate only sets how busy the rings are: a coarser step will do)
        let d = (e.water - water).abs();
        e.relief.x != dip || e.relief_at != at || d.x.max(d.y) > 0.01 || d.w > 0.25 || e.water.z != water.z || (e.snow - snow).abs() > 0.01 || (e.relief.w - daylight).abs() > 0.01
    });
    if stale && let Some(mut m) = mats.get_mut(&blocks.world_solid) {
        m.extension.relief.x = dip;
        m.extension.relief_at = at;
        m.extension.water = water;
        m.extension.snow = snow;
        m.extension.relief.w = daylight;
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(Style::parse("anything"), Style::Earth);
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
}
