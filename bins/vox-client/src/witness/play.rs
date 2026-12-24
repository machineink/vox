//! The witness script's play vocabulary: the commands and conditions for walking a quest as a
//! player does (`camera`, `talk`, `choose`, `goto_agent`, `goto_portal`, `fight`, `goto_marker`,
//! `pickup`; `quest`, `dialogue`, `agent`, `bag`). Pure parsing, with no engine: the runner that
//! carries these steps out reads the client's state, not this file.
//!
//! The grammar is witness.rs's: one command per line, `#` ends the line, numbers are blocks and
//! seconds are real time. A name may have spaces (`talk Crypt Lord`). For `fight` and `within` the
//! name is the rest of the line up to the last number.
//!
//! The foot of the file is the other half: what the runner reads of the client (the conditions'
//! values, the planners that pick a target, a drop or a cast) and the one function that carries a
//! play step out (`run_step`). The planners are pure and tested here; `run_step` only pushes the
//! commands the planners chose (`goto:`, `look:`, `talk:`, `choose:`, `pickup:`, `ability:`, with no
//! `world:` prefix, as `goto_command` does) and says what it did in the log.

use vox_core::BLOCK_M;
use vox_core::combat::Shape;
use vox_core::entity::Component;
use vox_core::wire::QuestView;
use vox_world::entities::WorldEntities;
use vox_world::items::{DropView, InventoryView};

use super::{Facts, MAX_WAIT_S, Progress, Runner, event_line, goto_command, look_command, number, seconds, split_word};

/// The longest a name or a text may be, in bytes: the same as a `shot` name.
pub const MAX_NAME: usize = super::MAX_SHOT_NAME;
/// The most a `choose` may pick: a dialogue's list is short.
pub const MAX_CHOICE: u32 = 99;
/// The most an `agent ... within` or a `portal ... within` may reach, in blocks (a block is 0.25 m).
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
    /// `talk <name>`: talk to the nearest agent with this name, and wait for its first line.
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
    /// `portal <name> within <n>`: a doorway of this name is within `within` blocks.
    Portal { name: String, within: f32 },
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
        "agent" => named_within(name, rest, "an agent's name").map(|(name, within)| PlayCond::Agent { name, within }),
        "portal" => named_within(name, rest, "a portal's name").map(|(name, within)| PlayCond::Portal { name, within }),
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
        PlayCond::Portal { name, within } => format!("portal {name} within {within}"),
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
fn named_within(cmd: &str, rest: &str, what: &str) -> Result<(String, f32), String> {
    let (head, word) = split_last(cmd, rest, &format!("{what}, `within` and a distance in blocks"))?;
    let Some(name) = head.strip_suffix("within").filter(|n| n.ends_with(char::is_whitespace)) else {
        return Err(format!(
            "`{cmd}` takes a name, `within` and a distance in blocks, as in `{cmd} Warden within 80`"
        ));
    };
    let name = name_text(cmd, name, what)?;
    let within = number(word)?;
    if within > 0.0 && within <= MAX_WITHIN {
        Ok((name, within))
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

/// The item name that stands for the purse in a `bag` condition: the count is the copper coins.
pub const COIN_ITEM: &str = "coin_copper";
/// How far a character may pick a drop up, in metres: C7's reach. In blocks it depends on the
/// world's block size (`reach_blocks`).
pub const PICKUP_REACH_M: f32 = 3.0;
/// How many goto-or-send rounds a `pickup` may make before it gives up (it never fails).
pub const PICKUP_TRIES: u8 = 3;
/// How long to wait after a teleport so the new position reaches the server, in seconds.
pub const SETTLE_S: f64 = 0.5;
/// How far from a target a `goto_agent`, `goto_portal` or a fight's close-in teleport puts you, in blocks.
pub const GOTO_GAP: f32 = 1.0;
/// How long a `talk` waits for the agent's first line before it asks once more, in seconds.
pub const TALK_RETRY_S: f64 = 3.0;
/// How long a `talk` waits in all for the first line, in seconds. The world answers at once; the
/// line is queued behind the chunks of a world still streaming in, which on a busy machine takes
/// many seconds, so this is longer than the `until dialogue` waits in `tools/witness/m1.witness`.
pub const TALK_WAIT_S: f64 = 30.0;
/// The kit a scripted player fights with (`data/abilities.json`): its first ability is slot 1.
pub const FIGHT_KIT: &str = "warrior";

/// How many of `item` the bag holds: the purse for `coin_copper`, else the stacks of that id. An
/// inventory the server has not sent counts 0.
pub fn count(inv: Option<&InventoryView>, item: &str) -> u32 {
    let Some(inv) = inv else { return 0 };
    if item == COIN_ITEM {
        return inv.coins;
    }
    inv.bag.iter().filter(|s| s.id == item).fold(0u32, |n, s| n.saturating_add(s.count))
}

/// The item counts of an inventory, the purse first: the join snapshot `bag gained` measures from.
pub fn snapshot(inv: &InventoryView) -> Vec<(String, u32)> {
    let mut out = vec![(COIN_ITEM.to_string(), inv.coins)];
    for s in &inv.bag {
        match out.iter_mut().find(|(id, _)| *id == s.id) {
            Some((_, n)) => *n = n.saturating_add(s.count),
            None => out.push((s.id.clone(), s.count)),
        }
    }
    out
}

/// The count of `item` in a snapshot (0 if it was not there).
pub fn base_count(base: &[(String, u32)], item: &str) -> u32 {
    base.iter().find(|(id, _)| id == item).map_or(0, |(_, n)| *n)
}

/// Whether a play condition holds on these facts (before any `not`).
pub fn holds(cond: &PlayCond, f: &Facts) -> bool {
    match cond {
        PlayCond::Quest { id, state } => f.quests.iter().find(|q| q.id == *id).is_some_and(|q| match state {
            QuestState::Done => q.done,
            QuestState::Step(step) => q.step_id == *step,
        }),
        PlayCond::Dialogue(text) => f.dialogue.is_some_and(|(_, line)| line.contains(text.as_str())),
        PlayCond::Agent { name, within } => f.agents.iter().any(|(_, n, at)| name_matches(n, name) && distance(f.pos, *at) <= *within),
        PlayCond::Portal { name, within } => f.portals.iter().any(|(_, n, at)| name_matches(n, name) && distance(f.pos, *at) <= *within),
        PlayCond::Bag { item, n, gained: false } => count(f.bag, item) >= *n,
        PlayCond::Bag { item, n, gained: true } => count(f.bag, item).saturating_sub(base_count(f.bag_base, item)) >= *n,
    }
}

/// Whether an agent called `have` is one the script's `want` names: a part of it, in any case.
pub fn name_matches(have: &str, want: &str) -> bool {
    have.to_lowercase().contains(&want.to_lowercase())
}

/// The distance between two points, in blocks.
pub fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// An agent as the runner sees it: its id, name and position in blocks.
pub type Seen<'a> = (u32, &'a str, [f32; 3]);

/// `metres` as blocks of a world whose blocks are `block_m` metres: the size the client reads (a
/// size that is not above zero counts as the quarter metre, as `AgentViews::drawn_blocks` does).
pub fn reach_blocks(metres: f32, block_m: f32) -> f32 {
    metres / if block_m > 0.0 { block_m } else { BLOCK_M }
}

/// The nearest of `agents` to `from` whose name matches `want`, and (when `only` is given) whose id
/// is in it.
pub fn nearest<'a>(from: [f32; 3], agents: &[Seen<'a>], want: &str, only: Option<&[u32]>) -> Option<Seen<'a>> {
    agents
        .iter()
        .filter(|(id, name, _)| name_matches(name, want) && only.is_none_or(|ids| ids.contains(id)))
        .min_by(|a, b| distance(from, a.2).total_cmp(&distance(from, b.2)))
        .copied()
}

