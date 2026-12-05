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

// x: wave height, y: wave speed, z, w: the wind's direction (the main waves run with it)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> waves: vec4<f32>;
// x: the swell's height (m, calm surface to the highest crest; 0: none), y: how pale the crests
// go, z: unused, w: the block size (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> swell: vec4<f32>;
// x, y: where the swell starts to fade and where it is gone, as horizontal distance (m) from the
// camera. Flat ring water (the far field) starts where full-detail water ends, so the swell must
// be gone there or the surface steps. y <= x: no fade.
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> swell_fade: vec2<f32>;
// The colour at no depth (the world's tint) and at depth (a deeper blue), as rgb.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> shallow_tint: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> deep_tint: vec4<f32>;
// x, y: how much water hides what is under it and how fast it turns deep, per metre of depth;
// z: shore foam's width (m); w: the detail level, 1 at full
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> water_numbers: vec4<f32>;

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

// The wind's direction, as a rotation taking the waves' own frame to the world's.
fn wind_turn() -> mat2x2<f32> {
    var wd = waves.zw;
    if dot(wd, wd) < 1e-4 {
        wd = vec2(0.8, 0.6);
    }
    wd = normalize(wd);
    return mat2x2<f32>(vec2(wd.x * 0.8 + wd.y * 0.6, -wd.x * 0.6 + wd.y * 0.8), vec2(wd.x * 0.6 - wd.y * 0.8, wd.x * 0.8 + wd.y * 0.6));
}

// The swell at p (metres): height (x, m above the calm surface) and slope (y, z).
fn swell_at(p: vec2<f32>, t: f32) -> vec3<f32> {
    if swell.x <= 0.0 {
        return vec3(0.0);
    }
    // direction, wavelength (m), share of the height: long and slow, all roughly downwind.
    // Bigger seas are longer seas too: a 1.5 m swell rolls in waves half again as long.
    let long = 1.0 + 0.33 * swell.x;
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
        let a = w[i].w * swell.x * group;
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
    if (u32(floor(c.w + 0.5)) & 1u) == 0u {
        return 0.0;
    }
    var k = 1.0;
    if swell_fade.y > swell_fade.x {
        k = 1.0 - smoothstep(swell_fade.x, swell_fade.y, distance(p, view.world_position.xz));
    }
    return swell_at(p, t).x * k * smoothstep(0.0, 1.0, c.x);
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
    lift = swell_lift(v.color, wp.xz, globals.time);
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
    let gusts = 0.45 + 1.1 * vnoise((p - rot * vec2(0.8, 0.6) * t * 1.2) / 14.0);
    for (var i = 0; i < 5; i++) {
        let d = normalize(rot * w[i].xy);
        let k = 6.2831853 / w[i].z;
        let c = sqrt(9.8 / k) * waves.y;
        let phase = k * dot(d, p) - k * c * t;
        g += d * (w[i].w * waves.x * k * cos(phase));
    }
    return g * gusts;
}

@fragment
fn fragment(vertex_output: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vertex_output;
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let up = in.world_normal.y > 0.5;
    var crest = 0.0;
    // a gale (wave height over 2) roughens everything: no mirror, the lights smeared
    let gale = smoothstep(1.6, 2.5, waves.x);
    if up {
        let sw = swell_at(in.world_position.xz, globals.time);
        let g = slope(in.world_position.xz, globals.time) + sw.yz;
        pbr_input.N = normalize(vec3(-g.x, 1.0, -g.y));
        // pale where the swell peaks and the water is steep: wind-torn crests
        if swell.x > 0.0 {
            let high = smoothstep(0.3, 0.85, sw.x / swell.x);
            let steep = smoothstep(0.06, 0.25, length(sw.yz));
            // foam is torn into streaks running with the wind: it varies across the wind fast
            // and along it slowly, and drifts downwind
            var wd = waves.zw;
            if dot(wd, wd) < 1e-4 {
                wd = vec2(0.8, 0.6);
            }
            wd = normalize(wd);
            let across = dot(in.world_position.xz, vec2(-wd.y, wd.x));
            let along = dot(in.world_position.xz, wd) - globals.time * 1.5;
            let streak = 0.5 + 0.5 * sin(across * 4.1 + 1.7 * sin(along * 0.35) + sin(across * 1.3));
            // whitecaps on the crests; in a gale (wave height over 2) thin streaks everywhere
            let lanes = gale * 0.3 * smoothstep(0.75, 0.98, streak) * (0.5 + 0.5 * sin(along * 0.11 + across * 0.07));
            crest = clamp(high * (0.5 + 0.5 * steep) * (0.55 + 0.45 * streak) + lanes, 0.0, 1.0) * swell.y;
        }
    }
    let ndv = max(dot(pbr_input.N, pbr_input.V), 0.0);
    // Schlick's Fresnel for water (reflectance 2% straight down, all of it at a graze)
    let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);
    // metres of water below this point (the mesher's depth, colour x; 0 with no colours)
    var d = 0.0;
    @if(VERTEX_COLORS)
    d = in.color.x;
    // the deeper, the more it hides what is under it and the bluer it is (docs/design/water.md
    // section 8): opacity 0 at a shore, near 1 deep
    let hide = 1.0 - exp(-water_numbers.x * d);
    let tone = mix(shallow_tint.rgb, deep_tint.rgb, 1.0 - exp(-water_numbers.y * d));
    var colour = vec4(tone, clamp(mix(hide, 1.0, fresnel), 0.0, 1.0));
    colour = mix(colour, vec4(0.86, 0.9, 0.92, 0.97), crest);
    pbr_input.material.base_color = colour;
    pbr_input.material.perceptual_roughness = mix(mix(0.035, 0.08, gale), 0.7, crest);
    pbr_input.material.reflectance = vec3(0.5);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
