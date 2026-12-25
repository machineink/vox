//! The command-line flags every world takes, shared by `vox-server` (one world) and `vox-host`
//! (many worlds in one process), so the two can't drift apart.
//!
//! `--directory-url` (with `VOX_WORLD_SECRET`), `--max-players`, `--max-watchers`, `--witnesses <a,b>` (local play only, refused with a
//! directory: guests of those names are witnesses) `--no-witness` (refuse witness tokens and tickets), `--max-witnesses <n>` and `--witness-triggers` (a witness's position sets off the world's box triggers),
//! `--trust-moves`, `--solo-dungeons` (a signed-in player alone may ask for a dungeon: use it with the directory's flag of the same name), `--voice-radius <blocks>`, `--directory-key <hex or file>` with `--guests`, `--no-snapshots`,
//! `--oxen [<binary>]` (or `VOX_OXEN`), `--snapshot-every <seconds>`, `--props <folder>`, `--packs <folder>` (unpacked content packs, by BLAKE3), `--signed-packs <folder>` (the signed packs' folder, by default `<db>.signed-packs`), `--signed-packs-official-key <hex>` (the official signed packs' key), and `--editors-all` (local play and tests
//! only, refused with a directory: every signed-in player may make advanced edits, with no question to the
//! directory), `--link-base <ws url>` (where this host answers, for links to neighbouring worlds; by default
//! its `--listen`, see [`listening`]). Snapshots go next to the world's database (`<db>.snapshots/`) unless turned off or the world is in
//! memory.
//!
//! `--signed-packs-allow-loopback` (local play only: signed packs may be fetched from loopback; [`signed_packs_allow_loopback`]).
//!
//! `--drop-pack <id>` is not a world setting: `vox-server` reads it with [`drop_pack`] and runs it with the
//! world closed (docs/design/content-packs.md, d).
//!
//! `--fire off|on` and `--fire-cap <1 to 4096>` (fire, docs/design/block-state.md §3), `--snow off|on`
//! (snow, §2), `--wet off|on` (wetness, §4), `--decay off|on` (char decay, docs/design/char-decay-and-far-state.md),
//! `--circuits off|on` and `--circuit-cap <1 to 16384>` (circuits,
//! block-catalogue.md §8), `--reactions off|on` and `--reaction-cap <1 to 65536>` (reactions, §9) are here too,
//! so `vox-host` takes them for every world it runs.
//! `--limbo <url>` (where a respawn or a fall out of the world goes, ADR 0008) is shared the same way.
//!
//! `--water off|on`, `--water-cap <1 to 16384>` and `--water-changes <64 to 8192>` (flowing water,
//! docs/design/water.md, sections 4 and 6) are here too, so `vox-host` takes them for every world it runs.
//!
//! `--view-radius <metres>` (16 to 512; 128 by default) and `--view-rings <0 to 8>` (4 by default: the far
//! field to 2 km at 128 m; the fourth ring is most of the far tiles a planet tile builds) are
//! the most full detail and far rings a world grants a view: a client asks for what its device can draw
//! (`--detail high` asks for 192 m) and gets no more than this. Each metre is the server's work and
//! memory per player, so a public world keeps the default; local play can give more.
//! `--fast-hz <10 to 60>` (the fast tick's rate, 25 by default; out of range is clamped).
//!
//! `--authoritative-moves on|off` (off by default; the owner decides the default, as this changes who
//! decides a player's position for plots and portals): the server's own walk of each player's
//! `Input` is where they are, and their pose moves nothing. Ignored with `--trust-moves`; witnesses
//! and guests in worlds without sign-in keep the old path. Editing flight and `VOX_FEEL_*` are not
//! modelled by the server: an editor flying at the editor's speed is held to the default speed.
//! A body is moved only while its player's poses come (within 0.25 s), so a client that sends none
//! cannot walk on out of the others' sight.
//! Do not recommend it on until all of these hold (world/walk.rs):
//! - `walk_diverge_max_m` in shadow mode (this flag off, `--shadow-walk on`, a real client sending
//!   `Input`) is below 0.05 m on a walk through trees and stairs (`tools/dev/walk_gate.sh`; the bots' figure is not this gate).
//!   It was not on 2026-12-23: up to 2.9 m (docs/design/load-test-2026-12-20.md; vox-1eg.22);
//! - the server checks more of a pose than that it can hold a place (today a modified client that
//!   sends junk, or one old tick, still moves while the others do not see it): vox-1eg.17;
//! - a player can walk before their avatar has loaded (the client sends no pose until then, so they
//!   are pulled back), and at 2 to 3 frames a second: vox-1eg.17;
//! - it is accepted that a silent player hangs: with no `Input`, or no pose, their body is not
//!   stepped, so one who stops in mid-air stays there, as the pose's path allows too;
//! - the server learns of every move the client makes on its own (vox-1eg.20). Today it misses two,
//!   and shadow mode cannot show them (there the walk takes the pose): a held crossing slow to dial
//!   while the player walks loses commands (more than about a third of a second's), and the step out
//!   of a doorway on arrival sends none. Each ends with the player pulled back.
//!
//! `--shadow-walk on|off` (off by default): for a player the server does not own, on steps a walk of
//! their `Input` that only measures (the `walk_*` stats) and changes nothing for players. Turn it on
//! to read those stats, for the gate above. It is off otherwise for its cost: with 50 players 3 to 4
//! ms of each 40 ms fast tick on an AMD laptop (docs/design/load-test-2026-12-20.md). Off drops
//! their commands as they come, and the stats read 0 unless some players are owned. It has no effect
//! on an owned player.

