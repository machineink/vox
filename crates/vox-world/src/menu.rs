//! Menus you can drive with a controller alone: the pause menu, controls (rebinding),
//! settings, and the inventory (in a creative world, every block to put in your hotbar).
//!
//! Each screen is a set of focusable choices laid out in rows and columns; the d-pad, the left
//! stick or the arrow keys move focus to the nearest choice that way (Bevy's directional
//! navigation), Confirm chooses, Back goes back a screen and Menu (Start) closes them all. The
//! mouse works on the same screens: hovering focuses, clicking chooses. While a menu is open
//! [`UiMode::Menu`] tells the game to leave the input alone.

use std::collections::{HashMap, HashSet};

use bevy::{
    input::gamepad::Gamepad,
    input_focus::{FocusCause, InputFocus, InputFocusVisible, directional_navigation::DirectionalNavigationPlugin},
    picking::{events::PointerClick, hover::Hovered},
    prelude::*,
    math::CompassOctant,
    ui::auto_directional_navigation::{AutoDirectionalNavigation, AutoDirectionalNavigator},
};

use crate::{
    blocks::Blocks,
    client::WorldClient,
    hud::{BlockIcons, pretty},
    wheel::{Entry, PropMenu, ShapeMenu, all_blocks, block_entries, hidden_names},
    input::{
        Action, ActiveDevice, Actions, InputSettings, UiMode,
        bindings::{self, Bindings, Input},
        hints::{self, Hint, HintStyle, hint_node},
    },
    voice::plugin::{VoiceSettings, next_channel},
    emote::EmoteSettings,
};
mod bag;
mod blocks;
mod graphics;
mod rows;
mod emotes;
mod scroll;
mod scenes;
mod theme;
mod companions;
mod travel_map;
pub use graphics::{Gfx, GraphicsFile};
use graphics::{sync_dlss, sync_frame_generation};
pub use scenes::{PLANETS, place_name};
use theme::{BUTTON, BUTTON_FOCUS, CLEAR, EDGE, EDGE_FOCUS, INK, PANEL, QUIET};
use rows::*;

/// A screen of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Pause,
    Inventory,
    /// what you wear and carry (the items; docs/design/combat.md), a tab beside Blocks
    Bag,
    Controls,
    Settings,
    Voice,
    Emotes,
    /// the waypoints you found, to travel to from the one you stand at (docs/design/waypoints.md)
    Travel,
    /// the tame animals you can order, from the pause menu (docs/design/ai-navigation.md)
    Companions,
    /// the title screen, once at a desktop start, over a drawn landscape (docs/design/menus.md)
    Title,
    /// the planets, as cards (docs/design/menus.md)
    Worlds,
    /// `settings.toml`'s graphics and display defaults, for the next start (desktop only)
    Graphics,
}

impl Screen {
    fn title(self) -> &'static str {
        match self {
            Screen::Pause => "Paused",
            Screen::Inventory => "Blocks",
            Screen::Bag => "Bag",
            Screen::Controls => "Controls",
            Screen::Settings => "Settings",
            Screen::Voice => "Voice",
            Screen::Emotes => "Emotes",
            Screen::Travel => "Travel",
            Screen::Companions => "Companions",
            Screen::Title => "Vox",
            Screen::Worlds => "Worlds",
            Screen::Graphics => "Graphics",
        }
    }
}

/// `at` moved by `step`, kept within the `count` items there are (an empty list keeps 0).
pub fn step_within(at: usize, step: i32, count: usize) -> usize {
    let last = count.saturating_sub(1) as i64;
    (at as i64 + i64::from(step)).clamp(0, last) as usize
}

/// The open screens (the top one shows) and what they're in the middle of.
#[derive(Resource, Default)]
pub struct Menus {
    stack: Vec<Screen>,
    dirty: bool,
    /// waiting for the button to bind to an action
    capture: Option<Capture>,
    /// the choice that had focus on each screen, to come back to it
    last: Vec<(Screen, Choice)>,
    /// the page of props the Blocks screen shows
    prop_page: usize,
    /// the first row of the Blocks screen's grid on screen
    block_scroll: usize,
    /// the Blocks screen's grid as last drawn, for scrolling it from the d-pad
    grid: blocks::GridView,
    /// the Blocks screen's Recent category, latest first
    recent: Vec<u16>,
    /// the base whose shapes the Blocks screen's side panel offers (opened with Alternate)
    shapes_open: Option<u16>,
    /// the block each blueprint's main slot gets in place of its default (Alternate cycles it)
    print_main: HashMap<usize, u16>,
    /// the group (tab) the Blocks screen shows; any number, wrapped to the groups there are when drawn
    block_group: i32,
    /// the place in the emote wheel, and the group of emotes, the Emotes screen is on
    emote_slot: usize,
    emote_group: usize,
    /// open the title screen when the player is first in a world (set by vox-client at a desktop start)
    pub title_once: bool,
}

impl Menus {
    /// Redraws the top screen after vox-client changed what it shows.
    pub fn changed(&mut self) {
        self.dirty = true;
    }
    pub fn open(&mut self, s: Screen) {
        self.stack.push(s);
        self.dirty = true;
    }
    pub fn back(&mut self) {
        self.stack.pop();
        self.capture = None;
        self.dirty = true;
    }
    pub fn close(&mut self) {
        self.stack.clear();
        self.capture = None;
        self.dirty = true;
    }
    /// Closes every screen because the player is not in a world (loading, or watching). That is
    /// not the player leaving, so it marks no record seen.
    fn close_unplayed(&mut self) {
        self.stack.clear();
        self.capture = None;
        self.dirty = true;
    }
    pub fn top(&self) -> Option<Screen> {
        self.stack.last().copied()
    }
    /// Swap the top screen for a sibling (tabs between controls and settings).
    fn switch(&mut self, s: Screen) {
        if let Some(t) = self.stack.last_mut() {
            *t = s;
            self.dirty = true;
        }
    }
    /// Step the Blocks screen's group tab by `step`, back to its first page.
    fn step_group(&mut self, step: i32) {
        self.block_group = self.block_group.wrapping_add(step);
        self.block_scroll = 0;
        self.shapes_open = None;
        self.dirty = true;
    }
    /// The choice to focus on screen `s` when it is next drawn.
    fn focus_on(&mut self, s: Screen, c: Choice) {
        self.last.retain(|(t, _)| *t != s);
        self.last.push((s, c));
    }
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    action: Action,
    gamepad: bool,
    /// everything was let go since it started (so the press that started it doesn't count)
    armed: bool,
    started: f32,
}

/// The Blocks screen's Bag button and the Bag's Blocks button: tabs that switch screens, never
/// push one (named once, so the round-trip test presses the real buttons).
const BAG_TAB: Choice = Choice::Tab(Screen::Bag);
const BLOCKS_TAB: Choice = Choice::Tab(Screen::Inventory);

/// What a focusable thing in a menu does.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Resume,
    /// ask to respawn (in Limbo, once the wait has passed; see ADR 0008), then close the menu
    Respawn,
    Open(Screen),
    Leave,
    Bind(Action),
    ResetAll,
    InvertY,
    Nintendo,
    /// which way is up on the minimap, or off
    Minimap(crate::minimap::Minimap),
    /// the minimap's size, by its place in `minimap::ZOOMS_M`
    MinimapZoom(u8),
    Adjust(Setting, i8),
    /// flip a voice setting (enable, talk mode, channel)
    VoiceToggle(VoiceItem),
    /// step a voice setting: device lists cycle, volumes move 10 percent
    VoiceStep(VoiceItem, i8),
    /// mute or hear one player (their number), by the Voice screen's rows
    Mute(u32),
    /// put this block in your hand (the current quick slot), and show its shape families
    Block(u16),
    /// put this shape family (its index in the base's list) of a base block in your hand
    Family(u16, usize),
    /// show this group of blocks on the Blocks screen (its tab)
    BlockGroup(usize),
    /// put this prop in your hand, as the block wheel's Props sector does (the Blocks screen)
    Prop(usize),
    /// step the Blocks screen's props by this many pages
    PropPage(i8),
    /// put this stock blueprint (its index) in your hand (the Blocks screen's Blueprints tab)
    Blueprint(usize),
    /// switch to this screen in place of the one on top (the Blocks and Bag tabs), so going to and fro never stacks screens
    Tab(Screen),
    /// put on this item from the bag (the Bag screen)
    Equip(crate::items::ItemKey),
    /// take off what is in this equipment slot (`vox_core::gear::Slot` order)
    Unequip(u8),
    /// use one of this item (eat, drink)
    Use(crate::items::ItemKey),
    /// drop one of this item in front of you
    Drop(crate::items::ItemKey),
    /// make this quick slot the current one
    Slot(usize),
    /// this place in the emote wheel is the one to fill (the Emotes screen)
    EmoteSlot(usize),
    /// show this group of emotes
    EmoteGroup(usize),
    /// put this emote of the group shown in the wheel's chosen place
    EmotePick(usize),
    /// close the menu and do the emote in the chosen place
    EmotePlay,
    /// travel to this waypoint (the Travel screen)
    Travel(crate::client::WayId),
    /// give this animal (its agent id) this order (`vox_core::wire::ORDER_*`; the Companions screen)
    Order(u32, u8),
    /// a planet's card on the Worlds screen (its index in `PLANETS`): focusing it shows its page
    World(u8),
    /// one step on the Graphics tab
    Gfx(Gfx),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    MouseLook,
    StickLook,
    DeadZone,
}

