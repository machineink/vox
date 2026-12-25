//! The render side of the temporal upscaler ([`super::Mode::Fsr2`]).
//!
//! The camera's main pass is jittered (a Halton offset per frame, [`super::jitter`]) and drawn at
//! a share of the window. A resolve pass (`assets/shaders/fsr2_resolve.wesl`) then folds the frame
//! into a full-size history: it reprojects last frame's result with Bevy's motion vectors (and,
//! for the sky, which has none, the camera's turn), rejects it where the depth says the surface
//! was not there, clamps it to the colours the new frame can see, and blends. It replaces EASU in
//! `Core3dSystems::EarlyPostProcess`; RCAS still runs after tonemapping ([`super::render`]).

use bevy::{
    app::App,
    asset::AssetServer,
    core_pipeline::{
        FullscreenShader,
        prepass::ViewPrepassTextures,
        schedule::{Core3d, Core3dSystems},
    },
    diagnostic::FrameCount,
    ecs::{
        component::Component,
        entity::Entity,
        error::BevyError,
        query::With,
        resource::Resource,
        schedule::IntoScheduleConfigs,
        system::{Commands, Query, Res, ResMut},
    },
    image::ToExtents,
    math::{Mat3, Quat, UVec2, Vec2, Vec3},
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        camera::TemporalJitter,
        diagnostic::RecordDiagnostics,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{CachedTexture, TextureCache},
        uniform::{ComponentUniforms, DynamicUniformIndex},
        view::{ExtractedView, ViewTarget},
    },
};

use super::{Upscale, jitter, render_size, view_delta};

/// What `fsr2_resolve.wesl` reads (`Fsr2` there).
#[derive(Component, ShaderType, Clone, Copy, Debug)]
pub struct Fsr2Uniform {
    pub in_size: Vec2,
    pub out_size: Vec2,
    /// this frame's jitter, in pixels of the rendered image
    pub jitter: Vec2,
    /// the projection's focal terms (`P00`, `P11`)
    pub focal: Vec2,
    /// this frame's view space to last frame's, for a direction ([`view_delta`])
    pub view_delta: Mat3,
    /// the near plane (the depth buffer is reverse-Z with an infinite far plane: `depth = near / z`)
    pub near: f32,
    /// 1: there is no history (first frame, a cut, a resize)
    pub reset: u32,
}

/// What the resolve remembers about a camera between frames. It lives on the render-world view,
/// which persists.
#[derive(Component)]
pub struct TemporalState {
    rotation: Quat,
    position: Vec3,
    frame: u32,
    size: UVec2,
}

/// A camera that moves further than this in a frame has cut (a teleport): no history.
const CUT_DISTANCE_M: f32 = 8.0;

/// The history: colour (wrapped RGB, and in alpha how many frames it holds, up to 16) and the
/// linear depth beside it, a pair of each that swaps every frame.
#[derive(Component)]
pub struct HistoryTextures {
    color_write: CachedTexture,
    color_read: CachedTexture,
    depth_write: CachedTexture,
    depth_read: CachedTexture,
}

#[derive(Component)]
pub struct ResolvePipeline(CachedRenderPipelineId);

#[derive(Resource)]
pub struct ResolvePipelines {
    layout: BindGroupLayoutDescriptor,
    linear: Sampler,
    variants: Variants<RenderPipeline, ResolveSpecializer>,
}

struct ResolveSpecializer;

#[derive(PartialEq, Eq, Hash, Clone, Copy, SpecializerKey)]
pub struct ResolveKey(TextureFormat);

impl Specializer<RenderPipeline> for ResolveSpecializer {
    type Key = ResolveKey;

    fn specialize(
        &self,
        key: Self::Key,
        descriptor: &mut RenderPipelineDescriptor,
    ) -> Result<Canonical<Self::Key>, BevyError> {
        let fragment = descriptor.fragment_mut()?;
        let target = |format| ColorTargetState {
            format,
            blend: None,
            write_mask: ColorWrites::ALL,
        };
        fragment.set_target(0, target(key.0));
        fragment.set_target(1, target(HISTORY_COLOR_FORMAT));
        fragment.set_target(2, target(HISTORY_DEPTH_FORMAT));
        Ok(key)
    }
}

const HISTORY_COLOR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const HISTORY_DEPTH_FORMAT: TextureFormat = TextureFormat::R32Float;

