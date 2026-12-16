//! Copy (`ToServer::Copy`, docs/design/copy-paste.md, section 3): what is read into the clipboard,
//! who may copy, the limits, and that a clipboard belongs to its connection and is gone when it
//! leaves. No socket: messages go to `WorldState::message` and the answers are read from the
//! player's channel.

use crate::world::*;

fn open(name: &str) -> WorldState {
    open_with(name, &["grass", "stone"])
}

/// A world of its own with `palette` (block ids are the names' places, from 1).
fn open_with(name: &str, palette: &[&str]) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-copy-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), palette.iter().map(|n| n.to_string()).collect());
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

/// Joins `conn` standing at `at`: signed in as `account`, or a guest when None. The receiver must
/// live as long as the test: a player whose channel is closed is removed.
fn join(s: &mut WorldState, conn: u64, account: Option<u64>, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], account, Some(at), None);
    rx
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

fn copy(s: &mut WorldState, conn: u64, id: u32, a: [i32; 3], b: [i32; 3]) {
    s.message(conn, ToServer::Copy { id, min: a, max: b });
}

/// Sets every cell of the box from `min` to `max` to `block`, as the world's own edit (no job, no rights).
fn lay(s: &mut WorldState, min: [i32; 3], max: [i32; 3], block: u16) {
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                s.world.edit([x, y, z], block).unwrap();
            }
        }
    }
}

/// The copy refused under `id`, with `why`, is among what `rx` holds.
fn refused(got: &[ToClient], id: u32, why: EntityWhy) -> bool {
    got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: i, why: w } if *i == id && *w == why))
}

#[test]
fn a_copy_answers_with_its_size_and_solid_count_and_fills_the_clipboard() {
    let mut s = open("answer");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    s.world.edit([1, 2, 2], 0).unwrap();
    // corners in any order: the box is the same
    copy(&mut s, 1, 5, [1, 2, 2], [0, 1, 0]);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, size: [2, 2, 3], solid: 11 })), "{got:?}");
    let clip = s.players[&1].clipboard.as_ref().expect("a clipboard");
    assert_eq!(clip.size, [2, 2, 3]);
    assert_eq!(clip.cells.len(), 12);
    // the cell at the far corner is the one left as air, at its place in clip_index order (11)
    assert_eq!(clip.cells[11], 0);
    assert_eq!(clip.cells.iter().filter(|&&b| b == 1).count(), 11);
}

#[test]
fn a_second_copy_replaces_the_clipboard() {
    let mut s = open("replace");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    copy(&mut s, 1, 5, [0, 1, 0], [1, 2, 2]);
    copy(&mut s, 1, 6, [0, 1, 0], [0, 1, 0]);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::CopyDone { id: 6, size: [1, 1, 1], solid: 1 })), "{got:?}");
    assert_eq!(s.players[&1].clipboard.as_ref().map(|c| c.size), Some([1, 1, 1]));
}

#[test]
fn an_editor_copies_a_foreign_plot_and_anywhere() {
    let mut s = open("editor-copy");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    while asks.try_recv().is_ok() {}
    s.editor_answer(1, 7, Some(true));
    s.set_plots(vec![Plot { x0: 0, z0: 0, x1: 4, z1: 4, builders: vec![9] }]);
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    copy(&mut s, 1, 5, [0, 1, 0], [1, 2, 2]);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, .. })));
}

