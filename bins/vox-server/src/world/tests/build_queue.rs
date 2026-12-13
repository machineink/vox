//! The build queue: node builds and box fills share it and take turns a batch at a time. A
//! node's build is answered with `EntityDone`, a fill with `FillDone`, and a finished build is
//! kept for its undo within `KEPT_CELLS_PER_PLAYER`. No socket: jobs are queued directly and
//! `build_step` is run by hand, as the tick runs it.

use crate::world::*;

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-build-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

/// A signed-in player joins on `conn`. The receiver must live as long as the test: a player
/// whose channel is closed is removed.
fn join(s: &mut WorldState, conn: u64, account: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(account), Some([0.5, 3.0, 0.5]), None);
    rx
}

/// A job of `cells` set to `block`, made by `conn`'s player.
fn job(s: &WorldState, conn: u64, id: u32, node: Option<EntityId>, cells: Vec<[i32; 3]>, block: u16) -> BuildJob {
    BuildJob {
        conn,
        id,
        node,
        player: s.players[&conn].id,
        name: s.players[&conn].name.clone(),
        account: s.players[&conn].account,
        blocks: cells.into_iter().map(|c| (c, block)).collect(),
        last_seq: s.seq,
        undo: None,
        changed: Vec::new(),
        left: 0,
        hand: false,
    }
}

/// `n` cells in rows of 128 along x, at z 100 (apart from `cells_b`).
fn cells_a(n: usize) -> Vec<[i32; 3]> {
    (0..n).map(|i| [(i % 128) as i32, (i / 128) as i32 + 1, 100]).collect()
}

/// `n` cells in a row along x, at z 200.
fn cells_b(n: usize) -> Vec<[i32; 3]> {
    (0..n).map(|i| [i as i32, 1, 200]).collect()
}

/// Everything waiting in a player's channel, decoded.
fn drain(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// A kept build of `cells` cells (a fill, or not).
fn kept(n: u32, cells: usize, fill: bool) -> KeptBuild {
    KeptBuild { build: n, changed: (0..cells).map(|i| ([i as i32, 0, 0], 0u16, 1u16)).collect(), fill, hand: false }
}

#[test]
fn build_jobs_take_turns_a_batch_at_a_time() {
    let mut s = open("turns");
    let mut rx_a = join(&mut s, 1, 7);
    let mut rx_b = join(&mut s, 2, 8);
    // A needs three batches; B, queued second, needs one
    s.builds.push_back(job(&s, 1, 11, None, cells_a(2 * BUILD_PER_TICK + 10), 1));
    s.builds.push_back(job(&s, 2, 12, None, cells_b(5), 1));

    s.build_step();
    assert_eq!(s.builds.front().map(|j| j.id), Some(12), "after A's first batch, B is next in turn");
    s.build_step();
    let b_done = drain(&mut rx_b);
    assert!(b_done.iter().any(|m| matches!(m, ToClient::FillDone { id: 12, changed: 5, left: 0, .. })), "B finishes before A");
    assert_eq!(s.builds.len(), 1);
    assert_eq!(s.builds[0].id, 11);
    assert_eq!(s.builds[0].blocks.len(), BUILD_PER_TICK + 10, "A has its last batch left");
    assert!(!drain(&mut rx_a).iter().any(|m| matches!(m, ToClient::FillDone { .. })), "A is not answered yet");

    while !s.builds.is_empty() {
        s.build_step();
    }
    let a_done = drain(&mut rx_a);
    assert!(a_done.iter().any(|m| matches!(m, ToClient::FillDone { id: 11, changed: 8202, left: 0, .. })));
}

#[test]
fn a_node_build_is_answered_with_entity_done_and_kept() {
    let mut s = open("node");
    let mut rx = join(&mut s, 1, 7);
    s.builds.push_back(job(&s, 1, 21, Some(EntityId(9)), cells_b(3), 1));
    s.build_step();
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityDone { id: 21, entity: EntityId(9), .. })));
    assert!(!got.iter().any(|m| matches!(m, ToClient::FillDone { .. })));
    assert!(s.builds.is_empty());
    let kept = &s.players[&1].kept;
    assert_eq!(kept.len(), 1);
    assert!(!kept[0].fill, "a node's build is not kept as a fill");
}

