// The world's sky, drawn on a dome that follows the camera. Its styles (misc.w):
//
// - earth: blue overhead fading to the horizon's colour (warm at dusk), the ground's colour
//   below, the sun's disc and glow, a deck of cumulus marched through overhead (lit through
//   itself from the sun, silver-rimmed towards it; `cloud_deck`),
//   stars and the moon at night.
// - fog (the islands, the sea): fog going on for ever, drifting in slow banks, with three
//   moons (each a lit sphere with craters, a terminator and a halo) veiled behind it.
// - limbo (luminous): one even white in every direction, no horizon, no moons, nothing moving:
//   the place before you spawn (ADR 0008).
// - orbit: 250 km up (or `sky.orbit.x` km: the sky changes with the altitude of a fall). Black
//   space, stars and the Milky Way, a hard white sun; below, the planet itself (a sphere, so its
//   rim is 15.8° under eye level at 250 km, and curved), turning slowly underneath: oceans with
//   the sun's glint, land, clouds, city lights on the night side, the atmosphere a blue haze
//   towards the rim and a thin bright line above it. With a map texture (`sky.map.x`) the land,
//   sea, ice and clouds are the planet home's own, read from the texture; without, procedural.
// - moon: the orbit sky seen from the ground of an airless moon: the same stars and sun, the
//   ground colour below the horizon, no planet under it (its planet is a moon disc overhead).
//
// The earth style also draws that planet below the horizon while the altitude is over 20 km
// (the blend down from orbit), and a re-entry glow (`sky.orbit.y`) wraps the view in any style.
//
// Colours come from `outdoors.rs`, which draws the same sky (without the small detail) into
// the environment map that lights the world.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions,
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
};

struct Sky {
    sun: vec4<f32>,
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    ground: vec4<f32>,
    sun_colour: vec4<f32>,
    // x: night, y: cloud cover, z: cloud brightness, w: style (0 earth, 1 fog (islands, sea),
    // 2 limbo, 3 orbit, 4 moon: orbit's sky from the ground, with no planet below)
    misc: vec4<f32>,
    // direction + angular radius; colour + glow
    moon_a: vec4<f32>,
    moon_b: vec4<f32>,
    moon_c: vec4<f32>,
    moon_a_colour: vec4<f32>,
    moon_b_colour: vec4<f32>,
    moon_c_colour: vec4<f32>,
    // x, z: the wind the clouds drift on (m/s); w: how grey the clouds are (rain)
    wind: vec4<f32>,
    // x: the altitude (km) the planet is seen from; y: the re-entry glow (0-1)
    orbit: vec4<f32>,
    // the planet's map texture: x: 1 when there is one; y, z: the km it spans east and south;
    // w: the km from its north edge to the point the station hangs over
    map: vec4<f32>,
    // the map as the whole globe: x: the station's latitude (degrees); y: the latitudes the map
    // spans (degrees); z: how much of the globe mapping there is against the true-scale one (0-1)
    globe: vec4<f32>,
    // x: how much of the planet below the earth look draws where there is a map (1 in the orbit's
    // descent; on a planet's tile, fading with the height over the ground); y: the km east of the
    // map's rolled column the eye is (0 in the orbit's descent), as true scale reads it
    tile: vec4<f32>,
    // x, y, z: 1 where moon a, b, c is a planet's modelled moon, lit by the sun so it shows its
    // true phase (docs/design/moons.md); 0: the style's own light from one side
    moon_lit: vec4<f32>,
    // the station in orbit (docs/design/sky-station.md): towards it + its drawn half-span
    // (radians, 0: none); along its truss + how much the sun lights it; its deck's normal (away
    // from the planet) + how much of it the air lets through
    station: vec4<f32>,
    station_axis: vec4<f32>,
    station_up: vec4<f32>,
    // the cloud deck (docs/design/clouds.md): x the quality (0 flat, 1 lite, 2 full, 3 high),
    // y how stormy (0-1), z, w how far the wind has carried the clouds (km)
    clouds: vec4<f32>,
    // lightning: towards the flash + how bright it is (0: none); its distance (km), its bolt's
    // shape, 1 when a bolt reaches the ground
    flash: vec4<f32>,
    bolt: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: Sky;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var map_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var map_samp: sampler;

// The planet's radius, km, and the map texture's side in texels (`MAP_N` in outdoors.rs).
const PLANET_KM: f32 = 6371.0;
const MAP_N: f32 = 256.0;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2(1.0, 0.0));
    let c = hash2(i + vec2(0.0, 1.0));
    let d = hash2(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

fn fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < 5; i++) {
        s += a * noise(p);
        p = p * 2.03 + vec2(1.7, 9.2);
        a *= 0.5;
    }
    return s;
}

fn fbm3(p0: vec3<f32>) -> f32 {
    var p = p0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < 5; i++) {
        s += a * noise3(p);
        p = p * 2.02 + vec3(1.7, 9.2, 4.1);
        a *= 0.5;
    }
    return s;
}

// Stars: one candidate per cell of a grid on the sky, drawn as a soft round point.
fn stars(dir: vec3<f32>, density: f32, scale: f32) -> vec3<f32> {
    let p = dir * scale;
    let cell = floor(p);
    let h = hash3(cell);
    if h < 1.0 - density {
        return vec3(0.0);
    }
    let centre = cell + vec3(hash3(cell + 7.1), hash3(cell + 3.3), hash3(cell + 9.9));
    let d = length(p - centre);
    let k = (h - (1.0 - density)) / density;
    let tw = 0.7 + 0.3 * sin(globals.time * (1.5 + k * 7.0) + h * 50.0);
    // white, a few blue, a few orange
    let tint = mix(vec3(1.0, 0.75, 0.55), vec3(0.7, 0.8, 1.0), hash3(cell + 1.7));
    return tint * smoothstep(0.32, 0.0, d) * (0.6 + 3.0 * k * k) * tw;
}

// Stars in space: steady (no air to make them twinkle), each a soft point; the brightest
// (`spikes` > 0) with a cross of diffraction spikes. Colour by temperature: mostly white,
// some blue-white, some yellow and orange, a few red.
fn space_stars(dir: vec3<f32>, density: f32, scale: f32, gain: f32, spikes: f32) -> vec3<f32> {
    let p = dir * scale;
    let cell = floor(p);
    let h = hash3(cell);
    if h < 1.0 - density {
        return vec3(0.0);
    }
    let centre = cell + vec3(0.3) + 0.4 * vec3(hash3(cell + 7.1), hash3(cell + 3.3), hash3(cell + 9.9));
    // how far from the star across the sky (its direction, not the cell's corner, or stars
    // smear as the view turns)
    let o = (dir - normalize(centre)) * scale;
    // across the sky at this point (the star's own little plane)
    let t1 = normalize(cross(dir, vec3(0.0, 1.0, 0.0001)));
    let t2 = cross(dir, t1);
    let x = dot(o, t1);
    let y = dot(o, t2);
    let k = (h - (1.0 - density)) / density;
    let temp = hash3(cell + 1.7);
    var tint = vec3(1.0, 0.97, 0.94);
    if temp < 0.18 {
        tint = vec3(0.68, 0.78, 1.0);
    } else if temp < 0.32 {
        tint = vec3(1.0, 0.86, 0.62);
    } else if temp < 0.4 {
        tint = vec3(1.0, 0.62, 0.4);
    } else if temp < 0.43 {
        tint = vec3(1.0, 0.42, 0.3);
    }
    let bright = (0.35 + 2.6 * k * k) * gain;
    let d2 = x * x + y * y;
    // kept inside the star's own cell (anything wider is cut off at its edges)
    var v = exp(-d2 * 110.0) + 0.1 * exp(-d2 * 35.0);
    if spikes > 0.0 {
        v += spikes * k * (exp(-abs(x) * 45.0 - y * y * 30.0) + exp(-abs(y) * 45.0 - x * x * 30.0));
    }
    return tint * v * bright;
}