fn init_pipelines(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    assets: Res<AssetServer>,
) {
    let linear = device.create_sampler(&SamplerDescriptor {
        label: Some("fsr2_linear_sampler"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });
    let layout = BindGroupLayoutDescriptor::new(
        "fsr2_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                // this frame's colour (only the rendered corner is valid)
                texture_2d(TextureSampleType::Float { filterable: false }),
                // the prepass depth and motion vectors, the same corner
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: false }),
                // last frame's result, and its depth
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<Fsr2Uniform>(true),
            ),
        ),
    );
    let variants = Variants::new(
        ResolveSpecializer,
        RenderPipelineDescriptor {
            label: Some("fsr2_resolve".into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: assets.load("shaders/fsr2_resolve.wesl".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    commands.insert_resource(ResolvePipelines {
        layout,
        linear,
        variants,
    });
}

/// The jitter for this frame, on every temporal camera.
fn prepare_jitter(frame: Res<FrameCount>, mut views: Query<(&Upscale, &mut TemporalJitter)>) {
    for (up, mut j) in &mut views {
        if up.temporal {
            j.offset = jitter(frame.0, up.scale);
        }
    }
}

/// The uniform, the history's cut detection, and last frame's state for the next.
fn prepare_views(
    mut commands: Commands,
    frame: Res<FrameCount>,
    views: Query<(
        Entity,
        &ExtractedView,
        &Upscale,
        &TemporalJitter,
        Option<&TemporalState>,
    )>,
) {
    for (e, view, up, jit, state) in &views {
        if !up.temporal {
            continue;
        }
        let out = UVec2::new(view.viewport.z, view.viewport.w);
        let rendered = render_size(out, up.scale);
        let (_, rotation, position) = view.world_from_view.to_scale_rotation_translation();
        let proj = view.clip_from_view;
        let reset = match state {
            None => true,
            Some(s) => {
                s.frame.wrapping_add(1) != frame.0
                    || s.size != out
                    || s.position.distance(position) > CUT_DISTANCE_M
            }
        };
        let prev_rotation = state.map_or(rotation, |s| s.rotation);
        commands.entity(e).insert((
            Fsr2Uniform {
                in_size: rendered.as_vec2(),
                out_size: out.as_vec2(),
                jitter: jit.offset,
                focal: Vec2::new(proj.x_axis.x, proj.y_axis.y),
                view_delta: view_delta(prev_rotation, rotation),
                near: proj.w_axis.z,
                reset: u32::from(reset),
            },
            TemporalState {
                rotation,
                position,
                frame: frame.0,
                size: out,
            },
        ));
    }
}

fn prepare_history(
    mut commands: Commands,
    mut cache: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    frame: Res<FrameCount>,
    views: Query<(Entity, &ExtractedView, &Upscale)>,
) {
    for (e, view, up) in &views {
        if !up.temporal {
            continue;
        }
        let size = UVec2::new(view.viewport.z, view.viewport.w).max(UVec2::ONE);
        let mut texture = |label: &'static str, format| {
            cache.get(
                &device,
                TextureDescriptor {
                    label: Some(label),
                    size: size.to_extents(),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                },
            )
        };
        let (c0, c1) = (
            texture("fsr2_history_color_0", HISTORY_COLOR_FORMAT),
            texture("fsr2_history_color_1", HISTORY_COLOR_FORMAT),
        );
        let (d0, d1) = (
            texture("fsr2_history_depth_0", HISTORY_DEPTH_FORMAT),
            texture("fsr2_history_depth_1", HISTORY_DEPTH_FORMAT),
        );
        let h = if frame.0.is_multiple_of(2) {
            HistoryTextures {
                color_write: c0,
                color_read: c1,
                depth_write: d0,
                depth_read: d1,
            }
        } else {
            HistoryTextures {
                color_write: c1,
                color_read: c0,
                depth_write: d1,
                depth_read: d0,
            }
        };
        commands.entity(e).insert(h);
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    mut pipelines: ResMut<ResolvePipelines>,
    views: Query<(Entity, &ViewTarget, &Upscale)>,
) -> Result<(), BevyError> {
    for (e, target, up) in &views {
        if up.temporal {
            let id = pipelines
                .variants
                .specialize(&cache, ResolveKey(target.main_texture_format()))?;
            commands.entity(e).insert(ResolvePipeline(id));
        }
    }
    Ok(())
}

/// Takes the temporal components off a camera that is no longer temporal.
fn clean_up(mut commands: Commands, views: Query<(Entity, &Upscale), With<TemporalState>>) {
    for (e, up) in &views {
        if !up.temporal {
            commands
                .entity(e)
                .remove::<(TemporalState, HistoryTextures, ResolvePipeline, Fsr2Uniform)>();
        }
    }
}

/// What the resolve node reads from a view.
type ResolveView = (
    &'static ViewTarget,
    &'static HistoryTextures,
    &'static ViewPrepassTextures,
    &'static ResolvePipeline,
    &'static DynamicUniformIndex<Fsr2Uniform>,
    &'static Upscale,
);

/// The resolve: this frame's jittered corner and the history in, the full-size frame and the new
/// history out.
fn resolve(
    view: ViewQuery<ResolveView>,
    pipelines: Option<Res<ResolvePipelines>>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Fsr2Uniform>>,
    mut ctx: RenderContext,
) {
    let (target, history, prepass, id, index, up) = view.into_inner();
    if !up.temporal {
        return;
    }
    let (Some(pipelines), Some(pipeline), Some(depth), Some(motion), Some(binding)) = (
        pipelines,
        cache.get_render_pipeline(id.0),
        prepass.depth.as_ref(),
        prepass.motion_vectors.as_ref(),
        uniforms.binding(),
    ) else {
        return;
    };
    let write = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(
        "fsr2_resolve_bind_group",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            write.source,
            &depth.texture.default_view,
            &motion.texture.default_view,
            &history.color_read.default_view,
            &history.depth_read.default_view,
            &pipelines.linear,
            binding,
        )),
    );
    let attachment = |view| {
        Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })
    };
    let descriptor = RenderPassDescriptor {
        label: Some("fsr2_resolve"),
        color_attachments: &[
            attachment(write.destination),
            attachment(&history.color_write.default_view),
            attachment(&history.depth_write.default_view),
        ],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "fsr2_resolve");
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&descriptor);
        let span = diagnostics.pass_span(&mut pass, "fsr2_resolve");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[index.index()]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    time_span.end(ctx.command_encoder());
}

/// Wires the temporal passes into the app (called by [`super::UpscalePlugin`]).
pub fn build(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .add_systems(RenderStartup, init_pipelines)
        .add_systems(
            Render,
            (
                (prepare_jitter, prepare_views)
                    .chain()
                    .in_set(RenderSystems::PrepareViews),
                (prepare_history, prepare_pipelines, clean_up).in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(Core3d, resolve.in_set(Core3dSystems::EarlyPostProcess));
}
