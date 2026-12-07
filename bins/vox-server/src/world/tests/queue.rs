use crate::world::*;

#[test]
fn a_full_queue_drops_a_player_and_says_why() {
    // a queue of one, already full: the next message finds no room
    let (tx, _rx) = mpsc::channel::<Message>(1);
    tx.try_send(Message::Binary(Vec::new().into())).unwrap();
    // a message that can't be dropped cuts the player off
    assert!(!WorldState::send_to(&tx, &ToClient::Bye { why: "full".into() }));
    // a pose can be dropped: the player stays
    assert!(WorldState::send_to(&tx, &ToClient::Pose { player: 1, blob: vec![0; 40] }));
}
