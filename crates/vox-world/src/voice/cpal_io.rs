//! Audio devices for the game's voice and for Vox Avatar: finding a microphone or a speaker by
//! the name a player saved, and opening an input stream whatever sample format the device has.
//! Native only; the browser has no voice devices. [`super::capture`] and [`super::playback`]
//! build on it.
//!
//! cpal 0.17 gives each device two names: `description().name()` (the way forward) and the
//! deprecated `name()`. Saved settings may hold either, so a device matches a wanted name if
//! either form contains it.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use vox_voice::pcm;

/// The device's `description()` name, or `None` if the host cannot name it.
fn description_name(d: &cpal::Device) -> Option<String> {
    d.description().ok().map(|desc| desc.name().to_string())
}

/// The device's name, for logs and the status line.
pub fn device_name(d: &cpal::Device) -> String {
    description_name(d).unwrap_or_else(|| "unknown device".into())
}

/// Both name forms of a device, in the order [`name_matches`] checks them.
#[allow(deprecated)]
fn name_forms(d: &cpal::Device) -> [Option<String>; 2] {
    [description_name(d), d.name().ok()]
}

/// Whether `want` is a part of any of `names` (case-insensitive). Pure, so the rule is tested
/// without a device.
fn name_matches(want: &str, names: &[Option<String>]) -> bool {
    let w = want.to_lowercase();
    names
        .iter()
        .flatten()
        .any(|n| n.to_lowercase().contains(&w))
}

/// Whether `want` is a part of either of the device's names.
pub fn device_matches(d: &cpal::Device, want: &str) -> bool {
    name_matches(want, &name_forms(d))
}

/// Names of the input devices this machine has, for a settings menu. Empty if the audio host
/// cannot list them.
pub fn input_names() -> Vec<String> {
    match cpal::default_host().input_devices() {
        Ok(devs) => devs.filter_map(|d| description_name(&d)).collect(),
        Err(e) => {
            crate::note!("[voice] can't list input devices: {e}");
            Vec::new()
        }
    }
}

/// The microphone to open: the default one when `want` is `None`, else the first whose name
/// contains `want`. A name that matches nothing is an error unless `fallback` is set; a
/// player who picked a mic should not get another one without being told.
pub fn find_input(want: Option<&str>, fallback: bool) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    let Some(w) = want else {
        return host
            .default_input_device()
            .ok_or_else(|| "no microphone found".to_string());
    };
    let found = match host.input_devices() {
        Ok(mut devs) => devs.find(|d| device_matches(d, w)),
        Err(_) if fallback => None,
        Err(e) => return Err(format!("can't list microphones: {e}")),
    };
    match found {
        Some(d) => Ok(d),
        None if fallback => host
            .default_input_device()
            .ok_or_else(|| "no microphone found".to_string()),
        // the name the player typed stays out of the message: it is logged, and a bundle may carry the log
        None => Err("the microphone set in your voice settings was not found".to_string()),
    }
}

/// Picks the device to open: `named` if there is one, else the default, with the name it is
/// opened under. Pure, so a fallback's reported name is tested without a device.
fn choose<T>(
    named: Option<T>,
    default: impl FnOnce() -> Option<T>,
    name_of: impl Fn(&T) -> String,
) -> Option<(T, String)> {
    let dev = named.or_else(default)?;
    let name = name_of(&dev);
    Some((dev, name))
}

/// The speaker to open, and the name it is opened under. Falls back to the default speaker when
/// `want` matches nothing, so the status shows which device is really in use.
pub fn find_output(want: Option<&str>) -> Result<(cpal::Device, String), String> {
    let host = cpal::default_host();
    let named = match want {
        Some(w) => host
            .output_devices()
            .ok()
            .and_then(|mut devs| devs.find(|d| device_matches(d, w))),
        None => None,
    };
    choose(named, || host.default_output_device(), device_name)
        .ok_or_else(|| "no output device".to_string())
}

/// `v` as -1..1 from a signed 32-bit sample (WASAPI and ASIO devices may give these).
fn i32_to_f32(v: i32) -> f32 {
    v as f32 / 2147483648.0
}

/// `v` as -1..1 from an unsigned 16-bit sample, whose silence is 32768.
fn u16_to_f32(v: u16) -> f32 {
    (v as f32 - 32768.0) / 32768.0
}

