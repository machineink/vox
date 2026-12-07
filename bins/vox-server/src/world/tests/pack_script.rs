//! A required script pack's triggers (content-packs.md, l; scripting.md, Authority): each bound
//! to the props of its pack, called in the pack's own VM under the Pack rights with the prop as
//! the anchor, its state kept per prop, and its failures and switch-off kept per (pack, trigger).

use crate::world::*;
use vox_core::entity::Prop;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
/// The base catalogue's Crate: no pack's trigger may watch it.
const BASE_CRATE: &str = "241fdaa00ada20a4caa7f179bcd42612";
const COUNT: &str = "function on_use(ev, ctx)\n  ctx.state.n = (ctx.state.n or 0) + 1\nend\n";
const FAIL: &str = "function on_use(ev, ctx)\n  error('boom')\nend\n";
const SET_BLOCK: &str = "function on_use(ev, ctx)\n  vox.blocks.set(1, 0, 0, 'stone')\nend\n";
const RAISE: &str = "function on_use(ev, ctx)\n  vox.props.set_state(ev.prop, 2)\nend\n";
// big tables made in one step each (as the world's memory bomb), so the pack's 4 MB runs out
// within a call's budget
const BOMB: &str = "local cache = {}\nfunction on_use(ev, ctx)\n  for i = 1, 100 do\n    cache[#cache + 1] = table.create(4096, 1)\n  end\nend\n";

/// A fresh folder for one test's database and packs.
fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vox-pack-script-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A pack's files, each with its path in the pack.
type Files = Vec<(String, Vec<u8>)>;

/// The catalogue and blob of one prop `tally`, which only the pack defines: its files, its hash
/// as bytes, and as the 32 hex digits a trigger names it by.
fn tally_prop() -> (Files, [u8; 16], String) {
    named_prop("tally")
}

/// The catalogue and blob of one prop called `id`, which only the pack defines (see `tally_prop`).
fn named_prop(id: &str) -> (Files, [u8; 16], String) {
    let def: vox_art::prop::PropDef = serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "scale": "prop", "size": [4, 4, 4], "pivot": [1, 0, 1],
        "place": { "on": ["floor"], "footprint": [[0, 0]], "height": 2 }, "collide": "footprint", "palette_version": 1,
    }))
    .unwrap();
    let mut grid = vox_art::VoxelGrid::new(def.scale.scale(), def.size).unwrap();
    grid.set([1, 0, 1], 1).unwrap();
    let (bytes, hash) = vox_format::prop::PropBlob { def, grid }.encode().unwrap();
    let mut cat = vox_format::prop::Catalogue::default();
    cat.props.insert(id.to_string(), vox_format::prop::CatalogueEntry { hash, name: id.to_string(), tags: vec![] });
    let files = vec![(format!("props/{}.voxp", hash.hex()), bytes.to_vec()), ("props/catalogue.json".to_string(), cat.encode().unwrap().to_vec())];
    (files, hash.0, hash.hex())
}

/// `triggers.json` with one use trigger per (name, script stem, prop hash).
fn triggers(list: &[(&str, &str, &str)]) -> (String, Vec<u8>) {
    let items: Vec<_> = list
        .iter()
        .map(|(name, script, prop)| serde_json::json!({ "name": name, "script": script, "fn": "on_use", "on": ["use"], "watch": { "prop": prop } }))
        .collect();
    ("triggers.json".to_string(), serde_json::json!({ "triggers": items }).to_string().into_bytes())
}

