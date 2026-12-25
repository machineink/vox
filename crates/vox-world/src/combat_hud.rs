//! The combat HUD (docs/design/combat.md §7): the ability bar, the stamina bar and the target
//! frame, in the pixel HUD's style (dark frames, the HUD's faces, nodes and colours only).
//!
//! All three read [`ClientCombat`] and draw only while combat mode is on. They sit in their own
//! root nodes, so the hotbar and the hearts ([`crate::hud`]) are untouched. The world decides cost
//! and cooldown; this only shows what the client was told.

use bevy::prelude::*;
use vox_core::combat::ability::builtin as abilities_builtin;

use crate::{
    agents::AgentViews,
    client::WorldClient,
    combat::ClientCombat,
    hud::{FRAME, HEARTS_ROW_H, HudIdle, SLOT, health_text},
    input::{
        UiMode,
        devices::key_cap,
        hints::{HintStyle, pixel_shadow, spawn_cap},
    },
};

/// The most slots the bar draws: the number keys 1 to 6.
const MAX_SLOTS: usize = 6;
/// The key caps' labels, by slot.
const KEYS: [&str; MAX_SLOTS] = ["1", "2", "3", "4", "5", "6"];
/// An ability slot's size in pixels.
const SLOT_W: f32 = 96.0;
const SLOT_H: f32 = 58.0;
/// Where the ability bar sits above the screen's bottom, in pixels. `hud::spawn` stacks, from the
/// bottom edge (14 px up), the hotbar, the hearts (a fixed `HEARTS_ROW_H`), the block's name (about
/// 38 px) and a hints row (about 34 px), each 8 px apart; the hints rows leave the layout when hidden; the sum counts one anyway. The bar
/// clears the whole stack, the name and a hints row both showing, with 10 px to spare.
const BAR_BOTTOM: f32 = 14.0 + SLOT + 8.0 + HEARTS_ROW_H + 8.0 + 38.0 + 8.0 + 34.0 + 10.0;
/// The stamina bar sits in the gap between the hotbar's top (14 + `SLOT` px up) and the hearts.
const STAMINA_BOTTOM: f32 = 14.0 + SLOT + 2.0;
const STAMINA_W: f32 = 200.0;
const STAMINA_H: f32 = 5.0;
const STAMINA_FILL: Color = Color::srgb(0.95, 0.78, 0.2);
/// The target frame's width, in pixels.
const TARGET_W: f32 = 240.0;
/// Where the target frame sits below the screen's top: under the waypoint hint (`way_hint`, at
/// 12 px), which wanders across the middle of the screen.
const TARGET_TOP: f32 = 64.0;
const INK: Color = Color::srgb(0.98, 0.98, 1.0);
/// A slot's name when the stamina is short, and its background.
const INK_DIM: Color = Color::srgb(0.5, 0.5, 0.55);
const FRAME_DIM: Color = Color::srgba(0.05, 0.06, 0.09, 0.3);
const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);

/// How much of a cooldown is left, 0 to 1: the height of the dark overlay. An ability with no
/// cooldown (or a total that is not a number above zero) has none left.
pub fn cooldown_fraction(left: f32, total: f32) -> f32 {
    if total.is_nan() || total <= 0.0 || !left.is_finite() || !total.is_finite() {
        return 0.0;
    }
    (left / total).clamp(0.0, 1.0)
}

/// An hp bar's colour: green when full, red when empty, mixed in between.
pub fn bar_colour(frac: f32) -> Color {
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    let (red, green) = ([0.86, 0.2, 0.2], [0.25, 0.8, 0.3]);
    let mix = |i: usize| red[i] + (green[i] - red[i]) * f;
    Color::srgb(mix(0), mix(1), mix(2))
}

/// The seconds left on a slot: nothing when ready, tenths under ten seconds, whole seconds above.
/// It rounds up, so it never shows 0 while the ability is still locked.
pub fn slot_text(left: f32) -> String {
    let mut out = String::new();
    write_slot_text(&mut out, left);
    out
}

/// [`slot_text`] into `out` (cleared first), so a caller can keep one buffer across frames.
fn write_slot_text(out: &mut String, left: f32) {
    use std::fmt::Write;
    out.clear();
    if left.is_nan() || left <= 0.0 || !left.is_finite() {
        return;
    }
    // writing to a String cannot fail
    let _ = if left < 10.0 { write!(out, "{:.1}", (left * 10.0).ceil() / 10.0) } else { write!(out, "{}", left.ceil() as u32) };
}

