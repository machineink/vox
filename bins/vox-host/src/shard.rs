//! Shards: one `vox-host` process per shard of a planet's tiles (docs/design/crossings-and-shards.md).
//! `--shard <n> --shards <N> [--shard-region <R>]` (or `VOX_SHARD`, `VOX_SHARDS`, `VOX_SHARD_REGION`
//! when the flags are absent; the container passes the env) makes this host hold only the worlds
//! `vox_core::shard::shard_of(id, N, R) == n`. Worlds of other shards are never made here: a
//! doorway to one is passed on (`HostWays::way` says it is running, so the other shard's container
//! starts it), and the `/w/<id>/…` routes answer 404 for it. Without a shard, or with `N <= 1`, every
//! world is this host's and nothing changes.

use crate::Host;

pub use vox_server::shard::{Shard, owned};

/// The most shards one planet is split over (a shard is one `vox-host` process).
const MAX_SHARDS: u32 = 64;
/// The region size when `--shard-region` is not given, in tiles on a side (`vox_core::shard`).
const DEFAULT_REGION: u32 = 16;

/// The shard from the command line (`args`) or, for a flag that is absent, the environment
/// (`env` reads a variable). None: not sharded (no `--shards` or `N <= 1`). `--shard` without a
/// shard count is an error, as is a shard number not below the count.
pub fn from_args(args: &[String], env: impl Fn(&str) -> Option<String>) -> Result<Option<Shard>, String> {
    let shard = read(args, &env, "--shard", "VOX_SHARD")?;
    let Some(shards) = read(args, &env, "--shards", "VOX_SHARDS")? else {
        return match shard {
            Some(_) => Err("--shard needs --shards (how many shards the planet has)".into()),
            None => Ok(None),
        };
    };
    let shards = number(&shards, "--shards")?;
    if shards <= 1 {
        return Ok(None);
    }
    if shards > MAX_SHARDS {
        return Err(format!("--shards takes at most {MAX_SHARDS}, not {shards}"));
    }
    let n = number(&shard.ok_or("--shards needs --shard (this host's shard number)")?, "--shard")?;
    if n >= shards {
        return Err(format!("--shard {n} is not below --shards {shards}"));
    }
    let region = match read(args, &env, "--shard-region", "VOX_SHARD_REGION")? {
        Some(r) => number(&r, "--shard-region")?,
        None => DEFAULT_REGION,
    };
    Ok(Some((n, shards, region)))
}

/// The value of `flag` in `args` (its next word), else of `var` in the environment; None if neither
/// is set (an empty variable is not set).
fn read(args: &[String], env: &impl Fn(&str) -> Option<String>, flag: &str, var: &str) -> Result<Option<String>, String> {
    if let Some(i) = args.iter().position(|a| a == flag) {
        return match args.get(i + 1).filter(|v| !v.starts_with("--")) {
            Some(v) => Ok(Some(v.clone())),
            None => Err(format!("{flag} takes a number")),
        };
    }
    Ok(env(var).filter(|v| !v.trim().is_empty()))
}

/// A whole number from a flag or variable, or an error that names it.
fn number(text: &str, what: &str) -> Result<u32, String> {
    text.trim().parse().map_err(|_| format!("{what} takes a whole number, not {text}"))
}