// A planet far off: a lit sphere (`n` its kind) with its own surface, phased by the sun, and
// for the ringed one its rings. Returns the colour and how much of what's behind it it covers.
// 0: a banded giant with a great storm, 1: a ringed giant, 2: a red desert world, 3: an ice world.
fn far_world(dir: vec3<f32>, at: vec3<f32>, r: f32, n: i32, sun: vec3<f32>) -> vec4<f32> {
    let c = normalize(at);
    let cosd = clamp(dot(dir, c), -1.0, 1.0);
    let ang = acos(cosd);
    // the ring plane, tilted, for the ringed giant
    let ring_n = normalize(vec3(0.25, 0.9, 0.35));
    var ring = vec4(0.0);
    if n == 1 && ang < r * 2.6 {
        let t = dot(c, ring_n) / dot(dir, ring_n);
        let rho = length(dir * t - c) / sin(r);
        if t > 0.0 && rho > 1.35 && rho < 2.35 {
            let bands = 0.55 + 0.45 * sin(rho * 38.0) * sin(rho * 11.0 + 1.0);
            let gap = smoothstep(0.02, 0.06, abs(rho - 1.92));
            // lit on the face the sun shines on, dimmer seen from the other side
            let lit = 0.25 + 0.75 * abs(dot(ring_n, sun));
            ring = vec4(vec3(0.85, 0.76, 0.58) * bands * lit * 0.9, 0.85 * gap * bands);
            // behind the planet: hidden where the planet's disc is
            if t > 1.0 && ang < r {
                ring.w = 0.0;
            }
        }
    }
    if ang >= r {
        // a faint glow round it, the light it sends
        return ring;
    }
    let side = normalize(cross(c, vec3(0.0, 1.0, 0.0001)));
    let up = cross(side, c);
    let off = dir - c * cosd;
    let p = vec2(dot(off, side), dot(off, up)) / sin(r);
    let z = sqrt(max(1.0 - dot(p, p), 0.0));
    let nrm = normalize(side * p.x + up * p.y - c * z);
    let lat = p.y;
    let lon = atan2(p.x, z);
    var col = vec3(0.5);
    if n == 0 {
        let wob = fbm(vec2(lon * 3.0, lat * 4.0) + globals.time * 0.002) * 0.25;
        let b = sin((lat + wob) * 22.0);
        col = mix(vec3(0.82, 0.72, 0.58), vec3(0.6, 0.42, 0.3), smoothstep(-0.2, 0.5, b));
        col = mix(col, vec3(0.92, 0.88, 0.8), smoothstep(0.7, 0.95, sin((lat + wob) * 9.0 + 1.0)) * 0.6);
        // the storm: an oval eye in the southern bands
        let storm = length((p - vec2(0.28, -0.32)) * vec2(1.0, 1.9));
        col = mix(col, vec3(0.78, 0.38, 0.26), smoothstep(0.17, 0.1, storm));
    } else if n == 1 {
        let b = sin(lat * 16.0 + fbm(vec2(lon * 2.0, lat * 6.0)) * 0.8);
        col = mix(vec3(0.9, 0.8, 0.6), vec3(0.78, 0.66, 0.46), smoothstep(-0.3, 0.6, b));
    } else if n == 2 {
        let land = fbm(p * 3.5 + 7.0);
        col = mix(vec3(0.72, 0.36, 0.2), vec3(0.42, 0.2, 0.13), smoothstep(0.45, 0.65, land));
        col = mix(col, vec3(0.95, 0.92, 0.9), smoothstep(0.82, 0.9, abs(lat)));
    } else {
        let swirl = fbm(p * 2.5 + 3.0);
        col = mix(vec3(0.5, 0.78, 0.86), vec3(0.35, 0.6, 0.78), smoothstep(0.4, 0.7, swirl));
        col = mix(col, vec3(0.95, 0.97, 1.0), smoothstep(0.62, 0.75, lat));
    }
    // lit by the sun, a soft terminator, darker towards the rim (and a thin bright atmosphere
    // on the worlds that have one)
    let light = smoothstep(-0.08, 0.3, dot(nrm, sun));
    let limb = 0.65 + 0.35 * z;
    var surface = col * limb * (0.012 + 1.15 * light);
    if n == 3 || n == 2 {
        surface += vec3(0.3, 0.5, 0.8) * pow(1.0 - z, 4.0) * light * 0.4;
    }
    let edge = smoothstep(r, r * 0.97, ang);
    // the rings in front of the planet cover it
    var out = vec4(surface, edge);
    if ring.w > 0.0 {
        out = vec4(mix(out.rgb, ring.rgb, ring.w), max(edge, ring.w));
    }
    return out;
}

// A moon: a lit sphere with craters, a soft halo. Returns the colour to add and how much of
// what's behind it the disc covers. `phased` lights it from the sun (its true phase), and then
// its dark side lets the day sky through.
fn moon(dir: vec3<f32>, m: vec4<f32>, col: vec4<f32>, seed: f32, phased: bool) -> vec4<f32> {
    if m.w <= 0.0 {
        return vec4(0.0);
    }
    let md = normalize(m.xyz);
    let r = m.w;
    let cosd = clamp(dot(dir, md), -1.0, 1.0);
    let ang = acos(cosd);
    var add = col.rgb * col.w * (0.05 * exp(-ang / (r * 2.2)) + 0.012 * exp(-ang / (r * 9.0)));
    if ang >= r * 1.02 {
        return vec4(add, 0.0);
    }
    // where on the disc, -1..1
    // (a moon straight overhead, as a planet's moons can be, takes its frame from the south)
    let axis = select(vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0), abs(md.y) > 0.99);
    let side = normalize(cross(md, axis));
    let up = cross(side, md);
    let off = dir - md * cosd;
    let p = vec2(dot(off, side), dot(off, up)) / sin(r);
    let z = sqrt(max(1.0 - dot(p, p), 0.0));
    let n = vec3(p, z);
    // lit from one side: a gibbous moon with a soft terminator; a planet's moon from the sun, in
    // the disc's own frame (x along side, y along up, z back towards the eye)
    var light = normalize(vec3(-0.55, 0.35, 0.75));
    if phased {
        let s = normalize(sky.sun.xyz);
        light = vec3(dot(s, side), dot(s, up), -dot(s, md));
    }
    let lit = smoothstep(-0.05, 0.25, dot(n, light));
    // maria and craters
    let q = n * 2.6 + vec3(seed);
    let maria = smoothstep(0.45, 0.7, fbm3(q));
    var crater = 0.0;
    for (var i = 0; i < 3; i++) {
        let f = fract(n.xy * (3.0 + f32(i) * 2.7) + seed * 0.37 + f32(i) * 0.21) - 0.5;
        crater += smoothstep(0.22, 0.12, length(f)) * smoothstep(0.05, 0.14, length(f)) * 0.25;
    }
    let albedo = (1.0 - 0.35 * maria) * (1.0 - crater * 0.6) * (0.85 + 0.15 * fbm3(q * 4.0));
    let limb = 0.75 + 0.25 * z;
    let surface = col.rgb * albedo * limb * (0.03 + 1.5 * lit);
    var edge = smoothstep(r * 1.02, r * 0.98, ang);
    if phased {
        // by day the unlit side is sky; at night it still hides the stars behind it
        edge *= max(lit, sky.misc.x);
    }
    return vec4(add * (1.0 - edge) + surface * edge, edge);
}

// Signed distance to a box at `c` with half-sizes `h`, and the share of a pixel `px` wide a shape
// at signed distance `d` covers.
fn sd_box(p: vec2<f32>, c: vec2<f32>, h: vec2<f32>) -> f32 {
    let q = abs(p - c) - h;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
}

fn coverage(d: f32, px: f32) -> f32 {
    return clamp(0.5 - d / px, 0.0, 1.0);
}

// A thin part (`d` from its middle line, `hw` half-wide) no thinner than a pixel: wider and fainter
// when it is under one, so the truss and the ring still read from far below.
fn thin(d: f32, hw: f32, px: f32) -> f32 {
    let w = max(hw, 0.5 * px);
    return coverage(d - w, px) * hw / w;
}

