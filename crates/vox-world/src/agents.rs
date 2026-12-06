//! Agents in the world: the characters the server moves (`ToClient::Agents`, protocol 18, see
//! docs/design/ai-navigation.md section 6), drawn on this client.
//!
//! Each agent keeps a short queue of samples, one per `Move`, stamped with this client's own
//! receive time (`WorldClient::now`). It is drawn [`DELAY`] seconds behind the newest sample, so
//! the moves between two samples blend instead of jumping. The server's agent tick is not used as
//! a clock (the two clocks differ); it only drops a `Move` older than the newest one already queued
//! for that agent.
//!
//! A character's model is its own: not a [`crate::pose::Remote`], which is posed from a player's
//! streamed transforms. Once its glTF is loaded the scene goes in under the agent's entity with a
//! graph of its `Idle` and `Walk` clips, and the agent walks or stands as its samples say, as the
//! client's own character does.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};

use std::time::Duration;

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldAssetRoot};
use vox_core::agent::Look;
use vox_core::wire::{AGENT_UNITS, AgentChange, Anim};

use crate::WorldCamera;
use crate::client::WorldClient;

/// How far behind the newest sample agents are drawn, in seconds. Players are drawn 0.1 s behind
/// (`pose::DELAY`); agents are sent at up to 10 Hz, so they wait a little longer to keep a sample
/// either side of the play time.
const DELAY: f64 = 0.2;
/// Most samples kept per agent.
const MAX_SAMPLES: usize = 16;
/// The longest an agent is drawn behind: the server sends a far agent's moves every half second
/// (every fifth tick beyond 16 m), so the delay stretches to the gap between its last two samples,
/// up to this, and a far agent glides instead of walking and stopping in turn.
const MAX_DELAY: f64 = 0.6;
/// Most agents held at once. A world sends at most 256 (`MAX_PLACED` on the server); a server that
/// sends more gets no more entities or model loads out of this client.
const MAX_VIEWS: usize = 1024;
/// The blend between standing and walking, as the client's own character's.
const BLEND: Duration = Duration::from_millis(180);

/// Where an agent is, at one moment of this client's clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// this client's receive time, seconds
    pub t: f64,
    /// world units (blocks times the world's block size, as `apply_others` places players)
    pub at: Vec3,
    /// radians
    pub yaw: f32,
    pub anim: Anim,
}

/// A character's model, as it loads and once it plays.
#[derive(Default)]
pub struct Model {
    /// the glTF, until its scene is in
    pub gltf: Option<Handle<Gltf>>,
    /// the scene's root, a child of the agent's entity
    pub inner: Option<Entity>,
    pub graph: Option<Handle<AnimationGraph>>,
    pub idle: Option<AnimationNodeIndex>,
    pub walk: Option<AnimationNodeIndex>,
    /// the scene's animation player, once found
    pub player: Option<Entity>,
    /// the clip playing: walking or not
    pub walking: Option<bool>,
}

/// One agent on screen.
pub struct AgentView {
    pub entity: Entity,
    pub look: Look,
    pub model: Model,
    /// the newest `Move`'s server tick; an older one is dropped
    pub newest_tick: Option<u32>,
    /// oldest first, at most [`MAX_SAMPLES`]
    pub samples: VecDeque<Sample>,
    /// where [`place`] last put the agent, in world units; `None` until it has been placed
    pub drawn: Option<Vec3>,
}

/// Every agent in view, by id.
#[derive(Resource, Default)]
pub struct AgentViews {
    views: HashMap<u32, AgentView>,
    /// the one-time note about a look that is not drawn yet has been logged
    noted: bool,
}

impl AgentViews {
    /// Forget every agent and despawn them: the client is in another world.
    pub fn clear(&mut self, commands: &mut Commands) {
        for (_, v) in self.views.drain() {
            commands.entity(v.entity).try_despawn();
        }
    }

    /// Each placed agent's id and where it is drawn, in blocks (its world position divided by the
    /// world's block size, or `vox_core::BLOCK_M` when that is not above zero, as
    /// `client::WorldClient::others_at` does for players). An agent not yet placed is left out.
    pub fn drawn_blocks(&self, block_size: f32) -> Vec<(u32, [f32; 3])> {
        let size = if block_size > 0.0 { block_size } else { vox_core::BLOCK_M };
        self.views.iter().filter_map(|(id, v)| v.drawn.map(|at| (*id, (at / size).to_array()))).collect()
    }
}