/// The voice settings the Voice screen changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceItem {
    Enable,
    DeviceIn,
    DeviceOut,
    InGain,
    OutGain,
    Ptt,
    Channel,
}

#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct CaptureNote;

/// What the menu last drew, so it redraws only when something it shows has changed.
#[derive(Default)]
struct Seen {
    device: Option<u32>,
    /// the other players, on the Voice screen only
    roster: Vec<(u32, String)>,
    /// the animals the Companions screen lists, to redraw when an order changes one
    companions: Vec<vox_core::wire::Companion>,
    /// the bag the Bag screen drew, to redraw when the server says a new one
    bag: Option<crate::items::InventoryView>,
    /// how many clips the Emotes screen listed: none until your character has loaded
    clips: usize,
}

fn text(s: impl Into<String>, style: &HintStyle, size: f32, colour: Color) -> impl Bundle {
    theme::line(s, style, theme::Face::Body, size, colour)
}

/// A screen's title: the condensed display face, big.
fn title(s: impl Into<String>, style: &HintStyle, size: f32, colour: Color) -> impl Bundle {
    theme::line(s, style, theme::Face::Display, size, colour)
}

fn button_node() -> Node {
    Node {
        padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(10.0)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        ..default()
    }
}

/// The settings tabs, in order: the browser has no Graphics tab (no settings file).
fn tabs() -> &'static [Screen] {
    if cfg!(target_arch = "wasm32") { &[Screen::Controls, Screen::Settings] } else { &[Screen::Controls, Screen::Settings, Screen::Graphics] }
}

/// The tab `step` tabs from `s`, round the ends.
fn next_tab(s: Screen, step: i32) -> Screen {
    let t = tabs();
    let at = t.iter().position(|x| *x == s).unwrap_or(0) as i32;
    t[(at + step).rem_euclid(t.len() as i32) as usize]
}

/// The pause menu's choices. Send a report is the desktop's only (the browser has no game folder to
/// read a report from; its errors go with the site's Report form), and Travel shows only while you
/// stand at a waypoint you found.
fn pause_items(at_waypoint: bool, companions: bool) -> Vec<(&'static str, Choice)> {
    [
        ("Resume", Choice::Resume),
        ("Travel", Choice::Open(Screen::Travel)),
        ("Companions", Choice::Open(Screen::Companions)),
        ("Respawn", Choice::Respawn),
        ("Blocks", Choice::Open(Screen::Inventory)),
        ("Bag", Choice::Open(Screen::Bag)),
        ("Worlds", Choice::Open(Screen::Worlds)),
        ("Controls", Choice::Open(Screen::Controls)),
        ("Emotes", Choice::Open(Screen::Emotes)),
        ("Voice", Choice::Open(Screen::Voice)),
        ("Settings", Choice::Open(Screen::Settings)),
        ("Leave world", Choice::Leave),
    ]
    .into_iter()
    // no Send a report entry: reports go from the launcher (sent on their own when its setting
    // says so), and the screen still opens once after a crash
    .filter(|(_, c)| at_waypoint || !matches!(c, Choice::Open(Screen::Travel)))
    .filter(|(_, c)| companions || !matches!(c, Choice::Open(Screen::Companions)))
    .collect()
}

fn choice(c: Choice, node: Node) -> impl Bundle {
    (node, Hovered::default(), c, AutoDirectionalNavigation::default(), BackgroundColor(BUTTON), BorderColor::all(EDGE))
}

// ---- opening and closing

/// Whether the player is in a world: connected, ready, and not only watching it.
pub fn in_world(w: &WorldClient) -> bool {
    w.active() && w.ready && !w.watch
}

/// Open the pause menu or the inventory from the game; back out and close from a menu.
pub fn open_close(
    actions: Res<Actions>,
    w: Res<WorldClient>,
    mut menus: ResMut<Menus>,
    mut mode: ResMut<UiMode>,
    views: Option<Res<crate::agents::AgentViews>>,
    journal: Option<Res<crate::journal::Open>>,
) {
    if crate::talk::talking(views.as_deref()) { return } // an open talk has the input (talk.rs)
    if crate::journal::is_open(journal.as_deref()) { return } // so has the open journal (journal.rs)
    let playing = in_world(&w);
    if playing && menus.stack.is_empty() && std::mem::take(&mut menus.title_once) {
        menus.open(Screen::Title);
    }
    if !playing {
        if !menus.stack.is_empty() {
            menus.close_unplayed();
        }
    } else if menus.capture.is_some() {
        // rebinding: every button is a candidate, not a command
    } else if menus.stack.is_empty() {
        if actions.just_pressed(Action::Menu) {
            menus.open(Screen::Pause);
        } else if actions.just_pressed(Action::Inventory) {
            menus.open(Screen::Inventory);
        }
    } else if actions.just_pressed(Action::Back) && menus.top() == Some(Screen::Inventory) && menus.shapes_open.is_some() {
        // Back closes the Blocks screen's shape strip before the screen
        if let Some(base) = menus.shapes_open.take() {
            menus.focus_on(Screen::Inventory, Choice::Block(base));
        }
        menus.dirty = true;
    } else if actions.just_pressed(Action::Back) {
        // (Escape is both Back and Menu: one screen back)
        menus.back();
    } else if actions.just_pressed(Action::Menu) || (actions.just_pressed(Action::Inventory) && matches!(menus.top(), Some(Screen::Inventory | Screen::Bag))) {
        menus.close();
    } else if actions.just_pressed(Action::TabNext) || actions.just_pressed(Action::TabPrev) {
        let step = if actions.just_pressed(Action::TabNext) { 1 } else { -1 };
        match menus.top() {
            Some(s @ (Screen::Controls | Screen::Settings | Screen::Graphics)) => menus.switch(next_tab(s, step)),
            Some(Screen::Inventory) => menus.step_group(step),
            // the Bag is the tab beside Blocks (Blocks' own Bag button is the way over)
            Some(Screen::Bag) => menus.switch(Screen::Inventory),
            _ => {}
        }
    }
    let want = if menus.stack.is_empty() { UiMode::Game } else { UiMode::Menu };
    if *mode != want {
        *mode = want;
    }
}

// ---- drawing

