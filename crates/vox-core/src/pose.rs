//! What a player's pose blob holds (`ToServer::Pose`, `ToClient::Pose`): where they stand, which way
//! they face and the shape of their avatar. The client writes and draws it; the world server only
//! checks that it is whole and newer than the last ([`Sent::read`]), so a player it moves is one the
//! others can draw. It is postcard, so the first twelve bytes are the place (`wire::pose_blob_at`).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Pose {
    /// the host's simulation tick (a guest uses its own)
    pub tick: u64,
    pub who: u8,
    /// the character's root (hops, crouches, where it stands)
    pub root: Packed,
    /// the main camera, so viewers see the same shot (host only)
    pub camera: Option<Packed>,
    /// bit i set: face part i shows (`vox_world::pose::FACE_PARTS`)
    pub face: u32,
    /// nodes that differ from rest
    pub nodes: Vec<Node>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub i: u8,
    pub rot: Option<Rot>,
    pub pos: Option<[i16; 3]>,
    pub scale: Option<[i16; 3]>,
}

/// A rotation as its three smallest components (the largest is rebuilt), 1/32767 steps.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Rot(pub u8, pub [i16; 3]);

/// A whole transform, packed.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Packed {
    pub rot: Rot,
    pub pos: [i16; 3],
    pub scale: [i16; 3],
}

/// What a player's pose message carries: where they stand in the world (metres), which way they
/// face, and the pose itself.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Placed {
    pub at: [f32; 3],
    pub yaw: f32,
    pub pose: Pose,
}

/// The pushes a client's body felt from the others in the steps it has just sent (`ToServer::Input`),
/// written after the [`Placed`] in the pose that follows them. The client knows where it saw the
/// others and the server can only guess, so without this the two walks part at every contact
/// (vox-1eg.18). Bytes past a `Placed` are skipped by everyone who does not look for them, so
/// neither an older server nor an older client minds; the server takes them off before it relays.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Felt {
    /// the number of the first command
    pub first: u32,
    /// how many commands
    pub count: u8,
    /// each command's push (`movement::quantise_push`); empty when none was pushed at all
    pub push: Vec<[i8; 2]>,
}

impl Felt {
    /// What the commands numbered from `first` felt, in order.
    pub fn new(first: u32, push: Vec<[i8; 2]>) -> Felt {
        let count = u8::try_from(push.len()).unwrap_or(u8::MAX);
        let still = push.iter().all(|p| *p == [0, 0]);
        Felt { first, count, push: if still { Vec::new() } else { push } }
    }

    /// Each command's number and push. Nothing when the list is not as long as it says.
    pub fn each(&self) -> impl Iterator<Item = (u32, [i8; 2])> + '_ {
        let whole = self.push.is_empty() || self.push.len() == usize::from(self.count);
        let n = if whole { u32::from(self.count) } else { 0 };
        (0..n).map(|i| (self.first.wrapping_add(i), self.push.get(i as usize).copied().unwrap_or_default()))
    }
}

impl Placed {
    /// The blob to send; empty if it cannot be written.
    pub fn blob(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_default()
    }

    /// The blob to send with what the steps before it felt.
    pub fn blob_with(&self, felt: &Felt) -> Vec<u8> {
        let mut b = self.blob();
        if !b.is_empty() {
            b.extend(postcard::to_stdvec(felt).unwrap_or_default());
        }
        b
    }

    /// Reads a blob as the others' clients do: `None` for one they would not draw.
    pub fn read(blob: &[u8]) -> Option<Placed> {
        Sent::read(blob).map(|s| s.placed)
    }
}

/// The most bytes of a pose blob that are read. A pose of all the 256 nodes a [`Node`] can number is
/// a little over 8 KiB (a real one is about 230 bytes), so more is nobody's avatar and not worth the time.
pub const MAX_READ: usize = 12 * 1024;

