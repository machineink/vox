//! Loot lying on the ground (docs/design/combat.md, items): each drop the server has told you
//! about (`WorldClient::items.drops`) is a small cube that bobs and turns, coloured by its item's
//! group, with a label of its name and count when you stand within [`LABEL_RANGE_M`].
//!
//! Only the [`DRAWN_MAX`] drops nearest you are drawn, so a heap of loot costs a fixed number of
//! entities. A click from above on a cube sends `Pickup` when you are within reach, and walks you
//! to it when you are not ([`pick`], called from `client::controls`). The server decides every
//! pickup; nothing here changes the bag.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::{
    WorldCamera,
    client::WorldClient,
    input::hints::{HintStyle, pixel_shadow},
    items::{DropView, Group, name_of},
};

/// Most cubes drawn at once; the nearest to you win.
pub const DRAWN_MAX: usize = 24;
/// A label shows when the drop is this close to you, in metres.
pub const LABEL_RANGE_M: f32 = 4.0;
/// The cube's side, in metres.
const CUBE_M: f32 = 0.3;
/// The cube floats this far above the spot the drop lies on, in metres, before it bobs.
const LIFT_M: f32 = 0.2;
/// How far it bobs up and down, in metres.
const BOB_M: f32 = 0.06;
/// A click counts as on the cube within this half-width, in metres: larger than it looks, so a
/// small thing is easy to hit.
const PICK_HALF_M: f32 = 0.35;
/// A click takes the drop at once within this many metres of you; the server's own reach is 3 m
/// (`vox-server` `drops::REACH_M`), so this keeps a margin for the step that moved you.
const TAKE_REACH_M: f32 = 2.5;
/// A label's node is this wide in UI pixels, its text centred.
const LABEL_W: f32 = 160.0;

/// What a click on a drop does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropHit {
    /// close enough: send `Pickup` for this drop
    Take(u32),
    /// too far: walk to this spot (blocks), where the walk-over pickup takes it
    Walk(Vec3),
}

/// The drop a press on loot chose, kept for the length of the press, as `talk::ClickTalk` keeps a
/// person: the button held on after a pick must not walk on to the ground behind the drop. After a
/// [`DropHit::Take`] the press is spent until the button is let go; after a [`DropHit::Walk`] the
/// walk stays on the drop's spot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClickDrop {
    spot: Option<Vec3>,
    spent: bool,
}

impl ClickDrop {
    /// Call every frame with whether the button is down and whether it went down this frame: a
    /// release or a new press forgets the last one. Returns whether the held button may still
    /// walk to the ground (false once the press has taken a drop).
    pub fn track(&mut self, down: bool, fresh: bool) -> bool {
        if !down || fresh {
            *self = ClickDrop::default();
        }
        !self.spent
    }

    /// Records what a fresh press found and passes it on.
    pub fn press(&mut self, hit: Option<DropHit>) -> Option<DropHit> {
        match hit {
            Some(DropHit::Take(_)) => self.spent = true,
            Some(DropHit::Walk(spot)) => self.spot = Some(spot),
            None => {}
        }
        hit
    }

    /// While the button is held after a press that chose a far drop: where to keep walking.
    pub fn held(&self) -> Option<Vec3> {
        self.spot
    }
}

/// What a drop is called on the ground: "Apple", or "Arrow x5" for more than one.
pub fn drop_label(name: &str, count: u16) -> String {
    if count <= 1 { name.to_string() } else { format!("{name} x{count}") }
}

/// The cube's colour for an item group: the Bag's colours, a little stronger, plain white for a
/// group not listed.
pub fn group_colour(group: Group) -> Color {
    match group {
        Group::Weapon => Color::srgb(1.0, 0.45, 0.35),
        Group::Ammo => Color::srgb(0.85, 0.65, 0.35),
        Group::Consumable => Color::srgb(0.35, 0.95, 0.5),
        Group::Food => Color::srgb(0.7, 0.9, 0.3),
        Group::Valuable => Color::srgb(1.0, 0.8, 0.2),
        Group::Tool => Color::srgb(0.45, 0.7, 1.0),
        Group::Animal => Color::srgb(0.8, 0.6, 0.4),
        Group::Other => Color::WHITE,
    }
}

