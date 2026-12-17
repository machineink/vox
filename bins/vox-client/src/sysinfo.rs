//! What a report says about the machine and its memory (native only), as the journal's `system`,
//! `memory`, `textures` and `allocator` records (`vox_support::journal`).
//!
//! `system` is written once when a capture window opens: the operating system and kernel, the CPU,
//! the memory, the GPU with its driver and limits, the display, the power state, the versions and
//! the environment that changes how the game runs (graphics and Steam variables, with the secrets
//! left out by name). `memory` is written at the start, the middle and the end: the process's
//! resident size and peak, the game's counted heap (`heap`), the assets' counts and bytes by format
//! and what the GPU allocator holds where the backend can say. `textures` and `allocator` are
//! written at the end: the largest images and meshes, and the GPU allocator's largest allocations.
//!
//! Nothing here names the player or the machine: no user, host, address or home folder is read, and
//! the bundle's scrubber runs over the whole journal again (`vox_support::journal::clean`). The
//! readers of text are plain functions, tested below.

use bevy::{
    asset::{AssetServer, UntypedAssetId},
    mesh::Indices,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        renderer::{RenderAdapterInfo, RenderDevice},
    },
    window::{Monitor, PrimaryWindow},
};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::capture::PerfCapture;

/// Environment variables whose names start with one of these are listed (set or not, and their value
/// unless the name looks like a secret): they change how the game and the graphics stack run.
const ENV_PREFIXES: [&str; 14] = ["VOX_", "STEAM", "SteamDeck", "SteamOS", "GAMESCOPE", "MESA", "RADV", "AMD_", "VK_", "DXVK", "VKD3D", "PROTON", "WGPU", "RUST_LOG"];
/// Other single variables that say how the session runs.
const ENV_NAMES: [&str; 8] = ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "LANG", "LC_ALL", "LANGUAGE", "WAYLAND_DISPLAY", "DISPLAY", "ENABLE_GAMESCOPE_WSI"];
/// A value longer than this is cut.
const ENV_VALUE_CAP: usize = 160;
/// The images and meshes the `textures` record lists, and the allocator's allocation groups.
const TOP_IMAGES: usize = 40;
const TOP_MESHES: usize = 20;
const TOP_ALLOCATIONS: usize = 30;

/// Reads a file's text; none when it cannot be (not Linux, no such file).
fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// `KEY=value` lines (the form of `/etc/os-release`) as pairs, quotes taken off the values.
pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            (!k.is_empty() && !k.starts_with('#')).then(|| (k.to_string(), v.trim().trim_matches(['"', '\'']).to_string()))
        })
        .collect()
}

/// The first line of `/proc/cpuinfo` that starts with `key` (`model name`), its value.
pub fn cpuinfo_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

/// How many logical processors `/proc/cpuinfo` lists.
pub fn cpuinfo_logical(text: &str) -> usize {
    text.lines().filter(|l| l.starts_with("processor")).count()
}

fn kb_mb(text: &str, key: &str) -> Option<f64> {
    crate::gauges::status_kb(text, key).map(|k| (k / 1024.0).round())
}

/// The operating system, the kernel and the session.
fn os() -> Value {
    let release = read("/etc/os-release").map(|t| parse_env_file(&t)).unwrap_or_default();
    let pick = |key: &str| release.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    json!({
        "family": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "name": pick("PRETTY_NAME"),
        "id": pick("ID"),
        "version": pick("VERSION_ID"),
        "variant": pick("VARIANT_ID"),
        "build": pick("BUILD_ID"),
        "kernel": read("/proc/sys/kernel/osrelease").map(|s| s.trim().to_string()),
        "session": std::env::var("XDG_SESSION_TYPE").ok(),
        "desktop": std::env::var("XDG_CURRENT_DESKTOP").ok(),
        "wayland": std::env::var_os("WAYLAND_DISPLAY").is_some(),
        "gamescope": std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() || std::env::var_os("ENABLE_GAMESCOPE_WSI").is_some(),
    })
}

