//! Panel layout and refresh. The panel is described as a list of [`Line`]s each refresh;
//! entities are rebuilt only when the list's shape changes, otherwise text is updated in place.

use crate::stats::FrameStats;
use crate::{MemoryCategory, PerfHudConfig, PerfHudExtras, PerfHudMode, VramUsage};
use bevy::diagnostic::{
    DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub(crate) mod palette {
    use bevy::prelude::Color;
    pub const LABEL: Color = Color::srgb(0.66, 0.70, 0.76);
    pub const VALUE: Color = Color::srgb(0.45, 0.85, 1.0);
    pub const HEADER: Color = Color::srgb(1.0, 0.74, 0.38);
    pub const FPS: Color = Color::WHITE;
    pub const FPS_UNIT: Color = Color::srgb(1.0, 0.42, 0.78);
    pub const GOOD: Color = Color::srgb(0.48, 0.95, 0.55);
    pub const WARN: Color = Color::srgb(1.0, 0.85, 0.35);
    pub const BAD: Color = Color::srgb(1.0, 0.42, 0.42);
    pub const DIVIDER: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);
    pub const OTHER: Color = Color::srgb(0.45, 0.48, 0.54);
    pub const GRAPH_BG: Color = Color::srgba(1.0, 1.0, 1.0, 0.04);
    /// Colors handed out to memory rows that come from the allocator report.
    pub const CATEGORIES: [Color; 8] = [
        Color::srgb(1.0, 0.60, 0.25),
        Color::srgb(0.40, 0.62, 1.0),
        Color::srgb(0.45, 0.92, 0.55),
        Color::srgb(0.74, 0.52, 1.0),
        Color::srgb(1.0, 0.45, 0.70),
        Color::srgb(1.0, 0.88, 0.35),
        Color::srgb(0.35, 0.90, 0.88),
        Color::srgb(1.0, 0.42, 0.42),
    ];
}

/// Approximate advance of one monospace glyph, as a fraction of the font size.
const CHAR_WIDTH: f32 = 0.6;
/// Panel width in characters, per mode.
fn panel_width(config: &PerfHudConfig) -> Val {
    let chars = match config.mode {
        PerfHudMode::Full => 42.0,
        PerfHudMode::Compact => 26.0,
    };
    px(config.font_size * CHAR_WIDTH * chars + 16.0)
}

#[derive(Clone, PartialEq)]
pub(crate) struct Cell {
    pub text: String,
    pub color: Color,
}

fn cell(text: impl Into<String>, color: Color) -> Cell {
    Cell {
        text: text.into(),
        color,
    }
}

#[derive(Clone, PartialEq)]
pub(crate) enum Line {
    /// A left label and right-aligned value cells.
    Row { left: Cell, right: Vec<Cell> },
    /// The big FPS figure.
    Big {
        value: Cell,
        unit: Cell,
        right: Cell,
    },
    /// The frame-time bar graph.
    Graph,
    /// A stacked bar of (fraction, color).
    Stacked(Vec<(f32, Color)>),
    /// A thin rule.
    Divider,
}

impl Line {
    fn shape(&self) -> (u8, usize) {
        match self {
            Line::Row { right, .. } => (0, right.len()),
            Line::Big { .. } => (1, 0),
            Line::Graph => (2, 0),
            Line::Stacked(parts) => (3, parts.len()),
            Line::Divider => (4, 0),
        }
    }
}

enum Slot {
    Texts(Vec<Entity>),
    Stacked(Vec<Entity>),
    Static,
}

#[derive(Resource)]
pub(crate) struct Panel {
    root: Entity,
    shape: Vec<(u8, usize)>,
    slots: Vec<Slot>,
    bars: Vec<Entity>,
    font_size: f32,
    mode: PerfHudMode,
}

/// Latest wgpu allocator report, summarised. Filled by `poll_gpu_allocator`.
#[derive(Resource, Default)]
pub(crate) struct GpuAllocatorSnapshot {
    pub allocated: u64,
    pub reserved: u64,
    pub by_name: Vec<(String, u64)>,
    pub available: bool,
}

