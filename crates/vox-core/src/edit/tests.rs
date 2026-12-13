use super::*;
use crate::entity::{Axis, Objective, PROP_UNITS_PER_BLOCK, Portal, Prop, Settings, Spawn};
use crate::trigger::Trigger;

/// The prop every test places: a catalogue name nobody's world refuses by default.
const HASH: [u8; 16] = [9; 16];

fn any_prop(_: &[u8; 16]) -> bool {
    true
}

fn free_footprint(_: &Prop) -> bool {
    true
}

fn supported(_: &Prop) -> bool {
    true
}

/// A prop that covers only its pivot's cell.
fn pivot_only(p: &Prop) -> Vec<Cell> {
    vec![prop_cell(p.at)]
}

/// A prop two cells long, along x from its pivot's cell.
fn two_long(p: &Prop) -> Vec<Cell> {
    let c = prop_cell(p.at);
    vec![c, [c[0] + 1, c[1], c[2]]]
}

fn floor(c: Cell) -> bool {
    c[1] < 0
}

fn no_ground(_: Cell) -> bool {
    false
}

/// A floor at y = -1, and a ceiling at y = 2 above the spawn column.
fn ceiling(c: Cell) -> bool {
    c[1] < 0 || c[1] == 2
}

fn plot(builders: &[u64]) -> PlotArea {
    PlotArea { x0: 0, z0: 0, x1: 10, z1: 10, builders: builders.to_vec() }
}

fn ctx<'a>(
    role: Role,
    account: Option<u64>,
    at: Option<[f32; 3]>,
    plots: &'a [PlotArea],
    ground: &'a dyn Fn(Cell) -> bool,
) -> Ctx<'a> {
    Ctx {
        role,
        account,
        at,
        // the test's closure lives as long as the test; leaking it is how a helper hands a
        // `&'a` to the Ctx it returns
        reach: &*Box::leak(Box::new(reach_from(at, Scale::Quarter))),
        scale: Scale::Quarter,
        bounds: Bounds::default(),
        plots,
        zone_entities: 0,
        moves_zone: false,
        plot_portals: 0,
        spawns: 2,
        ground,
        props_in_plot: 0,
        prop_footprint_free: &free_footprint,
        prop_cells: &pivot_only,
        known_prop: &any_prop,
        prop_supported: &supported,
    }
}

/// The 5 cm position in the middle of `block`, so a prop there is in that block at any block size.
fn mid(block: i32) -> i32 {
    block * PROP_UNITS_PER_BLOCK + PROP_UNITS_PER_BLOCK / 2
}

/// A prop at `at` (5 cm units) owned by `owner`.
fn prop(at: [i32; 3], owner: Option<u64>) -> Prop {
    Prop { prop: HASH, at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner }
}

fn portal(at: [f32; 3], to: Dest) -> Portal {
    Portal {
        name: "door".into(),
        at,
        axis: Axis::X,
        size: [8.0, 12.0],
        yaw: 0.0,
        level: "yard".into(),
        to,
        key: None,
    }
}

fn world_dest() -> Dest {
    Dest::World { world: "yard".into() }
}

fn url_dest(url: &str) -> Dest {
    Dest::Url { url: url.into(), arrive: [0.0; 3] }
}

#[test]
fn builder_outside_plot_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([50.5, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
}

#[test]
fn builder_in_own_plot_is_ok() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Ok(()));
}

#[test]
fn builder_non_portal_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let s = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
    assert_eq!(check_put(&c, None, &s), Err(EntityWhy::NotYours));
}

#[test]
fn builder_url_dest_is_bad_dest() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest));
}

#[test]
fn builder_portal_in_the_page_range_is_not_too_big() {
    // The page lets a Basic builder pick 8 to 16 blocks wide and 12 to 32 tall (2 to 4 m
    // wide, 3 to 8 m tall). A size the page allows must not be refused here.
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let mut p = portal([5.5, 0.0, 5.5], world_dest());
    p.size = [12.0, 20.0];
    assert_eq!(check_put(&c, None, &Component::Portal(p)), Ok(()));
}

#[test]
fn builder_too_big_is_refused() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let mut p = portal([5.5, 0.0, 5.5], world_dest());
    p.size = [17.0, 12.0];
    assert_eq!(check_put(&c, None, &Component::Portal(p)), Err(EntityWhy::TooBig));
}

#[test]
fn basic_portal_size_takes_the_page_range_and_refuses_the_rest() {
    // 2 to 4 m wide and 3 to 8 m tall at 0.25 m blocks: 8 to 16 and 12 to 32 blocks.
    for ok in [[8.0, 12.0], [16.0, 32.0], [12.0, 20.0]] {
        assert!(basic_portal_size_ok(ok, Scale::Quarter), "{ok:?} should pass");
    }
    for bad in [[7.0, 12.0], [17.0, 12.0], [8.0, 11.0], [8.0, 33.0], [f32::NAN, 12.0], [8.0, f32::INFINITY], [f32::NEG_INFINITY, 12.0]] {
        assert!(!basic_portal_size_ok(bad, Scale::Quarter), "{bad:?} should be refused");
    }
}

/// The page cannot import Rust, so it keeps its own copy of the Basic limits. This reads the
/// page's source and checks its two lines still match the metres above (in blocks).
#[test]
fn the_page_basic_portal_limits_match_the_metres() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/site/src/features/editor/state.ts"))
        .unwrap_or_else(|e| panic!("cannot read the page's state.ts: {e}"));
    assert_eq!(ts_pair(&src, "BASIC_WIDTH"), BASIC_PORTAL_WIDTH_M.map(crate::in_blocks), "{DRIFT}");
    assert_eq!(ts_pair(&src, "BASIC_HEIGHT"), BASIC_PORTAL_HEIGHT_M.map(crate::in_blocks), "{DRIFT}");
}

const DRIFT: &str = "the page's Basic portal size (apps/site/src/features/editor/state.ts) has drifted from vox-core::edit::BASIC_PORTAL_*_M; change both together (in blocks)";

/// The two numbers of `export const NAME ... = [a, b];`, tolerant of spacing.
fn ts_pair(src: &str, name: &str) -> [f32; 2] {
    let decl = format!("export const {name}");
    let at = src.find(&decl).unwrap_or_else(|| panic!("{DRIFT}: {name} is not declared"));
    let (_, after) = src[at..].split_once('=').unwrap_or_else(|| panic!("{DRIFT}: {name} has no value"));
    let value = after.split_once(';').map_or(after, |(v, _)| v).trim();
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or_else(|| panic!("{DRIFT}: {name} is not a [a, b] pair"));
    let nums: Vec<f32> = inner
        .split(',')
        .map(|n| n.trim().parse::<f32>().unwrap_or_else(|_| panic!("{DRIFT}: {name} has a number that is not one")))
        .collect();
    <[f32; 2]>::try_from(nums).unwrap_or_else(|_| panic!("{DRIFT}: {name} needs exactly two numbers"))
}

