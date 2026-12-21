//! The pixel HUD: the hotbar (nine quick blocks at bottom centre, the picked one lit, its name
//! above it for a moment when it changes), a row of button hints for the device in use, and the
//! voice corner. Blocks are picked from the hotbar with the number keys, the mouse wheel or the
//! left bumper; the block wheel ([`crate::wheel`]) is off for now.
//!
//! Add [`HudPlugin`] to draw it; without it, [`crate::client::hud`] keeps showing the quick blocks
//! as text (the streaming app does that).

use std::collections::HashMap;

use bevy::prelude::*;
use vox_core::wire::VOICE_PARTY;

use crate::{
    blocks::Blocks,
    client::{CamMode, WorldClient},
    icons::Icon,
    materials::MaterialIndex,
    voice::plugin::{VoiceSettings, VoiceState},
    input::{
        Action, ActiveDevice, Actions, UiMode,
        devices::{Device, key_cap},
        hints::{Hint, HintStyle, hint_node, spawn_cap},
    },
};

/// Present when the pixel HUD draws the hotbar (the status text then moves top left).
#[derive(Resource, Default)]
pub struct PixelHud;

pub const SLOT: f32 = 52.0;
pub const FRAME: Color = Color::srgba(0.05, 0.06, 0.09, 0.62);
pub const PICKED: Color = Color::srgb(0.98, 0.98, 1.0);
pub const EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
/// The hotbar's width: nine slots and eight gaps of 4 px (the bar's `column_gap`). The hearts'
/// box is this wide, so the hearts start at the hotbar's left edge.
const HOTBAR_WIDTH: f32 = SLOT * 9.0 + 4.0 * 8.0;

/// Whether this screen is a handheld's: Steam sets `SteamDeck=1` on the Steam Deck, and a window
/// of 1280x800 or less is treated the same, so the small screen gets the same HUD either way.
/// `SteamOS=1` alone is not enough (other machines run SteamOS too), so it is not used here.
pub fn deck_like(env_steam_deck: Option<&str>, env_steam_os: Option<&str>, size: (u32, u32)) -> bool {
    let _ = env_steam_os;
    env_steam_deck == Some("1") || (size.0 <= 1280 && size.1 <= 800)
}

/// The UI scale ([`bevy::ui::UiScale`]) for a window: the HUD and menus are drawn in fixed pixel
/// sizes, which read small on a 1280x800 handheld, so they grow by a quarter there. Windows of
/// 900 pixels high or more keep 1.0.
pub fn ui_scale_for(deck: bool, logical_height: f32) -> f32 {
    if deck && logical_height < 900.0 { 1.25 } else { 1.0 }
}

#[derive(Component)]
struct HotbarRoot;
#[derive(Component)]
struct HotbarSlot(usize);
#[derive(Component)]
struct HotbarIcon(usize);
#[derive(Component)]
struct HotbarName;
#[derive(Component)]
struct HintRow;
/// The hints row for the view from above with the mouse (its clicks do other things there).
#[derive(Component)]
struct HintRowAbove;
#[derive(Component)]
struct RespawnRoot;
#[derive(Component)]
struct RespawnWait;
#[derive(Component)]
struct RespawnReady;
#[derive(Component)]
struct RespawnAuto;
/// The row of hearts above the hotbar; its `UiTransform` is the shake.
#[derive(Component)]
struct HeartsRow;
/// One of the ten hearts, by its index from the left.
#[derive(Component)]
struct HeartIcon(usize);
/// The number beside the hearts ("14 / 20").
#[derive(Component)]
struct HeartsNumber;
/// The low-health mark, shown while [`is_low`].
#[derive(Component)]
struct HeartsLow;

/// How a hotbar slot is drawn: its fill, and the padding round its picture (the picked slot's
/// picture is a little larger). Neither the bar nor its slots have a border: the picked slot is
/// told apart by its lighter fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotLook {
    pub background: Color,
    pub padding: f32,
}

/// The look of one slot: dark and see-through, or lighter and a touch less see-through when picked.
pub fn slot_look(picked: bool) -> SlotLook {
    if picked {
        SlotLook { background: Color::srgba(1.0, 1.0, 1.0, 0.32), padding: 4.0 }
    } else {
        SlotLook { background: Color::srgba(0.0, 0.0, 0.0, 0.35), padding: 6.0 }
    }
}

/// Seconds after a respawn is asked for before Jump asks again: holding the button sends one.
const RESPAWN_GAP: f64 = 2.0;

/// The file a face's picture is drawn from, and the colour it is drawn in. A face that names a
/// material shows that material's colour map, a variant's being its base's, tinted as the block
/// shader tints it; a legacy tile (glass, water, fire) shows its tile, untinted.
pub fn picture_for(materials: &MaterialIndex, side: &str) -> (String, Color) {
    match materials.photo(side) {
        Some((photo, [r, g, b])) => (format!("blocks/materials/{photo}.colour.png"), Color::linear_rgb(r, g, b)),
        None => (format!("blocks/tiles/{side}.png"), Color::WHITE),
    }
}

/// Block pictures by world block id: the block's side tile, and the tint it is drawn in. They are
/// forgotten when the blocks are rebuilt (`Blocks::generation`), as the same id can be another
/// block in the next world.
#[derive(Resource, Default)]
pub struct BlockIcons {
    pictures: HashMap<u16, (Handle<Image>, Color)>,
    generation: u32,
}

