//! The sound of the biome you're in (`docs/design/biomes.md`, *Sound*): birds in the forest,
//! crickets in the meadow, wind over the desert and the tundra, frogs in the swamp, a fire's
//! crackle in the ash wastes, waves at the beach and the sea, nothing in space.
//!
//! Each biome names a loop (`data/biomes.json`, `sound`), a real CC0 recording in
//! `assets/sounds/ambience/` (credits in `assets/sounds/README.md`), trimmed into a seamless loop
//! and levelled. The same nine samples round the camera that blend the biome's look
//! ([`crate::biomes`]) weigh the sounds, so walking out of a forest the birds fade as the wind
//! comes up. Under water everything but the waves is muffled to a murmur.
//!
//! The loops are WAV, read by the project's one hardened WAV reader (`vox_voice::wav`) into
//! an asset that plays forever through Bevy's audio (which, as built here, decodes only Ogg),
//! on the desktop and in the browser alike. With no sound device the game goes on silently.

use std::sync::Arc;

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    audio::{AddAudioSource, AudioSinkPlayback, ChannelCount, Decodable, Sample, SampleRate, Source, Volume},
    prelude::*,
    reflect::TypePath,
};
use vox_core::biome;

use crate::client::WorldClient;

/// The loudest an ambience plays (it's a background, under voices and effects).
const LOUD: f32 = 0.45;
/// How quickly volumes follow the blend, per second.
const FADE: f32 = 0.8;
/// Under water, everything but the waves plays at this share.
const MUFFLED: f32 = 0.15;

/// A looping recording, as mono samples.
#[derive(Asset, TypePath, Clone)]
pub struct Loop {
    rate: u32,
    samples: Arc<[f32]>,
}

/// Plays a [`Loop`] round and round.
pub struct Looping {
    rate: SampleRate,
    samples: Arc<[f32]>,
    at: usize,
}

impl Iterator for Looping {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        if self.samples.is_empty() {
            return None;
        }
        let s = self.samples[self.at];
        self.at = (self.at + 1) % self.samples.len();
        Some(s as Sample)
    }
}

impl Source for Looping {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::MIN
    }
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

impl Decodable for Loop {
    type Decoder = Looping;
    fn decoder(&self) -> Looping {
        Looping { rate: SampleRate::new(self.rate.max(1)).unwrap_or(SampleRate::MIN), samples: self.samples.clone(), at: 0 }
    }
}

/// Reads `.wav` files as [`Loop`]s (Bevy's own audio loader takes only Ogg here).
#[derive(Default, TypePath)]
pub struct LoopLoader;

impl AssetLoader for LoopLoader {
    type Asset = Loop;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, reader: &mut dyn Reader, _: &(), _: &mut LoadContext<'_>) -> Result<Loop, std::io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let (rate, samples) = vox_voice::wav::decode_wav_mono(&bytes).map_err(std::io::Error::other)?;
        // a background loop: no more than a minute of it is kept
        let keep = samples.len().min(rate as usize * 60);
        Ok(Loop { rate, samples: samples[..keep].into() })
    }

    fn extensions(&self) -> &[&str] {
        &["wav"]
    }
}

/// The weight of each biome's sound round the camera (out of 1), from the same nine samples
/// as the look.
pub fn weights(src: &biome::Lookup, x: i32, z: i32, ground: impl Fn(i32, i32) -> i32) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    let mut total = 0.0;
    for i in -1..=1 {
        for j in -1..=1 {
            let (sx, sz) = (x.saturating_add(i * 64), z.saturating_add(j * 64));
            let k = if i == 0 && j == 0 { 4.0 } else { 1.0 };
            total += k;
            if let Some(name) = src.at(sx, sz, ground(sx, sz)).and_then(|b| biome::table().get(b).sound.as_ref()) {
                match out.iter_mut().find(|(n, _)| n == name) {
                    Some((_, w)) => *w += k,
                    None => out.push((name.clone(), k)),
                }
            }
        }
    }
    for (_, w) in &mut out {
        *w /= total;
    }
    out
}

/// One playing loop.
struct Playing {
    name: String,
    entity: Entity,
    volume: f32,
}