#[test]
fn builder_plot_portal_cap_is_too_many() {
    let plots = [plot(&[7])];
    let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.plot_portals = PORTALS_PER_PLOT;
    let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
}

#[test]
fn guest_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Editor, None, Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
}

#[test]
fn editor_wss_address_is_bad_dest() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    for url in ["wss://vox.example:443/ws", "ws://vox.example:7781/ws"] {
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{url}");
    }
}

#[test]
fn editor_port_destination_is_ok() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
    assert_eq!(check_put(&c, None, &p), Ok(()));
}

#[test]
fn editor_world_path_destination_is_ok() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest("/w/yard/ws")));
    assert_eq!(check_put(&c, None, &p), Ok(()));
}

#[test]
fn editor_bad_dungeon_name_is_bad_dest() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let dest = Dest::Dungeon { name: "Crypt!".into(), arrive: [0.0; 3] };
    let p = Component::Portal(portal([5.5, 0.0, 5.5], dest));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest));
}

#[test]
fn position_outside_bounds_is_outside() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([599.0, 0.0, 0.0]), &plots, &floor);
    let p = Component::Portal(portal([600.5, 0.0, 0.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Outside));
}

#[test]
fn position_out_of_reach_is_too_far() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor);
    let p = Component::Portal(portal([100.5, 0.0, 0.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooFar));
}

#[test]
fn reach_is_the_callers_to_say() {
    let plots: [PlotArea; 0] = [];
    // a far cell (100 blocks along x from a feet at the origin): the view decides, not the 8 m
    let p = Component::Portal(portal([100.5, 0.0, 0.5], world_dest()));
    let held = |_: Cell| true;
    let not_held = |_: Cell| false;
    let c = Ctx { reach: &held, ..ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor) };
    assert_eq!(check_put(&c, None, &p), Ok(()));
    let c = Ctx { reach: &not_held, ..ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor) };
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooFar));
}

#[test]
fn zone_cap_refuses_a_new_entity() {
    let plots: [PlotArea; 0] = [];
    let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.zone_entities = MAX_ZONE_ENTITIES;
    let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
    // Moving an existing one is not a new entity (it keeps its key).
    let mut old = portal([5.5, 0.0, 5.5], world_dest());
    old.key = Some(3);
    let old = Component::Portal(old);
    let mut moved = portal([5.5, 0.0, 5.5], world_dest());
    moved.key = Some(3);
    assert_eq!(check_put(&c, Some(&old), &Component::Portal(moved)), Ok(()));
}

#[test]
fn spawn_without_floor_is_blocked() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &no_ground);
    let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
    assert_eq!(check_put(&c, None, &s), Err(EntityWhy::Blocked));
}

#[test]
fn spawn_on_floor_is_ok() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
    let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
    assert_eq!(check_put(&c, None, &s), Ok(()));
}

#[test]
fn spawn_under_ceiling_is_blocked() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &ceiling);
    let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
    assert_eq!(check_put(&c, None, &s), Err(EntityWhy::Blocked));
}

fn node_at(at: Cell) -> Component {
    Component::Node(crate::entity::Node {
        kind: "house".into(),
        detail: 0,
        at,
        size: [4, 4, 4],
        parent: None,
        recipe: None,
        seed: 0,
    })
}

#[test]
fn editors_paint_biomes_in_reach_and_builders_dont() {
    // 2 x 2 cells round the origin: its middle is block (0, 0)
    let paint = |at: [i32; 2]| Component::BiomePaint(crate::entity::BiomePaint { at, size: [2, 2], biome: "desert".into() });
    let plots = [plot(&[1])];
    let builder = ctx(Role::Builder, Some(1), Some([0.5, 40.0, 0.5]), &plots, &floor);
    assert_eq!(check_put(&builder, None, &paint([-1, -1])), Err(EntityWhy::NotYours));
    assert_eq!(check_remove(&builder, &paint([-1, -1])), Err(EntityWhy::NotYours));
    // an editor flying 10 m over it reaches it: it's measured on the ground plane at their height
    let editor = ctx(Role::Editor, Some(1), Some([0.5, 40.0, 0.5]), &plots, &floor);
    assert_eq!(check_put(&editor, None, &paint([-1, -1])), Ok(()));
    assert_eq!(check_remove(&editor, &paint([-1, -1])), Ok(()));
    assert_eq!(check_put(&editor, None, &paint([10, 0])), Err(EntityWhy::TooFar));
    assert_eq!(check_put(&editor, None, &paint([40, 0])), Err(EntityWhy::Outside));
}

#[test]
fn builder_node_is_not_yours_and_editor_node_is_placed_in_reach() {
    let plots = [plot(&[1])];
    let builder = ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_put(&builder, None, &node_at([5, 0, 5])), Err(EntityWhy::NotYours));
    let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_put(&editor, None, &node_at([5, 0, 5])), Ok(()));
    assert_eq!(check_put(&editor, None, &node_at([100, 0, 5])), Err(EntityWhy::TooFar));
}

#[test]
fn editor_may_remove_a_node_in_reach_and_builder_may_not() {
    let plots = [plot(&[1])];
    let builder = ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_remove(&builder, &node_at([5, 0, 5])), Err(EntityWhy::NotYours));
    let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_remove(&editor, &node_at([5, 0, 5])), Ok(()));
}

#[test]
fn objective_outside_bounds_is_outside() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([511.0, 0.0, 0.0]), &plots, &floor);
    let o = Component::Objective(Objective { name: "altar".into(), at: [-600.5, 0.0, 0.5], radius: 3.0 });
    assert_eq!(check_put(&c, None, &o), Err(EntityWhy::Outside));
}

#[test]
fn settings_need_no_position() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), None, &plots, &floor);
    let s = Component::Settings(Settings { json: "{}".into() });
    assert_eq!(check_put(&c, None, &s), Ok(()));
}

#[test]
fn builder_cannot_remove_settings() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let s = Component::Settings(Settings { json: "{}".into() });
    assert_eq!(check_remove(&c, &s), Err(EntityWhy::NotYours));
}

