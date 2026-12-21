//! The minimap: a small square in the bottom-left corner of the pixel HUD, under the sky glyphs
//! (`crate::hud::HudCorner`). It shows the
//! ground round you from above, in the colours the far field gives each block's top, with you as
//! an arrow in the middle, other players and the world's characters as dots, and waypoints as
//! diamonds (filled once found; a found one out of view is pinned to the edge, pointing the way),
//! and the markers of your quests' steps as gold diamonds, pinned to the edge the same way.
//!
//! Two ways up, chosen on the menu's Settings screen and kept in `controls.json`: north up (the arrow
//! turns) or turning with the camera (the arrow points up, the ground turns, an "N" rides the
//! edge). Or off.
//!
//! Cost: the ground is read only from the chunks already streamed in (nothing is asked of the
//! server, nothing is generated). A pass reads [`TEXELS`]² columns, [`ROWS_PER_FRAME`] rows a
//! frame, each column a few chunk lookups (an empty or missing chunk is skipped whole), and the
//! picture (100 KB) is sent to the GPU once a pass, when it is done. A new pass starts when you
//! have moved [`MOVE_M`] or [`EVERY_S`] has passed. Between passes the picture slides under the
//! arrow, so it moves smoothly. Markers are a fixed pool of nodes, moved, never spawned.
//!
//! Axes as the Travel screen's map: the world's -z is north, +x east.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::{Deserialize, Serialize};
use vox_core::world::{ChunkKey, World};

use crate::{
    agents::AgentViews,
    blocks::{Blocks, block_colours_from},
    client::WorldClient,
    entities::WorldEntities,
    icons::Icon,
    input::{
        InputSettings, UiMode,
        hints::{HintStyle, pixel_shadow},
    },
    outdoors::{Outdoors, Style},
};

/// Which way is up on the minimap, or whether it is drawn at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Minimap {
    /// north is up; the arrow turns the way you look
    #[default]
    North,
    /// the way you look is up; the ground turns
    Turn,
    Off,
}

impl Minimap {
    /// The name it is saved under in `controls.json`.
    pub fn name(self) -> &'static str {
        match self {
            Minimap::North => "north",
            Minimap::Turn => "turn",
            Minimap::Off => "off",
        }
    }

    /// From its saved name; a name this version doesn't know is north up.
    pub fn from_name(s: &str) -> Minimap {
        match s {
            "turn" => Minimap::Turn,
            "off" => Minimap::Off,
            _ => Minimap::North,
        }
    }

    /// What the Settings screen calls it.
    pub fn label(self) -> &'static str {
        match self {
            Minimap::North => "North up",
            Minimap::Turn => "Turns with you",
            Minimap::Off => "Off",
        }
    }
}

/// The picture's side, in texels; a texel is about a metre ([`blocks_per_texel`]).
pub const TEXELS: usize = 160;
/// Rows of columns read a frame: a pass takes `TEXELS / ROWS_PER_FRAME` frames.
pub const ROWS_PER_FRAME: usize = 8;
/// A new pass starts once you are this far (metres) from the last one's centre...
pub const MOVE_M: f32 = 3.0;
/// ...or this long (seconds) after it started, for edits and chunks that came in.
pub const EVERY_S: f64 = 2.0;
/// How far above and below your feet (metres) the ground is looked for. Ground higher than
/// `ABOVE_M` (a cliff over you, a cave's roof) is drawn as its block at that height.
const ABOVE_M: f32 = 16.0;
const BELOW_M: f32 = 48.0;

/// The map's side on screen (UI pixels), and how many metres across it shows at its middle size.
pub const SIDE_PX: f32 = 144.0;
pub const VIEW_M: f32 = 96.0;
/// The three sizes (metres across), chosen on the Settings screen. A texel
/// is `view / VIEW_M` metres, so each size reads the same number of columns.
pub const ZOOMS_M: [f32; 3] = [48.0, 96.0, 192.0];

/// Metres across the map shows at zoom `z` (0 to 2; anything else is the middle size).
pub fn view_m(z: u8) -> f32 {
    ZOOMS_M.get(usize::from(z)).copied().unwrap_or(VIEW_M)
}

/// Whether a point `rel` (metres east and south of you) shows inside the map as it is set now:
/// the waypoint hint at the top of the screen leaves out a waypoint the map already shows.
pub fn on_minimap(settings: &InputSettings, cam_yaw: f32, rel: [f32; 2]) -> bool {
    if settings.minimap == Minimap::Off {
        return false;
    }
    let view = view_m(settings.minimap_zoom);
    !pin(on_map(rel, map_turn(settings.minimap, cam_yaw), view), WAY_PX / 2.0 + 1.0).1
}
const BORDER_PX: f32 = 2.0;

