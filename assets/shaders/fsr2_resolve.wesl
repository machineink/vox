// The temporal upscaler's resolve pass (the Mode::Fsr2 path, `upscale/temporal.rs`).
//
// The main pass drew this frame jittered, into the top-left `in_size` of the target. This pass
// writes a frame of `out_size`: it gathers the new samples around each output pixel, reprojects
// last frame's result with Bevy's motion vectors (the sky, which has none, with the camera's
// turn), throws the history away where the depth says the surface is new, clamps what is kept to
// the colours the new samples can see, and blends. The shape follows FidelityFX Super Resolution
// 2 (reproject, lock-less accumulate with a per-pixel history length, clamp); the clamp and the
// reversible tonemap follow Bevy's TAA (`taa.wesl`), which is not a resolution change itself.
//
// Colours are held "wrapped" (`c / (1 + max(c))`) so a bright pixel cannot dominate a blend or
// the clamp, and unwrapped on the way out. History alpha is how many frames it holds.

struct Fsr2 {
    in_size: vec2<f32>,
    out_size: vec2<f32>,
    // this frame's jitter in rendered pixels: sample j sits at j + 0.5 + jitter
    jitter: vec2<f32>,
    // the projection's focal terms
    focal: vec2<f32>,
    // a view-space direction now to the same one last frame
    view_delta: mat3x3<f32>,
    near: f32,
    reset: u32,
};

@group(0) @binding(0) var colour: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var motion: texture_2d<f32>;
@group(0) @binding(3) var history: texture_2d<f32>;
@group(0) @binding(4) var history_depth: texture_2d<f32>;
@group(0) @binding(5) var linear_sampler: sampler;
@group(0) @binding(6) var<uniform> fsr: Fsr2;

struct Output {
    @location(0) frame: vec4<f32>,
    @location(1) history: vec4<f32>,
    @location(2) history_depth: vec4<f32>,
};

// history frames held, at most (a blend of 1/17 when it is full)
const MAX_FRAMES: f32 = 16.0;
// the sky and the far rings hold fewer: clouds drift and have no motion vector of their own
const MAX_FRAMES_SKY: f32 = 8.0;
// how far the clamp's box reaches, in standard deviations
const CLAMP_GAMMA: f32 = 1.25;
// a surface whose depth differs from its history's by more than this share (plus a floor in
// metres) is new
const DISOCCLUSION_RATIO: f32 = 0.12;
const DISOCCLUSION_FLOOR_M: f32 = 0.25;
// what a pixel of motion costs the history: its frames are divided by 1 + this * pixels
const MOTION_FORGET: f32 = 4.0;
// how tight the new samples' window is, in rendered pixels: weight = exp(-k d^2)
const FILTER_K: f32 = 8.0;
const SKY_DEPTH_M: f32 = 1.0e9;

fn max3(x: vec3<f32>) -> f32 { return max(x.r, max(x.g, x.b)); }
fn wrap(c: vec3<f32>) -> vec3<f32> { return c / (max3(c) + 1.0); }
fn unwrap(c: vec3<f32>) -> vec3<f32> { return c / max(1.0 - max3(c), 1.0e-4); }

fn to_ycocg(rgb: vec3<f32>) -> vec3<f32> {
    return vec3(rgb.r / 4.0 + rgb.g / 2.0 + rgb.b / 4.0, rgb.r / 2.0 - rgb.b / 2.0, -rgb.r / 4.0 + rgb.g / 2.0 - rgb.b / 4.0);
}

fn from_ycocg(c: vec3<f32>) -> vec3<f32> {
    return max(vec3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z), vec3(0.0));
}

fn clip_to_box(h: vec3<f32>, centre: vec3<f32>, half_extent: vec3<f32>) -> vec3<f32> {
    let v = h - centre;
    let m = max3(abs(v / (half_extent + 1.0e-6)));
    if m > 1.0 {
        return centre + v / m;
    }
    return h;
}

fn load_wrapped(p: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(fsr.in_size) - vec2<i32>(1));
    return wrap(textureLoad(colour, q, 0).rgb);
}