/// Bytes of image and mesh data still held on the CPU. Filled by `poll_cpu_assets`.
#[derive(Resource, Default)]
pub(crate) struct CpuAssetSnapshot {
    pub images: u64,
    pub meshes: u64,
}

pub(crate) fn poll_cpu_assets(
    config: Res<PerfHudConfig>,
    images: Option<Res<Assets<Image>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    mut snapshot: ResMut<CpuAssetSnapshot>,
) {
    if !config.enabled || !config.auto_ram_breakdown || config.mode == PerfHudMode::Compact {
        return;
    }
    snapshot.images = images.map_or(0, |a| {
        a.iter()
            .map(|(_, i)| i.data.as_ref().map_or(0, |d| d.len() as u64))
            .sum()
    });
    // Meshes uploaded with RenderAssetUsages::RENDER_WORLD only have no CPU data left.
    snapshot.meshes = meshes.map_or(0, |a| {
        a.iter()
            .map(|(_, m)| {
                let attrs: u64 = m
                    .try_attributes()
                    .map_or(0, |it| it.map(|(_, v)| v.get_bytes().len() as u64).sum());
                let idx = m.try_indices().map_or(0, |i| match i {
                    bevy::mesh::Indices::U16(v) => v.len() as u64 * 2,
                    bevy::mesh::Indices::U32(v) => v.len() as u64 * 4,
                });
                attrs + idx
            })
            .sum()
    });
}

pub(crate) fn spawn_panel(mut commands: Commands, config: Res<PerfHudConfig>) {
    let root = commands
        .spawn((
            Name::new("PerfHud"),
            Node {
                position_type: PositionType::Absolute,
                top: px(config.margin),
                right: px(config.margin),
                width: panel_width(&config),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(8.0)),
                row_gap: px(1.0),
                display: if config.enabled {
                    Display::Flex
                } else {
                    Display::None
                },
                ..default()
            },
            BackgroundColor(config.background),
            GlobalZIndex(config.z_index),
            #[cfg(feature = "picking")]
            bevy::picking::Pickable::IGNORE,
        ))
        .id();
    commands.insert_resource(Panel {
        root,
        shape: Vec::new(),
        slots: Vec::new(),
        bars: Vec::new(),
        font_size: config.font_size,
        mode: config.mode,
    });
}

pub(crate) fn toggle(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut config: ResMut<PerfHudConfig>,
    panel: Option<Res<Panel>>,
    mut nodes: Query<(&mut Node, &mut BackgroundColor)>,
) {
    if let (Some(keys), Some(key)) = (keys, config.toggle_key)
        && keys.just_pressed(key)
    {
        config.cycle();
    }
    if !config.is_changed() {
        return;
    }
    let Some(panel) = panel else { return };
    if let Ok((mut node, mut bg)) = nodes.get_mut(panel.root) {
        node.display = if config.enabled {
            Display::Flex
        } else {
            Display::None
        };
        node.top = px(config.margin);
        node.right = px(config.margin);
        node.width = panel_width(&config);
        bg.0 = config.background;
    }
}

/// Everything `refresh` reads that isn't the panel itself.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Sources<'w, 's> {
    config: Res<'w, PerfHudConfig>,
    extras: Res<'w, PerfHudExtras>,
    diagnostics: Res<'w, DiagnosticsStore>,
    stats: Res<'w, FrameStats>,
    time: Res<'w, Time<Real>>,
    allocator: Res<'w, GpuAllocatorSnapshot>,
    cpu_assets: Res<'w, CpuAssetSnapshot>,
    network: Res<'w, crate::NetworkStats>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    #[cfg(feature = "sysinfo")]
    system: Option<Res<'w, bevy::diagnostic::SystemInfo>>,
    #[cfg(feature = "render")]
    adapter: Option<Res<'w, bevy::render::renderer::RenderAdapterInfo>>,
}