#[test]
fn a_builder_copies_open_ground_and_their_own_plot_but_not_a_foreign_one() {
    let mut s = open("builder-copy");
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    s.set_plots(vec![Plot { x0: 0, z0: 0, x1: 4, z1: 4, builders: vec![9] }, Plot { x0: 10, z0: 0, x1: 14, z1: 4, builders: vec![7] }]);
    // open ground: x -3 and -2 are in no plot
    lay(&mut s, [-3, 1, 0], [-2, 2, 2], 1);
    copy(&mut s, 1, 5, [-3, 1, 0], [-2, 2, 2]);
    // the foreign plot, x 0 and 1: refused, and the clipboard stays as it was
    copy(&mut s, 1, 6, [0, 1, 0], [1, 2, 2]);
    // the builder's own plot, x 10 and 11
    lay(&mut s, [10, 1, 0], [11, 2, 2], 1);
    copy(&mut s, 1, 7, [10, 1, 0], [11, 2, 2]);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, size: [2, 2, 3], solid: 12 })), "{got:?}");
    assert!(refused(&got, 6, EntityWhy::NotYours), "{got:?}");
    assert!(got.iter().any(|m| matches!(m, ToClient::CopyDone { id: 7, size: [2, 2, 3], solid: 12 })), "{got:?}");
    assert_eq!(s.players[&1].clipboard.as_ref().map(|c| c.size), Some([2, 2, 3]));
}

#[test]
fn a_guest_may_not_copy() {
    let mut s = open("guest-copy");
    let mut rx = join(&mut s, 1, None, [0.5, 3.0, 0.5]);
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    copy(&mut s, 1, 5, [0, 1, 0], [1, 2, 2]);
    assert!(refused(&drain(&mut rx), 5, EntityWhy::NotYours));
    assert!(s.players[&1].clipboard.is_none());
}

#[test]
fn a_side_of_65_is_too_big() {
    let mut s = open("too-big");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy(&mut s, 1, 5, [0, 0, 0], [64, 0, 0]);
    assert!(refused(&drain(&mut rx), 5, EntityWhy::TooBig));
    assert!(s.players[&1].clipboard.is_none());
}

#[test]
fn a_copy_over_the_cell_bucket_is_too_fast() {
    let mut s = open("bucket");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [32.5, 3.0, 32.5]);
    copy(&mut s, 1, 5, [0, 0, 0], [63, 63, 63]);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, size: [64, 64, 64], solid: 0 })));
    // the burst is spent: a second full box in the same instant is over the rate
    copy(&mut s, 1, 6, [0, 0, 0], [63, 63, 63]);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::TooFast));
}

#[test]
fn a_copy_while_the_accounts_job_runs_is_unavailable() {
    let mut s = open("job");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    // a big fill is queued (more than one batch), so its job runs over the next ticks
    s.message(1, ToServer::Fill { id: 40, min: [0, 1, 0], max: [63, 63, 63], block: 1, mode: edit::FillMode::Solid });
    assert!(!s.builds.is_empty(), "the fill is queued");
    copy(&mut s, 1, 41, [0, 1, 0], [1, 2, 2]);
    assert!(refused(&drain(&mut rx), 41, EntityWhy::Unavailable));
}

#[test]
fn a_held_copy_is_judged_when_the_directory_answers() {
    let mut s = open("held");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    while asks.try_recv().is_ok() {}
    // the kept answer has run out: the copy is held while the directory is asked again
    s.editor_cache.clear();
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    copy(&mut s, 1, 60, [0, 1, 0], [1, 2, 2]);
    assert!(asks.try_recv().is_ok(), "the directory is asked");
    let held = drain(&mut rx);
    assert!(!held.iter().any(|m| matches!(m, ToClient::CopyDone { .. } | ToClient::EntityRefused { .. })), "{held:?}");
    assert!(s.players[&1].clipboard.is_none());
    // a builder (not an editor) is judged when the answer comes: open ground is theirs to copy
    s.editor_answer(1, 7, Some(false));
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::CopyDone { id: 60, size: [2, 2, 3], solid: 12 })));
    assert_eq!(s.players[&1].clipboard.as_ref().map(|c| c.size), Some([2, 2, 3]));
}

#[test]
fn a_held_copy_the_directory_does_not_answer_is_refused() {
    let mut s = open("held-none");
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    while asks.try_recv().is_ok() {}
    s.editor_cache.clear();
    copy(&mut s, 1, 61, [0, 1, 0], [1, 2, 2]);
    s.editor_answer(1, 7, None);
    assert!(refused(&drain(&mut rx), 61, EntityWhy::Unavailable));
    assert!(s.players[&1].clipboard.is_none());
}

