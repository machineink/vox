// The world's block faces, packed: 20 bytes a vertex instead of 64. The position comes as
// usual; the face's material slot (its row in the material table, which names its array layer) as one u32; and one number
// holds which of the six faces this is (bits 0-2, in the mesher's FACES order), the wet level
// (bits 3-4), the corner's shading (bits 8-15) and where the vertex is across the face, in
// blocks (bits 16-21 along u, 22-27 along v: a merged face spans several), or in sixteenths of a
// block when bit 5 is set (a shaped block's face, whose edges are not on whole blocks); bit 6 is
// the charged flag (a lit face). The normal and tangent are the face's, rebuilt here; the shading
// and the mood (bits 28-31) become the vertex colour, with the wet level folded into the char's
// green and the charged flag folded into the sky flag's blue (see below). `uv` is the place on the texture: the
// position projected on the face's u and v, in metres, so one texture covers 1 m (4 x 4 blocks)
// and a merged face continues across its blocks. `uv_b.x` carries the slot as a float (the layer
// in the material arrays, block.wesl rounds it back). The cell's light byte (vox-lo1.20's
// ATTRIBUTE_BLOCK_LIGHT: sky in the high nibble, block in the low) comes in at location 3 and is
// passed on whole in `uv_b.y`; block.wesl unpacks the two nibbles (docs/design/light.md 2.7).

import bevy_pbr::render::{
    mesh_functions,
    forward_io::VertexOutput,
    view_transformations::position_world_to_clip,
};

struct BlockVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) slot: u32,
    @location(2) face: u32,
    @location(3) light: u32,
};

// +X, -X, +Z, -Z, +Y, -Y: the outward normal
fn face_normal(f: u32) -> vec3<f32> {
    switch f {
        case 0u: { return vec3(1.0, 0.0, 0.0); }
        case 1u: { return vec3(-1.0, 0.0, 0.0); }
        case 2u: { return vec3(0.0, 0.0, 1.0); }
        case 3u: { return vec3(0.0, 0.0, -1.0); }
        case 4u: { return vec3(0.0, 1.0, 0.0); }
        default: { return vec3(0.0, -1.0, 0.0); }
    }
}

// the direction of +u on the texture, and the handedness (w): as the mesher sets them
fn face_tangent(f: u32) -> vec4<f32> {
    switch f {
        case 0u: { return vec4(0.0, 0.0, -1.0, -1.0); }
        case 1u: { return vec4(0.0, 0.0, 1.0, -1.0); }
        case 2u: { return vec4(1.0, 0.0, 0.0, -1.0); }
        case 3u: { return vec4(-1.0, 0.0, 0.0, -1.0); }
        case 4u: { return vec4(1.0, 0.0, 0.0, -1.0); }
        default: { return vec4(1.0, 0.0, 0.0, -1.0); }
    }
}

// one block, in metres (vox_core::BLOCK_M; the mesher scales every position by it)
const BLOCK_M: f32 = 0.25;

@vertex
fn vertex(v: BlockVertex) -> VertexOutput {
    var out: VertexOutput;
    let f = v.face & 7u;
    let shade = f32((v.face >> 8u) & 255u) / 255.0;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(face_normal(f), v.instance_index);
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, face_tangent(f), v.instance_index);
    // Positions are world metres (the chunk's transform is the identity). Built from them directly,
    // the UV would be a large f32 (25 km is a texel at 512 px), and its interpolation across a
    // face would swim. So the UV is rebuilt from the face's own corner: the vertex less its place
    // across the face (bits 16-27, in blocks; the mesher's corner for each vertex of a face, so
    // all four give the same origin). The origin's whole metres are dropped (the texture repeats
    // every metre, so the phase is kept), and the small place is added back.
    let tu = face_tangent(f).xyz;
    let tv = cross(face_normal(f), tu) * face_tangent(f).w;
    // a shaped face's place is in sixteenths (bit 5); its origin is still a whole block's corner,
    // so every vertex of the face gives the same origin
    let unit = select(BLOCK_M, BLOCK_M / 16.0, ((v.face >> 5u) & 1u) == 1u);
    let place = vec2<f32>(f32((v.face >> 16u) & 63u), f32((v.face >> 22u) & 63u)) * unit;
    let origin = v.position - place.x * tu - place.y * tv;
    let origin_uv = vec2<f32>(dot(origin, tu), dot(origin, tv));
    out.uv = origin_uv - floor(origin_uv) + place;
    // the light byte, 0-255: uv_b.y is the one float of VertexOutput that nothing else uses
    // (uv_b.x is the slot). Bits 8-31 of the attribute are zero, so `& 255u` only keeps the byte.
    out.uv_b = vec2<f32>(f32(v.slot), f32(v.light & 255u));
    // the mood: the char level 0-3 and the wet level 0-3 in green, as (char + 4 * wet) / 15 (the
    // fragment stage reads it back by rounding), the sky-exposed top in blue, snow in alpha
    let mood = (v.face >> 28u) & 15u;
    let wet = (v.face >> 3u) & 3u;
    let char_wet = (mood & 3u) + 4u * wet;
    // blue holds two flags as (sky + 2 * charged) / 3: bit 0 the sky-exposed top, bit 1 charged.
    // Thirds, not 0 or 1, so a second flag fits; block.wesl rounds them back. Alpha stays the snow flag.
    let charged = (v.face >> 6u) & 1u;
    let sky_charge = f32(((mood >> 2u) & 1u) + 2u * charged) / 3.0;
    out.color = vec4<f32>(shade, f32(char_wet) / 15.0, sky_charge, f32((mood >> 3u) & 1u));
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}
