//! The screens laid out on the whole window rather than in the centred panel: the title screen
//! (over a drawn landscape), the pause menu (a side panel over the world) and Worlds (the planets,
//! as cards). The layout follows the approved mock-up (docs/design/menus.md); the choices are the
//! menu's own [`Choice`]s, so focus, the d-pad and the mouse work as on every other screen.

use bevy::prelude::*;

use super::{Choice, Screen, choice, theme::{self, Face, line}};
use crate::{
    client::WorldClient,
    input::{Action, hints::{Hint, HintStyle, hint_node}},
};

/// What these screens read to draw themselves.
pub(super) struct Ctx<'a> {
    pub style: &'a HintStyle,
    pub w: &'a WorldClient,
    /// the pause menu's choices (`super::pause_items`)
    pub pause: Vec<(&'static str, Choice)>,
}

/// The place a world's name stands for, as a player says it: `atlas-home-3-4` is Home, `orbit` Orbit.
pub fn place_name(world: &str) -> String {
    let base = world.strip_prefix("atlas-").and_then(|rest| rest.split('-').next()).unwrap_or(world);
    let base = match base {
        "sea" | "sea-half" => "tempest",
        "islands" => "ember",
        "void" => "lumen",
        "yard" => "home",
        "moon_base" => "moon",
        other => other,
    };
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect::<String>().replace('_', " "),
        None => "Vox".into(),
    }
}

/// The time of day in words, from the world's hour (0-24).
pub fn time_of_day(hours: f32) -> &'static str {
    match hours.rem_euclid(24.0) {
        h if h < 5.0 => "Night",
        h if h < 7.0 => "Dawn",
        h if h < 12.0 => "Morning",
        h if h < 17.0 => "Afternoon",
        h if h < 19.5 => "Dusk",
        h if h < 21.5 => "Evening",
        _ => "Night",
    }
}

// ---- the landscape behind the title

/// A box of the drawn landscape, in the mock-up's 1280 x 720 frame, and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub colour: [f32; 3],
}

const FRAME: [f32; 2] = [1280.0, 720.0];

/// One layer of ground: columns `w` wide, their tops following two sine waves round `base`,
/// snapped to whole blocks.
fn columns(w: f32, base: f32, amp: f32, freq: f32, phase: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut x = 0.0;
    while x < FRAME[0] {
        let y = base - amp * (0.6 * (x * freq + phase).sin() + 0.4 * (x * freq * 2.7 + phase * 1.7).sin());
        out.push((x, (y / w).round() * w));
        x += w;
    }
    out
}