#[test]
fn a_fill_is_answered_with_fill_done_and_its_counts() {
    let mut s = open("fill");
    let mut rx = join(&mut s, 1, 7);
    let mut j = job(&s, 1, 31, None, cells_b(5), 1);
    // as if two cells had been skipped for props in the way (the skip itself is not tested here)
    j.left = 2;
    s.builds.push_back(j);
    s.build_step();
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 31, changed: 5, left: 2, .. })));
    assert!(!got.iter().any(|m| matches!(m, ToClient::EntityDone { .. })));
    let kept = &s.players[&1].kept;
    assert_eq!(kept.len(), 1);
    assert!(kept[0].fill);
    assert_eq!(kept[0].build, 31);
}

#[test]
fn kept_build_cells_are_capped_per_player_but_never_the_newest() {
    let ids = |l: &VecDeque<KeptBuild>| l.iter().map(|k| k.build).collect::<Vec<_>>();
    let mut list = VecDeque::new();
    for n in 1..=3 {
        WorldState::put_kept(&mut list, kept(n, 200_000, true));
    }
    // 600,000 cells is over KEPT_CELLS_PER_PLAYER: the oldest goes
    assert_eq!(ids(&list), vec![2, 3]);
    // one build over the cap on its own is still kept: the newest is never dropped
    WorldState::put_kept(&mut list, kept(4, 600_000, true));
    assert_eq!(ids(&list), vec![4]);
}

/// Runs `build_step` until no job is queued (the tick, without the clock).
fn finish(s: &mut WorldState) {
    for _ in 0..10_000 {
        if s.builds.is_empty() {
            return;
        }
        s.build_step();
    }
    panic!("the queue did not empty");
}

/// A solid box of `block` from `min` to `max`, sent by `conn` as request `id`.
fn fill(s: &mut WorldState, conn: u64, id: u32, min: [i32; 3], max: [i32; 3], block: u16) {
    s.message(conn, ToServer::Fill { id, min, max, block, mode: edit::FillMode::Solid });
}

#[test]
fn fill_an_editors_box_is_applied_and_answered() {
    let mut s = open("fill-editor");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 40, [0, 1, 0], [3, 4, 3], 1);
    finish(&mut s);
    for x in 0..4 {
        for y in 1..5 {
            for z in 0..4 {
                assert_eq!(s.world.get([x, y, z]), 1);
            }
        }
    }
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 40, changed: 64, left: 0, .. })));
}

#[test]
fn fill_that_changes_nothing_still_takes_a_batch_a_tick() {
    let mut s = open("fill-noop");
    s.cfg.editors_all = true;
    let _rx = join(&mut s, 1, 7);
    // clearing 8,192 cells of air: nothing changes, but a tick looks at only one batch
    s.message(1, ToServer::Fill { id: 41, min: [0, 1, 0], max: [15, 32, 15], block: 0, mode: edit::FillMode::Solid });
    assert_eq!(s.builds.len(), 1);
    s.build_step();
    assert_eq!(s.builds.len(), 1, "the second half waits for the next tick");
    s.build_step();
    assert!(s.builds.is_empty());
}

#[test]
fn fill_a_builder_outside_their_plot_is_not_yours() {
    let mut s = open("fill-outside");
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 41, [0, 1, 0], [3, 4, 3], 1);
    assert!(s.builds.is_empty(), "nothing is queued");
    assert_eq!(s.world.get([0, 1, 0]), 0);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 41, why: EntityWhy::NotYours })));
}

#[test]
fn fill_a_builder_fills_inside_their_plot() {
    let mut s = open("fill-builder");
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 42, [0, 1, 0], [3, 4, 3], 1);
    finish(&mut s);
    assert_eq!(s.world.get([3, 4, 3]), 1);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 42, changed: 64, left: 0, .. })));
}