use std::{path::PathBuf, time::Duration};

use crate::Config;

/// Most burning cells one tick may spread from (`--fire-cap`); the range the flag accepts is 1 to
/// this, as docs/design/block-state.md §3 says.
const FIRE_CAP_MAX: usize = 4096;

/// Most `Charged` states one circuit tick may set (`--circuit-cap`), as the design's range says.
const CIRCUIT_CAP_MAX: usize = 16_384;

/// Most awake cells one tick may examine (`--reaction-cap`); the range the flag accepts is 1 to this.
const REACTION_CAP_MAX: usize = 65_536;

/// Most cells one water pass may take (`--water-cap`), and the range of changes a tick may make
/// (`--water-changes`), as docs/design/water.md, section 4 says.
const WATER_CAP_MAX: usize = 16_384;
const WATER_CHANGES_MIN: usize = 64;
const WATER_CHANGES_MAX: usize = 8_192;

/// The range `--view-radius` takes, metres: two 8 m chunks at the least, and at the most what the
/// wire lets a view ask for (`MAX_VIEW_RADIUS`, 64 chunks).
const VIEW_RADIUS_MIN: f32 = 16.0;
const VIEW_RADIUS_MAX: f32 = 512.0;

/// Apply the shared flags in `args` to `cfg`. Call after `cfg.db` is set: the snapshots folder
/// is named after it.
pub fn apply(cfg: &mut Config, args: &[String]) -> Result<(), String> {
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let has = |k: &str| args.iter().any(|a| a == k);
    cfg.directory_url = arg("--directory-url");
    cfg.world_secret = std::env::var("VOX_WORLD_SECRET").ok().filter(|s| !s.trim().is_empty());
    if cfg.directory_url.is_some() && cfg.world_secret.is_none() {
        tracing::warn!("--directory-url without VOX_WORLD_SECRET: not reporting to the directory");
    }
    if let Some(n) = arg("--max-players").and_then(|v| v.parse().ok()) {
        cfg.max_players = n;
    }
    if let Some(n) = arg("--max-watchers").and_then(|v| v.parse().ok()) {
        cfg.max_watchers = n;
    }
    if let Some(n) = arg("--max-witnesses").and_then(|v| v.parse().ok()) {
        cfg.max_witnesses = n;
    }
    cfg.witness_triggers = has("--witness-triggers");
    // how far speech carries, in blocks (a NaN or zero radius would hear nobody or everybody)
    if let Some(v) = arg("--voice-radius") {
        cfg.voice_radius = v
            .parse::<f32>()
            .ok()
            .filter(|r| r.is_finite() && *r > 0.0)
            .ok_or_else(|| format!("--voice-radius takes a number of blocks above zero, not {v:?}"))?;
    }
    // the most a view is granted: full detail in metres (as many chunks as the wire allows at most),
    // and far rings
    if let Some(v) = arg("--view-radius") {
        cfg.view_radius_m = v
            .parse::<f32>()
            .ok()
            .filter(|m| m.is_finite() && (VIEW_RADIUS_MIN..=VIEW_RADIUS_MAX).contains(m))
            .ok_or_else(|| format!("--view-radius takes metres from {VIEW_RADIUS_MIN} to {VIEW_RADIUS_MAX}, not {v:?}"))?;
    }
    if let Some(v) = arg("--view-rings") {
        cfg.view_rings = v
            .parse::<u8>()
            .ok()
            .filter(|r| *r <= vox_core::wire::MAX_VIEW_RINGS)
            .ok_or_else(|| format!("--view-rings takes 0 to {}, not {v:?}", vox_core::wire::MAX_VIEW_RINGS))?;
    }
    // the fast tick's rate: a number outside the range is taken at its nearest end
    if let Some(v) = arg("--fast-hz") {
        let hz = v.parse::<u32>().map_err(|_| format!("--fast-hz takes a number of beats a second, 10 to 60, not {v:?}"))?;
        cfg.fast_hz = hz.clamp(10, 60);
    }
    // test and automation worlds: positions as players report them, unchecked
    cfg.trust_moves = has("--trust-moves");
    // the server's walk as where players are (see the module doc)
    match arg("--authoritative-moves").as_deref() {
        Some("on") => cfg.authoritative_moves = true,
        Some("off") => cfg.authoritative_moves = false,
        None if !has("--authoritative-moves") => cfg.authoritative_moves = false,
        _ => return Err("--authoritative-moves takes off or on".into()),
    }
    // whether the walk is stepped to be measured, for players the server does not own
    match arg("--shadow-walk").as_deref() {
        Some("on") => cfg.shadow_walk = true,
        Some("off") => cfg.shadow_walk = false,
        None if !has("--shadow-walk") => cfg.shadow_walk = false,
        _ => return Err("--shadow-walk takes off or on".into()),
    }
    // with the directory's `--solo-dungeons`: a lone player may ask for a dungeon (the directory makes
    // their party and still refuses what it must), so its doorway does not show closed to them
    cfg.solo_dungeons = has("--solo-dungeons");
    // local play and tests only: every signed-in player is an editor (see `Config::editors_all`).
    // With a directory it would make every account an editor, so the two are refused together.
    cfg.editors_all = has("--editors-all");
    if cfg.editors_all && (has("--directory-url") || has("--directory-key")) {
        return Err("--editors-all is for local play and tests; not with a directory".into());
    }
    // witnesses: named guests are witnesses (local play only: a name is not a proof, so a directory
    // refuses the flag, as --editors-all is refused). --no-witness makes the world refuse witness tokens.
    if has("--witnesses") && (has("--directory-url") || has("--directory-key")) {
        return Err("--witnesses is for local play and tests; not with a directory".into());
    }
    cfg.witnesses = match arg("--witnesses") {
        Some(list) => list.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        None if has("--witnesses") => return Err("--witnesses takes names: --witnesses <a,b>".into()),
        None => Vec::new(),
    };
    cfg.no_witness = has("--no-witness");
    // sign-in: the directory's public key (hex, or a file holding it)
    if let Some(k) = arg("--directory-key") {
        let hex = std::fs::read_to_string(&k).unwrap_or(k);
        cfg.directory = Some(vox_core::auth::public_from_hex(&hex).map_err(|e| format!("--directory-key: {e}"))?);
        cfg.guests = has("--guests");
    }
    // snapshots next to the world's database unless told otherwise
    let in_memory = cfg.db.to_string_lossy() == ":memory:";
    cfg.snapshots = if has("--no-snapshots") || in_memory {
        None
    } else {
        let mut d = cfg.db.clone().into_os_string();
        d.push(".snapshots");
        Some(PathBuf::from(d))
    };
    // the signed packs' folder (signed_packs.rs): `--signed-packs <dir>`, else `<db>.signed-packs` beside the database; none in memory
    let packs = arg("--signed-packs");
    if has("--signed-packs") && packs.is_none() {
        return Err("--signed-packs takes a folder".into());
    }
    cfg.signed_packs = match packs {
        Some(dir) => Some(PathBuf::from(dir)),
        None if in_memory => None,
        None => {
            let mut d = cfg.db.clone().into_os_string();
            d.push(".signed-packs");
            Some(PathBuf::from(d))
        }
    };
    // the official key that signs the official packs (packs.rs). The built-in key is the default
    // (`Config::new`); this flag replaces it, for tests and local play with another key.
    if has("--signed-packs-official-key") {
        let hex = arg("--signed-packs-official-key").ok_or("--signed-packs-official-key takes a key in hex")?;
        cfg.official_key = Some(vox_core::signed_pack::key_from_hex(&hex).map_err(|e| format!("--signed-packs-official-key: {e}"))?);
    }
    // loopback for the packs' fetching (local play only; refused with a directory, see below)
    cfg.signed_packs_allow_loopback = signed_packs_allow_loopback(args)?;
    // Oxen: `--oxen` alone finds `oxen` on the PATH; `--oxen /path/to/oxen` names it
    let oxen_flag = args.iter().position(|a| a == "--oxen").map(|i| args.get(i + 1).filter(|v| !v.starts_with("--")).cloned());
    cfg.snapshot_oxen = match (oxen_flag, std::env::var("VOX_OXEN").ok().filter(|v| !v.trim().is_empty())) {
        (Some(Some(path)), _) => Some(PathBuf::from(path)),
        (Some(None), env) => Some(PathBuf::from(env.unwrap_or_else(|| "oxen".into()))),
        (None, Some(path)) => Some(PathBuf::from(path)),
        (None, None) => None,
    };
    if let Some(n) = arg("--snapshot-every").and_then(|v| v.parse().ok()) {
        cfg.snapshot_every = Duration::from_secs(n);
    }
    // where neighbours are dialled from (a host behind a proxy may need to say); else `listening`
    cfg.link_base = arg("--link-base");
    // the accepted props (a folder with catalogue.json; see props.rs)
    if let Some(dir) = arg("--props") {
        cfg.props = PathBuf::from(dir);
    }
    // the content packs a world requires, unpacked by hash (see packs.rs)
    cfg.packs = arg("--packs").map(PathBuf::from);
    match arg("--fire").as_deref() {
        None | Some("on") => cfg.fire = true,
        Some("off") => cfg.fire = false,
        Some(other) => return Err(format!("--fire takes off or on, not {other}")),
    }
    if let Some(n) = arg("--fire-cap") {
        cfg.fire_cap = n
            .parse()
            .ok()
            .filter(|n| (1..=FIRE_CAP_MAX).contains(n))
            .ok_or_else(|| format!("--fire-cap takes a number of cells from 1 to {FIRE_CAP_MAX}, not {n}"))?;
    }
    match arg("--snow").as_deref() {
        None | Some("on") => cfg.snow = true,
        Some("off") => cfg.snow = false,
        Some(other) => return Err(format!("--snow takes off or on, not {other}")),
    }
    // Limbo's url (`:7780`): where a respawn or a fall out of the world goes (ADR 0008); each
    // world on a host gets the same one
    cfg.limbo = arg("--limbo");
    match arg("--wet").as_deref() {
        None | Some("on") => cfg.wet = true,
        Some("off") => cfg.wet = false,
        Some(other) => return Err(format!("--wet takes off or on, not {other}")),
    }
    match arg("--decay").as_deref() {
        None | Some("on") => cfg.decay = true,
        Some("off") => cfg.decay = false,
        Some(other) => return Err(format!("--decay takes off or on, not {other}")),
    }
    match arg("--water").as_deref() {
        None | Some("on") => cfg.water = true,
        Some("off") => cfg.water = false,
        Some(other) => return Err(format!("--water takes off or on, not {other}")),
    }
    if let Some(n) = arg("--water-cap") {
        cfg.water_cap = n
            .parse()
            .ok()
            .filter(|n| (1..=WATER_CAP_MAX).contains(n))
            .ok_or_else(|| format!("--water-cap takes a number of cells from 1 to {WATER_CAP_MAX}, not {n}"))?;
    }
    if let Some(n) = arg("--water-changes") {
        cfg.water_changes = n
            .parse()
            .ok()
            .filter(|n| (WATER_CHANGES_MIN..=WATER_CHANGES_MAX).contains(n))
            .ok_or_else(|| format!("--water-changes takes a number of changes from {WATER_CHANGES_MIN} to {WATER_CHANGES_MAX}, not {n}"))?;
    }
    match arg("--circuits").as_deref() {
        None | Some("on") => cfg.circuits = true,
        Some("off") => cfg.circuits = false,
        Some(other) => return Err(format!("--circuits takes off or on, not {other}")),
    }
    if let Some(n) = arg("--circuit-cap") {
        cfg.circuit_cap = n
            .parse()
            .ok()
            .filter(|n| (1..=CIRCUIT_CAP_MAX).contains(n))
            .ok_or_else(|| format!("--circuit-cap takes a number of cells from 1 to {CIRCUIT_CAP_MAX}, not {n}"))?;
    }
    match arg("--reactions").as_deref() {
        None | Some("on") => cfg.reactions = true,
        Some("off") => cfg.reactions = false,
        Some(other) => return Err(format!("--reactions takes off or on, not {other}")),
    }
    if let Some(n) = arg("--reaction-cap") {
        cfg.reaction_cap = n
            .parse()
            .ok()
            .filter(|n| (1..=REACTION_CAP_MAX).contains(n))
            .ok_or_else(|| format!("--reaction-cap takes a number of cells from 1 to {REACTION_CAP_MAX}, not {n}"))?;
    }
    Ok(())
}