#[test]
fn the_clipboard_is_gone_when_the_connection_leaves() {
    let mut s = open("leave");
    s.cfg.editors_all = true;
    let _rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    lay(&mut s, [0, 1, 0], [1, 2, 2], 1);
    copy(&mut s, 1, 5, [0, 1, 0], [1, 2, 2]);
    assert!(s.players[&1].clipboard.is_some());
    s.leave(1);
    assert!(!s.players.contains_key(&1));
    let _rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    assert!(s.players[&1].clipboard.is_none());
}

#[test]
fn a_full_box_copy_is_timed() {
    // no time bound: a slow machine must not fail it. The time is printed for the design note.
    let mut s = open("timed");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [32.5, 3.0, 32.5]);
    lay(&mut s, [0, 0, 0], [63, 31, 63], 2);
    let started = Instant::now();
    copy(&mut s, 1, 5, [0, 0, 0], [63, 63, 63]);
    let took = started.elapsed();
    eprintln!("copy-paste: a 64 x 64 x 64 copy took {took:?} (sim tick {} ms)", sim::TICK_MS);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, size: [64, 64, 64], solid: 131_072 })));
}

/// Runs the queued builds to the end (a fill or paste bigger than one batch is queued).
fn finish(s: &mut WorldState) {
    for _ in 0..10_000 {
        if s.builds.is_empty() {
            return;
        }
        s.build_step();
    }
    panic!("the queue did not empty");
}

fn paste(s: &mut WorldState, conn: u64, id: u32, at: [i32; 3], turn: u8, mirror: bool, air: bool) {
    s.message(conn, ToServer::Paste { id, at, turn, mirror, air });
}

/// Lays the 2 x 2 x 3 box from (0, 1, 0) with one air cell at (1, 2, 2), and copies it as `conn`.
fn copy_small_box(s: &mut WorldState, conn: u64, id: u32) {
    lay(s, [0, 1, 0], [1, 2, 2], 1);
    s.world.edit([1, 2, 2], 0).unwrap();
    copy(s, conn, id, [0, 1, 0], [1, 2, 2]);
}

#[test]
fn paste_applies_a_copy_and_answers_fill_done_with_the_count() {
    let mut s = open("paste-apply");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    // the target box is at z 3 to 5, beside the source: one turn 0 paste, air left out
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 11, left: 0, .. })), "{got:?}");
    assert_eq!(s.world.get([0, 1, 3]), 1);
    assert_eq!(s.world.get([1, 2, 5]), 0, "the clipboard's air cell is left alone");
    assert_eq!(s.world.get([1, 1, 5]), 1);
}

#[test]
fn paste_turned_a_quarter_moves_the_cells_as_the_cell_map_says() {
    let mut s = open("paste-turn");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    // a quarter turn: the 2 x 3 box becomes 3 x 2, and (x, z) -> (sz - 1 - z, x), so the source's
    // (0, 1, 2) lands at (0, 1, 0) of the turned box
    paste(&mut s, 1, 6, [0, 1, 3], 1, false, false);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 11, .. })));
    assert_eq!(s.world.get([0, 1, 3]), 1);
    assert_eq!(s.world.get([2, 1, 4]), 1);
}

#[test]
fn paste_with_no_clipboard_is_changed() {
    let mut s = open("paste-none");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::Changed));
}

#[test]
fn paste_with_a_turn_over_three_is_invalid() {
    let mut s = open("paste-turn4");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    paste(&mut s, 1, 6, [0, 1, 3], 4, false, false);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::Invalid));
    assert_eq!(s.world.get([0, 1, 3]), 0, "a refused paste writes nothing");
}

