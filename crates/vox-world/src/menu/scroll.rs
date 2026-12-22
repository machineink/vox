//! A scrolling list for the menu's tall screens (Controls, Settings, Graphics and the rest), so
//! every row can be reached on a small window or a large UI scale. The title, the tabs and the
//! button hints stay where they are; the rows between them scroll with the mouse wheel, a bar the
//! pointer can drag, and focus (a row that takes focus from the keyboard or a controller is brought
//! into view). The sums are in `visible_offset` and `thumb`, which have tests.

use bevy::{
    input::mouse::{MouseScrollUnit, MouseWheel},
    input_focus::InputFocus,
    picking::events::PointerDrag,
    prelude::*,
    ui::{ComputedNode, UiGlobalTransform, UiScale},
};

use super::theme::{EDGE, EDGE_FOCUS};

/// The list that scrolls (at most one on screen).
#[derive(Component)]
pub struct MenuScroll;

/// The bar beside it, which shows only while the list is taller than the room it has.
#[derive(Component)]
struct Track;

/// The part of the bar the pointer drags.
#[derive(Component)]
struct Thumb;

/// How far the list was scrolled, kept so a redraw (every choice redraws the screen) does not send
/// it back to the top.
#[derive(Resource, Default)]
pub struct Kept {
    pub screen: Option<super::Screen>,
    pub y: f32,
}

const BAR: f32 = 8.0;
/// The thumb is never shorter than this, so it can always be grabbed.
const THUMB_MIN: f32 = 28.0;
/// Logical pixels one wheel notch scrolls.
const LINE: f32 = 48.0;

/// Spawns the list and its bar into `panel`: `fill` draws the rows into the list. With `scrolls`
/// false the list is a plain column (the Blocks screen scrolls its own grid).
pub fn area(panel: &mut ChildSpawnerCommands, scrolls: bool, row_gap: f32, kept_y: f32, fill: impl FnOnce(&mut ChildSpawnerCommands)) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Stretch,
            align_self: AlignSelf::Stretch,
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(10.0),
            // the list gives up height before the title or the hints do
            min_height: Val::Px(0.0),
            flex_shrink: 1.0,
            ..default()
        })
        .with_children(|both| {
            let mut list = both.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(row_gap),
                min_height: Val::Px(0.0),
                overflow: if scrolls { Overflow::scroll_y() } else { Overflow::visible() },
                ..default()
            });
            if scrolls {
                list.insert((MenuScroll, ScrollPosition(Vec2::new(0.0, kept_y))));
            }
            list.with_children(fill);
            if scrolls {
                both.spawn((
                    Track,
                    Node { width: Val::Px(BAR), border_radius: BorderRadius::all(Val::Px(BAR / 2.0)), ..default() },
                    BackgroundColor(EDGE.with_alpha(0.35)),
                    Visibility::Hidden,
                ))
                .with_children(|track| {
                    track
                        .spawn((
                            Thumb,
                            Node {
                                position_type: PositionType::Absolute,
                                width: Val::Px(BAR),
                                height: Val::Px(THUMB_MIN),
                                border_radius: BorderRadius::all(Val::Px(BAR / 2.0)),
                                ..default()
                            },
                            BackgroundColor(EDGE_FOCUS),
                        ))
                        .observe(drag);
                });
            }
        });
}

/// The list's size and how far it can scroll, in the list's own (logical) pixels:
/// (room shown, content, furthest scroll).
fn extent(node: &ComputedNode) -> (f32, f32, f32) {
    let k = node.inverse_scale_factor();
    let room = node.size().y * k;
    let content = node.content_size().y * k;
    (room, content, (content - room).max(0.0))
}

/// The thumb's (top, length) in a track `track` long, for a list `room` of `content` tall scrolled
/// `at`; None when everything fits.
pub fn thumb(track: f32, room: f32, content: f32, at: f32) -> Option<(f32, f32)> {
    if content <= room + 1.0 || track <= 0.0 {
        return None;
    }
    let len = (track * room / content).clamp(THUMB_MIN.min(track), track);
    let far = content - room;
    Some(((at / far).clamp(0.0, 1.0) * (track - len), len))
}

/// How far to scroll (from `at`) to bring a row `top..bottom` (measured from the list's top edge as
/// it is now) into a list `room` tall. Zero when it already shows.
pub fn visible_offset(top: f32, bottom: f32, room: f32) -> f32 {
    if top < 0.0 {
        top
    } else if bottom > room {
        // a row taller than the room shows its top
        (bottom - room).min(top)
    } else {
        0.0
    }
}

/// The wheel scrolls the list.
fn wheel(mut wheel: MessageReader<MouseWheel>, mut lists: Query<(&mut ScrollPosition, &ComputedNode), With<MenuScroll>>) {
    let delta: f32 = wheel.read().map(|e| -e.y * if e.unit == MouseScrollUnit::Line { LINE } else { 1.0 }).sum();
    if delta == 0.0 {
        return;
    }
    for (mut at, node) in &mut lists {
        let far = extent(node).2;
        at.y = (at.y + delta).clamp(0.0, far);
    }
}

