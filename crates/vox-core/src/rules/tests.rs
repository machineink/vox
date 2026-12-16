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

#[test]
fn a_box_reaching_into_a_zone_is_judged_there() {
    let r = Rules {
        preset: None,
        zones: vec![Zone {
            name: "vault".into(),
            area: Area::Rect {
                min: [10, 10],
                max: [20, 20],
            },
            owners: vec![],
            preset: Some("city".into()),
            laws: vec![],
        }],
    };
    assert!(
        !r.check_box(&me(), Verb::Build, [0, 0, 0], [5, 5, 5])
            .blocks()
    );
    let v = r.check_box(&me(), Verb::Build, [0, 0, 0], [12, 5, 12]);
    assert!(v.blocks() && v.zone == "vault", "{v:?}");
    // corners in any order, and a box that only touches the edge (max is exclusive) is outside
    assert!(
        r.check_box(&me(), Verb::Build, [12, 5, 12], [0, 0, 0])
            .blocks()
    );
    assert!(
        !r.check_box(&me(), Verb::Build, [0, 0, 0], [9, 5, 9])
            .blocks()
    );
}

#[test]
fn standing_records_flags_and_fines_and_a_pardon_clears_them() {
    let mut s = Standing::default();
    assert!(!s.record(&Effect::Refuse) && s.is_clear());
    assert!(s.record(&Effect::Flag("theft".into())) && s.record(&Effect::Flag("theft".into())));
    assert!(s.record(&Effect::Fine {
        currency: "gold".into(),
        amount: 10
    }));
    assert_eq!(
        (s.flags["theft"], s.owed["gold"], s.reputation),
        (2, 10, -11)
    );
    assert!(s.wanted());
    s.pardon();
    assert!(!s.wanted() && s.owed.is_empty() && s.reputation == -11);
}

#[test]
fn an_agents_params_give_its_roles_and_factions() {
    let a = Actor::from_params(r#"{"roles": ["guard", 7, ""], "factions": ["town"], "other": 1}"#);
    assert_eq!(
        (a.roles, a.factions),
        (vec!["guard".to_string()], vec!["town".to_string()])
    );
    assert_eq!(Actor::from_params("not json"), Actor::default());
}

#[test]
fn a_fine_is_paid_down_and_dropped_at_zero() {
    let mut s = Standing::default();
    s.record(&Effect::Fine {
        currency: "gold".into(),
        amount: 10,
    });
    assert_eq!(s.pay("gold", 4), 4);
    assert_eq!(s.owed["gold"], 6);
    assert_eq!(s.pay("gold", 100), 6, "no more than is owed");
    assert!(s.owed.is_empty());
    assert_eq!(s.pay("gold", 1), 0);
    assert_eq!(s.pay("silver", 1), 0);
}

#[test]
fn a_guard_is_excepted_where_harm_is_refused_and_nobody_else_is() {
    let town = Rules { preset: None, zones: vec![Zone { name: "town".into(), area: Area::World, owners: vec![], preset: Some("city".into()), laws: vec![] }] };
    let as_role = |r: &str| Actor { roles: vec![r.into()], ..Default::default() };
    assert!(town.check(&Actor::default(), Verb::Harm, [0, 0, 0]).blocks());
    assert!(town.check(&as_role("shopkeeper"), Verb::Harm, [0, 0, 0]).blocks());
    assert!(!town.check(&as_role("guard"), Verb::Harm, [0, 0, 0]).blocks());
}