/// What one press on the ground does, in the order [`click_target`] chooses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClickTarget {
    /// a person under the pointer: walk up to them (only a fresh press sets the goal)
    Agent(Vec3),
    /// loot under the pointer
    Drop(DropHit),
    /// the button is held on after a press that chose a far drop: keep walking to it
    Held(Vec3),
    /// the ground under the pointer
    Ground(Vec3),
}

/// What a press goes to, first match wins: a person, a drop chosen by this press, a drop held from
/// an earlier press (so the held button does not walk on to the ground behind it), the ground.
pub fn click_target(at_agent: Option<Vec3>, at_drop: Option<DropHit>, held: Option<Vec3>, ground: Option<Vec3>) -> Option<ClickTarget> {
    at_agent
        .map(ClickTarget::Agent)
        .or(at_drop.map(ClickTarget::Drop))
        .or(held.map(ClickTarget::Held))
        .or(ground.map(ClickTarget::Ground))
}

/// Whether a drop `dist_blocks` from you shows its label.
pub fn label_in_range(dist_blocks: f32, block_m: f32) -> bool {
    dist_blocks * block_m <= LABEL_RANGE_M
}

/// How high above its rest height a drop floats at `now`; each drop is out of step with the next.
pub fn bob_m(now: f64, id: u32) -> f32 {
    BOB_M * ((now * 2.4) as f32 + id as f32 * 1.3).sin()
}

/// The ids of the up to `max` drops nearest `from`, nearest first (ties by id, so the choice is
/// the same every frame). A drop at a non-finite place is skipped.
pub fn nearest(drops: &[DropView], from: Vec3, max: usize) -> Vec<u32> {
    let (mut scratch, mut out) = (Vec::new(), Vec::new());
    nearest_into(drops, from, max, &mut scratch, &mut out);
    out
}

/// [`nearest`] into buffers the caller keeps from frame to frame, so a frame allocates nothing
/// once they have grown.
fn nearest_into(drops: &[DropView], from: Vec3, max: usize, scratch: &mut Vec<(f32, u32)>, out: &mut Vec<u32>) {
    scratch.clear();
    scratch.extend(drops.iter().filter(|d| d.at.iter().all(|x| x.is_finite())).map(|d| (Vec3::from(d.at).distance_squared(from), d.id)));
    scratch.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out.clear();
    out.extend(scratch.iter().take(max).map(|(_, id)| *id));
}

/// How far along the ray `origin + t * dir` it first meets the box of half-width `half` round
/// `centre`, or None. `dir` need not be unit length. A ray starting inside meets it at 0.
pub fn ray_box(origin: Vec3, dir: Vec3, centre: Vec3, half: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        let (o, d, c) = (origin[axis], dir[axis], centre[axis]);
        if d.abs() < 1e-9 {
            if (o - c).abs() > half {
                return None;
            }
            continue;
        }
        let (a, b) = ((c - half - o) / d, (c + half - o) / d);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// Where a drop's cube is centred, in blocks (`at` is where it lies, at the floor).
fn centre_blocks(at: [f32; 3], block_m: f32) -> Vec3 {
    Vec3::from(at) + Vec3::Y * ((LIFT_M + CUBE_M / 2.0) / block_m)
}

/// The drop under a click's ray (blocks; `wall` is how far it goes before a block, which hides
/// what lies behind it), and what to do about it: take it from `me` (the body, in blocks) if it is
/// within reach, else walk to it. The nearest drop along the ray wins.
pub fn pick(drops: &[DropView], ray: (Vec3, Vec3), wall: f32, block_m: f32, me: Vec3) -> Option<DropHit> {
    let block_m = if block_m > 0.0 { block_m } else { vox_core::BLOCK_M };
    let half = PICK_HALF_M / block_m;
    let (o, d) = ray;
    let (_, hit) = drops
        .iter()
        .filter(|x| x.at.iter().all(|v| v.is_finite()))
        .filter_map(|x| ray_box(o, d, centre_blocks(x.at, block_m), half).filter(|t| *t <= wall).map(|t| (t, x)))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))?;
    let at = Vec3::from(hit.at);
    Some(if at.distance(me) <= TAKE_REACH_M / block_m { DropHit::Take(hit.id) } else { DropHit::Walk(at) })
}