#[test]
fn fill_an_editor_leaves_other_plots_out_and_counts_them() {
    let mut s = open("fill-plots");
    s.cfg.editors_all = true;
    // a plot of someone else's: x 0 and 1 of this box, at z 0 to 3
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 2, z1: 4, builders: vec![99] }];
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 43, [0, 1, 0], [3, 1, 3], 1);
    finish(&mut s);
    assert_eq!(s.world.get([0, 1, 0]), 0, "left as it was");
    assert_eq!(s.world.get([2, 1, 2]), 1);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 43, changed: 8, left: 8, .. })));
}

#[test]
fn fill_replace_touches_only_the_cells_holding_from() {
    let mut s = open("fill-replace");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    s.world.edit([1, 1, 1], 2).unwrap();
    s.world.edit([2, 1, 2], 2).unwrap();
    s.world.edit([0, 1, 0], 1).unwrap();
    s.message(1, ToServer::Fill { id: 44, min: [0, 1, 0], max: [3, 1, 3], block: 1, mode: edit::FillMode::Replace { from: 2 } });
    finish(&mut s);
    assert_eq!(s.world.get([1, 1, 1]), 1);
    assert_eq!(s.world.get([2, 1, 2]), 1);
    assert_eq!(s.world.get([3, 1, 3]), 0, "air is not stone: left alone");
    assert_eq!(s.world.get([0, 1, 0]), 1);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 44, changed: 2, left: 0, .. })));
}

#[test]
fn fill_outside_the_view_is_too_far() {
    let mut s = open("fill-view");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    s.message(1, ToServer::View(wire::View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 }));
    fill(&mut s, 1, 50, [0, 1, 0], [3, 4, 3], 1);
    finish(&mut s);
    // chunk 9 along x: 300 blocks is 9 chunks of 32 out, past a radius of 2
    fill(&mut s, 1, 51, [300, 1, 300], [303, 4, 303], 1);
    assert!(s.builds.is_empty());
    assert_eq!(s.world.get([300, 1, 300]), 0);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 50, changed: 64, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 51, why: EntityWhy::TooFar })));
}

/// An objective at `x` (blocks) on the ground, for an entity edit's position.
fn goal_at(x: f32) -> Component {
    Component::Objective(vox_core::entity::Objective { name: "goal".into(), at: [x, 3.0, 0.5], radius: 1.0 })
}

#[test]
fn entity_edits_are_checked_by_the_streamed_view() {
    let mut s = open("entity-view");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    let mut rx_far = join(&mut s, 2, 8);
    // a view of chunks within 2 of the origin (32 blocks each); the body stands at x 0.5
    s.message(1, ToServer::View(wire::View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 }));
    // 80 blocks (20 m) along x: chunk 2, in the view, so placing it is in reach
    s.message(1, ToServer::Put { id: 70, entity: None, expect: None, component: goal_at(80.5) });
    let got = drain(&mut rx);
    let (entity, seq) = got
        .iter()
        .find_map(|m| match m {
            ToClient::EntityDone { id: 70, entity, seq } => Some((*entity, *seq)),
            _ => None,
        })
        .expect("a goal in view is placed");
    // moving it within the view is in reach too
    s.message(1, ToServer::Put { id: 71, entity: Some(entity), expect: Some(seq), component: goal_at(40.5) });
    let moved = drain(&mut rx);
    let seq = moved
        .iter()
        .find_map(|m| match m {
            ToClient::EntityDone { id: 71, seq, .. } => Some(*seq),
            _ => None,
        })
        .expect("a goal moved within the view is accepted");
    // chunk 9 along x (300 blocks) is past the view: a move there is too far
    s.message(1, ToServer::Put { id: 72, entity: Some(entity), expect: Some(seq), component: goal_at(300.5) });
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 72, why: EntityWhy::TooFar })));
    // a player who has sent no view keeps the 8 m reach: 20 m away is too far for them
    s.message(2, ToServer::Put { id: 73, entity: None, expect: None, component: goal_at(80.5) });
    assert!(drain(&mut rx_far).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 73, why: EntityWhy::TooFar })));
}

