// Water: the surface moves in overlapping waves (worked out per pixel in world space, so
// neighbouring blocks of water join up), it reflects more the flatter you look across it
// (Fresnel), and the sky, sun and anything lit show in it through Bevy's lighting with the
// world's environment map.
//
// A world can also give its sea a swell (`"water": {"swell": metres}`): long waves that really
// lift and drop the surface (the vertex shader lifts only the open top of a pool), with pale crests
// where they peak. Heights are worked out from world x and z alone, so neighbouring blocks,
// chunks and the fragment shader all agree.
//
// A side face is not lifted, so where a wall of water meets air its top edge stays at the calm
// height while the open top rises and falls with the swell. The gap (in a crest) or sliver (in a
// trough) can be as tall as the swell. This is a known limit, and it has not yet been checked on
// screen.
//
// Noise keeps the sea from repeating: big waves come in sets that drift downwind (each wave's
// height rises and falls over a few of its lengths, moving at half its speed, as wave groups
// do), crests bend instead of running in straight lines, and patches of rougher water (gusts
// on the surface) pass across it.

import bevy_pbr::render::{
    mesh_functions,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
};

// The water's numbers, in one uniform binding (water.rs `WaterExt`): WebGPU allows 12 uniform
// buffers a stage, and the standard material's own with seven of these was 13.
struct WaterUniforms {
    // x: wave height, y: wave speed, z, w: the wind's direction (the main waves run with it)
    waves: vec4<f32>,
    // x: the swell's height (m, calm surface to the highest crest; 0: none), y: how pale the crests
    // go, z: the tide (m below high water, 0 or less; docs/design/moons.md), w: the block size (m)
    swell: vec4<f32>,
    // x, y: where the swell starts to fade and where it is gone, as horizontal distance (m) from the
    // camera. Flat ring water (the far field) starts where full-detail water ends, so the swell must
    // be gone there or the surface steps. y <= x: no fade. z: the world's own swell height (m): the
    // waves' lengths come from it, not from the wind's height, so they hold still as the wind changes.
    swell_fade: vec4<f32>,
    // the colour at no depth (the world's tint) and at depth (a deeper blue), as rgb
    shallow: vec4<f32>,
    deep: vec4<f32>,
    // x, y: how much water hides what is under it and how fast it turns deep, per metre of depth;
    // z: shore foam's width (m); w: the water level (2 full, 1 lite, 0 flat; Detail::water)
    numbers: vec4<f32>,
    // x, y: where the world's origin lies in the field of regions (cells of REGION_M); z: the cells the
    // field takes to come round again west to east (a planet's map wraps; 0: never); w: how strong the
    // regions are, 0 to 1 (`water::water_region`)
    region: vec4<f32>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterUniforms;
// The size of a region's cell (m); `water::REGION_M` is the same.
const REGION_M: f32 = 128.0;
// The generated sea's surface, in blocks: a source cell's top (0.88 of a block) on the sea's row
// (`terrain::SEA`, 8, in every planet's own blocks).
const SEA_SURFACE: f32 = 8.88;

// The detail table (docs/design/water.md section 9): each feature below is on from its row up.
const LEVEL_LITE: u32 = 1u;
const LEVEL_FULL: u32 = 2u;

// The level from binding 105, rounded so a float written by the host reads back exact.
fn detail_level() -> u32 {
    return u32(floor(water.numbers.w + 0.5));
}

// How many of the five waves the fragment shader sums: 5 full, 3 lite, 2 flat.
fn wave_count() -> i32 {
    if detail_level() >= LEVEL_FULL {
        return 5;
    }
    if detail_level() >= LEVEL_LITE {
        return 3;
    }
    return 2;
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(127.1, 311.7));
    let r = q + dot(q, q + 34.53);
    return fract(r.x * r.y);
}

// Smooth value noise, 0-1.
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2(1.0, 0.0)), u.x), mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), u.x), u.y);
}

