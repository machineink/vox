//! The far-march pass: draws the far field by walking its 64-tree in the fragment shader
//! (`assets/shaders/far_march.wgsl`; the contract is `docs/design/far-march-pass.md`).
//!
//! The pass runs after the opaque meshes and before the transparent ones. It reads the depth
//! they wrote (and writes none), so each sample of a pixel takes the plane only where no mesh is
//! nearer; a pixel that every mesh covers is dropped before the march walks. Only multisampled
//! cameras that carry [`FarMarch`] get it, and [`FarMarchPlugin`] adds that marker only when
//! [`should_march`] says so. The main world fills [`FarMarchParams`] each frame, and
//! the tree ([`FarTreeData`], `far_tree.rs`) is uploaded here when its generation changes. While
//! the march draws the far field, the mesh rings are switched off ([`FarDraw`]).

use bevy::{
    app::{App, Plugin, PostUpdate, Update},
    asset::{AssetServer, Handle},
    camera::{Camera, Exposure, Hdr, MainPassResolutionOverride, Projection, Viewport},
    color::{ColorToComponents, LinearRgba},
    core_pipeline::{
        core_3d::{CORE_3D_DEPTH_FORMAT, main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::{
        component::Component,
        entity::Entity,
        query::{Has, Or, With},
        resource::Resource,
        schedule::IntoScheduleConfigs,
        system::{Commands, Query, Res, ResMut},
    },
    light::{DirectionalLight, GlobalAmbientLight},
    math::{IVec4, Vec3, Vec4},
    pbr::{DistanceFog, FogFalloff},
    render::{
        GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        camera::ExtractedCamera,
        diagnostic::RecordDiagnostics,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::ExtractResourcePlugin,
        render_resource::{
            binding_types::{
                storage_buffer_read_only_sized, texture_depth_2d_multisampled, uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        uniform::{ComponentUniforms, DynamicUniformIndex, UniformComponentPlugin},
        view::{
            ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget, ViewUniform,
            ViewUniformOffset, ViewUniforms,
        },
    },
    shader::Shader,
    transform::{TransformSystems, components::GlobalTransform},
    utils::default,
};

use crate::{FillLight, KeyLight, RimLight, WorldCamera};
use crate::client::{FarDraw, WorldClient};
use crate::detail::Detail;
use crate::far_tree::{FarTreeData, FarTreePlugin};

/// A root is 512 m: the far tree's grid cell (`far_tree.rs`, `docs/design/tree64.md`).
const ROOT_M: f64 = 512.0;
/// The tree buffer's header, in words (`far_march.wgsl`, `HEADER_WORDS`). A tree with fewer
/// words than this holds no grid, so it draws nothing.
const TREE_HEADER_WORDS: usize = 12;

/// Marks a camera that gets the far-march plane. The main world adds it (with
/// [`FarMarchParams`]) to the world camera when [`should_march`] holds; the render world sees it
/// through `ExtractComponentPlugin`.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct FarMarch;

/// The per-frame inputs of the pass, one uniform (`FarMarchParams` in `far_march.wgsl`; the
/// order and meanings are in `docs/design/far-march-pass.md`). [`fill_far_params`] writes it in
/// `PostUpdate`; a camera without the march holds the default (all zero).
#[derive(Component, Clone, Copy, Debug, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct FarMarchParams {
    /// xyz: the camera's root key; w: most steps per ray
    pub cam: IVec4,
    /// xyz: the camera inside its root, metres (0..512); w: t_min (0: the exclusion hands over)
    pub cam_in_root: Vec4,
    /// x: max_t (metres); y: footprint (metres per metre); z: near; w: exposure
    pub march: Vec4,
    /// xyz: the view centre's chunk key (8 m chunks); w: 1 when the near chunks are excluded
    pub chunk: IVec4,
    /// x: radius squared, in chunks
    pub limits: IVec4,
    /// xyz: camera forward (unit, world)
    pub fwd: Vec4,
    /// xyz: towards the key light (unit); w unused
    pub sun: Vec4,
    /// rgb: the key light's colour times its illuminance
    pub sun_colour: Vec4,
    /// rgb: ambient light, colour times brightness: the average of `ambient_sky` and
    /// `ambient_ground` (the shader reads the two halves)
    pub ambient: Vec4,
    /// `DistanceFog.color` (linear rgba)
    pub fog_colour: Vec4,
    /// `DistanceFog.directional_light_color` (linear rgba); the exponent is `fog_params.w`
    pub fog_dir: Vec4,
    /// x: fog mode (0 off, 1 linear, 2 exponential, 3 exponential squared, 4 atmospheric);
    /// y, z: the falloff's numbers; w: the directional light exponent
    pub fog_params: Vec4,
    /// atmospheric extinction (rgb)
    pub fog_ext: Vec4,
    /// atmospheric inscattering (rgb)
    pub fog_ins: Vec4,
    /// xyz: towards the second fog light (unit), the first fill light; w unused
    pub fog_light2_dir: Vec4,
    /// rgb: the second fog light's colour times its illuminance (as `sun_colour`)
    pub fog_light2_colour: Vec4,
    /// xyz: towards the third fog light (unit), the rim light; w unused
    pub fog_light3_dir: Vec4,
    /// rgb: the third fog light's colour times its illuminance
    pub fog_light3_colour: Vec4,
    /// rgb: the sky half of the hemisphere ambient (normals pointing up), see [`far_hemisphere`]
    pub ambient_sky: Vec4,
    /// rgb: the ground half of the hemisphere ambient (normals pointing down)
    pub ambient_ground: Vec4,
}

/// Whether a camera draws the far march: the detail asks for the march and the far field, and the
/// camera renders HDR. The LDR path keeps the mesh rings.
pub fn should_march(detail: Detail, has_hdr: bool) -> bool {
    detail.march && detail.far && has_hdr
}

/// A camera position (metres) split into its root (a 512 m cube) and its place in that root. The
/// root is the floor of the position over 512; the place is in [0, 512), or 512.0 when rounding
/// to f32 lands on the edge. The split is done in f64, so a position 12 km out keeps its
/// millimetres in the f32 part.
pub fn split_camera(pos_m: [f64; 3]) -> ([i32; 3], [f32; 3]) {
    let split = pos_m.map(|p| {
        let r = (p / ROOT_M).floor();
        (r as i32, (p - r * ROOT_M) as f32)
    });
    (split.map(|s| s.0), split.map(|s| s.1))
}

/// Metres per metre of distance that `px` pixels subtend, the march's refinement limit: a node
/// smaller than this is not split further. `fov_y` is the vertical field of view in radians,
/// `height_px` the viewport's height. Zero when the inputs make no sense (the shader then does
/// not refine).
pub fn footprint(fov_y: f32, height_px: f32, px: f32) -> f32 {
    let fov_ok = fov_y.is_finite() && fov_y > 0.0 && fov_y < std::f32::consts::PI;
    if !(fov_ok && height_px > 0.0 && px > 0.0) {
        return 0.0;
    }
    px * 2.0 * (fov_y * 0.5).tan() / height_px
}

/// The distance (metres along the ray) of a mesh whose reverse-Z depth is `depth`, the twin of
/// `mesh_distance` in `far_march.wgsl`. The view depth of a point is `near / depth` (infinite
/// reverse-Z), and a ray at `cos_to_fwd` to the camera's forward reaches view depth z at t = z /
/// cos. A cleared sample (depth 0) holds no mesh: `f32::MAX`, as the shader's `F32_MAX`.
pub fn mesh_distance(depth: f32, near: f32, cos_to_fwd: f32) -> f32 {
    if !(depth > 0.0 && cos_to_fwd > 0.0 && near > 0.0) {
        return f32::MAX;
    }
    (near / (depth * cos_to_fwd)).min(f32::MAX)
}

/// The fog as the shader reads it: `(fog_params, fog_ext, fog_ins)`, mapped as bevy_pbr's
/// `prepare_fog` maps it. `fog_params` is (mode, a, b, directional exponent): linear is (start,
/// end), exponential and exponential squared the density, atmospheric the extinction and
/// inscattering in `fog_ext` and `fog_ins`.
pub fn fog_params_from(fog: &DistanceFog) -> (Vec4, Vec4, Vec4) {
    let exponent = fog.directional_light_exponent;
    match fog.falloff {
        FogFalloff::Linear { start, end } => {
            (Vec4::new(1.0, start, end, exponent), Vec4::ZERO, Vec4::ZERO)
        }
        FogFalloff::Exponential { density } => {
            (Vec4::new(2.0, density, 0.0, exponent), Vec4::ZERO, Vec4::ZERO)
        }
        FogFalloff::ExponentialSquared { density } => {
            (Vec4::new(3.0, density, 0.0, exponent), Vec4::ZERO, Vec4::ZERO)
        }
        FogFalloff::Atmospheric { extinction, inscattering } => (
            Vec4::new(4.0, 0.0, 0.0, exponent),
            extinction.extend(0.0),
            inscattering.extend(0.0),
        ),
    }
}

/// The colour's rgb in linear space, scaled by `scale`.
fn linear_rgb(colour: impl Into<LinearRgba>, scale: f32) -> Vec3 {
    let c: LinearRgba = colour.into();
    Vec3::new(c.red, c.green, c.blue) * scale
}

/// The march's ambient light: the scene's ambient rgb times the detail's `far_ambient`. The
/// multiplier goes here, on the CPU, so the shader stays as it is.
fn far_ambient_rgb(ambient: Vec4, far_ambient: f32) -> Vec4 {
    ambient * far_ambient
}

/// The sky and ground multipliers on the scene's ambient. A plain heuristic, not measured against
/// the mesh rings: the near meshes take a hemisphere environment light, and the march had one flat
/// ambient, so the sky half is lifted and the ground half is not.
const AMBIENT_SKY: f32 = 1.15;
const AMBIENT_GROUND: f32 = 0.6;

/// The march's hemisphere ambient as `(sky, ground)`: the scene's ambient rgb times the detail's
/// `far_ambient`, times each side's multiplier. The shader blends the two by the hit normal's
/// height.
fn far_hemisphere(ambient: Vec4, far_ambient: f32) -> (Vec4, Vec4) {
    let base = far_ambient_rgb(ambient, far_ambient);
    (base * AMBIENT_SKY, base * AMBIENT_GROUND)
}

/// How many lights the fog's directional term sums: the key light and two more.
pub const FOG_LIGHTS: usize = 3;

/// Picks the lights the fog's directional term sums, from `(towards the light, colour times
/// illuminance, is_key)` in query order. The first key light takes slot 0 (the sun); the other
/// lights fill slots 1 and 2 in order, and any past that are left out. An unused slot is
/// (up, black), which adds nothing to the fog.
pub fn fog_light_slots(lights: &[(Vec3, Vec3, bool)]) -> [(Vec3, Vec3); FOG_LIGHTS] {
    let mut slots = [(Vec3::Y, Vec3::ZERO); FOG_LIGHTS];
    let key = lights.iter().position(|l| l.2);
    let mut next = 1;
    for (i, &(dir, colour, _)) in lights.iter().enumerate() {
        if Some(i) == key {
            slots[0] = (dir, colour);
        } else if next < FOG_LIGHTS {
            slots[next] = (dir, colour);
            next += 1;
        }
    }
    slots
}

/// What [`fill_far_params`] reads from a camera, and the params it writes.
type FarFillCamera = (
    &'static GlobalTransform,
    &'static Camera,
    &'static Projection,
    Option<&'static Exposure>,
    Option<&'static DistanceFog>,
    Option<&'static crate::upscale::Upscale>,
    &'static mut FarMarchParams,
);

/// How far the march may reach (metres along the ray): the detail's `march_m`, held to the rings
/// the march can read. The rings are the device's (`lod_rings`) or fewer when the world granted
/// fewer, the same rings `WorldClient::view_now` asks for; so the march never reaches past what
/// the far field holds.
pub fn march_reach_m(march_m: f32, view_m: f32, lod_rings: u8, granted: Option<u8>) -> f32 {
    let rings = lod_rings.min(granted.unwrap_or(lod_rings));
    march_m.min(view_m * (1u32 << rings.min(8)) as f32)
}

/// What [`fill_far_params`] reads from each light the fog sums: the light, its transform, and
/// whether it is the key light.
type FogLight = (&'static DirectionalLight, &'static GlobalTransform, Has<KeyLight>);
/// The lights that take part: the key, fill and rim lights.
type FogLightFilter = Or<(With<KeyLight>, With<FillLight>, With<RimLight>)>;

/// Writes the march's inputs into each camera's [`FarMarchParams`], in `PostUpdate` after the
/// transforms, so the camera's place is this frame's. The params stay zero unless the march is on
/// (the detail's `march` and `far`).
fn fill_far_params(
    detail: Option<Res<Detail>>,
    w: Res<WorldClient>,
    ambient: Option<Res<GlobalAmbientLight>>,
    lights: Query<FogLight, FogLightFilter>,
    mut cams: Query<FarFillCamera, With<FarMarch>>,
) {
    let d = Detail::of(detail.as_deref());
    let on = d.march && d.far;
    // The key light (the sun) and the fill and rim lights, for the fog's directional term.
    // Towards a light is the opposite of its travel direction. No key light means no sun.
    let fog_lights: Vec<(Vec3, Vec3, bool)> = lights
        .iter()
        .map(|(light, tf, key)| {
            let towards = -tf.forward().as_vec3();
            (towards, linear_rgb(light.color, light.illuminance), key)
        })
        .collect();
    let slots = fog_light_slots(&fog_lights);
    let (sun, sun_colour) = (slots[0].0.extend(0.0), slots[0].1.extend(0.0));
    let scene_ambient = ambient.map_or(Vec4::ZERO, |a| linear_rgb(a.color, a.brightness).extend(0.0));
    let (ambient_sky, ambient_ground) = far_hemisphere(scene_ambient, d.far_ambient);
    // The view's chunk and radius, as the rings use them (`WorldClient::view_now`).
    let view = w.view_now();
    let [cx, cy, cz] = view.centre.0;
    let r = u32::from(view.radius);
    let radius2 = (r * r).min(i32::MAX as u32) as i32;
    let steps = d.march_steps.min(i32::MAX as u32) as i32;

    for (tf, cam, projection, exposure, fog, upscale, mut params) in &mut cams {
        if !on {
            *params = FarMarchParams::default();
            continue;
        }
        let pos = tf.translation().as_dvec3();
        let (root, inside) = split_camera(pos.to_array());
        let (fov, near) = match projection {
            Projection::Perspective(p) => (p.fov, p.near),
            _ => (0.0, 0.0),
        };
        let height = cam
            .physical_viewport_size()
            .or_else(|| cam.physical_target_size())
            .map_or(0.0, |s| s.y as f32)
            // the march's detail follows the pixels it is drawn at, not the window's
            * upscale.map_or(1.0, |u| u.scale);
        // The exposure as bevy's view uniform takes it (`ExtractedCamera::exposure`).
        let exposure = exposure.map_or_else(|| Exposure::default().exposure(), Exposure::exposure);
        let (fog_params, fog_ext, fog_ins) =
            fog.map_or((Vec4::ZERO, Vec4::ZERO, Vec4::ZERO), fog_params_from);

        *params = FarMarchParams {
            cam: IVec4::new(root[0], root[1], root[2], steps),
            cam_in_root: Vec4::new(inside[0], inside[1], inside[2], 0.0),
            march: Vec4::new(
                march_reach_m(d.march_m, f32::from(view.radius) * vox_core::CHUNK as f32 * vox_core::BLOCK_M, d.lod_rings, w.granted_rings()),
                footprint(fov, height, d.footprint_px),
                near,
                exposure,
            ),
            chunk: IVec4::new(cx, cy, cz, 1),
            limits: IVec4::new(radius2, 0, 0, 0),
            fwd: tf.forward().as_vec3().extend(0.0),
            sun,
            sun_colour,
            ambient: (ambient_sky + ambient_ground) * 0.5,
            fog_colour: fog.map_or(Vec4::ZERO, |f| LinearRgba::from(f.color).to_vec4()),
            fog_dir: fog.map_or(Vec4::ZERO, |f| {
                LinearRgba::from(f.directional_light_color).to_vec4()
            }),
            fog_params,
            fog_ext,
            fog_ins,
            fog_light2_dir: slots[1].0.extend(0.0),
            fog_light2_colour: slots[1].1.extend(0.0),
            fog_light3_dir: slots[2].0.extend(0.0),
            fog_light3_colour: slots[2].1.extend(0.0),
            ambient_sky,
            ambient_ground,
        };
    }
}

/// What [`toggle_far_march`] reads from the world camera: its entity, whether it has the march, HDR, and
/// its multisampling.
type ToggleCamera = (Entity, Has<FarMarch>, Has<Hdr>, Option<&'static Msaa>);

/// Adds the march's camera marker and params while [`should_march`] holds for the world camera
/// (and it is multisampled: the pass reads the multisampled depth), and takes them away when it
/// stops holding.
fn toggle_far_march(
    mut commands: Commands,
    detail: Option<Res<Detail>>,
    cams: Query<ToggleCamera, With<WorldCamera>>,
) {
    let d = Detail::of(detail.as_deref());
    for (cam, has, hdr, msaa) in &cams {
        // The pass reads the multisampled depth (binding 4), so it runs only on a multisampled
        // camera. Bevy's default is 4 samples; a camera without the component gets that default.
        let multisampled = msaa.is_none_or(|m| m.samples() > 1);
        let want = should_march(d, hdr) && multisampled;
        if want && !has {
            commands.entity(cam).insert((FarMarch, FarMarchParams::default()));
        } else if !want && has {
            commands.entity(cam).remove::<(FarMarch, FarMarchParams)>();
        }
    }
}

/// Switches the mesh rings off while the march draws the far field: the march is on, a camera
/// carries [`FarMarch`], and the tree has roots. Otherwise the rings are drawn.
fn far_draw_switch(
    detail: Option<Res<Detail>>,
    data: Res<FarTreeData>,
    marched: Query<(), (With<WorldCamera>, With<FarMarch>)>,
    mut draw: ResMut<FarDraw>,
) {
    let d = Detail::of(detail.as_deref());
    let off = d.march
        && d.far
        && !marched.is_empty()
        && data.roots > 0
        && data.words.len() > TREE_HEADER_WORDS;
    if draw.rings_off != off {
        draw.rings_off = off;
    }
}

/// Adds the pass, its inputs and the tree. Without a [`FarMarch`] camera it draws nothing.
pub struct FarMarchPlugin;

impl Plugin for FarMarchPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<FarMarch>::default(),
            ExtractComponentPlugin::<FarMarchParams>::default(),
            UniformComponentPlugin::<FarMarchParams>::default(),
            ExtractResourcePlugin::<FarTreeData>::default(),
            FarTreePlugin,
        ))
        .init_resource::<FarDraw>()
        .add_systems(
            Update,
            (
                toggle_far_march,
                far_draw_switch.after(crate::client::receive),
            ),
        )
        .add_systems(
            PostUpdate,
            fill_far_params.after(TransformSystems::Propagate),
        );

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app
            .init_gpu_resource::<SpecializedRenderPipelines<FarMarchPipeline>>()
            .init_gpu_resource::<FarTreeGpu>()
            .add_systems(RenderStartup, init_far_march_pipeline)
            .add_systems(
                Render,
                (
                    prepare_far_march_pipelines.in_set(RenderSystems::Prepare),
                    upload_far_tree.in_set(RenderSystems::PrepareResources),
                    prepare_far_march_bind_groups.in_set(RenderSystems::PrepareBindGroups),
                ),
            )
            // Between the opaque and transparent passes: after the opaque pass has cleared and
            // filled depth, before transparent objects blend over the result.
            .add_systems(
                Core3d,
                far_march_pass
                    .in_set(Core3dSystems::MainPass)
                    .after(main_opaque_pass_3d)
                    .before(main_transparent_pass_3d),
            );
    }
}

