// A witness as others see it: a black cat, half there (witness.md section 4). The body is dark,
// see-through smoke: wisps drift up through it, so it is never quite solid, and its edge is the
// densest part, with a faint cold sheen, so it still shows against the night. No texture and no
// lighting: the colour is the material's (near black).
//
// |N.V| is the same on the front and the back of a surface, so the back of the hollow shape
// shows its edge too (the material is drawn without culling).

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, globals},
};

// rgb: the body's colour
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

// value noise, 0..1
fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    // 0 face-on, 1 side-on
    let edge = 1.0 - abs(dot(n, v));
    // smoke rising through the body: two octaves moving up and a little sideways
    let t = globals.time;
    let q = in.world_position.xyz * 6.0 + vec3(0.2 * t, -0.9 * t, 0.1 * t);
    let smoke = 0.65 * noise3(q) + 0.35 * noise3(q * 2.3 + vec3(0.0, -0.6 * t, 0.0));
    // a slow breath, so the cat thins and thickens
    let breath = 0.85 + 0.15 * sin(t * 1.3);
    let body = mix(0.18, 0.62, smoke) * breath;
    let a = clamp(body + 0.3 * pow(edge, 2.0), 0.0, 0.8);
    // the faint cold sheen on the edge, so a black cat shows on a dark night
    let sheen = vec3(0.006, 0.005, 0.012) * pow(edge, 6.0);
    return vec4(colour.rgb + sheen, a);
}
