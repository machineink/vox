// The shadow (and depth) pass's vertex stage for foliage: the same sway as `foliage.wesl`, so a
// shadow moves with its tree. The prepass's view bindings put the clock at binding 1 of group 0
// (the main pass has it at 11), so it is declared here.

import bevy_pbr::{
    prepass::io::{Vertex, VertexOutput, decompress_vertex},
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
import bevy_render::globals::Globals;

@group(0) @binding(1) var<uniform> globals: Globals;

const WIND_REF_M: f32 = 0.5;
const GUST_SPEED: f32 = 1.1;
const GUST_K: f32 = 0.09;
const SWAY_SPEED: f32 = 1.7;
const FLUTTER_SPEED: f32 = 6.3;
const FLUTTER_M: f32 = 0.12;

// x, y: the wind's direction on the ground (a unit vector), z: its strength (0 still, 1 a breeze)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: vec4<f32>;

// 0 to 1 from two numbers (the Rust mirror is `foliage::wind::hash12`)
fn hash12(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

// Where the wind moves a vertex (m, world space). `root` is where the plant stands (its
// transform's origin), `p` the vertex's world position, `weight` how far it may swing (its
// colour's alpha: `foliage::wind::weight`) and `t` the clock. A gust front travels downwind
// across the stand, so neighbours lean together; each plant sways on a phase hashed from its
// root (every plant of a species shares one mesh, so the phase cannot be in the mesh); the
// vertex flutters a little on top. The CPU mirror is `foliage::wind::offset`: change both.
fn wind_offset(root: vec3<f32>, p: vec3<f32>, weight: f32, t: f32) -> vec3<f32> {
    if weight <= 0.0 {
        return vec3<f32>(0.0);
    }
    let phase = hash12(floor(root.xz * 4.0)) * 6.2831853;
    let front = 0.5 + 0.5 * sin(dot(root.xz, wind.xy) * GUST_K - t * GUST_SPEED);
    let lean = (0.30 + 0.70 * front) * wind.z;
    let bend = lean * (0.75 + 0.25 * sin(t * SWAY_SPEED + phase));
    let along = bend * weight * WIND_REF_M;
    let flutter = sin(t * FLUTTER_SPEED + phase * 3.0 + p.x * 2.1 + p.y * 3.7 + p.z * 2.9) * FLUTTER_M * wind.z * weight;
    let drop = -0.5 * bend * bend * weight * weight * WIND_REF_M * 0.25;
    return vec3<f32>(wind.x * along + flutter * 0.6, flutter * 0.3 + drop, wind.y * along - flutter * 0.6);
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let v = decompress_vertex(packed, packed.instance_index);
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    @if(VERTEX_COLORS)
    wp = vec4<f32>(wp.xyz + wind_offset(world_from_local[3].xyz, wp.xyz, v.color.a, globals.time), wp.w);
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(VERTEX_UVS_A)
    out.uv = v.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
        @if(VERTEX_NORMALS)
        out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
        @if(VERTEX_TANGENTS)
        out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, v.instance_index);
    }
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(MOTION_VECTOR_PREPASS) {
        // where this vertex was last frame, the wind's sway included: the same sway at last
        // frame's clock, from last frame's root, so the temporal upscaler's motion vectors
        // follow the leaves and not only the camera
        let previous_world_from_local = mesh_functions::get_previous_world_from_local(v.instance_index);
        var pwp = mesh_functions::mesh_position_local_to_world(previous_world_from_local, vec4<f32>(v.position, 1.0));
        @if(VERTEX_COLORS)
        pwp = vec4<f32>(pwp.xyz + wind_offset(previous_world_from_local[3].xyz, pwp.xyz, v.color.a, globals.time - globals.delta_time), pwp.w);
        out.previous_world_position = pwp;
    }
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}
