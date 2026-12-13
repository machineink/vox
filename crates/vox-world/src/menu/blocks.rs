//! The Blocks screen (docs/design/build-prefabs-and-drag.md, section 3): one grid that scrolls,
//! with categories on the bumpers, a Recent category first, a side panel naming the focused block,
//! its shapes behind the Alternate button (X / West), and the hotbar with its target slot.
//!
//! Only the grid (and an open shape strip, and the props) takes the d-pad's focus. The category
//! tabs and the hotbar slots are for the mouse: they carry a [`Choice`] (so a click works) but no
//! `AutoDirectionalNavigation`, so the d-pad never stops on them. Moving off the top or bottom of
//! the rows on screen scrolls the grid a row ([`edge_move`]) instead of leaving it.

use bevy::{input::gamepad::Gamepad, input_focus::InputFocus, picking::hover::Hovered, prelude::*};

use super::{BUTTON, Choice, EDGE, INK, Menus, QUIET, Screen, button_node, choice, pages_of, tab_label, text};
use crate::{
    blocks::Blocks,
    client::WorldClient,
    hud::{BlockIcons, pretty},
    input::{Action, Actions, UiMode, hints::{Hint, HintStyle, hint_node}},
    wheel::{PropMenu, ShapeMenu},
};

/// Columns and tile size of a group's grid. Colours are many small swatches, so all of a kind fit.
const COLS: usize = 9;
const TILE: f32 = 60.0;
const SWATCH_COLS: usize = 16;
const SWATCH: f32 = 40.0;
/// Rows of the grid on screen at once: four keep the panel inside 1280x720 with the side panel and
/// the hotbar below.
pub(super) const ROWS: usize = 4;
/// Most blocks the Recent category keeps (two rows).
pub(super) const RECENT_MAX: usize = 18;
/// Props per page on the Props tab: two rows of three.
pub(super) const PROPS_PER_PAGE: usize = 6;

/// What the grid shows, kept for navigation between redraws: the whole list, its columns, and
/// the first row on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridView {
    pub ids: Vec<u16>,
    pub cols: usize,
    pub scroll: usize,
}

/// The grid's columns and tile size for a group.
pub(super) fn geometry(group: Option<&str>) -> (usize, f32) {
    if group == Some("colour") { (SWATCH_COLS, SWATCH) } else { (COLS, TILE) }
}

/// The first row on screen that keeps item `idx` visible, moving `scroll` as little as possible.
pub(super) fn keep_visible(idx: usize, cols: usize, scroll: usize) -> usize {
    let row = idx / cols.max(1);
    if row < scroll {
        row
    } else if row >= scroll + ROWS {
        row + 1 - ROWS
    } else {
        scroll
    }
}

/// A d-pad move up (`down` false) or down off the rows on screen: the new first row and the item
/// to focus, or None when the move stays on screen (the navigator does it) or the list ends there.
pub(super) fn edge_move(view: &GridView, idx: usize, down: bool) -> Option<(usize, usize)> {
    let (cols, n) = (view.cols.max(1), view.ids.len());
    if idx >= n {
        return None;
    }
    let row = idx / cols;
    let last = (n - 1) / cols;
    if down {
        (row == view.scroll + ROWS - 1 && row < last).then(|| (view.scroll + 1, (idx + cols).min(n - 1)))
    } else {
        (row == view.scroll && view.scroll > 0).then(|| (view.scroll - 1, idx - cols))
    }
}

/// `id` put first in the Recent list, once, keeping at most [`RECENT_MAX`].
pub(super) fn recent_push(recent: &mut Vec<u16>, id: u16) {
    recent.retain(|r| *r != id);
    recent.insert(0, id);
    recent.truncate(RECENT_MAX);
}

/// A tab or a hotbar slot: clickable with the mouse, never a stop for the d-pad.
fn tab(c: Choice, node: Node) -> impl Bundle {
    (node, Hovered::default(), c, BackgroundColor(BUTTON), BorderColor::all(EDGE))
}

/// The text the side panel shows for the focused block, updated as focus moves (no redraw).
#[derive(Component)]
pub struct BlockDetail;

/// What the Blocks screen draws from: the world, the palette and the shape families.
pub(super) struct Ctx<'a> {
    pub w: &'a WorldClient,
    pub blocks: &'a Blocks,
    pub assets: &'a AssetServer,
    pub style: &'a HintStyle,
    pub shapes: &'a ShapeMenu,
}