// The station in orbit (the Orbit world, tools/assets/build_orbit.py), seen from below: its plan
// as a flat shape on its deck's plane, in units of its half-span (171 half-metres): the Hub's
// dome, the truss east and west with a habitat at each end, the Wheel round the Hub, solar wings
// off the truss, the lander docked north and the freighter south. Lit by the sun when the planet's
// shadow is off it; its windows and beacons at night. Returns the colour to add and how much of
// what's behind it it covers.
fn station(dir: vec3<f32>, px_rad: f32) -> vec4<f32> {
    let s = sky.station;
    if s.w <= 0.0 {
        return vec4(0.0);
    }
    let md = normalize(s.xyz);
    let r = s.w;
    if dot(dir, md) < cos(min(r * 1.6 + px_rad * 4.0, 1.5)) {
        return vec4(0.0);
    }
    let n = normalize(sky.station_up.xyz);
    let axis = normalize(sky.station_axis.xyz);
    let bv = cross(n, axis);
    let dn = dot(dir, n);
    let mn = dot(md, n);
    if abs(dn) < 1e-4 {
        return vec4(0.0);
    }
    // where the look meets the deck's plane, in half-spans from the middle
    let hit = dir * (mn / dn) - md;
    let k = tan(r);
    let p = vec2(dot(hit, axis), dot(hit, bv)) / k;
    // a pixel in those units, larger where the plan is seen edge on
    let px = px_rad / r / max(abs(mn), 0.2);
    let ap = vec2(abs(p.x), abs(p.y));
    let rad = length(p);

    // the white hull: the dome, the habitats, the Wheel, the lander, the freighter
    var hull = coverage(rad - 0.129, px);
    hull = max(hull, coverage(sd_box(ap, vec2(0.953, 0.0), vec2(0.047, 0.152)), px));
    hull = max(hull, thin(abs(rad - 0.561), 0.018, px));
    hull = max(hull, coverage(sd_box(p, vec2(0.0, -0.32), vec2(0.04, 0.09)), px));
    hull = max(hull, thin(sd_box(p, vec2(0.0, -0.29), vec2(0.13, 0.0)), 0.012, px));
    hull = max(hull, coverage(sd_box(p, vec2(0.0, 0.77), vec2(0.05, 0.12)), px));
    // grey metal: the truss, the spokes and the tunnels
    var metal = thin(sd_box(ap, vec2(0.0, 0.0), vec2(0.877, 0.0)), 0.012, px);
    metal = max(metal, thin(sd_box(p, vec2(0.0, 0.34), vec2(0.0, 0.21)), 0.014, px));
    metal = max(metal, thin(sd_box(p, vec2(0.0, -0.18), vec2(0.0, 0.06)), 0.014, px));
    metal = max(metal, thin(sd_box(p, vec2(0.0, 0.61), vec2(0.0, 0.05)), 0.012, px));
    if rad > 0.129 && rad < 0.545 {
        metal = max(metal, thin(abs(ap.x - ap.y) * 0.7071, 0.006, px));
    }
    // the solar wings: dark blue cells
    var wing = coverage(sd_box(ap, vec2(0.69, 0.2), vec2(0.047, 0.165)), px);
    wing = max(wing, coverage(sd_box(ap, vec2(0.386, 0.16), vec2(0.047, 0.125)), px));

    let lit = sky.station_axis.w;
    let night = sky.misc.x;
    let shade = 0.025 + 4.0 * lit;
    var col = vec3(0.0);
    var a = 0.0;
    // painted back to front: wings, then metal, then hull
    let wing_col = vec3(0.05, 0.08, 0.2) * shade + vec3(0.25, 0.3, 0.45) * lit * 0.25;
    col = mix(col, wing_col, wing);
    a = max(a, wing);
    col = mix(col, vec3(0.5, 0.52, 0.55) * shade, metal);
    a = max(a, metal);
    col = mix(col, vec3(0.88, 0.89, 0.9) * shade, hull);
    a = max(a, hull);
    // windows round the Wheel and along the habitats, warm and brighter in the planet's shadow
    let windows = step(0.55, fract(atan2(p.y, p.x) * 24.0)) * thin(abs(rad - 0.561), 0.008, px)
        + step(0.5, fract(p.y * 30.0)) * coverage(sd_box(ap, vec2(0.953, 0.0), vec2(0.012, 0.14)), px);
    col += vec3(1.0, 0.72, 0.4) * windows * (0.15 + 0.85 * (1.0 - lit)) * (0.3 + 0.7 * night) * 0.8;
    // beacons, a few pixels across whatever its size: red at the west end, green at the east, and a
    // white strobe on the Hub
    var glow = vec3(0.0);
    let t = globals.time;
    let red = step(0.5, fract(t * 0.8));
    let green = step(0.5, fract(t * 0.8 + 0.5));
    let strobe = step(0.9, fract(t * 0.5 + 0.3));
    let spread = px * 1.3;
    glow += vec3(1.0, 0.1, 0.05) * exp(-length(p - vec2(-1.0, 0.0)) / spread) * red;
    glow += vec3(0.1, 1.0, 0.3) * exp(-length(p - vec2(1.0, 0.0)) / spread) * green;
    glow += vec3(1.0) * exp(-rad / spread) * strobe * 1.5;
    glow *= 0.3 + 0.7 * night;
    let clear = sky.station_up.w;
    return vec4((col * a + glow) * clear, a * clear);
}

// The planet seen from a height of `h` planet radii (1 + altitude / radius): where the look `dir`
// meets it, shaded by the sun. Returns the colour, and 1 in alpha if the look hits the planet
// (0 if it goes past into space). The ground slides by beneath (once round in 90 minutes, sped up
// tenfold so it's seen to move); the clouds are read from the turned position.
// How far along the look `dir` from `h` planet radii up the planet is met, in radii; -1 if the look
// goes past it.
fn planet_hit(dir: vec3<f32>, h: f32) -> f32 {
    let b = h * dir.y;
    let disc = b * b - (h * h - 1.0);
    if disc < 0.0 || b >= 0.0 {
        return -1.0;
    }
    return -b - sqrt(disc);
}

