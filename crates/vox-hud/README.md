# vox_hud

A performance stats overlay for [Bevy](https://bevy.org) 0.20, pinned to the top-right corner.

Screenshots: `docs/` in machineink/vox-hud.

```rust
use bevy::prelude::*;
use vox_hud::PerfHudPlugin;

App::new()
    .add_plugins((DefaultPlugins, PerfHudPlugin::default()))
    .run();
```

Add it after `DefaultPlugins`. F3 cycles full → compact → hidden (or set `PerfHudConfig::mode`).
Compact mode is a narrow panel with FPS, frame time, a short graph, lows, GPU time, RAM and network. Try it: `cargo run --release --example demo` (hold Space to add load).

## What it shows

| Row | Source |
|---|---|
| CPU name, CPU %, system RAM | `SystemInformationDiagnosticsPlugin` (`sysinfo` feature; no data on wasm and iOS) |
| GPU name, backend | `RenderAdapterInfo` (`render` feature) |
| Session time | `Time<Real>` |
| FPS, frame time | `FrameTimeDiagnosticsPlugin` |
| Frame-time graph | one bar per frame; green at or under `target_fps`, yellow down to `min_fps`, red below |
| 1% low, 0.1% low, longest | average of the slowest 1% / 0.1% of the last `history_frames` frames (first `warmup` left out) |
| GPU ms | sum of top-level render passes from `RenderDiagnosticsPlugin` (timestamp queries: Vulkan, DX12) |
| GPU % | only if you set `PerfHudExtras::gpu_usage` |
| RAM | this process, from sysinfo |
| RAM breakdown | `PerfHudExtras::ram_breakdown` plus the CPU copies of images and meshes Bevy still holds; the rest is "other" |
| VRAM | `PerfHudExtras::vram` if set, otherwise wgpu's allocator report (allocated / reserved; Vulkan, DX12) |
| VRAM breakdown | `PerfHudExtras::vram_breakdown` if set, otherwise the biggest wgpu allocations by label; the rest is "other" |
| Resolution, present mode, entities | primary `Window`, `EntityCountDiagnosticsPlugin` |
| NET in/out, packets/s, ping, loss | `NetworkStats`, fed by your netcode (hidden until it records something) |
| Anything else | `PerfHudExtras::settings` |

Rows with no data are hidden, never faked. Bevy has no portable way to read GPU busy %,
the OS VRAM budget or vendor settings (upscaler, frame generation, ray tracing), so the game
passes those in:

```rust
fn fill_hud(mut hud: ResMut<vox_hud::PerfHudExtras>) {
    hud.set_setting("RT", "ON");
    hud.set_setting("UPSCALER", "FSR 4 (4.1.2)");
    hud.set_vram_category("streamed textures", 1_700 << 20, Color::srgb(0.4, 0.6, 1.0));
    hud.set_ram_category("audio", 96 << 20, Color::srgb(1.0, 0.6, 0.25));
    hud.gpu_usage = Some(97.0); // e.g. from NVML / ADLX
}
```

Order such systems before `PerfHudSystems::Refresh` if you want them on the same refresh.

## Network

Bevy has no networking of its own, so your transport reports traffic and the HUD turns it into
per-second rates:

```rust
fn on_packet(mut net: ResMut<vox_hud::NetworkStats>) {
    net.record_received(1200);                                // per packet in
    net.record_sent(80);                                      // per packet out
    net.set_rtt(std::time::Duration::from_millis(34));        // when measured
    net.set_jitter(std::time::Duration::from_millis(3));
    net.set_packet_loss(0.4);                                 // percent
}
```

Full mode shows traffic, packets per second, ping (+- jitter) and loss; compact shows traffic and ping.

## Configuration

`PerfHudPlugin { config: PerfHudConfig { .. } }`, or change the `PerfHudConfig` resource at
runtime: `enabled`, `mode`, `toggle_key`, `refresh_interval` (text, default 200 ms; the graph updates
every frame), `font_size`, `target_fps`, `min_fps`, `graph_frames`, `history_frames`,
`warmup`, `margin`, `background`, `z_index`, `auto_gpu_memory`, `auto_ram_breakdown`, `gpu_timings`.

Process RAM is not broken down automatically beyond image and mesh data: Rust has no per-system
allocation tags. Count what you care about (audio buffers, world data, caches) and report it.

`gpu_timings` (on by default) adds Bevy's `RenderDiagnosticsPlugin`, which costs a little GPU
time. Turn it off for release builds you measure.

## Features

`sysinfo`, `render`, `picking` (all default). With none, the HUD still shows FPS, the graph,
lows, entities and your own rows.

## Linux build dependencies

Like any Bevy app: `libudev-dev libwayland-dev libxkbcommon-dev libasound2-dev` (Debian/Ubuntu).
