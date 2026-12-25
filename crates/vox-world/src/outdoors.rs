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
//! "opacity": 0-1, "regions": 0-1}`): the colour it's tinted, how high its swell rolls, how much it
//! hides what's under it, and how much one stretch of sea differs from the next in roughness and
//! colour ([`crate::water::water_region`]; see `shaders/water.wesl`).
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
    light::{DirectionalLightShadowMap, FogVolume, NotShadowCaster, NotShadowReceiver, VolumetricFog, VolumetricLight},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
    shader::ShaderRef,
};

use crate::{FillLight, KeyLight, RimLight, WorldRender as Studio};
use crate::detail::Detail;
use crate::client::{CamMode, LightKind, WorldClient};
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
    /// x, y, z: 1 where moon a, b, c is a planet's modelled moon (`vox_core::planet::moons`),
    /// lit by the sun so it shows its true phase; 0 for a moon drawn with the style's own light
    pub moon_lit: Vec4,
    /// the station in orbit (docs/design/sky-station.md): towards its middle and its drawn
    /// half-span (radians; 0: none in the sky)
    pub station: Vec4,
    /// xyz: along its truss; w: how much of it the sun lights (0 in the planet's shadow, 1)
    pub station_axis: Vec4,
    /// xyz: its deck's normal, away from the planet; w: how much of it the air lets through (0-1)
    pub station_up: Vec4,
    /// the cloud deck (docs/design/clouds.md): x the quality (`Detail::clouds`, 0 flat to 3),
    /// y how stormy (0-1, [`storm::storm_level`]), z, w how far the wind has carried the clouds (km)
    pub clouds: Vec4,
    /// lightning: towards the flash and how bright it is (0: none)
    pub flash: Vec4,
    /// x: the flash's distance (km), y: its bolt's shape, z: 1 when a bolt reaches the ground
    pub bolt: Vec4,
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
    /// on an airless moon: orbit's black sky and stars from the ground, its planet hanging in it
    Moon,
}

impl Style {
    pub fn parse(s: &str) -> Style {
        match s {
            // "void" is the old name: worlds saved before the rename still say it
            "limbo" | "void" => Style::Limbo,
            "islands" => Style::Islands,
            "sea" => Style::Sea,
            "orbit" => Style::Orbit,
            "moon" => Style::Moon,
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
    /// the swell's height now (m): eases towards [`swell_for_wind`] so a change of weather rolls in
    swell_now: f32,
    /// when `swell_now` was last eased (s): its own clock, since `last_bake` is also the fog's
    swell_at: f32,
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
    /// a planet's modelled moons over the player this frame, and the tide (None: the style's own
    /// moons, and no tide; docs/design/moons.md)
    planet_moons: Option<PlanetMoons>,
    /// the station in orbit, where it is in the sky this frame (docs/design/sky-station.md)
    station: Option<StationView>,
    /// the station's place in its orbit set by hand (`world:station:<turn>`, 0 overhead the tile it
    /// hangs over), for looking at it; `station:auto` clears it
    station_turn: Option<f64>,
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
    /// the share of the sky the dome last drew clouded, 0-1 (the HUD's weather glyph reads it)
    cover: f32,
    /// the storm's look and its lightning (`world:storm:`, `world:lightning`; [`storm`])
    pub lightning: storm::Lightning,
    /// a flash asked for by hand, shown on the next frame; held lit ahead of the camera
    strike: bool,
    strike_held: bool,
    /// how stormy the dome last drew the sky, 0-1
    storm: f32,
    /// how far the wind has carried the clouds (km), and when it was last moved (real seconds):
    /// added up frame by frame, so a change of wind does not jump the whole deck
    drift: Vec2,
    drift_at: f64,
    /// how much a flash lights the land this frame (0-1), nearer flashes more
    flash_light: f32,
    /// the camera's depth of field while the view is from above and it is taken off ([`topdown_look`])
    dof_held: Option<bevy::post_process::dof::DepthOfField>,
    /// the dome is drawing the planet's map below you this frame (set by [`update`]); the sky
    /// must not be hidden then
    map_shown: bool,
    /// the key light's cascades as last fitted to the camera (`shadows`)
    cascades: Option<crate::shadows::Fitted>,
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
            swell_now: -1.0,
            swell_at: 0.0,
            baked_at: Vec3::ZERO,
            fog_bake: None,
            floor: None,
            rain: None,
            clouds_set: false,
            water: WaterLook::default(),
            relief: None,
            hand_time: false,
            sun: None,
            planet_moons: None,
            station: None,
            station_turn: None,
            planet_sky: None,
            below: None,
            below_tex: None,
            on_tile: false,
            map_made: None,
            altitude_km: None,
            brightness: 0.0,
            cover: 0.45,
            lightning: storm::Lightning::default(),
            strike: false,
            strike_held: false,
            storm: 0.0,
            drift: Vec2::ZERO,
            drift_at: 0.0,
            flash_light: 0.0,
            dof_held: None,
            map_shown: false,
            cascades: None,
        }
    }
}

