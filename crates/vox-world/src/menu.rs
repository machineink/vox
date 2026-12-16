//! Menus you can drive with a controller alone: the pause menu, controls (rebinding),
//! settings, and the inventory (in a creative world, every block to put in your hotbar).
//!
//! Each screen is a set of focusable choices laid out in rows and columns; the d-pad, the left
//! stick or the arrow keys move focus to the nearest choice that way (Bevy's directional
//! navigation), Confirm chooses, Back goes back a screen and Menu (Start) closes them all. The
//! mouse works on the same screens: hovering focuses, clicking chooses. While a menu is open
//! [`UiMode::Menu`] tells the game to leave the input alone.

use std::{collections::{HashMap, HashSet}, sync::Arc};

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
mod blocks;
mod graphics;
mod rows;
mod scenes;
mod theme;
mod travel_map;
pub use graphics::{Gfx, GraphicsFile};
pub use scenes::{PLANETS, place_name};
use theme::{BUTTON, BUTTON_FOCUS, CLEAR, EDGE, EDGE_FOCUS, INK, PANEL, QUIET};
use rows::*;
pub use rows::step_emote;

/// A screen of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Pause,
    Inventory,
    Controls,
    Settings,
    Voice,
    Emotes,
    /// Send a report: the support bundle's summary and files, Save, and (later) Send
    Report,
    /// Show everything: one file of the report's text at a time, in a scroll area
    ReportText,
    /// the waypoints you found, to travel to from the one you stand at (docs/design/waypoints.md)
    Travel,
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
            Screen::Controls => "Controls",
            Screen::Settings => "Settings",
            Screen::Voice => "Voice",
            Screen::Emotes => "Emotes",
            Screen::Report => "Send a report",
            Screen::ReportText => "Everything in the report",
            Screen::Travel => "Travel",
            Screen::Title => "Vox",
            Screen::Worlds => "Worlds",
            Screen::Graphics => "Graphics",
        }
    }
}

/// What the Send a report screen shows. The menu cannot build a bundle (it does not know the
/// game's folder or logs), so vox-client fills this in from [`SupportRequest`]s.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct SupportReport {
    /// the bundle's summary, as the player reads it
    pub summary: String,
    /// each file of the bundle and its size in bytes
    pub files: Vec<(String, usize)>,
    /// where Save wrote the zip, once it has
    pub saved: Option<String>,
    /// what went wrong with the last build or Save
    pub error: Option<String>,
    /// open the screen once, at the start, because a crash record is waiting
    pub once: bool,
    /// the bytes behind the summary are shown, so Send may send them (set with the summary)
    pub shown: bool,
    /// a send is on its way
    pub sending: bool,
    /// the directory kept the bundle: its id, and the page to finish the report on
    pub sent: Option<SupportSent>,
    /// each file's name and text, read back from the bytes the screen shows (Show everything)
    pub texts: Arc<Vec<(String, String)>>,
    /// the performance capture's line: the seconds left while one runs, else the last one's
    /// headline (filled in by vox-client; none before the first)
    pub capture: Option<String>,
    /// a performance capture is running, so Capture performance is not offered again
    pub capturing: bool,
}

/// A bundle the directory kept: its id, and the page the player finishes the report on.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct SupportSent {
    pub id: String,
    pub page: String,
}

/// Whether Send may be pressed: the bundle the screen shows is there, nothing is being sent, and
/// nothing was sent for it yet. Send is never on before the player has seen the contents.
pub fn can_send(report: &SupportReport) -> bool {
    report.shown && !report.sending && report.sent.is_none()
}

/// Columns a long line is wrapped at on the Show everything screen.
pub const WRAP_COLUMNS: usize = 100;
/// Rows one page of a file's text shows. A page is the most the screen draws at once, so a long log
/// costs no more to draw than a short one; the page buttons move between pages.
pub const PAGE_ROWS: usize = 200;
/// How far one wheel notch or one Scroll button moves the Show everything text, in pixels.
const SCROLL_STEP: f32 = 48.0;

