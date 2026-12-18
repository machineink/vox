//! The agents' messages ([`ToClient::Agents`](super::ToClient::Agents) and
//! [`ToClient::AgentActs`](super::ToClient::AgentActs)): their changes, acts and checks
//! (docs/design/ai-navigation.md section 6). Part of [`super`], kept apart for its size.

use serde::{Deserialize, Serialize};

#[cfg(test)]
use super::{MAX_MESSAGE, ToClient, encode};

/// Most agent changes in one [`ToClient::Agents`](super::ToClient::Agents). The receivers' cap: a longer list is refused whole.
/// (At most 64 bytes of model and 32 characters of name a change, so this stays under [`MAX_MESSAGE`](super::MAX_MESSAGE).)
pub const MAX_AGENT_CHANGES: usize = 256;

/// Orders for [`ToServer::Order`](super::ToServer::Order): stay where it is, follow its owner,
/// and turn its scouting (leading its owner to waypoints not yet found) on or off.
pub const ORDER_STAY: u8 = 0;
pub const ORDER_FOLLOW: u8 = 1;
pub const ORDER_SCOUT: u8 = 2;
/// An order reaches an animal this far from its owner, in metres.
pub const ORDER_REACH_M: f32 = 48.0;
/// Most animals one [`ToClient::Companions`](super::ToClient::Companions) lists (as many as one account may tame).
pub const MAX_COMPANIONS: usize = 8;

/// One tame animal its owner can give orders to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Companion {
    /// the agent's entity id (`EntityId.0`)
    pub agent: u32,
    pub name: String,
    /// it follows its owner (false: it stays)
    pub follow: bool,
    /// it leads its owner to waypoints they have not found (only a finder can)
    pub scout: bool,
    /// its def lets it scout at all (the Companions page offers the order only then)
    pub can_scout: bool,
}

/// Units of an agent's position: `at` is in 1/16 of a block.
pub const AGENT_UNITS: i32 = 16;

/// What an agent looks like and does, as one player sees it. `id` is the agent's entity id
/// (`EntityId.0`); `at` is in 1/16 blocks ([`AGENT_UNITS`]), `yaw` in 256 steps of a full turn.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum AgentChange {
    /// the agent comes into view, with everything a client needs to draw it
    Appear { id: u32, look: crate::agent::Look, name: String, at: [i32; 3], yaw: u8 },
    /// the agent moved, turned or changed animation; `tick` is the world's tick it was made on
    Move { id: u32, at: [i32; 3], yaw: u8, anim: Anim, tick: u32 },
    /// the agent went out of view or was removed
    Gone { id: u32 },
}

/// Most agent acts in one [`ToClient::AgentActs`](super::ToClient::AgentActs). The receivers' cap: a longer list is refused
/// whole. (At most [`MAX_LINE`] characters an act, so this stays well under [`MAX_MESSAGE`](super::MAX_MESSAGE).)
pub const MAX_AGENT_ACTS: usize = 64;
/// Longest line an agent says, in characters (a bubble, docs/design/ai-navigation.md section 5).
pub const MAX_LINE: usize = 280;
/// Longest clip name an agent plays, in characters (the brain's names are shorter still).
pub const MAX_CLIP: usize = 40;

/// One thing an agent says or does, for the players near it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AgentAct {
    /// the agent, as `AgentChange` names it
    pub id: u32,
    pub act: Act,
}

/// What an agent does. The variant order is part of the wire format: append new variants last.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Act {
    /// a line, drawn as a bubble over its head: plain text, at most [`MAX_LINE`] characters
    Say(String),
    /// plays its model's clip of this name once (an emote or any other clip), then goes back to
    /// standing or walking; a model without the clip ignores it
    Clip(String),
}

