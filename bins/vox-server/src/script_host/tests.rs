use super::*;
use crate::scripting::{FailureKind, WORLD_MEMORY};
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;
use vox_core::trigger::{ActionCtx, PropSpot, check_batch};
use vox_core::world::Bounds;

const BUDGET: u64 = 1_000_000;

/// A host with what the tests need: blocks by cell, players, props and their scan sizes.
#[derive(Default)]
struct FakeHost {
    tick: u64,
    time: f64,
    blocks: HashMap<Cell, String>,
    players: Vec<PlayerInfo>,
    props: Vec<PropInfo>,
    scanned: u64,
    box_trigger: bool,
    /// the block cells a batch may change, or `None` for no limit
    cell_room: Option<u64>,
    /// the notices a batch may send, or `None` for no limit
    notice_room: Option<usize>,
}

fn in_box(at: Cell, lo: Cell, hi: Cell) -> bool {
    at.iter()
        .zip(lo.iter().zip(hi.iter()))
        .all(|(a, (l, h))| a >= l && a <= h)
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| (x - y) * (x - y)).sum()
}

impl Host for FakeHost {
    fn tick(&self) -> u64 {
        self.tick
    }
    fn time_of_day(&self) -> f64 {
        self.time
    }
    fn block(&self, at: Cell) -> Option<String> {
        self.blocks.get(&at).cloned()
    }
    fn count(&self, min: Cell, max: Cell, name: &str) -> u64 {
        self.blocks
            .iter()
            .filter(|(at, n)| in_box(**at, min, max) && n.as_str() == name)
            .count() as u64
    }
    fn players_inside(&self) -> Vec<PlayerInfo> {
        self.players.clone()
    }
    fn players_near(&self, at: [f64; 3], radius: f64) -> Vec<PlayerInfo> {
        self.players
            .iter()
            .filter(|p| dist2(p.at, at) <= radius * radius)
            .cloned()
            .collect()
    }
    fn players_scan(&self) -> u64 {
        self.scanned
    }
    fn prop(&self, id: u32) -> Option<PropInfo> {
        self.props.iter().find(|p| p.id == id).cloned()
    }
    fn props_find(&self, filter: &PropFilter) -> Vec<PropInfo> {
        self.props
            .iter()
            .filter(|p| filter.channel.is_none_or(|c| p.channel == Some(c)))
            .filter(|p| filter.near.is_none_or(|(at, r)| dist2(p.at, at) <= r * r))
            .cloned()
            .collect()
    }
    fn entities_scan(&self) -> u64 {
        self.scanned
    }

    fn judge(&self, auth: &Authority, actions: &[Action]) -> Result<(), (usize, Denied)> {
        // Blocks not set are air; the ground is what is set and not air.
        let block_at = |c: Cell| {
            self.blocks
                .get(&c)
                .cloned()
                .unwrap_or_else(|| "air".to_owned())
        };
        let ground = |c: Cell| self.blocks.get(&c).is_some_and(|n| n != "air");
        let solid = |n: &str| n != "air";
        let prop = |id: EntityId| {
            self.props.iter().find(|p| p.id == id.0).map(|p| PropSpot {
                at: p.at.map(|v| v as f32),
                only_pack: false,
            })
        };
        let player = |id: u32| {
            self.players
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.at.map(|v| v as f32))
        };
        let block_defined = |_: &str| true;
        let portal = |_: &str| true;
        let rate_ok = |_: &Action| true;
        let ctx = ActionCtx {
        scale: vox_core::Scale::Quarter,
            bounds: Bounds::default(),
            plots: &[],
            block_defined: &block_defined,
            ground: &ground,
            block_at: &block_at,
            solid: &solid,
            prop: &prop,
            anchor: None,
            player: &player,
            portal: &portal,
            box_trigger: self.box_trigger,
            rate_ok: &rate_ok,
        };
        check_batch(auth, actions, &ctx)
    }
    fn spend(&self, s: &Spend) -> Result<(), Denied> {
        let cells = self.cell_room.is_some_and(|room| s.cells > room);
        let notices = self.notice_room.is_some_and(|room| s.notices.len() > room);
        if cells || notices {
            return Err(Denied::Rate);
        }
        Ok(())
    }
}

fn far() -> Deadline {
    Deadline::after(Duration::from_secs(3600))
}

/// Loads `source` as its own instance (its text is its hash).
fn load(vm: &Vm, source: &str) -> Instance {
    Instance::load(vm, source, source, BUDGET, far())
        .expect("the script loads")
        .0
}

fn event(kind: Kind, tick: u64) -> Event {
    Event {
        kind,
        tick,
        player: None,
        prop: None,
        state: None,
        channel: None,
        arg: None,
    }
}