/// Draws the Blocks screen into `panel`. `groups` are the palette's groups (`inventory_groups`);
/// the tabs are Recent, Blueprints, then those, then Props when the world has any.
pub(super) fn draw(
    panel: &mut ChildSpawnerCommands,
    menus: &mut Menus,
    icons: &mut BlockIcons,
    props: Option<&mut PropMenu>,
    groups: &[(Option<&str>, Vec<u16>)],
    c: &Ctx,
    note: &mut dyn FnMut(Entity, Choice),
) {
    let (w, style) = (c.w, c.style);
    let list = props.map(|p| { p.refresh(); p.props.clone() }).unwrap_or_default();
    let on_props = !list.is_empty();
    // Recent starts as the hotbar, so the first visit is not an empty tab
    if menus.recent.is_empty() {
        for id in w.hotbar().iter().rev() {
            recent_push(&mut menus.recent, *id);
        }
    }
    let listed: Vec<u16> = groups.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
    let recent: Vec<u16> = menus.recent.iter().copied().filter(|id| listed.contains(id)).collect();
    let tabs = 2 + groups.len() + usize::from(on_props);
    let group = super::wrap_group(menus.block_group, tabs);
    menus.block_group = group as i32;
    let on_recent = group == 0;
    let on_prints = group == 1;
    let on_group = (2..2 + groups.len()).contains(&group);
    let (name, ids): (Option<&str>, Vec<u16>) = if on_recent {
        (Some("recent"), recent)
    } else if on_group {
        (groups[group - 2].0, groups[group - 2].1.clone())
    } else {
        (None, Vec::new())
    };
    // the tabs: LB and RB step through them; the mouse clicks them
    panel.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() }).with_children(|t| {
        t.spawn((hint_node(), Hint::button(Action::TabPrev)));
        let label = |t: &mut ChildSpawnerCommands, i: usize, s: String| {
            let ch = Choice::BlockGroup(i);
            let on = i == group;
            t.spawn((tab(ch, Node { padding: UiRect::axes(Val::Px(9.0), Val::Px(6.0)), ..button_node() }), Outline::new(Val::Px(2.0), Val::Px(1.0), if on { Color::WHITE } else { Color::NONE })))
                .with_children(|b| {
                    b.spawn(text(s, style, 14.0, if on { INK } else { QUIET }));
                });
        };
        label(t, 0, "Recent".into());
        label(t, 1, "Blueprints".into());
        for (i, (g, _)) in groups.iter().enumerate() {
            label(t, i + 2, tab_label(*g));
        }
        if on_props {
            label(t, tabs - 1, "Props".into());
        }
        t.spawn((hint_node(), Hint::button(Action::TabNext)));
    });
    let (cols, size) = geometry(name);
    let rows_total = ids.len().div_ceil(cols).max(1);
    // the block to be focused stays on screen (after a pick, a shape, or a tab change)
    let want = menus.last.iter().find(|(s, _)| *s == Screen::Inventory).map(|(_, ch)| *ch);
    if let Some(Choice::Block(id) | Choice::Family(id, _)) = want
        && let Some(idx) = ids.iter().position(|i| *i == id)
    {
        menus.block_scroll = keep_visible(idx, cols, menus.block_scroll);
    }
    menus.block_scroll = menus.block_scroll.min(rows_total.saturating_sub(ROWS));
    menus.grid = GridView { ids: ids.clone(), cols, scroll: menus.block_scroll };
    panel.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(16.0), ..default() }).with_children(|body| {
        // the grid, ROWS rows of it, and where it is in the list
        body.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), width: Val::Px(COLS as f32 * (TILE + 4.0)), ..default() }).with_children(|g| {
            let what = if on_recent { "Recent".to_string() } else if on_group { tab_label(name) } else { "Props".into() };
            let more = if rows_total > ROWS { format!(" · rows {} to {} of {rows_total}", menus.block_scroll + 1, (menus.block_scroll + ROWS).min(rows_total)) } else { String::new() };
            if on_group || on_recent {
                g.spawn(text(format!("{what}: {} blocks{more}", ids.len()), style, 14.0, QUIET));
            }
            if on_recent && ids.is_empty() {
                g.spawn(text("Blocks you put in the hotbar show up here.", style, 15.0, QUIET));
            }
            let shown: Vec<u16> = ids.iter().skip(menus.block_scroll * cols).take(ROWS * cols).copied().collect();
            for row in shown.chunks(cols) {
                g.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(4.0), ..default() }).with_children(|r| {
                    for id in row {
                        let ch = Choice::Block(*id);
                        let icon = icons.get(*id, w, c.blocks, c.assets);
                        let e = r
                            .spawn(choice(ch, Node { width: Val::Px(size), height: Val::Px(size), padding: UiRect::all(Val::Px(4.0)), ..button_node() }))
                            .with_children(|b| {
                                if let Some((h, tint)) = icon {
                                    b.spawn((ImageNode { color: tint, ..ImageNode::new(h) }, Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }));
                                }
                            })
                            .id();
                        note(e, ch);
                    }
                });
            }
            if on_prints {
                prints_page(g, style, note);
            } else if !on_group && !on_recent {
                props_page(g, menus, &list, style, note);
            }
        });
        // the side panel: the focused block (BlockDetail, kept up to date by `detail`) and its shapes
        body.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), width: Val::Px(240.0), ..default() }).with_children(|p| {
            p.spawn((text("", style, 16.0, INK), BlockDetail));
            if let Some(base) = menus.shapes_open {
                let families = c.shapes.families_of(w.block_name(base));
                p.spawn(text("Shapes: choose one, Back closes", style, 14.0, QUIET));
                p.spawn(Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), ..default() }).with_children(|r| {
                    for (i, fam) in families.iter().enumerate() {
                        let ch = Choice::Family(base, i);
                        let e = r.spawn(choice(ch, button_node())).with_children(|b| {
                            b.spawn(text(pretty(fam), style, 15.0, INK));
                        }).id();
                        note(e, ch);
                    }
                });
            }
        });
    });
    // the hotbar: the outlined slot is the one a pick fills (LT and RT, or 1 to 9, move it)
    panel.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() }).with_children(|r| {
        r.spawn(text("LT", style, 14.0, QUIET));
        for i in 0..9 {
            let icon = w.hotbar().get(i).and_then(|id| icons.get(*id, w, c.blocks, c.assets));
            r.spawn((
                tab(Choice::Slot(i), Node { width: Val::Px(48.0), height: Val::Px(48.0), padding: UiRect::all(Val::Px(4.0)), ..button_node() }),
                Outline::new(Val::Px(2.0), Val::Px(2.0), if i == w.slot { Color::WHITE } else { Color::NONE }),
            ))
            .with_children(|b| {
                if let Some((h, tint)) = icon {
                    b.spawn((ImageNode { color: tint, ..ImageNode::new(h) }, Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }));
                }
            });
        }
        r.spawn(text("RT", style, 14.0, QUIET));
    });
}

