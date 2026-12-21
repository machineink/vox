//! The Bag screen: what you wear and carry, one row each, with a button for what you can do to it
//! (take off, put on, use, drop), then your coins and how full the bag is. The rows are plain data
//! (`rows`), so they are tested without Bevy; the server checks every action and answers with a
//! fresh bag, which redraws the screen. Text only: the item models are not in the signed pack yet.
//!
//! A full bag is taller than a short window, so the list scrolls: the mouse wheel moves it, and
//! moving focus to a row scrolls that row into view (`scroll`, with `reveal` as the pure rule).

use std::collections::BTreeMap;

use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine, MouseScrollUnit},
    input_focus::InputFocus,
    prelude::*,
};
use vox_core::gear::{Gearbook, Slot};
use vox_core::inventory::{BAG_STACKS, Inventory};
use vox_core::item::Items;

use super::{Choice, INK, Menus, Screen, button_node, choice, text, theme};
use crate::input::hints::HintStyle;
use crate::items::{Group, InventoryView, ItemKey, heals, name_of};

/// One line of the Bag screen: a label in its item group's colour, and the buttons after it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BagRow {
    pub label: String,
    pub colour: Color,
    pub buttons: Vec<(Choice, String)>,
}

/// The colour a group's items are written in. Small on purpose: a group not listed is plain ink.
pub(super) fn group_colour(group: &str) -> Color {
    match Group::of(group) {
        Group::Weapon => Color::srgb(1.0, 0.55, 0.45),
        Group::Ammo => Color::srgb(0.85, 0.72, 0.50),
        Group::Consumable => Color::srgb(0.55, 0.90, 0.60),
        Group::Food => Color::srgb(0.75, 0.88, 0.45),
        Group::Valuable => Color::srgb(1.0, 0.82, 0.35),
        Group::Tool => Color::srgb(0.60, 0.78, 1.0),
        Group::Animal => Color::srgb(0.80, 0.65, 0.50),
        Group::Other => INK,
    }
}

/// The line over the list: what to do here, or why it is empty.
pub(super) fn line(view: Option<&InventoryView>) -> &'static str {
    match view {
        None => "Your bag has not arrived yet.",
        Some(v) if v.bag.is_empty() && v.equipped.is_empty() => "Your bag is empty.",
        Some(_) => "Put on, use or drop what you carry.",
    }
}

/// What an equipment slot code is called. The codes are fixed wire codes (`Slot::code`), not the
/// enum's order, so this asks `Slot::from_code` and keeps a number this build lacks readable.
fn slot_name(code: u8) -> String {
    match Slot::from_code(code) {
        Some(Slot::Weapon) => "Weapon".to_string(),
        Some(Slot::Ammo) => "Ammo".to_string(),
        None => format!("Slot {code}"),
    }
}

/// The Bag's rows: what you wear first (with Unequip), then one per stack, then your coins and how
/// full the bag is.
pub(super) fn rows(view: &InventoryView, items: &Items, gear: &Gearbook) -> Vec<BagRow> {
    let group_of = |id: &str| items.get(id).map_or("", |i| i.group.as_str());
    let mut out = Vec::new();
    for (slot, id) in &view.equipped {
        out.push(BagRow {
            label: format!("{}: {}", slot_name(*slot), name_of(items, id)),
            colour: group_colour(group_of(id)),
            buttons: vec![(Choice::Unequip(*slot), "Unequip".to_string())],
        });
    }
    let mut held: BTreeMap<String, u32> = BTreeMap::new();
    for s in &view.bag {
        let n = held.entry(s.id.clone()).or_insert(0);
        *n = n.saturating_add(s.count);
    }
    for (id, count) in &held {
        // (a well formed id always makes a key; one that does not gets no buttons)
        let mut buttons = Vec::new();
        if let Some(key) = ItemKey::new(id) {
            let g = gear.get(id);
            // a weapon worn has left the bag, but worn ammo only stays named, so it is not offered again
            let worn_ammo = g.is_some_and(|g| g.slot == Some(Slot::Ammo)) && view.equipped.iter().any(|(_, e)| e == id);
            if g.is_some_and(|g| g.slot.is_some()) && !worn_ammo {
                buttons.push((Choice::Equip(key), "Equip".to_string()));
            }
            if heals(gear, id) {
                buttons.push((Choice::Use(key), "Use".to_string()));
            }
            buttons.push((Choice::Drop(key), "Drop".to_string()));
        }
        out.push(BagRow { label: format!("{} x{count}", name_of(items, id)), colour: group_colour(group_of(id)), buttons });
    }
    out.push(BagRow { label: format!("Coins: {}", view.coins), colour: group_colour("valuable"), buttons: Vec::new() });
    // the same count the server's bag rules make (a stack holds at most its item's stack size)
    let used = Inventory { bag: held, ..Inventory::default() }.stacks_used(items);
    out.push(BagRow { label: format!("{used}/{BAG_STACKS} stacks"), colour: theme::QUIET, buttons: Vec::new() });
    out
}