/// Builds an input stream of sample type `T`, converting each block to `f32` first.
fn build_input<T: cpal::SizedSample + Send + 'static>(
    dev: &cpal::Device,
    cfg: &cpal::StreamConfig,
    mut on: impl FnMut(&[f32], u32, usize) + Send + 'static,
    on_err: impl FnMut(cpal::StreamError) + Send + 'static,
    conv: fn(T) -> f32,
    rate: u32,
    ch: usize,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let mut buf: Vec<f32> = Vec::new();
    dev.build_input_stream(
        cfg,
        move |d: &[T], _: &_| {
            buf.clear();
            buf.extend(d.iter().map(|v| conv(*v)));
            on(&buf, rate, ch)
        },
        on_err,
        None,
    )
}

/// Opens `dev` as an input and starts it. `on` gets each block as `f32` samples, with the
/// device's rate and channel count, interleaved, on the audio thread. `on_err` gets stream
/// errors. Returns the running stream with that rate and channel count; drop it to stop.
pub fn open_input(
    dev: &cpal::Device,
    on: impl FnMut(&[f32], u32, usize) + Send + 'static,
    on_err: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<(cpal::Stream, u32, usize), String> {
    let config = dev
        .default_input_config()
        .map_err(|e| format!("can't read the microphone settings: {e}"))?;
    let ch = config.channels() as usize;
    if ch == 0 {
        return Err("the microphone reports no channels".into());
    }
    let rate = config.sample_rate();
    let cfg: cpal::StreamConfig = config.config();
    let open_err = |e: cpal::BuildStreamError| {
        format!(
            "can't open the microphone: {e}. Check that no other app is using it and that \
             this app may use the microphone."
        )
    };
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => build_input::<f32>(dev, &cfg, on, on_err, |v| v, rate, ch),
        cpal::SampleFormat::I16 => {
            build_input::<i16>(dev, &cfg, on, on_err, pcm::i16_to_f32, rate, ch)
        }
        cpal::SampleFormat::I32 => build_input::<i32>(dev, &cfg, on, on_err, i32_to_f32, rate, ch),
        cpal::SampleFormat::U16 => build_input::<u16>(dev, &cfg, on, on_err, u16_to_f32, rate, ch),
        other => return Err(format!("unsupported microphone format {other:?}")),
    }
    .map_err(open_err)?;
    stream
        .play()
        .map_err(|e| format!("can't start the microphone: {e}"))?;
    Ok((stream, rate, ch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(a: &str, b: Option<&str>) -> [Option<String>; 2] {
        [Some(a.to_string()), b.map(str::to_string)]
    }

    #[test]
    fn a_wanted_name_matches_either_form_case_insensitively() {
        let both = names("Speakers (Realtek)", Some("CABLE Input (VB-Audio)"));
        assert!(name_matches("cable", &both), "the deprecated form matches");
        assert!(
            name_matches("SPEAKERS", &both),
            "the description form matches"
        );
        assert!(!name_matches("headset", &both));
        // a device whose deprecated name is missing still matches by the other form
        assert!(name_matches("speakers", &names("Speakers", None)));
        assert!(
            name_matches("", &both),
            "an empty name matches the first device, as before"
        );
        let neither = [None, None];
        assert!(!name_matches("cable", &neither));
    }

    #[test]
    fn choose_reports_the_device_it_really_opened() {
        // the named device is used, under its own name
        let named = choose(
            Some("cable".to_string()),
            || Some("speakers".into()),
            |n| n.clone(),
        );
        assert_eq!(named, Some(("cable".to_string(), "cable".to_string())));
        // nothing named: the default, and the status shows the default's name
        let fell_back = choose(None, || Some("speakers".to_string()), |n| n.clone());
        assert_eq!(
            fell_back,
            Some(("speakers".to_string(), "speakers".to_string()))
        );
        // no device at all
        assert_eq!(choose::<String>(None, || None, |n| n.clone()), None);
    }

    #[test]
    fn i32_maps_to_unit_range() {
        assert_eq!(i32_to_f32(0), 0.0);
        assert_eq!(i32_to_f32(i32::MIN), -1.0);
        assert!((i32_to_f32(i32::MAX) - 1.0).abs() < 1e-6);
        assert_eq!(i32_to_f32(1 << 30), 0.5);
    }

    #[test]
    fn u16_is_centred_on_32768() {
        assert_eq!(u16_to_f32(32768), 0.0);
        assert_eq!(u16_to_f32(0), -1.0);
        assert!((u16_to_f32(u16::MAX) - 1.0).abs() < 1e-4);
        assert_eq!(u16_to_f32(16384), -0.5);
    }
}
