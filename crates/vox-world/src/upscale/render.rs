//! The render side of FSR 1: the camera's main pass is made smaller (`MainPassResolutionOverride`),
//! EASU upsamples it into the full-size texture before bloom and tonemapping, and RCAS sharpens
//! the tonemapped frame. Two fullscreen passes over a camera that carries [`Upscale`].

use bevy::{
    app::{App, Plugin, Update},
    asset::AssetServer,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        FullscreenShader,
        schedule::{Core3d, Core3dSystems},
        tonemapping::tonemapping,
    },
    ecs::{
        component::Component,
        entity::Entity,
        error::BevyError,
        query::{Has, With, Without},
        resource::Resource,
        schedule::IntoScheduleConfigs,
        system::{Commands, Query, Res},
    },
    math::{UVec2, Vec2},
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::ExtractComponentPlugin,
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, ViewQuery},
        uniform::{ComponentUniforms, DynamicUniformIndex, UniformComponentPlugin},
        view::{ExtractedView, ViewTarget},
    },
};

use super::{Settings, Upscale, apply_settings, rcas_attenuation, render_size};

/// What both shaders read (`Fsr1` in `fsr1_easu.wesl` and `fsr1_rcas.wesl`).
#[derive(Component, ShaderType, Clone, Copy, Debug)]
pub struct Fsr1Uniform {
    pub in_size: Vec2,
    pub out_size: Vec2,
    pub rcas: f32,
    /// 1: a bilinear filter in place of EASU
    pub bilinear: u32,
}

/// The pipelines a view uses, from [`prepare_pipelines`].
#[derive(Component)]
struct ViewFsrPipelines {
    /// None when the main pass is at the output's size: nothing to upsample, only to sharpen
    easu: Option<CachedRenderPipelineId>,
    /// None for the bilinear baseline, and for a sharpness of 0
    rcas: Option<CachedRenderPipelineId>,
}

#[derive(Resource)]
struct FsrPipelines {
    layout: BindGroupLayoutDescriptor,
    easu: Variants<RenderPipeline, FormatSpecializer>,
    rcas: Variants<RenderPipeline, FormatSpecializer>,
}

/// The colour format a pass writes.
#[derive(PartialEq, Eq, Hash, Clone, Copy, SpecializerKey)]
pub struct FormatKey(TextureFormat);

/// A fullscreen pass that writes one colour format.
struct FormatSpecializer;

impl Specializer<RenderPipeline> for FormatSpecializer {
    type Key = FormatKey;

    fn specialize(&self, key: Self::Key, descriptor: &mut <RenderPipeline as Specializable>::Descriptor) -> Result<Canonical<Self::Key>, BevyError> {
        descriptor.fragment_mut()?.set_target(0, ColorTargetState { format: key.0, blend: None, write_mask: ColorWrites::ALL });
        Ok(key)
    }
}

fn init_pipelines(mut commands: Commands, fullscreen: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let layout = BindGroupLayoutDescriptor::new(
        "fsr1_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_2d(TextureSampleType::Float { filterable: false }), uniform_buffer::<Fsr1Uniform>(true)),
        ),
    );
    let pass = |label: &'static str, shader: &str| {
        Variants::new(
            FormatSpecializer,
            RenderPipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout.clone()],
                vertex: fullscreen.to_vertex_state(),
                fragment: Some(FragmentState { shader: assets.load(shader.to_string()), ..Default::default() }),
                ..Default::default()
            },
        )
    };
    let easu = pass("fsr1_easu", "shaders/fsr1_easu.wesl");
    let rcas = pass("fsr1_rcas", "shaders/fsr1_rcas.wesl");
    commands.insert_resource(FsrPipelines { layout, easu, rcas });
}

/// A view that still has the upscaler's parts but no longer has [`Upscale`]. (Keyed on our own
/// `ViewFsrPipelines`: another upscaler's `MainPassResolutionOverride`, DLSS's, is not ours to remove.)
type Stale = (With<ViewFsrPipelines>, Without<Upscale>);