pub(crate) fn refresh(
    mut commands: Commands,
    src: Sources,
    mut panel: ResMut<Panel>,
    mut texts: Query<(&mut Text, &mut TextColor)>,
    mut nodes: Query<(&mut Node, &mut BackgroundColor)>,
) {
    if !src.config.enabled {
        return;
    }
    let lines = build_lines(&src);
    let shape: Vec<_> = lines.iter().map(Line::shape).collect();

    if shape != panel.shape
        || panel.font_size != src.config.font_size
        || panel.mode != src.config.mode
    {
        rebuild(&mut commands, &mut panel, &lines, &src.config);
        panel.shape = shape;
        panel.font_size = src.config.font_size;
        panel.mode = src.config.mode;
        return; // new entities pick up their text at spawn
    }

    for (line, slot) in lines.iter().zip(&panel.slots) {
        match (line, slot) {
            (Line::Row { left, right }, Slot::Texts(ents)) => {
                let cells = std::iter::once(left).chain(right);
                for (c, e) in cells.zip(ents) {
                    set_text(&mut texts, *e, c);
                }
            }
            (Line::Big { value, unit, right }, Slot::Texts(ents)) => {
                for (c, e) in [value, unit, right].into_iter().zip(ents) {
                    set_text(&mut texts, *e, c);
                }
            }
            (Line::Stacked(parts), Slot::Stacked(ents)) => {
                for ((frac, color), e) in parts.iter().zip(ents) {
                    if let Ok((mut node, mut bg)) = nodes.get_mut(*e) {
                        let w = percent(frac * 100.0);
                        if node.width != w {
                            node.width = w;
                        }
                        bg.set_if_neq(BackgroundColor(*color));
                    }
                }
            }
            _ => {}
        }
    }
}

fn set_text(texts: &mut Query<(&mut Text, &mut TextColor)>, e: Entity, c: &Cell) {
    if let Ok((mut text, mut color)) = texts.get_mut(e) {
        if text.0 != c.text {
            text.0.clone_from(&c.text);
        }
        color.set_if_neq(TextColor(c.color));
    }
}

fn rebuild(commands: &mut Commands, panel: &mut Panel, lines: &[Line], config: &PerfHudConfig) {
    commands.entity(panel.root).despawn_related::<Children>();
    panel.slots.clear();
    panel.bars.clear();

    let fs = config.font_size;
    let compact = config.mode == PerfHudMode::Compact;
    let font = |size: f32| TextFont::from_font_size(size);
    let text = |c: &Cell, size: f32| (Text::new(c.text.clone()), font(size), TextColor(c.color));
    let root = panel.root;

    for line in lines {
        let slot = match line {
            Line::Row { left, right } => {
                let mut ents = Vec::with_capacity(1 + right.len());
                let row = commands
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(fs * CHAR_WIDTH),
                        ..default()
                    })
                    .id();
                ents.push(commands.spawn(text(left, fs)).id());
                let right_box = commands
                    .spawn(Node {
                        column_gap: px(fs * CHAR_WIDTH * 2.0),
                        ..default()
                    })
                    .id();
                for c in right {
                    ents.push(commands.spawn(text(c, fs)).id());
                }
                commands.entity(right_box).add_children(&ents[1..]);
                commands.entity(row).add_children(&[ents[0], right_box]);
                commands.entity(root).add_child(row);
                Slot::Texts(ents)
            }
            Line::Big { value, unit, right } => {
                let row = commands
                    .spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Baseline,
                        margin: UiRect::vertical(px(2.0)),
                        ..default()
                    })
                    .id();
                let left_box = commands
                    .spawn(Node {
                        align_items: AlignItems::Baseline,
                        column_gap: px(fs * CHAR_WIDTH),
                        ..default()
                    })
                    .id();
                let ents = vec![
                    commands.spawn(text(value, fs * 2.2)).id(),
                    commands.spawn(text(unit, fs)).id(),
                    commands.spawn(text(right, fs)).id(),
                ];
                commands.entity(left_box).add_children(&ents[..2]);
                commands.entity(row).add_children(&[left_box, ents[2]]);
                commands.entity(root).add_child(row);
                Slot::Texts(ents)
            }
            Line::Graph => {
                let graph = commands
                    .spawn((
                        Node {
                            height: px(fs * if compact { 1.8 } else { 2.6 }),
                            align_items: AlignItems::FlexEnd,
                            column_gap: px(1.0),
                            margin: UiRect::vertical(px(3.0)),
                            ..default()
                        },
                        BackgroundColor(palette::GRAPH_BG),
                    ))
                    .id();
                let bars = if compact {
                    config.graph_frames.min(60)
                } else {
                    config.graph_frames
                };
                for _ in 0..bars.max(1) {
                    let bar = commands
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                height: percent(0.0),
                                ..default()
                            },
                            BackgroundColor(palette::GOOD),
                        ))
                        .id();
                    panel.bars.push(bar);
                }
                commands.entity(graph).add_children(&panel.bars);
                commands.entity(root).add_child(graph);
                Slot::Static
            }
            Line::Stacked(parts) => {
                let bar = commands
                    .spawn(Node {
                        height: px(3.0),
                        margin: UiRect::vertical(px(2.0)),
                        ..default()
                    })
                    .id();
                let ents: Vec<Entity> = parts
                    .iter()
                    .map(|(frac, color)| {
                        commands
                            .spawn((
                                Node {
                                    width: percent(frac * 100.0),
                                    height: percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(*color),
                            ))
                            .id()
                    })
                    .collect();
                commands.entity(bar).add_children(&ents);
                commands.entity(root).add_child(bar);
                Slot::Stacked(ents)
            }
            Line::Divider => {
                let rule = commands
                    .spawn((
                        Node {
                            height: px(1.0),
                            margin: UiRect::vertical(px(2.0)),
                            ..default()
                        },
                        BackgroundColor(palette::DIVIDER),
                    ))
                    .id();
                commands.entity(root).add_child(rule);
                Slot::Static
            }
        };
        panel.slots.push(slot);
    }
}

