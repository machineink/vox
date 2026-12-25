// Volumetric fire: a box drawn over a patch of flame cells, and each pixel of it marches a ray
// through the box, adding up the light the fire gives off and how much of what is behind it the
// fire lets through. Where the fire is hot, the air above and round it ripples and bends what is
// seen through it (heat haze), read from the frame as it stood before the fire was drawn.
//
// The fire's shape is not in the mesh: it is a 3D texture of the cells, one texel to a cell. Red is
// 1 where a cell holds flame; green is how much fire is round it (a blur of the reds), so a patch
// stands tallest in the middle. A texel is a cell's centre, so asking the texture for a point
// blends the cells round it: a lone cell is a soft hill, two side by side are one long ridge, and
// there is no seam where they meet (`fire_volume.rs`).
//
// A flame stands on the cell that holds it and rises up to about two and a half cells, so a point
// asks the three layers of cells at and below it what they have to say.
//
// Distances in here are in cells (blocks), not metres, so the noise is the same size at any block size.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, globals, view_transmission_texture, view_transmission_sampler},
};

struct FireVolume {
    // the box in cells: xyz lowest corner, w the block size in metres
    lo: vec4<f32>,
    // xyz the far corner
    hi: vec4<f32>,
    // the texture's first cell (xyz) and the fire's seed (w)
    origin: vec4<f32>,
    // the texture's size in cells (xyz) and the fire's brightness (w)
    dims: vec4<f32>,
    // the chunk this volume is for, in cells: x0, z0, x1, z1. Two volumes meet at a chunk's edge and
    // each fades out across the two cells round it, so between them they add up to one
    chunk: vec4<f32>,
    // x: how far the haze bends what is behind it, y: the haze on or off, z: steps along a ray
    look: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> fire: FireVolume;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var field: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var field_sampler: sampler;

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash31(i), hash31(i + vec3(1.0, 0.0, 0.0)), u.x),
            mix(hash31(i + vec3(0.0, 1.0, 0.0)), hash31(i + vec3(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash31(i + vec3(0.0, 0.0, 1.0)), hash31(i + vec3(1.0, 0.0, 1.0)), u.x),
            mix(hash31(i + vec3(0.0, 1.0, 1.0)), hash31(i + vec3(1.0, 1.0, 1.0)), u.x), u.y),
        u.z);
}

// three octaves, the whole thing carried upwards with the air
fn turbulence(p: vec3<f32>, up: f32) -> f32 {
    var val = 0.0;
    var amp = 0.55;
    var q = p - vec3(0.0, up, 0.0);
    for (var i = 0; i < 3; i++) {
        val += amp * noise3(q);
        q = q * 2.07 + vec3(1.7, -up * 0.5, 3.1);
        amp *= 0.5;
    }
    return val;
}