/// One page of a file's text, as the Show everything screen draws it.
#[derive(Debug, PartialEq, Eq)]
pub struct TextPage {
    /// the page's rows, long lines already wrapped
    pub rows: Vec<String>,
    /// which page this is, counted from 0 (a page past the last is the last one)
    pub page: usize,
    /// how many pages the text has (at least one, even for an empty text)
    pub pages: usize,
}

/// The page `page` of `text`: every line wrapped at [`WRAP_COLUMNS`] characters (by characters, so a
/// multi-byte character is never cut in two), cut into pages of [`PAGE_ROWS`] rows.
pub fn text_page(text: &str, page: usize) -> TextPage {
    let rows: Vec<String> = text.lines().flat_map(wrap_line).collect();
    let pages = rows.len().div_ceil(PAGE_ROWS).max(1);
    let page = page.min(pages - 1);
    let rows = rows.into_iter().skip(page * PAGE_ROWS).take(PAGE_ROWS).collect();
    TextPage { rows, page, pages }
}

/// A line as rows of at most [`WRAP_COLUMNS`] characters. An empty line is one empty row.
fn wrap_line(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars.chunks(WRAP_COLUMNS).map(|c| c.iter().collect()).collect()
}

/// `at` moved by `step`, kept within the `count` items there are (an empty list keeps 0).
pub fn step_within(at: usize, step: i32, count: usize) -> usize {
    let last = count.saturating_sub(1) as i64;
    (at as i64 + i64::from(step)).clamp(0, last) as usize
}

/// The wheel and the Scroll buttons move the Show everything screen's text, and the wheel the Send a
/// report screen's contents. The scroll area is rebuilt with each page, so its position starts at
/// the top of every page.
fn report_text_scroll(actions: Res<Actions>, mut menus: ResMut<Menus>, mut views: Query<&mut ScrollPosition, With<TextScroll>>) {
    let wheel = if actions.scroll.is_finite() && actions.scroll != 0.0 { -actions.scroll.signum() * SCROLL_STEP } else { 0.0 };
    let by = std::mem::take(&mut menus.text_scroll) + wheel;
    if by == 0.0 || !matches!(menus.top(), Some(Screen::ReportText | Screen::Report)) {
        return;
    }
    for mut at in &mut views {
        at.0.y = (at.0.y + by).max(0.0);
    }
}

/// Work the menu asks vox-client to do with the game's folder (see [`SupportReport`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportRequest {
    /// the screen opened: build the summary and file list again
    Refresh,
    /// Save to file
    Save,
    /// Send the bundle the screen showed to vox.fail (only after the player pressed Send)
    Send,
    /// the screen was left: the records it showed are seen
    Seen,
    /// Capture performance: time the next frames, then open this screen again with `capture.json`
    Capture,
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
    /// the Send a report screen's contents, filled in by vox-client
    pub report: SupportReport,
    /// requests for vox-client, taken by it each frame
    pub support_requests: Vec<SupportRequest>,
    /// the Send a report screen has been on screen while the player was in a world
    report_shown: bool,
    /// the file the Show everything screen shows (an index into `report.texts`)
    text_file: usize,
    /// the page of that file the Show everything screen shows
    text_page: usize,
    /// pixels the text is to move (from the Scroll buttons), taken by the scroll system
    text_scroll: f32,
    /// open the title screen when the player is first in a world (set by vox-client at a desktop start)
    pub title_once: bool,
}