// A lattice point's values in the two fields of regions, 0 to 1. Whole numbers all the way: a
// planet's map is hundreds of cells wide, where hash2's fractions run out of digits. One hash
// gives both fields (its two halves), so the second costs next to nothing.
fn region_hash(x: i32, y: i32, salt: u32) -> vec2<f32> {
    var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u) ^ salt;
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = h ^ (h >> 12u);
    return vec2(f32(h & 0xffffu), f32(h >> 16u)) / 65535.0;
}

// Smooth noise over the lattice; it comes round west to east every `round` cells (0: never).
fn region_noise(q: vec2<f32>, round: i32, salt: u32) -> vec2<f32> {
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    // the wrap is worked out once here, not at each corner: whole division is slow on a GPU
    var x0 = i.x;
    var x1 = i.x + 1;
    if round > 0 {
        x0 = ((x0 % round) + round) % round;
        x1 = select(x0 + 1, 0, x0 + 1 == round);
    }
    let a = mix(region_hash(x0, i.y, salt), region_hash(x1, i.y, salt), u.x);
    let b = mix(region_hash(x0, i.y + 1, salt), region_hash(x1, i.y + 1, salt), u.x);
    return mix(a, b, u.y);
}

// The sea's two regional fields at p (m), 0 to 1: x how rough, y which colour. Stretches of a
// hundred metres or two with smaller ones in them. They hold still: they belong to the place, not
// to the weather.
fn region_fields(p: vec2<f32>) -> vec2<f32> {
    if water.region.w <= 0.0 {
        return vec2(0.5);
    }
    let q = p / REGION_M + water.region.xy;
    let round = i32(water.region.z + 0.5);
    let n = 0.6 * region_noise(q, round, 0xcb1ab31fu) + 0.4 * region_noise(q * 4.0, round * 4, 0x9635663eu);
    return smoothstep(vec2(0.22), vec2(0.78), n);
}

// How rough the water is against the wind's own sea, from the fields' x: from under half to a third
// more. Both stages ask, so the surface and its shading agree.
fn region_rough(field: f32) -> f32 {
    return mix(1.0, 0.45 + 0.9 * field, water.region.w);
}

// What the water's colour is multiplied by, from the fields' y: from darker and bluer to paler and
// greener. A factor, so a world's own tint still rules (black water stays black).
fn region_tint(field: f32) -> vec3<f32> {
    return mix(vec3(1.0), mix(vec3(0.36, 0.55, 0.82), vec3(1.2, 1.35, 1.08), field), water.region.w);
}

// The wind's direction, as a rotation taking the waves' own frame to the world's.
fn wind_turn() -> mat2x2<f32> {
    var wd = water.waves.zw;
    if dot(wd, wd) < 1e-4 {
        wd = vec2(0.8, 0.6);
    }
    wd = normalize(wd);
    return mat2x2<f32>(vec2(wd.x * 0.8 + wd.y * 0.6, -wd.x * 0.6 + wd.y * 0.8), vec2(wd.x * 0.6 - wd.y * 0.8, wd.x * 0.8 + wd.y * 0.6));
}