/// `--signed-packs-allow-loopback`: lets the packs' fetching reach loopback addresses (`127.0.0.1`, `::1`
/// and their IPv4-mapped forms), for local play with a pack folder served on this machine
/// (signed-packs.md section 10). Refused with a directory, as `--editors-all` is: a world under a
/// directory must not fetch from its own machine. Off by default. [`apply`] sets
/// `Config::signed_packs_allow_loopback` from it, and the world's packs are fetched with that value.
pub fn signed_packs_allow_loopback(args: &[String]) -> Result<bool, String> {
    let on = args.iter().any(|a| a == "--signed-packs-allow-loopback");
    if on
        && args
            .iter()
            .any(|a| a == "--directory-url" || a == "--directory-key")
    {
        return Err("--signed-packs-allow-loopback is for local play; not with a directory".into());
    }
    Ok(on)
}

/// After [`apply`]: this world listens on `listen` (`0.0.0.0:7780`), in a `vox-host` if `hosted`.
/// Without `--link-base`, its neighbours are dialled there, as `ws://127.0.0.1:7780`: a world
/// on all addresses is reached on this machine's own.
pub fn listening(cfg: &mut Config, listen: &str, hosted: bool) {
    cfg.link_hosted = hosted;
    if cfg.link_base.is_none() {
        let local = match listen.rsplit_once(':') {
            Some(("0.0.0.0", port)) => format!("127.0.0.1:{port}"),
            Some(("[::]", port)) => format!("[::1]:{port}"),
            _ => listen.to_string(),
        };
        cfg.link_base = Some(format!("ws://{local}"));
    }
}

