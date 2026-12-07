//! The circuit's tick without a socket (block-catalogue.md §8): a generator, conductors and a
//! sink charge in one tick; a door panel sink opens while it is charged and shuts when it is not;
//! the circuit runs with fire, snow and wetness off; a source that goes clears what it charged,
//! through wet cells too; the cap bounds the charges a tick sets; and 600 ticks with one seed give
//! the same states twice. Each world gets its own rules, from `PARTS`.

use crate::world::*;
use vox_core::state::Kind;

/// The test palette: the parts, a plain block (`stone`, which conducts only when wet), and both
/// states of an oak door panel facing north.
const PALETTE: [&str; 8] = ["gen", "wire", "lamp", "stone", "oak_door_n_shut_low", "oak_door_n_open_low", "relay", "inverter"];

/// The test rules: a generator, a conductor, a sink lamp, the two door panels (both sinks, so a
/// door stays on the list whichever way it swings), and a relay that passes on after two ticks.
const PARTS: &str = r#"{"version": 1, "conducts_tag": "conducts", "parts": [
        {"name": "gen", "kind": "generator"},
        {"name": "wire", "kind": "conductor"},
        {"name": "lamp", "kind": "sink"},
        {"name": "oak_door_n_shut_low", "kind": "sink"},
        {"name": "oak_door_n_open_low", "kind": "sink"},
        {"name": "relay", "kind": "relay", "delay": 2, "facing": "+x"},
        {"name": "inverter", "kind": "inverter", "facing": "+x"}
    ]}"#;

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-circuit-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the test rules; `live` sets `--fire`, `--snow` and `--wet` together.
fn open_with(name: &str, live: bool) -> WorldState {
    open_path(&db(name), live)
}