/// Unpacks content pack `id` (`files` plus its `pack.json`) under `packs`, in the folder its
/// BLAKE3 names. Returns that name.
fn unpack(packs: &std::path::Path, id: &str, files: Files) -> String {
    let listed: Vec<_> = files.iter().map(|(p, b)| serde_json::json!({ "path": p, "sha256": vox_dist::sha256_hex(b), "size": b.len() })).collect();
    let manifest = serde_json::json!({
        "schema": 1, "id": id, "version": "1.0.0", "kind": "content", "name": id,
        "protocol": { "min": 17, "max": 99 }, "files": listed,
    })
    .to_string();
    let hash = vox_dist::pack::pack_hash(manifest.as_bytes());
    let folder = packs.join(&hash);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("pack.json"), &manifest).unwrap();
    for (path, bytes) in files {
        let file = folder.join(&path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    hash
}

/// A new world under `d` that requires pack `id` (folder `hash`), with a stone floor.
fn start(d: &std::path::Path, id: &str, hash: &str) -> WorldState {
    start_with(d, &[(id, hash)])
}

/// A new world under `d` that requires each (pack id, folder) of `packs`, in that order, with a
/// stone floor.
fn start_with(d: &std::path::Path, packs: &[(&str, &str)]) -> WorldState {
    let listed: Vec<_> = packs.iter().map(|(id, hash)| serde_json::json!({ "id": id, "blake3": hash })).collect();
    let level = serde_json::json!({
        "world": { "packs": listed },
        "boxes": [{ "block": "stone", "from": [-8, -1, -8], "to": [8, -1, 8] }],
    });
    let mut c = Config::new(d.join("w.db").to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    c.name = "unit".into();
    c.seed = Some(level.to_string());
    c.blocks_json = Some(BLOCKS.into());
    c.packs = Some(d.join("packs"));
    c.editors_all = true;
    let mut s = WorldState::open(c).unwrap();
    s.script_budget = ROOMY_BUDGET;
    s
}

/// Places a `tally` prop at `x` (5 cm units) and syncs it, as an edit does.
fn place(s: &mut WorldState, hash: [u8; 16], x: i32) -> EntityId {
    s.seq += 1;
    let prop = Prop { prop: hash, at: [x, 0, 0], yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None };
    let id = s.entities.put(s.seq, 0, "p".into(), None, None, Component::Prop(prop)).unwrap();
    s.script_sync(id);
    id
}

/// Joins one player standing near the origin. The receiver keeps the channel open.
fn join(s: &mut WorldState) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], Some(7), Some([0.5, 3.0, 0.5]), None);
    rx
}

/// One use of `prop` by player 1, then one script tick.
fn use_prop(s: &mut WorldState, prop: EntityId) {
    s.script_index.use_prop(s.script_tick, prop, 1);
    s.script_step();
}

fn bound(s: &WorldState) -> usize {
    s.packs.as_ref().map_or(0, |a| a.runtime.bindings.len())
}

/// The id of the pack's first trigger.
fn first(s: &WorldState) -> EntityId {
    s.packs.as_ref().expect("packs").runtime.triggers[0].id
}

fn n_of(s: &WorldState, key: &str) -> Option<i64> {
    let st = s.scripts.state(key)?;
    serde_json::from_str::<serde_json::Value>(&st.data).ok()?.get("n")?.as_i64()
}

fn state_of(s: &WorldState, id: EntityId) -> Option<u8> {
    match s.entities.map.get(&id) {
        Some((_, Component::Prop(p))) => Some(p.state),
        _ => None,
    }
}