#[test]
fn paste_keeps_target_cells_under_clipboard_air_unless_air_is_on() {
    let mut s = open("paste-air");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    // the target's (1, 2, 5) is stone, under the clipboard's air at (1, 2, 2)
    lay(&mut s, [1, 2, 5], [1, 2, 5], 2);
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, .. })));
    assert_eq!(s.world.get([1, 2, 5]), 2, "air: false leaves it");
    paste(&mut s, 1, 7, [0, 1, 3], 0, false, true);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 7, .. })));
    assert_eq!(s.world.get([1, 2, 5]), 0, "air: true clears it");
}

#[test]
fn a_builder_may_not_paste_on_open_ground() {
    let mut s = open("paste-open");
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    s.set_plots(vec![Plot { x0: 2, z0: 0, x1: 6, z1: 4, builders: vec![7] }]);
    // the source is open ground (x -3 and -2 are in no plot)
    lay(&mut s, [-3, 1, 0], [-2, 2, 2], 1);
    copy(&mut s, 1, 5, [-3, 1, 0], [-2, 2, 2]);
    drain(&mut rx);
    paste(&mut s, 1, 6, [-3, 1, 3], 0, false, false);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::NotYours));
    assert_eq!(s.world.get([-3, 1, 3]), 0);
}

#[test]
fn a_builder_pastes_inside_their_own_plot() {
    let mut s = open("paste-plot");
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    s.set_plots(vec![Plot { x0: 2, z0: 0, x1: 6, z1: 4, builders: vec![7] }]);
    // the source is inside the builder's plot (x 2 and 3), and so is the target (x 4 and 5)
    lay(&mut s, [2, 1, 0], [3, 2, 2], 1);
    copy(&mut s, 1, 5, [2, 1, 0], [3, 2, 2]);
    drain(&mut rx);
    paste(&mut s, 1, 6, [4, 1, 0], 0, false, false);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 12, left: 0, .. })), "{got:?}");
    assert_eq!(s.world.get([5, 2, 2]), 1);
}

/// Stairs: ids 3 to 6 are the north, east, south and west stairs (bottom half).
const STAIRS: [&str; 6] = ["stone", "planks", "planks_stairs_n_bottom", "planks_stairs_e_bottom", "planks_stairs_s_bottom", "planks_stairs_w_bottom"];

#[test]
fn paste_turns_and_mirrors_a_stair_as_the_cell_map_says() {
    let mut s = open_with("paste-stair", &STAIRS);
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    s.world.edit([0, 1, 0], 3).unwrap();
    copy(&mut s, 1, 5, [0, 1, 0], [0, 1, 0]);
    drain(&mut rx);
    // a north stair turned once is the east one
    paste(&mut s, 1, 6, [4, 1, 0], 1, false, false);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 1, left: 0, .. })));
    assert_eq!(s.world.get([4, 1, 0]), 4);
    // an east stair mirrored is the west one
    s.world.edit([0, 1, 0], 4).unwrap();
    copy(&mut s, 1, 7, [0, 1, 0], [0, 1, 0]);
    paste(&mut s, 1, 8, [8, 1, 0], 0, true, false);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 8, changed: 1, left: 0, .. })));
    assert_eq!(s.world.get([8, 1, 0]), 6);
}

#[test]
fn paste_turn_without_the_turned_twin_keeps_the_id_and_goes_ahead() {
    // the palette has the north stair and its base, but not the east stair the turn asks for, so
    // the stair is a variant that cannot turn: it keeps id 3 and is counted as unturned
    let mut s = open_with("paste-stair-missing", &["stone", "planks", "planks_stairs_n_bottom"]);
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    s.world.edit([0, 1, 0], 3).unwrap();
    copy(&mut s, 1, 5, [0, 1, 0], [0, 1, 0]);
    drain(&mut rx);
    let (_, unturned) = s.turned_ids(&BTreeSet::from([3u16]), 1, false);
    assert_eq!(unturned, 1, "the north stair's east twin is not in this palette");
    paste(&mut s, 1, 6, [4, 1, 0], 1, false, false);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 1, left: 0, .. })));
    assert_eq!(s.world.get([4, 1, 0]), 3);
}