/// The id an agent takes among the bodies a player is pushed off: `u32::MAX - 1 - agent`. Players
/// are numbered from 1 up, so this top of the range never meets one; it is never `u32::MAX`, which
/// `controls` uses for a player with no number yet. Saturating, so an agent id of `u32::MAX` (which
/// a world does not hand out in practice) gives 0 rather than wrapping.
pub fn push_id(agent: u32) -> u32 {
    (u32::MAX - 1).saturating_sub(agent)
}

/// The model file for a character id, or `None` when the id is not a safe name: 1 to 64 bytes of
/// `a-z`, `0-9`, `_` and `-` (the bytes an agent def's ids may use, `vox_core::agent`). Anything
/// else (a path, a dot, a capital, an empty name) takes the fallback.
pub fn model_path(id: &str) -> Option<String> {
    let ok = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    ok.then(|| format!("models/{id}.glb"))
}

/// Blocks (as the wire sends them, in 1/[`AGENT_UNITS`]) to world units. Every value is an `i32`
/// divided by a constant, so it is always finite.
fn world_at(at: [i32; 3], block_size: f32) -> Vec3 {
    Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) / AGENT_UNITS as f32 * block_size
}

/// A yaw in 256 steps of a full turn, in radians.
fn yaw_rad(yaw: u8) -> f32 {
    yaw as f32 / 256.0 * TAU
}

/// `x` wrapped into `(-PI, PI]`.
fn wrap_pi(x: f32) -> f32 {
    let r = x.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// Where an agent is at `t`, from its samples (oldest first): before the first, the first; after
/// the last, the last (held, never extrapolated); between two, linear in position, the shorter
/// way round in yaw, and the earlier sample's animation. `None` when there are no samples.
pub fn sample_at(samples: &[Sample], t: f64) -> Option<(Vec3, f32, Anim)> {
    if !t.is_finite() {
        return None;
    }
    let first = samples.first()?;
    if t <= first.t {
        return Some((first.at, first.yaw, first.anim));
    }
    let last = samples.last()?;
    if t >= last.t {
        return Some((last.at, last.yaw, last.anim));
    }
    // t is past the first sample and before the last, so 1 <= i < len
    let i = samples.partition_point(|s| s.t <= t);
    let (a, b) = (samples[i - 1], samples[i]);
    let span = b.t - a.t;
    let k = if span > 0.0 { ((t - a.t) / span).clamp(0.0, 1.0) as f32 } else { 1.0 };
    Some((a.at.lerp(b.at, k), a.yaw + wrap_pi(b.yaw - a.yaw) * k, a.anim))
}

/// Take in a list that has passed `wire::sane_agents`. `now` is this client's receive time;
/// `block_size` converts the wire's blocks to world units. A `Move` for an unknown id, or one older
/// than the newest queued for its agent, is dropped. An `Appear` for an id already held replaces
/// the old entity.
pub fn apply(views: &mut AgentViews, changes: Vec<AgentChange>, now: f64, block_size: f32, commands: &mut Commands, assets: &AssetServer, fallback: &str) {
    for change in changes {
        match change {
            AgentChange::Appear { id, look, name, at, yaw } => {
                if let Some(old) = views.views.remove(&id) {
                    commands.entity(old.entity).try_despawn();
                } else if views.views.len() >= MAX_VIEWS {
                    continue;
                }
                let entity = commands.spawn((Transform::default(), Visibility::default(), Name::new(format!("agent {name}")))).id();
                let model = match &look {
                    Look::Character { model } => {
                        let path = model_path(model).unwrap_or_else(|| fallback.to_string());
                        Model { gltf: Some(assets.load::<Gltf>(path)), ..default() }
                    }
                    other => {
                        if !views.noted {
                            views.noted = true;
                            crate::note!("[agents] a prop or invisible agent is not drawn yet (first seen: {other:?})");
                        }
                        Model::default()
                    }
                };
                let mut samples = VecDeque::with_capacity(MAX_SAMPLES);
                // an Appear carries no animation: it stands until its first Move, the next tick if it walks
                samples.push_back(Sample { t: now, at: world_at(at, block_size), yaw: yaw_rad(yaw), anim: Anim::Idle });
                views.views.insert(id, AgentView { entity, look, model, newest_tick: None, samples, drawn: None });
            }
            AgentChange::Move { id, at, yaw, anim, tick } => {
                let Some(v) = views.views.get_mut(&id) else { continue };
                if v.newest_tick.is_some_and(|n| tick < n) {
                    continue;
                }
                v.newest_tick = Some(tick);
                v.samples.push_back(Sample { t: now, at: world_at(at, block_size), yaw: yaw_rad(yaw), anim });
                while v.samples.len() > MAX_SAMPLES {
                    v.samples.pop_front();
                }
            }
            AgentChange::Gone { id } => {
                if let Some(v) = views.views.remove(&id) {
                    commands.entity(v.entity).try_despawn();
                }
            }
        }
    }
}

/// Place every agent at its sample for [`DELAY`] seconds ago, and forget the samples before it.
pub fn place(w: Res<WorldClient>, mut views: ResMut<AgentViews>, mut tf: Query<&mut Transform, Without<WorldCamera>>) {
    if !w.ready {
        return;
    }
    let now = w.now();
    for v in views.views.values_mut() {
        let samples = v.samples.make_contiguous();
        let play = now - delay(samples);
        let Some((at, yaw, anim)) = sample_at(samples, play) else { continue };
        if let Ok(mut t) = tf.get_mut(v.entity) {
            t.translation = at;
            t.rotation = Quat::from_rotation_y(yaw);
            v.drawn = Some(at);
        }
        // `animate` plays what this asks for
        v.model.walking = Some(walks(anim));
        // Drop what is older than the sample just before the play time (that one still bounds
        // the interpolation).
        let before = v.samples.iter().rposition(|s| s.t <= play).unwrap_or(0);
        for _ in 0..before {
            v.samples.pop_front();
        }
    }
}

/// How far behind an agent is drawn: [`DELAY`], or the gap between its last two samples when that
/// is longer (a far agent's moves come every half second), at most [`MAX_DELAY`].
fn delay(samples: &[Sample]) -> f64 {
    let gap = match samples {
        [.., a, b] => b.t - a.t,
        _ => 0.0,
    };
    if gap.is_finite() { gap.clamp(DELAY, MAX_DELAY) } else { DELAY }
}

/// Whether an animation is drawn with the walk clip (a run is a walk until there is a run clip).
fn walks(anim: Anim) -> bool {
    matches!(anim, Anim::Walk | Anim::Run)
}

/// Puts each character's scene in once its glTF is loaded, with a graph of its `Idle` and `Walk`
/// clips. A model with neither stands as its scene was made.
pub fn load_models(mut views: ResMut<AgentViews>, gltfs: Res<Assets<Gltf>>, mut graphs: ResMut<Assets<AnimationGraph>>, mut commands: Commands) {
    for v in views.views.values_mut() {
        let Some(h) = &v.model.gltf else { continue };
        let Some(gltf) = gltfs.get(h) else { continue };
        let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned()) else {
            v.model.gltf = None;
            continue;
        };
        let mut graph = AnimationGraph::new();
        for c in crate::clips::add_clips(&mut graph, gltf, |n| n == "Idle" || n == "Walk") {
            match c.name.as_str() {
                "Idle" => v.model.idle = Some(c.node),
                _ => v.model.walk = Some(c.node),
            }
        }
        v.model.graph = Some(graphs.add(graph));
        // the marker is inert unless the game runs the bevel pass (`--bevel on`), as for players
        let inner = commands
            .spawn((WorldAssetRoot(scene), Transform::default(), ChildOf(v.entity)))
            .observe(crate::bevel::mark_bevellable)
            .id();
        v.model.inner = Some(inner);
        v.model.gltf = None;
    }
}