#[test]
fn pack_script_counts_uses_of_its_own_prop() {
    let d = dir("count");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("count-uses", "count", &hex)]));
    files.push(("scripts/count.luau".into(), COUNT.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "count-pack", files);
    let mut s = start(&d, "count-pack", &pack);
    let _rx = join(&mut s);
    let a = place(&mut s, hash, 10);
    let b = place(&mut s, hash, 20);
    assert_eq!(bound(&s), 2, "each prop of the pack's hash is bound");
    use_prop(&mut s, a);
    use_prop(&mut s, a);
    use_prop(&mut s, b);
    let key = |p: EntityId| format!("pcount-pack/count-uses/{}", p.0);
    assert_eq!(n_of(&s, &key(a)), Some(2), "a's state counts its own uses");
    assert_eq!(n_of(&s, &key(b)), Some(1), "b's state counts its own");
    // a prop that goes takes its binding with it
    s.seq += 1;
    let seq = s.seq;
    s.entities.remove(seq, 0, "p".into(), None, b);
    s.script_sync(b);
    assert_eq!(bound(&s), 1);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_cannot_set_a_block() {
    let d = dir("block");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("shout", "set", &hex)]));
    files.push(("scripts/set.luau".into(), SET_BLOCK.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "set-pack", files);
    let mut s = start(&d, "set-pack", &pack);
    let _rx = join(&mut s);
    let a = place(&mut s, hash, 10);
    let stone = s.block_of("stone").expect("stone");
    use_prop(&mut s, a);
    assert_ne!(s.world.get([1, 0, 0]), stone, "a pack's call set a block");
    assert_eq!(s.script_failures.get(&first(&s)), Some(&1), "the Pack authority's refusal fails the call");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_sets_its_own_prop_within_16_m() {
    let d = dir("raise");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("raise", "raise", &hex)]));
    files.push(("scripts/raise.luau".into(), RAISE.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "raise-pack", files);
    let mut s = start(&d, "raise-pack", &pack);
    let _rx = join(&mut s);
    let a = place(&mut s, hash, 10);
    assert_eq!(state_of(&s, a), Some(0));
    use_prop(&mut s, a);
    assert_eq!(state_of(&s, a), Some(2), "the trigger did not set its own prop's state");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_a_base_prop_trigger_is_off_at_load() {
    let d = dir("base");
    let files = vec![triggers(&[("count-uses", "count", BASE_CRATE)]), ("scripts/count.luau".into(), COUNT.as_bytes().to_vec())];
    let pack = unpack(&d.join("packs"), "base-watch", files);
    let s = start(&d, "base-watch", &pack);
    let st = s.scripts.state("pbase-watch/count-uses").expect("the off state is kept");
    assert_eq!(st.off.as_deref(), Some("its prop is not only this pack's"));
    assert_eq!(bound(&s), 0, "an off trigger is bound to no prop");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_five_failures_switch_off_the_trigger_for_every_prop() {
    let d = dir("fail");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("fail-on", "fail", &hex)]));
    files.push(("scripts/fail.luau".into(), FAIL.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "fail-pack", files);
    let mut s = start(&d, "fail-pack", &pack);
    let _rx = join(&mut s);
    let a = place(&mut s, hash, 10);
    let b = place(&mut s, hash, 20);
    for _ in 0..5 {
        use_prop(&mut s, a);
    }
    let st = s.scripts.state("pfail-pack/fail-on").expect("the state is kept");
    assert!(st.off.as_deref().is_some_and(|r| r.starts_with("too many errors")), "{:?}", st.off);
    assert_eq!(s.script_failures.get(&first(&s)), Some(&5));
    // the other prop is not called: the switch-off is for the trigger, not the prop
    use_prop(&mut s, b);
    assert_eq!(s.script_failures.get(&first(&s)), Some(&5), "a switched-off trigger was called for another prop");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_a_memory_bomb_switches_off_only_its_own_packs_trigger() {
    let d = dir("bomb-two");
    // the counting pack is required first, so its trigger comes first in the runtime's order;
    // both VMs number their instances from 0, so the bomb's blame (0) names the counter's too
    let (mut good_files, good_hash, good_hex) = named_prop("tally");
    good_files.push(triggers(&[("count-uses", "count", &good_hex)]));
    good_files.push(("scripts/count.luau".into(), COUNT.as_bytes().to_vec()));
    let good = unpack(&d.join("packs"), "good-pack", good_files);
    let (mut bad_files, bad_hash, bad_hex) = named_prop("bomb");
    bad_files.push(triggers(&[("bomb", "bomb", &bad_hex)]));
    bad_files.push(("scripts/bomb.luau".into(), BOMB.as_bytes().to_vec()));
    let bad = unpack(&d.join("packs"), "bomb-pack", bad_files);
    let mut s = start_with(&d, &[("good-pack", &good), ("bomb-pack", &bad)]);
    let _rx = join(&mut s);
    let g = place(&mut s, good_hash, 10);
    let b = place(&mut s, bad_hash, 20);
    use_prop(&mut s, g);
    use_prop(&mut s, b);
    let st = s.scripts.state("pbomb-pack/bomb").expect("the bomb's off state is kept");
    assert_eq!(st.off.as_deref(), Some("out of memory"), "the bomb's pack trigger was not switched off");
    assert!(s.scripts.state("pgood-pack/count-uses").is_none_or(|st| st.off.is_none()), "the other pack's trigger was switched off");
    // the counter keeps running for its prop
    use_prop(&mut s, g);
    assert_eq!(n_of(&s, &format!("pgood-pack/count-uses/{}", g.0)), Some(2), "the counter stopped");
    let _ = std::fs::remove_dir_all(d);
}

/// A pack's trigger switched off as too slow keeps its reason in its state, and is not called
/// again for any prop (`pack_switch_off`). The overrun itself is timed, so this test switches it
/// off directly; the timed path is `switch_off_a_call_that_overruns_far_past_its_deadline_is_switched_off_at_once`.
#[test]
fn pack_script_a_trigger_switched_off_as_too_slow_is_not_called_again() {
    let d = dir("slow");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("slow-on", "count", &hex)]));
    files.push(("scripts/count.luau".into(), COUNT.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "slow-pack", files);
    let mut s = start(&d, "slow-pack", &pack);
    let _rx = join(&mut s);
    let a = place(&mut s, hash, 10);
    use_prop(&mut s, a);
    assert_eq!(n_of(&s, &format!("pslow-pack/slow-on/{}", a.0)), Some(1), "the first call did not run");
    s.script_switch_off(first(&s), "too slow".to_owned());
    let st = s.scripts.state("pslow-pack/slow-on").expect("the switch-off is kept");
    assert_eq!(st.off.as_deref(), Some("too slow"), "the reason");
    use_prop(&mut s, a);
    assert_eq!(n_of(&s, &format!("pslow-pack/slow-on/{}", a.0)), Some(1), "a switched-off trigger was called again");
    let _ = std::fs::remove_dir_all(d);
}

