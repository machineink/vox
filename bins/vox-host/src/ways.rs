//! How a world asks its host about the others: the host's weak handle, and the `Ways` a world
//! (and a doorway) calls to see whether a neighbour runs, is starting or is stopped, and to wake
//! it. The host itself stays in lib.rs; this file only reads it.

use std::collections::HashMap;
use std::sync::{
    Arc, Mutex, OnceLock, RwLock, Weak,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use crate::{Atlas, Host, Instances, Worlds, WAKE_EVERY, shard, valid_id};
use crate::warm::{now_ms, WARM_LEASE};

/// The host as its worlds see it, without keeping it alive.
pub(crate) struct WeakHost {
    pub(crate) worlds: Weak<RwLock<Worlds>>,
    pub(crate) instances: Option<Weak<Instances>>,
    pub(crate) atlases: Weak<Vec<Atlas>>,
    pub(crate) warm_max: Arc<AtomicUsize>,
    pub(crate) shard: Option<shard::Shard>,
    pub(crate) reloads: Arc<std::sync::OnceLock<Vec<Arc<crate::Reload>>>>,
}

/// What a world asks its host about the others (ADR 0004 decision 12): whether a world by that
/// name is running, starting or stopped, and waking a stopped one.
pub(crate) struct HostWays {
    pub(crate) host: OnceLock<WeakHost>,
    /// worlds ask from their own threads; a wake runs on the host's runtime
    pub(crate) handle: tokio::runtime::Handle,
    /// `--shard-warm`: how to ask another shard to warm its world. None: a foreign warm does nothing.
    pub(crate) foreign: Option<ForeignWarm>,
}

/// A foreign world is at most asked to warm this often (per name): doorways ask every few seconds
/// while a player stands near an edge, and the other shard's lease lasts two minutes.
const FOREIGN_WARM_EVERY: Duration = Duration::from_secs(30);
/// The most names the throttle remembers; past it nothing new is sent until old ones expire.
const FOREIGN_WARM_CAP: usize = 256;
/// How long a warm request to another shard may take before it is given up.
const FOREIGN_WARM_TIMEOUT: Duration = Duration::from_secs(10);

/// Asking another shard's host (through the front end that routes by shard) to start a world it
/// holds, so a crossing to it finds it running (`POST {base}/w/<name>/warm`).
pub(crate) struct ForeignWarm {
    base: String,
    /// the world secret, sent as a bearer: the other shard's warm route answers nobody else
    secret: String,
    client: reqwest::Client,
    sent: Mutex<HashMap<String, Instant>>,
}

impl ForeignWarm {
    pub(crate) fn new(base: &str, secret: String) -> Result<ForeignWarm, String> {
        let client = reqwest::Client::builder().timeout(FOREIGN_WARM_TIMEOUT).build().map_err(|e| format!("--shard-warm: {e}"))?;
        Ok(ForeignWarm { base: base.trim_end_matches('/').to_string(), secret, client, sent: Mutex::new(HashMap::new()) })
    }

    /// Whether a request for `name` may go now; if so it is counted as sent.
    fn due(&self, name: &str) -> bool {
        let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        if sent.get(name).is_some_and(|t| t.elapsed() < FOREIGN_WARM_EVERY) {
            return false;
        }
        if sent.len() >= FOREIGN_WARM_CAP {
            sent.retain(|_, t| t.elapsed() < FOREIGN_WARM_EVERY);
            if sent.len() >= FOREIGN_WARM_CAP {
                return false;
            }
        }
        sent.insert(name.to_string(), Instant::now());
        true
    }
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
            reloads: h.reloads.clone(),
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
        if host.owns(name) {
            host.warm_owned(name, &self.handle);
        } else if let Some(foreign) = &self.foreign {
            self.warm_foreign(foreign, name);
        }
    }

    fn wake(&self, name: &str) {
        let Some(host) = self.host() else { return };
        host.wake_owned(name, &self.handle);
    }
}

