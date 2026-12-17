//! Voices over the network: your mic to the show, and the other voices played back.
//!
//! The voice is sent as it is (no voice changing): mono, 16 kHz, packed with IMA ADPCM (4 bits a
//! sample, about 8 KB/s) in 20 ms packets. Every packet carries the coder's state, so a lost one
//! costs 20 ms of silence and nothing after it. Nothing is sent while you're quiet.
//!
//! The codec, resampler, playout buffer and silence gate live in `vox-voice`, shared with the
//! world's voice chat. This module is the glue: the cpal device code, and the mapping between
//! the relay's `proto::Voice` and `vox_voice::Packet`.
//!
//! Playback holds about 120 ms before starting (the same order as the 100 ms the poses are held,
//! so mouths and voices line up) and mixes up to two voices (host and guest) into the default
//! output, or the one named by `net_output=` in the settings (a virtual cable for OBS).
//! Use headphones: a voice from the speakers would reach your mic and echo back.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use vox_voice::uplink::Uplink;
use vox_voice::{Packet, Packetizer};
use vox_world::voice::device::Status;
use vox_world::voice::playback::Playback;

use crate::proto::{self, Msg};

/// The speakers: a [`Playback`] that plays the host's voice (speaker 0) and the guest's (speaker
/// 1), each at full gain. The device opens on its own thread, so a slow device never stalls the
/// network thread that calls [`Player::hear`].
pub struct Player {
    /// `Err` only if the playback's thread could not start; that counts as a failed open.
    playback: Result<Playback, String>,
    /// Whether the open's outcome has been logged, so it is logged once.
    reported: AtomicBool,
}

impl Player {
    /// Starts opening `want` (or the default output, when it is `None` or not found). Returns at
    /// once.
    pub fn open(want: Option<&str>) -> Player {
        Player {
            playback: Playback::start_reporting(want, problem_line),
            reported: AtomicBool::new(false),
        }
    }

    /// Still opening, open on the device it names (the default's name after a fallback), or failed.
    pub fn status(&self) -> Status {
        match &self.playback {
            Ok(p) => p.status(),
            Err(why) => Status::Failed(why.clone()),
        }
    }

    /// Logs the open's outcome once it is known. A failure also goes to the control page's
    /// problem list, so the streamer sees that nobody can hear the show.
    fn report_open(&self) {
        if self.reported.load(Ordering::Relaxed) {
            return;
        }
        match self.status() {
            Status::Starting => {}
            Status::Ready(name) => {
                self.reported.store(true, Ordering::Relaxed);
                vox_world::pose::debug(|| format!("voices play on {name}"));
            }
            Status::Failed(why) => {
                self.reported.store(true, Ordering::Relaxed);
                crate::problem!("[voice] No sound output for voices: {why}");
            }
        }
    }

    /// A voice packet arrived. Only the host (0) and the guest (1) have a voice here; anything
    /// else, or a codec other than ADPCM, is dropped.
    pub fn hear(&self, v: &proto::Voice) {
        self.report_open();
        if v.codec != proto::ADPCM || v.who > 1 {
            return;
        }
        // Playback::hear drops a packet that fails to decode (wrong sizes, an index the codec lacks).
        if let Ok(p) = &self.playback {
            p.hear(v.who as u32, &from_wire(v), (1.0, 1.0));
        }
    }
}

/// A stream error from [`Playback`] (the device lost mid-show, say): the control page's problem
/// list, not just the log, so the streamer sees that the show is silent.
fn problem_line(s: &str) {
    crate::problem!("{s}");
}

/// The relay's message for one packet. `who` is 0 for the host, 1 for a guest.
fn to_wire(who: u8, p: Packet) -> proto::Voice {
    proto::Voice {
        who,
        seq: p.seq,
        codec: proto::ADPCM,
        samples: p.samples,
        pred: p.pred,
        index: p.index,
        data: p.data,
    }
}

/// A received message as a packet, for `Packet::decode`.
fn from_wire(v: &proto::Voice) -> Packet {
    Packet {
        seq: v.seq,
        samples: v.samples,
        pred: v.pred,
        index: v.index,
        data: v.data.clone(),
    }
}

/// Your mic to the network: a thread takes the mic's mono copy, brings it to 16 kHz, cuts
/// 20 ms packets, skips silence, and hands them to the network thread.
pub struct Sender {
    stop: Arc<AtomicBool>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Sender {
    pub fn start(
        who: u8,
        tap: mpsc::Receiver<(u32, Vec<f32>)>,
        out: mpsc::Sender<Vec<u8>>,
    ) -> Sender {
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        std::thread::Builder::new()
            .name("voice-out".into())
            .spawn(move || {
                // the uplink rebuilds its resampler when the mic's rate changes
                let mut uplink = Uplink::new();
                let mut packetizer = Packetizer::new();
                let mut packets: Vec<Packet> = vec![];
                while !s2.load(Ordering::Relaxed) {
                    let Ok((rate, mono)) = tap.recv_timeout(std::time::Duration::from_millis(200)) else {
                        continue;
                    };
                    uplink.push(&mono, rate, &mut packetizer, &mut packets);
                    for p in packets.drain(..) {
                        if out.send(proto::encode(&Msg::Voice(to_wire(who, p)))).is_err() {
                            return;
                        }
                    }
                }
            })
            .expect("voice thread");
        Sender { stop }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_voice::synth::voice_tone;
    use vox_voice::{PACKET, adpcm::Adpcm, pcm};

    #[test]
    fn voice_messages_are_droppable_and_small() {
        let mut enc = Adpcm::default();
        let pcm: Vec<i16> = voice_tone(PACKET, 16_000.0).iter().map(|v| pcm::f32_to_i16(*v)).collect();
        let msg = Msg::Voice(proto::Voice {
            who: proto::GUEST,
            seq: 7,
            codec: proto::ADPCM,
            samples: PACKET as u16,
            pred: 0,
            index: 0,
            data: enc.encode(&pcm),
        });
        let b = proto::encode(&msg);
        assert_eq!(b[0], proto::DROPPABLE);
        assert!(b.len() < 175, "{} bytes per 20 ms", b.len());
        assert_eq!(proto::decode(&b), Some(msg));
    }

    #[test]
    fn packets_survive_the_wire_and_decode_on_the_other_side() {
        let mut p = Packetizer::new();
        p.set_ptt(Some(true));
        let mut packets = vec![];
        p.push(&voice_tone(PACKET * 2, 16_000.0), &mut packets);
        assert_eq!(packets.len(), 2);
        for pk in packets {
            let bytes = proto::encode(&Msg::Voice(to_wire(proto::GUEST, pk.clone())));
            let Some(Msg::Voice(v)) = proto::decode(&bytes) else {
                panic!("a voice message decodes");
            };
            assert_eq!(v.who, proto::GUEST);
            assert_eq!(from_wire(&v), pk);
            assert_eq!(from_wire(&v).decode().map(|s| s.len()), Some(PACKET));
        }
    }
}
