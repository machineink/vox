//! Templates as folders (`docs/design/world-generators.md`, "Templates"): the description in
//! `template.ron` and the blocks as zone blobs in `zones/<x>_<z>.blocks`, the same blobs a world
//! folder keeps, so the geometry is compact and hash-addressable and never JSON. The type is
//! `vox_core::generator::Template`; this module reads and writes its folder, mirroring
//! [`crate::level::Level`]. Folders are untrusted input: sizes are capped, zone files must be
//! regular files named for their key, and the template is checked as it is built.

use crate::Error;
#[cfg(not(target_arch = "wasm32"))]
use crate::{level, zone::MAX_DATA};
use crate::zone::{Zone, ZoneKey, zone_of};
use std::collections::BTreeMap;
use vox_core::generator::{Template, TemplateSpec};
use vox_core::{Chunk, ChunkKey};

/// The description's file name.
pub const TEMPLATE_FILE: &str = "template.ron";
#[cfg(not(target_arch = "wasm32"))]
const ZONES_DIR: &str = "zones";
#[cfg(not(target_arch = "wasm32"))]
const BLOCKS_EXT: &str = ".blocks";
/// A template is at most 128 blocks a side: four chunks, so at most four zone files.
#[cfg(not(target_arch = "wasm32"))]
const MAX_ZONE_FILES: usize = 16;
#[cfg(not(target_arch = "wasm32"))]
const MAX_SPEC_BYTES: u64 = 64 << 10;

/// A template made from its description and zones, checked. Works in wasm too.
pub fn from_zones(spec: TemplateSpec, zones: &[Zone]) -> Result<Template, Error> {
    let mut chunks: Vec<(ChunkKey, Chunk)> = Vec::new();
    for z in zones {
        chunks.extend(z.decode_chunks()?);
    }
    Template::new(spec, chunks).map_err(|e| Error(e.0))
}

/// A template's zones: its chunks sorted into the zones that hold them.
pub fn to_zones(t: &Template) -> Vec<Zone> {
    let mut by_zone: BTreeMap<ZoneKey, Vec<(ChunkKey, &Chunk)>> = BTreeMap::new();
    for (k, c) in t.chunks() {
        by_zone.entry(zone_of(*k)).or_default().push((*k, c));
    }
    by_zone
        .into_iter()
        .map(|(key, mut chunks)| {
            chunks.sort_by_key(|(k, _)| (k.0[1], k.0[2], k.0[0]));
            Zone::from_chunks(key, 0, chunks)
        })
        .collect()
}

/// Reading and writing a template's folder (not built for wasm32: it uses the file system).
#[cfg(not(target_arch = "wasm32"))]
pub trait TemplateFolder: Sized {
    /// The template in `dir`: `template.ron` and `zones/*.blocks`. A zone file that is not named for
    /// its zone, a symlink, a file over its cap, more zone files than a template can need, or a
    /// template that does not check is refused.
    fn read_dir(dir: &std::path::Path) -> Result<Self, Error>;
    /// Writes the template to `dir`, replacing the zone files it holds.
    fn write_dir(&self, dir: &std::path::Path) -> Result<(), Error>;
}

#[cfg(not(target_arch = "wasm32"))]
impl TemplateFolder for Template {
    fn read_dir(dir: &std::path::Path) -> Result<Template, Error> {
        use std::fs;
        let text = level::read_capped(&dir.join(TEMPLATE_FILE), MAX_SPEC_BYTES)?;
        let text = String::from_utf8(text).map_err(|_| Error(format!("{TEMPLATE_FILE} isn't UTF-8")))?;
        let spec: TemplateSpec = ron::de::from_str(&text).map_err(|e| Error(format!("{TEMPLATE_FILE}: {e}")))?;
        let mut zones = Vec::new();
        let zones_dir = dir.join(ZONES_DIR);
        if zones_dir.is_dir() {
            let mut names = Vec::new();
            for entry in fs::read_dir(&zones_dir)? {
                let name = entry?.file_name().to_string_lossy().into_owned();
                if name.ends_with(BLOCKS_EXT) {
                    names.push(name);
                }
            }
            if names.len() > MAX_ZONE_FILES {
                return Err(Error(format!("{} has more than {MAX_ZONE_FILES} zone files", zones_dir.display())));
            }
            names.sort();
            for name in names {
                let bytes = level::read_capped(&zones_dir.join(&name), MAX_DATA as u64)?;
                let zone = Zone::decode(&bytes)?;
                if format!("{}{BLOCKS_EXT}", zone.key) != name {
                    return Err(Error(format!("zones/{name} holds zone {}", zone.key)));
                }
                zones.push(zone);
            }
        }
        from_zones(spec, &zones)
    }

    fn write_dir(&self, dir: &std::path::Path) -> Result<(), Error> {
        use std::fs;
        let zones_dir = dir.join(ZONES_DIR);
        fs::create_dir_all(&zones_dir)?;
        let mut keep = std::collections::BTreeSet::new();
        for z in to_zones(self) {
            let (blob, _) = z.encode()?;
            let name = format!("{}{BLOCKS_EXT}", z.key);
            fs::write(zones_dir.join(&name), blob)?;
            keep.insert(name);
        }
        // a zone file the template no longer has would read back as blocks it does not hold
        for entry in fs::read_dir(&zones_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(BLOCKS_EXT) && !keep.contains(&name) {
                fs::remove_file(entry.path())?;
            }
        }
        let text = ron::ser::to_string_pretty(&self.spec, ron::ser::PrettyConfig::default()).map_err(|e| Error(format!("{TEMPLATE_FILE}: {e}")))?;
        fs::write(dir.join(TEMPLATE_FILE), text)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Every template folder under `dir` (`<dir>/<name>/template.ron`), as the pools generators draw
/// from. A folder that does not read is logged and left out, so one broken template does not take a
/// host down; a missing `dir` is no templates.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_pools(dir: &std::path::Path) -> vox_core::generator::TemplatePools {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.join(TEMPLATE_FILE).is_file()).collect();
        paths.sort();
        for path in paths {
            match <Template as TemplateFolder>::read_dir(&path) {
                Ok(t) => found.push(std::sync::Arc::new(t)),
                Err(e) => eprintln!("vox-format: template {}: {e}", path.display()),
            }
        }
    }
    vox_core::generator::TemplatePools::from_templates(found)
}
