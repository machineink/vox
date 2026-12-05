//! Agents (NPCs and automata) on the server. Their moves live here; the world does not call
//! them yet (vox-agt.14 wires them in).

// not called by the world until vox-agt.14; the tests use it
#[allow(dead_code)]
pub(crate) mod steer;
// not called by the world until vox-agt.14; the tests use it
#[allow(dead_code)]
pub(crate) mod cache;
// not called by the world until vox-agt.14; the tests use it
#[allow(dead_code)]
pub(crate) mod ground;
