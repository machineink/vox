//! A guard's blow (`world/laws.rs` `land_strikes`, John's decision on the town guards): it hurts a
//! player who is wanted, even where the town's law refuses harm, and nobody else; and another
//! agent in the same town, with no exception, hurts no one.

use crate::agents::laws::Strike;
use crate::world::*;
use vox_core::rules::{Actor, Area, Effect, Rules, Zone};

fn town(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-guards-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "guards".into();
    let mut s = WorldState::open(c).unwrap();
    // damage on, and the whole world a city (harm refused, a guard excepted)
    let seq = s.seq + 1;
    s.entities
        .put(
            seq,
            0,
            "unit".into(),
            None,
            None,
            Component::Settings(Settings {
                json: r#"{"damage": true}"#.into(),
            }),
        )
        .expect("settings");
    s.seq = seq;
    s.refresh_from_entities();
    s.laws = Rules {
        preset: None,
        zones: vec![Zone {
            name: "town".into(),
            area: Area::World,
            owners: vec![],
            preset: Some("city".into()),
            laws: vec![],
        }],
    };
    s
}

/// The receiver must live as long as the test: a player whose channel is closed is removed.
fn join(s: &mut WorldState, conn: u64, account: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(
        conn,
        tx,
        PROTOCOL,
        format!("P{conn}"),
        vec![],
        Some(account),
        Some([0.5, 3.0, 0.5]),
        None,
    );
    rx
}

fn hp(s: &WorldState, conn: u64) -> u8 {
    s.players[&conn].health.as_ref().expect("health").hp()
}

fn blow(role: &str, at: [f32; 3]) -> Vec<Strike> {
    vec![Strike {
        at,
        actor: Actor {
            roles: vec![role.into()],
            ..Default::default()
        },
        reach: 2.5,
    }]
}

#[test]
fn a_guard_hurts_a_wanted_player_in_a_town_that_refuses_harm_and_nobody_else() {
    let mut s = town("guard");
    let (_a, _b) = (join(&mut s, 1, 7), join(&mut s, 2, 8));
    let full = hp(&s, 1);
    // the town forbids harm to anyone (a fall, a player), so a plain hit is refused
    assert!(s.laws_forbid_harm(1));
    // nobody is wanted: the guard's blow lands on no one
    s.land_strikes(blow("guard", [1.5, 3.0, 0.5]));
    assert_eq!((hp(&s, 1), hp(&s, 2)), (full, full), "no one is wanted");
    // player 1 is wanted: the guard hurts them, and player 2 beside them is not touched
    s.standing_get(7).record(&Effect::Flag("assault".into()));
    s.land_strikes(blow("guard", [1.5, 3.0, 0.5]));
    assert!(hp(&s, 1) < full, "the wanted player is hurt");
    assert_eq!(hp(&s, 2), full, "the player who is not wanted is not");
    // out of reach is out of reach
    let before = hp(&s, 1);
    s.land_strikes(blow("guard", [20.5, 3.0, 0.5]));
    assert_eq!(hp(&s, 1), before);
    // a shopkeeper, a mayor or a guard-less agent has no exception: refused like anyone
    s.land_strikes(blow("shopkeeper", [1.5, 3.0, 0.5]));
    s.land_strikes(blow("mayor", [1.5, 3.0, 0.5]));
    assert_eq!(
        hp(&s, 1),
        before,
        "other agents still cannot harm in a town"
    );
}
