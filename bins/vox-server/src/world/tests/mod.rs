//! The world thread's unit tests, moved out of `world.rs` a module per file (vox-21n.18). Each file
//! reads the world module's items, private ones included, with `use crate::world::*`.

mod idem;
mod kept;
mod kept_vitals;
mod build_queue;
mod borrowed;
mod border;
mod net;
mod prestep;
mod planet_weather;
mod planet_water;
mod catch_up;
mod lightning_dice;
mod seed;
mod seed_world;
mod level_sync;
mod voice;
mod state;
mod fire;
mod lightning;
mod snow;
mod wet;
mod palette;
mod circuit;
mod pack;
mod script_index;
mod persist;
mod trigger_owner;
mod switch_off;
mod pack_script;
mod script_upload;
mod copy_paste;
mod laws;
mod villages;
mod agent_place;
mod guards;
mod water;
mod queue;
mod light;
mod light_queue;
mod far_measure;
mod planet_waypoints;
mod waypoints;
mod resume;
mod prepare;
mod inventory;
mod combat;
mod combat_seams;
mod governor;
mod pose_interest;
mod walk;
mod walk_shapes;
mod encounters;
mod rewind;

/// A pose others can be shown: whole, and with a later tick than any before it.
fn shown_pose() -> vox_core::pose::Placed {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TICK: AtomicU64 = AtomicU64::new(1);
    pose_at_tick(TICK.fetch_add(1, Ordering::Relaxed))
}

/// Its blob.
fn shown_blob() -> Vec<u8> {
    shown_pose().blob()
}

/// A whole pose with this tick.
fn pose_at_tick(tick: u64) -> vox_core::pose::Placed {
    use vox_core::pose::{Packed, Placed, Pose, Rot};
    let root = Packed { rot: Rot(3, [0; 3]), pos: [0; 3], scale: [1024; 3] };
    Placed { at: [0.0; 3], yaw: 0.0, pose: Pose { tick, who: 1, root, camera: None, face: 0, nodes: Vec::new() } }
}