/// Placed agents are capped at 64 a zone and 256 a world (the agent changed is not counted),
/// and under protocol 18 they are sent like any entity: every player in view gets them, and
/// a newcomer too.
#[test]
fn agents_are_capped_and_sent() {
    let mut s = open("entity-agents");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    let mut rx_other = join(&mut s, 2, 8);
    s.message(1, ToServer::View(wire::View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 }));
    let agent = |x: f32, z: f32| Component::Agent(vox_core::agent::Agent { def: "villager".into(), home: [x, 3.0, z], leash_m: 2.0, params: "{}".into() });
    let done = |got: &[ToClient], id: u32| got.iter().find_map(|m| match m {
        ToClient::EntityDone { id: i, entity, seq } if *i == id => Some((*entity, *seq)),
        _ => None,
    });
    let sent_agent = |got: &[ToClient]| got.iter().any(|m| matches!(m, ToClient::Entities(b) if b.iter().any(|c| matches!(c.component, Some(Component::Agent(_))))));
    s.message(1, ToServer::Put { id: 1, entity: None, expect: None, component: agent(4.5, 0.5) });
    let got = drain(&mut rx);
    let (first, seq) = done(&got, 1).expect("the first agent is placed");
    assert!(sent_agent(&got) && sent_agent(&drain(&mut rx_other)), "an agent was not sent to the players in view");
    // a newcomer is sent it too
    let mut rx_new = join(&mut s, 3, 9);
    assert!(sent_agent(&drain(&mut rx_new)), "a newcomer was not sent the agent");
    // 63 more in the same zone: the zone is full, but the first may still move within it
    for i in 0..63 {
        s.entities.put(1, 0, "p".into(), None, None, agent(8.5 + i as f32, 8.5)).unwrap();
    }
    s.message(1, ToServer::Put { id: 2, entity: None, expect: None, component: agent(5.5, 0.5) });
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 2, why: EntityWhy::TooMany })));
    s.message(1, ToServer::Put { id: 3, entity: Some(first), expect: Some(seq), component: agent(6.5, 0.5) });
    assert!(done(&drain(&mut rx), 3).is_some(), "the agent itself is not counted against the cap");
    // the world: 256 in all, the rest in zones far off
    for i in 0..(crate::agents::MAX_PLACED - crate::agents::MAX_PLACED_ZONE) {
        s.entities.put(1, 0, "p".into(), None, None, agent(1000.5 + 600.0 * (i / 60) as f32, 1000.5 + i as f32)).unwrap();
    }
    // room in the player's zone (another zone would be past reach) but none in the world: one
    // from the first zone goes and one far off comes, so only the world's cap refuses
    let one = s.entities.map.iter().find(|(id, (_, c))| **id != first && matches!(c, Component::Agent(a) if a.home[2] == 8.5)).map(|(id, _)| *id).unwrap();
    s.entities.remove(1, 0, "p".into(), None, one);
    s.entities.put(1, 0, "p".into(), None, None, agent(5000.5, 5000.5)).unwrap();
    s.message(1, ToServer::Put { id: 4, entity: None, expect: None, component: agent(5.5, 0.5) });
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 4, why: EntityWhy::TooMany })));
    s.entities.remove(1, 0, "p".into(), None, first);
    s.message(1, ToServer::Put { id: 5, entity: None, expect: None, component: agent(5.5, 0.5) });
    assert!(done(&drain(&mut rx), 5).is_some(), "under both caps again");
}

#[test]
fn a_builders_wide_view_does_not_widen_their_rights() {
    // no directory and not --editors-all: everyone is a builder
    let mut s = open("entity-view-builder");
    let mut rx = join(&mut s, 1, 7);
    s.message(1, ToServer::View(wire::View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 }));
    // in view, 20 m away, but an objective is an editor's to place: the view gives no rights
    s.message(1, ToServer::Put { id: 74, entity: None, expect: None, component: goal_at(80.5) });
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 74, why: EntityWhy::NotYours })));
}

