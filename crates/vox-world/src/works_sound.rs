//! The sound of working blocks: a door, gate or trapdoor opening or shutting, a lever flipped, a
//! button or a plate pressed (`docs/design/controls-and-hud.md`, the working blocks).
//!
//! `receive.rs` looks at each applied edit: when a cell changes from one variant to another of the
//! same base in the same family, [`WorksSounds::note`] queues the sound its new state makes. Each
//! frame [`play`] takes what is queued and plays the nearest sounds that are within [`RANGE`] of the
//! camera: at most [`MAX_PER_FRAME`], each a little quieter the further off it is. Sounds beyond
//! that are dropped, not kept: a click that is a second late is not worth playing.
//!
//! The recordings are real CC0 clips in `assets/sounds/` (credits in its README). They are WAV, and
//! Bevy's audio here decodes only Ogg, so [`ClipLoader`] reads them the way `ambience.rs` reads its
//! loops, but plays them once.

use std::{sync::Arc, time::Duration};

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    audio::{AddAudioSource, ChannelCount, Decodable, Sample, SampleRate, Source, Volume},
    prelude::*,
    reflect::TypePath,
};
use vox_core::world::Cell;

use crate::{blocks::Palette, client::WorldClient};

/// How far from the camera a working block's sound is heard, in blocks (a block is a quarter
/// metre, so this is 6 m).
const RANGE: f32 = 24.0;
/// The most sounds started in one frame; the nearest ones are played.
pub const MAX_PER_FRAME: usize = 8;
/// The loudest a working block's sound plays, before the distance takes some off.
const LOUD: f32 = 0.7;

/// A short recording, as mono samples, played once.
#[derive(Asset, TypePath, Clone)]
pub struct Clip {
    rate: u32,
    samples: Arc<[f32]>,
}

/// Plays a [`Clip`] once, then ends.
pub struct Once {
    rate: u32,
    samples: Arc<[f32]>,
    at: usize,
}

impl Iterator for Once {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let s = *self.samples.get(self.at)?;
        self.at += 1;
        Some(s as Sample)
    }
}

impl Source for Once {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::MIN
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.rate.max(1)).unwrap_or(SampleRate::MIN)
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.samples.len() as f64 / self.rate.max(1) as f64))
    }
}

impl Decodable for Clip {
    type Decoder = Once;
    fn decoder(&self) -> Once {
        Once { rate: self.rate, samples: self.samples.clone(), at: 0 }
    }
}

/// A `.wav` file's bytes as a [`Clip`], as [`ClipLoader`] reads them (public for tests that check
/// a sound decodes before it ships: issue #83).
pub fn clip_from_wav(bytes: &[u8]) -> Result<Clip, String> {
    let (rate, samples) = vox_voice::wav::decode_wav_mono(bytes).map_err(|e| e.to_string())?;
    Ok(Clip { rate, samples: samples.into() })
}

/// Reads `.wav` files as [`Clip`]s. The asset type picks this loader over the ambience's loop
/// loader, which reads the same extension.
#[derive(Default, TypePath)]
pub struct ClipLoader;

impl AssetLoader for ClipLoader {
    type Asset = Clip;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, reader: &mut dyn Reader, _: &(), _: &mut LoadContext<'_>) -> Result<Clip, std::io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        clip_from_wav(&bytes).map_err(std::io::Error::other)
    }

    fn extensions(&self) -> &[&str] {
        &["wav"]
    }
}

