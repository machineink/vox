use super::super::{Placed, WorldClient};
use crate::proto::{Packed, Pose, Rot};
use bevy::prelude::Vec3;

#[test]
fn a_pose_with_an_elsewhere_offset_is_placed_at_at_plus_offset() {
    let mut w = WorldClient::new(None, "me".into());
    w.add_other_for_test(7, "Ann");
    // 1024 blocks west is 256 m at a quarter of a metre a block
    w.elsewhere(7, [-1024, 0, 0]);
    let root = Packed { rot: Rot(0, [0; 3]), pos: [0; 3], scale: [0; 3] };
    let pose = Pose { tick: 5, who: 1, root, camera: None, face: 0, nodes: vec![] };
    w.take_pose(7, Placed { at: [300.0, 1.0, 2.0], yaw: 0.5, pose }, 1.0);
    let (tick, at, _) = w.others[&7].places.back().copied().unwrap();
    assert_eq!(tick, 5);
    assert!(at.distance(Vec3::new(300.0 - 256.0, 1.0, 2.0)) < 1e-3, "{at:?}");
}
