//! The behaviour trees' tests (moved verbatim out of `brain.rs`, docs/design/modularization.md).

use super::*;

fn tree_text(id: &str, root: &str) -> String {
    format!(r#"{{"brain":"{id}","version":1,"root":{root}}}"#)
}

fn parse_root(root: &str) -> Result<Tree, String> {
    Tree::parse(&tree_text("t", root))
}

/// `inner` wrapped in `n` invert nodes.
fn wrap_n(n: usize, inner: &str) -> String {
    let mut s = inner.to_string();
    for _ in 0..n {
        s = format!(r#"{{"invert":{s}}}"#);
    }
    s
}

/// Trees t0..t(n-1), each 15 inverts deep. Each names the next as a subtree, so the chain
/// nests 16 levels per tree when inlined.
fn chain(n: usize) -> Brains {
    let mut b = Brains::new();
    for i in 0..n {
        let leaf = if i + 1 < n { format!(r#"{{"subtree":"t{}"}}"#, i + 1) } else { r#"{"wait":1}"#.to_string() };
        let root = wrap_n(15, &leaf);
        b.insert(Tree::parse(&tree_text(&format!("t{i}"), &root)).unwrap()).unwrap();
    }
    b
}

const GUARD_TREE: &str = r#"{ "brain": "guard", "version": 1,
  "root": { "selector": [
    { "guard": { "player_near": 6, "blackboard": ["hostile", "==", true] },
      "do": { "sequence": [ { "say": "halt" }, { "follow": "nearest_player", "distance": 2 } ] } },
    { "sequence": [ { "time_of_day": [20, 6] }, { "move_to": "@post" }, { "wait": 30 } ] },
    { "patrol": "market_round" } ] } }"#;

#[test]
fn guard_tree_parses_to_its_shape() {
    let tree = Tree::parse(GUARD_TREE).unwrap();
    assert_eq!(tree.id, "guard");
    assert_eq!(tree.version, 1);
    let Node::Selector(kids) = &tree.root else { panic!("the root is a selector") };
    assert_eq!(kids.len(), 3);
    let Node::Guard { condition, node } = &kids[0] else { panic!("the first child is a guard") };
    assert_eq!(condition.0.len(), 2);
    assert!(condition.0.contains(&Sense::PlayerNear(6.0)));
    assert!(condition.0.contains(&Sense::Blackboard { key: "hostile".into(), op: Op::Eq, value: Value::Bool(true) }));
    assert_eq!(
        **node,
        Node::Sequence(vec![Node::Say("halt".into()), Node::Follow { who: Who::NearestPlayer, distance: 2.0 }])
    );
    assert_eq!(
        kids[1],
        Node::Sequence(vec![
            Node::Sense(Sense::TimeOfDay { from: 20.0, to: 6.0 }),
            Node::MoveTo(Target::Key("post".into())),
            Node::Wait(30.0),
        ])
    );
    assert_eq!(kids[2], Node::Patrol(Patrol::Route("market_round".into())));
}

#[test]
fn guard_tree_validates_in_a_set() {
    let mut b = Brains::new();
    b.insert(Tree::parse(GUARD_TREE).unwrap()).unwrap();
    assert!(b.validate().is_ok());
    assert!(b.get("guard").is_some());
}

#[test]
fn composites_and_actions_parse() {
    let texts = [
        r#"{"parallel":[{"wait":1},{"wait":2}],"need":1}"#,
        r#"{"random":[{"wait":1},{"wait":2}],"weights":[1,3]}"#,
        r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":0,"hi":10}]}]}"#,
        r#"{"repeat":{"wait":1},"times":3}"#,
        r#"{"cooldown":5,"do":{"wait":1}}"#,
        r#"{"at":"@post","r":2}"#,
        r#"{"prop_state":{"prop":4294967295,"state":7}}"#,
        r#"{"health_below":20}"#,
        r#"{"set":["hostile",true]}"#,
        r#"{"patrol":[[1,2,3],[4,5,6]]}"#,
        r#"{"follow":"@leader","distance":0}"#,
        r#"{"face":"nearest_player"}"#,
        r#"{"stuck":true}"#,
        r#"{"return_home":true}"#,
        r#"{"use_prop":12}"#,
        r#"{"add":["item_wheat",4]}"#,
        r#"{"sell":["wheat",8]}"#,
        r#"{"subtree":"guard"}"#,
    ];
    for text in texts {
        assert!(parse_root(text).is_ok(), "should parse: {text}");
    }
}

#[test]
fn unknown_kind_is_refused() {
    let err = parse_root(r#"{"memory":{"flag":"x"}}"#).unwrap_err();
    assert!(err.contains("no known node kind"), "{err}");
    assert!(parse_root(r#"{"script":"f"}"#).is_err());
    assert!(parse_root(r#"{"attack":1}"#).is_err());
}

#[test]
fn unknown_extra_key_is_refused() {
    let err = parse_root(r#"{"wander":3,"speed":2}"#).unwrap_err();
    assert!(err.contains("unknown key"), "{err}");
}

#[test]
fn two_kind_keys_are_refused() {
    let err = parse_root(r#"{"wait":1,"say":"a"}"#).unwrap_err();
    assert!(err.contains("two kind keys"), "{err}");
}

#[test]
fn too_many_children_are_refused() {
    let kids = vec![r#"{"wait":1}"#; 17].join(",");
    assert!(parse_root(&format!(r#"{{"sequence":[{kids}]}}"#)).is_err());
}

#[test]
fn radius_of_zero_or_65_is_refused() {
    assert!(parse_root(r#"{"wander":0}"#).is_err());
    assert!(parse_root(r#"{"wander":65}"#).is_err());
    assert!(parse_root(r#"{"wander":64}"#).is_ok());
}

#[test]
fn infinite_number_is_refused() {
    // serde_json reads 1e400 as out of range, so it never reaches the finite check.
    assert!(parse_root(r#"{"wait":1e400}"#).is_err());
}

#[test]
fn seconds_over_an_hour_are_refused() {
    assert!(parse_root(r#"{"wait":3601}"#).is_err());
    assert!(parse_root(r#"{"wait":3600}"#).is_ok());
}

#[test]
fn cell_past_the_world_limit_is_refused() {
    let past = MAX_TRIGGER_COORD + 1;
    assert!(parse_root(&format!(r#"{{"move_to":[{past},0,0]}}"#)).is_err());
}

#[test]
fn bad_key_name_is_refused() {
    assert!(parse_root(r#"{"set":["Bad-Key",1]}"#).is_err());
    assert!(parse_root(r#"{"set":["1st",1]}"#).is_err());
}

#[test]
fn less_than_with_a_string_is_refused() {
    let err = parse_root(r#"{"guard":{"blackboard":["x","<","s"]},"do":{"wait":1}}"#).unwrap_err();
    assert!(err.contains("numbers only"), "{err}");
}

#[test]
fn depth_is_capped_at_sixteen() {
    // The root is level 1: 15 inverts over a wait put the wait at level 16, which is fine.
    assert!(parse_root(&wrap_n(15, r#"{"wait":1}"#)).is_ok());
    assert!(parse_root(&wrap_n(16, r#"{"wait":1}"#)).is_err());
}

#[test]
fn more_than_256_nodes_are_refused() {
    // 1 root, 16 sequences of 16 waits: 273 nodes, and a sequence takes at most 16 children.
    let leaves = vec![r#"{"wait":1}"#; 16].join(",");
    let seq = format!(r#"{{"sequence":[{leaves}]}}"#);
    let root = format!(r#"{{"sequence":[{}]}}"#, vec![seq; 16].join(","));
    let err = parse_root(&root).unwrap_err();
    assert!(err.contains("nodes"), "{err}");
}

#[test]
fn text_over_64_kib_is_refused_before_parsing() {
    let text = format!(r#"{{"brain":"t","version":1,"root":{{"wait":1}},"pad":"{}"}}"#, "x".repeat(MAX_TREE_BYTES));
    let err = Tree::parse(&text).unwrap_err();
    assert!(err.contains("65536"), "{err}");
}

#[test]
fn guard_without_do_is_refused() {
    let err = parse_root(r#"{"guard":{"stuck":true}}"#).unwrap_err();
    assert!(err.contains("\"do\""), "{err}");
}

#[test]
fn subtree_to_a_missing_tree_is_refused() {
    let mut b = Brains::new();
    b.insert(Tree::parse(&tree_text("a", r#"{"subtree":"ghost"}"#)).unwrap()).unwrap();
    let err = b.validate().unwrap_err();
    assert!(err.contains("ghost"), "{err}");
}

#[test]
fn subtree_cycle_is_refused() {
    let mut b = Brains::new();
    b.insert(Tree::parse(&tree_text("a", r#"{"subtree":"b"}"#)).unwrap()).unwrap();
    b.insert(Tree::parse(&tree_text("b", r#"{"subtree":"a"}"#)).unwrap()).unwrap();
    let err = b.validate().unwrap_err();
    assert!(err.contains("cycle"), "{err}");
}

#[test]
fn subtrees_count_toward_depth() {
    // Four trees of 16 levels each, inlined, make 64 levels: the most allowed.
    assert!(chain(4).validate().is_ok());
    let err = chain(5).validate().unwrap_err();
    assert!(err.contains("levels"), "{err}");
}

#[test]
fn sixty_fifth_tree_is_refused() {
    let mut b = Brains::new();
    for i in 0..MAX_TREES {
        b.insert(Tree::parse(&tree_text(&format!("t{i}"), r#"{"wait":1}"#)).unwrap()).unwrap();
    }
    let extra = Tree::parse(&tree_text("extra", r#"{"wait":1}"#)).unwrap();
    assert!(b.insert(extra).is_err());
}

#[test]
fn duplicate_tree_id_is_refused() {
    let mut b = Brains::new();
    b.insert(Tree::parse(&tree_text("a", r#"{"wait":1}"#)).unwrap()).unwrap();
    assert!(b.insert(Tree::parse(&tree_text("a", r#"{"wait":2}"#)).unwrap()).is_err());
}

#[test]
fn random_weights_are_checked() {
    let with = |w: &str| parse_root(&format!(r#"{{"random":[{{"wait":1}},{{"wait":2}}],"weights":{w}}}"#));
    assert!(with("[1, 3]").is_ok());
    assert!(with("[1]").is_err(), "one weight for two children");
    assert!(with("[0, 1]").is_err(), "a weight of 0");
    assert!(with("[1, 1001]").is_err(), "a weight over the cap");
}

#[test]
fn parallel_need_is_checked_and_succeed_stays_a_decorator() {
    let with = |n: &str| parse_root(&format!(r#"{{"parallel":[{{"wait":1}},{{"wait":2}}],"need":{n}}}"#));
    assert!(with("2").is_ok());
    assert!(with("0").is_err());
    assert!(with("3").is_err(), "more than its children");
    assert!(matches!(parse_root(r#"{"succeed":{"wait":1}}"#).unwrap().root, Node::Succeed(_)));
    assert!(parse_root(r#"{"parallel":[{"wait":1}],"succeed":1}"#).is_err(), "succeed is a kind, not parallel's key");
}

/// Trees d0..d(n-1), each a selector naming the next tree twice: inlined, the tree doubles at
/// every level, so a check without a memo would take 2^n steps.
fn diamond(n: usize) -> Brains {
    let mut b = Brains::new();
    for i in 0..n {
        let root = if i + 1 < n {
            format!(r#"{{"selector":[{{"subtree":"d{0}"}},{{"subtree":"d{0}"}}]}}"#, i + 1)
        } else {
            r#"{"wait":1}"#.to_string()
        };
        b.insert(Tree::parse(&tree_text(&format!("d{i}"), &root)).unwrap()).unwrap();
    }
    b
}

#[test]
fn move_to_takes_a_named_place() {
    assert_eq!(parse_root(r#"{"move_to":"market"}"#).unwrap().root, Node::MoveTo(Target::Place("market".into())));
    assert!(parse_root(r#"{"move_to":"Market"}"#).is_err(), "names are lower case");
    assert!(parse_root(r#"{"move_to":"@"}"#).is_err(), "an empty key");
}

#[test]
fn repeat_times_and_hours_are_checked() {
    assert!(parse_root(r#"{"repeat":{"wait":1}}"#).is_ok(), "until failure");
    assert!(parse_root(r#"{"repeat":{"wait":1},"times":0}"#).is_err());
    assert!(parse_root(r#"{"repeat":{"wait":1},"times":1001}"#).is_err());
    let hours = |h: &str| parse_root(&format!(r#"{{"guard":{{"time_of_day":{h}}},"do":{{"wait":1}}}}"#));
    assert!(hours("[20, 6]").is_ok());
    assert!(hours("[0, 23.5]").is_ok());
    assert!(hours("[20, 24]").is_err());
    assert!(hours("[-1, 6]").is_err());
}

#[test]
fn more_refusals() {
    let refused = [
        r#"{"patrol":[]}"#,
        r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":5,"hi":5}]}]}"#,
        r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":0,"hi":1,"x":2}]}]}"#,
        r#"{"guard":{"chance":1.5},"do":{"wait":1}}"#,
        r#"{"guard":{"player_near":4,"r":2},"do":{"wait":1}}"#,
        r#"{"guard":{"health_below":0},"do":{"wait":1}}"#,
    ];
    for text in refused {
        assert!(parse_root(text).is_err(), "{text}");
    }
    let long_patrol = format!(r#"{{"patrol":[{}]}}"#, vec!["[0,0,0]"; MAX_PATROL + 1].join(","));
    assert!(parse_root(&long_patrol).is_err());
    let full_patrol = format!(r#"{{"patrol":[{}]}}"#, vec!["[0,0,0]"; MAX_PATROL].join(","));
    assert!(parse_root(&full_patrol).is_ok());
}

#[test]
fn shared_subtrees_are_checked_once() {
    assert!(diamond(20).validate().is_ok());
    let err = diamond(60).validate().unwrap_err();
    assert!(err.contains("levels"), "{err}");
}

/// A world the tests set by hand.
#[derive(Default)]
struct Fake {
    near: Option<PlayerId>,
    sight: Option<PlayerId>,
    cells: BTreeMap<PlayerId, Cell>,
    places: BTreeMap<String, Cell>,
    routes: BTreeMap<String, Vec<Cell>>,
    time: f64,
    health: Option<u8>,
    stuck: bool,
    goal: Option<bool>,
}

impl Senses for Fake {
    fn player_near(&self, _r_m: f64) -> Option<PlayerId> {
        self.near
    }
    fn player_in_sight(&self, _r_m: f64) -> Option<PlayerId> {
        self.sight
    }
    fn player_cell(&self, p: PlayerId) -> Option<Cell> {
        self.cells.get(&p).copied()
    }
    fn here(&self) -> Cell {
        [0, 0, 0]
    }
    fn place(&self, name: &str) -> Option<Cell> {
        self.places.get(name).copied()
    }
    fn route(&self, name: &str) -> Option<Vec<Cell>> {
        self.routes.get(name).cloned()
    }
    fn time_of_day(&self) -> f64 {
        self.time
    }
    fn prop_state(&self, _prop: u32) -> Option<u8> {
        None
    }
    fn health(&self) -> Option<u8> {
        self.health
    }
    fn stuck(&self) -> bool {
        self.stuck
    }
    fn goal_done(&self) -> Option<bool> {
        self.goal
    }
}

fn brains_of(text: &str) -> Brains {
    let mut brains = Brains::new();
    brains.insert(Tree::parse(text).unwrap()).unwrap();
    brains
}

/// One tick of tree `id` at `now`, with the generator seeded as a world would seed it.
fn run_tree(brains: &Brains, id: &str, mind: &mut Mind, world: &Fake, now: u64) -> (Status, Vec<Intent>) {
    let mut rng = seed(9, 1, now);
    let mut budget = 1000;
    tick(brains, id, mind, world, &mut rng, now, &mut budget)
}

#[test]
fn guard_tree_patrols_then_follows_then_patrols_again() {
    let brains = brains_of(GUARD_TREE);
    let mut world = Fake { time: 12.0, ..Fake::default() };
    world.routes.insert("market_round".into(), vec![[0, 0, 0], [4, 0, 0]]);
    let mut mind = Mind::default();

    // No player: the patrol walks its route, one goal per cell.
    world.goal = None;
    assert_eq!(run_tree(&brains, "guard", &mut mind, &world, 0), (Status::Running, vec![Intent::Goal([0, 0, 0])]));
    world.goal = Some(true);
    assert_eq!(run_tree(&brains, "guard", &mut mind, &world, 1), (Status::Running, vec![Intent::Goal([4, 0, 0])]));
    world.goal = None;
    assert_eq!(run_tree(&brains, "guard", &mut mind, &world, 2), (Status::Running, vec![]));

    // A player near and hostile: the guard holds, says halt, and follows; the patrol is aborted.
    world.near = Some(7);
    world.cells.insert(7, [1, 0, 0]);
    mind.blackboard.insert("hostile".into(), Value::Bool(true));
    let follow = Intent::Follow { player: 7, distance: 2.0 };
    assert_eq!(
        run_tree(&brains, "guard", &mut mind, &world, 3),
        (Status::Running, vec![Intent::Say("halt".into()), follow.clone()])
    );
    assert_eq!(run_tree(&brains, "guard", &mut mind, &world, 4), (Status::Running, vec![follow]));

    // The player gone: back to the patrol, from its first cell.
    world.near = None;
    assert_eq!(run_tree(&brains, "guard", &mut mind, &world, 5), (Status::Running, vec![Intent::Goal([0, 0, 0])]));
}

#[test]
fn a_guard_that_holds_but_fails_leaves_the_running_child_alone() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"selector":[
            {"guard":{"player_near":6},"do":{"cooldown":100,"do":{"say":"hi"}}},
            {"patrol":[[1,0,0],[2,0,0]]}]}"#,
    ));
    let mut world = Fake { near: Some(3), ..Fake::default() };
    let mut mind = Mind::default();
    // The guard holds and its child succeeds: the selector is done.
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0), (Status::Success, vec![Intent::Say("hi".into())]));
    // Cooling down, the guard fails, so the patrol starts...
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 1), (Status::Running, vec![Intent::Goal([1, 0, 0])]));
    // ...and keeps its leg on the next ticks instead of restarting it.
    for now in 2..5 {
        assert_eq!(run_tree(&brains, "t", &mut mind, &world, now), (Status::Running, vec![]), "tick {now}");
    }
    world.goal = Some(true);
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 5), (Status::Running, vec![Intent::Goal([2, 0, 0])]));
}

#[test]
fn a_finished_tree_keeps_only_cooldowns() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"sequence":[{"cooldown":1,"do":{"say":"a"}},{"parallel":[{"say":"b"},{"wait":0}]},{"repeat":{"say":"c"},"times":1}]}"#,
    ));
    let world = Fake::default();
    let mut mind = Mind::default();
    let mut now = 0;
    while run_tree(&brains, "t", &mut mind, &world, now).0 == Status::Running {
        now += 1;
        assert!(now < 10, "never finished");
    }
    assert!(mind.states.values().all(|s| matches!(s, NodeState::Ready(_))), "{:?}", mind.states);
    assert_eq!(mind.states.len(), 1);
}

#[test]
fn timeout_of_a_wait_fails_on_the_eleventh_tick() {
    let brains = brains_of(&tree_text("t", r#"{"timeout":1,"do":{"wait":5}}"#));
    let world = Fake::default();
    let mut mind = Mind::default();
    for now in 0..10 {
        assert_eq!(run_tree(&brains, "t", &mut mind, &world, now).0, Status::Running, "tick {now}");
    }
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 10).0, Status::Failure);
}

#[test]
fn a_spent_budget_stops_mid_tree_and_the_next_tick_resumes() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"sequence":[{"say":"a"},{"sequence":[{"say":"b"},{"say":"c"},{"wait":1}]}]}"#,
    ));
    let world = Fake::default();
    let mut mind = Mind::default();
    // Three visits: the root, say a, the inner sequence. Say b is the one that runs out.
    let mut rng = seed(9, 1, 0);
    let mut budget = 3;
    let (status, intents) = tick(&brains, "t", &mut mind, &world, &mut rng, 0, &mut budget);
    assert_eq!(status, Status::Running);
    assert_eq!(intents, vec![Intent::Say("a".into())]);
    assert_eq!(budget, 0);
    // A fresh budget walks down to the same leaf: the wait, after b and c.
    let (status, intents) = run_tree(&brains, "t", &mut mind, &world, 1);
    assert_eq!(status, Status::Running);
    assert_eq!(intents, vec![Intent::Say("b".into()), Intent::Say("c".into()), Intent::Wait]);
}

#[test]
fn the_same_inputs_give_the_same_choices() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"random":[{"say":"a"},{"say":"b"},{"say":"c"}],"weights":[1,2,3]}"#,
    ));
    let world = Fake::default();
    let run = || {
        let mut mind = Mind::default();
        (0..30).map(|now| run_tree(&brains, "t", &mut mind, &world, now)).collect::<Vec<_>>()
    };
    let first = run();
    assert_eq!(first, run());
    assert!(first.iter().any(|(_, intents)| *intents != first[0].1), "the random node picks more than one child");
}

#[test]
fn repeat_times_runs_its_child_that_many_times() {
    let brains = brains_of(&tree_text("t", r#"{"repeat":{"set":["n",true]},"times":3}"#));
    let world = Fake::default();
    let mut mind = Mind::default();
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0).0, Status::Running);
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 1).0, Status::Running);
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 2).0, Status::Success);
    assert_eq!(mind.blackboard.get("n"), Some(&Value::Bool(true)));
}

#[test]
fn repeat_without_times_over_a_failing_child_succeeds() {
    let brains = brains_of(&tree_text("t", r#"{"repeat":{"guard":{"stuck":true},"do":{"wait":1}}}"#));
    let world = Fake::default();
    let mut mind = Mind::default();
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0).0, Status::Success);
}

#[test]
fn utility_keeps_its_option_unless_another_beats_it_by_ten_per_cent() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"utility":[{"do":{"wait":1},"score":[{"key":"a","lo":0,"hi":10}]},{"do":{"wait":2},"score":[{"key":"b","lo":0,"hi":10}]}]}"#,
    ));
    let world = Fake::default();
    let mut mind = Mind::default();
    mind.blackboard.insert("a".into(), Value::Num(5.0));
    mind.blackboard.insert("b".into(), Value::Num(5.0));
    // A tie goes to the lower index.
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0), (Status::Running, vec![Intent::Wait]));
    // 0.54 is not more than 1.1 times 0.5: option 0 is kept, so no new wait starts.
    mind.blackboard.insert("b".into(), Value::Num(5.4));
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 1), (Status::Running, vec![]));
    // 0.6 is: option 1 starts.
    mind.blackboard.insert("b".into(), Value::Num(6.0));
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 2), (Status::Running, vec![Intent::Wait]));
}

#[test]
fn cooldown_refuses_a_second_run_until_it_has_passed() {
    let brains = brains_of(&tree_text("t", r#"{"selector":[{"cooldown":5,"do":{"set":["k",true]}}]}"#));
    let world = Fake::default();
    let mut mind = Mind::default();
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0).0, Status::Success);
    // One second later (10 ticks) the cooldown of 5 s still holds.
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 10).0, Status::Failure);
    // Ready 5 s after the child finished.
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 50).0, Status::Success);
}

#[test]
fn set_refuses_a_33rd_key() {
    let brains = brains_of(&tree_text("t", r#"{"set":["k33",1]}"#));
    let world = Fake::default();
    let mut mind = Mind::default();
    for i in 0..MAX_STATE_KEYS {
        mind.blackboard.insert(format!("k{i}"), Value::Num(0.0));
    }
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0).0, Status::Failure);
    mind.blackboard.remove("k0");
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 1).0, Status::Success);
}

/// A write that would take the blackboard past the bytes a mind may be saved with fails and
/// changes nothing; one that keeps it within them goes in.
#[test]
fn set_refuses_a_blackboard_too_big_to_save() {
    let long = "x".repeat(MAX_STATE_STR);
    let brains = brains_of(&tree_text("t", &format!(r#"{{"set":["late","{long}"]}}"#)));
    let world = Fake::default();
    let mut mind = Mind::default();
    for i in 0..15 {
        mind.blackboard.insert(format!("k{i}"), Value::Str(long.clone()));
    }
    let before = mind.blackboard.clone();
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0).0, Status::Failure);
    assert_eq!(mind.blackboard, before);
    mind.blackboard.remove("k0");
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 1).0, Status::Success);
    assert!(Mind::from_json(&mind.to_json(), 1).is_ok(), "what a brain writes reads back");
}

#[test]
fn a_missing_tree_fails_with_no_intents() {
    let brains = Brains::new();
    let world = Fake::default();
    let mut mind = Mind::default();
    assert_eq!(run_tree(&brains, "ghost", &mut mind, &world, 0), (Status::Failure, vec![]));
}

/// A mind saved part way through a tree and read back goes on where it was: the wait keeps
/// its start, the sequence its place, the parallel what each branch did, the cooldown its
/// ready tick; a patrol issues its leg again, since the movement layer's goal is not saved.
#[test]
fn a_saved_mind_goes_on_where_it_was() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"sequence":[
            {"set":["seen",3]},
            {"parallel":[{"say":"a"},{"wait":1}]},
            {"cooldown":60,"do":{"say":"b"}},
            {"patrol":[[1,0,0],[2,0,0]]}]}"#,
    ));
    let mut world = Fake::default();
    let mut mind = Mind::default();
    mind.blackboard.insert("name".into(), Value::Str("ada".into()));
    // tick 0: the set, the say, the wait starts
    assert_eq!(run_tree(&brains, "t", &mut mind, &world, 0), (Status::Running, vec![Intent::Say("a".into()), Intent::Wait]));
    // saved at tick 5, read back: the wait still ends at tick 10
    let back = Mind::from_json(&mind.to_json(), 5).unwrap();
    assert_eq!(back, mind, "a mind with no goal out reads back as it was");
    let mut back = back;
    assert_eq!(run_tree(&brains, "t", &mut back, &world, 9), (Status::Running, vec![]));
    assert_eq!(
        run_tree(&brains, "t", &mut back, &world, 10),
        (Status::Running, vec![Intent::Say("b".into()), Intent::Goal([1, 0, 0])])
    );
    // the first leg is reached and the second is out
    world.goal = Some(true);
    assert_eq!(run_tree(&brains, "t", &mut back, &world, 11), (Status::Running, vec![Intent::Goal([2, 0, 0])]));
    world.goal = None;
    let mut again = Mind::from_json(&back.to_json(), 11).unwrap();
    assert_eq!(again.blackboard.get("seen"), Some(&Value::Num(3.0)));
    assert_eq!(again.blackboard.get("name"), Some(&Value::Str("ada".into())));
    // the one kept running waits on the goal; the one read back issues it again
    assert_eq!(run_tree(&brains, "t", &mut back, &world, 12), (Status::Running, vec![]));
    assert_eq!(run_tree(&brains, "t", &mut again, &world, 12), (Status::Running, vec![Intent::Goal([2, 0, 0])]));
    // forgetting the running nodes keeps the blackboard and starts the tree over
    again.forget_running();
    assert_eq!(again.blackboard.len(), 2);
    assert_eq!(again.states, BTreeMap::new());
}

#[test]
fn a_saved_mind_is_checked_and_its_ticks_brought_back() {
    let ok = |s: &str| Mind::from_json(&format!(r#"{{"bb":{{}},"s":[[[0,1],{s}]]}}"#), 100);
    assert_eq!(ok(r#"{"started":500}"#).unwrap().states.values().next(), Some(&NodeState::Started(100)));
    assert_eq!(ok(r#"{"ready":1000000}"#).unwrap().states.values().next(), Some(&NodeState::Ready(100 + 36_000)));
    assert_eq!(ok(r#"{"ready":7}"#).unwrap().states.values().next(), Some(&NodeState::Ready(7)));
    assert!(ok(r#"{"goal":true}"#).unwrap().states.is_empty(), "a goal that was out is issued again");
    assert_eq!(
        ok(r#"{"patrol":[3,true]}"#).unwrap().states.values().next(),
        Some(&NodeState::Patrol { leg: 3, issued: false })
    );
    assert_eq!(ok(r#"{"count":4000000000}"#).unwrap().states.values().next(), Some(&NodeState::Count(4_000_000_000)));
    for bad in [
        r#"{"child":16}"#,
        r#"{"child":-1}"#,
        r#"{"parallel":[]}"#,
        r#"{"parallel":[null,null,null,null,null]}"#,
        r#"{"parallel":[1]}"#,
        r#"{"count":4294967296}"#,
        r#"{"started":-1}"#,
        r#"{"goal":false}"#,
        r#"{"patrol":[1]}"#,
        r#"{"jump":1}"#,
        r#"{"child":1,"count":1}"#,
        r#"[1]"#,
    ] {
        assert!(ok(bad).is_err(), "{bad} was read");
    }
    let bad_path = |p: &str| Mind::from_json(&format!(r#"{{"bb":{{}},"s":[[{p},{{"child":0}}]]}}"#), 0);
    assert!(bad_path("[16]").is_err());
    assert!(bad_path("[-1]").is_err());
    assert!(bad_path(&format!("[{}]", vec!["0"; MAX_PATH + 1].join(","))).is_err());
    assert!(bad_path(&format!("[{}]", vec!["0"; MAX_PATH].join(","))).is_ok());
    let many = vec![r#"[[0],{"count":1}]"#; MAX_SAVED_STATES + 1].join(",");
    assert!(Mind::from_json(&format!(r#"{{"bb":{{}},"s":[{many}]}}"#), 0).is_err());
    for bb in [r#"{"1x":1}"#, r#"{"a":null}"#, r#"{"a":[1]}"#, r#"[]"#] {
        assert!(Mind::from_json(&format!(r#"{{"bb":{bb},"s":[]}}"#), 0).is_err(), "{bb} was read");
    }
    assert!(Mind::from_json(r#"{"bb":{}}"#, 0).is_err());
    assert!(Mind::from_json(&format!(r#"{{"bb":{{}},"s":[],"x":"{}"}}"#, "a".repeat(MAX_MIND_BYTES)), 0).is_err());
    assert!(Mind::from_json("not json", 0).is_err());
}

#[test]
fn a_place_node_reads_a_target_and_a_block_and_refuses_the_rest() {
    let ok = parse_root(r#"{"place":[[2,1,0],"sodden_dirt"]}"#).unwrap().root;
    assert!(matches!(ok, Node::Place { at: Target::Cell([2, 1, 0]), ref block } if block == "sodden_dirt"));
    assert!(matches!(parse_root(r#"{"place":["bed","dirt"]}"#).unwrap().root, Node::Place { at: Target::Place(_), .. }));
    assert!(parse_root(r#"{"place":[[2,1,0]]}"#).is_err(), "a block is needed");
    assert!(parse_root(r#"{"place":[[2,1,0],"Bad Name"]}"#).is_err(), "block names are names");
}

/// `add` counts a bag up and down from a missing key, never below 0 or past the cap, refuses a key that
/// holds something else, and a `sell` node offers the item as an intent.
#[test]
fn add_counts_within_bounds_and_sell_offers_an_item() {
    let world = Fake::default();
    let mut mind = Mind::default();
    let up = brains_of(&tree_text("t", r#"{"add":["item_wheat",4]}"#));
    assert_eq!(run_tree(&up, "t", &mut mind, &world, 0).0, Status::Success);
    assert_eq!(run_tree(&up, "t", &mut mind, &world, 1).0, Status::Success);
    assert_eq!(mind.blackboard.get("item_wheat"), Some(&Value::Num(8.0)));
    let down = brains_of(&tree_text("t", r#"{"add":["item_wheat",-9]}"#));
    run_tree(&down, "t", &mut mind, &world, 2);
    assert_eq!(mind.blackboard.get("item_wheat"), Some(&Value::Num(0.0)), "never below 0");
    let big = brains_of(&tree_text("t", r#"{"add":["item_wheat",9999]}"#));
    run_tree(&big, "t", &mut mind, &world, 3);
    run_tree(&big, "t", &mut mind, &world, 4);
    assert_eq!(mind.blackboard.get("item_wheat"), Some(&Value::Num(9999.0)), "capped");
    mind.blackboard.insert("flag".into(), Value::Bool(true));
    let odd = brains_of(&tree_text("t", r#"{"add":["flag",1]}"#));
    assert_eq!(run_tree(&odd, "t", &mut mind, &world, 5).0, Status::Failure, "not a number");
    let sell = brains_of(&tree_text("t", r#"{"sell":["wheat",8]}"#));
    let (_, intents) = run_tree(&sell, "t", &mut mind, &world, 6);
    assert_eq!(intents, vec![Intent::Sell { item: "wheat".into(), count: 8 }]);
    assert!(parse_root(r#"{"sell":["wheat",0]}"#).is_err() && parse_root(r#"{"add":["k"]}"#).is_err());
}

#[test]
fn ability_fires_when_the_sense_says_so() {
    let brains = brains_of(&tree_text("t", r#"{"sequence":[{"player_in_sight":12},{"ability":"shoot"}]}"#));
    let mut mind = Mind::default();
    let seen = Fake { sight: Some(4), ..Fake::default() };
    let (_, intents) = run_tree(&brains, "t", &mut mind, &seen, 0);
    assert_eq!(intents, vec![Intent::Ability("shoot".into())]);
    let (_, intents) = run_tree(&brains, "t", &mut Mind::default(), &Fake::default(), 1);
    assert!(intents.is_empty());
}

#[test]
fn ability_ids_are_checked() {
    let err = parse_root(r#"{"sequence":[{"ability":"Bad Id"}]}"#).unwrap_err();
    assert!(err.contains("root.sequence[0]"), "{err}");
    assert!(parse_root(r#"{"ability":""}"#).is_err() && parse_root(r#"{"ability":3}"#).is_err());
    assert!(parse_root(r#"{"ability":"shoot"}"#).is_ok());
}

#[test]
fn health_below_reads_the_agent_scale() {
    assert!(parse_root(r#"{"health_below":120}"#).is_ok());
    assert!(parse_root(r#"{"health_below":255}"#).is_ok());
    assert!(parse_root(r#"{"health_below":256}"#).is_err());
}

#[test]
fn a_hurt_agent_flees_and_a_healthy_one_uses_its_ability() {
    let brains = brains_of(&tree_text(
        "t",
        r#"{"selector":[
            {"guard":{"health_below":120},"do":{"flee":"nearest_player"}},
            {"ability":"shoot"}]}"#,
    ));
    let mut world = Fake { near: Some(7), health: Some(50), ..Fake::default() };
    world.cells.insert(7, [3, 0, 0]);
    let (_, intents) = run_tree(&brains, "t", &mut Mind::default(), &world, 0);
    assert_eq!(intents, vec![Intent::Flee { from: 7, distance: 16.0 }]);
    world.health = Some(200);
    let (_, intents) = run_tree(&brains, "t", &mut Mind::default(), &world, 1);
    assert_eq!(intents, vec![Intent::Ability("shoot".into())]);
}