/// The names of the agents seen, for a failure's message.
fn names(agents: &[Seen]) -> String {
    if agents.is_empty() {
        return "none".to_string();
    }
    agents.iter().map(|(_, n, _)| *n).collect::<Vec<_>>().join(", ")
}

/// The id to talk to: the nearest talkable agent whose name matches, or the failure that lists the
/// names seen.
pub fn plan_talk(from: [f32; 3], agents: &[Seen], talkable: &[u32], want: &str) -> Result<u32, String> {
    nearest(from, agents, want, Some(talkable)).map(|(id, _, _)| id).ok_or_else(|| {
        format!("talk: no talkable agent named {want:?}; agents seen: {}", names(agents))
    })
}

/// A point `gap` blocks from `target` on the side `from` is on (level with the target), so a
/// teleport lands beside it and not inside it. From the target's own spot it steps along x.
pub fn beside(from: [f32; 3], target: [f32; 3], gap: f32) -> [f32; 3] {
    let (dx, dz) = (from[0] - target[0], from[2] - target[2]);
    let len = (dx * dx + dz * dz).sqrt();
    let (ux, uz) = if len > 1e-3 { (dx / len, dz / len) } else { (1.0, 0.0) };
    [target[0] + ux * gap, target[1], target[2] + uz * gap]
}

/// The yaw in degrees (`look:`'s first number) that faces `to` from `from`: the camera looks along
/// `(-sin yaw, -cos yaw)` (`WorldClient::ground_dir`).
pub fn face_yaw(from: [f32; 3], to: [f32; 3]) -> f32 {
    (from[0] - to[0]).atan2(from[2] - to[2]).to_degrees()
}