#[test]
fn fill_past_the_cell_bucket_is_too_fast() {
    let mut s = open("fill-rate");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    // a full-size fill (64 cubed) takes the whole burst; a second one has nothing left
    let now = s.started.elapsed().as_secs_f64();
    assert!(s.players.get_mut(&1).unwrap().fill_cells.take_n(now, MAX_FILL_CELLS as f32));
    s.message(1, ToServer::Fill { id: 60, min: [0, 1, 0], max: [63, 64, 63], block: 1, mode: edit::FillMode::Solid });
    assert!(s.builds.is_empty());
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 60, why: EntityWhy::TooFast })));
}

#[test]
fn fill_a_second_one_at_a_time_is_unavailable() {
    let mut s = open("fill-busy");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    s.builds.push_back(job(&s, 1, 61, None, cells_b(100), 1));
    fill(&mut s, 1, 62, [0, 1, 0], [3, 4, 3], 1);
    assert_eq!(s.builds.len(), 1);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 62, why: EntityWhy::Unavailable })));
}

#[test]
fn fill_a_small_fill_is_applied_before_a_big_one_finishes() {
    let mut s = open("fill-small");
    s.cfg.editors_all = true;
    let _rx_a = join(&mut s, 1, 7);
    let mut rx_b = join(&mut s, 2, 8);
    s.builds.push_back(job(&s, 1, 51, None, cells_a(100_000), 1));
    fill(&mut s, 2, 60, [2, 1, 2], [2, 1, 2], 1);
    assert_eq!(s.world.get([2, 1, 2]), 1, "applied at once");
    let got = drain(&mut rx_b);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 60, changed: 1, left: 0, .. })));
    assert_eq!(s.builds.len(), 1, "the big job is still queued");
    assert_eq!(s.builds[0].id, 51);
    assert_eq!(s.builds[0].blocks.len(), 100_000);
}

#[test]
fn fill_an_undo_puts_back_only_the_cells_still_as_filled() {
    let mut s = open("fill-undo");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 40, [0, 1, 0], [1, 2, 1], 1);
    finish(&mut s);
    // someone changes one cell since: the undo leaves it
    s.world.edit([0, 1, 0], 2).unwrap();
    s.message(1, ToServer::Unbuild { id: 70, build: 40 });
    finish(&mut s);
    assert_eq!(s.world.get([0, 1, 0]), 2, "left as it was");
    assert_eq!(s.world.get([1, 2, 1]), 0, "put back to air");
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 40, changed: 8, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 70, changed: 7, left: 1, .. })));
}

/// The `Rights` messages in a player's channel, as (editor, plots), in order.
fn rights_sent(rx: &mut mpsc::Receiver<Message>) -> Vec<(bool, Vec<wire::PlotRect>)> {
    drain(rx)
        .into_iter()
        .filter_map(|m| match m {
            ToClient::Rights { editor, plots } => Some((editor, plots)),
            _ => None,
        })
        .collect()
}

#[test]
fn rights_make_a_guest_an_editor_on_an_editors_all_world() {
    let mut s = open("rights-editors-all");
    s.cfg.editors_all = true;
    let (tx, mut rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Guest".into(), vec![], None, Some([0.5, 3.0, 0.5]), None);
    assert_eq!(rights_sent(&mut rx), vec![(true, vec![])]);
}

#[test]
fn rights_mark_the_plots_a_player_builds_in() {
    let mut s = open("rights-mine");
    s.plots = vec![
        Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] },
        Plot { x0: 20, z0: 0, x1: 30, z1: 10, builders: vec![8] },
    ];
    // no directory here: a signed-in account is a builder, so not an editor
    let mut rx = join(&mut s, 1, 7);
    assert_eq!(
        rights_sent(&mut rx),
        vec![(
            false,
            vec![
                wire::PlotRect { x0: 0, z0: 0, x1: 10, z1: 10, mine: true },
                wire::PlotRect { x0: 20, z0: 0, x1: 30, z1: 10, mine: false },
            ],
        )]
    );
}

