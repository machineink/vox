//! A planet's places bring their agents to its tile. A place is a world folder laid over a tile at
//! an origin: its agent files are the tile's (merged when several places share the tile), and its
//! placed agents move onto the tile with it, once. The meta row `place_agents:<name>` marks a place
//! whose agents are on the tile, so an agent an editor removes is not put back. A place with no
//! agents has no mark, so an agent added to its folder later still reaches the tile. The mark says
//! the place's agents were taken, not how many: an agent added to a place that is already marked
//! does not reach that tile (a new place, or an editor placing it on the tile, does).

use std::collections::BTreeMap;

use vox_format::level::AgentFiles;

/// The meta row that marks a place's agents as put on its tile.
pub(crate) fn mark(place: &str) -> String {
    format!("place_agents:{place}")
}

/// The union of the agent files of some places: each `(name, files)`. The same path with the same
/// text counts once; the same path with different text is an error naming both places and the path.
pub(crate) fn merged_sources(places: &[(&str, &AgentFiles)]) -> Result<BTreeMap<String, String>, String> {
    // path -> (the place that holds it first, its text)
    let mut out: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for &(name, files) in places {
        for (path, text) in &files.sources {
            match out.get(path.as_str()) {
                Some(&(first, held)) if held != text.as_str() => {
                    return Err(format!("places \"{first}\" and \"{name}\" both have {path}, with different text"));
                }
                Some(_) => {}
                None => {
                    out.insert(path.as_str(), (name, text.as_str()));
                }
            }
        }
    }
    Ok(out.into_iter().map(|(p, (_, t))| (p.to_string(), t.to_string())).collect())
}

/// The agent files of the planet tile `tile`: the merged files of the places `(name, tile, files)`
/// that lie on it. A clash, or files that do not check, is logged (naming `world`) and the tile
/// opens with no agent files.
pub(crate) fn tile_files(places: &[(&str, [i32; 2], &AgentFiles)], tile: [i32; 2], world: &str) -> AgentFiles {
    let here: Vec<(&str, &AgentFiles)> = places.iter().filter(|(_, t, _)| *t == tile).map(|&(name, _, files)| (name, files)).collect();
    if here.iter().all(|(_, f)| f.sources.is_empty()) {
        return AgentFiles::default();
    }
    match merged_sources(&here).and_then(AgentFiles::from_sources) {
        Ok(files) => files,
        Err(why) => {
            tracing::warn!("{world}: the agent files of the places on this tile can't be used ({why}): the tile opens with no agent files");
            AgentFiles::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(sources: &[(&str, &str)]) -> AgentFiles {
        AgentFiles { sources: sources.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn the_same_text_from_two_places_counts_once() {
        let a = files(&[("agents/defs.json", "{}")]);
        let b = files(&[("agents/defs.json", "{}"), ("agents/brains/w.json", "x")]);
        let merged = merged_sources(&[("hall", &a), ("annex", &b)]).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(merged["agents/defs.json"], "{}");
    }

    #[test]
    fn different_text_under_one_path_names_both_places_and_the_path() {
        let a = files(&[("agents/defs.json", "{}")]);
        let b = files(&[("agents/defs.json", "{\"version\":1}")]);
        let err = merged_sources(&[("hall", &a), ("annex", &b)]).unwrap_err();
        assert!(err.contains("hall") && err.contains("annex") && err.contains("agents/defs.json"), "{err}");
    }

    #[test]
    fn a_clash_on_a_tile_gives_no_files_and_other_tiles_are_not_read() {
        let a = files(&[("agents/defs.json", "{}")]);
        let b = files(&[("agents/defs.json", "{\"version\":1}")]);
        assert_eq!(tile_files(&[("hall", [1, 1], &a), ("annex", [1, 1], &b)], [1, 1], "test"), AgentFiles::default());
        assert_eq!(tile_files(&[("hall", [2, 1], &a)], [1, 1], "test"), AgentFiles::default());
    }
}
