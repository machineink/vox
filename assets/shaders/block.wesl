// The world's block faces: parallax occlusion mapping on the material arrays (P2).
//
// Each face's textures come from the arrays by its material slot's array layer (the table's row
// for the slot says which: a variant shares its base's layer), at world UVs:
// one texture per metre, so a texture covers 4 x 4 blocks and a face that spans several blocks
// (the mesher merges neighbours with the same slot and light) continues across them. The UVs are
// not wrapped, and the arrays sample with repeat addressing, so there are no tile borders and no
// seams. Derivatives are taken from the unwrapped UVs, so the detail level is right everywhere.
//
// Each face's texture is moved along the view direction by its height (the data array's red),
// marched in steps and refined between the last two, so mortar, cracks and the gaps between
// planks look sunken and hide behind the raised parts at a slant. Everything else (normal map,
// roughness, glow, lights, shadows, fog, reflections) is Bevy's standard lighting, fed with the
// values read here.
//
// Where the world has ground relief (docs/design/ground-relief.md), the tops of natural blocks
// dip a few centimetres: the dips come from the world's seed and the place alone (a copy of
// vox_core::relief, version 2), tilt the surface's normal by their slope and darken the
// hollows. They fade out where a wall or block is near (the corner shading says so) and in the
// distance, where they would only shimmer.
//
// A block whose Wet state is set (vox-core::state::Kind::Wet) is wet on its top at its own level
// (1 to 3, from the mesh's mood bits): darker, shinier, but not under snow or on char.
//
// When it rains the tops of blocks get wet (darker, shinier), and water stands in the dips:
// below a waterline set by how full the weather says the ground is, less what the block
// drinks, the surface is a flat mirror with rain rings on it, or ice when it's freezing.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing, calculate_tbn_mikktspace, apply_normal_mapping},
    pbr_types,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals, lights},
};
@if(!BINDLESS)
import bevy_pbr::render::pbr_bindings;

// x: depth as a fraction of a block face, y: steps (z is the tile size, not read here); w: 1 when
// the blocks carry light (the cell light in uv_b.y, see `fragment`), 0 for the look without it
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;
// the material arrays (`materials::build_fallback_arrays`): one layer per base material. The
// colour is sRGB (alpha for glass); the normal's RG (z is rebuilt here); the data's R height, G
// roughness, B glow mask. One sampler serves all three (repeat addressing). The table
// (`materials::table_texels`) is read in `fragment` with `textureLoad`.
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var colour_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var array_smp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var normal_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var data_array: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var table: texture_2d<f32>;

// ground relief: x the deepest dip in blocks (0: none in this world), y the block size (m); z the
// editor's layer slice, the height (m) above which faces are cut, infinite when it is off; w the
// daylight, 0 (night) to 1 (day), from the sky (`outdoors::relief_to_blocks`). All four in this
// vector rather than a binding of its own: WebGPU allows 12 uniform buffers a stage, all in use
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> relief: vec4<f32>;
// ground relief: the seed, the world's origin on the map (x, z blocks, two's complement), the
// version
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> relief_at: vec4<u32>;
// water on the ground where you are (the weather's): x how full the dips are, y how wet the
// ground is (0-1), z 1 when it's frozen, w the rain falling (mm/h)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> water: vec4<f32>;
// x: snow cover on the ground where you are, 0 (bare) to 1 (covered): the weather's; y: the cloud
// shadows (0 off; the whole part the cover in 250ths, the fraction the storm); z, w: how far the
// wind has carried the clouds (km). Packed: no uniform buffer is left for a binding of its own
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var<uniform> snow: vec4<f32>;

// Cloud shadows (docs/design/clouds.md): the sky's coverage map (`sky.wesl`'s `cloud_density`,
// `storm_cells`), read where the light from the sun through this point crosses the deck. The
// same noise as the sky's, so the shadows fall under the clouds drawn there. Only the sun's light
// is dimmed (faces turned from it keep theirs), and only the blocks get them.
fn cl_hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn cl_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = cl_hash(i);
    let b = cl_hash(i + vec2(1.0, 0.0));
    let c = cl_hash(i + vec2(0.0, 1.0));
    let d = cl_hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn cl_fbm(p0: vec2<f32>, n: i32) -> f32 {
    var p = p0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0; i < n; i++) {
        s += a * cl_noise(p);
        p = p * 2.03 + vec2(1.7, 9.2);
        a *= 0.5;
    }
    return s;
}