/// The scrolling list the rows are drawn in.
#[derive(Component)]
pub(super) struct BagList;

/// How far to move the scroll position (logical pixels, positive is down the list) so an item
/// spanning `top..bottom` lies inside the view `view_top..view_bottom` (all on one axis, in any one
/// unit). An item taller than the view shows its top.
pub(super) fn reveal(top: f32, bottom: f32, view_top: f32, view_bottom: f32) -> f32 {
    if top < view_top || bottom - top > view_bottom - view_top {
        top - view_top
    } else if bottom > view_bottom {
        bottom - view_bottom
    } else {
        0.0
    }
}

/// Moves the Bag's list: a newly focused row is brought into view (so the d-pad can reach every
/// row, and a redraw that resets the list returns to the focused row), then the wheel scrolls it.
/// Bevy limits the position only in its computed copy, so this keeps the stored one inside the
/// list (`0..=content - view`) itself; a reveal measures from where the layout drew the rows.
#[allow(clippy::too_many_arguments)] // a Bevy system: its parameters are its queries
pub(super) fn scroll(
    menus: Res<Menus>,
    wheel: Res<AccumulatedMouseScroll>,
    per_line: Res<MouseScrollPixelsPerLine>,
    focus: Res<InputFocus>,
    parents: Query<&ChildOf>,
    mut seen: Local<Option<Entity>>,
    mut lists: Query<(Entity, &ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<BagList>>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform), Without<BagList>>,
) {
    let Ok((list_e, list, at, mut pos)) = lists.single_mut() else {
        *seen = None;
        return;
    };
    if menus.top() != Some(Screen::Bag) {
        return;
    }
    let k = list.inverse_scale_factor();
    let max = ((list.content_size().y - list.size().y) * k).max(0.0);
    // start from the stored value (Bevy rounds its drawn copy down to a pixel, which would eat
    // sub-pixel wheel steps); the reveal below still measures from where rows are drawn
    let mut y = pos.y.clamp(0.0, max);
    // only rows in the list scroll it (the Blocks button below it does not)
    let in_list = focus.get().filter(|e| std::iter::successors(Some(*e), |c| parents.get(*c).ok().map(ChildOf::parent)).any(|c| c == list_e));
    if in_list.is_none() {
        // focus left the list: a row focused again later is revealed again
        *seen = None;
    }
    let row = in_list.filter(|e| Some(*e) != *seen);
    if let Some(e) = row
        && let Ok((node, node_at)) = nodes.get(e)
        // a row new to the layout has no size yet; try again next frame
        && list.size().y > 0.0
        && node.size().y > 0.0
    {
        let (list_y, row_y) = (at.translation.y, node_at.translation.y);
        let (half_list, half) = (list.size().y / 2.0, node.size().y / 2.0);
        y += reveal(row_y - half, row_y + half, list_y - half_list, list_y + half_list) * k;
        *seen = Some(e);
    }
    // a wheel notch is a line, or the pixels a touchpad sends
    let notch = match wheel.unit {
        MouseScrollUnit::Line => wheel.delta.y * *per_line,
        MouseScrollUnit::Pixel => wheel.delta.y,
    };
    y = (y - notch).clamp(0.0, max);
    if pos.y != y {
        pos.y = y;
    }
}

/// Draws the rows into `parent`, telling `note` each button's entity and choice (for the focus).
/// The coins and stacks lines (the last two, no buttons) stay under the list so they never scroll
/// out of sight; the rest scroll.
pub(super) fn draw(parent: &mut ChildSpawnerCommands, mut rows: Vec<BagRow>, style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    let tail = rows.split_off(rows.len().saturating_sub(2));
    // the panel is capped at the window's height, so the list gives way first (flex shrink); the
    // view-height cap keeps the hints and the Blocks button on screen on a short window too
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(14.0),
                width: Val::Px(560.0),
                min_height: Val::Px(0.0),
                max_height: Val::Vh(50.0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            BagList,
        ))
        .with_children(|list| rows_into(list, rows, style, note));
    parent
        .spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), width: Val::Px(560.0), flex_shrink: 0.0, ..default() })
        .with_children(|t| rows_into(t, tail, style, note));
}

