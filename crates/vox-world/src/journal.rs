//! The quest tracker: the player's quests as the world last told them (`ToClient::Quests`, kept in
//! [`AgentViews::quests`]), and the corner of the screen that shows the first quest still under
//! way: its title, the step it is on and how far along that step is. The minimap's markers for the
//! same quests are drawn by `crate::minimap`. The log's panel and its key come later.
//!
//! A step may have no marker (the world does not know where it points, or it is done in another
//! world); the tracker shows the step's text all the same, and the minimap draws nothing for it.
//! The text is plain functions, tested without Bevy.

use bevy::prelude::*;
use vox_core::wire::{self, QuestView};

use crate::{
    agents::AgentViews,
    client::WorldClient,
    hud::{FRAME, HudIdle},
    input::{
        UiMode,
        hints::{HintStyle, pixel_shadow},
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

/// The quest tracker, top right. Needs [`crate::agents::AgentsPlugin`] (which keeps the quests) and
/// [`crate::input::InputPlugin`] (the HUD's font). Added by `vox-client` only.
pub struct JournalPlugin;

impl Plugin for JournalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, update);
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
}