/// Two bindings of one pack trigger (two props) share its strikes: two strikes, one on each, do
/// not switch it off, and a third does. The strikes are the pack trigger's, not the binding's.
#[test]
fn pack_script_strikes_of_two_bindings_of_one_trigger_add_up() {
    let d = dir("strikes");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("slow-on", "count", &hex)]));
    files.push(("scripts/count.luau".into(), COUNT.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "strike-pack", files);
    let mut s = start(&d, "strike-pack", &pack);
    // the strikes are judged against the real budget, not the roomy one `start` gives
    s.script_budget = SCRIPT_TICK_BUDGET;
    let a = place(&mut s, hash, 10);
    let b = place(&mut s, hash, 12);
    let pt = first(&s);
    // `bind` gives back the binding that `place` made
    let mut vid = |prop: EntityId| s.packs.as_mut().expect("packs").runtime.bindings.bind(pt, prop).expect("bound");
    let (va, vb) = (vid(a), vid(b));
    assert_ne!(va, vb, "two props, two bindings");
    let bad = std::time::Duration::from_millis(40);
    s.script_too_slow(va, bad);
    s.script_too_slow(vb, bad);
    assert!(s.scripts.state("pstrike-pack/slow-on").is_none_or(|st| st.off.is_none()), "two strikes switched it off");
    s.script_too_slow(vb, bad);
    assert_eq!(s.scripts.state("pstrike-pack/slow-on").and_then(|st| st.off.clone()).as_deref(), Some("too slow"), "three strikes did not switch it off");
    let _ = std::fs::remove_dir_all(d);
}

