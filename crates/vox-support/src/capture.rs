//! A performance capture: a timed run of every frame's time and what was going on in it, folded
//! into `capture.json` for a support bundle. Where `perf.json` ([`crate::perf`]) is the whole
//! session a second at a time, a capture is a few deliberate seconds a frame at a time: the
//! percentiles, the 1% low, a histogram, and the worst frames with the work each one did, so a slow
//! machine (the Steam Deck first) can be measured without photographs of the F3 overlay.
//!
//! Plain data with serde and no clock: the caller passes the times, so it builds for wasm32 too.
//! The output has fixed caps (20 worst frames, 13 buckets, 16 overrides, 120 characters a text), so
//! the JSON is a few KiB however long the run was. Nothing in it names the player: the device is a
//! GPU, a driver, an OS and numbers, and its strings are scrubbed as the record's are.

use crate::scrub::{Homes, scrub};
use serde::{Deserialize, Serialize};

/// The capture's schema number. [`Capture::from_json`] refuses any other.
pub const SCHEMA: u32 = 1;
/// The most frames a run keeps: ten minutes at 60 frames a second. Later frames are counted as
/// dropped, not kept, so a run left going cannot grow without bound.
pub const FRAMES_CAP: usize = 36_000;
/// The longest run a caller may ask for, in seconds (see [`run_seconds`]).
pub const SECONDS_MAX: f64 = 600.0;
/// The run a caller gets when it names no length, in seconds.
pub const SECONDS_DEFAULT: f64 = 30.0;
/// The worst frames kept, slowest first.
pub const WORST: usize = 20;
/// The most far-field overrides the device keeps.
pub const OVERRIDES_CAP: usize = 16;
/// The most characters a text keeps.
pub const TEXT_CAP: usize = 120;
/// The most JSON bytes a capture may be when read back.
pub const JSON_CAP: usize = 64 * 1024;
/// The histogram's upper edges in milliseconds: 240, 120, 90, 60, 50, 40, 30, 20, 15, 10, 4 and
/// 2 frames a second. A last bucket holds every frame over 500 ms.
pub const BUCKETS_MS: [f32; 12] = [4.2, 8.4, 11.2, 16.7, 20.0, 25.0, 33.4, 50.0, 66.7, 100.0, 250.0, 500.0];

/// One frame of a run and the work done in it. The counters are this frame's share (`chunks_in`,
/// `bytes_in`, `light_in`, `far_meshed`, `mesh_ms`), the backlogs are levels at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// seconds since the run started
    pub t: f64,
    /// real time between this frame and the last, ms
    pub ms: f32,
    /// the GPU time of the timed render passes, when the renderer's diagnostics are on
    pub gpu_ms: Option<f32>,
    /// the far rings' system time, ms, and the ring meshes spawned
    pub far_ms: f32,
    pub far_meshed: u32,
    /// ring chunks waiting to be meshed, out of date, and planned with nothing on screen yet
    pub far_backlog: u32,
    pub far_stale: u32,
    pub far_missing: u32,
    /// chunk meshing time, ms, and the chunks still waiting
    pub mesh_ms: f32,
    pub mesh_backlog: u32,
    /// what came in from the world
    pub chunks_in: u32,
    pub bytes_in: u64,
    pub light_in: u32,
    /// resident memory, MiB (Linux; 0 elsewhere)
    pub rss_mb: u32,
}

/// The machine and the settings the run was made with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    /// the GPU's name, the graphics backend and the driver, as the renderer reports them
    pub adapter: String,
    pub backend: String,
    pub driver: String,
    pub os: String,
    pub arch: String,
    pub cpus: u32,
    /// the machine's memory, MiB, where it can be read (Linux)
    pub ram_mb: Option<u32>,
    /// `SteamDeck` and `SteamOS` were set in the environment (Steam sets them on a Deck)
    pub steam_deck: bool,
    pub steam_os: bool,
    /// the window's size in physical pixels, and the UI scale the game chose for it
    pub window: [u32; 2],
    pub ui_scale: f32,
    /// the detail profile (`desktop`, `deck`, ...), the quality level, and whether auto quality runs
    pub profile: String,
    pub level: String,
    pub auto_quality: bool,
    /// the `--far key=value` overrides in force
    pub overrides: Vec<String>,
}