/// What the EASU node reads.
type EasuView = (&'static ViewTarget, &'static ViewFsrPipelines, &'static DynamicUniformIndex<Fsr1Uniform>);

/// Each camera with [`Upscale`]: the size its main pass is drawn at, and the uniform both passes
/// read. A scale of 1 draws at the output's size, which takes the override off again.
fn prepare_views(
    mut commands: Commands,
    views: Query<(Entity, &ExtractedView, &Upscale, Option<&MainPassResolutionOverride>)>,
    stale: Query<Entity, Stale>,
) {
    for e in &stale {
        commands.entity(e).remove::<(MainPassResolutionOverride, Fsr1Uniform, ViewFsrPipelines)>();
    }
    for (e, view, up, have) in &views {
        let out = UVec2::new(view.viewport.z, view.viewport.w);
        let rendered = render_size(out, up.scale);
        let uniform = Fsr1Uniform { in_size: rendered.as_vec2(), out_size: out.as_vec2(), rcas: rcas_attenuation(up.sharpness), bilinear: u32::from(up.bilinear) };
        let mut cmds = commands.entity(e);
        cmds.insert(uniform);
        if rendered != out {
            if have.is_none_or(|h| h.0 != rendered) {
                cmds.insert(MainPassResolutionOverride(rendered));
            }
        } else if have.is_some() {
            cmds.remove::<MainPassResolutionOverride>();
        }
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    mut pipelines: bevy::ecs::system::ResMut<FsrPipelines>,
    views: Query<(Entity, &ViewTarget, &Upscale, Has<MainPassResolutionOverride>), With<Upscale>>,
) -> Result<(), BevyError> {
    for (e, target, up, scaled) in &views {
        let format = target.main_texture_format();
        let easu = if scaled && !up.temporal { Some(pipelines.easu.specialize(&cache, FormatKey(format))?) } else { None };
        let rcas = if up.bilinear || up.sharpness <= 0.0 { None } else { Some(pipelines.rcas.specialize(&cache, FormatKey(format))?) };
        commands.entity(e).insert(ViewFsrPipelines { easu, rcas });
    }
    Ok(())
}

/// One fullscreen pass from the view's source texture into its destination (the pair swaps).
/// What a pass reads besides its view.
#[derive(Clone, Copy)]
struct PassResources<'a> {
    pipelines: &'a FsrPipelines,
    cache: &'a PipelineCache,
    uniforms: &'a ComponentUniforms<Fsr1Uniform>,
}

fn run_pass(
    ctx: &mut RenderContext,
    res: PassResources<'_>,
    pipeline: CachedRenderPipelineId,
    target: &ViewTarget,
    index: &DynamicUniformIndex<Fsr1Uniform>,
    label: &'static str,
) {
    let PassResources { pipelines, cache, uniforms } = res;
    let Some(pipeline) = cache.get_render_pipeline(pipeline) else { return };
    let Some(binding) = uniforms.binding() else { return };
    let write = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(label, &cache.get_bind_group_layout(&pipelines.layout), &BindGroupEntries::sequential((write.source, binding)));
    let descriptor = RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment { view: write.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), label);
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&descriptor);
        let span = diagnostics.pass_span(&mut pass, label);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[index.index()]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    time_span.end(ctx.command_encoder());
}

/// EASU: the rendered corner of the texture, upsampled to the whole of it. Before bloom and
/// tonemapping, which want the output's size.
fn easu(
    view: ViewQuery<EasuView, (With<Upscale>, With<MainPassResolutionOverride>)>,
    pipelines: Res<FsrPipelines>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Fsr1Uniform>>,
    mut ctx: RenderContext,
) {
    let (target, ids, index) = view.into_inner();
    if let Some(id) = ids.easu {
        run_pass(&mut ctx, PassResources { pipelines: &pipelines, cache: &cache, uniforms: &uniforms }, id, target, index, "fsr1_easu");
    }
}

/// RCAS: the sharpening, on the tonemapped frame.
fn rcas(
    view: ViewQuery<(&ViewTarget, &ViewFsrPipelines, &DynamicUniformIndex<Fsr1Uniform>), With<Upscale>>,
    pipelines: Res<FsrPipelines>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Fsr1Uniform>>,
    mut ctx: RenderContext,
) {
    let (target, ids, index) = view.into_inner();
    if let Some(id) = ids.rcas {
        run_pass(&mut ctx, PassResources { pipelines: &pipelines, cache: &cache, uniforms: &uniforms }, id, target, index, "fsr1_rcas");
    }
}

/// Adds FSR 1 for a camera that carries [`Upscale`], and the [`Settings`] that put it there.
pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        super::dlss::build(app);
        app.init_resource::<Settings>()
            .add_plugins((ExtractComponentPlugin::<Upscale>::default(), UniformComponentPlugin::<Fsr1Uniform>::default(), UniformComponentPlugin::<super::temporal::Fsr2Uniform>::default()))
            .add_systems(Update, apply_settings);
        super::temporal::build(app);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(
                Render,
                (prepare_views.in_set(RenderSystems::PrepareViews), prepare_pipelines.in_set(RenderSystems::Prepare)),
            )
            .add_systems(Core3d, easu.in_set(Core3dSystems::EarlyPostProcess))
            .add_systems(Core3d, rcas.after(tonemapping).in_set(Core3dSystems::PostProcess));
    }
}