#[derive(Resource, Default)]
pub struct Ambience {
    playing: Vec<Playing>,
}

/// Every frame in a world: weigh the sounds round you and fade each loop towards its weight.
pub fn update(
    mut amb: ResMut<Ambience>,
    w: Res<WorldClient>,
    time: Res<Time>,
    cams: Query<&Transform, With<crate::WorldCamera>>,
    assets: Res<AssetServer>,
    mut sinks: Query<&mut AudioSink>,
    mut commands: Commands,
) {
    let mut target: Vec<(String, f32)> = if w.active() && w.biomes.any() {
        let [x, _, z] = w.body.pos.map(|v| v.floor() as i32);
        let src = &w.biomes;
        weights(src, x, z, |sx, sz| src.height(sx, sz).unwrap_or(vox_core::terrain::SEA + 40))
    } else {
        Vec::new()
    };
    // under water: only the sea's own sound comes through clearly
    let under = cams.single().ok().is_some_and(|t| {
        let e = (t.translation / w.block_size()).floor();
        let b = w.view.get([e.x as i32, e.y as i32, e.z as i32]);
        b != 0 && w.is_liquid(b) && w.block_name(b) == "water"
    });
    if under {
        for (n, v) in &mut target {
            if n != "waves" {
                *v *= MUFFLED;
            }
        }
    }
    let k = (time.delta_secs() * FADE).min(1.0);
    // start the loops newly wanted (silent, fading in)
    for (name, _) in &target {
        if !amb.playing.iter().any(|p| &p.name == name) {
            let handle: Handle<Loop> = assets.load(format!("sounds/ambience/{name}.wav"));
            let entity = commands.spawn((AudioPlayer(handle), PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)), Name::new(format!("ambience {name}")))).id();
            crate::note!("[ambience] {name}");
            amb.playing.push(Playing { name: name.clone(), entity, volume: 0.0 });
        }
    }
    // fade each towards its weight; stop the ones that have faded out
    amb.playing.retain_mut(|p| {
        let want = target.iter().find(|(n, _)| *n == p.name).map_or(0.0, |(_, v)| *v) * LOUD;
        p.volume += (want - p.volume) * k;
        if let Ok(mut sink) = sinks.get_mut(p.entity) {
            sink.set_volume(Volume::Linear(p.volume));
        }
        let gone = want == 0.0 && p.volume < 0.002;
        if gone {
            commands.entity(p.entity).try_despawn();
        }
        !gone
    });
}

pub struct AmbiencePlugin;

impl Plugin for AmbiencePlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<Loop>()
            .init_asset_loader::<LoopLoader>()
            .add_audio_source::<Loop>()
            .init_resource::<Ambience>()
            .add_systems(Update, update.after(crate::biomes::update));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_a_biome_names_is_there() {
        let dir = crate::files::base().join("assets/sounds/ambience");
        for b in &biome::table().biomes {
            if let Some(s) = &b.sound {
                let bytes = std::fs::read(dir.join(format!("{s}.wav"))).unwrap_or_else(|e| panic!("{}: {s}.wav: {e}", b.id));
                let (rate, samples) = vox_voice::wav::decode_wav_mono(&bytes).unwrap();
                assert!(rate >= 8000 && samples.len() > rate as usize, "{s}: a second or more");
            }
        }
    }

    #[test]
    fn one_biome_is_all_its_own_sound_and_space_is_silent() {
        let t = biome::table();
        let one = |n: &str| biome::Lookup { source: Some(biome::Source::One(t.id(n).unwrap())), paint: vec![] };
        let w = weights(&one("forest"), 0, 0, |_, _| 40);
        assert_eq!(w, vec![("birds".to_string(), 1.0)]);
        assert!(weights(&one("space"), 0, 0, |_, _| 40).is_empty());
    }

    #[test]
    fn a_loop_goes_round() {
        let l = Loop { rate: 8000, samples: vec![0.1, 0.2, 0.3].into() };
        let got: Vec<f32> = l.decoder().take(7).map(|s| s as f32).collect();
        assert_eq!(got, vec![0.1, 0.2, 0.3, 0.1, 0.2, 0.3, 0.1]);
    }
}