const ARROW_PX: f32 = 22.0;
const DOT_PX: f32 = 7.0;
const WAY_PX: f32 = 9.0;
/// Markers in the pool: players, characters, waypoints and quest steps together. More are not drawn.
const MARKERS: usize = 32;
/// Found waypoints out of view are pinned to the edge, the nearest this many.
const PINNED: usize = 6;
/// Quest markers drawn at most, the first quests in the list, so they cannot crowd players out of the pool.
const QUEST_MARKS: usize = 4;

const YOU: Color = Color::srgb(0.98, 0.98, 1.0);
const PLAYER: Color = Color::srgb(0.55, 0.72, 1.0);
const CHARACTER: Color = Color::srgb(1.0, 0.86, 0.35);
const WAYPOINT: Color = Color::srgb(0.45, 0.95, 0.88);
/// A quest step's marker: a deeper gold than the characters' dots, so the two read apart.
const QUEST: Color = Color::srgb(1.0, 0.68, 0.08);
const EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.22);
const UNKNOWN: [u8; 4] = [0, 0, 0, 0];
const CROWN: [u8; 4] = [46, 108, 40, 255];
const CROWN_RIM: [u8; 4] = [24, 64, 22, 255];
/// A crown's radius in metres, drawn round each plant's root.
const CROWN_M: f32 = 2.5;
/// How much lighter the ground is drawn than its blocks' average colour.
const LIFT: f32 = 1.2;

/// Blocks a texel covers on a side for a map `view` metres across: `view / VIEW_M` metres'
/// worth (a metre at the middle size), at least one.
pub fn blocks_per_texel(block_size: f32, view: f32) -> i32 {
    let size = if block_size > 0.0 { block_size } else { vox_core::BLOCK_M };
    (view / VIEW_M / size).round().clamp(1.0, 64.0) as i32
}

/// Tree crowns over the ground: a dark green disc `radius` texels round each root (blocks) that
/// falls in the picture whose texel (0, 0) is at `origin` with texels `k` blocks wide.
pub fn crowns(px: &mut [u8], side: usize, origin: [i32; 2], k: i32, radius: f32, roots: impl Iterator<Item = [i32; 3]>) {
    let r = radius.max(0.5);
    let reach = r.ceil() as i32;
    for root in roots {
        let (cx, cz) = ((root[0] - origin[0]).div_euclid(k), (root[2] - origin[1]).div_euclid(k));
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, z) = (cx + dx, cz + dz);
                if x < 0 || z < 0 || x >= side as i32 || z >= side as i32 || ((dx * dx + dz * dz) as f32) > r * r {
                    continue;
                }
                let i = (z as usize * side + x as usize) * 4;
                // darker at the rim, so neighbouring crowns read apart
                let rim = ((dx * dx + dz * dz) as f32) > (r - 1.0).max(0.0).powi(2);
                px[i..i + 4].copy_from_slice(if rim { &CROWN_RIM } else { &CROWN });
            }
        }
    }
}

/// The top solid block in the column (x, z) from `ceil` down to `floor` (blocks, both included):
/// its height and id. A missing or empty chunk is passed over whole, so a column costs a few chunk
/// lookups and a walk down through the one chunk that holds its top.
pub fn column_top(world: &World, x: i32, z: i32, floor: i32, ceil: i32) -> Option<(i32, u16)> {
    let mut y = ceil;
    while y >= floor {
        let k = ChunkKey::of([x, y, z]);
        let base = k.origin()[1];
        if let Some(c) = world.chunk(k).filter(|c| !c.is_empty()) {
            for yy in (base.max(floor)..=y).rev() {
                let b = c.get([x, yy, z]);
                if b != 0 {
                    return Some((yy, b));
                }
            }
        }
        y = base - 1;
    }
    None
}