/// Who a call is for: the host, the authority that judges it, and what the queue holds.
struct Who<'a> {
    host: &'a dyn Host,
    auth: &'a Authority,
    queued: Queued,
}

/// Calls `func` of `inst` for `who` with `state` and `event`, under `budget` points.
fn run_as(
    vm: &Vm,
    inst: &Instance,
    who: &Who<'_>,
    func: &str,
    state: &str,
    ev: &Event,
    budget: u64,
) -> Result<(Done, Outcome), Failure> {
    let input = Input {
        func,
        name: "trigger one",
        key: "key-1",
        params: r#"{"door":"north","n":3,"list":[1,"a"]}"#,
        state,
        event: ev,
        sim_seed: 7,
        sequence: 11,
        auth: who.auth,
        queued: who.queued,
    };
    call(inst, vm, who.host, &input, budget, far())
}

/// Calls `func` of `inst` as the World, with nothing queued.
fn run(
    vm: &Vm,
    inst: &Instance,
    host: &dyn Host,
    func: &str,
    state: &str,
    ev: &Event,
    budget: u64,
) -> Result<(Done, Outcome), Failure> {
    let who = Who {
        host,
        auth: &Authority::World,
        queued: Queued::default(),
    };
    run_as(vm, inst, &who, func, state, ev, budget)
}

/// The call's result when it must succeed.
fn ok(vm: &Vm, inst: &Instance, host: &dyn Host, func: &str, state: &str) -> Done {
    run(vm, inst, host, func, state, &event(Kind::Tick, 5), BUDGET)
        .expect("the call succeeds")
        .0
}

/// The text of a call's failure.
fn fails(vm: &Vm, inst: &Instance, host: &dyn Host, func: &str, state: &str) -> String {
    run(vm, inst, host, func, state, &event(Kind::Tick, 5), BUDGET)
        .expect_err("the call fails")
        .to_string()
}

fn state_of(done: &Done) -> serde_json::Value {
    serde_json::from_str(&done.state).expect("the state is JSON")
}

fn fake_vm() -> Vm {
    Vm::new(WORLD_MEMORY).expect("a VM")
}

#[test]
fn script_host_block_get_reads_the_world() {
    let vm = fake_vm();
    let mut host = FakeHost::default();
    host.blocks.insert([1, 2, 3], "stone".to_owned());
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.a = vox.blocks.get(1, 2, 3)\n\
         ctx.state.b = vox.blocks.get(9, 9, 9) == nil\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        state_of(&done),
        serde_json::json!({"a": "stone", "b": true})
    );
}

#[test]
fn script_host_block_get_refuses_fractions() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) vox.blocks.get(1.5, 0, 0) end");
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("vox.blocks.get"));
}

#[test]
fn script_host_count_reads_the_box_and_charges_cells() {
    let vm = fake_vm();
    let mut host = FakeHost::default();
    host.blocks.insert([0, 0, 0], "gold".to_owned());
    host.blocks.insert([3, 0, 0], "gold".to_owned());
    host.blocks.insert([9, 0, 0], "gold".to_owned());
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.n = vox.blocks.count({x=0,y=0,z=0}, {x=3,y=0,z=0}, \"gold\")\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(state_of(&done)["n"], 2);
}

#[test]
fn script_host_count_charges_one_point_per_256_cells() {
    let vm = fake_vm();
    let host = FakeHost::default();
    // A 64 x 64 x 16 box is 65,536 cells: 256 points, the most a call may read.
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.blocks.count({x=0,y=0,z=0}, {x=63,y=63,z=15}, \"gold\")\n\
         end",
    );
    let (_, out) = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), BUDGET)
        .expect("65,536 cells are allowed");
    assert!(out.points >= 256, "charged {} points", out.points);
    // The same box with a 64-point budget is an overrun: the charge is made before the work.
    let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 64)
        .expect_err("the budget is too small");
    assert_eq!(err.kind, FailureKind::Overrun);
}

#[test]
fn script_host_count_caps_cells_per_call() {
    let vm = fake_vm();
    let host = FakeHost::default();
    // Two boxes of 40,000 cells each: the second is over the 65,536 a call may read.
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.blocks.count({x=0,y=0,z=0}, {x=99,y=99,z=3}, \"a\")\n\
         vox.blocks.count({x=0,y=0,z=0}, {x=99,y=99,z=3}, \"a\")\n\
         end",
    );
    let msg = fails(&vm, &inst, &host, "f", "{}");
    assert!(msg.contains("65,536"), "{msg}");
}

#[test]
fn script_host_count_of_an_empty_box_is_zero() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.n = vox.blocks.count({x=5,y=0,z=0}, {x=0,y=0,z=0}, \"a\")\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(state_of(&done)["n"], 0);
}

