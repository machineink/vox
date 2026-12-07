use super::super::WorldClient;

#[test]
fn a_health_message_sets_the_hearts() {
    let mut w = WorldClient::new(None, "me".into());
    assert_eq!(w.health, None);
    w.health_said(14, 20);
    assert_eq!(w.health, Some((14, 20)));
    w.health_said(0, 20);
    assert_eq!(w.health, Some((0, 20)), "zero is a dead player, not no word");
}

#[test]
fn a_hp_over_its_max_is_capped_to_it() {
    let mut w = WorldClient::new(None, "me".into());
    w.health_said(25, 20);
    assert_eq!(w.health, Some((20, 20)));
}

#[test]
fn a_bad_max_is_ignored() {
    let mut w = WorldClient::new(None, "me".into());
    w.health_said(7, 20);
    w.health_said(3, 0);
    assert_eq!(w.health, Some((7, 20)), "a max of 0 keeps the last hearts");
    w.health_said(3, 21);
    assert_eq!(w.health, Some((7, 20)), "a max over MAX_HP keeps the last hearts");
    w.health_said(3, 255);
    assert_eq!(w.health, Some((7, 20)));
}
