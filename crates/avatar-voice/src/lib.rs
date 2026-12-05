//! avatar-voice: a temporary re-export of the analysis modules, which now live in `vox-voice`.
//!
//! Callers move to `vox_voice` and this crate is removed (docs/design/voice-crate.md).

pub use vox_voice::{detect, lipsync, voice, wav};