#[test]
fn script_host_players_inside_and_near_read_players() {
    let vm = fake_vm();
    let host = FakeHost {
        players: vec![
            PlayerInfo {
                id: 9,
                name: "Ann".to_owned(),
                at: [1.0, 0.0, 0.0],
            },
            PlayerInfo {
                id: 2,
                name: "Bo".to_owned(),
                at: [0.0, 0.0, 0.0],
            },
            PlayerInfo {
                id: 5,
                name: "Cy".to_owned(),
                at: [100.0, 0.0, 0.0],
            },
        ],
        ..FakeHost::default()
    };
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         local inside = vox.players.inside()\n\
         ctx.state.inside = #inside\n\
         ctx.state.first = inside[1].name\n\
         local near = vox.players.near(0, 0, 0, 5)\n\
         ctx.state.near = #near\n\
         ctx.state.id = near[1].id\n\
         ctx.state.nofrom = near[2].name\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    let s = state_of(&done);
    assert_eq!(s["inside"], 3);
    assert_eq!(s["first"], "Bo");
    assert_eq!(s["near"], 2);
    assert_eq!(s["id"], 2);
    assert_eq!(s["nofrom"], "Ann");
}

#[test]
fn script_host_players_near_refuses_a_radius_over_128() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.players.near(0, 0, 0, 129) end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("radius"));
}

#[test]
fn script_host_players_near_charges_the_scan() {
    let vm = fake_vm();
    // 1,600 entities scanned is 100 points: more than a 50-point budget.
    let host = FakeHost {
        scanned: 1600,
        ..FakeHost::default()
    };
    let inst = load(&vm, "function f(ev, ctx) vox.players.near(0, 0, 0, 4) end");
    let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 50)
        .expect_err("the scan is over budget");
    assert_eq!(err.kind, FailureKind::Overrun);
}

#[test]
fn script_host_props_get_and_find_read_props() {
    let vm = fake_vm();
    let host = FakeHost {
        props: vec![
            PropInfo {
                id: 4,
                state: 1,
                variant: 2,
                channel: Some(7),
                at: [0.0, 1.0, 0.0],
            },
            PropInfo {
                id: 1,
                state: 0,
                variant: 0,
                channel: None,
                at: [50.0, 0.0, 0.0],
            },
            PropInfo {
                id: 3,
                state: 2,
                variant: 0,
                channel: Some(7),
                at: [2.0, 0.0, 0.0],
            },
        ],
        ..FakeHost::default()
    };
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         local p = vox.props.get(4)\n\
         ctx.state.state = p.state\n\
         ctx.state.channel = p.channel\n\
         ctx.state.missing = vox.props.get(99) == nil\n\
         local found = vox.props.find({channel = 7})\n\
         ctx.state.found = #found\n\
         ctx.state.first = found[1].id\n\
         local near = vox.props.find({near = {x=0,y=0,z=0}, radius = 4})\n\
         ctx.state.near = #near\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    let s = state_of(&done);
    assert_eq!(s["state"], 1);
    assert_eq!(s["channel"], 7);
    assert_eq!(s["missing"], true);
    assert_eq!(s["found"], 2);
    assert_eq!(s["first"], 3);
    assert_eq!(s["near"], 2);
}

#[test]
fn script_host_props_find_needs_near_and_radius_together() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.props.find({near = {x=0,y=0,z=0}}) end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("needs a radius"));
    let inst = load(&vm, "function g(ev, ctx) vox.props.find({radius = 4}) end");
    assert!(fails(&vm, &inst, &host, "g", "{}").contains("needs near"));
}

#[test]
fn script_host_props_find_charges_the_scan() {
    let vm = fake_vm();
    // 3,200 entities scanned is 200 points.
    let host = FakeHost {
        scanned: 3200,
        ..FakeHost::default()
    };
    let inst = load(&vm, "function f(ev, ctx) vox.props.find({channel = 1}) end");
    let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 100)
        .expect_err("the scan is over budget");
    assert_eq!(err.kind, FailureKind::Overrun);
}

#[test]
fn script_host_world_reads_tick_and_time() {
    let vm = fake_vm();
    let host = FakeHost {
        tick: 42,
        time: 15.5,
        ..FakeHost::default()
    };
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.tick = vox.world.tick()\n\
         ctx.state.time = vox.world.time_of_day()\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        state_of(&done),
        serde_json::json!({"tick": 42, "time": 15.5})
    );
}

#[test]
fn script_host_random_is_deterministic_for_the_same_inputs() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.a = vox.random.int(0, 1000000000)\n\
         ctx.state.b = vox.random.int(0, 1000000000)\n\
         end",
    );
    let first = ok(&vm, &inst, &host, "f", "{}");
    let second = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(first.state, second.state);
}

