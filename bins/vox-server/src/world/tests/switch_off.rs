//! The switch-off (scripting.md, "Failure and switch-off"; B11a): a trigger with too many
//! failures, a script that does not load, a memory bomb, or a tick that runs out of budget is
//! switched off by a Put as "script"; an editor's Put that enables it again starts afresh.

use crate::world::*;
use vox_core::trigger::{On, Trigger, Watch};

/// A database for one test, in a directory of its own.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-switch-off-unit-{}", std::process::id()));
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

/// `open` with the roomy tick budget, for the tests that are about what a script does and not about
/// time: under load a call can spend more than the real 2 ms of CPU, which stops it with a deadline
/// failure before the failure the test waits for (the memory bomb's "out of memory").
fn open_roomy(db: &str) -> WorldState {
    let mut s = open(db);
    s.script_budget = ROOMY_BUDGET;
    s
}

/// A trigger that calls its script every second (10 script ticks).
fn timer(name: &str, script: [u8; 16]) -> Trigger {
    Trigger {
        name: name.into(),
        watch: Watch::Timer { every_s: 1 },
        on: vec![On::Tick],
        script,
        func: "on_event".into(),
        params: "{}".into(),
        owner: None,
        enabled: true,
        off: None,
    }
}

/// Puts a trigger entity and syncs the index, as an edit does.
fn put(s: &mut WorldState, t: Trigger) -> EntityId {
    let id = s.entities.put(1, 0, "t".into(), None, None, Component::Trigger(t)).unwrap();
    s.script_sync(id);
    id
}

/// An editor's Put of trigger `id` as `t`, the way an edit lands (`script_sync` after the put).
fn edit(s: &mut WorldState, id: EntityId, t: Trigger) {
    let seq = s.seq + 1;
    s.seq = seq;
    s.entities.put(seq, 0, "editor".into(), Some(1), Some(id), Component::Trigger(t)).unwrap();
    s.script_sync(id);
}

/// The trigger's saved state, as its script left it (`{}` before any call that succeeded).
fn state_of(s: &WorldState, id: EntityId) -> serde_json::Value {
    let data = s.scripts.state(&format!("e{}", id.0)).map_or_else(|| "{}".to_owned(), |t| t.data.clone());
    serde_json::from_str(&data).unwrap()
}

fn trigger_of(s: &WorldState, id: EntityId) -> Trigger {
    match s.entities.map.get(&id) {
        Some((_, Component::Trigger(t))) => t.clone(),
        other => panic!("not a trigger: {}", other.is_some()),
    }
}

fn failures(s: &WorldState, id: EntityId) -> u32 {
    s.script_failures.get(&id).copied().unwrap_or(0)
}

/// Steps the script tick until `done` holds, at most 2000 steps.
fn steps_until(s: &mut WorldState, what: &str, done: impl Fn(&WorldState) -> bool) {
    for _ in 0..2000 {
        if done(s) {
            return;
        }
        s.script_step();
    }
    panic!("{what} never happened");
}

const FAIL_SRC: &str = "function on_event(ev, ctx)\n  error(\"boom\")\nend\n";
const COUNT_SRC: &str = "function on_event(ev, ctx)\n  ctx.state.n = (ctx.state.n or 0) + 1\nend\n";
// big tables made in one step each (the sandbox caps table.create at 4096), so the VM's 8 MB runs
// out within a few calls (small entries are too slow in a debug build); the test gives its world
// the roomy budget, so a loaded machine cannot stop a call at the deadline before the memory does
const BOMB_SRC: &str = "local cache = {}\nfunction on_event(ev, ctx)\n  for i = 1, 25 do\n    cache[#cache + 1] = table.create(4096, 1)\n  end\nend\n";

#[test]
fn switch_off_five_errors_in_a_row_switch_the_trigger_off() {
    let mut s = open_roomy(&db("five-errors"));
    let hash = s.scripts.add_script(FAIL_SRC.as_bytes()).unwrap();
    let id = put(&mut s, timer("altar", hash));
    steps_until(&mut s, "the fifth failure", |s| failures(s, id) >= 5);
    let t = trigger_of(&s, id);
    assert!(!t.enabled, "the trigger is still on");
    let off = t.off.clone().unwrap_or_default();
    assert!(off.starts_with("too many errors (") && off.ends_with(')'), "reason: {off}");
    assert!(off.contains("boom"), "the last error is not in the reason: {off}");
    assert!(!s.script_insts.contains_key(&id), "the instance was kept");
    // it stops running: no more calls, no more failures
    let before = failures(&s, id);
    for _ in 0..50 {
        s.script_step();
    }
    assert_eq!(failures(&s, id), before, "the switched-off trigger still ran");
}

