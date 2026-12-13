//! `vox-convert`: turns JSON levels into world folders, the format `vox_format::level::Level`
//! reads and writes. This is the conversion step of ADR 0008 decision 12 (levels as files; see
//! `docs/design/world-format.md`, "Levels as files").
//!
//! ```text
//! vox-convert <level.json> <out dir> [--blocks data/blocks.json]
//! vox-convert --all [--levels data/levels] [--out data/worlds] [--blocks data/blocks.json]
//! vox-convert --half <world folder> <out dir>
//! ```
//!
//! `--half` makes a world folder of quarter-metre blocks into one of half-metre blocks, once
//! (docs/design/world-block-size.md): each 2 x 2 x 2 cube becomes the block most of it was, and
//! places and sizes in blocks are halved. The Dark Sea becomes Tempest's first place this way.
//!
//! Each level is converted, written, read back, and compared with what was written; a folder
//! that does not read back the same is an error. `--all` converts every `*.json` under the
//! levels folder, subfolders kept: `dungeons/crypt.json` becomes `dungeons/crypt/`.
//! `data/levels/blocks.json` is a level too (a block showcase), so it is converted with the
//! rest. Paths default to the repository's `data/`. A level's block names are looked up in
//! `data/blocks.json`, and the folder keeps that list, so its ids match the JSON's. A level's
//! scripts are in `<stem>.scripts/` beside its JSON (`dungeons/crypt.scripts/` for
//! `dungeons/crypt.json`); a trigger's `script` names one file in it. A level's agent files are
//! in `<stem>.agents/` beside its JSON (`defs.json`, `brains/`, `profiles/`); a placed agent's
//! `def` must be one of its defs.

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use vox_core::CHUNK;
use vox_format::level::Level;

const USAGE: &str = "usage: vox-convert <level.json> <out dir> [--blocks <file>]\n       \
    vox-convert --all [--levels <folder>] [--out <folder>] [--blocks <file>]\n       \
    vox-convert --half <world folder> <out dir>";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Job {
    One {
        level: PathBuf,
        out: PathBuf,
        blocks: PathBuf,
    },
    All {
        levels: PathBuf,
        out: PathBuf,
        blocks: PathBuf,
    },
    Half {
        world: PathBuf,
        out: PathBuf,
    },
}

/// What one converted level came to, for the report line.
#[derive(Debug)]
struct Summary {
    name: String,
    zones: usize,
    blocks: usize,
    bytes: u64,
}

fn main() -> ExitCode {
    let job = match parse(std::env::args().skip(1)) {
        Ok(job) => job,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(job) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The repository root, from this crate's folder (`bins/vox-convert`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Job, String> {
    let mut all = false;
    let mut half = false;
    let mut levels_flag = None;
    let mut out_flag = None;
    let mut blocks_flag = None;
    let mut files = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--all" => all = true,
            "--half" => half = true,
            "--levels" | "--out" | "--blocks" => {
                let value = args.next().ok_or_else(|| format!("{arg} needs a path"))?;
                let slot = match arg.as_str() {
                    "--levels" => &mut levels_flag,
                    "--out" => &mut out_flag,
                    _ => &mut blocks_flag,
                };
                *slot = Some(PathBuf::from(value));
            }
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}")),
            _ => files.push(PathBuf::from(arg)),
        }
    }

    if half {
        if all || levels_flag.is_some() || out_flag.is_some() || blocks_flag.is_some() {
            return Err("--half takes only a world folder and an out folder".into());
        }
        return match <[PathBuf; 2]>::try_from(files) {
            Ok([world, out]) => Ok(Job::Half { world, out }),
            Err(_) => Err("give one world folder and one out folder".into()),
        };
    }
    let root = repo_root();
    let blocks = blocks_flag.unwrap_or_else(|| root.join("data/blocks.json"));
    if all {
        if !files.is_empty() {
            return Err("--all takes no level files".into());
        }
        let levels = levels_flag.unwrap_or_else(|| root.join("data/levels"));
        let out = out_flag.unwrap_or_else(|| root.join("data/worlds"));
        return Ok(Job::All {
            levels,
            out,
            blocks,
        });
    }
    if levels_flag.is_some() || out_flag.is_some() {
        return Err("--levels and --out go with --all".into());
    }
    match <[PathBuf; 2]>::try_from(files) {
        Ok([level, out]) => Ok(Job::One { level, out, blocks }),
        Err(_) => Err("give one level file and one out folder".into()),
    }
}

