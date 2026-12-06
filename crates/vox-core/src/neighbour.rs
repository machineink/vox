//! The link between two neighbouring world servers (ADR 0005, step 2): its messages and the
//! proofs that both ends know the world secret.
//!
//! Worlds that meet (atlas tiles side by side, the two ends of a doorway) keep a WebSocket
//! between them. The world whose id sorts lower dials ([`Hail`]); the other listens
//! ([`Answer`]). The handshake:
//!
//! 1. dialler: `Hello { protocol, from, nonce }`
//! 2. listener: `Challenge { world, nonce, proof }`, the proof made over the dialler's nonce, so
//!    a listener that doesn't know the secret can't pass and the dialler never offers its own
//!    proof to it;
//! 3. dialler: `Proof { proof }`, made over the listener's nonce (so an old one can't be replayed);
//! 4. listener: `Linked`. Then `Ping` / `Pong` every few seconds.
//!
//! Once linked, both ends may send a [`Border`]: the edited chunks near their shared edge.
//!
//! The secret itself never goes over the link: each proof is a keyed BLAKE3 hash of the side,
//! the nonce and both world ids, under a key derived from the secret.
//!
//! Postcard like [`crate::wire`]. Everything that arrives is untrusted: messages are capped in
//! size, world ids in length and characters, and decoding errors are answers, never panics.

use serde::{Deserialize, Serialize};

use crate::weather::{STRIP_FIELDS, Strip};

/// The link protocol's version; a hello with another is refused. 2 adds [`Border`]; 3 adds
/// [`Ghosts`], [`LinkVoice`] and [`Want`].
pub const LINK_PROTOCOL: u32 = 3;
/// The longest world id a link names (as vox-host's ids).
pub const MAX_WORLD_ID: usize = 64;
/// The largest link message taken (a hello is under 120 bytes; a goodbye's reason is capped).
/// Only a [`Border`] or a [`Ghosts`] may be longer (each up to its own cap, see `cap_of`).
pub const MAX_LINK_MESSAGE: usize = 1024;
/// The most chunks one [`Border`] names.
pub const MAX_BORDER_CHUNKS: usize = 64;
/// The largest message taken at all: a [`Border`] of up to [`MAX_BORDER_CHUNKS`] chunks.
pub const MAX_BORDER_MESSAGE: usize = 4 << 20;
/// The longest reason a goodbye gives.
pub const MAX_WHY: usize = 200;
/// The largest [`Ghosts`] message taken: 64 poses of [`GHOST_POSE_BLOB`] each, with their headers,
/// rounded up. It does not count an intro's name or avatar (up to `GHOST_AVATAR`), so a list of
/// many first-time intros can be over it; a sender must then cut it into more than one message.
pub const MAX_GHOSTS_MESSAGE: usize = 72 << 10;
/// The largest [`LinkVoice`] message taken (a packet is 170 bytes on the wire).
pub const MAX_LINK_VOICE_MESSAGE: usize = 1024;
/// The largest [`Want`] message taken.
pub const MAX_WANT_MESSAGE: usize = 1024;
/// The largest [`AirMsg`] taken. An edge strip of the default weather grid (32 columns, 10 levels,
/// seven fields of `f32`, `weather.rs`) is about 9 KB; a bigger grid is refused by the sender.
pub const MAX_AIR_MESSAGE: usize = 16 << 10;
/// The most ghosts one [`Ghosts`] message shows.
pub const MAX_GHOSTS: usize = 64;
/// The most ghost ids one [`Ghosts`] message says have gone.
pub const MAX_GHOST_GONE: usize = 256;
/// The largest pose blob of a ghost (a built pose is 231 bytes; see the design's *Measured*).
pub const GHOST_POSE_BLOB: usize = 1 << 10;
/// The largest avatar (a short `proto::Hello`) a ghost's [`Intro`] carries.
pub const GHOST_AVATAR: usize = 1 << 10;
/// Ghost ids from a sender are below this: a sender's ids are its connection numbers, and the top
/// of the range belongs to the receiver ([`GHOST_ID_LAST`] and up).
pub const GHOST_ID_BASE: u32 = 0x8000_0000;
/// The last id a receiver gives its own ghosts.
pub const GHOST_ID_LAST: u32 = u32::MAX - 16;
/// The longest name a ghost's [`Intro`] carries, in characters.
pub const MAX_NAME: usize = 32;
/// The most chunks across a [`Want`] rectangle (a neighbour's tile is 32 chunks).
pub const MAX_WANT_SPAN: i32 = 32;