/// The far tree on the GPU: the words and the colours, as storage buffers. Uploaded by
/// [`upload_far_tree`] when the main world's generation changes.
#[derive(Resource)]
struct FarTreeGpu {
    words: RawBufferVec<u32>,
    colours: RawBufferVec<[f32; 4]>,
    /// the generation last uploaded (None: nothing yet)
    generation: Option<u64>,
}

impl Default for FarTreeGpu {
    fn default() -> Self {
        let mut words = RawBufferVec::new(BufferUsages::STORAGE);
        words.set_label(Some("far_march_tree_words"));
        let mut colours = RawBufferVec::new(BufferUsages::STORAGE);
        colours.set_label(Some("far_march_tree_colours"));
        Self { words, colours, generation: None }
    }
}

/// Uploads the tree when its generation differs from the one on the GPU. An empty tree still
/// uploads one zero element: a zero-size storage binding is invalid, and the shader discards on
/// the bad magic.
fn upload_far_tree(
    data: Option<Res<FarTreeData>>,
    mut gpu: ResMut<FarTreeGpu>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    let Some(data) = data else {
        return;
    };
    if gpu.generation == Some(data.generation) {
        return;
    }
    let gpu = &mut *gpu;
    let words = gpu.words.values_mut();
    words.clear();
    if data.words.is_empty() {
        words.push(0);
    } else {
        words.extend_from_slice(&data.words);
    }
    gpu.words.write_buffer(&render_device, &render_queue);
    // (drop the copy: the GPU holds the tree, and the Vec would keep its capacity)
    *gpu.words.values_mut() = Vec::new();

    let colours = gpu.colours.values_mut();
    colours.clear();
    if data.colours.is_empty() {
        colours.push([0.0; 4]);
    } else {
        colours.extend_from_slice(&data.colours);
    }
    gpu.colours.write_buffer(&render_device, &render_queue);
    *gpu.colours.values_mut() = Vec::new();

    gpu.generation = Some(data.generation);
}