#[test]
fn paste_an_editor_skips_a_foreign_plot_and_counts_it_as_left() {
    let mut s = open("paste-foreign");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    // builder 9's plot holds x 0 to 3 and z 0 to 3: the paste's z 3 row lands in it
    s.set_plots(vec![Plot { x0: 0, z0: 0, x1: 4, z1: 4, builders: vec![9] }]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    // the 4 solid cells at z 3 are left; the other 7 solid cells are written
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 7, left: 4, .. })), "{got:?}");
    assert_eq!(s.world.get([0, 1, 3]), 0, "a foreign plot's cell is not written");
    assert_eq!(s.world.get([0, 1, 4]), 1);
}

#[test]
fn paste_undo_puts_back_only_the_cells_still_as_pasted() {
    let mut s = open("paste-undo");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    finish(&mut s);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 11, .. })));
    // someone changes one pasted cell since: the undo leaves it
    s.world.edit([0, 1, 3], 2).unwrap();
    s.message(1, ToServer::Unbuild { id: 70, build: 6 });
    finish(&mut s);
    assert_eq!(s.world.get([0, 1, 3]), 2, "left as it was");
    assert_eq!(s.world.get([1, 1, 5]), 0, "put back to air");
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 70, changed: 10, left: 1, .. })));
}

#[test]
fn paste_over_the_cell_bucket_is_too_fast() {
    let mut s = open("paste-bucket");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [32.5, 3.0, 32.5]);
    // a full-size copy takes the whole burst; a paste with air writes the whole box, so it is over
    copy(&mut s, 1, 5, [0, 0, 0], [63, 63, 63]);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::CopyDone { id: 5, size: [64, 64, 64], .. })));
    paste(&mut s, 1, 6, [0, 0, 0], 0, false, true);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::TooFast));
}

#[test]
fn a_copy_that_would_overdraw_the_cell_bucket_after_a_paste_is_too_fast() {
    let mut s = open("paste-overdraw");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [32.5, 3.0, 32.5]);
    // a half-size air copy and an air paste of it spend 131,072 cells of the burst
    copy(&mut s, 1, 5, [0, 0, 0], [63, 31, 63]);
    drain(&mut rx);
    paste(&mut s, 1, 6, [0, 0, 0], 0, false, true);
    finish(&mut s);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 0, .. })));
    // a full box needs the other half and more: over the rate, though the bucket was full
    copy(&mut s, 1, 7, [0, 0, 0], [63, 63, 63]);
    assert!(refused(&drain(&mut rx), 7, EntityWhy::TooFast));
}

/// A world where account 7's rights are asked of a directory channel. The small box is copied as
/// `5` (the answer is kept), then the kept answer is cleared and a paste `6` is held at (0, 1, 3).
fn held_paste(name: &str) -> (WorldState, mpsc::Receiver<Message>) {
    let mut s = open(name);
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    while asks.try_recv().is_ok() {}
    s.editor_answer(1, 7, Some(true));
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    s.editor_cache.clear();
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    assert!(asks.try_recv().is_ok(), "the directory is asked");
    assert!(!drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { .. } | ToClient::EntityRefused { .. })));
    (s, rx)
}

#[test]
fn a_held_paste_is_judged_when_the_directory_answers() {
    let (mut s, mut rx) = held_paste("paste-held");
    // one held edit at a time: a copy sent meanwhile is refused, so the clipboard cannot change
    // while the paste waits. Clipboard B is then put on the connection directly, so the answer
    // shows the paste wrote clipboard A (held) and not the live one (B).
    copy(&mut s, 1, 7, [5, 1, 0], [5, 1, 0]);
    assert!(refused(&drain(&mut rx), 7, EntityWhy::Unavailable));
    s.players.get_mut(&1).unwrap().clipboard = Some(Clipboard { size: [1, 1, 1], cells: vec![1] });
    s.editor_answer(1, 7, Some(true));
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::FillDone { id: 6, changed: 11, left: 0, .. })));
    assert_eq!(s.world.get([0, 1, 3]), 1);
    assert_eq!(s.world.get([0, 1, 5]), 1, "clipboard A's far cell is written");
    assert_eq!(s.players[&1].clipboard.as_ref().map(|c| c.size), Some([1, 1, 1]));
}