fn intersect_box(ro: vec3<f32>, rd: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec2<f32> {
    let inv = 1.0 / rd;
    let t0 = (lo - ro) * inv;
    let t1 = (hi - ro) * inv;
    let a = min(t0, t1);
    let b = max(t0, t1);
    return vec2(max(max(max(a.x, a.y), a.z), 0.0), min(min(b.x, b.y), b.z));
}

// black body, as light the screen can show: soot, then red, orange, and a pale yellow that goes
// white only in the hottest middle (the values above 1 are what the bloom picks up)
fn heat_colour(h: f32) -> vec3<f32> {
    let t = clamp(h, 0.0, 1.0);
    let soot = vec3(0.05, 0.015, 0.01);
    let red = vec3(0.9, 0.09, 0.01);
    let orange = vec3(2.6, 0.78, 0.06);
    let hot = vec3(5.0, 3.6, 1.5);
    if t < 0.3 {
        return mix(soot, red, t / 0.3);
    } else if t < 0.68 {
        return mix(red, orange, (t - 0.3) / 0.38);
    }
    return mix(orange, hot, (t - 0.68) / 0.32);
}

// what the cells say at a point, for the flames that stand on the layer `k` below the point's own:
// x is the flame's body there, y its height in cells, z how far up it the point is (0 to 1 is in
// the flame), w how much of the haze's plume is there
fn layer(cell_y: f32, k: f32, pos: vec3<f32>, frac_y: f32) -> vec4<f32> {
    let l = cell_y - k - fire.origin.y;
    if l < 0.0 || l >= fire.dims.y {
        return vec4(0.0, 1.0, 9.0, 0.0);
    }
    let uvw = vec3((pos.x - fire.origin.x) / fire.dims.x, (l + 0.5) / fire.dims.y, (pos.z - fire.origin.z) / fire.dims.z);
    let v = textureSampleLevel(field, field_sampler, uvw, 0.0).rg;
    // a flame is a cell and a half tall alone, and goes up to two and a half in the middle of a patch
    let height = 1.35 + 1.15 * v.g * v.g;
    let up = (k + frac_y) / height;
    return vec4(v.r, height, up, v.r * (1.0 - smoothstep(0.1, 1.0, up / 2.3)));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let s = fire.lo.w;
    let eye = view.world_position / s;
    let ro = eye;
    let rd = normalize(in.world_position.xyz / s - eye);

    let hit = intersect_box(ro, rd, fire.lo.xyz, fire.hi.xyz);
    if hit.x >= hit.y {
        discard;
    }
    // the box is drawn both sides so that it is still there when the eye is inside it; from outside
    // only the near side marches
    let inside = all(eye > fire.lo.xyz) && all(eye < fire.hi.xyz);
    if !inside && !is_front {
        discard;
    }

    // fewer steps the further away the fire is (it covers fewer pixels and shows less detail), and
    // never more than about six a cell along the ray
    let far_m = length(eye - 0.5 * (fire.lo.xyz + fire.hi.xyz)) * s;
    let want = mix(fire.look.z, 10.0, smoothstep(6.0, 28.0, far_m));
    let steps = max(4, i32(min(want, (hit.y - hit.x) * 6.0)));
    let dt = (hit.y - hit.x) / f32(steps);
    var t = hit.x + dt * hash31(vec3(in.position.xy, globals.time * 7.0));
    let time = globals.time;
    let seed = fire.origin.w;

    var glow = vec3(0.0);
    var transmittance = 1.0;
    var haze = vec2(0.0);

    for (var i = 0; i < steps; i++) {
        if transmittance < 0.02 {
            break;
        }
        let pos = ro + rd * t;
        let cell_y = floor(pos.y);
        let fy = pos.y - cell_y;

        // the flames that stand on this layer and on the one or two below it: each makes its own
        // density, and the thickest wins (no seam where the layers meet)
        // (stretched upwards, so the tongues are tall and thin)
        let l0 = layer(cell_y, 0.0, pos, fy);
        let l1 = layer(cell_y, 1.0, pos, fy);
        let l2 = layer(cell_y, 2.0, pos, fy);
        var density = 0.0;
        var heat = 0.0;
        var plume = max(l0.w, max(l1.w, l2.w));
        // the noise is the dear part: only where some flame could be (the stretched noise makes the
        // tongues tall and thin)
        if max(l0.x, max(l1.x, l2.x)) > 0.001 {
            let turb = turbulence(vec3(pos.x * 2.6 + seed, pos.y * 0.8, pos.z * 2.6 + seed * 0.7), time * 1.6);
            for (var k = 0; k < 3; k++) {
                var l = l0;
                if k == 1 {
                    l = l1;
                } else if k == 2 {
                    l = l2;
                }
                if l.x > 0.001 && l.z < 1.0 {
                    // the flame narrows as it rises, and the noise tears it into tongues, more so higher up
                    let up = l.z;
                    let q = l.x * (1.05 - 0.8 * pow(up, 0.9)) + (turb - 0.5) * (0.3 + 0.7 * up);
                    let d = smoothstep(0.3, 0.62, q) * smoothstep(0.0, 0.05, up) * (1.0 - smoothstep(0.78, 1.0, up));
                    if d > density {
                        density = d;
                        // the hottest part is the middle low down, cooler to the edges and the tips
                        heat = clamp((1.0 - up * 0.8) * (0.2 + 0.6 * l.x) * (0.5 + 0.9 * turb) + (turb - 0.5) * 0.4 + 0.18 * smoothstep(0.7, 1.0, d) * l.x - up * 0.12, 0.0, 1.0);
                    }
                }
            }
        }
        // the two volumes either side of a chunk's edge fade across it, and add up to one
        let ramp = clamp((pos.x - (fire.chunk.x - 1.0)) * 0.5, 0.0, 1.0) * clamp(((fire.chunk.z + 0.0) - pos.x + 1.0) * 0.5, 0.0, 1.0)
            * clamp((pos.z - (fire.chunk.y - 1.0)) * 0.5, 0.0, 1.0) * clamp(((fire.chunk.w + 0.0) - pos.z + 1.0) * 0.5, 0.0, 1.0);
        density *= ramp;
        plume *= ramp;

        let sigma = density * 1.5;
        let step_t = exp(-sigma * dt);
        // light from the fire that is further in is dimmed by the fire in front of it
        let emit = heat_colour(heat) * density * (0.4 + 0.6 * transmittance);
        glow += transmittance * emit * dt * 1.7;
        transmittance *= step_t;

        if fire.look.y > 0.5 {
            // the air above and round the fire: ripples that rise with it, strongest in the plume
            let rp = vec3(pos.x * 2.2, pos.y * 1.6, pos.z * 2.2);
            let rx = noise3(rp + vec3(0.0, -time * 2.4, 0.0)) - 0.5;
            let ry = noise3(rp + vec3(17.3, -time * 2.9, 5.1)) - 0.5;
            haze += vec2(rx, ry) * plume * dt;
        }
        t += dt;
    }

    // the world behind, bent by the haze; the bend fades with distance (a far fire would only blur
    // its surroundings) and towards the edges of the screen (where there is nothing to bend in)
    let screen_uv = in.position.xy / view.viewport.zw;
    let dist = length(eye - 0.5 * (fire.lo.xyz + fire.hi.xyz)) * s;
    let far = 1.0 - smoothstep(8.0, 30.0, dist);
    let edge = min(min(screen_uv.x, 1.0 - screen_uv.x), min(screen_uv.y, 1.0 - screen_uv.y));
    let near_edge = smoothstep(0.0, 0.08, edge);
    let bend = haze * fire.look.x * far * near_edge * (0.35 + 0.65 * transmittance);
    let uv = clamp(screen_uv + bend, vec2(0.002), vec2(0.998));
    let behind = textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb;

    // premultiplied over what is already drawn (the other chunk's volume included), so two volumes
    // overlapping at a chunk edge add up: the pixel becomes glow + transmittance * (the world, bent)
    let straight = textureSampleLevel(view_transmission_texture, view_transmission_sampler, clamp(screen_uv, vec2(0.002), vec2(0.998)), 0.0).rgb;
    return vec4(glow * fire.dims.w + transmittance * (behind - straight), 1.0 - transmittance);
}