fn run(job: Job) -> Result<(), String> {
    match job {
        Job::Half { world, out } => {
            let s = halve(&world, &out)?;
            println!("{}", report_line(&out.display().to_string(), &s));
            Ok(())
        }
        Job::One { level, out, blocks } => {
            let palette = palette(&blocks)?;
            let s = convert(&level, &out, &palette)?;
            println!("{}", report_line(&out.display().to_string(), &s));
            Ok(())
        }
        Job::All {
            levels,
            out,
            blocks,
        } => {
            let palette = palette(&blocks)?;
            let mut files = Vec::new();
            json_files(&levels, &mut files)?;
            files.sort();
            if files.is_empty() {
                return Err(format!("no levels under {}", levels.display()));
            }
            let (mut total_blocks, mut total_bytes) = (0, 0);
            let mut failed = Vec::new();
            for json in &files {
                let rel = json
                    .strip_prefix(&levels)
                    .map_err(|e| e.to_string())?
                    .with_extension("");
                match convert(json, &out.join(&rel), &palette) {
                    Ok(s) => {
                        println!("{}", report_line(&rel.display().to_string(), &s));
                        total_blocks += s.blocks;
                        total_bytes += s.bytes;
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        failed.push(rel.display().to_string());
                    }
                }
            }
            if !failed.is_empty() {
                return Err(format!(
                    "{} of {} levels failed: {}",
                    failed.len(),
                    files.len(),
                    failed.join(", ")
                ));
            }
            println!(
                "{} levels, {total_blocks} blocks, {total_bytes} bytes",
                files.len()
            );
            Ok(())
        }
    }
}

/// Halve the world folder `world` into `out`, read it back and check it is the same.
fn halve(world: &Path, out: &Path) -> Result<Summary, String> {
    let fail = |what: &str, e: &dyn std::fmt::Display| format!("{}: {what}: {e}", world.display());
    let level = Level::read_dir(world).map_err(|e| fail("read", &e))?;
    let half = level.halved().map_err(|e| fail("halve", &e))?;
    half.write_dir(out).map_err(|e| fail("write", &e))?;
    let back = Level::read_dir(out).map_err(|e| fail("read back", &e))?;
    if canonical(&back) != canonical(&half) {
        return Err(fail("read back", &"the folder does not read back the same as the level"));
    }
    Ok(Summary {
        name: half.file.name.clone(),
        zones: half.zones.len(),
        blocks: count_blocks(&half).map_err(|e| fail("count", &e))?,
        bytes: dir_bytes(out).map_err(|e| fail("size", &e))?,
    })
}

fn report_line(place: &str, s: &Summary) -> String {
    format!(
        "{place}: \"{}\", {} zones, {} blocks, {} bytes",
        s.name, s.zones, s.blocks, s.bytes
    )
}

/// The block names from `blocks.json`, in id order.
fn palette(blocks: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(blocks).map_err(|e| format!("{}: {e}", blocks.display()))?;
    vox_core::palette_names(&text).map_err(|e| format!("{}: {e}", blocks.display()))
}

/// Convert one JSON level into `out`, read it back and check it is the same. Errors name the
/// level's JSON file.
fn convert(json: &Path, out: &Path, palette: &[String]) -> Result<Summary, String> {
    let fail = |what: &str, e: &dyn std::fmt::Display| format!("{}: {what}: {e}", json.display());
    let text = fs::read_to_string(json).map_err(|e| fail("read", &e))?;
    let scripts = scripts_dir(json)?;
    let agents = agents_dir(json)?;
    let level = Level::from_json_with_agents(&text, palette, &scripts, &agents).map_err(|e| fail("convert", &e))?;
    level.write_dir(out).map_err(|e| fail("write", &e))?;
    let back = Level::read_dir(out).map_err(|e| fail("read back", &e))?;
    if canonical(&back) != canonical(&level) {
        return Err(fail(
            "read back",
            &"the folder does not read back the same as the level",
        ));
    }
    Ok(Summary {
        name: level.file.name.clone(),
        zones: level.zones.len(),
        blocks: count_blocks(&level).map_err(|e| fail("count", &e))?,
        bytes: dir_bytes(out).map_err(|e| fail("size", &e))?,
    })
}

/// The folder of a level's scripts: `<stem>.scripts/` beside `<stem>.json`. It need not exist
/// when the level has no triggers.
fn scripts_dir(json: &Path) -> Result<PathBuf, String> {
    folder_beside(json, "scripts")
}

/// The folder of a level's agent files: `<stem>.agents/` beside `<stem>.json`, holding
/// `defs.json`, `brains/` and `profiles/`. It need not exist when the level places no agents.
fn agents_dir(json: &Path) -> Result<PathBuf, String> {
    folder_beside(json, "agents")
}