impl Menus {
    /// Leaving the Send a report screen says the records it showed are seen. That needs the player
    /// to leave it (`by_player`) and the screen to have been on screen in a world: a screen closed
    /// while the world loads was never shown. Going Back from Show everything to the report also
    /// counts (the player has read the files); a second `Seen` on leaving the report after that is
    /// harmless, as nothing is left unseen.
    fn report_left(&mut self, by_player: bool) {
        let shown = std::mem::take(&mut self.report_shown);
        if by_player && shown && matches!(self.top(), Some(Screen::Report | Screen::ReportText)) {
            self.support_requests.push(SupportRequest::Seen);
        }
    }
    /// Opens the Send a report screen once, when a crash record is waiting and the player is in a
    /// world. Until then the request waits, so the screen is not opened over the loading screen.
    pub fn take_report_once(&mut self, in_world: bool) -> bool {
        if in_world && std::mem::take(&mut self.report.once) {
            self.open(Screen::Report);
            true
        } else {
            false
        }
    }
    /// Redraws the top screen after vox-client changed what it shows.
    pub fn changed(&mut self) {
        self.dirty = true;
    }
    pub fn open(&mut self, s: Screen) {
        self.stack.push(s);
        self.dirty = true;
    }
    pub fn back(&mut self) {
        self.report_left(true);
        self.stack.pop();
        self.capture = None;
        self.dirty = true;
    }
    pub fn close(&mut self) {
        self.report_left(true);
        self.stack.clear();
        self.capture = None;
        self.dirty = true;
    }
    /// Closes every screen because the player is not in a world (loading, or watching). That is
    /// not the player leaving, so it marks no record seen.
    fn close_unplayed(&mut self) {
        self.report_left(false);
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
    /// Opens the Show everything screen at the first file's first page.
    pub fn open_text(&mut self) {
        self.text_file = 0;
        self.text_page = 0;
        self.open(Screen::ReportText);
    }
    /// How many pages the file the Show everything screen shows has.
    fn text_pages(&self) -> usize {
        let file = self.text_file.min(self.report.texts.len().saturating_sub(1));
        self.report.texts.get(file).map_or(1, |(_, body)| text_page(body, 0).pages)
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
    /// make this quick slot the current one
    Slot(usize),
    /// step the emote in this slot of the emote wheel through the character's clips
    Emote(usize, i8),
    /// ask vox-client to save the support bundle to a file (the Send a report screen)
    SupportSave,
    /// ask vox-client to send the support bundle to vox.fail (the Send a report screen)
    SupportSend,
    /// open the Show everything screen (the Send a report screen)
    TextShow,
    /// start a performance capture (the Send a report screen); the menu closes while it runs
    PerfCapture,
    /// the next or previous file on the Show everything screen, by this step
    TextFile(i8),
    /// the next or previous page of the file on the Show everything screen, by this step
    TextPage(i8),
    /// scroll the Show everything text by this many Scroll steps (down is positive)
    TextScroll(i8),
    /// travel to this waypoint (the Travel screen)
    Travel(crate::client::WayId),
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
/// The scroll area of the Show everything screen's text, moved by the wheel and the Scroll buttons.
#[derive(Component)]
struct TextScroll;
#[derive(Component)]
struct CaptureNote;

/// What the menu last drew, so it redraws only when something it shows has changed.
#[derive(Default)]
struct Seen {
    device: Option<u32>,
    /// the other players, on the Voice screen only
    roster: Vec<(u32, String)>,
}


/// What the Send a report screen says about consent. It says only what is true: the program removes
/// what it can, and the player can read every file first.
const CONSENT: &str = "You can read every file before you send it. We remove what we can (passwords, tokens, addresses, your home folder name); read it and do not send if you see something private.";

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

/// The Send a report screen's contents: as wide as the panel lets them be, and the one part of the
/// screen that gives up height (it scrolls) when the window is short.
fn report_body() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(8.0),
        width: Val::Percent(100.0),
        max_width: Val::Px(1100.0),
        min_height: Val::Px(48.0),
        flex_shrink: 1.0,
        overflow: Overflow::scroll_y(),
        ..default()
    }
}

/// A row of buttons that wraps onto a second row when the panel is narrow, and never gives up its
/// height to the rows above it, so the buttons stay on screen.
fn button_bar() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(12.0),
        row_gap: Val::Px(8.0),
        width: Val::Percent(100.0),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The Send a report screen's buttons: Save, Show everything once there is something to show,
/// Capture performance unless one is running, and Send while the bundle shown may be sent.
pub fn report_items(report: &SupportReport) -> Vec<(&'static str, Choice)> {
    let mut items: Vec<(&str, Choice)> = vec![("Save to file", Choice::SupportSave)];
    if !report.texts.is_empty() {
        items.push(("Show everything", Choice::TextShow));
    }
    if !report.capturing {
        items.push(("Capture performance", Choice::PerfCapture));
    }
    if report.sent.is_none() && !report.sending && can_send(report) {
        items.push(("Send to vox.fail", Choice::SupportSend));
    }
    items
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
fn pause_items(at_waypoint: bool) -> Vec<(&'static str, Choice)> {
    [
        ("Resume", Choice::Resume),
        ("Travel", Choice::Open(Screen::Travel)),
        ("Respawn", Choice::Respawn),
        ("Blocks", Choice::Open(Screen::Inventory)),
        ("Worlds", Choice::Open(Screen::Worlds)),
        ("Controls", Choice::Open(Screen::Controls)),
        ("Emotes", Choice::Open(Screen::Emotes)),
        ("Voice", Choice::Open(Screen::Voice)),
        ("Settings", Choice::Open(Screen::Settings)),
        ("Send a report", Choice::Open(Screen::Report)),
        ("Leave world", Choice::Leave),
    ]
    .into_iter()
    .filter(|(_, c)| cfg!(not(target_arch = "wasm32")) || !matches!(c, Choice::Open(Screen::Report)))
    .filter(|(_, c)| at_waypoint || !matches!(c, Choice::Open(Screen::Travel)))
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
) {
    if crate::talk::talking(views.as_deref()) { return } // an open talk has the input (talk.rs)
    let playing = in_world(&w);
    // the Send a report screen counts as shown once it is on screen in a world
    if playing && menus.top() == Some(Screen::Report) {
        menus.report_shown = true;
    }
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
    } else if actions.just_pressed(Action::Menu) || (actions.just_pressed(Action::Inventory) && menus.top() == Some(Screen::Inventory)) {
        menus.close();
    } else if actions.just_pressed(Action::TabNext) || actions.just_pressed(Action::TabPrev) {
        let step = if actions.just_pressed(Action::TabNext) { 1 } else { -1 };
        match menus.top() {
            Some(s @ (Screen::Controls | Screen::Settings | Screen::Graphics)) => menus.switch(next_tab(s, step)),
            Some(Screen::Inventory) => menus.step_group(step),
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
type Extra<'w> = (Option<Res<'w, VoiceSettings>>, Option<Res<'w, EmoteSettings>>, Option<ResMut<'w, PropMenu>>, Option<ResMut<'w, ShapeMenu>>, Option<Res<'w, crate::entities::WorldEntities>>, ResMut<'w, GraphicsFile>);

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
    let (voice, emotes, mut props, mut shapes, entities, mut gfx) = extra;
    // a copy, so the screen's closures do not borrow the menus
    let report = menus.report.clone();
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
    let redraw = menus.dirty
        || roster_changed
        || (device_changed && menus.top() == Some(Screen::Controls) && menus.capture.is_none())
        || (bindings.is_changed() && menus.top() == Some(Screen::Controls))
        || (settings.is_changed() && menus.top() == Some(Screen::Settings))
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
        if Some(c) == want_focus {
            wanted = Some(e);
        }
    };
    if matches!(screen, Screen::Title | Screen::Pause | Screen::Worlds) {
        let ctx = scenes::Ctx { style: &style, w: &w, pause: pause_items(here.is_some()) };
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
                row_gap: Val::Px(if matches!(screen, Screen::Inventory | Screen::Report | Screen::ReportText) { 10.0 } else { 14.0 }),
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
            match screen {
                Screen::Pause => {
                    for (label, c) in [
                        ("Resume", Choice::Resume),
                        ("Travel", Choice::Open(Screen::Travel)),
                        ("Respawn", Choice::Respawn),
                        ("Blocks", Choice::Open(Screen::Inventory)),
                        ("Controls", Choice::Open(Screen::Controls)),
                        ("Emotes", Choice::Open(Screen::Emotes)),
                        ("Voice", Choice::Open(Screen::Voice)),
                        ("Settings", Choice::Open(Screen::Settings)),
                        ("Leave world", Choice::Leave),
                    ]
                    .into_iter()
                    // no Send a report entry: reports go from the launcher (sent on their own when
                    // its setting says so), and the screen still opens once after a crash
                    // Travel only while you stand at a waypoint you found
                    .filter(|(_, c)| here.is_some() || !matches!(c, Choice::Open(Screen::Travel)))
                    {
                        let e = panel
                            .spawn(choice(c, Node { width: Val::Px(260.0), ..button_node() }))
                            .with_children(|b| {
                                b.spawn(text(label, &style, 18.0, INK));
                            })
                            .id();
                        note(e, c);
                    }
                });
            }
            match screen {
                // drawn on the whole window by `scenes`, above
                Screen::Title | Screen::Pause | Screen::Worlds => {}
                Screen::Controls => {
                    panel.spawn(text(
                        if gamepad { "Controller: choose an action, then press its new button" } else { "Keyboard and mouse: choose an action, then press its new key" },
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
                Screen::Report => {
                    // the contents scroll inside what the window leaves them and the buttons stay
                    // below, so the screen fits however short the window is: a Steam Deck's
                    // 1280 x 800 at UI scale 1.25 is 640 high, a 960 x 540 window 432
                    panel
                        .spawn((report_body(), ScrollPosition::default(), TextScroll))
                        .with_children(|body| {
                            if report.summary.is_empty() {
                                body.spawn(text("Reading the game's folder...", &style, 16.0, QUIET));
                            }
                            for line in report.summary.lines() {
                                body.spawn(text(line, &style, 14.0, QUIET));
                            }
                            if !report.files.is_empty() {
                                let files: Vec<String> = report.files.iter().map(|(name, bytes)| format!("{name} ({bytes} bytes)")).collect();
                                body.spawn(text(files.join("   "), &style, 13.0, QUIET));
                            }
                            body.spawn(text(CONSENT, &style, 13.0, QUIET));
                            body.spawn(text("Sends these files to vox.fail. Kept privately for 30 days. Privacy: https://vox.fail/help#privacy", &style, 13.0, QUIET));
                        });
                    // what just happened stays above the buttons, outside the scrolling part, so a
                    // short window never hides a sent report's id or an error
                    let mut status: Vec<(String, f32, Color)> = Vec::new();
                    if let Some(line) = &report.capture {
                        status.push((line.clone(), 14.0, INK));
                    }
                    if let Some(path) = &report.saved {
                        status.push((format!("Saved to {path}"), 15.0, INK));
                    }
                    if let Some(err) = &report.error {
                        status.push((err.clone(), 15.0, INK));
                    }
                    if let Some(sent) = &report.sent {
                        status.push((format!("Sent: {}", sent.id), 15.0, INK));
                        status.push((format!("To finish your report, open {} in a browser.", sent.page), 14.0, QUIET));
                    } else if report.sending {
                        status.push(("Sending...".into(), 15.0, QUIET));
                    } else if !can_send(&report) {
                        status.push(("Send (after the contents show)".into(), 16.0, QUIET));
                    }
                    for (line, size, colour) in status {
                        panel.spawn((text(line, &style, size, colour), Node { flex_shrink: 0.0, ..default() }));
                    }
                    panel.spawn(button_bar()).with_children(|bar| {
                        for (label, c) in report_items(&report) {
                            let e = bar
                                .spawn(choice(c, Node { width: Val::Px(210.0), ..button_node() }))
                                .with_children(|b| {
                                    b.spawn(text(label, &style, 17.0, INK));
                                })
                                .id();
                            note(e, c);
                        }
                    });
                }
                Screen::ReportText => {
                    // one file at a time; the file and page are kept within what there is
                    let count = report.texts.len();
                    let file = menus.text_file.min(count.saturating_sub(1));
                    match report.texts.get(file) {
                        None => {
                            panel.spawn(text("There is nothing to show. Go back and make the report again.", &style, 16.0, QUIET));
                        }
                        Some((name, body)) => {
                            let page = text_page(body, menus.text_page);
                            panel.spawn(text(
                                format!("File {} of {count}: {name}. Page {} of {}; lines longer than {WRAP_COLUMNS} characters wrap.", file + 1, page.page + 1, page.pages),
                                &style,
                                14.0,
                                INK,
                            ));
                            // the rows scroll inside what the window leaves them, never wider than
                            // the panel, so a page of them never takes the screen or the buttons
                            panel
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Column,
                                        width: Val::Percent(100.0),
                                        max_width: Val::Px(860.0),
                                        max_height: Val::Vh(56.0),
                                        min_height: Val::Px(48.0),
                                        flex_shrink: 1.0,
                                        overflow: Overflow::scroll_y(),
                                        padding: UiRect::right(Val::Px(10.0)),
                                        ..default()
                                    },
                                    ScrollPosition::default(),
                                    TextScroll,
                                ))
                                .with_children(|rows| {
                                    if page.rows.is_empty() {
                                        rows.spawn(text("(empty)", &style, 13.0, QUIET));
                                    }
                                    for row in &page.rows {
                                        rows.spawn(text(row.as_str(), &style, 13.0, QUIET));
                                    }
                                });
                            let mut items: Vec<(&str, Choice)> = vec![
                                ("Previous file", Choice::TextFile(-1)),
                                ("Next file", Choice::TextFile(1)),
                                ("Scroll up", Choice::TextScroll(-1)),
                                ("Scroll down", Choice::TextScroll(1)),
                            ];
                            if page.pages > 1 {
                                items.extend([("Previous page", Choice::TextPage(-1)), ("Next page", Choice::TextPage(1))]);
                            }
                            // one row that wraps: two rows of two on a narrow window, one of four on a wide one
                            panel.spawn(button_bar()).with_children(|bar| {
                                for (label, c) in items {
                                    let e = bar
                                        .spawn(choice(c, Node { width: Val::Px(170.0), ..button_node() }))
                                        .with_children(|b| {
                                            b.spawn(text(label, &style, 16.0, INK));
                                        })
                                        .id();
                                    note(e, c);
                                }
                            });
                        }
                    }
                }
                Screen::Settings | Screen::Voice | Screen::Emotes | Screen::Travel | Screen::Graphics => {
                    let rows: Vec<Row> = if screen == Screen::Graphics {
                        gfx.load_once();
                        panel.spawn(text("Saved to settings.toml. These take effect the next time the game starts.", &style, 14.0, QUIET));
                        if let Some(p) = &gfx.problem {
                            panel.spawn(text(p.clone(), &style, 14.0, theme::ACCENT));
                        }
                        graphics::rows(&gfx.settings, &gfx.display)
                    } else if screen == Screen::Travel {
                        let ways = w.found_waypoints(entities.as_deref().unwrap_or(&no_entities));
                        let rows = travel_rows(&ways, here, w.feet());
                        panel.spawn(text(travel_line(here.is_some(), rows.is_empty()), &style, 14.0, QUIET));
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
                    } else if screen == Screen::Emotes {
                        panel.spawn(text("The emote wheel: hold B, or D-pad left on a controller. Kept on this device.", &style, 14.0, QUIET));
                        emotes.as_deref().map(emote_rows).unwrap_or_default()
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
                        panel.spawn(text("Nobody else is here.", &style, 15.0, QUIET));
                    }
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
                }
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
                    if matches!(screen, Screen::Controls | Screen::Settings | Screen::Graphics | Screen::Inventory) {
                        bar.spawn((hint_node(), Hint::with_label(Action::TabNext, "Next tab")));
                    }
                    bar.spawn((hint_node(), Hint::with_label(Action::Back, "Back")));
                });
        });
    });
    if let Some(e) = wanted.or(first) {
        focus.set(e, FocusCause::Navigated);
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
    emotes: (Option<ResMut<EmoteSettings>>, Option<Res<crate::LocalAvatar>>),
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
        // a planet's card shows its page when it has focus; choosing it does nothing more yet
        Choice::World(_) => {}
        Choice::Gfx(g) => {
            gfx.apply(g);
            menus.dirty = true;
        }
        Choice::Travel(to) => {
            w.go_to(to);
            menus.close();
        }
        Choice::Respawn => {
            w.respawn();
            menus.close();
        }
        Choice::Open(s) => {
            if s == Screen::Report {
                menus.support_requests.push(SupportRequest::Refresh);
            }
            menus.open(s);
        }
        Choice::Leave => leave(&mut exit),
        Choice::SupportSave => menus.support_requests.push(SupportRequest::Save),
        Choice::SupportSend => menus.support_requests.push(SupportRequest::Send),
        Choice::TextShow => menus.open_text(),
        Choice::PerfCapture => {
            // the run times play, not this screen: vox-client opens it again when the run ends
            menus.support_requests.push(SupportRequest::Capture);
            menus.close();
        }
        Choice::TextFile(d) => {
            menus.text_file = step_within(menus.text_file, i32::from(d), menus.report.texts.len());
            menus.text_page = 0;
            menus.changed();
        }
        Choice::TextPage(d) => {
            menus.text_page = step_within(menus.text_page, i32::from(d), menus.text_pages());
            menus.changed();
        }
        Choice::TextScroll(d) => menus.text_scroll += f32::from(d) * SCROLL_STEP,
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
        Choice::Emote(i, step) => {
            // (EmotePlugin saves the change)
            let (mut e, avatar) = emotes;
            if let Some(e) = e.as_deref_mut()
                && let Some(current) = e.slots.get(i).cloned()
            {
                let clips = avatar.as_ref().map(|a| a.clips.as_slice()).unwrap_or_default();
                e.slots[i] = step_emote(&current, step, clips);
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
    let say = format!("Press the new {} for {} (Esc to cancel)", if c.gamepad { "button" } else { "key" }, c.action.label());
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
        app.init_resource::<Menus>().init_resource::<Clicked>().init_resource::<GraphicsFile>().add_observer(clicked).add_systems(
            Update,
            // before the hints: `build` despawns the old menu with its hints, and a hint's redraw
            // queued earlier in the frame would then act on a despawned entity and panic (seen in
            // tools/dev/support_e2e.sh); ordered, the despawn is applied before the hints look
            (open_close, capture, blocks::keys, build, navigate, choose, style_focus, scenes::show_planet, blocks::detail, travel_map::style_map, report_text_scroll).chain().before(crate::input::hints::update_hints),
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
    fn leaving_the_report_screen_says_its_records_are_seen() {
        let mut menus = Menus::default();
        menus.open(Screen::Pause);
        menus.open(Screen::Report);
        // open_close marks the screen shown once it is on screen in a world
        menus.report_shown = true;
        menus.back();
        assert_eq!(menus.support_requests, vec![SupportRequest::Seen]);
        // closing from the report says so too, once
        menus.open(Screen::Report);
        menus.report_shown = true;
        menus.close();
        assert_eq!(menus.support_requests, vec![SupportRequest::Seen, SupportRequest::Seen]);
        // leaving another screen says nothing
        menus.open(Screen::Pause);
        menus.back();
        assert_eq!(menus.support_requests.len(), 2);
    }

    #[test]
    fn a_report_closed_while_loading_is_not_seen() {
        let mut menus = Menus::default();
        // opened and closed before the player was in a world: never shown, never seen
        menus.open(Screen::Report);
        menus.close_unplayed();
        assert_eq!(menus.top(), None);
        menus.open(Screen::Report);
        menus.back();
        assert!(menus.support_requests.is_empty());
        // shown, then the world is lost: that is not the player leaving, so nothing is marked
        menus.open(Screen::Report);
        menus.report_shown = true;
        menus.close_unplayed();
        assert!(menus.support_requests.is_empty());
    }

    #[test]
    fn a_report_waiting_for_a_record_opens_only_in_a_world() {
        let mut menus = Menus::default();
        menus.report.once = true;
        // not ready yet: nothing opens, the request waits and no record is marked
        assert!(!menus.take_report_once(false));
        assert_eq!(menus.top(), None);
        assert!(menus.report.once);
        assert!(menus.support_requests.is_empty());
        // in a world it opens, once
        assert!(menus.take_report_once(true));
        assert_eq!(menus.top(), Some(Screen::Report));
        assert!(!menus.take_report_once(true));
        assert_eq!(menus.stack.len(), 1);
    }

    #[test]
    fn send_is_off_until_the_contents_show_and_once_only() {
        let mut report = SupportReport::default();
        assert!(!can_send(&report));
        // a summary alone is not the bytes: Send waits for the shown flag
        report.summary = "Vox\n".into();
        assert!(!can_send(&report));
        report.shown = true;
        assert!(can_send(&report));
        // not again while a send is on its way, or after it has an id
        report.sending = true;
        assert!(!can_send(&report));
        report.sending = false;
        report.sent = Some(SupportSent { id: "S-0123ABCD".into(), page: "https://vox.fail/?report=bug&support=S-0123ABCD".into() });
        assert!(!can_send(&report));
    }

    #[test]
    fn capture_performance_is_offered_unless_a_run_is_going() {
        let mut report = SupportReport::default();
        let names = |r: &SupportReport| report_items(r).into_iter().map(|(_, c)| c).collect::<Vec<_>>();
        assert_eq!(names(&report), vec![Choice::SupportSave, Choice::PerfCapture]);
        report.summary = "Vox\n".into();
        report.shown = true;
        report.texts = Arc::new(vec![("manifest.json".into(), "{}".into())]);
        assert_eq!(names(&report), vec![Choice::SupportSave, Choice::TextShow, Choice::PerfCapture, Choice::SupportSend]);
        report.capturing = true;
        assert!(!names(&report).contains(&Choice::PerfCapture), "not twice at once");
    }

    #[test]
    fn the_report_screen_has_its_title() {
        assert_eq!(Screen::Report.title(), "Send a report");
    }

    #[test]
    fn a_long_text_pages_by_rows_and_wraps_long_lines() {
        assert_eq!(text_page("one\ntwo", 0), TextPage { rows: vec!["one".into(), "two".into()], page: 0, pages: 1 });
        // a 250-character line is three rows; with 199 one-row lines that is 202 rows: two pages
        let long = format!("{}\n{}", "x".repeat(250), vec!["y"; 199].join("\n"));
        let first = text_page(&long, 0);
        assert_eq!((first.pages, first.rows.len()), (2, PAGE_ROWS));
        assert_eq!(first.rows[2].len(), 50);
        let last = text_page(&long, 1);
        assert_eq!((last.page, last.rows.len()), (1, 2));
        // a page past the last one is the last one
        assert_eq!(text_page(&long, 9).page, 1);
    }

    #[test]
    fn wrapping_never_cuts_a_character_and_an_empty_text_is_one_page() {
        let page = text_page(&"é".repeat(150), 0);
        assert_eq!((page.pages, page.rows.len()), (1, 2));
        assert_eq!(page.rows[0].chars().count(), WRAP_COLUMNS);
        assert_eq!(text_page("", 0), TextPage { rows: Vec::new(), page: 0, pages: 1 });
    }

    #[test]
    fn stepping_stays_within_the_list() {
        assert_eq!(step_within(0, -1, 3), 0);
        assert_eq!(step_within(1, 1, 3), 2);
        assert_eq!(step_within(2, 1, 3), 2);
        assert_eq!(step_within(0, 1, 0), 0);
    }

    #[test]
    fn leaving_the_contents_screen_says_the_records_are_seen() {
        let mut menus = Menus::default();
        menus.open(Screen::Report);
        menus.report_shown = true;
        menus.open_text();
        menus.report_shown = true;
        menus.close();
        assert_eq!(menus.support_requests, vec![SupportRequest::Seen]);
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

    #[test]
    fn emotes_step_round_the_clips() {
        let clips: Vec<String> = ["Sleep", "Talk", "Victory"].iter().map(|s| s.to_string()).collect();
        assert_eq!(step_emote("Talk", 1, &clips), "Victory");
        assert_eq!(step_emote("Victory", 1, &clips), "Sleep", "round the end");
        assert_eq!(step_emote("Sleep", -1, &clips), "Victory");
        assert_eq!(step_emote("Gone", 1, &clips), "Sleep", "one it doesn't have starts at the beginning");
        assert_eq!(step_emote("Gone", -1, &clips), "Victory");
        assert_eq!(step_emote("Victory", 1, &[]), crate::emote::DEFAULT_EMOTES[1], "no clips known: the defaults");
    }
}