/// The landscape behind the title: a blocky moon, far hills, near hills, grass, trees and a lit
/// house, back to front. Deterministic, so every start draws the same picture.
pub fn landscape() -> Vec<Block> {
    let mut out = Vec::new();
    let full = |x: f32, y: f32, w: f32, c: [f32; 3]| Block { x, y, w, h: FRAME[1] - y, colour: c };
    // the moon, as rows of blocks round a circle
    let (mx, my, r, b) = (660.0f32, 112.0f32, 56.0f32, 8.0f32);
    let mut yy = -r;
    while yy < r {
        let half = (((r * r - (yy + b / 2.0).powi(2)).max(0.0)).sqrt() / b).floor() * b;
        if half > 0.0 {
            out.push(Block { x: mx - half, y: my + yy, w: 2.0 * half, h: b, colour: [0.94, 0.90, 0.81] });
        }
        yy += b;
    }
    for (x, y, w) in [(mx - 24.0, my - 24.0, 16.0), (mx + 16.0, my + 8.0, 24.0), (mx - 40.0, my + 24.0, 8.0)] {
        out.push(Block { x, y, w, h: w.min(16.0), colour: [0.84, 0.79, 0.66] });
    }
    for (x, y) in columns(40.0, 430.0, 70.0, 0.006, 1.0) {
        out.push(full(x, y, 40.0, [0.165, 0.184, 0.341]));
    }
    for (x, y) in columns(24.0, 505.0, 55.0, 0.011, 2.3) {
        out.push(full(x, y, 24.0, [0.114, 0.141, 0.267]));
    }
    let near = columns(16.0, 590.0, 34.0, 0.017, 0.4);
    for &(x, y) in &near {
        out.push(full(x, y, 16.0, [0.227, 0.165, 0.165]));
        out.push(Block { x, y, w: 16.0, h: 8.0, colour: [0.31, 0.56, 0.35] });
    }
    let ground = |x: f32| near.iter().find(|(nx, _)| (*nx - x).abs() < 0.5).map_or(590.0, |(_, y)| *y);
    for tx in [560.0, 720.0, 816.0, 1104.0, 1168.0] {
        let ty = ground(tx);
        out.push(Block { x: tx, y: ty - 32.0, w: 16.0, h: 32.0, colour: [0.29, 0.20, 0.14] });
        out.push(Block { x: tx - 16.0, y: ty - 64.0, w: 48.0, h: 32.0, colour: [0.18, 0.42, 0.27] });
        out.push(Block { x: tx, y: ty - 80.0, w: 16.0, h: 16.0, colour: [0.18, 0.42, 0.27] });
    }
    let hy = ground(896.0);
    out.push(Block { x: 900.0, y: hy - 48.0, w: 64.0, h: 48.0, colour: [0.35, 0.27, 0.21] });
    out.push(Block { x: 892.0, y: hy - 64.0, w: 80.0, h: 16.0, colour: [0.24, 0.17, 0.23] });
    for wx in [912.0, 940.0] {
        out.push(Block { x: wx, y: hy - 36.0, w: 12.0, h: 12.0, colour: [1.0, 0.77, 0.42] });
    }
    out
}

/// The stars: small squares over the upper sky, the same each start.
fn stars() -> Vec<(f32, f32, f32)> {
    let mut rng = vox_art::Rng::new(7);
    (0..70).map(|_| (rng.range(0.0, FRAME[0]), rng.range(0.0, 300.0), [2.0, 2.0, 3.0, 4.0][rng.below(4) as usize])).collect()
}

fn pct(v: f32, of: f32) -> Val {
    Val::Percent(v / of * 100.0)
}

fn spawn_backdrop(parent: &mut ChildSpawnerCommands) {
    let fill = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    // a dusk sky; the landscape and stars are blocks over it, placed in the frame's proportions
    parent.spawn((
        fill.clone(),
        BackgroundGradient::from(LinearGradient::to_bottom(vec![
            ColorStop::new(Color::srgb(0.027, 0.051, 0.110), Val::Percent(0.0)),
            ColorStop::new(Color::srgb(0.106, 0.169, 0.322), Val::Percent(45.0)),
            ColorStop::new(Color::srgb(0.420, 0.290, 0.431), Val::Percent(72.0)),
            ColorStop::new(Color::srgb(0.878, 0.529, 0.353), Val::Percent(86.0)),
        ])),
    ));
    for (x, y, s) in stars() {
        parent.spawn((
            Node { position_type: PositionType::Absolute, left: pct(x, FRAME[0]), top: pct(y, FRAME[1]), width: Val::Px(s), height: Val::Px(s), ..default() },
            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.55)),
        ));
    }
    for b in landscape() {
        parent.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: pct(b.x, FRAME[0]),
                top: pct(b.y, FRAME[1]),
                // a hair wider than the frame says, so neighbouring columns never leave a seam
                width: Val::Percent((b.w + 0.6) / FRAME[0] * 100.0),
                height: pct(b.h, FRAME[1]),
                ..default()
            },
            BackgroundColor(Color::srgb(b.colour[0], b.colour[1], b.colour[2])),
        ));
    }
    // the dark from the left, so the menu reads over the picture
    parent.spawn((
        fill,
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::new(Color::srgba(0.024, 0.039, 0.086, 0.94), Val::Percent(0.0)),
            ColorStop::new(Color::srgba(0.024, 0.039, 0.086, 0.78), Val::Percent(34.0)),
            ColorStop::new(Color::srgba(0.024, 0.039, 0.086, 0.0), Val::Percent(62.0)),
        ])),
    ));
}

