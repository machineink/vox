# The far-march pass: data, uniform and shader contract (vox-cti.19)

Builds on [tree64.md](tree64.md) (the buffer and `cast_view`) and the spike in
`crates/vox-world/src/far_march.rs`. Decided with the opus oracle review (knowledge
`decisions/far-field-octree-and-raymarch`).

## Main world

- `FarTreeData` (resource, `crates/vox-world/src/far_tree.rs`): `words: Arc<Vec<u32>>` (the
  `Tree64::to_words()` buffer), `colours: Arc<Vec<[f32; 4]>>`, `generation: u64`, `roots: usize`.
  Rebuilt by a system when `WorldClient::far.version()` changed or the camera's root changed,
  and at most once a second; skipped (and cleared) when the march is off.
  The tree is built with `Tree64::build(camera_cell_in_half_metre_cells, reach_cells, y_roots,
  |key| far.get(key), cap_bytes)`, reach = `Detail::march_m / 0.5`, cap = `Detail::tree_mb` MB.
- **Colours** (`colours[2 * id + face]`, `id` a SERVER block id, face 0 = top, 1 = side; alpha =
  glow strength): the average of the block's tile in linear colour, from the same tile files the
  atlas is built from (`blocks.rs::tile_average`). Server ids map to the client's local ids with
  `WorldClient::local`. Ids past the table read as grey in the shader.
- `FarMarch` (the camera marker) gains no data; the per-frame inputs are a camera component
  `FarMarchParams` (`ShaderType`, `Component`, extracted with `UniformComponentPlugin`), filled
  in `PostUpdate` after transform propagation by `fill_params`.

## `FarMarchParams` (one uniform: 20 vec4s, 320 bytes, all 16-byte members)

```
cam:        vec4<i32>   xyz = cam_root (root key of the camera), w = max_steps
cam_in_root:vec4<f32>   xyz = camera inside that root (metres, 0..512), w = t_min
march:      vec4<f32>   x = max_t, y = footprint (metres per metre), z = near, w = exposure
chunk:      vec4<i32>   xyz = cam_chunk (absolute 8 m chunk of the view centre), w = exclude (0/1)
limits:     vec4<i32>   x = radius2 (r*r, r = view radius in chunks), yzw unused
fwd:        vec4<f32>   xyz = camera forward in world space (unit)
sun:        vec4<f32>   xyz = towards the key light (unit)
sun_colour: vec4<f32>   rgb = light colour * illuminance (lux), a unused
ambient:    vec4<f32>   rgb = the average of ambient_sky and ambient_ground (kept for readers that
                        want one flat value; the shader reads the two halves)
fog_colour: vec4<f32>   Bevy DistanceFog.color (linear rgba)
fog_dir:    vec4<f32>   DistanceFog.directional_light_color rgba; (the exponent is fog_params.w)
fog_params: vec4<f32>   x = falloff mode (0 off, 1 linear, 2 exponential, 3 exponential squared,
                        4 atmospheric), y = a, z = b, w = directional_light_exponent
                        (linear: start, end; exp/exp2: density in y; atmospheric: extinction rgb in
                        fog_ext, inscattering in fog_ins)
fog_ext:    vec4<f32>   atmospheric extinction rgb
fog_ins:    vec4<f32>   atmospheric inscattering rgb
fog_light2_dir:    vec4<f32>  xyz = towards the second light (unit), the first fill light; w unused
fog_light2_colour: vec4<f32>  rgb = that light's colour * illuminance (as sun_colour)
fog_light3_dir:    vec4<f32>  xyz = towards the third light (unit), the rim light; w unused
fog_light3_colour: vec4<f32>  rgb = that light's colour * illuminance
ambient_sky:       vec4<f32>  rgb = sky half of the hemisphere ambient: scene ambient * far_ambient * 1.15
ambient_ground:    vec4<f32>  rgb = ground half: scene ambient * far_ambient * 0.6
```

The ambient sky and ground multipliers (1.15 and 0.6) are a plain heuristic, not measured against
the mesh rings. The near meshes take a hemisphere environment light; the march had one flat
ambient, which left its far terrain about 8% darker. The Rust side fills both halves
(`far_hemisphere`); the scene's `GlobalAmbientLight` colour times brightness is the base.