/// Updates the frame-time bars every frame (cheap: only node heights and colors change).
pub(crate) fn update_graph(
    config: Res<PerfHudConfig>,
    stats: Res<FrameStats>,
    panel: Option<Res<Panel>>,
    mut nodes: Query<(&mut Node, &mut BackgroundColor)>,
) {
    let Some(panel) = panel else { return };
    if !config.enabled || panel.bars.is_empty() {
        return;
    }
    let target_ms = 1000.0 / config.target_fps.max(1.0);
    let min_ms = 1000.0 / config.min_fps.max(1.0);
    // Full height = 2.5x the target frame time, so the target sits at 40%.
    let scale = target_ms * 2.5;
    let n = panel.bars.len();
    let frames: Vec<f32> = stats.recent(n).collect();
    let pad = n - frames.len();
    for (i, bar) in panel.bars.iter().enumerate() {
        let Ok((mut node, mut bg)) = nodes.get_mut(*bar) else {
            continue;
        };
        let ms = if i < pad { 0.0 } else { frames[i - pad] };
        node.height = percent((ms / scale * 100.0).clamp(0.0, 100.0));
        bg.set_if_neq(BackgroundColor(frame_color(ms, target_ms, min_ms)));
    }
}

fn frame_color(ms: f32, target_ms: f32, min_ms: f32) -> Color {
    if ms <= target_ms * 1.05 {
        palette::GOOD
    } else if ms <= min_ms {
        palette::WARN
    } else {
        palette::BAD
    }
}