/// One drop as drawn: its cube, and its label once it has been near enough to need one.
struct View {
    cube: Entity,
    label: Option<Entity>,
    /// the count its label says, so the text is rebuilt only when a heap grows
    shown: u16,
}

/// The entities of the drops drawn, by drop id.
#[derive(Resource, Default)]
struct DropViews {
    views: HashMap<u32, View>,
    /// the shared cube mesh and one material per colour group
    cube: Option<Handle<Mesh>>,
    materials: HashMap<Group, Handle<StandardMaterial>>,
    /// buffers for [`nearest_into`], kept to avoid an allocation a frame
    scratch: Vec<(f32, u32)>,
    want: Vec<u32>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    w: Res<WorldClient>,
    mut views: ResMut<DropViews>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    camera: Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
    style: Option<Res<HintStyle>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    mut commands: Commands,
    mut tfs: Query<&mut Transform>,
    mut nodes: Query<(&mut Node, &mut Visibility, &mut Text)>,
) {
    let block_m = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    let me = Vec3::from(w.body.pos);
    let mut want = std::mem::take(&mut views.want);
    let mut scratch = std::mem::take(&mut views.scratch);
    if w.active() {
        nearest_into(&w.items.drops, me, DRAWN_MAX, &mut scratch, &mut want);
    } else {
        want.clear();
    }
    views.views.retain(|id, v| {
        let keep = want.contains(id);
        if !keep {
            commands.entity(v.cube).try_despawn();
            if let Some(l) = v.label {
                commands.entity(l).try_despawn();
            }
        }
        keep
    });
    let now = w.now();
    let cam = camera.iter().find(|(c, _)| c.is_active);
    let ui_scale = scale.map_or(1.0, |s| s.0).max(0.01);
    let items = crate::items::items();
    for &id in &want {
        let Some(d) = w.items.drops.iter().find(|d| d.id == id) else { continue };
        let group = items.get(&d.item).map_or("", |i| i.group.as_str());
        let key = Group::of(group);
        if !views.views.contains_key(&id) {
            let mesh = views.cube.get_or_insert_with(|| meshes.add(Cuboid::new(CUBE_M, CUBE_M, CUBE_M))).clone();
            let mat = views.materials.entry(key).or_insert_with(|| mats.add(StandardMaterial { base_color: group_colour(key), unlit: true, ..default() })).clone();
            let cube = commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::default(), Name::new("drop"))).id();
            views.views.insert(id, View { cube, label: None, shown: d.count });
        }
        let at = centre_blocks(d.at, block_m) * block_m + Vec3::Y * bob_m(now, id);
        let near = label_in_range(Vec3::from(d.at).distance(me), block_m);
        let Some(view) = views.views.get_mut(&id) else { continue };
        if let Ok(mut tf) = tfs.get_mut(view.cube) {
            tf.translation = at;
            tf.rotation = Quat::from_rotation_y(now as f32 * 1.2 + id as f32);
        }
        if near && view.label.is_none() {
            let name = name_of(items, &d.item);
            let font = style.as_ref().map(|s| s.font.clone());
            let text_font = TextFont { font: font.map(Into::into).unwrap_or_default(), font_size: bevy::text::FontSize::Px(15.0), ..default() };
            let label = commands
                .spawn((
                    Text::new(drop_label(&name, d.count)),
                    text_font,
                    TextColor(Color::srgb(0.98, 0.98, 1.0)),
                    pixel_shadow(),
                    TextLayout::justify(Justify::Center),
                    Node { position_type: PositionType::Absolute, width: Val::Px(LABEL_W), ..default() },
                    Visibility::Hidden,
                    Pickable::IGNORE,
                    Name::new("drop label"),
                ))
                .id();
            view.label = Some(label);
        }
        let Some(label) = view.label else { continue };
        let Ok((mut n, mut vis, mut text)) = nodes.get_mut(label) else { continue };
        // the count can change while it lies there (a heap grows)
        if view.shown != d.count {
            view.shown = d.count;
            let name = name_of(items, &d.item);
            text.0 = drop_label(&name, d.count);
        }
        let spot = match cam {
            Some((c, ct)) if near => c.world_to_viewport(ct, at + Vec3::Y * (CUBE_M * 0.8)).ok(),
            _ => None,
        };
        let want_vis = match spot {
            Some(p) => {
                n.left = Val::Px(p.x / ui_scale - LABEL_W / 2.0);
                n.top = Val::Px(p.y / ui_scale - 18.0);
                Visibility::Inherited
            }
            None => Visibility::Hidden,
        };
        if *vis != want_vis {
            *vis = want_vis;
        }
    }
    views.want = want;
    views.scratch = scratch;
}

