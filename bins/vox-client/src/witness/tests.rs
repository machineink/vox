//! The witness parser's tests: the sample scripts, every command and condition, and the script rules.

use super::*;

const ORBIT_FALL: &str = r##"
# Start in orbit. The floor is y -32064 (data/worlds/orbit/world.ron:4-7).
until ready 30
expect not travelling
expect status In
shot orbit-hub
# 2 km above the floor, over the Hub: about 23 s of falling to 120 m/s.
goto 0 -24000 0
look 0 -90
shot falling
# The client asks edge:down by itself near the bottom. While it asks, `ready` stays true and
# `travelling` false (client/mod.rs:1386-1405), so wait for the world to change, then for the arrival.
until world atlas-home 120
until ready 90
expect not travelling
# The bug: the client never connects. status would read "Can't reach the world".
expect status In
shot arrived-over-home
# Land, and stay there.
until near 0 8 0 200 60
expect not travelling
expect status In
shot landed
"##;

const PORTAL_LOOP: &str = r##"
# Orbit's "home" portal is at (0, 0, -27) and leads to the yard (data/worlds/orbit/world.ron:224-233).
until ready 30
expect not travelling
# Stand in the doorway and let a pose or two reach the server: it works the arrival out from the last
# pose it has, so this crossing is then a player's.
goto 0 0 -27
wait 1
through home
# let the trip start before waiting for it to end
wait 1
until not travelling 60
until ready 60
expect status In
shot just-arrived
# Walk on, away from where you came in. The bug takes you back to orbit.
walk forward 4
shot after-walk
expect not travelling
expect status In
walk forward 4
expect not travelling
expect status In
shot after-second-walk
"##;

const SMOKE: &str = r##"
until ready 60
expect not travelling
shot orbit-hub
goto 0 0 -27
wait 1
through home
wait 1
until not travelling 60
until ready 60
expect status In
wait 5
shot home-arrival
look 90 -10
wait 2
shot home-east
expect not travelling
"##;

fn step(line: &str) -> Step {
    parse(line).expect("parses").steps[0].1.clone()
}

fn cond(kind: CondKind) -> Cond {
    Cond {
        negated: false,
        kind,
    }
}

fn not(kind: CondKind) -> Cond {
    Cond {
        negated: true,
        kind,
    }
}

#[test]
fn every_command_parses() {
    assert_eq!(
        step("goto 1.5 -2 0"),
        Step::Goto {
            x: 1.5,
            y: -2.0,
            z: 0.0
        }
    );
    assert_eq!(
        step("look 90 -10"),
        Step::Look {
            yaw: 90.0,
            pitch: -10.0
        }
    );
    assert_eq!(step("wait 0.5"), Step::Wait { secs: 0.5 });
    assert_eq!(
        step("walk forward 4"),
        Step::Walk {
            dir: Dir::Forward,
            secs: 4.0
        }
    );
    assert_eq!(
        step("walk back 1"),
        Step::Walk {
            dir: Dir::Back,
            secs: 1.0
        }
    );
    assert_eq!(
        step("walk left 2"),
        Step::Walk {
            dir: Dir::Left,
            secs: 2.0
        }
    );
    assert_eq!(
        step("walk right 3"),
        Step::Walk {
            dir: Dir::Right,
            secs: 3.0
        }
    );
    assert_eq!(
        step("through home"),
        Step::Through {
            portal: "home".into()
        }
    );
    assert_eq!(step("travel Desert"), Step::Travel { name: "Desert".into() });
    assert_eq!(step("travel The Yard  # home"), Step::Travel { name: "The Yard".into() });
    assert!(parse("travel").is_err());
    assert_eq!(describe(&Step::Travel { name: "Ice Cap".into() }), "travel Ice Cap");
    assert_eq!(
        step("edge east"),
        Step::Edge {
            side: EdgeSide::East
        }
    );
    assert_eq!(
        step("edge west"),
        Step::Edge {
            side: EdgeSide::West
        }
    );
    assert_eq!(
        step("edge south"),
        Step::Edge {
            side: EdgeSide::South
        }
    );
    assert_eq!(
        step("edge north"),
        Step::Edge {
            side: EdgeSide::North
        }
    );
    assert_eq!(
        step("edge down"),
        Step::Edge {
            side: EdgeSide::Down
        }
    );
    assert_eq!(
        step("shot orbit-hub_2"),
        Step::Shot {
            name: "orbit-hub_2".into()
        }
    );
    assert_eq!(
        step("fail the bug is back"),
        Step::Fail {
            text: "the bug is back".into()
        }
    );
    assert_eq!(
        step("until ready 30"),
        Step::Until {
            cond: cond(CondKind::Ready),
            secs: 30.0
        }
    );
    assert_eq!(
        step("expect ready"),
        Step::Expect {
            cond: cond(CondKind::Ready)
        }
    );
}

