//! The Travel screen's map: a top-down schematic of the waypoints you found, centred on you, north
//! up. The layout (`layout`) is plain arithmetic with no Bevy; `spawn` draws it and `style_map`
//! lights the dot of the row in focus.
//!
//! Axes: the world's -z is north (the editor's plan view and `forward` agree), +x is east, so a
//! waypoint north of you is drawn above the centre.
//!
//! Scale: radius grows with the square root of the distance. Waypoints run from a few metres to
//! tens of kilometres, and a linear scale would pack every near one on top of you; a square root
//! keeps the order and spreads the near ones, and bearings stay true. The two rings say what
//! distance they stand for, so the map is still readable as a scale.

use bevy::{
    input_focus::InputFocus,
    prelude::*,
};

use super::{Choice, EDGE, EDGE_FOCUS, INK, QUIET, rows::metres, text};
use crate::{client::WayId, input::hints::HintStyle};

/// The map's side in pixels.
pub(super) const MAP_PX: f32 = 280.0;
/// Room kept at the edge so a dot and its ring are not clipped.
const MARGIN_PX: f32 = 16.0;
/// The range the map shows at least, in metres, so a waypoint a few steps away is not drawn at the rim.
const MIN_RANGE_M: f32 = 100.0;
/// A dot's side in pixels.
const DOT_PX: f32 = 10.0;
/// A name's size, and its width per character (an estimate, to keep names from overlapping).
const LABEL_PX: f32 = 10.0;
const LABEL_CHAR_PX: f32 = 5.6;

/// One waypoint on the map.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Dot {
    pub id: WayId,
    pub name: String,
    /// Metres from you.
    pub metres: f32,
    /// Pixels from the map's centre (x right, y down).
    pub at: [f32; 2],
    /// Whether its name is drawn on the map (the selected one's is always in the caption).
    pub label: bool,
    /// Whether the name goes left of the dot (it would run off the right edge).
    pub label_left: bool,
}

/// The map: its dots and the rings (radius in pixels, distance in metres).
#[derive(Clone, Debug, PartialEq, Default)]
pub(super) struct Layout {
    pub dots: Vec<Dot>,
    pub rings: Vec<(f32, f32)>,
}

/// Lays `ways` (id, name, place in blocks) out around `feet` on a map `side` pixels across.
/// Nearest first is the caller's order: earlier names win a clash.
pub(super) fn layout(ways: &[(WayId, String, [f32; 3])], feet: [f32; 3], side: f32) -> Layout {
    let half = side / 2.0;
    let usable = (half - MARGIN_PX).max(1.0);
    let rel = |at: &[f32; 3]| [(at[0] - feet[0]) * vox_core::BLOCK_M, (at[2] - feet[2]) * vox_core::BLOCK_M];
    let dist = |r: [f32; 2]| (r[0] * r[0] + r[1] * r[1]).sqrt();
    let range = ways.iter().map(|(_, _, at)| dist(rel(at))).filter(|d| d.is_finite()).fold(MIN_RANGE_M, f32::max);
    let mut taken: Vec<[f32; 4]> = vec![[half - 12.0, half - 12.0, half + 12.0, half + 12.0]]; // you
    let mut dots = Vec::new();
    for (id, name, at) in ways {
        let r = rel(at);
        let d = dist(r);
        if !d.is_finite() {
            continue;
        }
        let px = usable * (d / range).sqrt();
        let (x, y) = if d > 0.0 { (r[0] / d * px, r[1] / d * px) } else { (0.0, 0.0) };
        let (cx, cy) = (half + x, half + y);
        let w = name.chars().count() as f32 * LABEL_CHAR_PX;
        let label_left = cx + DOT_PX + w > side;
        let (l, r_) = if label_left { (cx - DOT_PX - w, cx - DOT_PX / 2.0) } else { (cx + DOT_PX / 2.0, cx + DOT_PX + w) };
        let rect = [l, cy - LABEL_PX / 2.0 - 1.0, r_, cy + LABEL_PX / 2.0 + 1.0];
        let clash = taken.iter().any(|t| rect[0] < t[2] && t[0] < rect[2] && rect[1] < t[3] && t[1] < rect[3]);
        if !clash {
            taken.push(rect);
        }
        // the dot itself blocks later names too
        taken.push([cx - DOT_PX / 2.0, cy - DOT_PX / 2.0, cx + DOT_PX / 2.0, cy + DOT_PX / 2.0]);
        dots.push(Dot { id: *id, name: name.clone(), metres: d, at: [x, y], label: !clash, label_left });
    }
    // radius is usable * sqrt(d / range): the quarter range is at half the radius
    Layout { dots, rings: vec![(usable, range), (usable / 2.0, range / 4.0)] }
}

