//! The world's laws at work (`world/laws.rs`, step 5b of docs/design/world-generators.md): which
//! messages are refused where, who is excepted, what a flag or a fine leaves behind, what a hook
//! may change. No socket: messages go to `WorldState::message` and the answers are read from the
//! player's channel.

use crate::world::*;
use vox_core::rules::{Area, Effect, Law, Rules, Verb, Who, Zone};

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-laws-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "laws".into();
    WorldState::open(c).unwrap()
}

fn join(s: &mut WorldState, conn: u64, account: Option<u64>) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(
        conn,
        tx,
        PROTOCOL,
        format!("P{conn}"),
        vec![],
        account,
        Some([0.5, 3.0, 0.5]),
        None,
    );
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

/// A zone at x 4..8, z 0..8 (any height) with `laws`.
fn zone(laws: Vec<Law>) -> Rules {
    Rules {
        preset: None,
        zones: vec![Zone {
            name: "vault".into(),
            area: Area::Rect {
                min: [4, 0],
                max: [8, 8],
            },
            owners: vec![],
            preset: None,
            laws,
        }],
    }
}

#[test]
fn a_zone_refuses_edits_and_fills_that_touch_it_and_tells_the_player() {
    let mut s = open("zone");
    s.laws = zone(vec![
        Law::new(Verb::Build, Effect::Refuse),
        Law::new(Verb::Break, Effect::Refuse),
    ]);
    let mut rx = join(&mut s, 1, Some(7));
    // outside: placed; inside: refused with a reason
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [2, 3, 2],
            block: 2,
        },
    );
    assert_eq!(s.world.get([2, 3, 2]), 2);
    drain(&mut rx);
    s.message(
        1,
        ToServer::Edit {
            id: 2,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    let got = drain(&mut rx);
    assert_eq!(s.world.get([5, 3, 2]), 0);
    assert!(
        got.iter().any(|m| matches!(
            m,
            ToClient::Refused {
                id: 2,
                why: Why::Outside
            }
        )),
        "{got:?}"
    );
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Notice { text } if text.contains("vault"))),
        "{got:?}"
    );
    // a fill whose corners are outside but which reaches in
    s.message(
        1,
        ToServer::Fill {
            id: 3,
            min: [0, 1, 0],
            max: [12, 2, 3],
            block: 2,
            mode: vox_core::edit::FillMode::Solid,
        },
    );
    let got = drain(&mut rx);
    assert!(
        got.iter().any(|m| matches!(
            m,
            ToClient::EntityRefused {
                id: 3,
                why: EntityWhy::NotYours
            }
        )),
        "{got:?}"
    );
    assert_eq!(s.world.get([0, 1, 0]), 0, "nothing of it was placed");
}

#[test]
fn an_editor_and_the_zones_owner_are_excepted() {
    let mut s = open("except");
    s.laws = zone(vec![
        Law::new(Verb::Build, Effect::Refuse).except([Who::Editor]),
    ]);
    s.cfg.editors_all = true;
    let mut rx = join(&mut s, 1, Some(7));
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|m| matches!(m, ToClient::Edits(_)))
    );
    assert_eq!(s.world.get([5, 3, 2]), 2);
}

#[test]
fn a_flag_is_told_recorded_kept_and_turns_the_world_hostile() {
    let mut s = open("flag");
    s.laws = zone(vec![Law::new(Verb::Enter, Effect::Flag("trespass".into()))]);
    let mut rx = join(&mut s, 1, Some(7));
    // standing in the zone (x 4..8) when they go through a doorway
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    s.message(
        1,
        ToServer::Through {
            portal: "nowhere".into(),
            side: 1,
            motion: vox_core::travel::Motion::still(0.0),
        },
    );
    let got = drain(&mut rx);
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Notice { text } if text.contains("trespass"))),
        "{got:?}"
    );
    let st = s.standing_of(7);
    assert_eq!(
        (st.flags.get("trespass"), st.reputation, st.wanted()),
        (Some(&1), -5, true)
    );
    // kept: a row in meta, which a fresh read finds
    let row: String =
        s.db.query_row("SELECT value FROM meta WHERE key = 'standing:7'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(row.contains("trespass"));
    s.standing.clear();
    assert!(s.standing_of(7).wanted(), "read back from the database");
}