fn build_lines(src: &Sources) -> Vec<Line> {
    use palette::*;
    let cfg = &src.config;
    let target_ms = 1000.0 / cfg.target_fps.max(1.0);
    let min_ms = 1000.0 / cfg.min_fps.max(1.0);
    let diag = |p: &bevy::diagnostic::DiagnosticPath| -> Option<f64> {
        src.diagnostics.get(p).and_then(|d| d.smoothed())
    };
    if cfg.mode == PerfHudMode::Compact {
        return compact_lines(src, target_ms, min_ms);
    }
    let mut lines = Vec::new();

    // Header: hardware names on the left, live usage on the right.
    #[cfg(feature = "sysinfo")]
    {
        use bevy::diagnostic::SystemInformationDiagnosticsPlugin as Sys;
        let cpu_pct = diag(&Sys::SYSTEM_CPU_USAGE);
        let mem_pct = diag(&Sys::SYSTEM_MEM_USAGE);
        if let Some(info) = &src.system {
            let total_gib = info
                .memory
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok());
            lines.push(Line::Row {
                left: cell(short(&info.cpu, 26), HEADER),
                right: cpu_pct
                    .map(|p| cell(format!("{p:>3.0} %"), VALUE))
                    .into_iter()
                    .collect(),
            });
            let used = match (total_gib, mem_pct) {
                (Some(t), Some(p)) => {
                    Some(cell(format!("{:.1} / {:.0} GB", t * p / 100.0, t), VALUE))
                }
                _ => None,
            };
            lines.push(Line::Row {
                left: cell(format!("{} RAM", info.memory.replace("GiB", "GB")), HEADER),
                right: used.into_iter().collect(),
            });
        }
    }
    #[cfg(feature = "render")]
    if let Some(adapter) = &src.adapter {
        lines.push(Line::Row {
            left: cell(short(&adapter.name, 26), HEADER),
            right: vec![cell(format!("{:?}", adapter.backend), VALUE)],
        });
    }
    let secs = src.time.elapsed_secs() as u64;
    lines.push(Line::Row {
        left: cell("SESSION", HEADER),
        right: vec![cell(
            format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
            VALUE,
        )],
    });

    // FPS and frame time.
    let fps = diag(&FrameTimeDiagnosticsPlugin::FPS).unwrap_or(0.0) as f32;
    let frame_ms = diag(&FrameTimeDiagnosticsPlugin::FRAME_TIME).unwrap_or(0.0) as f32;
    lines.push(Line::Big {
        value: cell(format!("{fps:.0}"), FPS),
        unit: cell("FPS", FPS_UNIT),
        right: cell(
            format!("{frame_ms:.1} ms"),
            frame_color(frame_ms, target_ms, min_ms),
        ),
    });
    lines.push(Line::Graph);

    if let Some(s) = src.stats.summary() {
        for (label, ms) in [
            ("1% low", s.low_1),
            ("0.1% low", s.low_01),
            ("longest", s.longest),
        ] {
            let c = frame_color(ms, target_ms, min_ms);
            lines.push(Line::Row {
                left: cell(label, LABEL),
                right: vec![
                    cell(format!("{:>4.0} fps", 1000.0 / ms), c),
                    cell(format!("{ms:>5.1} ms"), c),
                ],
            });
        }
    }

    // GPU: busy % only if the game supplies it; pass time from RenderDiagnosticsPlugin.
    let gpu_ms = gpu_pass_time(&src.diagnostics);
    let mut gpu = Vec::new();
    if let Some(p) = src.extras.gpu_usage {
        gpu.push(cell(format!("{p:.0}%"), VALUE));
    }
    if let Some(ms) = gpu_ms {
        gpu.push(cell(format!("{ms:.1} ms"), VALUE));
    }
    if !gpu.is_empty() {
        lines.push(Line::Row {
            left: cell("GPU", LABEL),
            right: gpu,
        });
    }

    // RAM: process total from sysinfo, broken down by the game's categories plus the CPU
    // copies of images and meshes Bevy still holds; the remainder shows as "other".
    #[cfg(feature = "sysinfo")]
    let ram_total = diag(&bevy::diagnostic::SystemInformationDiagnosticsPlugin::PROCESS_MEM_USAGE)
        .map(|gib| (gib * 1024.0 * 1024.0 * 1024.0) as u64);
    #[cfg(not(feature = "sysinfo"))]
    let ram_total: Option<u64> = None;
    let mut ram: Vec<MemoryCategory> = src.extras.ram_breakdown.clone();
    if cfg.auto_ram_breakdown {
        for (label, b, color) in [
            ("images (CPU copy)", src.cpu_assets.images, CATEGORIES[1]),
            ("meshes (CPU copy)", src.cpu_assets.meshes, CATEGORIES[2]),
        ] {
            if b > 0 && !ram.iter().any(|m| m.label == label) {
                ram.push(MemoryCategory {
                    label: label.into(),
                    bytes: b,
                    color,
                });
            }
        }
    }
    if let Some(t) = ram_total {
        lines.push(Line::Row {
            left: cell("RAM", LABEL),
            right: vec![cell(bytes(t), VALUE)],
        });
    }
    push_breakdown(&mut lines, ram, ram_total);

    // VRAM: the game's figures win; otherwise wgpu's allocator (Vulkan / DX12).
    let vram = src.extras.vram.or_else(|| {
        src.allocator.available.then_some(VramUsage {
            used: src.allocator.allocated,
            budget: src.allocator.reserved,
        })
    });
    if let Some(v) = vram {
        lines.push(Line::Row {
            left: cell("VRAM", LABEL),
            right: vec![cell(
                format!("{} / {}", bytes(v.used), bytes(v.budget)),
                VALUE,
            )],
        });
    }
    let mut vram_cats: Vec<MemoryCategory> = src.extras.vram_breakdown.clone();
    if vram_cats.is_empty() && cfg.auto_gpu_memory && src.allocator.available {
        vram_cats = src
            .allocator
            .by_name
            .iter()
            .take(8)
            .enumerate()
            .map(|(i, (name, b))| MemoryCategory {
                label: name.clone(),
                bytes: *b,
                color: CATEGORIES[i % CATEGORIES.len()],
            })
            .collect();
    }
    push_breakdown(&mut lines, vram_cats, vram.map(|v| v.used));
    push_network(&mut lines, &src.network, false);
    lines.push(Line::Divider);

    // Settings: what Bevy knows, then the game's rows.
    if let Ok(w) = src.window.single() {
        lines.push(Line::Row {
            left: cell("RESOLUTION", LABEL),
            right: vec![cell(
                format!(
                    "{}x{} @{:.2}x",
                    w.resolution.physical_width(),
                    w.resolution.physical_height(),
                    w.scale_factor()
                ),
                VALUE,
            )],
        });
        lines.push(Line::Row {
            left: cell("PRESENT", LABEL),
            right: vec![cell(format!("{:?}", w.present_mode), VALUE)],
        });
    }
    if let Some(n) = diag(&EntityCountDiagnosticsPlugin::ENTITY_COUNT) {
        lines.push(Line::Row {
            left: cell("entities", LABEL),
            right: vec![cell(format!("{n:.0}"), VALUE)],
        });
    }
    for row in &src.extras.settings {
        lines.push(Line::Row {
            left: cell(row.label.clone(), LABEL),
            right: vec![cell(row.value.clone(), row.color.unwrap_or(VALUE))],
        });
    }
    lines
}

