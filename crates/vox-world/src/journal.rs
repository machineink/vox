//! The quest tracker: the player's quests as the world last told them (`ToClient::Quests`, kept in
//! [`AgentViews::quests`]), and the corner of the screen that shows the first quest still under
//! way: its title, the step it is on and how far along that step is. The minimap's markers for the
//! same quests are drawn by `crate::minimap`.
//!
//! The journal is the panel the Journal action (J) opens: the quests under way, each with its steps
//! (the one you are on marked, the ones behind you struck through), then the ones that are done. The
//! world sends only the step you are on, so the others are numbered, not named. The game is in
//! [`UiMode::Menu`] while the panel is open; Back, Menu or Journal close it.
//!
//! A step may have no marker (the world does not know where it points, or it is done in another
//! world); the tracker shows the step's text all the same, and the minimap draws nothing for it.
//! The text is plain functions, tested without Bevy.

use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine, MouseScrollUnit},
    math::CompassOctant,
    prelude::*,
    text::Strikethrough,
};
use vox_core::wire::{self, QuestView};

use crate::{
    agents::AgentViews,
    client::WorldClient,
    hud::{FRAME, HudIdle},
    input::{
        Action, Actions, UiMode,
        hints::{Hint, HintStyle, hint_node, pixel_shadow},
    },
};

/// Keeps a quest list the world sent, if it is one to use ([`wire::sane_quests`]); a list that is
/// not is refused whole and the last one stays.
pub fn on_quests(views: &mut AgentViews, v: Vec<QuestView>) {
    if wire::sane_quests(&v) {
        views.quests = v;
    }
}

/// The first quest still under way, if any: the one the tracker shows.
pub fn first_active(quests: &[QuestView]) -> Option<&QuestView> {
    quests.iter().find(|q| !q.done)
}

/// What the tracker says of one quest: its title, then its step's text, with how far along the
/// step is when it counts something ("Fell the ghouls 2/5"). A finished quest says it is done.
pub fn tracker_line(q: &QuestView) -> String {
    if q.done {
        return format!("{}\nDone", q.title);
    }
    if q.need > 0 { format!("{}\n{} {}/{}", q.title, q.text, q.have, q.need) } else { format!("{}\n{}", q.title, q.text) }
}

/// The tracker's text for a whole list: the first active quest's line, or nothing (so the tracker
/// is hidden) when none is under way.
pub fn tracker_text(quests: &[QuestView]) -> String {
    first_active(quests).map(tracker_line).unwrap_or_default()
}

/// The widest the tracker grows, in UI pixels, before its text wraps.
const WIDTH_PX: f32 = 260.0;

#[derive(Component)]
struct TrackerRoot;
#[derive(Component)]
struct TrackerText;

fn spawn(mut commands: Commands, style: Res<HintStyle>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                // top right, under the performance overlay (vox_hud, on by default, drawn over
                // anything under it) as the build panel is (`client::pad_build`); the loot strip is
                // at the bottom right
                right: Val::Px(14.0),
                top: Val::Px(176.0),
                max_width: Val::Px(WIDTH_PX),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(FRAME),
            Pickable::IGNORE,
            Visibility::Hidden,
            TrackerRoot,
        ))
        .with_children(|c| {
            c.spawn((
                Text::new(""),
                TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(14.0), ..default() },
                TextColor(Color::srgb(0.98, 0.9, 0.55)),
                pixel_shadow(),
                TrackerText,
            ));
        });
}

/// Whether the tracker is drawn: in game mode, in a world you play in, with the HUD awake, and not
/// while the pad build panel is up (it takes the same corner).
pub fn tracker_shown(playing: bool, in_game: bool, hud_idle: bool, building: bool) -> bool {
    playing && in_game && !hud_idle && !building
}

fn update(
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    idle: Res<HudIdle>,
    agents: Res<AgentViews>,
    build: Option<Res<crate::client::pad_build::PadBuild>>,
    mut root: Query<&mut Visibility, With<TrackerRoot>>,
    mut text: Query<&mut Text, With<TrackerText>>,
) {
    let Ok(mut vis) = root.single_mut() else { return };
    let shown = tracker_shown(w.active() && !w.watch, *mode == UiMode::Game, idle.hidden, build.is_some_and(|b| b.on));
    let want = if shown { tracker_text(&agents.quests) } else { String::new() };
    let show = if want.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    if *vis != show {
        *vis = show;
    }
    if let Ok(mut t) = text.single_mut()
        && t.0 != want
        && !want.is_empty()
    {
        t.0 = want;
    }
}

// ---- the journal panel