/// A row of a list menu: the label in the heading face, a note on the right, a quiet box.
fn list_choice(parent: &mut ChildSpawnerCommands, c: Choice, label: &str, note_text: Option<&str>, size: f32, style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    let e = parent
        .spawn((
            choice(c, Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(if size < 18.0 { 6.0 } else { 9.0 })),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(12.0)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            }),
            theme::Quiet,
        ))
        .with_children(|b| {
            b.spawn(line(label, style, Face::Heading, size, theme::INK));
            if let Some(n) = note_text {
                b.spawn(line(n, style, Face::Body, 13.0, theme::QUIET));
            }
        })
        .id();
    note(e, c);
}

/// The hints along the bottom of a whole-window screen.
fn hints_bar(parent: &mut ChildSpawnerCommands, items: &[(Action, &str)]) {
    parent.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(22.0), align_items: AlignItems::Center, ..default() }).with_children(|bar| {
        for (a, label) in items {
            bar.spawn((hint_node(), Hint::with_label(*a, *label)));
        }
    });
}

// ---- the title screen

pub(super) fn title(root: &mut ChildSpawnerCommands, ctx: &Ctx, note: &mut impl FnMut(Entity, Choice)) {
    let style = ctx.style;
    spawn_backdrop(root);
    // the top line: the build, and who you are
    root.spawn(Node {
        position_type: PositionType::Absolute,
        top: Val::Px(24.0),
        left: Val::Px(64.0),
        right: Val::Px(64.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|top| {
        theme::tag(top, &format!("Alpha {}", env!("CARGO_PKG_VERSION")), style);
        top.spawn((
            Node {
                column_gap: Val::Px(12.0),
                align_items: AlignItems::Center,
                padding: UiRect::new(Val::Px(6.0), Val::Px(14.0), Val::Px(6.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(theme::CARD),
            BorderColor::all(theme::EDGE),
        ))
        .with_children(|chip| {
            let initial = ctx.w.name.chars().next().map_or('?', |c| c.to_ascii_uppercase());
            chip.spawn((
                Node { width: Val::Px(36.0), height: Val::Px(36.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(Val::Px(8.0)), ..default() },
                BackgroundColor(theme::ACCENT),
            ))
            .with_children(|a| {
                a.spawn(line(initial.to_string(), style, Face::Display, 16.0, theme::ON_ACCENT));
            });
            chip.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|n| {
                n.spawn(line(ctx.w.name.clone(), style, Face::Strong, 14.0, theme::INK));
                n.spawn(line(if ctx.w.token.is_some() { "Signed in" } else { "Playing as a guest" }, style, Face::Body, 12.0, theme::QUIET));
            });
        });
    });
    // the logo, the line under it and the choices
    root.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::Px(64.0),
        top: Val::Percent(12.0),
        width: Val::Px(420.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(20.0),
        ..default()
    })
    .with_children(|col| {
        col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), ..default() }).with_children(|head| {
            theme::logo(head, style, 84.0);
            head.spawn(line("Build it, script it, share it.", style, Face::Body, 16.0, Color::srgb(0.72, 0.76, 0.84)));
        });
        col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }).with_children(|nav| {
            // Continue: the world you are in, under its name
            let e = nav
                .spawn((
                    choice(Choice::Resume, Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        column_gap: Val::Px(16.0),
                        align_items: AlignItems::Center,
                        ..default()
                    }),
                    theme::Quiet,
                ))
                .with_children(|b| {
                    b.spawn((Node { width: Val::Px(40.0), height: Val::Px(40.0), border_radius: BorderRadius::all(Val::Px(10.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }, BackgroundColor(theme::ACCENT)))
                        .with_children(|i| {
                            i.spawn(line("›", style, Face::Display, 26.0, theme::ON_ACCENT));
                        });
                    b.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), flex_grow: 1.0, ..default() }).with_children(|t| {
                        t.spawn(line("Continue", style, Face::Heading, 22.0, theme::INK));
                        t.spawn(line(place_name(&ctx.w.world), style, Face::Body, 13.0, Color::srgb(0.84, 0.76, 0.63)));
                    });
                })
                .id();
            note(e, Choice::Resume);
            for (label, c) in [("Worlds", Choice::Open(Screen::Worlds)), ("Settings", Choice::Open(Screen::Settings)), ("Controls", Choice::Open(Screen::Controls)), ("Quit", Choice::Leave)] {
                list_choice(nav, c, label, None, 19.0, style, note);
            }
        });
    });
    root.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::Px(64.0),
        right: Val::Px(64.0),
        bottom: Val::Px(26.0),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|bar| {
        hints_bar(bar, &[(Action::Confirm, "Select"), (Action::Back, "Play")]);
        bar.spawn(line("Machine Ink · vox.fail", style, Face::Body, 13.0, Color::srgb(0.90, 0.84, 0.77)));
    });
}

