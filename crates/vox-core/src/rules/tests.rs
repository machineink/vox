use super::*;

fn me() -> Actor {
    Actor {
        account: Some(7),
        ..Default::default()
    }
}

#[test]
fn presets_expand_to_laws() {
    let city = preset("city").unwrap().laws();
    assert!(
        city.iter()
            .any(|l| l.verb == Verb::Harm && l.effect == Effect::Refuse)
    );
    assert!(
        city.iter()
            .any(|l| l.verb == Verb::Trade && l.effect == Effect::Refuse)
    );
    assert!(preset("wild").unwrap().laws().is_empty());
    assert!(preset("nonsense").is_none());
}

#[test]
fn an_empty_world_allows_everything() {
    let r = Rules::default();
    assert!(r.is_empty());
    for v in Verb::ALL {
        assert_eq!(r.check(&me(), v, [0, 0, 0]).effect, Effect::Allow);
    }
}

#[test]
fn the_default_preset_holds_where_no_zone_does() {
    let r = Rules::default().with_preset("crypt");
    assert!(r.check(&me(), Verb::Build, [5, 5, 5]).blocks());
    assert!(!r.check(&me(), Verb::Harm, [5, 5, 5]).blocks());
    assert!(
        r.check(&me(), Verb::Build, [5, 5, 5])
            .reason
            .contains("Building")
    );
}

#[test]
fn owners_and_editors_are_excepted() {
    let r = Rules {
        preset: None,
        zones: vec![Zone {
            name: "plot".into(),
            area: Area::World,
            owners: vec![7],
            preset: Some("city".into()),
            laws: vec![],
        }],
    };
    assert!(!r.check(&me(), Verb::Build, [0, 0, 0]).blocks());
    let stranger = Actor {
        account: Some(8),
        ..Default::default()
    };
    assert!(r.check(&stranger, Verb::Build, [0, 0, 0]).blocks());
    let editor = Actor {
        editor: true,
        ..stranger
    };
    assert!(!r.check(&editor, Verb::Break, [0, 0, 0]).blocks());
}

#[test]
fn the_narrowest_zone_wins_and_a_market_allows_trade_in_a_town() {
    let r = Rules {
        preset: Some("city".into()),
        zones: vec![Zone {
            name: "market".into(),
            area: Area::Rect {
                min: [-8, -8],
                max: [9, 9],
            },
            owners: vec![],
            preset: Some("market".into()),
            laws: vec![],
        }],
    };
    assert!(r.check(&me(), Verb::Trade, [100, 3, 100]).blocks());
    let v = r.check(&me(), Verb::Trade, [0, 3, 0]);
    assert_eq!((v.effect, v.zone.as_str()), (Effect::Allow, "market"));
    // a verb the market has no law for falls through to the town's
    assert!(r.check(&me(), Verb::Summon, [0, 3, 0]).blocks());
}

#[test]
fn boxes_beat_rects_and_later_beats_earlier() {
    let zone = |name: &str, area, effect| Zone {
        name: name.into(),
        area,
        owners: vec![],
        preset: None,
        laws: vec![Law::new(Verb::Fly, effect)],
    };
    let r = Rules {
        preset: None,
        zones: vec![
            zone(
                "a",
                Area::Rect {
                    min: [0, 0],
                    max: [10, 10],
                },
                Effect::Refuse,
            ),
            zone(
                "b",
                Area::Rect {
                    min: [0, 0],
                    max: [10, 10],
                },
                Effect::Allow,
            ),
            zone(
                "c",
                Area::Box {
                    min: [0, 0, 0],
                    max: [2, 2, 2],
                },
                Effect::Eject,
            ),
        ],
    };
    assert_eq!(r.check(&me(), Verb::Fly, [5, 0, 5]).zone, "b");
    assert_eq!(r.check(&me(), Verb::Fly, [1, 1, 1]).effect, Effect::Eject);
    assert_eq!(r.check(&me(), Verb::Fly, [50, 0, 50]).effect, Effect::Allow);
}

#[test]
fn roles_factions_and_items_are_excepted_the_same_way() {
    let law = Law::new(Verb::Enter, Effect::Refuse).except([
        Who::Role("guard".into()),
        Who::Faction("thieves".into()),
        Who::Item("pass".into()),
    ]);
    let r = Rules {
        preset: None,
        zones: vec![Zone {
            name: "keep".into(),
            area: Area::World,
            owners: vec![],
            preset: None,
            laws: vec![law],
        }],
    };
    assert!(r.check(&me(), Verb::Enter, [0, 0, 0]).blocks());
    for a in [
        Actor {
            roles: vec!["guard".into()],
            ..Default::default()
        },
        Actor {
            factions: vec!["thieves".into()],
            ..Default::default()
        },
        Actor {
            items: vec!["pass".into()],
            ..Default::default()
        },
    ] {
        assert!(!r.check(&a, Verb::Enter, [0, 0, 0]).blocks());
    }
}

#[test]
fn a_fine_and_a_flag_do_not_block() {
    let r = Rules::default().with_preset("market");
    let v = r.check(&me(), Verb::Take, [0, 0, 0]);
    assert!(matches!(v.effect, Effect::Fine { .. }) && !v.blocks() && v.reason.contains("10 gold"));
}

#[test]
fn an_unknown_preset_is_found_by_validate() {
    assert!(Rules::default().with_preset("crypt").validate().is_ok());
    assert!(
        Rules::default()
            .with_preset("castle")
            .validate()
            .unwrap_err()
            .contains("castle")
    );
}

#[test]
fn rules_round_trip_through_json() {
    let r = Rules {
        preset: Some("city".into()),
        zones: vec![Zone {
            name: "m".into(),
            area: Area::Rect {
                min: [-1, -1],
                max: [2, 2],
            },
            owners: vec![3],
            preset: Some("market".into()),
            laws: vec![Law::new(Verb::Fly, Effect::Warn("mind the lamps".into()))],
        }],
    };
    let text = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<Rules>(&text).unwrap(), r);
}