/// How a row of the journal is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// a section's name: "Under way" or "Done"
    Heading,
    /// the name of a quest under way
    Title,
    /// a step you have done: struck through
    StepDone,
    /// the step you are on
    StepNow,
    /// a step still ahead
    StepNext,
    /// the name of a finished quest
    Finished,
    /// a plain note ("No quests yet.")
    Note,
}

/// The journal's rows for a quest list: what each says and how it is drawn. Quests under way come
/// first, each with a row per step; then the finished ones, by title. The world sends only the step
/// you are on, so the others read "Step 1", "Step 3".
pub fn journal_rows(quests: &[QuestView]) -> Vec<(RowKind, String)> {
    let (done, active): (Vec<&QuestView>, Vec<&QuestView>) = quests.iter().partition(|q| q.done);
    let mut rows = Vec::new();
    if quests.is_empty() {
        rows.push((RowKind::Note, "No quests yet.".to_string()));
        return rows;
    }
    if active.is_empty() {
        rows.push((RowKind::Note, "Nothing under way.".to_string()));
    } else {
        rows.push((RowKind::Heading, "Under way".to_string()));
    }
    for q in active {
        rows.push((RowKind::Title, q.title.clone()));
        for i in 0..q.steps {
            rows.push(match i.cmp(&q.step) {
                std::cmp::Ordering::Less => (RowKind::StepDone, format!("x Step {}", u16::from(i) + 1)),
                std::cmp::Ordering::Equal if q.need > 0 => (RowKind::StepNow, format!("> {} {}/{}", q.text, q.have, q.need)),
                std::cmp::Ordering::Equal => (RowKind::StepNow, format!("> {}", q.text)),
                std::cmp::Ordering::Greater => (RowKind::StepNext, format!("- Step {}", u16::from(i) + 1)),
            });
        }
    }
    if !done.is_empty() {
        rows.push((RowKind::Heading, "Done".to_string()));
        rows.extend(done.into_iter().map(|q| (RowKind::Finished, q.title.clone())));
    }
    rows
}

/// The journal's text, a line per row (see [`journal_rows`]).
pub fn journal_lines(quests: &[QuestView]) -> Vec<String> {
    journal_rows(quests).into_iter().map(|(_, text)| text).collect()
}

/// Whether the panel is open.
#[derive(Resource, Default)]
pub struct Open(bool);

/// Is the journal open? (`menu::open_close` leaves the input to it while it is, as it does to a
/// talk, so the menus do not open over it and the mode stays Menu all frame.)
pub fn is_open(open: Option<&Open>) -> bool {
    open.is_some_and(|o| o.0)
}

/// Whether a press of Journal opens the panel now: in a world you play in, in game mode, with no
/// talk open. Not in keyboard build mode, where J is the stand-in for a shoulder button
/// (`client::pad_build`, as combat mode leaves Z alone there).
fn may_open(playing: bool, talking: bool, game_mode: bool, keyboard_building: bool) -> bool {
    playing && !talking && game_mode && !keyboard_building
}

#[derive(Component)]
struct JournalPanel;
#[derive(Component)]
struct JournalList;

/// What the panel drew last, so it is rebuilt only when the rows or the open state change.
#[derive(Default)]
struct Drawn {
    panel: Option<Entity>,
    rows: Vec<(RowKind, String)>,
}

const PANEL: Color = Color::srgba(0.05, 0.06, 0.09, 0.9);
/// The panel's width, in UI pixels.
const PANEL_WIDTH_PX: f32 = 480.0;
/// What a step of the d-pad scrolls, in UI pixels.
const NAV_STEP_PX: f32 = 48.0;

/// Opens the panel on Journal and closes it on Back, Menu or Journal. It runs before the menus'
/// open and close and takes the closing buttons for the frame, so the Menu press that closes the
/// journal does not also open the pause menu. A world you leave, or a talk, closes it too.
fn keys(
    mut open: ResMut<Open>,
    mut actions: ResMut<Actions>,
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    views: Option<Res<AgentViews>>,
    build: Option<Res<crate::client::pad_build::PadBuild>>,
    device: Option<Res<crate::input::ActiveDevice>>,
) {
    let keyboard_building = build.is_some_and(|b| b.on) && !device.is_some_and(|d| d.is_gamepad());
    let playing = crate::menu::in_world(&w);
    let talking = crate::talk::talking(views.as_deref());
    if open.0 {
        let close = [Action::Back, Action::Menu, Action::Journal].into_iter().any(|a| actions.just_pressed(a));
        if close {
            for a in [Action::Back, Action::Menu, Action::Journal] {
                actions.block(a);
            }
        }
        if close || !playing || talking {
            open.0 = false;
        }
    } else if actions.just_pressed(Action::Journal) && may_open(playing, talking, *mode == UiMode::Game, keyboard_building) {
        open.0 = true;
    }
}