/// The CPU: its model, how many processors, their governor and clock range.
fn cpu() -> Value {
    let info = read("/proc/cpuinfo").unwrap_or_default();
    let mhz = |file: &str| read(&format!("/sys/devices/system/cpu/cpu0/cpufreq/{file}")).and_then(|t| t.trim().parse::<f64>().ok()).map(|k| (k / 1000.0).round());
    json!({
        "model": cpuinfo_value(&info, "model name").or_else(|| cpuinfo_value(&info, "Hardware")),
        "logical": std::thread::available_parallelism().map(|n| n.get()).ok(),
        "listed": cpuinfo_logical(&info),
        "cores": cpuinfo_value(&info, "cpu cores").and_then(|v| v.parse::<u32>().ok()),
        "governor": read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").map(|s| s.trim().to_string()),
        "max_mhz": mhz("cpuinfo_max_freq"),
        "min_mhz": mhz("cpuinfo_min_freq"),
    })
}

/// The memory: RAM, swap and what the kernel lists as the swap devices' kind.
fn memory_info() -> Value {
    let m = read("/proc/meminfo").unwrap_or_default();
    json!({
        "ram_mb": kb_mb(&m, "MemTotal:"),
        "swap_mb": kb_mb(&m, "SwapTotal:"),
        "zram": std::path::Path::new("/sys/block/zram0").exists(),
        "overcommit": read("/proc/sys/vm/overcommit_memory").map(|s| s.trim().to_string()),
        "swappiness": read("/proc/sys/vm/swappiness").map(|s| s.trim().to_string()),
    })
}

/// The values of the limits that most often decide whether a feature fits, and the feature names.
fn gpu(adapter: Option<&RenderAdapterInfo>, device: Option<&RenderDevice>) -> Value {
    let mut v = json!({});
    if let Some(a) = adapter {
        v = json!({
            "name": a.name,
            "vendor": format!("{:#06x}", a.vendor),
            "device": format!("{:#06x}", a.device),
            "type": format!("{:?}", a.device_type),
            "backend": format!("{:?}", a.backend),
            "driver": a.driver,
            "driver_info": a.driver_info,
        });
    }
    if let Some(d) = device {
        let l = d.limits();
        v["limits"] = json!({
            "max_texture_2d": l.max_texture_dimension_2d,
            "max_texture_array_layers": l.max_texture_array_layers,
            "max_bind_groups": l.max_bind_groups,
            "max_buffer_size": l.max_buffer_size,
            "max_uniform_buffer_binding": l.max_uniform_buffer_binding_size,
            "max_storage_buffer_binding": l.max_storage_buffer_binding_size,
            "max_storage_buffers_per_stage": l.max_storage_buffers_per_shader_stage,
            "max_sampled_textures_per_stage": l.max_sampled_textures_per_shader_stage,
            "max_samplers_per_stage": l.max_samplers_per_shader_stage,
            "max_compute_invocations": l.max_compute_invocations_per_workgroup,
            "max_compute_workgroup_storage": l.max_compute_workgroup_storage_size,
        });
        v["features"] = json!(format!("{:?}", d.features()).chars().take(2400).collect::<String>());
    }
    // the card's own memory sizes, where the amdgpu driver tells them (the Deck's, desktops with a Radeon)
    if let Some(card) = (0..4).map(|i| format!("/sys/class/drm/card{i}/device")).find(|d| read(&format!("{d}/mem_info_vram_total")).is_some()) {
        let mb = |file: &str| read(&format!("{card}/{file}")).and_then(|t| t.trim().parse::<f64>().ok()).map(|b| (b / 1_048_576.0).round());
        v["vram_total_mb"] = json!(mb("mem_info_vram_total"));
        v["gtt_total_mb"] = json!(mb("mem_info_gtt_total"));
        v["visible_vram_mb"] = json!(mb("mem_info_vis_vram_total"));
    }
    v
}