// ---- the pause menu

pub(super) fn pause(root: &mut ChildSpawnerCommands, ctx: &Ctx, note: &mut impl FnMut(Entity, Choice)) {
    let style = ctx.style;
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Px(400.0),
            padding: UiRect::axes(Val::Px(36.0), Val::Px(28.0)),
            border: UiRect::right(Val::Px(1.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(14.0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        BackgroundColor(theme::PANEL),
        BorderColor::all(theme::EDGE),
    ))
    .with_children(|side| {
        side.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }).with_children(|head| {
            head.spawn(theme::overline("Game paused", style, theme::ACCENT));
            head.spawn(line(place_name(&ctx.w.world), style, Face::Display, 36.0, theme::INK));
        });
        side.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }).with_children(|nav| {
            for (label, c) in &ctx.pause {
                if *c == Choice::Leave {
                    nav.spawn((Node { height: Val::Px(1.0), margin: UiRect::axes(Val::Px(16.0), Val::Px(6.0)), ..default() }, BackgroundColor(theme::EDGE)));
                }
                list_choice(nav, *c, label, None, 17.0, style, note);
            }
        });
        side.spawn(Node { margin: UiRect::top(Val::Auto), ..default() }).with_children(|bottom| {
            hints_bar(bottom, &[(Action::Confirm, "Select"), (Action::Back, "Resume")]);
        });
    });
    // cards over the world: the hour, and who else is here
    root.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::Px(440.0),
        right: Val::Px(40.0),
        top: Val::Px(28.0),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(16.0),
        row_gap: Val::Px(16.0),
        align_items: AlignItems::Start,
        ..default()
    })
    .with_children(|cards| {
        let others = ctx.w.others_named();
        cards.spawn(theme::card(6.0)).insert(Node { min_width: Val::Px(220.0), ..card_node(6.0) }).with_children(|c| {
            c.spawn(theme::overline("Time", style, theme::QUIET));
            c.spawn(line(time_of_day(ctx.w.hours), style, Face::Heading, 22.0, theme::INK));
        });
        cards.spawn(theme::card(12.0)).insert(Node { min_width: Val::Px(280.0), ..card_node(12.0) }).with_children(|c| {
            c.spawn(line("Players here", style, Face::Heading, 18.0, theme::INK));
            if others.is_empty() {
                c.spawn(line("Just you for now.", style, Face::Body, 14.0, theme::QUIET));
            }
            for (i, (_, name)) in others.iter().take(6).enumerate() {
                c.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                    let shade = [[0.35, 0.66, 0.90], [0.56, 0.82, 0.62], [0.72, 0.55, 0.94], [1.0, 0.62, 0.45]][i % 4];
                    row.spawn((Node { width: Val::Px(28.0), height: Val::Px(28.0), border_radius: BorderRadius::all(Val::Px(7.0)), ..default() }, BackgroundColor(Color::srgb(shade[0], shade[1], shade[2]))));
                    row.spawn(line(name.clone(), style, Face::Strong, 14.0, theme::INK));
                });
            }
            if others.len() > 6 {
                c.spawn(line(format!("and {} more", others.len() - 6), style, Face::Body, 13.0, theme::QUIET));
            }
        });
    });
}

/// A card's node, to widen with struct update syntax.
fn card_node(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        padding: UiRect::axes(Val::Px(24.0), Val::Px(22.0)),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(16.0)),
        ..default()
    }
}

// ---- Worlds