impl BlockIcons {
    /// Forgets every picture when the blocks were rebuilt.
    fn follow(&mut self, generation: u32) {
        if self.generation != generation {
            self.pictures.clear();
            self.generation = generation;
        }
    }

    /// The picture and its tint for world block `id`, loading it the first time. A material's is
    /// its colour map (see [`picture_for`]); a base tile is an asset file; a pack's
    /// (`<pack>:<tile>`) is read from the pack's folder through `Blocks::sources`, and an
    /// unreadable one shows the missing block's tile.
    pub fn get(&mut self, id: u16, w: &WorldClient, blocks: &Blocks, assets: &AssetServer) -> Option<(Handle<Image>, Color)> {
        self.follow(blocks.generation);
        if let Some(p) = self.pictures.get(&id) {
            return Some(p.clone());
        }
        let pal = blocks.palette.as_ref()?;
        let def = pal.id(w.block_name(id)).and_then(|local| pal.def(local))?;
        let tile = def.side();
        let (h, tint): (Handle<Image>, Color) = if tile.contains(':') || tile == crate::blocks::MISSING_TILE {
            (assets.add(crate::blocks::tile_icon(&blocks.sources.load(tile).ok()?)), Color::WHITE)
        } else {
            let (path, tint) = picture_for(&blocks.materials, tile);
            (assets.load(path), tint)
        };
        self.pictures.insert(id, (h.clone(), tint));
        Some((h, tint))
    }
}

/// What is in your hand, as the HUD shows it: a block (by id) or a prop (by name). A prop in hand
/// takes no hotbar slot, so no slot is lit then.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hand {
    Block(u16),
    Prop(String),
}

/// What the HUD showed last, so the name only shows on change.
#[derive(Default)]
struct Shown {
    hand: Option<Hand>,
    name_until: f64,
    hints_until: f64,
    device: Option<u32>,
    /// a menu was open last frame: closing it shows the hints again for a moment
    in_menu: bool,
}

/// How long the controls bar shows at the start of play, after switching device, and after a
/// menu closes, in seconds. Then it hides, so the middle of the screen stays clear.
const HINTS_FIRST_S: f64 = 8.0;
const HINTS_AGAIN_S: f64 = 5.0;

/// The hearts row's height in pixels. Fixed, not left to its contents, because the row holds the
/// 22 px low-health icon (hidden, but it keeps its room) whose line is 1.2 times its size; the
/// ability bar (`combat_hud::BAR_BOTTOM`) counts this number when it clears the stack.
pub(crate) const HEARTS_ROW_H: f32 = 27.0;

/// The mouse hints of the view from above: left click walks, right click places, Shift and right
/// click removes, the wheel zooms.
const ABOVE_HINTS: [(&str, &str); 4] = [("LMB", "Walk"), ("RMB", "Place"), ("Shift+RMB", "Remove"), ("Wheel", "Zoom")];

/// Which hints row shows, as (the usual row, the from-above row). Only the keyboard and mouse
/// read the pointer from above; a gamepad has its own buttons there, so it keeps the usual row.
fn hint_rows(on: bool, cam: CamMode, device: Device) -> (bool, bool) {
    let above = cam == CamMode::Diablo && device == Device::KeyboardMouse;
    (on && !above, on && above)
}

