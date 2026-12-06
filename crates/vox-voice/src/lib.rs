//! vox-voice: the voice codecs shared by the world's voice chat and Vox Avatar, with no engine in it.
//!
//! - [`adpcm`]: IMA ADPCM, 4 bits a sample, decoded from data the network sent (so it never panics).
//! - [`resample`]: a linear resampler to the wire rate.
//! - [`jitter`]: the playout buffer that turns packets that arrive unevenly into an even stream.
//! - [`packet`]: cuts audio into 20 ms ADPCM packets behind a silence gate, and checks packets it gets.
//! - [`uplink`]: the microphone's way to the wire: a downmix, then the resampler, then the packetizer.
//!
//! Vox Avatar's voice analysis is here too, so both halves share one crate:
//!
//! - [`lipsync`]: the microphone's analysis frames and the lip-sync styles (mouth shapes).
//! - [`voice`]: pitch (for body language) and the first two formants (for vowels).
//! - [`detect`]: laughing and singing, from the same frames.
//! - [`wav`]: reading and writing WAV files, hardened against bad input.
//! - [`pcm`]: the sample helpers both halves share (means, RMS, decibels, 16-bit conversion).

pub mod adpcm;
pub mod detect;
pub mod jitter;
pub mod lipsync;
pub mod packet;
pub mod pcm;
pub mod resample;
#[doc(hidden)]
pub mod synth;
pub mod uplink;
pub mod voice;
pub mod wav;

#[cfg(test)]
mod tests_real;

/// Samples a second on the wire.
pub const RATE: u32 = 16_000;
/// Samples per packet (20 ms).
pub const PACKET: usize = 320;
/// Held before playing starts (and again after running dry): 120 ms.
pub const PREBUFFER: usize = (RATE as usize) * 12 / 100;
/// Most held before old audio is dropped: 400 ms.
pub const MAX_HELD: usize = (RATE as usize) * 4 / 10;

pub use packet::{Packet, Packetizer};
pub use pcm::downmix;
pub use uplink::Uplink;