/// A linear colour channel (0-1) as an sRGB byte.
fn srgb_byte(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// How light a texel is drawn: lit from the north-west by how much higher it is than the texel
/// there (`rise_m`, metres), and darker the further it lies under your feet (`below_m`).
pub fn shade(rise_m: f32, below_m: f32) -> f32 {
    let relief = 1.0 + (rise_m * 0.35).clamp(-0.45, 0.45);
    let depth = 1.0 - (below_m / 40.0).clamp(0.0, 0.35);
    relief * depth
}

/// The picture of a finished pass: `tops` (row by row, north first) coloured from `colours` (the
/// far field's table: `[2 * id]` is a block's top colour, linear rgb), shaded by height. Heights
/// are in blocks, `metres` a block's size; `feet` your feet's height in blocks.
pub fn paint(tops: &[Option<(i32, u16)>], side: usize, colours: &[[f32; 4]], metres: f32, feet: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(side * side * 4);
    for (i, t) in tops.iter().enumerate() {
        let Some((h, id)) = *t else {
            out.extend_from_slice(&UNKNOWN);
            continue;
        };
        let (r, c) = (i / side, i % side);
        // the north-west neighbour, or this texel at the picture's edge
        let nw = if r > 0 && c > 0 { tops[i - side - 1] } else { None };
        let rise = nw.map_or(0.0, |(hn, _)| (h - hn) as f32 * metres);
        let below = (feet - h) as f32 * metres;
        let s = shade(rise, below);
        let base = colours.get(2 * usize::from(id)).copied().unwrap_or([0.5, 0.5, 0.5, 0.0]);
        // a block with no colour (a hole, a tile that would not load) is a mid grey
        let base = if base[0] + base[1] + base[2] <= 0.0 { [0.3, 0.3, 0.3, 0.0] } else { base };
        // a little lighter than the block's average, which reads dark on a small square
        let s = s * LIFT;
        out.extend_from_slice(&[srgb_byte(base[0] * s), srgb_byte(base[1] * s), srgb_byte(base[2] * s), 255]);
    }
    out
}

/// Where a point `rel` (metres east and south of you) is drawn, in UI pixels from the map's
/// centre (x right, y down), on a map turned `turn` radians clockwise (0 when north is up).
pub fn on_map(rel: [f32; 2], turn: f32, view: f32) -> [f32; 2] {
    let k = SIDE_PX / view;
    let (x, y) = (rel[0] * k, rel[1] * k);
    let (s, c) = turn.sin_cos();
    [x * c - y * s, x * s + y * c]
}

/// How far the map is turned (radians, clockwise on screen): by the camera's yaw when it turns
/// with you, so the way you look is up; not at all when north is up.
pub fn map_turn(mode: Minimap, cam_yaw: f32) -> f32 {
    if mode == Minimap::Turn { cam_yaw } else { 0.0 }
}

/// How far the arrow is turned (radians, clockwise on screen): the way you look, when north is
/// up (yaw 0 looks north; a positive yaw is to the left); straight up when the map turns.
pub fn arrow_turn(mode: Minimap, cam_yaw: f32) -> f32 {
    if mode == Minimap::Turn { 0.0 } else { -cam_yaw }
}

/// A point on the map pulled in to stay `inset` pixels inside its edge, along the line from the
/// centre (so it still points the right way), and whether it had to be.
pub fn pin(p: [f32; 2], inset: f32) -> ([f32; 2], bool) {
    let half = SIDE_PX / 2.0 - inset;
    let m = p[0].abs().max(p[1].abs());
    if m <= half { (p, false) } else { ([p[0] * half / m, p[1] * half / m], true) }
}

/// A pass in progress: the columns read so far.
struct Pass {
    /// the block (x, z) of texel (0, 0)'s corner
    origin: [i32; 2],
    k: i32,
    floor: i32,
    ceil: i32,
    feet: i32,
    world: String,
    row: usize,
    tops: Vec<Option<(i32, u16)>>,
}

/// Where the picture now on screen was read: its texel (0, 0)'s corner and its texel size, in blocks.
#[derive(Clone, Copy)]
struct Drawn {
    origin: [i32; 2],
    k: i32,
}

type ColourKey = (usize, u16, String, u32);

#[derive(Resource, Default)]
struct MapState {
    image: Handle<Image>,
    pass: Option<Pass>,
    drawn: Option<(Drawn, String)>,
    started: f64,
    colours: Option<(ColourKey, Vec<[f32; 4]>)>,
}

#[derive(Component)]
struct MapRoot;
#[derive(Component)]
struct MapTurner;
#[derive(Component)]
struct MapPicture;
#[derive(Component)]
struct YouArrow;
#[derive(Component)]
struct NorthMark;
#[derive(Component)]
struct Marker;

fn spawn(mut commands: Commands, style: Res<HintStyle>, corner: Res<crate::hud::HudCorner>, mut images: ResMut<Assets<Image>>, mut state: ResMut<MapState>) {
    let mut img = Image::new_fill(
        Extent3d { width: TEXELS as u32, height: TEXELS as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &UNKNOWN,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::nearest();
    state.image = images.add(img);
    let side = TEXELS as f32 * SIDE_PX / VIEW_M;
    let half = SIDE_PX / 2.0;
    let abs = |x: f32, y: f32, w: f32, h: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w),
        height: Val::Px(h),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    commands
        .spawn((
            Node {
                // shown by `draw`; while hidden it takes no room, so the glyphs drop to the corner
                display: Display::None,
                // the border is inside the box: the map's own square is SIDE_PX
                width: Val::Px(SIDE_PX + 2.0 * BORDER_PX),
                height: Val::Px(SIDE_PX + 2.0 * BORDER_PX),
                border: UiRect::all(Val::Px(BORDER_PX)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(crate::hud::FRAME),
            BorderColor::all(EDGE),
            Pickable::IGNORE,
            MapRoot,
            ChildOf(corner.map),
        ))
        .with_children(|map| {
            // the ground: a square larger than the map, so that turned it still covers the corners
            map.spawn((abs(half - side / 2.0, half - side / 2.0, side, side), UiTransform::default(), MapTurner)).with_children(|t| {
                t.spawn((abs(0.0, 0.0, side, side), ImageNode::new(state.image.clone()), Visibility::Hidden, MapPicture));
            });
            for _ in 0..MARKERS {
                map.spawn((abs(0.0, 0.0, DOT_PX, DOT_PX), BackgroundColor(PLAYER), UiTransform::default(), Visibility::Hidden, Marker));
            }
            let icon = TextFont { font: style.icons.clone().into(), font_size: bevy::text::FontSize::Px(ARROW_PX), ..default() };
            map.spawn((abs(half - ARROW_PX / 2.0, half - ARROW_PX / 2.0, ARROW_PX, ARROW_PX), UiTransform::default(), YouArrow)).with_children(|a| {
                a.spawn((Text::new(Icon::Navigation.glyph().to_string()), icon, TextColor(YOU), TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.9) }));
            });
            let font = TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(12.0), ..default() };
            map.spawn((abs(half - 7.0, 1.0, 14.0, 14.0), NorthMark)).with_children(|n| {
                n.spawn((Text::new("N"), font, TextColor(Color::srgb(1.0, 0.55, 0.5)), pixel_shadow()));
            });
        });
}

/// Reads this frame's rows of the pass, starting a pass when one is due and painting the picture
/// when one is done.
#[allow(clippy::too_many_arguments)]
fn read_ground(
    w: Res<WorldClient>,
    out: Res<Outdoors>,
    settings: Res<InputSettings>,
    blocks: Res<Blocks>,
    plants: Option<Res<crate::plants::Plants>>,
    time: Res<Time<Real>>,
    mut state: ResMut<MapState>,
    mut images: ResMut<Assets<Image>>,
) {
    if settings.minimap == Minimap::Off || !w.active() || !w.ready || w.watch || out.style == Style::Limbo {
        state.pass = None;
        return;
    }
    let Some(pal) = blocks.palette.as_ref() else { return };
    let now = time.elapsed_secs_f64();
    let size = w.block_size();
    let view = view_m(settings.minimap_zoom);
    let k = blocks_per_texel(size, view);
    let feet = w.feet().map(|v| v.floor() as i32);
    if state.pass.as_ref().is_some_and(|p| p.world != w.world) {
        state.pass = None;
    }
    if state.pass.is_none() {
        let due = match &state.drawn {
            None => true,
            Some((d, world)) => {
                let centre = [d.origin[0] + d.k * TEXELS as i32 / 2, d.origin[1] + d.k * TEXELS as i32 / 2];
                let moved = ((feet[0] - centre[0]) as f32).hypot((feet[2] - centre[1]) as f32) * size;
                *world != w.world || d.k != k || moved >= MOVE_M * view / VIEW_M || now - state.started >= EVERY_S
            }
        };
        if !due {
            return;
        }
        let half = k * TEXELS as i32 / 2;
        let centre = [feet[0].div_euclid(k) * k, feet[2].div_euclid(k) * k];
        let b = w.view.confirmed.bounds;
        let blocks_of = |m: f32| (m / size).round() as i32;
        state.pass = Some(Pass {
            origin: [centre[0] - half, centre[1] - half],
            k,
            floor: (feet[1] - blocks_of(BELOW_M)).max(b.lo[1]),
            ceil: (feet[1] + blocks_of(ABOVE_M)).min(b.hi[1] - 1),
            feet: feet[1],
            world: w.world.clone(),
            row: 0,
            tops: Vec::with_capacity(TEXELS * TEXELS),
        });
        state.started = now;
    }
    let Some(p) = state.pass.as_mut() else { return };
    let world = &w.view.confirmed;
    let end = (p.row + ROWS_PER_FRAME).min(TEXELS);
    for r in p.row..end {
        let z = p.origin[1] + r as i32 * p.k + p.k / 2;
        for c in 0..TEXELS {
            let x = p.origin[0] + c as i32 * p.k + p.k / 2;
            p.tops.push(column_top(world, x, z, p.floor, p.ceil));
        }
    }
    p.row = end;
    if p.row < TEXELS {
        return;
    }
    let Some(p) = state.pass.take() else { return };
    // the colours are the local palette's, moved to the server's ids, as the far field's are;
    // made again only when the blocks or the world change
    let names = w.block_span();
    let key: ColourKey = (pal.defs.len(), names, w.world.clone(), blocks.generation);
    if state.colours.as_ref().is_none_or(|(k, _)| *k != key) {
        let local = block_colours_from(pal, &blocks.sources);
        let mut table = vec![[0.0f32; 4]; 2 * (usize::from(names) + 1)];
        for s in 1..=names {
            let l = usize::from(w.local_id(s));
            table[2 * usize::from(s)] = local.get(2 * l).copied().unwrap_or([0.0; 4]);
        }
        state.colours = Some((key, table));
    }
    let colours = state.colours.as_ref().map(|(_, c)| c.as_slice()).unwrap_or(&[]);
    let mut bytes = paint(&p.tops, TEXELS, colours, size, p.feet);
    // grown trees are drawn by the client, not stored as blocks: their crowns go on top
    if let Some(plants) = plants.as_deref() {
        let near = |r: &[i32; 3]| r[1] >= p.floor && r[1] <= p.ceil;
        crowns(&mut bytes, TEXELS, p.origin, p.k, CROWN_M / (p.k as f32 * size), plants.roots().filter(near));
    }
    if let Some(mut img) = images.get_mut(&state.image) {
        img.data = Some(bytes);
    }
    state.drawn = Some((Drawn { origin: p.origin, k: p.k }, p.world));
}

/// A marker to draw this frame: where (pixels from the centre), its colour, size, and whether it
/// is a waypoint's diamond (hollow until found).
struct Mark {
    at: [f32; 2],
    colour: Color,
    px: f32,
    diamond: bool,
    hollow: bool,
}

/// The marks for the quests still under way that point somewhere: a gold diamond each, drawn where
/// the step's marker is, or pinned to the edge (as a found waypoint is) when it is off the map. A
/// finished quest and a step with no marker get none, and at most [`QUEST_MARKS`] are drawn. `feet` is where you are and `size` a block's
/// metres, as in [`marks`].
fn quest_marks(quests: &[vox_core::wire::QuestView], feet: [f32; 3], size: f32, turn: f32, view: f32) -> Vec<Mark> {
    quests
        .iter()
        .filter(|q| !q.done)
        .filter_map(|q| q.marker)
        .take(QUEST_MARKS)
        .map(|at| {
            let rel = [(at[0] - feet[0]) * size, (at[2] - feet[2]) * size];
            let (p, _) = pin(on_map(rel, turn, view), WAY_PX / 2.0 + 1.0);
            Mark { at: p, colour: QUEST, px: WAY_PX + 1.0, diamond: true, hollow: false }
        })
        .collect()
}

/// What the markers show: waypoints first (found ones out of view pinned to the edge, nearest
/// first), then quest steps (gold diamonds), then the world's characters, then the players, who are drawn on top.
fn marks(w: &WorldClient, e: &WorldEntities, agents: &AgentViews, turn: f32, view: f32) -> Vec<Mark> {
    let size = w.block_size();
    let feet = w.feet();
    let rel = |at: [f32; 3]| [(at[0] - feet[0]) * size, (at[2] - feet[2]) * size];
    let mut out = Vec::new();
    let mut pinned: Vec<(f32, [f32; 2])> = Vec::new();
    for (at, found) in w.map_waypoints(e) {
        let r = rel(at);
        let (p, edge) = pin(on_map(r, turn, view), WAY_PX / 2.0 + 1.0);
        if edge {
            if found {
                pinned.push((r[0].hypot(r[1]), p));
            }
        } else {
            out.push(Mark { at: p, colour: WAYPOINT, px: WAY_PX, diamond: true, hollow: !found });
        }
    }
    pinned.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.extend(pinned.into_iter().take(PINNED).map(|(_, p)| Mark { at: p, colour: WAYPOINT.with_alpha(0.7), px: WAY_PX - 2.0, diamond: true, hollow: false }));
    out.extend(quest_marks(&agents.quests, feet, size, turn, view));
    let inside = |at: [f32; 3]| {
        let (p, edge) = pin(on_map(rel(at), turn, view), DOT_PX / 2.0);
        (!edge).then_some(p)
    };
    out.extend(agents.drawn_blocks(size).into_iter().filter_map(|(_, at)| inside(at)).map(|p| Mark { at: p, colour: CHARACTER, px: DOT_PX - 1.0, diamond: false, hollow: false }));
    out.extend(w.others_at().into_iter().filter_map(|(_, at)| inside(at.to_array())).map(|p| Mark { at: p, colour: PLAYER, px: DOT_PX, diamond: false, hollow: false }));
    out
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    w: Res<WorldClient>,
    out: Res<Outdoors>,
    mode: Res<UiMode>,
    settings: Res<InputSettings>,
    e: Res<WorldEntities>,
    agents: Res<AgentViews>,
    state: Res<MapState>,
    mut root: Query<&mut Node, (With<MapRoot>, Without<MapPicture>, Without<Marker>, Without<NorthMark>)>,
    mut turner: Query<&mut UiTransform, (With<MapTurner>, Without<YouArrow>, Without<Marker>)>,
    mut picture: Query<(&mut Node, &mut Visibility), (With<MapPicture>, Without<MapRoot>, Without<Marker>, Without<NorthMark>)>,
    mut arrow: Query<&mut UiTransform, (With<YouArrow>, Without<MapTurner>, Without<Marker>)>,
    mut north: Query<&mut Node, (With<NorthMark>, Without<MapPicture>, Without<Marker>)>,
    mut markers: Query<(&mut Node, &mut BackgroundColor, &mut BorderColor, &mut UiTransform, &mut Visibility), (With<Marker>, Without<MapRoot>, Without<MapPicture>, Without<MapTurner>, Without<YouArrow>, Without<NorthMark>)>,
) {
    let on = settings.minimap != Minimap::Off && w.active() && w.ready && !w.watch && *mode == UiMode::Game && out.style != Style::Limbo;
    for mut node in &mut root {
        let want = if on { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    if !on {
        return;
    }
    let turn = map_turn(settings.minimap, w.cam_yaw);
    for mut t in &mut turner {
        let rot = Rot2::radians(turn);
        if t.rotation != rot {
            t.rotation = rot;
        }
    }
    for mut t in &mut arrow {
        let rot = Rot2::radians(arrow_turn(settings.minimap, w.cam_yaw));
        if t.rotation != rot {
            t.rotation = rot;
        }
    }
    let half = SIDE_PX / 2.0;
    // the "N" rides the edge, where north is
    let view = view_m(settings.minimap_zoom);
    let n = on_map([0.0, -view], turn, view);
    let (n, _) = pin(n, 8.0);
    for mut node in &mut north {
        node.left = Val::Px(half + n[0] - 7.0);
        node.top = Val::Px(half + n[1] - 7.0);
    }
    // the picture, slid by how far you are from where it was read
    let drawn = state.drawn.as_ref().filter(|(_, world)| *world == w.world).map(|(d, _)| *d);
    for (mut node, mut v) in &mut picture {
        v.set_if_neq(if drawn.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(d) = drawn {
            let size = w.block_size();
            let centre = [d.origin[0] as f32 + (d.k * TEXELS as i32) as f32 / 2.0, d.origin[1] as f32 + (d.k * TEXELS as i32) as f32 / 2.0];
            let feet = w.feet();
            let px = SIDE_PX / view;
            // the picture is a metre a texel only when a texel is a metre; scale for any other
            let scale = d.k as f32 * size;
            let side = TEXELS as f32 * px * scale;
            let big = TEXELS as f32 * SIDE_PX / VIEW_M;
            node.width = Val::Px(side);
            node.height = Val::Px(side);
            node.left = Val::Px(big / 2.0 - side / 2.0 + (centre[0] - feet[0]) * size * px);
            node.top = Val::Px(big / 2.0 - side / 2.0 + (centre[1] - feet[2]) * size * px);
        }
    }
    let list = marks(&w, &e, &agents, turn, view);
    let mut list = list.into_iter();
    for (mut node, mut bg, mut border, mut t, mut v) in &mut markers {
        let Some(m) = list.next() else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        v.set_if_neq(Visibility::Inherited);
        node.left = Val::Px(half + m.at[0] - m.px / 2.0);
        node.top = Val::Px(half + m.at[1] - m.px / 2.0);
        node.width = Val::Px(m.px);
        node.height = Val::Px(m.px);
        node.border = UiRect::all(Val::Px(if m.hollow { 1.5 } else { 1.0 }));
        node.border_radius = if m.diamond { BorderRadius::all(Val::Px(1.0)) } else { BorderRadius::all(Val::Percent(50.0)) };
        bg.set_if_neq(BackgroundColor(if m.hollow { Color::NONE } else { m.colour }));
        *border = BorderColor::all(if m.hollow { m.colour } else { Color::srgba(0.0, 0.0, 0.0, 0.75) });
        let rot = Rot2::radians(if m.diamond { std::f32::consts::FRAC_PI_4 } else { 0.0 });
        if t.rotation != rot {
            t.rotation = rot;
        }
    }
}

/// The minimap, under the sky glyphs. Added by [`crate::hud::HudPlugin`].
pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapState>().add_systems(Startup, spawn).add_systems(Update, (read_ground, draw).chain());
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use vox_core::world::Bounds;

    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn the_saved_names_round_trip_and_an_unknown_one_is_north_up() {
        for m in [Minimap::North, Minimap::Turn, Minimap::Off] {
            assert_eq!(Minimap::from_name(m.name()), m);
            assert_eq!(serde_json::to_value(m).ok().and_then(|v| v.as_str().map(String::from)).as_deref(), Some(m.name()));
        }
        assert_eq!(Minimap::from_name("sideways"), Minimap::North);
    }

    #[test]
    fn a_texel_is_a_metre_of_blocks() {
        assert_eq!(blocks_per_texel(0.25, VIEW_M), 4);
        assert_eq!(blocks_per_texel(1.0, VIEW_M), 1);
        assert_eq!(blocks_per_texel(2.0, VIEW_M), 1, "never less than one block");
        assert_eq!(blocks_per_texel(0.0, VIEW_M), 4, "a size not given is the quarter-metre block");
        assert_eq!(blocks_per_texel(0.25, 48.0), 2, "zoomed in, half a metre");
        assert_eq!(blocks_per_texel(0.25, 192.0), 8, "zoomed out, two metres");
        assert_eq!(view_m(0), 48.0);
        assert_eq!(view_m(9), VIEW_M);
    }

    #[test]
    fn a_column_finds_its_top_across_chunks_and_skips_empty_ones() {
        let mut w = World::new(Bounds { lo: [-64, -64, -64], hi: [64, 128, 64] }, 6);
        w.set([3, -5, 4], 2);
        w.set([3, 40, 4], 5); // a block in a higher chunk, over the ground
        w.set([7, 0, 7], 3);
        w.set([7, 0, 7], 0); // put and taken away: an empty chunk
        assert_eq!(column_top(&w, 3, 4, -64, 100), Some((40, 5)));
        assert_eq!(column_top(&w, 3, 4, -64, 39), Some((-5, 2)), "under the ceiling it is the lower one");
        assert_eq!(column_top(&w, 3, 4, -4, 39), None, "above the floor there is nothing");
        assert_eq!(column_top(&w, 7, 7, -64, 100), None);
        assert_eq!(column_top(&w, 50, 50, -64, 100), None, "chunks never sent are nothing");
    }

    #[test]
    fn higher_ground_to_the_south_east_is_lit_and_deep_ground_is_dark() {
        assert!(shade(1.0, 0.0) > 1.0, "a rise faces the light");
        assert!(shade(-1.0, 0.0) < 1.0);
        assert_eq!(shade(0.0, 0.0), 1.0);
        assert!(shade(0.0, 30.0) < shade(0.0, 5.0));
        assert!(shade(100.0, 0.0) <= 1.45 && shade(-100.0, 1000.0) > 0.3, "both are bounded");
    }

    #[test]
    fn the_paint_colours_each_top_and_leaves_the_unknown_clear() {
        let mut colours = vec![[0.0f32; 4]; 8];
        colours[2] = [1.0, 0.0, 0.0, 0.0]; // id 1's top: red
        let tops = vec![Some((10, 1)), None, None, Some((10, 2))];
        let px = paint(&tops, 2, &colours, 0.25, 10);
        assert_eq!(px.len(), 16);
        assert_eq!(&px[0..4], &[255, 0, 0, 255]);
        assert_eq!(&px[4..8], &UNKNOWN);
        assert_eq!(px[15], 255, "a block with no colour is still drawn");
        assert!(px[12] > 0 && px[12] == px[13], "as a grey");
    }

    #[test]
    fn north_is_up_and_east_is_right_until_the_map_turns() {
        let k = SIDE_PX / VIEW_M;
        assert!(close(on_map([0.0, -10.0], 0.0, VIEW_M), [0.0, -10.0 * k]), "north is up");
        assert!(close(on_map([10.0, 0.0], 0.0, VIEW_M), [10.0 * k, 0.0]), "east is right");
        // looking west (yaw a quarter turn left), the map turns a quarter clockwise: west is up
        let turn = map_turn(Minimap::Turn, FRAC_PI_2);
        assert!(close(on_map([-10.0, 0.0], turn, VIEW_M), [0.0, -10.0 * k]), "west is up");
        assert!(close(on_map([0.0, -10.0], turn, VIEW_M), [10.0 * k, 0.0]), "and north is right");
        assert_eq!(map_turn(Minimap::North, FRAC_PI_2), 0.0);
    }

    #[test]
    fn crowns_are_drawn_round_roots_in_the_picture_and_clipped_at_its_edge() {
        let mut px = vec![0u8; 8 * 8 * 4];
        crowns(&mut px, 8, [0, 0], 4, 1.5, [[8, 0, 8], [-100, 0, 0], [28, 0, 0]].into_iter());
        let at = |x: usize, z: usize| px[(z * 8 + x) * 4 + 3];
        assert_eq!(at(2, 2), 255, "the root's texel");
        assert_eq!(at(3, 2), 255, "and its neighbour");
        assert_eq!(at(5, 5), 0, "not past the radius");
        assert_eq!(at(7, 0), 255, "a root at the edge is drawn up to it, no further");
    }

    #[test]
    fn a_waypoint_in_view_is_on_the_map_and_one_far_off_is_not() {
        let mut s = InputSettings::default();
        assert!(on_minimap(&s, 0.0, [10.0, -10.0]));
        assert!(!on_minimap(&s, 0.0, [0.0, -200.0]));
        s.minimap_zoom = 2;
        assert!(on_minimap(&s, 0.0, [0.0, -80.0]), "zoomed out it is");
        s.minimap = Minimap::Off;
        assert!(!on_minimap(&s, 0.0, [1.0, 1.0]), "no map, nothing is on it");
    }

    #[test]
    fn the_arrow_turns_only_when_north_is_up() {
        assert_eq!(arrow_turn(Minimap::Turn, 1.0), 0.0);
        // looking west the arrow points left: a quarter turn anticlockwise
        assert!((arrow_turn(Minimap::North, FRAC_PI_2) + FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn a_point_past_the_edge_is_pinned_to_it_on_the_same_bearing() {
        let half = SIDE_PX / 2.0;
        assert_eq!(pin([10.0, -5.0], 4.0), ([10.0, -5.0], false));
        let (p, edge) = pin([0.0, -1000.0], 4.0);
        assert!(edge && close(p, [0.0, -(half - 4.0)]));
        let (p, _) = pin([400.0, 200.0], 0.0);
        assert!(close(p, [half, half / 2.0]), "the bearing is kept");
    }

    fn quest(marker: Option<[f32; 3]>, done: bool) -> vox_core::wire::QuestView {
        vox_core::wire::QuestView { id: "q".into(), title: "Q".into(), step_id: "s".into(), step: 0, steps: 1, text: "t".into(), have: 0, need: 0, done, marker }
    }

    #[test]
    fn journal_quest_marks_are_gold_diamonds_inside_the_map() {
        let k = SIDE_PX / VIEW_M;
        // 10 m east and 20 m north of your feet, at a metre a block
        let m = quest_marks(&[quest(Some([10.0, 0.0, -20.0]), false)], [0.0; 3], 1.0, 0.0, VIEW_M);
        assert_eq!(m.len(), 1);
        assert!(m[0].diamond && !m[0].hollow);
        assert_eq!(m[0].colour, QUEST);
        assert!(close(m[0].at, [10.0 * k, -20.0 * k]));
        assert!(QUEST != CHARACTER && QUEST != WAYPOINT, "a colour of its own");
    }

    #[test]
    fn journal_quest_marks_far_off_are_pinned_to_the_edge_on_their_bearing() {
        let half = SIDE_PX / 2.0 - (WAY_PX / 2.0 + 1.0);
        let m = quest_marks(&[quest(Some([0.0, 0.0, -1000.0]), false)], [0.0; 3], 1.0, 0.0, VIEW_M);
        assert_eq!(m.len(), 1);
        assert!(close(m[0].at, [0.0, -half]), "north, at the edge");
    }

    #[test]
    fn journal_quest_marks_are_capped() {
        let list: Vec<_> = (0..10).map(|i| quest(Some([i as f32, 0.0, 0.0]), false)).collect();
        assert_eq!(quest_marks(&list, [0.0; 3], 1.0, 0.0, VIEW_M).len(), QUEST_MARKS);
    }

    #[test]
    fn journal_quest_marks_skip_done_quests_and_steps_with_no_marker() {
        let list = [quest(None, false), quest(Some([1.0, 0.0, 1.0]), true)];
        assert!(quest_marks(&list, [0.0; 3], 1.0, 0.0, VIEW_M).is_empty());
        assert!(quest_marks(&[], [0.0; 3], 1.0, 0.0, VIEW_M).is_empty());
    }
}