/// The run's numbers. The 1% low is the frame rate of the slowest 1% of frames taken together
/// (1000 over their mean time), as benchmarks usually report it; at least one frame counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub frames: u32,
    /// frames past [`FRAMES_CAP`], counted but not kept
    pub dropped: u32,
    pub seconds: f32,
    pub avg_ms: f32,
    pub fps_avg: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
    pub low_1pct_fps: f32,
    pub low_01pct_fps: f32,
    /// frames over 16.7, 33.3 and 100 ms
    pub over_16_7: u32,
    pub over_33_3: u32,
    pub over_100: u32,
    /// the GPU's mean and 95th percentile, over the frames it timed
    pub gpu_avg_ms: Option<f32>,
    pub gpu_p95_ms: Option<f32>,
    /// the run's totals of the frames' work
    pub mesh_ms: f32,
    pub far_ms: f32,
    pub far_meshed: u32,
    pub chunks_in: u32,
    pub bytes_in: u64,
    pub rss_mb_max: u32,
}

/// One bucket of the histogram: the frames at or under `up_to_ms` and over the bucket before.
/// The last bucket has no upper edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bucket {
    pub up_to_ms: Option<f32>,
    pub frames: u32,
}

/// The capture as `capture.json` holds it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub schema: u32,
    /// how the run was started: `menu` or `env`
    pub started_by: String,
    /// when the run started, in seconds of the session, so it lines up with `perf.json`'s seconds.
    /// (Not `session_t`: the scrubber empties any field named with `session`, a secret word.)
    pub at_s: f64,
    pub device: Device,
    pub stats: Stats,
    pub histogram: Vec<Bucket>,
    /// the slowest frames, slowest first
    pub worst: Vec<Frame>,
}

/// The frames of a run as it goes. [`push`](Recorder::push) each frame, then
/// [`finish`](Recorder::finish).
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    frames: Vec<Frame>,
    dropped: u32,
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder::default()
    }

    /// Adds a frame. A frame whose time is not a finite, non-negative number is not a frame and is
    /// left out; one past [`FRAMES_CAP`] is counted as dropped.
    pub fn push(&mut self, f: Frame) {
        if !f.ms.is_finite() || f.ms < 0.0 {
            return;
        }
        if self.frames.len() >= FRAMES_CAP {
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        self.frames.push(Frame { t: millis(f.t), gpu_ms: f.gpu_ms.filter(|v| v.is_finite() && *v >= 0.0), far_ms: finite(f.far_ms), mesh_ms: finite(f.mesh_ms), ..f });
    }

    /// The frames kept so far.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The capture of the run: its numbers, histogram and worst frames, and the device with its
    /// strings scrubbed and cut.
    pub fn finish(self, started_by: &str, at_s: f64, device: Device, homes: &Homes) -> Capture {
        let stats = stats(&self.frames, self.dropped);
        let histogram = histogram(&self.frames);
        let mut worst = self.frames;
        worst.sort_by(|a, b| b.ms.total_cmp(&a.ms).then(a.t.total_cmp(&b.t)));
        worst.truncate(WORST);
        Capture { schema: SCHEMA, started_by: clean_text(started_by, homes), at_s: millis(at_s), device: clean_device(device, homes), stats, histogram, worst }
    }
}

impl Capture {
    /// The capture as compact JSON. Its caps keep it to a few KiB.
    pub fn to_json(&self) -> String {
        // plain numbers, strings and lists: serialising it cannot fail
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads a capture written by [`to_json`](Capture::to_json): one over [`JSON_CAP`], of another
    /// schema, or over its own caps is refused, so a bundle never carries a file it could not write.
    pub fn from_json(text: &str) -> Result<Capture, String> {
        if text.len() > JSON_CAP {
            return Err(format!("capture.json is over {JSON_CAP} bytes"));
        }
        let c: Capture = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if c.schema != SCHEMA {
            return Err(format!("capture.json schema {} is not {SCHEMA}", c.schema));
        }
        if c.worst.len() > WORST || c.histogram.len() > BUCKETS_MS.len() + 1 || c.device.overrides.len() > OVERRIDES_CAP {
            return Err("capture.json is over its caps".into());
        }
        Ok(c)
    }

    /// The capture's headline as one line of text, for the log and the report screen.
    pub fn headline(&self) -> String {
        let s = &self.stats;
        let gpu = s.gpu_avg_ms.map(|g| format!(", GPU {g:.1} ms")).unwrap_or_default();
        format!(
            "{} frames in {:.0} s: {:.0} fps avg, 1% low {:.0} fps, p95 {:.1} ms, worst {:.0} ms{gpu}",
            s.frames, s.seconds, s.fps_avg, s.low_1pct_fps, s.p95_ms, s.max_ms
        )
    }
}

/// The length of a run asked for by text (an environment variable): a number of seconds between 1
/// and [`SECONDS_MAX`], or [`SECONDS_DEFAULT`] for `1`, `on`, `yes` or `true`. Anything else,
/// empty or `0` included, asks for no run.
pub fn run_seconds(text: &str) -> Option<f64> {
    let t = text.trim();
    if matches!(t.to_ascii_lowercase().as_str(), "1" | "on" | "yes" | "true") {
        return Some(SECONDS_DEFAULT);
    }
    let s: f64 = t.parse().ok()?;
    (s.is_finite() && s >= 1.0).then(|| s.min(SECONDS_MAX))
}

/// The value at percentile `p` (0 to 100) of sorted values, by nearest rank. 0 when there are none.
fn percentile(sorted: &[f32], p: f64) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// The frame rate of the slowest `share` of frames, from times sorted fastest first: 1000 over their
/// mean time. At least one frame counts. 0 when there are no frames or they took no time.
fn low_fps(sorted: &[f32], share: f64) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let n = ((sorted.len() as f64 * share).ceil() as usize).clamp(1, sorted.len());
    let slow = &sorted[sorted.len() - n..];
    let mean = slow.iter().map(|&v| f64::from(v)).sum::<f64>() / n as f64;
    if mean > 0.0 { (1000.0 / mean) as f32 } else { 0.0 }
}

