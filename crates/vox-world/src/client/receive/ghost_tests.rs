use super::super::WorldClient;
use bevy::prelude::Entity;
use std::collections::VecDeque;

fn entity(n: u32) -> Entity {
    Entity::from_raw_u32(n).unwrap()
}

#[test]
fn ghost_marks_the_other_and_returns_its_entity() {
    let mut w = WorldClient::new(None, "me".into());
    assert_eq!(w.joined(7, "witness".into(), entity(3)), None);
    assert_eq!(w.ghost(7), Some(entity(3)), "the entity to mark with GhostLook");
    assert!(w.others[&7].ghost);
    assert_eq!(w.ghost(8), None, "a Ghost for nobody here marks nothing");
}

#[test]
fn ghost_is_not_in_the_players_list() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(3, "Sam".into(), entity(1));
    w.joined(7, "witness".into(), entity(2));
    assert_eq!(w.players(), vec!["Sam".to_string(), "witness".to_string()]);
    w.ghost(7);
    assert_eq!(w.players(), vec!["Sam".to_string()]);
}

#[test]
fn ghost_is_not_in_the_named_list() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(3, "Sam".into(), entity(1));
    w.joined(7, "witness".into(), entity(2));
    assert_eq!(w.others_named().len(), 2, "both are named before the mark");
    w.ghost(7);
    assert_eq!(w.others_named(), vec![(3, "Sam".to_string())], "the witness is not in the voice roster or the mute list");
}

#[test]
fn ghost_is_not_in_others_at_so_it_never_pushes() {
    let mut w = WorldClient::new(None, "me".into());
    let pose = |at: f32| VecDeque::from([(1u64, bevy::prelude::Vec3::new(at, 0.0, 0.0), 0.0)]);
    w.joined(3, "Sam".into(), entity(1));
    w.joined(7, "witness".into(), entity(2));
    w.others.get_mut(&3).unwrap().places = pose(1.0);
    w.others.get_mut(&7).unwrap().places = pose(2.0);
    assert_eq!(w.others_at().len(), 2);
    w.ghost(7);
    let at = w.others_at();
    assert_eq!(at.len(), 1, "{at:?}");
    assert_eq!(at[0].0, 3);
}

#[test]
fn ghost_leaving_makes_no_notice() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(7, "witness".into(), entity(2));
    w.ghost(7);
    w.notice = None;
    assert_eq!(w.left(7), Some(entity(2)), "the entity to despawn");
    assert!(w.notice.is_none(), "no 'left' notice for a witness");
    assert!(!w.others.contains_key(&7));
}

#[test]
fn ghost_joined_then_ghost_in_one_batch_gives_no_is_here_notice() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(7, "witness".into(), entity(2));
    assert_eq!(w.notice.as_ref().map(|n| n.0.as_str()), Some("witness is here"));
    w.ghost(7);
    assert!(w.notice.is_none(), "the 'is here' notice is taken back");
}

#[test]
fn ghost_a_newer_notice_is_not_taken_back() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(7, "witness".into(), entity(2));
    w.notice("The way is closed");
    w.ghost(7);
    assert_eq!(w.notice.as_ref().map(|n| n.0.as_str()), Some("The way is closed"));
}

#[test]
fn ghost_a_normal_player_is_unaffected() {
    let mut w = WorldClient::new(None, "me".into());
    w.joined(3, "Sam".into(), entity(1));
    assert_eq!(w.notice.as_ref().map(|n| n.0.as_str()), Some("Sam is here"));
    assert!(!w.others[&3].ghost);
    assert_eq!(w.left(3), Some(entity(1)));
    assert_eq!(w.notice.as_ref().map(|n| n.0.as_str()), Some("Sam left"));
}