/// The Props tab: a page of props at a time, in hand the way a block is.
fn props_page(g: &mut ChildSpawnerCommands, menus: &mut Menus, list: &[crate::client::HandProp], style: &HintStyle, note: &mut dyn FnMut(Entity, Choice)) {
    let pages = pages_of(list.len(), PROPS_PER_PAGE);
    let page = menus.prop_page.min(pages - 1);
    g.spawn(text(format!("Props, page {} of {}: put one in your hand", page + 1, pages), style, 15.0, QUIET));
    g.spawn(Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), width: Val::Px(3.0 * 150.0 + 8.0), ..default() }).with_children(|r| {
        for (k, p) in list.iter().enumerate().skip(page * PROPS_PER_PAGE).take(PROPS_PER_PAGE) {
            let ch = Choice::Prop(k);
            let e = r.spawn(choice(ch, Node { width: Val::Px(150.0), ..button_node() })).with_children(|b| {
                b.spawn(text(p.name.clone(), style, 15.0, INK));
            }).id();
            note(e, ch);
        }
    });
    if pages > 1 {
        g.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), ..default() }).with_children(|r| {
            for (ch, label) in [(Choice::PropPage(-1), "Previous page"), (Choice::PropPage(1), "Next page")] {
                let e = r.spawn(choice(ch, button_node())).with_children(|b| {
                    b.spawn(text(label, style, 15.0, INK));
                }).id();
                note(e, ch);
            }
        });
    }
}


/// The Blueprints tab: the stock blueprints, each put in the hand by a press; Alternate swaps the
/// focused one's main block through the hotbar's (shown in the side panel).
fn prints_page(g: &mut ChildSpawnerCommands, style: &HintStyle, note: &mut dyn FnMut(Entity, Choice)) {
    g.spawn(text("Blueprints: Place stamps one; hold Place and aim along a wall to repeat it", style, 15.0, QUIET));
    g.spawn(Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), width: Val::Px(3.0 * 180.0 + 8.0), ..default() }).with_children(|r| {
        for (k, b) in vox_core::blueprint::stock().iter().enumerate() {
            let ch = Choice::Blueprint(k);
            let e = r.spawn(choice(ch, Node { width: Val::Px(180.0), ..button_node() })).with_children(|b2| {
                b2.spawn(text(pretty(&b.name), style, 15.0, INK));
            }).id();
            note(e, ch);
        }
    });
}

