// Frame generation's interpolation (`framegen/render.rs`).
//
// Two real frames are in hand, the last (`prev`) and the one just drawn (`curr`, with its depth and
// Bevy's motion vectors from the prepass). This pass draws the frame half way between them. For an
// output pixel p, the surface seen there at the half-way moment was, in `curr`, at p + mv/2 and, in
// `prev`, at p - mv/2 (the motion vector is where a surface is now minus where it was). The two
// samples are averaged, unless the depth says they are not the same surface: where a surface has
// just uncovered something, only one frame saw it, and the one that is nearer wins.
//
// The motion is the nearest surface's within a 3x3 of the rendered pixels (as the temporal upscaler
// does), so an edge does not take the motion of what is behind it, and it is read where the surface
// is in `curr`, not at the output pixel, which matters for a surface that moves far. The sky has no motion vector
// and gets the camera's turn instead.
//
// It also writes this frame's linear depth, at the output's size, for the next pass to read as
// `prev_depth`.

struct Interp {
    in_size: vec2<f32>,
    out_size: vec2<f32>,
    // the projection's focal terms
    focal: vec2<f32>,
    // a view-space direction now to the same one at the previous real frame
    view_delta: mat3x3<f32>,
    near: f32,
    // 1: there is nothing before this frame (first one, a cut, a resize): it is shown as it is
    reset: u32,
};

@group(0) @binding(0) var prev: texture_2d<f32>;
@group(0) @binding(1) var curr: texture_2d<f32>;
@group(0) @binding(2) var prev_depth: texture_2d<f32>;
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var motion: texture_2d<f32>;
@group(0) @binding(5) var linear_sampler: sampler;
@group(0) @binding(6) var<uniform> fg: Interp;

struct Output {
    @location(0) frame: vec4<f32>,
    @location(1) depth: vec4<f32>,
};

// two surfaces are the same if their depths agree within this share (plus a floor in metres)
const SAME_RATIO: f32 = 0.10;
const SAME_FLOOR_M: f32 = 0.2;
const SKY_DEPTH_M: f32 = 1.0e9;

// where a sky pixel (no motion vector) was at the previous real frame, in uv: its direction, turned
// back by the camera's rotation since
fn sky_prev_uv(uv: vec2<f32>) -> vec2<f32> {
    let ndc = (uv * 2.0 - 1.0) * vec2(1.0, -1.0);
    let dir = vec3(ndc.x / fg.focal.x, ndc.y / fg.focal.y, -1.0);
    let prev_dir = fg.view_delta * dir;
    let z = min(prev_dir.z, -1.0e-4);
    let pndc = vec2(prev_dir.x / -z * fg.focal.x, prev_dir.y / -z * fg.focal.y);
    return vec2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);
}

fn load_depth(uv: vec2<f32>) -> f32 {
    let p = clamp(vec2<i32>(uv * fg.in_size), vec2<i32>(0), vec2<i32>(fg.in_size) - vec2<i32>(1));
    return textureLoad(depth, p, 0);
}

fn linear_z(d: f32) -> f32 {
    return select(fg.near / d, SKY_DEPTH_M, d <= 0.0);
}

// this pixel's motion, in uv (now minus before), from the nearest surface in the 3x3
fn motion_at(uv: vec2<f32>) -> vec2<f32> {
    let centre = vec2<i32>(uv * fg.in_size);
    var best = -1.0;
    var best_px = centre;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(centre + vec2(x, y), vec2<i32>(0), vec2<i32>(fg.in_size) - vec2<i32>(1));
            let d = textureLoad(depth, q, 0);
            if d > best {
                best = d;
                best_px = q;
            }
        }
    }
    if best <= 0.0 {
        return uv - sky_prev_uv(uv);
    }
    return textureLoad(motion, best_px, 0).xy;
}

fn inside(uv: vec2<f32>) -> bool {
    return all(uv >= vec2(0.0)) && all(uv <= vec2(1.0));
}

@fragment
fn interpolate(@builtin(position) frag: vec4<f32>) -> Output {
    let uv = frag.xy / fg.out_size;
    var out: Output;
    let own_depth = linear_z(load_depth(uv));
    out.depth = vec4(own_depth, 0.0, 0.0, 0.0);
    if fg.reset != 0u {
        out.frame = vec4(textureSampleLevel(curr, linear_sampler, uv, 0.0).rgb, 1.0);
        return out;
    }

    // where in `curr` is the surface that is at `uv` half way between? The motion belongs to the
    // surface at its place in `curr`, so look there: q = uv + mv(q) / 2, by a few steps (a surface
    // that moves a long way, as one near the camera does, is not where its neighbour's motion says)
    var q = uv;
    for (var i = 0; i < 3; i++) {
        q = uv + 0.5 * motion_at(clamp(q, vec2(0.0), vec2(1.0)));
    }
    let uv_curr = q;
    let uv_prev = q - motion_at(clamp(q, vec2(0.0), vec2(1.0)));
    let ok_curr = inside(uv_curr);
    let ok_prev = inside(uv_prev);
    let c = textureSampleLevel(curr, linear_sampler, clamp(uv_curr, vec2(0.0), vec2(1.0)), 0.0).rgb;
    let p = textureSampleLevel(prev, linear_sampler, clamp(uv_prev, vec2(0.0), vec2(1.0)), 0.0).rgb;

    var colour = 0.5 * (c + p);
    if ok_curr && ok_prev {
        let zc = linear_z(load_depth(clamp(uv_curr, vec2(0.0), vec2(1.0))));
        let pp = clamp(vec2<i32>(clamp(uv_prev, vec2(0.0), vec2(1.0)) * fg.out_size), vec2<i32>(0), vec2<i32>(fg.out_size) - vec2<i32>(1));
        let zp = textureLoad(prev_depth, pp, 0).r;
        let same = abs(zc - zp) <= max(SAME_RATIO * min(zc, zp), SAME_FLOOR_M);
        if !same {
            // one frame saw a surface the other did not: the nearer one is what is on show
            colour = select(p, c, zc <= zp);
        }
    } else if ok_curr {
        colour = c;
    } else if ok_prev {
        colour = p;
    } else {
        colour = textureSampleLevel(curr, linear_sampler, uv, 0.0).rgb;
    }
    out.frame = vec4(colour, 1.0);
    return out;
}