// The swell at p (metres): height (x, m above the calm surface) and slope (y, z). `rough` is the
// place's own share of it (region_rough); its slope is left out, as the sets' is below.
fn swell_at(p: vec2<f32>, t: f32, rough: f32) -> vec3<f32> {
    if water.swell.x <= 0.0 {
        return vec3(0.0);
    }
    // direction, wavelength (m), share of the height: long and slow, all roughly downwind.
    // Bigger seas are longer seas too: a 1.5 m swell rolls in waves half again as long. The size
    // is the world's own, so the wind changes the height and not where the crests are.
    let long = 1.0 + 0.33 * water.swell_fade.z;
    let w = array<vec4<f32>, 4>(
        vec4(0.8, 0.6, 31.0, 0.38),
        vec4(0.97, 0.24, 19.0, 0.28),
        vec4(0.45, 0.89, 12.5, 0.2),
        vec4(0.96, -0.28, 7.5, 0.14),
    );
    let rot = wind_turn();
    var out = vec3(0.0);
    for (var i = 0; i < 4; i++) {
        let d = normalize(rot * w[i].xy);
        let len = w[i].z * long;
        let k = 6.2831853 / len;
        let c = sqrt(9.8 / k);
        let fi = f32(i);
        // crests bend: a slow, broad warp of the phase (under a third of a wave)
        let bend = 1.8 * (vnoise(p / (len * 2.6) + vec2(fi * 5.3, fi * 1.9) + t * 0.01) - 0.5);
        let phase = k * dot(d, p) - k * c * t + bend;
        // sets: the height swells and fades over a few wavelengths, travelling at half the
        // waves' speed (0.45 to 1.45, about 1 on average). Its slope is left out of the normal:
        // it changes over tens of metres, the waves over a few.
        let group = 0.45 + vnoise((p - d * c * 0.5 * t) / (len * 3.2) + vec2(fi * 2.7, fi * 4.1));
        // sharper crests than troughs: lift the sine towards its peak
        let s = sin(phase);
        let a = w[i].w * water.swell.x * rough * group;
        let h = a * (s + 0.35 * (s * s - 0.5));
        out.x += h;
        let dh = a * k * cos(phase) * (1.0 + 0.7 * s);
        out.y += d.x * dh;
        out.z += d.y * dh;
    }
    return out;
}

// How far the swell lifts a water vertex (m). The mesher sets bit 1 of the colour's w on an open
// top, so a flowing cell at any level rises and falls with the swell, and a side does not. A film
// hardly moves (its lift is scaled by smoothstep(0, 1, depth)), so the water does not break up at
// a shore. Flat ring water beyond the swell's fade has no swell at all.
fn swell_lift(c: vec4<f32>, p: vec2<f32>, t: f32) -> f32 {
    // a phone's flat row has no swell in the vertex shader (section 9)
    if detail_level() < LEVEL_LITE || (u32(floor(c.w + 0.5)) & 1u) == 0u {
        return 0.0;
    }
    if water.swell.x <= 0.0 {
        return 0.0;
    }
    var k = 1.0;
    if water.swell_fade.y > water.swell_fade.x {
        k = 1.0 - smoothstep(water.swell_fade.x, water.swell_fade.y, distance(p, view.world_position.xz));
    }
    return swell_at(p, t, region_rough(region_fields(p).x)).x * k * smoothstep(0.0, 1.0, c.x);
}

// How far the tide lowers a water vertex (m, 0 or below). The generated sea is high water; as the
// tide ebbs, the open tops at the sea's own height sink, uncovering the shallows (their sand
// shows through where the surface falls below it). Water at any other height (lakes, rivers above
// the sea, a player's pool) is left alone.
fn tide_drop(c: vec4<f32>, y: f32) -> f32 {
    if water.swell.z >= 0.0 || (u32(floor(c.w + 0.5)) & 1u) == 0u {
        return 0.0;
    }
    if abs(y - SEA_SURFACE * water.swell.w) > 0.3 * water.swell.w {
        return 0.0;
    }
    return water.swell.z;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    // Bevy may store a mesh's attributes compressed: unpack them as its own mesh shader does
    let v = decompress_vertex(packed, packed.instance_index);
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    var lift = 0.0;
    @if(VERTEX_COLORS)
    lift = swell_lift(v.color, wp.xz, globals.time) + tide_drop(v.color, wp.y);
    wp.y += lift;
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
    @if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    @if(VERTEX_UVS_A)
    out.uv = v.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
    @if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, v.instance_index);
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}