fn rows_into(parent: &mut ChildSpawnerCommands, rows: Vec<BagRow>, style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    for row in rows {
        parent.spawn(Node { flex_direction: FlexDirection::Row, justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, width: Val::Percent(100.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
            r.spawn(text(row.label, style, 15.0, row.colour));
            r.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), align_items: AlignItems::Center, ..default() }).with_children(|right| {
                for (c, l) in row.buttons {
                    let e = right
                        .spawn(choice(c, Node { min_width: Val::Px(56.0), ..button_node() }))
                        .with_children(|b| {
                            b.spawn(theme::line(l, style, theme::Face::Body, 15.0, INK));
                        })
                        .id();
                    note(e, c);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input_focus::FocusCause;
    use vox_core::wire::ItemStack;

    const ITEMS: &str = r#"{"version":1,"items":[
        {"id":"coin_copper","name":"Copper coin","group":"valuable","stack":99,"value":1},
        {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60},
        {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
        {"id":"healing_potion","name":"Healing potion","group":"consumable","stack":20,"value":25},
        {"id":"apple","name":"Apple","group":"fruit","stack":64,"value":3}]}"#;
    const GEAR: &str = r#"{"version":1,"gear":[
        {"item":"iron_sword","kind":"weapon","slot":"weapon","class":"warrior","damage":[3,5],"ability":"cleave"},
        {"item":"arrow","kind":"ammo","slot":"ammo"},
        {"item":"healing_potion","kind":"consumable","heal":10}]}"#;

    fn books() -> (Items, Gearbook) {
        let items = Items::from_json(ITEMS).unwrap();
        let gear = Gearbook::from_json(GEAR, &items).unwrap();
        (items, gear)
    }

    fn stack(id: &str, count: u32) -> ItemStack {
        ItemStack { id: id.into(), count }
    }

    fn view() -> InventoryView {
        InventoryView { coins: 120, bag: vec![stack("healing_potion", 3), stack("apple", 5), stack("iron_sword", 1)], equipped: vec![(0, "iron_sword".into())] }
    }

    fn labels(b: &[(Choice, String)]) -> Vec<&str> {
        b.iter().map(|(_, l)| l.as_str()).collect()
    }

    #[test]
    fn bag_rows_put_what_you_wear_first() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        assert_eq!(r[0].label, "Weapon: Iron sword");
        assert_eq!(r[0].buttons, vec![(Choice::Unequip(0), "Unequip".to_string())]);
        assert_eq!(r[0].colour, group_colour("weapon"));
    }

    #[test]
    fn bag_rows_offer_only_what_each_stack_can_do() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        // stacks come after the equipment, in id order: apple, healing_potion, iron_sword
        assert_eq!(r[1].label, "Apple x5");
        assert_eq!(labels(&r[1].buttons), ["Drop"], "an apple is neither gear nor a heal");
        assert_eq!(r[2].label, "Healing potion x3");
        assert_eq!(labels(&r[2].buttons), ["Use", "Drop"]);
        assert_eq!(r[3].label, "Iron sword x1");
        assert_eq!(labels(&r[3].buttons), ["Equip", "Drop"]);
        let key = ItemKey::new("iron_sword").unwrap();
        assert_eq!(r[3].buttons[0].0, Choice::Equip(key));
        assert_eq!(r[3].buttons[1].0, Choice::Drop(key));
    }

    #[test]
    fn bag_rows_end_with_the_coins_and_the_stacks_used() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        let n = r.len();
        assert_eq!(r[n - 2].label, "Coins: 120");
        assert!(r[n - 2].buttons.is_empty());
        // one stack each of potions, apples and the sword
        assert_eq!(r[n - 1].label, "3/24 stacks");
        let many = InventoryView { coins: 0, bag: vec![stack("apple", 65)], equipped: vec![] };
        assert_eq!(rows(&many, &items, &gear).last().unwrap().label, "2/24 stacks", "65 apples fill two stacks of 64");
    }

    #[test]
    fn bag_worn_ammo_is_not_offered_again_and_an_unknown_item_can_only_be_dropped() {
        let (items, gear) = books();
        let v = InventoryView { coins: 0, bag: vec![stack("arrow", 20), stack("mystery_thing", 2)], equipped: vec![(1, "arrow".into())] };
        let r = rows(&v, &items, &gear);
        assert_eq!(r[0].label, "Ammo: Arrow");
        let arrows = r.iter().find(|x| x.label == "Arrow x20").unwrap();
        assert_eq!(labels(&arrows.buttons), ["Drop"], "the slot already names the arrow");
        let odd = r.iter().find(|x| x.label == "Mystery thing x2").unwrap();
        assert_eq!(labels(&odd.buttons), ["Drop"]);
        assert_eq!(odd.colour, INK);
    }

    #[test]
    fn bag_an_empty_bag_has_only_its_two_lines() {
        let (items, gear) = books();
        let v = InventoryView::default();
        let r = rows(&v, &items, &gear);
        assert_eq!(r.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["Coins: 0", "0/24 stacks"]);
        assert_eq!(line(None), "Your bag has not arrived yet.");
        assert_eq!(line(Some(&v)), "Your bag is empty.");
        assert!(line(Some(&view())).starts_with("Put on"));
    }

    #[test]
    fn bag_rows_read_the_real_data_files() {
        let r = rows(
            &InventoryView { coins: 1, bag: vec![stack("healing_potion", 1)], equipped: vec![] },
            crate::items::items(),
            crate::items::gearbook(),
        );
        assert_eq!(r[0].label, "Healing potion x1");
        assert_eq!(labels(&r[0].buttons), ["Use", "Drop"]);
    }

    /// A bag with `n` one-item stacks of invented tools, and the books that know them.
    fn full_bag(n: usize) -> (InventoryView, Items, Gearbook) {
        let list: Vec<String> = (0..n).map(|i| format!(r#"{{"id":"tool_{i:02}","name":"Tool {i}","group":"tool","stack":1,"value":1}}"#)).collect();
        let items = Items::from_json(&format!(r#"{{"version":1,"items":[{}]}}"#, list.join(","))).unwrap();
        let gear = Gearbook::from_json(r#"{"version":1,"gear":[]}"#, &items).unwrap();
        let bag = (0..n).map(|i| stack(&format!("tool_{i:02}"), 1)).collect();
        (InventoryView { coins: 5, bag, equipped: vec![] }, items, gear)
    }

    #[test]
    fn bag_reveal_moves_only_as_far_as_needed() {
        assert_eq!(reveal(10.0, 60.0, 0.0, 400.0), 0.0, "inside: stays");
        assert_eq!(reveal(380.0, 430.0, 0.0, 400.0), 30.0, "below: down by the overshoot");
        assert_eq!(reveal(-20.0, 30.0, 0.0, 400.0), -20.0, "above: up by the overshoot");
        assert_eq!(reveal(-20.0, 600.0, 0.0, 400.0), -20.0, "taller than the view: its top");
    }

    #[test]
    fn bag_a_full_bag_is_reachable_row_by_row_through_a_short_view() {
        let stacks = BAG_STACKS as usize;
        let (view, items, gear) = full_bag(stacks);
        let r = rows(&view, &items, &gear);
        assert_eq!(r.len(), stacks + 2, "every stack, the coins and the stacks line");
        // the last two lines are drawn under the list, so the list holds the stacks
        let listed = &r[..r.len() - 2];
        assert!(listed.iter().all(|x| !x.buttons.is_empty()), "every listed row has a button to focus");
        // lay the rows out as the screen does (50 px a row) in a 720p window's worth of list
        let (row_h, view_h) = (50.0_f32, 360.0_f32);
        let max = listed.len() as f32 * row_h - view_h;
        assert!(max > 0.0, "the bag is taller than the view, so it must scroll");
        // a wheel that overshoots the end stays at the end, and the first row is still reachable after
        let mut scroll = (max + 500.0).clamp(0.0, max);
        for i in (0..listed.len()).chain((0..listed.len()).rev()) {
            let (top, bottom) = (i as f32 * row_h - scroll, (i + 1) as f32 * row_h - scroll);
            scroll = (scroll + reveal(top, bottom, 0.0, view_h)).clamp(0.0, max);
            let (top, bottom) = (i as f32 * row_h - scroll, (i + 1) as f32 * row_h - scroll);
            assert!(top >= 0.0 && bottom <= view_h, "row {i} is in view when focused");
        }
    }

    /// A UI app with just enough of Bevy's layout to size and place nodes (as bevy_ui's own layout
    /// tests set one up) and the Bag's scroll system.
    fn ui_app() -> (App, Entity) {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        let mut app = App::new();
        // the picking and focus systems of the UI plugin want a window and a pointer; the layout does not,
        // so the ones that cannot run here are skipped rather than panicking
        app.set_error_handler(bevy::ecs::error::ignore)
            .add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::text::TextPlugin, bevy::ui::UiPlugin))
            .init_asset::<Image>()
            .init_resource::<HintStyle>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<MouseScrollPixelsPerLine>()
            .init_resource::<InputFocus>()
            .init_resource::<Menus>()
            .add_systems(Update, scroll);
        app.world_mut().resource_mut::<Menus>().open(Screen::Bag);
        let size = UVec2::new(1280, 720);
        let cam = app
            .world_mut()
            .spawn((
                Camera2d,
                Camera { computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() }, viewport: Some(Viewport { physical_size: size, ..default() }), ..default() },
            ))
            .id();
        (app, cam)
    }

    #[test]
    fn bag_scroll_system_keeps_every_row_reachable_after_a_wheel_overshoot() {
        let (mut app, cam) = ui_app();
        let (view, items, gear) = full_bag(BAG_STACKS as usize);
        let style = app.world().resource::<HintStyle>().clone();
        let mut buttons: Vec<Entity> = Vec::new();
        let mut outside = Entity::PLACEHOLDER;
        app.world_mut()
            .commands()
            .spawn((Node { width: Val::Px(1280.0), height: Val::Px(720.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }, UiTargetCamera(cam)))
            .with_children(|panel| {
                draw(panel, rows(&view, &items, &gear), &style, &mut |e, _| buttons.push(e));
                outside = panel.spawn(Node { width: Val::Px(100.0), height: Val::Px(40.0), flex_shrink: 0.0, ..default() }).id();
            });
        app.world_mut().flush();
        let step = |app: &mut App, n: usize| (0..n).for_each(|_| app.update());
        step(&mut app, 3);
        let list_of = |app: &mut App| {
            let mut q = app.world_mut().query_filtered::<(&ComputedNode, &UiGlobalTransform, &ScrollPosition), With<BagList>>();
            let (n, t, p) = q.single(app.world()).unwrap();
            (n.size().y, n.content_size().y, t.translation.y, p.y, n.scroll_position.y)
        };
        let (view_h, content_h, _, _, _) = list_of(&mut app);
        assert!(view_h > 0.0 && content_h > view_h, "a full bag overflows its list ({content_h} in {view_h})");
        let in_view = |app: &mut App, e: Entity| {
            let (view_h, _, list_y, _, _) = list_of(app);
            let (n, t) = {
                let mut q = app.world_mut().query::<(&ComputedNode, &UiGlobalTransform)>();
                let (n, t) = q.get(app.world(), e).unwrap();
                (n.size().y, t.translation.y)
            };
            t - n / 2.0 >= list_y - view_h / 2.0 - 0.5 && t + n / 2.0 <= list_y + view_h / 2.0 + 0.5
        };
        // a wheel that goes far past the end stops at the end, and does not pile up
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta = Vec2::new(0.0, -50.0);
        step(&mut app, 3);
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta = Vec2::ZERO;
        step(&mut app, 2);
        let (view_h, content_h, _, stored, drawn) = list_of(&mut app);
        assert!((stored - (content_h - view_h)).abs() < 1.0, "stored {stored} is the end {}", content_h - view_h);
        assert!((drawn - stored).abs() < 1.0);
        // the first row, focused, comes into view
        let first = buttons[0];
        assert!(!in_view(&mut app, first), "the first row is scrolled away");
        app.world_mut().resource_mut::<InputFocus>().set(first, FocusCause::Navigated);
        step(&mut app, 3);
        assert!(in_view(&mut app, first), "the focused first row is in view");
        // and the last
        let last = *buttons.last().unwrap();
        app.world_mut().resource_mut::<InputFocus>().set(last, FocusCause::Navigated);
        step(&mut app, 3);
        assert!(in_view(&mut app, last), "the focused last row is in view");
        // a node outside the list does not move it
        let before = list_of(&mut app).3;
        app.world_mut().resource_mut::<InputFocus>().set(outside, FocusCause::Navigated);
        step(&mut app, 3);
        assert_eq!(list_of(&mut app).3, before);
        // the coins and stacks lines are drawn under the list, never inside it
        let mut texts = app.world_mut().query::<(Entity, &Text)>();
        let lines: Vec<Entity> = texts.iter(app.world()).filter(|(_, t)| t.0.starts_with("Coins") || t.0.ends_with("stacks")).map(|(e, _)| e).collect();
        assert_eq!(lines.len(), 2, "both lines are drawn");
        for line in lines {
            let mut at = line;
            while let Some(parent) = app.world().get::<ChildOf>(at).map(ChildOf::parent) {
                assert!(app.world().get::<BagList>(parent).is_none(), "a line sits inside the scrolling list");
                at = parent;
            }
        }
    }
}