// The sun: the brightest directional light (the studio's fill and rim are dark outdoors).
fn sun_dir() -> vec4<f32> {
    var best = vec4(0.0);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let l = lights.directional_lights[i];
        let k = dot(l.color.rgb, vec3(0.2126, 0.7152, 0.0722));
        if k > best.w {
            best = vec4(l.direction_to_light, k);
        }
    }
    return best;
}

// How much cloud lies between `world` (m) and the light coming from `l`, 0-1.
fn cloud_shadow(world: vec3<f32>, l: vec3<f32>) -> f32 {
    let packed = snow.y;
    if packed <= 0.0 || l.y <= 0.03 {
        return 0.0;
    }
    let cover = floor(packed) / 250.0;
    let storm = fract(packed);
    // a little over the deck's base, which the sky puts 1.4 km over the eye
    let deck = view.world_position.y + 1700.0;
    let at = world + l * ((deck - world.y) / l.y);
    let q = at.xz * 0.001 + snow.zw;
    var cell = 0.0;
    if storm > 0.0 {
        let c0 = 0.62 - 0.28 * storm;
        cell = smoothstep(c0, c0 + 0.12, cl_fbm(q * 0.08 + vec2(17.0, 3.0), 3)) * min(storm * 2.0, 1.0);
    }
    let need = 0.8 - max(cover, cell * 0.92) * 0.5;
    let d = smoothstep(need, need + 0.16, cl_fbm(q * 0.5, 5));
    return clamp(d * (0.8 + 0.2 * cell) + cell * 0.2, 0.0, 1.0);
}

// Rain landing in a puddle at p (blocks): rings spreading from where drops fall, as a slope.
// Two staggered layers of half-block cells, each with a drop now and then (more cells and
// sooner in heavier rain).
fn rain_rings(p: vec2<f32>, t: f32, rate: f32) -> vec2<f32> {
    var g = vec2(0.0);
    let busy = clamp(rate / 3.0, 0.15, 1.0);
    let period = mix(2.5, 0.8, clamp(rate / 6.0, 0.0, 1.0));
    for (var l = 0u; l < 2u; l++) {
        let q = p * 2.0 + vec2(f32(l) * 0.37, f32(l) * 0.71);
        let cell = floor(q);
        let h = mix32((bitcast<u32>(i32(cell.x)) * 0x9e3779b1u) ^ mix32(bitcast<u32>(i32(cell.y)) ^ (l * 0x632be5abu)));
        let r1 = f32(h & 0xffffu) / 65535.0;
        let r2 = f32(h >> 16u) / 65535.0;
        if r2 > busy {
            continue;
        }
        let phase = fract(t / period + r1);
        let d = q - (cell + vec2(0.25 + 0.5 * r1, 0.25 + 0.5 * r2));
        let dist = length(d);
        let x = (dist - phase * 0.45) / 0.05;
        let wave = sin(x * 3.14159) * exp(-x * x) * (1.0 - phase);
        g += d / max(dist, 1e-4) * wave * 0.25;
    }
    return g;
}

// ---- ground relief: vox_core::relief, version 2. The hashes must stay bit for bit the same
// as there (u32 arithmetic wraps in both); the blend is smooth floating point, within about
// 1/255 of the integer one there.