#[test]
fn every_condition_parses() {
    assert_eq!(
        step("expect travelling"),
        Step::Expect {
            cond: cond(CondKind::Travelling)
        }
    );
    assert_eq!(
        step("expect status In"),
        Step::Expect {
            cond: cond(CondKind::Status("In".into()))
        }
    );
    assert_eq!(
        step("expect status Can't reach the world: no route"),
        Step::Expect {
            cond: cond(CondKind::Status("Can't reach the world: no route".into()))
        }
    );
    assert_eq!(
        step("expect world atlas-home"),
        Step::Expect {
            cond: cond(CondKind::World("atlas-home".into()))
        }
    );
    assert_eq!(
        step("expect url /w/7781/ws"),
        Step::Expect {
            cond: cond(CondKind::Url("/w/7781/ws".into()))
        }
    );
    assert_eq!(
        step("expect near 0 8 0 200"),
        Step::Expect {
            cond: cond(CondKind::Near {
                x: 0.0,
                y: 8.0,
                z: 0.0,
                r: 200.0
            })
        }
    );
}

#[test]
fn until_takes_a_condition_with_spaces_and_a_time() {
    assert_eq!(
        step("until world atlas home 120"),
        Step::Until {
            cond: cond(CondKind::World("atlas home".into())),
            secs: 120.0
        }
    );
    assert_eq!(
        step("until near 0 8 0 200 60"),
        Step::Until {
            cond: cond(CondKind::Near {
                x: 0.0,
                y: 8.0,
                z: 0.0,
                r: 200.0
            }),
            secs: 60.0
        }
    );
}

#[test]
fn not_negates_any_condition() {
    assert_eq!(
        step("expect not travelling"),
        Step::Expect {
            cond: not(CondKind::Travelling)
        }
    );
    assert_eq!(
        step("until not travelling 60"),
        Step::Until {
            cond: not(CondKind::Travelling),
            secs: 60.0
        }
    );
    assert_eq!(
        step("expect not status In"),
        Step::Expect {
            cond: not(CondKind::Status("In".into()))
        }
    );
    assert_eq!(
        step("expect not ready"),
        Step::Expect {
            cond: not(CondKind::Ready)
        }
    );
    // A bare `not` is not a condition, and neither is a second one.
    assert!(parse("expect not").is_err());
    assert!(parse("expect not not ready").is_err());
}