/// Puts the game in [`UiMode::Menu`] on the frame the panel opens, after the menus' open and
/// close. From then on `open_close` returns early while the journal is open ([`is_open`]) and
/// leaves the mode alone, so it is Menu all frame.
fn hold_mode(open: Res<Open>, mut mode: ResMut<UiMode>) {
    if open.0 && *mode != UiMode::Menu {
        *mode = UiMode::Menu;
    }
}

fn draw(open: Res<Open>, agents: Res<AgentViews>, style: Option<Res<HintStyle>>, mut drawn: Local<Drawn>, mut commands: Commands) {
    let rows = if open.0 { journal_rows(&agents.quests) } else { Vec::new() };
    let want = open.0;
    if want == drawn.panel.is_some() && rows == drawn.rows {
        return;
    }
    if let Some(e) = drawn.panel.take() {
        commands.entity(e).try_despawn();
    }
    drawn.rows = rows.clone();
    // (a rebuild puts the list back at the top; quests change rarely, so a scrolled list jumping
    // back is accepted)
    if !want {
        return;
    }
    let font = |px: f32| TextFont {
        font: style.as_ref().map(|s| s.font.clone()).map(Into::into).unwrap_or_default(),
        font_size: bevy::text::FontSize::Px(px),
        ..default()
    };
    let root = commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            Pickable::IGNORE,
            JournalPanel,
            Name::new("journal panel"),
        ))
        .id();
    let card = commands
        .spawn((
            Node {
                width: Val::Px(PANEL_WIDTH_PX),
                max_width: Val::Percent(94.0),
                max_height: Val::Percent(80.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(16.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            ChildOf(root),
        ))
        .id();
    commands.spawn((Text::new("Journal"), font(20.0), TextColor(Color::WHITE), pixel_shadow(), ChildOf(card)));
    let list = commands
        .spawn((
            Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..default() },
            ScrollPosition::default(),
            JournalList,
            ChildOf(card),
        ))
        .id();
    for (kind, text) in rows {
        let (px, colour, indent) = match kind {
            RowKind::Heading => (15.0, Color::srgb(0.75, 0.85, 1.0), 0.0),
            RowKind::Title => (17.0, Color::WHITE, 0.0),
            RowKind::StepDone => (15.0, Color::srgb(0.55, 0.57, 0.62), 14.0),
            RowKind::StepNow => (15.0, Color::srgb(0.98, 0.9, 0.55), 14.0),
            RowKind::StepNext => (15.0, Color::srgb(0.8, 0.82, 0.88), 14.0),
            RowKind::Finished => (15.0, Color::srgb(0.65, 0.67, 0.72), 0.0),
            RowKind::Note => (15.0, Color::srgb(0.8, 0.82, 0.88), 0.0),
        };
        let row = commands
            .spawn((Node { margin: UiRect::left(Val::Px(indent)), ..default() }, Text::new(text), font(px), TextColor(colour), ChildOf(list)))
            .id();
        if kind == RowKind::StepDone {
            commands.entity(row).insert(Strikethrough);
        }
    }
    commands.spawn((hint_node(), Hint::with_label(Action::Back, "Close"), ChildOf(card)));
    drawn.panel = Some(root);
}

/// Scrolls the list by the wheel or the d-pad, kept inside it (as the bag's list does).
fn scroll(
    open: Res<Open>,
    wheel: Res<AccumulatedMouseScroll>,
    per_line: Res<MouseScrollPixelsPerLine>,
    actions: Res<Actions>,
    mut lists: Query<(&ComputedNode, &mut ScrollPosition), With<JournalList>>,
) {
    let Ok((list, mut pos)) = lists.single_mut() else { return };
    if !open.0 {
        return;
    }
    let max = ((list.content_size().y - list.size().y) * list.inverse_scale_factor()).max(0.0);
    let notch = match wheel.unit {
        MouseScrollUnit::Line => wheel.delta.y * **per_line,
        MouseScrollUnit::Pixel => wheel.delta.y,
    };
    let step = match actions.nav {
        Some(CompassOctant::North) => -NAV_STEP_PX,
        Some(CompassOctant::South) => NAV_STEP_PX,
        _ => 0.0,
    };
    let y = (pos.y - notch + step).clamp(0.0, max);
    if pos.y != y {
        pos.y = y;
    }
}

/// The quest tracker, top right, and the journal panel. Needs [`crate::agents::AgentsPlugin`]
/// (which keeps the quests) and [`crate::input::InputPlugin`] (the HUD's font and the journal's
/// key). Added by `vox-client` only.
pub struct JournalPlugin;

impl Plugin for JournalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Open>().init_resource::<MouseScrollPixelsPerLine>().add_systems(Startup, spawn).add_systems(
            Update,
            (
                update,
                keys.before(crate::menu::open_close),
                // after the menus' open and close, which set the mode back to Game; before the
                // hints draw the panel's Back button
                (hold_mode, draw, scroll).chain().after(crate::menu::open_close).before(crate::input::hints::update_hints),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quest(id: &str, step: u8, have: u16, need: u16, done: bool) -> QuestView {
        QuestView {
            id: id.into(),
            title: format!("Quest {id}"),
            step_id: "s".into(),
            step,
            steps: 3,
            text: "Fell the ghouls".into(),
            have,
            need,
            done,
            marker: None,
        }
    }

    #[test]
    fn journal_tracker_line_counts_a_step_that_counts() {
        assert_eq!(tracker_line(&quest("a", 1, 2, 5, false)), "Quest a\nFell the ghouls 2/5");
    }

    #[test]
    fn journal_tracker_line_has_no_counts_on_a_plain_step() {
        assert_eq!(tracker_line(&quest("a", 0, 0, 0, false)), "Quest a\nFell the ghouls");
    }

    #[test]
    fn journal_tracker_line_says_done() {
        assert_eq!(tracker_line(&quest("a", 2, 0, 0, true)), "Quest a\nDone");
    }

    #[test]
    fn journal_tracker_text_is_empty_without_quests() {
        assert_eq!(tracker_text(&[]), "");
    }

    #[test]
    fn journal_tracker_text_skips_done_quests() {
        let list = [quest("a", 2, 0, 0, true), quest("b", 0, 1, 4, false), quest("c", 0, 0, 0, false)];
        assert_eq!(tracker_text(&list), "Quest b\nFell the ghouls 1/4");
        assert_eq!(tracker_text(&list[..1]), "", "all done: nothing shown");
    }

    #[test]
    fn journal_tracker_hides_when_idle_in_a_menu_watching_or_building() {
        assert!(tracker_shown(true, true, false, false));
        assert!(!tracker_shown(false, true, false, false), "no world or watching");
        assert!(!tracker_shown(true, false, false, false), "in a menu");
        assert!(!tracker_shown(true, true, true, false), "HUD idle");
        assert!(!tracker_shown(true, true, false, true), "the build panel has the corner");
    }

    #[test]
    fn journal_lines_say_so_with_no_quests() {
        assert_eq!(journal_lines(&[]), ["No quests yet."]);
    }

    #[test]
    fn journal_lines_mark_the_step_you_are_on() {
        let lines = journal_lines(&[quest("a", 1, 2, 5, false)]);
        assert_eq!(lines, ["Under way", "Quest a", "x Step 1", "> Fell the ghouls 2/5", "- Step 3"]);
        let rows = journal_rows(&[quest("a", 1, 2, 5, false)]);
        let kinds: Vec<RowKind> = rows.iter().map(|r| r.0).collect();
        assert_eq!(kinds, [RowKind::Heading, RowKind::Title, RowKind::StepDone, RowKind::StepNow, RowKind::StepNext]);
    }

    #[test]
    fn journal_lines_have_no_count_on_a_plain_step() {
        let lines = journal_lines(&[quest("a", 0, 0, 0, false)]);
        assert_eq!(lines, ["Under way", "Quest a", "> Fell the ghouls", "- Step 2", "- Step 3"]);
    }

    #[test]
    fn journal_lines_put_finished_quests_under_done() {
        let list = [quest("a", 2, 0, 0, true), quest("b", 0, 1, 4, false)];
        let lines = journal_lines(&list);
        assert_eq!(lines[0], "Under way");
        assert_eq!(lines[1], "Quest b");
        assert_eq!(&lines[lines.len() - 2..], ["Done", "Quest a"]);
        assert_eq!(lines.iter().filter(|l| *l == "Quest a").count(), 1, "a finished quest has no step rows");
    }

    #[test]
    fn journal_lines_with_only_finished_quests_say_nothing_is_under_way() {
        assert_eq!(journal_lines(&[quest("a", 2, 0, 0, true)]), ["Nothing under way.", "Done", "Quest a"]);
    }

    #[test]
    fn journal_on_quests_keeps_a_sane_list_and_refuses_a_bad_one() {
        let mut views = AgentViews::default();
        on_quests(&mut views, vec![quest("a", 0, 0, 0, false)]);
        assert_eq!(views.quests.len(), 1);
        // two with one id is refused whole, and the last list stays
        on_quests(&mut views, vec![quest("b", 0, 0, 0, false), quest("b", 0, 0, 0, false)]);
        assert_eq!(views.quests[0].id, "a");
        // an empty list is sane: it clears the log
        on_quests(&mut views, vec![]);
        assert!(views.quests.is_empty());
    }

    /// The real open and close systems with the journal's, as the plugin orders them.
    fn app() -> App {
        let mut app = App::new();
        let mut w = WorldClient::new(Some("ws://127.0.0.1:7780/ws".into()), "Tester".into());
        w.ready = true;
        app.insert_resource(w)
            .init_resource::<Actions>()
            .init_resource::<crate::menu::Menus>()
            .init_resource::<UiMode>()
            .init_resource::<Open>()
            .add_systems(Update, (keys.before(crate::menu::open_close), crate::menu::open_close, hold_mode.after(crate::menu::open_close)));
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

    fn is_open(app: &App) -> bool {
        app.world().resource::<Open>().0
    }

    #[test]
    fn journal_opens_on_its_key_holds_the_menu_mode_and_closes_on_it() {
        let mut app = app();
        press(&mut app, Action::Journal);
        assert!(is_open(&app));
        assert_eq!(*app.world().resource::<UiMode>(), UiMode::Menu);
        press(&mut app, Action::Journal);
        assert!(!is_open(&app));
        assert_eq!(*app.world().resource::<UiMode>(), UiMode::Game);
    }

    #[test]
    fn journal_closes_on_menu_and_back_without_opening_the_pause_menu() {
        let mut app = app();
        for a in [Action::Menu, Action::Back] {
            press(&mut app, Action::Journal);
            assert!(is_open(&app));
            press(&mut app, a);
            assert!(!is_open(&app), "{a:?} closes it");
            assert!(app.world().resource::<crate::menu::Menus>().top().is_none(), "{a:?} did not open the pause menu");
            assert_eq!(*app.world().resource::<UiMode>(), UiMode::Game);
        }
    }

    /// What the mode is after every system of a frame, with a system reading it in between the
    /// menus' open and close and `hold_mode` (as the game's controls may be scheduled).
    #[test]
    fn journal_keeps_the_menu_mode_for_the_whole_frame() {
        #[derive(Resource, Default)]
        struct Seen(Vec<UiMode>);
        fn look(mode: Res<UiMode>, mut seen: ResMut<Seen>) {
            seen.0.push(*mode);
        }
        let mut app = app();
        app.init_resource::<Seen>().add_systems(Update, look.after(crate::menu::open_close).before(hold_mode));
        press(&mut app, Action::Journal);
        app.world_mut().resource_mut::<Seen>().0.clear();
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<Seen>().0, [UiMode::Menu; 3]);
    }

    #[test]
    fn journal_open_takes_inventory_without_opening_a_menu() {
        let mut app = app();
        press(&mut app, Action::Journal);
        press(&mut app, Action::Inventory);
        assert!(is_open(&app), "Inventory does not close it");
        assert!(app.world().resource::<crate::menu::Menus>().top().is_none(), "and opens no screen");
        assert_eq!(*app.world().resource::<UiMode>(), UiMode::Menu);
    }

    #[test]
    fn journal_does_not_open_in_keyboard_build_mode() {
        assert!(may_open(true, false, true, false));
        assert!(!may_open(true, false, true, true), "J is a shoulder there");
        assert!(!may_open(false, false, true, false), "no world");
        assert!(!may_open(true, true, true, false), "a talk is open");
        assert!(!may_open(true, false, false, false), "a menu is up");
        // through the system: build mode on, the keyboard in use
        let mut app = app();
        app.init_resource::<crate::input::ActiveDevice>().insert_resource(crate::client::pad_build::PadBuild::default());
        app.world_mut().resource_mut::<crate::client::pad_build::PadBuild>().on = true;
        press(&mut app, Action::Journal);
        assert!(!is_open(&app));
        app.world_mut().resource_mut::<crate::client::pad_build::PadBuild>().on = false;
        press(&mut app, Action::Journal);
        assert!(is_open(&app));
    }

    #[test]
    fn journal_does_not_open_over_a_menu() {
        let mut app = app();
        press(&mut app, Action::Menu);
        press(&mut app, Action::Journal);
        assert!(!is_open(&app));
    }
}