#[test]
fn rights_are_sent_again_only_when_a_plot_change_alters_them() {
    let mut s = open("rights-rules");
    let plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
    s.set_plots(plots.clone());
    let mut rx = join(&mut s, 1, 7);
    assert_eq!(rights_sent(&mut rx).len(), 1);
    s.set_plots(plots);
    assert!(rights_sent(&mut rx).is_empty(), "the same plots change nothing");
    s.set_plots(vec![Plot { x0: 0, z0: 0, x1: 12, z1: 10, builders: vec![7] }]);
    let sent = rights_sent(&mut rx);
    assert_eq!(sent.len(), 1, "different plots send new rights");
    assert_eq!(sent[0].1[0].x1, 12);
}

#[test]
fn a_fill_waits_for_the_directory_answer_then_applies() {
    let mut s = open("fill-held");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, 7);
    while asks.try_recv().is_ok() {}
    // the kept answer has run out: the fill is held while the directory is asked again
    s.editor_cache.clear();
    fill(&mut s, 1, 50, [0, 1, 0], [1, 1, 1], 1);
    assert!(asks.try_recv().is_ok(), "the directory is asked");
    let held = drain(&mut rx);
    assert!(!held.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 50, .. } | ToClient::FillDone { id: 50, .. })));
    // a second fill while one is held is refused, and the directory is not asked again
    fill(&mut s, 1, 51, [0, 1, 0], [1, 1, 1], 1);
    assert!(asks.try_recv().is_err(), "no second ask");
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 51, why: EntityWhy::Unavailable })));
    s.editor_answer(1, 7, Some(true));
    finish(&mut s);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 50, changed: 4, .. })));
}

#[test]
fn a_held_fill_is_refused_when_the_directory_does_not_answer() {
    let mut s = open("fill-held-none");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, 7);
    while asks.try_recv().is_ok() {}
    s.editor_cache.clear();
    fill(&mut s, 1, 52, [0, 1, 0], [1, 1, 1], 1);
    s.editor_answer(1, 7, None);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::EntityRefused { id: 52, why: EntityWhy::Unavailable })));
    assert!(s.builds.is_empty());
}

#[test]
fn rights_follow_the_directory_answer() {
    let mut s = open("rights-answer");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, 7);
    // the role is not known yet, so the join asked the directory
    let ask = asks.try_recv().unwrap();
    assert_eq!((ask.conn, ask.account), (1, 7));
    assert_eq!(rights_sent(&mut rx), vec![(false, vec![])]);
    s.editor_answer(1, 7, Some(true));
    assert_eq!(rights_sent(&mut rx), vec![(true, vec![])]);
    // the kept answer runs out, then the plots change: still an editor, as last said
    s.editor_cache.clear();
    s.set_plots(vec![Plot { x0: 0, z0: 0, x1: 4, z1: 4, builders: vec![] }]);
    let sent = rights_sent(&mut rx);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].0, "the plots changing does not take the editor's rights away");
}

#[test]
fn fill_a_builder_drags_a_row_by_hand_outside_their_plots() {
    let mut s = open("fill-hand");
    // someone else's plot covers x 6 to 7 of the row
    s.plots = vec![Plot { x0: 6, z0: 0, x1: 8, z1: 2, builders: vec![99] }];
    let mut rx = join(&mut s, 1, 7);
    // a row on the floor, one thick, within twice the hand's reach of [0.5, 3, 0.5]
    fill(&mut s, 1, 70, [0, 1, 0], [11, 1, 0], 1);
    finish(&mut s);
    assert_eq!(s.world.get([0, 1, 0]), 1);
    assert_eq!(s.world.get([11, 1, 0]), 1);
    assert_eq!(s.world.get([6, 1, 0]), 0, "a claimed plot is left out, as an edit there is refused");
    // a dragged break clears the same row
    fill(&mut s, 1, 71, [0, 1, 0], [3, 1, 0], 0);
    finish(&mut s);
    assert_eq!(s.world.get([2, 1, 0]), 0);
    // past the reach the row is refused
    fill(&mut s, 1, 72, [100, 1, 0], [110, 1, 0], 1);
    assert!(s.builds.is_empty());
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 70, changed: 10, left: 2, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 71, changed: 4, left: 0, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 72, why: EntityWhy::NotYours })));
}

