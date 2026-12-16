//! Warm leases and the warm budget (`--warm-max`). A player near a planet tile's edge makes the
//! host keep the tile across it running for a while (`HostWays::warm`, a lease). When more worlds
//! run with nobody in them than the budget allows, the ones whose leases end first are stopped.
//! A lease is unix milliseconds in `World::warm_until`, so the host's threads read it without the
//! world's slot lock. The budget only stops a world that has nobody in it, no live lease, and was
//! not used or woken within `WARM_GRACE`; a world a doorway just woke is never stopped by it.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use vox_server::Server;

use crate::World;

/// How long a doorway's warm request keeps a world running. Each new request renews it, so a
/// player who stays near an edge keeps the tile across it running.
pub(crate) const WARM_LEASE: Duration = Duration::from_secs(120);

/// How long after a use or a wake a world is safe from the warm budget. A doorway wakes a world
/// just before a player reaches it; without this grace the budget could stop it again at once.
pub(crate) const WARM_GRACE: Duration = Duration::from_secs(30);

/// The warm budget (`--warm-max`) when none is given: how many worlds may run with nobody in them.
pub const DEFAULT_WARM_MAX: usize = 3;

impl World {
    /// Whether a doorway's lease keeps it running now.
    pub(crate) fn leased(&self) -> bool {
        self.warm_until.load(Ordering::Acquire) > now_ms()
    }

    /// Running with nobody in it: the end of its lease, and whether the warm budget may stop it now
    /// (no live lease, and not used or woken within [`WARM_GRACE`]). None if it is stopped or in use.
    pub(crate) async fn empty_lease(&self) -> Option<(u64, bool)> {
        let (server, used) = {
            let slot = self.slot.lock().await;
            let (server, used) = slot.as_ref()?;
            (server.clone(), *used)
        };
        if busy(&server).await {
            return None;
        }
        let until = self.warm_until.load(Ordering::Acquire);
        Some((until, until <= now_ms() && used.elapsed() >= WARM_GRACE))
    }

    /// Stops it if nobody is in it and the budget may stop it (see [`World::empty_lease`]): the warm
    /// budget's stop (see [`stop_over_budget`]). It checks again under the slot lock, so a lease or a
    /// use that came after the choice keeps it running. Returns whether it stopped.
    pub(crate) async fn stop_empty(&self) -> bool {
        let mut slot = self.slot.lock().await;
        let Some((server, used)) = slot.as_ref() else { return false };
        let used = *used;
        if busy(server).await || self.leased() || used.elapsed() < WARM_GRACE {
            return false;
        }
        let (server, _) = slot.take().expect("running");
        self.state.store(super::STOPPED, Ordering::Release);
        server.shutdown().await;
        tracing::info!("vox-host: stopped {} (over the warm budget)", self.id);
        true
    }
}

/// Whether a world has anyone in it: a player, a watcher or a witness. A world that doesn't answer
/// counts as in use, so it is not stopped on a guess.
pub(crate) async fn busy(server: &Server) -> bool {
    server.status().await.is_none_or(|s| !s.players.is_empty() || s.watchers > 0 || s.witnesses > 0)
}

/// The time in unix milliseconds, the clock the leases are kept on.
pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).ok().and_then(|d| u64::try_from(d.as_millis()).ok()).unwrap_or(0)
}

/// The worlds to stop so that no more than `warm_max` running ones with nobody in them are left.
/// Each is (world, end of its lease, may stop now). Every one counts toward `warm_max`, but only
/// those that may stop are chosen, the ones whose lease ends first. So a leased or just-used world
/// is never stopped, and the count can stay over `warm_max` while players need the tiles. Pure, so
/// the choice is tested without a server.
fn over_budget<T: Clone>(empty: &[(T, u64, bool)], warm_max: usize) -> Vec<T> {
    let extra = empty.len().saturating_sub(warm_max);
    if extra == 0 {
        return Vec::new();
    }
    let mut by_lease: Vec<&(T, u64, bool)> = empty.iter().filter(|c| c.2).collect();
    by_lease.sort_by_key(|c| c.1);
    by_lease.into_iter().take(extra).map(|c| c.0.clone()).collect()
}

