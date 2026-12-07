//! Block state on the world thread without a socket: what joining players are sent, what a
//! tick sends, and what is written to and read from the database.

use crate::world::*;
use vox_core::state::Kind;
use vox_core::wire::View;

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-state-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

fn open(db: &str) -> WorldState {
    let mut c = Config::new(db, vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    WorldState::open(c).unwrap()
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

#[test]
fn a_state_reads_back_after_a_reopen() {
    let path = db("reopen");
    let c = [1, -1, 1];
    {
        let mut s = open(&path);
        stone(&mut s, &[c]);
        assert!(s.set_cell_state(c, Kind::Char, 5));
        s.flush().unwrap();
    }
    let s = open(&path);
    assert_eq!(s.world.state(c, Kind::Char), 5);
    assert_eq!(s.world.state_chunks(), vec![ChunkKey::of(c)]);
}

#[test]
fn a_block_change_clears_its_states_and_their_row() {
    let path = db("clear");
    let c = [1, -1, 1];
    let mut s = open(&path);
    stone(&mut s, &[c]);
    assert!(s.set_cell_state(c, Kind::Char, 5));
    s.flush().unwrap();
    // what an accepted edit does: World::set clears the cell's states, and the chunk is dirty
    s.world.set(c, 2);
    s.dirty.insert(ChunkKey::of(c));
    assert_eq!(s.world.state(c, Kind::Char), 0);
    s.flush().unwrap();
    drop(s);
    let s = open(&path);
    assert!(s.world.state_chunks().is_empty(), "the row went with the block change");
}

#[test]
fn a_state_change_reaches_each_player_once_and_not_one_who_cannot_see_it() {
    let path = db("broadcast");
    let mut s = open(&path);
    let (tx_all, mut rx_all) = mpsc::channel(64);
    s.join(1, tx_all, PROTOCOL, "All".into(), vec![], None, None, None);
    // a view standing over the cell's chunk, and one a hundred chunks away
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 };
    let (tx_near, mut rx_near) = mpsc::channel(64);
    s.join(2, tx_near, PROTOCOL, "Near".into(), vec![], None, Some([1.0, -1.0, 1.0]), Some(view));
    let (tx_far, mut rx_far) = mpsc::channel(64);
    s.join(3, tx_far, PROTOCOL, "Far".into(), vec![], None, Some([3200.0, 0.0, 3200.0]), Some(view));
    drain(&mut rx_all);
    drain(&mut rx_near);
    drain(&mut rx_far);

    let c = [1, -1, 1];
    let change = StateChange { cell: c, kind: Kind::Char as u8, value: 5 };
    stone(&mut s, &[c]);
    assert!(s.set_cell_state(c, Kind::Char, 5));
    assert!(drain(&mut rx_all).is_empty(), "nothing is sent until the tick");
    s.broadcast_states();
    assert_eq!(drain(&mut rx_all), vec![ToClient::State(vec![change])]);
    assert_eq!(drain(&mut rx_near), vec![ToClient::State(vec![change])]);
    assert!(drain(&mut rx_far).is_empty(), "a player whose view is far off is not sent it");
    // a tick with nothing new sends nothing
    s.broadcast_states();
    assert!(drain(&mut rx_all).is_empty());
    assert!(drain(&mut rx_near).is_empty());
}

/// The changes in some `State` messages, in order; any other message is a failure.
fn states_in(msgs: &[ToClient]) -> Vec<StateChange> {
    msgs.iter()
        .flat_map(|m| match m {
            ToClient::State(v) => v.clone(),
            m => panic!("{m:?}"),
        })
        .collect()
}

/// A block at each cell, so a state can go on it (states are on non-air blocks only).
fn stone(s: &mut WorldState, cells: &[[i32; 3]]) {
    for &c in cells {
        s.world.set(c, 1);
        s.dirty.insert(ChunkKey::of(c));
    }
}

#[test]
fn a_block_change_before_the_tick_sends_the_state_as_cleared() {
    let path = db("cleared-first");
    let c = [1, -1, 1];
    let mut s = open(&path);
    stone(&mut s, &[c]);
    assert!(s.set_cell_state(c, Kind::Char, 5));
    // the block changes before the tick: World::set clears the cell's states
    s.world.set(c, 2);
    s.dirty.insert(ChunkKey::of(c));
    let (tx, mut rx) = mpsc::channel(64);
    s.join(1, tx, PROTOCOL, "All".into(), vec![], None, None, None);
    drain(&mut rx);
    s.broadcast_states();
    let msgs = drain(&mut rx);
    let want = StateChange { cell: c, kind: Kind::Char as u8, value: 0 };
    assert_eq!(msgs, vec![ToClient::State(vec![want])], "sent at the value now, which is 0");
    // a client that holds the chunk reads 0 after it
    let mut view = vox_core::predict::View::default();
    view.confirmed.set(c, 2);
    view.state_changes(&states_in(&msgs));
    assert_eq!(view.confirmed.state(c, Kind::Char), 0);
}

#[test]
fn a_tick_over_the_budget_sends_the_rest_on_the_next_tick() {
    let path = db("budget");
    let mut s = open(&path);
    let (tx, mut rx) = mpsc::channel(64);
    s.join(1, tx, PROTOCOL, "All".into(), vec![], None, None, None);
    drain(&mut rx);
    let n = STATE_PER_TICK as i32 + 10;
    let cells: Vec<[i32; 3]> = (0..n).map(|i| [i % 1024, -1, i / 1024]).collect();
    stone(&mut s, &cells);
    for &c in &cells {
        assert!(s.set_cell_state(c, Kind::Snow, 1));
    }
    s.broadcast_states();
    let first = states_in(&drain(&mut rx));
    assert_eq!(first.len(), STATE_PER_TICK, "the first tick takes its budget");
    s.broadcast_states();
    let second = states_in(&drain(&mut rx));
    assert_eq!(second.len(), 10, "the rest go on the next tick");
    s.broadcast_states();
    assert!(drain(&mut rx).is_empty(), "then nothing is left");
    // in cell order, each once: the first tick has the lowest cells
    let mut sorted = cells.clone();
    sorted.sort();
    let mut got: Vec<[i32; 3]> = first.iter().chain(&second).map(|ch| ch.cell).collect();
    assert_eq!(first.iter().map(|ch| ch.cell).collect::<Vec<_>>(), sorted[..STATE_PER_TICK].to_vec());
    got.sort();
    assert_eq!(got, sorted);
}

#[test]
fn a_state_on_air_is_refused() {
    let path = db("air");
    let c = [1, -1, 1];
    let mut s = open(&path);
    assert!(!s.set_cell_state(c, Kind::Char, 5), "no block there: air");
    assert_eq!(s.world.state(c, Kind::Char), 0);
    assert!(s.pending_states.is_empty());
    assert!(s.state_dirty.is_empty());
    stone(&mut s, &[c]);
    assert!(s.set_cell_state(c, Kind::Char, 5), "a block there takes it");
}

#[test]
fn a_no_op_set_is_refused_and_queues_nothing() {
    let path = db("noop");
    let c = [1, -1, 1];
    let mut s = open(&path);
    stone(&mut s, &[c]);
    assert!(s.set_cell_state(c, Kind::Char, 5));
    let (tx, mut rx) = mpsc::channel(64);
    s.join(1, tx, PROTOCOL, "All".into(), vec![], None, None, None);
    drain(&mut rx);
    // the first set goes out on the tick; then the queue is empty
    s.broadcast_states();
    assert_eq!(drain(&mut rx).len(), 1);
    assert!(!s.set_cell_state(c, Kind::Char, 5), "the same value again");
    assert!(s.pending_states.is_empty(), "nothing queued");
    // a second value before the tick is one key, sent once at the value then
    assert!(s.set_cell_state(c, Kind::Char, 6));
    assert!(s.set_cell_state(c, Kind::Char, 7));
    assert_eq!(s.pending_states.len(), 1);
    s.broadcast_states();
    assert_eq!(states_in(&drain(&mut rx)), vec![StateChange { cell: c, kind: Kind::Char as u8, value: 7 }]);
}

#[test]
fn a_restore_clears_the_table_in_the_flush_that_commits_it() {
    let path = db("restore-flag");
    let c = [1, -1, 1];
    {
        let mut s = open(&path);
        stone(&mut s, &[c]);
        assert!(s.set_cell_state(c, Kind::Char, 5));
        s.flush().unwrap();
    }
    let mut s = open(&path);
    assert_eq!(s.world.state(c, Kind::Char), 5);
    // what a restore asks for: the table goes in the next flush, with nothing else changed
    s.clear_state_table = true;
    s.flush().unwrap();
    assert!(!s.clear_state_table, "cleared once the flush committed");
    let rows: i64 = s.db.query_row("SELECT COUNT(*) FROM chunk_state", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0, "the rows went with the flush");
}

#[test]
fn a_state_row_for_a_chunk_with_no_blocks_is_left_out_on_open() {
    let path = db("orphan");
    drop(open(&path));
    let mut st = ChunkStates::new();
    st.set(0, Kind::Char, 3).unwrap();
    let c = Connection::open(&path).unwrap();
    c.execute("INSERT OR REPLACE INTO chunk_state(x, y, z, data) VALUES (9, 9, 9, ?1)", [st.encode()]).unwrap();
    drop(c);
    let s = open(&path);
    assert!(s.world.state_chunks().is_empty(), "no chunk, so nothing to put the state on");
}
