//! A planet that takes up templates saved since the host started (docs/design/world-generators.md,
//! "Planet templates without a restart"). A planet resolves its `sites` and `cities` against the
//! template pools once, at the host's start, and its villages are planned from the same pools. An
//! editor saving a template afterwards used to change only worlds that started later; the planet's
//! tiles kept the pools they were made with. Now each tile reads the planet through a [`Reload`]
//! when it starts: if the templates folder has changed (a file's name, size or time), the planet is
//! copied, resolved again against the base pools with the saved templates over them, and kept for
//! the next tile. A tile already running keeps what it started with until it next starts, because
//! changing the ground under players would also change the chunks it has sent.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use vox_core::generator::TemplatePools;
use vox_core::planet::Planet;

/// What a templates folder looks like: each file's name, size and time, in name order.
type Stamp = Vec<(std::ffi::OsString, u64, Option<SystemTime>)>;

fn stamp_of(dir: &std::path::Path) -> Stamp {
    // the folder's entries and, inside each template's folder, its files: a template saved again under
    // its name changes a file in its folder, not the folder's own entry
    fn entry(
        e: &std::fs::DirEntry,
        prefix: &std::path::Path,
    ) -> (std::ffi::OsString, u64, Option<SystemTime>) {
        let m = e.metadata().ok();
        (
            prefix.join(e.file_name()).into_os_string(),
            m.as_ref().map_or(0, |m| m.len()),
            m.and_then(|m| m.modified().ok()),
        )
    }
    let mut out: Stamp = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        out.push(entry(&e, std::path::Path::new("")));
        if e.path().is_dir() {
            let inner = std::path::PathBuf::from(e.file_name());
            out.extend(
                std::fs::read_dir(e.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|f| entry(&f, &inner)),
            );
        }
    }
    out.sort();
    out
}

/// One planet's current ground, and what to remake it from.
pub struct Reload {
    /// the planet's id, which its tiles' ids are named by
    pub name: String,
    base: TemplatePools,
    dir: PathBuf,
    now: Mutex<(Stamp, Arc<Planet>)>,
}

impl Reload {
    /// `planet` was resolved against `base` and the saved templates in `dir` as they were now.
    pub fn new(name: String, base: TemplatePools, dir: PathBuf, planet: Arc<Planet>) -> Reload {
        let stamp = stamp_of(&dir);
        Reload {
            name,
            base,
            dir,
            now: Mutex::new((stamp, planet)),
        }
    }

    /// The planet as the saved templates make it now. Reads the folder (blocking work) and, when it
    /// changed, resolves the planet's sites again.
    pub fn current(&self) -> Arc<Planet> {
        let stamp = stamp_of(&self.dir);
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        if now.0 != stamp {
            let pools = self
                .base
                .merged(&vox_format::template::load_pools(&self.dir));
            let mut planet = (*now.1).clone();
            for why in planet.set_sites(&pools) {
                tracing::warn!("vox-host: the planet \"{}\": {why}", self.name);
            }
            *now = (stamp, Arc::new(planet));
        }
        now.1.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::planet::{Params, sites::SiteSpec};
    use vox_core::{CHUNK, ChunkKey};

    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let (src, dst) = (e.path(), to.join(e.file_name()));
            if src.is_dir() {
                copy(&src, &dst);
            } else {
                std::fs::copy(&src, &dst).unwrap();
            }
        }
    }

    /// The blocks a planet's chunks hold around the site, to tell two planets apart.
    fn around(p: &Planet, tile: [i32; 2], pal: &[String]) -> usize {
        let mut n = 0;
        for ky in -6..40 {
            let ch = p.chunk(tile, ChunkKey([-1, ky, -1]), pal);
            n += (0..CHUNK)
                .flat_map(|y| (0..CHUNK).flat_map(move |z| (0..CHUNK).map(move |x| [x, y, z])))
                .filter(|&c| ch.get(c) != 0)
                .count();
        }
        n
    }

    #[test]
    fn a_template_saved_after_the_start_is_in_the_planet_a_tile_reads_next() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let pal =
            vox_core::palette_names(&std::fs::read_to_string(data.join("blocks.json")).unwrap())
                .unwrap();
        let all = vox_format::template::load_pools(&data.join("templates"));
        let site = |tile: [i32; 2]| Params {
            sites: vec![SiteSpec {
                template: "shrine".into(),
                tile,
                at: [-4, -4],
                seed: 1,
            }],
            ..Params::default()
        };
        // a dry tile where the shrine stands, found with every template in hand
        let tile = (0..32)
            .flat_map(|j| (0..60).map(move |i| [i, j]))
            .find(|&t| {
                Planet::new(7, [64, 32], site(t))
                    .unwrap()
                    .set_sites(&all)
                    .is_empty()
            })
            .expect("a dry tile");
        // the host started with no shrine, so the planet dropped the site
        let none = TemplatePools::default();
        let mut planet = Planet::new(7, [64, 32], site(tile)).unwrap();
        assert!(!planet.set_sites(&none).is_empty(), "no shrine, no site");
        let saved = std::env::temp_dir().join(format!("vox-host-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&saved);
        std::fs::create_dir_all(&saved).unwrap();
        let reload = Reload::new("t".into(), none, saved.clone(), Arc::new(planet));
        let before = reload.current();
        assert!(
            Arc::ptr_eq(&before, &reload.current()),
            "nothing changed: the same planet"
        );
        let blocks_before = around(&before, tile, &pal);
        // an editor saves the shrine
        copy(&data.join("templates/shrine"), &saved.join("shrine"));
        let after = reload.current();
        assert!(
            !Arc::ptr_eq(&before, &after),
            "a new template: a new planet"
        );
        assert!(
            around(&after, tile, &pal) > blocks_before,
            "the shrine is in the ground now"
        );
        assert!(
            Arc::ptr_eq(&after, &reload.current()),
            "and it is kept for the next tile"
        );
        let _ = std::fs::remove_dir_all(&saved);
    }
}