/// A dot on the map; it is also a [`Choice`], so a click on it travels.
#[derive(Component)]
pub(super) struct MapDot {
    id: WayId,
    caption: String,
}

/// The line under the map: the focused waypoint's name and distance.
#[derive(Component)]
pub(super) struct MapCaption;

const YOU: Color = Color::srgb(0.45, 0.95, 0.55);
const HERE_DOT: Color = Color::srgb(0.55, 0.72, 1.0);
const FAR_DOT: Color = Color::srgb(1.0, 0.78, 0.4);
const LIT: Color = Color::WHITE;

/// Draws the map as a column: the square, then its caption.
pub(super) fn spawn(parent: &mut ChildSpawnerCommands, lay: &Layout, style: &HintStyle) {
    parent.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(8.0), ..default() }).with_children(|col| {
        let half = MAP_PX / 2.0;
        let abs = |x: f32, y: f32| Node { position_type: PositionType::Absolute, left: Val::Px(x), top: Val::Px(y), ..default() };
        col.spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(MAP_PX),
                position_type: PositionType::Relative,
                overflow: Overflow::clip(),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            BorderColor::all(EDGE),
        ))
        .with_children(|map| {
            // (the 2 px border is inside the box, so positions are shifted by it)
            for (r, m) in &lay.rings {
                map.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(half - r - 2.0),
                        top: Val::Px(half - r - 2.0),
                        width: Val::Px(r * 2.0),
                        height: Val::Px(r * 2.0),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                ));
                // at the ring's south, just inside it: its north is where the "N" is
                map.spawn((abs(half + 3.0, half + r - 13.0), text(metres(*m), style, 9.0, QUIET)));
            }
            map.spawn((abs(half - 3.0, 1.0), text("N", style, 11.0, INK)));
            map.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(half - 5.0 - 2.0),
                    top: Val::Px(half - 5.0 - 2.0),
                    width: Val::Px(10.0),
                    height: Val::Px(10.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(YOU),
            ));
            map.spawn((abs(half + 7.0, half - 5.0), text("You", style, LABEL_PX, YOU)));
            for d in &lay.dots {
                let (cx, cy) = (half + d.at[0] - 2.0, half + d.at[1] - 2.0);
                map.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(cx - DOT_PX / 2.0),
                        top: Val::Px(cy - DOT_PX / 2.0),
                        width: Val::Px(DOT_PX),
                        height: Val::Px(DOT_PX),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        ..default()
                    },
                    BackgroundColor(base_colour(d.id)),
                    Outline::new(Val::Px(2.0), Val::Px(1.0), Color::NONE),
                    Choice::Travel(d.id),
                    MapDot { id: d.id, caption: format!("{} ({})", d.name, metres(d.metres)) },
                ));
                if d.label {
                    let w = d.name.chars().count() as f32 * LABEL_CHAR_PX;
                    let x = if d.label_left { cx - DOT_PX / 2.0 - 3.0 - w } else { cx + DOT_PX / 2.0 + 3.0 };
                    map.spawn((abs(x, cy - LABEL_PX / 2.0 - 1.0), text(d.name.as_str(), style, LABEL_PX, INK)));
                }
            }
        });
        col.spawn((text(hint(lay), style, 13.0, QUIET), MapCaption));
    });
}

fn base_colour(id: WayId) -> Color {
    match id {
        WayId::Here(_) => HERE_DOT,
        WayId::Far(_) => FAR_DOT,
    }
}

fn hint(lay: &Layout) -> &'static str {
    if lay.dots.is_empty() { "" } else { "Blue: this tile. Amber: another tile. Click a dot to go." }
}