impl HostWays {
    /// Asks the shard that holds `name` to warm it: a request in the background that nobody waits
    /// for, at most one per name every [`FOREIGN_WARM_EVERY`].
    fn warm_foreign(&self, foreign: &ForeignWarm, name: &str) {
        // the name goes into a URL path: only what a world's name may be
        if !valid_id(name) || !foreign.due(name) {
            return;
        }
        let url = format!("{}/w/{name}/warm", foreign.base);
        let client = foreign.client.clone();
        let secret = foreign.secret.clone();
        let name = name.to_string();
        self.handle.spawn(async move {
            match client.post(&url).bearer_auth(&secret).send().await {
                Ok(r) if r.status().is_success() => {}
                Ok(r) => tracing::warn!("vox-host: asking another shard to warm {name}: {}", r.status()),
                Err(e) => tracing::warn!("vox-host: asking another shard to warm {name}: {e}"),
            }
        });
    }
}

impl Host {
    /// Keeps a world of this host warm (a lease) and starts it if it is stopped, as a doorway's warm
    /// request does. False when this host has no such world (a foreign or unknown name, or an
    /// instance, which only the directory makes and which keeps its own time).
    pub(crate) fn warm_owned(&self, name: &str, handle: &tokio::runtime::Handle) -> bool {
        let Some(w) = self.world_or_tile(name).filter(|w| w.ends.is_none()) else { return false };
        let until = now_ms().saturating_add(u64::try_from(WARM_LEASE.as_millis()).unwrap_or(u64::MAX));
        w.warm_until.store(until, Ordering::Release);
        // a stopped world starts as a wake does, and is throttled the same way
        self.wake_owned(name, handle);
        true
    }

    /// Starts a stopped world of this host in the background, at most once every [`WAKE_EVERY`].
    pub(crate) fn wake_owned(&self, name: &str, handle: &tokio::runtime::Handle) {
        // an instance is made only by the directory, for a party; nothing else is woken twice
        let Some(w) = self.world_or_tile(name).filter(|w| w.ends.is_none() && w.way() == vox_server::doors::Way::Stopped) else { return };
        {
            let mut woken = w.woken.lock().unwrap_or_else(|e| e.into_inner());
            if woken.is_some_and(|t| t.elapsed() < WAKE_EVERY) {
                return;
            }
            *woken = Some(Instant::now());
        }
        handle.spawn(async move {
            if let Err(e) = w.ensure().await {
                tracing::warn!("vox-host: couldn't wake {}: {e}", w.id);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name is sent for once per window; another name is not held back; and a full table of
    /// recent names takes no new one.
    #[test]
    fn a_foreign_warm_is_sent_once_a_window_per_name() {
        let f = ForeignWarm::new("http://127.0.0.1:1/", "s3cret".into()).unwrap();
        assert_eq!(f.base, "http://127.0.0.1:1", "no trailing slash");
        assert!(f.due("atlas-a-1-1"));
        assert!(!f.due("atlas-a-1-1"), "the same name again within the window");
        assert!(f.due("atlas-a-1-2"), "another name is its own");
        // an old entry is sent for again
        f.sent.lock().unwrap().insert("atlas-a-1-1".into(), Instant::now() - FOREIGN_WARM_EVERY - Duration::from_secs(1));
        assert!(f.due("atlas-a-1-1"));
        // the table is bounded: fill it with recent names and nothing new passes
        for i in 0..FOREIGN_WARM_CAP {
            f.sent.lock().unwrap().insert(format!("filler-{i}"), Instant::now());
        }
        assert!(!f.due("atlas-a-9-9"), "a full table of recent names takes no more");
        assert!(f.sent.lock().unwrap().len() <= FOREIGN_WARM_CAP + 3);
        // expired entries make room
        f.sent.lock().unwrap().values_mut().for_each(|t| *t = Instant::now() - FOREIGN_WARM_EVERY - Duration::from_secs(1));
        assert!(f.due("atlas-a-9-9"));
        assert!(f.sent.lock().unwrap().len() <= 1, "expired names were dropped");
    }
}