/// The AC adapter and batteries, and the platform's power profile.
fn power() -> Value {
    let mut supplies = Vec::new();
    if let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") {
        for e in dir.flatten() {
            let p = e.path();
            let get = |f: &str| read(&p.join(f).to_string_lossy()).map(|s| s.trim().to_string());
            let kind = get("type").unwrap_or_default();
            // the supply's name and serial are left out: the kind and its numbers say it
            match kind.as_str() {
                "Battery" => supplies.push(json!({"kind": kind, "status": get("status"), "capacity_pct": get("capacity").and_then(|v| v.parse::<u32>().ok()), "technology": get("technology")})),
                "Mains" | "USB" => supplies.push(json!({"kind": kind, "online": get("online").map(|v| v == "1")})),
                _ => {}
            }
        }
    }
    json!({"supplies": supplies, "profile": read("/sys/firmware/acpi/platform_profile").map(|s| s.trim().to_string())})
}

/// Where the game runs: the primary window, the monitors and the UI scale.
fn display(window: Option<&Window>, monitors: &[&Monitor], ui_scale: f32) -> Value {
    json!({
        "window": window.map(|w| json!({"width": w.physical_width(), "height": w.physical_height(), "scale_factor": w.scale_factor()})),
        "ui_scale": ui_scale,
        "monitors": monitors.iter().take(4).map(|m| json!({"width": m.physical_width, "height": m.physical_height, "refresh_hz": m.refresh_rate_millihertz.map(|mhz| f64::from(mhz) / 1000.0), "scale_factor": m.scale_factor})).collect::<Vec<_>>(),
    })
}

/// The environment that changes how the game and its graphics run. A variable whose name looks
/// like a secret is listed as present only.
fn env() -> Value {
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| ENV_PREFIXES.iter().any(|p| k.starts_with(p)) || ENV_NAMES.contains(&k.as_str()))
        .map(|(k, v)| {
            let shown = if vox_support::scrub::secret_name(&k) || k == "DISPLAY" || k == "WAYLAND_DISPLAY" { "<set>".to_string() } else { v.chars().take(ENV_VALUE_CAP).collect() };
            (k, shown)
        })
        .collect();
    vars.sort();
    vars.truncate(80);
    json!(vars.into_iter().collect::<HashMap<_, _>>())
}

/// The `system` record's body.
pub fn system(adapter: Option<&RenderAdapterInfo>, device: Option<&RenderDevice>, window: Option<&Window>, monitors: &[&Monitor], ui_scale: f32) -> Value {
    json!({
        "os": os(),
        "cpu": cpu(),
        "memory": memory_info(),
        "gpu": gpu(adapter, device),
        "display": display(window, monitors, ui_scale),
        "power": power(),
        "versions": {
            "game": env!("CARGO_PKG_VERSION"),
            "bevy": "0.20.1",
            "protocol": vox_core::wire::PROTOCOL,
            "debug_build": cfg!(debug_assertions),
        },
        "locale": std::env::var("LANG").ok(),
        "env": env(),
    })
}

/// The bytes a texture takes on the GPU: every mip level, every layer, in the format's blocks.
pub fn image_bytes(image: &Image) -> u64 {
    let d = &image.texture_descriptor;
    texture_bytes(d.size.width, d.size.height, d.size.depth_or_array_layers, d.mip_level_count, d.sample_count, d.format)
}

