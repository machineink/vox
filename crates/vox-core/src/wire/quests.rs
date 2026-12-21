//! The quests' message ([`ToClient::Quests`](super::ToClient::Quests)): what a player's quest log
//! shows, as display strings, since a client has no quest files (docs/design/campaigns-and-quests.md).
//! Part of [`super`], kept apart for its size.

use serde::{Deserialize, Serialize};

/// Most quests one [`ToClient::Quests`](super::ToClient::Quests) lists (as many as a book may have under way,
/// [`crate::quest::MAX_ACTIVE`]). The receivers' cap: a longer list is refused whole.
pub const MAX_QUESTS: usize = 16;
/// Longest quest or step id, in bytes (names as the dialogues' are, [`crate::dialogue::is_name`]).
pub const MAX_QUEST_ID: usize = 32;

/// One quest as the player's log shows it: the step it is on, and where to point the HUD.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct QuestView {
    /// the quest's id in the quest file
    pub id: String,
    /// its shown name, at most [`crate::quest::MAX_TITLE`] characters
    pub title: String,
    /// the current step's id in the quest file: a client or a witness that compares step names uses this
    pub step_id: String,
    /// the step under way, counted from 0 (the last step's index once the quest is done)
    pub step: u8,
    /// how many steps the quest has
    pub steps: u8,
    /// what the step asks, at most [`crate::quest::MAX_TEXT`] characters
    pub text: String,
    /// progress toward a step that counts (kills, items), and what it needs; both 0 on any other step
    pub have: u16,
    pub need: u16,
    /// every step is done
    pub done: bool,
    /// where the step points, in blocks, if the world knows (a doorway, an agent, a place)
    pub marker: Option<[f32; 3]>,
}

/// Whether a [`ToClient::Quests`](super::ToClient::Quests) is one to use: at most [`MAX_QUESTS`]; the
/// id and step id names of at most [`MAX_QUEST_ID`] characters ([`crate::dialogue::is_name`]); a title
/// and a text of 1 to [`crate::quest::MAX_TITLE`] and [`crate::quest::MAX_TEXT`] characters with no
/// control characters; a step under the step count, which is at most [`crate::quest::MAX_STEPS`];
/// progress within [`crate::quest::MAX_COUNT`] and not past what is needed; markers finite and within
/// [`crate::quest::MAX_COORD`]; no two quests with one id. A list
/// that fails is refused whole.
pub fn sane_quests(v: &[QuestView]) -> bool {
    let text = |t: &str, max: usize| {
        (1..=max).contains(&t.chars().count()) && !t.chars().any(char::is_control)
    };
    let name = |n: &str| n.len() <= MAX_QUEST_ID && crate::dialogue::is_name(n);
    v.len() <= MAX_QUESTS
        && v.iter().all(|q| {
            name(&q.id)
                && name(&q.step_id)
                && text(&q.title, crate::quest::MAX_TITLE)
                && text(&q.text, crate::quest::MAX_TEXT)
                && q.steps >= 1
                && usize::from(q.steps) <= crate::quest::MAX_STEPS
                && q.step < q.steps
                && u32::from(q.need) <= crate::quest::MAX_COUNT
                && q.have <= q.need
                // within the quest file's own bound (which also refuses NaN and infinity)
                && q.marker.is_none_or(|m| {
                    m.iter()
                        .all(|c| f64::from(*c).abs() <= crate::quest::MAX_COORD)
                })
        })
        // a log keyed by quest id would lose one of two with the same id
        && v.iter().enumerate().all(|(i, q)| v[..i].iter().all(|o| o.id != q.id))
}