// The slope (d height / dx, d height / dz) of a sum of travelling waves at p (metres).
fn slope(p: vec2<f32>, t: f32) -> vec2<f32> {
    var g = vec2(0.0);
    // direction, wavelength (m), height (m), speed (m/s)
    let w = array<vec4<f32>, 5>(
        vec4(0.8, 0.6, 2.3, 0.022),
        vec4(-0.5, 0.86, 1.4, 0.014),
        vec4(0.2, -0.98, 0.9, 0.009),
        vec4(-0.94, -0.34, 0.55, 0.005),
        vec4(0.66, 0.75, 0.31, 0.003),
    );
    // turn the whole set so the first (longest) waves run with the wind
    let rot = wind_turn();
    // patches of rougher and calmer water (gusts on the surface), drifting downwind
    // the gusts are the full row's; the other rows keep the mean (1)
    var gusts = 1.0;
    if detail_level() >= LEVEL_FULL {
        gusts = 0.45 + 1.1 * vnoise((p - rot * vec2(0.8, 0.6) * t * 1.2) / 14.0);
    }
    let n = wave_count();
    for (var i = 0; i < n; i++) {
        let d = normalize(rot * w[i].xy);
        let k = 6.2831853 / w[i].z;
        let c = sqrt(9.8 / k) * water.waves.y;
        let phase = k * dot(d, p) - k * c * t;
        g += d * (w[i].w * water.waves.x * k * cos(phase));
    }
    return g * gusts;
}

// The wind's direction in world x and z (a unit vector; the default when none is set).
fn wind_dir() -> vec2<f32> {
    var wd = water.waves.zw;
    if dot(wd, wd) < 1e-4 {
        wd = vec2(0.8, 0.6);
    }
    return normalize(wd);
}

// A foam streak (0 to 1): a stripe of noise stretched along `along` (a unit vector in the plane of
// `q`) and drifting along it at `speed` (m/s). Its features are long along the flow and thin across
// it, so they read as streaks, not spots.
fn streak(q: vec2<f32>, t: f32, along: vec2<f32>, speed: f32) -> f32 {
    let s = dot(q, along) - t * speed;
    let c = dot(q, vec2(-along.y, along.x));
    return smoothstep(0.55, 0.8, vnoise(vec2(s * 0.9, c * 3.1)));
}

// Flowing water scrolls its pattern with the flow. A scroll that grows with time (flow * t) drifts
// apart wherever the flow changes, because the wave phase then takes t times the flow's gradient, and
// the normals turn to noise that worsens with uptime. So each copy of the pattern restarts every
// FLOW_PERIOD seconds and two copies, half a period apart, are blended by a triangle weight (a flow
// map). The offset stays under FLOW_PERIOD * speed metres whatever the uptime.
const FLOW_PERIOD: f32 = 2.0;

// The two scroll offsets (m) for a pattern moving at `speed` (m/s at unit flow): `a` for the copy
// now, `b` for the copy half a period on, and `wb` the weight of `b` (`a` has 1 - wb).
struct FlowScroll {
    a: vec2<f32>,
    b: vec2<f32>,
    wb: f32,
}

fn flow_scroll(flow: vec2<f32>, t: f32, speed: f32) -> FlowScroll {
    let xa = fract(t / FLOW_PERIOD);
    let xb = fract(t / FLOW_PERIOD + 0.5);
    // the copy is at its reset (weight 0) at xa = 0 and 1, and full at xa = 0.5
    let wa = 1.0 - abs(2.0 * xa - 1.0);
    return FlowScroll(flow * speed * FLOW_PERIOD * xa, flow * speed * FLOW_PERIOD * xb, 1.0 - wa);
}

