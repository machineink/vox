//! Your avatar in the world, and everyone else's: attaching the model, sending poses, playing
//! back the others'.

use super::*;

/// Put your character under a walker that moves through the world (again after a model
/// change), and find its nodes for sending poses.
pub fn attach(
    mut w: ResMut<WorldClient>,
    av: Res<crate::LocalAvatar>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<bevy::gltf::GltfNode>>,
    children: Query<&Children>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    if !w.active() {
        return;
    }
    let walker = match w.walker {
        Some(e) => e,
        None => {
            let e = commands.spawn((Walker, Transform::default(), Visibility::default(), Name::new("walker"))).id();
            w.walker = Some(e);
            e
        }
    };
    let Some(root) = av.root else { return };
    if parents.get(root).map(|p| p.parent()) != Ok(walker) {
        commands.entity(root).insert(ChildOf(walker));
    }
    if w.rig.as_ref().is_some_and(|(r, g)| *r == root && g.complete()) {
        return;
    }
    let (true, Some(gh)) = (av.ready, av.gltf.as_ref()) else { return };
    let Some(gltf) = gltfs.get(gh) else { return };
    if let Some(rig) = net::rig(gltf, &nodes, root, &children, &names) {
        w.rig = Some((root, rig));
    }
}

/// Your own mouth, from your microphone (see [`crate::voice::lipsync`]). It runs before the
/// pose is sent, so the others see it.
pub fn local_mouth(
    w: Res<WorldClient>,
    drivers: Res<crate::voice::lipsync::MouthDrivers>,
    mut saved: Local<Vec<(Entity, Vec3)>>,
    mut tf: Query<&mut Transform>,
) {
    let Some((_, rig)) = &w.rig else { return };
    let mouth = drivers.shown_local(w.now());
    crate::voice::lipsync::local_face(rig, mouth, &mut saved, &mut tf);
}

/// Send your pose 30 times a second: where you stand, which way you face, and the body.
pub fn send_pose(mut w: ResMut<WorldClient>, tf: Query<&Transform>) {
    // (not before the link's Hello: the world refuses anything first, see `allowed_before_hello`)
    if !w.ready || !w.session.greeted() || w.link.is_none() || w.watch {
        return;
    }
    let now = w.now();
    if now - w.last_pose < POSE_EVERY {
        return;
    }
    w.last_pose = now;
    // the commands go first, on the same socket: the server judges a pose against the command it
    // follows (`world/walk.rs`), so it must already have them
    let sent = w.predict.take_input();
    let felt = w.predict.felt(&sent);
    for (first, cmds) in sent {
        w.send(&ToServer::Input { first, cmds });
    }
    let tick = (now * HZ) as u64;
    // until the avatar has loaded, a pose at rest: the server moves only a player it can show
    let pose = match &w.rig {
        Some((root, rig)) => net::capture(tick, net::WORLD_PLAYER, *root, rig, None, &tf),
        None => net::resting(tick, net::WORLD_PLAYER),
    };
    let at = Vec3::from(w.body.pos) * w.block_size;
    let placed = Placed { at: at.to_array(), yaw: w.yaw, pose };
    let blob = felt.map_or_else(|| placed.blob(), |f| placed.blob_with(&f));
    let pos = w.body.pos;
    w.send(&ToServer::Pose { at: pos, blob });
}

/// How long (seconds) a player may send no pose before they are hidden. With pose interest on,
/// the server stops sending poses of a player who walks out of range, and without this their
/// avatar would stand frozen where the last pose left it.
const SILENT_AFTER: f64 = 2.0;

impl Other {
    /// Whether this player has posted before but not for longer than [`SILENT_AFTER`]. One that
    /// never posted is not "silent": it stays parked where `Joined` put it (receive.rs).
    pub(super) fn silent(&self, now: f64) -> bool {
        !self.places.is_empty() && now - self.last_pose_at > SILENT_AFTER
    }
}