#[test]
fn script_host_random_differs_across_ticks() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) ctx.state.a = vox.random.int(0, 1000000000) end",
    );
    let a = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 5), BUDGET)
        .expect("tick 5")
        .0;
    let b = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 6), BUDGET)
        .expect("tick 6")
        .0;
    assert_ne!(a.state, b.state);
}

#[test]
fn script_host_seed_folds_each_input() {
    let base = seed(7, "key", 5, 11);
    assert_eq!(base, seed(7, "key", 5, 11));
    assert_ne!(base, seed(8, "key", 5, 11));
    assert_ne!(base, seed(7, "kex", 5, 11));
    assert_ne!(base, seed(7, "key", 6, 11));
    assert_ne!(base, seed(7, "key", 5, 12));
    assert_ne!(seed(0, "", 0, 0), 0);
}

#[test]
fn script_host_random_float_is_in_the_unit_interval() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) ctx.state.x = vox.random.float() end",
    );
    for tick in 0..20 {
        let (done, _) = run(
            &vm,
            &inst,
            &host,
            "f",
            "{}",
            &event(Kind::Tick, tick),
            BUDGET,
        )
        .expect("the call succeeds");
        let x = state_of(&done)["x"].as_f64().expect("a number");
        assert!((0.0..1.0).contains(&x), "{x}");
    }
}

#[test]
fn script_host_random_int_is_inclusive_and_refuses_a_wide_span() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.same = vox.random.int(5, 5)\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(state_of(&done)["same"], 5);
    let inst = load(&vm, "function g(ev, ctx) vox.random.int(2, 1) end");
    assert!(fails(&vm, &inst, &host, "g", "{}").contains("hi is below lo"));
    let inst = load(&vm, "function h(ev, ctx) vox.random.int(0, 2147483649) end");
    assert!(fails(&vm, &inst, &host, "h", "{}").contains("2^31"));
}

#[test]
fn script_host_vox_is_gone_after_the_call() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) ctx.state.n = 1 end");
    ok(&vm, &inst, &host, "f", "{}");
    assert!(inst.env().raw_get::<Value>("vox").expect("a read").is_nil());
    assert!(inst.env().is_readonly(), "the environment is frozen again");
    // A call that fails removes it as well.
    let bad = load(
        &vm,
        "function g(ev, ctx) vox.blocks.get(0, 0, 0) error('no') end",
    );
    assert!(fails(&vm, &bad, &host, "g", "{}").contains("no"));
    assert!(bad.env().raw_get::<Value>("vox").expect("a read").is_nil());
}

#[test]
fn script_host_vox_is_read_only_during_a_call() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) vox.blocks.get = nil end");
    let msg = fails(&vm, &inst, &host, "f", "{}");
    assert!(msg.contains("readonly"), "{msg}");
}

#[test]
fn script_host_scoped_functions_expire() {
    let vm = fake_vm();
    let mut host = FakeHost::default();
    host.blocks.insert([0, 0, 0], "stone".to_owned());
    let inst = load(
        &vm,
        "local kept\n\
         function grab(ev, ctx) kept = vox.blocks.get end\n\
         function read_later(ev, ctx) ctx.state.v = kept(0, 0, 0) end",
    );
    ok(&vm, &inst, &host, "grab", "{}");
    // The reference kept from an earlier call is dead: an error, not a read of the world.
    assert!(!fails(&vm, &inst, &host, "read_later", "{}").is_empty());
}

#[test]
fn script_host_ev_and_ctx_carry_the_call() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.kind = ev.kind\n\
         ctx.state.name = ctx.trigger\n\
         ctx.state.who = ev.player.name\n\
         ctx.state.door = ctx.params.door\n\
         ctx.state.second = ctx.params.list[2]\n\
         ctx.state.ch = ev.channel\n\
         end",
    );
    let mut ev = event(Kind::Enter, 3);
    ev.player = Some(PlayerInfo {
        id: 1,
        name: "Ann".to_owned(),
        at: [0.0; 3],
    });
    ev.channel = Some(4);
    let (done, _) = run(&vm, &inst, &host, "f", "{}", &ev, BUDGET).expect("the call succeeds");
    assert_eq!(
        state_of(&done),
        serde_json::json!({
            "kind": "enter",
            "name": "trigger one",
            "who": "Ann",
            "door": "north",
            "second": "a",
            "ch": 4
        })
    );
}

#[test]
fn script_host_params_are_frozen() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) ctx.params.door = 'south' end");
    assert!(!fails(&vm, &inst, &host, "f", "{}").is_empty());
    let inst = load(&vm, "function g(ev, ctx) ctx.params.list[1] = 0 end");
    assert!(!fails(&vm, &inst, &host, "g", "{}").is_empty());
}

