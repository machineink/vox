//! Avatars over the network: a model's rig (its nodes in a fixed order), a stream of poses as
//! they arrive and the clock that plays them back, and writing a blend of two poses onto a
//! model. Shared by the show's networking (host, guest, viewers) and by worlds' players.

use std::collections::VecDeque;

use bevy::{
    ecs::query::QueryFilter,
    gltf::{Gltf, GltfNode},
    prelude::*,
    world_serialization::WorldAssetRoot,
};

use crate::proto::{self, Pose};

/// The simulation's tick rate: poses are stamped in these.
pub const HZ: f64 = 120.0;
/// How far behind the sender a pose is shown, at least. An avatar whose poses come further
/// apart than this is shown later still (see [`delay_for`]). One sent at the full rate sits
/// at 0.1 to 0.15 s, not exactly here: the server's flush now and then leaves a 67 to 100 ms
/// gap, and a 0.1 s delay would stall on it.
pub const DELAY: f64 = 0.1;
/// The most an avatar is held back for its slow poses, in seconds. Past this, standing still
/// for part of a gap costs less than the lag.
pub const MAX_DELAY: f64 = 0.4;
/// How many gaps between poses to stay behind, so the next pose is already here when the
/// last one is reached.
const GAP_MARGIN: f64 = 1.5;
/// A gap between poses longer than this (seconds) is a silence, not the avatar's rate: it
/// does not set the delay (the player went out of range, or lagged). The slowest real rate,
/// a party member far away, is about 0.35 s at worst.
const GAP_MAX: f64 = 0.4;
/// How fast (seconds of delay per second) the delay moves to a new value, so a change of rate
/// stretches time a little instead of jumping.
const DELAY_SLEW: f64 = 0.2;

/// Face parts every character carries as children of `Head`, toggled by scale.
pub const FACE_PARTS: [&str; 23] = [
    "eyes_open",
    "eyes_shut",
    "eyes_x",
    "eyes_wide",
    "eyes_squint",
    "eyes_left",
    "eyes_right",
    "eyes_up",
    "brows_normal",
    "brows_angry",
    "brows_raised",
    "brows_worried",
    "mouth_flat",
    "mouth_grin",
    "mouth_open",
    "mouth_grit",
    "mouth_pout",
    "mouth_sad",
    "mouth_o",
    "mouth_smirk",
    "mouth_tongue",
    "mouth_frown",
    "mouth_wavy",
];

/// A blend of two transforms.
pub fn blend_transform(a: &Transform, b: &Transform, s: f32) -> Transform {
    Transform {
        translation: a.translation.lerp(b.translation, s),
        rotation: a.rotation.slerp(b.rotation, s),
        scale: a.scale.lerp(b.scale, s),
    }
}

/// With `VOX_STREAM_NET_DEBUG=1` (or the old `VOX_AVATAR_NET_DEBUG=1`, `BLOCK_AVATAR_NET_DEBUG=1`), log what arrives (to stderr).
pub fn debug(f: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| crate::files::env_var_renamed("VOX_STREAM_NET_DEBUG", "VOX_AVATAR_NET_DEBUG").or_else(|| std::env::var_os("BLOCK_AVATAR_NET_DEBUG")).is_some()) {
        eprintln!("net: {}", f());
    }
}

/// A model's nodes in pose order, with their rest transforms from the model file.
pub struct Rig {
    pub hash: u32,
    pub entities: Vec<Option<Entity>>,
    pub rest: Vec<Transform>,
    /// (face part entity, its bit in the face mask)
    pub faces: Vec<(Entity, u32)>,
}

impl Rig {
    pub fn complete(&self) -> bool {
        self.entities.iter().all(|e| e.is_some())
    }
}

