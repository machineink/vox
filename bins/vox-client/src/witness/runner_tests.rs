//! The witness runner's tests: conditions, commands, the log and the script rules.

use super::*;

fn facts<'a>(status: &'a str, world: &'a str, url: &'a str, pos: [f32; 3]) -> Facts<'a> {
    Facts {
        ready: true,
        travelling: false,
        status,
        world,
        url,
        pos,
        ..Facts::default()
    }
}

fn cond(negated: bool, kind: CondKind) -> Cond {
    Cond { negated, kind }
}

#[test]
fn witness_runner_holds_each_condition() {
    let f = Facts {
        ready: true,
        travelling: false,
        status: "In Limbo",
        world: "Limbo",
        url: "wss://vox.fail/w/7780/ws",
        pos: [1.0, 2.0, 2.0],
        ..Facts::default()
    };
    assert!(holds(&cond(false, CondKind::Ready), &f));
    assert!(!holds(&cond(false, CondKind::Travelling), &f));
    assert!(holds(&cond(false, CondKind::Status("In".into())), &f));
    assert!(holds(&cond(false, CondKind::World("Lim".into())), &f));
    assert!(holds(&cond(false, CondKind::Url("/w/7780".into())), &f));
    // 1, 2, 2 is 3 blocks from the origin
    assert!(holds(&cond(false, CondKind::Near { x: 0.0, y: 0.0, z: 0.0, r: 3.0 }), &f));
    assert!(!holds(&cond(false, CondKind::Near { x: 0.0, y: 0.0, z: 0.0, r: 2.9 }), &f));
}

#[test]
fn witness_runner_not_negates_any_condition() {
    let f = facts("In Limbo", "Limbo", "", [0.0; 3]);
    assert!(!holds(&cond(true, CondKind::Ready), &f));
    assert!(holds(&cond(true, CondKind::Travelling), &f));
    assert!(!holds(&cond(true, CondKind::Status("In".into())), &f));
    assert!(holds(&cond(true, CondKind::Url("/w/".into())), &f));
}

#[test]
fn witness_runner_status_is_a_prefix() {
    // a failed trip reads "Can't reach the world: ..."; `status In` must not hold for it
    let failed = facts("Can't reach the world: refused", "Limbo", "", [0.0; 3]);
    assert!(!holds(&cond(false, CondKind::Status("In".into())), &failed));
    assert!(holds(&cond(false, CondKind::Status("Can't reach".into())), &failed));
    assert!(!holds(&cond(false, CondKind::Status("reach".into())), &failed));
}

#[test]
fn witness_runner_commands_match_the_world() {
    // commands.rs: goto:x:y:z, look:yaw:pitch, walk:x:y:seconds (x right, y forward), portal:<name>
    assert_eq!(goto_command(0.0, -24000.0, 0.5), "goto:0:-24000:0.5");
    assert_eq!(look_command(90.0, -10.0), "look:90:-10");
    assert_eq!(walk_command(Dir::Forward, 4.0), "walk:0:1:4");
    assert_eq!(walk_command(Dir::Back, 1.0), "walk:0:-1:1");
    assert_eq!(walk_command(Dir::Left, 2.0), "walk:-1:0:2");
    assert_eq!(walk_command(Dir::Right, 3.0), "walk:1:0:3");
    assert_eq!(portal_command("home"), "portal:home");
}

#[test]
fn witness_runner_through_warns_without_a_move() {
    assert!(through_warning(false).is_some_and(|w| w.contains("no goto or walk")));
    assert_eq!(through_warning(true), None);
}

#[test]
fn witness_runner_edge_waits_for_its_ask() {
    assert!(edge_may_ask(None, 5.0));
    assert!(!edge_may_ask(Some(5.0), 9.9));
    assert!(edge_may_ask(Some(5.0), 15.0));
}

#[test]
fn witness_runner_exit_codes() {
    assert_eq!(exit_code(&Verdict::Held), 0);
    assert_eq!(exit_code(&Verdict::Failed("timed out after 30 s".into())), 1);
    assert_eq!(exit_code(&Verdict::Error("line 3: unknown command".into())), 2);
    assert!(AppExit::from_code(exit_code(&Verdict::Held)).is_success());
    assert!(AppExit::from_code(exit_code(&Verdict::Failed(String::new()))).is_error());
}

#[test]
fn witness_runner_log_line_format() {
    let f = facts("In Limbo", "Limbo", "wss://vox.fail/w/7780/ws", [1.0, -2.5, 0.126]);
    let line = step_line(12.5, 14, "until ready 30", &f, "ok");
    assert_eq!(
        line,
        "    12.50s line    14  until ready 30  | world \"Limbo\" url \"wss://vox.fail/w/7780/ws\" pos 1.00 -2.50 0.13 | ok"
    );
    let failed = step_line(0.0, 3, "expect status In", &f, "FAIL: not true now: status In");
    assert!(failed.ends_with("| FAIL: not true now: status In"));
    assert_eq!(event_line(1.0, "all 3 steps held: exit 0"), "     1.00s all 3 steps held: exit 0");
}

#[test]
fn witness_runner_describes_steps_and_conditions() {
    let until = Step::Until {
        cond: cond(true, CondKind::Travelling),
        secs: 60.0,
    };
    assert_eq!(describe(&until), "until not travelling 60");
    let world = Step::Until {
        cond: cond(false, CondKind::World("atlas-home".into())),
        secs: 120.0,
    };
    assert_eq!(describe(&world), "until world atlas-home 120");
    assert_eq!(describe(&Step::Walk { dir: Dir::Forward, secs: 4.0 }), "walk forward 4");
    assert_eq!(describe(&Step::Edge { side: EdgeSide::Down }), "edge down");
    assert_eq!(describe(&Step::Shot { name: "landed".into() }), "shot landed");
}

