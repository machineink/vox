//! The Emotes screen: the wheel's eight places down the side, and every emote the character has, a
//! group at a time. Choose a place, then what goes in it.

use bevy::prelude::*;

use super::{Choice, INK, Menus, QUIET, button_node, choice, text, theme};
use crate::{
    emote::{EMOTE_SLOTS, EmoteSettings},
    input::hints::HintStyle,
    socials::catalogue,
};

/// The group for the clips the character's own model has.
const MOVES: &str = "Moves";

/// The groups' names: the social emotes' and, last, the model's own moves.
pub(super) fn groups() -> Vec<&'static str> {
    catalogue().groups.iter().map(String::as_str).chain([MOVES]).collect()
}

/// The emotes in group `g` that this character has (`clips`), in order.
pub(super) fn in_group(g: usize, clips: &[String]) -> Vec<String> {
    match catalogue().groups.get(g) {
        Some(group) => catalogue().emotes.iter().filter(|e| e.group == *group && clips.contains(&e.name)).map(|e| e.name.clone()).collect(),
        None => clips.iter().filter(|c| catalogue().get(c).is_none() && !c.starts_with("Face: ")).cloned().collect(),
    }
}

/// Puts emote `k` of group `g` in place `slot`.
pub(super) fn put(e: &mut EmoteSettings, slot: usize, g: usize, k: usize, clips: &[String]) {
    if let (Some(place), Some(name)) = (e.slots.get_mut(slot), in_group(g, clips).get(k)) {
        place.clone_from(name);
    }
}

fn label(chosen: bool, s: String, style: &HintStyle) -> impl Bundle {
    if chosen { theme::line(s, style, theme::Face::Strong, 15.0, theme::ACCENT) } else { theme::line(s, style, theme::Face::Body, 15.0, INK) }
}

pub(super) fn page(panel: &mut ChildSpawnerCommands, menus: &Menus, e: &EmoteSettings, clips: &[String], style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    let slot = menus.emote_slot.min(EMOTE_SLOTS - 1);
    let group = menus.emote_group.min(groups().len() - 1);
    panel.spawn(text("Hold B, or D-pad left on a controller, for the wheel. Choose a place in it, then an emote to put there.", style, 14.0, QUIET));
    panel.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(24.0), align_items: AlignItems::Start, max_width: Val::Vw(84.0), ..default() }).with_children(|both| {
        both.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), width: Val::Px(190.0), flex_shrink: 0.0, ..default() }).with_children(|col| {
            for (i, name) in e.slots.iter().enumerate() {
                let c = Choice::EmoteSlot(i);
                let b = col.spawn(choice(c, Node { justify_content: JustifyContent::FlexStart, ..button_node() })).with_children(|b| {
                    b.spawn(label(i == slot, format!("{}  {name}", i + 1), style));
                }).id();
                note(b, c);
            }
            let b = col.spawn(choice(Choice::EmotePlay, Node { margin: UiRect::top(Val::Px(8.0)), ..button_node() })).with_children(|b| {
                b.spawn(text("Do it now", style, 15.0, INK));
            }).id();
            note(b, Choice::EmotePlay);
        });
        // this side gives way in a narrow window, and its buttons wrap
        both.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), width: Val::Px(620.0), flex_shrink: 1.0, min_width: Val::Px(0.0), ..default() }).with_children(|col| {
            let wrap = || Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), ..default() };
            col.spawn(wrap()).with_children(|r| {
                for (g, name) in groups().into_iter().enumerate() {
                    let c = Choice::EmoteGroup(g);
                    let b = r.spawn(choice(c, Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)), ..button_node() })).with_children(|b| {
                        b.spawn(label(g == group, name.to_string(), style));
                    }).id();
                    note(b, c);
                }
            });
            let list = in_group(group, clips);
            if list.is_empty() {
                let why = if clips.is_empty() { "Your character is still loading." } else { "Your character has none of these." };
                col.spawn(text(why, style, 15.0, QUIET));
            }
            col.spawn(wrap()).with_children(|r| {
                for (k, name) in list.into_iter().enumerate() {
                    let c = Choice::EmotePick(k);
                    let held = e.slots.get(slot) == Some(&name);
                    let b = r.spawn(choice(c, Node { width: Val::Px(150.0), padding: UiRect::axes(Val::Px(8.0), Val::Px(8.0)), ..button_node() })).with_children(|b| {
                        b.spawn(label(held, name, style));
                    }).id();
                    note(b, c);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clips() -> Vec<String> {
        ["Bow", "Face: Grin", "Hug", "Jab", "Tail wag", "Wave"].map(String::from).to_vec()
    }

    #[test]
    fn every_emote_is_in_one_group_and_the_models_own_come_last() {
        let all: Vec<String> = (0..groups().len()).flat_map(|g| in_group(g, &clips())).collect();
        assert_eq!(all, ["Wave", "Bow", "Hug", "Jab", "Tail wag"], "each once, the social ones by group, no face clips");
        assert_eq!(in_group(groups().len() - 1, &clips()), ["Jab", "Tail wag"]);
    }

    #[test]
    fn an_emote_goes_in_the_place_chosen_for_it() {
        let mut e = EmoteSettings::default();
        let moves = groups().len() - 1;
        put(&mut e, 2, moves, 0, &clips());
        assert_eq!(e.slots[2], "Jab");
        let before = e.clone();
        put(&mut e, 2, moves, 99, &clips());
        put(&mut e, 99, moves, 0, &clips());
        assert_eq!(e, before, "nothing there, nowhere to put it");
    }
}