/// Everyone else, 0.1 to 0.4 s behind (by how far apart their poses come), blended between their nearest poses.
pub fn apply_others(
    mut w: ResMut<WorldClient>,
    time: Res<Time<Real>>,
    remotes: Query<&Remote>,
    mouths: Option<Res<crate::voice::lipsync::MouthDrivers>>,
    mut tf: Query<&mut Transform, Without<crate::WorldCamera>>,
    mut vis: Query<&mut Visibility>,
) {
    if !w.ready {
        return;
    }
    let now = w.now();
    let dt = time.delta_secs_f64();
    for (id, o) in w.others.iter_mut() {
        let Some(e) = o.entity else { continue };
        // a silent avatar is hidden, not moved: the next pose shows it again where it now is
        let silent = o.silent(now);
        if let Ok(mut v) = vis.get_mut(e) {
            v.set_if_neq(if silent { Visibility::Hidden } else { Visibility::Inherited });
        }
        if silent {
            continue;
        }
        let Some(t) = o.stream.clock.at(now, dt) else { continue };
        let tick = t * HZ;
        let Some((a, b, s)) = o.stream.around(tick) else { continue };
        let place = |tick: u64| o.places.iter().find(|p| p.0 == tick).map(|p| (p.1, p.2));
        if let (Some(pa), Some(pb)) = (place(a.tick), place(b.tick)) {
            if let Ok(mut t) = tf.get_mut(e) {
                t.translation = pa.0.lerp(pb.0, s);
                t.rotation = Quat::from_rotation_y(pa.1).slerp(Quat::from_rotation_y(pb.1), s);
            }
        }
        while o.places.len() > 2 && o.places[1].0 < a.tick {
            o.places.pop_front();
        }
        if let Ok(r) = remotes.get(e)
            && let (Some(inner), Some(rig)) = (r.inner, &r.rig)
        {
            net::put(rig, inner, &a, &b, s, &mut tf);
            // the mouth from their voice goes on after the pose's own face mask
            let mouth = mouths.as_ref().map_or(vox_voice::lipsync::Mouth::Rest, |m| m.shown_remote(*id, now));
            crate::voice::lipsync::set_face(rig, mouth, &mut tf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    /// A world with player 7 whose newest pose came `ago` seconds ago.
    fn posted(ago: f64) -> WorldClient {
        let mut w = WorldClient::new(None, "me".into());
        w.joined(7, "Ann".into(), entity(1));
        let now = w.now();
        let o = w.others.get_mut(&7).unwrap();
        o.places.push_back((1, Vec3::new(4.0, 0.0, 4.0), 0.0));
        o.last_pose_at = now - ago;
        w
    }

    #[test]
    fn stale_remote_is_absent_from_others_at_after_two_seconds() {
        assert_eq!(posted(0.5).others_at().len(), 1);
        assert!(posted(3.0).others_at().is_empty());
    }

    #[test]
    fn stale_remote_that_never_posted_is_not_silent() {
        let mut w = WorldClient::new(None, "me".into());
        w.joined(7, "Ann".into(), entity(1));
        assert!(!w.others[&7].silent(w.now() + 60.0));
    }

    #[test]
    fn stale_remote_is_hidden_then_shown_by_the_next_pose() {
        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin);
        let e = app.world_mut().spawn((Transform::default(), Visibility::default())).id();
        let mut w = posted(3.0);
        w.ready = true;
        w.others.get_mut(&7).unwrap().entity = Some(e);
        app.insert_resource(w);
        app.add_systems(Update, apply_others);

        app.update();
        assert_eq!(app.world().get::<Visibility>(e), Some(&Visibility::Hidden));

        // a pose arrives: the time of the newest one is now
        let mut w = app.world_mut().resource_mut::<WorldClient>();
        let now = w.now();
        w.others.get_mut(&7).unwrap().last_pose_at = now;
        app.update();
        assert_eq!(app.world().get::<Visibility>(e), Some(&Visibility::Inherited));
        assert_eq!(app.world().resource::<WorldClient>().others_at().len(), 1);
    }

    #[test]
    fn a_pose_after_a_silence_forgets_the_old_ones() {
        let mut w = posted(3.0);
        let now = w.now();
        let root = crate::proto::Packed { rot: crate::proto::Rot(0, [0; 3]), pos: [0; 3], scale: [0; 3] };
        let pose = |tick| crate::proto::Pose { tick, who: 1, root, camera: None, face: 0, nodes: vec![] };
        w.others.get_mut(&7).unwrap().stream.push(pose(1), now - 3.0);
        let placed = Placed { at: [40.0, 0.0, 4.0], yaw: 0.0, pose: pose(200) };
        w.take_pose(7, placed, now);
        let o = &w.others[&7];
        assert_eq!(o.places.len(), 1);
        assert_eq!(o.places[0].0, 200);
        assert_eq!(o.stream.poses.len(), 1);
        assert_eq!(o.stream.poses[0].tick, 200);
        assert!(!o.silent(now));
    }

    /// Before your avatar has loaded a pose goes all the same, one the server can show the others, so
    /// that it walks your body and does not pull you back (vox-1eg.17).
    #[test]
    fn a_pose_goes_out_before_the_avatar_has_loaded_with_what_the_steps_felt() {
        let mut app = App::new();
        let mut w = WorldClient { ready: true, ..WorldClient::default() };
        w.link = Some(super::super::link::open_link("ws://127.0.0.1:9/ws".into()));
        w.session.greet();
        assert!(w.rig.is_none());
        w.body.pos = [4.0, 0.0, 8.0];
        w.last_pose = -1.0;
        let first = w.predict.push_felt(Default::default(), [5, -6]);
        app.insert_resource(w);
        app.add_systems(Update, send_pose);
        app.update();
        let w = app.world().resource::<WorldClient>();
        let sent: Vec<ToServer> = w.sent.lock().unwrap().iter().map(|b| vox_core::wire::decode(b).unwrap()).collect();
        let [ToServer::Input { first: f, .. }, ToServer::Pose { at, blob }] = &sent[..] else { panic!("{sent:?}") };
        assert_eq!((*f, *at), (first, [4.0, 0.0, 8.0]));
        let s = vox_core::pose::Sent::read(blob).expect("a pose the others can draw");
        assert_ne!(s.placed.pose.face, 0, "a face shows");
        assert_eq!(s.felt.unwrap().each().collect::<Vec<_>>(), [(first, [5, -6])]);
    }
}