/// The voice and emote settings, the props and the shape families, for `build`: one parameter, to stay within Bevy's sixteen.
type Extra<'w> = (Option<Res<'w, VoiceSettings>>, Option<Res<'w, EmoteSettings>>, Option<ResMut<'w, PropMenu>>, Option<ResMut<'w, ShapeMenu>>, Option<Res<'w, crate::entities::WorldEntities>>, ResMut<'w, GraphicsFile>, Option<Res<'w, crate::agents::AgentViews>>, Res<'w, scroll::Kept>, Option<Res<'w, crate::LocalAvatar>>);

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    mut menus: ResMut<Menus>,
    roots: Query<Entity, With<MenuRoot>>,
    style: Res<HintStyle>,
    active: Res<ActiveDevice>,
    bindings: Res<Bindings>,
    settings: Res<InputSettings>,
    extra: Extra,
    w: Res<WorldClient>,
    blocks: Res<Blocks>,
    assets: Res<AssetServer>,
    mut icons: ResMut<BlockIcons>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    choices: Query<(Entity, &Choice)>,
    mut seen: Local<Seen>,
) {
    let (voice, emotes, mut props, mut shapes, entities, mut gfx, views, scroll_kept, avatar) = extra;
    // a copy, so the screen's closures do not borrow the menus
    // the controls screen shows the device in use: redraw when it changes
    let device_changed = seen.device != Some(active.generation);
    seen.device = Some(active.generation);
    // the Voice screen lists the other players: redraw when they come or go
    let on_voice = menus.top() == Some(Screen::Voice);
    let roster = if on_voice { w.others_named() } else { Vec::new() };
    let roster_changed = on_voice && roster != seen.roster;
    if roster_changed {
        seen.roster = roster.clone();
    }
    let on_companions = menus.top() == Some(Screen::Companions);
    let companions = if on_companions { views.as_deref().map(|v| v.companions.clone()).unwrap_or_default() } else { Vec::new() };
    let companions_changed = on_companions && companions != seen.companions;
    if companions_changed {
        seen.companions = companions.clone();
    }
    let bag_changed = menus.top() == Some(Screen::Bag) && w.items.inventory != seen.bag;
    if bag_changed {
        seen.bag = w.items.inventory.clone();
    }
    let clips = avatar.as_ref().map_or(0, |a| a.clips.len());
    let clips_changed = menus.top() == Some(Screen::Emotes) && clips != seen.clips;
    seen.clips = clips;
    let redraw = menus.dirty
        || clips_changed
        || bag_changed
        || roster_changed
        || companions_changed
        || (device_changed && menus.top() == Some(Screen::Controls) && menus.capture.is_none())
        || (bindings.is_changed() && menus.top() == Some(Screen::Controls))
        || (settings.is_changed() && menus.top() == Some(Screen::Settings))
        || (gfx.is_changed() && menus.top() == Some(Screen::Graphics))
        || (emotes.as_ref().is_some_and(|e| e.is_changed()) && menus.top() == Some(Screen::Emotes));
    if !redraw {
        return;
    }
    // remember what had focus, to come back to it
    let keep = focus.get().and_then(|e| choices.get(e).ok()).map(|(_, c)| *c);
    if let (Some(top), Some(c)) = (menus.top(), keep) {
        menus.last.retain(|(s, _)| *s != top);
        menus.last.push((top, c));
    }
    menus.dirty = false;
    for e in &roots {
        commands.entity(e).despawn();
    }
    let Some(screen) = menus.top() else {
        focus.clear();
        return;
    };
    // the found waypoint you stand at: the Pause menu offers Travel only there
    let (no_entities, here) = (crate::entities::WorldEntities::default(), entities.as_deref().and_then(|e| w.at_waypoint(e)));
    // the shape families are read once the palette is here (the wheel does this too, when it opens)
    if screen == Screen::Inventory
        && let (Some(p), Some(s)) = (blocks.palette.as_ref(), shapes.as_deref_mut())
    {
        s.refresh(p);
    }
    let gamepad = active.is_gamepad();
    visible.0 = gamepad;
    let want_focus = menus.last.iter().find(|(s, _)| *s == screen).map(|(_, c)| *c);
    let mut first: Option<Entity> = None;
    let mut wanted: Option<Entity> = None;
    let mut last: Option<Entity> = None;
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            // the title and Worlds hide the world; the rest dim it
            BackgroundColor(match screen {
                Screen::Title | Screen::Worlds => theme::NIGHT,
                Screen::Pause => Color::srgba(0.02, 0.035, 0.08, 0.58),
                _ => Color::srgba(0.02, 0.035, 0.08, 0.55),
            }),
            GlobalZIndex(500),
            MenuRoot,
        ))
        .id();
    let mut note = |e: Entity, c: Choice| {
        first.get_or_insert(e);
        last = Some(e);
        if Some(c) == want_focus {
            wanted = Some(e);
        }
    };
    if matches!(screen, Screen::Title | Screen::Pause | Screen::Worlds) {
        let ctx = scenes::Ctx { style: &style, w: &w, pause: pause_items(here.is_some() || w.spawn_jump(), views.as_deref().is_some_and(|v| !v.companions.is_empty())) };
        commands.entity(root).with_children(|r| match screen {
            Screen::Title => scenes::title(r, &ctx, &mut note),
            Screen::Pause => scenes::pause(r, &ctx, &mut note),
            _ => scenes::worlds(r, &ctx, &mut note),
        });
        if let Some(e) = wanted.or(first) {
            focus.set(e, FocusCause::Navigated);
        }
        return;
    }
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                // the Blocks screen packs its rows closer, so the shape families fit under its grid at 720p
                // and the report screens too, so more of their contents show on a short window
                row_gap: Val::Px(if matches!(screen, Screen::Inventory) { 10.0 } else { 14.0 }),
                padding: UiRect::all(Val::Px(28.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(18.0)),
                max_width: Val::Percent(94.0),
                max_height: Val::Percent(94.0),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(EDGE),
        ))
        .with_children(|panel| {
            panel.spawn(title(screen.title(), &style, 34.0, INK));
            if tabs().contains(&screen) {
                panel.spawn(Node { column_gap: Val::Px(6.0), margin: UiRect::bottom(Val::Px(4.0)), ..default() }).with_children(|strip| {
                    for t in tabs() {
                        let on = *t == screen;
                        strip
                            .spawn((
                                Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)), border: UiRect::bottom(Val::Px(3.0)), ..default() },
                                BorderColor::all(if on { theme::ACCENT } else { CLEAR }),
                            ))
                            .with_children(|tab| {
                                tab.spawn(theme::line(t.title(), &style, theme::Face::Strong, 15.0, if on { INK } else { QUIET }));
                            });
                    }
                });
            }
            let kept = if scroll_kept.screen == Some(screen) { scroll_kept.y } else { 0.0 };
            // the Bag's rows scroll with the other screens' rows; its coins and stacks stay under them
            let bag_rows = w.items.inventory.as_ref().filter(|_| screen == Screen::Bag).map(|v| bag::rows(v, crate::items::items(), crate::items::gearbook()));
            let (bag_list, bag_totals) = bag::split(bag_rows.unwrap_or_default());
            scroll::area(panel, screen != Screen::Inventory, if matches!(screen, Screen::Inventory) { 10.0 } else { 14.0 }, kept, |panel| {
                match screen {
                    // drawn on the whole window by `scenes`, above
                    Screen::Title | Screen::Pause | Screen::Worlds => {}
                    Screen::Controls => {
                        panel.spawn(text(
                            if gamepad { "Controller: pick an action, then press its new button" } else { "Keyboard and mouse: pick an action, then press its new key" },
                            &style,
                            9.0,
                            QUIET,
                        ));
                        let game: Vec<Action> = Action::ALL.iter().copied().filter(|a| a.in_game()).collect();
                        let half = game.len().div_ceil(2);
                        panel
                            .spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(28.0), ..default() })
                            .with_children(|cols| {
                                for column in [&game[..half], &game[half..]] {
                                    cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }).with_children(|col| {
                                        for a in column {
                                            col.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                justify_content: JustifyContent::SpaceBetween,
                                                align_items: AlignItems::Center,
                                                width: Val::Px(330.0),
                                                ..default()
                                            })
                                            .with_children(|row| {
                                                row.spawn(text(a.label(), &style, 15.0, INK));
                                                let c = Choice::Bind(*a);
                                                let e = row
                                                    .spawn(choice(c, Node { min_width: Val::Px(120.0), padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), ..button_node() }))
                                                    .with_children(|b| {
                                                        let device = active.device;
                                                        match hints::cap_for(*a, device, &bindings, &settings) {
                                                            Some(cap) => hints::spawn_cap(b, cap, &style, 20.0),
                                                            None => {
                                                                b.spawn(text("-", &style, 15.0, QUIET));
                                                            }
                                                        }
                                                    })
                                                    .id();
                                                note(e, c);
                                            });
                                        }
                                    });
                                }
                            });
                        panel.spawn((text("", &style, 15.0, Color::srgb(1.0, 0.85, 0.4)), CaptureNote));
                        let e = panel
                            .spawn(choice(Choice::ResetAll, button_node()))
                            .with_children(|b| {
                                b.spawn(text("Reset all to defaults", &style, 15.0, INK));
                            })
                            .id();
                        note(e, Choice::ResetAll);
                    }
                    Screen::Emotes => {
                        if let Some(e) = emotes.as_deref() {
                            emotes::page(panel, &menus, e, avatar.as_ref().map(|a| a.clips.as_slice()).unwrap_or_default(), &style, &mut note);
                        }
                    }
                    Screen::Settings | Screen::Voice | Screen::Travel | Screen::Companions | Screen::Graphics => {
                        let rows: Vec<Row> = if screen == Screen::Companions {
                            panel.spawn(text(companions::line(companions.is_empty()), &style, 14.0, QUIET));
                            companions::rows(&companions)
                        } else if screen == Screen::Graphics {
                            gfx.load_once();
                            panel.spawn(text("Changes apply the next time the game starts.", &style, 14.0, QUIET));
                            if let Some(p) = &gfx.problem {
                                panel.spawn(text(p.clone(), &style, 14.0, theme::ACCENT));
                            }
                            graphics::rows(&gfx.settings, &gfx.display, gfx.dlss)
                        } else if screen == Screen::Travel {
                            let ways = w.found_waypoints(entities.as_deref().unwrap_or(&no_entities));
                            let rows = travel_rows(&ways, here, w.feet());
                            panel.spawn(text(travel_line(here.is_some(), w.spawn_jump(), rows.is_empty()), &style, 14.0, QUIET));
                            // the map beside the rows, of the same waypoints
                            let lay = travel_map::layout(&travel_shown(&ways, here, w.feet()), w.feet(), travel_map::MAP_PX);
                            panel.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(24.0), align_items: AlignItems::Start, ..default() }).with_children(|both| {
                                if !lay.dots.is_empty() {
                                    travel_map::spawn(both, &lay, &style);
                                }
                                both.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(14.0), ..default() })
                                    .with_children(|list| draw_rows(list, rows, &style, &mut note));
                            });
                            Vec::new()
                        } else if screen == Screen::Voice {
                            if let Some(line) = voice_browser_line(cfg!(target_arch = "wasm32")) {
                                // the browser has no voice yet, so the line is all it shows
                                panel.spawn(text(line, &style, 15.0, INK));
                                Vec::new()
                            } else {
                                let mut rows = voice.as_deref().map(voice_rows).unwrap_or_default();
                                rows.extend(voice.as_deref().map(|v| mute_rows(&roster, &v.muted)).unwrap_or_default());
                                rows
                            }
                        } else {
                            vec![
                            ("Invert look".into(), String::new(), vec![(Choice::InvertY, if settings.invert_y { "On" } else { "Off" }.into())]),
                            (
                                "Mouse look".into(),
                                format!("{:.1}", settings.mouse_look * 1000.0),
                                vec![(Choice::Adjust(Setting::MouseLook, -1), "-".into()), (Choice::Adjust(Setting::MouseLook, 1), "+".into())],
                            ),
                            (
                                "Stick look".into(),
                                format!("{:.1}", settings.stick_look),
                                vec![(Choice::Adjust(Setting::StickLook, -1), "-".into()), (Choice::Adjust(Setting::StickLook, 1), "+".into())],
                            ),
                            (
                                "Stick dead zone".into(),
                                format!("{:.2}", settings.dead_zone),
                                vec![(Choice::Adjust(Setting::DeadZone, -1), "-".into()), (Choice::Adjust(Setting::DeadZone, 1), "+".into())],
                            ),
                            (
                                "Confirm on the right button (Nintendo)".into(),
                                String::new(),
                                vec![(Choice::Nintendo, if settings.nintendo_confirm { "On" } else { "Off" }.into())],
                            ),
                            (
                                "Minimap".into(),
                                settings.minimap.label().into(),
                                [crate::minimap::Minimap::North, crate::minimap::Minimap::Turn, crate::minimap::Minimap::Off].map(|m| (Choice::Minimap(m), m.label().into())).to_vec(),
                            ),
                            (
                                "Minimap size".into(),
                                format!("{:.0} m", crate::minimap::view_m(settings.minimap_zoom)),
                                (0..3u8).map(|z| (Choice::MinimapZoom(z), format!("{:.0} m", crate::minimap::view_m(z)))).collect(),
                            ),
                            ]
                        };
                        draw_rows(panel, rows, &style, &mut note);
                        if screen == Screen::Voice && roster.is_empty() && voice_browser_line(cfg!(target_arch = "wasm32")).is_none() {
                            panel.spawn(text("Just you for now.", &style, 15.0, QUIET));
                        }
                    }
                    Screen::Bag => {
                        panel.spawn(text(bag::line(w.items.inventory.as_ref()), &style, 14.0, QUIET));
                        bag::list(panel, bag_list, &style, &mut note);
                    }
                    Screen::Inventory => {
                        // docs/design/build-prefabs-and-drag.md, section 3: drawn by `menu::blocks`
                        let no_shapes = ShapeMenu::default();
                        let shapes_now = shapes.as_deref().unwrap_or(&no_shapes);
                        let groups = inventory_groups(&w, &blocks, shapes_now);
                        let ctx = blocks::Ctx { w: &w, blocks: &blocks, assets: &assets, style: &style, shapes: shapes_now };
                        blocks::draw(panel, &mut menus, &mut icons, props.as_deref_mut(), &groups, &ctx, &mut note);
                        let name = match &w.hand_prop {
                            Some(p) => p.name.clone(),
                            None => {
                                let held = w.hotbar().get(w.slot).copied();
                                let base = held.map(|b| pretty(w.block_name(b))).unwrap_or_default();
                                // a shape family in hand (a stair, a slab) says so, not just its base
                                match shapes_now.held.as_ref().filter(|(b, _)| Some(*b) == held) {
                                    Some((_, family)) => format!("{base} {family}"),
                                    None => base,
                                }
                            }
                        };
                        panel.spawn(text(format!("In your hand: {name}"), &style, 15.0, INK));
                        let e = panel
                            .spawn(choice(BAG_TAB, button_node()))
                            .with_children(|b| {
                                b.spawn(text("Bag", &style, 15.0, INK));
                            })
                            .id();
                        note(e, BAG_TAB);
                    }
                }
            });
            if screen == Screen::Bag {
                bag::totals(panel, bag_totals, &style, &mut note);
                let e = panel
                    .spawn(choice(BLOCKS_TAB, button_node()))
                    .with_children(|b| {
                        b.spawn(text("Blocks", &style, 15.0, INK));
                    })
                    .id();
                note(e, BLOCKS_TAB);
            }
            if screen == Screen::Graphics {
                // one short line about the row that has focus (`show_hint`); its room is kept so the rows do not jump
                panel.spawn((text(" ", &style, 13.0, QUIET), FocusHint, Node { min_height: Val::Px(20.0), flex_shrink: 0.0, max_width: Val::Px(560.0), ..default() }));
            }
            // what the buttons do, for the device in use
            panel
                // the hints never give up their height to the rows above (the report screens scroll instead)
                .spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(18.0), margin: UiRect::top(Val::Px(6.0)), flex_shrink: 0.0, ..default() })
                .with_children(|bar| {
                    let confirm = match screen {
                        Screen::Controls => "Change",
                        Screen::Inventory => "Put in slot",
                        _ => "Select",
                    };
                    bar.spawn((hint_node(), Hint::with_label(Action::Confirm, confirm)));
                    if screen == Screen::Controls {
                        bar.spawn((hint_node(), Hint::with_label(Action::Alternate, "Reset")));
                    }
                    if screen == Screen::Inventory {
                        bar.spawn((hint_node(), Hint::with_label(Action::Alternate, "Shapes")));
                    }
                    if matches!(screen, Screen::Controls | Screen::Settings | Screen::Graphics | Screen::Inventory | Screen::Bag) {
                        bar.spawn((hint_node(), Hint::with_label(Action::TabNext, "Next tab")));
                    }
                    bar.spawn((hint_node(), Hint::with_label(Action::Back, "Back")));
                });
        });
    });
    // `VOX_MENU_FOCUS_LAST=1`: starts on the last button of the screen, to look at a long screen scrolled to its end
    let at_end = std::env::var_os("VOX_MENU_FOCUS_LAST").is_some_and(|v| !v.is_empty() && v != "0");
    if let Some(e) = if at_end { last.or(first) } else { wanted.or(first) } {
        focus.set(e, FocusCause::Navigated);
    }
}