#[test]
fn switch_off_a_script_that_does_not_load_switches_off_at_once() {
    let mut s = open_roomy(&db("compile"));
    let hash = s.scripts.add_script("error(\"nope\")\nfunction on_event(ev, ctx) end\n".as_bytes()).unwrap();
    let id = put(&mut s, timer("gate", hash));
    steps_until(&mut s, "the switch-off", |s| !trigger_of(s, id).enabled);
    let off = trigger_of(&s, id).off.unwrap_or_default();
    assert!(off.starts_with("would not compile (") && off.contains("nope"), "reason: {off}");
    assert_eq!(failures(&s, id), 1, "a load that fails is one failure");
}

#[test]
fn switch_off_a_memory_bomb_switches_off_only_the_blamed_trigger() {
    let mut s = open_roomy(&db("bomb"));
    let bomb = s.scripts.add_script(BOMB_SRC.as_bytes()).unwrap();
    let count = s.scripts.add_script(COUNT_SRC.as_bytes()).unwrap();
    let bad = put(&mut s, timer("bomb", bomb));
    let good = put(&mut s, timer("counter", count));
    steps_until(&mut s, "the bomb's switch-off", |s| !trigger_of(s, bad).enabled);
    assert_eq!(trigger_of(&s, bad).off.as_deref(), Some("out of memory"));
    assert!(trigger_of(&s, good).enabled, "the other trigger was switched off too");
    // the other trigger keeps running after the bomb is gone
    let n0 = state_of(&s, good)["n"].as_u64().unwrap_or(0);
    for _ in 0..40 {
        s.script_step();
    }
    let n1 = state_of(&s, good)["n"].as_u64().unwrap_or(0);
    assert!(n1 > n0, "the other trigger stopped running ({n0} to {n1})");
}

#[test]
fn switch_off_a_re_enable_resets_the_failure_window() {
    let mut s = open_roomy(&db("re-enable"));
    let hash = s.scripts.add_script(FAIL_SRC.as_bytes()).unwrap();
    let id = put(&mut s, timer("altar", hash));
    steps_until(&mut s, "the first switch-off", |s| !trigger_of(s, id).enabled);
    let base = failures(&s, id);
    let mut t = trigger_of(&s, id);
    t.enabled = true;
    t.off = None;
    edit(&mut s, id, t);
    assert!(trigger_of(&s, id).enabled, "the Put did not enable it");
    // four more failures are inside a fresh window, so the trigger stays on
    steps_until(&mut s, "four failures after the re-enable", |s| failures(s, id) >= base + 4);
    assert!(trigger_of(&s, id).enabled, "the window was not reset: switched off after four");
    steps_until(&mut s, "the second switch-off", |s| !trigger_of(s, id).enabled);
    assert!(failures(&s, id) >= base + 5, "it did not run again");
}

#[test]
fn switch_off_the_reason_is_never_longer_than_max_off() {
    let mut s = open_roomy(&db("long"));
    let hash = s.scripts.add_script("function on_event(ev, ctx)\n  error(string.rep(\"x\", 300))\nend\n".as_bytes()).unwrap();
    let id = put(&mut s, timer("long", hash));
    steps_until(&mut s, "the switch-off", |s| !trigger_of(s, id).enabled);
    let t = trigger_of(&s, id);
    let off = t.off.clone().unwrap_or_default();
    assert!(off.chars().count() <= vox_core::trigger::MAX_OFF, "{} characters", off.chars().count());
    assert!(off.starts_with("too many errors (script:") && off.contains("xxx"), "reason: {off}");
    assert_eq!(t.validate(), Ok(()), "validate would refuse the runtime's own Put");
    // the cut is on the message, never on the head
    let long = switch_reason("would not compile", Some(&"y".repeat(500)));
    assert_eq!(long.chars().count(), vox_core::trigger::MAX_OFF);
    assert!(long.starts_with("would not compile (y"));
    assert_eq!(switch_reason("too slow", None), "too slow");
}