/// Whether the stamina bar has anything to say: the world has sent a maximum. Until then the bar
/// stays hidden rather than look like an empty tank (and the slots do not grey out either).
pub fn stamina_known(stamina: (u16, u16)) -> bool {
    stamina.1 > 0
}

/// Whether the combat HUD draws: combat mode is on and the game is being played, as the hotbar
/// decides it (`hud::update`: in the world, ready, not watching, not idle-hidden, a game screen)
/// and not in the editor, which combat input also leaves alone.
pub fn hud_visible(on: bool, mode: &UiMode, playing: bool, idle_hidden: bool, editor: bool) -> bool {
    on && *mode == UiMode::Game && playing && !idle_hidden && !editor
}

/// Whether the stamina covers a cost. An unknown maximum (nothing heard from the world yet) does
/// not grey a slot out: the world decides, as `ClientCombat::use_slot` does.
pub fn affordable(stamina: (u16, u16), cost: f32) -> bool {
    stamina.1 == 0 || f32::from(stamina.0) >= cost
}

/// A slot's background and its name's colour: dim while it cannot be paid for.
pub fn slot_look(affordable: bool) -> (Color, Color) {
    if affordable { (FRAME, INK) } else { (FRAME_DIM, INK_DIM) }
}

/// `value` of `max` as 0 to 1 (an unknown or zero maximum is 0).
pub fn fraction(value: u16, max: u16) -> f32 {
    if max == 0 { 0.0 } else { (f32::from(value) / f32::from(max)).clamp(0.0, 1.0) }
}

#[derive(Component)]
struct AbilityBar;
#[derive(Component)]
struct AbilitySlot(usize);
#[derive(Component)]
struct AbilityShade(usize);
#[derive(Component)]
struct AbilityName(usize);
#[derive(Component)]
struct AbilityTime(usize);
#[derive(Component)]
struct StaminaBar;
#[derive(Component)]
struct StaminaFill;
#[derive(Component)]
struct TargetFrame;
#[derive(Component)]
struct TargetName;
#[derive(Component)]
struct TargetFill;
#[derive(Component)]
struct TargetHp;

/// The ability bar, the stamina bar and the target frame.
pub struct CombatHudPlugin;

impl Plugin for CombatHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, (ability_bar, stamina_bar, target_frame));
    }
}

fn spawn(mut commands: Commands, style: Res<HintStyle>, combat: Res<ClientCombat>) {
    let font = |px: f32| TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    let bold = |px: f32| TextFont { font: style.bold.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    let slots = combat.kit.len().min(MAX_SLOTS);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(BAR_BOTTOM),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(6.0),
                ..default()
            },
            Pickable::IGNORE,
            AbilityBar,
            Visibility::Hidden,
        ))
        .with_children(|row| {
            for (i, key) in KEYS.iter().enumerate().take(slots) {
                row.spawn((
                    Node {
                        width: Val::Px(SLOT_W),
                        height: Val::Px(SLOT_H),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        row_gap: Val::Px(3.0),
                        overflow: Overflow::clip(),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(FRAME),
                    Pickable::IGNORE,
                    AbilitySlot(i),
                ))
                .with_children(|slot| {
                    // first, so the cap and the texts draw over it; it shrinks from the top as the
                    // cooldown runs down
                    slot.spawn((
                        Node { position_type: PositionType::Absolute, top: Val::Px(0.0), left: Val::Px(0.0), right: Val::Px(0.0), height: Val::Percent(0.0), ..default() },
                        BackgroundColor(SHADE),
                        Pickable::IGNORE,
                        AbilityShade(i),
                    ));
                    spawn_cap(slot, key_cap(key), &style, 20.0);
                    slot.spawn((Text::new(""), font(14.0), TextColor(INK), pixel_shadow(), AbilityName(i)));
                    slot.spawn((
                        Text::new(""),
                        bold(16.0),
                        TextColor(INK),
                        pixel_shadow(),
                        // top right, beside the key cap: the name below it can be wider than the
                        // room a bottom corner leaves
                        Node { position_type: PositionType::Absolute, right: Val::Px(5.0), top: Val::Px(2.0), ..default() },
                        AbilityTime(i),
                    ));
                });
            }
        });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(STAMINA_BOTTOM),
                left: Val::Percent(50.0),
                // the hotbar's left edge, where the hearts start: nine slots and eight 4 px gaps
                margin: UiRect::left(Val::Px(-(SLOT * 9.0 + 4.0 * 8.0) / 2.0)),
                width: Val::Px(STAMINA_W),
                height: Val::Px(STAMINA_H),
                ..default()
            },
            BackgroundColor(FRAME),
            Pickable::IGNORE,
            StaminaBar,
            Visibility::Hidden,
        ))
        .with_children(|frame| {
            frame.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(STAMINA_FILL), StaminaFill));
        });
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, top: Val::Px(TARGET_TOP), left: Val::Px(0.0), right: Val::Px(0.0), justify_content: JustifyContent::Center, ..default() },
            Pickable::IGNORE,
            TargetFrame,
            Visibility::Hidden,
        ))
        .with_children(|top| {
            top.spawn((
                Node {
                    width: Val::Px(TARGET_W),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(FRAME),
            ))
            .with_children(|card| {
                card.spawn((Text::new(""), bold(18.0), TextColor(INK), pixel_shadow(), TargetName));
                card.spawn((Node { width: Val::Percent(100.0), height: Val::Px(10.0), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55))))
                    .with_children(|bar| {
                        bar.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(bar_colour(1.0)), TargetFill));
                    });
                card.spawn((Text::new(""), font(14.0), TextColor(INK), pixel_shadow(), TargetHp));
            });
        });
}