#[test]
fn script_host_state_round_trips() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         ctx.state.n = ctx.state.n + 1\n\
         ctx.state.on = true\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", r#"{"n":1,"s":"x"}"#);
    assert_eq!(
        state_of(&done),
        serde_json::json!({"n": 2, "s": "x", "on": true})
    );
    // The saved text is the checked text, and it reads back the same way next time.
    let again = ok(&vm, &inst, &host, "f", &done.state);
    assert_eq!(state_of(&again)["n"], 3);
}

#[test]
fn script_host_state_refuses_a_nested_table() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) ctx.state.t = {1} end");
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("ctx.state"));
}

#[test]
fn script_host_state_refuses_a_metatable() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) setmetatable(ctx.state, {__index = function() return 1 end}) end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("metatable"));
}

#[test]
fn script_host_state_refuses_too_many_keys() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         for i = 1, 33 do ctx.state['k' .. i] = i end\n\
         end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("32 keys"));
}

#[test]
fn script_host_state_refuses_a_long_string() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) ctx.state.s = string.rep('a', 300) end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("256"));
}

#[test]
fn script_host_state_refuses_a_bad_name() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) ctx.state['2x'] = 1 end");
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("ctx.state"));
}

#[test]
fn script_host_state_is_not_saved_on_failure() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) ctx.state.n = 9 error('stop') end");
    let err = run(
        &vm,
        &inst,
        &host,
        "f",
        r#"{"n":1}"#,
        &event(Kind::Tick, 1),
        BUDGET,
    );
    assert!(err.is_err());
}

/// A host with a block, a player to move and a prop to set, for the action tests.
fn action_host() -> FakeHost {
    let mut blocks = HashMap::new();
    blocks.insert([6, 0, 6], "stone".to_owned());
    FakeHost {
        blocks,
        players: vec![PlayerInfo {
            id: 3,
            name: "Ann".to_owned(),
            at: [6.0, 1.0, 5.0],
        }],
        props: vec![PropInfo {
            id: 4,
            state: 0,
            variant: 0,
            channel: Some(7),
            at: [0.0, 1.0, 0.0],
        }],
        ..FakeHost::default()
    }
}

#[test]
fn script_host_actions_buffer_their_fields() {
    let vm = fake_vm();
    let host = action_host();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.props.set_state(4, 2)\n\
         vox.channel.send(7, 1)\n\
         vox.notice('hi', 3)\n\
         vox.players.move(3, 6.5, 1, 6.5)\n\
         vox.players.send_through(3, 'north')\n\
         vox.objective.complete('boss')\n\
         vox.objective.reset()\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        done.actions,
        vec![
            Action::SetPropState {
                prop: EntityId(4),
                state: 2
            },
            Action::ChannelSend {
                channel: 7,
                state: 1
            },
            Action::Notice {
                text: "hi".to_owned(),
                player: Some(3)
            },
            Action::Move {
                player: 3,
                at: [6.5, 1.0, 6.5]
            },
            Action::Through {
                player: 3,
                portal: "north".to_owned()
            },
            Action::ObjectiveComplete {
                name: Some("boss".to_owned())
            },
            Action::ObjectiveReset,
        ]
    );
}

#[test]
fn script_host_set_and_fill_buffer_their_boxes() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.blocks.set(1, 2, 3, 'stone')\n\
         vox.blocks.fill({x=0,y=0,z=0}, {x=1,y=0,z=0}, 'gold')\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        done.actions,
        vec![
            Action::SetBlock {
                cell: [1, 2, 3],
                name: "stone".to_owned()
            },
            Action::Fill {
                min: [0, 0, 0],
                max: [1, 0, 0],
                name: "gold".to_owned()
            },
        ]
    );
}

#[test]
fn script_host_actions_refuse_bad_arguments() {
    let vm = fake_vm();
    let host = action_host();
    let cases = [
        ("vox.blocks.set(1.5, 0, 0, 'a')", "vox.blocks.set"),
        (
            "vox.blocks.fill({x=2,y=0,z=0}, {x=1,y=0,z=0}, 'a')",
            "above",
        ),
        ("vox.props.set_state(-1, 1)", "vox.props.set_state"),
        ("vox.channel.send(70000, 1)", "vox.channel.send"),
        ("vox.players.move(3, 0/0, 1, 1)", "finite"),
        ("vox.notice(5)", "vox.notice"),
        ("vox.objective.complete(5)", "vox.objective.complete"),
    ];
    for (i, (src, want)) in cases.iter().enumerate() {
        let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains(want), "case {i}: {msg}");
    }
}

