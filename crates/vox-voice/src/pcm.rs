//! Sample helpers that the chat's packets, the WAV reader and the lip-sync analysis all need. Each
//! function is the expression that was written inline in one or more places before. The tests
//! hold the old form and check the same bits, so a caller that moves over gives the same output.
//!
//! Only `core` and `std` are used, so this builds for wasm32 with the rest of the crate.

/// The mean of one frame's samples: the mono value of a frame of interleaved audio. An empty
/// slice gives 0 (the plain sum over the length would be NaN).
pub fn mean(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    frame.iter().sum::<f32>() / frame.len() as f32
}

/// Averages each frame of interleaved samples into one mono sample. A partial last frame is
/// dropped, and `ch == 0` gives nothing. `out` is cleared first.
pub fn downmix(interleaved: &[f32], ch: usize, out: &mut Vec<f32>) {
    out.clear();
    if ch == 0 {
        return;
    }
    out.extend(interleaved.chunks_exact(ch).map(mean));
}

/// The root mean square of a block of samples: its level as a linear amplitude. An empty slice
/// gives 0.
pub fn rms(s: &[f32]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
}

/// An amplitude as decibels, floored at 1e-5 (-100 dB) so silence is a finite number.
pub fn level_db(amp: f32) -> f32 {
    20.0 * amp.max(1e-5).log10()
}

/// A signed 16-bit sample as -1..1. Dividing by 32768 keeps -32768 at exactly -1.
pub fn i16_to_f32(v: i16) -> f32 {
    f32::from(v) / 32768.0
}

/// A -1..1 sample as signed 16-bit for the wire and the speakers: clamped, scaled by 32767 and
/// truncated, as the packetizer always did. NaN gives 0.
pub fn f32_to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// The same scale as [`f32_to_i16`], but rounded to the nearest step. The WAV writer uses this one
/// so its files keep the bytes they had; the wire and the speakers keep the truncating one, so
/// their packets keep theirs. Do not merge the two.
pub fn f32_to_i16_round(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples to check each form on: silence, a tone, hiss, the extremes of i16, values past
    /// ±1.0, NaN, infinities and tiny values.
    fn spread() -> Vec<f32> {
        let mut v = vec![0.0, -0.0];
        for i in 0..400 {
            let t = i as f32 / 16_000.0;
            v.push(0.55 * (t * 220.0 * std::f32::consts::TAU).sin());
        }
        // xorshift32 hiss, the way the old test helpers made it
        let mut s = 22222u32;
        for _ in 0..200 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            v.push(s as f32 / u32::MAX as f32 * 2.0 - 1.0);
        }
        v.extend([
            -1.0,
            1.0,
            -32768.0 / 32768.0,
            32767.0 / 32768.0,
            1.5,
            -2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1e-7,
            -1e-7,
            0.5 / 32767.0,
        ]);
        v
    }

    fn same_bits(a: f32, b: f32) {
        assert_eq!(a.to_bits(), b.to_bits(), "{a} vs {b}");
    }

    #[test]
    fn mean_matches_the_old_frame_average() {
        for frame in spread().chunks(2) {
            let old = frame.iter().sum::<f32>() / frame.len() as f32;
            same_bits(mean(frame), old);
        }
        assert_eq!(mean(&[]), 0.0);
    }

    #[test]
    fn downmix_averages_each_frame() {
        let mut out = Vec::new();
        downmix(&[0.2, 0.4, -1.0, 1.0], 2, &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[0] - 0.3).abs() < 1e-6);
        assert!(out[1].abs() < 1e-6);
    }

    #[test]
    fn downmix_matches_the_old_inline_average() {
        let x = spread();
        for ch in 1..=4 {
            let mut out = Vec::new();
            downmix(&x, ch, &mut out);
            let old: Vec<f32> = x
                .chunks_exact(ch)
                .map(|fr| fr.iter().sum::<f32>() / ch as f32)
                .collect();
            assert_eq!(out.len(), old.len());
            for (a, b) in out.iter().zip(&old) {
                same_bits(*a, *b);
            }
        }
    }

    #[test]
    fn downmix_mono_is_a_copy_and_zero_channels_is_empty() {
        let mut out = Vec::new();
        downmix(&[0.5, -0.5], 1, &mut out);
        assert_eq!(out, vec![0.5, -0.5]);
        downmix(&[0.5, -0.5], 0, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn downmix_drops_a_partial_frame() {
        let mut out = Vec::new();
        downmix(&[1.0, 1.0, 1.0], 2, &mut out);
        assert_eq!(out, vec![1.0]);
    }

    #[test]
    fn rms_matches_the_packetizer_formula() {
        // the packetizer always passes a chunk of PACKET samples, so the divisor is its length
        for chunk in spread().chunks(320) {
            let old = (chunk.iter().map(|v| v * v).sum::<f32>() / chunk.len() as f32).sqrt();
            same_bits(rms(chunk), old);
        }
        // squares 0.25 + 0.25 + 0.25, over 3, root: exactly 0.5
        assert_eq!(rms(&[0.5, -0.5, 0.5]), 0.5);
        assert_eq!(rms(&[]), 0.0);
    }

    #[test]
    fn level_db_matches_the_envelope_formula() {
        let mut amps = spread();
        amps.extend([0.0, 1e-5, 1e-9, 0.1, 1.0, 10.0]);
        for a in amps {
            same_bits(level_db(a), 20.0 * a.max(1e-5).log10());
        }
        same_bits(level_db(0.0), -100.0);
        same_bits(level_db(f32::NAN), -100.0);
    }

    #[test]
    fn i16_to_f32_matches_the_old_divide() {
        for v in [i16::MIN, i16::MIN + 1, -1, 0, 1, 16384, i16::MAX - 1, i16::MAX] {
            same_bits(i16_to_f32(v), v as f32 / 32768.0);
        }
        assert_eq!(i16_to_f32(i16::MIN), -1.0);
    }

    #[test]
    fn f32_to_i16_matches_the_packetizer_clamp_and_truncate() {
        for v in spread() {
            let old = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
            assert_eq!(f32_to_i16(v), old, "input {v}");
        }
        assert_eq!(f32_to_i16(f32::NAN), 0);
        assert_eq!(f32_to_i16(2.0), 32767);
        assert_eq!(f32_to_i16(-2.0), -32767);
    }

    #[test]
    fn f32_to_i16_round_matches_the_wav_writer() {
        for v in spread() {
            let old = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            assert_eq!(f32_to_i16_round(v), old, "input {v}");
        }
    }

    #[test]
    fn truncate_and_round_differ_only_between_steps() {
        // 0.5 steps: truncation goes down, rounding goes to the nearest step
        assert_eq!(f32_to_i16(0.75 / 32767.0), 0);
        assert_eq!(f32_to_i16_round(0.75 / 32767.0), 1);
    }

    #[test]
    fn the_old_unclamped_speaker_cast_differs_only_past_minus_one() {
        // the speaker streams used a bare `as i16`: identical inside -1..1, saturating past it
        for v in spread() {
            if (-1.0..=1.0).contains(&v) {
                assert_eq!(f32_to_i16(v), (v * 32767.0) as i16);
            }
        }
        assert_eq!(f32_to_i16(-1.0), -32767);
        assert_eq!((-32767.0f32) as i16, -32767);
        assert_eq!((-1.5f32 * 32767.0) as i16, i16::MIN);
    }
}
