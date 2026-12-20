//! The witness script's play vocabulary: the commands and conditions for walking a quest as a
//! player does (`camera`, `talk`, `choose`, `goto_agent`, `goto_portal`, `fight`, `goto_marker`,
//! `pickup`; `quest`, `dialogue`, `agent`, `bag`). Pure parsing, with no engine: the runner that
//! carries these steps out reads the client's state, not this file.
//!
//! The grammar is witness.rs's: one command per line, `#` ends the line, numbers are blocks and
//! seconds are real time. A name may have spaces (`talk Crypt Lord`). For `fight` and `within` the
//! name is the rest of the line up to the last number.

use super::{MAX_WAIT_S, number, seconds, split_word};

/// The longest a name or a text may be, in bytes: the same as a `shot` name.
pub const MAX_NAME: usize = super::MAX_SHOT_NAME;
/// The most a `choose` may pick: a dialogue's list is short.
pub const MAX_CHOICE: u32 = 99;
/// The most an `agent ... within` may reach, in blocks (a block is 0.25 m).
pub const MAX_WITHIN: f32 = 10_000.0;
/// The most a `bag` may ask for.
pub const MAX_BAG: u32 = 999;

/// What a quest condition checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestState {
    /// The quest is on this step (`quest <id> step <step>`).
    Step(String),
    /// The quest is finished (`quest <id> done`).
    Done,
}

/// A play command.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayStep {
    /// `camera <mode>`: set the camera mode (`camera diablo`).
    Camera(String),
    /// `talk <name>`: talk to the nearest agent with this name.
    Talk(String),
    /// `choose <n>`: pick the n-th line (from 1) of the open dialogue.
    Choose(u32),
    /// `goto_agent <name>`: teleport next to the agent.
    GotoAgent(String),
    /// `goto_portal <name>`: teleport next to the portal.
    GotoPortal(String),
    /// `fight <name> <s>`: fight the agent for up to `secs` seconds.
    Fight { name: String, secs: f32 },
    /// `goto_marker <quest>`: teleport to the quest's marker.
    GotoMarker(String),
    /// `pickup`: pick up the drops lying near.
    Pickup,
}

/// A play condition.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayCond {
    /// `quest <id> done` or `quest <id> step <step>`.
    Quest { id: String, state: QuestState },
    /// `dialogue <text>`: the open dialogue's line contains this text.
    Dialogue(String),
    /// `agent <name> within <n>`: an agent of this name is within `within` blocks.
    Agent { name: String, within: f32 },
    /// `bag <item> <n>` holds when the bag has at least `n` of the item; `bag gained <item> <n>`
    /// (`gained`) when it has gained at least `n` since the script started.
    Bag { item: String, n: u32, gained: bool },
}

/// A play command, or `None` if `cmd` is not one (so the caller can say it is unknown).
pub fn parse_play(cmd: &str, args: &str) -> Option<Result<PlayStep, String>> {
    Some(match cmd {
        "camera" => name_word(cmd, args, "a camera mode").map(PlayStep::Camera),
        "talk" => name_text(cmd, args, "an agent's name").map(PlayStep::Talk),
        "choose" => choice(cmd, args).map(PlayStep::Choose),
        "goto_agent" => name_text(cmd, args, "an agent's name").map(PlayStep::GotoAgent),
        "goto_portal" => name_text(cmd, args, "a portal name").map(PlayStep::GotoPortal),
        "fight" => fight(cmd, args),
        "goto_marker" => name_word(cmd, args, "a quest id").map(PlayStep::GotoMarker),
        "pickup" => super::no_args(cmd, args).map(|()| PlayStep::Pickup),
        _ => return None,
    })
}

/// A play condition (the text after any `not`), or `None` if `name` is not one.
pub fn parse_play_cond(name: &str, rest: &str) -> Option<Result<PlayCond, String>> {
    Some(match name {
        "quest" => quest(name, rest),
        "dialogue" => name_text(name, rest, "a text").map(PlayCond::Dialogue),
        "agent" => agent(name, rest),
        "bag" => bag(name, rest),
        _ => return None,
    })
}

/// A step as the script wrote it, for the log.
pub fn describe(step: &PlayStep) -> String {
    match step {
        PlayStep::Camera(mode) => format!("camera {mode}"),
        PlayStep::Talk(name) => format!("talk {name}"),
        PlayStep::Choose(n) => format!("choose {n}"),
        PlayStep::GotoAgent(name) => format!("goto_agent {name}"),
        PlayStep::GotoPortal(name) => format!("goto_portal {name}"),
        PlayStep::Fight { name, secs } => format!("fight {name} {secs}"),
        PlayStep::GotoMarker(quest) => format!("goto_marker {quest}"),
        PlayStep::Pickup => "pickup".to_string(),
    }
}

/// A condition as the script wrote it, for the log (without its `not`).
pub fn describe_cond(cond: &PlayCond) -> String {
    match cond {
        PlayCond::Quest { id, state: QuestState::Done } => format!("quest {id} done"),
        PlayCond::Quest { id, state: QuestState::Step(step) } => format!("quest {id} step {step}"),
        PlayCond::Dialogue(text) => format!("dialogue {text}"),
        PlayCond::Agent { name, within } => format!("agent {name} within {within}"),
        PlayCond::Bag { item, n, gained: false } => format!("bag {item} {n}"),
        PlayCond::Bag { item, n, gained: true } => format!("bag gained {item} {n}"),
    }
}