#[derive(Resource)]
struct FarMarchPipeline {
    bind_group_layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

fn init_far_march_pipeline(mut commands: Commands, asset_server: Res<AssetServer>) {
    let shader = asset_server.load("shaders/far_march.wgsl");
    commands.insert_resource(FarMarchPipeline {
        // Group 0, bindings 0 to 4 in this order (the shader's declarations match). Binding 4 is
        // the opaque pass's depth, read only: the pass is multisampled (see `toggle_far_march`).
        bind_group_layout: BindGroupLayoutDescriptor::new(
            "far_march_bind_group_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<ViewUniform>(true),
                    uniform_buffer::<FarMarchParams>(true),
                    storage_buffer_read_only_sized(false, None),
                    storage_buffer_read_only_sized(false, None),
                    texture_depth_2d_multisampled(),
                ),
            ),
        ),
        shader,
    });
}

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
struct FarMarchPipelineKey {
    target_format: TextureFormat,
    samples: u32,
    depth_format: TextureFormat,
}

impl SpecializedRenderPipeline for FarMarchPipeline {
    type Key = FarMarchPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("far_march_pipeline".into()),
            layout: vec![self.bind_group_layout.clone()],
            vertex: VertexState {
                shader: self.shader.clone(),
                entry_point: Some("far_march_vertex".into()),
                ..default()
            },
            depth_stencil: Some(DepthStencilState {
                format: key.depth_format,
                // Read-only depth: the shader reads the mesh depth itself (binding 4) and
                // decides per sample with the sample mask. The hardware test is off (`Always`),
                // because the fullscreen triangle's own z (0) would fail reverse-Z `Greater`.
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::Always),
                stencil: StencilState {
                    front: StencilFaceState::IGNORE,
                    back: StencilFaceState::IGNORE,
                    read_mask: 0,
                    write_mask: 0,
                },
                bias: DepthBiasState {
                    constant: 0,
                    slope_scale: 0.0,
                    clamp: 0.0,
                },
            }),
            multisample: MultisampleState {
                count: key.samples,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some("far_march_fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: key.target_format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

#[derive(Component)]
struct FarMarchPipelineId(CachedRenderPipelineId);

fn prepare_far_march_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<FarMarchPipeline>>,
    pipeline: Res<FarMarchPipeline>,
    views: Query<(Entity, &ExtractedView, &Msaa), With<FarMarch>>,
) {
    for (entity, view, msaa) in &views {
        let pipeline_id = pipelines.specialize(
            &pipeline_cache,
            &pipeline,
            FarMarchPipelineKey {
                target_format: view.target_format,
                samples: msaa.samples(),
                depth_format: CORE_3D_DEPTH_FORMAT,
            },
        );
        commands
            .entity(entity)
            .insert(FarMarchPipelineId(pipeline_id));
    }
}

/// The buffers a [`FarMarchBindGroup`] was built from. A bind group names its buffers, not their
/// contents: the tree is rewritten in place when it changes, so only a buffer that is re-created
/// (grown, or new) gives a new id and needs a new group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FarMarchBindIds {
    view: BufferId,
    params: BufferId,
    words: BufferId,
    colours: BufferId,
    /// the view's depth texture (per view: a resize makes a new one)
    depth: TextureViewId,
}