#[test]
fn editor_cannot_remove_settings() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let s = Component::Settings(Settings { json: "{}".into() });
    assert_eq!(check_remove(&c, &s), Err(EntityWhy::NotYours));
}

#[test]
fn editor_cannot_remove_last_spawn() {
    let plots: [PlotArea; 0] = [];
    let mut c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
    c.spawns = 1;
    let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
    assert_eq!(check_remove(&c, &s), Err(EntityWhy::Blocked));
    c.spawns = 2;
    assert_eq!(check_remove(&c, &s), Ok(()));
}

#[test]
fn builder_cannot_remove_another_builders_portal() {
    let plots = [plot(&[8])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let mut p = portal([5.5, 0.0, 5.5], world_dest());
    p.key = Some(3);
    assert_eq!(check_remove(&c, &Component::Portal(p)), Err(EntityWhy::NotYours));
}

#[test]
fn builder_can_remove_own_keyed_portal() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let mut p = portal([5.5, 0.0, 5.5], world_dest());
    p.key = Some(3);
    assert_eq!(check_remove(&c, &Component::Portal(p)), Ok(()));
}

fn keyed(at: [f32; 3], to: Dest, key: i64) -> Portal {
    let mut p = portal(at, to);
    p.key = Some(key);
    p
}

#[test]
fn builder_changing_a_portal_key_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 4));
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn builder_clearing_a_portal_key_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let new = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn builder_renaming_a_keyed_portal_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let mut p = keyed([5.5, 0.0, 5.5], world_dest(), 3);
    p.name = "renamed".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Err(EntityWhy::NotYours));
}

#[test]
fn editor_relevelling_a_keyed_portal_is_not_yours() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let mut p = keyed([5.5, 0.0, 5.5], world_dest(), 3);
    p.level = "orbit".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Err(EntityWhy::NotYours));
}

#[test]
fn editor_renaming_an_unkeyed_portal_is_ok() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
    let mut p = portal([5.5, 0.0, 5.5], world_dest());
    p.name = "renamed".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Ok(()));
}

#[test]
fn builder_new_portal_with_a_key_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    assert_eq!(check_put(&c, None, &new), Err(EntityWhy::NotYours));
}

#[test]
fn editor_new_portal_with_a_key_is_not_yours() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    assert_eq!(check_put(&c, None, &new), Err(EntityWhy::NotYours));
}

#[test]
fn editor_changing_a_keyed_portal_key_is_not_yours() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 4));
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn builder_cannot_move_a_portal_from_a_foreign_plot_into_its_own() {
    let plots = [
        plot(&[7]),
        PlotArea { x0: 20, z0: 0, x1: 30, z1: 10, builders: vec![8] },
    ];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([25.5, 0.0, 5.5], world_dest(), 3));
    let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn builder_world_dest_with_a_bad_id_is_bad_dest() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    for id in ["Yard", "a:b", "", "a/b"] {
        let p = Component::Portal(portal([5.5, 0.0, 5.5], Dest::World { world: id.into() }));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{id}");
    }
}

#[test]
fn url_destinations_follow_the_host_id_rule() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let ok = [":7781", ":1", ":65535", "/w/yard/ws", "/w/atlas-ea-1-2/ws"];
    let bad = [
        ":0",
        ":65536",
        ":+80",
        ":-1",
        ": 80",
        ":00080",
        ":\u{0661}\u{0662}",
        "/w//ws",
        "/w/a/ws/x",
        "/w/../ws",
        "/w/a:b/ws",
        "/w/A/ws",
        "/w/a~b/ws",
        "ws://x/ws",
        "wss://x/ws",
    ];
    for url in ok {
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
        assert_eq!(check_put(&c, None, &p), Ok(()), "{url}");
    }
    for url in bad {
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{url}");
    }
}

#[test]
fn nan_position_is_invalid() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Portal(portal([f32::NAN, 0.0, 5.5], world_dest()));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Invalid));
}

#[test]
fn settings_cannot_become_a_spawn() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
    let old = Component::Settings(Settings { json: "{}".into() });
    let new = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn last_spawn_cannot_become_a_portal() {
    let plots: [PlotArea; 0] = [];
    let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.spawns = 1;
    let old = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
    let new = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn keyed_portal_cannot_become_a_spawn() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let new = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
    assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
}

#[test]
fn moving_into_a_full_zone_is_too_many() {
    let plots: [PlotArea; 0] = [];
    let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.zone_entities = MAX_ZONE_ENTITIES;
    let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
    let moved = Component::Portal(keyed([6.5, 0.0, 5.5], world_dest(), 3));
    c.moves_zone = true;
    assert_eq!(check_put(&c, Some(&old), &moved), Err(EntityWhy::TooMany));
    // within its own zone, a full zone is no obstacle (the entity is already counted there)
    c.moves_zone = false;
    assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
}

// Props: a builder's plot is x and z in 0..10 (blocks), and the reach point is (5, 0, 5).
// A prop at 5 cm units [mid(5), 0, mid(5)] is in block [5, 0, 5].

#[test]
fn unknown_prop_is_no_such_prop() {
    let plots: [PlotArea; 0] = [];
    let unknown = |_: &[u8; 16]| false;
    let c = Ctx { known_prop: &unknown, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NoSuchProp));
}

#[test]
fn builder_places_own_prop_in_own_plot() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, None, &p), Ok(()));
}

#[test]
fn new_prop_owned_by_someone_else_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
    let unowned = Component::Prop(prop([mid(5), 0, mid(5)], None));
    assert_eq!(check_put(&c, None, &unowned), Err(EntityWhy::NotYours));
}

#[test]
fn builder_prop_outside_own_plot_is_not_yours() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(prop([555, 0, 55], Some(7)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
}

#[test]
fn builder_cannot_move_someone_elses_prop() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
    let moved = Component::Prop(Prop { yaw: 1, ..prop([mid(5), 0, mid(5)], Some(8)) });
    assert_eq!(check_put(&c, Some(&old), &moved), Err(EntityWhy::NotYours));
    // a level file's prop (no owner) is not a builder's to move either
    let level = Component::Prop(prop([mid(5), 0, mid(5)], None));
    assert_eq!(check_put(&c, Some(&level), &moved), Err(EntityWhy::NotYours));
}

#[test]
fn builder_moves_own_prop_within_plot() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
}

#[test]
fn prop_owner_cannot_be_handed_over() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    let handed = Component::Prop(prop([mid(5), 0, mid(5)], Some(2)));
    assert_eq!(check_put(&c, Some(&old), &handed), Err(EntityWhy::NotYours));
}

