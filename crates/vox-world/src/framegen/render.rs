//! The render side of frame generation: after a real frame is drawn, one pass makes the frame
//! half way between it and the one before (`assets/shaders/framegen_interp.wesl`).
//!
//! The world camera draws into an image ([`super::Targets`], two of them in turn), so the frame
//! before is still there. The pass reads both, this frame's depth and motion vectors from the
//! prepass, and the previous frame's depth (kept at the output's size in a second pair of images,
//! written by this same pass), and draws the generated frame into [`super::Targets::generated`].
//! It runs after `upscaling`, so the real frame is complete (upscaled, tonemapped, sharpened).

use bevy::{
    app::App,
    asset::AssetServer,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        FullscreenShader,
        prepass::ViewPrepassTextures,
        schedule::Core3d,
        upscaling::upscaling,
    },
    ecs::{
        component::Component,
        entity::Entity,
        error::BevyError,
        query::With,
        resource::Resource,
        schedule::IntoScheduleConfigs,
        system::{Commands, Query, Res, ResMut},
    },
    math::{Mat3, Quat, UVec2, Vec2, Vec3},
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::ExtractComponentPlugin,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        uniform::{ComponentUniforms, DynamicUniformIndex, UniformComponentPlugin},
        view::ExtractedView,
    },
};

use super::{FrameState, FrameGenCamera};
use crate::upscale::view_delta;

/// What `framegen_interp.wesl` reads (`Interp` there).
#[derive(Component, ShaderType, Clone, Copy, Debug)]
pub struct InterpUniform {
    pub in_size: Vec2,
    pub out_size: Vec2,
    pub focal: Vec2,
    pub view_delta: Mat3,
    pub near: f32,
    pub reset: u32,
}

/// What the pass remembers about the camera between real frames (it lives on the render-world view).
#[derive(Component)]
pub struct InterpState {
    rotation: Quat,
    position: Vec3,
}

/// A camera that moves further than this between real frames has cut: nothing to blend with.
const CUT_DISTANCE_M: f32 = 8.0;

#[derive(Component)]
pub struct InterpPipeline(CachedRenderPipelineId);

#[derive(Resource)]
pub struct InterpPipelines {
    layout: BindGroupLayoutDescriptor,
    linear: Sampler,
    variants: Variants<RenderPipeline, InterpSpecializer>,
}

struct InterpSpecializer;

/// The generated image's view format and the depth image's.
#[derive(PartialEq, Eq, Hash, Clone, Copy, SpecializerKey)]
pub struct InterpKey;

impl Specializer<RenderPipeline> for InterpSpecializer {
    type Key = InterpKey;

    fn specialize(&self, key: Self::Key, descriptor: &mut RenderPipelineDescriptor) -> Result<Canonical<Self::Key>, BevyError> {
        let fragment = descriptor.fragment_mut()?;
        let target = |format| ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL };
        fragment.set_target(0, target(super::GENERATED_VIEW_FORMAT));
        fragment.set_target(1, target(super::DEPTH_FORMAT));
        Ok(key)
    }
}

fn init_pipelines(mut commands: Commands, device: Res<RenderDevice>, fullscreen: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let linear = device.create_sampler(&SamplerDescriptor {
        label: Some("framegen_linear_sampler"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });
    let layout = BindGroupLayoutDescriptor::new(
        "framegen_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                // the real frame before, and this one
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                // the depth before (linear metres, at the output's size)
                texture_2d(TextureSampleType::Float { filterable: false }),
                // this frame's prepass depth and motion vectors
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: false }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<InterpUniform>(true),
            ),
        ),
    );
    let variants = Variants::new(
        InterpSpecializer,
        RenderPipelineDescriptor {
            label: Some("framegen_interp".into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState { shader: assets.load("shaders/framegen_interp.wesl".to_string()), ..Default::default() }),
            ..Default::default()
        },
    );
    commands.insert_resource(InterpPipelines { layout, linear, variants });
}