/// The size of a texture of `format` with `mips` mip levels and `samples` samples per pixel.
pub fn texture_bytes(width: u32, height: u32, layers: u32, mips: u32, samples: u32, format: TextureFormat) -> u64 {
    let (bw, bh) = format.block_dimensions();
    let block = u64::from(format.block_copy_size(None).unwrap_or(4));
    let (mut w, mut h, mut total) = (u64::from(width.max(1)), u64::from(height.max(1)), 0u64);
    for _ in 0..mips.max(1) {
        total += w.div_ceil(u64::from(bw)) * h.div_ceil(u64::from(bh)) * block;
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    total * u64::from(layers.max(1)) * u64::from(samples.max(1))
}

/// A byte count in MiB, to one decimal.
fn mib(bytes: u64) -> f64 {
    (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0
}

/// A mesh's vertices and CPU bytes (attributes and indices), or none when it lives only on the GPU
/// (extracted to the render world, as chunk meshes are): reading its data would panic.
pub fn mesh_cpu(m: &Mesh) -> Option<(usize, u64)> {
    let attrs = m.try_attributes().ok()?;
    let (mut verts, mut bytes) = (usize::MAX, 0u64);
    for (_, values) in attrs {
        verts = verts.min(values.len());
        bytes += values.get_bytes().len() as u64;
    }
    let indices = match m.try_indices_option() {
        Ok(Some(Indices::U16(v))) => v.len() as u64 * 2,
        Ok(Some(Indices::U32(v))) => v.len() as u64 * 4,
        _ => 0,
    };
    Some((if verts == usize::MAX { 0 } else { verts }, bytes + indices))
}

/// What the assets hold: images and meshes by count and bytes, images by format.
fn assets(images: Option<&Assets<Image>>, meshes: Option<&Assets<Mesh>>) -> Value {
    let mut out = json!({});
    if let Some(images) = images {
        let mut by_format: HashMap<String, (u32, u64)> = HashMap::new();
        let mut total = 0u64;
        for (_, image) in images.iter() {
            let bytes = image_bytes(image);
            total += bytes;
            let e = by_format.entry(format!("{:?}", image.texture_descriptor.format)).or_default();
            e.0 += 1;
            e.1 += bytes;
        }
        let mut rows: Vec<(String, (u32, u64))> = by_format.into_iter().collect();
        rows.sort_by(|a, b| b.1.1.cmp(&a.1.1).then_with(|| a.0.cmp(&b.0)));
        out["images"] = json!({"count": images.len(), "mb": mib(total), "by_format": rows.iter().take(12).map(|(f, (n, b))| json!([f, n, mib(*b)])).collect::<Vec<_>>()});
    }
    if let Some(meshes) = meshes {
        let (mut verts, mut bytes, mut gpu_only) = (0usize, 0u64, 0usize);
        for (_, m) in meshes.iter() {
            match mesh_cpu(m) {
                Some((v, b)) => {
                    verts += v;
                    bytes += b;
                }
                None => gpu_only += 1,
            }
        }
        out["meshes"] = json!({"count": meshes.len(), "gpu_only": gpu_only, "vertices": verts, "cpu_mb": mib(bytes)});
    }
    out
}

/// The GPU allocator's totals and its largest allocations by name, where the backend reports
/// (Vulkan and Direct3D 12 do; the others leave this out).
fn allocator(device: Option<&RenderDevice>) -> Option<(Value, Value)> {
    let report = device?.wgpu_device().generate_allocator_report()?;
    let mut groups: HashMap<String, (u32, u64)> = HashMap::new();
    for a in &report.allocations {
        // a name's trailing numbers are an index, not a different thing
        let name: String = a.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '#' || c == ' ').chars().take(80).collect();
        let e = groups.entry(name).or_default();
        e.0 += 1;
        e.1 += a.size;
    }
    let mut rows: Vec<(String, (u32, u64))> = groups.into_iter().collect();
    rows.sort_by(|a, b| b.1.1.cmp(&a.1.1).then_with(|| a.0.cmp(&b.0)));
    let totals = json!({"allocated_mb": mib(report.total_allocated_bytes), "reserved_mb": mib(report.total_reserved_bytes), "blocks": report.blocks.len(), "allocations": report.allocations.len()});
    let detail = json!({
        "totals": totals,
        "blocks_mb": report.blocks.iter().take(64).map(|b| mib(b.size)).collect::<Vec<_>>(),
        "top": rows.iter().take(TOP_ALLOCATIONS).map(|(n, (c, b))| json!([n, c, mib(*b)])).collect::<Vec<_>>(),
    });
    Some((totals, detail))
}

/// The `memory` record's body at `at` (`start`, `mid`, `end`), `t` seconds into the window.
pub fn memory(at: &str, t: f64, images: Option<&Assets<Image>>, meshes: Option<&Assets<Mesh>>, device: Option<&RenderDevice>) -> Value {
    let status = read("/proc/self/status").unwrap_or_default();
    let heap = crate::heap::now();
    let gauges = crate::gauges::latest();
    let g = |name: &str| gauges.iter().find(|(n, _)| n == name).map(|(_, v)| v.round());
    let mut v = json!({
        "at": at,
        "t": (t * 10.0).round() / 10.0,
        "process": {"rss_mb": kb_mb(&status, "VmRSS:"), "peak_mb": kb_mb(&status, "VmHWM:"), "anon_mb": kb_mb(&status, "RssAnon:"), "file_mb": kb_mb(&status, "RssFile:"), "shmem_mb": kb_mb(&status, "RssShmem:"), "swap_mb": kb_mb(&status, "VmSwap:"), "virtual_mb": kb_mb(&status, "VmSize:")},
        "heap": {"live_mb": mib(heap.live), "allocs": heap.allocs, "frees": heap.frees},
        "assets": assets(images, meshes),
        "vram": {"used_mb": g("vram_used_mb"), "total_mb": g("vram_total_mb"), "gtt_used_mb": g("gtt_used_mb")},
    });
    if let Some((totals, _)) = allocator(device) {
        v["gpu_allocator"] = totals;
    }
    v
}

/// The `textures` record's body: the largest images (by path where the asset server knows it) and
/// meshes.
pub fn textures(images: Option<&Assets<Image>>, meshes: Option<&Assets<Mesh>>, server: Option<&AssetServer>) -> Value {
    let name = |id: UntypedAssetId, n: usize, kind: &str| match server.and_then(|s| s.get_path(id)) {
        Some(p) => p.to_string().chars().take(100).collect::<String>(),
        None => format!("{kind}#{n}"),
    };
    let mut imgs: Vec<(u64, Value)> = Vec::new();
    if let Some(images) = images {
        for (n, (id, image)) in images.iter().enumerate() {
            let d = &image.texture_descriptor;
            let bytes = image_bytes(image);
            imgs.push((bytes, json!([name(id.untyped(), n, "image"), d.size.width, d.size.height, d.size.depth_or_array_layers, format!("{:?}", d.format), d.mip_level_count, mib(bytes)])));
        }
    }
    imgs.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut ms: Vec<(u64, Value)> = Vec::new();
    if let Some(meshes) = meshes {
        for (n, (id, m)) in meshes.iter().enumerate() {
            let Some((verts, bytes)) = mesh_cpu(m) else { continue };
            ms.push((bytes, json!([name(id.untyped(), n, "mesh"), verts, mib(bytes)])));
        }
    }
    ms.sort_by_key(|x| std::cmp::Reverse(x.0));
    json!({
        "images": imgs.into_iter().take(TOP_IMAGES).map(|(_, v)| v).collect::<Vec<_>>(),
        "images_cols": ["name", "w", "h", "layers", "format", "mips", "mb"],
        "meshes": ms.into_iter().take(TOP_MESHES).map(|(_, v)| v).collect::<Vec<_>>(),
        "meshes_cols": ["name", "vertices", "cpu_mb"],
    })
}

/// The `allocator` record's body, where the backend reports one.
pub fn allocator_record(device: Option<&RenderDevice>) -> Option<Value> {
    allocator(device).map(|(_, detail)| detail)
}

/// What the probe has written for the run it is watching.
#[derive(Default)]
pub struct Probe {
    /// the run's start time, to tell one run from the next
    run: Option<f64>,
    stage: u8,
}

/// Each frame of a run: the `system` and first `memory` records as it opens, `memory` again
/// halfway, and as it nears its end `memory`, `textures` and `allocator`. Runs before the capture
/// system closes the window, so the last records make it in.
#[allow(clippy::too_many_arguments)]
pub fn probe(
    capture: Res<PerfCapture>,
    time: Res<Time<Real>>,
    mut state: Local<Probe>,
    adapter: Option<Res<RenderAdapterInfo>>,
    device: Option<Res<RenderDevice>>,
    images: Option<Res<Assets<Image>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    server: Option<Res<AssetServer>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    monitors: Query<&Monitor>,
    scale: Res<UiScale>,
) {
    let Some((id, elapsed, total)) = capture.progress(time.elapsed_secs_f64()) else {
        state.run = None;
        return;
    };
    if state.run != Some(id) {
        state.run = Some(id);
        state.stage = 0;
    }
    let (images, meshes, device) = (images.as_deref(), meshes.as_deref(), device.as_deref());
    if state.stage == 0 {
        state.stage = 1;
        let monitors: Vec<&Monitor> = monitors.iter().collect();
        crate::journal::record("system", system(adapter.as_deref(), device, windows.single().ok(), &monitors, scale.0));
        crate::journal::record("memory", memory("start", elapsed, images, meshes, device));
    }
    if state.stage == 1 && total >= 4.0 && elapsed >= total / 2.0 {
        state.stage = 2;
        crate::journal::record("memory", memory("mid", elapsed, images, meshes, device));
    }
    // a second before the end, so a slow frame near it cannot step past the run's close
    if state.stage < 3 && total >= 3.0 && elapsed >= total - 1.0 {
        state.stage = 3;
        crate::journal::record("memory", memory("end", elapsed, images, meshes, device));
        crate::journal::record("textures", textures(images, meshes, server.as_deref()));
        if let Some(a) = allocator_record(device) {
            crate::journal::record("allocator", a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_lines_are_read_without_quotes() {
        let t = "# a comment\nPRETTY_NAME=\"SteamOS Holo\"\nID=steamos\nVERSION_ID=3.7\nBUILD_ID=20250101.1\n\nbad line\n";
        let v = parse_env_file(t);
        let get = |k: &str| v.iter().find(|(n, _)| n == k).map(|(_, x)| x.as_str());
        assert_eq!((get("PRETTY_NAME"), get("ID"), get("VERSION_ID")), (Some("SteamOS Holo"), Some("steamos"), Some("3.7")));
        assert_eq!(get("bad line"), None);
    }

    #[test]
    fn the_cpu_model_and_count_come_from_cpuinfo() {
        let t = "processor\t: 0\nmodel name\t: AMD Custom APU 0405\ncpu cores\t: 4\n\nprocessor\t: 1\nmodel name\t: AMD Custom APU 0405\n";
        assert_eq!(cpuinfo_value(t, "model name").as_deref(), Some("AMD Custom APU 0405"));
        assert_eq!(cpuinfo_value(t, "cpu cores").as_deref(), Some("4"));
        assert_eq!(cpuinfo_value(t, "flags"), None);
        assert_eq!(cpuinfo_logical(t), 2);
    }

    #[test]
    fn texture_sizes_count_mips_layers_and_blocks() {
        // 256 x 256 RGBA8: 4 bytes a pixel, a chain of mips adds a third
        let base = texture_bytes(256, 256, 1, 1, 1, TextureFormat::Rgba8Unorm);
        assert_eq!(base, 256 * 256 * 4);
        let chain = texture_bytes(256, 256, 1, 9, 1, TextureFormat::Rgba8Unorm);
        assert!(chain > base && chain < base * 4 / 3 + 64, "{chain}");
        assert_eq!(texture_bytes(256, 256, 4, 1, 1, TextureFormat::Rgba8Unorm), base * 4, "layers multiply");
        // BC7 is 16 bytes a 4 x 4 block: one byte a pixel
        assert_eq!(texture_bytes(256, 256, 1, 1, 1, TextureFormat::Bc7RgbaUnorm), 256 * 256);
        assert_eq!(texture_bytes(0, 0, 0, 0, 0, TextureFormat::Rgba8Unorm), 4, "a degenerate size is one texel");
    }

    #[test]
    fn the_environment_lists_graphics_and_steam_but_not_secrets() {
        // SAFETY: the tests of this module are the only ones that touch these names
        unsafe {
            std::env::set_var("VOX_SYSINFO_TEST_TOKEN", "hunter2");
            std::env::set_var("VOX_SYSINFO_TEST", "on");
        }
        let v = env();
        assert_eq!(v["VOX_SYSINFO_TEST"], "on");
        assert_eq!(v["VOX_SYSINFO_TEST_TOKEN"], "<set>");
        assert!(!v.to_string().contains("hunter2"));
    }

    #[test]
    fn the_os_and_cpu_records_are_objects() {
        assert!(os().is_object() && cpu().is_object() && memory_info().is_object() && power().is_object());
        assert_eq!(os()["arch"], std::env::consts::ARCH);
    }
}