/// A planet the Worlds screen shows. Facts only: each line is from the world's data or its design
/// document (docs/design/planet.md, scene-planets.md, world-block-size.md, sky-station.md).
pub struct Planet {
    pub name: &'static str,
    pub kind: &'static str,
    pub colour: [f32; 3],
    pub block: &'static str,
    pub ground: &'static str,
    pub way: &'static str,
    pub blurb: &'static str,
}

pub const PLANETS: [Planet; 6] = [
    Planet { name: "Home", kind: "Planet", colour: [0.31, 0.56, 0.35], block: "0.25 m", ground: "Fifteen kinds of land", way: "You start here", blurb: "Your home planet. Mountains, rivers, jungle and ice. Storms roll in, fires spread, and rain puts them out." },
    Planet { name: "Tempest", kind: "Sea planet", colour: [0.18, 0.44, 0.66], block: "0.5 m", ground: "Coasts and open sea", way: "A door on Orbit", blurb: "A water world with bigger blocks. Its moons pull the tides in and out." },
    Planet { name: "Ember", kind: "Planet", colour: [0.73, 0.31, 0.18], block: "0.25 m", ground: "Ash", way: "A door on Orbit", blurb: "Islands floating over a giant volcano crater, on a world of ash." },
    Planet { name: "Lumen", kind: "Planet", colour: [0.79, 0.76, 0.65], block: "0.25 m", ground: "Salt flats", way: "A door on Orbit", blurb: "Flat white salt under a pale sky. The Pale Gate in the south takes you back to Orbit." },
    Planet { name: "Moon", kind: "Moon", colour: [0.55, 0.54, 0.53], block: "0.25 m", ground: "Moon dust", way: "Orbit's lander", blurb: "A small grey moon with a base to start from." },
    Planet { name: "Orbit", kind: "Station", colour: [0.24, 0.28, 0.40], block: "0.25 m", ground: "Metal decks", way: "The station door on Home", blurb: "A space station in Home's sky. Its doors lead to every planet. Jump off the edge to fall home." },
];

/// Which line of the Worlds screen's detail a text is, so it follows the focused card.
#[derive(Component, Clone, Copy)]
pub(super) enum Detail {
    Name,
    Kind,
    Blurb,
    Block,
    Ground,
    Way,
}

impl Detail {
    fn of(self, p: &Planet) -> &'static str {
        match self {
            Detail::Name => p.name,
            Detail::Kind => p.kind,
            Detail::Blurb => p.blurb,
            Detail::Block => p.block,
            Detail::Ground => p.ground,
            Detail::Way => p.way,
        }
    }
}