#[test]
fn script_host_judge_refusal_applies_nothing() {
    let vm = fake_vm();
    let host = action_host();
    // The third of four actions names a prop that is not there, so the call fails and hands
    // back no actions: the first two are not applied either.
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.blocks.set(1, 0, 0, 'stone')\n\
         vox.blocks.set(2, 0, 0, 'stone')\n\
         vox.props.set_state(99, 1)\n\
         vox.blocks.set(3, 0, 0, 'stone')\n\
         end",
    );
    let msg = fails(&vm, &inst, &host, "f", "{}");
    assert!(msg.contains("vox.props.set_state"), "{msg}");
    assert!(msg.contains("no such prop"), "{msg}");
    let res = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 5), BUDGET);
    assert!(res.is_err(), "a refused batch is not handed back");
}

#[test]
fn script_host_pack_refuses_block_edits() {
    let vm = fake_vm();
    let host = action_host();
    let auth = Authority::Pack {
        pack: "pack-a".to_owned(),
    };
    let who = Who {
        host: &host,
        auth: &auth,
        queued: Queued::default(),
    };
    for src in [
        "function f(ev, ctx) vox.blocks.set(1, 0, 0, 'stone') end",
        "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=1,y=0,z=0}, 'stone') end",
    ] {
        let inst = load(&vm, src);
        let err = run_as(&vm, &inst, &who, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect_err("a pack may not edit blocks")
            .to_string();
        assert!(err.contains("not allowed"), "{err}");
    }
}

#[test]
fn script_host_rate_refusal_applies_nothing() {
    let vm = fake_vm();
    let mut host = action_host();
    host.cell_room = Some(2);
    // Three cells would change and the room is two: the whole batch is refused.
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=2,y=0,z=0}, 'gold') end",
    );
    let msg = fails(&vm, &inst, &host, "f", "{}");
    assert!(msg.contains("rate limit"), "{msg}");
    // A set that changes nothing is no change, so it is not charged and succeeds.
    let same = load(
        &vm,
        "function g(ev, ctx) vox.blocks.set(6, 0, 6, 'stone') end",
    );
    let done = ok(&vm, &same, &host, "g", "{}");
    assert_eq!(done.actions.len(), 1);
}

#[test]
fn script_host_notice_rate_refusal_applies_nothing() {
    let vm = fake_vm();
    let mut host = action_host();
    host.notice_room = Some(0);
    let inst = load(&vm, "function f(ev, ctx) vox.notice('hi', 3) end");
    let msg = fails(&vm, &inst, &host, "f", "{}");
    assert!(msg.contains("rate limit"), "{msg}");
}

#[test]
fn script_host_actions_cap_32_a_call() {
    let vm = fake_vm();
    let host = action_host();
    let inst = load(
        &vm,
        "function f(ev, ctx) for i = 1, 32 do vox.channel.send(7, 1) end end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(done.actions.len(), 32);
    let inst = load(
        &vm,
        "function g(ev, ctx) for i = 1, 33 do vox.channel.send(7, 1) end end",
    );
    let msg = fails(&vm, &inst, &host, "g", "{}");
    assert!(msg.contains("32 actions"), "{msg}");
}

#[test]
fn script_host_block_cells_cap_512_a_call() {
    let vm = fake_vm();
    let host = FakeHost::default();
    // A 8 x 8 x 8 box is 512 cells: the most a call may ask to change.
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=7,y=7,z=7}, 'gold') end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(done.actions.len(), 1);
    // One more cell is past the cap, whether it is a set or part of a larger fill.
    let inst = load(
        &vm,
        "function g(ev, ctx)\n\
         vox.blocks.fill({x=0,y=0,z=0}, {x=7,y=7,z=7}, 'gold')\n\
         vox.blocks.set(0, 0, 0, 'gold')\n\
         end",
    );
    let msg = fails(&vm, &inst, &host, "g", "{}");
    assert!(msg.contains("512"), "{msg}");
    let inst = load(
        &vm,
        "function h(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=5,y=9,z=9}, 'gold') end",
    );
    assert!(fails(&vm, &inst, &host, "h", "{}").contains("512"));
}

#[test]
fn script_host_notices_moves_and_doorways_cap_4_a_call() {
    let vm = fake_vm();
    let host = action_host();
    for (src, what) in [
        ("vox.notice('a', 3)", "vox.notice"),
        ("vox.players.move(3, 6.5, 1, 6.5)", "vox.players.move"),
        (
            "vox.players.send_through(3, 'north')",
            "vox.players.send_through",
        ),
        ("vox.players.damage(3, 5)", "vox.players.damage"),
        ("vox.players.heal(3, 5)", "vox.players.heal"),
    ] {
        // Four are a call's most; the fifth is refused as it is asked for.
        let inst = load(
            &vm,
            &format!("function g(ev, ctx) for i = 1, 5 do {src} end end"),
        );
        let msg = fails(&vm, &inst, &host, "g", "{}");
        assert!(
            msg.contains("4 of this action") && msg.contains(what),
            "{what}: {msg}"
        );
    }
}