/// Traffic, packets, ping and loss, from what the game recorded in `NetworkStats`.
fn push_network(lines: &mut Vec<Line>, net: &crate::NetworkStats, compact: bool) {
    use palette::*;
    if !net.is_active() {
        return;
    }
    if let Some(r) = net.rates() {
        let right = if compact {
            vec![cell(
                format!(
                    "{:.1} / {:.1} KB/s",
                    r.received_bytes / 1024.0,
                    r.sent_bytes / 1024.0
                ),
                VALUE,
            )]
        } else {
            vec![
                cell(format!("in {}", crate::net::rate(r.received_bytes)), VALUE),
                cell(format!("out {}", crate::net::rate(r.sent_bytes)), VALUE),
            ]
        };
        let label = if compact { "in/out" } else { "NET" };
        lines.push(Line::Row {
            left: cell(label, LABEL),
            right,
        });
        if !compact {
            lines.push(Line::Row {
                left: cell("packets", LABEL),
                right: vec![
                    cell(format!("in {:.0}/s", r.received_packets), VALUE),
                    cell(format!("out {:.0}/s", r.sent_packets), VALUE),
                ],
            });
        }
    }
    // Severity: 0 good, 1 warn, 2 bad.
    let ping = net.rtt().map(|rtt| {
        let ms = rtt.as_secs_f32() * 1000.0;
        let sev = if ms < 60.0 {
            0
        } else if ms < 120.0 {
            1
        } else {
            2
        };
        let mut text = format!("{ms:.0} ms");
        if !compact && let Some(j) = net.jitter() {
            text.push_str(&format!(" +-{:.0}", j.as_secs_f32() * 1000.0));
        }
        (text, sev)
    });
    let loss = net.packet_loss().map(|l| {
        let sev = if l <= 0.0 {
            0
        } else if l < 2.0 {
            1
        } else {
            2
        };
        (format!("{l:.1}% loss"), sev)
    });
    let color = |sev: u8| [GOOD, WARN, BAD][sev as usize];
    let right = if compact {
        // One cell so the narrow panel doesn't wrap; colored by the worse figure.
        let parts: Vec<_> = ping.iter().chain(loss.iter()).collect();
        if parts.is_empty() {
            Vec::new()
        } else {
            let sev = parts.iter().map(|p| p.1).max().unwrap_or(0);
            let text = parts
                .iter()
                .map(|p| p.0.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            vec![cell(text, color(sev))]
        }
    } else {
        ping.iter()
            .chain(loss.iter())
            .map(|(t, sev)| cell(t.clone(), color(*sev)))
            .collect()
    };
    if !right.is_empty() {
        lines.push(Line::Row {
            left: cell("ping", LABEL),
            right,
        });
    }
}

/// A stacked bar and one row per category, largest first. With a known `total`, whatever the
/// categories don't cover is shown as "other".
fn push_breakdown(lines: &mut Vec<Line>, mut cats: Vec<MemoryCategory>, total: Option<u64>) {
    cats.retain(|m| m.bytes > 0);
    if cats.is_empty() {
        return;
    }
    cats.sort_by_key(|m| std::cmp::Reverse(m.bytes));
    let covered: u64 = cats.iter().map(|m| m.bytes).sum();
    if let Some(t) = total
        && t > covered
    {
        cats.push(MemoryCategory {
            label: "other".into(),
            bytes: t - covered,
            color: palette::OTHER,
        });
    }
    let sum: u64 = cats.iter().map(|m| m.bytes).sum();
    lines.push(Line::Stacked(
        cats.iter()
            .map(|m| (m.bytes as f32 / sum as f32, m.color))
            .collect(),
    ));
    for m in &cats {
        lines.push(Line::Row {
            left: cell(short(&m.label, 28), m.color),
            right: vec![cell(bytes(m.bytes), palette::VALUE)],
        });
    }
}

/// FPS and frame time, a short graph, lows, longest frame, GPU pass time, process RAM.
fn compact_lines(src: &Sources, target_ms: f32, min_ms: f32) -> Vec<Line> {
    use palette::*;
    let diag = |p: &bevy::diagnostic::DiagnosticPath| -> Option<f64> {
        src.diagnostics.get(p).and_then(|d| d.smoothed())
    };
    let fps = diag(&FrameTimeDiagnosticsPlugin::FPS).unwrap_or(0.0) as f32;
    let frame_ms = diag(&FrameTimeDiagnosticsPlugin::FRAME_TIME).unwrap_or(0.0) as f32;
    let mut lines = vec![
        Line::Big {
            value: cell(format!("{fps:.0}"), FPS),
            unit: cell("FPS", FPS_UNIT),
            right: cell(
                format!("{frame_ms:.1} ms"),
                frame_color(frame_ms, target_ms, min_ms),
            ),
        },
        Line::Graph,
    ];
    if let Some(s) = src.stats.summary() {
        let fps_cell = |ms: f32| {
            cell(
                format!("{:.0}", 1000.0 / ms),
                frame_color(ms, target_ms, min_ms),
            )
        };
        lines.push(Line::Row {
            left: cell("1% / 0.1%", LABEL),
            right: vec![fps_cell(s.low_1), {
                let mut c = fps_cell(s.low_01);
                c.text.push_str(" fps");
                c
            }],
        });
        lines.push(Line::Row {
            left: cell("longest", LABEL),
            right: vec![cell(
                format!("{:.1} ms", s.longest),
                frame_color(s.longest, target_ms, min_ms),
            )],
        });
    }
    let gpu_ms = gpu_pass_time(&src.diagnostics);
    if gpu_ms.is_some() || src.extras.gpu_usage.is_some() {
        let mut right = Vec::new();
        if let Some(p) = src.extras.gpu_usage {
            right.push(cell(format!("{p:.0}%"), VALUE));
        }
        if let Some(ms) = gpu_ms {
            right.push(cell(format!("{ms:.1} ms"), VALUE));
        }
        lines.push(Line::Row {
            left: cell("GPU", LABEL),
            right,
        });
    }
    #[cfg(feature = "sysinfo")]
    if let Some(gib) =
        diag(&bevy::diagnostic::SystemInformationDiagnosticsPlugin::PROCESS_MEM_USAGE)
    {
        lines.push(Line::Row {
            left: cell("RAM", LABEL),
            right: vec![cell(format!("{gib:.1} GB"), VALUE)],
        });
    }
    push_network(&mut lines, &src.network, true);
    lines
}

/// Sum of top-level render pass GPU times (`render/<pass>/elapsed_gpu`), if
/// `RenderDiagnosticsPlugin` is recording them.
fn gpu_pass_time(store: &DiagnosticsStore) -> Option<f32> {
    let mut sum = 0.0;
    let mut any = false;
    for d in store.iter() {
        let parts: Vec<&str> = d.path().components().collect();
        if parts.len() == 3
            && parts[0] == "render"
            && parts[2] == "elapsed_gpu"
            && let Some(v) = d.smoothed()
        {
            sum += v;
            any = true;
        }
    }
    any.then_some(sum as f32)
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        // The bundled font has no ellipsis glyph.
        let mut out: String = s.chars().take(max.saturating_sub(2)).collect();
        out.push_str("..");
        out
    }
}

