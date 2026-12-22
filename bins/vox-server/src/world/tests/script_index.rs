//! The triggers run (scripting.md, "How events are found"): the index follows the entities, a
//! player who walks into a box runs the script and its state is saved, a player who leaves is
//! told so, and a Put that names no script is refused.

use crate::world::*;
use vox_core::trigger::{On, Trigger, Watch};

/// One function for every event; it records the event's kind and counts the calls.
const EVENTS_SRC: &str = "function on_event(ev, ctx)\n  ctx.state.last = ev.kind\n  ctx.state.n = (ctx.state.n or 0) + 1\nend\n";

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-triggers-unit-{}", std::process::id()));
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

/// B11b: an Account trigger's owner is rechecked with the directory. The world gets a batch
/// channel, and the clock is passed in, so a test runs ten minutes at once.
fn owner_world(db: &str) -> (WorldState, mpsc::Receiver<Vec<u64>>) {
    let mut s = open(db);
    let (tx, rx) = mpsc::channel(8);
    s.owner_asks = Some(tx);
    s.owners = OwnerChecks::new(true);
    (s, rx)
}

fn trigger_now(s: &WorldState, id: EntityId) -> Option<Trigger> {
    match s.entities.map.get(&id) {
        Some((_, Component::Trigger(t))) => Some(t.clone()),
        _ => None,
    }
}

/// A trigger on channel 3's signal, owned by `owner` (a script that counts its calls in `n`).
fn owned_signal(script: [u8; 16], owner: Option<u64>) -> Trigger {
    Trigger { watch: Watch::Channel { channel: 3 }, on: vec![On::Signal], owner, ..trigger(script, vec![On::Signal]) }
}

const COUNTS: &str = "function on_event(ev, ctx)\n  ctx.state.n = (ctx.state.n or 0) + 1\nend\n";

#[test]
fn owner_recheck_revoked_owner_switches_off() {
    let (mut s, mut asks) = owner_world(&db("owner-revoked"));
    let hash = s.scripts.add_script(COUNTS.as_bytes()).unwrap();
    let id = put(&mut s, owned_signal(hash, Some(7)));
    s.owner_step(Instant::now());
    assert_eq!(asks.try_recv().ok(), Some(vec![7]), "the owner is asked at once");
    s.owner_answer(7, None);
    assert!(trigger_now(&s, id).is_some_and(|t| t.enabled), "no answer switched the trigger off");
    s.owner_answer(7, Some(false));
    let t = trigger_now(&s, id).expect("the trigger");
    assert!(!t.enabled, "a revoked owner's trigger is still on");
    assert_eq!(t.off.as_deref(), Some("owner is no longer an editor"));
}

#[test]
fn owner_recheck_no_answer_for_ten_minutes_pauses_without_switching_off() {
    let (mut s, mut asks) = owner_world(&db("owner-silent"));
    let hash = s.scripts.add_script(COUNTS.as_bytes()).unwrap();
    let id = put(&mut s, owned_signal(hash, Some(7)));
    let t0 = Instant::now();
    s.owner_step(t0);
    assert!(!s.owners.runs(7, t0), "a trigger waits for the first answer");
    s.owner_step(t0 + Duration::from_secs(9 * 60));
    assert!(!s.owners.paused(7, t0 + Duration::from_secs(9 * 60 + 59)), "paused before ten minutes");
    s.owner_step(t0 + Duration::from_secs(10 * 60));
    assert!(s.owners.paused(7, t0 + Duration::from_secs(10 * 60)), "not paused after ten minutes");
    while asks.try_recv().is_ok() {}
    let t = trigger_now(&s, id).expect("the trigger");
    assert!(t.enabled && t.off.is_none(), "a pause is not a switch-off");
    s.owner_answer_at(7, Some(true), t0 + Duration::from_secs(10 * 60));
    assert!(s.owners.runs(7, t0 + Duration::from_secs(11 * 60)) && !s.owners.paused(7, t0 + Duration::from_secs(11 * 60)), "a first answer ends the pause");
}