#[test]
fn health_script_damage_and_heal_buffer_their_amounts() {
    let vm = fake_vm();
    let host = action_host();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.players.damage(3, 5)\n\
         vox.players.heal(3, 2.0)\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        done.actions,
        vec![
            Action::Damage {
                player: 3,
                half_hearts: 5
            },
            Action::Heal {
                player: 3,
                half_hearts: 2
            },
        ]
    );
    // four of each kind in one call are both allowed: each kind has its own 4
    let inst = load(
        &vm,
        "function f(ev, ctx) for i = 1, 4 do vox.players.damage(3, 1) vox.players.heal(3, 1) end end",
    );
    assert_eq!(ok(&vm, &inst, &host, "f", "{}").actions.len(), 8);
    for (src, want) in [
        ("vox.players.damage(3, 0)", "1 to 20"),
        ("vox.players.heal(3, 21)", "1 to 20"),
        ("vox.players.damage(3, 2.5)", "whole number"),
        ("vox.players.heal(-1, 2)", "vox.players.heal"),
    ] {
        let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains(want), "{src}: {msg}");
    }
}

#[test]
fn health_script_pack_may_not_hurt_or_heal() {
    let vm = fake_vm();
    let host = action_host();
    let auth = Authority::Pack {
        pack: "pack-a".to_owned(),
    };
    let who = Who {
        host: &host,
        auth: &auth,
        queued: Queued::default(),
    };
    for src in [
        "function f(ev, ctx) vox.players.damage(3, 5) end",
        "function f(ev, ctx) vox.players.heal(3, 5) end",
    ] {
        let inst = load(&vm, src);
        let err = run_as(&vm, &inst, &who, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect_err("a pack may not hurt or heal")
            .to_string();
        assert!(err.contains("not allowed"), "{err}");
    }
}

#[test]
fn script_host_after_buffers_its_requests() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.after(1.5, 'later', 'x')\n\
         vox.after(2, 'again')\n\
         vox.after(3, 'flag', true)\n\
         vox.after(4, 'count', 7)\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(
        done.after,
        vec![
            After {
                seconds: 1.5,
                func: "later".to_owned(),
                arg: Some(Arg::Text("x".to_owned())),
            },
            After {
                seconds: 2.0,
                func: "again".to_owned(),
                arg: None,
            },
            After {
                seconds: 3.0,
                func: "flag".to_owned(),
                arg: Some(Arg::Bool(true)),
            },
            After {
                seconds: 4.0,
                func: "count".to_owned(),
                arg: Some(Arg::Number(7.0)),
            },
        ]
    );
}

#[test]
fn script_host_after_refuses_bad_requests() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let cases = [
        ("vox.after(0.05, 'f')", "seconds"),
        ("vox.after(3601, 'f')", "seconds"),
        ("vox.after(1, '')", "function name"),
        ("vox.after(1, 'f', string.rep('a', 65))", "64 bytes"),
        ("vox.after(1, 'f', {})", "boolean, a number or a string"),
    ];
    for (i, (src, want)) in cases.iter().enumerate() {
        let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains(want), "case {i}: {msg}");
    }
}

#[test]
fn script_host_after_caps_the_queue_per_trigger_and_per_world() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.after(1, 'a') vox.after(1, 'a') end",
    );
    // Seven pending for this trigger leave one room: the second request is refused.
    let seven = Who {
        host: &host,
        auth: &Authority::World,
        queued: Queued {
            trigger: 7,
            world: 7,
        },
    };
    let msg = run_as(&vm, &inst, &seven, "f", "{}", &event(Kind::Tick, 5), BUDGET)
        .expect_err("the trigger's queue is full")
        .to_string();
    assert!(msg.contains("8 pending"), "{msg}");
    // Two pending for the world with 255 pending leave one room: the second is refused.
    let full = Who {
        host: &host,
        auth: &Authority::World,
        queued: Queued {
            trigger: 0,
            world: 255,
        },
    };
    let msg = run_as(&vm, &inst, &full, "f", "{}", &event(Kind::Tick, 5), BUDGET)
        .expect_err("the world's queue is full")
        .to_string();
    assert!(msg.contains("256 pending"), "{msg}");
    // With room to spare, both requests are kept.
    let room = Who {
        host: &host,
        auth: &Authority::World,
        queued: Queued {
            trigger: 6,
            world: 254,
        },
    };
    let (done, _) = run_as(&vm, &inst, &room, "f", "{}", &event(Kind::Tick, 5), BUDGET)
        .expect("two requests fit");
    assert_eq!(done.after.len(), 2);
}

