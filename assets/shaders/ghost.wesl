// A witness as others see it: an empty, see-through outline in the shape of its model. Only the
// rim shows. The alpha follows how side-on the surface is to the eye, so the middle of the body
// is nearly clear and the edge is faint. No texture and no lighting: the colour is the material's.
//
// |N.V| is the same on the front and the back of a surface, so the back of the hollow shape
// shows its rim too (the material is drawn without culling).

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

// rgb: the rim's colour
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    // 0 face-on, 1 side-on; cubed so only the edge is strong, and capped so it stays faint
    let edge = 1.0 - abs(dot(n, v));
    let a = min(pow(edge, 3.0), 0.2);
    return vec4(colour.rgb, a);
}