// A second, shorter ripple octave for flowing water: two ripples (0.6 m and 0.27 m) that scroll with
// the flow, faster than the big waves (`p` is already shifted by the scroll). Its strength grows with
// the flow, so still water gets none.
fn ripple(p: vec2<f32>, flow: vec2<f32>) -> vec2<f32> {
    let strength = smoothstep(0.1, 0.8, length(flow));
    if strength <= 0.0 {
        return vec2(0.0);
    }
    // direction, wavelength (m), height (m)
    let w = array<vec4<f32>, 2>(
        vec4(0.94, 0.34, 0.6, 0.01),
        vec4(0.45, -0.89, 0.27, 0.005),
    );
    var g = vec2(0.0);
    for (var i = 0; i < 2; i++) {
        let d = normalize(w[i].xy);
        let k = 6.2831853 / w[i].z;
        g += d * (w[i].w * k * cos(k * dot(d, p)));
    }
    return g * strength;
}

@fragment
fn fragment(vertex_output: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vertex_output;
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let up = in.world_normal.y > 0.5;
    // the mesher's depth, flow and bits (docs/design/water.md section 8); zeros with no colours.
    // Bits: 1 open top, 2 side, 4 falling, 8 foot of a fall.
    var d = 0.0;
    var flow = vec2(0.0);
    var bits = 0u;
    // 1 where the mesher's colours are there; 0 leaves no shore foam on a mesh without them
    var coloured = 0.0;
    @if(VERTEX_COLORS)
    coloured = 1.0;
    @if(VERTEX_COLORS)
    d = in.color.x;
    @if(VERTEX_COLORS)
    flow = in.color.yz;
    @if(VERTEX_COLORS)
    bits = u32(floor(in.color.w + 0.5));
    let falling = (bits & 4u) != 0u;
    let foot = (bits & 8u) != 0u;
    let fast = length(flow);
    let t = globals.time;
    let p = in.world_position.xz;
    let wd = wind_dir();
    // the way the flow runs; the wind's way where there is none
    let fdir = select(wd, flow / max(fast, 1e-4), fast > 1e-3);
    let place = region_fields(p);
    var crest = 0.0;
    var foam = 0.0;
    // a gale (wave height over 2) roughens everything: no mirror, the lights smeared
    let gale = smoothstep(1.6, 2.5, water.waves.x);
    if up {
        let rough = region_rough(place.x);
        let sw = swell_at(p, t, rough);
        // flowing water: the big waves and the short ripple run with the flow (world space, so no seam
        // inside a cell); the ripple joins in as the flow speeds up. Still water needs only one copy.
        // the scroll is the lite and full rows'; the second ripple is the full row's only
        let level = detail_level();
        let moving = fast > 1e-3 && level >= LEVEL_LITE;
        let scroll_flow = select(vec2(0.0), flow, level >= LEVEL_LITE);
        let scroll_big = flow_scroll(scroll_flow, t, 1.5);
        let scroll_small = flow_scroll(scroll_flow, t, 2.4);
        var g_big = slope(p - scroll_big.a, t);
        var g_small = vec2(0.0);
        if level >= LEVEL_FULL {
            g_small = ripple(p - scroll_small.a, flow);
        }
        if moving {
            g_big = mix(g_big, slope(p - scroll_big.b, t), scroll_big.wb);
            if level >= LEVEL_FULL {
                g_small = mix(g_small, ripple(p - scroll_small.b, flow), scroll_small.wb);
            }
        }
        let g = g_big * rough + g_small + sw.yz;
        let n_up = normalize(vec3(-g.x, 1.0, -g.y));
        // from below (a back face) the normal points down, so the window test is one dot product
        pbr_input.N = select(n_up, -n_up, !is_front);
        // pale where the swell peaks and the water is steep: wind-torn crests
        if water.swell.x > 0.0 {
            let high = smoothstep(0.3, 0.85, sw.x / water.swell.x);
            let steep = smoothstep(0.06, 0.25, length(sw.yz));
            // foam is torn into streaks running with the wind: it varies across the wind fast
            // and along it slowly, and drifts downwind
            let across = dot(p, vec2(-wd.y, wd.x));
            let along = dot(p, wd) - t * 1.5;
            // the streaks are the full row's; the others keep plain whitecaps
            let streaks = detail_level() >= LEVEL_FULL;
            // a noise drawn out along the wind breaks them up: it bends their spacing and gaps the
            // gale's lanes, which would read as ruled lines on dark water without it
            var torn = 0.5;
            if streaks {
                torn = vnoise(vec2(across * 0.55, along * 0.09));
            }
            let stripe = select(1.0, 0.5 + 0.5 * sin(across * 4.1 + 9.0 * torn + 1.7 * sin(along * 0.35) + sin(across * 1.3)), streaks);
            // whitecaps on the crests; in a gale (wave height over 2) thin streaks everywhere
            let lanes = select(0.0, rough * gale * 0.22 * smoothstep(0.6, 1.0, stripe) * smoothstep(0.45, 0.9, torn), streaks);
            // whitecaps come with the wind: a quarter on a calm day, all of them from a fresh
            // breeze (wave height 1.7, about 6 m/s) up
            let caps = 0.25 + 0.75 * smoothstep(1.1, 1.7, water.waves.x);
            crest = clamp(high * caps * (0.5 + 0.5 * steep) * (0.55 + 0.45 * stripe) + lanes, 0.0, 1.0) * water.swell.y;
        }
        // shore foam: streaks drifting with the wind where the water is a film (its width is
        // water_numbers.z); flow foam on fast water, and white on a foot (bit 8)
        let shore = coloured * (1.0 - smoothstep(0.0, max(water.numbers.z, 0.01), d));
        // flow foam is the lite and full rows'; a phone's flat row has shore foam only
        let fast_foam = select(smoothstep(0.4, 0.9, fast), 1.0, foot) * f32(detail_level() >= LEVEL_LITE);
        foam = max(shore * streak(p, t, wd, 0.8), fast_foam * streak(p, t, fdir, 1.5 * max(fast, 0.2)));
    } else if falling && detail_level() >= LEVEL_LITE {
        // a fall's face (bit 4) gets white streaks that run down it: u across the face, v the height
        let hn = in.world_normal.xz;
        let across = vec2(-hn.y, hn.x) / max(length(hn), 1e-4);
        foam = streak(vec2(dot(in.world_position.xz, across), in.world_position.y), t, vec2(0.0, -1.0), 2.0);
    }
    let ndv = max(dot(pbr_input.N, pbr_input.V), 0.0);
    // Schlick's Fresnel for water (reflectance 2% straight down, all of it at a graze)
    let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);
    // the deeper, the more it hides what is under it and the bluer it is (docs/design/water.md
    // section 8): opacity 0 at a shore, near 1 deep
    let hide = 1.0 - exp(-water.numbers.x * d);
    let deepness = 1.0 - exp(-water.numbers.y * d);
    // the region colours water with depth to it; a film keeps the world's tint
    let tone = mix(water.shallow.rgb, water.deep.rgb, deepness) * mix(vec3(1.0), region_tint(place.y), deepness);
    var colour = vec4(tone, clamp(mix(hide, 1.0, fresnel), 0.0, 1.0));
    let white = max(crest, foam);
    if !is_front && up {
        // from below, inside Snell's window (about 48 degrees either side of straight up: ndv above
        // 0.66) the water is nearly clear; outside it the surface is a mirror, and the fog (applied
        // after the lighting) takes it. The shader has no fog colour: the deep tint stands in for it.
        // the flat row has no window: the deep tint stands in for the haze (section 9)
        let inside = smoothstep(0.62, 0.70, ndv) * f32(detail_level() >= LEVEL_LITE);
        colour = vec4(mix(water.deep.rgb, tone, inside), mix(1.0, 0.1, inside));
    } else {
        colour = mix(colour, vec4(0.86, 0.9, 0.92, 0.97), white);
    }
    pbr_input.material.base_color = colour;
    pbr_input.material.perceptual_roughness = mix(mix(0.035, 0.08, gale), 0.7, white);
    pbr_input.material.reflectance = vec3(0.5);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