/// The side panel's text for stock blueprint `k`: its name, group and size, and each slot's block
/// (`main` in place of the main slot's default, when chosen).
fn print_detail(w: &WorldClient, k: usize, main: Option<u16>) -> String {
    let Some(b) = vox_core::blueprint::stock().get(k) else { return String::new() };
    let m = crate::client::stamp::main_slot(b);
    let [x, y, z] = b.size;
    let slots: Vec<String> = b.slots.iter().enumerate().map(|(i, s)| {
        let block = main.filter(|_| i == m).map_or_else(|| pretty(&s.block), |id| pretty(w.block_name(id)));
        format!("{}: {block}{}", pretty(&s.name), if i == m { " (X changes)" } else { "" })
    }).collect();
    let stretch = if b.stretch { "\nHold Place and pull to repeat it" } else { "" };
    format!("{}\n{}, {x} x {y} x {z} blocks{stretch}\n{}", pretty(&b.name), b.group, slots.join("\n"))
}

/// The block after `now` for a blueprint's main slot: its default (None), then each solid block
/// in the hotbar once, round again.
pub(super) fn next_main(now: Option<u16>, hotbar: &[u16], solid: impl Fn(u16) -> bool) -> Option<u16> {
    let mut list: Vec<u16> = Vec::new();
    for b in hotbar.iter().copied().filter(|b| solid(*b)) {
        if !list.contains(&b) {
            list.push(b);
        }
    }
    match now.and_then(|n| list.iter().position(|b| *b == n)) {
        None => list.first().copied(),
        Some(i) => list.get(i + 1).copied(),
    }
}

/// Keeps the side panel's text on the focused block: its name, group and shapes.
pub(super) fn detail(
    focus: Res<InputFocus>,
    choices: Query<&Choice>,
    menus: Res<Menus>,
    w: Res<WorldClient>,
    blocks: Res<Blocks>,
    shapes: Option<Res<ShapeMenu>>,
    mut q: Query<&mut Text, With<BlockDetail>>,
) {
    if menus.top() != Some(Screen::Inventory) || q.is_empty() {
        return;
    }
    let focused = focus.get().and_then(|e| choices.get(e).ok()).copied();
    let id = match focused {
        Some(Choice::Block(id) | Choice::Family(id, _)) => Some(id),
        _ => None,
    };
    let want = if let Some(Choice::Blueprint(k)) = focused {
        print_detail(&w, k, menus.print_main.get(&k).copied())
    } else { id.map_or_else(String::new, |id| {
        let name = w.block_name(id);
        let group = blocks.palette.as_ref().and_then(|p| p.defs.iter().find(|d| d.name == name)).and_then(|d| d.group.as_deref());
        let fams = shapes.as_deref().map(|s| s.families_of(name).to_vec()).unwrap_or_default();
        let shapes_line = if fams.is_empty() { String::new() } else { format!("\nShapes (X): {}", fams.iter().map(|f| pretty(f)).collect::<Vec<_>>().join(", ")) };
        format!("{}\n{}{shapes_line}", pretty(name), tab_label(group))
    }) };
    for mut t in &mut q {
        if t.0 != want {
            t.0.clone_from(&want);
        }
    }
}