/// The line under the Graphics rows.
#[derive(Component)]
struct FocusHint;

/// Fills the Graphics screen's hint line from the row that has focus (or the pointer over it).
fn show_hint(focus: Res<InputFocus>, choices: Query<&Choice>, gfx: Res<GraphicsFile>, mut line: Query<&mut Text, With<FocusHint>>) {
    let Ok(mut t) = line.single_mut() else { return };
    let want = match focus.get().and_then(|e| choices.get(e).ok()) {
        // the Frame generation row says what it is doing right now, when it is on in this run or the file
        Some(Choice::Gfx(g @ Gfx::FrameGen(_))) if !gfx.frame_status.is_empty() => gfx.frame_status.as_str(),
        Some(Choice::Gfx(g)) => graphics::hint(*g),
        _ => " ",
    };
    if t.0 != want {
        t.0 = want.to_string();
    }
}

// ---- voice (the rows are in `menu/rows.rs`)

/// The microphones and speakers on this machine, "Default" not included. This only lists them;
/// it opens nothing. The browser has none.
fn device_names() -> (Vec<String>, Vec<String>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        (crate::voice::capture::input_devices(), crate::voice::playback::output_devices())
    }
    #[cfg(target_arch = "wasm32")]
    {
        (Vec::new(), Vec::new())
    }
}