/// What the quest's marker is, or the failure that lists the quest ids and markers seen.
pub fn plan_marker(quests: &[QuestView], id: &str) -> Result<[f32; 3], String> {
    match quests.iter().find(|q| q.id == id) {
        Some(QuestView { marker: Some(at), .. }) => Ok(*at),
        _ => {
            let seen = if quests.is_empty() {
                "none".to_string()
            } else {
                quests.iter().map(|q| format!("{} {:?}", q.id, q.marker)).collect::<Vec<_>>().join(", ")
            };
            Err(format!("goto_marker: no marker for quest {id:?}; quests seen: {seen}"))
        }
    }
}

/// What a `pickup` does next.
#[derive(Debug, Clone, PartialEq)]
pub enum PickupPlan {
    /// no drop lies near: nothing to do
    NothingLeft,
    /// every drop is out of reach: teleport onto the nearest
    Goto([f32; 3]),
    /// these drops are within reach: ask for each
    Send(Vec<u32>),
}

/// The next move of a `pickup`: ask for the drops within `reach` blocks, else go to the nearest,
/// else done.
pub fn pickup_plan(player: [f32; 3], drops: &[DropView], reach: f32) -> PickupPlan {
    let reach: Vec<u32> = drops.iter().filter(|d| distance(player, d.at) <= reach).map(|d| d.id).collect();
    if !reach.is_empty() {
        return PickupPlan::Send(reach);
    }
    match drops.iter().min_by(|a, b| distance(player, a.at).total_cmp(&distance(player, b.at))) {
        Some(d) => PickupPlan::Goto(d.at),
        None => PickupPlan::NothingLeft,
    }
}

/// The ability a scripted fight uses: slot 1 of the warrior kit, how often to cast it and how far it
/// reaches.
#[derive(Debug, Clone, PartialEq)]
pub struct FightAbility {
    pub id: String,
    /// seconds between casts: the longer of the cooldown and the cast and recovery together
    pub interval: f64,
    /// blocks
    pub reach: f32,
}

/// The first ability of the warrior kit as `abilities::builtin()` has it, its reach in blocks of
/// `block_m` metres, or `None` if the file has no such kit. It is the primary attack only, so a
/// fight is the one `encounter_solo_winnable` models.
pub fn fight_ability(block_m: f32) -> Option<FightAbility> {
    let abilities = vox_core::combat::ability::builtin();
    let def = abilities.get(abilities.kit(FIGHT_KIT)?.abilities.first()?)?;
    let reach_m = match def.shape {
        Shape::Arc { reach_m, .. } | Shape::Target { reach_m } => reach_m,
        Shape::Projectile { range_m, .. } => range_m,
        Shape::SelfOnly => 0.0,
    };
    let interval = def.time.cooldown.max(def.time.cast + def.time.recover);
    Some(FightAbility { id: def.id.clone(), interval: f64::from(interval), reach: reach_blocks(reach_m, block_m) })
}

/// The `ability:` command for a cast at `target` (an agent id and its position in blocks).
pub fn ability_command(ability: &str, agent: u32, at: [f32; 3]) -> String {
    format!("ability:{ability}:{agent}:{}:{}:{}", at[0], at[1], at[2])
}

/// What a play step keeps between frames; `run_step` resets it when a step starts.
#[derive(Debug, Default)]
pub struct PlayState {
    /// the item counts when the first inventory arrived (`bag gained` measures from it)
    pub bag_base: Option<Vec<(String, u32)>>,
    /// a `fight` has seen its target
    seen: bool,
    /// when the next cast may go out
    next_cast: f64,
    /// a `pickup`'s rounds so far
    tries: u8,
    /// a `pickup` waits until this time for its teleport to reach the server
    settle_until: Option<f64>,
    /// a `talk`: the agent asked, when it was last asked, and whether it was asked again
    talk_agent: u32,
    talk_sent: f64,
    talk_retried: bool,
}

/// What `run_step` reads besides the facts: the frame's time and line, the block size, the portals of this world and
/// the drops lying near.
pub struct Ctx<'a> {
    pub now: f64,
    pub line: usize,
    pub facts: &'a Facts<'a>,
    /// the world's block size in metres, as the client reads it
    pub block_m: f32,
    pub portals: &'a [Seen<'a>],
    pub drops: &'a [DropView],
}

/// The portals of this world as `Seen` (id 0: they have no id a command uses), nearest first
/// being the planner's job.
pub fn portals(entities: &WorldEntities) -> Vec<(u32, &str, [f32; 3])> {
    entities
        .map
        .values()
        .filter_map(|(_, c)| match c {
            Component::Portal(p) => Some((0, p.name.as_str(), p.at)),
            _ => None,
        })
        .collect()
}