/// The toggles queued this frame, as (cell, sound under assets/).
#[derive(Resource, Default)]
pub struct WorksSounds {
    queue: Vec<(Cell, &'static str)>,
}

impl WorksSounds {
    /// A cell changed from `old` to `new` (block ids as the server numbers them): queue the sound
    /// of the new state, if the change is a toggle that makes one.
    pub fn note(&mut self, pal: &Palette, cell: Cell, old: u16, new: u16) {
        if let Some(sound) = toggle_sound(pal, old, new) {
            self.queue.push((cell, sound));
        }
    }
}

/// The sound a change from `old` to `new` makes, or None. A toggle is a change between two variants
/// of one base in one family (`BlockDef::work`): a door's open and shut, a lever's on and off. Placing
/// or breaking a block is not one, and neither is a change into a state with no sound.
pub fn toggle_sound(pal: &Palette, old: u16, new: u16) -> Option<&'static str> {
    if old == new {
        return None;
    }
    let a = pal.def(old)?.work.as_ref()?;
    let b = pal.def(new)?.work.as_ref()?;
    if a.base == b.base && a.family == b.family { b.sound } else { None }
}

/// The sounds to start for these queued toggles, heard from `at` (in blocks): the ones within
/// [`RANGE`], nearest first, at most [`MAX_PER_FRAME`], each with the volume that falls off with
/// its distance.
pub fn pick(queued: &[(Cell, &'static str)], at: [f32; 3]) -> Vec<(&'static str, f32)> {
    let mut near: Vec<(f32, &'static str)> = queued
        .iter()
        .filter_map(|&(c, sound)| {
            // a block's sound comes from its middle
            let d = [c[0] as f32 + 0.5 - at[0], c[1] as f32 + 0.5 - at[1], c[2] as f32 + 0.5 - at[2]];
            let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            (dist <= RANGE).then_some((dist, sound))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_PER_FRAME);
    near.into_iter().map(|(dist, sound)| (sound, LOUD * (1.0 - dist / RANGE))).collect()
}

/// Every frame: take the queued toggles and start the nearest ones (see [`pick`]). What is left
/// over is dropped.
pub fn play(mut sounds: ResMut<WorksSounds>, w: Res<WorldClient>, cams: Query<&Transform, With<crate::WorldCamera>>, assets: Res<AssetServer>, mut commands: Commands) {
    let queued = std::mem::take(&mut sounds.queue);
    if queued.is_empty() {
        return;
    }
    let Ok(cam) = cams.single() else { return };
    let at = (cam.translation / w.block_size()).to_array();
    for (sound, volume) in pick(&queued, at) {
        let handle: Handle<Clip> = assets.load(sound);
        commands.spawn((AudioPlayer(handle), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)), Name::new(format!("works {sound}"))));
    }
}

pub struct WorksSoundPlugin;

/// The [`Clip`] asset, its `.wav` loader and its audio source, on their own so the desktop intro
/// (which may run without [`WorksSoundPlugin`]) plays its cues the same way. Bevy's own
/// `AudioSource` must never be handed a `.wav`: this build decodes only Ogg there, and Bevy
/// unwraps the decode error, which crashed every desktop start (issue #83).
pub struct ClipPlugin;

impl Plugin for ClipPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<Clip>().init_asset_loader::<ClipLoader>().add_audio_source::<Clip>();
    }
}

