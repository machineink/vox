//! Talking to agents on this client (docs/design/ai-navigation.md section 5): the prompt over a
//! talkable agent in front of you, and the panel with what it says and the answers you may give.
//!
//! A talkable agent (the world said so, `ToClient::Talkable`) within [`TALK_M`] and in front of
//! you is the target ([`target`]): a hint over its head says which button talks, and a fresh press
//! of Place talks instead of building (`client::controls`). The world answers with the agent's line
//! and choices (`ToClient::Dialogue`, kept in `AgentViews::dialogue`); the panel shows them at the
//! bottom of the screen and puts the game in [`UiMode::Menu`] while it is open, so the mouse is
//! free and the game leaves the input alone. A choice is taken by clicking it, by Confirm on the
//! focused one (the d-pad, stick or arrow keys move the focus, as in the menus) or by its number
//! key; Back or Menu closes the panel and ends the talk, and walking away is not possible while
//! it is open. Lines are plain text in the HUD's font.

use bevy::{
    input_focus::{FocusCause, InputFocus, InputFocusVisible},
    picking::{events::PointerClick, hover::Hovered},
    prelude::*,
    ui::auto_directional_navigation::AutoDirectionalNavigation,
};

use vox_core::wire::ToServer;

use crate::{
    WorldCamera,
    agents::AgentViews,
    client::WorldClient,
    input::{
        Action, Actions, UiMode,
        hints::{Hint, HintStyle, hint_node},
    },
};

/// A talkable agent within this many metres of you (and in front of you) can be talked to. The
/// world allows 3 m from the agent's feet; this leaves room for the two to differ a little.
pub const TALK_M: f32 = 2.5;
/// How far off your facing an agent may stand and still be the target: 70 degrees either way.
const TALK_COS: f32 = 0.34;
/// The prompt's foot sits this far above the agent's feet, in metres.
const PROMPT_HEIGHT_M: f32 = 2.0;
/// The panel's width, in UI pixels.
const PANEL_WIDTH: f32 = 560.0;

const PANEL: Color = Color::srgba(0.05, 0.06, 0.09, 0.88);
const BUTTON: Color = Color::srgba(1.0, 1.0, 1.0, 0.06);
const BUTTON_FOCUS: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
const EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
const EDGE_FOCUS: Color = Color::srgb(0.98, 0.98, 1.0);

/// A choice on the panel: its index in the line's choices, or `None` for the closing button of a
/// line with no choices.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TalkChoice(pub Option<u8>);

#[derive(Component)]
struct TalkPanel;

#[derive(Component)]
struct TalkPrompt;

/// What the panel and prompt show now, so they are rebuilt only when it changes.
#[derive(Resource, Default)]
struct Shown {
    panel: Option<(Entity, crate::agents::Said)>,
    prompt: Option<(Entity, u32)>,
    /// the choice the mouse clicked, until `choose` acts on it
    clicked: Option<TalkChoice>,
}

/// Is a talk's panel open? (`menu::open_close` leaves the input to it while it is.)
pub fn talking(views: Option<&AgentViews>) -> bool {
    views.is_some_and(|v| v.dialogue.is_some())
}