/// Carries one play step out for this frame: it pushes commands to `cmds` and gives the step's
/// progress. A step that waits (`fight`, `pickup`) keeps its state in `runner.play`.
pub fn run_step(runner: &mut Runner, cmds: &mut Vec<String>, step: &PlayStep, cx: &Ctx) -> Progress {
    let f = cx.facts;
    match step {
        PlayStep::Camera(mode) => {
            cmds.push(format!("camera:{mode}"));
            Progress::Done
        }
        PlayStep::Talk(name) => run_talk(runner, cmds, cx, name),
        PlayStep::Choose(n) => match f.dialogue {
            // the line arrives after the talk was answered; a script waits for it (`until dialogue`)
            Some((agent, _)) => {
                cmds.push(format!("choose:{agent}:{}", n - 1));
                Progress::Done
            }
            None => Progress::Failed("choose: no open dialogue".to_string()),
        },
        PlayStep::GotoAgent(name) => match nearest(f.pos, f.agents, name, None) {
            Some((_, _, at)) => {
                let to = beside(f.pos, at, GOTO_GAP);
                cmds.push(goto_command(to[0], to[1], to[2]));
                runner.moved = true;
                Progress::Done
            }
            None => Progress::Failed(format!("goto_agent: no agent named {name:?}; agents seen: {}", names(f.agents))),
        },
        PlayStep::GotoPortal(name) => match nearest(f.pos, cx.portals, name, None) {
            Some((_, _, at)) => {
                let to = beside(f.pos, at, GOTO_GAP);
                cmds.push(goto_command(to[0], to[1], to[2]));
                runner.moved = true;
                Progress::Done
            }
            None => Progress::Failed(format!("goto_portal: no portal named {name:?}; portals seen: {}", names(cx.portals))),
        },
        PlayStep::GotoMarker(quest) => match plan_marker(f.quests, quest) {
            Ok(at) => {
                cmds.push(goto_command(at[0], at[1], at[2]));
                runner.moved = true;
                Progress::Done
            }
            Err(why) => Progress::Failed(why),
        },
        PlayStep::Pickup => pickup(runner, cmds, cx),
        PlayStep::Fight { name, secs } => run_fight(runner, cmds, cx, name, *secs),
    }
}

/// `talk <name>`: ask the nearest talkable agent of that name, then wait for its first line. A
/// Talk the world drops has no answer on the wire, and its answer can be late (it queues behind
/// the world's chunks on the client), so the step asks once more after [`TALK_RETRY_S`] and fails
/// after [`TALK_WAIT_S`]. A second Talk only restarts the dialogue from its start (a start node's effects run again), which is what
/// the script expects. A dialogue with that agent already open is not waited for: the step sends
/// the Talk and is done, as it always was.
fn run_talk(runner: &mut Runner, cmds: &mut Vec<String>, cx: &Ctx, name: &str) -> Progress {
    let (f, now) = (cx.facts, cx.now);
    if !runner.started {
        let id = match plan_talk(f.pos, f.agents, f.talkable, name) {
            Ok(id) => id,
            Err(why) => return Progress::Failed(why),
        };
        cmds.push(format!("talk:{id}"));
        if f.dialogue.is_some_and(|(agent, _)| agent == id) {
            return Progress::Done;
        }
        runner.begin(now, TALK_WAIT_S);
        runner.play.talk_agent = id;
        runner.play.talk_sent = now;
        runner.play.talk_retried = false;
        return Progress::Pending;
    }
    let id = runner.play.talk_agent;
    if f.dialogue.is_some_and(|(agent, _)| agent == id) {
        return Progress::Done;
    }
    if now >= runner.deadline {
        return Progress::Failed(format!("talk: {name} gave no line in {TALK_WAIT_S} s"));
    }
    if !runner.play.talk_retried && now >= runner.play.talk_sent + TALK_RETRY_S {
        runner.play.talk_retried = true;
        runner.write(&event_line(now, &format!("line {}: talk: no line from {name} in {TALK_RETRY_S} s; asking again", cx.line)));
        cmds.push(format!("talk:{id}"));
    }
    Progress::Pending
}

/// `pickup`: ask for the drops in reach; when none are, go to the nearest and ask again, at most
/// `PICKUP_TRIES` times. It never fails: the script's `bag gained` wait is the check.
fn pickup(runner: &mut Runner, cmds: &mut Vec<String>, cx: &Ctx) -> Progress {
    let now = cx.now;
    if !runner.started {
        runner.play.tries = 0;
        runner.play.settle_until = None;
        runner.begin(now, 0.0);
    }
    if let Some(until) = runner.play.settle_until {
        if now < until {
            return Progress::Pending;
        }
        runner.play.settle_until = None;
    }
    let plan = pickup_plan(cx.facts.pos, cx.drops, reach_blocks(PICKUP_REACH_M, cx.block_m));
    if plan == PickupPlan::NothingLeft {
        runner.write(&event_line(now, &format!("line {}: pickup: no drops left", cx.line)));
        return Progress::Done;
    }
    if runner.play.tries >= PICKUP_TRIES {
        runner.write(&event_line(now, &format!("line {}: pickup: {} drop(s) still lie here after {PICKUP_TRIES} tries; going on", cx.line, cx.drops.len())));
        return Progress::Done;
    }
    runner.play.tries += 1;
    runner.play.settle_until = Some(now + SETTLE_S);
    match plan {
        PickupPlan::Goto(at) => {
            runner.write(&event_line(now, &format!("line {}: pickup: going to a drop at {:.1} {:.1} {:.1}", cx.line, at[0], at[1], at[2])));
            cmds.push(goto_command(at[0], at[1], at[2]));
            runner.moved = true;
        }
        PickupPlan::Send(ids) => {
            runner.write(&event_line(now, &format!("line {}: pickup: asking for {} drop(s)", cx.line, ids.len())));
            cmds.extend(ids.iter().map(|id| format!("pickup:{id}")));
        }
        PickupPlan::NothingLeft => {}
    }
    Progress::Pending
}