/// The world at `path` with the test rules, opened as it is (a reopen keeps what was saved).
fn open_path(path: &str, live: bool) -> WorldState {
    let mut c = Config::new(path.to_string(), PALETTE.iter().map(|n| n.to_string()).collect());
    c.name = "unit".into();
    c.circuits_json = Some(PARTS.into());
    c.fire = live;
    c.snow = live;
    c.wet = live;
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

/// The state changes in some messages; other kinds of message are skipped.
fn sent_states(msgs: &[ToClient]) -> Vec<StateChange> {
    msgs.iter()
        .filter_map(|m| match m {
            ToClient::State(v) => Some(v.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

fn put(s: &mut WorldState, c: [i32; 3], name: &str) {
    let b = id(s, name);
    s.world.set(c, b);
}

fn charged(s: &WorldState, c: [i32; 3]) -> u16 {
    s.world.state(c, Kind::Charged)
}

/// A generator at `(0, 0, z)`, three wires along x, and a lamp at the end; returns the lamp.
fn lamp_row(s: &mut WorldState, z: i32) -> [i32; 3] {
    put(s, [0, 0, z], "gen");
    for x in 1..=3 {
        put(s, [x, 0, z], "wire");
    }
    put(s, [4, 0, z], "lamp");
    [4, 0, z]
}

/// The scan that skips chunks and cells with no part (`circuit_parts`) finds every part the full
/// scan did: a source, a door sink and a lamp sink each in its own chunk, far apart, beside a chunk
/// of plain stone and one of wire (a conductor, which the scan leaves out).
#[test]
fn circuit_scan_finds_the_parts_in_their_chunks_and_skips_the_rest() {
    let mut s = open_with("scan", false);
    put(&mut s, [0, 0, 0], "gen");
    put(&mut s, [70, 0, 0], "oak_door_n_shut_low");
    put(&mut s, [0, 0, 70], "lamp");
    put(&mut s, [140, 0, 0], "stone");
    put(&mut s, [0, 0, 140], "wire");
    let scan = s.circuit_parts();
    assert_eq!(scan.sources, vec![[0, 0, 0]], "the generator is a source");
    assert_eq!(scan.sinks, vec![[70, 0, 0]], "the door is the one sink a door grid is made of");
    assert!(scan.plates.is_empty() && scan.buttons.is_empty() && scan.sensors.is_empty());
}

#[test]
fn circuit_generator_wires_and_a_sink_charge_in_one_tick() {
    let mut s = open_with("charge", true);
    let lamp = lamp_row(&mut s, 0);
    s.sim_run(1);
    assert_eq!(charged(&s, [1, 0, 0]), 14, "the first wire is one less than the generator");
    assert_eq!(charged(&s, [3, 0, 0]), 12);
    assert_eq!(charged(&s, lamp), 11, "the lamp is charged after one tick");
}

#[test]
fn circuit_door_sink_opens_when_charged_and_stays_open() {
    let mut s = open_with("door", true);
    put(&mut s, [0, 0, 10], "gen");
    put(&mut s, [1, 0, 10], "wire");
    put(&mut s, [2, 0, 10], "oak_door_n_shut_low");
    let door = [2, 0, 10];
    let (shut, open) = (id(&s, "oak_door_n_shut_low"), id(&s, "oak_door_n_open_low"));
    s.sim_run(1);
    assert_eq!(s.world.get(door), open, "a charged door opens");
    assert_eq!(charged(&s, door), 13, "the door keeps its charge through the swap");
    assert!(s.log.iter().any(|e| e.2 == "circuit"), "the swap is logged as a circuit edit");
    s.sim_run(5);
    assert_eq!(s.world.get(door), open, "the door stays open while it is charged");
    s.world.set([0, 0, 10], 0);
    s.sim_run(1);
    assert_eq!(s.world.get(door), shut, "the door shuts once its charge is gone");
    assert_eq!(charged(&s, door), 0);
}

#[test]
fn circuit_runs_with_fire_snow_and_wet_off() {
    let mut s = open_with("alone", false);
    let lamp = lamp_row(&mut s, 0);
    s.sim_run(1);
    assert_eq!(charged(&s, lamp), 11, "the circuit ran with fire, snow and wetness off");
}

#[test]
fn circuit_source_removed_clears_every_charge_through_wet_cells() {
    let mut s = open_with("clear", false);
    put(&mut s, [0, 0, 20], "gen");
    put(&mut s, [1, 0, 20], "wire");
    for x in [2, 3] {
        put(&mut s, [x, 0, 20], "stone");
        s.world.set_state([x, 0, 20], Kind::Wet, 4).unwrap();
    }
    put(&mut s, [4, 0, 20], "lamp");
    s.sim_run(1);
    assert_eq!(charged(&s, [4, 0, 20]), 11, "the charge goes through the wet stone");
    s.world.set([0, 0, 20], 0);
    s.sim_run(1);
    for x in 1..=4 {
        assert_eq!(charged(&s, [x, 0, 20]), 0, "the cell at x={x} keeps its charge after the source went");
    }
}

#[test]
fn circuit_cap_sets_at_most_cap_charges_a_tick() {
    let mut s = open_with("cap", false);
    s.cfg.circuit_cap = 2;
    put(&mut s, [0, 0, 30], "gen");
    for x in 1..=5 {
        put(&mut s, [x, 0, 30], "wire");
    }
    let cells: Vec<[i32; 3]> = (0..=5).map(|x| [x, 0, 30]).collect();
    let lit = |s: &WorldState| cells.iter().filter(|c| charged(s, **c) > 0).count();
    s.sim_run(1);
    assert_eq!(lit(&s), 2, "two charges a tick, in cell order");
    s.sim_run(10);
    assert_eq!(lit(&s), 6, "the rest are set on later ticks");
}

/// A generator, a wire, a relay, a wire and a lamp in a row, with fire, snow and wetness on.
fn busy(name: &str) -> WorldState {
    let mut s = open_with(name, true);
    put(&mut s, [0, 0, 50], "gen");
    put(&mut s, [1, 0, 50], "wire");
    put(&mut s, [2, 0, 50], "relay");
    put(&mut s, [3, 0, 50], "wire");
    put(&mut s, [4, 0, 50], "lamp");
    s
}

/// Every chunk's states, encoded, in chunk order.
fn state_bytes(s: &WorldState) -> Vec<(ChunkKey, Vec<u8>)> {
    let mut keys = s.world.state_chunks();
    keys.sort();
    keys.into_iter().map(|k| (k, s.world.states(k).unwrap().encode())).collect()
}

#[test]
fn circuit_600_ticks_with_one_seed_give_the_same_states() {
    let mut a = busy("det-a");
    let mut b = busy("det-b");
    a.sim_run(600);
    b.sim_run(600);
    assert!(charged(&a, [4, 0, 50]) > 0, "the lamp is lit after 600 ticks");
    assert_eq!(state_bytes(&a), state_bytes(&b));
}

#[test]
fn circuit_reopen_clears_the_charge_until_the_first_tick() {
    let path = db("reopen-charge");
    let lamp = {
        let mut s = open_path(&path, false);
        let lamp = lamp_row(&mut s, 0);
        s.sim_run(1);
        assert_eq!(charged(&s, lamp), 11);
        s.dirty.extend(s.world.keys());
        s.flush().unwrap();
        let stored: i64 = s.db.query_row("SELECT COUNT(*) FROM chunk_state", [], |r| r.get(0)).unwrap();
        assert!(stored > 0, "the charge was saved with the world");
        lamp
    };
    let mut s = open_path(&path, false);
    assert_eq!(charged(&s, lamp), 0, "no charge before the first tick");
    assert_eq!(charged(&s, [1, 0, 0]), 0);
    s.sim_run(1);
    assert_eq!(charged(&s, lamp), 11, "the first tick solves from the generator again");
    assert_eq!(charged(&s, [1, 0, 0]), 14);
}

#[test]
fn circuit_clock_of_inverters_runs_again_after_a_reopen() {
    let path = db("reopen-clock");
    // an inverter facing +x, its output wire looping round to its input: a clock
    let build = |s: &mut WorldState| {
        put(s, [0, 0, 0], "inverter");
        for c in [[1, 0, 0], [1, 0, 1], [0, 0, 1], [-1, 0, 1], [-1, 0, 0]] {
            put(s, c, "wire");
        }
    };
    // over six ticks: whether the front wire was charged at some tick, and whether it was not
    let front = [1, 0, 0];
    let swings = |s: &mut WorldState| -> (bool, bool) {
        let (mut on, mut off) = (false, false);
        for _ in 0..6 {
            s.sim_run(1);
            if charged(s, front) > 0 {
                on = true;
            } else {
                off = true;
            }
        }
        (on, off)
    };
    {
        let mut s = open_path(&path, false);
        build(&mut s);
        assert_eq!(swings(&mut s), (true, true), "the clock runs");
        s.dirty.extend(s.world.keys());
        s.flush().unwrap();
    }
    let mut s = open_path(&path, false);
    assert_eq!(charged(&s, front), 0);
    assert_eq!(swings(&mut s), (true, true), "the clock runs again after the reopen");
}

#[test]
fn state_per_tick_a_big_charge_arrives_over_several_ticks() {
    let mut s = open_with("state_per_tick", false);
    let (tx, mut rx) = mpsc::channel(4096);
    s.join(1, tx, PROTOCOL, "All".into(), vec![], None, None, None);
    drain(&mut rx);
    // a cube of wire, 29 cells a side, with a generator at its centre. The charge reaches every
    // cell within 14 steps of it: 1 + the sum of (4k^2 + 2) for k = 1..=14, which is 4089 cells,
    // more than one tick's `STATE_PER_TICK`.
    for x in 0..29 {
        for y in 0..29 {
            for z in 0..29 {
                put(&mut s, [x, y, z], "wire");
            }
        }
    }
    put(&mut s, [14, 14, 14], "gen");
    s.sim_run(1);
    let mut lit = Vec::new();
    for x in 0..29 {
        for y in 0..29 {
            for z in 0..29 {
                if charged(&s, [x, y, z]) > 0 {
                    lit.push([x, y, z]);
                }
            }
        }
    }
    assert_eq!(lit.len(), 4089);
    assert!(lit.len() > STATE_PER_TICK);
    let mut ticks: Vec<Vec<StateChange>> = Vec::new();
    loop {
        s.broadcast_states();
        let got = sent_states(&drain(&mut rx));
        if got.is_empty() {
            break;
        }
        ticks.push(got);
    }
    assert_eq!(ticks.len(), lit.len().div_ceil(STATE_PER_TICK), "sent over several ticks");
    assert_eq!(ticks[0].len(), STATE_PER_TICK, "the first tick takes its budget");
    let mut sent: Vec<[i32; 3]> = ticks.iter().flatten().map(|ch| ch.cell).collect();
    assert!(ticks.iter().flatten().all(|ch| ch.kind == Kind::Charged as u8 && ch.value > 0), "each is a charge, at its value");
    assert_eq!(sent.len(), lit.len(), "each cell is sent once");
    sent.sort();
    lit.sort();
    assert_eq!(sent, lit, "every charged cell arrives");
}

#[test]
fn charged_chunk_full_stops_the_wire_and_notes_once() {
    use vox_core::state::MAX_STATES_PER_CHUNK;
    let mut s = open_with("charged_chunk_full", false);
    // a generator, three wires and a lamp in a row, all in chunk 0
    put(&mut s, [0, 0, 0], "gen");
    for x in 1..=3 {
        put(&mut s, [x, 0, 0], "wire");
    }
    put(&mut s, [4, 0, 0], "lamp");
    // chunk 0 is filled with Char states on cells off the wire, leaving two slots free
    let fill: Vec<[i32; 3]> = (28..32)
        .flat_map(|z| (0..32).flat_map(move |y| (0..32).map(move |x| [x, y, z])))
        .take(MAX_STATES_PER_CHUNK - 2)
        .collect();
    for c in &fill {
        s.world.set_state(*c, Kind::Char, 1).unwrap();
    }
    let chunk = ChunkKey::of([0, 0, 0]);
    assert_eq!(s.world.states(chunk).map(|t| t.len()), Some(MAX_STATES_PER_CHUNK - 2));
    s.sim_run(1);
    // the first two cells in cell order take their charge; the rest are refused, without a panic
    assert_eq!(charged(&s, [0, 0, 0]), 15);
    assert_eq!(charged(&s, [1, 0, 0]), 14);
    for c in [[2, 0, 0], [3, 0, 0], [4, 0, 0]] {
        assert_eq!(charged(&s, c), 0, "{c:?} is past the full chunk");
    }
    assert_eq!(s.world.states(chunk).unwrap().len(), MAX_STATES_PER_CHUNK);
    assert!(s.circuit_noted, "the refusal is noted");
    assert_eq!(s.circuit_refused, 3);
    s.sim_run(5);
    assert_eq!(s.circuit_refused, 3 * 6, "the solver offers the refused cells again each tick");
    assert_eq!(s.world.states(chunk).unwrap().len(), MAX_STATES_PER_CHUNK);
}