impl Outdoors {
    /// `time:<hours>` or `time:auto`; `clouds:<0-1>`; `storm:<0-1>` or `storm:auto`; `lightning` (`lightning:hold` keeps it lit).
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
            "station" if arg == "auto" => {
                self.station_turn = None;
                Some("Station: on its orbit".into())
            }
            "station" => {
                let t: f64 = arg.parse().ok().filter(|t: &f64| t.is_finite())?;
                self.station_turn = Some(t.rem_euclid(1.0));
                Some(format!("Station: {:.3} of a turn past its tile", t.rem_euclid(1.0)))
            }
            "storm" if arg == "auto" => {
                self.lightning.set = None;
                Some("Storm: the weather's".into())
            }
            "storm" => {
                let s = arg.parse::<f32>().ok().filter(|s| s.is_finite())?.clamp(0.0, 1.0);
                self.lightning.set = Some(s);
                Some(format!("Storm: {:.0}%", s * 100.0))
            }
            "lightning" => {
                self.strike = true;
                // `lightning:hold` keeps one lit ahead of you, for a picture
                self.strike_held = arg == "hold";
                Some("Lightning".into())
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
    /// The sky now ([`Outdoors::style_sky`]), with a planet's modelled moons in it when it has
    /// them ([`with_moons`]).
    pub fn sky(&self) -> SkyLook {
        let look = self.style_sky();
        match &self.planet_moons {
            Some(m) => with_moons(look, m),
            None => look,
        }
    }

    /// The tide this frame: the sea's level against high water, metres (0 or below; 0 off a
    /// planet with moons).
    pub fn tide_m(&self) -> f32 {
        self.planet_moons.as_ref().map_or(0.0, |m| m.tide_m)
    }

    /// The share of the sky drawn clouded, 0 (clear) to 1 (overcast), as the dome last drew it.
    pub fn cover(&self) -> f32 {
        self.cover
    }

    /// How stormy the dome last drew the sky, 0 (calm) to 1.
    pub fn storm(&self) -> f32 {
        self.storm
    }

    /// The sine of the sun's height over the horizon as the sky draws it now: below 0 the sun is
    /// down. On a planet's tile it follows the planet's clock and season, elsewhere the hour.
    pub fn sun_height(&self) -> f32 {
        self.style_sky().sun.y
    }

    /// The style's sky: a planet's sun (earth only) when the clock gives one, else the hour's.
    /// Where there is an altitude, the orbit and earth looks blended for it ([`altitude_look`]).
    fn style_sky(&self) -> SkyLook {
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

/// A planet's modelled moons as seen from where the player stands, and the tide there
/// ([`planet_moons`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanetMoons {
    /// each moon above the horizon (at most three, in the planet's order)
    pub moons: [Option<Moon>; 3],
    /// the share of each moon's disc that is lit (0 new, 1 full), whether or not it is up
    pub lit: [f32; 3],
    /// the sea's level against high water, metres (0 or below)
    pub tide_m: f32,
}

/// Moonlight from a full moon of Earth's moon's size overhead at night, lux (the earth style's
/// stand-in moon gives as much).
const FULL_MOON_LUX: f32 = 160.0;

/// The direction to a body at declination `dec_deg` and local hour `hour` (12 highest) from
/// latitude `lat_deg`: a unit vector as [`planet_sun`]'s (y up, east +x, south +z).
fn body_dir(lat_deg: f32, dec_deg: f32, hour: f32) -> Vec3 {
    let dec = dec_deg.to_radians();
    let lat = lat_deg.to_radians();
    let h = (hour - 12.0) / 24.0 * TAU;
    let east = -dec.cos() * h.sin();
    let north = lat.cos() * dec.sin() - lat.sin() * dec.cos() * h.cos();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
    Vec3::new(east, up, -north).normalize()
}

/// A planet's moons and tide at map column `(x, z)` at planet time `t` (None for a planet that
/// models no moons and has no tide). Display only: the directions use plain `f32` trigonometry;
/// the phases and the tide are `vox_core::planet::moons`'s, the same on the server.
pub fn planet_moons(planet: &Planet, x: i32, z: i32, t: f64) -> Option<PlanetMoons> {
    let params = &planet.params;
    if params.moons.is_empty() && params.sun_tide_cm == 0 {
        return None;
    }
    let lat = planet.latitude_mdeg(z) as f32 / 1000.0;
    let hour = planet_hour(planet, x, t);
    let mut out = PlanetMoons { moons: [None; 3], lit: [0.0; 3], tide_m: vox_core::planet::tide_m(params, lat, hour, t) };
    for (k, m) in params.moons.iter().take(3).enumerate() {
        let s = vox_core::planet::moon_sky(params, m, lat, hour, t);
        out.lit[k] = s.lit;
        let dir = body_dir(lat, s.declination_deg, s.hour);
        let radius = (f32::from(m.radius_mdeg) / 1000.0).to_radians();
        if dir.y < -radius {
            continue;
        }
        let [r, g, b] = m.colour;
        let colour = Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0;
        // the halo follows how much of it is lit; `with_moons` dims it by day
        out.moons[k] = Some(Moon { dir, radius, colour, glow: 0.15 + 0.85 * s.lit });
    }
    Some(out)
}

/// `look` with a planet's moons in place of the style's own (earth and sea; the other styles keep
/// theirs). By day a moon is a pale disc with little halo; at night the brightest moon that is up
/// keys the light when the sun gives less, as bright as its phase and size make it.
pub fn with_moons(mut look: SkyLook, m: &PlanetMoons) -> SkyLook {
    if !matches!(look.style, Style::Earth | Style::Sea) {
        return look;
    }
    let day = 1.0 - look.night;
    let mut best: Option<(f32, Vec3)> = None;
    for (k, moon) in m.moons.iter().enumerate() {
        let Some(mut moon) = *moon else {
            look.moons[k] = None;
            continue;
        };
        moon.glow *= 1.0 - 0.8 * day;
        look.moons[k] = Some(moon);
        // light scales with the disc's area against Earth's moon's (0.26 degrees), and with height
        let size = (moon.radius / 0.26f32.to_radians()).powi(2).clamp(0.2, 6.0);
        let lux = FULL_MOON_LUX * m.lit[k] * size * smooth(-0.02, 0.2, moon.dir.y);
        if best.is_none_or(|(b, _)| lux > b) {
            best = Some((lux, moon.dir));
        }
    }
    if look.style == Style::Earth {
        // the stand-in moon's light, which `earth_with_sun` keyed at night, is replaced
        let stand_in = FULL_MOON_LUX * look.night;
        let sun_lux = if look.key == look.sun { look.lux } else { (look.lux - stand_in).max(0.0) };
        match best {
            Some((lux, dir)) if lux * look.night > sun_lux => {
                look.light = Vec3::new(0.55, 0.66, 1.0);
                look.lux = lux * look.night;
                look.key = dir;
            }
            _ if look.key != look.sun => {
                // no moon up (or a thin one): the sun keys, however low
                look.lux = sun_lux.max(1.0);
                look.key = look.sun;
            }
            _ => {}
        }
    } else if let Some((_, dir)) = best.filter(|(lux, _)| *lux > 1.0) {
        // the sea keeps its own moonlight, from where the brightest real moon is
        look.key = dir;
    }
    look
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

/// The cover with the weather's cumulus added (both 0-1): the cumulus fills the clear part of
/// the sky, so neither hides the other (`vox_core::weather::Convection::cover`).
pub fn with_cumulus(cover: f32, cumulus: f32) -> f32 {
    let (a, b) = (cover.clamp(0.0, 1.0), if cumulus.is_finite() { cumulus.clamp(0.0, 1.0) } else { 0.0 });
    1.0 - (1.0 - a) * (1.0 - b)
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
        Style::Moon => moon_at(hours),
    }
}

/// An airless moon (`"sky": "moon"`): orbit's black sky, stars and hard sun seen from the ground,
/// with no air to light a horizon, the regolith's grey below it, and the planet it circles hanging
/// in the sky, large and blue. Night is when the sun is under the horizon.
fn moon_at(hours: f32) -> SkyLook {
    let sun = day_sun(hours);
    let night = 1.0 - smooth(-0.03, 0.01, sun.y);
    let planet = Moon { dir: Vec3::new(0.48, 0.62, -0.62).normalize(), radius: 0.07, colour: Vec3::new(0.32, 0.5, 0.95), glow: 0.35 };
    SkyLook {
        style: Style::Moon,
        sun,
        zenith: Vec3::new(0.0004, 0.0005, 0.0009),
        // no air: nothing lights the horizon
        horizon: Vec3::ZERO,
        ground: Vec3::new(0.05, 0.05, 0.055) * (0.05 + 0.95 * (1.0 - night)),
        light: Vec3::new(1.0, 0.98, 0.95),
        lux: 14000.0 * (1.0 - night),
        // by night the planet's light comes from its side of the sky, faint and blue
        key: if night < 0.5 { sun } else { planet.dir },
        night,
        ambient: 120.0 + 260.0 * (1.0 - night),
        visibility: 20000.0,
        moons: [Some(planet), None, None],
        // on the ground: the shader's orbit sky with its rim at eye level
        altitude_km: 0.0,
        glow: 0.0,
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
    } else if look.style == Style::Moon {
        // black above, the ground's grey below, the sun unsoftened by any air
        let towards = dir.dot(look.sun).max(0.0);
        c = if e >= 0.0 { look.zenith } else { look.ground };
        c += look.light * (1.0 - look.night) * (towards.powf(800.0) * 2.0 + towards.powf(60.0) * 0.04);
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
        Style::Orbit | Style::Moon => 1.0,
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
    /// how much one stretch of sea differs from the next in roughness and colour (0-1)
    pub regions: f32,
}

impl Default for WaterLook {
    fn default() -> Self {
        WaterLook { tint: crate::blocks::WATER_TINT, swell: 0.0, opacity: crate::blocks::WATER_OPACITY, regions: 1.0 }
    }
}

/// How high the swell rolls in a wind of `speed` m/s on a sea whose own (storm) swell is `world`
/// metres. A fully developed sea's wave height is 0.21 v^2 / g, so the height goes with the square
/// of the wind: it reaches the world's own at 12 m/s (a gale) and is a quarter of it, never less,
/// in a breeze.
pub fn swell_for_wind(world: f32, speed: f32) -> f32 {
    world * (speed * speed / 144.0).clamp(0.25, 1.0)
}

/// `now` eased towards `target` over about 20 s (`dt` seconds since the last step). A negative
/// `now` (not set yet) takes the target at once.
pub fn ease_swell(now: f32, target: f32, dt: f32) -> f32 {
    if now < 0.0 {
        return target;
    }
    target + (now - target) * (-dt / 20.0).exp()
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
    if let Some(r) = num("regions") {
        look.regions = r.clamp(0.0, 1.0);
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
        // the shader's orbit sky, without the planet below (sky.wesl)
        Style::Moon => 4.0,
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
        // set by `update` for a planet's modelled moons
        moon_lit: Vec4::ZERO,
        // set by `update` where the station is in the sky
        station: Vec4::ZERO,
        station_axis: Vec4::ZERO,
        station_up: Vec4::ZERO,
        // set by `update`: the quality, the storm, the drift and the lightning
        clouds: Vec4::new(2.0, 0.0, 0.0, 0.0),
        flash: Vec4::ZERO,
        bolt: Vec4::ZERO,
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

/// [`tile_map_weight`], held up while the far rings have not drawn the ground yet: `missing` is
/// the share of the planned ring chunks with nothing on screen (`FarStats`, 0-1). The map is the
/// sky's, so it shows only where nothing else is drawn: until the rings are built it fills the
/// holes they leave, and it goes when they are. A quarter of the rings missing keeps the map in
/// full; none missing leaves the height's weight alone. (The fall used to lose the map at 200 m
/// while the rings were still being built, so the ground popped in; vox-cb6.)
pub fn tile_map_weight_with(agl_m: f32, missing: f32) -> f32 {
    let hold = if missing.is_finite() { (missing * 4.0).clamp(0.0, 1.0) } else { 0.0 };
    tile_map_weight(agl_m).max(hold)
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

/// How far below the horizon the camera must look before the sky is not drawn, degrees. The
/// default lens is 45 degrees tall, so at 30 its top edge still looks 7.5 degrees down: no sky
/// is on the screen, and the dome's cloud march is paid for nothing.
pub const TOPDOWN_PITCH_DEG: f32 = 30.0;

/// Whether the camera looks down steeply enough (`dir_y` is its forward direction's up part, so
/// -0.5 is 30 degrees down) for the dome to be hidden and the clear colour to stand in for the
/// sky. Never where the dome draws something the ground does not: `keeps_dome` is true in orbit, on
/// the moon, in the fall from space (planet and stars) and while the planet's map is drawn below.
pub fn topdown_sky(dir_y: f32, keeps_dome: bool) -> bool {
    dir_y.is_finite() && !keeps_dome && -dir_y > TOPDOWN_PITCH_DEG.to_radians().sin()
}

/// Whether the dome draws the planet's map below you: a planet hangs under this world and you are
/// above [`TILE_MAP_GONE_M`] over its ground (`agl_m`; None is the descent world, which always does).
pub fn map_below_shown(has_map: bool, agl_m: Option<f32>) -> bool {
    has_map && agl_m.is_none_or(|a| a > TILE_MAP_GONE_M)
}

/// How much farther the game sees through the planet's haze than the authored look says (520 m by
/// day, 260 m at night, times the biome's factor). The authored haze was 68 per cent fog at 200 m;
/// six times as far leaves the ground crisp to a few hundred metres, and the far field's reach
/// (`fog_visibility`) still caps it. Vox Stream keeps the authored haze.
pub const EARTH_HAZE_THIN: f32 = 6.0;

/// Where the clear air's fog starts, as a share of where it is full (`earth_falloff`). The last 40
/// per cent of the view hides the far field's edge and its coarsest cells.
pub const EDGE_START: f32 = 0.6;

/// The planet's fog for visibility `vis` (metres). With `edge` (the game's default, `Detail::haze`
/// off) the air is clear to `vis * EDGE_START` and the fog full at `vis`; a storm or a blizzard
/// (`weather`, the share of sight they leave, 0-1) pulls the start in further, so bad weather still
/// reads as murky air and not a clear room with a wall. Without `edge` it is the haze that
/// thickens from the camera out (95 per cent at `vis`).
pub fn earth_falloff(vis: f32, weather: f32, edge: bool) -> FogFalloff {
    if !edge {
        return FogFalloff::from_visibility(vis);
    }
    let end = if vis.is_finite() { vis.max(1.0) } else { 1.0e6 };
    // (a NaN share clamps to NaN, so it is caught first)
    let weather = if weather.is_finite() { weather.clamp(0.0, 1.0) } else { 1.0 };
    let start = end * EDGE_START * weather;
    FogFalloff::Linear { start, end }
}

/// The optional world resources [`update`] reads. Grouped here because a system takes at most
/// sixteen parameters.
#[derive(SystemParam)]
pub struct FrameExtras<'w> {
    prop_cache: Option<Res<'w, PropCache>>,
    entities: Option<Res<'w, WorldEntities>>,
    /// the app's own Detail; Vox Stream has none, so the haze is not capped there
    detail: Option<Res<'w, Detail>>,
    /// the far rings' progress: the planet's map stays below you until they are built
    far_stats: Option<Res<'w, crate::client::FarStats>>,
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
/// Vox Stream's camera does not carry it, so its look does not change.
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
        Style::Orbit | Style::Moon => (0.0, 1.0, 1.0, 1.05),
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
    // a planet's moons and tide where you stand (docs/design/moons.md), from the same clock; with
    // the hour set by hand the style's own moons are drawn
    out.planet_moons = match &w.biomes.source {
        Some(Source::Planet { planet, origin, .. }) if !out.hand_time => {
            let x = origin[0].saturating_add(w.body.pos[0].floor() as i32);
            let z = origin[1].saturating_add(w.body.pos[2].floor() as i32);
            planet_moons(planet, x, z, planet_time(&planet.params, wall_unix_s()))
        }
        _ => None,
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
    // the station in orbit (docs/design/sky-station.md): passing over a planet's tile on its orbit,
    // or straight overhead as you fall from it to the planet below
    out.station = match (&w.biomes.source, &out.below) {
        (Some(Source::Planet { planet, origin, .. }), _) => {
            let x = origin[0].saturating_add(w.body.pos[0].floor() as i32);
            let z = origin[1].saturating_add(w.body.pos[2].floor() as i32);
            planet_station(planet, x, z, planet_time(&planet.params, wall_unix_s()), out.station_turn)
        }
        (_, Some(b)) => match (&b.planet.params.station, out.altitude_km) {
            (Some(spec), Some(alt)) => descent_station(spec, alt, w.body.pos[0], w.body.pos[2]),
            _ => None,
        },
        _ => None,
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
    out.map_shown = map_below_shown(out.below.is_some(), agl_m);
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
    }
    // ---- the key light's cascades follow the camera: from above they end just past the ground the
    // screen shows (`shadows::cascades_for`), made again when the mode, level or zoom moves by a
    // tenth. Vox Stream has no `Detail` and keeps the fixed set it always had.
    let mode = if w.topdown_view() { CamMode::Diablo } else if w.cam_mode == CamMode::Diablo { CamMode::Behind } else { w.cam_mode };
    // (the zoom the camera is at, or heading to if that is further: zooming out must not outrun the fit)
    let zoom = w.zoom.max(w.zoom_now());
    let refit = out.cascades.is_none_or(|f| f.stale(mode, zoom, studio.level));
    let fit = refit.then(|| match extras.detail.as_deref() {
        Some(d) => crate::shadows::cascades_for(mode, zoom, studio.level).on(d.profile, mode),
        None => crate::shadows::Cascades::LEGACY,
    });
    if let Some(c) = fit {
        // (Vox Stream sets the map itself, every frame)
        if extras.detail.is_some() && out.cascades.is_none_or(|f| f.cascades.map != c.map) {
            commands.insert_resource(DirectionalLightShadowMap { size: c.map as usize });
        }
        out.cascades = Some(crate::shadows::Fitted { mode, level: studio.level, zoom, cascades: c });
    }
    // ---- the key light (the sun or a moon); the studio's fill and rim off
    let shadows = studio.shadows && studio.level >= crate::Level::Medium;
    for (e, mut l, mut t, key, fill, rim) in &mut lights {
        if key {
            if let Some(c) = fit {
                commands.entity(e).insert(c.config());
            }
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
    // a flash lights everything for a moment, from the clouds (so from all round)
    let amb = amb + out.flash_light * 400.0;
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
    // a copy of the dome's handles: the cover is written back to `out` inside
    if let Some((dome, mat)) = out.dome.clone() {
        let mat = &mat;
        if let Ok(mut t) = domes.get_mut(dome) {
            t.translation = cam_t.translation;
        }
        // clouds from the weather (unless set by hand): more as the air nears saturation and with
        // the cumulus the sun's thermals build, grey with rain and showers; they drift on the wind
        let (cover, wind, storm) = match w.weather.as_ref() {
            Some(wx) => {
                let c = wx.climate;
                let cu = wx.convection();
                let cover = if out.clouds_set {
                    out.clouds
                } else {
                    match planet_sky {
                        // a planet's tile: the local grid's cover over the player (from the air there,
                        // not the base climate) blended with the planet's sky
                        Some(s) => {
                            let rh = w.air().map_or(c.humidity, |a| a.humidity);
                            planet_cover(with_cumulus(humidity_cover(rh), cu.cover), s.here.cloud, s.cloud_upwind)
                        }
                        None => with_cumulus(humidity_cover(c.humidity), cu.cover),
                    }
                };
                let wv = c.wind();
                let grey = smooth(0.95, 1.15, c.humidity).max(smooth(0.0, 10.0, cu.shower));
                let storm = storm::storm_level(out.lightning.set, planet_sky.map(|s| s.here.storm), cu.shower);
                (cover, Vec4::new(wv[0], wv[1], 0.0, grey), storm)
            }
            None => (out.clouds, Vec4::ZERO, storm::storm_level(out.lightning.set, None, 0.0)),
        };
        let cover = if look.style == Style::Earth { storm::storm_cover(cover, storm) } else { cover };
        // a storm's air is grey whatever the humidity says
        let wind = Vec4::new(wind.x, wind.y, wind.z, wind.w.max(storm * 0.8));
        out.cover = cover;
        out.storm = storm;
        // the clouds carried on the wind (km), sped up threefold so they're seen to move
        let now = real.elapsed_secs_f64();
        let dt = (now - out.drift_at).clamp(0.0, 0.25) as f32;
        out.drift_at = now;
        let v = (Vec2::new(0.008, 0.003) + Vec2::new(wind.x, wind.y) * 0.001) * 3.0;
        // (kept small, so the shader's noise is fed numbers it resolves; a jump every few hours)
        out.drift = (out.drift + v * dt) % 4096.0;
        if std::mem::take(&mut out.strike) {
            if std::mem::take(&mut out.strike_held) {
                out.lightning.strike_held(now, *cam_t.forward());
            } else {
                out.lightning.strike(now);
            }
        }
        let lightning = planet_sky.map(|s| s.here.lightning);
        let (flash, bolt) = if look.style == Style::Earth { out.lightning.step(now, storm, lightning) } else { (Vec4::ZERO, Vec4::ZERO) };
        let quality = extras.detail.as_deref().map_or(2, |d| d.clouds);
        let mut u = sky_uniform(&look, cover, wind);
        u.clouds = Vec4::new(f32::from(quality), storm, out.drift.x, out.drift.y);
        u.flash = flash;
        u.bolt = bolt;
        out.flash_light = flash.w / (1.0 + bolt.x * 0.15);
        if let Some(m) = &out.planet_moons {
            let lit = |k: usize| if m.moons[k].is_some() { 1.0 } else { 0.0 };
            u.moon_lit = Vec4::new(lit(0), lit(1), lit(2), 0.0);
        }
        if let Some(st) = &out.station {
            u.station = st.dir.extend(st.radius);
            u.station_axis = st.axis.extend(sunlit(st.pos_km, look.sun));
            u.station_up = st.up.extend(st.clear);
        }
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
            // the share of the far rings not drawn yet: none planned is none missing
            let missing = extras.far_stats.as_deref().map_or(0.0, |f| if f.planned == 0 { 0.0 } else { f.missing as f32 / f.planned as f32 });
            match agl_m {
                None => u.tile.x = 1.0,
                Some(a) if tile_map_weight_with(a, missing) > 0.0 => {
                    let km = vox_core::BLOCK_M / 1000.0;
                    u.map.w += w.body.pos[2] * km;
                    u.tile = Vec4::new(tile_map_weight_with(a, missing), w.body.pos[0] * km, 0.0, 0.0);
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
        Style::Limbo | Style::Orbit | Style::Moon => look.light * 0.0,
        Style::Earth => look.light * (1.0 - look.night) * 0.4,
    };
    let air_vis = w.air().map_or(f32::INFINITY, |a| a.visibility);
    // the game's planet haze is thinned (Vox Stream, with no Detail, keeps the authored one)
    let detail = extras.detail.as_deref();
    let base = if look.style == Style::Earth && detail.is_some() { look.visibility * EARTH_HAZE_THIN } else { look.visibility };
    let mut vis = if volumetric { base.max(220.0) } else { base.min(air_vis.max(25.0)) };
    // the app's own Detail (Vox Stream has none: no cap there), from the view the world granted:
    // fewer rings than the device asks for end the far field sooner
    if let Some(d) = detail {
        let view = w.view_now();
        let view_m = f32::from(view.radius) * vox_core::world::CHUNK as f32 * vox_core::BLOCK_M;
        // from above the camera is tens of metres from you, and the fog is measured from it: it
        // ends at the view radius round you, not round the camera
        let back = if w.topdown_view() { cam_t.translation.distance(Vec3::from(w.body.pos) * w.block_size()) } else { 0.0 };
        vis = fog_visibility(vis, view_m + back, view.rings, d.far);
    }
    // a storm or a blizzard overhead cuts how far you see, after the cap: the clear-air view is
    // often the far field's whole reach, and a storm must still close in on it
    let weather = planet_sky.map_or(1.0, |s| visibility_factor(s.here.storm, s.here.blizzard));
    vis *= weather;
    // high over a planet's ground the air does not hide it (see `height_visibility`)
    if let Some(a) = agl_m {
        vis = height_visibility(vis, a);
    }
    // under water: the world's deep colour, thinning with the depth below the surface, and the
    // view shorter the deeper the eye is (docs/design/water.md section 8). The visibility only
    // ever lowers the fog's reach, so the detail's and the weather's caps still apply.
    let under = w.depth_below_surface(cam_t.translation / w.block_size());
    let h = if let Some(m) = under {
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
        // the other styles' fog closes in like a wall; earth's is clear air with fog at the far
        // edge, or the haze that thickens gently with distance (`Detail::haze`, and always in the
        // Vox Stream and under water)
        falloff: if look.style == Style::Earth {
            let edge = detail.is_some_and(|d| !d.haze) && under.is_none();
            earth_falloff(vis, weather, edge)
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

/// The world camera with the parts [`topdown_look`] reads: where it looks, its fog, its defocus.
type LensCameras<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Transform, Option<&'static DistanceFog>, Option<&'static bevy::post_process::dof::DepthOfField>),
    With<crate::WorldCamera>,
>;

/// The view from above's sky and lens: while the camera looks steeply down ([`topdown_sky`]) the
/// dome is hidden and the clear colour is the fog's, so the ground's far edge fades into the colour
/// behind it; and in the rows `Detail::for_camera` gives the view from above the near-plane
/// defocus is taken off the camera (kept here and put back when the view leaves it). Runs after
/// [`update`], which sets the fog.
#[allow(clippy::too_many_arguments)]
pub fn topdown_look(
    mut out: ResMut<Outdoors>,
    w: Res<WorldClient>,
    studio: Res<Studio>,
    detail: Option<Res<Detail>>,
    mut clear: ResMut<ClearColor>,
    cams: LensCameras,
    mut domes: Query<&mut Visibility, With<SkyDome>>,
    mut commands: Commands,
) {
    if !w.active() || !w.ready {
        return;
    }
    let Ok((cam, cam_t, fog, dof)) = cams.single() else { return };
    let look = out.sky();
    let keeps_dome = matches!(look.style, Style::Orbit | Style::Moon) || look.altitude_km > RAIN_CEILING_KM || out.map_shown;
    let top = detail.is_some() && w.topdown_view() && topdown_sky(cam_t.forward().y, keeps_dome);
    for mut v in &mut domes {
        let want = if top { Visibility::Hidden } else { Visibility::Inherited };
        if *v != want {
            *v = want;
        }
    }
    if top && let Some(f) = fog {
        clear.0 = f.color;
    }
    let lens = w.detail_now(detail.as_deref()).depth_of_field;
    if !lens && let Some(d) = dof {
        out.dof_held = Some(*d);
        commands.entity(cam).remove::<bevy::post_process::dof::DepthOfField>();
    } else if lens && dof.is_none() && let Some(d) = out.dof_held.take() {
        // the level may have dropped the passes while it was held (auto quality): put it back only
        // where the camera still carries them
        if studio.level >= crate::Level::Medium {
            commands.entity(cam).insert(d);
        }
    }
}

/// Above this altitude (km) it doesn't rain or snow on the camera.
const RAIN_CEILING_KM: f32 = 12.0;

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
    // no air up in orbit or on the moon, and the planet's storm doesn't reach the fall from
    // orbit's upper part: it rains only below the clouds
    let airless = matches!(look.style, Style::Orbit | Style::Moon) || look.altitude_km > RAIN_CEILING_KM;
    // from above the rain and the fog box stand where you are, at the ground, not under a camera
    // that is tens of metres up and back
    let at = if detail.is_some() && w.topdown_view() { Vec3::from(w.body.pos) * size } else { cam_t.translation };
    let rain = if airless { 0.0 } else { local_rain.max(planet_rain) };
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
                Transform::from_translation(at),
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
            t.translation = at;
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
        // the swell follows the wind (Pierson-Moskowitz: height goes with wind speed squared),
        // easing towards it so a change of weather rolls in. Only the height moves: the waves'
        // lengths come from the world's own swell (`swell_fade.z`), because a length that moved
        // would turn every crest's phase by an amount that grows with the distance from the origin
        let target = swell_for_wind(out.water.swell, speed);
        let dt = (now - out.swell_at).clamp(0.0, 1.0);
        out.swell_at = now;
        out.swell_now = ease_swell(out.swell_now, target, dt);
        let lift = out.swell_now;
        let [r, g, b] = out.water.tint;
        let tint = Color::srgba(r, g, b, 1.0);
        let (shallow, deep) = crate::blocks::water_colours(out.water.tint);
        // the app's own level (`Detail::water`); no Detail means the desktop's, as `Detail::of` says
        let numbers = crate::blocks::water_numbers(out.water.opacity, Detail::of(detail.as_deref()).water);
        // the swell fades out where full-detail water ends: the reach of the view, in metres (a
        // metre's change is too small to see, so the material is not touched for less)
        let view = w.view_now();
        let [f0, f1] = swell_fade_for(f32::from(view.radius) * vox_core::CHUNK as f32 * vox_core::BLOCK_M, view.rings > 0);
        let fade = Vec4::new(f0, f1, out.water.swell, 0.0);
        // the tide (docs/design/moons.md; the water shader lowers the sea at `SEA_SURFACE`, which
        // is `terrain::SEA` plus a source cell's 0.88): a millimetre's change is not worth a touch
        let tide = out.tide_m();
        let region = crate::water::water_region(w.biomes.source.as_ref(), size, out.water.regions);
        let changed = waters.get(&blocks.water).is_some_and(|m| {
            (m.extension.swell.z - tide).abs() > 0.001
                || m.extension.waves != wp
                || m.extension.swell.x != lift
                || m.extension.shallow != shallow
                || m.extension.deep != deep
                || m.extension.numbers != numbers
                || m.extension.region != region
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
            m.extension.region = region;
            m.extension.swell.z = tide;
            m.base.base_color = tint;
        }
    }
    // ---- the fog volume, baked from the weather twice a second (High quality)
    let Some(wx) = w.weather.as_ref() else { return };
    let foggy = !matches!(out.style, Style::Earth | Style::Orbit | Style::Moon) || air.is_some_and(|a| a.visibility < 3000.0 || a.humidity > 0.9);
    let want = foggy && studio.level == crate::Level::High && w.detail_now(detail.as_deref()).volumetric_fog;
    let span = FOG_BOX;
    let floor_y = wx.climate.ground.max(at.y - 8.0);
    let centre = Vec3::new(at.x, floor_y + span.y * 0.5, at.z);
    // the texture was baked round where the box was then; slide it so the fog stays put
    let offset = (centre - out.baked_at) / span;
    // the fog shines by the light it scatters (Bevy's fog takes no light from the sky, so
    // that's scaled up to stand for it): Limbo glows white all through
    let (colour, light_i, asym) = match out.style {
        // the sky's own white, so fog and sky meet without a seam
        Style::Limbo => (Color::linear_rgb(0.97, 0.97, 0.98), 18.0, 0.3),
        Style::Islands => (Color::srgb(0.66, 0.7, 0.82), 3.0, 0.55),
        Style::Sea => (Color::srgb(0.55, 0.62, 0.68), 2.4, 0.6),
        Style::Orbit | Style::Moon => (Color::srgb(0.0, 0.0, 0.0), 0.0, 0.5),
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
    detail: Option<Res<Detail>>,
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
    // the cloud shadows, when asked for and the sky has a cloud deck (docs/design/clouds.md)
    let shadows = detail.is_some_and(|d| d.cloud_shadows) && out.style == Style::Earth && (out.cover > 0.0 || out.storm > 0.0);
    let snow = Vec4::new(snow, if shadows { cloud_shadow_word(out.cover, out.storm) } else { 0.0 }, out.drift.x, out.drift.y);
    // the daylight the sky gives the cells' sky light (`block.wesl`, `max(sky * daylight, block)`): 1 by
    // day, 0 at night, fading through dusk with the sun, where the block light does not fade
    let daylight = (1.0 - out.sky().night).clamp(0.0, 1.0);
    // small changes wait, so the material isn't sent again every frame as puddles creep
    let stale = mats.get(&blocks.world_solid).is_some_and(|m| {
        let e = &m.extension;
        // (the rain rate only sets how busy the rings are: a coarser step will do)
        let d = (e.water - water).abs();
        e.relief.x != dip || e.relief_at != at || d.x.max(d.y) > 0.01 || d.w > 0.25 || e.water.z != water.z || (e.snow.x - snow.x).abs() > 0.01 || e.snow.y != snow.y
            // (the drift: sent again once the shadows have moved a metre and a half)
            || (snow.y > 0.0 && (e.snow.zw() - snow.zw()).length() > 0.0015) || (e.relief.w - daylight).abs() > 0.01
    });
    if stale && let Some(mut m) = mats.get_mut(&blocks.world_solid) {
        m.extension.relief.x = dip;
        m.extension.relief_at = at;
        m.extension.water = water;
        m.extension.snow = snow;
        m.extension.relief.w = daylight;
    }
}

/// The cloud shadows' cover and storm in one number for the block shader (`block.wesl`,
/// `cloud_shadow`): the cover in 250ths as the whole part, the storm as the fraction; never 0, which
/// is off.
pub fn cloud_shadow_word(cover: f32, storm: f32) -> f32 {
    let c = if cover.is_finite() { (cover.clamp(0.0, 1.0) * 250.0).round() } else { 0.0 };
    let s = if storm.is_finite() { storm.clamp(0.0, 0.99) } else { 0.0 };
    (c + s).max(1e-3)
}

pub mod storm;
mod station;
pub use station::{StationView, descent_station, orbit_view, planet_station, sunlit};

#[cfg(test)]
mod tests;