fn planet_view(dir: vec3<f32>, h: f32, sun: vec3<f32>) -> vec4<f32> {
    let t = planet_hit(dir, h);
    if t < 0.0 {
        return vec4(0.0);
    }
    let alt = (h - 1.0) * PLANET_KM;
    let n = normalize(vec3(0.0, h, 0.0) + dir * t);
    let a = globals.time * 0.0116;
    let q = vec3(n.x, n.y * cos(a) - n.z * sin(a), n.y * sin(a) + n.z * cos(a));
    var land = smoothstep(0.53, 0.57, fbm3(q * 3.1 + vec3(2.0, 5.0, 1.0)));
    var surface = mix(vec3(0.012, 0.04, 0.11), mix(vec3(0.11, 0.095, 0.06), vec3(0.05, 0.085, 0.035), fbm3(q * 11.0)), land);
    // how much cloud the weather has here (procedural: about 0.7)
    var cover = 0.7;
    var lit_land = land;
    if sky.map.x > 0.5 {
        // the planet's own map, drawn two ways blended by `sky.globe.z` (`globe_weight` in
        // outdoors.rs; every sum here is mirrored there). Both read the texture's texel centres:
        // hence the half texel.
        let half = vec2(0.5 / MAP_N);
        // low down, true scale: the point's offset from the sub-station point in km (east, south;
        // the angle by atan2, as acos of a number near 1 loses everything a map tile wide). East to
        // west texel i sits at (i - N/2) / N of the map's span and the sampler repeats; north to
        // south texel j sits at j / N of the span from the north edge and the sampler clamps.
        let across = n.xz;
        let len = length(across);
        let off = across / max(len, 1e-6) * atan2(len, n.y) * PLANET_KM;
        let uv_low = vec2((sky.tile.y + off.x) / sky.map.y + 0.5, (sky.map.w + off.y) / sky.map.z) + half;
        // high up, the globe: the map is the whole planet, its rows the latitudes from +span/2
        // down to -span/2 and its columns the 360 degrees round from the station's meridian
        // (`globe_uv`). Past the span the sampler's clamp gives the ice rows: the poles.
        let lat0 = radians(sky.globe.x);
        let sl = sin(lat0);
        let cl = cos(lat0);
        let lat = degrees(asin(clamp(sl * n.y - cl * n.z, -1.0, 1.0)));
        let lon = degrees(atan2(n.x, cl * n.y + sl * n.z));
        let uv_high = vec2(lon / 360.0 + 0.5, (sky.globe.y * 0.5 - lat) / sky.globe.y) + half;
        let g = sky.globe.z;
        var m_low = vec4(0.0);
        var m_high = vec4(0.0);
        // the map's ends are far from the station but not past the haze's reach from a few km up:
        // the land turns to ice over the last km before them (more of them the higher you are, as
        // the ground there is seen at a grazing angle), so there is no edge
        let to_end = min(uv_low.y, 1.0 - uv_low.y) * sky.map.z;
        let edge = smoothstep(0.0, 2.0 + 0.6 * alt, to_end);
        if g < 1.0 {
            m_low = textureSampleLevel(map_tex, map_samp, uv_low, 0.0);
            m_low = vec4(mix(vec3(0.85, 0.9, 0.95), m_low.rgb, edge), m_low.a);
        }
        if g > 0.0 {
            m_high = textureSampleLevel(map_tex, map_samp, uv_high, 0.0);
        }
        let m = mix(m_low, m_high, g);
        // from low down the map's texels (200 m) are too coarse: add the ground's own grain
        // (in map km, not from the eye, so the grain stays put on the ground as you move)
        let grain = 0.8 + 0.4 * fbm3(vec3((off + vec2(sky.tile.y, sky.map.w)) * 12.0, 0.7));
        surface = m.rgb * 0.5 * mix(grain, 1.0, smoothstep(20.0, 100.0, alt));
        // water is the blue-dominant colours; ice and snow are bright, and take no city lights
        land = 1.0 - smoothstep(2.0, 4.0, m.b / max(m.r, 0.02));
        lit_land = land * (1.0 - smoothstep(0.65, 0.8, min(m.r, min(m.g, m.b))));
        // the clouds' cover is the weather's over the map; towards and past its north and south
        // ends (true scale) it settles to a middling one, so the ice beyond is not striped by the
        // columns'; on the globe the poles are ice rows already
        cover = mix(mix(0.5, m_low.a, edge), m_high.a, g);
    }
    let swirl = fbm3(q * 4.0 + 3.0);
    let lo = 0.86 - 0.5 * cover;
    // the clouds are a layer a few km up: seen from below that, they are not on the ground
    let cloud = smoothstep(lo, lo + 0.24, fbm3(q * vec3(6.0, 10.0, 6.0) + swirl * 1.8)) * smoothstep(3.0, 12.0, alt);
    let ndl = dot(n, sun);
    let day = smoothstep(-0.12, 0.22, ndl);
    var col = mix(surface, vec3(0.92, 0.93, 0.95), cloud * 0.92) * (0.02 + 1.4 * day * max(ndl, 0.15));
    // the sun's glint off open water
    let glint = pow(max(dot(reflect(dir, n), sun), 0.0), 300.0) * (1.0 - land) * (1.0 - cloud) * day;
    col += sky.sun_colour.rgb * glint * 4.0;
    // cities on the night side, in clusters on land
    let cell = floor(q * 260.0);
    let city = lit_land * (1.0 - cloud) * (1.0 - day) * step(0.975, hash3(cell)) * smoothstep(0.45, 0.7, fbm3(q * 20.0));
    col += vec3(1.0, 0.62, 0.28) * city * 0.35;
    // looking through more air towards the rim: blue haze, and the sunset's orange
    // along the line between day and night
    let graze = pow(1.0 - clamp(-dot(dir, n), 0.0, 1.0), 6.0);
    let dusk = smoothstep(0.25, 0.0, abs(ndl)) * smoothstep(-0.2, 0.05, ndl);
    col = mix(col, vec3(0.25, 0.45, 0.95) * (0.08 + 0.92 * day) + vec3(0.6, 0.25, 0.05) * dusk * 0.5, graze * 0.65);
    return vec4(col, 1.0);
}

// The cloud deck: a slab of cumulus a couple of km up, marched along the look (Schneider's
// Horizon Zero Dawn clouds, cut down for a sky dome), stylised in the march itself rather than
// after it: puffy shapes with firm edges, the light in a few flat tones, a rim on thin edges. A
// coverage map in 2D says where cloud may be; a height profile rounds the bases and tops; a
// little 3D noise erodes the edges. Each step lights itself with a short march towards the sun
// (Beer's law), darkens its creases where it is thin (the powder term), and scatters forwards (a
// two-lobe phase), so the sun's side of a cloud rims silver and the far side is grey. The march
// starts at a per-pixel offset so the steps don't band. docs/design/clouds.md.
//
// The quality (`sky.clouds.x`, `Detail::clouds`) sets the cost: 0 one flat layer and no march,
// 1 lite (12 steps, 2 light taps, one billow octave), 2 full (22, 3), 3 high (32, 4). A storm
// (`sky.clouds.y`) gathers the deck into cells, lower, darker and closed, and in their hearts
// thunderheads rise to the tropopause and spread into anvils; lightning (`sky.flash`, `sky.bolt`)
// lights them from inside and draws bolts under them. The clouds sit on the world, not on the
// eye: the camera's place is added, as the cloud shadows on the blocks (`block.wesl`) do.
const CLOUD_BASE_KM: f32 = 1.4;
const CLOUD_TOP_KM: f32 = 3.0;
// a storm cell's base, and a thunderhead's top and anvil
const STORM_BASE_KM: f32 = 0.9;
const TOWER_TOP_KM: f32 = 9.0;
const ANVIL_KM: f32 = 7.6;
const CLOUD_FAR_KM: f32 = 60.0;

// a cheaper fbm, `n` octaves, for the big shapes
fn fbm_n(p0: vec2<f32>, n: i32) -> f32 {
    var p = p0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < n; i++) {
        s += a * noise(p);
        p = p * 2.03 + vec2(1.7, 9.2);
        a *= 0.5;
    }
    return s;
}

// How tall the storm's towers can grow: none in a shower, full in a storm.
fn towering(storm: f32) -> f32 {
    return smoothstep(0.3, 0.6, storm);
}

// A storm's cells at `q` (km on the world): x how much of a cell is here (0-1: lower, darker,
// closed), y how much of a thunderhead's core (0-1), z the big field itself. Cells about 10 km
// across, over more of the sky as the storm grows.
fn storm_cells(q: vec2<f32>, storm: f32) -> vec3<f32> {
    if storm <= 0.0 {
        return vec3(0.0);
    }
    let big = fbm_n(q * 0.08 + vec2(17.0, 3.0), 3);
    let c0 = 0.62 - 0.28 * storm;
    let cell = smoothstep(c0, c0 + 0.12, big) * min(storm * 2.0, 1.0);
    let core = smoothstep(c0 + 0.1, c0 + 0.17, big) * towering(storm);
    return vec3(cell, core, big);
}