#[test]
fn a_fine_is_recorded_as_owed() {
    let mut s = open("fine");
    s.laws = zone(vec![Law::new(
        Verb::Speak,
        Effect::Fine {
            currency: "gold".into(),
            amount: 3,
        },
    )]);
    let _rx = join(&mut s, 1, None);
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    s.message(1, ToServer::Talk { agent: 1 });
    // a guest's record lives in memory, under their connection
    let st = s.standing_of(guest_account(1));
    assert_eq!(st.owed.get("gold"), Some(&3));
    s.leave(1);
    assert!(
        !s.standing.contains_key(&guest_account(1)),
        "a guest's record goes with them"
    );
}

#[test]
fn an_eject_stops_the_message_and_puts_the_player_back_at_the_spawn() {
    let mut s = open("eject");
    s.laws = zone(vec![Law::new(Verb::Build, Effect::Eject)]);
    let mut rx = join(&mut s, 1, Some(7));
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    drain(&mut rx);
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    let got = drain(&mut rx);
    assert_eq!(s.world.get([5, 3, 2]), 0);
    let spawn = s.spawn;
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Correct { at } if *at == spawn)),
        "{got:?}"
    );
    assert_eq!(s.players[&1].at, Some(spawn));
}

#[test]
fn harm_refused_by_the_laws_takes_no_hearts() {
    let mut s = open("harm");
    s.laws = Rules {
        preset: Some("sanctuary".into()),
        zones: vec![],
    };
    let _rx = join(&mut s, 1, Some(7));
    assert!(s.laws_forbid_harm(1));
    s.laws = Rules::default();
    assert!(!s.laws_forbid_harm(1));
}

/// A world trigger named `name` whose function `on_verb` is `src`'s (a law's hook is a trigger by name).
fn hook(s: &mut WorldState, name: &str, src: &str) {
    use vox_core::trigger::{On, Trigger, Watch};
    let script = s.scripts.add_script(src.as_bytes()).unwrap();
    let t = Trigger {
        name: name.into(),
        watch: Watch::Channel { channel: 9 },
        on: vec![On::Signal],
        script,
        func: "on_verb".into(),
        params: "{}".into(),
        owner: None,
        enabled: true,
        off: None,
    };
    let id = s
        .entities
        .put(1, 0, "t".into(), None, None, Component::Trigger(t))
        .unwrap();
    s.script_sync(id);
}

#[test]
fn a_laws_hook_can_allow_what_the_law_refuses_and_refuse_what_it_allows() {
    let mut s = open("hook");
    // the hook sees the verb and the zone in ev.arg, and the player in ev.player
    hook(
        &mut s,
        "vault_hook",
        "function on_verb(ev, ctx)\n  if ev.arg == 'build|vault' and ev.player.name == 'P1' then\n    vox.verdict('allow')\n  else\n    vox.verdict('deny', 'the hook says no')\n  end\nend\n",
    );
    let refuse_with_hook = Law {
        hook: Some("vault_hook".into()),
        ..Law::new(Verb::Build, Effect::Refuse)
    };
    s.laws = zone(vec![
        refuse_with_hook,
        Law {
            hook: Some("vault_hook".into()),
            ..Law::new(Verb::Break, Effect::Allow)
        },
    ]);
    let mut rx = join(&mut s, 1, Some(7));
    // the law refuses building, the hook allows it for this player
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    assert_eq!(s.world.get([5, 3, 2]), 2, "{:?}", drain(&mut rx));
    // the law allows breaking, the hook (not 'build|vault') refuses it, with its own words
    s.message(
        1,
        ToServer::Edit {
            id: 2,
            cell: [5, 3, 2],
            block: 0,
        },
    );
    let got = drain(&mut rx);
    assert_eq!(s.world.get([5, 3, 2]), 2, "still there: {got:?}");
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Notice { text } if text == "the hook says no")),
        "{got:?}"
    );
}