/// The view's bind group, and the buffers it was built from.
#[derive(Component)]
struct FarMarchBindGroup {
    group: BindGroup,
    ids: FarMarchBindIds,
}

/// Whether a view's bind group must be built again: there is none yet, or it was built from other
/// buffers than the current ones.
fn bind_group_needs_rebuild<T: PartialEq>(cached: Option<&T>, current: &T) -> bool {
    cached != Some(current)
}

/// Builds the bind group for each view with [`FarMarch`], and only when its buffers changed. A
/// binding that is not there yet (the tree not uploaded, say) leaves the view without one, so the
/// pass skips it.
// Eight inputs, one per binding and resource the group needs: a parameter struct would only
// move them about.
#[allow(clippy::too_many_arguments)]
fn prepare_far_march_bind_groups(
    mut commands: Commands,
    pipeline: Res<FarMarchPipeline>,
    view_uniforms: Res<ViewUniforms>,
    params: Res<ComponentUniforms<FarMarchParams>>,
    tree: Res<FarTreeGpu>,
    render_device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    views: Query<(Entity, &ViewDepthStencilTexture, Option<&FarMarchBindGroup>), With<FarMarch>>,
) {
    let buffers = (
        view_uniforms.uniforms.buffer(),
        params.uniforms().buffer(),
        tree.words.buffer(),
        tree.colours.buffer(),
    );
    let (Some(view_binding), Some(params_binding)) = (view_uniforms.uniforms.binding(), params.binding()) else {
        for (entity, _, cached) in &views {
            if cached.is_some() {
                commands.entity(entity).remove::<FarMarchBindGroup>();
            }
        }
        return;
    };
    let (Some(view), Some(params_buf), Some(words), Some(colours)) = buffers else {
        for (entity, _, cached) in &views {
            if cached.is_some() {
                commands.entity(entity).remove::<FarMarchBindGroup>();
            }
        }
        return;
    };
    for (entity, depth, cached) in &views {
        // The depth view is per view (a resize makes a new texture), so it is part of the key.
        let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else {
            continue;
        };
        let ids = FarMarchBindIds {
            view: view.id(),
            params: params_buf.id(),
            words: words.id(),
            colours: colours.id(),
            depth: depth_view.id(),
        };
        if !bind_group_needs_rebuild(cached.map(|c| &c.ids), &ids) {
            continue;
        }
        let bind_group = render_device.create_bind_group(
            "far_march_bind_group",
            &pipeline_cache.get_bind_group_layout(&pipeline.bind_group_layout),
            // The two uniforms are bound with their per-element size (`binding()`), not the whole
            // buffer: they are read at a dynamic offset, which would overrun a whole-buffer binding.
            &BindGroupEntries::sequential((
                view_binding.clone(),
                params_binding.clone(),
                words.as_entire_binding(),
                colours.as_entire_binding(),
                depth_view,
            )),
        );
        commands
            .entity(entity)
            .insert(FarMarchBindGroup { group: bind_group, ids });
    }
}