#[test]
fn a_held_paste_the_directory_does_not_answer_is_refused_and_keeps_the_clipboard() {
    let (mut s, mut rx) = held_paste("paste-held-none");
    s.editor_answer(1, 7, None);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::Unavailable));
    assert_eq!(s.world.get([0, 1, 3]), 0, "a refused paste writes nothing");
    assert_eq!(s.players[&1].clipboard.as_ref().map(|c| c.size), Some([2, 2, 3]));
}

#[test]
fn paste_after_the_connection_left_and_joined_again_is_changed() {
    let mut s = open("paste-leave");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    copy_small_box(&mut s, 1, 5);
    drain(&mut rx);
    s.leave(1);
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    paste(&mut s, 1, 6, [0, 1, 3], 0, false, false);
    assert!(refused(&drain(&mut rx), 6, EntityWhy::Changed));
}

/// Saving the clipboard as a template (step 6 of world-generators.md): written as a folder that
/// reads back with the blocks and anchors, refused when saving is off, for a non-editor, for a bad
/// name and for a name already taken.
#[test]
fn a_clipboard_is_saved_as_a_template_folder_that_reads_back() {
    use vox_format::template::TemplateFolder;
    let mut s = open("save-template");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7), [0.5, 3.0, 0.5]);
    lay(&mut s, [0, 1, 0], [3, 2, 4], 2);
    s.world.edit([0, 2, 0], 0).unwrap();
    copy(&mut s, 1, 1, [0, 1, 0], [3, 2, 4]);
    drain(&mut rx);
    let door = vec![vox_core::wire::WireAnchor { name: "front".into(), kind: 0, at: [1, 0, 0], facing: 0 }];
    let save = |s: &mut WorldState, id, name: &str| s.message(1, ToServer::SaveTemplate { id, name: name.into(), tags: vec!["shed".into()], ground: 1, anchors: door.clone() });

    save(&mut s, 2, "shed");
    assert!(refused(&drain(&mut rx), 2, EntityWhy::Unavailable), "off unless the host allows it");

    let out = std::env::temp_dir().join(format!("vox-save-template-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    s.cfg.templates_out = Some(out.clone());
    save(&mut s, 3, "shed");
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::TemplateSaved { id: 3 })));
    let t = vox_core::generator::Template::read_dir(&out.join("shed")).unwrap();
    assert_eq!(t.spec.size, [4, 2, 5]);
    assert_eq!(t.spec.palette, vec!["stone".to_string()], "only the blocks used");
    assert_eq!((t.spec.anchors.len(), t.spec.tags.clone()), (1, vec!["shed".to_string()]));
    assert_eq!(t.spec.ground, vox_core::generator::GroundPolicy::Terrace);
    let cells: std::collections::HashMap<_, _> = t.cells().into_iter().collect();
    assert_eq!(cells.get(&[1, 0, 1]), Some(&1));
    assert_eq!(cells.get(&[0, 1, 0]), None, "the cell cleared before the copy is air");
    assert_eq!(cells.len(), 4 * 2 * 5 - 1);

    save(&mut s, 4, "shed");
    assert!(refused(&drain(&mut rx), 4, EntityWhy::Blocked), "never overwrites");
    save(&mut s, 5, "../evil");
    assert!(refused(&drain(&mut rx), 5, EntityWhy::Invalid));
    assert!(!out.join("..").join("evil").exists());

    s.cfg.editors_all = false;
    save(&mut s, 6, "other");
    assert!(refused(&drain(&mut rx), 6, EntityWhy::NotYours));
    let _ = std::fs::remove_dir_all(&out);
}