// last frame's result at `uv` (0 to 1 over the whole output), 5-tap Catmull-Rom as in Bevy's TAA
fn sample_history(uv: vec2<f32>) -> vec4<f32> {
    let size = fsr.out_size;
    let texel = 1.0 / size;
    let pos = uv * size;
    let c = floor(pos - 0.5) + 0.5;
    let f = pos - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (c - 1.0) * texel;
    let p3 = (c + 2.0) * texel;
    let p12 = (c + w2 / w12) * texel;
    var sum = textureSampleLevel(history, linear_sampler, vec2(p12.x, p0.y), 0.0) * w12.x * w0.y;
    sum += textureSampleLevel(history, linear_sampler, vec2(p0.x, p12.y), 0.0) * w0.x * w12.y;
    sum += textureSampleLevel(history, linear_sampler, vec2(p12.x, p12.y), 0.0) * w12.x * w12.y;
    sum += textureSampleLevel(history, linear_sampler, vec2(p3.x, p12.y), 0.0) * w3.x * w12.y;
    sum += textureSampleLevel(history, linear_sampler, vec2(p12.x, p3.y), 0.0) * w12.x * w3.y;
    let total = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return sum / total;
}

// Where a sky pixel (no motion vector) was last frame: its direction, turned back by the camera's
// rotation since. `uv` is over the rendered image.
fn sky_history_uv(uv: vec2<f32>) -> vec2<f32> {
    let ndc = (uv * 2.0 - 1.0) * vec2(1.0, -1.0);
    let dir = vec3(ndc.x / fsr.focal.x, ndc.y / fsr.focal.y, -1.0);
    let prev = fsr.view_delta * dir;
    let z = min(prev.z, -1.0e-4);
    let pndc = vec2(prev.x / -z * fsr.focal.x, prev.y / -z * fsr.focal.y);
    return vec2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);
}

@fragment
fn resolve(@builtin(position) frag: vec4<f32>) -> Output {
    // this output pixel's centre, in rendered pixels, with the jitter taken out: where the scene
    // would be sampled with no jitter
    let rp = frag.xy * (fsr.in_size / fsr.out_size);
    let base = vec2<i32>(floor(rp - fsr.jitter));
    let uv = rp / fsr.in_size;

    // the new samples: a window over the 3x3 nearest, their colour for the blend and their box
    // for the clamp; the nearest surface's depth and motion for the reprojection
    var sum = vec3(0.0);
    var weight = 0.0;
    var m1 = vec3(0.0);
    var m2 = vec3(0.0);
    var near_depth = -1.0;
    var near_px = base;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let p = base + vec2(x, y);
            let c = load_wrapped(p);
            let d = (vec2<f32>(p) + 0.5 + fsr.jitter) - rp;
            let w = exp(-FILTER_K * dot(d, d));
            sum += c * w;
            weight += w;
            let yc = to_ycocg(c);
            m1 += yc;
            m2 += yc * yc;
            let q = clamp(p, vec2<i32>(0), vec2<i32>(fsr.in_size) - vec2<i32>(1));
            let dp = textureLoad(depth, q, 0);
            if dp > near_depth {
                near_depth = dp;
                near_px = q;
            }
        }
    }
    let current = sum / max(weight, 1.0e-4);

    let sky = near_depth <= 0.0;
    let z = select(fsr.near / near_depth, SKY_DEPTH_M, sky);

    var history_uv = vec2(-1.0);
    var motion_px = 0.0;
    if sky {
        history_uv = sky_history_uv(uv);
    } else {
        let mv = textureLoad(motion, near_px, 0).xy;
        history_uv = uv - mv;
        motion_px = length(mv * fsr.in_size);
    }

    var frames = 0.0;
    var rectified = current;
    let inside = all(history_uv >= vec2(0.0)) && all(history_uv <= vec2(1.0));
    if fsr.reset == 0u && inside {
        let h = sample_history(history_uv);
        let hz = textureLoad(history_depth, vec2<i32>(min(history_uv * fsr.out_size, fsr.out_size - 1.0)), 0).r;
        let new_surface = abs(z - hz) > max(DISOCCLUSION_RATIO * min(z, hz), DISOCCLUSION_FLOOR_M);
        if !new_surface {
            // the clamp: the history may be any colour the new samples could be, give or take
            let mean = m1 / 9.0;
            let sd = sqrt(max(m2 / 9.0 - mean * mean, vec3(0.0)));
            let clamped = from_ycocg(clip_to_box(to_ycocg(h.rgb), mean, sd * CLAMP_GAMMA));
            rectified = clamped;
            frames = h.a / (1.0 + MOTION_FORGET * motion_px);
        }
    }
    frames = min(frames, select(MAX_FRAMES, MAX_FRAMES_SKY, sky));

    // the blend: the longer the history, the less each new frame counts
    let alpha = 1.0 / (frames + 1.0);
    var blended = mix(rectified, current, alpha);
    if frames <= 0.0 {
        blended = current;
    }
    var out: Output;
    out.frame = vec4(unwrap(blended), 1.0);
    out.history = vec4(blended, frames + 1.0);
    out.history_depth = vec4(z, 0.0, 0.0, 0.0);
    return out;
}
