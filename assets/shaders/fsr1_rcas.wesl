// FSR 1, the sharpening half: RCAS (Robust Contrast Adaptive Sharpening), ported from AMD
// FidelityFX Super Resolution 1 (ffx_fsr1.h, `FsrRcasF`) to WESL. It runs on the tonemapped
// frame at the output's size, after EASU (`fsr1_easu.wesl`) has upscaled it. See docs/upscaling.md.
//
// Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Fsr1 {
    in_size: vec2<f32>,
    out_size: vec2<f32>,
    // exp2(-sharpness in stops): 1 is sharpest, 0.25 is a quarter as strong
    rcas: f32,
    // 1: a plain bilinear filter instead of EASU (the baseline it is compared with)
    bilinear: u32,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<uniform> fsr: Fsr1;

// the most RCAS may subtract from a pixel's neighbours' weight, 1/4 - 1/16 (AMD's FSR_RCAS_LIMIT)
const RCAS_LIMIT: f32 = 0.1875;

fn px(p: vec2<i32>) -> vec3<f32> {
    let hi = vec2<i32>(fsr.out_size) - vec2<i32>(1);
    return textureLoad(src, clamp(p, vec2<i32>(0), hi), 0).rgb;
}

fn luma2(c: vec3<f32>) -> f32 {
    return c.b * 0.5 + (c.r * 0.5 + c.g);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let sp = vec2<i32>(floor(in.position.xy));
    //   b
    // d e f
    //   h
    let b = px(sp + vec2<i32>(0, -1));
    let d = px(sp + vec2<i32>(-1, 0));
    let e = px(sp);
    let f = px(sp + vec2<i32>(1, 0));
    let h = px(sp + vec2<i32>(0, 1));
    let mn = min(min(min(b, d), f), h);
    let mx = max(max(max(b, d), f), h);
    // per channel, how far the pixel's weight may go negative before the result leaves [0, 1]
    let hit_min = min(mn, e) / max(4.0 * mx, vec3<f32>(1e-6));
    let hit_max = (vec3<f32>(1.0) - max(mx, e)) / min(4.0 * mn - vec3<f32>(4.0), vec3<f32>(-1e-6));
    let lobe3 = max(-hit_min, hit_max);
    let lobe = max(-RCAS_LIMIT, min(max(lobe3.r, max(lobe3.g, lobe3.b)), 0.0)) * fsr.rcas;
    let rcp = 1.0 / (4.0 * lobe + 1.0);
    let c = (lobe * b + lobe * d + lobe * h + lobe * f + e) * rcp;
    return vec4<f32>(c, 1.0);
}