/// The next device in the list, cycling through "Default" (`None`) first. A device that is no
/// longer listed starts the cycle from the default.
fn cycle_device(current: Option<&str>, names: &[String], d: i8) -> Option<String> {
    let n = names.len() as i64 + 1;
    let at = current.and_then(|c| names.iter().position(|x| x == c)).map_or(0, |i| i as i64 + 1);
    let next = (at + d as i64).rem_euclid(n);
    if next == 0 { None } else { Some(names[next as usize - 1].clone()) }
}

/// A volume moved by 10 percent, kept in 0..=`max` (a tenth at a time, so no drift).
fn volume_step(v: f32, d: i8, max: f32) -> f32 {
    (((v + d as f32 * 0.1) * 10.0).round() / 10.0).clamp(0.0, max)
}

/// Applies one voice choice to the settings. Input volume goes up to 2; output volume up to 1,
/// the range the plugin keeps when it loads the file.
fn apply_voice(c: Choice, v: &mut VoiceSettings, inputs: &[String], outputs: &[String]) {
    match c {
        Choice::VoiceToggle(item) => match item {
            VoiceItem::Enable => v.enabled = !v.enabled,
            VoiceItem::Ptt => v.ptt = !v.ptt,
            VoiceItem::Channel => v.channel = next_channel(v.channel),
            _ => {}
        },
        Choice::VoiceStep(item, d) => match item {
            VoiceItem::DeviceIn => v.device_in = cycle_device(v.device_in.as_deref(), inputs, d),
            VoiceItem::DeviceOut => v.device_out = cycle_device(v.device_out.as_deref(), outputs, d),
            VoiceItem::InGain => v.in_gain = volume_step(v.in_gain, d, 2.0),
            VoiceItem::OutGain => v.out_gain = volume_step(v.out_gain, d, 1.0),
            _ => {}
        },
        Choice::Mute(id) => {
            // insert says whether it was new: an old one is heard again
            if !v.muted.insert(id) {
                v.muted.remove(&id);
            }
        }
        _ => {}
    }
}

// ---- moving focus, choosing