#[test]
fn owner_recheck_a_stale_yes_pauses_until_a_fresh_one() {
    let (mut s, mut asks) = owner_world(&db("owner-stale"));
    let hash = s.scripts.add_script(COUNTS.as_bytes()).unwrap();
    let id = put(&mut s, owned_signal(hash, Some(7)));
    let t0 = Instant::now();
    s.owner_step(t0);
    assert!(asks.try_recv().is_ok(), "the owner is asked at once");
    s.owner_answer_at(7, Some(true), t0);
    assert!(s.owners.runs(7, t0 + Duration::from_secs(9 * 60)), "a yes runs for nine minutes");
    assert!(!s.owners.runs(7, t0 + Duration::from_secs(10 * 60)), "a yes older than ten minutes waits");
    assert!(s.owners.paused(7, t0 + Duration::from_secs(10 * 60)), "a stale yes is a pause");
    let t = trigger_now(&s, id).expect("the trigger");
    assert!(t.enabled && t.off.is_none(), "a stale yes is a pause, not a switch-off");
    s.owner_step(t0 + Duration::from_secs(10 * 60));
    s.owner_answer_at(7, Some(true), t0 + Duration::from_secs(10 * 60));
    assert!(s.owners.runs(7, t0 + Duration::from_secs(10 * 60 + 1)), "a fresh yes resumes the trigger");
    assert!(!s.owners.paused(7, t0 + Duration::from_secs(10 * 60 + 1)), "a fresh yes ends the pause");
}

#[test]
fn owner_recheck_no_directory_runs() {
    let mut s = open(&db("owner-local"));
    let hash = s.scripts.add_script(COUNTS.as_bytes()).unwrap();
    let id = put(&mut s, owned_signal(hash, Some(7)));
    assert!(s.owners.runs(7, Instant::now()), "local play runs an owner's triggers with no answer");
    s.script_index.signal(s.script_tick, 3, 1, crate::triggers::Cause::Fact);
    s.script_step();
    assert_eq!(state_of(&s, id)["n"], 1, "the owner's trigger did not run");
}

#[test]
fn owner_recheck_a_positive_answer_lets_a_waiting_trigger_run() {
    let (mut s, mut asks) = owner_world(&db("owner-waiting"));
    let hash = s.scripts.add_script(COUNTS.as_bytes()).unwrap();
    let id = put(&mut s, owned_signal(hash, Some(7)));
    s.owner_step(Instant::now());
    assert!(asks.try_recv().is_ok(), "the owner is asked at once");
    s.script_index.signal(s.script_tick, 3, 1, crate::triggers::Cause::Fact);
    s.script_step();
    assert_eq!(state_of(&s, id)["n"], serde_json::Value::Null, "the trigger ran before any answer");
    s.owner_answer(7, Some(true));
    s.script_index.signal(s.script_tick, 3, 1, crate::triggers::Cause::Fact);
    s.script_step();
    assert_eq!(state_of(&s, id)["n"], 1, "the trigger did not run after a yes");
}

/// A box of one column from block 0 to 4 above the origin, watched on `on`.
fn trigger(script: [u8; 16], on: Vec<On>) -> Trigger {
    Trigger {
        name: "gate".into(),
        watch: Watch::Box { min: [0, 0, 0], max: [1, 4, 1] },
        on,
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

/// Joins a guest standing at `at`. The receiver is returned so the channel stays open.
fn join(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], None, Some(at), None);
    rx
}

fn state_of(s: &WorldState, id: EntityId) -> serde_json::Value {
    let data = s.scripts.state(&format!("e{}", id.0)).map_or_else(|| "{}".to_owned(), |t| t.data.clone());
    serde_json::from_str(&data).unwrap()
}

#[test]
fn walking_into_a_box_runs_the_script_and_saves_its_state() {
    let path = db("walk-in");
    let mut s = open(&path);
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    s.script_step();
    assert_eq!(state_of(&s, id), serde_json::json!({"last": "enter", "n": 1}));
    assert_eq!(s.script_failures.get(&id), None, "the call failed");
    s.flush().unwrap();
    drop(s);
    assert_eq!(state_of(&open(&path), id), serde_json::json!({"last": "enter", "n": 1}), "the state did not survive a reopen");
}