/// `<stem>.<kind>/` beside `json`. A stem that isn't UTF-8 is refused rather than turned into a
/// different folder's name.
fn folder_beside(json: &Path, kind: &str) -> Result<PathBuf, String> {
    let stem = json
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("{}: the file name isn't UTF-8", json.display()))?;
    Ok(json.with_file_name(format!("{stem}.{kind}")))
}

/// A level's own folder of scripts or agent files, `<stem>.scripts/` or `<stem>.agents/`.
fn is_level_folder(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "scripts" || e == "agents")
}

/// The level with each zone's chunks in key order. `Level::from_json` and `read_dir` both keep
/// the zone's own (y, z, x) write order today; sorting here as well keeps the comparison about
/// the blocks, not the order, should either change.
fn canonical(level: &Level) -> Level {
    let mut level = level.clone();
    for zone in &mut level.zones {
        zone.chunks
            .sort_by_key(|(k, _, _)| (k.0[1], k.0[2], k.0[0]));
    }
    level
}

/// Every `*.json` under `dir`, subfolders included, but not inside a level's own folders
/// (`<stem>.scripts/`, `<stem>.agents/`): their files belong to the level beside them and are
/// not levels, and `agents/defs.json` would otherwise be converted as one.
fn json_files(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            if is_level_folder(&path) {
                continue;
            }
            json_files(&path, found)?;
        } else if path.extension().is_some_and(|e| e == "json") {
            found.push(path);
        }
    }
    Ok(())
}