/// What [`hud_visible`] needs, read from the app's resources.
#[derive(bevy::ecs::system::SystemParam)]
struct Gate<'w> {
    combat: Res<'w, ClientCombat>,
    w: Res<'w, WorldClient>,
    mode: Res<'w, UiMode>,
    idle: Res<'w, HudIdle>,
    editor: Option<Res<'w, crate::editor::EditorState>>,
}

impl Gate<'_> {
    fn shown(&self) -> bool {
        let playing = self.w.active() && self.w.ready && !self.w.watch;
        hud_visible(self.combat.on, &self.mode, playing, self.idle.hidden, self.editor.is_some())
    }
}

/// One slot as drawn this frame.
struct SlotState<'a> {
    name: &'a str,
    left: f32,
    frac: f32,
    affordable: bool,
}

fn set_visible(v: &mut Visibility, show: bool) {
    let want = if show { Visibility::Inherited } else { Visibility::Hidden };
    if *v != want {
        *v = want;
    }
}

/// Each slot: the ability's name, the dark overlay and seconds of its cooldown, and grey when the
/// stamina is short. The slots are worked out once a frame; text is written only when it differs.
#[allow(clippy::type_complexity)]
fn ability_bar(
    gate: Gate,
    mut scratch: Local<String>,
    mut bar: Query<&mut Visibility, With<AbilityBar>>,
    mut slots: Query<(&AbilitySlot, &mut BackgroundColor)>,
    mut shades: Query<(&AbilityShade, &mut Node)>,
    mut names: Query<(&AbilityName, &mut Text, &mut TextColor), Without<AbilityTime>>,
    mut times: Query<(&AbilityTime, &mut Text), Without<AbilityName>>,
) {
    let show = gate.shown();
    for mut v in &mut bar {
        set_visible(&mut v, show);
    }
    if !show {
        return;
    }
    let combat = &*gate.combat;
    let now = gate.w.now();
    let states: [Option<SlotState>; MAX_SLOTS] = std::array::from_fn(|i| {
        let id = combat.kit.get(i)?;
        let def = abilities_builtin().get(id);
        let left = combat.cooldown_until.get(id).map_or(0.0, |t| (*t - now).max(0.0) as f32);
        let total = def.map_or(0.0, |d| d.time.cooldown);
        // a cooldown the client was told of that outlasts the file's total still draws full
        let frac = if total > 0.0 { cooldown_fraction(left, total) } else { f32::from(left > 0.0) };
        Some(SlotState {
            name: def.map_or(id.as_str(), |d| d.name.as_str()),
            left,
            frac,
            affordable: def.is_none_or(|d| affordable(combat.stamina, d.cost.stamina)),
        })
    });
    let state = |i: usize| states.get(i).and_then(Option::as_ref);
    for (s, mut bg) in &mut slots {
        let want = slot_look(state(s.0).is_none_or(|st| st.affordable)).0;
        if bg.0 != want {
            bg.0 = want;
        }
    }
    for (s, mut node) in &mut shades {
        let want = Val::Percent(state(s.0).map_or(0.0, |st| st.frac) * 100.0);
        if node.height != want {
            node.height = want;
        }
    }
    for (s, mut text, mut ink) in &mut names {
        let st = state(s.0);
        let name = st.map_or("", |st| st.name);
        if text.0 != name {
            name.clone_into(&mut text.0);
        }
        let want = slot_look(st.is_none_or(|st| st.affordable)).1;
        if ink.0 != want {
            ink.0 = want;
        }
    }
    for (s, mut text) in &mut times {
        write_slot_text(&mut scratch, state(s.0).map_or(0.0, |st| st.left));
        if text.0 != *scratch {
            text.0.clone_from(&scratch);
        }
    }
}