// how much cloud there is at a point (km, the eye at the origin; `shift` the eye's place on the
// world plus the wind's drift). `detail` fades the billows in (0-1); below 0 the shapes are coarse
// as well (the far march's long steps would turn fine noise into grain).
fn cloud_density(p: vec3<f32>, shift: vec2<f32>, cover: f32, storm: f32, detail: f32) -> f32 {
    let q = p.xz + shift;
    let sc = storm_cells(q, storm);
    let base = mix(CLOUD_BASE_KM, STORM_BASE_KM, sc.x);
    if p.y < base {
        return 0.0;
    }
    // where cloud may be: big soft cells of it, more of them as the cover rises (and closed in a
    // storm's cell)
    // (an `if`, not `select`: a select works out both)
    var map: f32;
    if detail < 0.0 {
        map = fbm_n(q * 0.5, 2);
    } else {
        map = fbm(q * 0.5);
    }
    let c = max(cover, sc.x * 0.92);
    let h = clamp((p.y - base) / (CLOUD_TOP_KM - base), 0.0, 1.0);
    // flat bottoms, rounded tops: the cover needed rises with the height, so a cloud narrows upwards
    let need = 0.78 - c * 0.5 + h * h * 0.25;
    var d = smoothstep(need, need + 0.16, map) * smoothstep(0.0, 0.1, h) * smoothstep(1.0, 0.75, h);
    // a thunderhead: a column out of the cell's heart, narrowing a little as it climbs
    if sc.y > 0.0 {
        let ht = clamp((p.y - base) / (TOWER_TOP_KM - base), 0.0, 1.0);
        let col = smoothstep(0.0, 0.25, sc.y - 0.35 * ht + (map - 0.5) * 0.7) * smoothstep(1.0, 0.94, ht);
        d = max(d, col);
    }
    // its anvil: a flat sheet under the tropopause, spread wider than the column and carried
    // downwind
    if p.y > ANVIL_KM - 0.3 && storm > 0.3 {
        let along = normalize(vec2(1.0, 0.35) + sky.wind.xz * 0.05);
        let bd = fbm_n((q - along * 2.5) * 0.08 + vec2(17.0, 3.0), 3);
        let c0 = 0.62 - 0.28 * storm;
        let foot = smoothstep(c0 + 0.02, c0 + 0.1, bd) * towering(storm);
        let slab = smoothstep(ANVIL_KM - 0.3, ANVIL_KM + 0.4, p.y) * smoothstep(TOWER_TOP_KM + 0.2, TOWER_TOP_KM - 0.4, p.y);
        d = max(d, foot * slab * smoothstep(0.3, 0.55, map));
    }
    if detail > 0.0 && d > 0.0 {
        // billows eaten out of the edges (rounded lumps: one minus the noise's distance from its
        // middle), more of it at the base, where a cumulus is ragged
        let w = vec3(q.x, p.y, q.y);
        // (no finer than about twice a step, or the steps alias it into streaks; the lite
        // quality's `detail` is under 1 and keeps the coarse octave alone)
        var n = noise3(w * 2.6);
        if detail > 0.75 {
            n = n * 0.65 + noise3(w * 5.8 + 3.1) * 0.35;
        }
        let ero = 1.0 - abs(n - 0.5) * 2.0;
        let k = (0.62 - 0.22 * h) * min(detail, 1.0);
        d = clamp((d - ero * k) / (1.0 - ero * k), 0.0, 1.0);
        // stylised: puffy, with a firm edge rather than a long soft fade
        d = smoothstep(0.0, 0.3, d);
    } else if detail < 0.0 {
        d = smoothstep(0.0, 0.3, d);
    }
    return d;
}

