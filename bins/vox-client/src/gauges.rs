//! The machine's gauges for the performance journal (native only): once a second while a capture
//! window is open, a thread reads what the system offers about the CPU, memory, GPU and power, and
//! the capture's frame system adds the game's own counts, so the journal has time series to set
//! beside the frame times (a clock that fell, a temperature that rose, memory that ran out).
//!
//! Linux only (`/proc`, `/sys`): the Steam Deck's Linux is where it was asked for. A gauge the machine
//! does not give is left out, never an error; on other systems the thread has nothing to read and the
//! journal has only the game's own gauges. The parsers are plain functions of text, tested below.
//! Nothing here names the player: counts, percentages, megabytes, degrees, watts and megahertz.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The latest system gauges, `(name, value)`, replaced each second by the sampler.
static LATEST: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The system gauges as of the last second (empty before the first read or off Linux).
pub fn latest() -> Vec<(String, f64)> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Starts the sampler thread (once), reading every second until [`stop`].
pub fn start() {
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let spawned = std::thread::Builder::new().name("vox-gauges".into()).spawn(|| {
        let mut sampler = Sampler::default();
        while RUNNING.load(Ordering::Acquire) {
            let gauges = sampler.read();
            *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = gauges;
            // in short steps, so a stop is heard at once
            for _ in 0..10 {
                if !RUNNING.load(Ordering::Acquire) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

/// Stops the sampler.
pub fn stop() {
    RUNNING.store(false, Ordering::Release);
}

/// What the sampler keeps between reads: counters to turn into shares of the time between them.
#[derive(Default)]
struct Sampler {
    /// `/proc/stat`'s first line: (busy jiffies, total jiffies)
    #[cfg(target_os = "linux")]
    system: Option<(u64, u64)>,
    /// this process's utime + stime jiffies, and the total jiffies when it was read
    #[cfg(target_os = "linux")]
    process: Option<(u64, u64)>,
    /// the heap's counters at the last read, and the highest live size seen
    heap_last: Option<crate::heap::Heap>,
    heap_peak: u64,
    /// the GPU card's folder, found once
    #[cfg(target_os = "linux")]
    card: Option<Option<String>>,
}

impl Sampler {
    fn read(&mut self) -> Vec<(String, f64)> {
        let mut g: Vec<(String, f64)> = Vec::new();
        #[cfg(target_os = "linux")]
        self.read_linux(&mut g);
        // the game's own heap (counted by `heap`), beside the process's resident size above
        let heap = crate::heap::now();
        self.heap_peak = self.heap_peak.max(heap.live);
        g.push(("heap_mb".into(), heap.live as f64 / 1_048_576.0));
        g.push(("heap_peak_mb".into(), self.heap_peak as f64 / 1_048_576.0));
        if let Some(last) = self.heap_last {
            g.push(("allocs_s".into(), heap.allocs.saturating_sub(last.allocs) as f64));
            g.push(("frees_s".into(), heap.frees.saturating_sub(last.frees) as f64));
        }
        self.heap_last = Some(heap);
        g
    }

    #[cfg(target_os = "linux")]
    fn read_linux(&mut self, g: &mut Vec<(String, f64)>) {
        let text = |path: &str| std::fs::read_to_string(path).ok();
        let num = |path: &str| text(path).and_then(|t| t.trim().parse::<f64>().ok());
        let mut put = |name: &str, v: Option<f64>| {
            if let Some(v) = v.filter(|v| v.is_finite()) {
                g.push((name.to_string(), v));
            }
        };

        // the whole machine's CPU, and this process's share of it, from the jiffies since the last read
        let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
        let sys = text("/proc/stat").and_then(|t| parse_proc_stat(&t));
        if let Some((busy, total)) = sys {
            if let Some((b0, t0)) = self.system.filter(|(_, t0)| total > *t0) {
                put("cpu_system_pct", Some(100.0 * busy.saturating_sub(b0) as f64 / (total - t0) as f64));
            }
            self.system = Some((busy, total));
        }
        let proc_ticks = text("/proc/self/stat").and_then(|t| parse_self_stat(&t));
        if let (Some(ticks), Some((_, total))) = (proc_ticks, sys) {
            if let Some((p0, t0)) = self.process.filter(|(_, t0)| total > *t0) {
                // of one core, as `top` shows it (a process on four cores can be 400)
                put("cpu_process_pct", Some(100.0 * cpus as f64 * ticks.saturating_sub(p0) as f64 / (total - t0) as f64));
            }
            self.process = Some((ticks, total));
        }
        if let Some(s) = text("/proc/self/status") {
            put("rss_mb", status_kb(&s, "VmRSS:").map(|k| k / 1024.0));
            put("threads", status_kb(&s, "Threads:"));
            // the process's highest resident size so far, and what it has in swap
            put("rss_peak_mb", status_kb(&s, "VmHWM:").map(|k| k / 1024.0));
            put("proc_swap_mb", status_kb(&s, "VmSwap:").map(|k| k / 1024.0));
        }
        if let Some(m) = text("/proc/meminfo") {
            let total = status_kb(&m, "MemTotal:");
            let avail = status_kb(&m, "MemAvailable:");
            put("ram_used_mb", total.zip(avail).map(|(t, a)| (t - a) / 1024.0));
            put("swap_used_mb", status_kb(&m, "SwapTotal:").zip(status_kb(&m, "SwapFree:")).map(|(t, f)| (t - f) / 1024.0));
        }
        // pressure stall information: the share of the last ten seconds something waited for the CPU, memory or I/O
        for (name, path) in [("psi_cpu_pct", "/proc/pressure/cpu"), ("psi_mem_pct", "/proc/pressure/memory"), ("psi_io_pct", "/proc/pressure/io")] {
            put(name, text(path).and_then(|t| parse_psi(&t)));
        }
        // the clocks: a CPU that is held down shows as its lowest core far under its highest
        let freqs: Vec<f64> = (0..cpus).filter_map(|i| num(&format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq"))).map(|k| k / 1000.0).collect();
        if !freqs.is_empty() {
            put("cpu_mhz_avg", Some(freqs.iter().sum::<f64>() / freqs.len() as f64));
            put("cpu_mhz_min", freqs.iter().copied().reduce(f64::min));
            put("cpu_mhz_max", freqs.iter().copied().reduce(f64::max));
        }
        // the CPU's temperature and the Deck's fan, from hwmon
        if let Ok(dirs) = std::fs::read_dir("/sys/class/hwmon") {
            for d in dirs.flatten() {
                let p = d.path();
                let name = text(&format!("{}/name", p.display())).unwrap_or_default();
                let at = |f: &str| num(&format!("{}/{f}", p.display()));
                match name.trim() {
                    "k10temp" | "coretemp" => put("cpu_temp_c", at("temp1_input").map(|m| m / 1000.0)),
                    "steamdeck_hwmon" => put("fan_rpm", at("fan1_input")),
                    _ => {}
                }
            }
        }
        // the GPU (AMD: amdgpu's files; the Deck's APU is one)
        let card = self.card.get_or_insert_with(find_amd_card).clone();
        if let Some(card) = card {
            let at = |f: &str| num(&format!("{card}/{f}"));
            put("gpu_busy_pct", at("gpu_busy_percent"));
            put("vram_used_mb", at("mem_info_vram_used").map(|b| b / 1_048_576.0));
            put("vram_total_mb", at("mem_info_vram_total").map(|b| b / 1_048_576.0));
            put("gtt_used_mb", at("mem_info_gtt_used").map(|b| b / 1_048_576.0));
            put("gpu_mhz", text(&format!("{card}/pp_dpm_sclk")).and_then(|t| parse_dpm_mhz(&t)));
            put("gpu_mem_mhz", text(&format!("{card}/pp_dpm_mclk")).and_then(|t| parse_dpm_mhz(&t)));
            if let Ok(dirs) = std::fs::read_dir(format!("{card}/hwmon")) {
                for d in dirs.flatten() {
                    let p = d.path();
                    let h = |f: &str| num(&format!("{}/{f}", p.display()));
                    put("gpu_temp_c", h("temp1_input").map(|m| m / 1000.0));
                    put("gpu_power_w", h("power1_average").or_else(|| h("power1_input")).map(|u| u / 1_000_000.0));
                    put("gpu_power_cap_w", h("power1_cap").map(|u| u / 1_000_000.0));
                }
            }
        }
        // the battery (a handheld's draw, and whether it is on its charger)
        if let Ok(dirs) = std::fs::read_dir("/sys/class/power_supply") {
            for d in dirs.flatten() {
                let p = d.path();
                let at = |f: &str| num(&format!("{}/{f}", p.display()));
                let kind = text(&format!("{}/type", p.display())).unwrap_or_default();
                match kind.trim() {
                    "Battery" => {
                        put("battery_pct", at("capacity"));
                        put("battery_power_w", at("power_now").map(|u| u / 1_000_000.0));
                        let status = text(&format!("{}/status", p.display())).unwrap_or_default();
                        put("battery_discharging", Some(f64::from(u8::from(status.trim() == "Discharging"))));
                    }
                    "Mains" => put("ac_online", at("online")),
                    _ => {}
                }
            }
        }
    }
}

/// The folder of the first AMD GPU (vendor 0x1002) under `/sys/class/drm`, if any.
#[cfg(target_os = "linux")]
fn find_amd_card() -> Option<String> {
    let mut cards: Vec<_> = std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("card") && n[4..].chars().all(|c| c.is_ascii_digit())
        })
        .collect();
    cards.sort_by_key(|e| e.file_name());
    cards.into_iter().map(|e| e.path().join("device")).find(|d| std::fs::read_to_string(d.join("vendor")).is_ok_and(|v| v.trim() == "0x1002")).map(|d| d.to_string_lossy().into_owned())
}

/// `/proc/stat`'s first line as (busy, total) jiffies: idle and iowait are not busy.
pub fn parse_proc_stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().next()?;
    let f: Vec<u64> = line.strip_prefix("cpu")?.split_whitespace().map_while(|x| x.parse().ok()).collect();
    if f.len() < 4 {
        return None;
    }
    let total: u64 = f.iter().take(8).sum();
    let idle = f[3] + f.get(4).copied().unwrap_or(0);
    Some((total.saturating_sub(idle), total))
}

/// A process's utime + stime in jiffies from `/proc/<pid>/stat`: fields 14 and 15, counted after the
/// `)` that ends the command name (which may hold spaces and parentheses).
pub fn parse_self_stat(text: &str) -> Option<u64> {
    let rest = &text[text.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // after the name, field 3 (state) is index 0, so utime (14) is index 11 and stime (15) is 12
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

/// A number after `key` in a `/proc` status or meminfo text (kB or a count).
pub fn status_kb(text: &str, key: &str) -> Option<f64> {
    text.lines().find_map(|l| l.strip_prefix(key))?.split_whitespace().next()?.parse().ok()
}

/// The `some avg10=` figure of a pressure file.
pub fn parse_psi(text: &str) -> Option<f64> {
    let some = text.lines().find(|l| l.starts_with("some"))?;
    some.split_whitespace().find_map(|w| w.strip_prefix("avg10="))?.parse().ok()
}

/// The current clock of a `pp_dpm_*` file: the line marked `*`, `1: 800Mhz *`.
pub fn parse_dpm_mhz(text: &str) -> Option<f64> {
    let l = text.lines().find(|l| l.trim_end().ends_with('*'))?;
    l.split_whitespace().nth(1)?.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proc_files_parse() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n";
        assert_eq!(parse_proc_stat(stat), Some((150, 1000)), "idle and iowait are not busy");
        assert_eq!(parse_proc_stat("cpu 1 2"), None);
        // a command name with spaces and a parenthesis in it
        let me = "1234 (vox (client) x) S 1 2 3 4 5 6 7 8 9 10 120 30 0 0 20 0 5 0 100";
        assert_eq!(parse_self_stat(me), Some(150));
        assert_eq!(status_kb("Name:\tx\nVmRSS:\t  800000 kB\nThreads:\t42\n", "VmRSS:"), Some(800000.0));
        assert_eq!(status_kb("Threads:\t42\n", "Threads:"), Some(42.0));
        assert_eq!(parse_psi("some avg10=1.50 avg60=0.00 avg300=0.00 total=1\nfull avg10=0.5 avg60=0 avg300=0 total=0\n"), Some(1.5));
        assert_eq!(parse_dpm_mhz("0: 200Mhz\n1: 1600Mhz *\n2: 2700Mhz\n"), Some(1600.0));
        assert_eq!(parse_dpm_mhz("0: 200Mhz\n"), None);
    }

    #[test]
    fn a_read_never_fails_and_has_only_numbers() {
        let mut s = Sampler::default();
        let first = s.read();
        let second = s.read();
        assert!(first.iter().chain(&second).all(|(n, v)| !n.is_empty() && v.is_finite()));
        if cfg!(target_os = "linux") {
            assert!(second.iter().any(|(n, _)| n == "rss_mb"), "{second:?}");
        }
    }
}
