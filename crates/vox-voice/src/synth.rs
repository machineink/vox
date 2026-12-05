//! Test signals that the tests of several modules (and of `vox_avatar`) share: a voice-ish tone
//! and a deterministic noise. They are `pub` so another crate's tests can use them, and hidden
//! from the docs. Only `core` and `std` are used.

/// A voice-ish mix at `rate` Hz, `n` samples long: a 220 Hz tone that rises and falls, and a
/// 1.1 kHz tone. As the microphone would deliver it, so the codecs can be tried on it.
#[doc(hidden)]
pub fn voice_tone(n: usize, rate: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            // a voice-ish mix: 220 Hz and 1.1 kHz, rising and falling
            0.4 * (t * 220.0 * std::f32::consts::TAU).sin() * (t * 3.0).sin().abs()
                + 0.15 * (t * 1100.0 * std::f32::consts::TAU).sin()
        })
        .collect()
}

/// A xorshift32 generator. A fixed seed gives the same run every time, so a test does not depend
/// on luck. The state must never be 0 (it would stay 0), so `new` maps a seed of 0 to 1.
#[doc(hidden)]
pub struct Xorshift32 {
    s: u32,
}

impl Xorshift32 {
    /// A generator from `seed` (0 is taken as 1).
    pub fn new(seed: u32) -> Self {
        Self { s: seed.max(1) }
    }

    /// The next value, as a float in 0..1 (the whole `u32` range scaled to `[0, 1]`).
    pub fn unit(&mut self) -> f32 {
        self.s ^= self.s << 13;
        self.s ^= self.s >> 17;
        self.s ^= self.s << 5;
        self.s as f32 / u32::MAX as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form that was copied into `adpcm`, `resample` and `uplink` before this module.
    fn old_tone(n: usize, rate: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / rate;
                0.4 * (t * 220.0 * std::f32::consts::TAU).sin() * (t * 3.0).sin().abs()
                    + 0.15 * (t * 1100.0 * std::f32::consts::TAU).sin()
            })
            .collect()
    }

    /// The loop that was copied into `packet::offset_hiss` before this module (seed 11, and
    /// the others the same way).
    fn old_hiss(n: usize, seed: u32) -> Vec<f32> {
        let mut s = seed.max(1);
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                s as f32 / u32::MAX as f32
            })
            .collect()
    }

    #[test]
    fn voice_tone_is_the_old_copies_bit_for_bit() {
        for (n, rate) in [
            (0, 16_000.0),
            (1, 16_000.0),
            (9_600, 48_000.0),
            (16_000, 16_000.0),
        ] {
            let a = voice_tone(n, rate);
            let b = old_tone(n, rate);
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.to_bits(), y.to_bits(), "n {n} rate {rate}");
            }
        }
    }

    #[test]
    fn xorshift_is_the_old_loop_bit_for_bit() {
        for seed in [0u32, 1, 11, 22222, 99, u32::MAX] {
            let mut g = Xorshift32::new(seed);
            let a: Vec<f32> = (0..500).map(|_| g.unit()).collect();
            let b = old_hiss(500, seed);
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.to_bits(), y.to_bits(), "seed {seed}");
            }
        }
    }

    #[test]
    fn xorshift_seed_zero_is_one() {
        let mut zero = Xorshift32::new(0);
        let mut one = Xorshift32::new(1);
        for _ in 0..100 {
            assert_eq!(zero.unit().to_bits(), one.unit().to_bits());
        }
    }

    #[test]
    fn xorshift_stays_in_the_unit_range() {
        let mut g = Xorshift32::new(7);
        for _ in 0..10_000 {
            let v = g.unit();
            assert!((0.0..=1.0).contains(&v), "{v}");
        }
    }
}