#[test]
fn editor_places_prop_in_reach_outside_plots() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    assert_eq!(check_put(&c, None, &p), Ok(()));
    let far = Component::Prop(prop([1000, 0, 55], Some(1)));
    assert_eq!(check_put(&c, None, &far), Err(EntityWhy::TooFar));
}

#[test]
fn sixty_fifth_prop_in_a_plot_is_too_many() {
    let plots = [plot(&[7])];
    let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    c.props_in_plot = PROPS_PER_PLOT - 1;
    assert_eq!(check_put(&c, None, &p), Ok(()));
    c.props_in_plot = PROPS_PER_PLOT;
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
}

#[test]
fn moving_a_prop_within_its_plot_is_not_counted_again() {
    let plots = [plot(&[7])];
    let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.props_in_plot = PROPS_PER_PLOT;
    let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
}

#[test]
fn prop_on_a_taken_footprint_is_blocked() {
    let plots: [PlotArea; 0] = [];
    let taken = |_: &Prop| false;
    let c = Ctx { prop_footprint_free: &taken, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Blocked));
}

#[test]
fn changing_only_a_prop_text_skips_the_footprint_check() {
    let plots: [PlotArea; 0] = [];
    let taken = |_: &Prop| false;
    let c = Ctx { prop_footprint_free: &taken, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    let mut text = prop([mid(5), 0, mid(5)], Some(1));
    text.text = Some("open".into());
    assert_eq!(check_put(&c, Some(&old), &Component::Prop(text)), Ok(()));
    // turning it is a placement change, so the footprint is checked again
    let turned = Component::Prop(Prop { yaw: 3, ..prop([mid(5), 0, mid(5)], Some(1)) });
    assert_eq!(check_put(&c, Some(&old), &turned), Err(EntityWhy::Blocked));
}

#[test]
fn prop_yaw_24_is_invalid() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let p = Component::Prop(Prop { yaw: 24, ..prop([mid(5), 0, mid(5)], Some(1)) });
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Invalid));
}

#[test]
fn prop_text_over_140_is_too_big_and_control_characters_are_invalid() {
    let plots: [PlotArea; 0] = [];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let long = Component::Prop(Prop { text: Some("a".repeat(141)), ..prop([mid(5), 0, mid(5)], Some(1)) });
    assert_eq!(check_put(&c, None, &long), Err(EntityWhy::TooBig));
    let ctl = Component::Prop(Prop { text: Some("hi\u{7}".into()), ..prop([mid(5), 0, mid(5)], Some(1)) });
    assert_eq!(check_put(&c, None, &ctl), Err(EntityWhy::Invalid));
}

#[test]
fn prop_into_a_full_zone_is_too_many() {
    let plots: [PlotArea; 0] = [];
    let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    c.zone_entities = MAX_ZONE_ENTITIES;
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
}

#[test]
fn remove_prop_by_role() {
    let plots = [plot(&[7])];
    let builder = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let own = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    assert_eq!(check_remove(&builder, &own), Ok(()));
    let theirs = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
    assert_eq!(check_remove(&builder, &theirs), Err(EntityWhy::NotYours));
    let level = Component::Prop(prop([mid(5), 0, mid(5)], None));
    assert_eq!(check_remove(&builder, &level), Err(EntityWhy::NotYours));

    let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_remove(&editor, &theirs), Ok(()));
    assert_eq!(check_remove(&editor, &level), Ok(()));
    let far = Component::Prop(prop([1000, 0, 55], Some(1)));
    assert_eq!(check_remove(&editor, &far), Err(EntityWhy::TooFar));
}

