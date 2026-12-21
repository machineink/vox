//! Tests for the walk and build controls (moved out of `controls.rs` to keep it under its budget).

use vox_core::movement::{PUSH_MAX_M, WATER_FALL, fall_step, water_falling};

#[test]
fn no_flight_in_a_damage_world_except_in_edit_mode() {
    assert!(super::fly_allowed(false, false), "a world without damage flies as before");
    assert!(!super::fly_allowed(true, false), "a player does not fly where there is damage");
    assert!(super::fly_allowed(true, true), "edit mode keeps its flight");
    assert!(super::fly_allowed(false, true));
}

#[test]
fn water_holds_a_fall_to_a_sinking_pace() {
    let f = water_falling(Falling::default());
    let mut vy = -60.0 / 0.25;
    for _ in 0..10 {
        vy = fall_step(vy, f, 1.0, 0.05, 0.25);
    }
    assert!(vy >= -WATER_FALL / 0.25 - 1e-3, "{vy}");
}

use super::*;
use crate::editor::bridge::Tool;
use vox_core::moves::Moves;
use vox_core::body::{PLAYER_HALF, PLAYER_HEIGHT};

#[test]
fn a_trunk_stops_a_walker_and_a_body_inside_one_walks_out() {
    let no_props = Occupancy::default();
    let mut trunks = Occupancy::default();
    trunks.extend([[6, 10, 5]]);
    let open = |_: Cell| None;
    // from the west, walking east: the trunk's west face stops the box at x = 6 - half width
    let mut b = Body { pos: [2.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
    let boxes = walk_boxes(&b, open, &no_props, &trunks);
    b.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
    assert!((b.pos[0] - (6.0 - PLAYER_HALF)).abs() < 0.05, "{:?}", b.pos);
    // a body already inside the trunk (after a portal, say) walks out of it to the west
    let mut inside = Body { pos: [6.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
    let boxes = walk_boxes(&inside, open, &no_props, &trunks);
    inside.travel_shaped(boxes, [-2.0, 0.0, 0.0], 0.0);
    assert!(inside.pos[0] < 5.0, "{:?}", inside.pos);
}

#[test]
fn a_slab_stops_a_walker_at_its_side_and_is_ground_under_its_top() {
    // a bottom slab (half a block high) in cell [6, 10, 5]; nothing else is solid
    let slab: [Box16; 1] = [Box16::new([0, 0, 0], [16, 8, 16])];
    let at = |c: Cell| (c == [6, 10, 5]).then_some(&slab[..]);
    let no_props = Occupancy::default();
    let no_trunks = Occupancy::default();
    // feet in the slab's height: the slab's west face stops the walker at x = 6 - half width
    let mut b = Body { pos: [2.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
    let boxes = walk_boxes(&b, at, &no_props, &no_trunks);
    b.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
    assert!((b.pos[0] - (6.0 - PLAYER_HALF)).abs() < 0.05, "{:?}", b.pos);
    // feet on the slab's top (y = 10.5): the walker passes over it, and it is ground
    let mut top = Body { pos: [2.5, 10.5, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
    let boxes = walk_boxes(&top, at, &no_props, &no_trunks);
    top.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
    assert!(top.pos[0] > 7.0, "{:?}", top.pos);
    let mut on = Body { pos: [6.5, 10.5, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
    assert!(on.on_ground_shaped(walk_boxes(&on, at, &no_props, &no_trunks)));
    on.pos[0] = 20.5;
    assert!(!on.on_ground_shaped(walk_boxes(&on, at, &no_props, &no_trunks)));
}

#[test]
fn a_way_down_asked_holds_the_fall_a_block_above_the_bottom() {
    let mut w = WorldClient::new(None, "Ann".into());
    w.view.confirmed.bounds = vox_core::world::Bounds { lo: [-512, -32064, -512], hi: [512, 192, 512] };
    w.body.pos = [0.0, -32070.0, 0.0];
    w.vy = -480.0;
    // asked the way down and not answered: held at a block above the bottom, the speed kept
    w.asked_door = Some("edge:down".into());
    w.hold_for_answer();
    assert_eq!(w.body.pos[1], -32063.0);
    assert_eq!(w.vy, -480.0);
    // a fall that is not held (no ask, or another doorway) goes on past the bottom
    w.asked_door = None;
    w.body.pos[1] = -32070.0;
    w.hold_for_answer();
    assert_eq!(w.body.pos[1], -32070.0);
    w.asked_door = Some("edge:east".into());
    w.hold_for_answer();
    assert_eq!(w.body.pos[1], -32070.0);
}

#[test]
fn players_push_apart_softly_and_far_ones_not_at_all() {
    let me = [10.0, 0.0, 10.0];
    // half a block apart (a player is 2.4 blocks across): pushed away, along -x; and back
    let p = push_from_others(me, 1, &[(2, [10.5, 0.0, 10.0])], vox_core::Scale::Quarter);
    assert!(p[0] < 0.0 && p[1].abs() < 1e-6, "{p:?}");
    let q = push_from_others([10.5, 0.0, 10.0], 2, &[(1, me)], vox_core::Scale::Quarter);
    assert!(q[0] > 0.0 && q[1].abs() < 1e-6, "{q:?}");
    // 30 blocks (7.5 m) away: nothing
    assert_eq!(push_from_others(me, 1, &[(2, [40.0, 0.0, 10.0])], vox_core::Scale::Quarter), [0.0, 0.0]);
    // three on one side: the sum is capped at PUSH_MAX
    let crowd = [(2, [10.5, 0.0, 10.0]), (3, [10.5, 0.0, 10.2]), (4, [10.5, 0.0, 9.8])];
    let s = push_from_others(me, 1, &crowd, vox_core::Scale::Quarter);
    assert!(s[0] < 0.0 && (s[0].hypot(s[1]) - vox_core::Scale::Quarter.blocks(PUSH_MAX_M)).abs() < 1e-4, "{s:?}");
    // on the same spot: the lower id goes to -x, the higher to +x, so they part
    let low = push_from_others(me, 1, &[(2, me)], vox_core::Scale::Quarter);
    let high = push_from_others(me, 2, &[(1, me)], vox_core::Scale::Quarter);
    assert!(low[0] < 0.0 && high[0] > 0.0 && (low[0] + high[0]).abs() < 1e-6, "{low:?} {high:?}");
}

#[test]
fn an_agent_pushes_a_player_aside() {
    let me = [10.0, 0.0, 10.0];
    let agent = crate::agents::push_id(3);
    // half a block off: the player is pushed along -x
    let p = push_from_others(me, 1, &[(agent, [10.5, 0.0, 10.0])], vox_core::Scale::Quarter);
    assert!(p[0] < 0.0 && p[1].abs() < 1e-6, "{p:?}");
    // on the agent's spot: the player (the lower id) goes to -x
    let q = push_from_others(me, 1, &[(agent, me)], vox_core::Scale::Quarter);
    assert!(q[0] < 0.0 && q[1].abs() < 1e-6, "{q:?}");
}

#[test]
fn editor_blocks_tool_places_the_chosen_block() {
    let lookup = |n: &str| (n == "glass").then_some(7u16);
    assert_eq!(placed_block(Some(Tool::Blocks), Some("glass"), lookup, 1), 7);
    // another tool, no choice, or a name not in the palette: the hotbar's block
    assert_eq!(placed_block(Some(Tool::Select), Some("glass"), lookup, 1), 1);
    assert_eq!(placed_block(Some(Tool::Blocks), None, lookup, 1), 1);
    assert_eq!(placed_block(Some(Tool::Blocks), Some("nope"), lookup, 1), 1);
    assert_eq!(placed_block(None, Some("glass"), lookup, 1), 1);
}

#[test]
fn a_held_family_builds_its_variant_or_the_base() {
    use vox_core::shape::{Facing, Side};
    let names = ["planks_stairs_n_bottom", "planks_slab_top"];
    let lookup = |n: &str| names.iter().position(|x| *x == n).map(|i| 10 + i as u16);
    assert_eq!(family_block("planks", "stairs", Facing::North, [0.5, 0.25, 0.5], None, lookup), Some(10));
    assert_eq!(family_block("planks", "slab", Facing::North, [0.5, 0.75, 0.5], Some(Side::NegY), lookup), Some(11));
    assert_eq!(family_block("planks", "stairs", Facing::East, [0.5, 0.25, 0.5], None, lookup), None);
    assert_eq!(side_of([0, 1, 0]), Some(Side::PosY));
    assert_eq!(side_of([0, 0, 0]), None);
}

#[test]
fn looking_north_places_stairs_that_climb_away_from_you() {
    use std::f32::consts::{FRAC_PI_2, PI};
    use vox_core::shape::{Facing, Shape};
    // yaw 0 heads along +z (south), so its stairs face north; a quarter turn heads east
    assert_eq!(facing_of_yaw(0.0), Facing::North);
    assert_eq!(facing_of_yaw(FRAC_PI_2), Facing::West);
    // looking north (yaw pi, heading -z): the stairs face south, and the raised step of a
    // bottom stair (y 8 to 16) is on the north half (z 0 to 8), away from the player
    assert_eq!(facing_of_yaw(PI), Facing::South);
    let stair = Shape::stairs(facing_of_yaw(PI), false);
    assert!(stair.boxes().iter().any(|b| b.min() == [0, 8, 0] && b.max() == [16, 16, 8]), "{:?}", stair.boxes());
}

#[test]
fn a_shape_is_looked_up_by_this_apps_id_not_the_servers() {
    // this app's palette, and a world that numbers its blocks in another order: the server's
    // id 1 is a bottom slab here, and this app's id 1 is some other block
    let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
    let slab = vox_core::shape::Shape::slab(false);
    let slab_id = (1..=pal.defs.len() as u16).find(|&id| pal.shape(id) == Some(&slab)).expect("a bottom slab in the palette");
    assert_ne!(slab_id, 1);
    let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
    w.remap = std::sync::Arc::new(vec![0, slab_id]);
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    w.view.confirmed.set([3, 0, 3], 1);
    assert_eq!(block_boxes(&w, Some(&pal))([3, 0, 3]), Some(slab.boxes()));
    assert_eq!(pick_boxes(&w, Some(&pal))([3, 0, 3]), Some(slab.boxes()));
}

#[test]
fn a_connected_fence_row_has_rails_toward_its_neighbours_in_walk_and_pick() {
    let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
    let fence = pal.id("planks_fence").expect("a planks fence in the palette");
    let post = pal.shape(fence).expect("a fence has a shape").boxes();
    let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
    w.remap = std::sync::Arc::new(vec![0, fence]);
    w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
    // two fences side by side along x: the first has rails toward the second
    w.view.confirmed.set([3, 0, 3], 1);
    w.view.confirmed.set([4, 0, 3], 1);
    let first = block_boxes(&w, Some(&pal))([3, 0, 3]).expect("a solid fence");
    assert_eq!(first.len(), post.len() + 2, "the post and two rails toward the next fence");
    assert_eq!(pick_boxes(&w, Some(&pal))([3, 0, 3]).map(|b| b.len()), Some(post.len() + 2));
    // alone, a fence is its post
    w.view.confirmed.set([10, 0, 3], 1);
    assert_eq!(block_boxes(&w, Some(&pal))([10, 0, 3]), Some(post));
}

#[test]
fn no_target_past_the_bounds_so_no_edit_is_offered_there() {
    let b = vox_core::Bounds { lo: [0, 0, 0], hi: [4, 4, 4] };
    assert!(may_target(b, [0, 0, 0]) && may_target(b, [3, 3, 3]));
    // the first cell past each face, and past the bottom: the ground of the next tile
    assert!(!may_target(b, [4, 0, 0]) && !may_target(b, [0, 4, 0]) && !may_target(b, [0, 0, 4]));
    assert!(!may_target(b, [-1, 0, 0]) && !may_target(b, [0, -1, 0]) && !may_target(b, [0, 0, -1]));
    // a block placed against the edge's inside face lands past the bounds, so it is refused too
    let edge = Hit { cell: [3, 0, 0], normal: [1, 0, 0], distance: 1.0, at: [4.0, 0.5, 0.5] };
    assert_eq!(placed_cell(edge), [4, 0, 0]);
    assert!(!may_target(b, placed_cell(edge)));
}

#[test]
fn falling_stops_at_terminal_speed() {
    let size = vox_core::BLOCK_M;
    let mut vy = 0.0;
    // 20 s of free fall in 50 ms steps: the speed levels off at the terminal fall
    for _ in 0..400 {
        vy = fall_step(vy, Falling::default(), 1.0, 0.05, size);
    }
    let terminal = -vox_core::moves::TERMINAL_FALL / size;
    assert!((vy - terminal).abs() < 1e-3, "vy {vy} vs {terminal}");
}

#[test]
fn a_body_and_the_check_agree_at_a_fast_terminal_fall() {
    let falling = Falling { gravity: 9.81, terminal: 120.0, max_fall: 130.0 };
    let size = vox_core::BLOCK_M;
    let spawn = [0.5, 0.0, 0.5];
    let mut m = Moves::default();
    m.set_falling(falling);
    let (mut vy, mut y, mut t) = (0.0f32, 0.0f32, 100.0f64);
    m.start([10.0, y, 0.0], t);
    // 30 s of free fall in 50 ms body steps, with a pose every 0.1 s (10 Hz), each checked
    for step in 1..=600 {
        vy = fall_step(vy, falling, 1.0, 0.05, size);
        y += vy * 0.05;
        if step % 2 == 0 {
            t += 0.1;
            assert_eq!(m.check([10.0, y, 0.0], t, size, spawn), Ok(()), "pose at {t}");
        }
    }
    assert!((vy * size + 120.0).abs() < 1e-3, "vy {} m/s", vy * size);
}

#[test]
fn a_short_fall_is_not_capped() {
    let size = vox_core::BLOCK_M;
    let mut vy = 0.0;
    // 0.5 s of free fall: well under the terminal speed, so gravity alone sets it
    for _ in 0..10 {
        vy = fall_step(vy, Falling::default(), 1.0, 0.05, size);
    }
    assert!((vy - (-22.0 * 0.5 / size)).abs() < 1e-3, "vy {vy}");
}

#[test]
fn use_wins_over_placing_only_for_a_prop_in_reach() {
    use crate::editor::pick::Hit;
    use vox_core::entity::EntityId;
    let prop = |id: u32| Hit::Entity { id: EntityId(id), dist: 2.0 };
    let block = Hit::Block { cell: [1, 2, 3], face: [0, 1, 0] };
    let near = |id: EntityId| id == EntityId(4);
    // a prop in reach is used, and nothing is placed
    assert_eq!(super::use_or_place(Some(prop(4)), near), Some(EntityId(4)));
    // a prop out of reach is not used: the press places as before
    assert_eq!(super::use_or_place(Some(prop(5)), near), None);
    // a block is placed, and nothing is aimed at places nothing to use
    assert_eq!(super::use_or_place(Some(block), near), None);
    assert_eq!(super::use_or_place(None, near), None);
}

/// Metres from the from-above camera to flat ground along the ray through a screen point
/// `ndc` (-1 to 1 across and up), for an aspect and the camera's zoom.
fn flat_ground_distance(zoom: f32, ndc: (f32, f32), aspect: f32) -> f32 {
    let tilt = camera::diablo_tilt(zoom);
    let fwd = Vec3::new(0.0, -tilt.sin(), -tilt.cos());
    let up = Vec3::new(0.0, tilt.cos(), -tilt.sin());
    let tan_y = super::HALF_FOV_Y.tan();
    let ray = fwd + up * (tan_y * ndc.1) + Vec3::X * (tan_y * aspect * ndc.0);
    let height = zoom * tilt.sin() + 1.2;
    let down = -ray.y / ray.length();
    height / down
}

#[test]
fn the_click_reach_covers_the_farthest_ground_at_full_zoom() {
    let size = vox_core::BLOCK_M;
    // the top of the screen, and its corners at 16:9 and an ultrawide 21:9
    for (ndc, aspect) in [((0.0, 1.0), 16.0 / 9.0), ((1.0, 1.0), 16.0 / 9.0), ((1.0, 1.0), 21.0 / 9.0), ((-1.0, 1.0), 21.0 / 9.0)] {
        let far = flat_ground_distance(45.0, ndc, aspect) / size;
        let reach = super::click_reach(45.0, size);
        assert!(reach >= far, "reach {reach} blocks falls short of the ground {far} blocks away at {ndc:?}");
        assert!(reach <= super::CLICK_REACH_MAX);
    }
    // the old 160 blocks did not
    assert!(flat_ground_distance(45.0, (0.0, 1.0), 16.0 / 9.0) / size > 160.0);
}

#[test]
fn the_click_reach_follows_the_zoom_inside_its_bounds() {
    let size = vox_core::BLOCK_M;
    let mut last = 0.0;
    for z in [4.0, 10.0, 20.0, 30.0, 45.0] {
        let r = super::click_reach(z, size);
        assert!(r >= last, "the reach must not shrink as the camera zooms out: {r} after {last} at {z} m");
        assert!((super::CLICK_REACH_MIN..=super::CLICK_REACH_MAX).contains(&r), "{r}");
        let far = flat_ground_distance(z, (0.0, 1.0), 16.0 / 9.0) / size;
        assert!(r >= far, "zoom {z}: reach {r} < ground {far}");
        last = r;
    }
}

#[test]
fn the_click_reach_is_finite_whatever_the_zoom() {
    // a NaN zoom (a page command can set one) must not give the click ray an endless reach
    for zoom in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
        let reach = super::click_reach(zoom, vox_core::BLOCK_M);
        assert!(reach.is_finite() && (super::CLICK_REACH_MIN..=super::CLICK_REACH_MAX).contains(&reach), "{zoom}: {reach}");
    }
}
