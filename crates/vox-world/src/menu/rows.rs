//! The rows of the menu's list screens (Settings, Voice, Emotes, Travel): a label, a value and
//! buttons each. Moved out of `menu.rs` verbatim (its file budget), with the Travel rows added.

use std::collections::HashSet;

use bevy::prelude::*;

use super::{Choice, INK, VoiceItem, button_node, choice, text, theme};
use crate::input::hints::HintStyle;
use crate::client::WayId;
use vox_core::entity::EntityId;
use crate::{emote::EmoteSettings, voice::plugin::VoiceSettings};
use vox_core::wire::VOICE_PARTY;

pub(super) type Row = (String, String, Vec<(Choice, String)>);

/// Draws list rows (a label, then its buttons, with a value between a pair) into `parent`, telling
/// `note` each button's entity and choice (for the focus).
pub(super) fn draw_rows(parent: &mut ChildSpawnerCommands, rows: Vec<Row>, style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    for (label, value, buttons) in rows {
        parent
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                width: Val::Px(560.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn((text(label, style, 15.0, INK), Node { flex_shrink: 0.0, margin: UiRect::right(Val::Px(16.0)), ..default() }));
                // a row with many or wide options wraps its buttons rather than running out of the panel
                row.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::FlexEnd,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    flex_shrink: 1.0,
                    ..default()
                })
                    .with_children(|right| {
                        let n = buttons.len();
                        for (i, (c, l)) in buttons.into_iter().enumerate() {
                            if i == 1 && n == 2 {
                                right.spawn((text(value.clone(), style, 15.0, INK), Node { min_width: Val::Px(56.0), ..default() }));
                            }
                            // a row of options marks the one its value names
                            let chosen = n != 2 && !value.is_empty() && l == value;
                            let e = right
                                .spawn(choice(c, Node { min_width: Val::Px(56.0), ..button_node() }))
                                .with_children(|b| {
                                    b.spawn(if chosen { theme::line(l, style, theme::Face::Strong, 15.0, theme::ACCENT) } else { theme::line(l, style, theme::Face::Body, 15.0, INK) });
                                })
                                .id();
                            note(e, c);
                        }
                    });
            });
    }
}

/// The Emotes screen's rows: each slot of the wheel, its emote, and buttons to step it.
pub(super) fn emote_rows(e: &EmoteSettings) -> Vec<Row> {
    e.slots
        .iter()
        .enumerate()
        .map(|(i, name)| (format!("Emote {}", i + 1), name.clone(), vec![(Choice::Emote(i, -1), "<".into()), (Choice::Emote(i, 1), ">".into())]))
        .collect()
}

/// The emote `step` places along `clips` from `current` (round the end); with no clips known
/// (the character isn't loaded), the defaults.
pub fn step_emote(current: &str, step: i8, clips: &[String]) -> String {
    let fallback: Vec<String> = crate::emote::DEFAULT_EMOTES.iter().map(|s| s.to_string()).collect();
    let list = if clips.is_empty() { &fallback } else { clips };
    let n = list.len() as i32;
    let at = list.iter().position(|c| c == current).map(|i| i as i32).unwrap_or(if step > 0 { -1 } else { 0 });
    list[(at + i32::from(step)).rem_euclid(n) as usize].clone()
}

/// What the Voice screen says in place of its rows on the browser, which has no voice yet.
pub(super) fn voice_browser_line(browser: bool) -> Option<&'static str> {
    browser.then_some("Voice is not available in the browser yet.")
}

/// The Voice screen's rows: label, value, buttons (the same shape as the settings rows).
pub(super) fn voice_rows(v: &VoiceSettings) -> Vec<Row> {
    let pair = |item: VoiceItem| -> Vec<(Choice, String)> {
        vec![(Choice::VoiceStep(item, -1), "-".into()), (Choice::VoiceStep(item, 1), "+".into())]
    };
    vec![
        ("Enable voice".into(), String::new(), vec![(Choice::VoiceToggle(VoiceItem::Enable), if v.enabled { "On" } else { "Off" }.into())]),
        ("Input device".into(), device_label(v.device_in.as_deref()), pair(VoiceItem::DeviceIn)),
        ("Output device".into(), device_label(v.device_out.as_deref()), pair(VoiceItem::DeviceOut)),
        ("Input volume".into(), percent(v.in_gain), pair(VoiceItem::InGain)),
        ("Output volume".into(), percent(v.out_gain), pair(VoiceItem::OutGain)),
        ("Talk mode".into(), String::new(), vec![(Choice::VoiceToggle(VoiceItem::Ptt), if v.ptt { "Push-to-talk" } else { "Open mic" }.into())]),
        ("Channel".into(), String::new(), vec![(Choice::VoiceToggle(VoiceItem::Channel), if v.channel == VOICE_PARTY { "Party" } else { "Nearby" }.into())]),
    ]
}

/// Most players the Voice screen lists a mute row for; a crowd past this is not listed.
pub(super) const MUTE_ROWS_MAX: usize = 12;