fn navigate(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    mut menus: ResMut<Menus>,
    choices: Query<&Choice>,
    mut nav: AutoDirectionalNavigator,
    mut visible: ResMut<InputFocusVisible>,
    hovered: Query<(Entity, &Hovered), (Changed<Hovered>, With<Choice>)>,
) {
    if *mode != UiMode::Menu || menus.capture.is_some() {
        return;
    }
    if let Some(dir) = actions.nav {
        visible.0 = true;
        // up or down off the Blocks screen's rows on screen scrolls its grid a row (menu::blocks)
        let focused = nav.manual_directional_navigation.focus.get().and_then(|e| choices.get(e).ok()).copied();
        let vertical = match dir {
            CompassOctant::South => Some(true),
            CompassOctant::North => Some(false),
            _ => None,
        };
        if let (Some(Screen::Inventory), Some(Choice::Block(id)), Some(down)) = (menus.top(), focused, vertical)
            && let Some(idx) = menus.grid.ids.iter().position(|i| *i == id)
            && let Some((scroll, to)) = blocks::edge_move(&menus.grid, idx, down)
        {
            menus.block_scroll = scroll;
            let target = menus.grid.ids[to];
            menus.focus_on(Screen::Inventory, Choice::Block(target));
            menus.dirty = true;
            return;
        }
        let _ = nav.navigate(dir);
    }
    for (e, h) in &hovered {
        if h.get() {
            // (the navigator holds the focus)
            nav.manual_directional_navigation.focus.set(e, FocusCause::Pressed);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn choose(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    mut menus: ResMut<Menus>,
    focus: Res<InputFocus>,
    choices: Query<&Choice>,
    mut clicked: ResMut<Clicked>,
    mut bindings: ResMut<Bindings>,
    mut settings: ResMut<InputSettings>,
    mut voice: Option<ResMut<VoiceSettings>>,
    emotes: (Option<ResMut<EmoteSettings>>, Option<ResMut<crate::LocalAvatar>>),
    mut w: ResMut<WorldClient>,
    mut shapes: Option<ResMut<ShapeMenu>>,
    active: Res<ActiveDevice>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
    (props, mut gfx): (Option<Res<PropMenu>>, ResMut<GraphicsFile>),
) {
    if *mode != UiMode::Menu || menus.capture.is_some() {
        return;
    }
    let mut chosen: Option<Choice> = None;
    if actions.just_pressed(Action::Confirm) {
        chosen = focus.get().and_then(|e| choices.get(e).ok()).copied();
    }
    if let Some(c) = clicked.0.take() {
        chosen = Some(c);
    }
    if actions.just_pressed(Action::Alternate) {
        if let Some(Choice::Bind(a)) = focus.get().and_then(|e| choices.get(e).ok()).copied() {
            bindings.reset(a);
            bindings::save(&bindings, &settings);
        }
    }
    let Some(c) = chosen else { return };
    match c {
        Choice::Resume => menus.close(),
        // a planet's card: travel there, the trip checked by the server
        Choice::World(i) => scenes::travel(i, &mut w, &mut menus),
        Choice::Gfx(g) => {
            gfx.apply(g);
            menus.dirty = true;
        }
        Choice::Travel(to) => {
            w.go_to(to);
            menus.close();
        }
        // an order stays on the page: the next Companions list shows it taken
        Choice::Order(agent, order) => w.send(&vox_core::wire::ToServer::Order { agent, order }),
        // the server answers each with a fresh bag, which the screen redraws on
        Choice::Equip(k) => w.equip(k.as_str()),
        Choice::Unequip(slot) => w.unequip(slot),
        Choice::Use(k) => w.use_item(k.as_str()),
        Choice::Drop(k) => w.drop_item(k.as_str(), 1),
        Choice::Respawn => {
            w.respawn();
            menus.close();
        }
        Choice::Open(s) => {
            menus.open(s);
        }
        Choice::Tab(s) => menus.switch(s),
        Choice::Leave => leave(&mut exit),
        Choice::Bind(a) => {
            menus.capture = Some(Capture { action: a, gamepad: active.is_gamepad(), armed: false, started: time.elapsed_secs() });
        }
        Choice::ResetAll => {
            *bindings = Bindings::default();
            bindings::save(&bindings, &settings);
        }
        Choice::InvertY => {
            settings.invert_y = !settings.invert_y;
            bindings::save(&bindings, &settings);
        }
        Choice::Nintendo => {
            settings.nintendo_confirm = !settings.nintendo_confirm;
            bindings::save(&bindings, &settings);
        }
        Choice::Minimap(m) => {
            settings.minimap = m;
            bindings::save(&bindings, &settings);
        }
        Choice::MinimapZoom(z) => {
            settings.minimap_zoom = z.min(2);
            bindings::save(&bindings, &settings);
        }
        Choice::Adjust(s, d) => {
            let d = d as f32;
            match s {
                Setting::MouseLook => settings.mouse_look = (settings.mouse_look + d * 0.0005).clamp(0.0005, 0.02),
                Setting::StickLook => settings.stick_look = (settings.stick_look + d * 0.2).clamp(0.4, 8.0),
                Setting::DeadZone => settings.dead_zone = (settings.dead_zone + d * 0.02).clamp(0.02, 0.5),
            }
            bindings::save(&bindings, &settings);
        }
        Choice::VoiceToggle(_) | Choice::VoiceStep(..) | Choice::Mute(_) => {
            if let Some(v) = voice.as_deref_mut() {
                // (the plugin saves the change and opens or closes the devices)
                let (inputs, outputs) = device_names();
                apply_voice(c, v, &inputs, &outputs);
                menus.dirty = true;
            }
        }
        Choice::Block(id) => {
            let slot = w.slot;
            w.set_hotbar(slot, id);
            w.hand_prop = None;
            w.hand_print = None;
            if let Some(s) = shapes.as_deref_mut() {
                s.held = None;
            }
            blocks::recent_push(&mut menus.recent, id);
            menus.shapes_open = None;
            menus.dirty = true;
        }
        Choice::Family(base, i) => {
            // a family holds its base in the slot and remembers the family, which a place click then builds
            let fam = shapes.as_deref().and_then(|s| s.families_of(w.block_name(base)).get(i).cloned());
            if let Some(fam) = fam {
                let slot = w.slot;
                w.set_hotbar(slot, base);
                w.hand_prop = None;
                if let Some(s) = shapes.as_deref_mut() {
                    s.held = Some((base, fam));
                }
                blocks::recent_push(&mut menus.recent, base);
            }
            // back to the grid, on the block the shape came from
            menus.shapes_open = None;
            menus.focus_on(Screen::Inventory, Choice::Block(base));
            menus.dirty = true;
        }
        Choice::BlockGroup(i) => {
            menus.block_group = i as i32;
            menus.block_scroll = 0;
            menus.shapes_open = None;
            menus.dirty = true;
        }
        Choice::Prop(k) => {
            if let Some(p) = props.as_deref().and_then(|p| p.props.get(k)) {
                w.hand_prop = Some(p.clone());
            }
            menus.dirty = true;
        }
        Choice::Blueprint(k) => {
            let main = menus.print_main.get(&k).copied();
            crate::client::stamp::take(&mut w, k, main);
            if let Some(s) = shapes.as_deref_mut() {
                s.held = None;
            }
            menus.dirty = true;
        }
        Choice::PropPage(step) => {
            let pages = pages_of(props.as_deref().map_or(0, |p| p.props.len()), PROPS_PER_PAGE);
            menus.prop_page = page_step(menus.prop_page, step, pages);
            menus.dirty = true;
        }
        Choice::Slot(i) => {
            if i < w.hotbar().len() {
                w.slot = i;
                w.hand_prop = None;
                w.hand_print = None;
                // a family in hand is the slot's, so the slot changing takes it away (as the wheel's quick pick does)
                if let Some(s) = shapes.as_deref_mut() {
                    s.held = None;
                }
            }
            menus.dirty = true;
        }
        Choice::EmoteSlot(i) => {
            menus.emote_slot = i;
            menus.dirty = true;
        }
        Choice::EmoteGroup(g) => {
            menus.emote_group = g;
            menus.dirty = true;
        }
        Choice::EmotePick(k) => {
            // (EmotePlugin saves the change)
            if let (Some(mut e), Some(a)) = emotes {
                emotes::put(&mut e, menus.emote_slot, menus.emote_group, k, &a.clips);
            }
        }
        Choice::EmotePlay => {
            if let (Some(e), Some(mut a)) = emotes {
                a.emote = e.slots.get(menus.emote_slot).cloned();
                menus.close();
            }
        }
    }
}

/// Out of the world: the app closes on the desktop; the browser goes back to the start page.
fn leave(exit: &mut MessageWriter<AppExit>) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = exit;
        if let Some(win) = web_sys::window() {
            let _ = win.location().set_href("/");
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    exit.write(AppExit::Success);
}

/// Waiting for a new binding: the next key or mouse button (keyboard), or gamepad button.
/// Escape, or six seconds, cancels.
#[allow(clippy::too_many_arguments)]
fn capture(
    mut menus: ResMut<Menus>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut bindings: ResMut<Bindings>,
    settings: Res<InputSettings>,
    time: Res<Time<Real>>,
    mut notes: Query<&mut Text, With<CaptureNote>>,
) {
    let Some(mut c) = menus.capture else {
        for mut t in &mut notes {
            if !t.0.is_empty() {
                t.0.clear();
            }
        }
        return;
    };
    let say = format!("Press the new {} for {}. Esc cancels.", if c.gamepad { "button" } else { "key" }, c.action.label());
    for mut t in &mut notes {
        if t.0 != say {
            t.0 = say.clone();
        }
    }
    let anything_held = keys.get_pressed().next().is_some()
        || mouse.get_pressed().next().is_some()
        || pads.iter().any(|p| p.get_pressed().next().is_some());
    if !c.armed {
        if !anything_held {
            c.armed = true;
        }
        menus.capture = Some(c);
        return;
    }
    if keys.just_pressed(KeyCode::Escape) || time.elapsed_secs() - c.started > 6.0 {
        menus.capture = None;
        menus.dirty = true;
        return;
    }
    let got = if c.gamepad {
        pads.iter().find_map(|p| p.get_just_pressed().next().copied()).map(Input::Pad)
    } else {
        keys.get_just_pressed()
            .find(|k| bindings::bindable(**k))
            .map(|k| Input::Key(*k))
            .or_else(|| mouse.get_just_pressed().find(|m| bindings::mouse_name(**m).is_some()).map(|m| Input::Mouse(*m)))
    };
    if let Some(i) = got {
        let i = match i {
            Input::Pad(b) if settings.nintendo_confirm => Input::Pad(bindings::nintendo_swap(b)),
            other => other,
        };
        bindings.set(c.action, i);
        bindings::save(&bindings, &settings);
        menus.capture = None;
        menus.dirty = true;
    }
}

/// Focused choices stand out: a bright frame (always with a controller, and with the mouse
/// over them).
fn style_focus(focus: Res<InputFocus>, mut q: Query<(Entity, &mut BackgroundColor, &mut BorderColor, Has<theme::Quiet>), With<Choice>>) {
    let f = focus.get();
    for (e, mut bg, mut border, quiet) in &mut q {
        let on = Some(e) == f;
        let (want_bg, want_edge) = match (on, quiet) {
            (true, _) => (BUTTON_FOCUS, EDGE_FOCUS),
            (false, true) => (CLEAR, CLEAR),
            (false, false) => (BUTTON, EDGE),
        };
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
        let want = BorderColor::all(want_edge);
        if *border != want {
            *border = want;
        }
    }
}

/// The choice the mouse last clicked, until `choose` acts on it.
#[derive(Resource, Default)]
pub struct Clicked(Option<Choice>);

use blocks::PROPS_PER_PAGE;

/// The Blocks screen's groups (its tabs), read from the world's blocks: see [`group_bases`].
fn inventory_groups<'a>(w: &WorldClient, blocks: &'a Blocks, shapes: &ShapeMenu) -> Vec<(Option<&'a str>, Vec<u16>)> {
    let hidden = hidden_names(blocks.palette.as_ref());
    // the groups by name, from the palette (the server's ids are its own: see `wheel::ShapeMenu`)
    let groups: HashMap<&str, Option<&'a str>> =
        blocks.palette.as_ref().map_or_else(HashMap::new, |p| p.defs.iter().map(|d| (d.name.as_str(), d.group.as_deref())).collect());
    // the All blocks wheel's list (no liquid, no hole of a pack's range), less the hidden blocks
    let listed: Vec<(u16, &str, Option<&'a str>)> = all_blocks(w)
        .into_iter()
        .filter(|id| inventory_shows(w.block_name(*id), w.is_liquid(*id), &hidden))
        .map(|id| {
            let name = w.block_name(id);
            (id, name, groups.get(name).copied().flatten())
        })
        .collect();
    group_bases(&listed, shapes)
}

/// The Blocks screen's groups from `(id, name, group)` in id order (liquids and hidden blocks already
/// left out), in the block wheel's order (see `wheel::block_pages`): the blocks without a group first,
/// then each group in the order its first block appears. A group lists its bases only: a variant is
/// in no group, and a base's shape families are reached through the base (`block_entries`).
fn group_bases<'a>(listed: &[(u16, &str, Option<&'a str>)], shapes: &ShapeMenu) -> Vec<(Option<&'a str>, Vec<u16>)> {
    let mut groups: Vec<(Option<&'a str>, Vec<u16>)> = Vec::new();
    for (entry, group) in block_entries(listed, shapes) {
        // a family's entry is listed beside its base, so only the bases (the block entries) count here
        let Entry::Block(id) = entry else { continue };
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((group, vec![id])),
        }
    }
    // a stable sort keeps first-appearance order, and `None` sorts first
    groups.sort_by_key(|(g, _)| g.is_some());
    groups
}