/// The Blocks screen's own buttons: LT and RT (or 1 to 9) move the target slot, and Alternate opens
/// the focused block's shapes in the side panel.
#[allow(clippy::too_many_arguments)]
pub(super) fn keys(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    mut menus: ResMut<Menus>,
    focus: Res<InputFocus>,
    choices: Query<&Choice>,
    gamepads: Query<&Gamepad>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut w: ResMut<WorldClient>,
    mut shapes: Option<ResMut<ShapeMenu>>,
) {
    if *mode != UiMode::Menu || menus.top() != Some(Screen::Inventory) {
        return;
    }
    let n = w.hotbar().len().max(1);
    let mut slot = None;
    for g in &gamepads {
        if g.just_pressed(GamepadButton::LeftTrigger2) {
            slot = Some((w.slot + n - 1) % n);
        }
        if g.just_pressed(GamepadButton::RightTrigger2) {
            slot = Some((w.slot + 1) % n);
        }
    }
    const DIGITS: [KeyCode; 9] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
    for (i, k) in DIGITS.iter().enumerate() {
        if keyboard.just_pressed(*k) && i < n {
            slot = Some(i);
        }
    }
    if let Some(s) = slot {
        w.slot = s;
        w.hand_prop = None;
        w.hand_print = None;
        if let Some(sh) = shapes.as_deref_mut() {
            sh.held = None;
        }
        menus.dirty = true;
    }
    if actions.just_pressed(Action::Alternate) {
        let focused = focus.get().and_then(|e| choices.get(e).ok()).copied();
        if let Some(Choice::Blueprint(k)) = focused {
            let now = menus.print_main.get(&k).copied();
            match next_main(now, w.hotbar(), |b| b != 0 && !w.is_liquid(b)) {
                Some(b) => menus.print_main.insert(k, b),
                None => menus.print_main.remove(&k),
            };
            // the blueprint in hand, if it is this one, takes the new block too
            if w.hand_print.as_ref().is_some_and(|h| vox_core::blueprint::stock().get(k).is_some_and(|b| b.name == h.name)) {
                crate::client::stamp::take(&mut w, k, menus.print_main.get(&k).copied());
            }
        } else if let Some(Choice::Block(id)) = focused {
            let has = shapes.as_deref().is_some_and(|s| !s.families_of(w.block_name(id)).is_empty());
            if has {
                menus.shapes_open = Some(id);
                menus.focus_on(Screen::Inventory, Choice::Family(id, 0));
            }
        } else if menus.shapes_open.is_some() {
            menus.shapes_open = None;
        }
        menus.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(n: usize, cols: usize, scroll: usize) -> GridView {
        GridView { ids: (0..n as u16).collect(), cols, scroll }
    }

    #[test]
    fn moving_down_off_the_last_row_on_screen_scrolls_one_row() {
        // 49 colours in rows of 9: six rows, four on screen
        let v = view(49, 9, 0);
        assert_eq!(edge_move(&v, 30, true), Some((1, 39)), "row 3 is the last on screen");
        assert_eq!(edge_move(&v, 20, true), None, "row 2 moves within the screen");
        let v = view(49, 9, 2);
        assert_eq!(edge_move(&v, 44, true), None, "the last row: nowhere further");
        assert_eq!(edge_move(&view(48, 9, 1), 40, true), Some((2, 47)), "into a short last row: its last item");
    }

    #[test]
    fn moving_up_off_the_first_row_on_screen_scrolls_back() {
        assert_eq!(edge_move(&view(49, 9, 2), 20, false), Some((1, 11)));
        assert_eq!(edge_move(&view(49, 9, 0), 3, false), None, "the top: nowhere further");
        assert_eq!(edge_move(&view(49, 9, 2), 30, false), None, "within the screen");
        assert_eq!(edge_move(&view(5, 9, 0), 9, false), None, "an index past the list");
    }

    #[test]
    fn the_scroll_keeps_the_focused_row_on_screen() {
        assert_eq!(keep_visible(0, 9, 0), 0);
        assert_eq!(keep_visible(40, 9, 0), 1, "row 4 needs one row scrolled");
        assert_eq!(keep_visible(5, 9, 3), 0, "row 0 scrolls back to the top");
        assert_eq!(keep_visible(30, 9, 1), 1, "already on screen: unchanged");
    }

    #[test]
    fn recent_puts_the_latest_first_once_and_keeps_two_rows() {
        let mut r = vec![1, 2, 3];
        recent_push(&mut r, 2);
        assert_eq!(r, vec![2, 1, 3]);
        for id in 10..40 {
            recent_push(&mut r, id);
        }
        assert_eq!(r.len(), RECENT_MAX);
        assert_eq!(r[0], 39);
    }

    #[test]
    fn alternate_steps_a_main_slot_through_the_hotbar_and_back_to_its_default() {
        let solid = |b: u16| b != 9;
        let bar = [3, 9, 5, 3];
        assert_eq!(next_main(None, &bar, solid), Some(3));
        assert_eq!(next_main(Some(3), &bar, solid), Some(5), "water (9) is skipped, 3 comes once");
        assert_eq!(next_main(Some(5), &bar, solid), None, "back to the default");
        assert_eq!(next_main(Some(7), &bar, solid), Some(3), "a block no longer in the hotbar starts again");
        assert_eq!(next_main(None, &[], solid), None);
    }

    #[test]
    fn colours_get_the_small_wide_grid() {
        assert_eq!(geometry(Some("colour")).0, 16);
        assert_eq!(geometry(Some("stone")).0, 9);
        assert_eq!(geometry(None).0, 9);
    }
}