pub(super) fn worlds(root: &mut ChildSpawnerCommands, ctx: &Ctx, note: &mut impl FnMut(Entity, Choice)) {
    let style = ctx.style;
    let here = place_name(&ctx.w.world);
    let ready = spawn_ready(ctx.w);
    let first = PLANETS.iter().position(|p| p.name == here).unwrap_or(0);
    root.spawn(Node {
        width: Val::Percent(100.0),
        max_width: Val::Px(1280.0),
        height: Val::Percent(100.0),
        padding: UiRect::axes(Val::Px(56.0), Val::Px(28.0)),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(20.0),
        ..default()
    })
    .with_children(|page| {
        page.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::End, ..default() }).with_children(|head| {
            head.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }).with_children(|t| {
                t.spawn(line("Worlds", style, Face::Display, 36.0, theme::INK));
                let say = match (here == "Limbo", travels_from(&here, ready)) {
                    (true, true) => "Pick where to spawn.",
                    (true, false) => "Wait a moment, then pick where to spawn.",
                    (false, _) => "Pick a planet to go there.",
                };
                t.spawn(line(say, style, Face::Body, 15.0, theme::QUIET));
            });
            if travels_from(&here, ready) {
                let go = if here == "Limbo" { "Spawn" } else { "Travel" };
                hints_bar(head, &[(Action::Confirm, go), (Action::Back, "Back")]);
            } else {
                hints_bar(head, &[(Action::Back, "Back")]);
            }
        });
        page.spawn(Node { column_gap: Val::Px(16.0), ..default() }).with_children(|row| {
            for (i, p) in PLANETS.iter().enumerate() {
                let c = Choice::World(i as u8);
                let e = row
                    .spawn(choice(c, Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(12.0),
                        padding: UiRect::new(Val::Px(10.0), Val::Px(10.0), Val::Px(20.0), Val::Px(16.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(18.0)),
                        ..default()
                    }))
                    .with_children(|card| {
                        // the planet: a disc of its colour with a lit block in its upper left
                        card.spawn((
                            Node { width: Val::Px(72.0), height: Val::Px(72.0), border_radius: BorderRadius::all(Val::Percent(50.0)), ..default() },
                            BackgroundColor(Color::srgb(p.colour[0], p.colour[1], p.colour[2])),
                        ))
                        .with_children(|d| {
                            d.spawn((
                                Node { position_type: PositionType::Absolute, left: Val::Px(17.0), top: Val::Px(15.0), width: Val::Px(11.0), height: Val::Px(11.0), ..default() },
                                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.18)),
                            ));
                            d.spawn((
                                Node { position_type: PositionType::Absolute, right: Val::Px(14.0), bottom: Val::Px(12.0), width: Val::Px(17.0), height: Val::Px(11.0), ..default() },
                                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.22)),
                            ));
                        });
                        card.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(3.0), ..default() }).with_children(|t| {
                            t.spawn(line(p.name, style, Face::Heading, 18.0, theme::INK));
                            if p.name == here {
                                t.spawn(line("You are here", style, Face::Strong, 12.0, theme::ACCENT));
                            } else {
                                t.spawn(line(p.kind, style, Face::Body, 12.0, theme::QUIET));
                            }
                        });
                    })
                    .id();
                note(e, c);
            }
        });
        // the focused planet's page; `show_planet` keeps it on the card with focus
        let p = &PLANETS[first];
        page.spawn(theme::card(14.0)).insert(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(48.0), padding: UiRect::axes(Val::Px(32.0), Val::Px(24.0)), border: UiRect::all(Val::Px(1.0)), border_radius: BorderRadius::all(Val::Px(20.0)), ..default() }).with_children(|detail| {
            detail.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(14.0), flex_grow: 1.4, flex_basis: Val::Px(0.0), ..default() }).with_children(|left| {
                left.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() }).with_children(|n| {
                    n.spawn((line(p.name, style, Face::Display, 32.0, theme::INK), Detail::Name));
                    n.spawn((line(p.kind, style, Face::Strong, 13.0, Color::srgb(1.0, 0.81, 0.52)), Detail::Kind));
                });
                left.spawn((line(p.blurb, style, Face::Body, 15.0, Color::srgb(0.84, 0.86, 0.92)), Detail::Blurb, Node { max_width: Val::Px(560.0), ..default() }));
            });
            detail.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|facts| {
                for (label, d) in [("Block size", Detail::Block), ("Ground", Detail::Ground), ("Way in", Detail::Way)] {
                    facts.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }).with_children(|f| {
                        f.spawn(theme::overline(label, style, theme::QUIET));
                        f.spawn((line(d.of(p), style, Face::Heading, 18.0, theme::INK), d));
                    });
                }
            });
        });
    });
}

/// Whether the Worlds menu offers trips from the place called `here` (`place_name`). From Limbo a
/// card is where you spawn, once the respawn wait is over (`ready`). The server holds the same
/// line, and refuses dungeons and the dead too.
pub fn travels_from(here: &str, ready: bool) -> bool {
    here != "Limbo" || ready
}

/// Whether Limbo's respawn wait is over, so a Worlds card spawns you on its planet.
fn spawn_ready(w: &WorldClient) -> bool {
    w.limbo.is_some_and(|l| l.may_respawn(w.now()))
}

/// The planet a Worlds card's choice travels to, from `here`: none for the planet you are on, or
/// from where no trip goes.
pub fn trip_to(card: u8, here: &str, ready: bool) -> Option<&'static str> {
    let p = PLANETS.get(usize::from(card))?;
    (travels_from(here, ready) && p.name != here).then_some(p.name)
}