/// A witness walking into a box sets off nothing, unless the world has `witness_triggers`.
#[test]
fn witness_sets_off_no_box_trigger_unless_witness_triggers() {
    let path = db("witness-box");
    let mut s = open(&path);
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let (tx, _rx) = mpsc::channel(16_384);
    s.join_as(1, tx, PROTOCOL, "Witness".into(), vec![], None, Some([0.5, 3.0, 0.5]), None, true);
    s.script_step();
    assert_eq!(state_of(&s, id), serde_json::json!({}), "a witness sets off no box");
    s.cfg.witness_triggers = true;
    s.script_step();
    assert_eq!(state_of(&s, id), serde_json::json!({"last": "enter", "n": 1}), "with witness_triggers a witness does");
}

/// Sets stone at (1, 1, 1), inside the trigger's box: the one edit the judge tests.
const SET_STONE_SRC: &str = "function on_event(ev, ctx)\n  vox.blocks.set(1, 1, 1, \"stone\")\nend\n";

#[test]
fn a_script_edit_in_someone_elses_plot_is_refused_and_applies_nothing() {
    let path = db("plot-refused");
    let mut s = open(&path);
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
    let hash = s.scripts.add_script(SET_STONE_SRC.as_bytes()).unwrap();
    let mut t = trigger(hash, vec![On::Enter]);
    t.owner = Some(8);
    let id = put(&mut s, t);
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    let seq = s.seq;
    s.script_step();
    assert_eq!(s.script_failures.get(&id), Some(&1), "the judge refuses the call");
    assert_eq!(s.world.get([1, 1, 1]), 0, "a refused call applies nothing");
    assert_eq!(s.seq, seq, "no edit was made");
}

#[test]
fn a_script_edit_by_a_builder_is_logged_as_the_script_and_not_counted() {
    let path = db("builder-edit");
    let mut s = open(&path);
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
    let hash = s.scripts.add_script(SET_STONE_SRC.as_bytes()).unwrap();
    let mut t = trigger(hash, vec![On::Enter]);
    t.owner = Some(7);
    put(&mut s, t);
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    s.script_step();
    assert_eq!(s.world.get([1, 1, 1]), 2, "the stone is set");
    let (_, _, name, account, cell, old, block) = s.log.last().unwrap().clone();
    assert_eq!((name.as_str(), account, cell, old, block), ("script:gate", Some(7), [1, 1, 1], 0, 2));
    assert_eq!(s.net.get(7), 0, "a script's edit is not the player's Authority count");
}

#[test]
fn leaving_the_world_is_told_as_leave() {
    let mut s = open(&db("leave"));
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter, On::Leave]));
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    s.script_step();
    assert_eq!(state_of(&s, id)["last"], "enter");
    s.leave(1);
    s.script_step();
    assert_eq!(state_of(&s, id), serde_json::json!({"last": "leave", "n": 2}));
}

#[test]
fn a_put_naming_no_script_is_refused() {
    let mut s = open(&db("no-script"));
    // the editor who makes it is its owner (scripting.md, decision 8)
    let edit = |script| Edit::Put { entity: None, expect: None, component: Component::Trigger(Trigger { owner: Some(1), ..trigger(script, vec![On::Enter]) }) };
    // a signed-in editor, with the place in reach: the script is checked after the place and the rights
    let at = Some([0.5, 3.0, 0.5]);
    assert!(matches!(s.judge(&edit([9; 16]), Role::Editor, Some(1), at, None), Err(EntityWhy::NoSuchScript)));
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    assert!(!matches!(s.judge(&edit(hash), Role::Editor, Some(1), at, None), Err(EntityWhy::NoSuchScript)));
}

#[test]
fn script_tick_advances_with_a_trigger_and_persists() {
    let path = db("tick");
    let mut s = open(&path);
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    put(&mut s, trigger(hash, vec![On::Enter]));
    for _ in 0..3 {
        s.script_step();
    }
    assert_eq!(s.script_tick, 3);
    s.flush().unwrap();
    drop(s);
    assert_eq!(open(&path).script_tick, 3, "the script tick was not kept");
}