/// What the dialling world sends.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Hail {
    /// the first message: the link protocol, the dialler's world id and a fresh nonce
    Hello { protocol: u32, from: String, nonce: [u8; 32] },
    /// the dialler's proof, over the listener's nonce
    Proof { proof: [u8; 32] },
    /// still here (`t` is the dialler's own clock, echoed back)
    Ping { t: u64 },
    /// edited chunks near the shared edge (once linked)
    Border(Border),
    /// the ghosts (other worlds' players, shown here) near the edge (once linked)
    Ghosts(Ghosts),
    /// a player's voice packet, for the players near the edge (once linked)
    Voice(LinkVoice),
    /// the chunks the sender wants to be sent (once linked)
    Want(Want),
    /// the air at the shared edge, as the sender's edge column (once linked)
    Air(AirMsg),
}

/// What the listening world answers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Answer {
    /// the listener's world id, its own fresh nonce, and its proof over the dialler's nonce
    Challenge { world: String, nonce: [u8; 32], proof: [u8; 32] },
    /// both proofs checked: the link is up
    Linked,
    /// the answer to a ping, with its `t`
    Pong { t: u64 },
    /// refused or closing, and why; the link is closed after it
    Bye { why: String },
    /// edited chunks near the shared edge (once linked)
    Border(Border),
    /// the ghosts near the edge (once linked)
    Ghosts(Ghosts),
    /// a player's voice packet near the edge (once linked)
    Voice(LinkVoice),
    /// the chunks the sender wants (once linked)
    Want(Want),
    /// the air at the shared edge (once linked)
    Air(AirMsg),
}

/// Edited chunks near a shared edge, from one tile to its neighbour. Keys are in map chunk
/// coordinates (the tile's origin in chunks, `tile * 32`, plus the chunk's own key in that
/// tile), not the sender's own, so the receiver converts them into its own frame and the
/// sender speaks only for its own tile.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Border {
    /// the sender's tile
    pub from: [i32; 2],
    pub chunks: Vec<BorderChunk>,
}

/// One edited chunk in a [`Border`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BorderChunk {
    /// the chunk in map chunk coordinates
    pub key: [i32; 3],
    pub version: u32,
    /// `Chunk::encode`; empty when the chunk was emptied
    pub data: Vec<u8>,
}

/// The players of the sender's side that are near the shared edge, as the receiver shows them
/// (ghosts). `from` is the sender's tile, as in [`Border`]; `at` is in the sender's blocks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Ghosts {
    pub from: [i32; 2],
    pub players: Vec<GhostPose>,
    /// ids that were shown and are gone (left, or walked out of reach)
    pub gone: Vec<u32>,
}

/// One ghost's pose. `id` is the sender's connection number; `account` never leaves the link
/// (the receiver uses it to keep a player's ghost across a drop); `blob` is the pose as the
/// clients send it, and `intro` is sent once, the first time the ghost is shown.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GhostPose {
    pub id: u32,
    pub account: Option<u64>,
    pub at: [f32; 3],
    pub blob: Vec<u8>,
    pub intro: Option<Intro>,
}

/// What a ghost is called and how it looks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Intro {
    pub name: String,
    pub avatar: Vec<u8>,
}

/// One voice packet from a player near the edge, with where the speaker stands.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LinkVoice {
    pub from: [i32; 2],
    /// the speaker's id on the sender (a connection number, as in [`GhostPose`])
    pub id: u32,
    pub at: [f32; 3],
    pub packet: crate::wire::VoicePacket,
}

/// The chunks the sender wants sent to it, as map chunk coordinates. `None` clears the want.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Want {
    pub from: [i32; 2],
    /// the rectangle `[lo, hi]`, both corners inclusive, in map chunk coordinates
    pub rect: Option<[[i32; 2]; 2]>,
}

/// The air along a shared edge: the sender's edge column (`Weather::edge_strip`), sent every few
/// seconds so the receiver's air there follows its neighbour's (`Weather::set_inflow`). `from` is
/// the sender's tile, as in [`Border`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AirMsg {
    pub from: [i32; 2],
    pub strip: Strip,
}

/// Which end a proof is made by: the two ends' proofs differ even over the same nonce, so one
/// can't be sent back as the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Listener,
    Dialler,
}