/// What the pass reads from a view: its targets, its uniform offset, and what was prepared
/// for it (only views with [`FarMarch`] have the last two).
type FarMarchViewData = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static ViewUniformOffset,
    &'static DynamicUniformIndex<FarMarchParams>,
    &'static FarMarchPipelineId,
    &'static FarMarchBindGroup,
    Option<&'static MainPassResolutionOverride>,
    &'static ExtractedCamera,
);

/// Draws the plane over a view that has the pipeline and bind group prepared. The depth
/// attachment is loaded, not cleared: the opaque pass before this one has written the meshes.
fn far_march_pass(
    view: ViewQuery<FarMarchViewData>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (
        target,
        depth,
        view_uniform_offset,
        params_index,
        pipeline_id,
        bind_group,
        resolution_override,
        camera,
    ) = view.into_inner();

    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id.0) else {
        return;
    };

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();

    let color_attachments = [Some(target.get_color_attachment())];
    // Read-only depth: no load or store ops. `get_attachment` would give ops, and a writable
    // depth attachment cannot also be sampled (binding 4) in the same pass. CORE_3D_DEPTH_FORMAT
    // has no stencil, so the depth-only view is also the attachment.
    let Some(depth_view) = depth.attachment.depth_stencil_views().depth_only_view() else {
        return;
    };
    let depth_stencil_attachment = Some(RenderPassDepthStencilAttachment {
        view: depth_view,
        depth_ops: None,
        stencil_ops: None,
    });

    let mut render_pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("far_march_pass"),
        color_attachments: &color_attachments,
        depth_stencil_attachment,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let pass_span = diagnostics.pass_span(&mut render_pass, "far_march_pass");

    if let Some(viewport) =
        Viewport::from_viewport_and_override(camera.viewport.as_ref(), resolution_override)
    {
        render_pass.set_camera_viewport(&viewport);
    }

    render_pass.set_render_pipeline(pipeline);
    // Binding 0 (the view) and binding 1 (the params) are dynamic, in that order.
    render_pass.set_bind_group(
        0,
        &bind_group.group,
        &[view_uniform_offset.offset, params_index.index()],
    );
    render_pass.draw(0..3, 0..1);

    pass_span.end(&mut render_pass);
}

