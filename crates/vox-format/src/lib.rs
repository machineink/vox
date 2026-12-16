//! vox-format: how a Vox world is stored and sent (see `docs/design/world-format.md`).
//!
//! - [`zone`]: a zone (16 × 16 chunk columns, 128 m across at quarter-metre blocks) as one
//!   compressed blob: its edited chunks in vox-core's run-length encoding, and its entities
//!   (portals, spawns, objectives, settings) as postcard records, each section compressed
//!   separately, with a hash that is its address.
//! - [`region`]: a region (32 × 32 zones, 4,096 m across) as a small blob of its
//!   zones' hashes, itself addressed by hash.
//! - [`store`]: where blobs live (a folder, or an Oxen repository with a commit per snapshot,
//!   behind the same trait; object storage next), and snapshots: manifests of region hashes,
//!   kept for a week, restorable.
//! - [`oxen`]: the Oxen store, with history older than the week squashed away.
//! - [`pack`] (native only): a content pack's zip, unpacked only if it passes every rule of
//!   `docs/design/content-packs.md` section i.
//! - [`prop`]: a prop (its `vox-art` definition and voxels) as a `VOXP` blob named by its
//!   version, and the catalogue of accepted props.
//! - [`script`]: a script's source as a checked, content-addressed blob (size, UTF-8, no control
//!   characters), named like zones and props; the store keeps the ones snapshots name.
//! - [`level`]: a world as a folder: `world.ron` for what people read, and the blocks as zone
//!   blobs in `zones/`. A JSON level converts to a folder and back.
//!
//! Zones carry their entities (format 2; format 1 blobs still read). Structures as files come
//! next.

#[cfg(not(target_arch = "wasm32"))]
pub mod oxen;
pub mod level;
#[cfg(not(target_arch = "wasm32"))]
pub mod pack;
pub mod prop;
pub mod region;
pub mod script;
pub mod store;
pub mod template;
pub mod zone;

pub use region::{Region, RegionKey, region_of, region_of_zone};
pub use zone::{Zone, ZoneKey, zone_of};
#[cfg(not(target_arch = "wasm32"))]
pub use oxen::OxenStore;
pub use store::{BlobStore, DirStore, Extra, Hash, Manifest, Snapshots};

/// A blob or manifest that can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

pub(crate) fn err<T>(s: impl Into<String>) -> Result<T, Error> {
    Err(Error(s.into()))
}