fn stats(frames: &[Frame], dropped: u32) -> Stats {
    let mut ms: Vec<f32> = frames.iter().map(|f| f.ms).collect();
    ms.sort_unstable_by(f32::total_cmp);
    let total_ms: f64 = ms.iter().map(|&v| f64::from(v)).sum();
    let n = ms.len();
    let avg = if n == 0 { 0.0 } else { total_ms / n as f64 };
    let mut gpu: Vec<f32> = frames.iter().filter_map(|f| f.gpu_ms).collect();
    gpu.sort_unstable_by(f32::total_cmp);
    let gpu_avg = (!gpu.is_empty()).then(|| (gpu.iter().map(|&v| f64::from(v)).sum::<f64>() / gpu.len() as f64) as f32);
    let over = |limit: f32| u32::try_from(ms.iter().filter(|&&v| v > limit).count()).unwrap_or(u32::MAX);
    Stats {
        frames: u32::try_from(n).unwrap_or(u32::MAX),
        dropped,
        seconds: (total_ms / 1000.0) as f32,
        avg_ms: avg as f32,
        fps_avg: if avg > 0.0 { (1000.0 / avg) as f32 } else { 0.0 },
        p50_ms: percentile(&ms, 50.0),
        p95_ms: percentile(&ms, 95.0),
        p99_ms: percentile(&ms, 99.0),
        max_ms: ms.last().copied().unwrap_or(0.0),
        low_1pct_fps: low_fps(&ms, 0.01),
        low_01pct_fps: low_fps(&ms, 0.001),
        over_16_7: over(16.7),
        over_33_3: over(33.3),
        over_100: over(100.0),
        gpu_avg_ms: gpu_avg,
        gpu_p95_ms: (!gpu.is_empty()).then(|| percentile(&gpu, 95.0)),
        mesh_ms: frames.iter().map(|f| f.mesh_ms).sum(),
        far_ms: frames.iter().map(|f| f.far_ms).sum(),
        far_meshed: frames.iter().fold(0u32, |a, f| a.saturating_add(f.far_meshed)),
        chunks_in: frames.iter().fold(0u32, |a, f| a.saturating_add(f.chunks_in)),
        bytes_in: frames.iter().fold(0u64, |a, f| a.saturating_add(f.bytes_in)),
        rss_mb_max: frames.iter().map(|f| f.rss_mb).max().unwrap_or(0),
    }
}

fn histogram(frames: &[Frame]) -> Vec<Bucket> {
    let mut counts = [0u32; BUCKETS_MS.len() + 1];
    for f in frames {
        let i = BUCKETS_MS.iter().position(|&edge| f.ms <= edge).unwrap_or(BUCKETS_MS.len());
        counts[i] = counts[i].saturating_add(1);
    }
    counts.iter().enumerate().map(|(i, &frames)| Bucket { up_to_ms: BUCKETS_MS.get(i).copied(), frames }).collect()
}

fn clean_device(d: Device, homes: &Homes) -> Device {
    let cut = |s: &str| clean_text(s, homes);
    Device {
        adapter: cut(&d.adapter),
        backend: cut(&d.backend),
        driver: cut(&d.driver),
        os: cut(&d.os),
        arch: cut(&d.arch),
        profile: cut(&d.profile),
        level: cut(&d.level),
        ui_scale: finite(d.ui_scale),
        overrides: d.overrides.iter().take(OVERRIDES_CAP).map(|o| cut(o)).collect(),
        ..d
    }
}