#[test]
fn a_deadline_that_passes_in_the_first_call_is_a_failure() {
    // a call that began the tick with the whole budget cannot be put back for a later tick: the
    // deadline failing it is a failure (scripting.md, Budgets), and so it is not carried forever.
    // A later call, which began with less, is put back instead.
    let mut s = open(&db("deadline-first"));
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let at = [0.5, 3.0, 0.5];
    let _rx = join(&mut s, 1, at);
    s.script_index.scan_boxes(1, &[(1, Some(at))]);
    let evs = s.script_index.drain(1);
    assert_eq!(evs.len(), 1, "the enter was not raised");
    let players = s.script_players();
    let passed = Deadline::after(std::time::Duration::ZERO);
    assert_eq!(s.script_call(&evs[0], &players, passed, false), Some(true), "a later call is not put back");
    assert_eq!(s.script_failures.get(&id), None, "a put-back call was counted");
    assert_eq!(s.script_call(&evs[0], &players, passed, true), Some(false), "the first call did not run");
    assert_eq!(s.script_failures.get(&id), Some(&1), "the tick's first call was not counted");
    let why = s.scripts.state(&format!("e{}", id.0)).and_then(|t| t.last_error.clone());
    assert!(why.is_some_and(|w| w.contains("deadline")), "the failure is not the deadline");
}

#[test]
fn a_leave_that_waits_past_a_tick_is_still_delivered() {
    // 40 players enter together and are all called (the call cap is 32, so two ticks); then all
    // 40 leave together, and the cap leaves 8 of the leaves queued in the index for a later
    // tick, when their players have gone
    let mut s = open(&db("waiting-leave"));
    s.script_budget = ROOMY_BUDGET;
    let hash = s.scripts.add_script(EVENTS_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter, On::Leave]));
    let _rx: Vec<_> = (1..=40).map(|c| join(&mut s, c, [0.5, 3.0, 0.5])).collect();
    for _ in 0..2 {
        s.script_step();
    }
    for c in 1..=40 {
        s.leave(c);
    }
    for _ in 0..4 {
        s.script_step();
    }
    assert_eq!(state_of(&s, id), serde_json::json!({"last": "leave", "n": 80}), "an enter or leave was dropped");
}

#[test]
fn nothing_runs_when_the_world_has_no_triggers() {
    let mut s = open(&db("no-triggers"));
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    for _ in 0..3 {
        s.script_step();
    }
    assert_eq!(s.script_tick, 0, "the script tick moved with no trigger");
    assert!(s.script_insts.is_empty() && s.script_carry.is_empty());
}

#[test]
fn judge_refuses_an_account_edit_in_someone_elses_plot() {
    use crate::script_host::Host;
    use vox_core::trigger::{Action, Authority, Denied};
    let mut s = open(&db("judge-plot"));
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 10, z1: 10, builders: vec![7] }];
    let stone = vec![Action::SetBlock { cell: [1, 1, 1], name: "stone".into() }];
    let (owner, other) = (Authority::Account(7), Authority::Account(8));
    assert_eq!(s.script_view(&other, &[], None).judge(&other, &stone), Err((0, Denied::NotYours)));
    assert_eq!(s.script_view(&owner, &[], None).judge(&owner, &stone), Ok(()));
    // the World has no account, so every plot is someone else's to it; outside a plot it may edit
    assert_eq!(s.script_view(&Authority::World, &[], None).judge(&Authority::World, &stone), Err((0, Denied::NotYours)));
    let outside = vec![Action::SetBlock { cell: [20, 1, 20], name: "stone".into() }];
    assert_eq!(s.script_view(&Authority::World, &[], None).judge(&Authority::World, &outside), Ok(()));
}