/// One "Mute <name>" row per other player (the roster is by name). The button says whether that
/// player is muted or heard, as the Channel row does.
pub(super) fn mute_rows(roster: &[(u32, String)], muted: &HashSet<u32>) -> Vec<Row> {
    roster
        .iter()
        .take(MUTE_ROWS_MAX)
        .map(|(id, name)| {
            let state = if muted.contains(id) { "Muted" } else { "Heard" };
            (format!("Mute {name}"), String::new(), vec![(Choice::Mute(*id), state.into())])
        })
        .collect()
}

pub(super) fn percent(gain: f32) -> String {
    format!("{:.0}%", gain * 100.0)
}

pub(super) fn device_label(name: Option<&str>) -> String {
    match name {
        None => "Default".into(),
        Some(n) if n.chars().count() > 22 => format!("{}...", n.chars().take(22).collect::<String>()),
        Some(n) => n.to_string(),
    }
}


// ---- travel

/// Most waypoints the Travel screen lists, nearest first: more would run off the panel at 720p.
pub(super) const TRAVEL_ROWS_MAX: usize = 9;

/// A found waypoint as the Travel screen has it: its id, name and place (blocks).
pub(super) type TravelWay = (WayId, String, [f32; 3]);

/// The waypoints the Travel screen offers: each found one but the one you stand at (`here`), nearest
/// to `feet` first, at most [`TRAVEL_ROWS_MAX`]. The rows and the map both draw exactly these.
pub(super) fn travel_shown(ways: &[TravelWay], here: Option<EntityId>, feet: [f32; 3]) -> Vec<TravelWay> {
    let mut far: Vec<(f32, &TravelWay)> = ways
        .iter()
        .filter(|(id, ..)| here.map(WayId::Here) != Some(*id))
        .map(|w| (w.2.iter().zip(feet.iter()).map(|(a, b)| (a - b) * (a - b)).sum::<f32>(), w))
        .collect();
    far.sort_by(|a, b| a.0.total_cmp(&b.0));
    far.into_iter().take(TRAVEL_ROWS_MAX).map(|(_, w)| w.clone()).collect()
}

/// The Travel screen's rows: the waypoints of [`travel_shown`], each with its name and how far it
/// is, and a Go button. `ways` is (id, name, place in blocks), a planet's other tiles' placed from
/// this one.
pub(super) fn travel_rows(ways: &[(WayId, String, [f32; 3])], here: Option<EntityId>, feet: [f32; 3]) -> Vec<Row> {
    travel_shown(ways, here, feet)
        .into_iter()
        .map(|(id, name, at)| {
            let d = at.iter().zip(feet.iter()).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
            (format!("{name} ({})", metres(d * vox_core::BLOCK_M)), String::new(), vec![(Choice::Travel(id), "Go".into())])
        })
        .collect()
}

/// A distance as the Travel screen shows it: metres under a kilometre, then kilometres.
pub(super) fn metres(m: f32) -> String {
    if m < 1000.0 { format!("{m:.0} m") } else { format!("{:.1} km", m / 1000.0) }
}

/// The line over the Travel screen's rows: how it works, or why there is nowhere to go. `jump`: just
/// arrived, with the one free trip still yours (`WorldClient::spawn_jump`).
pub(super) fn travel_line(at_one: bool, jump: bool, none: bool) -> &'static str {
    match (at_one, jump, none) {
        (false, false, _) => "Stand at a waypoint you found to travel from it.",
        (false, true, false) => "Pick where to start. You get one free trip, right after you arrive.",
        (false, true, true) | (true, _, true) => "Find more waypoints by walking to them; then you can travel between them.",
        (true, _, false) => "Waypoints you found. Walk to new ones to add them.",
    }
}

#[cfg(test)]
mod travel_tests {
    use super::*;

    #[test]
    fn travel_rows_leave_out_where_you_are_and_list_the_nearest_first() {
        let b = |m: f32| vox_core::in_blocks(m);
        let ways = vec![
            (WayId::Here(EntityId(1)), "Here".to_string(), [0.0, 0.0, 0.0]),
            (WayId::Far(0), "Far".to_string(), [b(2500.0), 0.0, 0.0]),
            (WayId::Here(EntityId(3)), "Near".to_string(), [0.0, 0.0, b(120.0)]),
        ];
        let rows = travel_rows(&ways, Some(EntityId(1)), [0.0; 3]);
        let labels: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(labels, ["Near (120 m)", "Far (2.5 km)"]);
        assert_eq!(rows[0].2, vec![(Choice::Travel(WayId::Here(EntityId(3))), "Go".to_string())]);
        assert_eq!(rows[1].2, vec![(Choice::Travel(WayId::Far(0)), "Go".to_string())]);
        let many: Vec<_> = (0..20).map(|i| (WayId::Here(EntityId(i)), format!("w{i}"), [i as f32, 0.0, 0.0])).collect();
        assert_eq!(travel_rows(&many, None, [0.0; 3]).len(), TRAVEL_ROWS_MAX);
    }

    #[test]
    fn the_travel_line_offers_the_free_trip_only_away_from_a_waypoint_after_an_arrival() {
        assert!(travel_line(false, true, false).starts_with("Pick where to start"));
        assert!(travel_line(false, false, false).starts_with("Stand at"));
        assert_eq!(travel_line(true, true, false), travel_line(true, false, false));
    }
}
