//! A world's resume tokens (docs/design/crossings-and-shards.md section 5), on the world thread: who
//! is sent one, which nonce a join admits, and where it is ignored. The token's own checks are
//! `vox-core::resume`'s and `connection::resume_of`'s tests. No socket.

use crate::world::*;
use vox_core::resume::{self, ResumeBody};
use vox_core::travel::Motion;

const SECRET: &str = "unit-secret";
/// Where the player stood when the token was made, away from the spawn.
const THERE: [f32; 3] = [40.5, 6.0, -12.5];

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-resume-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    c.world_secret = Some(SECRET.into());
    WorldState::open(c).unwrap()
}

fn body(account: u64, nonce: u64) -> ResumeBody {
    ResumeBody { world: "unit".into(), account, name: "Sam".into(), at: THERE, motion: Motion { velocity: [1.0, 0.0, 0.0], yaw: 0.0 }, issued: 0, nonce }
}

/// `account` joins on `conn` the way the `Join` event does, bringing `resume`.
fn join(s: &mut WorldState, conn: u64, account: u64, resume: Option<ResumeBody>) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.admit(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(account), None, None, None, false, resume);
    rx
}

fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// The tokens in `got`, read back with the world's secret.
fn tokens(got: &[ToClient]) -> Vec<ResumeBody> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::Resume { token } => Some(resume::verify(token, SECRET, "unit", crate::connection::unix_now()).expect("a good token")),
            _ => None,
        })
        .collect()
}

fn at_of(s: &WorldState, conn: u64) -> Option<[f32; 3]> {
    s.players.get(&conn).and_then(|p| p.at)
}

#[test]
fn a_signed_in_player_is_sent_a_token_after_joining_and_one_each_step() {
    let mut s = open("sent");
    let mut rx = join(&mut s, 1, 7, None);
    let first = tokens(&received(&mut rx));
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].account, first[0].at), (7, s.spawn));
    s.resume_step();
    let second = tokens(&received(&mut rx));
    assert_eq!(second.len(), 1);
    assert_ne!(second[0].nonce, first[0].nonce, "each token has its own nonce");
    assert!(!s.resumes.admits(7, first[0].nonce), "only the newest is admitted");
    assert!(s.resumes.admits(7, second[0].nonce));
}

#[test]
fn a_dead_player_is_sent_no_token_and_the_newest_nonce_stays() {
    let mut s = open("dead");
    let mut rx = join(&mut s, 1, 7, None);
    let held = tokens(&received(&mut rx))[0].nonce;
    s.players.get_mut(&1).unwrap().dead = true;
    s.resume_step();
    assert!(tokens(&received(&mut rx)).is_empty());
    assert!(s.resumes.admits(7, held), "the token from before is still the newest");
    s.players.get_mut(&1).unwrap().dead = false;
    s.resume_step();
    let next = tokens(&received(&mut rx));
    assert_eq!(next.len(), 1, "tokens again once they are back");
    assert!(!s.resumes.admits(7, held));
}

#[test]
fn no_token_for_a_guest_a_witness_a_limbo_a_tickets_only_world_or_one_with_no_secret() {
    let mut s = open("none");
    let (tx, mut guest) = mpsc::channel(16_384);
    let (wtx, mut witness) = mpsc::channel(16_384);
    s.admit(1, tx, PROTOCOL, "Guest".into(), vec![], None, None, None, None, false, None);
    s.admit(2, wtx, PROTOCOL, "W".into(), vec![], Some(9), None, None, None, true, None);
    assert!(tokens(&received(&mut guest)).is_empty() && tokens(&received(&mut witness)).is_empty());

    s.applied = serde_json::json!({ "limbo": true });
    let mut limbo = join(&mut s, 3, 7, None);
    assert!(tokens(&received(&mut limbo)).is_empty());
    s.applied = serde_json::json!({});

    s.cfg.tickets_only = true;
    let mut only = join(&mut s, 4, 8, None);
    assert!(tokens(&received(&mut only)).is_empty());
    s.cfg.tickets_only = false;

    s.cfg.world_secret = None;
    let mut open_world = join(&mut s, 5, 6, None);
    assert!(tokens(&received(&mut open_world)).is_empty());
}

#[test]
fn the_newest_token_starts_the_player_where_it_says_and_moving() {
    let mut s = open("newest");
    let mut first = join(&mut s, 1, 7, None);
    let held = tokens(&received(&mut first))[0].nonce;
    let mut again = join(&mut s, 2, 7, Some(body(7, held)));
    assert_eq!(at_of(&s, 2), Some(THERE));
    assert!(s.players.get(&2).unwrap().velocity[0] > 0.0, "it carries the motion");
    let new = tokens(&received(&mut again));
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].at, THERE, "the next token names the resumed place");
    assert_ne!(new[0].nonce, held);
}

#[test]
fn a_token_used_once_is_not_used_twice() {
    let mut s = open("replay");
    let mut first = join(&mut s, 1, 7, None);
    let held = tokens(&received(&mut first))[0].nonce;
    join(&mut s, 2, 7, Some(body(7, held)));
    assert_eq!(at_of(&s, 2), Some(THERE));
    join(&mut s, 3, 7, Some(body(7, held)));
    assert_eq!(at_of(&s, 3), Some(s.spawn), "the same token again joins at the normal start");
}

#[test]
fn a_token_that_is_not_the_newest_is_ignored() {
    let mut s = open("stale");
    let mut first = join(&mut s, 1, 7, None);
    let old = tokens(&received(&mut first))[0].nonce;
    s.resume_step();
    join(&mut s, 2, 7, Some(body(7, old)));
    assert_eq!(at_of(&s, 2), Some(s.spawn));
}

