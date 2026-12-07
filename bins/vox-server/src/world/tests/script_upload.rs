//! The editor's script upload (`ToServer::PutScript`): who may send one, what is refused, and
//! that a kept script is named by a Trigger.
use crate::world::*;
use crate::entities::MAX_SCRIPTS;
use vox_core::trigger::{On, Trigger, Watch};

const SRC: &str = "function on_event(ev, ctx)\n  ctx.state.n = 1\nend\n";

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-script-upload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

fn open(name: &str) -> WorldState {
    let mut c = Config::new(db(name), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

/// Joins a guest standing at `at`, with no account: an editor on an `editors_all` world, else a builder.
fn join(s: &mut WorldState, conn: u64, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], None, Some(at), None);
    rx
}

fn drain(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

fn put(s: &mut WorldState, id: u32, source: &str) {
    s.message(1, ToServer::PutScript { id, source: source.into() });
}

#[test]
fn an_editors_script_is_kept_and_a_trigger_may_name_it() {
    let mut s = open("kept");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    put(&mut s, 1, SRC);
    let hash = vox_format::script::hash(SRC.as_bytes()).0;
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::ScriptDone { id: 1, hash: h } if *h == hash)), "{got:?}");
    assert_eq!(s.scripts.script(&hash), Some(SRC));
    // a Trigger that names the uploaded script is not refused for want of it
    let t = Trigger { name: "t".into(), watch: Watch::Box { min: [0, 0, 0], max: [1, 1, 1] }, on: vec![On::Enter], script: hash, func: "on_event".into(), params: String::new(), owner: Some(1), enabled: true, off: None };
    let edit = Edit::Put { entity: None, expect: None, component: Component::Trigger(t) };
    assert!(!matches!(s.judge(&edit, Role::Editor, Some(1), Some([0.5, 3.0, 0.5]), None), Err(EntityWhy::NoSuchScript)));
}

#[test]
fn a_player_who_is_not_an_editor_may_not_keep_a_script() {
    let mut s = open("builder");
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    put(&mut s, 2, SRC);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 2, why: EntityWhy::NotYours })), "{got:?}");
    assert!(s.scripts.held().is_empty());
}

#[test]
fn a_script_that_does_not_check_is_refused_and_kept_nowhere() {
    let mut s = open("check");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    put(&mut s, 3, "print('a\u{7}')\n");
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 3, why: EntityWhy::Invalid })), "{got:?}");
    assert!(s.scripts.held().is_empty());
}

#[test]
fn a_script_that_does_not_compile_is_refused_with_its_first_line() {
    let mut s = open("compile");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    put(&mut s, 4, "function on_event(ev, ctx\n  ctx.state.n = 1\nend\n");
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 4, why: EntityWhy::Invalid })), "{got:?}");
    assert!(
        got.iter().any(|m| matches!(m, ToClient::Notice { text } if text.starts_with("your script was not kept: ") && !text.contains('\n') && !text.contains('/'))),
        "{got:?}"
    );
    assert!(s.scripts.held().is_empty());
}

#[test]
fn a_world_keeps_at_most_max_scripts() {
    let mut s = open("cap");
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, [0.5, 3.0, 0.5]);
    for i in 0..MAX_SCRIPTS {
        s.scripts.add_script(format!("local n = {i}\n").as_bytes()).unwrap();
    }
    put(&mut s, 5, "local n = 'one more'\n");
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 5, why: EntityWhy::TooMany })), "{got:?}");
    assert_eq!(s.scripts.held().len(), MAX_SCRIPTS);
    // a script the world already holds is not a new one: it is answered as kept
    put(&mut s, 6, "local n = 0\n");
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::ScriptDone { id: 6, .. })), "{got:?}");
}