/// Draws the drops lying near you.
pub struct DropsPlugin;

impl Plugin for DropsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DropViews>().add_systems(Update, show.after(crate::client::receive));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop_at(id: u32, at: [f32; 3]) -> DropView {
        DropView { id, item: "apple".into(), count: 1, at }
    }

    #[test]
    fn drops_label_names_the_count_only_above_one() {
        assert_eq!(drop_label("Apple", 1), "Apple");
        assert_eq!(drop_label("Arrow", 5), "Arrow x5");
        assert_eq!(drop_label("Apple", 0), "Apple");
    }

    #[test]
    fn drops_nearest_keeps_the_closest_in_order_and_skips_bad_places() {
        let drops = vec![drop_at(1, [10.0, 0.0, 0.0]), drop_at(2, [1.0, 0.0, 0.0]), drop_at(3, [f32::NAN, 0.0, 0.0]), drop_at(4, [5.0, 0.0, 0.0])];
        assert_eq!(nearest(&drops, Vec3::ZERO, 2), vec![2, 4]);
        assert_eq!(nearest(&drops, Vec3::ZERO, 10), vec![2, 4, 1]);
        assert!(nearest(&drops, Vec3::ZERO, 0).is_empty());
    }

    #[test]
    fn drops_nearest_is_capped_at_the_most_drawn() {
        let drops: Vec<DropView> = (0..40).map(|i| drop_at(i, [i as f32, 0.0, 0.0])).collect();
        let got = nearest(&drops, Vec3::ZERO, DRAWN_MAX);
        assert_eq!(got.len(), DRAWN_MAX);
        assert_eq!(got[0], 0);
    }

    #[test]
    fn drops_a_ray_meets_a_box_in_front_and_misses_to_the_side_or_behind() {
        let c = Vec3::new(0.0, 0.0, 10.0);
        let t = ray_box(Vec3::ZERO, Vec3::Z, c, 1.0).unwrap();
        assert!((t - 9.0).abs() < 1e-4);
        assert!(ray_box(Vec3::ZERO, Vec3::X, c, 1.0).is_none());
        assert!(ray_box(Vec3::ZERO, Vec3::NEG_Z, c, 1.0).is_none());
        assert!(ray_box(Vec3::new(3.0, 0.0, 0.0), Vec3::Z, c, 1.0).is_none());
        assert_eq!(ray_box(c, Vec3::Z, c, 1.0), Some(0.0));
    }

    #[test]
    fn drops_a_click_on_a_near_drop_takes_it_and_on_a_far_one_walks() {
        let block_m = 0.25;
        let drops = vec![drop_at(7, [0.0, 0.0, 20.0])];
        let centre = centre_blocks([0.0, 0.0, 20.0], block_m);
        // a ray from straight above the drop
        let ray = (centre + Vec3::Y * 20.0, Vec3::NEG_Y);
        assert_eq!(pick(&drops, ray, 100.0, block_m, Vec3::ZERO), Some(DropHit::Walk(Vec3::new(0.0, 0.0, 20.0))));
        assert_eq!(pick(&drops, ray, 100.0, block_m, Vec3::new(0.0, 0.0, 14.0)), Some(DropHit::Take(7)));
    }

    #[test]
    fn drops_a_block_in_front_hides_a_drop_and_the_nearest_drop_wins() {
        let block_m = 0.25;
        let drops = vec![drop_at(1, [0.0, 0.0, 20.0]), drop_at(2, [0.0, 0.0, 10.0])];
        let c2 = centre_blocks([0.0, 0.0, 10.0], block_m);
        let ray = (Vec3::new(0.0, c2.y, 0.0), Vec3::Z);
        assert_eq!(pick(&drops, ray, 100.0, block_m, Vec3::new(0.0, 0.0, 9.0)), Some(DropHit::Take(2)));
        assert_eq!(pick(&drops, ray, 5.0, block_m, Vec3::ZERO), None, "a wall at 5 blocks hides both");
    }

    #[test]
    fn drops_a_take_spends_the_press_until_release() {
        let mut c = ClickDrop::default();
        assert!(c.track(true, true));
        assert_eq!(c.press(Some(DropHit::Take(3))), Some(DropHit::Take(3)));
        assert!(!c.track(true, false), "held on after a take: no ground walk");
        assert_eq!(c.held(), None);
        assert!(c.track(false, false), "let go");
        assert!(c.track(true, true), "a new press is free");
    }

    #[test]
    fn drops_a_far_drop_keeps_its_spot_for_the_press() {
        let mut c = ClickDrop::default();
        c.track(true, true);
        let spot = Vec3::new(1.0, 2.0, 3.0);
        c.press(Some(DropHit::Walk(spot)));
        assert!(c.track(true, false));
        assert_eq!(c.held(), Some(spot));
        c.track(false, false);
        assert_eq!(c.held(), None);
        // a press on nothing remembers nothing
        c.track(true, true);
        assert_eq!(c.press(None), None);
        assert_eq!(c.held(), None);
    }

    #[test]
    fn drops_colours_and_keys_cover_the_groups_and_fall_back() {
        assert_ne!(group_colour(Group::of("weapon")), group_colour(Group::of("ammo")));
        assert_eq!(group_colour(Group::of("fruit")), group_colour(Group::of("food")));
        assert_eq!(group_colour(Group::of("nonsense")), Color::WHITE);
    }

    #[test]
    fn drops_a_press_goes_to_a_person_then_a_fresh_drop_then_a_held_one_then_the_ground() {
        let (a, g, h, d) = (Vec3::X, Vec3::Y, Vec3::Z, DropHit::Take(4));
        assert_eq!(click_target(Some(a), Some(d), Some(h), Some(g)), Some(ClickTarget::Agent(a)));
        assert_eq!(click_target(None, Some(d), Some(h), Some(g)), Some(ClickTarget::Drop(d)));
        assert_eq!(click_target(None, None, Some(h), Some(g)), Some(ClickTarget::Held(h)));
        assert_eq!(click_target(None, None, None, Some(g)), Some(ClickTarget::Ground(g)));
        assert_eq!(click_target(None, None, None, None), None);
    }

    #[test]
    fn drops_the_label_shows_within_four_metres() {
        // 16 blocks of 0.25 m are 4 m
        assert!(label_in_range(16.0, 0.25));
        assert!(!label_in_range(16.5, 0.25));
        assert!(label_in_range(8.0, 0.5));
    }

    #[test]
    fn drops_bob_stays_inside_its_range_and_differs_by_id() {
        for i in 0..50 {
            assert!(bob_m(i as f64 * 0.37, 3).abs() <= BOB_M + 1e-6);
        }
        assert_ne!(bob_m(1.0, 1), bob_m(1.0, 2));
    }

    #[test]
    fn drops_the_systems_queries_do_not_conflict() {
        let mut world = World::new();
        let mut sys = IntoSystem::into_system(show);
        sys.initialize(&mut world);
    }
}
