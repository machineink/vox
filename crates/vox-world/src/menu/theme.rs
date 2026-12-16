//! The menus' look: the colours, the faces and the few node shapes every screen shares. Dark navy
//! panels, one amber accent for what has focus and what is chosen, Space Grotesk for titles and
//! choices, Inter for the rest (`assets/fonts/README.md`). The design these follow is the menu
//! mock-up John approved on 2026-12-15 (docs/design/menus.md).

use bevy::prelude::*;

use crate::input::hints::HintStyle;

/// The night behind every screen that hides the world.
pub const NIGHT: Color = Color::srgb(0.027, 0.051, 0.110);
// Bevy blends UI colours in linear light, so a faint white wash that reads as a hint of grey in
// the mock-up's CSS comes out a flat mid grey here. The fills that sit on the navy are therefore
// opaque, worked out from the mock-up's colours blended over the panel as CSS would.

/// A screen's panel: opaque, so the HUD behind it does not show through.
pub const PANEL: Color = Color::srgb(0.031, 0.051, 0.110);
/// A card on a panel, or over the world.
pub const CARD: Color = Color::srgba(0.047, 0.075, 0.150, 0.96);
/// A choice at rest: white at 3.5% over the panel.
pub const BUTTON: Color = Color::srgb(0.065, 0.084, 0.141);
/// A choice with focus: the accent at 14% over the panel.
pub const BUTTON_FOCUS: Color = Color::srgb(0.167, 0.143, 0.134);
/// Edges of panels, cards and choices at rest: white at 12% over the panel.
pub const EDGE: Color = Color::srgb(0.147, 0.165, 0.217);
/// The edge of the choice with focus.
pub const EDGE_FOCUS: Color = Color::srgb(1.0, 0.71, 0.28);
/// The accent (#ffb547).
pub const ACCENT: Color = Color::srgb(1.0, 0.71, 0.28);
/// Text on the accent.
pub const ON_ACCENT: Color = Color::srgb(0.10, 0.07, 0.02);
/// Text.
pub const INK: Color = Color::srgb(0.93, 0.95, 0.97);
/// Quieter text: notes, captions, values beside their labels. 7:1 on the panel.
pub const QUIET: Color = Color::srgb(0.66, 0.71, 0.78);
/// Nothing: a quiet choice at rest has no fill and no edge.
pub const CLEAR: Color = Color::NONE;

/// A choice that shows no box until it has focus: the title's and the pause menu's lists.
#[derive(Component)]
pub struct Quiet;

/// The faces of a line of text, by what it is.
#[derive(Clone, Copy)]
pub enum Face {
    /// running text (Inter Medium)
    Body,
    /// emphasis and labels (Inter SemiBold)
    Strong,
    /// choices and card titles (Space Grotesk SemiBold)
    Heading,
    /// screen titles and the logo (Space Grotesk Bold)
    Display,
}

/// A line of text in a face, a size in pixels and a colour.
pub fn line(s: impl Into<String>, style: &HintStyle, face: Face, size: f32, colour: Color) -> impl Bundle {
    let font = match face {
        Face::Body => &style.menu.body,
        Face::Strong => &style.menu.strong,
        Face::Heading => &style.menu.heading,
        Face::Display => &style.menu.display,
    };
    (Text::new(s), TextFont { font: font.clone().into(), font_size: bevy::text::FontSize::Px(size), ..default() }, TextColor(colour))
}

/// A card: a rounded box of its own colour with a faint edge, its contents in a column.
pub fn card(gap: f32) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(gap),
            padding: UiRect::axes(Val::Px(24.0), Val::Px(22.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(16.0)),
            ..default()
        },
        BackgroundColor(CARD),
        BorderColor::all(EDGE),
    )
}

/// A small label in capitals over a value (TIME, WEATHER, BLOCK SIZE).
pub fn overline(s: &str, style: &HintStyle, colour: Color) -> impl Bundle {
    line(s.to_uppercase(), style, Face::Strong, 12.0, colour)
}

/// A pill-shaped tag with an accent edge (a planet's kind, the build's version).
pub fn tag(parent: &mut ChildSpawnerCommands, s: &str, style: &HintStyle) {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(999.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 0.71, 0.28, 0.5)),
        ))
        .with_children(|t| {
            t.spawn(line(s, style, Face::Strong, 12.0, Color::srgb(1.0, 0.81, 0.52)));
        });
}

/// The logo: the block mark and VOX beside it.
pub fn logo(parent: &mut ChildSpawnerCommands, style: &HintStyle, size: f32) {
    let u = size / 16.0;
    parent.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::End, column_gap: Val::Px(size * 0.22), ..default() }).with_children(|row| {
        // four blocks of the accent in three shades, as the mock-up's mark
        row.spawn(Node { width: Val::Px(size * 0.62), height: Val::Px(size * 0.62), ..default() }).with_children(|mark| {
            for (x, y, w, h, c) in [
                (0.0, 4.0, 8.0, 8.0, Color::srgb(1.0, 0.71, 0.28)),
                (8.0, 4.0, 8.0, 8.0, Color::srgb(0.85, 0.54, 0.12)),
                (4.0, 0.0, 8.0, 4.0, Color::srgb(1.0, 0.82, 0.54)),
                (4.0, 12.0, 8.0, 4.0, Color::srgb(0.66, 0.39, 0.05)),
            ] {
                let s = size * 0.62 / 16.0;
                mark.spawn((
                    Node { position_type: PositionType::Absolute, left: Val::Px(x * s), top: Val::Px(y * s), width: Val::Px(w * s), height: Val::Px(h * s), ..default() },
                    BackgroundColor(c),
                ));
            }
        });
        row.spawn((line("VOX", style, Face::Display, size, INK), Node { margin: UiRect::bottom(Val::Px(-u * 2.0)), ..default() }));
    });
}