The three directional lights are `sun` (the key light) and the other two, in query order, in
`fog_light2_*` and `fog_light3_*` (the fill and rim lights in the usual scene). All three slots point towards the light, as `sun` does, so
`dot(N, towards)` is the Lambert term for each. Each slot is chosen by `fog_light_slots`; an
unused slot is (up, black) and adds nothing.
`march.z` (near) is `clip_from_view[3][2]` of the camera's infinite reverse-Z projection (read from
the view uniform in the shader instead of trusting this value when they differ: the shader uses
the view uniform; this field is for tests).

Fog (`fog_params.x`) mirrors `bevy_pbr`'s `apply_fog` (bevy_pbr-0.20.1/src/render/fog.wesl):
modes linear, exponential, exponential squared, atmospheric, plus the directional term: the sum of
`pow(max(dot(ray, towards), 0), exponent) * colour` over the three lights (key, fill, rim).

The pass shades a hit, with `N` the face's normal, `L1..L3` the three lights' towards-vectors and
`C1..C3` their colours times illuminance:

`lit = (C1 * max(N.L1, 0) / PI + C2 * max(N.L2, 0) / PI + C3 * max(N.L3, 0) / PI
+ mix(ambient_ground, ambient_sky, N.y * 0.5 + 0.5)) * exposure`

and `col = albedo * lit + albedo * glow`, then the fog by the hit's distance.

`march.x` (max_t) is the detail's `march_m` held to the rings the march can read:
`min(march_m, view_m * 2^min(lod_rings, granted_rings))`, where `granted_rings` is the world's
grant when it sent one (`march_reach_m`). The march never reaches past what the far field holds.
`N` is the hit face's normal from `Hit.axis` and `Hit.sign`.

## Render world

- `FarTreeData` is extracted (`ExtractResource`, cheap: `Arc`), uploaded to a `RawBufferVec<u32>`
  and a `RawBufferVec<[f32; 4]>` (`BufferUsages::STORAGE`) only when `generation` changes
  (`PrepareResources`). The tree is built off the main thread on native (`far_tree.rs`).
- Bind group 0: binding 0 the `ViewUniform` and binding 1 `FarMarchParams` (both dynamic offset,
  bound with their per-element size, not the whole buffer), binding 2 the tree words (storage,
  read-only), binding 3 the colours (storage, read-only), binding 4 the opaque pass's depth as
  `texture_depth_multisampled_2d`. The pass draws only when the tree has been uploaded. The bind
  group is cached by buffer ids but rebuilt every frame in practice, because Bevy makes a new
  depth view each frame (cheap).
- **Depth.** The world camera's depth texture has `TEXTURE_BINDING` (`bins/vox-client/src/lib.rs`).
  The pass attaches depth **read-only** (no ops; pipeline `depth_write_enabled: false`, compare
  `Always`) and colour `Load`. The shader reads the mesh depth of each MSAA sample itself, limits the
  march to the farthest sample's mesh distance (`mesh_distance = near / (depth * cos)`), discards at
  once when every sample is nearer than `t_min`, and writes `@builtin(sample_mask)`: a bit for each
  sample the far hit is nearer than. No `frag_depth` is written, so far terrain has no depth: the
  transparent pass after it (water, glass, flame) tests against meshes only, which is right
  because far terrain is beyond every mesh by construction. Measured on the Radeon 890M: the
  march pass fell from about 5.8 to 4.9 ms on the sea view.
- The camera must be **HDR and multisampled** (`should_march`, `toggle_far_march`); anything else
  keeps the mesh rings.
- The march's reach is `march_reach_m(march_m, view radius, lod_rings, granted rings)`.

## The shader (`assets/shaders/far_march.wgsl`, plain WGSL, no imports)

A line-by-line port of `Tree64::cast_view` (f32, root-local, stack of 6, loop cap 512, exclusion
with virtual frames), reading the buffer as `array<u32>` per the word layout in tree64.md. A hit
sets the sample-mask bits of the samples where it is nearer than the mesh; misses `discard`.
Shading is the key light plus the fill and rim lights' diffuse and a sky/ground hemisphere
ambient (`AMBIENT_SKY` 1.15, `AMBIENT_GROUND` 0.6, a heuristic scaled by `Detail.far_ambient`).