/// A world id a link may name: lower-case letters, digits, `-` and `_`, 1 to 64 of them.
pub fn valid_world(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_WORLD_ID && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The proof `side` gives: a keyed hash, under a key derived from the world secret, of the side,
/// the other end's nonce, the prover's world id and the other's. Each id is preceded by its
/// length, so ("ab", "c") and ("a", "bc") hash apart.
pub fn proof(secret: &str, side: Side, nonce: &[u8; 32], own: &str, other: &str) -> [u8; 32] {
    let key = blake3::derive_key("vox.fail neighbour link v1", secret.as_bytes());
    let mut m = Vec::with_capacity(16 + 32 + own.len() + other.len());
    m.extend_from_slice(match side {
        Side::Listener => b"listener",
        Side::Dialler => b"dialler\0",
    });
    m.extend_from_slice(nonce);
    for id in [own, other] {
        m.extend_from_slice(&(id.len() as u64).to_le_bytes());
        m.extend_from_slice(id.as_bytes());
    }
    *blake3::keyed_hash(&key, &m).as_bytes()
}

/// Is `given` the proof expected? Compared in time that doesn't depend on where they differ.
pub fn same(given: &[u8; 32], expected: &[u8; 32]) -> bool {
    given.iter().zip(expected).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

pub fn encode<T: Serialize>(m: &T) -> Vec<u8> {
    crate::wire::encode(m)
}

/// Only a [`Border`] or a [`Ghosts`] may be longer than [`MAX_LINK_MESSAGE`]; each is checked by
/// its own cap (see `cap_of`) before it decodes, and a border is also checked by [`check_border`]
/// after it decodes. Other messages are size-capped after decoding too, so a
/// padded message decodes as what it is and is then refused by its length.
const TOO_LONG: &str = "too long for a link message";

/// A border's untrusted parts: at most [`MAX_BORDER_CHUNKS`] chunks, and each non-empty one must
/// decode as a chunk (an empty one means the chunk was emptied and has no data).
fn check_border(b: &Border) -> Result<(), String> {
    if b.chunks.len() > MAX_BORDER_CHUNKS {
        return Err("too many chunks in a border".into());
    }
    for c in &b.chunks {
        if !c.data.is_empty() && crate::world::Chunk::decode(&c.data, c.version).is_err() {
            return Err("a border chunk does not decode".into());
        }
    }
    Ok(())
}

/// Postcard's tag for each message (its variant index), one set per enum: `Hail` and `Answer`
/// number their variants differently, so `4` is `Hail::Ghosts` and `Answer::Border`. Checked
/// before decoding a long message; a test holds them to the enums.
const HAIL_BORDER_TAG: u8 = 3;
const HAIL_GHOSTS_TAG: u8 = 4;
const HAIL_VOICE_TAG: u8 = 5;
const HAIL_WANT_TAG: u8 = 6;
const HAIL_AIR_TAG: u8 = 7;
const ANSWER_BORDER_TAG: u8 = 4;
const ANSWER_GHOSTS_TAG: u8 = 5;
const ANSWER_VOICE_TAG: u8 = 6;
const ANSWER_WANT_TAG: u8 = 7;
const ANSWER_AIR_TAG: u8 = 8;
/// The tags of [`Border`], [`Ghosts`], [`LinkVoice`], [`Want`] and [`AirMsg`] in each enum, in that
/// order.
const HAIL_TAGS: [u8; 5] = [HAIL_BORDER_TAG, HAIL_GHOSTS_TAG, HAIL_VOICE_TAG, HAIL_WANT_TAG, HAIL_AIR_TAG];
const ANSWER_TAGS: [u8; 5] = [ANSWER_BORDER_TAG, ANSWER_GHOSTS_TAG, ANSWER_VOICE_TAG, ANSWER_WANT_TAG, ANSWER_AIR_TAG];

/// The size cap of a message from its tag (`tags`: the enum's, see [`HAIL_TAGS`]). Any other tag
/// is a small message.
fn cap_of(tag: u8, tags: &[u8; 5]) -> usize {
    if tag == tags[0] {
        MAX_BORDER_MESSAGE
    } else if tag == tags[1] {
        MAX_GHOSTS_MESSAGE
    } else if tag == tags[2] {
        MAX_LINK_VOICE_MESSAGE
    } else if tag == tags[3] {
        MAX_WANT_MESSAGE
    } else if tag == tags[4] {
        MAX_AIR_MESSAGE
    } else {
        MAX_LINK_MESSAGE
    }
}

/// A float triple with no NaN or infinity.
fn finite(at: &[f32; 3]) -> bool {
    at.iter().all(|v| v.is_finite())
}

/// `s` cut to `max` characters, control characters removed (as a goodbye's reason is).
fn cut(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// A ghost message's untrusted parts: the counts, the ids (a sender's own range only), the poses'
/// positions and blobs, and the intros' names (cut) and avatars.
fn check_ghosts(g: &mut Ghosts) -> Result<(), String> {
    if g.players.len() > MAX_GHOSTS || g.gone.len() > MAX_GHOST_GONE {
        return Err("too many ghosts".into());
    }
    if g.gone.iter().any(|&id| id >= GHOST_ID_BASE) {
        return Err("a ghost id is outside the sender's range".into());
    }
    for p in &mut g.players {
        if p.id >= GHOST_ID_BASE || !finite(&p.at) || p.blob.len() > GHOST_POSE_BLOB {
            return Err("a ghost is outside its limits".into());
        }
        if let Some(intro) = &mut p.intro {
            if intro.avatar.len() > GHOST_AVATAR {
                return Err("an avatar is too long".into());
            }
            intro.name = cut(&intro.name, MAX_NAME);
        }
    }
    Ok(())
}

/// A voice packet's untrusted parts: the packet itself, a finite place and the speaker's id.
fn check_voice(v: &LinkVoice) -> Result<(), String> {
    if v.id >= GHOST_ID_BASE || !finite(&v.at) || !v.packet.valid() {
        return Err("a voice packet is outside its limits".into());
    }
    Ok(())
}

/// An air message's untrusted parts: a strip that is not empty, whose field count is the one its
/// size says (checked, so a large `n` and `ny` cannot overflow on a 32-bit wasm build), and whose
/// values are finite. The receiver's grid still checks the size against its own and clamps the
/// values (`Weather::set_inflow`).
fn check_air(a: &AirMsg) -> Result<(), String> {
    let s: &Strip = &a.strip;
    let (n, ny) = (usize::from(s.n), usize::from(s.ny));
    let want = STRIP_FIELDS.checked_mul(n).and_then(|m| m.checked_mul(ny));
    if n == 0 || ny == 0 || want != Some(s.fields.len()) {
        return Err("an air strip has the wrong size".into());
    }
    if !s.cell.iter().all(|c| c.is_finite()) || !s.fields.iter().all(|v| v.is_finite()) {
        return Err("an air strip is not finite".into());
    }
    Ok(())
}

/// A want's rectangle: each axis has at least one chunk (`lo <= hi`) and at most
/// [`MAX_WANT_SPAN`].
fn check_want(w: &Want) -> Result<(), String> {
    if let Some([lo, hi]) = w.rect {
        for axis in 0..2 {
            let span = i64::from(hi[axis]) - i64::from(lo[axis]) + 1;
            if span < 1 || span > i64::from(MAX_WANT_SPAN) {
                return Err("a rectangle is empty or too big".into());
            }
        }
    }
    Ok(())
}

/// A dialler's message, from the network: size-capped, and the hello's world id checked. Before a
/// link is proved its end should refuse anything over [`MAX_LINK_MESSAGE`] itself (a Border is for linked neighbours only); senders split a
/// border by bytes as well as by count, since 64 busy chunks can be over [`MAX_BORDER_MESSAGE`].
pub fn decode_hail(b: &[u8]) -> Result<Hail, String> {
    if b.len() > MAX_BORDER_MESSAGE {
        return Err(TOO_LONG.into());
    }
    // only a border, a ghost list or a voice packet may be long: refused by its tag before
    // anything is decoded (postcard writes the variant first, as one byte for these few variants)
    if b.first().is_some_and(|&t| b.len() > cap_of(t, &HAIL_TAGS)) {
        return Err(TOO_LONG.into());
    }
    let mut h: Hail = crate::wire::decode(b)?;
    if b.len() > b.first().map_or(MAX_LINK_MESSAGE, |&t| cap_of(t, &HAIL_TAGS)) {
        return Err(TOO_LONG.into());
    }
    if let Hail::Hello { from, .. } = &h
        && !valid_world(from)
    {
        return Err("not a world id".into());
    }
    match &mut h {
        Hail::Border(border) => check_border(border)?,
        Hail::Ghosts(g) => check_ghosts(g)?,
        Hail::Voice(v) => check_voice(v)?,
        Hail::Want(w) => check_want(w)?,
        Hail::Air(a) => check_air(a)?,
        _ => {}
    }
    Ok(h)
}

/// A listener's message, from the network: size-capped, the challenge's world id checked and a
/// goodbye's reason cut to [`MAX_WHY`] without control characters.
pub fn decode_answer(b: &[u8]) -> Result<Answer, String> {
    if b.len() > MAX_BORDER_MESSAGE {
        return Err(TOO_LONG.into());
    }
    if b.first().is_some_and(|&t| b.len() > cap_of(t, &ANSWER_TAGS)) {
        return Err(TOO_LONG.into());
    }
    let a: Answer = crate::wire::decode(b)?;
    if b.len() > b.first().map_or(MAX_LINK_MESSAGE, |&t| cap_of(t, &ANSWER_TAGS)) {
        return Err(TOO_LONG.into());
    }
    match a {
        Answer::Challenge { world, .. } if !valid_world(&world) => Err("not a world id".into()),
        Answer::Bye { why } => Ok(Answer::Bye { why: cut(&why, MAX_WHY) }),
        Answer::Border(border) => {
            check_border(&border)?;
            Ok(Answer::Border(border))
        }
        Answer::Ghosts(mut g) => {
            check_ghosts(&mut g)?;
            Ok(Answer::Ghosts(g))
        }
        Answer::Voice(v) => {
            check_voice(&v)?;
            Ok(Answer::Voice(v))
        }
        Answer::Want(w) => {
            check_want(&w)?;
            Ok(Answer::Want(w))
        }
        Answer::Air(a) => {
            check_air(&a)?;
            Ok(Answer::Air(a))
        }
        a => Ok(a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_tags_are_the_variants() {
        let b = Border { from: [0, 0], chunks: vec![] };
        assert_eq!(encode(&Hail::Border(b.clone()))[0], HAIL_BORDER_TAG);
        assert_eq!(encode(&Answer::Border(b))[0], ANSWER_BORDER_TAG);
    }

    #[test]
    fn new_tags_are_the_variants() {
        let g = Ghosts { from: [0, 0], players: vec![], gone: vec![] };
        let w = Want { from: [0, 0], rect: None };
        assert_eq!(encode(&Hail::Air(sample_air()))[0], HAIL_AIR_TAG);
        assert_eq!(encode(&Answer::Air(sample_air()))[0], ANSWER_AIR_TAG);
        assert_eq!(encode(&Hail::Ghosts(g.clone()))[0], HAIL_GHOSTS_TAG);
        assert_eq!(encode(&Hail::Voice(sample_voice()))[0], HAIL_VOICE_TAG);
        assert_eq!(encode(&Hail::Want(w.clone()))[0], HAIL_WANT_TAG);
        assert_eq!(encode(&Answer::Ghosts(g))[0], ANSWER_GHOSTS_TAG);
        assert_eq!(encode(&Answer::Voice(sample_voice()))[0], ANSWER_VOICE_TAG);
        assert_eq!(encode(&Answer::Want(w))[0], ANSWER_WANT_TAG);
    }

    fn sample_packet() -> crate::wire::VoicePacket {
        crate::wire::VoicePacket { channel: crate::wire::VOICE_NEARBY, seq: 1, samples: crate::wire::VOICE_SAMPLES, pred: -4, index: 9, data: vec![0x5a; crate::wire::VOICE_BYTES] }
    }

    fn sample_voice() -> LinkVoice {
        LinkVoice { from: [-1, 0], id: 5, at: [4.0, 0.5, -2.0], packet: sample_packet() }
    }

    fn sample_ghosts() -> Ghosts {
        Ghosts {
            from: [-1, 0],
            players: vec![
                GhostPose { id: 3, account: Some(42), at: [1.5, 2.0, -3.25], blob: vec![9; 231], intro: Some(Intro { name: "Sam".into(), avatar: vec![1, 2, 3] }) },
                GhostPose { id: 4, account: None, at: [0.0, 1.0, 2.0], blob: Vec::new(), intro: None },
            ],
            gone: vec![7, 8],
        }
    }

    fn sample_want(rect: Option<[[i32; 2]; 2]>) -> Want {
        Want { from: [-1, 0], rect }
    }

    /// An edge strip of 4 columns and 2 levels: 7 fields of 8 values each.
    fn sample_air() -> AirMsg {
        AirMsg { from: [-1, 0], strip: Strip { n: 4, ny: 2, cell: [8.0, 5.0, 8.0], fields: (0..56).map(|i| i as f32).collect() } }
    }

    #[test]
    fn link_messages_roundtrip_and_caps() {
        let hails = [Hail::Ghosts(sample_ghosts()), Hail::Voice(sample_voice()), Hail::Want(sample_want(Some([[0, 0], [31, 31]]))), Hail::Want(sample_want(None)), Hail::Air(sample_air())];
        for h in hails {
            assert_eq!(decode_hail(&encode(&h)).unwrap(), h);
        }
        let answers = [Answer::Ghosts(sample_ghosts()), Answer::Voice(sample_voice()), Answer::Want(sample_want(Some([[-32, 0], [-1, 31]]))), Answer::Want(sample_want(None)), Answer::Air(sample_air())];
        for a in answers {
            assert_eq!(decode_answer(&encode(&a)).unwrap(), a);
        }

        // over its cap, by its tag: padded past the cap, each is refused before it is decoded
        let mut big = encode(&Hail::Ghosts(sample_ghosts()));
        big.resize(MAX_GHOSTS_MESSAGE + 1, 0);
        assert!(decode_hail(&big).is_err());
        let mut big = encode(&Answer::Ghosts(sample_ghosts()));
        big.resize(MAX_GHOSTS_MESSAGE + 1, 0);
        assert!(decode_answer(&big).is_err());
        let mut voice = encode(&Hail::Voice(sample_voice()));
        voice.resize(MAX_LINK_VOICE_MESSAGE + 1, 0);
        assert!(decode_hail(&voice).is_err());
        let mut want = encode(&Answer::Want(sample_want(None)));
        want.resize(MAX_WANT_MESSAGE + 1, 0);
        assert!(decode_answer(&want).is_err());

        // a tag no variant has is an error, whatever the body
        let mut odd = encode(&Hail::Want(sample_want(None)));
        odd[0] = 8;
        assert!(decode_hail(&odd).is_err());
        let mut odd = encode(&Answer::Want(sample_want(None)));
        odd[0] = 9;
        assert!(decode_answer(&odd).is_err());

        // an air message over its cap, by its tag, is refused before it is decoded
        let mut air = encode(&Hail::Air(sample_air()));
        air.resize(MAX_AIR_MESSAGE + 1, 0);
        assert!(decode_hail(&air).is_err());
        let mut air = encode(&Answer::Air(sample_air()));
        air.resize(MAX_AIR_MESSAGE + 1, 0);
        assert!(decode_answer(&air).is_err());

        // a strip whose field count is not n * ny * 7, or that has a NaN or an infinity
        let mut a = sample_air();
        a.strip.fields.pop();
        assert!(decode_hail(&encode(&Hail::Air(a.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Air(a))).is_err());
        let mut a = sample_air();
        a.strip.n = 0;
        a.strip.fields.clear();
        assert!(decode_hail(&encode(&Hail::Air(a.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Air(a))).is_err());
        let mut a = sample_air();
        a.strip.fields[3] = f32::NAN;
        assert!(decode_hail(&encode(&Hail::Air(a.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Air(a))).is_err());
        let mut a = sample_air();
        a.strip.cell[0] = f32::INFINITY;
        assert!(decode_hail(&encode(&Hail::Air(a.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Air(a))).is_err());

        // a garbled body (one byte short) is an error
        let full = encode(&Hail::Ghosts(sample_ghosts()));
        assert!(decode_hail(&full[..full.len() - 1]).is_err());
        let full = encode(&Answer::Voice(sample_voice()));
        assert!(decode_answer(&full[..full.len() - 1]).is_err());

        // a NaN or infinite place
        let mut g = sample_ghosts();
        g.players[0].at[1] = f32::NAN;
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());
        let mut v = sample_voice();
        v.at[0] = f32::INFINITY;
        assert!(decode_hail(&encode(&Hail::Voice(v.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Voice(v))).is_err());

        // an oversize pose blob, and an oversize avatar
        let mut g = sample_ghosts();
        g.players[1].blob = vec![0; GHOST_POSE_BLOB + 1];
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());
        let mut g = sample_ghosts();
        g.players[0].intro = Some(Intro { name: "Sam".into(), avatar: vec![0; GHOST_AVATAR + 1] });
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());

        // 65 players, and 257 gone ids
        let mut g = sample_ghosts();
        g.players = (0..=MAX_GHOSTS as u32).map(|id| GhostPose { id, account: None, at: [0.0; 3], blob: Vec::new(), intro: None }).collect();
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());
        let mut g = sample_ghosts();
        g.gone = (0..=MAX_GHOST_GONE as u32).collect();
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());

        // an id in the receiver's range, in a ghost or in the gone list or a voice packet
        let mut g = sample_ghosts();
        g.players[0].id = GHOST_ID_BASE;
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());
        let mut g = sample_ghosts();
        g.gone = vec![GHOST_ID_BASE];
        assert!(decode_hail(&encode(&Hail::Ghosts(g.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Ghosts(g))).is_err());
        let mut v = sample_voice();
        v.id = GHOST_ID_BASE + 1;
        assert!(decode_hail(&encode(&Hail::Voice(v.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Voice(v))).is_err());

        // a rectangle with lo above hi, or wider than 32 chunks
        for rect in [[[5, 0], [4, 0]], [[0, 5], [0, 4]], [[0, 0], [32, 0]]] {
            let w = sample_want(Some(rect));
            assert!(decode_hail(&encode(&Hail::Want(w.clone()))).is_err());
            assert!(decode_answer(&encode(&Answer::Want(w))).is_err());
        }
        assert!(decode_hail(&encode(&Hail::Want(sample_want(Some([[0, 0], [31, 31]]))))).is_ok());

        // a voice packet that is not valid: short data, or a channel no one has
        let mut v = sample_voice();
        v.packet.data.pop();
        assert!(decode_hail(&encode(&Hail::Voice(v.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Voice(v))).is_err());
        let mut v = sample_voice();
        v.packet.channel = 9;
        assert!(decode_hail(&encode(&Hail::Voice(v.clone()))).is_err());
        assert!(decode_answer(&encode(&Answer::Voice(v))).is_err());

        // a name is cut to MAX_NAME characters, control characters removed
        let mut g = sample_ghosts();
        g.players[0].intro = Some(Intro { name: format!("a\n{}", "x".repeat(60)), avatar: Vec::new() });
        let Hail::Ghosts(got) = decode_hail(&encode(&Hail::Ghosts(g))).unwrap() else { panic!() };
        let name = &got.players[0].intro.as_ref().unwrap().name;
        assert_eq!(name.chars().count(), MAX_NAME);
        assert!(!name.contains('\n'));
    }

    /// A border of two chunks: one with a few edited blocks, one emptied.
    fn sample_border() -> Border {
        let mut c = crate::world::Chunk::filled(0);
        c.set([1, 2, 3], 4);
        c.set([30, 0, 31], 9);
        Border {
            from: [-1, 2],
            chunks: vec![BorderChunk { key: [-32, 64, 5], version: c.version, data: c.encode() }, BorderChunk { key: [-31, 64, 5], version: 3, data: Vec::new() }],
        }
    }

    #[test]
    fn round_trips() {
        let hails = [Hail::Hello { protocol: LINK_PROTOCOL, from: "atlas-earth-0-0".into(), nonce: [7; 32] }, Hail::Proof { proof: [1; 32] }, Hail::Ping { t: 12345 }, Hail::Border(sample_border())];
        for h in hails {
            assert_eq!(decode_hail(&encode(&h)).unwrap(), h);
        }
        let answers = [
            Answer::Challenge { world: "yard".into(), nonce: [2; 32], proof: [3; 32] },
            Answer::Linked,
            Answer::Pong { t: 9 },
            Answer::Bye { why: "not a neighbour".into() },
            Answer::Border(sample_border()),
        ];
        for a in answers {
            assert_eq!(decode_answer(&encode(&a)).unwrap(), a);
        }
    }

    #[test]
    fn the_handshake_checks_out_only_with_the_secret() {
        let (dn, ln) = ([5u8; 32], [6u8; 32]);
        // the listener proves over the dialler's nonce; the dialler checks with its own secret
        let p = proof("s3cret", Side::Listener, &dn, "yard", "void");
        assert!(same(&p, &proof("s3cret", Side::Listener, &dn, "yard", "void")));
        // another secret, another nonce, the other side, or the ids swapped: no match
        assert!(!same(&p, &proof("s3creT", Side::Listener, &dn, "yard", "void")));
        assert!(!same(&p, &proof("s3cret", Side::Listener, &ln, "yard", "void")));
        assert!(!same(&p, &proof("s3cret", Side::Dialler, &dn, "yard", "void")));
        assert!(!same(&p, &proof("s3cret", Side::Listener, &dn, "void", "yard")));
        // ids are length-prefixed, so their boundary counts
        assert!(!same(&proof("s", Side::Dialler, &ln, "ab", "c"), &proof("s", Side::Dialler, &ln, "a", "bc")));
        let mut wrong = p;
        wrong[31] ^= 1;
        assert!(!same(&wrong, &p));
    }

    #[test]
    fn untrusted_messages_are_refused() {
        let long = "a".repeat(MAX_WORLD_ID + 1);
        assert!(decode_hail(&encode(&Hail::Hello { protocol: LINK_PROTOCOL, from: long.clone(), nonce: [0; 32] })).is_err());
        assert!(decode_hail(&encode(&Hail::Hello { protocol: LINK_PROTOCOL, from: "Void/..".into(), nonce: [0; 32] })).is_err());
        assert!(decode_hail(&encode(&Hail::Hello { protocol: LINK_PROTOCOL, from: String::new(), nonce: [0; 32] })).is_err());
        assert!(decode_answer(&encode(&Answer::Challenge { world: long, nonce: [0; 32], proof: [0; 32] })).is_err());
        assert!(decode_hail(&vec![0u8; MAX_LINK_MESSAGE + 1]).is_err());
        assert!(decode_hail(&[0xff, 0xff, 0xff]).is_err());
        assert!(decode_answer(&[]).is_err());
        // a goodbye's reason is cut short and cleaned
        let why = format!("{}\n{}", "x".repeat(10), "y".repeat(500));
        let Answer::Bye { why } = decode_answer(&encode(&Answer::Bye { why })).unwrap() else { panic!() };
        assert_eq!(why.chars().count(), MAX_WHY);
        assert!(!why.contains('\n'));
    }

    #[test]
    fn a_border_takes_up_to_64_chunks_and_no_more() {
        let chunk = |i: i32| BorderChunk { key: [i, 0, 0], version: 0, data: Vec::new() };
        let border = |n: i32| Border { from: [0, 0], chunks: (0..n).map(chunk).collect() };
        assert!(decode_hail(&encode(&Hail::Border(border(64)))).is_ok());
        assert!(decode_answer(&encode(&Answer::Border(border(64)))).is_ok());
        assert!(decode_hail(&encode(&Hail::Border(border(65)))).is_err());
        assert!(decode_answer(&encode(&Answer::Border(border(65)))).is_err());
    }

    #[test]
    fn a_garbled_border_chunk_is_refused() {
        // a run of length zero, and a chunk that is short of its blocks
        for data in [vec![0u8, 0u8], vec![1u8, 0u8]] {
            let mut b = sample_border();
            b.chunks[0].data = data;
            assert!(decode_hail(&encode(&Hail::Border(b.clone()))).is_err());
            assert!(decode_answer(&encode(&Answer::Border(b))).is_err());
        }
    }

    #[test]
    fn a_border_may_be_longer_than_a_link_message_but_nothing_else_may() {
        // a chunk with many scattered edits: its border is well over a link message
        let mut busy = crate::world::Chunk::filled(0);
        for i in (0..32 * 32 * 32).step_by(7) {
            busy.set([i % 32, (i / 32) % 32, i / 1024], 3);
        }
        let big = Border { from: [0, 0], chunks: vec![BorderChunk { key: [0, 0, 0], version: busy.version, data: busy.encode() }] };
        let wire = encode(&Hail::Border(big.clone()));
        assert!(wire.len() > MAX_LINK_MESSAGE);
        assert_eq!(decode_hail(&wire).unwrap(), Hail::Border(big.clone()));
        assert_eq!(decode_answer(&encode(&Answer::Border(big.clone()))).unwrap(), Answer::Border(big));

        // a ping padded past a link message is refused, though it decodes
        let mut padded = encode(&Hail::Ping { t: 1 });
        padded.resize(MAX_LINK_MESSAGE + 1, 0);
        assert!(decode_hail(&padded).is_err());
        assert!(decode_answer(&padded).is_err());
        // and so is a goodbye that is too long, before its reason is cut
        let bye = encode(&Answer::Bye { why: "x".repeat(MAX_LINK_MESSAGE) });
        assert!(bye.len() > MAX_LINK_MESSAGE);
        assert!(decode_answer(&bye).is_err());
        // over the largest message: refused before any decoding
        assert!(decode_hail(&vec![0u8; MAX_BORDER_MESSAGE + 1]).is_err());
    }
}