#[test]
fn script_host_log_keeps_8_lines_of_200_characters() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx)\n\
         vox.log(string.rep('a', 300))\n\
         for i = 1, 8 do vox.log('b') end\n\
         end",
    );
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(done.logs.len(), 8);
    assert_eq!(done.logs[0].chars().count(), 200);
    assert_eq!(done.logs[1], "b");
}

#[test]
fn script_host_log_strips_control_characters() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(&vm, "function f(ev, ctx) vox.log('a\\nb\\tc') end");
    let done = ok(&vm, &inst, &host, "f", "{}");
    assert_eq!(done.logs, vec!["abc".to_owned()]);
    let bad = load(&vm, "function g(ev, ctx) vox.log(5) end");
    assert!(fails(&vm, &bad, &host, "g", "{}").contains("expected a string"));
}

#[test]
fn script_host_vox_is_not_left_by_load() {
    let vm = fake_vm();
    let inst = load(&vm, "function f(ev, ctx) end");
    assert!(inst.env().raw_get::<Value>("vox").expect("a read").is_nil());
}

#[test]
fn script_host_whole_numbers_stop_at_2_to_the_53() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) vox.props.get(9007199254740994) end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("whole number"));
}

#[test]
fn script_host_state_refuses_a_long_name_before_copying_it() {
    let vm = fake_vm();
    let host = FakeHost::default();
    let inst = load(
        &vm,
        "function f(ev, ctx) ctx.state[string.rep('k', 33)] = 1 end",
    );
    assert!(fails(&vm, &inst, &host, "f", "{}").contains("Luau name"));
}

/// The function paths a definition file declares under `declare vox`, as `group.name` (a
/// function at the top is just `name`). Read line by line: `name: (` is a function, `name: {`
/// opens a table, and braces are counted, so a type inside a signature closes nothing early.
fn declared_paths(src: &str) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    let mut groups: Vec<String> = Vec::new();
    let mut depth: i64 = 0;
    let mut started = false;
    for raw in src.lines() {
        // A `--` comment ends a line; no declaration has `--` in it.
        let line = raw.split("--").next().unwrap_or("").trim();
        if !started {
            if line.starts_with("declare vox:") {
                started = true;
            } else {
                continue;
            }
        }
        if let Some((name, rest)) = line.split_once(':') {
            let name = name.trim();
            let rest = rest.trim();
            let plain = !name.is_empty()
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if plain {
                if rest.starts_with('(') {
                    let mut path = groups.join(".");
                    if !groups.is_empty() {
                        path.push('.');
                    }
                    path.push_str(name);
                    out.insert(path);
                } else if rest.starts_with('{') {
                    groups.push(name.to_owned());
                }
            }
        }
        depth += line.matches('{').count() as i64 - line.matches('}').count() as i64;
        // A table's group ends when its brace closes.
        while !groups.is_empty() && groups.len() as i64 >= depth {
            groups.pop();
        }
        if started && depth == 0 {
            break;
        }
    }
    if !started || depth != 0 {
        return Err("no closed `declare vox` table".to_owned());
    }
    Ok(out)
}

#[test]
fn script_host_definition_file_matches() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/scripting/vox.d.luau");
    let src = std::fs::read_to_string(path).expect("the definition file is read");
    let declared = declared_paths(&src).expect("the definition file parses");
    assert!(declared.contains("blocks.set") && declared.contains("log"));

    // A script walks the `vox` table with pairs during a call and writes each entry to its
    // state as "path:type", under keys p1, p2, ... (names the state accepts).
    let vm = fake_vm();
    let inst = load(
        &vm,
        "function walk(ev, ctx)\n\
         local n = 0\n\
         for group, entry in pairs(vox) do\n\
         if type(entry) == 'table' then\n\
         for name, f in pairs(entry) do\n\
         n = n + 1\n\
         ctx.state['p' .. n] = group .. '.' .. name .. ':' .. type(f)\n\
         end\n\
         else\n\
         n = n + 1\n\
         ctx.state['p' .. n] = group .. ':' .. type(entry)\n\
         end\n\
         end\n\
         end",
    );
    let done = ok(&vm, &inst, &FakeHost::default(), "walk", "{}");
    let state = state_of(&done);
    let mut registered = BTreeSet::new();
    for entry in state.as_object().expect("a state object").values() {
        let text = entry.as_str().expect("a string");
        let (name, kind) = text.split_once(':').expect("path:type");
        assert_eq!(kind, "function", "vox.{name} is not a function");
        registered.insert(name.to_owned());
    }
    assert!(registered.contains("blocks.set") && registered.contains("log"));
    let only_declared: Vec<&String> = declared.difference(&registered).collect();
    let only_registered: Vec<&String> = registered.difference(&declared).collect();
    assert!(
        only_declared.is_empty() && only_registered.is_empty(),
        "declared but not registered: {only_declared:?}; registered but not declared: {only_registered:?}"
    );
}