#[test]
fn after_a_restart_any_token_of_the_account_is_taken() {
    let mut s = open("restart");
    join(&mut s, 1, 7, Some(body(7, 123)));
    assert_eq!(at_of(&s, 1), Some(THERE));
}

#[test]
fn a_token_of_another_account_or_in_a_limbo_or_a_tickets_only_world_is_ignored() {
    let mut s = open("ignored");
    join(&mut s, 1, 8, Some(body(7, 5)));
    assert_eq!(at_of(&s, 1), Some(s.spawn), "another account's token");
    s.applied = serde_json::json!({ "limbo": true });
    join(&mut s, 2, 7, Some(body(7, 5)));
    assert_eq!(at_of(&s, 2), Some(s.spawn), "in a Limbo");
    s.applied = serde_json::json!({});
    s.cfg.tickets_only = true;
    join(&mut s, 3, 9, Some(body(9, 5)));
    assert_eq!(at_of(&s, 3), Some(s.spawn), "in a tickets-only world");
}

#[test]
fn a_full_world_is_not_passed_by_a_token() {
    let mut s = open("full");
    s.cfg.max_players = 1;
    join(&mut s, 1, 8, None);
    let mut rx = join(&mut s, 2, 7, Some(body(7, 5)));
    assert!(!s.players.contains_key(&2));
    assert!(received(&mut rx).iter().any(|m| matches!(m, ToClient::Bye { .. })));
    assert!(s.resumes.admits(7, 5) && s.resumes.admits(7, 6), "a refused join uses no token");
}

#[test]
fn the_book_remembers_a_bounded_number_of_accounts_and_forgets_the_oldest() {
    let mut book = ResumeBook::default();
    for a in 0..5000u64 {
        book.issue(a, a + 1);
    }
    assert_eq!(book.len(), 4096);
    assert!(book.admits(0, 999), "the oldest was forgotten: a restart's rule applies");
    assert!(!book.admits(4999, 1), "the newest is kept");
    book.issue(4999, 77);
    assert!(book.admits(4999, 77) && !book.admits(4999, 5000));
    book.take(4999);
    assert!(book.admits(4999, 1));
}

/// Revoked, an account's tokens are all stale, whatever their nonce, until it is given a new one.
/// The nonces are random, as a real token's are.
#[test]
fn a_revoked_account_admits_no_nonce_until_a_new_one_is_given() {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let random = || RandomState::new().build_hasher().finish();
    let (old, new) = (random(), random());
    assert_ne!(old, new);
    let mut book = ResumeBook::default();
    book.issue(7, old);
    assert!(book.admits(7, old));
    book.revoke(7);
    // (the default was once what a revoked account held, so a token could match it)
    assert!([old, new, u64::default()].iter().all(|&n| !book.admits(7, n)));
    book.issue(7, new);
    assert!(book.admits(7, new) && !book.admits(7, old));
}

/// `open`, with damage on, and somewhere the dead are sent if `limbo`.
fn open_damage(name: &str, limbo: bool) -> WorldState {
    let mut s = open(name);
    s.cfg.limbo = limbo.then(|| "/w/limbo/ws".into());
    s.seq += 1;
    let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
    s.entities.put(s.seq, 0, "unit".into(), None, None, settings).expect("settings");
    s.refresh_from_entities();
    s
}

#[test]
fn a_death_makes_older_tokens_stale_even_when_the_link_is_already_gone() {
    for link_gone in [false, true] {
        let mut s = open_damage(if link_gone { "death-link-gone" } else { "death" }, true);
        // from where a token puts them, so they stand somewhere and are given one
        let mut rx = join(&mut s, 1, 7, Some(body(7, 1)));
        let held = tokens(&received(&mut rx));
        assert_eq!(held.len(), 1);
        assert!(s.accept_resume(PROTOCOL, Some(7), false, Some(held[0].clone())).is_some(), "good while they live");
        if link_gone {
            // the flush that tells them of the 0 finds the link closed and drops them
            drop(rx);
        }
        s.hurt(1, vox_core::health::MAX_HP);
        assert_eq!(s.players.contains_key(&1), !link_gone, "the flush drops a closed link");
        s.leave(1);
        assert!(s.accept_resume(PROTOCOL, Some(7), false, Some(held[0].clone())).is_none(), "stale once they died (link gone: {link_gone})");
        // and they are not locked out: they join as anyone does
        let _rx = join(&mut s, 2, 7, Some(held[0].clone()));
        assert!(s.players.contains_key(&2));
        assert_ne!(at_of(&s, 2), Some(THERE), "not back where they died");
    }
}

#[test]
fn a_respawn_in_place_gives_a_token_that_names_the_spawn() {
    // by a death, and by asking
    for asked in [false, true] {
        let mut s = open_damage(if asked { "respawn-asked" } else { "respawn-death" }, false);
        s.spawn = [3.5, 1.0, 3.5];
        let mut rx = join(&mut s, 1, 7, Some(body(7, 1)));
        let before = tokens(&received(&mut rx));
        if asked {
            s.message(1, ToServer::Respawn);
        } else {
            s.hurt(1, vox_core::health::MAX_HP);
        }
        let after = tokens(&received(&mut rx));
        assert_eq!(after.len(), 1, "asked: {asked}");
        assert_eq!(after[0].at, s.spawn);
        assert!(s.accept_resume(PROTOCOL, Some(7), false, Some(after[0].clone())).is_some());
        assert!(s.accept_resume(PROTOCOL, Some(7), false, Some(before[0].clone())).is_none(), "the one from the fight is stale");
    }
}