/// Blocks that are not air, counted in the zones (what the folder stores).
fn count_blocks(level: &Level) -> Result<usize, String> {
    let mut n = 0;
    for zone in &level.zones {
        for (key, chunk) in zone.decode_chunks().map_err(|e| e.to_string())? {
            if chunk.is_empty() {
                continue;
            }
            let origin = key.origin();
            for y in 0..CHUNK {
                for z in 0..CHUNK {
                    for x in 0..CHUNK {
                        if chunk.get([origin[0] + x, origin[1] + y, origin[2] + z]) != 0 {
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    Ok(n)
}

/// The size of every file under `dir`, in bytes.
fn dir_bytes(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        total += if path.is_dir() {
            dir_bytes(&path)?
        } else {
            fs::metadata(&path).map_err(|e| e.to_string())?.len()
        };
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Removes a temp folder when dropped, so a failed test leaves nothing behind.
    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The committed data/worlds/ must be what converting data/levels/ makes now: a JSON level
    /// changed without running `vox-convert --all` would otherwise seed worlds from a stale folder.
    #[test]
    fn committed_world_folders_are_current() {
        let root = repo_root();
        let palette = palette(&root.join("data/blocks.json")).unwrap();
        let levels = root.join("data/levels");
        let mut found = Vec::new();
        json_files(&levels, &mut found).unwrap();
        assert!(!found.is_empty());
        for json in found {
            let rel = json.strip_prefix(&levels).unwrap().with_extension("");
            let text = std::fs::read_to_string(&json).unwrap();
            // a level's triggers need their scripts, and its placed agents their files, read from
            // the folders `convert` uses
            let fresh = Level::from_json_with_agents(&text, &palette, &scripts_dir(&json).unwrap(), &agents_dir(&json).unwrap())
                .unwrap();
            let committed = Level::read_dir(&root.join("data/worlds").join(&rel))
                .unwrap_or_else(|e| panic!("data/worlds/{}: {e} (run vox-convert --all)", rel.display()));
            assert!(canonical(&fresh) == canonical(&committed), "data/worlds/{} is stale: run cargo run -p vox-convert -- --all", rel.display());
        }
    }

    /// data/worlds/sea-half/ (Tempest's first place) must be the Dark Sea halved as it is now: a
    /// change to the sea without `vox-convert --half data/worlds/sea data/worlds/sea-half` after
    /// it would leave Tempest with the old sea.
    #[test]
    fn the_half_metre_sea_is_current() {
        let root = repo_root();
        let fresh = Level::read_dir(&root.join("data/worlds/sea")).unwrap().halved().unwrap();
        let committed = Level::read_dir(&root.join("data/worlds/sea-half")).unwrap();
        assert!(
            canonical(&fresh) == canonical(&committed),
            "data/worlds/sea-half is stale: run cargo run -p vox-convert -- --half data/worlds/sea data/worlds/sea-half"
        );
    }

    #[test]
    fn yard_converts_and_reads_back() {
        let root = repo_root();
        let palette = palette(&root.join("data/blocks.json")).unwrap();
        let temp =
            TempDir(std::env::temp_dir().join(format!("vox-convert-{}-yard", std::process::id())));
        let _ = fs::remove_dir_all(&temp.0);

        let json = root.join("data/levels/yard.json");
        let s = convert(&json, &temp.0, &palette).unwrap();
        assert_eq!(s.name, "Yard");
        assert!(s.zones > 0 && s.blocks > 0 && s.bytes > 0, "{s:?}");

        // convert() already compared the read-back folder; check it again against a fresh
        // conversion of the same JSON, so a change in either path shows here.
        let text = fs::read_to_string(&json).unwrap();
        // the yard places a villager, so it is read with its scripts and agents folders
        let level = Level::from_json_with_agents(&text, &palette, &scripts_dir(&json).unwrap(), &agents_dir(&json).unwrap()).unwrap();
        assert!(level.agents.defs.defs.contains_key("villager"), "the yard's agent files are read");
        assert_eq!(
            canonical(&Level::read_dir(&temp.0).unwrap()),
            canonical(&level)
        );
    }

    /// A level with a trigger and its script beside it converts to a folder with `scripts/`, and
    /// the folder reads back with the trigger's script in it.
    #[test]
    fn a_level_converts_with_its_scripts() {
        let root = repo_root();
        let palette = palette(&root.join("data/blocks.json")).unwrap();
        let temp = TempDir(std::env::temp_dir().join(format!("vox-convert-{}-scripts", std::process::id())));
        let _ = fs::remove_dir_all(&temp.0);
        let levels = temp.0.join("levels");
        fs::create_dir_all(levels.join("altar.scripts")).unwrap();
        let src = "function on_enter(who)\n\treturn who\nend\n";
        fs::write(levels.join("altar.scripts").join("altar.luau"), src).unwrap();
        let json = levels.join("altar.json");
        fs::write(
            &json,
            r#"{"name": "Altar", "world": {"triggers": [{"name": "altar", "script": "altar", "fn": "on_enter",
                "watch": {"box": {"from": [-6, 0, -22], "to": [6, 6, -10]}}, "on": ["enter"]}]}}"#,
        )
        .unwrap();

        let out = temp.0.join("out");
        let s = convert(&json, &out, &palette).unwrap();
        assert_eq!(s.name, "Altar");
        let hash = vox_format::script::hash(src.as_bytes());
        let back = Level::read_dir(&out).unwrap();
        assert_eq!(back.scripts.get(&hash).map(String::as_str), Some(src));
        assert!(out.join("scripts").join(format!("{}.luau", hash.hex())).is_file());
    }

    /// A guard's def, brain and profile, as vox-format's tests have them: the smallest set that
    /// places an agent.
    const AGENT_DEFS: &str = r#"{ "version": 1, "agents": [
        { "id": "guard", "name": "Guard", "look": { "character": "guard" },
          "profile": "walker", "brain": "guard", "speed": 2.0 } ] }"#;
    const GUARD_FILE: &str = r#"{ "brain": "guard", "version": 1,
      "root": { "selector": [
        { "guard": { "player_near": 6, "blackboard": ["hostile", "==", true] },
          "do": { "sequence": [ { "say": "halt" }, { "follow": "nearest_player", "distance": 2 } ] } },
        { "sequence": [ { "time_of_day": [20, 6] }, { "move_to": "@post" }, { "wait": 30 } ] },
        { "patrol": "market_round" } ] } }"#;
    const WALKER_FILE: &str = r#"{ "profile": "walker", "version": 1,
      "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
      "swims": false, "opens_doors": true,
      "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
      "tags": { "burnable": 1.2 },
      "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
      "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
      "smooth": true }"#;

    /// A level `Guards` that places one agent of `def`, beside `guards.agents/` holding the guard's
    /// three files. Returns the level's JSON path.
    fn guard_level(levels: &Path, def: &str) -> PathBuf {
        let agents = levels.join("guards.agents");
        fs::create_dir_all(agents.join("brains")).unwrap();
        fs::create_dir_all(agents.join("profiles")).unwrap();
        fs::write(agents.join("defs.json"), AGENT_DEFS).unwrap();
        fs::write(agents.join("brains").join("guard.json"), GUARD_FILE).unwrap();
        fs::write(agents.join("profiles").join("walker.json"), WALKER_FILE).unwrap();
        let json = levels.join("guards.json");
        fs::write(
            &json,
            format!(r#"{{"name": "Guards", "world": {{"agents": [{{"def": "{def}", "at": [0, 1, 0], "leash_m": 8}}]}}, "boxes": []}}"#),
        )
        .unwrap();
        json
    }

    /// A level that places an agent converts with its agent files, and the folder reads back with
    /// the agent entity and the files.
    #[test]
    fn a_level_places_an_agent_from_its_agent_files() {
        let root = repo_root();
        let palette = palette(&root.join("data/blocks.json")).unwrap();
        let temp = TempDir(std::env::temp_dir().join(format!("vox-convert-{}-agents", std::process::id())));
        let _ = fs::remove_dir_all(&temp.0);
        let levels = temp.0.join("levels");
        fs::create_dir_all(&levels).unwrap();
        let json = guard_level(&levels, "guard");

        let out = temp.0.join("out");
        let s = convert(&json, &out, &palette).unwrap();
        assert_eq!(s.name, "Guards");
        assert!(out.join("agents").join("brains").join("guard.json").is_file());
        assert!(out.join("agents").join("profiles").join("walker.json").is_file());

        let back = Level::read_dir(&out).unwrap();
        assert!(back.agents.defs.defs.contains_key("guard"));
        assert!(back.agents.brains.get("guard").is_some());
        assert!(back.agents.profiles.contains_key("walker"));
        let placed: Vec<_> = back
            .file
            .entities
            .iter()
            .filter_map(|c| match c {
                vox_core::entity::Component::Agent(a) => Some(a),
                _ => None,
            })
            .collect();
        assert_eq!(placed.len(), 1);
        assert_eq!((placed[0].def.as_str(), placed[0].leash_m, placed[0].params.as_str()), ("guard", 8.0, "{}"));
    }

    /// A placed def the files lack is refused and named; a stray file in the agents folder is
    /// refused and named; a level that places agents with no folder is refused.
    #[test]
    fn an_agent_the_files_do_not_hold_is_refused() {
        let root = repo_root();
        let palette = palette(&root.join("data/blocks.json")).unwrap();
        let temp = TempDir(std::env::temp_dir().join(format!("vox-convert-{}-agent-refusals", std::process::id())));
        let _ = fs::remove_dir_all(&temp.0);
        let levels = temp.0.join("levels");
        fs::create_dir_all(&levels).unwrap();

        let ghost = guard_level(&levels, "ghost");
        let err = convert(&ghost, &temp.0.join("ghost-out"), &palette).unwrap_err();
        assert!(err.contains("ghost"), "{err}");

        let stray = guard_level(&levels, "guard");
        fs::write(levels.join("guards.agents").join("notes.txt"), "x").unwrap();
        let err = convert(&stray, &temp.0.join("stray-out"), &palette).unwrap_err();
        assert!(err.contains("notes.txt"), "{err}");

        let none = guard_level(&levels, "guard");
        fs::remove_dir_all(levels.join("guards.agents")).unwrap();
        let err = convert(&none, &temp.0.join("none-out"), &palette).unwrap_err();
        assert!(err.contains("agents folder"), "{err}");
    }

    /// `--all` finds the levels, not the JSON inside a level's agents or scripts folder.
    #[test]
    fn all_skips_a_levels_own_folders() {
        let temp = TempDir(std::env::temp_dir().join(format!("vox-convert-{}-walk", std::process::id())));
        let _ = fs::remove_dir_all(&temp.0);
        let levels = temp.0.join("levels");
        fs::create_dir_all(levels.join("town.agents/brains")).unwrap();
        fs::create_dir_all(levels.join("town.scripts")).unwrap();
        fs::create_dir_all(levels.join("dungeons")).unwrap();
        for f in ["town.json", "town.agents/defs.json", "town.agents/brains/wander.json", "town.scripts/x.json", "dungeons/crypt.json"] {
            fs::write(levels.join(f), "{}").unwrap();
        }
        let mut found = Vec::new();
        json_files(&levels, &mut found).unwrap();
        found.sort();
        assert_eq!(found, vec![levels.join("dungeons/crypt.json"), levels.join("town.json")]);
    }

    #[test]
    fn parses_one_level_and_all() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let root = repo_root();
        assert_eq!(
            parse(args(&["a.json", "out"])).unwrap(),
            Job::One {
                level: "a.json".into(),
                out: "out".into(),
                blocks: root.join("data/blocks.json")
            }
        );
        assert!(parse(args(&["a.json"])).is_err());
        assert!(parse(args(&["--all", "a.json"])).is_err());
        assert!(parse(args(&["a.json", "out", "--out", "x"])).is_err());
        assert!(parse(args(&["--all", "--bogus"])).is_err());
        assert_eq!(
            parse(args(&["--half", "w", "o"])).unwrap(),
            Job::Half {
                world: "w".into(),
                out: "o".into()
            }
        );
        assert!(parse(args(&["--half", "--all", "w", "o"])).is_err());
        assert!(parse(args(&["--half", "w"])).is_err());
    }
}