#[test]
fn builder_prop_overhanging_its_plot_is_not_yours() {
    // the pivot is in plot 0..10, the second cell (10, 0, 5) is not
    let plots = [plot(&[7])];
    let c = Ctx { prop_cells: &two_long, ..ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let p = Component::Prop(prop([mid(9), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
    // the same prop from an editor may overhang, as it is in reach
    let e = Ctx { prop_cells: &two_long, ..ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    assert_eq!(check_put(&e, None, &p), Ok(()));
}

#[test]
fn prop_overhanging_the_world_is_outside_for_anyone() {
    let plots: [PlotArea; 0] = [];
    let bounds = Bounds { lo: [0, 0, 0], hi: [10, 10, 10] };
    // pivot (9, 0, 5) is inside the world, the second cell (10, 0, 5) is not
    let c = Ctx { bounds, prop_cells: &two_long, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let p = Component::Prop(prop([mid(9), 0, mid(5)], Some(1)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Outside));
    let plots = [plot(&[1])];
    let b = Ctx { bounds, prop_cells: &two_long, ..ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    assert_eq!(check_put(&b, None, &p), Err(EntityWhy::Outside));
}

#[test]
fn builder_may_keep_a_prop_channel_but_not_choose_one() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let wired = |ch: Option<u16>| Component::Prop(Prop { channel: ch, ..prop([mid(5), 0, mid(5)], Some(7)) });
    assert_eq!(check_put(&c, None, &wired(Some(3))), Err(EntityWhy::NotYours));
    assert_eq!(check_put(&c, None, &wired(None)), Ok(()));
    // an edit that leaves the channel as it was is fine
    let old = wired(Some(3));
    let turned = Component::Prop(Prop { yaw: 1, channel: Some(3), ..prop([mid(5), 0, mid(5)], Some(7)) });
    assert_eq!(check_put(&c, Some(&old), &turned), Ok(()));
    // changing it is not
    let rewired = Component::Prop(Prop { channel: Some(4), ..prop([mid(5), 0, mid(5)], Some(7)) });
    assert_eq!(check_put(&c, Some(&old), &rewired), Err(EntityWhy::NotYours));
    // an editor may set one
    let e = ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_put(&e, None, &wired(Some(3))), Ok(()));
}

/// Surfaces for a one-cell prop (half a metre square) one metre high, in a world with a floor at y = -1 and a wall of
/// solid blocks at z = 3 (and water at y = -1 for x >= 20).
fn stands(on: &[Support], at: [i32; 3], yaw: u8, solid: &dyn Fn(Cell) -> bool) -> bool {
    let water = |c: Cell| c[1] == -1 && c[0] >= 20;
    // a table under the prop's whole half-metre cell: the 2 x 2 blocks of block (7, 7)'s cell
    let table = |c: Cell| c[1] == 0 && (6..8).contains(&c[0]) && (6..8).contains(&c[2]);
    let around = Around { solid, water: &water, table: &table };
    prop_stands(on, at, yaw, &[[0, 0]], 2, &around)
}

#[test]
fn a_floor_prop_needs_a_block_under_it() {
    let blocks = |c: Cell| c[1] == -1;
    assert!(stands(&[Support::Floor], [mid(5), 0, mid(5)], 0, &blocks));
    assert!(!stands(&[Support::Floor], [mid(5), PROP_UNITS_PER_BLOCK, mid(5)], 0, &blocks), "over air");
    // any one surface is enough
    assert!(stands(&[Support::Ceiling, Support::Floor], [mid(5), 0, mid(5)], 0, &blocks));
}

#[test]
fn a_ceiling_prop_needs_a_block_over_its_top() {
    // a metre high is four blocks: on floor cell y = 0 the cell over it is y = 4
    let blocks = |c: Cell| c[1] == 4;
    assert!(stands(&[Support::Ceiling], [mid(5), 0, mid(5)], 0, &blocks));
    assert!(!stands(&[Support::Ceiling], [mid(5), PROP_UNITS_PER_BLOCK, mid(5)], 0, &blocks));
}

#[test]
fn a_wall_prop_needs_a_block_behind_its_pivot_whichever_way_it_faces() {
    // yaw 0: the back is +z; each quarter turn (6 steps) moves it on: +x, then -z, then -x
    let at = [mid(5), 0, mid(5)];
    let back = |yaw: u8| support_cells(Support::Wall, at, yaw, &[[0, 0]], 2);
    assert_eq!(back(0), vec![[5, 0, 6]]);
    assert_eq!(back(6), vec![[6, 0, 5]]);
    assert_eq!(back(12), vec![[5, 0, 4]]);
    assert_eq!(back(18), vec![[4, 0, 5]]);
    let wall = |c: Cell| c == [5, 0, 6];
    assert!(stands(&[Support::Wall], at, 0, &wall));
    assert!(!stands(&[Support::Wall], at, 12, &wall), "turned to the other side");
}

#[test]
fn a_water_prop_needs_water_and_a_table_prop_a_table() {
    let none = |_: Cell| false;
    assert!(stands(&[Support::Water], [mid(20), 0, mid(5)], 0, &none));
    assert!(!stands(&[Support::Water], [mid(5), 0, mid(5)], 0, &none), "no water there");
    assert!(stands(&[Support::Table], [mid(7), PROP_UNITS_PER_BLOCK, mid(7)], 0, &none));
    assert!(!stands(&[Support::Table], [mid(7), 0, mid(7)], 0, &none), "not on the table's cell");
}

#[test]
fn a_placement_with_nothing_to_stand_on_is_refused_but_a_text_edit_is_not() {
    let plots = [];
    let nothing = |_: &Prop| false;
    let c = Ctx { prop_supported: &nothing, ..ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
    let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NoSupport));
    // the same prop with new text keeps its place, and what it stood on
    let words = Component::Prop(Prop { text: Some("hi".into()), ..prop([mid(5), 0, mid(5)], Some(7)) });
    assert_eq!(check_put(&c, Some(&p), &words), Ok(()));
    // a move needs a surface again
    let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
    assert_eq!(check_put(&c, Some(&p), &moved), Err(EntityWhy::NoSupport));
}

#[test]
fn prop_cell_is_the_block_for_a_negative_position() {
    assert_eq!(prop_cell([-1, -PROP_UNITS_PER_BLOCK, -PROP_UNITS_PER_BLOCK - 1]), [-1, -1, -2]);
}

fn fill_ctx(role: Role, account: Option<u64>, plots: &[PlotArea]) -> FillCheck<'_> {
    FillCheck { role, account, bounds: Bounds::default(), plots, palette_len: 5, feet: None }
}

#[test]
fn fill_box_orders_corners_and_refuses_bad_sides() {
    assert_eq!(fill_box([3, 0, 3], [1, 0, 1]), Some(([1, 0, 1], [3, 0, 3])));
    assert_eq!(fill_box([0, 0, 0], [63, 0, 63]), Some(([0, 0, 0], [63, 0, 63])));
    assert_eq!(fill_box([0, 0, 0], [64, 0, 0]), None, "a side of 65");
    assert_eq!(fill_box([i32::MIN, 0, 0], [i32::MAX, 0, 0]), None);
    assert_eq!(fill_box([i32::MAX, 0, 0], [i32::MIN, 0, 0]), None);
}

#[test]
fn fill_too_big_is_refused_first() {
    let plots: [PlotArea; 0] = [];
    let guest = fill_ctx(Role::Editor, None, &plots);
    // a bad block and a guest do not matter once the size is wrong
    assert_eq!(check_fill(&guest, [0, 0, 0], [64, 0, 0], 99, FillMode::Solid), Err(EntityWhy::TooBig));
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_fill(&c, [i32::MIN; 3], [i32::MAX; 3], 1, FillMode::Solid), Err(EntityWhy::TooBig));
    assert_eq!(check_fill(&c, [0, 0, 0], [63, 0, 63], 1, FillMode::Solid).map(|r| r.2), Ok(64 * 64));
}

#[test]
fn fill_block_ids_are_checked() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 6, FillMode::Solid), Err(EntityWhy::Invalid));
    assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 5, FillMode::Solid).map(|r| r.2), Ok(2));
    assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 0, FillMode::Solid).map(|r| r.2), Ok(2), "air clears");
    let replace = |from: u16, block: u16| check_fill(&c, [0, 0, 0], [1, 0, 0], block, FillMode::Replace { from });
    assert_eq!(replace(6, 1), Err(EntityWhy::Invalid), "from not in the palette");
    assert_eq!(replace(2, 6), Err(EntityWhy::Invalid), "block not in the palette");
    assert_eq!(replace(3, 3), Err(EntityWhy::Invalid), "replacing a block with itself");
    assert_eq!(replace(2, 1).map(|r| r.2), Ok(2));
}

#[test]
fn fill_outside_the_world_is_refused() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_fill(&c, [511, 0, 0], [512, 0, 0], 1, FillMode::Solid), Err(EntityWhy::Outside));
    assert_eq!(check_fill(&c, [511, 0, 0], [511, 0, 0], 1, FillMode::Solid).map(|r| r.2), Ok(1));
    // bounds come before rights: a guest outside the world is Outside
    let guest = fill_ctx(Role::Editor, None, &plots);
    assert_eq!(check_fill(&guest, [511, 0, 0], [512, 0, 0], 1, FillMode::Solid), Err(EntityWhy::Outside));
}