#[cfg(test)]
mod tests {
    const SOURCE: &str = include_str!("../../../assets/shaders/far_march.wgsl");

    fn parse() -> naga::Module {
        naga::front::wgsl::parse_str(SOURCE).unwrap_or_else(|e| {
            panic!(
                "far_march.wgsl does not parse:\n{}",
                e.emit_to_string(SOURCE)
            )
        })
    }

    /// The shader must parse and validate as WGSL, so a typo shows up in `cargo test`, not
    /// only when the client compiles the pipeline.
    #[test]
    fn far_march_wgsl_is_valid() {
        let module = parse();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("far_march.wgsl does not validate: {e:?}"));
    }

    /// Every loop is bounded: the walk's loop stops at 512 steps whatever `max_steps` says, as the
    /// CPU twin does (`MARCH_ITERATIONS`). An unbounded `loop {` or `while` must not appear.
    #[test]
    fn far_march_wgsl_bounds_its_loops() {
        assert!(
            SOURCE.contains("it < 512u"),
            "the walk loop must be bounded by `it < 512u`"
        );
        assert!(!SOURCE.contains("loop {"), "no unbounded `loop {{`");
        assert!(!SOURCE.contains("while"), "no `while` loops");
    }

    /// Group 0 holds the four bindings the Rust side builds: 0 the view, 1 the params, 2 the tree
    /// words, 3 the colours (docs/design/far-march-pass.md).
    #[test]
    fn far_march_wgsl_has_five_group0_bindings() {
        let module = parse();
        let mut bindings: Vec<u32> = module
            .global_variables
            .iter()
            .filter_map(|(_, g)| g.binding.as_ref())
            .filter(|b| b.group == 0)
            .map(|b| b.binding)
            .collect();
        bindings.sort_unstable();
        assert_eq!(bindings, vec![0, 1, 2, 3, 4]);
        // The fifth is the opaque pass's depth, multisampled, as the Rust layout declares it.
        assert!(
            SOURCE.contains("@binding(4) var depth_tex: texture_depth_multisampled_2d"),
            "binding 4 must be the multisampled depth"
        );
    }

    /// MIRRORED from the WGSL `mask_bit_set` (far_march.wgsl): the same formula on u32 halves.
    fn wgsl_bit_set(lo: u32, hi: u32, b: u32) -> bool {
        let in_lo = b < 32;
        let word = if in_lo { lo } else { hi };
        let k = (if in_lo { b } else { b.wrapping_sub(32) }).min(31);
        ((word >> k) & 1) == 1
    }

    /// MIRRORED from the WGSL `mask_below` (far_march.wgsl): the same formula on u32 halves.
    fn wgsl_below(lo: u32, hi: u32, b: u32) -> u32 {
        let keep_lo = if b >= 32 {
            0xFFFF_FFFF
        } else {
            (1u32 << b.min(31)) - 1
        };
        let keep_hi = if b >= 32 {
            (1u32 << b.wrapping_sub(32).min(31)) - 1
        } else {
            0
        };
        (lo & keep_lo).count_ones() + (hi & keep_hi).count_ones()
    }

    /// The mirrored mask helpers agree with u64 arithmetic for every bit, on edge masks and on
    /// pseudo-random ones; and the WGSL text carries the same formulas.
    #[test]
    fn far_march_mask_helpers_match_u64() {
        assert!(SOURCE.contains("// MIRRORED in far_march.rs tests"));
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut masks = vec![0u64, u64::MAX, 1, 1 << 31, 1 << 32, 1 << 63];
        for _ in 0..2000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            masks.push(state);
        }
        for &mask in &masks {
            let (lo, hi) = (mask as u32, (mask >> 32) as u32);
            for b in 0..64u32 {
                let bit = (mask >> b) & 1 == 1;
                assert_eq!(wgsl_bit_set(lo, hi, b), bit, "bit {b} of {mask:#x}");
                let below = (mask & ((1u64 << b) - 1)).count_ones();
                assert_eq!(wgsl_below(lo, hi, b), below, "below {b} of {mask:#x}");
            }
        }
    }
}

#[cfg(test)]
mod params_tests {
    use super::*;
    use bevy::color::Color;

    fn fog(falloff: FogFalloff) -> DistanceFog {
        DistanceFog {
            color: Color::linear_rgb(0.1, 0.2, 0.3),
            directional_light_color: Color::linear_rgba(0.4, 0.5, 0.6, 0.5),
            directional_light_exponent: 6.0,
            falloff,
        }
    }

