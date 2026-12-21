// FSR 1, the upscaling half: EASU (Edge Adaptive Spatial Upsampling), ported from AMD FidelityFX
// Super Resolution 1 (ffx_fsr1.h, `FsrEasuF`) to WESL. The 12-tap kernel, the edge direction and
// length estimate and the lanczos-like weights are AMD's; what is ours is the plumbing: taps are
// `textureLoad`s clamped to the rendered rectangle (the main pass draws into the top-left corner
// of a full-size texture, `MainPassResolutionOverride`), the input is wrapped into a perceptual
// range (x / (1 + x)) so the HDR frame upscales like an LDR one, and the output is unwrapped
// again. See docs/upscaling.md.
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
    // the rendered size and the output's, in pixels
    in_size: vec2<f32>,
    out_size: vec2<f32>,
    // RCAS's attenuation (used by fsr1_rcas.wesl)
    rcas: f32,
    // 1: a plain bilinear filter instead of EASU (the baseline it is compared with)
    bilinear: u32,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<uniform> fsr: Fsr1;

fn tap(p: vec2<i32>) -> vec3<f32> {
    let hi = vec2<i32>(fsr.in_size) - vec2<i32>(1);
    let c = max(textureLoad(src, clamp(p, vec2<i32>(0), hi), 0).rgb, vec3<f32>(0.0));
    return c / (vec3<f32>(1.0) + c);
}

fn luma(c: vec3<f32>) -> f32 {
    // AMD's: twice the luma, (b * 0.5 + (r * 0.5 + g))
    return c.b * 0.5 + (c.r * 0.5 + c.g);
}

// One of the four bilinear-weighted direction/length accumulations (`FsrEasuSetF`): a, b, c, d, e
// are the lumas of a '+' shape around c (a above, e below, b left, d right).
fn easu_set(dir: ptr<function, vec2<f32>>, len: ptr<function, f32>, pp: vec2<f32>, which: i32, la: f32, lb: f32, lc: f32, ld: f32, le: f32) {
    var w = 0.0;
    if which == 0 { w = (1.0 - pp.x) * (1.0 - pp.y); }
    if which == 1 { w = pp.x * (1.0 - pp.y); }
    if which == 2 { w = (1.0 - pp.x) * pp.y; }
    if which == 3 { w = pp.x * pp.y; }
    let dc = ld - lc;
    let cb = lc - lb;
    var len_x = max(abs(dc), abs(cb));
    len_x = 1.0 / max(len_x, 1e-9);
    let dir_x = ld - lb;
    (*dir).x += dir_x * w;
    len_x = clamp(abs(dir_x) * len_x, 0.0, 1.0);
    len_x *= len_x;
    (*len) += len_x * w;
    let ec = le - lc;
    let ca = lc - la;
    var len_y = max(abs(ec), abs(ca));
    len_y = 1.0 / max(len_y, 1e-9);
    let dir_y = le - la;
    (*dir).y += dir_y * w;
    len_y = clamp(abs(dir_y) * len_y, 0.0, 1.0);
    len_y *= len_y;
    (*len) += len_y * w;
}