#[test]
fn fill_guest_is_not_yours() {
    let plots = [plot(&[7])];
    let guest = fill_ctx(Role::Builder, None, &plots);
    assert_eq!(check_fill(&guest, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
    let editor = fill_ctx(Role::Editor, None, &plots);
    assert_eq!(check_fill(&editor, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
}

#[test]
fn fill_builder_outside_their_plot_is_not_yours() {
    let plots = [plot(&[7])];
    let c = fill_ctx(Role::Builder, Some(7), &plots);
    assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid).map(|r| r.2), Ok(4));
    // the plot is 0..10 on x and z: column (10, 10) is out
    assert_eq!(check_fill(&c, [9, 0, 9], [10, 0, 10], 1, FillMode::Solid), Err(EntityWhy::NotYours));
    // a plot where someone else builds
    let other = fill_ctx(Role::Builder, Some(8), &plots);
    assert_eq!(check_fill(&other, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
}

#[test]
fn fill_builder_may_span_two_touching_own_plots() {
    let both = [
        PlotArea { x0: 0, z0: 0, x1: 5, z1: 10, builders: vec![7] },
        PlotArea { x0: 5, z0: 0, x1: 10, z1: 10, builders: vec![7] },
    ];
    let c = fill_ctx(Role::Builder, Some(7), &both);
    assert_eq!(check_fill(&c, [3, 0, 2], [7, 2, 4], 1, FillMode::Solid), Ok(([3, 0, 2], [7, 2, 4], 45)));
    // the second plot is someone else's: the box is then not all theirs
    let first_only = [
        PlotArea { x0: 0, z0: 0, x1: 5, z1: 10, builders: vec![7] },
        PlotArea { x0: 5, z0: 0, x1: 10, z1: 10, builders: vec![8] },
    ];
    let c = fill_ctx(Role::Builder, Some(7), &first_only);
    assert_eq!(check_fill(&c, [3, 0, 2], [7, 2, 4], 1, FillMode::Solid), Err(EntityWhy::NotYours));
}

#[test]
fn fill_editor_may_fill_anywhere_in_the_world() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    let far = check_fill(&c, [-500, -60, -500], [-437, -60, -437], 1, FillMode::Solid);
    assert_eq!(far.map(|r| r.2), Ok(64 * 64));
}

#[test]
fn fill_reversed_corners_are_ordered() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_fill(&c, [3, 0, 3], [1, 0, 1], 1, FillMode::Solid), Ok(([1, 0, 1], [3, 0, 3], 9)));
}

#[test]
fn fill_cells_run_x_then_z_then_y() {
    let cells: Vec<Cell> = fill_cells([0, 0, 0], [1, 1, 1], FillMode::Solid).map(|(c, _)| c).collect();
    assert_eq!(
        cells,
        vec![
            [0, 0, 0], [0, 1, 0], [0, 0, 1], [0, 1, 1],
            [1, 0, 0], [1, 1, 0], [1, 0, 1], [1, 1, 1],
        ]
    );
}

#[test]
fn fill_hollow_clears_only_the_inside() {
    let cells: Vec<(Cell, bool)> = fill_cells([0, 0, 0], [2, 2, 2], FillMode::Hollow).collect();
    assert_eq!(cells.len(), 27);
    let air: Vec<Cell> = cells.iter().filter(|(_, shell)| !shell).map(|(c, _)| *c).collect();
    assert_eq!(air, vec![[1, 1, 1]]);
}

#[test]
fn fill_walls_leave_the_middle_column_and_the_top_and_bottom_alone() {
    let cells: Vec<(Cell, bool)> = fill_cells([0, 0, 0], [2, 2, 2], FillMode::Walls).collect();
    assert_eq!(cells.len(), 24);
    assert!(cells.iter().all(|(_, shell)| *shell));
    assert!(cells.iter().all(|(c, _)| !(c[0] == 1 && c[2] == 1)));
}

#[test]
fn fill_count_matches_fill_cells_for_every_mode() {
    let modes = [FillMode::Solid, FillMode::Hollow, FillMode::Walls, FillMode::Replace { from: 2 }];
    // 1 x 1 x 1, 3 x 3 x 3, and 2 x 5 x 4 (x, y, z sides)
    let boxes = [([0, 0, 0], [0, 0, 0]), ([0, 0, 0], [2, 2, 2]), ([-1, 4, 7], [0, 8, 10])];
    for (a, b) in boxes {
        let (min, max) = fill_box(a, b).unwrap();
        for mode in modes {
            assert_eq!(
                fill_count(min, max, mode) as usize,
                fill_cells(min, max, mode).count(),
                "{mode:?} over {a:?}..{b:?}"
            );
        }
    }
    assert_eq!(fill_count([0, 0, 0], [63, 63, 63], FillMode::Solid), MAX_FILL_CELLS);
}

/// A trigger on the box at (5, 0, 5), the cell every trigger test's editor reaches.
fn trig(owner: Option<u64>, enabled: bool) -> Trigger {
    use crate::trigger::{On, Watch};
    Trigger {
        name: "altar".into(),
        watch: Watch::Box { min: [5, 0, 5], max: [5, 0, 5] },
        on: vec![On::Enter],
        script: [7; 16],
        func: "on_enter".into(),
        params: "{}".into(),
        owner,
        enabled,
        off: None,
    }
}

#[test]
fn trigger_builder_is_refused() {
    let plots = [plot(&[7])];
    let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let t = Component::Trigger(trig(Some(7), true));
    assert_eq!(check_put(&c, None, &t), Err(EntityWhy::NotYours));
    assert_eq!(check_remove(&c, &t), Err(EntityWhy::NotYours));
}

#[test]
fn trigger_editor_put_is_ok() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let t = Component::Trigger(trig(Some(1), true));
    assert_eq!(check_put(&c, None, &t), Ok(()));
    assert_eq!(check_remove(&c, &t), Ok(()));
    // a new trigger must name the placer: nobody else, and not nobody
    let other = Component::Trigger(trig(Some(2), true));
    assert_eq!(check_put(&c, None, &other), Err(EntityWhy::NotYours));
    let nobody = Component::Trigger(trig(None, true));
    assert_eq!(check_put(&c, None, &nobody), Err(EntityWhy::NotYours));
}