        /// The march reaches the detail's `march_m`, but no further than the rings it may read; a
    /// world that grants fewer rings cuts it to those (128 m a ring, doubling).
    #[test]
    fn march_reach_is_held_to_the_rings_granted() {
        // desktop: 128 m, 3 rings, 1024 m asked: 128 * 2^3 = 1024
        assert_eq!(march_reach_m(1024.0, 128.0, 3, None), 1024.0);
        assert_eq!(march_reach_m(1024.0, 128.0, 3, Some(3)), 1024.0);
        assert_eq!(march_reach_m(1024.0, 128.0, 3, Some(2)), 512.0, "two rings: 128 * 2^2");
        assert_eq!(march_reach_m(1024.0, 128.0, 3, Some(0)), 128.0, "no rings: the first ring only");
        // a world that grants more than the device asks for changes nothing
        assert_eq!(march_reach_m(1024.0, 128.0, 3, Some(8)), 1024.0);
        // the march's own length is kept when it is shorter
        assert_eq!(march_reach_m(300.0, 128.0, 3, Some(2)), 300.0);
        assert_eq!(march_reach_m(0.0, 128.0, 3, Some(3)), 0.0);
    }

    /// The uniform is 20 vec4s, 320 bytes, as the shader declares it.
    #[test]
    fn params_uniform_is_320_bytes() {
        assert_eq!(FarMarchParams::min_size().get(), 320);
    }

    /// The key light (the first with `is_key`) is slot 0; the fill and rim lights follow in
    /// order, whatever order the query gives them.
    #[test]
    fn fog_light_slots_put_the_key_first_then_the_others() {
        let key = (Vec3::Y, Vec3::splat(2.0), true);
        let fill = (Vec3::X, Vec3::splat(0.5), false);
        let rim = (Vec3::Z, Vec3::splat(0.25), false);
        assert_eq!(
            fog_light_slots(&[fill, key, rim]),
            [(Vec3::Y, Vec3::splat(2.0)), (Vec3::X, Vec3::splat(0.5)), (Vec3::Z, Vec3::splat(0.25))]
        );
    }

    /// Only the key light: slot 0 holds it and the other slots add nothing, so the fog is what it
    /// was before the fill and rim lights were summed.
    #[test]
    fn fog_light_slots_with_only_the_key_leave_the_rest_empty() {
        let key = (Vec3::NEG_X, Vec3::splat(3.0), true);
        assert_eq!(
            fog_light_slots(&[key]),
            [(Vec3::NEG_X, Vec3::splat(3.0)), (Vec3::Y, Vec3::ZERO), (Vec3::Y, Vec3::ZERO)]
        );
    }

    /// With no key light the sun is empty, and a fill light still goes to slot 1.
    #[test]
    fn fog_light_slots_without_a_key_keep_slot_zero_empty() {
        let fill = (Vec3::X, Vec3::splat(0.5), false);
        assert_eq!(
            fog_light_slots(&[fill]),
            [(Vec3::Y, Vec3::ZERO), (Vec3::X, Vec3::splat(0.5)), (Vec3::Y, Vec3::ZERO)]
        );
        assert_eq!(fog_light_slots(&[]), [(Vec3::Y, Vec3::ZERO); FOG_LIGHTS]);
    }

    /// Lights past the three slots are left out; a second key light counts as an other.
    #[test]
    fn fog_light_slots_keep_three_and_skip_the_rest() {
        let l = |x: f32, key: bool| (Vec3::splat(x), Vec3::splat(x + 0.5), key);
        let slots = fog_light_slots(&[l(1.0, true), l(2.0, true), l(3.0, false), l(4.0, false)]);
        assert_eq!(slots[0], (Vec3::splat(1.0), Vec3::splat(1.5)));
        assert_eq!(slots[1], (Vec3::splat(2.0), Vec3::splat(2.5)));
        assert_eq!(slots[2], (Vec3::splat(3.0), Vec3::splat(3.5)));
    }

    /// A bind group is built when there is none, kept while its buffers are the same, and built
    /// again when any one of them is a new buffer.
    #[test]
    fn bind_group_is_rebuilt_only_when_a_buffer_changes() {
        let ids = FarMarchBindIds {
            view: BufferId::new(),
            params: BufferId::new(),
            words: BufferId::new(),
            colours: BufferId::new(),
            depth: TextureViewId::new(),
        };
        assert!(bind_group_needs_rebuild(None, &ids));
        assert!(!bind_group_needs_rebuild(Some(&ids), &ids));
        let fresh = [
            FarMarchBindIds { view: BufferId::new(), ..ids },
            FarMarchBindIds { params: BufferId::new(), ..ids },
            FarMarchBindIds { words: BufferId::new(), ..ids },
            FarMarchBindIds { colours: BufferId::new(), ..ids },
            FarMarchBindIds { depth: TextureViewId::new(), ..ids },
        ];
        for next in &fresh {
            assert!(bind_group_needs_rebuild(Some(&ids), next), "{next:?}");
        }
    }

    #[test]
    fn fog_linear_maps_to_mode_1_with_start_and_end() {
        let (p, e, i) = fog_params_from(&fog(FogFalloff::Linear { start: 10.0, end: 100.0 }));
        assert_eq!(p, Vec4::new(1.0, 10.0, 100.0, 6.0));
        assert_eq!(e, Vec4::ZERO);
        assert_eq!(i, Vec4::ZERO);
    }

    #[test]
    fn fog_exponential_maps_to_mode_2_with_density() {
        let (p, _, _) = fog_params_from(&fog(FogFalloff::Exponential { density: 0.01 }));
        assert_eq!(p, Vec4::new(2.0, 0.01, 0.0, 6.0));
    }

    #[test]
    fn fog_exponential_squared_maps_to_mode_3_with_density() {
        let (p, _, _) = fog_params_from(&fog(FogFalloff::ExponentialSquared { density: 0.02 }));
        assert_eq!(p, Vec4::new(3.0, 0.02, 0.0, 6.0));
    }

    #[test]
    fn fog_atmospheric_maps_to_mode_4_with_rgb_in_ext_and_ins() {
        let (p, e, i) = fog_params_from(&fog(FogFalloff::Atmospheric {
            extinction: Vec3::new(0.1, 0.2, 0.3),
            inscattering: Vec3::new(0.4, 0.5, 0.6),
        }));
        assert_eq!(p, Vec4::new(4.0, 0.0, 0.0, 6.0));
        assert_eq!(e, Vec4::new(0.1, 0.2, 0.3, 0.0));
        assert_eq!(i, Vec4::new(0.4, 0.5, 0.6, 0.0));
    }

