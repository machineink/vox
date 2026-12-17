//! Support bundles: what a player sends when Vox crashes, and the rules that keep secrets out of it.
//!
//! The design is docs/design/support-bundles.md. This crate holds the parts that do not need an
//! engine: the manifest ([`manifest`]), the crash record and the run marker ([`crash`]), the
//! scrubber that runs on the player's machine before anything is written ([`scrub`]), and the
//! zip bundle with its caps, built and read back with checks ([`bundle`], native only), and the
//! session's performance record ([`perf`]) and a timed performance capture ([`capture`]).

pub mod capture;
pub mod crash;
pub mod journal;
pub mod manifest;
pub mod perf;
pub mod scrub;

#[cfg(not(target_arch = "wasm32"))]
pub mod bundle;

/// The servers' side: the panic hook and the bundle for `--support-bundle` (native only).
#[cfg(not(target_arch = "wasm32"))]
pub mod server;
