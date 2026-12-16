//! How a world asks its host about the others: the host's weak handle, and the `Ways` a world
//! (and a doorway) calls to see whether a neighbour runs, is starting or is stopped, and to wake
//! it. The host itself stays in lib.rs; this file only reads it.

use std::sync::{
    Arc, OnceLock, RwLock, Weak,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

use crate::{Atlas, Host, Instances, Worlds, WAKE_EVERY, shard};
use crate::warm::{now_ms, WARM_LEASE};

/// The host as its worlds see it, without keeping it alive.
pub(crate) struct WeakHost {
    pub(crate) worlds: Weak<RwLock<Worlds>>,
    pub(crate) instances: Option<Weak<Instances>>,
    pub(crate) atlases: Weak<Vec<Atlas>>,
    pub(crate) warm_max: Arc<AtomicUsize>,
    pub(crate) shard: Option<shard::Shard>,
}

/// What a world asks its host about the others (ADR 0004 decision 12): whether a world by that
/// name is running, starting or stopped, and waking a stopped one.
pub(crate) struct HostWays {
    pub(crate) host: OnceLock<WeakHost>,
    /// worlds ask from their own threads; a wake runs on the host's runtime
    pub(crate) handle: tokio::runtime::Handle,
}

impl HostWays {
    pub(crate) fn host(&self) -> Option<Host> {
        let h = self.host.get()?;
        Some(Host {
            worlds: h.worlds.upgrade()?,
            instances: match &h.instances {
                Some(i) => Some(i.upgrade()?),
                None => None,
            },
            atlases: h.atlases.upgrade()?,
            support: None,
            warm_max: h.warm_max.clone(),
            shard: h.shard,
        })
    }
}

impl vox_server::doors::Ways for HostWays {
    fn way(&self, name: &str) -> vox_server::doors::Way {
        use vox_server::doors::Way;
        let Some(host) = self.host() else { return Way::Absent };
        // another shard's world is started by its own host; a doorway to it shows it running
        if !host.owns(name) {
            return Way::Running;
        }
        match host.world(name) {
            Some(w) => w.way(),
            // a tile not made yet is made (and started) on its first visit
            None if host.is_tile(name) => Way::Stopped,
            None => Way::Absent,
        }
    }

    fn warm(&self, name: &str) {
        let Some(host) = self.host() else { return };
        let Some(w) = host.world_or_tile(name) else { return };
        // an instance is made only by the directory and keeps its own time, so it gets no lease
        if w.ends.is_none() {
            let until = now_ms().saturating_add(u64::try_from(WARM_LEASE.as_millis()).unwrap_or(u64::MAX));
            w.warm_until.store(until, Ordering::Release);
        }
        // a stopped world starts as a wake does, and is throttled the same way
        self.wake(name);
    }

    fn wake(&self, name: &str) {
        let Some(host) = self.host() else { return };
        // an instance is made only by the directory, for a party; nothing else is woken twice
        let Some(w) = host.world_or_tile(name).filter(|w| w.ends.is_none() && w.way() == vox_server::doors::Way::Stopped) else { return };
        {
            let mut woken = w.woken.lock().unwrap_or_else(|e| e.into_inner());
            if woken.is_some_and(|t| t.elapsed() < WAKE_EVERY) {
                return;
            }
            *woken = Some(Instant::now());
        }
        self.handle.spawn(async move {
            if let Err(e) = w.ensure().await {
                tracing::warn!("vox-host: couldn't wake {}: {e}", w.id);
            }
        });
    }
}