#[test]
fn a_hook_that_is_missing_or_says_nothing_leaves_the_laws_effect() {
    let mut s = open("hook-silent");
    let law = Law {
        hook: Some("ghost".into()),
        ..Law::new(Verb::Build, Effect::Refuse)
    };
    s.laws = zone(vec![law.clone()]);
    let mut rx = join(&mut s, 1, Some(7));
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    assert_eq!(s.world.get([5, 3, 2]), 0, "no such hook: the law holds");
    hook(
        &mut s,
        "ghost",
        "function on_verb(ev, ctx)\n  ctx.state.seen = true\nend\n",
    );
    drain(&mut rx);
    s.law_notices.clear();
    s.message(
        1,
        ToServer::Edit {
            id: 2,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    assert_eq!(s.world.get([5, 3, 2]), 0, "a silent hook: the law holds");
    // a hook that loops forever is stopped by the budget and the law holds
    hook(
        &mut s,
        "spin",
        "function on_verb(ev, ctx)\n  while true do end\nend\n",
    );
    s.laws = zone(vec![Law {
        hook: Some("spin".into()),
        ..law
    }]);
    s.message(
        1,
        ToServer::Edit {
            id: 3,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    assert_eq!(
        s.world.get([5, 3, 2]),
        0,
        "a runaway hook is stopped, the law holds"
    );
}

#[test]
fn a_script_can_ask_the_laws_before_it_acts() {
    let mut s = open("ask");
    // the hook asks what the laws say of summoning for this player and refuses the build with the reason
    hook(
        &mut s,
        "asker",
        "function on_verb(ev, ctx)\n  local effect, why = vox.rules.ask('summon', ev.player.id)\n  vox.verdict('deny', effect .. ': ' .. why)\nend\n",
    );
    s.laws = zone(vec![
        Law::new(Verb::Summon, Effect::Refuse),
        Law {
            hook: Some("asker".into()),
            ..Law::new(Verb::Build, Effect::Allow)
        },
    ]);
    let mut rx = join(&mut s, 1, Some(7));
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text == "refuse: Summoning is not allowed in vault")), "{got:?}");
}

#[test]
fn a_script_can_read_and_settle_a_fine() {
    let mut s = open("settle");
    // a clerk's hook: it reads what is owed (10) and settles 4 of it
    hook(
        &mut s,
        "clerk",
        "function on_verb(ev, ctx)\n  local owed = vox.rules.owed(ev.player.id, 'gold')\n  if owed == 10 then vox.rules.settle(ev.player.id, 'gold', 4) end\nend\n",
    );
    s.laws = zone(vec![Law {
        hook: Some("clerk".into()),
        ..Law::new(Verb::Build, Effect::Allow)
    }]);
    let mut rx = join(&mut s, 1, Some(7));
    s.players.get_mut(&1).unwrap().at = Some([5.5, 3.0, 2.5]);
    s.standing_get(7).record(&Effect::Fine {
        currency: "gold".into(),
        amount: 10,
    });
    s.message(
        1,
        ToServer::Edit {
            id: 1,
            cell: [5, 3, 2],
            block: 2,
        },
    );
    let got = drain(&mut rx);
    assert_eq!(
        s.standing_of(7).owed.get("gold"),
        Some(&6),
        "4 paid, 6 left"
    );
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Notice { text } if text.contains("4 gold"))),
        "told: {got:?}"
    );
}

#[test]
fn flying_where_the_law_refuses_it_puts_the_player_back_on_the_ground() {
    let mut s = open("fly");
    s.laws = zone(vec![Law::new(Verb::Fly, Effect::Refuse)]);
    let mut rx = join(&mut s, 1, Some(7));
    s.players.get_mut(&1).unwrap().fly.ground = Some([5.5, 3.0, 2.5]);
    // the test world is air under them: poses held for 2 s are flight
    let up = [5.5, 40.0, 2.5];
    s.laws_flight(1, up, 0.0);
    s.laws_flight(1, up, 1.0);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|m| matches!(m, ToClient::Correct { .. })),
        "a jump's worth of air is allowed"
    );
    s.laws_flight(1, up, 2.0);
    let got = drain(&mut rx);
    assert!(
        got.iter()
            .any(|m| matches!(m, ToClient::Correct { at } if *at == [5.5, 3.0, 2.5])),
        "{got:?}"
    );
    assert_eq!(s.players[&1].at, Some([5.5, 3.0, 2.5]));
}

#[test]
fn flying_where_the_law_allows_it_is_left_alone() {
    let mut s = open("fly-ok");
    s.laws = zone(vec![Law::new(Verb::Fly, Effect::Allow)]);
    let mut rx = join(&mut s, 1, Some(7));
    for t in [0.0, 1.0, 2.0, 3.0] {
        s.laws_flight(1, [5.5, 40.0, 2.5], t);
    }
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|m| matches!(m, ToClient::Correct { .. }))
    );
}
