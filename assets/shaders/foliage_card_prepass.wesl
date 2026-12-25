// A leaf card's depth and motion-vector pass: the same ragged leaf cut as the main pass
// (`foliage_card.wesl`), so the depth and the motion the temporal upscaler reads are the leaf's
// and not the card's whole square. The vertex stage is `foliage_prepass.wesl`.

import bevy_pbr::{
    prepass::{bindings as prepass_bindings, io::{VertexOutput, FragmentOutput}},
    render::mesh_view_bindings::view,
};

fn hash12(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Same as `foliage_card.wesl` (a hard edge: no soft rim in a depth pass)
fn leaf_keep(uv: vec2<f32>, seed: f32) -> bool {
    let p = uv * 2.0 - vec2<f32>(1.0);
    let r = length(p);
    let ang = atan2(p.y, p.x);
    let edge = 0.74 + 0.14 * sin(ang * 5.0 + seed * 40.0) + 0.08 * sin(ang * 11.0 + seed * 91.0);
    let cell = floor((uv + vec2<f32>(seed)) * 6.0);
    let gap = hash12(cell + vec2<f32>(seed * 31.0)) > 0.82 && r > 0.3;
    return r < edge && !gap;
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;
    @if(VERTEX_UVS_B) {
        // `uv_b.y` is 1 for a solid quad (the trunk), which is never cut
        if in.uv_b.y < 0.5 && !leaf_keep(in.uv, in.uv_b.x) {
            discard;
        }
    }
@if(MOTION_VECTOR_PREPASS) {
    let clip_position_t = view.unjittered_clip_from_world * in.world_position;
    let clip_position = clip_position_t.xy / clip_position_t.w;
    let previous_clip_position_t = prepass_bindings::previous_view_uniforms.unjittered_clip_from_world * in.previous_world_position;
    let previous_clip_position = previous_clip_position_t.xy / previous_clip_position_t.w;
    out.motion_vector = (clip_position - previous_clip_position) * vec2(0.5, -0.5);
}
@if(NORMAL_PREPASS)
    out.normal = vec4(in.world_normal * 0.5 + vec3(0.5), 1.0);
    return out;
}