#[test]
fn trigger_edit_of_a_level_trigger_re_owns_it() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Trigger(trig(None, true));
    let mut edited = trig(Some(1), true);
    edited.params = r#"{"bell":true}"#.into();
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(edited.clone())), Ok(()));
    // keeping the level's owner (None) after a change is refused
    let kept_none = Trigger { owner: None, ..edited.clone() };
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(kept_none)), Err(EntityWhy::NotYours));
    // so is naming another editor
    let theirs = Trigger { owner: Some(2), ..edited };
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(theirs)), Err(EntityWhy::NotYours));
}

#[test]
fn trigger_edit_by_another_editor_re_owns_it() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Trigger(trig(Some(2), true));
    let mut edited = trig(Some(1), true);
    edited.func = "on_leave".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(edited)), Ok(()));
}

#[test]
fn trigger_re_enable_re_owns_it() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Trigger(trig(Some(2), false));
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(1), true))), Ok(()));
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(2), true))), Err(EntityWhy::NotYours));
}

#[test]
fn trigger_pause_keeps_the_owner() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    // another editor's trigger: pausing it keeps its owner, so the pauser does not take it over
    let old = Component::Trigger(trig(Some(2), true));
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(2), false))), Ok(()));
    // a pause that drops the owner is a change other than pausing, and names no editor
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(None, false))), Err(EntityWhy::NotYours));
    // a pause that names the pauser changes the owner, so it is an edit that re-owns it
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(1), false))), Ok(()));
    // a level trigger stays unowned when paused
    let level = Component::Trigger(trig(None, true));
    assert_eq!(check_put(&c, Some(&level), &Component::Trigger(trig(None, false))), Ok(()));
    // pausing and changing anything else at once is an edit, so it re-owns
    let mut paused_and_edited = trig(Some(1), false);
    paused_and_edited.func = "on_leave".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(paused_and_edited)), Ok(()));
    let mut paused_and_edited_kept = trig(Some(2), false);
    paused_and_edited_kept.func = "on_leave".into();
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(paused_and_edited_kept)), Err(EntityWhy::NotYours));
}

#[test]
fn agent_is_placed_by_an_editor_and_not_a_builder() {
    use crate::agent::Agent;
    let plots = [plot(&[7])];
    let a = Component::Agent(Agent { def: "guard".into(), home: [5.0, 0.0, 5.0], leash_m: 8.0, params: "{}".into() });
    let builder = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_put(&builder, None, &a), Err(EntityWhy::NotYours));
    assert_eq!(check_remove(&builder, &a), Err(EntityWhy::NotYours));
    let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    assert_eq!(check_put(&editor, None, &a), Ok(()));
    assert_eq!(check_remove(&editor, &a), Ok(()));
}

#[test]
fn trigger_put_that_changes_nothing_keeps_the_owner() {
    let plots = [plot(&[])];
    let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
    let old = Component::Trigger(trig(Some(2), true));
    assert_eq!(check_put(&c, Some(&old), &old), Ok(()));
    // dropping the owner in a Put that changes nothing else is refused
    assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(None, true))), Err(EntityWhy::NotYours));
}

/// The mirror of a cell along x, for a box of `size`: the reference the mirror-first rule is
/// tested against.
fn flip_x(size: [u8; 3], cell: [u8; 3]) -> [u8; 3] {
    [size[0] - 1 - cell[0], cell[1], cell[2]]
}

/// Every cell of a box of `size`, in clipboard order.
fn cells_of(size: [u8; 3]) -> Vec<[u8; 3]> {
    let mut out = Vec::new();
    for x in 0..size[0] {
        for z in 0..size[2] {
            for y in 0..size[1] {
                out.push([x, y, z]);
            }
        }
    }
    out
}

#[test]
fn copy_editor_may_copy_anywhere() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    let far = check_copy(&c, [-500, -60, -500], [-437, -60, -437]);
    assert_eq!(far, Ok(([-500, -60, -500], [-437, -60, -437], 64 * 64)));
    // a box over someone else's plot too
    let plots = [plot(&[7])];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]).map(|r| r.2), Ok(4));
}

#[test]
fn copy_guest_is_not_yours() {
    let plots = [plot(&[])];
    let guest = fill_ctx(Role::Editor, None, &plots);
    assert_eq!(check_copy(&guest, [20, 0, 20], [21, 0, 21]), Err(EntityWhy::NotYours));
    let guest = fill_ctx(Role::Builder, None, &plots);
    assert_eq!(check_copy(&guest, [0, 0, 0], [1, 0, 1]), Err(EntityWhy::NotYours));
}

#[test]
fn copy_builder_reads_open_ground_and_own_plot() {
    let plots = [plot(&[7])];
    let c = fill_ctx(Role::Builder, Some(7), &plots);
    assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]).map(|r| r.2), Ok(4), "own plot");
    assert_eq!(check_copy(&c, [20, 0, 20], [21, 0, 21]).map(|r| r.2), Ok(4), "open ground");
    // columns 8 and 9 are in the plot, 10 and 11 are open ground
    assert_eq!(check_copy(&c, [8, 0, 0], [11, 0, 1]).map(|r| r.2), Ok(8), "own plot and open ground");
}

#[test]
fn copy_builder_over_a_foreign_plot_is_not_yours() {
    let plots = [plot(&[8])];
    let c = fill_ctx(Role::Builder, Some(7), &plots);
    assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]), Err(EntityWhy::NotYours));
    // half in the foreign plot, half on open ground: still refused
    assert_eq!(check_copy(&c, [9, 0, 0], [10, 0, 0]), Err(EntityWhy::NotYours));
}

#[test]
fn copy_side_of_65_is_too_big() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_copy(&c, [0, 0, 0], [64, 0, 0]), Err(EntityWhy::TooBig));
    assert_eq!(check_copy(&c, [i32::MIN; 3], [i32::MAX; 3]), Err(EntityWhy::TooBig));
}

#[test]
fn copy_outside_the_world_is_refused_before_rights() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_copy(&c, [511, 0, 0], [512, 0, 0]), Err(EntityWhy::Outside));
    assert_eq!(check_copy(&c, [i32::MAX, 0, 0], [i32::MAX, 0, 0]), Err(EntityWhy::Outside));
    let guest = fill_ctx(Role::Editor, None, &plots);
    assert_eq!(check_copy(&guest, [511, 0, 0], [512, 0, 0]), Err(EntityWhy::Outside));
}

#[test]
fn paste_editor_may_paste_anywhere() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(
        check_paste(&c, [-500, -60, -500], [64, 64, 64], 0),
        Ok(([-500, -60, -500], [-437, 3, -437], 64 * 64 * 64)),
    );
}