/// `fight <name> <s>`: face the nearest agent of that name and cast slot 1 of the warrior kit at it
/// every `interval` seconds, going to it first when it is out of reach. It ends when the agent is
/// gone after it was seen, and fails when the time runs out.
fn run_fight(runner: &mut Runner, cmds: &mut Vec<String>, cx: &Ctx, name: &str, secs: f32) -> Progress {
    let (f, now) = (cx.facts, cx.now);
    if !runner.started {
        runner.play.seen = false;
        runner.play.next_cast = now;
        runner.begin(now, f64::from(secs));
    }
    let timed_out = now >= runner.deadline;
    let Some((id, seen_name, at)) = nearest(f.pos, f.agents, name, None) else {
        return if runner.play.seen {
            runner.write(&event_line(now, &format!("line {}: fight: {name} is gone", cx.line)));
            Progress::Done
        } else if timed_out {
            Progress::Failed(format!("fight: no agent named {name:?} appeared in {secs} s; agents seen: {}", names(f.agents)))
        } else {
            Progress::Pending
        };
    };
    runner.play.seen = true;
    if timed_out {
        return Progress::Failed(format!("fight: {seen_name} was still standing after {secs} s"));
    }
    let Some(ability) = fight_ability(cx.block_m) else {
        return Progress::Failed(format!("fight: the {FIGHT_KIT} kit has no first ability"));
    };
    if distance(f.pos, at) > ability.reach {
        let to = beside(f.pos, at, GOTO_GAP);
        cmds.push(goto_command(to[0], to[1], to[2]));
        runner.moved = true;
        // the pose has to reach the server before a cast measures the distance
        runner.play.next_cast = runner.play.next_cast.max(now + SETTLE_S);
    }
    // facing every frame, so the pose sent before a cast already points at the target
    cmds.push(look_command(face_yaw(f.pos, at), 0.0));
    if now >= runner.play.next_cast && distance(f.pos, at) <= ability.reach {
        cmds.push(ability_command(&ability.id, id, at));
        runner.play.next_cast = now + ability.interval;
    }
    Progress::Pending
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::wire::ItemStack;

    fn quest(id: &str, step_id: &str, done: bool, marker: Option<[f32; 3]>) -> QuestView {
        QuestView {
            id: id.into(),
            title: id.into(),
            step_id: step_id.into(),
            step: 0,
            steps: 3,
            text: String::new(),
            have: 0,
            need: 0,
            done,
            marker,
        }
    }

    fn purse(coins: u32, bag: &[(&str, u32)]) -> InventoryView {
        InventoryView {
            coins,
            bag: bag.iter().map(|(id, count)| ItemStack { id: id.to_string(), count: *count }).collect(),
            equipped: Vec::new(),
        }
    }

    fn drop_at(id: u32, at: [f32; 3]) -> DropView {
        DropView { id, item: "bone".into(), count: 1, at }
    }

    fn cond(text: &str) -> PlayCond {
        let (name, rest) = split_word(text);
        parse_play_cond(name, rest).expect("a play condition").expect("parses")
    }

    #[test]
    fn witness_holds_quest_step_and_done() {
        let quests = [quest("crypt", "boss", false, None), quest("rats", "end", true, None)];
        let f = Facts { quests: &quests, ..Facts::default() };
        assert!(holds(&cond("quest crypt step boss"), &f));
        assert!(!holds(&cond("quest crypt step talk"), &f));
        assert!(!holds(&cond("quest crypt done"), &f));
        assert!(holds(&cond("quest rats done"), &f));
        assert!(!holds(&cond("quest nope done"), &f), "a quest not in the log is not done");
    }

    #[test]
    fn witness_holds_dialogue_and_agent_within() {
        let agents = [(3, "Crypt Lord", [10.0, 0.0, 0.0]), (4, "Warden", [100.0, 0.0, 0.0])];
        let f = Facts { dialogue: Some((4, "Take this key")), agents: &agents, ..Facts::default() };
        assert!(holds(&cond("dialogue the key"), &Facts { dialogue: Some((4, "the key")), ..f }));
        assert!(holds(&cond("dialogue Take this"), &f));
        assert!(!holds(&cond("dialogue sword"), &f));
        assert!(!holds(&cond("dialogue key"), &Facts { dialogue: None, ..f }));
        assert!(holds(&cond("agent crypt lord within 10"), &f), "name in any case, 10 blocks away");
        assert!(!holds(&cond("agent Crypt Lord within 9"), &f));
        assert!(!holds(&cond("agent Warden within 50"), &f));
        let doors = [(0, "exit", [0.0, 3.0, 4.0]), (0, "crypt", [90.0, 0.0, 0.0])];
        let f = Facts { portals: &doors, ..f };
        assert!(holds(&cond("portal exit within 5"), &f) && !holds(&cond("portal exit within 4"), &f));
        assert!(!holds(&cond("portal crypt within 50"), &f) && !holds(&cond("portal Warden within 200"), &f), "not an agent");
    }

    #[test]
    fn witness_holds_bag_counts_and_a_missing_inventory_counts_nothing() {
        let inv = purse(100, &[("bone", 2), ("bone", 1), ("key", 1)]);
        let f = Facts { bag: Some(&inv), ..Facts::default() };
        assert!(holds(&cond("bag bone 3"), &f), "stacks of one item add up");
        assert!(!holds(&cond("bag bone 4"), &f));
        assert!(holds(&cond("bag coin_copper 100"), &f), "the purse is coin_copper");
        assert!(!holds(&cond("bag key 2"), &f));
        assert!(!holds(&cond("bag key 1"), &Facts::default()), "no inventory counts 0");
    }

    #[test]
    fn witness_holds_bag_gained_from_a_purse_that_starts_at_100() {
        let first = purse(100, &[("key", 1)]);
        let base = snapshot(&first);
        assert_eq!(base, [("coin_copper".to_string(), 100), ("key".to_string(), 1)]);
        let now = purse(112, &[("key", 1), ("bone", 2)]);
        let f = Facts { bag: Some(&now), bag_base: &base, ..Facts::default() };
        // the plain form passes at once on 100 coins; `gained` measures from the join snapshot
        assert!(holds(&cond("bag coin_copper 100"), &f));
        assert!(!holds(&cond("bag gained coin_copper 13"), &f));
        assert!(holds(&cond("bag gained coin_copper 12"), &f));
        assert!(holds(&cond("bag gained bone 2"), &f), "an item not in the snapshot started at 0");
        assert!(!holds(&cond("bag gained key 1"), &f), "the key was there at the start");
        // an inventory cleared by travel gains nothing, and never underflows
        let f = Facts { bag: None, bag_base: &base, ..Facts::default() };
        assert!(!holds(&cond("bag gained coin_copper 1"), &f));
    }

    #[test]
    fn witness_talk_picks_the_nearest_talkable_agent_with_that_name() {
        let agents = [(1, "Warden", [50.0, 0.0, 0.0]), (2, "Warden Sam", [5.0, 0.0, 0.0]), (3, "warden's dog", [1.0, 0.0, 0.0]), (4, "Cook", [0.0, 0.0, 0.0])];
        // 3 is nearest but cannot be talked to
        assert_eq!(plan_talk([0.0; 3], &agents, &[1, 2, 4], "WARDEN"), Ok(2));
        let err = plan_talk([0.0; 3], &agents, &[1, 2, 4], "Smith").unwrap_err();
        assert!(err.contains("Smith") && err.contains("Warden, Warden Sam, warden's dog, Cook"), "{err}");
        assert!(plan_talk([0.0; 3], &agents, &[], "Cook").is_err(), "nothing talkable");
        assert!(plan_talk([0.0; 3], &[], &[], "Cook").unwrap_err().contains("none"));
    }

    #[test]
    fn witness_goto_marker_uses_the_quests_marker_and_lists_what_it_saw() {
        let quests = [quest("crypt", "boss", false, Some([1.0, 2.0, 3.0])), quest("rats", "talk", false, None)];
        assert_eq!(plan_marker(&quests, "crypt"), Ok([1.0, 2.0, 3.0]));
        let no_marker = plan_marker(&quests, "rats").unwrap_err();
        assert!(no_marker.contains("rats") && no_marker.contains("crypt"), "{no_marker}");
        let unknown = plan_marker(&quests, "moles").unwrap_err();
        assert!(unknown.contains("moles") && unknown.contains("rats None"), "{unknown}");
        assert!(plan_marker(&[], "crypt").unwrap_err().contains("none"));
    }

    #[test]
    fn witness_goto_lands_one_block_from_the_target_on_the_players_side() {
        let to = beside([10.0, 5.0, 0.0], [0.0, 2.0, 0.0], GOTO_GAP);
        assert_eq!(to, [1.0, 2.0, 0.0]);
        // standing on the target, it steps along x and never lands on it
        assert_eq!(beside([3.0, 0.0, 3.0], [3.0, 1.0, 3.0], GOTO_GAP), [4.0, 1.0, 3.0]);
    }

    #[test]
    fn witness_pickup_with_no_drops_left_passes_at_once() {
        assert_eq!(pickup_plan([0.0; 3], &[], 12.0), PickupPlan::NothingLeft);
    }

    #[test]
    fn witness_pickup_goes_to_a_drop_5_m_away_and_then_asks_for_it() {
        // 5 m is 20 blocks, past the 12-block reach
        let far = [drop_at(7, [20.0, 0.0, 0.0]), drop_at(8, [40.0, 0.0, 0.0])];
        assert_eq!(pickup_plan([0.0; 3], &far, 12.0), PickupPlan::Goto([20.0, 0.0, 0.0]));
        // standing on it, both ends of the list are judged by distance: only the near one is asked for
        assert_eq!(pickup_plan([20.0, 0.0, 0.0], &far, 12.0), PickupPlan::Send(vec![7]));
    }

    #[test]
    fn witness_pickup_with_a_drop_in_reach_asks_for_it() {
        let near = [drop_at(1, [8.0, 0.0, 0.0]), drop_at(2, [12.0, 0.0, 0.0]), drop_at(3, [13.0, 0.0, 0.0])];
        assert_eq!(pickup_plan([0.0; 3], &near, reach_blocks(PICKUP_REACH_M, BLOCK_M)), PickupPlan::Send(vec![1, 2]), "12 blocks (3 m) is still in reach");
    }

    #[test]
    fn witness_fight_uses_slot_1_of_the_warrior_kit_at_its_ready_interval() {
        let a = fight_ability(BLOCK_M).expect("the warrior kit has a first ability");
        let abilities = vox_core::combat::ability::builtin();
        let first = &abilities.kit("warrior").expect("warrior kit").abilities[0];
        assert_eq!(&a.id, first);
        let def = abilities.get(first).expect("its definition");
        let ready = def.time.cooldown.max(def.time.cast + def.time.recover);
        assert_eq!(a.interval, f64::from(ready));
        assert!(a.interval > 0.0);
        assert!(a.reach > 0.0, "a melee ability reaches some blocks");
    }

    #[test]
    fn witness_reach_follows_the_worlds_block_size() {
        // 3 m is 12 blocks of 0.25 m and 6 blocks of 0.5 m; a size that is not above zero is 0.25 m
        assert_eq!(reach_blocks(PICKUP_REACH_M, 0.25), 12.0);
        assert_eq!(reach_blocks(PICKUP_REACH_M, 0.5), 6.0);
        assert_eq!(reach_blocks(PICKUP_REACH_M, 0.0), 12.0);
        // a drop 8 blocks away is 2 m in a 0.25 m world (in reach) and 4 m in a 0.5 m world (not)
        let drops = [drop_at(1, [8.0, 0.0, 0.0])];
        assert_eq!(pickup_plan([0.0; 3], &drops, reach_blocks(PICKUP_REACH_M, 0.25)), PickupPlan::Send(vec![1]));
        assert_eq!(pickup_plan([0.0; 3], &drops, reach_blocks(PICKUP_REACH_M, 0.5)), PickupPlan::Goto([8.0, 0.0, 0.0]));
        let (quarter, half) = (fight_ability(0.25).unwrap(), fight_ability(0.5).unwrap());
        assert_eq!(quarter.reach, half.reach * 2.0, "the same metres are half the blocks");
    }

    #[test]
    fn witness_fight_faces_the_target_and_casts_at_its_position() {
        // forward is (-sin yaw, -cos yaw): a target at -z is yaw 0, one at -x is yaw 90
        assert!(face_yaw([0.0; 3], [0.0, 0.0, -5.0]).abs() < 1e-4);
        assert!((face_yaw([0.0; 3], [-5.0, 0.0, 0.0]) - 90.0).abs() < 1e-4);
        assert_eq!(ability_command("cleave", 9, [1.5, 2.0, -3.0]), "ability:cleave:9:1.5:2:-3");
    }

    #[test]
    fn witness_choose_with_no_open_dialogue_fails_with_its_message() {
        // `run_step` needs a runner and a client; the check is on the facts: no dialogue, no choice
        let f = Facts::default();
        assert!(f.dialogue.is_none());
        let dir = std::env::temp_dir().join(format!("vox-witness-choose-{}", std::process::id()));
        let script = dir.join("a.witness");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&script, "choose 1\n").unwrap();
        let mut runner = Runner::open(&script, &dir).expect("a runner");
        let mut cmds = Vec::new();
        let cx = Ctx { now: 0.0, line: 1, facts: &f, block_m: BLOCK_M, portals: &[], drops: &[] };
        let Progress::Failed(why) = run_step(&mut runner, &mut cmds, &PlayStep::Choose(1), &cx) else { panic!("no dialogue is a failure") };
        assert_eq!(why, "choose: no open dialogue");
        assert!(cmds.is_empty());
        // with a dialogue open it picks the zero-based line of that agent, with no `world:` prefix
        let open = Facts { dialogue: Some((5, "Hello")), ..Facts::default() };
        let cx = Ctx { now: 0.0, line: 1, facts: &open, block_m: BLOCK_M, portals: &[], drops: &[] };
        assert!(matches!(run_step(&mut runner, &mut cmds, &PlayStep::Choose(2), &cx), Progress::Done));
        assert_eq!(cmds, ["choose:5:1"]);
        drop(runner);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn witness_goto_agent_with_no_such_agent_fails_and_lists_the_names_seen() {
        let dir = std::env::temp_dir().join(format!("vox-witness-goto-agent-{}", std::process::id()));
        let script = dir.join("a.witness");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&script, "goto_agent Smith\n").unwrap();
        let mut runner = Runner::open(&script, &dir).expect("a runner");
        let agents = [(1, "Warden", [5.0, 0.0, 0.0])];
        let f = Facts { agents: &agents, ..Facts::default() };
        let mut cmds = Vec::new();
        let cx = Ctx { now: 0.0, line: 1, facts: &f, block_m: BLOCK_M, portals: &[], drops: &[] };
        let Progress::Failed(why) = run_step(&mut runner, &mut cmds, &PlayStep::GotoAgent("Smith".into()), &cx) else { panic!("no such agent is a failure") };
        assert!(why.contains("Smith") && why.contains("Warden"), "{why}");
        assert!(matches!(run_step(&mut runner, &mut cmds, &PlayStep::GotoAgent("warden".into()), &cx), Progress::Done));
        assert_eq!(cmds, ["goto:4:0:0"], "one block from the agent, on the player's side");
        drop(runner);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn witness_talk_waits_for_the_first_line_and_asks_again_once() {
        let dir = std::env::temp_dir().join(format!("vox-witness-talk-{}", std::process::id()));
        let script = dir.join("a.witness");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&script, "talk Warden\n").unwrap();
        let mut runner = Runner::open(&script, &dir).expect("a runner");
        let agents = [(7, "Warden", [1.0, 0.0, 0.0])];
        let step = PlayStep::Talk("Warden".into());
        let mut cmds = Vec::new();
        let none = Facts { agents: &agents, talkable: &[7], ..Facts::default() };
        let at = |now: f64, f: &Facts, cmds: &mut Vec<String>, runner: &mut Runner| {
            let cx = Ctx { now, line: 1, facts: f, block_m: BLOCK_M, portals: &[], drops: &[] };
            run_step(runner, cmds, &step, &cx)
        };
        // asked at once, then the step waits: the world's answer may be late, not dropped
        assert!(matches!(at(0.0, &none, &mut cmds, &mut runner), Progress::Pending));
        assert_eq!(cmds, ["talk:7"]);
        assert!(matches!(at(TALK_RETRY_S - 0.1, &none, &mut cmds, &mut runner), Progress::Pending));
        assert_eq!(cmds.len(), 1, "not asked again before the retry time");
        // no line in time: asked once more, and only once
        assert!(matches!(at(TALK_RETRY_S, &none, &mut cmds, &mut runner), Progress::Pending));
        assert!(matches!(at(TALK_RETRY_S + 1.0, &none, &mut cmds, &mut runner), Progress::Pending));
        assert_eq!(cmds, ["talk:7", "talk:7"]);
        // a line from another agent does not end it; one from the Warden does
        let other = Facts { dialogue: Some((9, "Hi")), ..none };
        assert!(matches!(at(TALK_RETRY_S + 2.0, &other, &mut cmds, &mut runner), Progress::Pending));
        let open = Facts { dialogue: Some((7, "The Crypt's lord keeps a Heart")), ..none };
        assert!(matches!(at(TALK_RETRY_S + 3.0, &open, &mut cmds, &mut runner), Progress::Done));
        // and with no line ever, it fails with the name
        runner.advance();
        cmds.clear();
        assert!(matches!(at(100.0, &none, &mut cmds, &mut runner), Progress::Pending));
        let Progress::Failed(why) = at(100.0 + TALK_WAIT_S, &none, &mut cmds, &mut runner) else { panic!("no line is a failure") };
        assert!(why.contains("Warden"), "{why}");
        drop(runner);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn witness_talk_with_a_dialogue_already_open_with_that_agent_does_not_wait() {
        let dir = std::env::temp_dir().join(format!("vox-witness-talk-open-{}", std::process::id()));
        let script = dir.join("a.witness");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&script, "talk Warden\n").unwrap();
        let mut runner = Runner::open(&script, &dir).expect("a runner");
        let agents = [(7, "Warden", [1.0, 0.0, 0.0])];
        let f = Facts { agents: &agents, talkable: &[7], dialogue: Some((7, "old line")), ..Facts::default() };
        let mut cmds = Vec::new();
        let cx = Ctx { now: 0.0, line: 1, facts: &f, block_m: BLOCK_M, portals: &[], drops: &[] };
        assert!(matches!(run_step(&mut runner, &mut cmds, &PlayStep::Talk("Warden".into()), &cx), Progress::Done));
        assert_eq!(cmds, ["talk:7"]);
        drop(runner);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