/// Reads a model's node names and rest transforms, and finds its entities under `root`.
pub fn rig(
    gltf: &Gltf,
    nodes: &Assets<GltfNode>,
    root: Entity,
    children: &Query<&Children>,
    names: &Query<&Name>,
) -> Option<Rig> {
    let mut named: Vec<(String, Transform)> = gltf
        .named_nodes
        .iter()
        .filter(|(n, _)| !FACE_PARTS.contains(&n.as_ref()))
        .filter_map(|(n, h)| nodes.get(h).map(|g| (n.to_string(), g.transform)))
        .collect();
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let (order, hash) = proto::node_order(named.iter().map(|n| n.0.clone()).collect());
    let mut entities = vec![None; order.len()];
    let mut faces = vec![];
    for e in children.iter_descendants(root) {
        let Ok(n) = names.get(e) else { continue };
        if let Ok(i) = order.binary_search_by(|o| o.as_str().cmp(n.as_str())) {
            entities[i] = Some(e);
        } else if let Some(i) = FACE_PARTS.iter().position(|p| *p == n.as_str()) {
            faces.push((e, 1u32 << i));
        }
    }
    if entities.iter().all(|e| e.is_none()) {
        return None; // not spawned yet
    }
    Some(Rig {
        hash,
        entities,
        rest: named.into_iter().map(|n| n.1).collect(),
        faces,
    })
}

/// One avatar's poses as they arrive, and the clock that picks which to show.
#[derive(Default)]
pub struct Stream {
    pub poses: VecDeque<Pose>,
    pub clock: Playout,
    pub hello: Option<proto::Hello>,
    /// the tick being shown
    pub shown: f64,
}

impl Stream {
    pub fn push(&mut self, p: Pose, arrived: f64) {
        self.clock.heard(p.tick as f64 / HZ, arrived);
        let pos = self.poses.partition_point(|q| q.tick < p.tick);
        if self.poses.get(pos).is_none_or(|q| q.tick != p.tick) {
            self.poses.insert(pos, p);
        }
        while self.poses.len() > 120 {
            self.poses.pop_front();
        }
    }