fn mix32(h0: u32) -> u32 {
    var h = h0;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

fn relief_lattice(seed: u32, o: u32, x: i32, z: i32) -> f32 {
    return f32(mix32(seed ^ mix32((bitcast<u32>(x) * 0x9e3779b1u) ^ mix32(bitcast<u32>(z) ^ (o * 0x632be5abu)))) >> 16u);
}

// Value noise at p (blocks, in this world) on a lattice `cell` blocks apart, 0-65535. The
// world's origin is a whole number of swales (vox_core::relief::Relief::from_settings makes it
// so), so it moves the lattice exactly.
fn relief_noise(seed: u32, o: u32, p: vec2<f32>, cell: i32) -> f32 {
    let q = p / f32(cell);
    let i = floor(q);
    let f = q - i;
    let u = f * f * (3.0 - 2.0 * f);
    let x0 = i32(i.x) + bitcast<i32>(relief_at.y) / cell;
    let z0 = i32(i.y) + bitcast<i32>(relief_at.z) / cell;
    let a = relief_lattice(seed, o, x0, z0);
    let b = relief_lattice(seed, o, x0 + 1, z0);
    let c = relief_lattice(seed, o, x0, z0 + 1);
    let d = relief_lattice(seed, o, x0 + 1, z0 + 1);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// How deep the ground dips at p (blocks), 0 (flat) to 1 (the deepest): rounded bowls where the
// noise is above 0.45 of its range.
fn relief_depth(p: vec2<f32>) -> f32 {
    let seed = relief_at.x;
    // the lattices are vox_core::relief::SWALE and ROUGH blocks apart (2 m and half a metre)
    let v = (relief_noise(seed, 0u, p, 8) * 3.0 + relief_noise(seed, 1u, p, 2)) / (4.0 * 65535.0);
    let t = clamp((v - 0.45) / 0.55, 0.0, 1.0);
    return t * t;
}

fn depth_at(uv: vec2<f32>, layer: i32, ddx: vec2<f32>, ddy: vec2<f32>) -> f32 {
    return 1.0 - textureSampleGrad(data_array, array_smp, uv, layer, ddx, ddy).r;
}

// The place on the texture the eye sees through this point (uv, unwrapped). Repeat addressing
// makes any uv valid, so the march has no rectangle to stay in.
fn parallax(in: VertexOutput, uv: vec2<f32>, layer: i32, ddx: vec2<f32>, ddy: vec2<f32>, bump: f32) -> vec2<f32> {
    @if(VERTEX_TANGENTS) {
    let n = normalize(in.world_normal);
    let t = normalize(in.world_tangent.xyz);
    let b = cross(n, t) * in.world_tangent.w;
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    let vt = vec3(dot(v, t), dot(v, b), dot(v, n));
    if vt.z <= 0.02 {
        return uv;
    }
    // how far the texture slides for the full depth (shallow angles are capped so the
    // texture doesn't smear across the face). params.x is a fraction of a block face, and a
    // block face is a quarter of a texture (1 m, 4 blocks), so the shift is scaled by 0.25.
    let shift = -vt.xy / max(vt.z, 0.3) * params.x * bump * 0.25;
    // fewer steps looking straight on, more at a slant
    let steps = mix(params.y, params.y * 0.4, vt.z);
    let step = 1.0 / steps;
    var depth = 0.0;
    var at = uv;
    var d = depth_at(at, layer, ddx, ddy);
    var prev_at = uv;
    var prev_gap = d;
    for (var i = 0; i < 32; i++) {
        if f32(i) >= steps || depth >= d {
            break;
        }
        prev_at = at;
        prev_gap = d - depth;
        depth += step;
        at = uv + shift * depth;
        d = depth_at(at, layer, ddx, ddy);
    }
    // between the last step above the surface and the first below it
    let gap = d - depth;
    let w = clamp(gap / (gap - prev_gap + 1e-5), 0.0, 1.0);
    return mix(at, prev_at, w);
    } @else {
    return uv;
    }
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), u.x), mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

// The white a snow cover of `amount` puts on a face whose cell has noise `n` (0-1). The noise
// moves where the edge falls, so the snow thins out in patches rather than in one line.
fn snow_edge(amount: f32, n: f32) -> f32 {
    return smoothstep(0.0, 0.25, amount * 1.2 - n * 0.4);
}

// How much of a photo normal map's slope is kept (see the normal in the fragment): judged on the
// GPU against the yard's grass, gravel and cobblestones (block-catalogue.md P4.6).
const NORMAL_STRENGTH: f32 = 0.5;

// how much a charged face glows, in the glow's own units (the emissive; a lamp's is about 1 to 3).
// It is added on top of the block's glow, and the char darkening dims it (block.wesl, below).
const CHARGED_GLOW: f32 = 3.0;
// how much a charged face without a glow mask warms its own colour (see the fragment)
const CHARGED_WARM: f32 = 0.6;

// Block light (the emitters' light, which the sky's daylight does not fade): how bright a face lit at
// the full 15 is, as a share of its own colour, and the warm hue it carries (the same warm as a
// charged face's). One first guess, to be tuned on the screenshots (docs/design/light.md 2.7).
const LIGHT_BLOCK_GAIN: f32 = 0.6;
const LIGHT_BLOCK_TINT: vec3<f32> = vec3<f32>(1.0, 0.8, 0.55);

@fragment
fn fragment(vertex_output: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in = vertex_output;
    // how much ground one pixel covers (taken here, while every pixel is still in step)
    let foot = max(length(dpdx(vertex_output.world_position.xyz)), length(dpdy(vertex_output.world_position.xyz)));
    // how fast the UV changes on screen, for every sample below (taken here, before any branch,
    // while every pixel of the quad is still in step: WebGPU insists)
    var ddx = vec2<f32>(0.0);
    var ddy = vec2<f32>(0.0);
    // the material slot: the table row this face names (a variant has its own row)
    var slot = 0i;
    // the array layer that row reads (a variant shares its base's layer, so its photo)
    var layer = 0i;
    // the table's three texels for this slot (`materials::table_texels`): (0, slot) is [tint r, g, b,
    // bump], (1, slot) is [relief, soak, metal, glow], (2, slot) is [layer, 0, 0, 0]. Set below, once
    // the slot is known.
    var t0 = vec4<f32>(0.0);
    var t1 = vec4<f32>(0.0);
    @if(VERTEX_UVS_B) {
    ddx = dpdx(vertex_output.uv);
    ddy = dpdy(vertex_output.uv);
    slot = i32(round(vertex_output.uv_b.x));
    // clamped to the table's rows. textureLoad takes no derivatives, so its place here is free.
    let row = clamp(slot, 0, i32(textureDimensions(table).y) - 1);
    t0 = textureLoad(table, vec2<i32>(0, row), 0);
    t1 = textureLoad(table, vec2<i32>(1, row), 0);
    // the layer is a float in texel 2 (exact for any layer below 256); the arrays are sampled at it
    layer = i32(textureLoad(table, vec2<i32>(2, row), 0).r + 0.5);
    // the bump scales the parallax depth. The old atlas's height was bump / 1.5 (blocks.rs), so the
    // table's bump is divided by 1.5 the same way.
    in.uv = parallax(vertex_output, vertex_output.uv, layer, ddx, ddy, clamp(t0.a / 1.5, 0.0, 1.0));
    }
    // cut by the editor's layer slice (after the parallax, whose derivatives need every pixel of
    // the quad; before any lighting or texture sampling that the cut pixels would waste)
    // a millimetre of slack, so the working layer's own top face (exactly at the slice) stays
    if vertex_output.world_position.y > relief.z + 0.001 {
        discard;
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    // Not gated on !BINDLESS: natively Bevy may bind the standard material bindlessly, and then
    // `pbr_bindings::material` does not exist. The arrays are ours, and the material's own numbers
    // (base colour, roughness, metal, emissive) are already in `pbr_input.material`, filled by
    // `pbr_input_from_standard_material` in either mode, so they are scaled in place.
    @if(VERTEX_UVS_B) {
    // the arrays, at the shifted UV with the smooth rates (the parallax used the same rates)
    let flags = pbr_input.material.flags;
    let uv = in.uv;
    // the colour: the shading is in red only (green is the char and wet levels, blue the sky and
    // charged flags, alpha the snow flag)
    let colour = textureSampleGrad(colour_array, array_smp, uv, layer, ddx, ddy);
    // (set, not scaled: with VERTEX_COLORS on, Bevy has put the vertex colour, our packed flags,
    // into base_color; the world material's own base colour is white, so nothing is lost)
    // the table's tint multiplies it (alpha stays the colour's: glass)
    pbr_input.material.base_color = vec4(in.color.rrr, 1.0) * colour * vec4(t0.rgb, 1.0);
    // roughness from the data's green; the metal is the table's (texel (1, slot), blue)
    let data = textureSampleGrad(data_array, array_smp, uv, layer, ddx, ddy);
    pbr_input.material.perceptual_roughness = pbr_input.material.perceptual_roughness * data.g;
    pbr_input.material.metallic = t1.b;
    // the glow: the table's glow (texel (1, slot), alpha) in the colour, where the data's blue (the
    // glow mask) is. Not the material's emissive: blocks.rs sets that to the palette's largest glow
    // for every block, and each material has its own glow here.
    let own_glow = pbr_input.material.emissive;
    pbr_input.material.emissive = vec4(colour.rgb * data.b * t1.a, own_glow.a);
    // a charged face (blue's second flag, see block_vertex.wesl) lights up. A material with a glow
    // mask (a lamp) lights where its mask is, at CHARGED_GLOW; anything else (wire, stone, a
    // gate) only warms its own colour by CHARGED_WARM, so its texture still reads. Judged on the
    // GPU with tools/dev/state_shots.sh's charged scene: a flat warm light over every face washed
    // the texture out to cream.
    let blue_bits = u32(floor(in.color.b * 3.0 + 0.5));
    if (blue_bits & 2u) == 2u {
        let has_mask = data.b > 0.05;
        let lit = select(colour.rgb * vec3(1.0, 0.8, 0.55), colour.rgb, has_mask);
        let strength = select(CHARGED_WARM, CHARGED_GLOW * data.b, has_mask);
        let em_now = pbr_input.material.emissive;
        pbr_input.material.emissive = vec4(em_now.rgb + lit * strength, em_now.a);
    }
    // the normal: x and y from the array, z rebuilt (the normal points out of the surface). Our
    // packs are GL (green up the image), but the tangent frame's +y (the bitangent) runs down the
    // image, along +v (`FACES` in blocks.rs), so green is negated here. Without that every normal
    // map would look inverted top to bottom. It is handed to apply_normal_mapping as a
    // three-channel texel (0 to 1 each), as the atlas's was.
    let nxy = textureSampleGrad(normal_array, array_smp, uv, layer, ddx, ddy).rg;
    // The photo normal maps are much steeper than the old height-derived ones, and full strength
    // made fine detail (grass blades, gravel) sparkle in the sun: the slope is scaled by the
    // material's bump (bump / 1.5, as its parallax depth is) and by NORMAL_STRENGTH.
    let xy = vec2(nxy.x * 2.0 - 1.0, -(nxy.y * 2.0 - 1.0)) * clamp(t0.a / 1.5, 0.0, 1.0) * NORMAL_STRENGTH;
    let z = sqrt(max(0.0, 1.0 - dot(xy, xy)));
    let nt = vec3(xy * 0.5 + 0.5, z * 0.5 + 0.5);
    let tbn = calculate_tbn_mikktspace(pbr_input.world_normal, in.world_tangent);
    let double_sided = (flags & pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u;
    pbr_input.N = apply_normal_mapping(flags, tbn, double_sided, is_front, nt);
    }
    @if(VERTEX_UVS_B) {
    let top = vertex_output.world_normal.y > 0.5;
    // wet tops darken (porous ground, which drinks the rain, the most) and shine
    if top && water.y > 0.0 {
        let soak = t1.g;
        let bc = pbr_input.material.base_color;
        pbr_input.material.base_color = vec4(bc.rgb * (1.0 - water.y * (0.12 + 0.25 * soak)), bc.a);
        pbr_input.material.perceptual_roughness *= 1.0 - water.y * (0.65 - 0.3 * soak);
    }
    // ground relief, on the tops of blocks that have it (the table's relief, texel (1, slot), red)
    let dip = relief.x * t1.r;
    if dip > 0.0 && top {
        let size = max(relief.y, 1e-3);
        // gone where a pixel covers more than about a quarter of a block (it would shimmer),
        // and where the corner shading says a wall or block is close (ground meets it flat);
        // puddles, being broad and flat, show further off
        let fade = 1.0 - smoothstep(0.08, 0.3, foot / size);
        let far = 1.0 - smoothstep(0.3, 1.2, foot / size);
        let pin = smoothstep(0.82, 1.0, vertex_output.color.r);
        let k = dip * fade * pin;
        // how much of the dips hold water on this ground: what the rain left, less what the
        // ground drinks (the table's soak, texel (1, slot), green)
        let standing = water.x * (1.0 - t1.g);
        let wet_dips = standing > 0.001 && pin * far > 0.0;
        if k > 1e-4 || wet_dips {
            let p = in.world_position.xz / size;
            let d0 = relief_depth(p);
            if k > 1e-4 {
                let e = 1.0 / 16.0;
                let g = vec2(relief_depth(p + vec2(e, 0.0)) - d0, relief_depth(p + vec2(0.0, e)) - d0) / e;
                // the ground is k * depth below the top, so it leans away from where depth grows
                pbr_input.N = normalize(pbr_input.N + vec3(g.x, 0.0, g.y) * k);
                // and dust settles in the hollows: up to 18% darker at the deepest (k / relief.x
                // is this block's share of the world's deepest dip, faded and pinned)
                let dark = 0.18 * d0 * k / relief.x;
                pbr_input.material.base_color = vec4(pbr_input.material.base_color.rgb * (1.0 - dark), pbr_input.material.base_color.a);
            }
            if wet_dips {
                // a puddle wherever the ground is deeper than the waterline: the deepest parts
                // of the hollows first, spreading out as it fills. Most of a hollow is shallow
                // (depth is a squared bowl), so the line starts at a third of the deepest dip:
                // brimming dips cover every hollow, half-full ones the middles of the deeper
                let puddle = smoothstep(0.0, 0.04, d0 - (1.0 - standing) * 0.35) * pin * far;
                if puddle > 0.0 {
                    var n = vec3(0.0, 1.0, 0.0);
                    let frozen = water.z > 0.5;
                    // rings are fine detail: they go where the relief's tilt does, before they
                    // would sparkle on the mirror
                    if !frozen && water.w > 0.05 && fade > 0.0 {
                        let r = rain_rings(p, globals.time, water.w) * fade;
                        n = normalize(vec3(r.x, 1.0, r.y));
                    }
                    pbr_input.N = normalize(mix(pbr_input.N, n, puddle));
                    let bc = pbr_input.material.base_color;
                    if frozen {
                        // ice: pale and smooth, no rings
                        pbr_input.material.base_color = vec4(mix(bc.rgb, vec3(0.78, 0.84, 0.88), puddle * 0.45), bc.a);
                        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.12, puddle);
                    } else {
                        // water: the ground seen darkly through it, and a mirror on top
                        pbr_input.material.base_color = vec4(mix(bc.rgb, bc.rgb * 0.3, puddle), bc.a);
                        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.02, puddle);
                        pbr_input.material.metallic = mix(pbr_input.material.metallic, 0.0, puddle);
                    }
                }
            }
        }
    }
    }
    @if(VERTEX_UVS_B) {
    // a burnt block is soot (its char level, 0 to 1) and gives no glow. Green holds the char
    // level (0-3) and the wet level (0-3) as char + 4 * wet, out of 15 (see block_vertex.wesl)
    let char_wet = u32(floor(in.color.g * 15.0 + 0.5));
    let char_level = f32(char_wet & 3u) / 3.0;
    let wet_level = f32(char_wet >> 2u) / 3.0;
    let soot = vec3(0.05, 0.045, 0.04);
    let burnt = pbr_input.material.base_color;
    pbr_input.material.base_color = vec4(mix(burnt.rgb * mix(1.0, 0.18, char_level), soot, char_level * 0.2), burnt.a);
    let em = pbr_input.material.emissive;
    pbr_input.material.emissive = vec4(em.rgb * (1.0 - char_level), em.a);
    // snow: white on the tops that are open to the sky (blue), and on the leaves that carry
    // it (alpha): most on the tops, a little down the sides
    let up = vertex_output.world_normal.y;
    let cell = hash3(floor(in.world_position.xyz * 4.0));
    var cover = 0.0;
    // (not on the undersides: a leaf's snow sits on top and a little down the sides)
    if in.color.a > 0.5 && up > -0.3 {
        cover = snow_edge(select(0.25, 0.85, up > 0.3), cell);
    }
    // the sky flag: blue's first bit (see block_vertex.wesl)
    let sky_open = (u32(floor(in.color.b * 3.0 + 0.5)) & 1u) == 1u;
    if snow.x > 0.0 && up > 0.7 && sky_open {
        cover = max(cover, snow_edge(snow.x, cell));
    }
    if cover > 0.0 {
        let white = pbr_input.material.base_color;
        pbr_input.material.base_color = vec4(mix(white.rgb, vec3(0.93, 0.95, 0.98), cover), white.a);
    }
    // a wet top (the wet level, 0 to 1 at 3): darker and richer, as wet ground is. The colour is
    // up to 65% darker, then pushed away from its grey (up to a quarter more saturated). Roughness
    // moves only a little (toward 0.55) and reflectance stays put: a glossier top lifts the patch
    // through the sky's reflection, which is what made it look barely darker than the dry grass.
    // Only the tops, and not under snow or on char: those have their own look
    if up > 0.5 && wet_level > 0.0 {
        let wet = wet_level * (1.0 - cover) * (1.0 - char_level);
        let bc = pbr_input.material.base_color;
        let dark = bc.rgb * (1.0 - 0.65 * wet);
        let lum = dot(dark, vec3(0.2126, 0.7152, 0.0722));
        let rich = max(mix(vec3(lum), dark, 1.0 + 0.25 * wet), vec3(0.0));
        pbr_input.material.base_color = vec4(rich, bc.a);
        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.55, wet);
    }
    }
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    // molten glow (deep orange-red, unlike a lamp's warm white) breathes and flows slowly
    let e = pbr_input.material.emissive;
    if e.r > 0.01 && e.r > 3.5 * e.g {
        let q = in.world_position.xyz * 1.3 + vec3(0.0, -globals.time * 0.35, globals.time * 0.12);
        let k = 0.55 + 0.75 * noise3(q) + 0.15 * sin(globals.time * 1.7 + in.world_position.x);
        pbr_input.material.emissive = vec4(e.rgb * k, e.a);
    }
    var out: FragmentOutput;
    // under a cloud's shadow the sun's share of the light is cut (the sky's stays)
    var shade = 1.0;
    if snow.y > 0.0 {
        let sun = sun_dir();
        if sun.w > 0.0 {
            let facing = smoothstep(0.0, 0.25, dot(pbr_input.N, sun.xyz));
            shade = 1.0 - 0.6 * facing * cloud_shadow(in.world_position.xyz, sun.xyz);
        }
    }
    // The light: max(sky * daylight, block), applied to the lit surface. The sky's share is what the
    // sun and the sky's ambient give this face (already in the sky's colours), scaled by the cell's sky
    // nibble over 15 and the daylight; the block share is the face's own colour, warm, by the cell's
    // block nibble over 15. The larger of the two is the light. A face under open sky in daylight (sky
    // 15, daylight 1, no block light) comes out as it did before. A glow (emissive) is added after the
    // max, so a lamp's glow does not fade at dusk with the sky. Without the cell light (the avatar, and
    // any world not yet given light) the look is exactly the old one.
    @if(VERTEX_UVS_B) {
    if params.w > 0.5 {
        let glow = pbr_input.material.emissive;
        pbr_input.material.emissive = vec4(0.0, 0.0, 0.0, glow.a);
        let sun_lit = apply_pbr_lighting(pbr_input) * vec4(vec3(shade), 1.0);
        pbr_input.material.emissive = glow;
        let light = u32(round(vertex_output.uv_b.y));
        let sky_k = f32(light >> 4u) / 15.0 * relief.w;
        let block_k = f32(light & 15u) / 15.0;
        let block_lit = pbr_input.material.base_color.rgb * LIGHT_BLOCK_TINT * block_k * LIGHT_BLOCK_GAIN;
        out.color = vec4(max(sun_lit.rgb * sky_k, block_lit) + glow.rgb, sun_lit.a);
    } else {
        out.color = apply_pbr_lighting(pbr_input) * vec4(vec3(shade), 1.0);
    }
    } @else {
    out.color = apply_pbr_lighting(pbr_input) * vec4(vec3(shade), 1.0);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