/// The name of a group's tab: the palette's group name, or "Other" for the blocks without one.
fn tab_label(group: Option<&str>) -> String {
    group.map_or_else(|| "Other".to_string(), pretty)
}

/// The tab a stored group index means, wrapped round the `n` groups there are (round the ends).
fn wrap_group(group: i32, n: usize) -> usize {
    group.rem_euclid(n.max(1) as i32) as usize
}

/// Whether the Blocks screen lists a block: not a liquid, and not hidden (`BlockDef::hidden`), the
/// same rule as the block wheel.
fn inventory_shows(name: &str, liquid: bool, hidden: &HashSet<&str>) -> bool {
    !liquid && !hidden.contains(name)
}

/// How many pages `n` items take at `per_page` each (at least one, so an empty list still has a page).
fn pages_of(n: usize, per_page: usize) -> usize {
    n.div_ceil(per_page).max(1)
}

/// The page `step` pages from `page`, kept to the pages there are.
fn page_step(page: usize, step: i8, pages: usize) -> usize {
    (page as i64 + step as i64).clamp(0, pages.saturating_sub(1) as i64) as usize
}

/// A click lands on the deepest thing under the pointer (often a choice's text) and climbs up
/// through its parents: the first one that is a choice is what was chosen.
fn clicked(ev: On<PointerClick>, choices: Query<&Choice>, mut clicked: ResMut<Clicked>) {
    if let Ok(c) = choices.get(ev.entity) {
        clicked.0 = Some(*c);
    }
}

