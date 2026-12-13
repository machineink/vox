use super::*;
use crate::entity::Component;
use crate::wire::{decode, encode};

fn level(json: &str) -> Result<Vec<LevelTrigger>, String> {
    parse_level(&serde_json::from_str(json).unwrap())
}

#[test]
fn trigger_level_parses_the_design_example() {
    let got = level(
        r#"[{ "name": "altar", "script": "altar", "fn": "on_enter",
            "watch": { "box": { "from": [-6, 0, -22], "to": [6, 6, -10] } },
            "on": ["enter"], "params": { "message": "The altar hums." } }]"#,
    )
    .unwrap();
    assert_eq!(
        got,
        vec![LevelTrigger {
            name: "altar".into(),
            watch: Watch::Box { min: [-6, 0, -22], max: [6, 6, -10] },
            on: vec![On::Enter],
            script: "altar".into(),
            func: "on_enter".into(),
            params: r#"{"message":"The altar hums."}"#.into(),
        }]
    );
    // no list at all is no triggers
    assert_eq!(level("[]").unwrap(), Vec::new());
}

#[test]
fn trigger_level_on_and_params_have_defaults() {
    let box_ = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0,0,0], "to": [1,1,1]}}}]"#).unwrap();
    assert_eq!(box_[0].on, vec![On::Enter, On::Leave]);
    assert_eq!(box_[0].params, "{}");
    let channel = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 3}}]"#).unwrap();
    assert_eq!(channel[0].watch, Watch::Channel { channel: 3 });
    assert_eq!(channel[0].on, vec![On::Signal]);
    let timer = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": {"every_s": 5}}}]"#).unwrap();
    assert_eq!(timer[0].watch, Watch::Timer { every_s: 5 });
    assert_eq!(timer[0].on, vec![On::Tick]);
}

#[test]
fn trigger_level_names_a_script_by_stem() {
    assert!(is_stem("altar"));
    assert!(is_stem("a_2"));
    assert!(is_stem(&"a".repeat(32)));
    assert!(!is_stem(""));
    assert!(!is_stem(&"a".repeat(33)));
    assert!(!is_stem("Altar"));
    assert!(!is_stem("altar.luau"));
    assert!(!is_stem("a-b"));
}

#[test]
fn trigger_level_refuses_bad_shapes() {
    let ok = |extra: &str| format!(r#"[{{"name": "a", "script": "a", "fn": "f", "watch": {{"channel": 1}}{extra}}}]"#);
    assert!(level(&ok("")).is_ok());
    let bad = [
        r#"{"name": "a"}"#,                                                       // not a list
        r#"[1]"#,                                                                     // not an object
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "enabled": true}]"#, // unknown key
        r#"[{"script": "a", "fn": "f", "watch": {"channel": 1}}]"#,              // no name
        r#"[{"name": "a", "script": "Altar", "fn": "f", "watch": {"channel": 1}}]"#, // bad stem
        r#"[{"name": "a", "script": "altar.luau", "fn": "f", "watch": {"channel": 1}}]"#,
        r#"[{"name": "a", "script": "a", "watch": {"channel": 1}}]"#,                 // no fn
        r#"[{"name": "a", "script": "a", "fn": "f"}]"#,                              // no watch
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1, "timer": {"every_s": 1}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"prop": {"id": 1}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"radius": 3}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": -1}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 70000}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0], "to": [1, 1, 1]}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0, 0.5], "to": [1, 1, 1]}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0, 0], "to": [1, 1, 1], "size": 2}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": {"every_s": 1, "x": 2}}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": 5}}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": []}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": "signal"}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": ["touch"]}]"#,
        r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "params": [1]}]"#,
    ];
    for text in bad {
        assert!(level(text).is_err(), "should refuse {text}");
    }
}

#[test]
fn trigger_level_refuses_more_than_64() {
    let one = r#"{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}}"#;
    let many = |n: usize| format!("[{}]", vec![one; n].join(","));
    assert_eq!(level(&many(MAX_LEVEL_TRIGGERS)).unwrap().len(), MAX_LEVEL_TRIGGERS);
    let err = level(&many(MAX_LEVEL_TRIGGERS + 1)).unwrap_err();
    assert!(err.contains("at most 64"), "{err}");
}

#[test]
fn trigger_level_names_the_trigger_in_its_error() {
    let err = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}}, {"name": "b", "script": "Bad", "fn": "f", "watch": {"channel": 1}}]"#).unwrap_err();
    assert!(err.starts_with("trigger 2:"), "{err}");
}

fn trigger(watch: Watch, on: Vec<On>) -> Trigger {
    Trigger {
        name: "altar".into(),
        watch,
        on,
        script: [7; 16],
        func: "on_enter".into(),
        params: r#"{"bell":true}"#.into(),
        owner: None,
        enabled: true,
        off: None,
    }
}

fn boxed(min: [i32; 3], max: [i32; 3]) -> Trigger {
    trigger(Watch::Box { min, max }, vec![On::Enter])
}

#[test]
fn trigger_postcard_round_trip_of_every_watch() {
    let all = vec![
        Component::Trigger(boxed([-4, 0, 2], [3, 1, 9])),
        Component::Trigger(trigger(Watch::Prop { prop: EntityId(12) }, vec![On::Use, On::State])),
        Component::Trigger(Trigger { owner: Some(7), enabled: false, off: Some("owner is no longer an editor".into()), ..trigger(Watch::Channel { channel: 9 }, vec![On::Signal]) }),
        Component::Trigger(trigger(Watch::Timer { every_s: 60 }, vec![On::Tick])),
    ];
    for c in all {
        let back: Component = decode(&encode(&c)).expect("decodes");
        assert_eq!(back, c);
        assert_eq!(c.validate(), Ok(()));
    }
}

#[test]
fn trigger_first_byte_of_the_component_is_seven() {
    let c = Component::Trigger(boxed([0; 3], [0; 3]));
    assert_eq!(encode(&c)[0], 7);
    assert_eq!(c.name(), "vox::Trigger");
    assert_eq!(c.version(), 1);
}