#[test]
fn fill_a_builder_undoes_their_hand_fill_but_no_other_build() {
    let mut s = open("fill-hand-undo");
    let mut rx = join(&mut s, 1, 7);
    fill(&mut s, 1, 80, [0, 1, 0], [5, 1, 0], 1);
    finish(&mut s);
    assert_eq!(s.world.get([3, 1, 0]), 1);
    s.message(1, ToServer::Unbuild { id: 81, build: 80 });
    finish(&mut s);
    assert_eq!(s.world.get([3, 1, 0]), 0, "the row is taken back");
    // a kept build that was not by hand stays the editors' to undo
    s.players.get_mut(&1).unwrap().kept.push_back(kept(82, 3, true));
    s.message(1, ToServer::Unbuild { id: 83, build: 82 });
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 81, changed: 6, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 83, why: EntityWhy::NotYours })));
}

/// A stamp of the stock blueprint `name` with `slots`, sent by `conn` as request `id`.
fn stamp(s: &mut WorldState, conn: u64, id: u32, name: &str, at: [i32; 3], slots: Vec<u16>) {
    stamp_n(s, conn, id, name, at, slots, 1);
}

/// As [`stamp`], `copies` side by side.
fn stamp_n(s: &mut WorldState, conn: u64, id: u32, name: &str, at: [i32; 3], slots: Vec<u16>, copies: u8) {
    s.message(conn, ToServer::Stamp { id, blueprint: name.into(), at, turn: 0, mirror: false, slots, copies });
}

#[test]
fn stamp_a_wall_stretches_to_copies_side_by_side_but_a_column_does_not() {
    let mut s = open("stamp-stretch");
    let mut rx = join(&mut s, 1, 7);
    // three walls of 8: x 2 to 25
    stamp_n(&mut s, 1, 96, "wall", [2, 1, 2], vec![2], 3);
    finish(&mut s);
    assert_eq!((s.world.get([25, 10, 2]), s.world.get([26, 1, 2])), (2, 0));
    // nine walls would be 72 across; a column does not stretch; none is nothing
    stamp_n(&mut s, 1, 97, "wall", [2, 1, 4], vec![2], 9);
    stamp_n(&mut s, 1, 98, "column_square", [2, 1, 4], vec![2, 2], 2);
    stamp_n(&mut s, 1, 99, "wall", [2, 1, 4], vec![2], 0);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 96, changed: 240, .. })));
    for id in [97, 98, 99] {
        assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: i, why: EntityWhy::Invalid } if *i == id)), "{id}");
    }
}

#[test]
fn stamp_a_builder_stamps_a_wall_in_reach_and_undoes_it() {
    let mut s = open("stamp");
    let mut rx = join(&mut s, 1, 7);
    // the stock wall: 8 across, 10 up, 1 deep, one slot
    stamp(&mut s, 1, 90, "wall", [2, 1, 2], vec![2]);
    finish(&mut s);
    assert_eq!(s.world.get([2, 1, 2]), 2);
    assert_eq!(s.world.get([9, 10, 2]), 2);
    s.message(1, ToServer::Unbuild { id: 91, build: 90 });
    finish(&mut s);
    assert_eq!(s.world.get([9, 10, 2]), 0, "a stamp by hand is the builder's to undo");
    // an unknown blueprint, a slot of air, a slot short, and one out of reach
    stamp(&mut s, 1, 92, "no_such", [2, 1, 2], vec![2]);
    stamp(&mut s, 1, 93, "wall", [2, 1, 2], vec![0]);
    stamp(&mut s, 1, 94, "wall_window", [2, 1, 2], vec![2]);
    stamp(&mut s, 1, 95, "wall", [100, 1, 2], vec![2]);
    assert!(s.builds.is_empty());
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 90, changed: 80, left: 0, .. })));
    for (id, why) in [(92, EntityWhy::Invalid), (93, EntityWhy::Invalid), (94, EntityWhy::Invalid), (95, EntityWhy::NotYours)] {
        assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: i, why: w } if *i == id && *w == why)), "{id}");
    }
}