/// Sets the state of prop `prop` to name `target` (the call's `ctx.state.target`), so a test
/// can aim the call at another prop.
fn aim(s: &mut WorldState, key_pack: &str, prop: EntityId, target: EntityId) {
    let key = format!("p{key_pack}/reach/{}", prop.0);
    s.scripts.set_state(&key, &format!(r#"{{"target": {}}}"#, target.0), None, None).unwrap();
}

/// Sets the state of `target` to 2 through the call on `ev.prop`, aimed by `aim`.
const PULL: &str = "function on_use(ev, ctx)\n  vox.props.set_state(ctx.state.target, 2)\nend\n";

#[test]
fn pack_script_refuses_a_prop_more_than_16_m_from_its_anchor() {
    let d = dir("reach");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("reach", "pull", &hex)]));
    files.push(("scripts/pull.luau".into(), PULL.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "reach-pack", files);
    let mut s = start(&d, "reach-pack", &pack);
    let _rx = join(&mut s);
    // 5 prop units make a block (a quarter metre): 10 units are 0.5 m, 410 units are 20.5 m
    let a = place(&mut s, hash, 10);
    let far = place(&mut s, hash, 410);
    let near = place(&mut s, hash, 20);
    // `b` starts at 0 (as `a` did), so a set that went through would show as 2
    let b = place(&mut s, hash, 12);
    // the control: a prop within reach is set
    aim(&mut s, "reach-pack", near, a);
    use_prop(&mut s, near);
    assert_eq!(state_of(&s, a), Some(2), "the control call within reach did not set the prop");
    assert_eq!(s.script_failures.get(&first(&s)), None, "the control call failed");
    // the call from `far` names `b`, 20 m away: refused, so the call fails and nothing changes
    aim(&mut s, "reach-pack", far, b);
    use_prop(&mut s, far);
    assert_eq!(state_of(&s, b), Some(0), "a prop 20 m away was set");
    assert_eq!(s.script_failures.get(&first(&s)), Some(&1), "the refused call did not fail");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_refuses_another_packs_prop_and_sets_its_own() {
    let d = dir("other");
    let (mut good_files, good_hash, good_hex) = named_prop("tally");
    good_files.push(triggers(&[("reach", "pull", &good_hex)]));
    good_files.push(("scripts/pull.luau".into(), PULL.as_bytes().to_vec()));
    let good = unpack(&d.join("packs"), "good-pack", good_files);
    let (other_files, other_hash, _) = named_prop("bell");
    let other = unpack(&d.join("packs"), "other-pack", other_files);
    let mut s = start_with(&d, &[("good-pack", &good), ("other-pack", &other)]);
    let _rx = join(&mut s);
    let caller = place(&mut s, good_hash, 10);
    let theirs = place(&mut s, other_hash, 20);
    let own = place(&mut s, good_hash, 30);
    // `theirs` is the other pack's own prop: good-pack's trigger may not change it
    aim(&mut s, "good-pack", caller, theirs);
    use_prop(&mut s, caller);
    assert_eq!(state_of(&s, theirs), Some(0), "a pack changed another pack's prop");
    assert_eq!(s.script_failures.get(&first(&s)), Some(&1), "the refused call did not fail");
    // the same call aimed at the pack's own prop, in reach, sets it
    aim(&mut s, "good-pack", caller, own);
    use_prop(&mut s, caller);
    assert_eq!(state_of(&s, own), Some(2), "the pack could not set its own prop");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pack_script_a_removed_prop_leaves_no_state_row_now_or_at_reopen() {
    let d = dir("rows");
    let (mut files, hash, hex) = tally_prop();
    files.push(triggers(&[("count-uses", "count", &hex)]));
    files.push(("scripts/count.luau".into(), COUNT.as_bytes().to_vec()));
    let pack = unpack(&d.join("packs"), "rows-pack", files);
    let key = |p: EntityId| format!("prows-pack/count-uses/{}", p.0);
    let path = d.join("w.db");
    let path = path.to_str().unwrap().to_owned();
    let row = |key: &str| -> i64 {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.query_row("SELECT COUNT(*) FROM trigger_state WHERE key = ?1", [key], |r| r.get(0)).unwrap()
    };
    let gone;
    {
        let mut s = start(&d, "rows-pack", &pack);
        let _rx = join(&mut s);
        let a = place(&mut s, hash, 10);
        use_prop(&mut s, a);
        assert_eq!(n_of(&s, &key(a)), Some(1), "the prop's state was not kept");
        s.flush().unwrap();
        assert_eq!(row(&key(a)), 1, "the prop's state row was not written");
        s.seq += 1;
        let seq = s.seq;
        s.entities.remove(seq, 0, "p".into(), None, a);
        s.script_sync(a);
        assert!(s.scripts.state(&key(a)).is_none(), "a removed prop's state was kept in memory");
        s.flush().unwrap();
        assert_eq!(row(&key(a)), 0, "a removed prop's state row was kept");
        gone = a;
    }
    // at reopen: no row for the prop, and a row left for it by hand (the prop is not there) goes
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute("INSERT OR REPLACE INTO trigger_state(key, data, last_error, off) VALUES (?1, '{\"n\":9}', NULL, NULL)", [key(gone)]).unwrap();
    }
    assert_eq!(row(&key(gone)), 1);
    let s = start(&d, "rows-pack", &pack);
    assert!(s.scripts.state(&key(gone)).is_none(), "a stale prop row survived the reopen");
    assert_eq!(row(&key(gone)), 0, "a stale prop row's row survived the reopen");
    let _ = std::fs::remove_dir_all(d);
}