/// The warm budget (`--warm-max`): with more than `warm_max` worlds running with nobody in them,
/// stops the unleased, unused ones whose lease ends first (see [`over_budget`]). A `keep` world and
/// an instance are never counted. Run only when idle-stop is set (`look_after`).
pub(crate) async fn stop_over_budget(all: &[Arc<World>], warm_max: usize) {
    let mut empty = Vec::new();
    for w in all {
        if w.keep || w.ends.is_some() {
            continue;
        }
        if let Some((until, may_stop)) = w.empty_lease().await {
            empty.push((w.clone(), until, may_stop));
        }
    }
    for w in over_budget(&empty, warm_max) {
        w.stop_empty().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Host, Options, Spec, hosted_config};
    use std::time::Instant;

    /// A world asked to be warm starts when it is stopped, and the request sets its lease.
    #[tokio::test(flavor = "multi_thread")]
    async fn warm_starts_a_stopped_world_and_leases_it() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let cfg = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let spec = Spec { id: "warm".into(), aliases: vec![], cfg, keep: false };
        let host = Host::start(vec![spec], Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        let w = host.world("warm").expect("the world");
        assert_eq!(w.way(), vox_server::doors::Way::Stopped);
        assert!(!w.leased());
        let ways = w.cfg.ways.clone().expect("the host's ways");
        ways.warm("warm");
        assert!(w.leased(), "a warm request sets a lease");
        let deadline = Instant::now() + Duration::from_secs(60);
        while w.way() != vox_server::doors::Way::Running {
            assert!(Instant::now() < deadline, "warm didn't start the world");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        host.shutdown().await;
    }

    /// A leased world nobody is in is not stopped for being idle; once its lease has run out it is.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_lease_keeps_an_empty_world_running() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let cfg = hosted_config(":memory:", palette, BLOCKS, &[], "127.0.0.1:7790").unwrap();
        let spec = Spec { id: "lease".into(), aliases: vec![], cfg, keep: false };
        let host = Host::start(vec![spec], Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        let w = host.world("lease").expect("the world");
        w.ensure().await.unwrap();
        w.warm_until.store(now_ms() + 60_000, Ordering::Release);
        assert!(!w.stop_if_done(Duration::ZERO).await, "a leased world is not stopped for being idle");
        assert!(w.running().await.is_some());
        w.warm_until.store(0, Ordering::Release);
        assert!(w.stop_if_done(Duration::ZERO).await, "an unleased empty world is stopped");
        host.shutdown().await;
    }

    /// The budget choice: the evictable candidates whose leases end first, as many as are over
    /// `warm_max`. A candidate that may not stop counts but is never chosen.
    #[test]
    fn over_budget_stops_the_leases_that_end_first() {
        let c: [(&str, u64, bool); 3] = [("a", 30, true), ("b", 10, true), ("c", 20, true)];
        assert!(over_budget(&c, 3).is_empty());
        assert_eq!(over_budget(&c, 2), vec!["b"]);
        assert_eq!(over_budget(&c, 1), vec!["b", "c"]);
        assert_eq!(over_budget(&c, 0), vec!["b", "c", "a"]);
        assert!(over_budget::<&str>(&[], 0).is_empty());
    }

    /// A live-leased world is never chosen, even with the earliest lease; the budget stays over.
    #[test]
    fn over_budget_never_chooses_a_live_lease() {
        let c: [(&str, u64, bool); 3] = [("a", 30, true), ("b", 10, false), ("c", 20, true)];
        assert_eq!(over_budget(&c, 2), vec!["c"], "one over, and the first evictable one goes");
        assert_eq!(over_budget(&c, 0), vec!["c", "a"], "b is leased, so it is not chosen");
    }

    /// Ages a world's last use by `ago`, as if no doorway or player had used it for that long.
    async fn used_ago(w: &World, ago: Duration) {
        let mut slot = w.slot.lock().await;
        if let Some((_, used)) = slot.as_mut() {
            *used = Instant::now().checked_sub(ago).unwrap_or(*used);
        }
    }

    /// With a budget of one and two empty worlds running, both unleased and unused for a minute, the
    /// one whose lease ends first is stopped and the other keeps running.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_warm_budget_stops_the_earliest_lease() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let spec = |id: &str| Spec { id: id.into(), aliases: vec![], cfg: hosted_config(":memory:", palette.clone(), BLOCKS, &[], "127.0.0.1:7790").unwrap(), keep: false };
        let host = Host::start(vec![spec("early"), spec("late")], Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        let (early, late) = (host.world("early").expect("early"), host.world("late").expect("late"));
        early.ensure().await.unwrap();
        late.ensure().await.unwrap();
        used_ago(&early, Duration::from_secs(60)).await;
        used_ago(&late, Duration::from_secs(60)).await;
        let now = now_ms();
        early.warm_until.store(now - 60_000, Ordering::Release);
        late.warm_until.store(now - 30_000, Ordering::Release);
        stop_over_budget(&host.all(), 1).await;
        assert!(early.running().await.is_none(), "the lease that ends first is stopped");
        assert!(late.running().await.is_some(), "the other world keeps running");
        host.shutdown().await;
    }

    /// The budget never stops a world under a live lease, nor one used or woken 5 s ago; it stops the
    /// one unused for a minute, even with a budget of none.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_budget_spares_a_live_lease_and_a_recent_use() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        let palette = vox_core::palette_names(BLOCKS).unwrap();
        let spec = |id: &str| Spec { id: id.into(), aliases: vec![], cfg: hosted_config(":memory:", palette.clone(), BLOCKS, &[], "127.0.0.1:7790").unwrap(), keep: false };
        let host = Host::start(vec![spec("leased"), spec("recent"), spec("old")], Options { idle: Some(Duration::from_secs(60)), ..Default::default() }).await.unwrap();
        let (leased, recent, old) = (host.world("leased").expect("leased"), host.world("recent").expect("recent"), host.world("old").expect("old"));
        for w in [&leased, &recent, &old] {
            w.ensure().await.unwrap();
        }
        used_ago(&leased, Duration::from_secs(60)).await;
        used_ago(&recent, Duration::from_secs(5)).await;
        used_ago(&old, Duration::from_secs(60)).await;
        leased.warm_until.store(now_ms() + 60_000, Ordering::Release);
        stop_over_budget(&host.all(), 0).await;
        assert!(leased.running().await.is_some(), "a live lease is never evicted");
        assert!(recent.running().await.is_some(), "a world used 5 s ago is never evicted");
        assert!(old.running().await.is_none(), "the unleased, unused world is stopped");
        host.shutdown().await;
    }
}