impl Plugin for WorksSoundPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ClipPlugin>() {
            app.add_plugins(ClipPlugin);
        }
        app.init_resource::<WorksSounds>().add_systems(Update, play);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Palette {
        Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
    }

    /// Two states of one block of a family: a variant and another of the same base, the second
    /// one named `pressed` when `pressed` is set (buttons and plates), else the first found.
    fn pair(pal: &Palette, family: &str, pressed: bool) -> (u16, u16) {
        let is_pressed = |d: &crate::blocks::BlockDef| d.name.ends_with("pressed");
        let a = pal.defs.iter().find(|d| d.work.as_ref().is_some_and(|w| w.family == family) && (!pressed || !is_pressed(d))).expect("a variant of that family");
        let base = &a.work.as_ref().unwrap().base;
        let b = pal
            .defs
            .iter()
            .find(|d| d.name != a.name && d.work.as_ref().is_some_and(|w| w.family == family && &w.base == base) && (!pressed || is_pressed(d)))
            .expect("its other state");
        (pal.id(&a.name).unwrap(), pal.id(&b.name).unwrap())
    }

    #[test]
    fn a_toggle_queues_its_sound() {
        let pal = palette();
        let (shut, open) = pair(&pal, "door", false);
        assert_eq!(toggle_sound(&pal, shut, open), Some("sounds/door_creak.wav"));
        assert_eq!(toggle_sound(&pal, open, shut), Some("sounds/door_creak.wav"));
        let (off, on) = pair(&pal, "lever", false);
        assert_eq!(toggle_sound(&pal, off, on), Some("sounds/lever_click.wav"));
        // a button or plate: the click or thud is for going down, and coming back up is silent
        let (up, down) = pair(&pal, "button", true);
        assert_eq!(toggle_sound(&pal, up, down), Some("sounds/button_click.wav"));
        assert_eq!(toggle_sound(&pal, down, up), None);
        let (up, down) = pair(&pal, "plate", true);
        assert_eq!(toggle_sound(&pal, up, down), Some("sounds/thud.wav"));
        assert_eq!(toggle_sound(&pal, down, up), None);
    }

    #[test]
    fn placing_a_block_queues_nothing() {
        let pal = palette();
        let stone = pal.id("stone").unwrap();
        let (shut, _) = pair(&pal, "door", false);
        assert_eq!(toggle_sound(&pal, 0, stone), None, "placing stone");
        assert_eq!(toggle_sound(&pal, stone, 0), None, "breaking stone");
        assert_eq!(toggle_sound(&pal, stone, shut), None, "a door replacing stone is not a toggle");
        assert_eq!(toggle_sound(&pal, shut, shut), None, "no change");
        let mut q = WorksSounds::default();
        q.note(&pal, [0, 0, 0], 0, stone);
        assert!(q.queue.is_empty());
    }

    #[test]
    fn a_grid_of_doors_plays_at_most_eight_a_frame() {
        let pal = palette();
        let (shut, open) = pair(&pal, "door", false);
        let mut q = WorksSounds::default();
        // 32 doors in a row, each toggled once
        for i in 0..32 {
            q.note(&pal, [i, 0, 0], shut, open);
        }
        assert_eq!(q.queue.len(), 32);
        let played = pick(&q.queue, [0.0, 0.0, 0.0]);
        assert_eq!(played.len(), MAX_PER_FRAME);
        assert!(played.iter().all(|(s, _)| *s == "sounds/door_creak.wav"));
        // the nearest one is the loudest
        assert!(played[0].1 > played[MAX_PER_FRAME - 1].1);
    }

    #[test]
    fn a_sound_out_of_range_is_not_played() {
        let far = [([100, 0, 0], "sounds/lever_click.wav")];
        assert!(pick(&far, [0.0, 0.0, 0.0]).is_empty());
        let near = [([10, 0, 0], "sounds/lever_click.wav")];
        let got = pick(&near, [0.0, 0.0, 0.0]);
        assert_eq!(got.len(), 1);
        assert!(got[0].1 > 0.0 && got[0].1 < LOUD, "quieter than full at {}", got[0].1);
    }

    /// The four recordings the toggles name must be there and decode with the loader's reader. A
    /// bad or missing file would otherwise show only at run time, as silence.
    #[test]
    fn every_recording_the_toggles_name_decodes() {
        let dir = crate::files::base().join("assets");
        for sound in ["sounds/door_creak.wav", "sounds/lever_click.wav", "sounds/button_click.wav", "sounds/thud.wav"] {
            let bytes = std::fs::read(dir.join(sound)).unwrap_or_else(|e| panic!("{sound}: {e}"));
            let (rate, samples) = vox_voice::wav::decode_wav_mono(&bytes).unwrap_or_else(|e| panic!("{sound}: {e}"));
            let secs = samples.len() as f64 / rate.max(1) as f64;
            assert!(rate >= 8000, "{sound}: a rate of {rate}");
            // ESC-50 clips are five seconds at most, and these are trimmed from them
            assert!(secs > 0.0 && secs <= 5.0, "{sound}: {secs:.2} s");
        }
    }
}
