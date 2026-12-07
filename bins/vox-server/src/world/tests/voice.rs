use crate::world::*;

fn who(id: u32, at: [f32; 3], account: Option<u64>) -> VoiceWho {
    VoiceWho { id, at, account }
}

fn parties(list: &[(u64, u32)]) -> HashMap<u64, u32> {
    list.iter().copied().collect()
}

#[test]
fn nearby_within_radius_only() {
    let s = who(1, [0.0, 0.0, 0.0], None);
    let others = [who(2, [10.0, 0.0, 0.0], None), who(3, [0.0, 0.0, 40.0], None)];
    let none = HashMap::new();
    assert_eq!(voice_audience(&s, &others, 32.0, &none, wire::VOICE_NEARBY), vec![2]);
}

#[test]
fn boundary_is_inclusive_in_3d() {
    let s = who(1, [0.0, 0.0, 0.0], None);
    let none = HashMap::new();
    // exactly on the radius counts
    let on = [who(2, [3.0, 0.0, 4.0], None)];
    assert_eq!(voice_audience(&s, &on, 5.0, &none, wire::VOICE_NEARBY), vec![2]);
    // a hair past it does not
    let past = [who(2, [3.0, 0.0, 4.001], None)];
    assert!(voice_audience(&s, &past, 5.0, &none, wire::VOICE_NEARBY).is_empty());
    // height counts too
    let up = [who(2, [0.0, 6.0, 0.0], None)];
    assert!(voice_audience(&s, &up, 5.0, &none, wire::VOICE_NEARBY).is_empty());
}

#[test]
fn party_hears_at_any_distance() {
    let p = parties(&[(100, 0), (200, 0), (300, 1)]);
    let s = who(1, [0.0, 0.0, 0.0], Some(100));
    let others = [
        who(2, [5000.0, 0.0, 0.0], Some(200)),
        who(3, [0.0, 0.0, 0.0], Some(300)),
        who(4, [1.0, 0.0, 0.0], None),
    ];
    assert_eq!(voice_audience(&s, &others, 32.0, &p, wire::VOICE_PARTY), vec![2]);
}

#[test]
fn party_member_without_position_still_hears_party() {
    let p = parties(&[(100, 0), (200, 0)]);
    let s = who(1, [0.0, 0.0, 0.0], Some(100));
    let others = [who(2, [f32::NAN; 3], Some(200))];
    assert_eq!(voice_audience(&s, &others, 32.0, &p, wire::VOICE_PARTY), vec![2]);
}

#[test]
fn guest_has_no_party() {
    let p = parties(&[(100, 0), (200, 0)]);
    // a guest sends to party: nobody, even a party member nearby
    let guest = who(1, [0.0, 0.0, 0.0], None);
    let others = [who(2, [0.0, 0.0, 0.0], Some(100)), who(3, [0.0, 0.0, 0.0], Some(200))];
    assert!(voice_audience(&guest, &others, 32.0, &p, wire::VOICE_PARTY).is_empty());
    // a signed-in player with no party: nobody either
    let loner = who(1, [0.0, 0.0, 0.0], Some(999));
    assert!(voice_audience(&loner, &others, 32.0, &p, wire::VOICE_PARTY).is_empty());
    // and a guest's nearby packet still reaches those nearby
    assert_eq!(voice_audience(&guest, &others, 32.0, &p, wire::VOICE_NEARBY), vec![2, 3]);
}

#[test]
fn sender_never_hears_self() {
    let p = parties(&[(100, 0)]);
    let s = who(1, [0.0, 0.0, 0.0], Some(100));
    let same = [who(1, [0.0, 0.0, 0.0], Some(100))];
    assert!(voice_audience(&s, &same, 32.0, &p, wire::VOICE_NEARBY).is_empty());
    assert!(voice_audience(&s, &same, 32.0, &p, wire::VOICE_PARTY).is_empty());
}

#[test]
fn non_finite_positions_hear_nothing_nearby() {
    let none = HashMap::new();
    let others = [who(2, [f32::NAN, 0.0, 0.0], None), who(3, [0.0, f32::INFINITY, 0.0], None)];
    let s = who(1, [0.0, 0.0, 0.0], None);
    assert!(voice_audience(&s, &others, 32.0, &none, wire::VOICE_NEARBY).is_empty());
    // a sender with a non-finite position reaches nobody nearby
    let bad = who(1, [f32::NAN, 0.0, 0.0], None);
    let near = [who(2, [0.0, 0.0, 0.0], None)];
    assert!(voice_audience(&bad, &near, 32.0, &none, wire::VOICE_NEARBY).is_empty());
}

#[test]
fn unknown_channel_reaches_nobody() {
    let p = parties(&[(100, 0)]);
    let s = who(1, [0.0, 0.0, 0.0], Some(100));
    let others = [who(2, [0.0, 0.0, 0.0], Some(100))];
    assert!(voice_audience(&s, &others, 32.0, &p, 7).is_empty());
}