/// Finds each loaded character's animation player and gives it the graph, then walks or stands
/// it as `place` last asked (with the same blend as the client's own character).
pub fn animate(
    mut views: ResMut<AgentViews>,
    children: Query<&Children>,
    mut players: Query<(&mut AnimationPlayer, Option<&mut AnimationTransitions>)>,
    mut commands: Commands,
    mut playing: Local<HashMap<Entity, bool>>,
) {
    playing.retain(|e, _| players.contains(*e));
    for v in views.views.values_mut() {
        let m = &mut v.model;
        let (Some(inner), Some(graph)) = (m.inner, m.graph.clone()) else { continue };
        let Some(e) = m.player.or_else(|| children.iter_descendants(inner).find(|c| players.contains(*c))) else { continue };
        let Ok((mut player, transitions)) = players.get_mut(e) else { continue };
        let walking = m.walking.unwrap_or(false);
        let clip = if walking { m.walk.or(m.idle) } else { m.idle };
        match transitions {
            None => {
                // first sight of the player: the graph, and the clip it should be on now
                let mut t = AnimationTransitions::new();
                if let Some(c) = clip {
                    t.play(&mut player, c, Duration::ZERO).repeat();
                }
                commands.entity(e).insert((AnimationGraphHandle(graph), t));
                m.player = Some(e);
                playing.insert(e, walking);
            }
            Some(mut t) => {
                if playing.get(&e) != Some(&walking) {
                    if let Some(c) = clip {
                        t.play(&mut player, c, BLEND).repeat();
                    }
                    playing.insert(e, walking);
                }
            }
        }
    }
}

