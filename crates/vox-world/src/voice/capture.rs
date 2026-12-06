//! The microphone, as packets: opens an input device, brings its sound to 16 kHz mono, and
//! queues the packets the [`Packetizer`] cuts from it until the game drains them.
//!
//! The stream lives on its own thread ([`super::device`]). cpal streams are not `Send` on every
//! platform, and the game keeps a [`Capture`] as a resource, so the thread owns the stream and
//! the resource only holds shared state and a stop flag. Nothing opens at module load:
//! [`Capture::start`] is called only when voice is switched on, and returns at once.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use vox_voice::{Uplink, downmix};
use vox_voice::{Packet, Packetizer};

use super::cpal_io::{self, device_name, find_input, open_input};
use super::device::{self, Slot, Status};

/// Most packets handed out per [`Capture::drain`] call (about 2 s of speech).
const DRAIN_MAX: usize = 100;
/// Packets kept while nobody drains; the oldest go first (about 10 s of speech).
const QUEUE_MAX: usize = 500;
/// Gain is clamped to this range; a louder mic can clip, a boost past 4x is noise.
const GAIN_MAX: f32 = 4.0;

/// State shared between the stream thread and the game.
struct Shared {
    packer: Mutex<Packetizer>,
    queue: Mutex<VecDeque<Packet>>,
    /// `f32` bits, so the game can change it while the stream runs
    gain: AtomicU32,
}

/// Your microphone as packets. Dropping it stops the stream within about 100 ms.
pub struct Capture {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    slot: Slot,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Names of the input devices this machine has. Empty if the audio host cannot list them.
pub fn input_devices() -> Vec<String> {
    cpal_io::input_names()
}

/// Multiplies samples by `gain`, clamped to `0..=GAIN_MAX`. A non-finite gain counts as 1.
fn clamp_gain(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.clamp(0.0, GAIN_MAX)
    } else {
        1.0
    }
}

/// Everything the audio callback needs; it is moved into the callback, so nothing locks for it.
struct Feed {
    up: Uplink,
    mono: Vec<f32>,
    pk: Vec<Packet>,
}

impl Feed {
    /// One block of device audio: mono, gain, 16 kHz, packets, queue.
    fn push(&mut self, shared: &Shared, interleaved: &[f32], rate: u32, ch: usize) {
        downmix(interleaved, ch, &mut self.mono);
        let gain = clamp_gain(f32::from_bits(shared.gain.load(Ordering::Relaxed)));
        if gain != 1.0 {
            self.mono.iter_mut().for_each(|v| *v *= gain);
        }
        self.pk.clear();
        self.up
            .push(&self.mono, rate, &mut lock(&shared.packer), &mut self.pk);
        if self.pk.is_empty() {
            return;
        }
        let mut q = lock(&shared.queue);
        q.extend(self.pk.drain(..));
        while q.len() > QUEUE_MAX {
            q.pop_front();
        }
    }
}

/// Opens the microphone on the calling thread (the device thread). A named mic that matches
/// nothing is an error (`fallback: false`): see [`find_input`].
fn open(shared: Arc<Shared>, want: Option<String>) -> Result<(cpal::Stream, String), String> {
    let device = find_input(want.as_deref(), false)?;
    let name = device_name(&device);
    let mut feed = Feed {
        up: Uplink::new(),
        mono: Vec::new(),
        pk: Vec::new(),
    };
    let err = |e: cpal::StreamError| crate::note!("[voice] microphone error: {e}");
    let (stream, _rate, _ch) = open_input(
        &device,
        move |d, rate, ch| feed.push(&shared, d, rate, ch),
        err,
    )?;
    Ok((stream, name))
}

impl Capture {
    /// Starts opening the microphone named `device` (a part of its name), or the default one.
    /// Returns at once: [`Self::status`] says when it is open, or why it couldn't be.
    pub fn start(device: Option<&str>) -> Result<Capture, String> {
        let shared = Arc::new(Shared {
            packer: Mutex::new(Packetizer::new()),
            queue: Mutex::new(VecDeque::new()),
            gain: AtomicU32::new(1.0f32.to_bits()),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let (s, want) = (shared.clone(), device.map(str::to_string));
        let slot = device::spawn("voice-in", stop.clone(), move || open(s, want))?;
        Ok(Capture { shared, stop, slot })
    }

    /// Opening, open (with the device's name), or failed.
    pub fn status(&self) -> Status {
        self.slot.status()
    }

    /// Sets push to talk (see [`Packetizer::set_ptt`]), then returns up to 100 packets made since
    /// the last call, oldest first.
    pub fn drain(&self, ptt: Option<bool>) -> Vec<Packet> {
        lock(&self.shared.packer).set_ptt(ptt);
        let mut q = lock(&self.shared.queue);
        let n = q.len().min(DRAIN_MAX);
        q.drain(..n).collect()
    }

    /// Scales the mic before it is packed. 1.0 is unchanged; the range is `0..=4`.
    pub fn set_gain(&self, gain: f32) {
        self.shared
            .gain
            .store(clamp_gain(gain).to_bits(), Ordering::Relaxed);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_is_clamped_and_non_finite_means_unity() {
        assert_eq!(clamp_gain(1.0), 1.0);
        assert_eq!(clamp_gain(-2.0), 0.0);
        assert_eq!(clamp_gain(10.0), GAIN_MAX);
        assert_eq!(clamp_gain(f32::NAN), 1.0);
        assert_eq!(clamp_gain(f32::INFINITY), 1.0);
    }

    #[test]
    fn gain_round_trips_through_the_atomic() {
        let shared = Shared {
            packer: Mutex::new(Packetizer::new()),
            queue: Mutex::new(VecDeque::new()),
            gain: AtomicU32::new(1.0f32.to_bits()),
        };
        shared
            .gain
            .store(clamp_gain(2.5).to_bits(), Ordering::Relaxed);
        assert_eq!(f32::from_bits(shared.gain.load(Ordering::Relaxed)), 2.5);
    }
}