/// A Worlds card chosen: asks for the trip to its planet and closes the menus, when `trip_to` allows.
pub(super) fn travel(card: u8, w: &mut WorldClient, menus: &mut super::Menus) {
    if let Some(name) = trip_to(card, &place_name(&w.world), spawn_ready(w)) {
        w.go_world(name);
        menus.close();
    }
}

/// Just come from Limbo with waypoints found: opens the Travel screen once, to pick where to start
/// with the one free trip after an arrival (`vox_core::travel::SPAWN_JUMP_S`). In Limbo, redraws the
/// Worlds screen when the respawn wait ends, so its cards turn into places to spawn.
pub(super) fn spawn_pick(mut w: ResMut<WorldClient>, entities: Option<Res<crate::entities::WorldEntities>>, mut menus: ResMut<super::Menus>, mut was_ready: Local<bool>) {
    let ready = spawn_ready(&w);
    if ready != std::mem::replace(&mut *was_ready, ready) && menus.top() == Some(super::Screen::Worlds) {
        menus.dirty = true;
    }
    let none = crate::entities::WorldEntities::default();
    // only a flag changes: other systems need not see the world client as changed every frame
    if menus.stack.is_empty() && w.bypass_change_detection().take_spawn_pick(entities.as_deref().unwrap_or(&none)) {
        menus.open(super::Screen::Travel);
    }
}

/// Keeps the Worlds screen's detail on the planet whose card has focus.
pub(super) fn show_planet(focus: Res<bevy::input_focus::InputFocus>, choices: Query<&Choice>, mut lines: Query<(&Detail, &mut Text)>) {
    let Some(Choice::World(i)) = focus.get().and_then(|e| choices.get(e).ok()).copied() else { return };
    let Some(p) = PLANETS.get(i as usize) else { return };
    for (d, mut t) in &mut lines {
        let want = d.of(p);
        if t.0 != want {
            t.0 = want.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_names_read_as_players_say_them() {
        assert_eq!(place_name("atlas-home-3-4"), "Home");
        assert_eq!(place_name("orbit"), "Orbit");
        assert_eq!(place_name("islands"), "Ember");
        assert_eq!(place_name("sea"), "Tempest");
        assert_eq!(place_name(""), "Vox");
    }

    #[test]
    fn the_hour_has_a_name_all_day() {
        assert_eq!(time_of_day(18.0), "Dusk");
        assert_eq!(time_of_day(2.0), "Night");
        assert_eq!(time_of_day(23.0), "Night");
        assert_eq!(time_of_day(-1.0), "Night");
        assert_eq!(time_of_day(9.0), "Morning");
    }

    #[test]
    fn the_landscape_fills_the_frame_and_stays_in_it() {
        let blocks = landscape();
        assert!(blocks.len() > 100);
        for b in &blocks {
            assert!(b.x >= 0.0 && b.x < FRAME[0] && b.y >= 0.0 && b.y + b.h <= FRAME[1] + 0.01, "{b:?}");
        }
        // the near hills reach both edges
        assert!(blocks.iter().any(|b| b.x == 0.0) && blocks.iter().any(|b| b.x + b.w >= FRAME[0]));
        assert_eq!(blocks, landscape());
    }

    #[test]
    fn every_planet_has_its_facts() {
        for p in &PLANETS {
            for d in [Detail::Name, Detail::Kind, Detail::Blurb, Detail::Block, Detail::Ground, Detail::Way] {
                assert!(!d.of(p).is_empty(), "{}", p.name);
            }
        }
    }

    #[test]
    fn a_card_travels_to_its_planet_or_spawns_there_from_limbo() {
        assert_eq!(trip_to(1, "Home", false), Some("Tempest"));
        assert_eq!(trip_to(0, "Home", false), None, "already here");
        assert_eq!(trip_to(1, "Limbo", false), None, "Limbo waits for a respawn");
        assert_eq!(trip_to(1, "Limbo", true), Some("Tempest"), "then a card is where you spawn");
        assert_eq!(trip_to(99, "Home", false), None);
        // every card names a planet the server knows a way to
        for p in &PLANETS {
            assert!(vox_core::travel::planet_way(p.name).is_some(), "{}", p.name);
        }
    }
}