/// A word of letters, digits, `-` and `_`, at most `MAX_NAME` of them: a quest, step or item id,
/// or a camera mode.
fn is_name(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= MAX_NAME
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Exactly one word that passes `is_name`.
fn name_word(cmd: &str, args: &str, what: &str) -> Result<String, String> {
    let word = super::single(cmd, args, what)?;
    if is_name(word) {
        Ok(word.to_string())
    } else {
        Err(format!(
            "`{cmd}` takes {what} of letters, digits, `-` and `_`, at most {MAX_NAME} of them: `{word}`"
        ))
    }
}

/// The rest of the line as a name or text that may have spaces, at most `MAX_NAME` bytes, no `#`.
fn name_text(cmd: &str, args: &str, what: &str) -> Result<String, String> {
    let text = args.trim();
    if text.is_empty() {
        return Err(format!("missing argument: `{cmd}` needs {what}"));
    }
    if text.len() > MAX_NAME {
        return Err(format!("`{cmd}` takes at most {MAX_NAME} bytes of text; got {}", text.len()));
    }
    // `parse` cuts a line at `#`, so a `#` here could never have been written
    if text.contains('#') {
        return Err(format!("`{cmd}` text may not contain `#`"));
    }
    Ok(text.to_string())
}

/// `<n>`: a whole number from 1 to `MAX_CHOICE`.
fn choice(cmd: &str, args: &str) -> Result<u32, String> {
    let word = super::single(cmd, args, "a line number")?;
    match word.parse::<u32>() {
        Ok(n) if (1..=MAX_CHOICE).contains(&n) => Ok(n),
        _ => Err(format!("`{cmd}` takes a whole number from 1 to {MAX_CHOICE}: `{word}`")),
    }
}

/// `<name> <s>`: a name with spaces, then the seconds to fight for.
fn fight(cmd: &str, args: &str) -> Result<PlayStep, String> {
    let (name, word) = split_last(cmd, args, "an agent's name and a time in seconds")?;
    let name = name_text(cmd, name, "an agent's name")?;
    let secs = seconds(cmd, word, MAX_WAIT_S)?;
    Ok(PlayStep::Fight { name, secs })
}

/// The text before the last word, and the last word.
fn split_last<'a>(cmd: &str, args: &'a str, what: &str) -> Result<(&'a str, &'a str), String> {
    match args.trim().rsplit_once(char::is_whitespace) {
        Some((head, last)) if !head.trim().is_empty() => Ok((head.trim(), last)),
        _ => Err(format!("missing argument: `{cmd}` needs {what}")),
    }
}

/// `<id> done` or `<id> step <step>`.
fn quest(cmd: &str, rest: &str) -> Result<PlayCond, String> {
    let (id, state) = split_word(rest);
    if id.is_empty() {
        return Err(format!("missing argument: `{cmd}` needs a quest id and `done` or `step <step>`"));
    }
    if !is_name(id) {
        return Err(format!(
            "`{cmd}` id may use only letters, digits, `-` and `_`, at most {MAX_NAME} of them: `{id}`"
        ));
    }
    let (word, tail) = split_word(state);
    let state = match word {
        "done" => {
            super::no_args("done", tail)?;
            QuestState::Done
        }
        "step" => QuestState::Step(name_word("step", tail, "a step id")?),
        "" => return Err(format!("missing argument: `{cmd}` needs `done` or `step <step>`")),
        other => {
            return Err(format!("unknown quest state `{other}`: `{cmd}` takes `done` or `step <step>`"));
        }
    };
    Ok(PlayCond::Quest { id: id.to_string(), state })
}

/// `<name> within <n>`: a name with spaces, `within`, then a distance in blocks.
fn agent(cmd: &str, rest: &str) -> Result<PlayCond, String> {
    let (head, word) = split_last(cmd, rest, "an agent's name, `within` and a distance in blocks")?;
    let Some(name) = head.strip_suffix("within").filter(|n| n.ends_with(char::is_whitespace)) else {
        return Err(format!(
            "`{cmd}` takes a name, `within` and a distance in blocks, as in `agent Warden within 80`"
        ));
    };
    let name = name_text(cmd, name, "an agent's name")?;
    let within = number(word)?;
    if within > 0.0 && within <= MAX_WITHIN {
        Ok(PlayCond::Agent { name, within })
    } else {
        Err(format!("`{cmd}` distance must be above 0 and at most {MAX_WITHIN} blocks: `{word}`"))
    }
}

/// `<item> <n>` or `gained <item> <n>`.
fn bag(cmd: &str, rest: &str) -> Result<PlayCond, String> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let (gained, words) = match words.split_first() {
        Some((&"gained", tail)) => (true, tail),
        _ => (false, words.as_slice()),
    };
    let shape = if gained { "`bag gained <item> <n>`" } else { "`bag <item> <n>`" };
    let [item, count] = words else {
        return Err(format!(
            "`{cmd}` takes an item id and a count, as in {shape}; got {} word(s)",
            words.len()
        ));
    };
    if !is_name(item) {
        return Err(format!(
            "`{cmd}` item may use only letters, digits, `-` and `_`, at most {MAX_NAME} of them: `{item}`"
        ));
    }
    match count.parse::<u32>() {
        Ok(n) if (1..=MAX_BAG).contains(&n) => Ok(PlayCond::Bag { item: item.to_string(), n, gained }),
        _ => Err(format!("`{cmd}` count must be a whole number from 1 to {MAX_BAG}: `{count}`")),
    }
}