fn spawn(mut commands: Commands, style: Res<HintStyle>, hearts: Res<crate::heart_art::HeartImages>) {
    let font = |px: f32| TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    let bold = |px: f32| TextFont { font: style.bold.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    let title = |px: f32| TextFont { font: style.title.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    let icon = |px: f32| TextFont { font: style.icons.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    // in Limbo, centred: when you may respawn, then the button to do it (`respawn_prompt` shows
    // it only there, while playing)
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(38.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(8.0),
                ..default()
            },
            Pickable::IGNORE,
            RespawnRoot,
            Visibility::Hidden,
        ))
        .with_children(|prompt| {
            prompt.spawn((Text::new(""), font(18.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow(), RespawnWait));
            prompt
                .spawn((
                    Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)), border_radius: BorderRadius::all(Val::Px(6.0)), ..hint_node() },
                    BackgroundColor(FRAME),
                    Visibility::Hidden,
                    RespawnReady,
                ))
                .with_children(|row| {
                    row.spawn((Text::new("Press"), font(18.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow()));
                    row.spawn((hint_node(), Hint::button(Action::Jump)));
                    row.spawn((Text::new(""), font(18.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow(), RespawnAuto));
                });
        });
    // bottom centre: the hints, then the name of what is in your hand, then the hotbar
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(14.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(8.0),
                ..default()
            },
            Pickable::IGNORE,
            HotbarRoot,
            Visibility::Hidden,
        ))
        .with_children(|col| {
            // the block wheel's hint is left out while the wheel is off
            let mut actions = vec![Action::Break, Action::Place];
            if crate::wheel::BLOCK_WHEEL {
                actions.push(Action::QuickWheel);
            }
            actions.extend([Action::BuildMode, Action::EmoteWheel, Action::Inventory, Action::Menu]);
            col.spawn((hint_node_row(), BackgroundColor(FRAME), HintRow, Visibility::Hidden)).with_children(|row| {
                for a in actions {
                    row.spawn((hint_node(), Hint::new(a)));
                }
            });
            // from above with the mouse: the clicks and the wheel mean something else there
            // (`client::controls`), so the caps are written out; the view key follows its binding
            col.spawn((hint_node_row(), BackgroundColor(FRAME), HintRow, HintRowAbove, Visibility::Hidden)).with_children(|row| {
                for (cap, label) in ABOVE_HINTS {
                    row.spawn(hint_node()).with_children(|h| {
                        spawn_cap(h, key_cap(cap), &style, 22.0);
                        h.spawn((
                            Text::new(label),
                            TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(16.0), ..default() },
                            TextColor(Color::srgb(0.96, 0.96, 0.98)),
                            crate::input::hints::pixel_shadow(),
                        ));
                    });
                }
                for a in [Action::View, Action::Inventory, Action::Menu] {
                    row.spawn((hint_node(), Hint::new(a)));
                }
            });
            col.spawn((Text::new(""), title(32.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow(), HotbarName));
            // the hearts, hidden until the world sends a health (`health_row`); they sit above the
            // hotbar's left edge
            col.spawn((
                Node { width: Val::Px(HOTBAR_WIDTH), height: Val::Px(HEARTS_ROW_H), flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(2.0), ..default() },
                UiTransform::default(),
                Visibility::Hidden,
                HeartsRow,
            ))
            .with_children(|row| {
                // pixel-art hearts (`crate::heart_art`), drawn at whole screen pixels
                let size = |n: usize| Val::Px(n as f32 * crate::heart_art::SCALE);
                for i in 0..10 {
                    row.spawn((
                        ImageNode::new(hearts.0[0].clone()),
                        Node { width: size(crate::heart_art::WIDE), height: size(crate::heart_art::HIGH), ..default() },
                        HeartIcon(i),
                    ));
                }
                row.spawn((Text::new(""), font(18.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow(), HeartsNumber, Node { margin: UiRect::left(Val::Px(8.0)), ..default() }));
                row.spawn((Text::new(Icon::CardioLoad.glyph().to_string()), icon(22.0), TextColor(LOW_MARK), crate::input::hints::pixel_shadow(), HeartsLow, Node { margin: UiRect::left(Val::Px(6.0)), ..default() }, Visibility::Hidden));
            });
            col.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(4.0), ..default() }).with_children(|bar| {
                for i in 0..9 {
                    bar.spawn((
                        Node {
                            width: Val::Px(SLOT),
                            height: Val::Px(SLOT),
                            padding: UiRect::all(Val::Px(slot_look(false).padding)),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(slot_look(false).background),
                        HotbarSlot(i),
                    ))
                    .with_children(|slot| {
                        slot.spawn((
                            ImageNode::default(),
                            Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                            Visibility::Hidden,
                            HotbarIcon(i),
                        ));
                        slot.spawn((
                            Text::new(format!("{}", i + 1)),
                            bold(12.0),
                            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
                            crate::input::hints::pixel_shadow(),
                            Node { position_type: PositionType::Absolute, top: Val::Px(2.0), left: Val::Px(3.0), ..default() },
                        ));
                    });
                }
            });
        });
}