/// The menus. Needs [`crate::input::InputPlugin`] and [`crate::hud::HudPlugin`].
pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DirectionalNavigationPlugin>() {
            app.add_plugins(DirectionalNavigationPlugin);
        }
        scroll::plugin(app);
        app.init_resource::<Menus>().init_resource::<Clicked>().init_resource::<GraphicsFile>().add_observer(clicked).add_systems(Update, (sync_dlss, sync_frame_generation, show_hint)).add_systems(
            Update,
            // before the hints: `build` despawns the old menu with its hints, and a hint's redraw
            // queued earlier in the frame would then act on a despawned entity and panic (seen in
            // tools/dev/support_e2e.sh); ordered, the despawn is applied before the hints look
            (open_close, scenes::spawn_pick, capture, blocks::keys, build, navigate, choose, style_focus, scenes::show_planet, blocks::detail, travel_map::style_map).chain().before(crate::input::hints::update_hints),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        let mut w = WorldClient::new(Some("ws://127.0.0.1:7780/ws".into()), "Tester".into());
        w.ready = true;
        app.insert_resource(w)
            .init_resource::<Actions>()
            .init_resource::<Menus>()
            .init_resource::<UiMode>()
            .add_systems(Update, open_close);
        app
    }

    fn press(app: &mut App, a: Action) {
        let mut acts = Actions::default();
        acts.press(a);
        app.insert_resource(acts);
        app.update();
        app.insert_resource(Actions::default());
        app.update();
    }

    fn top(app: &App) -> Option<Screen> {
        app.world().resource::<Menus>().top()
    }

    #[test]
    fn menu_opens_backs_out_and_closes() {
        let mut app = app();
        press(&mut app, Action::Menu);
        assert_eq!(top(&app), Some(Screen::Pause));
        assert_eq!(*app.world().resource::<UiMode>(), UiMode::Menu);
        app.world_mut().resource_mut::<Menus>().open(Screen::Controls);
        press(&mut app, Action::Back);
        assert_eq!(top(&app), Some(Screen::Pause), "back one screen");
        press(&mut app, Action::Back);
        assert_eq!(top(&app), None);
        assert_eq!(*app.world().resource::<UiMode>(), UiMode::Game);
    }

    #[test]
    fn inventory_toggles_and_start_closes_everything() {
        let mut app = app();
        press(&mut app, Action::Inventory);
        assert_eq!(top(&app), Some(Screen::Inventory));
        press(&mut app, Action::Inventory);
        assert_eq!(top(&app), None);
        press(&mut app, Action::Menu);
        app.world_mut().resource_mut::<Menus>().open(Screen::Settings);
        press(&mut app, Action::Menu);
        assert_eq!(top(&app), None, "Start closes every screen");
    }

    /// An app that runs the real `choose` system on clicks (see `click`).
    fn clicking() -> App {
        let mut app = app();
        app.add_message::<AppExit>()
            .init_resource::<bevy::input_focus::InputFocus>()
            .init_resource::<Clicked>()
            .init_resource::<Bindings>()
            .init_resource::<ActiveDevice>()
            .init_resource::<GraphicsFile>()
            .init_resource::<Time<Real>>()
            .insert_resource(InputSettings::default())
            .add_systems(Update, choose);
        app
    }

    fn click(app: &mut App, c: Choice) {
        app.world_mut().resource_mut::<Clicked>().0 = Some(c);
        app.update();
    }

    #[test]
    fn bag_menu_opens_from_pause_and_back_leaves_it() {
        let mut app = app();
        press(&mut app, Action::Menu);
        assert!(pause_items(false, false).contains(&("Bag", Choice::Open(Screen::Bag))));
        app.world_mut().resource_mut::<Menus>().open(Screen::Bag);
        assert_eq!(top(&app), Some(Screen::Bag));
        press(&mut app, Action::Back);
        assert_eq!(top(&app), Some(Screen::Pause), "back leaves the Bag");
    }

    #[test]
    fn bag_menu_round_trips_with_blocks_never_stack_screens() {
        let mut app = clicking();
        press(&mut app, Action::Inventory);
        assert_eq!(top(&app), Some(Screen::Inventory));
        let depth = app.world().resource::<Menus>().stack.len();
        for _ in 0..3 {
            // the real buttons on each screen, and the tab key between them
            click(&mut app, BAG_TAB);
            assert_eq!(top(&app), Some(Screen::Bag));
            press(&mut app, Action::TabNext);
            assert_eq!(top(&app), Some(Screen::Inventory));
            click(&mut app, BAG_TAB);
            click(&mut app, BLOCKS_TAB);
            assert_eq!(top(&app), Some(Screen::Inventory));
            assert_eq!(app.world().resource::<Menus>().stack.len(), depth, "a round trip adds no screen");
        }
        press(&mut app, Action::Back);
        assert_eq!(top(&app), None, "one Back leaves the menu");
    }

    #[test]
    fn bag_menu_inventory_key_closes_it_as_on_blocks() {
        let mut app = app();
        app.world_mut().resource_mut::<Menus>().open(Screen::Bag);
        press(&mut app, Action::Inventory);
        assert_eq!(top(&app), None);
    }

    #[test]
    fn tabs_switch_between_controls_and_settings() {
        let mut app = app();
        press(&mut app, Action::Menu);
        app.world_mut().resource_mut::<Menus>().open(Screen::Controls);
        press(&mut app, Action::TabNext);
        assert_eq!(top(&app), Some(Screen::Settings));
        press(&mut app, Action::TabPrev);
        assert_eq!(top(&app), Some(Screen::Controls));
    }

    #[test]
    fn voice_enable_toggle_changes_the_setting() {
        let mut v = VoiceSettings::default();
        assert!(!v.enabled, "voice is off by default");
        apply_voice(Choice::VoiceToggle(VoiceItem::Enable), &mut v, &[], &[]);
        assert!(v.enabled);
        apply_voice(Choice::VoiceToggle(VoiceItem::Enable), &mut v, &[], &[]);
        assert!(!v.enabled);
    }

    #[test]
    fn voice_device_lists_cycle_from_default() {
        let names = vec!["A mic".to_string(), "B mic".to_string()];
        assert_eq!(cycle_device(None, &names, 1), Some("A mic".into()));
        assert_eq!(cycle_device(Some("A mic"), &names, 1), Some("B mic".into()));
        assert_eq!(cycle_device(Some("B mic"), &names, 1), None, "wraps to Default");
        assert_eq!(cycle_device(None, &names, -1), Some("B mic".into()));
        assert_eq!(cycle_device(Some("gone"), &names, 1), Some("A mic".into()), "unplugged starts over");
        assert_eq!(cycle_device(None, &[], 1), None, "no devices: stays on Default");
    }

    #[test]
    fn voice_volumes_step_by_ten_percent_and_clamp() {
        assert!((volume_step(0.5, 1, 2.0) - 0.6).abs() < 1e-6);
        assert!((volume_step(0.0, -1, 2.0)).abs() < 1e-6, "not below zero");
        assert!((volume_step(2.0, 1, 2.0) - 2.0).abs() < 1e-6, "input stops at 2");
        assert!((volume_step(1.0, 1, 1.0) - 1.0).abs() < 1e-6, "output stops at 1");
    }

    #[test]
    fn mute_choice_toggles_one_player_and_leaves_the_rest() {
        let mut v = VoiceSettings::default();
        apply_voice(Choice::Mute(7), &mut v, &[], &[]);
        assert!(v.muted.contains(&7));
        apply_voice(Choice::Mute(9), &mut v, &[], &[]);
        apply_voice(Choice::Mute(7), &mut v, &[], &[]);
        assert!(!v.muted.contains(&7), "a second choice hears them again");
        assert!(v.muted.contains(&9), "other players keep their state");
    }

    #[test]
    fn mute_rows_follow_the_roster_with_state_and_a_cap() {
        let roster: Vec<(u32, String)> = (1..=13).map(|i| (i, format!("P{i}"))).collect();
        let muted: HashSet<u32> = [2].into_iter().collect();
        let rows = mute_rows(&roster, &muted);
        assert_eq!(rows.len(), MUTE_ROWS_MAX, "capped at twelve");
        assert_eq!(rows[0].0, "Mute P1");
        assert_eq!(rows[0].2, vec![(Choice::Mute(1), "Heard".to_string())]);
        assert_eq!(rows[1].2, vec![(Choice::Mute(2), "Muted".to_string())]);
        assert!(mute_rows(&[], &muted).is_empty(), "nobody here: no rows");
    }

    #[test]
    fn voice_browser_line_only_in_the_browser() {
        assert_eq!(voice_browser_line(true), Some("Voice is not available in the browser yet."));
        assert_eq!(voice_browser_line(false), None);
    }

    #[test]
    fn voice_rows_reach_every_setting() {
        let rows = voice_rows(&VoiceSettings::default());
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].0, "Enable voice");
        let choices: Vec<Choice> = rows.iter().flat_map(|r| r.2.iter().map(|b| b.0)).collect();
        assert!(choices.contains(&Choice::VoiceToggle(VoiceItem::Enable)));
        assert!(choices.contains(&Choice::VoiceStep(VoiceItem::DeviceIn, 1)));
        assert!(choices.contains(&Choice::VoiceStep(VoiceItem::DeviceOut, -1)));
        assert!(choices.contains(&Choice::VoiceStep(VoiceItem::InGain, 1)));
        assert!(choices.contains(&Choice::VoiceStep(VoiceItem::OutGain, -1)));
        assert!(choices.contains(&Choice::VoiceToggle(VoiceItem::Ptt)));
        assert!(choices.contains(&Choice::VoiceToggle(VoiceItem::Channel)));
    }

    #[test]
    fn no_menus_while_watching_or_loading() {
        let mut app = app();
        app.world_mut().resource_mut::<WorldClient>().ready = false;
        press(&mut app, Action::Menu);
        assert_eq!(top(&app), None);
    }

    #[test]
    fn props_page_in_sixes_and_stop_at_the_ends() {
        assert_eq!(pages_of(0, PROPS_PER_PAGE), 1);
        assert_eq!(pages_of(6, PROPS_PER_PAGE), 1);
        assert_eq!(pages_of(7, PROPS_PER_PAGE), 2);
        assert_eq!(page_step(0, -1, 3), 0, "no page before the first");
        assert_eq!(page_step(0, 1, 3), 1);
        assert_eq!(page_step(2, 1, 3), 2, "no page after the last");
    }

    #[test]
    fn the_blocks_screen_skips_liquids_and_hidden_blocks() {
        use crate::blocks::{BlockDef, Palette};
        let def = |json: &str| -> BlockDef { serde_json::from_str(json).expect("a block def parses") };
        let palette = Palette {
            size: 0.25,
            defs: vec![def(r#"{"name": "sodden_dirt", "top": "mud", "hidden": true}"#), def(r#"{"name": "mud", "top": "mud"}"#)],
        };
        let hidden = hidden_names(Some(&palette));
        assert!(!inventory_shows("sodden_dirt", false, &hidden), "a hidden block is off the Blocks screen");
        assert!(inventory_shows("mud", false, &hidden));
        assert!(!inventory_shows("water", true, &hidden), "a liquid is off it too");
        assert!(inventory_shows("anything", false, &hidden_names(None)), "no palette: nothing is hidden");
    }

    #[test]
    fn blocks_groups_list_in_first_appearance_order_ungrouped_first() {
        let listed: Vec<(u16, &str, Option<&str>)> = vec![(1, "a", Some("stone")), (2, "b", None), (3, "c", Some("wood")), (4, "d", Some("stone")), (5, "e", None)];
        assert_eq!(group_bases(&listed, &ShapeMenu::default()), vec![(None, vec![2, 5]), (Some("stone"), vec![1, 4]), (Some("wood"), vec![3])]);
    }

    #[test]
    fn blocks_tabs_wrap_round_the_groups() {
        assert_eq!(wrap_group(0, 8), 0);
        assert_eq!(wrap_group(8, 8), 0, "past the last tab is the first");
        assert_eq!(wrap_group(-1, 8), 7, "before the first is the last");
        assert_eq!(wrap_group(3, 0), 0, "no groups: no tab");
        assert_eq!(tab_label(None), "Other");
        assert_eq!(tab_label(Some("ore")), "Ore");
    }

    #[test]
    fn blocks_groups_of_the_real_palette_fit_three_screens_and_list_no_variant() {
        use vox_core::shape::{Families, variant_of};
        let base = crate::files::base();
        let blocks_json = std::fs::read_to_string(base.join("data/blocks.json")).expect("data/blocks.json");
        let shapes_json = std::fs::read_to_string(base.join("data/shapes.json")).expect("data/shapes.json");
        let pal = crate::blocks::Palette::load(&base.join("data/blocks.json")).expect("the palette");
        let menu = ShapeMenu::from_palette(&pal, &blocks_json, &shapes_json).expect("the families");
        let hidden = hidden_names(Some(&pal));
        let listed: Vec<(u16, &str, Option<&str>)> = pal
            .defs
            .iter()
            .filter(|d| inventory_shows(&d.name, false, &hidden))
            .map(|d| (pal.id(&d.name).expect("a palette name has an id"), d.name.as_str(), d.group.as_deref()))
            .collect();
        let groups = group_bases(&listed, &menu);
        assert!(groups.len() > 2, "the palette has several groups");
        let names = vox_core::palette_names(&blocks_json).expect("the base names");
        let fams = Families::parse(&shapes_json, &names).expect("the families");
        let mut bases = 0;
        for (group, ids) in &groups {
            // the grid scrolls, but no group should need more than three screens of rows
            let (cols, _) = blocks::geometry(*group);
            assert!(ids.len().div_ceil(cols) <= 3 * blocks::ROWS, "{group:?} has {} bases", ids.len());
            for id in ids {
                let name = pal.def(*id).expect("a def").name.as_str();
                assert!(variant_of(name, &fams, &names).is_none(), "{name} is a variant, not a top-level entry");
                bases += 1;
            }
        }
        let expected = listed.iter().filter(|(_, n, _)| variant_of(n, &fams, &names).is_none()).count();
        assert_eq!(bases, expected, "every base is in a group, once");
    }
}