#[test]
fn paste_turned_size_decides_the_box() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    // 20 long along x, turned, runs along z
    assert_eq!(check_paste(&c, [500, 0, 0], [20, 1, 1], 1), Ok(([500, 0, 0], [500, 0, 19], 20)));
    // the same box unturned runs past the world's edge at 511
    assert_eq!(check_paste(&c, [500, 0, 0], [20, 1, 1], 0), Err(EntityWhy::Outside));
    assert_eq!(check_paste(&c, [0, 0, 500], [1, 1, 20], 0), Err(EntityWhy::Outside));
}

#[test]
fn paste_builder_over_own_plots_only() {
    let plots = [plot(&[7])];
    let c = fill_ctx(Role::Builder, Some(7), &plots);
    assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 0).map(|r| r.2), Ok(4), "own plot");
    assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 1).map(|r| r.2), Ok(4), "own plot, turned");
    // open ground is refused for a paste (copy would allow it)
    assert_eq!(check_paste(&c, [20, 0, 20], [2, 1, 2], 0), Err(EntityWhy::NotYours));
    // the plot is 0..10 on x and z: the box's last column is out
    assert_eq!(check_paste(&c, [9, 0, 9], [2, 1, 2], 0), Err(EntityWhy::NotYours));
    // someone else's plot
    let other = [plot(&[8])];
    let c = fill_ctx(Role::Builder, Some(7), &other);
    assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 0), Err(EntityWhy::NotYours));
}

#[test]
fn paste_guest_is_not_yours() {
    let plots = [plot(&[7])];
    let guest = fill_ctx(Role::Editor, None, &plots);
    assert_eq!(check_paste(&guest, [0, 0, 0], [1, 1, 1], 0), Err(EntityWhy::NotYours));
}

#[test]
fn paste_bad_size_and_turn_are_refused() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_paste(&c, [0, 0, 0], [65, 1, 1], 0), Err(EntityWhy::TooBig));
    assert_eq!(check_paste(&c, [0, 0, 0], [1, 0, 1], 0), Err(EntityWhy::TooBig), "a side of 0");
    assert_eq!(check_paste(&c, [0, 0, 0], [1, 1, 1], 4), Err(EntityWhy::Invalid));
    // size is checked before the turn, the turn before the world
    assert_eq!(check_paste(&c, [i32::MAX, 0, 0], [65, 1, 1], 4), Err(EntityWhy::TooBig));
}

#[test]
fn paste_extreme_coordinates_do_not_overflow() {
    let plots: [PlotArea; 0] = [];
    let c = fill_ctx(Role::Editor, Some(1), &plots);
    assert_eq!(check_paste(&c, [i32::MAX, 0, 0], [2, 1, 1], 0), Err(EntityWhy::Outside));
    assert_eq!(check_paste(&c, [i32::MAX - 1, 0, 0], [1, 1, 1], 0), Err(EntityWhy::Outside));
    assert_eq!(check_paste(&c, [i32::MIN, 0, 0], [1, 1, 1], 0), Err(EntityWhy::Outside));
    assert_eq!(check_paste(&c, [i32::MIN; 3], [64, 64, 64], 3), Err(EntityWhy::Outside));
}

#[test]
fn paste_turn_cell_maps_each_turn_and_mirror_to_its_own_box() {
    let size = [2u8, 3, 4];
    for turn in 0..4u8 {
        for mirror in [false, true] {
            let turned = turn_size(size, turn);
            let mut got: Vec<[u8; 3]> = cells_of(size).into_iter().map(|c| turn_cell(size, c, turn, mirror)).collect();
            // every cell lands in the turned box, and no two land on the same cell
            assert!(got.iter().all(|c| (0..3).all(|i| c[i] < turned[i])), "turn {turn} mirror {mirror}");
            got.sort_unstable();
            got.dedup();
            assert_eq!(got.len(), 24, "turn {turn} mirror {mirror}");
        }
    }
}

#[test]
fn paste_turn_cell_known_cells() {
    let size = [2u8, 3, 4];
    // north (z = 0) becomes east (x = the new width - 1)
    assert_eq!(turn_cell(size, [0, 0, 0], 1, false), [3, 0, 0]);
    assert_eq!(turn_cell(size, [1, 0, 0], 1, false), [3, 0, 1]);
    assert_eq!(turn_cell(size, [0, 2, 3], 1, false), [0, 2, 0]);
    assert_eq!(turn_cell(size, [0, 0, 0], 2, false), [1, 0, 3]);
    assert_eq!(turn_cell(size, [0, 0, 0], 3, false), [0, 0, 1]);
    // a mirror is along x, first
    assert_eq!(turn_cell(size, [0, 0, 0], 0, true), [1, 0, 0]);
    assert_eq!(turn_cell(size, [0, 1, 2], 0, true), [1, 1, 2]);
}

#[test]
fn paste_four_turns_and_two_mirrors_are_the_identity() {
    let size = [2u8, 3, 4];
    for c in cells_of(size) {
        let (mut cell, mut s) = (c, size);
        for _ in 0..4 {
            cell = turn_cell(s, cell, 1, false);
            s = turn_size(s, 1);
        }
        assert_eq!(cell, c);
        assert_eq!(turn_cell(size, turn_cell(size, c, 0, true), 0, true), c);
        assert_eq!(turn_cell(size, c, 4, false), c);
    }
}

#[test]
fn paste_mirror_is_applied_before_the_turn() {
    let size = [2u8, 3, 4];
    for c in cells_of(size) {
        for t in 0..4u8 {
            // the other order: turn by the opposite amount, then mirror in the turned box
            let other = flip_x(turn_size(size, t), turn_cell(size, c, (4 - t) % 4, false));
            assert_eq!(turn_cell(size, c, t, true), other, "cell {c:?} turn {t}");
        }
    }
}

#[test]
fn paste_clip_index_follows_fill_cells_order() {
    let size = [2u8, 3, 4];
    let (min, max) = ([0, 0, 0], [1, 2, 3]);
    let mut seen = 0usize;
    for (i, (cell, _)) in fill_cells(min, max, FillMode::Solid).enumerate() {
        assert_eq!(clip_index(size, cell.map(|v| v as u8)), i);
        seen += 1;
    }
    assert_eq!(seen, 24);
    let mut all: Vec<usize> = cells_of(size).into_iter().map(|c| clip_index(size, c)).collect();
    all.sort_unstable();
    assert_eq!(all, (0..24).collect::<Vec<usize>>());
}