    /// Inside one root the place is kept; across roots the key moves by one per 512 m.
    #[test]
    fn split_camera_handles_negative_and_large_positions() {
        assert_eq!(split_camera([0.0, 0.0, 0.0]), ([0, 0, 0], [0.0, 0.0, 0.0]));
        assert_eq!(split_camera([-1.0, 0.0, 511.5]), ([-1, 0, 0], [511.0, 0.0, 511.5]));
        assert_eq!(split_camera([-512.0, 512.0, 1.0]), ([-1, 1, 0], [0.0, 0.0, 1.0]));
        // 12 km east, 600 m up, 3.25 m south of the origin
        let (root, inside) = split_camera([12_000.0, 600.0, -3.25]);
        assert_eq!(root, [23, 1, -1]);
        assert_eq!(inside, [224.0, 88.0, 508.75]);
    }

    /// Split and join back give the position again, to f32 precision of the place.
    #[test]
    fn split_camera_round_trips() {
        for &p in &[-12_345.678_f64, -0.001, 0.0, 511.999, 512.0, 7_777.25, 59_999.5] {
            let (root, inside) = split_camera([p, 0.0, 0.0]);
            let back = f64::from(root[0]) * ROOT_M + f64::from(inside[0]);
            assert!((back - p).abs() < 1e-3, "{p} came back as {back}");
            assert!((0.0..=512.0).contains(&inside[0]), "place {} out of range", inside[0]);
        }
    }

    /// One pixel at fov 90 degrees is 2 / height metres per metre; px pixels scale it.
    #[test]
    fn footprint_is_pixel_angle_times_pixels() {
        let f = footprint(std::f32::consts::FRAC_PI_2, 1000.0, 2.0);
        assert!((f - 0.004).abs() < 1e-6, "got {f}");
    }

    #[test]
    fn footprint_is_zero_for_bad_inputs() {
        assert_eq!(footprint(std::f32::consts::FRAC_PI_2, 0.0, 2.0), 0.0);
        assert_eq!(footprint(0.0, 1000.0, 2.0), 0.0);
        assert_eq!(footprint(f32::NAN, 1000.0, 2.0), 0.0);
        assert_eq!(footprint(std::f32::consts::FRAC_PI_2, 1000.0, 0.0), 0.0);
    }

    /// The mesh distance is the point's distance along the ray: a point `t` metres out at angle
    /// `cos` to the forward has view depth z = t * cos and reverse-Z depth near / z.
    #[test]
    fn mesh_distance_recovers_the_ray_distance() {
        let near = 0.1;
        for &(t, cos) in &[(10.0_f32, 1.0_f32), (10.0, 0.5), (250.0, 0.9), (0.5, 0.99)] {
            let depth = near / (t * cos);
            let back = mesh_distance(depth, near, cos);
            assert!((back - t).abs() < t * 1e-4, "t {t} cos {cos} came back as {back}");
        }
    }

    /// A cleared sample (depth 0), a ray behind the camera plane and a bad near plane hold no
    /// mesh: `f32::MAX`, so the sample takes the plane at any distance.
    #[test]
    fn mesh_distance_is_max_without_a_mesh() {
        assert_eq!(mesh_distance(0.0, 0.1, 1.0), f32::MAX);
        assert_eq!(mesh_distance(0.02, 0.1, 0.0), f32::MAX);
        assert_eq!(mesh_distance(f32::NAN, 0.1, 1.0), f32::MAX);
        assert_eq!(mesh_distance(0.02, 0.0, 1.0), f32::MAX);
        assert!(mesh_distance(1.0e-30, 0.1, 1.0) <= f32::MAX);
    }

    /// The WGSL twin has the same formula text, so a change in one shows up here.
    #[test]
    fn mesh_distance_is_mirrored_in_the_shader() {
        let source = include_str!("../../../assets/shaders/far_march.wgsl");
        assert!(source.contains("fn mesh_distance(depth: f32, near: f32, cos_to_fwd: f32) -> f32"));
        assert!(source.contains("return min(near / (depth * cos_to_fwd), F32_MAX);"));
    }

    #[test]
    fn far_ambient_scales_the_ambient_rgb() {
        let ambient = Vec4::new(0.2, 0.4, 0.6, 0.0);
        assert_eq!(far_ambient_rgb(ambient, 1.0), ambient);
        assert_eq!(far_ambient_rgb(ambient, 2.0), Vec4::new(0.4, 0.8, 1.2, 0.0));
        assert_eq!(far_ambient_rgb(ambient, 0.0), Vec4::ZERO);
    }

    /// The sky half is the ambient times 1.15 and the ground half times 0.6, both scaled by
    /// `far_ambient`; the sky is brighter than the ground for any positive ambient.
    #[test]
    fn far_hemisphere_lifts_the_sky_and_dims_the_ground() {
        let ambient = Vec4::new(0.2, 0.4, 0.6, 0.0);
        let (sky, ground) = far_hemisphere(ambient, 1.0);
        assert!((sky - ambient * 1.15).abs().max_element() < 1e-6, "sky {sky:?}");
        assert!((ground - ambient * 0.6).abs().max_element() < 1e-6, "ground {ground:?}");
        assert!((sky - ground).truncate().min_element() > 0.0, "every channel: sky above ground");
        let (sky, ground) = far_hemisphere(ambient, 0.0);
        assert_eq!((sky, ground), (Vec4::ZERO, Vec4::ZERO));
    }

    #[test]
    fn march_needs_march_far_and_hdr() {
        let on = Detail { march: true, far: true, ..Detail::default() };
        assert!(should_march(on, true));
        assert!(!should_march(on, false), "an LDR camera keeps the rings");
        assert!(!should_march(Detail { march: false, ..on }, true));
        assert!(!should_march(Detail { far: false, ..on }, true));
    }
}