/// Adds [`AgentViews`] and places, loads and animates the agents each frame, after the world's
/// messages are read.
pub struct AgentsPlugin;

impl Plugin for AgentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AgentViews>().add_systems(Update, (place, load_models, animate).chain().after(crate::client::receive));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: f64, at: [f32; 3], yaw: f32, anim: Anim) -> Sample {
        Sample { t, at: Vec3::from(at), yaw, anim }
    }

    #[test]
    fn the_delay_stretches_to_the_gap_between_samples() {
        let near = [s(0.0, [0.0; 3], 0.0, Anim::Walk), s(0.1, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&near), DELAY);
        let far = [s(0.0, [0.0; 3], 0.0, Anim::Walk), s(0.5, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&far), 0.5);
        let stale = [s(0.0, [0.0; 3], 0.0, Anim::Idle), s(9.0, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&stale), MAX_DELAY);
        assert_eq!(delay(&near[..1]), DELAY);
    }

    #[test]
    fn between_two_samples_is_the_midpoint() {
        let v = [s(1.0, [0.0, 0.0, 0.0], 0.0, Anim::Walk), s(2.0, [2.0, 0.0, 4.0], 0.5, Anim::Idle)];
        let (at, yaw, anim) = sample_at(&v, 1.5).expect("two samples");
        assert!(at.distance(Vec3::new(1.0, 0.0, 2.0)) < 1e-5, "{at:?}");
        assert!((yaw - 0.25).abs() < 1e-5, "{yaw}");
        assert_eq!(anim, Anim::Walk, "the earlier sample's animation");
    }

    #[test]
    fn before_the_first_sample_is_the_first() {
        let v = [s(1.0, [5.0, 0.0, 0.0], 1.0, Anim::Run), s(2.0, [6.0, 0.0, 0.0], 2.0, Anim::Idle)];
        assert_eq!(sample_at(&v, 0.0), Some((Vec3::new(5.0, 0.0, 0.0), 1.0, Anim::Run)));
    }

    #[test]
    fn after_the_last_sample_holds_it() {
        let v = [s(1.0, [0.0, 0.0, 0.0], 0.0, Anim::Walk), s(2.0, [3.0, 0.0, 0.0], 0.0, Anim::Fall)];
        assert_eq!(sample_at(&v, 9.0), Some((Vec3::new(3.0, 0.0, 0.0), 0.0, Anim::Fall)));
        assert_eq!(sample_at(&[], 1.0), None);
        assert_eq!(sample_at(&v, f64::NAN), None);
    }

    #[test]
    fn yaw_goes_the_short_way_through_zero() {
        // 350 degrees to 10 degrees: through 0, not through 180
        let from = 350.0_f32.to_radians();
        let to = 10.0_f32.to_radians();
        let v = [s(1.0, [0.0; 3], from, Anim::Walk), s(2.0, [0.0; 3], to, Anim::Walk)];
        let (_, yaw, _) = sample_at(&v, 1.5).expect("two samples");
        assert!(wrap_pi(yaw).abs() < 1e-4, "midpoint should be 0 degrees, got {}", yaw.to_degrees());
    }

    #[test]
    fn wire_yaw_and_position_convert() {
        assert!((yaw_rad(64) - TAU / 4.0).abs() < 1e-6);
        assert!(world_at([16, -32, 8], 1.0).distance(Vec3::new(1.0, -2.0, 0.5)) < 1e-6);
    }

    #[test]
    fn push_id_sits_at_the_top_of_the_range() {
        assert_eq!(push_id(0), u32::MAX - 1);
        assert_eq!(push_id(5), u32::MAX - 6);
        // saturating: an id no world hands out gives 0 instead of wrapping
        assert_eq!(push_id(u32::MAX), 0);
        assert_ne!(push_id(0), u32::MAX);
    }

    #[test]
    fn model_path_accepts_only_plain_ids() {
        assert_eq!(model_path("../x"), None);
        assert_eq!(model_path("A"), None);
        assert_eq!(model_path(""), None);
        assert_eq!(model_path(&"a".repeat(65)), None);
        assert_eq!(model_path(&"a".repeat(64)).as_deref(), Some(format!("models/{}.glb", "a".repeat(64)).as_str()));
        assert_eq!(model_path("agent_buzz").as_deref(), Some("models/agent_buzz.glb"));
        assert_eq!(model_path("pack-villager").as_deref(), Some("models/pack-villager.glb"));
        assert_eq!(model_path("a.b"), None);
    }
}