#[test]
fn witness_runner_script_bytes_are_capped_and_parsed() {
    assert!(check_size(MAX_SCRIPT_BYTES).is_ok());
    assert!(check_size(MAX_SCRIPT_BYTES + 1).is_err());
    let script = script_from_bytes(b"ready\n").err();
    assert!(script.is_some(), "a bare condition is not a command");
    let ok = script_from_bytes(b"until ready 30\nexpect not travelling\n").expect("parses");
    assert_eq!(ok.steps.len(), 2);
    // the parser's error names the line, and the bytes give it on
    let bad = script_from_bytes(b"until ready 30\n\nwait x\n").expect_err("a bad number");
    assert!(bad.starts_with("line 3: "), "{bad}");
    assert!(script_from_bytes(&[0xff, 0xfe]).is_err());
}

/// A run's end is written to its log and its outcome: an app that ends before the script does fails
/// the run ("ended early", exit 1), and a sign-in that is refused is exit 2 (the caller exits).
#[test]
fn an_end_the_script_did_not_reach_fails_the_run() {
    let dir = std::env::temp_dir().join(format!("witness-ended-{}", std::process::id()));
    let script = dir.join("early.witness");
    std::fs::create_dir_all(&dir).expect("a temp folder");
    std::fs::write(&script, "wait 1\nexpect ready\n").expect("a script");
    let out = dir.join("out");
    let runner = Runner::open(&script, &out).expect("opens");
    let outcome = runner.outcome();
    drop(runner);
    assert_eq!(outcome.verdict(), Some(Verdict::Failed("ended early at line 1".into())));
    assert!(!outcome.own(), "the app ended the run, not the script");
    let log = std::fs::read_to_string(out.join(LOG_FILE)).expect("the log");
    assert!(log.contains("ended early") && log.contains("exit 1"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);

    let dir = std::env::temp_dir().join(format!("witness-refused-{}", std::process::id()));
    let script = dir.join("refused.witness");
    std::fs::create_dir_all(&dir).expect("a temp folder");
    std::fs::write(&script, "expect ready\n").expect("a script");
    let out = dir.join("out");
    let mut runner = Runner::open(&script, &out).expect("opens");
    let outcome = runner.outcome();
    runner.refuse("no token");
    drop(runner);
    assert_eq!(outcome.verdict(), Some(Verdict::Error("no token".into())));
    assert!(outcome.own());
    let log = std::fs::read_to_string(out.join(LOG_FILE)).expect("the log");
    assert!(log.contains("sign-in failed: no token: exit 2"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn land_parses_three_numbers_like_goto() {
    let script = parse("land 1.5 -2 0").expect("parses");
    assert_eq!(script.steps[0].1, Step::Land { x: 1.5, y: -2.0, z: 0.0 });
    assert_eq!(describe(&script.steps[0].1), "land 1.5 -2 0");
    let err = parse("land 1 2").expect_err("two numbers");
    assert!(err.message.contains("`land` needs 3 numbers"), "{err}");
    assert!(parse("land 1 2 3 4").is_err());
    assert!(parse("land 1 nan 3").is_err());
}

#[test]
fn land_waits_for_the_ground_then_settles() {
    // the ground is in, and the body is where it landed: teleport again at once, whatever the time
    assert_eq!(land_settle(true, 0.0, true), LandSettle::Settled { teleport: true, warn: false });
    assert_eq!(land_settle(true, LAND_WAIT_S + 5.0, true), LandSettle::Settled { teleport: true, warn: false });
    // not in yet: wait until the time is up, then teleport again with a WARN
    assert_eq!(land_settle(false, 0.0, true), LandSettle::Wait);
    assert_eq!(land_settle(false, LAND_WAIT_S - 0.01, true), LandSettle::Wait);
    assert_eq!(land_settle(false, LAND_WAIT_S, true), LandSettle::Settled { teleport: true, warn: true });
    // a world change or a crossing ends the wait at once, with no second teleport, loaded or not
    assert_eq!(land_settle(false, 0.0, false), LandSettle::Settled { teleport: false, warn: false });
    assert_eq!(land_settle(true, 0.0, false), LandSettle::Settled { teleport: false, warn: false });
    assert_eq!(land_settle(false, LAND_WAIT_S, false), LandSettle::Settled { teleport: false, warn: false });
}

#[test]
fn land_needs_ground_under_the_target() {
    use vox_core::{CHUNK, World};
    let mut view = World::new(vox_core::Bounds::default(), 2);
    // a stand 30 blocks above a river: its own chunk is air, so it is never sent
    let river = [38.0, 40.0, -496.0];
    assert!(!ground_loaded(&view, river), "nothing loaded");
    // the water's chunk arrives: that is the ground under the stand
    view.set([38, 10, -496], 1);
    assert!(ground_loaded(&view, river));
    // a stand 7 blocks into chunk 44, the ground in chunk 43 (the chunk below)
    let high = [5.5, (CHUNK * 44 + 7) as f32, -3.0];
    assert!(!ground_loaded(&view, high), "another column's blocks do not count");
    view.set([5, CHUNK * 43 + 3, -3], 1);
    assert!(ground_loaded(&view, high));
    // blocks above the stand do not count: a stand in chunk 40 with ground only in chunk 41
    let low = [5.5, (CHUNK * 40 + 2) as f32, -3.0];
    view.set([5, CHUNK * 41 + 1, -3], 1);
    assert!(!ground_loaded(&view, low), "ground above the stand is not under it");
    view.set([5, CHUNK * 39, -3], 1);
    assert!(ground_loaded(&view, low));
}