/// Dragging the thumb.
fn drag(drag: On<PointerDrag>, scale: Res<UiScale>, tracks: Query<&ComputedNode, With<Track>>, parents: Query<&ChildOf>, mut lists: Query<(&mut ScrollPosition, &ComputedNode), With<MenuScroll>>) {
    let Ok((mut at, list)) = lists.single_mut() else { return };
    let Some(track) = parents.get(drag.entity).ok().and_then(|p| tracks.get(p.parent()).ok()) else { return };
    let (room, content, far) = extent(list);
    let track_len = track.size().y * track.inverse_scale_factor();
    let Some((_, len)) = thumb(track_len, room, content, 0.0) else { return };
    if track_len > len {
        // the pointer moves in window pixels; the list is in pixels at the UI scale
        at.y = (at.y + drag.delta.y / scale.0.max(0.1) * far / (track_len - len)).clamp(0.0, far);
    }
}

/// Lays the bar out from the list: where the thumb is, and whether the bar shows at all.
fn bar(lists: Query<(&ScrollPosition, &ComputedNode), With<MenuScroll>>, mut tracks: Query<(&ComputedNode, &mut Visibility, &Children), With<Track>>, mut thumbs: Query<&mut Node, With<Thumb>>) {
    let (Ok((at, list)), Ok((track, mut shown, kids))) = (lists.single(), tracks.single_mut()) else { return };
    let (room, content, _) = extent(list);
    let track_len = track.size().y * track.inverse_scale_factor();
    let want = thumb(track_len, room, content, at.y);
    let vis = if want.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    if *shown != vis {
        *shown = vis;
    }
    if let (Some((top, len)), Some(&kid)) = (want, kids.first())
        && let Ok(mut node) = thumbs.get_mut(kid)
        && (node.top != Val::Px(top) || node.height != Val::Px(len))
    {
        node.top = Val::Px(top);
        node.height = Val::Px(len);
    }
}

/// Brings the focused row into the list, once each time focus moves (a row that is not laid out
/// yet is tried again next frame).
fn follow(
    focus: Res<InputFocus>,
    mut done: Local<Option<Entity>>,
    parents: Query<&ChildOf>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut lists: Query<(Entity, &mut ScrollPosition, &ComputedNode, &UiGlobalTransform), With<MenuScroll>>,
) {
    let Some(target) = focus.get() else {
        *done = None;
        return;
    };
    if *done == Some(target) {
        return;
    }
    let Ok((list, mut at, list_node, list_at)) = lists.single_mut() else { return };
    if !std::iter::successors(Some(target), |e| parents.get(*e).ok().map(|p| p.parent())).any(|e| e == list) {
        return;
    }
    let Ok((node, node_at)) = nodes.get(target) else { return };
    if node.size().y <= 0.0 || list_node.size().y <= 0.0 {
        return;
    }
    let k = list_node.inverse_scale_factor();
    // both centres are in window pixels; the list's top edge is half its height above its centre
    let list_top = list_at.translation.y - list_node.size().y / 2.0;
    let top = (node_at.translation.y - node.size().y / 2.0 - list_top) * k;
    let bottom = top + node.size().y * k;
    let (room, _, far) = extent(list_node);
    at.y = (at.y + visible_offset(top, bottom, room)).clamp(0.0, far);
    *done = Some(target);
}

/// Writes the list's offset down for the next redraw.
fn remember(mut kept: ResMut<Kept>, menus: Res<super::Menus>, lists: Query<&ScrollPosition, With<MenuScroll>>) {
    if let Ok(at) = lists.single() {
        let screen = menus.top();
        if kept.screen != screen || kept.y != at.y {
            *kept = Kept { screen, y: at.y };
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Kept>().add_systems(Update, (wheel, follow, bar, remember).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bar_when_everything_fits() {
        assert_eq!(thumb(300.0, 300.0, 300.0, 0.0), None);
        assert_eq!(thumb(300.0, 300.0, 300.5, 0.0), None);
    }

    #[test]
    fn the_thumb_is_the_share_shown_and_reaches_both_ends() {
        let (top, len) = thumb(300.0, 300.0, 600.0, 0.0).unwrap();
        assert_eq!((top, len), (0.0, 150.0));
        let (top, len) = thumb(300.0, 300.0, 600.0, 300.0).unwrap();
        assert_eq!((top + len, len), (300.0, 150.0));
        // a very long list keeps a thumb that can be grabbed
        let (_, len) = thumb(300.0, 300.0, 30_000.0, 0.0).unwrap();
        assert_eq!(len, THUMB_MIN);
        // and past the end stays on the track
        let (top, len) = thumb(300.0, 300.0, 600.0, 9_999.0).unwrap();
        assert_eq!(top + len, 300.0);
    }

    #[test]
    fn a_row_out_of_view_is_brought_in_by_the_least_it_takes() {
        // shows already
        assert_eq!(visible_offset(10.0, 40.0, 200.0), 0.0);
        assert_eq!(visible_offset(0.0, 200.0, 200.0), 0.0);
        // above: up by how far above
        assert_eq!(visible_offset(-30.0, 0.0, 200.0), -30.0);
        // below: down until its bottom edge is at the bottom
        assert_eq!(visible_offset(190.0, 230.0, 200.0), 30.0);
        // taller than the room: its top
        assert_eq!(visible_offset(50.0, 400.0, 200.0), 50.0);
    }
}
