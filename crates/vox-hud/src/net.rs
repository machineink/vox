//! Network traffic counters the game's netcode feeds. Bevy has no networking of its own, so
//! nothing here is measured automatically; the HUD's network rows stay hidden until the game
//! records something.

use bevy::prelude::*;
use std::time::Duration;

/// Network counters for the HUD. Call the `record_*` methods from your netcode as packets go
/// out and come in, and `set_rtt` / `set_packet_loss` when your transport measures them.
/// The HUD turns the counters into per-second rates once a second.
///
/// ```
/// # use bevy::prelude::*;
/// # use vox_hud::NetworkStats;
/// fn on_packet(mut net: ResMut<NetworkStats>) {
///     net.record_received(1200);
///     net.record_sent(80);
///     net.set_rtt(std::time::Duration::from_millis(34));
/// }
/// ```
#[derive(Resource, Default, Debug, Clone)]
pub struct NetworkStats {
    sent_bytes: u64,
    received_bytes: u64,
    sent_packets: u64,
    received_packets: u64,
    rtt: Option<Duration>,
    jitter: Option<Duration>,
    packet_loss: Option<f32>,
    rates: Option<NetworkRates>,
    window: Sample,
}

#[derive(Default, Debug, Clone, Copy)]
struct Sample {
    elapsed: Duration,
    sent_bytes: u64,
    received_bytes: u64,
    sent_packets: u64,
    received_packets: u64,
}

/// Per-second rates over the last sample window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NetworkRates {
    /// Bytes sent per second.
    pub sent_bytes: f64,
    /// Bytes received per second.
    pub received_bytes: f64,
    /// Packets (or messages) sent per second.
    pub sent_packets: f64,
    /// Packets (or messages) received per second.
    pub received_packets: f64,
}

impl NetworkStats {
    /// Count one outgoing packet of `bytes` (payload plus headers, as you prefer).
    pub fn record_sent(&mut self, bytes: usize) {
        self.sent_bytes += bytes as u64;
        self.sent_packets += 1;
    }

    /// Count one incoming packet of `bytes`.
    pub fn record_received(&mut self, bytes: usize) {
        self.received_bytes += bytes as u64;
        self.received_packets += 1;
    }

    /// Latest round-trip time, or `None` when disconnected.
    pub fn set_rtt(&mut self, rtt: impl Into<Option<Duration>>) {
        self.rtt = rtt.into();
    }

    /// Latest RTT variation, if your transport reports it.
    pub fn set_jitter(&mut self, jitter: impl Into<Option<Duration>>) {
        self.jitter = jitter.into();
    }

    /// Packet loss in percent (0–100), if your transport reports it.
    pub fn set_packet_loss(&mut self, percent: impl Into<Option<f32>>) {
        self.packet_loss = percent.into();
    }

    /// Bytes sent since startup.
    pub fn total_sent(&self) -> u64 {
        self.sent_bytes
    }

    /// Bytes received since startup.
    pub fn total_received(&self) -> u64 {
        self.received_bytes
    }

    /// Rates over the last completed sample window, or `None` before the first one.
    pub fn rates(&self) -> Option<NetworkRates> {
        self.rates
    }

    /// Round-trip time, as last set.
    pub fn rtt(&self) -> Option<Duration> {
        self.rtt
    }

    /// RTT variation, as last set.
    pub fn jitter(&self) -> Option<Duration> {
        self.jitter
    }

    /// Packet loss in percent, as last set.
    pub fn packet_loss(&self) -> Option<f32> {
        self.packet_loss
    }

    /// True once the game has recorded any traffic or set any link figure.
    pub fn is_active(&self) -> bool {
        self.sent_packets > 0
            || self.received_packets > 0
            || self.rtt.is_some()
            || self.packet_loss.is_some()
    }

    /// Advance the sample window by `dt`; every `period` the rates are recomputed.
    pub(crate) fn tick(&mut self, dt: Duration, period: Duration) {
        self.window.elapsed += dt;
        if self.window.elapsed < period {
            return;
        }
        let secs = self.window.elapsed.as_secs_f64();
        let w = self.window;
        self.rates = Some(NetworkRates {
            sent_bytes: (self.sent_bytes - w.sent_bytes) as f64 / secs,
            received_bytes: (self.received_bytes - w.received_bytes) as f64 / secs,
            sent_packets: (self.sent_packets - w.sent_packets) as f64 / secs,
            received_packets: (self.received_packets - w.received_packets) as f64 / secs,
        });
        self.window = Sample {
            elapsed: Duration::ZERO,
            sent_bytes: self.sent_bytes,
            received_bytes: self.received_bytes,
            sent_packets: self.sent_packets,
            received_packets: self.received_packets,
        };
    }
}

pub(crate) fn tick_network(time: Res<Time<Real>>, mut net: ResMut<NetworkStats>) {
    net.bypass_change_detection()
        .tick(time.delta(), Duration::from_secs(1));
}

/// `12.3 KB/s`, `1.2 MB/s`, `512 B/s`.
pub(crate) fn rate(bytes_per_sec: f64) -> String {
    const K: f64 = 1024.0;
    if bytes_per_sec >= K * K {
        format!("{:.1} MB/s", bytes_per_sec / (K * K))
    } else if bytes_per_sec >= K {
        format!("{:.1} KB/s", bytes_per_sec / K)
    } else {
        format!("{bytes_per_sec:.0} B/s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_over_window() {
        let mut n = NetworkStats::default();
        assert!(!n.is_active());
        for _ in 0..10 {
            n.record_sent(100);
            n.record_received(1000);
        }
        n.tick(Duration::from_millis(500), Duration::from_secs(1));
        assert!(n.rates().is_none());
        n.tick(Duration::from_millis(1500), Duration::from_secs(1)); // 2 s window
        let r = n.rates().unwrap();
        assert_eq!(r.sent_bytes, 500.0);
        assert_eq!(r.received_bytes, 5000.0);
        assert_eq!(r.sent_packets, 5.0);
        // Next window starts empty.
        n.tick(Duration::from_secs(1), Duration::from_secs(1));
        assert_eq!(n.rates().unwrap().received_bytes, 0.0);
        assert!(n.is_active());
    }

    #[test]
    fn rate_units() {
        assert_eq!(rate(512.0), "512 B/s");
        assert_eq!(rate(12.3 * 1024.0), "12.3 KB/s");
        assert_eq!(rate(1.5 * 1024.0 * 1024.0), "1.5 MB/s");
    }
}