impl Host {
    /// Does this host hold the world `id` (its alias or its id: the name a planet's port leads to
    /// is its landing tile's)? Always, when the host is not sharded.
    pub fn owns(&self, id: &str) -> bool {
        owned(&self.resolve(id), self.shard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn flags_and_env_give_the_shard() {
        assert_eq!(from_args(&args("--shard 1 --shards 2"), no_env), Ok(Some((1, 2, 16))));
        assert_eq!(from_args(&args("--shard 0 --shards 4 --shard-region 0"), no_env), Ok(Some((0, 4, 0))));
        let env = |k: &str| match k {
            "VOX_SHARD" => Some("1".to_string()),
            "VOX_SHARDS" => Some("3".to_string()),
            "VOX_SHARD_REGION" => Some("8".to_string()),
            _ => None,
        };
        assert_eq!(from_args(&[], env), Ok(Some((1, 3, 8))));
        // a flag wins over the variable
        assert_eq!(from_args(&args("--shard 2 --shards 3"), env), Ok(Some((2, 3, 8))));
        // an empty variable is not set
        let blank = |k: &str| (k == "VOX_SHARDS").then(|| " ".to_string());
        assert_eq!(from_args(&[], blank), Ok(None));
    }

    #[test]
    fn no_shards_means_no_sharding() {
        assert_eq!(from_args(&[], no_env), Ok(None));
        assert_eq!(from_args(&args("--shards 1"), no_env), Ok(None));
        assert_eq!(from_args(&args("--shards 0"), no_env), Ok(None));
    }

    #[test]
    fn bad_shards_are_refused() {
        assert!(from_args(&args("--shard 1"), no_env).is_err(), "a shard number needs a count");
        assert!(from_args(&args("--shard 2 --shards 2"), no_env).is_err(), "the shard must be below the count");
        assert!(from_args(&args("--shards 2"), no_env).is_err(), "a count needs this host's shard");
        assert!(from_args(&args("--shard 0 --shards 65"), no_env).is_err(), "at most 64 shards");
        assert!(from_args(&args("--shard x --shards 2"), no_env).is_err());
        assert!(from_args(&args("--shard 0 --shards 2 --shard-region -1"), no_env).is_err());
    }

    /// A tile id that `shard_of` places on `shard`, out of two with regions of 16 tiles.
    fn tile_on(shard: u32) -> String {
        (0..64)
            .flat_map(|i| (0..64).map(move |j| format!("atlas-earth-{i}-{j}")))
            .find(|id| vox_core::shard::shard_of(id, 2, 16) == shard)
            .expect("a tile on that shard")
    }

    /// A host of shard 1 of 2 holds the tiles `shard_of` puts on 1 and makes no others: asked for
    /// one of shard 0 it is not made, and the way to it is running (the other shard starts it).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_shard_makes_only_its_own_tiles() {
        use vox_server::doors::Way;
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let dir = std::env::temp_dir().join(format!("vox-host-shard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = crate::hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let atlas = crate::Atlas { name: "earth".into(), seed: 1, size: [64, 64], base, data: dir.clone(), snapshots: false, planet: None, places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let options = crate::Options { idle: Some(std::time::Duration::from_secs(60)), atlases: vec![atlas], shard: Some((1, 2, 16)), ..Default::default() };
        let host = Host::start(Vec::new(), options).await.unwrap();
        let (mine, theirs) = (tile_on(1), tile_on(0));
        assert!(host.owns(&mine) && !host.owns(&theirs));

        assert!(host.world_or_tile(&theirs).is_none(), "another shard's tile is not made here");
        assert!(!host.is_tile(&theirs), "nor shown as a tile of this host");
        assert!(host.world_or_tile(&mine).is_some(), "this shard's tile is made");
        assert_eq!(host.all().len(), 1, "only the one tile was made");

        let ways = host.world_or_tile(&mine).unwrap().cfg.ways.clone().expect("the host's ways");
        assert_eq!(ways.way(&theirs), Way::Running, "passed on: the other shard starts it");
        ways.wake(&theirs);
        assert!(host.world_or_tile(&theirs).is_none(), "a wake does not make another shard's tile");
        assert_eq!(host.all().len(), 1);
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The world secret the test hosts hold.
    const SECRET: &str = "s3cret-warm";

    /// A host of shard 1 of 2 with one atlas, serving its routes on a local port.
    async fn shard_host(name: &str, shard_warm: Option<String>) -> (Host, String, std::path::PathBuf) {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let dir = std::env::temp_dir().join(format!("vox-host-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = crate::hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let atlas = crate::Atlas { name: "earth".into(), seed: 1, size: [64, 64], base, data: dir.clone(), snapshots: false, planet: None, places: Vec::new(), landing: None, aliases: Vec::new(), keep: false };
        let options = crate::Options { idle: Some(std::time::Duration::from_secs(60)), atlases: vec![atlas], shard: Some((1, 2, 16)), shard_warm, shard_warm_secret: Some(SECRET.into()), ..Default::default() };
        let support = crate::Support { data: dir.clone(), secret: SECRET.into(), args: Vec::new() };
        let host = Host::start(Vec::new(), options).await.unwrap().with_support(Some(support));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = host.router();
        tokio::spawn(async move { axum::serve(listener, app).await });
        (host, url, dir)
    }

    /// `POST /w/<tile>/warm` starts the shard's own tile (204) and leases it; another shard's tile,
    /// a name that is no world, and a name that is no id are 404, and none of them is made.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_warm_route_starts_an_owned_tile_and_refuses_the_rest() {
        use vox_server::doors::Way;
        let (host, url, dir) = shard_host("warm-route", None).await;
        let (mine, theirs) = (tile_on(1), tile_on(0));
        let http = reqwest::Client::new();
        let post = |name: String| {
            let (http, url) = (http.clone(), url.clone());
            async move { http.post(format!("{url}/w/{name}/warm")).bearer_auth(SECRET).send().await.unwrap().status() }
        };
        assert_eq!(post(mine.clone()).await, 204);
        let w = host.world(&mine).expect("the tile was made");
        assert!(w.leased(), "the request leases the tile");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while w.way() != Way::Running {
            assert!(std::time::Instant::now() < deadline, "the warm request didn't start the tile");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(post(mine.clone()).await, 204, "again while it runs");
        assert_eq!(post(theirs.clone()).await, 404, "another shard's tile");
        assert_eq!(post("nowhere".into()).await, 404, "no such world");
        assert_eq!(post("Not-An-Id".into()).await, 404, "not a valid name");
        assert!(host.world(&theirs).is_none(), "the foreign tile was not made");
        assert_eq!(host.all().len(), 1);
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Without the world secret as a bearer (none, a wrong one, or no configured secret) the warm
    /// route answers 404 and neither makes, starts nor leases the tile.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_warm_route_needs_the_world_secret() {
        let (host, url, dir) = shard_host("warm-secret", None).await;
        let mine = tile_on(1);
        let http = reqwest::Client::new();
        let path = format!("{url}/w/{mine}/warm");
        assert_eq!(http.post(&path).send().await.unwrap().status(), 404, "no bearer");
        assert_eq!(http.post(&path).bearer_auth("wrong").send().await.unwrap().status(), 404, "wrong bearer");
        assert_eq!(http.post(&path).header("authorization", SECRET).send().await.unwrap().status(), 404, "not a bearer");
        assert!(host.world(&mine).is_none(), "refused requests made no tile");
        assert_eq!(http.post(&path).bearer_auth(SECRET).send().await.unwrap().status(), 204, "the secret");
        assert!(host.world(&mine).expect("made").leased());
        host.shutdown().await;

        // a host with no configured secret has no warm route to answer
        let _ = std::fs::remove_dir_all(&dir);
        let (host, _url, dir) = shard_host("warm-nosecret", None).await;
        let host = host.with_support(None);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url2 = format!("http://{}", listener.local_addr().unwrap());
        let app = host.router();
        tokio::spawn(async move { axum::serve(listener, app).await });
        assert_eq!(http.post(format!("{url2}/w/{mine}/warm")).bearer_auth(SECRET).send().await.unwrap().status(), 404);
        assert!(host.world(&mine).is_none());
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// With `shard_warm` a doorway's warm of another shard's tile becomes one `POST /w/<id>/warm`
    /// to that address (once, within the throttle); without it nothing is sent.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_foreign_warm_is_posted_to_the_front_end() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let stub = axum::Router::new().route(
            "/w/{name}/warm",
            axum::routing::post(move |axum::extract::Path(name): axum::extract::Path<String>, h: axum::http::HeaderMap| {
                let tx = tx.clone();
                async move {
                    // the request carries the world secret, as the real route needs
                    let bearer = h.get("authorization").and_then(|v| v.to_str().ok()) == Some(&format!("Bearer {SECRET}"));
                    let _ = tx.send(if bearer { name } else { format!("no bearer: {name}") });
                    axum::http::StatusCode::NO_CONTENT
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let front = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, stub).await });

        let (host, _url, dir) = shard_host("warm-foreign", Some(front)).await;
        let (mine, theirs) = (tile_on(1), tile_on(0));
        let ways = host.world_or_tile(&mine).unwrap().cfg.ways.clone().expect("the host's ways");
        ways.warm(&theirs);
        ways.warm(&theirs);
        let got = tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv()).await.expect("a request arrived").unwrap();
        assert_eq!(got, theirs);
        ways.warm(&theirs);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(rx.try_recv().is_err(), "the throttle held the repeats back");
        assert!(host.world(&theirs).is_none(), "nothing was made here");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);

        // without the flag a foreign warm sends nothing and makes nothing
        let (host, _url, dir) = shard_host("warm-none", None).await;
        let ways = host.world_or_tile(&mine).unwrap().cfg.ways.clone().expect("the host's ways");
        ways.warm(&theirs);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(rx.try_recv().is_err());
        assert!(host.world(&theirs).is_none());
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fixed world of another shard is not made by a shard host; without a shard it is.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_shard_does_not_make_a_foreign_world() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let cfg = crate::hosted_config(":memory:", palette.clone(), BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let spec = || crate::Spec { id: "yard".into(), aliases: vec![], cfg: cfg.clone(), keep: false };
        // `yard` is not a tile, so shard 0 holds it
        let host = Host::start(vec![spec()], crate::Options { idle: Some(std::time::Duration::from_secs(60)), shard: Some((1, 2, 16)), ..Default::default() }).await.unwrap();
        assert!(host.ids().is_empty());
        assert!(host.world("yard").is_none());
        assert!(!host.owns("yard"));
        host.shutdown().await;
        let host = Host::start(vec![spec()], crate::Options { idle: Some(std::time::Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        assert_eq!(host.ids(), vec!["yard".to_string()]);
        assert!(host.owns("yard"));
        host.shutdown().await;
    }
}
