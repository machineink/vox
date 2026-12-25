//! DLSS Super Resolution (`--upscaler dlss`), through Bevy's own integration (`bevy_anti_alias::dlss`,
//! which wraps NVIDIA's `dlss_wgpu`). Only in a build with the `dlss` feature, which needs the NVIDIA DLSS
//! SDK to compile and its runtime library beside the program (docs/upscaling.md); without the feature this
//! file is a few no-ops and `--upscaler dlss` runs FSR 2 ([`super::effective_mode`]).
//!
//! Bevy's DLSS owns what the FSR paths would otherwise set on the camera: the jitter (NVIDIA's own
//! sequence), the mip bias, and the main pass's size (from the quality mode, not `--render-scale`). So
//! the camera gets [`Dlss`](bevy::anti_alias::dlss::Dlss) and none of [`super::Upscale`]: no second
//! jitter, no second override, no RCAS. Depth and motion-vector prepasses, HDR and no MSAA are what DLSS
//! wants and what Bevy's component requires. The wind-aware foliage motion vectors and the leaf-card
//! prepass from the FSR 2 work are what DLSS reads for the plants.

use bevy::{app::App, ecs::system::EntityCommands};

use super::{DlssAvailable, DlssQuality};

/// Before `DefaultPlugins`: DLSS asks the Vulkan instance and device for extensions, so Bevy's init
/// plugin needs the project id when it is built. Nothing in a build without the feature.
pub fn init(app: &mut App) {
    #[cfg(feature = "dlss")]
    app.insert_resource(bevy::anti_alias::dlss::DlssProjectId(PROJECT_ID));
    #[cfg(not(feature = "dlss"))]
    let _ = app;
}

/// This application's id for NVIDIA's SDK (a random UUID made for Vox; the SDK wants one per application).
#[cfg(feature = "dlss")]
const PROJECT_ID: uuid::Uuid = uuid::Uuid::from_u128(0x6f1c_2a49_b7d3_4e08_9a15_3c8e_d047_5b62);

/// Adds the part of the plugin that tells the rest whether DLSS can run.
pub(super) fn build(app: &mut App) {
    app.insert_resource(DlssAvailable(false));
    #[cfg(feature = "dlss")]
    app.add_systems(bevy::app::Startup, detect);
}

/// Bevy puts `DlssSuperResolutionSupported` in the world when the GPU, the driver and the runtime
/// library allow it; the plugin has finished by the first `Startup`.
#[cfg(feature = "dlss")]
fn detect(
    support: Option<bevy::ecs::system::Res<bevy::anti_alias::dlss::DlssSuperResolutionSupported>>,
    mut available: bevy::ecs::system::ResMut<DlssAvailable>,
) {
    available.0 = support.is_some();
    crate::note!("[display] DLSS super resolution {}", if available.0 { "is available" } else { "is not available on this machine" });
}

/// Bevy's mode for a quality word.
#[cfg(feature = "dlss")]
pub fn perf_mode(q: DlssQuality) -> bevy::anti_alias::dlss::DlssPerfQualityMode {
    use bevy::anti_alias::dlss::DlssPerfQualityMode as M;
    match q {
        DlssQuality::Auto => M::Auto,
        DlssQuality::Dlaa => M::Dlaa,
        DlssQuality::Quality => M::Quality,
        DlssQuality::Balanced => M::Balanced,
        DlssQuality::Performance => M::Performance,
        DlssQuality::UltraPerformance => M::UltraPerformance,
    }
}

/// Puts DLSS on the camera (and what it needs: Bevy's component requires the jitter, the mip bias,
/// the prepasses and HDR).
#[cfg(feature = "dlss")]
pub(super) fn enable(e: &mut EntityCommands, quality: DlssQuality) {
    use bevy::{
        anti_alias::dlss::{Dlss, DlssSuperResolutionFeature},
        render::view::Msaa,
    };
    e.insert((Dlss::<DlssSuperResolutionFeature> { perf_quality_mode: perf_mode(quality), ..Default::default() }, Msaa::Off));
}

/// Takes DLSS off, and the jitter it left behind (nothing else would resolve it).
#[cfg(feature = "dlss")]
pub(super) fn disable(e: &mut EntityCommands) {
    use bevy::{
        anti_alias::dlss::{Dlss, DlssSuperResolutionFeature},
        core_pipeline::prepass::MotionVectorPrepass,
        render::camera::TemporalJitter,
    };
    e.remove::<(Dlss<DlssSuperResolutionFeature>, TemporalJitter, MotionVectorPrepass)>();
}

#[cfg(not(feature = "dlss"))]
pub(super) fn enable(_: &mut EntityCommands, _: DlssQuality) {}

#[cfg(not(feature = "dlss"))]
pub(super) fn disable(_: &mut EntityCommands) {}
