//! The world thread's unit tests, moved out of `world.rs` a module per file (vox-21n.18). Each file
//! reads the world module's items, private ones included, with `use crate::world::*`.

mod idem;
mod kept;
mod build_queue;
mod borrowed;
mod border;
mod net;
mod prestep;
mod planet_weather;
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
mod water;
mod queue;
mod light;
mod light_queue;
mod far_measure;
mod waypoints;