type PrepareView = (Entity, &'static ExtractedView, Option<&'static MainPassResolutionOverride>, Option<&'static InterpState>);

/// The uniform, and what this frame leaves for the next.
fn prepare_views(
    mut commands: Commands,
    state: Res<FrameState>,
    views: Query<PrepareView, With<FrameGenCamera>>,
) {
    if !state.active {
        return;
    }
    for (e, view, over, last) in &views {
        let out = UVec2::new(view.viewport.z, view.viewport.w).max(UVec2::ONE);
        let rendered = over.map_or(out, |o| o.0).max(UVec2::ONE);
        let (_, rotation, position) = view.world_from_view.to_scale_rotation_translation();
        let proj = view.clip_from_view;
        let reset = state.reset || last.is_none_or(|s| s.position.distance(position) > CUT_DISTANCE_M);
        let before = last.map_or(rotation, |s| s.rotation);
        commands.entity(e).insert((
            InterpUniform {
                in_size: rendered.as_vec2(),
                out_size: out.as_vec2(),
                focal: Vec2::new(proj.x_axis.x, proj.y_axis.y),
                view_delta: view_delta(before, rotation),
                near: proj.w_axis.z,
                reset: u32::from(reset),
            },
            InterpState { rotation, position },
        ));
    }
}

fn prepare_pipelines(mut commands: Commands, cache: Res<PipelineCache>, mut pipelines: ResMut<InterpPipelines>, views: Query<Entity, With<FrameGenCamera>>) -> Result<(), BevyError> {
    for e in &views {
        let id = pipelines.variants.specialize(&cache, InterpKey)?;
        commands.entity(e).insert(InterpPipeline(id));
    }
    Ok(())
}

/// The camera was taken off frame generation: forget what the pass kept for it.
fn clean_up(mut commands: Commands, views: Query<Entity, (With<InterpState>, bevy::ecs::query::Without<FrameGenCamera>)>) {
    for e in &views {
        commands.entity(e).remove::<(InterpState, InterpPipeline, InterpUniform)>();
    }
}

type InterpView = (&'static ViewPrepassTextures, &'static InterpPipeline, &'static DynamicUniformIndex<InterpUniform>);

/// The pass: the real frames in, the half-way frame and this frame's depth out.
fn interpolate(
    view: ViewQuery<InterpView, With<FrameGenCamera>>,
    state: Res<FrameState>,
    images: Res<RenderAssets<GpuImage>>,
    pipelines: Option<Res<InterpPipelines>>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<InterpUniform>>,
    mut ctx: RenderContext,
) {
    let (prepass, id, index) = view.into_inner();
    let (true, Some(targets)) = (state.active && state.real, state.targets.as_ref()) else { return };
    let (Some(pipelines), Some(pipeline), Some(depth), Some(motion), Some(binding)) =
        (pipelines, cache.get_render_pipeline(id.0), prepass.depth.as_ref(), prepass.motion_vectors.as_ref(), uniforms.binding())
    else {
        return;
    };
    let slot = state.slot;
    let (Some(curr), Some(prev), Some(depth_prev), Some(depth_out), Some(generated)) = (
        images.get(&targets.real[slot]),
        images.get(&targets.real[1 - slot]),
        images.get(&targets.depth[1 - slot]),
        images.get(&targets.depth[slot]),
        images.get(&targets.generated),
    ) else {
        return;
    };
    let bind_group = ctx.render_device().create_bind_group(
        "framegen_bind_group",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            &prev.texture_view,
            &curr.texture_view,
            &depth_prev.texture_view,
            &depth.texture.default_view,
            &motion.texture.default_view,
            &pipelines.linear,
            binding,
        )),
    );
    let attachment = |view| Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations::default() });
    let descriptor = RenderPassDescriptor {
        label: Some("framegen_interp"),
        color_attachments: &[attachment(&generated.texture_view), attachment(&depth_out.texture_view)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "framegen_interp");
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&descriptor);
        let span = diagnostics.pass_span(&mut pass, "framegen_interp");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[index.index()]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    time_span.end(ctx.command_encoder());
}

/// Wires the pass into the app (called by [`super::FrameGenPlugin`]).
pub fn build(app: &mut App) {
    app.add_plugins((ExtractComponentPlugin::<FrameGenCamera>::default(), UniformComponentPlugin::<InterpUniform>::default()));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .add_systems(RenderStartup, init_pipelines)
        .add_systems(
            Render,
            (prepare_views.in_set(RenderSystems::PrepareViews), (prepare_pipelines, clean_up).in_set(RenderSystems::Prepare)),
        )
        .add_systems(Core3d, interpolate.after(upscaling));
}