#[test]
fn trigger_caps_are_checked() {
    assert_eq!(boxed([0; 3], [0; 3]).validate(), Ok(()));
    // name: 32 characters is fine, 33 is too long, a control character is invalid
    assert_eq!(Trigger { name: "a".repeat(MAX_NAME), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
    assert_eq!(Trigger { name: "a".repeat(MAX_NAME + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    assert_eq!(Trigger { name: "a\u{7}b".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    // function: a Luau identifier, at most 32 characters
    assert_eq!(Trigger { func: "_on2".into(), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
    assert_eq!(Trigger { func: "2on".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    assert_eq!(Trigger { func: "".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    assert_eq!(Trigger { func: "a-b".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    assert_eq!(Trigger { func: "f".repeat(MAX_FUNC + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    // parameters: an object, at most 4096 bytes, nested at most 8 deep
    assert_eq!(Trigger { params: "[1]".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    assert_eq!(Trigger { params: "{".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    let pad = format!(r#"{{"s":"{}"}}"#, "x".repeat(MAX_PARAMS - 8));
    assert_eq!(pad.len(), MAX_PARAMS);
    assert_eq!(Trigger { params: pad.clone(), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
    assert_eq!(Trigger { params: format!("{pad} "), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    // n objects, one inside the other
    let deep = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
    assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
    assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    // off: at most 160 characters, and never with enabled
    assert_eq!(Trigger { enabled: false, off: Some("o".repeat(MAX_OFF)), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
    assert_eq!(Trigger { enabled: false, off: Some("o".repeat(MAX_OFF + 1)), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    assert_eq!(Trigger { off: Some("gone".into()), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
    // box corners within MAX_TRIGGER_COORD, sides 1 to 64, min <= max
    let edge = MAX_TRIGGER_COORD;
    assert_eq!(boxed([-edge, 0, 0], [-edge + 63, 0, 0]).validate(), Ok(()));
    assert_eq!(boxed([edge, 0, 0], [edge, 0, 0]).validate(), Ok(()));
    assert_eq!(boxed([edge + 1, 0, 0], [edge + 1, 0, 0]).validate(), Err(EntityWhy::Invalid));
    assert_eq!(boxed([i32::MIN, 0, 0], [0, 0, 0]).validate(), Err(EntityWhy::Invalid));
    assert_eq!(boxed([0, 0, 0], [63, 0, 0]).validate(), Ok(()));
    assert_eq!(boxed([0, 0, 0], [64, 0, 0]).validate(), Err(EntityWhy::TooBig));
    assert_eq!(boxed([0, 0, 1], [0, 0, 0]).validate(), Err(EntityWhy::Invalid));
    // timer: 1 to 3600 seconds
    assert_eq!(trigger(Watch::Timer { every_s: 1 }, vec![On::Tick]).validate(), Ok(()));
    assert_eq!(trigger(Watch::Timer { every_s: 3600 }, vec![On::Tick]).validate(), Ok(()));
    assert_eq!(trigger(Watch::Timer { every_s: 0 }, vec![On::Tick]).validate(), Err(EntityWhy::Invalid));
    assert_eq!(trigger(Watch::Timer { every_s: 3601 }, vec![On::Tick]).validate(), Err(EntityWhy::Invalid));
}

#[test]
fn trigger_watch_and_on_matrix() {
    let watches = [Watch::Box { min: [0; 3], max: [0; 3] }, Watch::Prop { prop: EntityId(1) }, Watch::Channel { channel: 2 }, Watch::Timer { every_s: 5 }];
    let ons = [On::Enter, On::Leave, On::Use, On::State, On::Signal, On::Tick];
    for w in &watches {
        for on in ons {
            let ok = trigger(w.clone(), vec![on]).validate().is_ok();
            assert_eq!(ok, w.allows(on), "{w:?} with {on:?}");
        }
        assert_eq!(trigger(w.clone(), vec![]).validate(), Err(EntityWhy::Invalid), "{w:?} with no events");
    }
    // the table: each watch allows exactly its own events
    let allowed = |w: &Watch| ons.iter().filter(|on| w.allows(**on)).count();
    assert_eq!(allowed(&watches[0]), 2);
    assert_eq!(allowed(&watches[1]), 2);
    assert_eq!(allowed(&watches[2]), 1);
    assert_eq!(allowed(&watches[3]), 1);
    // every allowed event at once is fine; a duplicate is not
    let both = trigger(Watch::Prop { prop: EntityId(1) }, vec![On::Use, On::State]);
    assert_eq!(both.validate(), Ok(()));
    let twice = trigger(Watch::Prop { prop: EntityId(1) }, vec![On::Use, On::Use]);
    assert_eq!(twice.validate(), Err(EntityWhy::Invalid));
}

#[test]
fn trigger_tidy_strips_control_characters() {
    let mut t = Trigger { name: "al\ttar".into(), func: "on\u{0}_enter".into(), off: Some("gone\n".into()), enabled: false, ..boxed([0; 3], [0; 3]) };
    t.tidy();
    assert_eq!(t.name, "altar");
    assert_eq!(t.func, "on_enter");
    assert_eq!(t.off.as_deref(), Some("gone"));
    assert_eq!(t.validate(), Ok(()));
}

#[test]
fn trigger_settings_refuses_a_triggers_key() {
    let s = Component::Settings(crate::entity::Settings { json: r#"{"triggers":[]}"#.into() });
    assert_eq!(s.validate(), Err(EntityWhy::Invalid));
}

#[test]
fn trigger_rescale_scales_the_box_and_clamps_it() {
    let c = Component::Trigger(boxed([-3, 0, 5], [10, 0, 5]));
    // corners double, like Node.at
    assert_eq!(crate::rescale::component(&c, 2), Component::Trigger(boxed([-6, 0, 10], [20, 0, 10])));
    // a side that doubles past 64 cells is clamped to 64: 40 cells become 80, so 63 after
    let long = Component::Trigger(boxed([0, 0, 0], [39, 0, 0]));
    let Component::Trigger(t) = crate::rescale::component(&long, 2) else { panic!() };
    assert_eq!(t.watch, Watch::Box { min: [0, 0, 0], max: [63, 0, 0] });
    assert_eq!(t.validate(), Ok(()));
    // corners stop at MAX_TRIGGER_COORD, and the side is still clamped near the cap
    let far = Component::Trigger(boxed([MAX_TRIGGER_COORD / 2 + 1, 0, 0], [MAX_TRIGGER_COORD / 2 + 1, 0, 0]));
    let Component::Trigger(t) = crate::rescale::component(&far, 2) else { panic!() };
    assert_eq!(t.watch, Watch::Box { min: [MAX_TRIGGER_COORD, 0, 0], max: [MAX_TRIGGER_COORD, 0, 0] });
    assert_eq!(t.validate(), Ok(()));
    // the other watches are unchanged
    let timer = Component::Trigger(trigger(Watch::Timer { every_s: 9 }, vec![On::Tick]));
    assert_eq!(crate::rescale::component(&timer, 2), timer);
}

#[test]
fn trigger_state_flat_table_rule() {
    assert_eq!(check_state_json("{}"), Ok(()));
    assert_eq!(check_state_json(r#"{"done":true,"uses":3,"name":"bell","_x9":-1.5}"#), Ok(()));
    // not an object, or a list, object or null inside it
    assert_eq!(check_state_json("[]"), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json("3"), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json("{"), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json(r#"{"a":[1]}"#), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json(r#"{"a":{"b":1}}"#), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json(r#"{"a":null}"#), Err(EntityWhy::Invalid));
    // keys: Luau identifiers, at most 32 characters
    assert_eq!(check_state_json(r#"{"2x":1}"#), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json(r#"{"a-b":1}"#), Err(EntityWhy::Invalid));
    assert_eq!(check_state_json(r#"{"":1}"#), Err(EntityWhy::Invalid));
    let k32 = format!(r#"{{"{}":1}}"#, "k".repeat(MAX_FUNC));
    assert_eq!(check_state_json(&k32), Ok(()));
    let k33 = format!(r#"{{"{}":1}}"#, "k".repeat(MAX_FUNC + 1));
    assert_eq!(check_state_json(&k33), Err(EntityWhy::TooBig));
    // at most 32 keys
    let keys = |n: usize| format!("{{{}}}", (0..n).map(|i| format!("\"k{i}\":{i}")).collect::<Vec<_>>().join(","));
    assert_eq!(check_state_json(&keys(MAX_STATE_KEYS)), Ok(()));
    assert_eq!(check_state_json(&keys(MAX_STATE_KEYS + 1)), Err(EntityWhy::TooBig));
    // strings: at most 256 bytes
    let s = |n: usize| format!(r#"{{"s":"{}"}}"#, "x".repeat(n));
    assert_eq!(check_state_json(&s(MAX_STATE_STR)), Ok(()));
    assert_eq!(check_state_json(&s(MAX_STATE_STR + 1)), Err(EntityWhy::TooBig));
    // 4 KiB in all, with each string under 256 bytes: fifteen full strings and one short one
    let full: Vec<String> = (0..15).map(|i| format!("\"k{i}\":\"{}\"", "x".repeat(MAX_STATE_STR))).collect();
    let head = format!("{{{}", full.join(","));
    let rest = MAX_STATE - head.len() - r#","z":""}"#.len();
    let state = format!(r#"{head},"z":"{}"}}"#, "x".repeat(rest));
    assert_eq!(state.len(), MAX_STATE);
    assert_eq!(check_state_json(&state), Ok(()));
    assert_eq!(check_state_json(&state.replacen("\"z\":\"", "\"z\":\"xx", 1)), Err(EntityWhy::TooBig));
}

#[test]
fn trigger_params_object_depth_and_size() {
    assert_eq!(check_params(r#"{"bell":true,"list":[1,2],"o":{"k":"v"}}"#), Ok(()));
    assert_eq!(check_params("{}"), Ok(()));
    assert_eq!(check_params("[1]"), Err(EntityWhy::Invalid));
    assert_eq!(check_params("\"text\""), Err(EntityWhy::Invalid));
    assert_eq!(check_params("{"), Err(EntityWhy::Invalid));
    // unlike a state, parameters may nest, up to MAX_PARAMS_DEPTH
    let deep = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
    assert_eq!(check_params(&deep(MAX_PARAMS_DEPTH)), Ok(()));
    assert_eq!(check_params(&deep(MAX_PARAMS_DEPTH + 1)), Err(EntityWhy::TooBig));
    let pad = format!(r#"{{"s":"{}"}}"#, "x".repeat(MAX_PARAMS - 8));
    assert_eq!(check_params(&pad), Ok(()));
    assert_eq!(check_params(&format!("{pad} ")), Err(EntityWhy::TooBig));
    // validate uses the same rule
    assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
}

#[test]
fn trigger_authority_and_denied_are_plain_values() {
    let a = Authority::Pack { pack: "crypt-bell".into() };
    assert_ne!(a, Authority::Account(7));
    assert_ne!(Authority::World, Authority::Account(0));
    let reasons = [
        Denied::NotAllowed, Denied::Outside, Denied::NotFinite, Denied::Undefined, Denied::NotYours,
        Denied::NoProp, Denied::BadState, Denied::TooFar, Denied::Blocked, Denied::NoPortal,
        Denied::Text, Denied::NoPlayer, Denied::Name, Denied::Rate, Denied::TooBig, Denied::Amount,
    ];
    for r in reasons {
        assert!(!r.to_string().is_empty());
    }
    assert_eq!(Denied::Rate.to_string(), "rate limit");
    assert_eq!(Action::ObjectiveReset, Action::ObjectiveReset);
}

/// A world for the judge's tests: stone at y 0, air above, all in bounds. One plot (x and z 0
/// to 15) that account 7 builds in. Prop 1 is the base's; prop 2 is the pack's alone; prop 3 is
/// the pack's and 98 blocks from prop 2. Player 1 stands at (8, 1, 8) and player 2 at (-400, 1,
/// 8). The portal "door" leads somewhere. Block names: stone, air, glass; lava is not defined.
fn judge<R>(anchor: Option<[f32; 3]>, box_trigger: bool, rate: bool, f: impl FnOnce(&ActionCtx) -> R) -> R {
    let plots = [PlotArea { x0: 0, z0: 0, x1: 16, z1: 16, builders: vec![7] }];
    let block_defined = |n: &str| matches!(n, "stone" | "air" | "glass");
    let block_at = |c: Cell| String::from(if c[1] == 0 { "stone" } else { "air" });
    let ground = |c: Cell| c[1] == 0;
    let solid = |n: &str| n == "stone";
    let prop = |id: EntityId| match id.0 {
        1 => Some(PropSpot { at: [2.0, 1.0, 2.0], only_pack: false }),
        2 => Some(PropSpot { at: [2.0, 1.0, 2.0], only_pack: true }),
        3 => Some(PropSpot { at: [100.0, 1.0, 2.0], only_pack: true }),
        _ => None,
    };
    let player = |p: u32| match p {
        1 => Some([8.0, 1.0, 8.0]),
        2 => Some([-400.0, 1.0, 8.0]),
        _ => None,
    };
    let portal = |name: &str| name == "door";
    let rate_ok = |_: &Action| rate;
    let ctx = ActionCtx {
        bounds: Bounds::default(),
        plots: &plots[..],
        block_defined: &block_defined,
        block_at: &block_at,
        ground: &ground,
        solid: &solid,
        prop: &prop,
        anchor,
        player: &player,
        portal: &portal,
        box_trigger,
        scale: crate::Scale::Quarter,
        rate_ok: &rate_ok,
    };
    f(&ctx)
}

/// One action under a plain world: a box trigger, rates with room, no bound prop.
fn check(auth: &Authority, a: &Action) -> Result<(), Denied> {
    judge(None, true, true, |c| check_action(auth, a, c))
}

fn check_in(auth: &Authority, a: &Action, anchor: Option<[f32; 3]>, box_trigger: bool, rate: bool) -> Result<(), Denied> {
    judge(anchor, box_trigger, rate, |c| check_action(auth, a, c))
}

fn batch(auth: &Authority, actions: &[Action]) -> Result<(), (usize, Denied)> {
    judge(None, true, true, |c| check_batch(auth, actions, c))
}

fn set(cell: Cell, name: &str) -> Action {
    Action::SetBlock { cell, name: name.into() }
}

fn fill(min: Cell, max: Cell, name: &str) -> Action {
    Action::Fill { min, max, name: name.into() }
}

fn notice(text: &str, player: Option<u32>) -> Action {
    Action::Notice { text: text.into(), player }
}

fn mv(player: u32, at: [f32; 3]) -> Action {
    Action::Move { player, at }
}

#[test]
fn trigger_check_action_each_row_under_each_authority() {
    // the pack's anchor is the prop at (2, 1, 2); every row is judged with a box trigger
    let anchor = Some([2.0, 1.0, 2.0]);
    let auths = [Authority::World, Authority::Account(7), Authority::Account(8), Authority::Pack { pack: "bell".into() }];
    let rows: Vec<(Action, [Result<(), Denied>; 4])> = vec![
        // blocks: outside every plot, World and both accounts may; a pack may not
        (set([20, 1, 20], "glass"), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (fill([20, 1, 20], [21, 1, 21], "glass"), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        // inside plot 7: the World has no account, so every plot is someone else's
        (set([3, 1, 3], "glass"), [Err(Denied::NotYours), Ok(()), Err(Denied::NotYours), Err(Denied::NotAllowed)]),
        // props: the base's prop is not a pack's to change; the pack's own prop is
        (Action::SetPropState { prop: EntityId(1), state: 3 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NoProp)]),
        (Action::SetPropState { prop: EntityId(2), state: 3 }, [Ok(()), Ok(()), Ok(()), Ok(())]),
        (Action::ChannelSend { channel: 4, state: 3 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (notice("hi", Some(1)), [Ok(()), Ok(()), Ok(()), Ok(())]),
        (mv(1, [9.5, 1.0, 9.5]), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (Action::Through { player: 1, portal: "door".into() }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (Action::ObjectiveComplete { name: None }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (Action::ObjectiveReset, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (Action::Damage { player: 1, half_hearts: 5 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        (Action::Heal { player: 1, half_hearts: 5 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
    ];
    for (a, expect) in &rows {
        for (auth, want) in auths.iter().zip(expect) {
            let got = judge(anchor, true, true, |c| check_action(auth, a, c));
            assert_eq!(&got, want, "{a:?} under {auth:?}");
        }
    }
}

#[test]
fn trigger_check_action_damage_and_heal_amounts_and_players() {
    let w = Authority::World;
    let hurt = |player: u32, n: u8| Action::Damage { player, half_hearts: n };
    let heal = |player: u32, n: u8| Action::Heal { player, half_hearts: n };
    // 1 to 20 half-hearts, to a player in the world
    assert_eq!(check(&w, &hurt(1, 1)), Ok(()));
    assert_eq!(check(&w, &hurt(1, 20)), Ok(()));
    assert_eq!(check(&w, &hurt(1, 0)), Err(Denied::Amount));
    assert_eq!(check(&w, &hurt(1, 21)), Err(Denied::Amount));
    assert_eq!(check(&w, &hurt(9, 5)), Err(Denied::NoPlayer));
    assert_eq!(check(&w, &heal(1, 1)), Ok(()));
    assert_eq!(check(&w, &heal(1, 20)), Ok(()));
    assert_eq!(check(&w, &heal(1, 0)), Err(Denied::Amount));
    assert_eq!(check(&w, &heal(1, 21)), Err(Denied::Amount));
    assert_eq!(check(&w, &heal(9, 5)), Err(Denied::NoPlayer));
}

#[test]
fn trigger_check_action_block_refusals_and_no_change() {
    // outside the world, an undefined name, and a plot that is not the account's
    assert_eq!(check(&Authority::World, &set([600, 1, 0], "glass")), Err(Denied::Outside));
    assert_eq!(check(&Authority::World, &set([20, 1, 20], "lava")), Err(Denied::Undefined));
    assert_eq!(check(&Authority::Account(7), &set([20, 1, 20], "lava")), Err(Denied::Undefined));
    assert_eq!(check(&Authority::Account(8), &set([3, 1, 3], "glass")), Err(Denied::NotYours));
    // a cell that already holds the block is not a refusal, even in someone else's plot
    assert_eq!(check(&Authority::Account(8), &set([3, 0, 3], "stone")), Ok(()));
    assert_eq!(check(&Authority::World, &set([20, 0, 20], "stone")), Ok(()));
    // the rate limit: a change needs room, no change does not
    assert_eq!(check_in(&Authority::World, &set([20, 1, 20], "glass"), None, true, false), Err(Denied::Rate));
    assert_eq!(check_in(&Authority::World, &set([20, 0, 20], "stone"), None, true, false), Ok(()));
    // a notice's rate is the same room
    assert_eq!(check_in(&Authority::World, &notice("hi", Some(1)), None, true, false), Err(Denied::Rate));
}

#[test]
fn trigger_check_action_fill_skips_unchanged_cells_and_caps_the_box() {
    // a fill of what is already there changes nothing: it passes even in someone else's plot
    assert_eq!(check(&Authority::Account(8), &fill([0, 0, 0], [1, 0, 1], "stone")), Ok(()));
    // a fill that changes a cell in that plot is refused; the same fill passes for its builder
    assert_eq!(check(&Authority::Account(8), &fill([0, 0, 0], [1, 1, 1], "glass")), Err(Denied::NotYours));
    assert_eq!(check(&Authority::Account(7), &fill([0, 0, 0], [1, 1, 1], "glass")), Ok(()));
    // the rate is asked once, and only when a cell would change
    assert_eq!(check_in(&Authority::Account(7), &fill([0, 0, 0], [1, 1, 1], "glass"), None, true, false), Err(Denied::Rate));
    assert_eq!(check_in(&Authority::Account(7), &fill([0, 0, 0], [1, 0, 1], "stone"), None, true, false), Ok(()));
    // 512 cells in one call is the most: 8 x 8 x 8 passes, 9 x 9 x 9 does not
    assert_eq!(check(&Authority::World, &fill([20, 1, 20], [27, 8, 27], "glass")), Ok(()));
    assert_eq!(check(&Authority::World, &fill([20, 1, 20], [28, 9, 28], "glass")), Err(Denied::TooBig));
    // a side past 64 blocks is too big before any cell is judged
    assert_eq!(check(&Authority::World, &fill([0, 1, 0], [64, 1, 0], "glass")), Err(Denied::TooBig));
    // a box outside the world is refused by its cells
    assert_eq!(check(&Authority::World, &fill([-600, 1, 0], [-590, 1, 0], "glass")), Err(Denied::Outside));
}

#[test]
fn trigger_check_action_props_and_channels() {
    let state = |prop: u32, state: i64| Action::SetPropState { prop: EntityId(prop), state };
    assert_eq!(check(&Authority::World, &state(1, 3)), Ok(()));
    assert_eq!(check(&Authority::World, &state(1, 7)), Ok(()));
    assert_eq!(check(&Authority::World, &state(9, 3)), Err(Denied::NoProp));
    assert_eq!(check(&Authority::World, &state(1, 8)), Err(Denied::BadState));
    assert_eq!(check(&Authority::World, &state(1, -1)), Err(Denied::BadState));
    // the pack's own prop, within 16 m of its bound prop; a prop with no bound prop is too far
    let pack = Authority::Pack { pack: "bell".into() };
    assert_eq!(check_in(&pack, &state(2, 3), Some([2.0, 1.0, 2.0]), false, true), Ok(()));
    assert_eq!(check_in(&pack, &state(2, 3), None, false, true), Err(Denied::TooFar));
    assert_eq!(check_in(&pack, &state(3, 3), Some([2.0, 1.0, 2.0]), false, true), Err(Denied::TooFar));
    assert_eq!(check_in(&pack, &state(1, 3), Some([2.0, 1.0, 2.0]), false, true), Err(Denied::NoProp));
    // channels: any channel, state 0 to 7
    let send = |state: i64| Action::ChannelSend { channel: 9, state };
    assert_eq!(check(&Authority::Account(7), &send(0)), Ok(()));
    assert_eq!(check(&Authority::World, &send(7)), Ok(()));
    assert_eq!(check(&Authority::World, &send(8)), Err(Denied::BadState));
}

#[test]
fn trigger_check_action_notice_text_player_and_box() {
    let w = Authority::World;
    // with a player, or with no player from a box trigger
    assert_eq!(check(&w, &notice("hi", None)), Ok(()));
    assert_eq!(check_in(&w, &notice("hi", None), None, false, true), Err(Denied::NoPlayer));
    assert_eq!(check_in(&w, &notice("hi", Some(1)), None, false, true), Ok(()));
    assert_eq!(check(&w, &notice("hi", Some(9))), Err(Denied::NoPlayer));
    // text: empty (after stripping) or past 140 characters is refused; control characters go
    assert_eq!(check(&w, &notice("", Some(1))), Err(Denied::Text));
    assert_eq!(check(&w, &notice("\u{7}", Some(1))), Err(Denied::Text));
    assert_eq!(check(&w, &notice("a\u{7}b", Some(1))), Ok(()));
    assert_eq!(check(&w, &notice(&"x".repeat(MAX_PROP_TEXT), Some(1))), Ok(()));
    assert_eq!(check(&w, &notice(&"x".repeat(MAX_PROP_TEXT + 1), Some(1))), Err(Denied::Text));
    // a pack's notice reaches players within 16 m of its prop only; with no player it has no crowd
    let pack = Authority::Pack { pack: "bell".into() };
    let anchor = Some([2.0, 1.0, 2.0]);
    assert_eq!(check_in(&pack, &notice("hi", Some(1)), anchor, false, true), Ok(()));
    assert_eq!(check_in(&pack, &notice("hi", Some(2)), anchor, false, true), Err(Denied::TooFar));
    assert_eq!(check_in(&pack, &notice("hi", None), anchor, false, true), Err(Denied::NoPlayer));
}

#[test]
fn trigger_check_action_move_room_and_reach() {
    let w = Authority::World;
    assert_eq!(check(&w, &mv(1, [9.5, 1.0, 9.5])), Ok(()));
    assert_eq!(check(&w, &mv(9, [9.5, 1.0, 9.5])), Err(Denied::NoPlayer));
    assert_eq!(check(&w, &mv(1, [f32::NAN, 1.0, 9.5])), Err(Denied::NotFinite));
    // feet at y 0 would stand on air at y -1, which is not solid
    assert_eq!(check(&w, &mv(1, [9.5, 0.0, 9.5])), Err(Denied::Blocked));
    assert_eq!(check(&w, &mv(1, [600.0, 1.0, 8.0])), Err(Denied::Outside));
    // 392 blocks is inside 128 m (512 blocks); player 2 is 800 blocks from the far side
    assert_eq!(check(&w, &mv(1, [400.0, 1.0, 8.0])), Ok(()));
    assert_eq!(check(&w, &mv(2, [400.0, 1.0, 8.0])), Err(Denied::TooFar));
}

#[test]
fn trigger_check_action_through_and_objective() {
    let w = Authority::World;
    let through = |player: u32, portal: &str| Action::Through { player, portal: portal.into() };
    assert_eq!(check(&w, &through(1, "door")), Ok(()));
    assert_eq!(check(&w, &through(1, "nowhere")), Err(Denied::NoPortal));
    assert_eq!(check(&w, &through(9, "door")), Err(Denied::NoPlayer));
    let complete = |name: Option<String>| Action::ObjectiveComplete { name };
    assert_eq!(check(&w, &complete(None)), Ok(()));
    assert_eq!(check(&w, &complete(Some("a".repeat(MAX_NAME)))), Ok(()));
    assert_eq!(check(&w, &complete(Some("a".repeat(MAX_NAME + 1)))), Err(Denied::Name));
    assert_eq!(check(&w, &Action::ObjectiveReset), Ok(()));
}

#[test]
fn trigger_check_action_pack_limits_hold() {
    let pack = Authority::Pack { pack: "bell".into() };
    let anchor = Some([2.0, 1.0, 2.0]);
    // no block edits anywhere, not even outside every plot
    for a in [set([20, 1, 20], "glass"), fill([20, 1, 20], [20, 1, 20], "glass")] {
        assert_eq!(check_in(&pack, &a, anchor, true, true), Err(Denied::NotAllowed));
    }
    // no moves, doorways, channels or objectives
    assert_eq!(check_in(&pack, &mv(1, [9.5, 1.0, 9.5]), anchor, true, true), Err(Denied::NotAllowed));
    assert_eq!(check_in(&pack, &Action::Through { player: 1, portal: "door".into() }, anchor, true, true), Err(Denied::NotAllowed));
    assert_eq!(check_in(&pack, &Action::ChannelSend { channel: 1, state: 0 }, anchor, true, true), Err(Denied::NotAllowed));
    assert_eq!(check_in(&pack, &Action::ObjectiveReset, anchor, true, true), Err(Denied::NotAllowed));
    assert_eq!(check_in(&pack, &Action::Damage { player: 1, half_hearts: 5 }, anchor, true, true), Err(Denied::NotAllowed));
    assert_eq!(check_in(&pack, &Action::Heal { player: 1, half_hearts: 5 }, anchor, true, true), Err(Denied::NotAllowed));
    // 16 m is 64 blocks from the bound prop: 63 blocks is in reach, 65 is not
    assert_eq!(crate::in_blocks(16.0), 64.0);
    assert_eq!(check_in(&pack, &state_of(2, 1), Some([65.0, 1.0, 2.0]), false, true), Ok(()));
    assert_eq!(check_in(&pack, &state_of(2, 1), Some([67.0, 1.0, 2.0]), false, true), Err(Denied::TooFar));
}

fn state_of(prop: u32, state: i64) -> Action {
    Action::SetPropState { prop: EntityId(prop), state }
}

#[test]
fn trigger_check_batch_third_of_four_refused_refuses_the_call() {
    let four = [set([3, 1, 3], "glass"), set([4, 1, 3], "glass"), set([5, 1, 3], "lava"), set([6, 1, 3], "glass")];
    assert_eq!(batch(&Authority::Account(7), &four), Err((2, Denied::Undefined)));
    // the same four, with the third fine, pass
    let good = [set([3, 1, 3], "glass"), set([4, 1, 3], "glass"), set([5, 1, 3], "stone"), set([6, 1, 3], "glass")];
    assert_eq!(batch(&Authority::Account(7), &good), Ok(()));
    // a refusal in the first action is index 0; an empty call passes
    assert_eq!(batch(&Authority::World, &four), Err((0, Denied::NotYours)));
    assert_eq!(batch(&Authority::World, &[]), Ok(()));
}

#[test]
fn trigger_check_batch_fill_over_unchanged_cells_passes() {
    // the bottom row is stone already; the row above is air, so the fill changes only that
    assert_eq!(batch(&Authority::Account(7), &[fill([0, 0, 0], [1, 1, 1], "stone")]), Ok(()));
    // all unchanged: nothing to refuse, even in someone else's plot
    assert_eq!(batch(&Authority::Account(8), &[fill([0, 0, 0], [1, 0, 1], "stone")]), Ok(()));
    assert_eq!(batch(&Authority::Account(8), &[fill([0, 0, 0], [1, 1, 1], "glass")]), Err((0, Denied::NotYours)));
}

#[test]
fn trigger_check_batch_later_actions_see_earlier_ones() {
    // a block set in this call is solid for the move after it: no room to stand
    let blocked = [set([9, 1, 9], "stone"), mv(1, [9.5, 1.0, 9.5])];
    assert_eq!(batch(&Authority::Account(7), &blocked), Err((1, Denied::Blocked)));
    // a glass block is not solid, and the move alone has room
    let open = [set([9, 1, 9], "glass"), mv(1, [9.5, 1.0, 9.5])];
    assert_eq!(batch(&Authority::Account(7), &open), Ok(()));
    assert_eq!(batch(&Authority::Account(7), &[mv(1, [9.5, 1.0, 9.5])]), Ok(()));
    // a fill is overlaid the same way as a set
    let fill_then_move = [fill([9, 1, 9], [9, 1, 9], "stone"), mv(1, [9.5, 1.0, 9.5])];
    assert_eq!(batch(&Authority::Account(7), &fill_then_move), Err((1, Denied::Blocked)));
}

#[test]
fn trigger_check_batch_per_call_caps() {
    let notices: Vec<Action> = (0..MAX_PER_CALL).map(|_| notice("hi", Some(1))).collect();
    assert_eq!(batch(&Authority::World, &notices), Ok(()));
    let mut five = notices.clone();
    five.push(notice("hi", Some(1)));
    assert_eq!(batch(&Authority::World, &five), Err((MAX_PER_CALL, Denied::TooBig)));
    // moves and throughs have their own count of four
    let moves: Vec<Action> = (0..=MAX_PER_CALL).map(|_| mv(1, [9.5, 1.0, 9.5])).collect();
    assert_eq!(batch(&Authority::World, &moves), Err((MAX_PER_CALL, Denied::TooBig)));
    let throughs: Vec<Action> = (0..=MAX_PER_CALL).map(|_| Action::Through { player: 1, portal: "door".into() }).collect();
    assert_eq!(batch(&Authority::World, &throughs), Err((MAX_PER_CALL, Denied::TooBig)));
    // damages and heals each have their own count of four: 4 + 4 passes, a fifth damage does not
    let hurts: Vec<Action> = (0..MAX_PER_CALL).map(|_| Action::Damage { player: 1, half_hearts: 5 }).collect();
    assert_eq!(batch(&Authority::World, &hurts), Ok(()));
    let mut five_hurts = hurts.clone();
    five_hurts.push(Action::Damage { player: 1, half_hearts: 5 });
    assert_eq!(batch(&Authority::World, &five_hurts), Err((MAX_PER_CALL, Denied::TooBig)));
    let mut four_and_four = hurts.clone();
    four_and_four.extend((0..MAX_PER_CALL).map(|_| Action::Heal { player: 1, half_hearts: 5 }));
    assert_eq!(batch(&Authority::World, &four_and_four), Ok(()));
}

const HASH: &str = "241fdaa00ada20a4caa7f179bcd42612";

/// One pack trigger as the file gives it, with `extra` added to its object.
fn pack_one(extra: &str) -> String {
    format!(r#"{{"name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"], "watch": {{"prop": "{HASH}"}}{extra}}}"#)
}

fn pack(list: &str) -> Result<PackTriggers, String> {
    PackTriggers::parse(format!(r#"{{"triggers": [{list}]}}"#).as_bytes())
}

/// An object nested `depth` deep: `{}` is 1, `{"a": {}}` is 2.
fn nested(depth: usize) -> String {
    let mut s = "{}".to_string();
    for _ in 1..depth {
        s = format!(r#"{{"a": {s}}}"#);
    }
    s
}

#[test]
fn trigger_pack_parses_the_design_example() {
    let got = PackTriggers::parse(
        format!(
            r#"{{ "triggers": [
              {{ "name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"],
                "watch": {{ "prop": "{HASH}" }}, "params": {{ "limit": 5 }} }} ] }}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let mut prop = [0u8; 16];
    for (i, b) in prop.iter_mut().enumerate() {
        *b = u8::from_str_radix(&HASH[2 * i..2 * i + 2], 16).unwrap();
    }
    assert_eq!(
        got.triggers,
        vec![PackTrigger {
            name: "count-uses".into(),
            prop,
            on: vec![On::Use],
            script: "count".into(),
            func: "on_use".into(),
            params: r#"{"limit":5}"#.into(),
        }]
    );
}

#[test]
fn trigger_pack_both_events_and_default_params() {
    let got = pack(r#"{"name": "a", "script": "a", "fn": "f", "on": ["state", "use"], "watch": {"prop": "00000000000000000000000000000001"}}"#).unwrap();
    assert_eq!(got.triggers[0].on, vec![On::State, On::Use]);
    assert_eq!(got.triggers[0].params, "{}");
    assert_eq!(got.triggers[0].prop[15], 1);
    // an empty list is no triggers
    assert_eq!(pack("").unwrap().triggers, Vec::new());
    assert_eq!(PackTriggers::parse(br#"{"triggers": []}"#).unwrap().triggers.len(), 0);
}

#[test]
fn trigger_pack_refuses_bad_top_level() {
    let bad: [&[u8]; 6] = [
        b"not json",
        b"[]",
        b"{}",
        br#"{"triggers": 1}"#,
        br#"{"triggers": [], "extra": 1}"#,
        &[0xff, 0xfe, b'{', b'}'],
    ];
    for text in bad {
        assert!(PackTriggers::parse(text).is_err(), "should refuse {text:?}");
    }
}

#[test]
fn trigger_pack_refuses_unknown_keys() {
    assert!(pack(&pack_one("")).is_ok());
    assert!(pack(&pack_one(r#", "enabled": true"#)).unwrap_err().contains("unknown key `enabled`"));
    let watch_extra = format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}", "radius": 3}}}}"#);
    assert!(pack(&watch_extra).is_err());
}

#[test]
fn trigger_pack_watches_a_prop_only() {
    let other = [
        r#"{"box": {"from": [0, 0, 0], "to": [1, 1, 1]}}"#,
        r#"{"channel": 3}"#,
        r#"{"timer": {"every_s": 5}}"#,
        r#"{"prop": "241fdaa00ada20a4caa7f179bcd42612", "channel": 3}"#,
        r#"{}"#,
        r#"[]"#,
        r#""241fdaa00ada20a4caa7f179bcd42612""#,
    ];
    for watch in other {
        let text = format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {watch}}}"#);
        assert!(pack(&text).is_err(), "should refuse watch {watch}");
    }
}

#[test]
fn trigger_pack_prop_hash_is_32_hex_digits() {
    let with = |h: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{h}"}}}}"#);
    assert!(pack(&with(HASH)).is_ok());
    assert!(pack(&with(&HASH.to_uppercase())).is_ok());
    let short = HASH[1..].to_string();
    let long = format!("{HASH}0");
    let plus = format!("+{}", &HASH[1..]);
    let not_hex = HASH.replace('2', "g");
    for h in [String::new(), "241fdaa0".to_string(), short, long, plus, not_hex] {
        assert!(pack(&with(&h)).is_err(), "should refuse hash {h:?}");
    }
}

#[test]
fn trigger_pack_on_is_use_or_state() {
    let with = |on: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "watch": {{"prop": "{HASH}"}}{on}}}"#);
    assert!(pack(&with(r#", "on": ["use"]"#)).is_ok());
    assert!(pack(&with(r#", "on": ["state"]"#)).is_ok());
    assert!(pack(&with(r#", "on": ["use", "state"]"#)).is_ok());
    let bad = [
        "",
        r#", "on": []"#,
        r#", "on": "use""#,
        r#", "on": ["enter"]"#,
        r#", "on": ["signal"]"#,
        r#", "on": ["tick"]"#,
        r#", "on": ["use", "use"]"#,
        r#", "on": ["use", 1]"#,
    ];
    for on in bad {
        assert!(pack(&with(on)).is_err(), "should refuse {on}");
    }
}

#[test]
fn trigger_pack_refuses_bad_trigger_shapes() {
    let bad = [
        r#"1"#,
        r#"{"script": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
        r#"{"name": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
        r#"{"name": "a", "script": "a", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
        r#"{"name": "a", "script": "a", "fn": "f", "on": ["use"]}"#,
        r#"{"name": "a", "script": "a", "fn": "f", "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
        r#"{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}, "params": [1]}"#,
    ];
    for t in bad {
        assert!(pack(t).is_err(), "should refuse {t}");
    }
}

#[test]
fn trigger_pack_script_and_fn_rules() {
    let with = |script: &str, func: &str| format!(r#"{{"name": "a", "script": "{script}", "fn": "{func}", "on": ["use"], "watch": {{"prop": "{HASH}"}}}}"#);
    assert!(pack(&with("count", "on_use")).is_ok());
    assert!(pack(&with("Count", "on_use")).is_err());
    assert!(pack(&with("count.luau", "on_use")).is_err());
    assert!(pack(&with("scripts/count", "on_use")).is_err());
    assert!(pack(&with("", "on_use")).is_err());
    assert!(pack(&with(&"a".repeat(33), "on_use")).is_err());
    assert!(pack(&with("count", "1st")).is_err());
    assert!(pack(&with("count", "on-use")).is_err());
    assert!(pack(&with("count", "")).is_err());
    assert!(pack(&with("count", &"f".repeat(33))).is_err());
    assert!(pack(&with(&"a".repeat(32), &"f".repeat(32))).is_ok());
}

#[test]
fn trigger_pack_name_rules() {
    let with = |name: &str| format!(r#"{{"name": "{name}", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}"}}}}"#);
    assert!(pack(&with(&"n".repeat(32))).is_ok());
    assert!(pack(&with(&"n".repeat(33))).is_err());
    assert!(pack(&with("")).is_err());
    assert!(pack(&with("a\\nb")).is_err());
    assert!(pack(&with("a\\u0007b")).is_err());
    // a '/' would make two triggers' saved keys the same (`trigger` names are keys' parts)
    assert!(pack(&with("a/b")).unwrap_err().contains("'/'"));
    assert!(pack(&with("/")).is_err());
    // 32 characters of two bytes each are still 32 characters
    assert!(pack(&with(&"é".repeat(32))).is_ok());
    assert!(pack(&with(&"é".repeat(33))).is_err());
    // two triggers may not share a name: their saved state is kept per name
    let twice = format!("{}, {}", with("same"), with("same"));
    assert!(pack(&twice).unwrap_err().starts_with("trigger 2:"));
    let distinct = format!("{}, {}", with("one"), with("two"));
    assert_eq!(pack(&distinct).unwrap().triggers.len(), 2);
}

#[test]
fn trigger_pack_params_are_an_object_within_the_cap() {
    let with = |params: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}"}}, "params": {params}}}"#);
    assert!(pack(&with("[1]")).is_err());
    assert!(pack(&with("5")).is_err());
    assert!(pack(&with("null")).is_err());
    // the stored text is compact JSON, so the cap is on that: 4096 bytes is in, 4097 is out
    let at_cap = format!(r#"{{"s":"{}"}}"#, "a".repeat(MAX_PARAMS - 8));
    assert_eq!(at_cap.len(), MAX_PARAMS);
    assert_eq!(pack(&with(&at_cap)).unwrap().triggers[0].params.len(), MAX_PARAMS);
    let over = format!(r#"{{"s":"{}"}}"#, "a".repeat(MAX_PARAMS - 7));
    assert!(pack(&with(&over)).is_err());
    // nesting 8 deep is in, 9 is out
    assert!(pack(&with(&nested(MAX_PARAMS_DEPTH))).is_ok());
    assert!(pack(&with(&nested(MAX_PARAMS_DEPTH + 1))).is_err());
}

#[test]
fn trigger_pack_caps_at_the_boundary() {
    // distinct names, so only the count is tested
    let named = |n: usize| {
        (0..n).map(|i| pack_one("").replace("count-uses", &format!("t{i}"))).collect::<Vec<_>>().join(",")
    };
    assert_eq!(pack(&named(MAX_PACK_TRIGGERS)).unwrap().triggers.len(), MAX_PACK_TRIGGERS);
    let err = pack(&named(MAX_PACK_TRIGGERS + 1)).unwrap_err();
    assert!(err.contains("at most 64"), "{err}");
    // the same name twice is refused
    assert!(pack(&format!("{}, {}", pack_one(""), pack_one(""))).is_err());
}

#[test]
fn trigger_pack_file_cap_at_the_boundary() {
    let head = br#"{"triggers": []}"#;
    let mut at_cap = head.to_vec();
    at_cap.resize(MAX_PACK_TRIGGERS_FILE, b' ');
    assert_eq!(PackTriggers::parse(&at_cap).unwrap().triggers.len(), 0);
    let mut over = head.to_vec();
    over.resize(MAX_PACK_TRIGGERS_FILE + 1, b' ');
    assert!(PackTriggers::parse(&over).unwrap_err().contains("larger than"));
    // refused on size before any parsing: this is not JSON at all
    let junk = vec![b'x'; MAX_PACK_TRIGGERS_FILE + 1];
    assert!(PackTriggers::parse(&junk).unwrap_err().contains("larger than"));
}

#[test]
fn trigger_pack_error_names_the_trigger() {
    let err = pack(&format!("{}, {{\"name\": \"b\"}}", pack_one(""))).unwrap_err();
    assert!(err.starts_with("trigger 2:"), "{err}");
}