#[test]
fn spend_refuses_past_the_bucket_and_charges_nothing_on_refusal() {
    use crate::script_host::{Host, Spend};
    use vox_core::trigger::{Authority, Denied};
    let s = open(&db("spend"));
    let world = Authority::World;
    let view = s.script_view(&world, &[], None);
    // three notices to one player are past its two a second: the whole batch is refused
    let greedy = Spend { cells: 10, notices: vec![Some(5), Some(5), Some(5)] };
    assert_eq!(view.spend(&greedy), Err(Denied::Rate));
    // the refused batch took none of its 10 cells, so a full fill's worth still fits
    assert_eq!(view.spend(&Spend { cells: MAX_FILL_CELLS as u64, notices: vec![] }), Ok(()));
    // nor any of its notices: the player still has both of the two a second
    assert_eq!(view.spend(&Spend { cells: 0, notices: vec![Some(5), Some(5)] }), Ok(()));
}

/// A pack folder in the temp dir with one prop `crate` (one cell, colliding); returns the folder
/// and the prop's hash. The caller removes the folder.
pub(super) fn one_prop_pack(tag: &str) -> (std::path::PathBuf, [u8; 16]) {
    let folder = std::env::temp_dir().join(format!("vox-world-pack-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("props")).unwrap();
    let def: vox_art::prop::PropDef = serde_json::from_str(
        r#"{ "id": "crate", "name": "crate", "scale": "prop", "size": [4, 4, 4], "pivot": [1, 0, 1],
                 "place": { "on": ["floor"], "footprint": [[0, 0]], "height": 2 }, "collide": "footprint", "palette_version": 1 }"#,
    )
    .unwrap();
    let mut grid = vox_art::VoxelGrid::new(def.scale.scale(), def.size).unwrap();
    grid.set([1, 0, 1], 1).unwrap();
    let (bytes, hash) = vox_format::prop::PropBlob { def, grid }.encode().unwrap();
    std::fs::write(folder.join("props").join(format!("{}.voxp", hash.hex())), bytes).unwrap();
    let mut cat = vox_format::prop::Catalogue::default();
    cat.props.insert("crate".to_string(), vox_format::prop::CatalogueEntry { hash, name: "crate".to_string(), tags: vec![] });
    std::fs::write(folder.join("props/catalogue.json"), cat.encode().unwrap()).unwrap();
    (folder, hash.0)
}

#[test]
fn only_pack_is_the_authoritys_own_pack_alone() {
    use vox_core::entity::Prop;
    use vox_core::trigger::Authority;
    let (folder, hash) = one_prop_pack("only-pack");
    let mut s = open(&db("only-pack"));
    s.props = props::PropLibrary::load(std::path::Path::new("/no/such/props"));
    s.props.add_pack("cave-stone", &folder);
    let prop = Prop { prop: hash, at: [0, 0, 0], yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None };
    let id = s.entities.put(1, 0, "p".into(), None, None, Component::Prop(prop)).unwrap();
    let only = |s: &WorldState, auth: &Authority| s.script_view(auth, &[], None).prop_spot(id).unwrap().only_pack;
    let cave = Authority::Pack { pack: "cave-stone".into() };
    assert!(only(&s, &cave), "the one pack that defines the prop may watch it");
    assert!(!only(&s, &Authority::Pack { pack: "sea-glass".into() }), "another pack may not");
    assert!(!only(&s, &Authority::World));
    assert!(!only(&s, &Authority::Account(7)));
    // a second pack defining the same prop makes it no pack's alone
    s.props.add_pack("sea-glass", &folder);
    assert!(!only(&s, &cave), "two packs define it, so neither owns it");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_full_notice_map_frees_the_players_who_have_refilled() {
    use vox_core::trigger::Denied;
    let one = |id: u32| std::collections::BTreeMap::from([(id, 1u32)]);
    let mut b = ScriptBuckets::default();
    for id in 0..MAX_NOTICE_BUCKETS as u32 {
        assert_eq!(b.take(0.0, None, 0, &one(id)), Ok(()));
    }
    assert_eq!(b.take(0.5, None, 0, &one(1000)), Err(Denied::Rate), "all of them still owe tokens");
    assert_eq!(b.take(2.0, None, 0, &one(1000)), Ok(()), "a second later each holds its burst again");
    assert!(b.notices.len() <= MAX_NOTICE_BUCKETS);
}

#[test]
fn a_full_authority_map_frees_the_authorities_that_have_refilled() {
    use vox_core::trigger::Denied;
    let none = std::collections::BTreeMap::new();
    let mut b = ScriptBuckets::default();
    for id in 0..MAX_SCRIPT_BUCKETS as u64 {
        assert_eq!(b.take(0.0, Some(id), 1, &none), Ok(()));
    }
    assert_eq!(b.take(0.0, Some(9999), 1, &none), Err(Denied::Rate), "all of them still owe cells");
    // a cell bucket refills its burst (64^3 cells) at FILL_CELLS_PER_MINUTE: about 60 seconds
    assert_eq!(b.take(20.0, Some(9999), 1, &none), Err(Denied::Rate), "not yet refilled at 20 seconds");
    assert_eq!(b.take(61.0, Some(9999), 1, &none), Ok(()), "after the refill time each holds its burst");
}

/// A script that asks for a call of `later` one tenth of a second on, and passes its argument on.
const AFTER_SRC: &str = "function on_event(ev, ctx)\n  if ev.kind == \"enter\" then\n    vox.after(0.1, \"later\", \"hi\")\n  end\nend\nfunction later(ev, ctx)\n  ctx.state.later = ev.arg\n  ctx.state.kind = ev.kind\nend\n";

#[test]
fn a_vox_after_call_runs_when_due() {
    let mut s = open(&db("after"));
    s.script_budget = ROOMY_BUDGET;
    let hash = s.scripts.add_script(AFTER_SRC.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    s.script_step();
    assert!(state_of(&s, id).get("later").is_none(), "the call ran before it was due");
    assert_eq!(s.script_after.len(), 1, "the request is queued");
    s.script_step();
    assert_eq!(state_of(&s, id)["later"], "hi", "the call did not run when due");
    assert_eq!(state_of(&s, id)["kind"], "after");
    assert!(s.script_after.is_empty(), "a called request is taken off the queue");
}

/// Props placed while a world has no agents are still there for the agents placed later: the
/// world opens with a colliding prop, ticks with no agents, then an agent is placed.
#[test]
fn agents_placed_later_see_the_props_already_there() {
    let mut s = open(&db("agent-props"));
    let (folder, _) = put_prop(&mut s, "agent-props");
    s.props.index_all(s.entities.map.iter().map(|(id, (_, c))| (*id, c)));
    let under = cell_under_prop(&s).expect("the prop covers a cell");
    // the agents' files first: the occupancy is followed on every step, so it lives in this one
    s.agents = crate::agents::tick::AgentWorld::new(crate::agents::tests::files(), &s.cfg.palette, None, &s.cfg.palette, "unit");
    for _ in 0..3 {
        s.agent_step();
    }
    let agent = Component::Agent(vox_core::agent::Agent { def: "villager".into(), home: [8.5, 1.0, 8.5], leash_m: 2.0, params: "{}".into() });
    s.entities.put(1, 0, "p".into(), None, None, agent).unwrap();
    s.agent_step();
    assert!(s.agents.prop_at(under), "the agents do not see the prop at {under:?}");
    let _ = std::fs::remove_dir_all(folder);
}

/// The first cell near the origin that a solid block may take as far as the world is concerned,
/// but where a colliding prop stands (`block_clear`), or None.
fn cell_under_prop(s: &WorldState) -> Option<[i32; 3]> {
    (-2..4).flat_map(|x| (0..4).flat_map(move |y| (-2..4).map(move |z| [x, y, z]))).find(|c| s.block_known(*c, 2).is_ok() && s.block_clear(*c, 2).is_err())
}

/// Everything waiting in a player's channel, the entity batches' changes only.
fn entity_changes(rx: &mut mpsc::Receiver<Message>) -> Vec<EntityChange> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        let Message::Binary(b) = m else { continue };
        if let ToClient::Entities(batch) = vox_core::wire::decode(&b).unwrap() {
            out.extend(batch);
        }
    }
    out
}

/// A prop of the test pack, put and indexed as an edit puts it. The folder is the caller's to remove.
fn put_prop(s: &mut WorldState, tag: &str) -> (std::path::PathBuf, EntityId) {
    use vox_core::entity::Prop;
    let (folder, hash) = one_prop_pack(tag);
    s.props = props::PropLibrary::load(std::path::Path::new("/no/such/props"));
    s.props.add_pack("cave-stone", &folder);
    let prop = Component::Prop(Prop { prop: hash, at: [0, 0, 0], yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None });
    let id = s.entities.put(1, 0, "p".into(), None, None, prop.clone()).unwrap();
    s.props.index_change(id, None, Some(&prop));
    (folder, id)
}

#[test]
fn a_refused_script_batch_applies_nothing_and_fails_the_call() {
    let mut s = open(&db("refused-batch"));
    let (folder, _) = put_prop(&mut s, "refused-batch");
    let blocked = cell_under_prop(&s).expect("the prop covers a cell");
    // the first two cells are free; the third is under the prop, so the whole batch is refused
    let src = format!(
        "function on_event(ev, ctx)\n  vox.blocks.set(8, 1, 8, \"stone\")\n  vox.blocks.set(8, 2, 8, \"stone\")\n  vox.blocks.set({}, {}, {}, \"stone\")\nend\n",
        blocked[0], blocked[1], blocked[2]
    );
    let hash = s.scripts.add_script(src.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let _rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    let seq = s.seq;
    s.script_step();
    assert_eq!(s.script_failures.get(&id), Some(&1), "the world's check refuses the call");
    let err = s.scripts.state(&format!("e{}", id.0)).and_then(|t| t.last_error.clone()).unwrap_or_default();
    assert!(err.contains("refused"), "the failure is the block check: {err}");
    assert_eq!(s.world.get([8, 1, 8]), 0, "an earlier block of the batch was applied");
    assert_eq!(s.world.get([8, 2, 8]), 0, "an earlier block of the batch was applied");
    assert_eq!(s.world.get(blocked), 0, "the refused block was applied");
    assert_eq!(s.seq, seq, "an edit was made");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_script_sets_a_prop_state_and_it_is_broadcast() {
    let mut s = open(&db("set-state"));
    s.script_budget = ROOMY_BUDGET;
    let (folder, pid) = put_prop(&mut s, "set-state");
    let src = format!("function on_event(ev, ctx)\n  vox.props.set_state({}, 3)\nend\n", pid.0);
    let hash = s.scripts.add_script(src.as_bytes()).unwrap();
    let id = put(&mut s, trigger(hash, vec![On::Enter]));
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    // the join's own snapshot is not the change under test
    let _ = entity_changes(&mut rx);
    let seq = s.seq;
    s.script_step();
    assert_eq!(s.script_failures.get(&id), None, "the call failed");
    assert_eq!(s.seq, seq + 1, "the state change is one edit");
    assert!(matches!(s.entities.map.get(&pid), Some((_, Component::Prop(p))) if p.state == 3), "the prop's state did not change");
    let sent = entity_changes(&mut rx);
    assert!(sent.iter().any(|c| c.entity == pid && matches!(&c.component, Some(Component::Prop(p)) if p.state == 3)), "the new state was not broadcast");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_signal_chain_stops_at_the_deepest_depth() {
    let mut s = open(&db("signal-depth"));
    s.script_budget = ROOMY_BUDGET;
    // each call sends on the channel it listens to: the chain goes one deeper each call
    let src = "function on_event(ev, ctx)\n  ctx.state.n = (ctx.state.n or 0) + 1\n  vox.channel.send(3, 1)\nend\n";
    let hash = s.scripts.add_script(src.as_bytes()).unwrap();
    let t = Trigger {
        name: "loop".into(),
        watch: Watch::Channel { channel: 3 },
        on: vec![On::Signal],
        script: hash,
        func: "on_event".into(),
        params: "{}".into(),
        owner: None,
        enabled: true,
        off: None,
    };
    let id = put(&mut s, t);
    s.script_index.signal(s.script_tick, 3, 1, crate::triggers::Cause::Fact);
    for _ in 0..12 {
        s.script_step();
    }
    assert_eq!(state_of(&s, id)["n"], 5, "the calls at depths 0 to 4 ran, and the one past the deepest did not");
    assert_eq!(s.script_failures.get(&id), Some(&1), "the raise past the deepest depth is the raiser's failure");
}