/// Lights the dot of the row (or dot) in focus and names it under the map.
pub(super) fn style_map(
    focus: Res<InputFocus>,
    choices: Query<&Choice>,
    mut dots: Query<(&MapDot, &mut BackgroundColor, &mut Outline)>,
    mut caption: Query<&mut Text, With<MapCaption>>,
) {
    let on = focus.get().and_then(|e| choices.get(e).ok()).copied();
    let mut name: Option<&str> = None;
    for (dot, mut bg, mut outline) in &mut dots {
        let lit = on == Some(Choice::Travel(dot.id));
        let (want_bg, want_ring) = if lit { (LIT, EDGE_FOCUS) } else { (base_colour(dot.id), Color::NONE) };
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
        if outline.color != want_ring {
            outline.color = want_ring;
        }
        if lit {
            name = Some(dot.caption.as_str());
        }
    }
    if let (Some(name), Ok(mut t)) = (name, caption.single_mut()) {
        if t.0 != name {
            t.0 = name.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::entity::EntityId;

    fn b(m: f32) -> f32 {
        vox_core::in_blocks(m)
    }
    fn way(i: u32, x_m: f32, z_m: f32) -> (WayId, String, [f32; 3]) {
        (WayId::Here(EntityId(i)), format!("w{i}"), [b(x_m), 0.0, b(z_m)])
    }

    #[test]
    fn north_is_up_and_east_is_right() {
        let l = layout(&[way(1, 0.0, -500.0), way(2, 500.0, 0.0), way(3, 0.0, 500.0)], [0.0; 3], MAP_PX);
        assert!(l.dots[0].at[1] < -50.0 && l.dots[0].at[0].abs() < 1e-3, "north: {:?}", l.dots[0].at);
        assert!(l.dots[1].at[0] > 50.0 && l.dots[1].at[1].abs() < 1e-3, "east: {:?}", l.dots[1].at);
        assert!(l.dots[2].at[1] > 50.0, "south is down");
    }

    #[test]
    fn it_is_relative_to_where_you_stand() {
        let l = layout(&[way(1, 1000.0, 1000.0)], [b(1000.0), 5.0, b(1000.0)], MAP_PX);
        assert_eq!(l.dots[0].at, [0.0, 0.0]);
        assert_eq!(l.dots[0].metres, 0.0);
    }

    #[test]
    fn the_farthest_sits_on_the_outer_ring_and_all_fit() {
        let ways = [way(1, 30_000.0, 0.0), way(2, 120.0, 0.0), way(3, -9_000.0, 20_000.0)];
        let l = layout(&ways, [0.0; 3], MAP_PX);
        let outer = l.rings[0].0;
        assert!((outer - (MAP_PX / 2.0 - MARGIN_PX)).abs() < 1e-3);
        for d in &l.dots {
            let r = (d.at[0] * d.at[0] + d.at[1] * d.at[1]).sqrt();
            assert!(r <= outer + 1e-3, "{r} within {outer}");
        }
        let far = (l.dots[0].at[0].powi(2) + l.dots[0].at[1].powi(2)).sqrt();
        assert!(far > outer * 0.8, "30 km is at {far}");
        assert!((l.rings[0].1 - 30_000.0).abs() < 1.0 && (l.rings[1].1 - 7_500.0).abs() < 1.0);
    }

    #[test]
    fn the_square_root_spreads_the_near_ones() {
        // 1 km of a 25 km range is 4% of the way out on a linear scale, and sqrt(1/25) = 20% on this one
        let l = layout(&[way(1, 1_000.0, 0.0), way(2, 25_000.0, 0.0)], [0.0; 3], MAP_PX);
        let usable = MAP_PX / 2.0 - MARGIN_PX;
        assert!((l.dots[0].at[0] - usable * 0.2).abs() < 0.01, "{:?}", l.dots[0].at);
        assert!((l.dots[1].at[0] - usable).abs() < 0.01);
    }

    #[test]
    fn a_lone_near_waypoint_is_not_flung_to_the_rim() {
        let l = layout(&[way(1, 10.0, 0.0)], [0.0; 3], MAP_PX);
        assert!(l.dots[0].at[0] < 0.4 * (MAP_PX / 2.0 - MARGIN_PX), "{:?}", l.dots[0].at);
        assert_eq!(l.rings[0].1, MIN_RANGE_M);
    }

    #[test]
    fn nothing_and_nonsense_do_not_panic() {
        assert!(layout(&[], [0.0; 3], MAP_PX).dots.is_empty());
        let bad = [(WayId::Far(0), "x".to_string(), [f32::NAN, 0.0, 0.0])];
        assert!(layout(&bad, [0.0; 3], MAP_PX).dots.is_empty());
    }

    #[test]
    fn a_name_that_would_overlap_is_left_off_and_one_at_the_right_edge_goes_left() {
        let l = layout(&[way(1, 300.0, 0.0), way(2, 302.0, 1.0), way(3, 400.0, 0.0)], [0.0; 3], MAP_PX);
        assert!(l.dots[0].label);
        assert!(!l.dots[1].label, "same place as the first");
        assert!(l.dots[2].label_left, "400 m is the rim: {:?}", l.dots[2]);
    }
}