/// A text as the capture keeps it: scrubbed whole, on one line, cut to [`TEXT_CAP`] characters.
fn clean_text(text: &str, homes: &Homes) -> String {
    scrub(text, homes).chars().map(|c| if c.is_control() { ' ' } else { c }).take(TEXT_CAP).collect()
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// A time in seconds kept to the millisecond. Not only tidier: a full `f64` prints up to seventeen
/// digits after the point, and a run of seventeen digits is what the scrubber takes for a Steam id.
fn millis(v: f64) -> f64 {
    if v.is_finite() { (v * 1000.0).round() / 1000.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(t: f64, ms: f32) -> Frame {
        Frame { t, ms, ..Frame::default() }
    }

    fn run(times: &[f32]) -> Capture {
        let mut r = Recorder::new();
        let mut t = 0.0;
        for &ms in times {
            t += f64::from(ms) / 1000.0;
            r.push(frame(t, ms));
        }
        r.finish("menu", 12.0, Device::default(), &Homes::default())
    }

    #[test]
    fn a_steady_run_has_its_rate_everywhere() {
        let c = run(&[16.0; 600]);
        let s = c.stats;
        assert_eq!(s.frames, 600);
        assert!((s.fps_avg - 62.5).abs() < 0.01, "{}", s.fps_avg);
        assert_eq!((s.p50_ms, s.p95_ms, s.p99_ms, s.max_ms), (16.0, 16.0, 16.0, 16.0));
        assert!((s.low_1pct_fps - 62.5).abs() < 0.01);
        assert!((s.seconds - 9.6).abs() < 0.001);
        assert_eq!(s.over_16_7, 0);
    }

    #[test]
    fn the_one_percent_low_is_the_rate_of_the_slowest_hundredth() {
        // 990 frames of 10 ms and 10 of 100 ms: the slowest 1% is the ten long ones
        let mut times = vec![10.0; 990];
        times.extend([100.0; 10]);
        let s = run(&times).stats;
        assert!((s.low_1pct_fps - 10.0).abs() < 0.01, "{}", s.low_1pct_fps);
        // the 0.1% low is the one slowest frame
        assert!((s.low_01pct_fps - 10.0).abs() < 0.01);
        assert_eq!(s.p99_ms, 10.0, "the 99th percentile frame by nearest rank is the 990th");
        assert_eq!((s.over_16_7, s.over_33_3, s.over_100), (10, 10, 0));
    }

    #[test]
    fn the_worst_frames_are_kept_slowest_first_with_their_work() {
        let mut r = Recorder::new();
        for i in 0..100 {
            r.push(Frame { t: f64::from(i), ms: if i == 40 { 586.0 } else { 16.0 + (i % 7) as f32 }, far_meshed: if i == 40 { 9 } else { 0 }, ..Frame::default() });
        }
        let c = r.finish("env", 0.0, Device::default(), &Homes::default());
        assert_eq!(c.worst.len(), WORST);
        assert_eq!((c.worst[0].ms, c.worst[0].t, c.worst[0].far_meshed), (586.0, 40.0, 9));
        assert!(c.worst.windows(2).all(|w| w[0].ms >= w[1].ms));
    }

    #[test]
    fn the_histogram_counts_every_frame_once() {
        let c = run(&[3.0, 4.2, 8.0, 16.0, 16.7, 17.0, 40.0, 600.0]);
        assert_eq!(c.histogram.len(), BUCKETS_MS.len() + 1);
        assert_eq!(c.histogram.iter().map(|b| b.frames).sum::<u32>(), 8);
        assert_eq!(c.histogram[0], Bucket { up_to_ms: Some(4.2), frames: 2 }, "an edge belongs to its bucket");
        assert_eq!(c.histogram[3].frames, 2, "16.0 and 16.7");
        assert_eq!(c.histogram.last().unwrap(), &Bucket { up_to_ms: None, frames: 1 });
    }

    #[test]
    fn bad_frames_are_left_out_and_the_cap_counts_drops() {
        let mut r = Recorder::new();
        r.push(frame(0.0, f32::NAN));
        r.push(frame(0.0, -1.0));
        r.push(Frame { gpu_ms: Some(f32::INFINITY), mesh_ms: f32::NAN, ..frame(0.0, 5.0) });
        assert_eq!(r.len(), 1);
        for _ in 0..FRAMES_CAP + 5 {
            r.push(frame(0.0, 5.0));
        }
        let c = r.finish("menu", 0.0, Device::default(), &Homes::default());
        assert_eq!((c.stats.frames as usize, c.stats.dropped), (FRAMES_CAP, 6));
        assert_eq!(c.stats.gpu_avg_ms, None, "an infinite GPU time is not a time");
        assert!(Capture::from_json(&c.to_json()).is_ok(), "no NaN reaches the JSON");
    }

    #[test]
    fn an_empty_run_reads_back() {
        let c = run(&[]);
        assert_eq!(c.stats, Stats::default());
        assert_eq!(Capture::from_json(&c.to_json()).unwrap(), c);
    }

    #[test]
    fn the_device_is_scrubbed_and_capped() {
        let homes = Homes { home: vec!["/home/sam".into()], vox: None, temp: None };
        let device = Device {
            adapter: "AMD Custom GPU 0405 (RADV VANGOGH)".into(),
            driver: format!("loaded from /home/sam/.local/lib {}", "x".repeat(300)),
            overrides: (0..40).map(|i| format!("view_m={i}")).collect(),
            ..Device::default()
        };
        let mut r = Recorder::new();
        r.push(frame(0.0, 16.0));
        let c = r.finish("menu", 0.0, device, &homes);
        assert_eq!(c.device.adapter, "AMD Custom GPU 0405 (RADV VANGOGH)");
        assert!(!c.device.driver.contains("sam"), "{}", c.device.driver);
        assert_eq!(c.device.driver.chars().count(), TEXT_CAP);
        assert_eq!(c.device.overrides.len(), OVERRIDES_CAP);
        let json = c.to_json();
        assert!(json.len() < 8 * 1024, "a capture is a few KiB: {}", json.len());
        assert_eq!(Capture::from_json(&json).unwrap(), c);
    }

    #[test]
    fn reading_refuses_another_schema_and_broken_caps() {
        let mut c = run(&[16.0]);
        c.schema = 2;
        assert!(Capture::from_json(&c.to_json()).is_err());
        let mut c = run(&[16.0]);
        c.worst = vec![Frame::default(); WORST + 1];
        assert!(Capture::from_json(&c.to_json()).is_err());
        assert!(Capture::from_json(&" ".repeat(JSON_CAP + 1)).is_err());
    }

    #[test]
    fn a_run_length_is_seconds_or_a_yes() {
        assert_eq!(run_seconds("45"), Some(45.0));
        assert_eq!(run_seconds(" on "), Some(SECONDS_DEFAULT));
        assert_eq!(run_seconds("1"), Some(SECONDS_DEFAULT));
        assert_eq!(run_seconds("100000"), Some(SECONDS_MAX));
        for no in ["", "0", "0.5", "-3", "nan", "inf", "soon"] {
            assert_eq!(run_seconds(no), None, "{no}");
        }
    }

    #[test]
    fn the_headline_names_the_numbers() {
        let mut times = vec![16.0; 99];
        times.push(586.0);
        let line = run(&times).headline();
        assert!(line.starts_with("100 frames in 2 s:"), "{line}");
        assert!(line.contains("worst 586 ms"), "{line}");
    }

    /// The bundle scrubs `capture.json` as text before it reads it back, so no key or number of a
    /// capture may look like a secret, a path or an address to the scrubber.
    #[test]
    fn scrubbing_a_capture_changes_nothing() {
        let mut r = Recorder::new();
        for i in 0..200 {
            r.push(Frame { t: f64::from(i) / 60.0, ms: 16.6 + (i % 13) as f32, gpu_ms: Some(7.25), far_ms: 0.5, far_meshed: 2, bytes_in: 123_456, rss_mb: 2048, ..Frame::default() });
        }
        let device = Device { adapter: "AMD Custom GPU 0405".into(), backend: "Vulkan".into(), driver: "Mesa 24.1.0".into(), os: "linux".into(), cpus: 8, ram_mb: Some(14_800), steam_deck: true, window: [1280, 800], ui_scale: 1.25, overrides: vec!["view_m=96".into()], ..Device::default() };
        let json = r.finish("env", 1234.5, device, &Homes::default()).to_json();
        let scrubbed = scrub(&json, &Homes::default());
        let at = json.bytes().zip(scrubbed.bytes()).position(|(a, b)| a != b).unwrap_or(json.len().min(scrubbed.len()));
        assert_eq!(scrubbed, json, "first difference near: {}", &json[at.saturating_sub(60)..(at + 40).min(json.len())]);
    }
}