#[test]
fn switch_off_is_versioned_and_told_to_the_owners_players() {
    let mut s = open_roomy(&db("owner"));
    let hash = s.scripts.add_script(FAIL_SRC.as_bytes()).unwrap();
    let mut t = timer("altar", hash);
    t.owner = Some(7);
    let id = put(&mut s, t);
    let (tx, mut rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Owner".into(), vec![], Some(7), Some([0.5, 3.0, 0.5]), None);
    let seq = s.seq;
    steps_until(&mut s, "the switch-off", |s| !trigger_of(s, id).enabled);
    assert!(s.seq > seq, "the switch-off was not a change");
    let mut told = Vec::new();
    while let Ok(Message::Binary(b)) = rx.try_recv() {
        if let ToClient::Notice { text } = wire::decode(&b).unwrap() {
            told.push(text);
        }
    }
    assert!(told.iter().any(|t| t.starts_with("Trigger 'altar' was switched off: too many errors (")), "told: {told:?}");
}

#[test]
fn switch_off_failures_outside_the_window_do_not_count() {
    let mut ix = crate::triggers::Index::default();
    let id = EntityId(9);
    // five failures 600 ticks apart from the first do not make a window (the window is 600 ticks)
    for t in [0, 1, 2, 3] {
        assert!(!ix.record_failure(t, id));
    }
    assert!(!ix.record_failure(600, id), "a fifth failure 600 ticks after the first counted");
    assert!(!ix.record_failure(601, id));
    assert!(!ix.record_failure(602, id));
    assert!(!ix.record_failure(603, id));
    assert!(ix.record_failure(604, id), "five within the window did not count");
}

/// A handler (`handler`, its name) whose one call has a long straight-line stretch: a string of
/// 64 KiB doubled `doublings` times (`string.rep` stops at 64 KiB, so the length comes from `..`),
/// built by the top level at load, not by the call, and compared with a copy of itself that differs
/// at the end, 10,000 times (two equal strings that are one object are not compared at all). The
/// comparisons are the call's whole cost, so the tick budget cannot run out in setup. `r=x<y` is six bytes a line, so the
/// source stays under the 64 KiB cap. Straight-line code has no interrupt point, so the meter
/// cannot stop it.
pub(super) fn slow_src(handler: &str, doublings: u32) -> String {
    let mut src = format!(
        "local a = string.rep('a', 65536)\nfor _ = 1, {doublings} do a = a .. a end\nlocal x = a\nlocal y = a .. 'b'\nfunction {handler}(ev, ctx)\nlocal r\n"
    );
    for _ in 0..10_000 {
        src.push_str("r=x<y\n");
    }
    src.push_str("end\n");
    src
}

#[test]
fn switch_off_a_call_that_overruns_far_past_its_deadline_is_switched_off_at_once() {
    let mut s = open(&db("too-slow"));
    // "far" is 100 budgets: at 1 ms that is 100 ms, which the stretch (some 300 ms of CPU) clears by
    // a wide margin, so the test does not depend on how fast this machine is
    s.script_budget = std::time::Duration::from_millis(1);
    // a 2 MiB string: the world VM's limit is 8 MiB, and a doubling briefly holds two copies
    let src = slow_src("on_event", 5);
    assert!(src.len() < vox_format::script::MAX_SCRIPT, "the test script is {} bytes", src.len());
    let hash = s.scripts.add_script(src.as_bytes()).unwrap();
    // loaded here, under a deadline of its own, so the strings are built before the tick: the
    // first call is then the straight-line stretch alone. Under load the tick's 2 ms could run
    // out in the setup, and the call would fail before it reached the stretch.
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let (inst, _) = crate::scripting::Instance::load(&s.script_vm, &hex, &src, crate::scripting::CALL_POINTS, Deadline::after(std::time::Duration::from_secs(60))).expect("the script loads");
    let id = put(&mut s, timer("slow", hash));
    // the trigger keeps this instance, so its first call does not load (and build) it again
    s.script_insts.insert(id, (hash, inst));
    steps_until(&mut s, "the switch-off", |s| !trigger_of(s, id).enabled);
    assert_eq!(trigger_of(&s, id).off.as_deref(), Some("too slow"), "the reason");
    // a stretch with no charge in it ends without the meter's deadline error, so the call may
    // count no failure; it is the overrun that switches it off
    let first = failures(&s, id);
    assert!(first <= 1, "the first call is the only call");
    assert!(!s.script_insts.contains_key(&id), "the instance was kept");
    // a timer that is on fires every ten ticks, so fifty more ticks would call it five times
    for _ in 0..50 {
        s.script_step();
    }
    assert_eq!(failures(&s, id), first, "the switched-off trigger was called again");
    assert!(!trigger_of(&s, id).enabled, "a switched-off trigger came back on");
}

#[test]
fn switch_off_overran_badly_is_more_than_ten_budgets_past_the_deadline() {
    let budget = std::time::Duration::from_millis(2);
    assert!(!overran_badly(std::time::Duration::ZERO, budget), "on time");
    assert!(!overran_badly(budget * 10, budget), "exactly ten budgets past is not badly");
    assert!(overran_badly(budget * 10 + std::time::Duration::from_micros(1), budget), "past ten budgets");
    assert!(!overran_badly(budget * 5, budget), "five budgets past is a stall, not a trigger's fault");
    assert_eq!(overran(budget * 50, budget), Overran::Badly, "badly: off only the second time");
    assert_eq!(overran(budget * 100 + std::time::Duration::from_micros(1), budget), Overran::Far, "far: off at once");
}

#[test]
fn switch_off_hogging_needs_forty_of_the_last_fifty_ticks() {
    let mut ix = crate::triggers::Index::default();
    let heavy = EntityId(2);
    let ms = std::time::Duration::from_millis;
    // 39 ticks out of the budget in fifty: one short, so nothing is switched off
    for i in 0..50 {
        assert_eq!(ix.hogged(i >= 11, &[(heavy, ms(2))]), None, "tick {i}");
    }
}

#[test]
fn switch_off_one_quick_tick_in_fifty_does_not_dodge_the_hog_rule() {
    let mut ix = crate::triggers::Index::default();
    let (light, heavy) = (EntityId(1), EntityId(2));
    let ms = std::time::Duration::from_millis;
    // tick 0 is quick and the other 49 run out of the budget: a streak would never end, a window does
    let mut hit = None;
    for i in 0..50 {
        let out = i != 0;
        let spent = if out { vec![(light, ms(1)), (heavy, ms(2))] } else { vec![(light, ms(1))] };
        hit = hit.or(ix.hogged(out, &spent));
    }
    // heavy used 49 × 2 ms, light 50 × 1 ms
    assert_eq!(hit, Some(heavy), "the heaviest over the window is switched off");
    assert_eq!(ix.hogged(true, &[]), None, "the window starts again");
}

#[test]
fn switch_off_forty_of_fifty_hogs_and_the_window_starts_again() {
    let mut ix = crate::triggers::Index::default();
    let heavy = EntityId(2);
    let ms = std::time::Duration::from_millis;
    let hits: Vec<Option<EntityId>> = (0..50).map(|i| ix.hogged(i >= 10, &[(heavy, ms(2))])).collect();
    assert_eq!(hits.iter().flatten().count(), 1, "one hog in fifty ticks");
    assert_eq!(hits[49], Some(heavy), "the hog is on the fiftieth tick");
    assert_eq!(ix.hogged(true, &[]), None, "the window starts again");
}

#[test]
fn switch_off_three_bad_overruns_switch_the_trigger_off_within_the_decay() {
    let mut s = open(&db("strikes"));
    let hash = s.scripts.add_script("function on_event(ev, ctx) end".as_bytes()).unwrap();
    let id = put(&mut s, timer("slow", hash));
    // ten budgets and more past the deadline, but under a hundred: a strike, not off at once
    let bad = std::time::Duration::from_millis(40);
    s.script_too_slow(id, bad);
    assert!(trigger_of(&s, id).enabled, "one strike switched it off");
    s.script_too_slow(id, bad);
    assert!(trigger_of(&s, id).enabled, "two strikes switched it off");
    // 36,000 ticks on, one of the two strikes is forgiven: this one makes two, not three
    s.script_tick += crate::triggers::STRIKE_DECAY_TICKS;
    s.script_too_slow(id, bad);
    assert!(trigger_of(&s, id).enabled, "a decayed strike still counted");
    s.script_too_slow(id, bad);
    assert!(!trigger_of(&s, id).enabled, "the third strike within the decay did not switch it off");
    assert_eq!(trigger_of(&s, id).off.as_deref(), Some("too slow"), "the reason");
}