// Cirrus: thin streaks of ice far above the deck (about 8 km), one flat layer of noise stretched
// along the wind, lit warm from the sun's side. Cheap: no march, two octaves. Returns its light
// and how much of the sky behind it shows through.
fn cirrus(dir: vec3<f32>, sun: vec3<f32>, night: f32, cover: f32) -> vec4<f32> {
    let e = dir.y;
    if e <= 0.02 {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let p = dir.xz * (8.0 / e) + (vec2(0.012, 0.004) + sky.wind.xz * 0.0015) * 3.0 * globals.time;
    // stretched across the wind so the streaks lie along it, then warped so they curl
    let along = normalize(vec2(1.0, 0.35) + sky.wind.xz * 0.05);
    let q = vec2(dot(p, along), dot(p, vec2(-along.y, along.x)));
    let warp = fbm(q * vec2(0.06, 0.12) + 7.0);
    let n = fbm(q * vec2(0.07, 0.4) + vec2(warp * 4.0, warp * 2.0));
    // in patches, not one even sheet
    let patches = smoothstep(0.42, 0.62, fbm(p * 0.012 + 3.0));
    let amount = smoothstep(0.5, 0.75, n) * patches * smoothstep(0.02, 0.2, e) * (0.25 + 0.6 * cover) * (1.0 - 0.7 * sky.wind.w);
    let towards = max(dot(dir, sun), 0.0);
    let lit = sky.sun_colour.rgb * (1.0 - night) * (0.9 + 1.4 * pow(towards, 6.0)) + mix(sky.horizon.rgb, sky.zenith.rgb, 0.4) * 0.6;
    let a = amount * 0.55;
    return vec4(lit * sky.misc.z * a, 1.0 - a);
}

fn hg(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (12.566371 * pow(1.0 + g2 - 2.0 * g * cos_t, 1.5));
}

// The flash's colour: a cold white, a little violet.
const FLASH_RGB: vec3<f32> = vec3(0.82, 0.86, 1.0);

// Where the flash is (km from the eye): under its direction at its distance, inside the cloud a
// little over the base.
fn flash_at() -> vec3<f32> {
    let f = sky.flash.xyz;
    let level_dir = normalize(vec2(f.x, f.z) + vec2(1e-5, 0.0));
    return vec3(level_dir.x * sky.bolt.x, STORM_BASE_KM + 1.2, level_dir.y * sky.bolt.x);
}

// The cloud's light and its shading words, shared by the march and the flat layer.
struct CloudLight {
    sun_light: vec3<f32>,
    // how low the sun is (1 at the horizon, 0 a quarter of the way up): the warm hour
    low: f32,
    // the warm hour's colour on the clouds (from the sun's own, kept bright as the sun fades)
    warm: vec3<f32>,
    phase: f32,
    cos_t: f32,
    bright: f32,
}

fn cloud_light(dir: vec3<f32>, sun: vec3<f32>, night: f32) -> CloudLight {
    var l: CloudLight;
    // rain and storms: greyer clouds
    l.bright = sky.misc.z * (1.0 - 0.55 * sky.wind.w);
    // the sun's light, failing at night (the sky's ambient carries what's left); the deck is
    // a couple of km up, so it keeps the sun a little after the ground has lost it
    let sun_up = smoothstep(-0.12, 0.03, sun.y);
    l.low = (1.0 - smoothstep(0.0, 0.3, sun.y)) * sun_up * (1.0 - night);
    l.sun_light = sky.sun_colour.rgb * (1.0 - night) * sun_up * 2.6 * l.bright;
    let hue = sky.sun_colour.rgb / max(max(sky.sun_colour.r, sky.sun_colour.g), 1e-3);
    l.warm = mix(hue, vec3(1.0, 0.42, 0.38), 0.35) * smoothstep(-0.17, -0.03, sun.y) * (1.0 - smoothstep(0.03, 0.25, sun.y)) * (1.0 - night * 0.6);
    l.cos_t = dot(dir, sun);
    l.phase = mix(hg(l.cos_t, 0.6), hg(l.cos_t, -0.25), 0.35) * 12.566371;
    return l;
}

// The cheapest clouds (quality 0): one flat layer at the deck's base, read once, shaded by its
// thickness. Same coverage as the march, so the shapes match the shadows.
fn cloud_flat(dir: vec3<f32>, sun: vec3<f32>, night: f32, shift: vec2<f32>, cover: f32, storm: f32) -> vec4<f32> {
    let e = dir.y;
    let t = CLOUD_BASE_KM / e;
    let l = cloud_light(dir, sun, night);
    let q = dir.xz * t + shift;
    let sc = storm_cells(q, storm);
    let map = fbm(q * 0.5);
    let c = max(cover, sc.x * 0.92);
    let need = 0.78 - c * 0.5 + 0.02;
    let d = max(smoothstep(need, need + 0.16, map), sc.y);
    let thick = smoothstep(need, need + 0.45, map) + sc.x * 0.5;
    let ambient = mix(sky.horizon.rgb, sky.zenith.rgb, 0.4) * 0.45 * l.bright;
    let lum = l.sun_light * (0.55 - 0.35 * min(thick, 1.0)) * (0.6 + l.phase * 0.4) + ambient * (1.0 - 0.5 * thick)
        + l.sun_light * l.low * 0.5;
    let fade = exp(-t / 28.0) * smoothstep(0.01, 0.08, e);
    let alpha = d * 0.95 * mix(0.35, 1.0, fade);
    return vec4(mix(sky.horizon.rgb, lum, fade) * alpha, 1.0 - alpha);
}

fn cloud_deck(dir: vec3<f32>, sun: vec3<f32>, night: f32, px: vec2<f32>) -> vec4<f32> {
    let cover = sky.misc.y;
    let storm = sky.clouds.y;
    let e = dir.y;
    if e <= 0.01 || (cover <= 0.0 && storm <= 0.0) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    // the clouds stay on the world as the eye moves, and drift on the wind
    let shift = view.world_position.xz * 0.001 + sky.clouds.zw;
    let quality = i32(round(sky.clouds.x));
    if quality <= 0 {
        return cloud_flat(dir, sun, night, shift, cover, storm);
    }
    // the slab along the look, the far part cut off where the haze would hide it anyway
    let tower = towering(storm);
    let lo = mix(CLOUD_BASE_KM, STORM_BASE_KM, min(storm * 2.0, 1.0));
    let hi = mix(CLOUD_TOP_KM, TOWER_TOP_KM + 0.2, tower);
    let t0 = lo / e;
    if t0 > CLOUD_FAR_KM {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    // (near the horizon the slab is long: march its first few km, which hold what shows; in a
    // storm on to the thunderheads tens of km off, in a second march of longer, coarser steps)
    let t1 = min(CLOUD_TOP_KM / e, min(t0 + 3.5, CLOUD_FAR_KM));
    let t2 = max(min(hi / e, min(t0 + 3.5 + 30.0 * tower, CLOUD_FAR_KM)), t1);
    let n1 = select(select(32, 22, quality == 2), 12, quality == 1);
    let n2 = select(0, i32(f32(n1) * tower) + 1, tower > 0.0 && t2 > t1 + 0.1);
    let taps = select(select(4, 3, quality == 2), 2, quality == 1);
    let dt1 = (t1 - t0) / f32(n1);
    let dt2 = (t2 - t1) / f32(max(n2, 1));
    let l = cloud_light(dir, sun, night);
    let light_dir = normalize(vec3(sun.x, max(sun.y, 0.08), sun.z));
    let lite = select(1.0, 0.7, quality == 1);
    // lightning: where the flash is and how bright
    let fl = sky.flash.w;
    let fl_at = flash_at();
    // the march's start, per pixel: white noise (an ordered pattern such as interleaved
    // gradient noise shows as fine hatching on a still frame, with no TAA to resolve it)
    let jitter = hash2(floor(px) + vec2(0.5, 0.5));
    var trans = 1.0;
    var col = vec3(0.0);
    var t = t0 + dt1 * jitter;
    // how far in the cloud first shows (km): the haze is by that, not the slab's start
    var t_seen = -1.0;
    // the far march's step, cut to a quarter once it finds a tower (backing up one long step),
    // so the tower's face is found to within a short step and doesn't show as grain
    var dt_far = dt2;
    var refined = false;
    // the same in the deck, by half: its face (a storm's closed base) is found to within a
    // short step, so it isn't grainy
    var dt_near = dt1;
    var refined_near = false;
    for (var i = 0; i < n1 + n2; i++) {
        let far = i >= n1;
        if i == n1 {
            t = t1 + dt2 * jitter;
        }
        let dt = select(dt_near, dt_far, far);
        let p = dir * t;
        // the billows fade out with distance, where steps are too far apart to show them
        let d = cloud_density(p, shift, cover, storm, select(smoothstep(30.0, 10.0, t) * lite, -1.0, far));
        if far && !refined && d > 0.003 {
            refined = true;
            t = max(t - dt_far, t1);
            dt_far *= 0.25;
            t += dt_far * jitter;
            continue;
        }
        if !far && !refined_near && d > 0.003 && i > 0 {
            refined_near = true;
            t = max(t - dt_near, t0);
            dt_near *= 0.5;
            t += dt_near * jitter;
            continue;
        }
        if d > 0.003 {
            if t_seen < 0.0 {
                t_seen = t;
            }
            let sc = storm_cells(p.xz + shift, storm);
            // a storm's cloud is denser, so darker underneath (kept modest: a dense cloud's edge
            // falls between the steps, and the per-pixel start shows as grain)
            let sigma = 9.0 + 7.0 * sky.wind.w + 3.0 * sc.x;
            // the light that reaches this point through the cloud towards the sun
            var od = 0.0;
            for (var j = 1; j <= taps; j++) {
                od += cloud_density(p + light_dir * (0.18 * f32(j * j)), shift, cover, storm, select(0.0, -1.0, far)) * 0.18 * f32(2 * j - 1);
            }
            // Beer's law, with a softer second term for the light scattered many times inside
            // (so a cloud's heart is grey, not black)
            let beer = max(exp(-od * sigma * 0.9), 0.3 * exp(-od * sigma * 0.2));
            let powder = 1.0 - exp(-d * sigma * 0.6);
            let h = clamp((p.y - CLOUD_BASE_KM) / (CLOUD_TOP_KM - CLOUD_BASE_KM), 0.0, 1.0);
            // the sky's light from above and around, brighter towards the tops; at dusk the
            // bases take the warm light the sky has near the sun
            let sky_amb = mix(sky.horizon.rgb, mix(sky.zenith.rgb, vec3(1.0), 0.4), 0.3 + 0.5 * h);
            let ambient = mix(sky_amb, sky.sun_colour.rgb * 0.8, l.low * 0.35) * (0.22 + 0.4 * h) * l.bright * (1.0 - 0.45 * sc.x);
            // stylised: the light remapped to a few soft, flat tones (lit, half-lit, shade)
            // rather than a smooth ramp, so a cloud reads as a shape
            let lit = beer * mix(0.55, 1.0, powder);
            let tone = smoothstep(0.03, 0.3, lit) * 0.5 + smoothstep(0.3, 0.65, lit) * 0.5;
            // and a rim on its thin edges, where the step is barely cloud and little of it is in
            // front: brightest looking towards the sun
            // (not on a storm's closed deck: there every step's start falls on a thin edge by chance,
            // and the rim showed as speckle)
            let rim = pow(1.0 - d, 3.0) * trans * (0.35 + 0.65 * pow(max(l.cos_t, 0.0), 4.0)) * (1.0 - 0.9 * sc.x) * (1.0 - 0.6 * storm);
            // dusk: the low sun lights the clouds from the side and under, warm all along their
            // bases, most towards the sun
            let under = l.low * (1.0 - h) * (0.35 + 0.65 * pow(max(l.cos_t, 0.0), 2.0)) * (0.4 + 0.6 * beer);
            var lum = l.sun_light * (tone * l.phase + rim * 1.6 + under * 1.2) + ambient
                // and the afterglow: the bases still lit pink-orange round sunset, from below the
                // horizon, after the sun's own light has gone
                + l.warm * (1.0 - h * 0.6) * (0.4 + 0.6 * pow(max(l.cos_t, 0.0), 2.0)) * (0.5 + 0.5 * beer) * 1.6 * l.bright;
            // lightning inside the cloud near the flash
            if fl > 0.0 {
                let r = length(p - fl_at);
                lum += FLASH_RGB * fl * 9.0 * exp(-r * r / 5.0);
            }
            // the step's own light, integrated over its depth (energy kept as the step thickens)
            let ext = d * sigma;
            let step_t = exp(-ext * dt);
            col += trans * lum * (1.0 - step_t);
            trans *= step_t;
            if trans < 0.02 {
                break;
            }
        }
        t += dt;
    }
    // into the haze with distance: far clouds thinner and towards the horizon's colour
    // (thunderheads are big: they show a little further)
    let seen = select(t0, t_seen, t_seen > 0.0);
    let fade = exp(-seen / mix(28.0, 40.0, tower)) * smoothstep(0.01, 0.08, e);
    let shown = 1.0 - trans;
    let alpha = shown * mix(0.35, 1.0, fade);
    let own = col * (alpha / max(shown, 1e-4));
    return vec4(mix(sky.horizon.rgb * alpha, own, fade), 1.0 - alpha);
}

// A lightning bolt from the cloud base to the ground under the flash: a jagged line (two scales
// of noise across it), a white core about a pixel wide and a violet glow round it, with a fork.
fn bolt(dir: vec3<f32>, px_rad: f32) -> vec3<f32> {
    let fl = sky.flash.w;
    if fl <= 0.0 || sky.bolt.z < 0.5 {
        return vec3(0.0);
    }
    let km = sky.bolt.x;
    let f = normalize(vec3(sky.flash.x, 0.0, sky.flash.z) + vec3(1e-5, 0.0, 0.0));
    // only on the side of the sky the flash is on
    let level_dir = normalize(vec3(dir.x, 0.0, dir.z) + vec3(1e-5, 0.0, 0.0));
    if dot(level_dir, f) < 0.9 {
        return vec3(0.0);
    }
    // where the look crosses the bolt's plane: height (km) and sideways (km)
    let side = vec3(-f.z, 0.0, f.x);
    let along = dot(dir, f);
    let y = dir.y / along * km;
    let x = dot(dir, side) / along * km;
    let top = STORM_BASE_KM + 0.1;
    if y > top || y < -0.05 {
        return vec3(0.0);
    }
    let s = sky.bolt.y;
    let fall = top - y;
    let path = (noise(vec2(fall * 2.2, s)) - 0.5) * 0.6 + (noise(vec2(fall * 8.0, s + 7.0)) - 0.5) * 0.3
        + (noise(vec2(fall * 30.0, s + 2.0)) - 0.5) * 0.08;
    // a fork from about a third of the way down, drifting off to one side and fading
    let fork_from = top * 0.65;
    let fork = path + (fork_from - y) * 0.5 * select(-1.0, 1.0, fract(s) > 0.5) + (noise(vec2(fall * 7.0, s + 3.0)) - 0.5) * 0.2;
    let w = px_rad * km;
    let core = smoothstep(w * 1.6, w * 0.4, abs(x - path));
    let glow = exp(-abs(x - path) / (w * 8.0 + 0.02));
    let fk = smoothstep(w * 1.2, w * 0.3, abs(x - fork)) * select(0.0, 0.6, y < fork_from) * smoothstep(0.0, 0.3, y);
    return FLASH_RGB * fl * (core * 6.0 + fk * 4.0 + glow * 0.5);
}

// The dome sits at infinity: its clip depth is 0 (the far plane of Bevy's reverse-Z, as the
// skybox does it), so it never hides the far terrain that is drawn beyond its 450 m radius
// (the mesh rings and the ray-march) and every nearer thing wins over it.
@vertex
fn vertex(@builtin(instance_index) instance_index: u32, @location(0) position: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.position.z = 0.0;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position.xyz);
    let sun = normalize(sky.sun.xyz);
    let night = sky.misc.x;
    let void_sky = sky.misc.w > 0.5 && sky.misc.w < 1.5;
    let luminous = sky.misc.w > 1.5 && sky.misc.w < 2.5;
    let orbit = sky.misc.w > 2.5;
    let moon_sky = sky.misc.w > 3.5;
    var planet = false;
    // how much cloud is in front of the station here (the earth sky's)
    var cloud_here = 0.0;
    let e = dir.y;

    var c: vec3<f32>;
    if e >= 0.0 {
        c = mix(sky.horizon.rgb, sky.zenith.rgb, pow(e, 0.45));
    } else {
        c = mix(sky.horizon.rgb, sky.ground.rgb, clamp(-e * 5.0, 0.0, 1.0));
    }

    if orbit {
        // the planet (radius 1) seen from the altitude (6371 km radius): where does the look hit it?
        let h = 1.0 + sky.orbit.x / PLANET_KM;
        let towards = max(dot(dir, sun), 0.0);
        let day_here = 1.0 - night;
        let pv = planet_view(dir, h, sun);
        if moon_sky && e < 0.0 {
            // on a moon the ground below the horizon is the regolith's, not a planet's
            c = sky.ground.rgb;
        } else if pv.a > 0.5 && !moon_sky {
            planet = true;
            c = pv.rgb;
        } else {
            c = sky.zenith.rgb;
            // the Milky Way: a band of faint light across the sky, brightest towards the
            // galaxy's heart, cut by dark lanes of dust, with a few glowing clouds of gas
            let galaxy = normalize(vec3(0.35, 0.62, -0.7));
            let gd = dot(dir, galaxy);
            let band = exp(-gd * gd * 26.0);
            let heart_dir = normalize(vec3(-0.85, 0.15, -0.5) - galaxy * dot(vec3(-0.85, 0.15, -0.5), galaxy));
            let heart = pow(max(dot(dir, heart_dir), 0.0), 5.0) * exp(-gd * gd * 60.0);
            // grainy, made of countless unresolved stars, and threaded with dust: thin dark
            // filaments (ridges of noise) rather than blobs
            let grain = fbm3(dir * 9.0) * (0.75 + 0.5 * noise3(dir * 160.0));
            let lanes = 1.0 - abs(fbm3(dir * 6.0 + 2.0) * 2.0 - 1.0);
            let dust = smoothstep(0.72, 0.95, lanes) * smoothstep(0.35, 0.6, fbm3(dir * 14.0 + 8.0)) * min(band + heart, 1.0);
            var glow = vec3(0.022, 0.022, 0.03) * band * (0.35 + grain) + vec3(0.06, 0.045, 0.032) * heart * (0.5 + grain);
            glow *= 1.0 - 0.75 * dust;
            let gas = smoothstep(0.6, 0.82, fbm3(dir * 3.2 + 11.0)) * (0.3 + band);
            glow += mix(vec3(0.05, 0.01, 0.032), vec3(0.008, 0.035, 0.045), fbm3(dir * 4.5 + 5.0)) * gas * (0.3 + fbm3(dir * 16.0));
            // the sun's glare drowns the faintest of it
            let glare_dim = 1.0 - 0.6 * day_here * pow(towards, 4.0);
            c += glow * glare_dim;
            // stars: many faint ones (more of them along the Milky Way), fewer bright, and a
            // handful brightest of all with spikes
            let more = 1.0 + 3.0 * band + 4.0 * heart;
            c += space_stars(dir, min(0.05 * more, 0.6), 900.0, 0.32, 0.0) * glare_dim;
            c += space_stars(dir, 0.02 * more, 380.0, 0.7, 0.0) * glare_dim;
            c += space_stars(dir, 0.02, 110.0, 1.4, 0.0);
            c += space_stars(dir, 0.012, 38.0, 2.2, 0.6);
            // the planets of this system, far off, lit by the sun
            var worlds = array<vec4<f32>, 4>(
                vec4(-0.55, 0.42, 0.72, 0.032),
                vec4(-0.45, 0.3, -0.84, 0.022),
                vec4(-0.95, 0.15, -0.1, 0.014),
                vec4(0.3, 0.8, -0.5, 0.017),
            );
            for (var i = 0; i < 4; i++) {
                let wd = far_world(dir, worlds[i].xyz, worlds[i].w, i, sun);
                c = mix(c, wd.rgb, wd.w);
            }
            // and the bright evening star, too small to show a disc
            let star_dir = normalize(vec3(0.82, 0.12, -0.56));
            c += vec3(1.0, 0.97, 0.9) * (exp(-acos(clamp(dot(dir, star_dir), -1.0, 1.0)) * 900.0) * 6.0);
            // the rim of the atmosphere: a thin bright line just above the planet's edge,
            // brightest on the sun's side
            let above = e - (-sqrt(1.0 - 1.0 / (h * h)));
            let flat_dir = normalize(vec3(dir.x, 0.0, dir.z) + vec3(1e-4, 0.0, 0.0));
            let flat_sun = normalize(vec3(sun.x, 0.0, sun.z) + vec3(1e-4, 0.0, 0.0));
            let sunside = 0.25 + 0.75 * smoothstep(-0.6, 0.8, dot(flat_dir, flat_sun));
            c += sky.horizon.rgb * (exp(-above / 0.006) * 1.6 + exp(-above / 0.03) * 0.3) * sunside;
            // the sun: a white disc darker towards its edge, a corona streaming out in rays,
            // and a little glare (no air to spread it)
            let sa = acos(clamp(dot(dir, sun), -1.0, 1.0));
            let sr = 0.014;
            let s_side = normalize(cross(sun, vec3(0.0, 1.0, 0.0001)));
            let s_up = cross(s_side, sun);
            let around = atan2(dot(dir, s_up), dot(dir, s_side));
            // the corona: streamers of different lengths all round, fading out over a few
            // of the sun's widths, and a faint wider glow
            let streak = fbm(vec2(around * 4.0, globals.time * 0.01)) * fbm(vec2(around * 11.0, 3.0 + globals.time * 0.007));
            let reach = sr * (0.6 + 3.5 * streak * streak);
            let out_by = max(sa - sr, 0.0);
            let corona = exp(-out_by / reach) * 1.2 + exp(-out_by / (sr * 0.35)) * 1.5 + exp(-sa / (sr * 5.0)) * 0.06;
            c += vec3(1.0, 0.93, 0.82) * day_here * corona + sky.sun_colour.rgb * day_here * pow(towards, 300.0) * 0.15;
            if sa < sr {
                let mu = sqrt(max(1.0 - (sa / sr) * (sa / sr), 0.0));
                c += vec3(1.0, 0.96, 0.88) * day_here * 70.0 * (0.45 + 0.55 * mu);
            }
        }
    } else if luminous {
        // Limbo: one flat white everywhere. No band at eye level and no drifting veils, since
        // either would draw the horizon the floor and fog are there to hide
        if e >= 0.0 {
            c = mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 1.0, e));
        } else {
            c = mix(sky.horizon.rgb, sky.ground.rgb, smoothstep(0.0, 0.5, -e));
        }
    } else if void_sky {
        // fog without end: darker overhead, brightest in a band at eye level where the
        // moonlight lies in it, a sea of fog below
        if e >= 0.0 {
            c = mix(sky.horizon.rgb, sky.zenith.rgb, smoothstep(0.0, 0.9, e));
        } else {
            c = mix(sky.horizon.rgb, sky.ground.rgb, smoothstep(0.0, 0.6, -e));
        }
        // strata: noise squashed flat so the fog lies in layers, warped by a second noise so the
        // layers curl, both drifting slowly
        let drift = vec3(globals.time * 0.009, 0.0, globals.time * 0.006);
        let warp = fbm3(dir * 3.0 + drift * 0.7);
        let strata = fbm3(vec3(dir.x * 2.2, dir.y * 11.0, dir.z * 2.2) + vec3(warp * 1.6) + drift);
        let wisp = fbm3(dir * 7.0 - drift * 1.6 + 11.0);
        c *= 0.72 + 0.5 * strata * (0.6 + 0.8 * wisp);
        // where the moonlight lies thickest
        c += sky.horizon.rgb * 0.35 * exp(-abs(e) * 7.0) * (0.6 + 0.8 * strata);
    } else {
        // the sun's glow and disc (the disc about half a degree across)
        let towards = max(dot(dir, sun), 0.0);
        c += sky.sun_colour.rgb * (1.0 - night) * (pow(towards, 10.0) * 0.35 + pow(towards, 300.0) * 2.0);
        let disc = smoothstep(0.99990, 0.99996, towards) * step(-0.02, sun.y);
        c += sky.sun_colour.rgb * disc * 40.0;
        // stars, only above the horizon
        if night > 0.01 && e > 0.0 {
            c += stars(dir, 0.01, 300.0) * night * smoothstep(0.0, 0.2, e);
        }
        // cirrus far up, then the cloud deck in front of it, both drifting with the wind
        if e > 0.0 && (sky.misc.y > 0.0 || sky.clouds.y > 0.0) {
            // the flash lights the sky round it through the rain
            let fl = sky.flash.w;
            if fl > 0.0 {
                c += FLASH_RGB * fl * (0.04 + 0.5 * pow(max(dot(dir, normalize(sky.flash.xyz)), 0.0), 6.0));
            }
            let ci = cirrus(dir, sun, night, sky.misc.y);
            c = c * ci.a + ci.rgb;
            let cl = cloud_deck(dir, sun, night, in.position.xy);
            c = c * cl.a + cl.rgb;
            cloud_here = 1.0 - cl.a;
        }
        // a bolt under the cloud, in front of everything far behind it
        if sky.flash.w > 0.0 {
            c += bolt(dir, 2.0 / max(view.clip_from_view[1][1] * view.main_pass_viewport.w, 1.0));
        }
        // coming down from orbit: the planet still fills what is below its rim, over 20 km on its
        // own (fading in over the first few km above that), and in a world with a map (the orbit's
        // descent) all the way down: the ground under the faller, lost in the haze with
        // distance as the earth look takes over. The air's reach grows with the altitude, and the
        // haze goes by 60 km, where the orbit look draws the planet itself.
        let alt = sky.orbit.x;
        let mapped = sky.map.x > 0.5;
        if (alt > 20.0 || (mapped && sky.tile.x > 0.0)) && e < 0.0 {
            let h = 1.0 + alt / PLANET_KM;
            let pv = planet_view(dir, h, sun);
            if pv.a > 0.5 {
                var pw = 1.0;
                if !mapped {
                    pw = smoothstep(20.0, 45.0, alt);
                } else if alt < 20.0 {
                    // on a planet's tile the map fades out towards the ground, where the real
                    // far field and chunks are (`tile_map_weight` in outdoors.rs)
                    pw = sky.tile.x;
                }
                let dist = planet_hit(dir, h) * PLANET_KM;
                let haze = (1.0 - exp(-dist / (10.0 + 4.0 * alt))) * (1.0 - smoothstep(20.0, 60.0, alt));
                let seen = mix(pv.rgb, sky.horizon.rgb, haze);
                c = mix(c, seen, pw);
                planet = pw > 0.5;
            }
        }
    }

    // the moons, in front of everything else in the sky
    for (var i = 0; i < 3; i++) {
        var m = sky.moon_a;
        var col = sky.moon_a_colour;
        var phased = sky.moon_lit.x > 0.5;
        if i == 1 {
            m = sky.moon_b;
            col = sky.moon_b_colour;
            phased = sky.moon_lit.y > 0.5;
        } else if i == 2 {
            m = sky.moon_c;
            col = sky.moon_c_colour;
            phased = sky.moon_lit.z > 0.5;
        }
        // the planet hides what's behind it
        if planet {
            break;
        }
        let mo = moon(dir, m, col, f32(i) * 3.7 + 1.3, phased);
        // in the fog they are veiled: faint discs in a glow
        let veil = select(select(1.0, 0.12, void_sky), 0.18, luminous);
        c = mix(c, c * (1.0 - mo.a) + mo.rgb, veil);
        // a corona round each moon where the fog scatters its light
        if void_sky && m.w > 0.0 {
            let ang = acos(clamp(dot(dir, normalize(m.xyz)), -1.0, 1.0));
            c += col.rgb * col.w * (0.05 * exp(-ang / (m.w * 1.6)) + 0.02 * exp(-ang / (m.w * 6.0)));
        }
    }
    // the station in orbit, behind the clouds, in front of the stars; a pixel's angle from the view
    if !planet {
        let px_rad = 2.0 / max(view.clip_from_view[1][1] * view.main_pass_viewport.w, 1.0);
        let st = station(dir, px_rad);
        let through = 1.0 - cloud_here;
        c = c * (1.0 - st.a * through) + st.rgb * through;
    }
    // the re-entry glow: air burning round you as you fall, brightest straight down (where you are
    // going) and in a band along the horizon, orange going to white, flickering
    let glow = sky.orbit.y;
    if glow > 0.0 {
        let down = max(-e, 0.0);
        let flick = 0.8 + 0.4 * noise(vec2(atan2(dir.z, dir.x) * 4.0, globals.time * 7.0));
        let band = pow(down, 1.5) * 0.9 + exp(-abs(e) * 5.0) * 0.4;
        let hot = mix(vec3(1.0, 0.36, 0.07), vec3(1.0, 0.85, 0.6), pow(down, 3.0));
        c += hot * band * flick * glow * 1.2;
    }
    return vec4(c, 1.0);
}