#[test]
fn bad_command_names_its_line() {
    let err = parse("wait 1\njump 2\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("unknown command `jump`"), "{err}");
    assert!(err.to_string().starts_with("line 2: "));
}

#[test]
fn unknown_condition_and_direction_are_errors() {
    assert!(
        parse("expect flying")
            .unwrap_err()
            .message
            .contains("unknown condition `flying`")
    );
    assert!(
        parse("walk up 2")
            .unwrap_err()
            .message
            .contains("unknown direction `up`")
    );
    assert!(
        parse("edge up")
            .unwrap_err()
            .message
            .contains("unknown side `up`")
    );
}

#[test]
fn missing_argument_names_its_line() {
    let err = parse("# ok\n\ngoto 1 2\n").unwrap_err();
    assert_eq!(err.line, 3);
    assert!(err.message.contains("missing argument"), "{err}");

    assert_eq!(parse("shot").unwrap_err().line, 1);
    assert_eq!(parse("expect").unwrap_err().line, 1);
    assert_eq!(parse("through").unwrap_err().line, 1);
    assert_eq!(parse("fail").unwrap_err().line, 1);
    assert_eq!(parse("walk forward").unwrap_err().line, 1);
    assert_eq!(parse("walk").unwrap_err().line, 1);
    assert_eq!(parse("expect status").unwrap_err().line, 1);
    assert_eq!(parse("expect near 1 2 3").unwrap_err().line, 1);
    // `until` with no time limit at the end.
    let err = parse("wait 1\nuntil ready\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("time limit"), "{err}");
    let err = parse("until world atlas-home\n").unwrap_err();
    assert!(err.message.contains("time limit"), "{err}");
    assert!(parse("until 30").is_err());
}

#[test]
fn extra_argument_is_an_error() {
    assert!(
        parse("goto 1 2 3 4")
            .unwrap_err()
            .message
            .contains("unexpected argument `4`")
    );
    assert!(
        parse("shot a b")
            .unwrap_err()
            .message
            .contains("unexpected argument `b`")
    );
    assert!(
        parse("expect ready now")
            .unwrap_err()
            .message
            .contains("takes none")
    );
}

#[test]
fn non_number_is_an_error_with_its_line() {
    let err = parse("wait 1\nlook up 3\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("not a number: `up`"), "{err}");
    assert_eq!(parse("walk forward four").unwrap_err().line, 1);
    assert_eq!(parse("until ready 3s").unwrap_err().line, 1);
    assert!(parse("expect near 0 0 0 far").is_err());
}

#[test]
fn non_finite_number_is_an_error() {
    for line in [
        "goto 1 nan 3",
        "goto 1 inf 3",
        "goto 1 -inf 3",
        "look 1e39 0",
        "wait 1e39",
        "until ready inf",
    ] {
        assert!(parse(line).is_err(), "{line} should not parse");
    }
    let err = parse("# start\ngoto 1 nan 3\n").unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("not a finite number"), "{err}");
}

#[test]
fn timeouts_are_positive_and_capped() {
    assert!(parse("until ready 0").is_err());
    assert!(parse("until ready -5").is_err());
    assert!(parse("until ready 601").is_err());
    assert!(parse("wait 0").is_err());
    assert!(parse("wait -1").is_err());
    assert_eq!(
        step("until ready 600"),
        Step::Until {
            cond: cond(CondKind::Ready),
            secs: 600.0
        }
    );
    assert!(parse("walk forward 31").is_err());
    assert_eq!(
        step("walk forward 30"),
        Step::Walk {
            dir: Dir::Forward,
            secs: 30.0
        }
    );
}

#[test]
fn near_radius_is_not_negative() {
    assert!(
        parse("expect near 0 0 0 -1")
            .unwrap_err()
            .message
            .contains("radius")
    );
    assert_eq!(
        step("expect near 0 0 0 0"),
        Step::Expect {
            cond: cond(CondKind::Near {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                r: 0.0
            })
        }
    );
}

#[test]
fn shot_name_has_no_path_parts() {
    assert!(
        parse("shot ../escape")
            .unwrap_err()
            .message
            .contains("may use only")
    );
    assert!(parse("shot a.b").is_err());
}

#[test]
fn comments_and_blank_lines_are_skipped() {
    let text = "# a comment\n\n   \n  wait 1  # trailing comment\r\n#only\nfail done\n";
    let script = parse(text).expect("parses");
    assert_eq!(
        script.steps,
        vec![
            (4, Step::Wait { secs: 1.0 }),
            (
                6,
                Step::Fail {
                    text: "done".into()
                }
            )
        ]
    );
    assert!(parse("").unwrap().steps.is_empty());
    assert!(parse("# only a comment").unwrap().steps.is_empty());
}

#[test]
fn too_long_line_is_an_error_with_its_line() {
    // The limit counts the whole line, comment included.
    let fits = format!("wait 1 #{}", "x".repeat(MAX_LINE_BYTES - 8));
    assert_eq!(fits.len(), MAX_LINE_BYTES);
    assert!(parse(&fits).is_ok());

    let too_long = format!("wait 1\nwait 1 #{}", "x".repeat(MAX_LINE_BYTES - 7));
    let err = parse(&too_long).unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.contains("bytes"), "{err}");
}

#[test]
fn step_count_is_capped() {
    let full = "wait 1\n".repeat(MAX_STEPS);
    assert_eq!(parse(&full).unwrap().steps.len(), MAX_STEPS);
    let over = "wait 1\n".repeat(MAX_STEPS + 1);
    let err = parse(&over).unwrap_err();
    assert_eq!(err.line, MAX_STEPS + 1);
    assert!(err.message.contains("too many steps"), "{err}");
}

#[test]
fn orbit_fall_script_parses() {
    let script = parse(ORBIT_FALL).expect("orbit-fall parses");
    assert_eq!(script.steps.len(), 16);
    assert_eq!(
        script.steps[0],
        (
            3,
            Step::Until {
                cond: cond(CondKind::Ready),
                secs: 30.0
            }
        )
    );
    assert_eq!(
        script.steps[4],
        (
            8,
            Step::Goto {
                x: 0.0,
                y: -24000.0,
                z: 0.0
            }
        )
    );
    assert_eq!(
        script.steps[12],
        (
            20,
            Step::Until {
                cond: cond(CondKind::Near {
                    x: 0.0,
                    y: 8.0,
                    z: 0.0,
                    r: 200.0
                }),
                secs: 60.0
            }
        )
    );
}

#[test]
fn portal_loop_script_parses() {
    let script = parse(PORTAL_LOOP).expect("portal-loop parses");
    assert_eq!(script.steps.len(), 18);
    assert_eq!(
        script.steps[4],
        (
            9,
            Step::Through {
                portal: "home".into()
            }
        )
    );
    assert_eq!(
        script.steps[6],
        (
            12,
            Step::Until {
                cond: not(CondKind::Travelling),
                secs: 60.0
            }
        )
    );
}

#[test]
fn smoke_script_parses() {
    let script = parse(SMOKE).expect("smoke parses");
    assert_eq!(script.steps.len(), 16);
    assert_eq!(
        script.steps[12],
        (
            14,
            Step::Look {
                yaw: 90.0,
                pitch: -10.0
            }
        )
    );
}

fn play_step(line: &str) -> PlayStep {
    match parse(line).unwrap().steps.remove(0).1 {
        Step::Play(p) => p,
        other => panic!("not a play step: {other:?}"),
    }
}

fn play_cond(text: &str) -> Cond {
    match parse(&format!("expect {text}")).unwrap().steps.remove(0).1 {
        Step::Expect { cond } => cond,
        other => panic!("not an expect: {other:?}"),
    }
}

fn play_err(line: &str) -> String {
    parse(line).unwrap_err().message
}

#[test]
fn witness_play_steps_parse() {
    assert_eq!(play_step("camera diablo"), PlayStep::Camera("diablo".into()));
    assert_eq!(play_step("talk Warden"), PlayStep::Talk("Warden".into()));
    assert_eq!(play_step("choose 2"), PlayStep::Choose(2));
    assert_eq!(play_step("goto_agent Crypt Lord"), PlayStep::GotoAgent("Crypt Lord".into()));
    assert_eq!(play_step("goto_portal dungeon-generated-0"), PlayStep::GotoPortal("dungeon-generated-0".into()));
    assert_eq!(play_step("goto_marker crypt_heart"), PlayStep::GotoMarker("crypt_heart".into()));
    assert_eq!(play_step("pickup"), PlayStep::Pickup);
    assert_eq!(play_step("  pickup   # now"), PlayStep::Pickup);
}

#[test]
fn witness_play_fight_name_is_up_to_the_last_number() {
    assert_eq!(play_step("fight Crypt Lord 120"), PlayStep::Fight { name: "Crypt Lord".into(), secs: 120.0 });
    assert_eq!(play_step("fight Rat 2.5"), PlayStep::Fight { name: "Rat".into(), secs: 2.5 });
    assert!(play_err("fight 120").contains("missing argument"));
    assert!(play_err("fight Crypt Lord").contains("not a number"));
    assert!(play_err("fight Crypt Lord 0").contains("time must be above 0"));
    assert!(play_err("fight Crypt Lord 601").contains("at most 600"));
    assert!(play_err("fight Crypt Lord nan").contains("not a finite number"));
    assert!(play_err("fight").contains("missing argument"));
}

#[test]
fn witness_play_step_arguments_are_checked() {
    assert!(play_err("camera").contains("missing argument"));
    assert!(play_err("camera dia blo").contains("unexpected argument"));
    assert!(play_err("camera dia/blo").contains("letters, digits"));
    assert!(play_err("talk").contains("missing argument"));
    assert!(play_err("goto_agent").contains("missing argument"));
    assert!(play_err("goto_portal").contains("missing argument"));
    assert!(play_err("goto_marker").contains("missing argument"));
    assert!(play_err("goto_marker a b").contains("unexpected argument"));
    assert!(play_err("goto_marker bad/id").contains("letters, digits"));
}

#[test]
fn witness_play_choose_takes_a_whole_number() {
    assert_eq!(play_step("choose 1"), PlayStep::Choose(1));
    assert_eq!(play_step("choose 99"), PlayStep::Choose(99));
    for bad in ["choose", "choose 0", "choose 100", "choose -1", "choose 1.5", "choose one", "choose 1 2"] {
        assert!(parse(bad).is_err(), "{bad} should be refused");
    }
}

#[test]
fn witness_play_pickup_takes_no_arguments() {
    assert!(play_err("pickup now").contains("takes none"));
    assert!(play_err("pickup 1").contains("takes none"));
}

#[test]
fn witness_play_names_are_capped() {
    let long = "x".repeat(65);
    assert!(play_err(&format!("talk {long}")).contains("at most 64"));
    assert!(play_err(&format!("goto_marker {long}")).contains("letters, digits"));
    assert!(play_err(&format!("fight {long} 5")).contains("at most 64"));
    let max = "y".repeat(64);
    assert_eq!(play_step(&format!("talk {max}")), PlayStep::Talk(max));
}

#[test]
fn witness_play_conditions_parse() {
    assert_eq!(
        play_cond("quest crypt_heart done").kind,
        CondKind::Play(PlayCond::Quest { id: "crypt_heart".into(), state: QuestState::Done })
    );
    assert_eq!(
        play_cond("quest crypt_heart step boss").kind,
        CondKind::Play(PlayCond::Quest { id: "crypt_heart".into(), state: QuestState::Step("boss".into()) })
    );
    assert_eq!(
        play_cond("dialogue You have it").kind,
        CondKind::Play(PlayCond::Dialogue("You have it".into()))
    );
    assert_eq!(
        play_cond("agent Warden within 80").kind,
        CondKind::Play(PlayCond::Agent { name: "Warden".into(), within: 80.0 })
    );
    assert_eq!(
        play_cond("bag coin_copper 5").kind,
        CondKind::Play(PlayCond::Bag { item: "coin_copper".into(), n: 5, gained: false })
    );
    assert_eq!(
        play_cond("bag gained coin_copper 40").kind,
        CondKind::Play(PlayCond::Bag { item: "coin_copper".into(), n: 40, gained: true })
    );
}

#[test]
fn witness_play_conditions_can_be_negated() {
    let cond = play_cond("not agent Crypt Lord within 80");
    assert!(cond.negated);
    assert_eq!(cond.kind, CondKind::Play(PlayCond::Agent { name: "Crypt Lord".into(), within: 80.0 }));
    assert!(play_cond("not quest q done").negated);
    assert!(play_cond("not dialogue hi").negated);
    assert!(play_cond("not bag gained a 1").negated);
    assert!(!play_cond("bag a 1").negated);
}

#[test]
fn witness_play_conditions_in_until_keep_the_time_apart() {
    let step = parse("until not agent Crypt Lord within 80 10").unwrap().steps.remove(0).1;
    let Step::Until { cond, secs } = step else { panic!("not an until") };
    assert_eq!(secs, 10.0);
    assert!(cond.negated);
    assert_eq!(cond.kind, CondKind::Play(PlayCond::Agent { name: "Crypt Lord".into(), within: 80.0 }));
    let step = parse("until bag gained coin_copper 40 10").unwrap().steps.remove(0).1;
    let Step::Until { cond, secs } = step else { panic!("not an until") };
    assert_eq!(secs, 10.0);
    assert_eq!(cond.kind, CondKind::Play(PlayCond::Bag { item: "coin_copper".into(), n: 40, gained: true }));
    let step = parse("until dialogue Heart 5").unwrap().steps.remove(0).1;
    let Step::Until { cond, secs } = step else { panic!("not an until") };
    assert_eq!(secs, 5.0);
    assert_eq!(cond.kind, CondKind::Play(PlayCond::Dialogue("Heart".into())));
}

#[test]
fn witness_play_agent_within_is_read_as_blocks() {
    // a block is 0.25 m, so 80 blocks are 20 m: the number is not converted
    assert_eq!(
        play_cond("agent Warden within 400").kind,
        CondKind::Play(PlayCond::Agent { name: "Warden".into(), within: 400.0 })
    );
    assert_eq!(
        play_cond("agent Warden within 0.5").kind,
        CondKind::Play(PlayCond::Agent { name: "Warden".into(), within: 0.5 })
    );
}

#[test]
fn witness_play_agent_errors() {
    assert!(play_err("expect agent").contains("missing argument"));
    assert!(play_err("expect agent Warden").contains("missing argument"));
    assert!(play_err("expect agent Warden 80").contains("within"));
    assert!(play_err("expect agent within 80").contains("within"));
    assert!(play_err("expect agent Warden within").contains("distance in blocks"));
    assert!(play_err("expect agent Warden within far").contains("not a number"));
    assert!(play_err("expect agent Warden within 0").contains("above 0"));
    assert!(play_err("expect agent Warden within -5").contains("above 0"));
    assert!(play_err("expect agent Warden within 10001").contains("at most"));
    assert!(play_err("expect agent Warden within inf").contains("not a finite number"));
    assert!(play_err("expect agent Warden within 1 2").contains("within"));
}

#[test]
fn witness_play_quest_errors() {
    assert!(play_err("expect quest").contains("missing argument"));
    assert!(play_err("expect quest q").contains("missing argument"));
    assert!(play_err("expect quest q finished").contains("unknown quest state"));
    assert!(play_err("expect quest q done now").contains("takes none"));
    assert!(play_err("expect quest q step").contains("missing argument"));
    assert!(play_err("expect quest q step a b").contains("unexpected argument"));
    assert!(play_err("expect quest bad/id done").contains("letters, digits"));
}

#[test]
fn witness_play_dialogue_errors() {
    assert!(play_err("expect dialogue").contains("missing argument"));
    assert!(play_err(&format!("expect dialogue {}", "x".repeat(65))).contains("at most 64"));
}

#[test]
fn witness_play_bag_counts_and_forms() {
    assert_eq!(
        play_cond("bag coin_copper 1").kind,
        CondKind::Play(PlayCond::Bag { item: "coin_copper".into(), n: 1, gained: false })
    );
    assert_eq!(
        play_cond("bag gained coin_copper 999").kind,
        CondKind::Play(PlayCond::Bag { item: "coin_copper".into(), n: 999, gained: true })
    );
    // a `bag gained` with no count, and the other bad shapes, are refused
    for bad in [
        "bag",
        "bag coin_copper",
        "bag gained",
        "bag gained coin_copper",
        "bag gained 5",
        "bag coin_copper 0",
        "bag coin_copper 1000",
        "bag coin_copper -1",
        "bag coin_copper 1.5",
        "bag coin_copper many",
        "bag coin_copper 1 2",
        "bag gained coin_copper 40 2",
        "bag bad/item 1",
    ] {
        assert!(parse(&format!("expect {bad}")).is_err(), "{bad} should be refused");
    }
}

#[test]
fn witness_play_describe_round_trips() {
    for line in [
        "camera diablo",
        "talk Warden",
        "choose 1",
        "goto_agent Crypt Lord",
        "goto_portal exit",
        "fight Crypt Lord 120",
        "goto_marker crypt_heart",
        "pickup",
        "until quest crypt_heart step boss 10",
        "expect quest crypt_heart done",
        "expect not dialogue Heart",
        "until not agent Crypt Lord within 80 10",
        "expect bag coin_copper 5",
        "until bag gained coin_copper 40 10",
    ] {
        let (_, step) = parse(line).unwrap().steps.remove(0);
        assert_eq!(describe(&step), line);
    }
}

#[test]
fn witness_play_cannot_hide_a_hash() {
    // `parse` cuts at `#`, so the text before it is what is read
    assert_eq!(play_step("talk Warden # the quest giver"), PlayStep::Talk("Warden".into()));
}

#[test]
fn witness_play_conditions_on_facts_that_say_nothing() {
    // no quests, no dialogue, no agents, no bag: a condition has nothing to hold on, and `not` flips it
    let f = Facts { ready: true, travelling: false, status: "In", world: "w", url: "", pos: [0.0; 3], ..Facts::default() };
    assert!(!holds(&play_cond("quest q done"), &f));
    assert!(holds(&play_cond("not quest q done"), &f));
}

#[test]
fn witness_play_unknown_commands_stay_unknown() {
    assert!(play_err("dance").contains("unknown command `dance`"));
    assert!(play_err("expect dance").contains("unknown condition `dance`"));
}

#[test]
fn m1_script_parses() {
    let script = parse(include_str!("../../../../tools/witness/m1.witness")).expect("m1.witness parses");
    assert!(script.steps.len() > 40, "m1.witness has its steps");
}
