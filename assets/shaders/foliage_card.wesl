// A leaf card (`foliage::cards`): the foliage vertex stage (`foliage.wesl`) and a fragment stage
// that cuts a ragged leaf shape out of the card, with gaps, so a crown of crossed cards reads as
// leaves with the sky showing through. It is a cutout, not a blend: the material's alpha mode is
// alpha-to-coverage, which smooths the leaf's edge where the camera has MSAA and falls back to a
// plain cutoff where it has none (the Deck's), so a card writes depth and nothing is sorted.
//
// The card's `uv` runs 0 to 1 across it; `uv_b.x` is its seed (a different leaf each) and
// `uv_b.y` is 1 for a solid quad (the trunk), which is never cut.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

fn hash12(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// How much of the card is leaf at `uv`, 0 to 1: a ragged disc, its edge wobbling with the angle,
// with a few cells of it held out. The soft edge is one pixel wide.
fn leaf_alpha(uv: vec2<f32>, seed: f32) -> f32 {
    let p = uv * 2.0 - vec2<f32>(1.0);
    let r = length(p);
    let ang = atan2(p.y, p.x);
    let edge = 0.74 + 0.14 * sin(ang * 5.0 + seed * 40.0) + 0.08 * sin(ang * 11.0 + seed * 91.0);
    let cell = floor((uv + vec2<f32>(seed)) * 6.0);
    let gap = select(0.0, 1.0, hash12(cell + vec2<f32>(seed * 31.0)) > 0.82 && r > 0.3);
    let soft = max(fwidth(r) * 1.5, 0.02);
    return clamp((edge - r) / soft + 0.5, 0.0, 1.0) * (1.0 - gap);
}

@fragment
fn fragment(vertex_output: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vertex_output;
    // the crossfade between this size and the one nearer (Bevy's visibility ranges)
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var keep = 1.0;
    @if(VERTEX_UVS_B)
    keep = mix(leaf_alpha(in.uv, in.uv_b.x), 1.0, step(0.5, in.uv_b.y));
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    // the vertex colour's alpha is the wind's weight, not a see-through: the leaf is the alpha
    pbr_input.material.base_color.a = keep;
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