/// Whether a [`ToClient::AgentActs`](super::ToClient::AgentActs) is one to use: no longer than [`MAX_AGENT_ACTS`], every line
/// at most [`MAX_LINE`] characters and every clip name at most [`MAX_CLIP`], none with control
/// characters. A list that fails is refused whole.
pub fn sane_agent_acts(v: &[AgentAct]) -> bool {
    v.len() <= MAX_AGENT_ACTS
        && v.iter().all(|a| {
            let (text, max) = match &a.act {
                Act::Say(t) => (t, MAX_LINE),
                Act::Clip(c) => (c, MAX_CLIP),
            };
            !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
        })
}

/// How an agent is animated: more appended later.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim {
    Idle,
    Walk,
    Run,
    Fall,
}

/// Whether a [`ToClient::Agents`](super::ToClient::Agents) is one to use: no longer than [`MAX_AGENT_CHANGES`], every
/// `Appear`'s name at most [`crate::agent::MAX_NAME`] characters with no control characters, and
/// every character model at most [`crate::agent::MAX_MODEL`] bytes with no control characters.
/// A list that fails is refused whole.
pub fn sane_agents(v: &[AgentChange]) -> bool {
    fn clean(s: &str) -> bool {
        !s.chars().any(char::is_control)
    }
    v.len() <= MAX_AGENT_CHANGES
        && v.iter().all(|c| match c {
            AgentChange::Appear { name, look, .. } => {
                name.chars().count() <= crate::agent::MAX_NAME
                    && clean(name)
                    && match look {
                        crate::agent::Look::Character { model } => model.len() <= crate::agent::MAX_MODEL && clean(model),
                        _ => true,
                    }
            }
            _ => true,
        })
}

/// Most agents in one [`ToClient::Talkable`](super::ToClient::Talkable).
pub const MAX_TALKABLE: usize = MAX_AGENT_CHANGES;

/// Whether a [`ToClient::Talkable`](super::ToClient::Talkable) is one to use: at most
/// [`MAX_TALKABLE`] agents.
pub fn sane_talkable(v: &[u32]) -> bool {
    v.len() <= MAX_TALKABLE
}