// One tap's weight in the accumulation (`FsrEasuTapF`): a lanczos2 approximation along the edge.
fn easu_tap(acc: ptr<function, vec3<f32>>, wsum: ptr<function, f32>, off: vec2<f32>, dir: vec2<f32>, len: vec2<f32>, lob: f32, clp: f32, c: vec3<f32>) {
    var v = vec2<f32>(off.x * dir.x + off.y * dir.y, off.x * (-dir.y) + off.y * dir.x);
    v *= len;
    var d2 = v.x * v.x + v.y * v.y;
    d2 = min(d2, clp);
    var wb = 2.0 / 5.0 * d2 - 1.0;
    var wa = lob * d2 - 1.0;
    wb *= wb;
    wa *= wa;
    wb = 25.0 / 16.0 * wb - (25.0 / 16.0 - 1.0);
    let w = wb * wa;
    (*acc) += c * w;
    (*wsum) += w;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let ip = floor(in.position.xy);
    // where this output pixel falls in the rendered image, in its pixels; f is the texel whose
    // top-left quadrant it is in, pp the position inside the 2x2 block f, g, j, k
    let ratio = fsr.in_size / fsr.out_size;
    var pp = ip * ratio + (0.5 * ratio - 0.5);
    let fp = floor(pp);
    pp -= fp;
    let f0 = vec2<i32>(fp);
    if fsr.bilinear != 0u {
        let hi = vec2<i32>(fsr.in_size) - vec2<i32>(1);
        let a = textureLoad(src, clamp(f0, vec2<i32>(0), hi), 0);
        let b = textureLoad(src, clamp(f0 + vec2<i32>(1, 0), vec2<i32>(0), hi), 0);
        let c = textureLoad(src, clamp(f0 + vec2<i32>(0, 1), vec2<i32>(0), hi), 0);
        let d = textureLoad(src, clamp(f0 + vec2<i32>(1, 1), vec2<i32>(0), hi), 0);
        return vec4<f32>(mix(mix(a, b, pp.x), mix(c, d, pp.x), pp.y).rgb, 1.0);
    }
    //   b c
    // e f g h
    // i j k l
    //   n o
    let b = tap(f0 + vec2<i32>(0, -1));
    let c = tap(f0 + vec2<i32>(1, -1));
    let e = tap(f0 + vec2<i32>(-1, 0));
    let f = tap(f0);
    let g = tap(f0 + vec2<i32>(1, 0));
    let h = tap(f0 + vec2<i32>(2, 0));
    let i = tap(f0 + vec2<i32>(-1, 1));
    let j = tap(f0 + vec2<i32>(0, 1));
    let k = tap(f0 + vec2<i32>(1, 1));
    let l = tap(f0 + vec2<i32>(2, 1));
    let n = tap(f0 + vec2<i32>(0, 2));
    let o = tap(f0 + vec2<i32>(1, 2));
    let bL = luma(b); let cL = luma(c); let eL = luma(e); let fL = luma(f);
    let gL = luma(g); let hL = luma(h); let iL = luma(i); let jL = luma(j);
    let kL = luma(k); let lL = luma(l); let nL = luma(n); let oL = luma(o);

    var dir = vec2<f32>(0.0);
    var len = 0.0;
    easu_set(&dir, &len, pp, 0, bL, eL, fL, gL, jL);
    easu_set(&dir, &len, pp, 1, cL, fL, gL, hL, kL);
    easu_set(&dir, &len, pp, 2, fL, iL, jL, kL, nL);
    easu_set(&dir, &len, pp, 3, gL, jL, kL, lL, oL);
    // normalise the direction, and clean up near zero
    let dir2 = dir * dir;
    var dir_r = dir2.x + dir2.y;
    let zro = dir_r < (1.0 / 32768.0);
    dir_r = inverseSqrt(max(dir_r, 1e-12));
    dir_r = select(dir_r, 1.0, zro);
    dir.x = select(dir.x, 1.0, zro);
    dir *= dir_r;
    // from {0 to 2} to {0 to 1}, shaped with a square
    len = len * 0.5;
    len *= len;
    // stretch the kernel: 1 along an axis, sqrt(2) on a diagonal
    let stretch = (dir.x * dir.x + dir.y * dir.y) / max(max(abs(dir.x), abs(dir.y)), 1e-9);
    // anisotropic length after rotation: x from 1 toward 'stretch' on edges, y from 1 toward 0.5
    let len2 = vec2<f32>(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
    // the window shifts from +/-sqrt(2) to slightly past 2 with the edge
    let lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    let clp = 1.0 / lob;
    // the four nearest, for the final clamp (dering)
    let min4 = min(min(min(f, g), j), k);
    let max4 = max(max(max(f, g), j), k);
    var acc = vec3<f32>(0.0);
    var wsum = 0.0;
    easu_tap(&acc, &wsum, vec2<f32>(0.0, -1.0) - pp, dir, len2, lob, clp, b);
    easu_tap(&acc, &wsum, vec2<f32>(1.0, -1.0) - pp, dir, len2, lob, clp, c);
    easu_tap(&acc, &wsum, vec2<f32>(-1.0, 1.0) - pp, dir, len2, lob, clp, i);
    easu_tap(&acc, &wsum, vec2<f32>(0.0, 1.0) - pp, dir, len2, lob, clp, j);
    easu_tap(&acc, &wsum, vec2<f32>(0.0, 0.0) - pp, dir, len2, lob, clp, f);
    easu_tap(&acc, &wsum, vec2<f32>(-1.0, 0.0) - pp, dir, len2, lob, clp, e);
    easu_tap(&acc, &wsum, vec2<f32>(1.0, 1.0) - pp, dir, len2, lob, clp, k);
    easu_tap(&acc, &wsum, vec2<f32>(2.0, 1.0) - pp, dir, len2, lob, clp, l);
    easu_tap(&acc, &wsum, vec2<f32>(2.0, 0.0) - pp, dir, len2, lob, clp, h);
    easu_tap(&acc, &wsum, vec2<f32>(1.0, 0.0) - pp, dir, len2, lob, clp, g);
    easu_tap(&acc, &wsum, vec2<f32>(1.0, 2.0) - pp, dir, len2, lob, clp, o);
    easu_tap(&acc, &wsum, vec2<f32>(0.0, 2.0) - pp, dir, len2, lob, clp, n);
    let p = min(max4, max(min4, acc / wsum));
    // back out of the perceptual range
    let q = min(p, vec3<f32>(0.9995));
    return vec4<f32>(q / (vec3<f32>(1.0) - q), 1.0);
}