/// The stamina bar under the hearts, shown only in combat mode and once the world has said how much
/// stamina there is.
fn stamina_bar(
    gate: Gate,
    mut frame: Query<&mut Visibility, With<StaminaBar>>,
    mut fill: Query<&mut Node, With<StaminaFill>>,
) {
    let stamina = gate.combat.stamina;
    let show = gate.shown() && stamina_known(stamina);
    for mut v in &mut frame {
        set_visible(&mut v, show);
    }
    if !show {
        return;
    }
    let want = Val::Percent(fraction(stamina.0, stamina.1) * 100.0);
    for mut n in &mut fill {
        if n.width != want {
            n.width = want;
        }
    }
}

/// The target frame: the picked agent's name, its health bar and its half-hearts. A target that is
/// no longer among the agents in view is dropped (`on_events` drops one that went down).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn target_frame(
    mut combat: ResMut<ClientCombat>,
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    idle: Res<HudIdle>,
    editor: Option<Res<crate::editor::EditorState>>,
    mut last_line: Local<Option<Option<(u8, u8)>>>,
    views: Option<Res<AgentViews>>,
    mut frame: Query<&mut Visibility, With<TargetFrame>>,
    mut name: Query<&mut Text, (With<TargetName>, Without<TargetHp>)>,
    mut hp_text: Query<&mut Text, (With<TargetHp>, Without<TargetName>)>,
    mut fill: Query<(&mut Node, &mut BackgroundColor), With<TargetFill>>,
) {
    let gone = combat.target.is_some_and(|t| !views.as_ref().is_some_and(|v| v.name(t).is_some()));
    if gone {
        combat.target = None;
    }
    let playing = w.active() && w.ready && !w.watch;
    let show = hud_visible(combat.on, &mode, playing, idle.hidden, editor.is_some());
    let target = combat.target.filter(|_| show);
    for mut v in &mut frame {
        set_visible(&mut v, target.is_some());
    }
    let Some(t) = target else {
        return;
    };
    let label = views.as_ref().and_then(|v| v.name(t)).unwrap_or_default();
    let hp = combat.hp_of.get(&t).copied();
    let frac = hp.map_or(0.0, |(hp, max)| fraction(u16::from(hp), u16::from(max)));
    for mut n in &mut name {
        if n.0 != label {
            label.clone_into(&mut n.0);
        }
    }
    // the line is built only when the health it shows changed
    if *last_line != Some(hp) {
        *last_line = Some(hp);
        let line = hp.map_or_else(|| "--".to_string(), |(hp, max)| health_text(hp, max));
        for mut n in &mut hp_text {
            n.0.clone_from(&line);
        }
    }
    let (width, colour) = (Val::Percent(frac * 100.0), bar_colour(frac));
    for (mut n, mut bg) in &mut fill {
        if n.width != width {
            n.width = width;
        }
        if bg.0 != colour {
            bg.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combat_hud_cooldown_fraction_runs_from_one_to_zero() {
        assert_eq!(cooldown_fraction(4.0, 4.0), 1.0);
        assert_eq!(cooldown_fraction(1.0, 4.0), 0.25);
        assert_eq!(cooldown_fraction(0.0, 4.0), 0.0);
        assert_eq!(cooldown_fraction(5.0, 4.0), 1.0, "clamped");
        assert_eq!(cooldown_fraction(-1.0, 4.0), 0.0);
    }

    #[test]
    fn combat_hud_cooldown_fraction_survives_bad_numbers() {
        assert_eq!(cooldown_fraction(1.0, 0.0), 0.0, "no cooldown");
        assert_eq!(cooldown_fraction(1.0, -3.0), 0.0);
        assert_eq!(cooldown_fraction(f32::NAN, 4.0), 0.0);
        assert_eq!(cooldown_fraction(1.0, f32::NAN), 0.0);
        assert_eq!(cooldown_fraction(f32::INFINITY, 4.0), 0.0);
    }

    #[test]
    fn combat_hud_bar_colour_goes_from_red_to_green() {
        let at = |f| bar_colour(f).to_srgba();
        let (empty, half, full) = (at(0.0), at(0.5), at(1.0));
        assert!(empty.red > empty.green, "empty is red");
        assert!(full.green > full.red, "full is green");
        assert!(half.green > empty.green && half.green < full.green);
        assert!(half.red < empty.red && half.red > full.red);
        assert_eq!(at(2.0), full, "clamped");
        assert_eq!(at(-1.0), empty);
        assert_eq!(at(f32::NAN), empty);
    }

    #[test]
    fn combat_hud_slot_text_is_blank_when_ready_and_rounds_up() {
        assert_eq!(slot_text(0.0), "");
        assert_eq!(slot_text(-2.0), "");
        assert_eq!(slot_text(f32::NAN), "");
        assert_eq!(slot_text(0.04), "0.1", "never 0.0 while locked");
        assert_eq!(slot_text(2.5), "2.5");
        assert_eq!(slot_text(9.95), "10.0");
        assert_eq!(slot_text(10.2), "11");
        assert_eq!(slot_text(60.0), "60");
    }

    #[test]
    fn combat_hud_a_slot_greys_out_when_stamina_is_short() {
        assert!(affordable((10, 100), 10.0));
        assert!(!affordable((9, 100), 10.0));
        assert!(affordable((0, 0), 10.0), "nothing heard yet: the world decides");
        assert_ne!(slot_look(true), slot_look(false));
        assert_eq!(slot_look(true).0, FRAME);
    }

    #[test]
    fn combat_hud_fraction_of_a_bar() {
        assert_eq!(fraction(50, 100), 0.5);
        assert_eq!(fraction(5, 0), 0.0);
        assert_eq!(fraction(200, 100), 1.0);
        assert_eq!(fraction(0, 8), 0.0);
    }

    #[test]
    fn combat_hud_the_warriors_slots_have_names_and_a_cooldown_to_draw() {
        let combat = ClientCombat::default();
        assert!(!combat.kit.is_empty() && combat.kit.len() <= MAX_SLOTS);
        for id in &combat.kit {
            let def = abilities_builtin().get(id).expect("a kit ability is in the file");
            assert!(!def.name.is_empty());
        }
    }

    #[test]
    fn combat_hud_draws_only_in_combat_mode_while_playing() {
        assert!(!hud_visible(false, &UiMode::Game, true, false, false), "combat mode off");
        assert!(hud_visible(true, &UiMode::Game, true, false, false));
        assert!(!hud_visible(true, &UiMode::Menu, true, false, false), "a menu hides it");
        assert!(!hud_visible(true, &UiMode::Game, false, false, false), "arriving, watching or not connected");
        assert!(!hud_visible(true, &UiMode::Game, true, true, false), "the idle hide");
        assert!(!hud_visible(true, &UiMode::Game, true, false, true), "the editor");
    }

    #[test]
    fn combat_hud_the_stamina_bar_waits_for_a_maximum() {
        assert!(!stamina_known((0, 0)), "nothing heard yet");
        assert!(stamina_known((0, 100)), "an empty tank the world told us of is real");
        assert!(stamina_known((60, 100)));
    }

    #[test]
    fn combat_hud_the_ability_bar_clears_the_hotbars_stack() {
        // hotbar, hearts, name and one hints row with their gaps, as `hud::spawn` stacks them
        let stack = 14.0 + SLOT + 8.0 + HEARTS_ROW_H + 8.0 + 38.0 + 8.0 + 34.0;
        assert!(BAR_BOTTOM >= stack + 10.0);
        // the row's contents fit its fixed height: the hearts, and the 22 px icon's line (1.2 x);
        // checked when the crate builds, so a change to the row fails at once
        const { assert!(HEARTS_ROW_H >= crate::heart_art::HIGH as f32 * crate::heart_art::SCALE) };
        const { assert!(HEARTS_ROW_H >= 22.0 * 1.2) };
    }
}