/// `3.5 GB`, `556 MB`, `12 KB` (binary units, short labels like most game HUDs).
pub(crate) fn bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    let b = b as f64;
    if b >= KB * KB * KB {
        format!("{:.1} GB", b / (KB * KB * KB))
    } else if b >= KB * KB {
        format!("{:.0} MB", b / (KB * KB))
    } else {
        format!("{:.0} KB", b / KB)
    }
}

#[cfg(feature = "render")]
pub(crate) fn poll_gpu_allocator(
    config: Res<PerfHudConfig>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    mut snapshot: ResMut<GpuAllocatorSnapshot>,
) {
    if !config.enabled {
        return;
    }
    let Some(device) = device else { return };
    let Some(report) = device.wgpu_device().generate_allocator_report() else {
        snapshot.available = false;
        return;
    };
    let mut by_name: std::collections::HashMap<String, u64> = Default::default();
    for a in &report.allocations {
        let name = if a.name.is_empty() {
            "(unnamed)".to_string()
        } else {
            a.name.clone()
        };
        *by_name.entry(name).or_default() += a.size;
    }
    let mut by_name: Vec<_> = by_name.into_iter().collect();
    by_name.sort_by_key(|e| std::cmp::Reverse(e.1));
    *snapshot = GpuAllocatorSnapshot {
        allocated: report.total_allocated_bytes,
        reserved: report.total_reserved_bytes,
        by_name,
        available: true,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_units() {
        assert_eq!(bytes(3_758_096_384), "3.5 GB");
        assert_eq!(bytes(556 * 1024 * 1024), "556 MB");
        assert_eq!(bytes(12 * 1024), "12 KB");
    }

    #[test]
    fn shorten() {
        assert_eq!(short("AMD Ryzen 7", 20), "AMD Ryzen 7");
        assert_eq!(short("abcdef", 4), "ab..");
    }
}