/// The pack named by `--drop-pack <id>`, if the flag is given. A missing or malformed id is an
/// error, so a typo never reaches the world.
pub fn drop_pack(args: &[String]) -> Result<Option<String>, String> {
    let Some(i) = args.iter().position(|a| a == "--drop-pack") else { return Ok(None) };
    let id = args.get(i + 1).filter(|v| !v.starts_with("--")).ok_or("--drop-pack takes a pack id")?;
    if !vox_core::pack::valid_pack_id(id) {
        return Err(format!("--drop-pack: `{id}` is not a pack id"));
    }
    Ok(Some(id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_pack_takes_a_pack_id() {
        assert_eq!(drop_pack(&args("x --db a.db")), Ok(None));
        assert_eq!(drop_pack(&args("x --drop-pack cave-stone")), Ok(Some("cave-stone".into())));
        assert!(drop_pack(&args("x --drop-pack")).is_err());
        assert!(drop_pack(&args("x --drop-pack --db a.db")).is_err());
        assert!(drop_pack(&args("x --drop-pack Cave_Stone")).is_err());
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn authoritative_move_flag_is_off_by_default_and_takes_on_or_off() {
        let mut c = Config::new(":memory:", vec!["grass".into()]);
        assert!(!c.authoritative_moves);
        apply(&mut c, &args("x")).unwrap();
        assert!(!c.authoritative_moves);
        apply(&mut c, &args("x --authoritative-moves on")).unwrap();
        assert!(c.authoritative_moves);
        apply(&mut c, &args("x --authoritative-moves off")).unwrap();
        assert!(!c.authoritative_moves);
        assert!(apply(&mut c, &args("x --authoritative-moves")).is_err());
        assert!(apply(&mut c, &args("x --authoritative-moves yes")).is_err());
    }

    #[test]
    fn walk_shadow_flag_is_off_by_default_and_takes_on_or_off() {
        let mut c = Config::new(":memory:", vec!["grass".into()]);
        assert!(!c.shadow_walk);
        apply(&mut c, &args("x --shadow-walk on")).unwrap();
        assert!(c.shadow_walk);
        apply(&mut c, &args("x --shadow-walk off")).unwrap();
        assert!(!c.shadow_walk);
        apply(&mut c, &args("x --shadow-walk on")).unwrap();
        apply(&mut c, &args("x")).unwrap();
        assert!(!c.shadow_walk);
        assert!(apply(&mut c, &args("x --shadow-walk")).is_err());
        assert!(apply(&mut c, &args("x --shadow-walk no")).is_err());
    }

    #[test]
    fn packs_allow_loopback_is_for_local_play() {
        assert!(!signed_packs_allow_loopback(&args("x")).unwrap());
        assert!(signed_packs_allow_loopback(&args("x --signed-packs-allow-loopback")).unwrap());
        assert!(
            signed_packs_allow_loopback(&args(
                "x --signed-packs-allow-loopback --directory-url https://vox.fail"
            ))
            .is_err()
        );
        assert!(
            signed_packs_allow_loopback(&args("x --signed-packs-allow-loopback --directory-key k.hex")).is_err()
        );
    }

    #[test]
    fn shared_flags() {
        let mut c = Config::new("/var/lib/vox/yard.db", vec![]);
        apply(&mut c, &args("x --max-players 8 --trust-moves --snapshot-every 60")).unwrap();
        assert_eq!(c.max_players, 8);
        assert!(c.trust_moves);
        assert!(!c.solo_dungeons, "off unless asked");
        let mut solo = Config::new("/var/lib/vox/yard.db", vec![]);
        apply(&mut solo, &args("x --solo-dungeons")).unwrap();
        assert!(solo.solo_dungeons, "--solo-dungeons turns it on");
        assert_eq!(c.snapshot_every, Duration::from_secs(60));
        assert_eq!(c.props, PathBuf::from("data/props"));
        apply(&mut c, &args("x --props /srv/props")).unwrap();
        assert_eq!(c.props, PathBuf::from("/srv/props"));
        assert_eq!(c.packs, None);
        apply(&mut c, &args("x --packs /srv/packs")).unwrap();
        assert_eq!(c.packs, Some(PathBuf::from("/srv/packs")));
        apply(&mut c, &args("x --voice-radius 48")).unwrap();
        assert_eq!(c.voice_radius, 48.0);
        assert!(apply(&mut c, &args("x --voice-radius 0")).is_err());
        assert!(apply(&mut c, &args("x --voice-radius NaN")).is_err());
        assert_eq!(c.snapshots, Some(PathBuf::from("/var/lib/vox/yard.db.snapshots")));
        assert_eq!(c.signed_packs, Some(PathBuf::from("/var/lib/vox/yard.db.signed-packs")));
        assert!(c.directory.is_none());

        let mut c = Config::new(":memory:", vec![]);
        apply(&mut c, &args("x")).unwrap();
        assert_eq!(c.snapshots, None);
        assert_eq!(c.signed_packs, None);
        apply(&mut c, &args("x --signed-packs /srv/packs")).unwrap();
        assert_eq!(c.signed_packs, Some(PathBuf::from("/srv/packs")));
        assert!(apply(&mut c, &args("x --signed-packs")).is_err());
        assert!(!c.signed_packs_allow_loopback);
        apply(&mut c, &args("x --signed-packs-allow-loopback")).unwrap();
        assert!(c.signed_packs_allow_loopback);
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x --no-snapshots")).unwrap();
        assert_eq!(c.snapshots, None);
        let mut c = Config::new("a.db", vec![]);
        assert!(apply(&mut c, &args("x --directory-key abc")).is_err());
    }

    #[test]
    fn view_flags() {
        let mut c = Config::new("a.db", vec![]);
        assert_eq!((c.view_radius_m, c.view_rings), (128.0, 4), "the defaults");
        apply(&mut c, &args("x --view-radius 256 --view-rings 5")).unwrap();
        assert_eq!((c.view_radius_m, c.view_rings), (256.0, 5));
        assert_eq!(crate::interest::Limits::new(VIEW_RADIUS_MAX, 0).radius, vox_core::wire::MAX_VIEW_RADIUS, "the most is what the wire allows");
        for bad in ["x --view-radius 8", "x --view-radius 600", "x --view-radius NaN", "x --view-rings 9", "x --view-rings -1"] {
            assert!(apply(&mut c, &args(bad)).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn circuit_flags() {
        let mut c = Config::new("a.db", vec![]);
        assert!(c.circuits);
        assert_eq!(c.circuit_cap, 4096);
        apply(&mut c, &args("x --circuits off --circuit-cap 16384")).unwrap();
        assert!(!c.circuits);
        assert_eq!(c.circuit_cap, 16384);
        apply(&mut c, &args("x --circuits on --circuit-cap 1")).unwrap();
        assert!(c.circuits);
        assert_eq!(c.circuit_cap, 1);
        for bad in ["x --circuits maybe", "x --circuit-cap 0", "x --circuit-cap 16385", "x --circuit-cap many"] {
            assert!(apply(&mut c, &args(bad)).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn fire_flags() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x")).unwrap();
        assert!(c.fire);
        assert_eq!(c.fire_cap, 256);
        apply(&mut c, &args("x --fire off --fire-cap 4096")).unwrap();
        assert!(!c.fire);
        assert_eq!(c.fire_cap, 4096);
        apply(&mut c, &args("x --fire on --fire-cap 1")).unwrap();
        assert!(c.fire);
        assert_eq!(c.fire_cap, 1);
        assert!(c.snow);
        apply(&mut c, &args("x --snow off")).unwrap();
        assert!(!c.snow);
        apply(&mut c, &args("x --snow on")).unwrap();
        assert!(c.snow);
        assert!(c.wet);
        apply(&mut c, &args("x --wet off")).unwrap();
        assert!(!c.wet);
        apply(&mut c, &args("x --wet on")).unwrap();
        assert!(c.wet);
        assert!(c.decay);
        apply(&mut c, &args("x --decay off")).unwrap();
        assert!(!c.decay);
        apply(&mut c, &args("x --decay on")).unwrap();
        assert!(c.decay);
        for bad in ["x --fire maybe", "x --fire-cap 0", "x --fire-cap 4097", "x --fire-cap many", "x --snow maybe", "x --wet maybe", "x --decay maybe"] {
            let mut c = Config::new("a.db", vec![]);
            assert!(apply(&mut c, &args(bad)).is_err(), "{bad} was taken");
        }
    }

    #[test]
    fn water_flags() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x")).unwrap();
        assert!(c.water);
        assert_eq!(c.water_cap, 2048);
        assert_eq!(c.water_changes, 1024);
        apply(&mut c, &args("x --water off --water-cap 16384 --water-changes 64")).unwrap();
        assert!(!c.water);
        assert_eq!(c.water_cap, 16384);
        assert_eq!(c.water_changes, 64);
        apply(&mut c, &args("x --water on --water-cap 1 --water-changes 8192")).unwrap();
        assert!(c.water);
        assert_eq!(c.water_cap, 1);
        assert_eq!(c.water_changes, 8192);
        for bad in ["x --water maybe", "x --water-cap 0", "x --water-cap 16385", "x --water-cap many", "x --water-changes 63", "x --water-changes 8193", "x --water-changes few"] {
            let mut c = Config::new("a.db", vec![]);
            assert!(apply(&mut c, &args(bad)).is_err(), "{bad} was taken");
        }
    }

    #[test]
    fn fast_tick_hz_flag_is_clamped() {
        let mut c = Config::new("a.db", vec![]);
        assert_eq!(c.fast_hz, 25);
        apply(&mut c, &args("x --fast-hz 40")).unwrap();
        assert_eq!(c.fast_hz, 40);
        apply(&mut c, &args("x --fast-hz 1")).unwrap();
        assert_eq!(c.fast_hz, 10);
        apply(&mut c, &args("x --fast-hz 500")).unwrap();
        assert_eq!(c.fast_hz, 60);
        assert!(apply(&mut c, &args("x --fast-hz often")).is_err());
        assert!(apply(&mut c, &args("x --fast-hz -3")).is_err());
    }

    #[test]
    fn limbo_flag() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x")).unwrap();
        assert_eq!(c.limbo, None);
        apply(&mut c, &args("x --limbo :7780")).unwrap();
        assert_eq!(c.limbo.as_deref(), Some(":7780"));
        // a flag not given again turns it off again, as the other shared flags do
        apply(&mut c, &args("x")).unwrap();
        assert_eq!(c.limbo, None);
    }

    #[test]
    fn link_base() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x")).unwrap();
        listening(&mut c, "0.0.0.0:7781", false);
        assert_eq!(c.link_base.as_deref(), Some("ws://127.0.0.1:7781"));
        assert!(!c.link_hosted);
        apply(&mut c, &args("x --link-base ws://10.0.0.2:7790")).unwrap();
        listening(&mut c, "127.0.0.1:7790", true);
        assert_eq!(c.link_base.as_deref(), Some("ws://10.0.0.2:7790"));
        assert!(c.link_hosted);
    }

    #[test]
    fn editors_all_is_refused_with_a_directory() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x --editors-all")).unwrap();
        assert!(c.editors_all);
        let err = apply(&mut c, &args("x --editors-all --directory-url http://127.0.0.1:7700")).unwrap_err();
        assert_eq!(err, "--editors-all is for local play and tests; not with a directory");
        let mut c = Config::new("a.db", vec![]);
        assert!(apply(&mut c, &args("x --editors-all --directory-key abc")).is_err());
        // the refusal holds whichever order the flags come in
        let mut c = Config::new("a.db", vec![]);
        assert!(apply(&mut c, &args("x --directory-url http://127.0.0.1:7700 --editors-all")).is_err());
    }

    #[test]
    fn witness_flags_are_read_with_their_defaults() {
        let mut c = Config::new("a.db", vec![]);
        assert_eq!((c.max_witnesses, c.witness_triggers), (4, false));
        apply(&mut c, &args("x --max-witnesses 2 --witness-triggers")).unwrap();
        assert_eq!((c.max_witnesses, c.witness_triggers), (2, true));
    }

    #[test]
    fn admit_witness_flags_are_read_and_refused_with_a_directory() {
        let mut c = Config::new("a.db", vec![]);
        apply(&mut c, &args("x --witnesses Sam,Ann,,")).unwrap();
        assert_eq!(c.witnesses, vec!["Sam".to_string(), "Ann".to_string()]);
        assert!(!c.no_witness);
        apply(&mut c, &args("x --no-witness")).unwrap();
        assert!(c.no_witness);
        assert!(c.witnesses.is_empty());
        let err = apply(&mut c, &args("x --witnesses Sam --directory-url http://127.0.0.1:7700")).unwrap_err();
        assert_eq!(err, "--witnesses is for local play and tests; not with a directory");
        let mut c = Config::new("a.db", vec![]);
        assert!(apply(&mut c, &args("x --directory-key abc --witnesses Sam")).is_err());
        assert!(apply(&mut c, &args("x --witnesses")).is_err());
    }
}
