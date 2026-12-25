// Flames on crossed quads: noise rising through a flame-shaped mask, flickering, hottest
// (white-yellow) low in the middle, orange, then red at the ragged tips. Drawn added onto
// what's behind, bright enough for the bloom to make a glow round it.
//
// No two fires burn alike: each one's seed (the vertex colour's red, from its block) sets how
// fast it rises, how tall and wide it stands and how fast it flickers, and slow noise makes it
// surge and settle by itself. The two crossed planes of one fire show different flames.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::globals,
};

// x: brightness, y, z: the wind across x and z (m/s): the flames lean with it
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(127.1, 311.7));
    let r = q + dot(q, q + 34.53);
    return fract(r.x * r.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2(1.0, 0.0)), u.x), mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), u.x), u.y);
}

// A number 0-1 from a fire's seed, a different one for each k.
fn trait_of(seed: f32, k: f32) -> f32 {
    return fract(sin(seed * 12.9898 + k * 78.233) * 43758.5453);
}

fn fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        s += a * noise(p);
        p = p * 2.1 + vec2(3.1, 1.7);
        a *= 0.5;
    }
    return s;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var r = 0.0;
    // the vertex colour's green: 1 for a lone fire, up to 1.8 deep in a patch of them
    var packed = 1.0;
    @if(VERTEX_COLORS)
    r = in.color.r;
    @if(VERTEX_COLORS)
    packed = clamp(in.color.g, 1.0, 1.8);
    let seed = r * 37.0;
    // this fire's own character
    let rise = mix(1.1, 1.9, trait_of(r, 1.0));
    let tall = mix(0.82, 0.96, trait_of(r, 2.0));
    let wide = mix(0.9, 1.25, trait_of(r, 3.0));
    let flick = mix(2.5, 6.0, trait_of(r, 4.0));
    let t = globals.time + seed * 3.0;
    // gusts: a slow wander that lifts the fire and brightens it, then lets it sink back
    let gust = noise(vec2(t * mix(0.25, 0.6, trait_of(r, 6.0)), seed * 1.7));
    let surge = mix(0.9, 1.06, gust);
    // which of the crossed planes this is: each shows its own flame
    var tx = 1.0;
    var tz = 1.0;
    @if(VERTEX_TANGENTS)
    tx = in.world_tangent.x;
    @if(VERTEX_TANGENTS)
    tz = in.world_tangent.z;
    let plane = step(0.0, tx * tz) * 13.7;
    // the wind's share along this quad: the flame leans over with it, more towards its tip
    var along = 0.0;
    @if(VERTEX_TANGENTS)
    along = dot(params.yz, normalize(in.world_tangent.xz));

    // y: 0 at the root, 1 at the top of the flame; x: -1 to 1 across
    let y = clamp(in.uv.y / (tall * surge), 0.0, 1.2);
    let yc = clamp(y, 0.0, 1.0);
    var x = (in.uv.x - 0.5) * 2.0 / wide;
    x -= clamp(along * 0.09, -0.7, 0.7) * pow(yc, 1.5) * 2.0;

    // the air is churned as the fire rises: slow big swirls low down, quick small ones higher up,
    // all carried upwards. The flame is bent and torn by it, more the higher it is
    let up = t * rise;
    let sw1 = fbm(vec2(x * 1.3 + seed + plane, y * 1.4 - up * 0.8)) - 0.5;
    let sw2 = fbm(vec2(x * 2.9 + 4.1 + plane, y * 2.6 - up * 1.5) + vec2(sw1, 0.0) * 1.2) - 0.5;
    let bend = (sw1 * 0.9 + sw2 * 0.6) * (0.25 + 1.3 * yc * yc);
    let xb = x + bend;

    // the body: a teardrop, rounded at the foot and drawn out to a point at the top, wobbling with
    // the flicker; its density is highest down the middle and falls away softly to its sides
    let wob = 1.0 + 0.1 * sin(t * flick + y * 5.0 + plane);
    let hw = 0.6 * packed * pow(max(sin(3.14159 * pow(yc, 0.55)), 0.0), 0.85) * wob;
    let dens = 1.0 - smoothstep(0.0, max(hw, 0.001), abs(xb));
    let body = dens * dens * (3.0 - 2.0 * dens) * smoothstep(0.0, 0.05, yc);

    // licks: the noise tears the fire into tongues, more of it the higher up, so the foot is full
    // and the top is ragged
    let tear = fbm(vec2(x * 2.2 + seed * 0.7 + plane, y * 3.2 - up * 1.8));
    let lick = smoothstep(0.22, 0.7, tear * 1.1 + (1.0 - yc) * 0.6);
    // deep in a patch the fire is one mass: a low bed of flame fills what the tongues leave
    let bed = (packed - 1.0) * 1.1 * (1.0 - smoothstep(0.0, 0.45, yc)) * (1.0 - smoothstep(0.55, 1.0, abs(x)));
    var a = clamp(body * lick * 1.35 + bed * (0.55 + 0.45 * tear), 0.0, 1.0) * (1.0 - smoothstep(0.9, 1.15, y));

    // heat: hottest in the low middle, cooling through orange to red at the sides and the tips
    let heat = clamp(dens * (1.0 - yc * 0.95) * (0.55 + 0.6 * lick) - yc * 0.12, 0.0, 1.0);
    var c = mix(vec3(0.42, 0.03, 0.0), vec3(0.95, 0.2, 0.01), smoothstep(0.0, 0.3, heat));
    c = mix(c, vec3(1.0, 0.5, 0.04), smoothstep(0.25, 0.6, heat));
    c = mix(c, vec3(1.0, 0.82, 0.38), smoothstep(0.65, 1.0, heat));

    // sparks: now and then a bright speck lifts off and drifts up, going out as it rises
    let cell = vec2(floor((x + 1.0) * 5.0 + seed), floor(y * 7.0 - up * 2.2));
    let h = hash2(cell + plane);
    let sp = vec2(fract((x + 1.0) * 5.0 + seed), fract(y * 7.0 - up * 2.2)) - vec2(0.5, 0.5);
    let spark = step(0.965, h) * (1.0 - smoothstep(0.0, 0.16, length(sp))) * (1.0 - yc) * smoothstep(0.15, 0.4, yc + 0.2);

    let flicker = (0.85 + 0.15 * noise(vec2(t * flick, seed))) * mix(0.9, 1.1, gust);
    let glow = c * a * 1.0 + vec3(1.0, 0.62, 0.15) * spark * 1.5;
    let alpha = clamp(a + spark, 0.0, 1.0);
    return vec4(glow * params.x * flicker, alpha);
}