/// The talkable agent a press would talk to: within [`TALK_M`] of `me` (blocks) and within 70
/// degrees of `facing`, the nearest first. `agents` are (id, feet in blocks); `block_m` is metres a
/// block.
pub fn pick_target(me: Vec3, facing: Vec3, block_m: f32, agents: impl Iterator<Item = (u32, Vec3)>) -> Option<u32> {
    let reach = TALK_M / block_m;
    agents
        .filter_map(|(id, at)| {
            let d = Vec3::new(at.x - me.x, 0.0, at.z - me.z);
            let along = d.length();
            let up = (at.y - me.y).abs();
            let ahead = along < 1e-3 || d.dot(facing) / along >= TALK_COS;
            (along <= reach && up <= reach && ahead).then_some((along, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, id)| id)
}

/// Works out [`AgentViews::target`] each frame: none while a talk is open or outside a world.
pub fn target(w: Res<WorldClient>, views: Option<ResMut<AgentViews>>) {
    let Some(mut views) = views else { return };
    let block_m = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    let next = if !crate::menu::in_world(&w) || views.dialogue.is_some() || views.talkable.is_empty() {
        None
    } else {
        let me = Vec3::from(w.body.pos);
        // where the camera looks, flat (`client::camera::facing`): what you see is what you talk to
        let facing = Vec3::new(-w.cam_yaw.sin(), 0.0, -w.cam_yaw.cos());
        let agents: Vec<(u32, Vec3)> = views.talkable.iter().filter_map(|id| views.drawn(*id).map(|at| (*id, at / block_m))).collect();
        pick_target(me, facing, block_m, agents.into_iter())
    };
    if views.target != next {
        views.target = next;
    }
}

/// The prompt over the target: the Place button and "Talk".
fn prompt(
    views: Option<Res<AgentViews>>,
    mut shown: ResMut<Shown>,
    camera: Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    mut nodes: Query<(&mut Node, &mut Visibility), With<TalkPrompt>>,
    mut commands: Commands,
) {
    let target = views.as_ref().and_then(|v| v.target);
    if shown.prompt.map(|(_, id)| id) != target {
        if let Some((e, _)) = shown.prompt.take() {
            commands.entity(e).try_despawn();
        }
        if let Some(id) = target {
            let e = commands
                .spawn((
                    Node { position_type: PositionType::Absolute, width: Val::Px(200.0), justify_content: JustifyContent::Center, ..default() },
                    Visibility::Hidden,
                    TalkPrompt,
                    Name::new("talk prompt"),
                    children![(hint_node(), Hint::with_label(Action::Place, "Talk"))],
                ))
                .id();
            shown.prompt = Some((e, id));
        }
        return;
    }
    let (Some((e, id)), Some(views)) = (shown.prompt, views) else { return };
    let Ok((mut n, mut vis)) = nodes.get_mut(e) else { return };
    let cam = camera.iter().find(|(c, _)| c.is_active);
    let spot = cam.zip(views.drawn(id)).and_then(|((c, ct), at)| c.world_to_viewport(ct, at + Vec3::Y * PROMPT_HEIGHT_M).ok());
    let ui = scale.map_or(1.0, |s| s.0).max(0.01);
    match spot {
        Some(p) => {
            n.left = Val::Px(p.x / ui - 100.0);
            n.top = Val::Px(p.y / ui - 24.0);
            *vis = Visibility::Inherited;
        }
        None => *vis = Visibility::Hidden,
    }
}

/// Draws the panel when the talk's line changes, and takes it down when the talk ends. A new line
/// focuses its first choice, so a controller can answer at once.
fn panel(
    views: Option<Res<AgentViews>>,
    mut shown: ResMut<Shown>,
    style: Option<Res<HintStyle>>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    let said = views.as_ref().and_then(|v| v.dialogue.clone());
    if shown.panel.as_ref().map(|(_, s)| s) == said.as_ref() {
        return;
    }
    if let Some((e, _)) = shown.panel.take() {
        commands.entity(e).try_despawn();
    }
    let (Some(said), Some(views)) = (said, views) else { return };
    let font = |px: f32| TextFont {
        font: style.as_ref().map(|s| s.font.clone()).map(Into::into).unwrap_or_default(),
        font_size: bevy::text::FontSize::Px(px),
        ..default()
    };
    let name = views.name(said.agent).unwrap_or("").to_string();
    let root = commands
        .spawn((
            Node { position_type: PositionType::Absolute, bottom: Val::Px(96.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() },
            TalkPanel,
            Name::new("talk panel"),
        ))
        .id();
    let card = commands
        .spawn((
            Node {
                width: Val::Px(PANEL_WIDTH),
                max_width: Val::Percent(94.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(16.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            ChildOf(root),
        ))
        .id();
    if !name.is_empty() {
        commands.spawn((Text::new(name), font(15.0), TextColor(Color::srgb(0.75, 0.85, 1.0)), ChildOf(card)));
    }
    commands.spawn((Text::new(said.line.clone()), font(18.0), TextColor(Color::WHITE), ChildOf(card)));
    let mut first = None;
    let choices: Vec<(TalkChoice, String)> = if said.choices.is_empty() {
        vec![(TalkChoice(None), "Goodbye".to_string())]
    } else {
        said.choices.iter().enumerate().map(|(i, t)| (TalkChoice(Some(i as u8)), format!("{}. {t}", i + 1))).collect()
    };
    for (c, label) in choices {
        let b = commands
            .spawn((
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                c,
                Hovered::default(),
                AutoDirectionalNavigation::default(),
                BackgroundColor(BUTTON),
                BorderColor::all(EDGE),
                ChildOf(card),
                children![(Text::new(label), font(16.0), TextColor(Color::WHITE))],
            ))
            .observe(clicked)
            .id();
        first.get_or_insert(b);
    }
    if let Some(b) = first {
        focus.set(b, FocusCause::Pressed);
    }
    shown.panel = Some((root, said));
}

fn clicked(ev: On<PointerClick>, choices: Query<&TalkChoice>, mut shown: ResMut<Shown>) {
    if let Ok(c) = choices.get(ev.entity) {
        shown.clicked = Some(*c);
    }
}

/// Takes the player's answer: a click, Confirm on the focused choice or a number key sends
/// `Choose`; the closing button, Back or Menu sends `TalkEnd` and closes the panel at once. Hovering
/// a choice focuses it. While a talk is open the game is in [`UiMode::Menu`].
/// A choice whose hover changed this frame.
type HoveredChoice = (Changed<Hovered>, With<TalkChoice>);

#[allow(clippy::too_many_arguments)]
fn choose(
    w: Res<WorldClient>,
    views: Option<ResMut<AgentViews>>,
    actions: Res<Actions>,
    keys: Res<ButtonInput<KeyCode>>,
    mut shown: ResMut<Shown>,
    mut visible: ResMut<InputFocusVisible>,
    choices: Query<&TalkChoice>,
    hovered: Query<(Entity, &Hovered), HoveredChoice>,
    mut mode: ResMut<UiMode>,
    mut focus_set: ResMut<InputFocus>,
) {
    let Some(mut views) = views else { return };
    let Some(said) = views.dialogue.clone() else {
        shown.clicked = None;
        return;
    };
    if *mode != UiMode::Menu {
        *mode = UiMode::Menu;
    }
    for (e, h) in &hovered {
        if h.get() {
            focus_set.set(e, FocusCause::Pressed);
        }
    }
    if actions.nav.is_some() {
        visible.0 = true;
    }
    const NUMBERS: [KeyCode; 4] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
    let mut pick = shown.clicked.take();
    if actions.just_pressed(Action::Confirm) {
        pick = pick.or_else(|| focus_set.get().and_then(|e| choices.get(e).ok()).copied());
    }
    if let Some(i) = NUMBERS.iter().position(|k| keys.just_pressed(*k)) {
        if said.choices.is_empty() {
            pick = pick.or(Some(TalkChoice(None)));
        } else if i < said.choices.len() {
            pick = pick.or(Some(TalkChoice(Some(i as u8))));
        }
    }
    let close = actions.just_pressed(Action::Back) || actions.just_pressed(Action::Menu);
    match pick {
        Some(TalkChoice(Some(i))) if usize::from(i) < said.choices.len() => w.send(&ToServer::Choose { agent: said.agent, choice: i }),
        Some(TalkChoice(None)) => end(&w, &mut views),
        _ if close => end(&w, &mut views),
        _ => {}
    }
}

/// Ends the talk from this side: tells the world and closes the panel.
fn end(w: &WorldClient, views: &mut AgentViews) {
    if let Some(d) = views.dialogue.take() {
        w.send(&ToServer::TalkEnd { agent: d.agent });
    }
}

/// The focused choice stands out.
fn style_focus(focus: Res<InputFocus>, mut q: Query<(Entity, &mut BackgroundColor, &mut BorderColor), With<TalkChoice>>) {
    let f = focus.get();
    for (e, mut bg, mut border) in &mut q {
        let on = Some(e) == f;
        let (want_bg, want_edge) = if on { (BUTTON_FOCUS, EDGE_FOCUS) } else { (BUTTON, EDGE) };
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
        let want = BorderColor::all(want_edge);
        if *border != want {
            *border = want;
        }
    }
}

/// Talking to agents: the target, the prompt and the panel. Needs [`crate::agents::AgentsPlugin`],
/// [`crate::input::InputPlugin`] and, for the prompt's button, [`crate::hud::HudPlugin`].
pub struct TalkPlugin;

impl Plugin for TalkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>().init_resource::<InputFocus>().init_resource::<InputFocusVisible>().add_systems(
            Update,
            // after the menus' open and close (which leave the input to an open talk) and before
            // the hints draw the prompt's button
            (target, choose, panel, prompt, style_focus).chain().after(crate::agents::bubbles).after(crate::menu::open_close).before(crate::input::hints::update_hints),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_is_the_nearest_talkable_agent_ahead_and_in_reach() {
        let me = Vec3::ZERO;
        let north = Vec3::Z;
        // blocks of 0.25 m: 2.5 m is 10 blocks
        let agents = [(1, Vec3::new(0.0, 0.0, 8.0)), (2, Vec3::new(0.0, 0.0, 4.0)), (3, Vec3::new(0.0, 0.0, -2.0)), (4, Vec3::new(0.0, 0.0, 12.0))];
        assert_eq!(pick_target(me, north, 0.25, agents.into_iter()), Some(2), "the nearest ahead");
        assert_eq!(pick_target(me, -north, 0.25, agents.into_iter()), Some(3), "behind is not ahead");
        assert_eq!(pick_target(me, north, 0.25, [(4, Vec3::new(0.0, 0.0, 12.0))].into_iter()), None, "3 m is out of reach");
        assert_eq!(pick_target(me, Vec3::X, 0.25, [(1, Vec3::new(0.0, 0.0, 8.0))].into_iter()), None, "90 degrees off");
        assert_eq!(pick_target(me, north, 0.25, [(5, Vec3::new(0.0, 20.0, 1.0))].into_iter()), None, "far above");
    }
}