    /// The poses either side of `tick` and how far between them, dropping older ones.
    pub fn around(&mut self, tick: f64) -> Option<(Pose, Pose, f32)> {
        let after = self.poses.partition_point(|p| (p.tick as f64) <= tick);
        for _ in 0..after.saturating_sub(2) {
            self.poses.pop_front();
        }
        let after = self.poses.partition_point(|p| (p.tick as f64) <= tick);
        let (a, b) = match (after.checked_sub(1).and_then(|i| self.poses.get(i)), self.poses.get(after)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => (a, a),
            (None, Some(b)) => (b, b),
            (None, None) => return None,
        };
        let s = if b.tick > a.tick {
            ((tick - a.tick as f64) / (b.tick - a.tick) as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        Some((a.clone(), b.clone(), s))
    }

    pub fn clear(&mut self) {
        self.poses.clear();
        self.hello = None;
    }
}

/// An avatar drawn from the network: the guest on a host's or viewer's screen, the host on a
/// guest's. The entity is where it stands; its model hangs below it.
#[derive(Component)]
pub struct Remote {
    pub who: u8,
    pub model: String,
    pub gltf: Handle<Gltf>,
    pub inner: Option<Entity>,
    pub rig: Option<Rig>,
}

/// `who` for a player in a Vox world (they have their own streams, in `world`).
pub const WORLD_PLAYER: u8 = 255;

impl Remote {
    /// A world player's avatar (the world module plays their poses).
    pub fn world_player(model: String, gltf: Handle<Gltf>) -> Remote {
        Remote { who: WORLD_PLAYER, model, gltf, inner: None, rig: None }
    }
}

// ------------------------------------------------------------------------------------------
// Playout clock

/// How far behind the sender to show an avatar whose poses come `gap` seconds apart:
/// [`GAP_MARGIN`] gaps, but at least [`DELAY`] and at most [`MAX_DELAY`]. Poses held back by
/// the server's rate (an avatar in view, or far in a party) arrive 70 to 350 ms apart, and the
/// stream never extrapolates, so a delay under the gap stands still and then jumps.
pub fn delay_for(gap: Option<f64>) -> f64 {
    match gap {
        Some(g) if g.is_finite() => (g * GAP_MARGIN).clamp(DELAY, MAX_DELAY),
        _ => DELAY,
    }
}

/// The recent gap between poses after one more of `g` seconds: a longer gap is taken at once
/// and a shorter one is followed slowly, so one early pose does not shrink the delay. What is
/// kept is at most what [`delay_for`] can use ([`MAX_DELAY`] over [`GAP_MARGIN`]), so a hitch
/// on the sender's side fades within a few poses. A gap that is not a positive number under
/// [`GAP_MAX`] leaves it as it was.
fn next_gap(prev: Option<f64>, g: f64) -> Option<f64> {
    if !(g > 0.0 && g <= GAP_MAX) {
        return prev;
    }
    let g = g.min(MAX_DELAY / GAP_MARGIN);
    Some(match prev {
        Some(p) if g < p => p + (g - p) * 0.1,
        _ => g,
    })
}

/// Turns pose arrival times into a smooth "sender time to show now", [`delay_for`] its recent
/// gap between poses behind (at least [`DELAY`]).
#[derive(Debug)]
pub struct Playout {
    /// sender time minus local time, from the fastest recent arrivals
    offset: Option<f64>,
    /// sender time being shown
    play: Option<f64>,
    /// sender time of the newest pose heard
    newest: Option<f64>,
    /// the recent gap between poses, in sender seconds
    gap: Option<f64>,
    /// how far behind the sender the avatar is shown now
    delay: f64,
}

impl Default for Playout {
    fn default() -> Self {
        Playout { offset: None, play: None, newest: None, gap: None, delay: DELAY }
    }
}

impl Playout {
    /// A pose for sender time `sent` arrived at local time `now`.
    pub fn heard(&mut self, sent: f64, now: f64) {
        // gaps are in sender time, so network jitter does not read as a slow sender; a late or
        // repeated pose adds none
        if self.newest.is_none_or(|n| sent > n) {
            if let Some(n) = self.newest {
                self.gap = next_gap(self.gap, sent - n);
            }
            self.newest = Some(sent);
        }
        let o = sent - now;
        self.offset = Some(match self.offset {
            None => o,
            // the earliest-arriving poses carry the least delay; drift down slowly so a lasting
            // rise in delay is followed within a few seconds
            Some(p) if o > p => o,
            Some(p) => p - (p - o).min(0.0005),
        });
    }

    /// Sender time to show at local time `now`, a frame of `dt` after the last call. Runs up to
    /// 1% fast or slow to close a gap, and up to 20% ([`DELAY_SLEW`]) while the delay moves;
    /// jumps only if more than 250 ms off.
    pub fn at(&mut self, now: f64, dt: f64) -> Option<f64> {
        let offset = self.offset?;
        // a new delay is taken up gradually, and the shown time moves by the same step, so the
        // 1% rule below only has the arrival jitter left to follow
        let step = (delay_for(self.gap) - self.delay).clamp(-DELAY_SLEW * dt.max(0.0), DELAY_SLEW * dt.max(0.0));
        self.delay += step;
        let target = now + offset - self.delay;
        let p = match self.play {
            None => target,
            Some(p) => {
                let p = p + dt - step;
                let err = target - p;
                if err.abs() > 0.25 {
                    target
                } else {
                    p + err.clamp(-0.01 * dt, 0.01 * dt)
                }
            }
        };
        self.play = Some(p);
        Some(p)
    }
}

/// A pose at rest, with a plain face: a player whose own avatar has not loaded yet.
pub fn resting(tick: u64, who: u8) -> Pose {
    let shows = ["eyes_open", "brows_normal", "mouth_flat"];
    let face = FACE_PARTS.iter().enumerate().filter(|(_, p)| shows.contains(p)).fold(0, |m, (i, _)| m | 1 << i);
    Pose { tick, who, root: proto::pack(&Transform::default()), camera: None, face, nodes: Vec::new() }
}

/// A pose of `rig` as it stands now.
pub fn capture(
    tick: u64,
    who: u8,
    root: Entity,
    rig: &Rig,
    camera: Option<Transform>,
    tf: &Query<&Transform>,
) -> Pose {
    let now: Vec<Transform> = rig
        .entities
        .iter()
        .zip(&rig.rest)
        .map(|(e, r)| e.and_then(|e| tf.get(e).ok().copied()).unwrap_or(*r))
        .collect();
    let face = rig
        .faces
        .iter()
        .filter(|(e, _)| tf.get(*e).is_ok_and(|t| t.scale.x > 0.5))
        .fold(0, |m, (_, bit)| m | bit);
    Pose {
        tick,
        who,
        root: proto::pack(&tf.get(root).copied().unwrap_or_default()),
        camera: camera.as_ref().map(proto::pack),
        face,
        nodes: proto::diff(&rig.rest, &now),
    }
}

/// Loads a network avatar's model and finds its rig once it has spawned.
pub fn load_remotes(
    mut remotes: Query<(Entity, &mut Remote)>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut commands: Commands,
) {
    for (e, mut r) in &mut remotes {
        if r.rig.as_ref().is_some_and(|g| g.complete()) {
            continue;
        }
        let Some(gltf) = gltfs.get(&r.gltf) else { continue };
        match r.inner {
            None => {
                let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned()) else {
                    continue;
                };
                // the marker is inert unless the game runs the bevel pass (`--bevel on`)
                let inner = commands
                    .spawn((WorldAssetRoot(scene), Transform::default(), ChildOf(e)))
                    .observe(crate::bevel::mark_bevellable)
                    .id();
                r.inner = Some(inner);
            }
            Some(inner) => {
                if let Some(rig) = rig(gltf, &nodes, inner, &children, &names) {
                    debug(|| format!("remote {} rig: {} nodes", r.model, rig.entities.len()));
                    r.rig = Some(rig);
                }
            }
        }
    }
}

/// Write a blend of two poses onto a rig.
pub fn put<F: QueryFilter>(
    rig: &Rig,
    root: Entity,
    a: &Pose,
    b: &Pose,
    s: f32,
    tf: &mut Query<&mut Transform, F>,
) {
    let pa = proto::apply(&rig.rest, &a.nodes);
    let pb = proto::apply(&rig.rest, &b.nodes);
    for ((e, x), y) in rig.entities.iter().zip(&pa).zip(&pb) {
        if let Some(mut t) = e.and_then(|e| tf.get_mut(e).ok()) {
            *t = blend_transform(x, y, s);
        }
    }
    if let Ok(mut t) = tf.get_mut(root) {
        *t = blend_transform(&proto::unpack(&a.root), &proto::unpack(&b.root), s);
    }
    // face parts switch at the pose's own tick
    let mask = if s < 1.0 { a.face } else { b.face };
    for (e, bit) in &rig.faces {
        if let Ok(mut t) = tf.get_mut(*e) {
            t.scale = if mask & bit != 0 { Vec3::ONE } else { Vec3::ZERO };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds poses `every` sender-seconds apart for `secs`, shows them at 60 Hz, and returns
    /// the longest stretch (seconds) the shown time stood past the newest pose heard.
    fn longest_hold(every: f64, secs: f64) -> f64 {
        let mut c = Playout::default();
        let dt = 1.0 / 60.0;
        let (mut now, mut next, mut newest) = (0.0, 0.0, f64::NEG_INFINITY);
        let (mut held, mut worst) = (0.0, 0.0f64);
        while now < secs {
            while next <= now {
                c.heard(next, now);
                newest = next;
                next += every;
            }
            if let Some(t) = c.at(now, dt) {
                // only judge once the delay has settled
                if now > 6.0 {
                    if t > newest {
                        held += dt;
                        worst = worst.max(held);
                    } else {
                        held = 0.0;
                    }
                }
            }
            now += dt;
        }
        worst
    }

    #[test]
    fn delay_follows_the_gap() {
        assert_eq!(delay_for(None), DELAY);
        assert_eq!(delay_for(Some(f64::NAN)), DELAY);
        assert_eq!(delay_for(Some(0.033)), DELAY);
        assert!((delay_for(Some(0.2)) - 0.3).abs() < 1e-9);
        assert_eq!(delay_for(Some(0.9)), MAX_DELAY);
        assert_eq!(delay_for(Some(MAX_DELAY / GAP_MARGIN)), MAX_DELAY);
    }

    #[test]
    fn a_longer_gap_counts_at_once_and_a_shorter_one_slowly() {
        assert_eq!(next_gap(None, 0.2), Some(0.2));
        assert_eq!(next_gap(Some(0.1), 0.2), Some(0.2));
        let down = next_gap(Some(0.2), 0.1).unwrap();
        assert!(down < 0.2 && down > 0.18);
        // silences, repeats and nonsense leave it as it was
        assert_eq!(next_gap(Some(0.2), 5.0), Some(0.2));
        assert_eq!(next_gap(Some(0.2), 0.5), Some(0.2));
        // a gap is kept only as far as the delay can use it
        assert_eq!(next_gap(None, 0.4), Some(MAX_DELAY / GAP_MARGIN));
        assert_eq!(next_gap(Some(0.2), 0.0), Some(0.2));
        assert_eq!(next_gap(Some(0.2), f64::NAN), Some(0.2));
        assert_eq!(next_gap(None, -1.0), None);
    }

    #[test]
    fn a_fast_sender_keeps_the_base_delay() {
        let mut c = Playout::default();
        for i in 0..30 {
            c.heard(i as f64 / 30.0, i as f64 / 30.0);
        }
        let t = c.at(1.0, 1.0 / 60.0).unwrap();
        assert!((t - (1.0 - DELAY)).abs() < 1e-9, "{t}");
    }

    #[test]
    fn slow_senders_do_not_stand_still() {
        // Every(3) at the 25 Hz flush: ~120 ms; Party(6): ~240 ms
        for every in [0.12, 0.24] {
            let held = longest_hold(every, 20.0);
            assert_eq!(held, 0.0, "gap {every}: stood past the newest pose for {held} s");
        }
    }

    #[test]
    fn a_silence_does_not_set_the_delay() {
        let mut c = Playout::default();
        c.heard(0.0, 0.0);
        c.heard(0.033, 0.033);
        c.heard(30.0, 30.0);
        assert_eq!(delay_for(c.gap), DELAY);
        c.heard(30.0, 30.1); // a repeat adds no gap
        assert_eq!(delay_for(c.gap), DELAY);
    }

    #[test]
    fn the_delay_changes_gradually() {
        let mut c = Playout::default();
        c.heard(0.0, 0.0);
        c.heard(0.3, 0.3);
        let before = c.at(0.3, 1.0 / 60.0).unwrap();
        let after = c.at(0.3 + 1.0 / 60.0, 1.0 / 60.0).unwrap();
        // the shown time still moves forward, and by less than a frame while the delay grows
        assert!(after > before && after - before < 1.0 / 60.0);
        assert!(c.delay > DELAY && c.delay < MAX_DELAY);
    }

    /// A 30 Hz sender under the server's 25 Hz flush: gaps of 33, 33, 33, 33, 67 ms.
    fn real_gaps() -> impl Iterator<Item = f64> {
        [0.033, 0.033, 0.033, 0.033, 0.067].into_iter().cycle()
    }

    #[test]
    fn a_full_rate_sender_stays_near_the_base_delay() {
        let mut c = Playout::default();
        let (mut t, mut worst) = (0.0, 0.0f64);
        for (i, g) in real_gaps().take(300).enumerate() {
            t += g;
            c.heard(t, t);
            c.at(t, g);
            if i > 20 {
                worst = worst.max(c.delay);
            }
        }
        assert!(worst <= 0.15, "{worst}");
    }

    #[test]
    fn one_hitch_does_not_lift_a_full_rate_delay_for_long() {
        let mut c = Playout::default();
        let mut t = 0.0;
        let step = |c: &mut Playout, g: f64, t: &mut f64| {
            *t += g;
            c.heard(*t, *t);
            c.at(*t, g);
        };
        for g in real_gaps().take(100) {
            step(&mut c, g, &mut t);
        }
        // the sender stalls for half a second, which is a silence
        step(&mut c, 0.5, &mut t);
        assert!(delay_for(c.gap) <= 0.15);
        // a hitch just under the limit is kept only as far as the delay can use it, and gone
        // within a second and a half
        step(&mut c, 0.35, &mut t);
        let mut after = 0.0;
        for g in real_gaps() {
            if after >= 1.5 {
                break;
            }
            step(&mut c, g, &mut t);
            after += g;
        }
        assert!(c.delay <= 0.15, "{}", c.delay);
    }
}