fn hint_node_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        column_gap: Val::Px(16.0),
        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
        border_radius: BorderRadius::all(Val::Px(6.0)),
        ..default()
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    idle: Res<HudIdle>,
    active: Res<ActiveDevice>,
    blocks: Res<Blocks>,
    assets: Res<AssetServer>,
    mut icons: ResMut<BlockIcons>,
    mut shown: Local<Shown>,
    mut root: Query<&mut Visibility, (With<HotbarRoot>, Without<HotbarIcon>, Without<HintRow>)>,
    mut rows: Query<(&mut Visibility, &mut Node, Has<HintRowAbove>), (With<HintRow>, Without<HotbarIcon>, Without<HotbarRoot>)>,
    mut slots: Query<(&HotbarSlot, &mut Node, &mut BackgroundColor), Without<HintRow>>,
    mut pics: Query<(&HotbarIcon, &mut ImageNode, &mut Visibility), (Without<HotbarRoot>, Without<HintRow>)>,
    mut names: Query<&mut Text, With<HotbarName>>,
    combat: Option<Res<crate::combat::ClientCombat>>,
) {
    let playing = w.active() && w.ready && !w.watch;
    let want = if playing && *mode == UiMode::Game && !idle.hidden { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut root {
        if *v != want {
            *v = want;
        }
    }
    if !playing {
        return;
    }
    let now = w.now();
    // a blueprint in hand shows by name, as a prop does
    let hand = match (&w.hand_prop, &w.hand_print) {
        (Some(p), _) => Some(Hand::Prop(p.name.clone())),
        (None, Some(b)) => Some(Hand::Prop(format!("Blueprint: {}", pretty(&b.name)))),
        (None, None) => w.hotbar().get(w.slot).map(|b| Hand::Block(*b)),
    };
    let picked = if matches!(hand, Some(Hand::Prop(_))) { None } else { Some(w.slot) };
    // the slots are looked at every frame and written only where they differ: a picture is
    // missing until the block palette has loaded, and then it appears without a change of bar
    for (s, mut node, mut bg) in &mut slots {
        let look = slot_look(Some(s.0) == picked);
        if bg.0 != look.background {
            bg.0 = look.background;
        }
        let pad = UiRect::all(Val::Px(look.padding));
        if node.padding != pad {
            node.padding = pad;
        }
    }
    for (i, mut img, mut v) in &mut pics {
        match w.hotbar().get(i.0).and_then(|id| icons.get(*id, &w, &blocks, &assets)) {
            Some((h, tint)) => {
                if img.image != h {
                    img.image = h;
                }
                if img.color != tint {
                    img.color = tint;
                }
                if *v != Visibility::Inherited {
                    *v = Visibility::Inherited;
                }
            }
            None => {
                if *v != Visibility::Hidden {
                    *v = Visibility::Hidden;
                }
            }
        }
    }
    if hand != shown.hand {
        shown.name_until = now + 2.0;
        shown.hand = hand.clone();
    }
    // its name for a moment after it changes
    let name = match &hand {
        Some(_) if now >= shown.name_until => String::new(),
        Some(Hand::Block(b)) => pretty(w.block_name(*b)),
        Some(Hand::Prop(n)) => n.clone(),
        None => String::new(),
    };
    for mut t in &mut names {
        if t.0 != name {
            t.0 = name.clone();
        }
    }
    // hints for the first few seconds, and again for a moment after switching device or
    // closing a menu
    if shown.device != Some(active.generation) {
        let first = shown.device.is_none();
        shown.device = Some(active.generation);
        shown.hints_until = now + if first { HINTS_FIRST_S } else { HINTS_AGAIN_S };
    }
    let in_menu = *mode != UiMode::Game;
    if shown.in_menu && !in_menu {
        shown.hints_until = shown.hints_until.max(now + HINTS_AGAIN_S);
    }
    shown.in_menu = in_menu;
    // the rows' words are for walking and building; in combat mode the buttons do other things
    let combat_on = combat.is_some_and(|c| c.on);
    let (usual, above) = hint_rows(now < shown.hints_until && !combat_on, w.cam_mode, active.device);
    for (mut v, mut node, is_above) in &mut rows {
        let on = if is_above { above } else { usual };
        let want = if on { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
        // a hidden row still takes its place in the column; the row not in use is taken out of
        // the layout, so the other one sits where the single row used to
        let display = if on { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

/// The Limbo prompt before the wait is up: seconds left, rounded up (so it reads 5 at the first
/// moment and 1 in the last second).
pub fn respawn_wait_text(secs_left: f64) -> String {
    format!("Respawning possible in {} s", secs_left.ceil().max(0.0) as u64)
}

/// The rest of the Limbo prompt once the wait is up, after the button: when the respawn is
/// automatic.
pub fn respawn_auto_text(secs_left: f64) -> String {
    format!("to respawn (automatic in {} s)", secs_left.ceil().max(0.0) as u64)
}

/// The Limbo prompt: while you wait, when you may respawn; after the wait, the button and the
/// time until the respawn is automatic. Hidden outside a Limbo.
fn respawn_prompt(
    w: Res<WorldClient>,
    mut root: Query<&mut Visibility, (With<RespawnRoot>, Without<RespawnReady>)>,
    mut ready: Query<&mut Visibility, With<RespawnReady>>,
    mut wait: Query<&mut Text, (With<RespawnWait>, Without<RespawnAuto>)>,
    mut auto: Query<&mut Text, (With<RespawnAuto>, Without<RespawnWait>)>,
) {
    let now = w.now();
    let playing = w.active() && w.ready && !w.watch;
    let limbo = w.limbo.filter(|_| playing);
    let (wait_text, auto_text) = match limbo {
        Some(l) if l.may_respawn(now) => (String::new(), respawn_auto_text(l.auto_left(now))),
        Some(l) => (respawn_wait_text(l.wait_left(now)), String::new()),
        None => (String::new(), String::new()),
    };
    let want = if limbo.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut root {
        if *v != want {
            *v = want;
        }
    }
    let want_ready = if limbo.is_some_and(|l| l.may_respawn(now)) { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut ready {
        if *v != want_ready {
            *v = want_ready;
        }
    }
    for mut t in &mut wait {
        if t.0 != wait_text {
            t.0 = wait_text.clone();
        }
    }
    for mut t in &mut auto {
        if t.0 != auto_text {
            t.0 = auto_text.clone();
        }
    }
}

/// In Limbo, once the wait has passed, Jump asks for a respawn: one ask per press, and no second
/// one for [`RESPAWN_GAP`] seconds.
fn respawn_press(actions: Res<Actions>, mode: Res<UiMode>, mut w: ResMut<WorldClient>, mut last: Local<Option<f64>>) {
    if *mode != UiMode::Game || !w.active() || !w.ready || w.watch {
        return;
    }
    let now = w.now();
    let Some(l) = w.limbo else { return };
    if !l.may_respawn(now) || !actions.just_pressed(Action::Jump) {
        return;
    }
    if last.is_some_and(|t| now - t < RESPAWN_GAP) {
        return;
    }
    *last = Some(now);
    w.respawn();
}

/// "oak_planks" as "Oak planks".
pub fn pretty(name: &str) -> String {
    let s = name.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

/// The number beside the hearts: "14 / 20".
pub fn health_text(hp: u8, max: u8) -> String {
    format!("{hp} / {max}")
}

/// Low health: the mark shows at this many half-hearts or fewer.
pub fn is_low(hp: u8) -> bool {
    hp <= vox_core::health::LOW_HP
}

/// The low-health mark: amber, so it does not read as part of the hearts.
const LOW_MARK: Color = Color::srgb(1.0, 0.82, 0.35);

/// The hearts' tint while a hurt is shown: they blink half see-through.
pub fn heart_tint(flash_secs_left: f64) -> Color {
    if flash_secs_left > 0.0 && (flash_secs_left * 20.0) as i64 % 2 == 0 { Color::srgba(1.0, 1.0, 1.0, 0.45) } else { Color::WHITE }
}

/// How long a hurt flashes and shakes, in seconds.
const HURT_FOR: f64 = 0.4;

/// The horizontal shake of the hearts, in pixels, with `secs_left` of the hurt still to run:
/// a few pixels, fading to none as the hurt ends.
pub fn shake_px(secs_left: f64) -> f32 {
    let fade = (secs_left / HURT_FOR).clamp(0.0, 1.0) as f32;
    (secs_left as f32 * 60.0).sin() * 3.0 * fade
}

/// What the hearts showed last frame: the hp, the world it was in, and until when a hurt is still
/// flashing.
#[derive(Default)]
struct HeartsShown {
    hp: Option<u8>,
    world: String,
    hurt_until: f64,
}

/// Whether `hp` after `prev` is a hurt: only a lower number from the server counts, and the first
/// health seen in a world is not one.
fn hurt_started(prev: Option<u8>, hp: u8) -> bool {
    prev.is_some_and(|p| hp < p)
}

/// The hearts: shown only while the world has sent a health (`WorldClient::health`). A lower
/// number than the last one seen flashes and shakes them; the client never decides it was hurt.
#[allow(clippy::type_complexity)]
fn health_row(
    w: Res<WorldClient>,
    mut shown: Local<HeartsShown>,
    mut row: Query<(&mut Visibility, &mut UiTransform), With<HeartsRow>>,
    hearts: Res<crate::heart_art::HeartImages>,
    mut icons: Query<(&HeartIcon, &mut ImageNode)>,
    mut number: Query<&mut Text, With<HeartsNumber>>,
    mut low: Query<&mut Visibility, (With<HeartsLow>, Without<HeartsRow>)>,
) {
    let Some((hp, max)) = w.health else {
        shown.hp = None;
        for (mut v, _) in &mut row {
            if *v != Visibility::Hidden {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    // a welcome clears the health, and the new world's first one may come the same frame: so a
    // new world (by name) starts the hearts again, and the last world's hp is not compared
    if shown.world != w.world {
        shown.world.clone_from(&w.world);
        shown.hp = None;
        shown.hurt_until = 0.0;
    }
    let now = w.now();
    if hurt_started(shown.hp, hp) {
        shown.hurt_until = now + HURT_FOR;
    }
    shown.hp = Some(hp);
    let left = (shown.hurt_until - now).max(0.0);
    let shake = shake_px(left);
    for (mut v, mut t) in &mut row {
        if *v != Visibility::Inherited {
            *v = Visibility::Inherited;
        }
        if t.translation.x != Val::Px(shake) {
            t.translation.x = Val::Px(shake);
        }
    }
    let thirds = crate::heart_art::heart_thirds(hp, max);
    let tint = heart_tint(left);
    for (icon, mut img) in &mut icons {
        let want = &hearts.0[usize::from(thirds[icon.0])];
        if img.image != *want {
            img.image = want.clone();
        }
        if img.color != tint {
            img.color = tint;
        }
    }
    let text = health_text(hp, max);
    for mut t in &mut number {
        if t.0 != text {
            t.0 = text.clone();
        }
    }
    let want = if is_low(hp) { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut low {
        if *v != want {
            *v = want;
        }
    }
}

#[derive(Component)]
struct VoiceMark;

/// The text of the mic marker: what you are sending on, or nothing (voice off, or not sending).
pub fn mic_text(enabled: bool, transmitting: bool, channel: u8) -> &'static str {
    match (enabled && transmitting, channel == VOICE_PARTY) {
        (false, _) => "",
        (true, true) => "MIC Party",
        (true, false) => "MIC Nearby",
    }
}

/// How long after its last packet a player still counts as speaking, in seconds.
const SPEAKING_FOR: f64 = 0.4;
/// Most names the HUD lists under the mic marker.
const SPEAKERS_MAX: usize = 4;

/// The names to list under the mic marker: players heard within [`SPEAKING_FOR`] seconds, in the
/// roster's order (by name), at most [`SPEAKERS_MAX`].
pub fn speaker_names(roster: &[(u32, String)], speaking: &HashMap<u32, f64>, now: f64) -> Vec<String> {
    roster
        .iter()
        .filter(|(id, _)| speaking.get(id).is_some_and(|&heard| now - heard < SPEAKING_FOR))
        .take(SPEAKERS_MAX)
        .map(|(_, name)| name.clone())
        .collect()
}

/// The speaker list text: one "> Name" line each, or nothing.
pub fn speaker_text(names: &[String]) -> String {
    names.iter().map(|n| format!("> {n}")).collect::<Vec<_>>().join("\n")
}

#[derive(Component)]
struct SpeakerMark;

/// Puts `want` in a HUD text and shows the text only while it is not empty.
fn show_text(text: &mut Text, vis: &mut Visibility, want: &str) {
    let show = if want.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    if *vis != show {
        *vis = show;
    }
    if text.0 != want {
        text.0 = want.into();
    }
}

/// The voice corner, bottom left (the hotbar and hints are bottom centre): the mic marker, and under it
/// the names of players who are speaking. Each text hides itself while it is empty.
/// The bottom-left corner of the pixel HUD: a column, kept to the bottom, of three slots, top
/// to bottom: the voice marks, the sky glyphs (`crate::sky_hud`) and the minimap
/// (`crate::minimap`). Each module spawns into its own slot, so their order does not depend on
/// which Startup system runs first, and a slot with nothing shown takes no room.
#[derive(Resource, Clone, Copy)]
pub struct HudCorner {
    pub root: Entity,
    pub voice: Entity,
    pub sky: Entity,
    pub map: Entity,
}

fn spawn_corner(mut commands: Commands) {
    let slot = || (Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, Pickable::IGNORE);
    let voice = commands.spawn(slot()).id();
    let sky = commands.spawn(slot()).id();
    let map = commands.spawn(slot()).id();
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(14.0),
                left: Val::Px(14.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Start,
                row_gap: Val::Px(6.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .add_children(&[voice, sky, map])
        .id();
    commands.insert_resource(HudCorner { root, voice, sky, map });
}

/// After this long (seconds) with no input, the HUD hides but for the crosshair; any input
/// brings it back. Good for screenshots, streams and taking in the view.
pub const IDLE_HIDE_S: f64 = 60.0;

/// Whether the HUD is hidden for want of input ([`IDLE_HIDE_S`]), and the last input's time.
#[derive(Resource, Default)]
pub struct HudIdle {
    pub hidden: bool,
    last: f64,
}

/// Whether this frame had any input at all: a held or pressed action, the sticks, the mouse.
pub fn any_input(a: &Actions) -> bool {
    a.movement != Vec2::ZERO || a.look_stick != Vec2::ZERO || a.mouse_delta != Vec2::ZERO || a.scroll != 0.0 || a.digit.is_some() || a.nav.is_some() || Action::ALL.iter().any(|x| a.pressed(*x))
}

/// Whether the HUD hides, `now` seconds in, with the last input at `last`; never in a menu.
pub fn idle_hidden(now: f64, last: f64, in_menu: bool) -> bool {
    !in_menu && now - last >= IDLE_HIDE_S
}

/// Hides the corner and the status panel when idle (the hotbar and the waypoint hint read
/// [`HudIdle`] themselves, since they set their own visibility).
fn idle(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    time: Res<Time<Real>>,
    corner: Res<HudCorner>,
    mut state: ResMut<HudIdle>,
    mut vis: Query<&mut Visibility>,
    status: Query<Entity, With<crate::client::WorldHud>>,
) {
    let now = time.elapsed_secs_f64();
    if any_input(&actions) || *mode != UiMode::Game {
        state.last = now;
    }
    let hidden = idle_hidden(now, state.last, *mode != UiMode::Game);
    if hidden == state.hidden {
        return;
    }
    state.hidden = hidden;
    let want = if hidden { Visibility::Hidden } else { Visibility::Inherited };
    for e in std::iter::once(corner.root).chain(status.iter()) {
        if let Ok(mut v) = vis.get_mut(e) {
            *v = want;
        }
    }
}

fn spawn_voice_mark(mut commands: Commands, style: Res<HintStyle>, corner: Res<HudCorner>) {
    let label = || {
        (
            Text::new(""),
            TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(16.0), ..default() },
            TextColor(Color::srgb(0.98, 0.98, 1.0)),
            crate::input::hints::pixel_shadow(),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(FRAME),
            Pickable::IGNORE,
            Visibility::Hidden,
        )
    };
    commands.entity(corner.voice).with_children(|slot| {
        slot.spawn((label(), VoiceMark));
        slot.spawn((label(), SpeakerMark));
    });
}

// the two texts are told apart by their markers, which the filters spell out
#[allow(clippy::type_complexity)]
fn voice_mark(
    settings: Option<Res<VoiceSettings>>,
    state: Option<Res<VoiceState>>,
    w: Res<WorldClient>,
    mut mic: Query<(&mut Text, &mut Visibility), (With<VoiceMark>, Without<SpeakerMark>)>,
    mut speakers: Query<(&mut Text, &mut Visibility), (With<SpeakerMark>, Without<VoiceMark>)>,
) {
    // without the voice plugin there is nothing to show
    let (mic_want, speakers_want) = match (settings, state) {
        (Some(s), Some(st)) => {
            let mic_want = mic_text(s.enabled, st.transmitting, s.channel);
            // the roster is only read while voice is on: it is a copy of the player list
            let speakers_want = if s.enabled { speaker_text(&speaker_names(&w.others_named(), &st.speaking, w.now())) } else { String::new() };
            (mic_want.to_string(), speakers_want)
        }
        _ => (String::new(), String::new()),
    };
    for (mut text, mut vis) in &mut mic {
        show_text(&mut text, &mut vis, &mic_want);
    }
    for (mut text, mut vis) in &mut speakers {
        show_text(&mut text, &mut vis, &speakers_want);
    }
}

/// The pixel HUD: the hotbar, its block name, hints, the voice corner. Needs
/// [`crate::input::InputPlugin`].
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PixelHud>()
            .init_resource::<BlockIcons>()
            .init_resource::<HintStyle>()
            .add_plugins(crate::way_hint::WayHintPlugin)
            .add_plugins(crate::heart_art::HeartArtPlugin)
            .add_plugins(crate::sky_hud::SkyHudPlugin)
            .add_plugins(crate::minimap::MinimapPlugin)
            .add_plugins(crate::combat::CombatPlugin)
            .add_plugins(crate::drops::DropsPlugin)
            .add_plugins(crate::hud_strip::StripPlugin)
            .init_resource::<HudIdle>()
            .add_systems(PreStartup, spawn_corner)
            .add_systems(Startup, (spawn, spawn_voice_mark))
            .add_systems(Update, (idle, update, voice_mark, respawn_prompt, respawn_press, health_row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_is_drawn_from_its_base_in_its_tint_and_a_base_from_itself_in_white() {
        let idx = MaterialIndex::parse(
            r#"{"version": 1, "materials": [
                {"name": "cloth_woven", "layer": 0},
                {"name": "cloth_white", "layer": 0, "of": "cloth_woven", "tint": [0.5, 0.25, 1.0]}
            ]}"#,
        )
        .expect("an index");
        let (path, tint) = picture_for(&idx, "cloth_white");
        assert_eq!(path, "blocks/materials/cloth_woven.colour.png");
        assert_eq!(tint, Color::linear_rgb(0.5, 0.25, 1.0));
        let (path, tint) = picture_for(&idx, "cloth_woven");
        assert_eq!(path, "blocks/materials/cloth_woven.colour.png");
        assert_eq!(tint, Color::WHITE);
        let (path, tint) = picture_for(&idx, "glass");
        assert_eq!(path, "blocks/tiles/glass.png", "a legacy tile is its own file");
        assert_eq!(tint, Color::WHITE);
    }

    #[test]
    fn the_hints_show_at_start_in_the_default_camera() {
        // a new start is in the view from above with the keyboard and mouse
        let cam = crate::client::start_camera(&[], &|_| false);
        assert_eq!(cam, CamMode::Diablo);
        let (usual, above) = hint_rows(true, cam, Device::default());
        assert!(above && !usual, "the from-above row shows, not the usual one");
        assert_eq!(hint_rows(false, cam, Device::default()), (false, false), "after the first seconds both hide");
    }

    #[test]
    fn the_usual_row_shows_in_the_other_views_and_on_a_gamepad() {
        assert_eq!(hint_rows(true, CamMode::First, Device::KeyboardMouse), (true, false));
        assert_eq!(hint_rows(true, CamMode::Behind, Device::KeyboardMouse), (true, false));
        let pad = Device::Gamepad(crate::input::devices::Brand::Xbox);
        assert_eq!(hint_rows(true, CamMode::Diablo, pad), (true, false));
    }

    #[test]
    fn the_picked_slot_is_lighter_and_its_picture_larger() {
        let picked = slot_look(true);
        let plain = slot_look(false);
        assert!(picked.background.to_srgba().red > plain.background.to_srgba().red, "the picked slot is the lighter one (white, not black)");
        assert!(picked.padding < plain.padding, "its picture has less padding, so it is larger");
        let dark = plain.background.to_srgba();
        assert!(dark.red == 0.0 && dark.green == 0.0 && dark.blue == 0.0, "a plain slot is dark");
        assert!(plain.background.to_srgba().alpha < 1.0 && picked.background.to_srgba().alpha < 1.0, "both see through");
    }

    #[test]
    fn block_icons_are_forgotten_when_the_blocks_are_rebuilt() {
        let mut icons = BlockIcons::default();
        icons.pictures.insert(3, (Handle::default(), Color::WHITE));
        icons.follow(0);
        assert_eq!(icons.pictures.len(), 1, "the same blocks keep their pictures");
        icons.follow(1);
        assert!(icons.pictures.is_empty(), "id 3 may be another block now");
        assert_eq!(icons.generation, 1);
    }

    #[test]
    fn a_pack_tile_makes_a_plain_icon() {
        let img = crate::blocks::tile_icon(&crate::blocks::missing_tile());
        let t = crate::blocks::TILE;
        assert_eq!((img.width() as usize, img.height() as usize), (t, t));
        assert_eq!(img.data.as_ref().map(Vec::len), Some(t * t * 4));
    }

    #[test]
    fn mic_marker_shows_only_while_sending_with_voice_on() {
        assert_eq!(mic_text(true, true, vox_core::wire::VOICE_NEARBY), "MIC Nearby");
        assert_eq!(mic_text(true, true, VOICE_PARTY), "MIC Party");
        assert_eq!(mic_text(false, true, VOICE_PARTY), "", "voice off shows nothing");
        assert_eq!(mic_text(true, false, VOICE_PARTY), "", "silent shows nothing");
    }

    #[test]
    fn hud_update_queries_do_not_conflict() {
        // Bevy refuses two queries that can both reach one entity's `&mut Node` (B0001) when the
        // system is initialised: the hotbar slots and the hint rows must stay disjoint
        let mut world = World::new();
        let mut sys = IntoSystem::into_system(update);
        sys.initialize(&mut world);
    }

    #[test]
    fn speakers_are_heard_inside_the_window_in_roster_order_capped_at_four() {
        let roster: Vec<(u32, String)> = (1..=6).map(|i| (i, format!("P{i}"))).collect();
        let mut speaking = HashMap::new();
        speaking.insert(1, 9.7); // 0.3 s ago: speaking
        speaking.insert(2, 9.9);
        speaking.insert(3, 9.6); // 0.4 s ago: quiet (the window is strict)
        speaking.insert(4, 9.9);
        speaking.insert(5, 9.8);
        speaking.insert(6, 9.95);
        assert_eq!(speaker_names(&roster, &speaking, 10.0), vec!["P1", "P2", "P4", "P5"], "four at most, roster order");
        assert_eq!(speaker_names(&roster[2..3], &speaking, 10.0), Vec::<String>::new(), "a quiet player is not listed");
        assert!(speaker_names(&roster, &HashMap::new(), 10.0).is_empty(), "nobody speaks");
    }

    #[test]
    fn speaker_text_is_one_line_per_name_or_nothing() {
        assert_eq!(speaker_text(&[]), "");
        assert_eq!(speaker_text(&["Ann".into(), "Bo".into()]), "> Ann\n> Bo");
    }

    #[test]
    fn a_deck_or_a_small_window_is_deck_like() {
        assert!(deck_like(Some("1"), None, (1920, 1080)), "the Deck's own flag");
        assert!(deck_like(None, None, (1280, 800)), "1280x800 is the Deck's screen");
        assert!(deck_like(None, None, (960, 540)), "a small window");
        assert!(!deck_like(None, None, (1920, 1080)), "a desktop");
        assert!(!deck_like(None, None, (1281, 800)), "one pixel wider is not");
        assert!(!deck_like(None, Some("1"), (1920, 1080)), "SteamOS alone is not a Deck");
        assert!(!deck_like(Some("0"), None, (1920, 1080)), "the flag must say 1");
    }

    #[test]
    fn the_ui_grows_only_on_a_small_deck_screen() {
        assert_eq!(ui_scale_for(true, 800.0), 1.25);
        assert_eq!(ui_scale_for(true, 899.0), 1.25);
        assert_eq!(ui_scale_for(true, 900.0), 1.0, "900 high is not small");
        assert_eq!(ui_scale_for(true, 1080.0), 1.0);
        assert_eq!(ui_scale_for(false, 540.0), 1.0, "not deck-like: unchanged");
        assert_eq!(ui_scale_for(false, 1080.0), 1.0);
    }

    #[test]
    fn respawn_countdown_text_rounds_up_and_never_goes_negative() {
        assert_eq!(respawn_wait_text(5.0), "Respawning possible in 5 s");
        assert_eq!(respawn_wait_text(4.2), "Respawning possible in 5 s");
        assert_eq!(respawn_wait_text(0.3), "Respawning possible in 1 s");
        assert_eq!(respawn_auto_text(59.5), "to respawn (automatic in 60 s)");
        assert_eq!(respawn_auto_text(-1.0), "to respawn (automatic in 0 s)");
    }

    #[test]
    fn the_hearts_read_as_a_number_and_mark_low_health() {
        assert_eq!(health_text(14, 20), "14 / 20");
        assert!(is_low(6));
        assert!(!is_low(7));
    }

    #[test]
    fn only_a_lower_health_is_a_hurt() {
        assert!(!hurt_started(None, 5), "the first health is not a hurt");
        assert!(hurt_started(Some(20), 19));
        assert!(!hurt_started(Some(19), 19));
        assert!(!hurt_started(Some(19), 20));
    }

    #[test]
    fn the_hud_hides_after_a_minute_without_input_but_never_in_a_menu() {
        assert!(!idle_hidden(59.0, 0.0, false));
        assert!(idle_hidden(60.0, 0.0, false));
        assert!(!idle_hidden(600.0, 0.0, true));
        let mut a = Actions::default();
        assert!(!any_input(&a));
        a.mouse_delta = Vec2::new(0.5, 0.0);
        assert!(any_input(&a));
        let mut b = Actions::default();
        b.press(Action::Jump);
        assert!(any_input(&b));
    }

    #[test]
    fn a_hurt_blinks_the_hearts_and_then_they_are_whole() {
        assert_eq!(heart_tint(0.0), Color::WHITE);
        assert!((0..8).map(|i| heart_tint(0.4 - f64::from(i) * 0.05)).any(|c| c != Color::WHITE), "it blinks");
    }

    #[test]
    fn the_shake_is_small_and_fades_out() {
        assert_eq!(shake_px(0.0), 0.0, "no hurt, no shake");
        for step in 0..=40 {
            let left = HURT_FOR * f64::from(step) / 40.0;
            // the envelope: at most 3 px, and less as the hurt runs out
            let envelope = 3.0 * (left / HURT_FOR) as f32;
            assert!(shake_px(left).abs() <= envelope + 1e-4, "a few pixels at most, fading");
        }
    }

    #[test]
    fn block_names_read_as_words() {
        assert_eq!(super::pretty("oak_planks"), "Oak planks");
        assert_eq!(super::pretty(""), "");
    }
}