/// A pose blob as the server reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub placed: Placed,
    /// how many bytes the `Placed` takes: the part the others are sent
    pub len: usize,
    pub felt: Option<Felt>,
}

impl Sent {
    /// `None` for a blob the others would not draw.
    pub fn read(blob: &[u8]) -> Option<Sent> {
        if blob.len() > MAX_READ {
            return None;
        }
        let (placed, rest) = postcard::take_from_bytes::<Placed>(blob).ok()?;
        if !placed.at.iter().all(|v| v.is_finite()) || !placed.yaw.is_finite() {
            return None;
        }
        let felt = if rest.is_empty() { None } else { postcard::from_bytes(rest).ok() };
        Some(Sent { placed, len: blob.len() - rest.len(), felt })
    }
}

/// The tick of a pose blob, without reading the avatar's shape.
pub fn tick_of(blob: &[u8]) -> Option<u64> {
    postcard::from_bytes::<([f32; 3], f32, u64)>(blob).ok().map(|h| h.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(tick: u64) -> Placed {
        let root = Packed { rot: Rot(3, [0; 3]), pos: [1, -2, 3], scale: [1024; 3] };
        let node = Node { i: 4, rot: Some(Rot(1, [9, -9, 0])), pos: None, scale: None };
        Placed { at: [1.5, -2.0, 300.25], yaw: 0.5, pose: Pose { tick, who: 1, root, camera: None, face: 5, nodes: vec![node; 3] } }
    }

    #[test]
    fn pose_what_was_felt_rides_behind_a_pose_older_readers_still_read() {
        let p = placed(1 << 40);
        let felt = Felt::new(u32::MAX, vec![[0, 0], [127, -3]]);
        let blob = p.blob_with(&felt);
        // as a client or server that knows nothing of it reads the blob
        assert_eq!(postcard::from_bytes::<Placed>(&blob).unwrap(), p);
        assert_eq!(tick_of(&blob), Some(1 << 40));
        let sent = Sent::read(&blob).unwrap();
        assert_eq!((&sent.placed, &blob[..sent.len]), (&p, &p.blob()[..]));
        assert_eq!(sent.felt.unwrap().each().collect::<Vec<_>>(), [(u32::MAX, [0, 0]), (0, [127, -3])]);
        assert_eq!(Sent::read(&p.blob()).unwrap().felt, None);
    }

    #[test]
    fn pose_no_push_costs_a_few_bytes_and_a_list_of_the_wrong_length_says_nothing() {
        let felt = Felt::new(7, vec![[0, 0]; 3]);
        assert_eq!(placed(1).blob_with(&felt).len() - placed(1).blob().len(), 3);
        assert_eq!(felt.each().collect::<Vec<_>>(), [(7, [0, 0]), (8, [0, 0]), (9, [0, 0])]);
        assert_eq!(Felt { first: 7, count: 3, push: vec![[1, 1]] }.each().count(), 0);
    }

    #[test]
    fn pose_a_blob_nobody_could_draw_is_not_read() {
        assert_eq!(Sent::read(&[7; 5]), None);
        assert_eq!(Sent::read(&[0xFF; 233]), None);
        let whole = placed(9).blob();
        assert_eq!(Sent::read(&whole[..whole.len() - 1]), None, "cut short");
        assert_eq!(Placed::read(&Placed { yaw: f32::NAN, ..placed(9) }.blob()), None);
        // every node there can be is read, and more than that is not
        let full = Node { i: 255, rot: Some(Rot(1, [i16::MIN; 3])), pos: Some([i16::MIN; 3]), scale: Some([i16::MIN; 3]) };
        let mut p = placed(9);
        p.pose.nodes = vec![full; 256];
        assert!(Placed::read(&p.blob()).is_some(), "{} bytes", p.blob().len());
        p.pose.nodes = vec![full; 1024];
        assert_eq!(Placed::read(&p.blob()), None);
    }
}