/// Whether a [`ToClient::Dialogue`](super::ToClient::Dialogue)'s text is one to show: a line of 1
/// to [`MAX_LINE`] characters, at most [`crate::dialogue::MAX_CHOICES`] choices of 1 to
/// [`crate::dialogue::MAX_CHOICE_TEXT`], none with control characters.
pub fn sane_dialogue(line: &str, choices: &[String]) -> bool {
    let clean = |t: &str, max: usize| (1..=max).contains(&t.chars().count()) && !t.chars().any(char::is_control);
    clean(line, MAX_LINE)
        && choices.len() <= crate::dialogue::MAX_CHOICES
        && choices.iter().all(|c| clean(c, crate::dialogue::MAX_CHOICE_TEXT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_are_checked() {
        use crate::agent::{Look, MAX_MODEL, MAX_NAME};
        let appear = |name: &str, model: &str| AgentChange::Appear {
            id: 1,
            look: Look::Character { model: model.into() },
            name: name.into(),
            at: [0; 3],
            yaw: 0,
        };
        assert!(sane_agents(&[]));
        assert!(sane_agents(&[appear("Mabel", "villager"), AgentChange::Move { id: 1, at: [1, 2, 3], yaw: 9, anim: Anim::Run, tick: 5 }]));
        assert!(!sane_agents(&vec![AgentChange::Gone { id: 1 }; MAX_AGENT_CHANGES + 1]));
        assert!(sane_agents(&vec![AgentChange::Gone { id: 1 }; MAX_AGENT_CHANGES]));
        // the name counts characters: 'é' is two bytes, so 32 of them are 64 bytes and still pass
        let accented = "é".repeat(MAX_NAME);
        assert!(sane_agents(&[appear(&accented, "villager")]));
        assert!(!sane_agents(&[appear(&"é".repeat(MAX_NAME + 1), "villager")]));
        assert!(!sane_agents(&[appear("Ma\nbel", "villager")]));
        assert!(!sane_agents(&[appear("Mabel", &"x".repeat(MAX_MODEL + 1))]));
        assert!(sane_agents(&[appear("Mabel", &"x".repeat(MAX_MODEL))]));
        // the largest legal message stays a frame
        let biggest = vec![appear(&"é".repeat(MAX_NAME), &"m".repeat(MAX_MODEL)); MAX_AGENT_CHANGES];
        assert!(sane_agents(&biggest));
        let bytes = encode(&ToClient::Agents(biggest));
        assert!(bytes.len() < MAX_MESSAGE, "a full Agents is {} bytes", bytes.len());
    }

    #[test]
    fn agent_acts_are_checked() {
        let say = |t: &str| AgentAct { id: 1, act: Act::Say(t.into()) };
        let clip = |c: &str| AgentAct { id: 1, act: Act::Clip(c.into()) };
        assert!(sane_agent_acts(&[]));
        assert!(sane_agent_acts(&[say("Lovely day for it."), clip("Water the plants")]));
        // lines and clips count characters, and refuse control characters and empty text
        assert!(sane_agent_acts(&[say(&"é".repeat(MAX_LINE))]));
        assert!(!sane_agent_acts(&[say(&"é".repeat(MAX_LINE + 1))]));
        assert!(!sane_agent_acts(&[say("two\nlines")]));
        assert!(!sane_agent_acts(&[say("")]));
        assert!(sane_agent_acts(&[clip(&"c".repeat(MAX_CLIP))]));
        assert!(!sane_agent_acts(&[clip(&"c".repeat(MAX_CLIP + 1))]));
        assert!(!sane_agent_acts(&vec![say("hi"); MAX_AGENT_ACTS + 1]));
        // the largest legal message stays a frame, and a bubble may be missed
        let biggest = vec![say(&"é".repeat(MAX_LINE)); MAX_AGENT_ACTS];
        assert!(sane_agent_acts(&biggest));
        let m = ToClient::AgentActs(biggest);
        assert!(encode(&m).len() < MAX_MESSAGE, "a full AgentActs is {} bytes", encode(&m).len());
        assert!(m.droppable());
    }


    #[test]
    fn talk_messages_are_checked() {
        assert!(sane_talkable(&[1, 2]));
        assert!(!sane_talkable(&vec![1; MAX_TALKABLE + 1]));
        assert!(sane_dialogue("Hello there.", &["Hi.".into(), "Bye.".into()]));
        assert!(sane_dialogue("No answers.", &[]));
        assert!(!sane_dialogue("", &[]));
        assert!(!sane_dialogue("hi", &vec!["a".into(); crate::dialogue::MAX_CHOICES + 1]));
        assert!(!sane_dialogue("hi", &["x".repeat(crate::dialogue::MAX_CHOICE_TEXT + 1)]));
        assert!(!sane_dialogue("two\nlines", &[]));
        // the largest stays a frame
        let m = ToClient::Dialogue { agent: 1, line: "é".repeat(MAX_LINE), choices: vec!["é".repeat(80); 4] };
        assert!(encode(&m).len() < MAX_MESSAGE);
        assert!(!m.droppable(), "a lost line would leave the panel stuck");
    }
    #[test]
    fn talk_messages_keep_their_numbers() {
        use crate::wire::ToServer;
        let at = |b: Vec<u8>| b[0];
        assert_eq!(at(encode(&ToClient::Talkable(vec![]))), 36);
        assert_eq!(at(encode(&ToClient::Dialogue { agent: 0, line: String::new(), choices: vec![] })), 37);
        assert_eq!(at(encode(&ToClient::DialogueEnd { agent: 0 })), 38);
        assert_eq!(at(encode(&ToServer::Talk { agent: 0 })), 20);
        assert_eq!(at(encode(&ToServer::Choose { agent: 0, choice: 0 })), 21);
        assert_eq!(at(encode(&ToServer::TalkEnd { agent: 0 })), 22);
    }

}
