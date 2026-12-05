//! The witness script: the parser (a pure function from the text of a `.witness` script to the steps,
//! one per line, with no engine and no I/O) and the runner that takes those steps through the game
//! (`run`, a Bevy system; its log and exit code are the run's record).
//!
//! The grammar is section 5 of docs/design/witness.md. Numbers are blocks; seconds are real time.
//! A `#` starts a comment anywhere on a line, so no text argument can contain `#`.

use std::fmt;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bevy::app::AppExit;
use bevy::prelude::{Commands, MessageWriter, Res, ResMut, Resource};
use bevy::ecs::observer::On;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::time::{Real, Time};
use vox_world::client::WorldClient;

/// The most steps a script may have. A longer script is refused, not run.
pub const MAX_STEPS: usize = 1000;
/// The longest line, in bytes, counted before its comment is cut.
pub const MAX_LINE_BYTES: usize = 512;
/// The most lines a script may have, comments and blank lines included.
pub const MAX_LINES: usize = 10_000;
/// The longest a `shot` name may be: it becomes a file name.
pub const MAX_SHOT_NAME: usize = 64;
/// The longest a `wait` or an `until` may run, in seconds.
pub const MAX_WAIT_S: f32 = 600.0;
/// The longest a `walk` may push the stick, in seconds (section 5).
pub const MAX_WALK_S: f32 = 30.0;

/// The direction of a `walk`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Forward,
    Back,
    Left,
    Right,
}

/// The side of the world an `edge` line asks the crossing at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSide {
    East,
    West,
    South,
    North,
    Down,
}

/// What a condition checks. The names are the control page's state (`commands.rs:136-180`).
#[derive(Debug, Clone, PartialEq)]
pub enum CondKind {
    /// `ready` is true.
    Ready,
    /// `travelling` is true.
    Travelling,
    /// The `status` field starts with this text.
    Status(String),
    /// The `world` field contains this text.
    World(String),
    /// The world's address (`url`) contains this text. Not a sign of arrival (section 5).
    Url(String),
    /// `pos` is within `r` blocks of the point.
    Near { x: f32, y: f32, z: f32, r: f32 },
}

/// A condition, possibly negated by a leading `not`.
#[derive(Debug, Clone, PartialEq)]
pub struct Cond {
    pub negated: bool,
    pub kind: CondKind,
}

/// One command of a script.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `goto x y z`: teleport.
    Goto { x: f32, y: f32, z: f32 },
    /// `land x y z`: teleport, wait for the ground under the target to stream in, then teleport again.
    Land { x: f32, y: f32, z: f32 },
    /// `look yaw pitch`: turn, in degrees.
    Look { yaw: f32, pitch: f32 },
    /// `wait s`: wait `secs` seconds.
    Wait { secs: f32 },
    /// `walk forward|back|left|right s`: push the stick for `secs` seconds.
    Walk { dir: Dir, secs: f32 },
    /// `through name`: go through the portal `name` of this world.
    Through { portal: String },
    /// `edge east|west|south|north|down`: ask the crossing at this edge.
    Edge { side: EdgeSide },
    /// `until <condition> s`: wait up to `secs` for the condition.
    Until { cond: Cond, secs: f32 },
    /// `expect <condition>`: check now.
    Expect { cond: Cond },
    /// `shot name`: save `<out>/<name>.png`.
    Shot { name: String },
    /// `fail text`: stop with exit code 1.
    Fail { text: String },
}

/// A parsed script: each step with the line it came from (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub steps: Vec<(usize, Step)>,
}

/// A script that does not parse: the line (1-based) and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Parse a whole script. Blank lines and comments are skipped; every other line is one command.
pub fn parse(text: &str) -> Result<Script, ParseError> {
    let mut steps = Vec::new();
    // `lines` also strips a `\r` from Windows line endings.
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        if line > MAX_LINES {
            return Err(ParseError { line, message: format!("the script is longer than {MAX_LINES} lines") });
        }
        if raw.len() > MAX_LINE_BYTES {
            return Err(ParseError {
                line,
                message: format!("line is {} bytes; the limit is {MAX_LINE_BYTES}", raw.len()),
            });
        }
        let body = match raw.find('#') {
            Some(at) => &raw[..at],
            None => raw,
        }
        .trim();
        if body.is_empty() {
            continue;
        }
        let step = parse_step(body).map_err(|message| ParseError { line, message })?;
        if steps.len() == MAX_STEPS {
            return Err(ParseError {
                line,
                message: format!("too many steps: a script has at most {MAX_STEPS}"),
            });
        }
        steps.push((line, step));
    }
    Ok(Script { steps })
}

/// One command, already trimmed and without its comment.
fn parse_step(body: &str) -> Result<Step, String> {
    let (cmd, args) = split_word(body);
    match cmd {
        "goto" => {
            let [x, y, z] = numbers::<3>(cmd, args)?;
            Ok(Step::Goto { x, y, z })
        }
        "land" => {
            let [x, y, z] = numbers::<3>(cmd, args)?;
            Ok(Step::Land { x, y, z })
        }
        "look" => {
            let [yaw, pitch] = numbers::<2>(cmd, args)?;
            Ok(Step::Look { yaw, pitch })
        }
        "wait" => {
            let word = single(cmd, args, "a time in seconds")?;
            Ok(Step::Wait {
                secs: seconds(cmd, word, MAX_WAIT_S)?,
            })
        }
        "walk" => {
            let (dir_word, rest) = split_word(args);
            let dir = match dir_word {
                "forward" => Dir::Forward,
                "back" => Dir::Back,
                "left" => Dir::Left,
                "right" => Dir::Right,
                "" => {
                    return Err(
                        "missing argument: `walk` needs forward, back, left or right".into(),
                    );
                }
                other => {
                    return Err(format!(
                        "unknown direction `{other}`: `walk` takes forward, back, left or right"
                    ));
                }
            };
            let word = single(cmd, rest, "a time in seconds")?;
            Ok(Step::Walk {
                dir,
                secs: seconds(cmd, word, MAX_WALK_S)?,
            })
        }
        "through" => {
            let portal = single(cmd, args, "a portal name")?;
            Ok(Step::Through {
                portal: portal.to_string(),
            })
        }
        "edge" => {
            let word = single(cmd, args, "a side: east, west, south, north or down")?;
            let side = match word {
                "east" => EdgeSide::East,
                "west" => EdgeSide::West,
                "south" => EdgeSide::South,
                "north" => EdgeSide::North,
                "down" => EdgeSide::Down,
                other => {
                    return Err(format!(
                        "unknown side `{other}`: `edge` takes east, west, south, north or down"
                    ));
                }
            };
            Ok(Step::Edge { side })
        }
        "until" => {
            // The time limit is the last word; the condition is everything before it, so a
            // condition's text may have spaces (`until world atlas-home 120`).
            let Some((cond_text, time_word)) = args.rsplit_once(char::is_whitespace) else {
                return Err("missing time limit: `until` needs a condition and a time, as in `until ready 30`".into());
            };
            if time_word.parse::<f32>().is_err() {
                return Err(format!(
                    "missing time limit: `until` ends with seconds, as in `until ready 30`; got `{time_word}`"
                ));
            }
            let secs = seconds(cmd, time_word, MAX_WAIT_S)?;
            let cond = parse_cond(cond_text.trim())?;
            Ok(Step::Until { cond, secs })
        }
        "expect" => Ok(Step::Expect {
            cond: parse_cond(args)?,
        }),
        "shot" => {
            let name = single(cmd, args, "a name")?;
            // The name becomes a file name in the output folder, so no path parts.
            if name.len() > MAX_SHOT_NAME
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!(
                    "shot name `{name}` may use only letters, digits, `-` and `_`, at most {MAX_SHOT_NAME} of them"
                ));
            }
            Ok(Step::Shot {
                name: name.to_string(),
            })
        }
        "fail" => {
            if args.is_empty() {
                return Err("missing argument: `fail` needs a text".into());
            }
            Ok(Step::Fail {
                text: args.to_string(),
            })
        }
        "" => Err("missing command".into()),
        other => Err(format!("unknown command `{other}`")),
    }
}

/// A condition: an optional `not`, then the check (`ready`, `status <text>`, `near x y z r`, ...).
fn parse_cond(text: &str) -> Result<Cond, String> {
    let (first, rest) = split_word(text);
    let (negated, name, rest) = if first == "not" {
        let (name, rest) = split_word(rest);
        (true, name, rest)
    } else {
        (false, first, rest)
    };
    let kind = match name {
        "ready" => {
            no_args(name, rest)?;
            CondKind::Ready
        }
        "travelling" => {
            no_args(name, rest)?;
            CondKind::Travelling
        }
        "status" => CondKind::Status(text_arg(name, rest)?),
        "world" => CondKind::World(text_arg(name, rest)?),
        "url" => CondKind::Url(text_arg(name, rest)?),
        "near" => {
            let [x, y, z, r] = numbers::<4>(name, rest)?;
            if r < 0.0 {
                return Err(format!("`near` radius must be 0 or more: `{r}`"));
            }
            CondKind::Near { x, y, z, r }
        }
        "" => return Err(
            "missing condition: expected `ready`, `travelling`, `status`, `world`, `url` or `near`"
                .into(),
        ),
        other => return Err(format!("unknown condition `{other}`")),
    };
    Ok(Cond { negated, kind })
}

/// The first word and the rest of the line, both trimmed.
fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.find(char::is_whitespace) {
        Some(at) => (&text[..at], text[at..].trim()),
        None => (text, ""),
    }
}

/// Exactly one word, for a command that takes one.
fn single<'a>(cmd: &str, args: &'a str, what: &str) -> Result<&'a str, String> {
    let mut words = args.split_whitespace();
    match (words.next(), words.next()) {
        (None, _) => Err(format!("missing argument: `{cmd}` needs {what}")),
        (Some(word), None) => Ok(word),
        (Some(_), Some(extra)) => Err(format!(
            "unexpected argument `{extra}`: `{cmd}` takes {what}"
        )),
    }
}

/// Exactly `N` finite numbers.
fn numbers<const N: usize>(cmd: &str, args: &str) -> Result<[f32; N], String> {
    let words: Vec<&str> = args.split_whitespace().collect();
    if words.len() < N {
        return Err(format!(
            "missing argument: `{cmd}` needs {N} numbers, got {}",
            words.len()
        ));
    }
    if words.len() > N {
        return Err(format!(
            "unexpected argument `{}`: `{cmd}` takes {N} numbers",
            words[N]
        ));
    }
    let mut out = [0.0; N];
    for (slot, word) in out.iter_mut().zip(words) {
        *slot = number(word)?;
    }
    Ok(out)
}

/// One finite number. `nan` and `inf` parse as floats, so they are refused here.
fn number(word: &str) -> Result<f32, String> {
    let value: f32 = word
        .parse()
        .map_err(|_| format!("not a number: `{word}`"))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("not a finite number: `{word}`"))
    }
}

/// A time in seconds, above zero and at most `max`.
fn seconds(cmd: &str, word: &str, max: f32) -> Result<f32, String> {
    let value = number(word)?;
    if value > 0.0 && value <= max {
        Ok(value)
    } else {
        Err(format!(
            "`{cmd}` time must be above 0 and at most {max} s: `{word}`"
        ))
    }
}

fn no_args(cmd: &str, rest: &str) -> Result<(), String> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err(format!("unexpected argument `{rest}`: `{cmd}` takes none"))
    }
}

/// The rest of the line as a text, kept as written.
fn text_arg(cmd: &str, rest: &str) -> Result<String, String> {
    if rest.is_empty() {
        Err(format!("missing argument: `{cmd}` needs a text"))
    } else {
        Ok(rest.to_string())
    }
}

/// The most bytes a script file may have. Read one byte past it, so a longer file is refused.
pub const MAX_SCRIPT_BYTES: u64 = 1024 * 1024;
/// The log's file name in the output folder.
pub const LOG_FILE: &str = "witness.log";
/// How long an `edge` waits for the client to be ready and not travelling before it fails, in seconds.
pub const EDGE_WAIT_S: f64 = 30.0;
/// How long after its ask an `edge` may ask again, in seconds. The client does not say whether an
/// ask was refused (`WorldClient::through` keeps its pending ask private), so a second ask waits
/// out a round trip with a margin: a second ask while one is open would start a trip to no url.
pub const EDGE_ASK_S: f64 = 10.0;
/// How long a `shot` waits for its picture to be written, in seconds.
pub const SHOT_WAIT_S: f64 = 15.0;
/// How long a `land` waits for the ground under its target to stream in, in seconds.
pub const LAND_WAIT_S: f64 = 30.0;

/// What a `land` does after its first teleport: the view streams the chunks around the body, so the
/// body must not stand (and fall) until they are in. The second teleport puts it back on loaded ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandSettle {
    /// the ground is not in yet, the time is not up, and the body is still where it landed: keep waiting
    Wait,
    /// the step ends. `teleport`: teleport again; `warn`: the time was up, so log a WARN first.
    Settled { teleport: bool, warn: bool },
}

/// The `land` decision, from whether the ground under the target is loaded, how long the step has waited
/// (seconds), and whether the body is still in the world it landed in and not on a trip. If it is not
/// (the world changed, or a crossing began), the step ends at once and the body is not set down again:
/// the client is doing its own arrival then. Loaded wins over the time, so a land that arrives on the
/// last frame passes without a WARN.
pub fn land_settle(loaded: bool, elapsed: f64, still_there: bool) -> LandSettle {
    if !still_there {
        LandSettle::Settled { teleport: false, warn: false }
    } else if loaded {
        LandSettle::Settled { teleport: true, warn: false }
    } else if elapsed >= LAND_WAIT_S {
        LandSettle::Settled { teleport: true, warn: true }
    } else {
        LandSettle::Wait
    }
}

/// Whether the view holds the ground under a `goto` to `target`: a chunk with blocks in the target's
/// column, at the target's chunk or below it, down to the world's floor. The server sends no chunk of
/// air (a chunk above the ground is absent, not empty), so the target's own chunk may never arrive;
/// the first chunk with blocks is taken as the ground. The view streams the nearest chunks first, so
/// the ground under the stand comes before what lies below it.
pub fn ground_loaded(view: &vox_core::World, target: [f32; 3]) -> bool {
    let cell = target.map(|v| v.floor() as i32);
    let column = vox_core::ChunkKey::of(cell).0;
    let floor = vox_core::ChunkKey::of(view.bounds.lo).0[1];
    (floor..=column[1]).rev().any(|y| view.chunk(vox_core::ChunkKey([column[0], y, column[2]])).is_some_and(|ch| !ch.is_empty()))
}

/// What the runner reads from the client on one frame: the state `commands.rs` shows on the control
/// page (`ready`, `travelling`, `status`, `world`, `url`, `pos`).
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    pub ready: bool,
    pub travelling: bool,
    pub status: &'a str,
    pub world: &'a str,
    pub url: &'a str,
    pub pos: [f32; 3],
}

/// Whether a condition holds on these facts now (a leading `not` negates it).
pub fn holds(cond: &Cond, f: &Facts) -> bool {
    let value = match &cond.kind {
        CondKind::Ready => f.ready,
        CondKind::Travelling => f.travelling,
        // `status` is a prefix, as the control page's text is (`In <world>`, `Can't reach the world: ...`)
        CondKind::Status(text) => f.status.starts_with(text.as_str()),
        CondKind::World(text) => f.world.contains(text.as_str()),
        CondKind::Url(text) => f.url.contains(text.as_str()),
        CondKind::Near { x, y, z, r } => {
            let d = [f.pos[0] - *x, f.pos[1] - *y, f.pos[2] - *z];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r
        }
    };
    value != cond.negated
}

/// A condition as the script wrote it, for the log.
pub fn describe_cond(cond: &Cond) -> String {
    let neg = if cond.negated { "not " } else { "" };
    let text = match &cond.kind {
        CondKind::Ready => "ready".to_string(),
        CondKind::Travelling => "travelling".to_string(),
        CondKind::Status(t) => format!("status {t}"),
        CondKind::World(t) => format!("world {t}"),
        CondKind::Url(t) => format!("url {t}"),
        CondKind::Near { x, y, z, r } => format!("near {x} {y} {z} {r}"),
    };
    format!("{neg}{text}")
}

/// A step as the script wrote it, for the log.
pub fn describe(step: &Step) -> String {
    match step {
        Step::Goto { x, y, z } => format!("goto {x} {y} {z}"),
        Step::Land { x, y, z } => format!("land {x} {y} {z}"),
        Step::Look { yaw, pitch } => format!("look {yaw} {pitch}"),
        Step::Wait { secs } => format!("wait {secs}"),
        Step::Walk { dir, secs } => format!("walk {} {secs}", dir_word(*dir)),
        Step::Through { portal } => format!("through {portal}"),
        Step::Edge { side } => format!("edge {}", side_word(*side)),
        Step::Until { cond, secs } => format!("until {} {secs}", describe_cond(cond)),
        Step::Expect { cond } => format!("expect {}", describe_cond(cond)),
        Step::Shot { name } => format!("shot {name}"),
        Step::Fail { text } => format!("fail {text}"),
    }
}

fn dir_word(dir: Dir) -> &'static str {
    match dir {
        Dir::Forward => "forward",
        Dir::Back => "back",
        Dir::Left => "left",
        Dir::Right => "right",
    }
}

fn side_word(side: EdgeSide) -> &'static str {
    match side {
        EdgeSide::East => "east",
        EdgeSide::West => "west",
        EdgeSide::South => "south",
        EdgeSide::North => "north",
        EdgeSide::Down => "down",
    }
}

/// The control page's `world:goto:x:y:z` (`commands.rs`), as the runner pushes it.
pub fn goto_command(x: f32, y: f32, z: f32) -> String {
    format!("goto:{x}:{y}:{z}")
}

/// The control page's `world:look:yaw:pitch`, in degrees.
pub fn look_command(yaw: f32, pitch: f32) -> String {
    format!("look:{yaw}:{pitch}")
}

/// The control page's `world:walk:x:y:seconds`: `x` is right, `y` forward (`commands.rs`).
pub fn walk_command(dir: Dir, secs: f32) -> String {
    let (x, y) = match dir {
        Dir::Forward => (0.0, 1.0),
        Dir::Back => (0.0, -1.0),
        Dir::Left => (-1.0, 0.0),
        Dir::Right => (1.0, 0.0),
    };
    format!("walk:{x}:{y}:{secs}")
}

/// The control page's `world:portal:<name>`.
pub fn portal_command(portal: &str) -> String {
    format!("portal:{portal}")
}

/// The warning for a `through` with no `goto` or `walk` before it in this world: the crossing then
/// starts from wherever the character stands, which is seldom the doorway the script means.
pub fn through_warning(moved_in_world: bool) -> Option<&'static str> {
    (!moved_in_world).then_some("through with no goto or walk before it in this world: the crossing starts where you stand")
}

/// Whether an `edge` may ask now: no ask is open, or the last one is older than `EDGE_ASK_S`.
pub fn edge_may_ask(asked_at: Option<f64>, now: f64) -> bool {
    asked_at.is_none_or(|t| now - t >= EDGE_ASK_S)
}

/// One line of the log for a step: its time, line, the step, the state it saw, and the result.
pub fn step_line(elapsed: f64, line: usize, step: &str, f: &Facts, result: &str) -> String {
    format!(
        "{elapsed:9.2}s line {line:>5}  {step}  | world {:?} url {:?} pos {:.2} {:.2} {:.2} | {result}",
        f.world, f.url, f.pos[0], f.pos[1], f.pos[2]
    )
}

/// One line of the log that is not a step: a warning, the start, or the end.
pub fn event_line(elapsed: f64, text: &str) -> String {
    format!("{elapsed:9.2}s {text}")
}

/// How the run ended: every check held, a check failed, or the run could not start (a script that
/// does not read or parse, or a sign-in that failed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Held,
    Failed(String),
    Error(String),
}

/// The process exit code for a verdict: 0 held, 1 an `expect` or `until` failed (or the app ended
/// before the script did), 2 the run could not start (section 5). A client that never connects fails
/// its first `until ready` with 1.
pub fn exit_code(v: &Verdict) -> u8 {
    match v {
        Verdict::Held => 0,
        Verdict::Failed(_) => 1,
        Verdict::Error(_) => 2,
    }
}

/// The size check on a script's bytes, before it is read as text.
pub fn check_size(len: u64) -> Result<(), String> {
    if len > MAX_SCRIPT_BYTES {
        Err(format!("the script is {len} bytes; the limit is {MAX_SCRIPT_BYTES}"))
    } else {
        Ok(())
    }
}

/// A script from its bytes: the size cap, UTF-8, then the parser (its errors name the line).
pub fn script_from_bytes(bytes: &[u8]) -> Result<Script, String> {
    check_size(bytes.len() as u64)?;
    let text = std::str::from_utf8(bytes).map_err(|_| "the script is not UTF-8 text".to_string())?;
    parse(text).map_err(|e| e.to_string())
}

fn read_script(path: &Path) -> Result<Script, String> {
    let file = File::open(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    // one byte past the cap, so a file over it is seen as over it
    file.take(MAX_SCRIPT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    script_from_bytes(&bytes)
}

/// What one frame decided about the current step.
enum Progress {
    /// the step is over; the next one starts on the next frame
    Done,
    /// the step waits (a wait, an until, a picture being written)
    Pending,
    /// the step failed: the run stops with exit code 1
    Failed(String),
}

/// The run's end, shared with `main`: once the app has ended, the runner (a resource in it) is gone, so
/// the process reads its exit code here. `own` is true when the runner's script ended the run, and false
/// when the app ended first (its verdict is then a failure, `Runner`'s `Drop`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub verdict: Verdict,
    pub own: bool,
}

/// The shared slot for a run's `Ended`. The first end is kept.
#[derive(Debug, Clone, Default)]
pub struct Outcome(Arc<Mutex<Option<Ended>>>);

impl Outcome {
    /// The run's end, once it has one.
    pub fn ended(&self) -> Option<Ended> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The run's verdict, once it has one.
    pub fn verdict(&self) -> Option<Verdict> {
        self.ended().map(|e| e.verdict)
    }

    /// Whether the runner's own script ended the run (not an app exit it did not expect).
    pub fn own(&self) -> bool {
        self.ended().is_some_and(|e| e.own)
    }

    fn set(&self, verdict: Verdict, own: bool) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(Ended { verdict, own });
        }
    }
}

/// The runner: the script's steps, taken one at a time, and the log they are written to.
#[derive(Resource)]
pub struct Runner {
    script: Script,
    source: String,
    out: PathBuf,
    log: Option<File>,
    /// the run's end, shared with `main` (`Outcome`)
    outcome: Outcome,
    /// the last frame's time, for the line an early end writes in `Drop`
    last_now: f64,
    /// the index of the current step
    at: usize,
    /// the current step has started (its deadline is set)
    started: bool,
    /// real seconds (`Time<Real>`) when the current wait, until or picture gives up
    deadline: f64,
    /// a goto or walk has run in the world the client is in now
    moved: bool,
    last_world: String,
    /// the world a `land` started in: its wait ends if the client is in another one
    land_world: String,
    /// when the last `edge` asked, until the client starts a trip (`travelling`) or the wait is over
    edge_asked: Option<f64>,
    /// the picture of the current `shot`: whether it is written, and its file
    picture: Option<(Arc<AtomicBool>, PathBuf)>,
}

impl Runner {
    /// Makes the output folder, opens `witness.log` in it, and reads the script. A script that does not
    /// read or parse is logged there too, and its error (naming the line) is returned.
    pub fn open(script_path: &Path, out: &Path) -> Result<Runner, String> {
        std::fs::create_dir_all(out).map_err(|e| format!("can't make {}: {e}", out.display()))?;
        let log_path = out.join(LOG_FILE);
        let mut log = File::create(&log_path).map_err(|e| format!("can't write {}: {e}", log_path.display()))?;
        let source = script_path.display().to_string();
        let script = match read_script(script_path) {
            Ok(script) => script,
            Err(why) => {
                let _ = writeln!(log, "{}", event_line(0.0, &format!("script error in {source}: {why}")));
                return Err(format!("{source}: {why}"));
            }
        };
        let _ = writeln!(
            log,
            "{}",
            event_line(0.0, &format!("witness run: {source}, {} steps, pictures to {}", script.steps.len(), out.display()))
        );
        Ok(Runner {
            script,
            source,
            out: out.to_path_buf(),
            log: Some(log),
            at: 0,
            started: false,
            deadline: 0.0,
            moved: false,
            last_world: String::new(),
            land_world: String::new(),
            edge_asked: None,
            picture: None,
            outcome: Outcome::default(),
            last_now: 0.0,
        })
    }

    /// The shared end of this run, to read after the app has ended (`main`'s exit code).
    pub fn outcome(&self) -> Outcome {
        self.outcome.clone()
    }

    /// Whether the run has its end (its verdict is set).
    fn ended(&self) -> bool {
        self.outcome.verdict().is_some()
    }

    /// Witness sign-in failed: the log says why and the run ends with exit code 2 (the caller exits).
    pub fn refuse(&mut self, why: &str) {
        self.write(&event_line(self.last_now, &format!("sign-in failed: {why}: exit 2")));
        self.outcome.set(Verdict::Error(why.to_string()), true);
    }

    /// One line to the log, flushed at once so it survives the exit; also to `vox.log`.
    fn write(&mut self, text: &str) {
        vox_world::note!("[witness] {text}");
        if let Some(log) = self.log.as_mut() {
            let _ = writeln!(log, "{text}");
            let _ = log.flush();
        }
    }

    fn begin(&mut self, now: f64, secs: f64) {
        self.started = true;
        self.deadline = now + secs;
    }

    fn advance(&mut self) {
        self.at += 1;
        self.started = false;
        self.picture = None;
    }

    fn finish(&mut self, verdict: Verdict, now: f64, text: &str, exit: &mut MessageWriter<AppExit>) {
        self.write(&event_line(now, text));
        exit.write(AppExit::from_code(exit_code(&verdict)));
        self.outcome.set(verdict, true);
    }
}

impl Drop for Runner {
    /// The app ended before the script did (a closed window, an exit from another system): the log says
    /// where the script was, and the run fails, so its exit code is never a pass for a script that did not
    /// finish. Runs when `main` drops the app, after `app.run()` has returned.
    fn drop(&mut self) {
        if self.ended() {
            return;
        }
        let line = self.script.steps.get(self.at).map_or(0, |(line, _)| *line);
        self.write(&event_line(self.last_now, &format!("ended early: the app exited before the script finished, at line {line}: exit 1")));
        self.outcome.set(Verdict::Failed(format!("ended early at line {line}")), false);
    }
}

/// The runner's system: one step per frame. It runs after the client has received its messages and
/// before `controls`, so the `world:` commands it pushes run in the same frame, and the next step
/// sees their effect.
pub fn run(
    time: Res<Time<Real>>,
    mut runner: ResMut<Runner>,
    mut w: ResMut<WorldClient>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if runner.ended() {
        return;
    }
    let now = time.elapsed_secs_f64();
    runner.last_now = now;
    let travelling = w.travelling();
    // a trip started: the crossing was answered, so the next ask may go out at once
    if travelling {
        runner.edge_asked = None;
    }
    let world = w.world.clone();
    if world != runner.last_world {
        runner.last_world = world.clone();
        runner.moved = false;
    }
    let status = w.status.clone();
    let url = w.url.clone().unwrap_or_default();
    let pos = w.body.pos;
    // read before this frame's commands run: a `goto` or `through` logs the state from before it
    let facts = Facts {
        ready: w.ready,
        travelling,
        status: &status,
        world: &world,
        url: &url,
        pos,
    };
    let Some((line, step)) = runner.script.steps.get(runner.at).cloned() else {
        let n = runner.script.steps.len();
        let source = runner.source.clone();
        runner.finish(Verdict::Held, now, &format!("all {n} steps held in {source}: exit 0"), &mut exit);
        return;
    };

    let progress = match &step {
        Step::Goto { x, y, z } => {
            w.cmds.push(goto_command(*x, *y, *z));
            runner.moved = true;
            Progress::Done
        }
        Step::Land { x, y, z } => {
            if !runner.started {
                w.cmds.push(goto_command(*x, *y, *z));
                runner.moved = true;
                runner.land_world = world.clone();
                runner.begin(now, LAND_WAIT_S);
                Progress::Pending
            } else {
                // the wait began `LAND_WAIT_S` before the deadline (`begin`)
                let elapsed = now - (runner.deadline - LAND_WAIT_S);
                let still_there = world == runner.land_world && !travelling;
                let loaded = ground_loaded(&w.view.confirmed, [*x, *y, *z]);
                match land_settle(loaded, elapsed, still_there) {
                    LandSettle::Wait => Progress::Pending,
                    LandSettle::Settled { teleport, warn } => {
                        if warn {
                            runner.write(&event_line(now, &format!("WARN line {line}: the ground at {x} {y} {z} did not load in {LAND_WAIT_S} s; going on")));
                        }
                        if teleport {
                            w.cmds.push(goto_command(*x, *y, *z));
                        } else {
                            runner.write(&event_line(now, &format!("line {line}: the world changed or a crossing began; the body is not set down again")));
                        }
                        Progress::Done
                    }
                }
            }
        }
        Step::Look { yaw, pitch } => {
            w.cmds.push(look_command(*yaw, *pitch));
            Progress::Done
        }
        Step::Walk { dir, secs } => {
            if !runner.started {
                w.cmds.push(walk_command(*dir, *secs));
                runner.moved = true;
                runner.begin(now, f64::from(*secs));
            }
            if now >= runner.deadline { Progress::Done } else { Progress::Pending }
        }
        Step::Wait { secs } => {
            if !runner.started {
                runner.begin(now, f64::from(*secs));
            }
            if now >= runner.deadline { Progress::Done } else { Progress::Pending }
        }
        Step::Through { portal } => {
            if let Some(why) = through_warning(runner.moved) {
                runner.write(&event_line(now, &format!("WARN line {line}: {why}")));
            }
            w.cmds.push(portal_command(portal));
            Progress::Done
        }
        Step::Edge { side } => {
            if !runner.started {
                runner.begin(now, EDGE_WAIT_S);
            }
            // the same guard as `WorldClient::edge_check`: asking while not ready, or while a trip is
            // on, would start a trip to no url
            // an ask the client already has open (its own edge check) is waited out, not counted as ours
            if w.ready && !travelling && !w.ask_open() && edge_may_ask(runner.edge_asked, now) {
                let arrival = w.arrival(pos, 0.0);
                w.through(&format!("edge:{}", side_word(*side)), 1.0, "", arrival);
                // `through` returns quietly when it sends nothing, so the step checks that the ask is open
                if w.ask_open() {
                    runner.edge_asked = Some(now);
                    Progress::Done
                } else {
                    Progress::Pending
                }
            } else if now >= runner.deadline {
                Progress::Failed(format!("not asked: the client was not ready and free to ask within {EDGE_WAIT_S} s"))
            } else {
                Progress::Pending
            }
        }
        Step::Until { cond, secs } => {
            if !runner.started {
                runner.begin(now, f64::from(*secs));
            }
            if holds(cond, &facts) {
                Progress::Done
            } else if now >= runner.deadline {
                Progress::Failed(format!("timed out after {secs} s: {}", describe_cond(cond)))
            } else {
                Progress::Pending
            }
        }
        Step::Expect { cond } => {
            if holds(cond, &facts) {
                Progress::Done
            } else {
                Progress::Failed(format!("not true now: {}", describe_cond(cond)))
            }
        }
        Step::Shot { name } => {
            if !runner.started {
                let path = runner.out.join(format!("{name}.png"));
                // a picture an earlier run left here must not pass for this one
                let _ = std::fs::remove_file(&path);
                let written = Arc::new(AtomicBool::new(false));
                let flag = Arc::clone(&written);
                // as the screenshot mode does (`lib.rs`, `save_to_disk`), and then the flag says it is written
                let mut save = save_to_disk(path.clone());
                commands.spawn(Screenshot::primary_window()).observe(move |captured: On<ScreenshotCaptured>| {
                    save(captured);
                    flag.store(true, Ordering::SeqCst);
                });
                runner.begin(now, SHOT_WAIT_S);
                runner.picture = Some((written, path));
            }
            match &runner.picture {
                Some((written, path)) if written.load(Ordering::SeqCst) => {
                    if path.is_file() {
                        Progress::Done
                    } else {
                        Progress::Failed(format!("no picture was written to {}", path.display()))
                    }
                }
                _ if now >= runner.deadline => Progress::Failed(format!("no picture after {SHOT_WAIT_S} s")),
                _ => Progress::Pending,
            }
        }
        Step::Fail { text } => Progress::Failed(text.clone()),
    };

    match progress {
        Progress::Pending => {}
        Progress::Done => {
            runner.write(&step_line(now, line, &describe(&step), &facts, "ok"));
            runner.advance();
        }
        Progress::Failed(why) => {
            runner.write(&step_line(now, line, &describe(&step), &facts, &format!("FAIL: {why}")));
            let text = format!("stopped at line {line}: exit 1");
            runner.finish(Verdict::Failed(why), now, &text, &mut exit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORBIT_FALL: &str = r##"
# Start in orbit. The floor is y -32064 (data/worlds/orbit/world.ron:4-7).
until ready 30
expect not travelling
expect status In
shot orbit-hub
# 2 km above the floor, over the Hub: about 23 s of falling to 120 m/s.
goto 0 -24000 0
look 0 -90
shot falling
# The client asks edge:down by itself near the bottom. While it asks, `ready` stays true and
# `travelling` false (client/mod.rs:1386-1405), so wait for the world to change, then for the arrival.
until world atlas-home 120
until ready 90
expect not travelling
# The bug: the client never connects. status would read "Can't reach the world".
expect status In
shot arrived-over-home
# Land, and stay there.
until near 0 8 0 200 60
expect not travelling
expect status In
shot landed
"##;

    const PORTAL_LOOP: &str = r##"
# Orbit's "home" portal is at (0, 0, -27) and leads to the yard (data/worlds/orbit/world.ron:224-233).
until ready 30
expect not travelling
# Stand in the doorway and let a pose or two reach the server: it works the arrival out from the last
# pose it has, so this crossing is then a player's.
goto 0 0 -27
wait 1
through home
# let the trip start before waiting for it to end
wait 1
until not travelling 60
until ready 60
expect status In
shot just-arrived
# Walk on, away from where you came in. The bug takes you back to orbit.
walk forward 4
shot after-walk
expect not travelling
expect status In
walk forward 4
expect not travelling
expect status In
shot after-second-walk
"##;

    const SMOKE: &str = r##"
until ready 60
expect not travelling
shot orbit-hub
goto 0 0 -27
wait 1
through home
wait 1
until not travelling 60
until ready 60
expect status In
wait 5
shot home-arrival
look 90 -10
wait 2
shot home-east
expect not travelling
"##;

    fn step(line: &str) -> Step {
        parse(line).expect("parses").steps[0].1.clone()
    }

    fn cond(kind: CondKind) -> Cond {
        Cond {
            negated: false,
            kind,
        }
    }

    fn not(kind: CondKind) -> Cond {
        Cond {
            negated: true,
            kind,
        }
    }

    #[test]
    fn every_command_parses() {
        assert_eq!(
            step("goto 1.5 -2 0"),
            Step::Goto {
                x: 1.5,
                y: -2.0,
                z: 0.0
            }
        );
        assert_eq!(
            step("look 90 -10"),
            Step::Look {
                yaw: 90.0,
                pitch: -10.0
            }
        );
        assert_eq!(step("wait 0.5"), Step::Wait { secs: 0.5 });
        assert_eq!(
            step("walk forward 4"),
            Step::Walk {
                dir: Dir::Forward,
                secs: 4.0
            }
        );
        assert_eq!(
            step("walk back 1"),
            Step::Walk {
                dir: Dir::Back,
                secs: 1.0
            }
        );
        assert_eq!(
            step("walk left 2"),
            Step::Walk {
                dir: Dir::Left,
                secs: 2.0
            }
        );
        assert_eq!(
            step("walk right 3"),
            Step::Walk {
                dir: Dir::Right,
                secs: 3.0
            }
        );
        assert_eq!(
            step("through home"),
            Step::Through {
                portal: "home".into()
            }
        );
        assert_eq!(
            step("edge east"),
            Step::Edge {
                side: EdgeSide::East
            }
        );
        assert_eq!(
            step("edge west"),
            Step::Edge {
                side: EdgeSide::West
            }
        );
        assert_eq!(
            step("edge south"),
            Step::Edge {
                side: EdgeSide::South
            }
        );
        assert_eq!(
            step("edge north"),
            Step::Edge {
                side: EdgeSide::North
            }
        );
        assert_eq!(
            step("edge down"),
            Step::Edge {
                side: EdgeSide::Down
            }
        );
        assert_eq!(
            step("shot orbit-hub_2"),
            Step::Shot {
                name: "orbit-hub_2".into()
            }
        );
        assert_eq!(
            step("fail the bug is back"),
            Step::Fail {
                text: "the bug is back".into()
            }
        );
        assert_eq!(
            step("until ready 30"),
            Step::Until {
                cond: cond(CondKind::Ready),
                secs: 30.0
            }
        );
        assert_eq!(
            step("expect ready"),
            Step::Expect {
                cond: cond(CondKind::Ready)
            }
        );
    }

    #[test]
    fn every_condition_parses() {
        assert_eq!(
            step("expect travelling"),
            Step::Expect {
                cond: cond(CondKind::Travelling)
            }
        );
        assert_eq!(
            step("expect status In"),
            Step::Expect {
                cond: cond(CondKind::Status("In".into()))
            }
        );
        assert_eq!(
            step("expect status Can't reach the world: no route"),
            Step::Expect {
                cond: cond(CondKind::Status("Can't reach the world: no route".into()))
            }
        );
        assert_eq!(
            step("expect world atlas-home"),
            Step::Expect {
                cond: cond(CondKind::World("atlas-home".into()))
            }
        );
        assert_eq!(
            step("expect url /w/7781/ws"),
            Step::Expect {
                cond: cond(CondKind::Url("/w/7781/ws".into()))
            }
        );
        assert_eq!(
            step("expect near 0 8 0 200"),
            Step::Expect {
                cond: cond(CondKind::Near {
                    x: 0.0,
                    y: 8.0,
                    z: 0.0,
                    r: 200.0
                })
            }
        );
    }

    #[test]
    fn until_takes_a_condition_with_spaces_and_a_time() {
        assert_eq!(
            step("until world atlas home 120"),
            Step::Until {
                cond: cond(CondKind::World("atlas home".into())),
                secs: 120.0
            }
        );
        assert_eq!(
            step("until near 0 8 0 200 60"),
            Step::Until {
                cond: cond(CondKind::Near {
                    x: 0.0,
                    y: 8.0,
                    z: 0.0,
                    r: 200.0
                }),
                secs: 60.0
            }
        );
    }

    #[test]
    fn not_negates_any_condition() {
        assert_eq!(
            step("expect not travelling"),
            Step::Expect {
                cond: not(CondKind::Travelling)
            }
        );
        assert_eq!(
            step("until not travelling 60"),
            Step::Until {
                cond: not(CondKind::Travelling),
                secs: 60.0
            }
        );
        assert_eq!(
            step("expect not status In"),
            Step::Expect {
                cond: not(CondKind::Status("In".into()))
            }
        );
        assert_eq!(
            step("expect not ready"),
            Step::Expect {
                cond: not(CondKind::Ready)
            }
        );
        // A bare `not` is not a condition, and neither is a second one.
        assert!(parse("expect not").is_err());
        assert!(parse("expect not not ready").is_err());
    }

    #[test]
    fn bad_command_names_its_line() {
        let err = parse("wait 1\njump 2\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("unknown command `jump`"), "{err}");
        assert!(err.to_string().starts_with("line 2: "));
    }

    #[test]
    fn unknown_condition_and_direction_are_errors() {
        assert!(
            parse("expect flying")
                .unwrap_err()
                .message
                .contains("unknown condition `flying`")
        );
        assert!(
            parse("walk up 2")
                .unwrap_err()
                .message
                .contains("unknown direction `up`")
        );
        assert!(
            parse("edge up")
                .unwrap_err()
                .message
                .contains("unknown side `up`")
        );
    }

    #[test]
    fn missing_argument_names_its_line() {
        let err = parse("# ok\n\ngoto 1 2\n").unwrap_err();
        assert_eq!(err.line, 3);
        assert!(err.message.contains("missing argument"), "{err}");

        assert_eq!(parse("shot").unwrap_err().line, 1);
        assert_eq!(parse("expect").unwrap_err().line, 1);
        assert_eq!(parse("through").unwrap_err().line, 1);
        assert_eq!(parse("fail").unwrap_err().line, 1);
        assert_eq!(parse("walk forward").unwrap_err().line, 1);
        assert_eq!(parse("walk").unwrap_err().line, 1);
        assert_eq!(parse("expect status").unwrap_err().line, 1);
        assert_eq!(parse("expect near 1 2 3").unwrap_err().line, 1);
        // `until` with no time limit at the end.
        let err = parse("wait 1\nuntil ready\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("time limit"), "{err}");
        let err = parse("until world atlas-home\n").unwrap_err();
        assert!(err.message.contains("time limit"), "{err}");
        assert!(parse("until 30").is_err());
    }

    #[test]
    fn extra_argument_is_an_error() {
        assert!(
            parse("goto 1 2 3 4")
                .unwrap_err()
                .message
                .contains("unexpected argument `4`")
        );
        assert!(
            parse("shot a b")
                .unwrap_err()
                .message
                .contains("unexpected argument `b`")
        );
        assert!(
            parse("expect ready now")
                .unwrap_err()
                .message
                .contains("takes none")
        );
    }

    #[test]
    fn non_number_is_an_error_with_its_line() {
        let err = parse("wait 1\nlook up 3\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("not a number: `up`"), "{err}");
        assert_eq!(parse("walk forward four").unwrap_err().line, 1);
        assert_eq!(parse("until ready 3s").unwrap_err().line, 1);
        assert!(parse("expect near 0 0 0 far").is_err());
    }

    #[test]
    fn non_finite_number_is_an_error() {
        for line in [
            "goto 1 nan 3",
            "goto 1 inf 3",
            "goto 1 -inf 3",
            "look 1e39 0",
            "wait 1e39",
            "until ready inf",
        ] {
            assert!(parse(line).is_err(), "{line} should not parse");
        }
        let err = parse("# start\ngoto 1 nan 3\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("not a finite number"), "{err}");
    }

    #[test]
    fn timeouts_are_positive_and_capped() {
        assert!(parse("until ready 0").is_err());
        assert!(parse("until ready -5").is_err());
        assert!(parse("until ready 601").is_err());
        assert!(parse("wait 0").is_err());
        assert!(parse("wait -1").is_err());
        assert_eq!(
            step("until ready 600"),
            Step::Until {
                cond: cond(CondKind::Ready),
                secs: 600.0
            }
        );
        assert!(parse("walk forward 31").is_err());
        assert_eq!(
            step("walk forward 30"),
            Step::Walk {
                dir: Dir::Forward,
                secs: 30.0
            }
        );
    }

    #[test]
    fn near_radius_is_not_negative() {
        assert!(
            parse("expect near 0 0 0 -1")
                .unwrap_err()
                .message
                .contains("radius")
        );
        assert_eq!(
            step("expect near 0 0 0 0"),
            Step::Expect {
                cond: cond(CondKind::Near {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    r: 0.0
                })
            }
        );
    }

    #[test]
    fn shot_name_has_no_path_parts() {
        assert!(
            parse("shot ../escape")
                .unwrap_err()
                .message
                .contains("may use only")
        );
        assert!(parse("shot a.b").is_err());
    }

    #[test]
    fn comments_and_blank_lines_are_skipped() {
        let text = "# a comment\n\n   \n  wait 1  # trailing comment\r\n#only\nfail done\n";
        let script = parse(text).expect("parses");
        assert_eq!(
            script.steps,
            vec![
                (4, Step::Wait { secs: 1.0 }),
                (
                    6,
                    Step::Fail {
                        text: "done".into()
                    }
                )
            ]
        );
        assert!(parse("").unwrap().steps.is_empty());
        assert!(parse("# only a comment").unwrap().steps.is_empty());
    }

    #[test]
    fn too_long_line_is_an_error_with_its_line() {
        // The limit counts the whole line, comment included.
        let fits = format!("wait 1 #{}", "x".repeat(MAX_LINE_BYTES - 8));
        assert_eq!(fits.len(), MAX_LINE_BYTES);
        assert!(parse(&fits).is_ok());

        let too_long = format!("wait 1\nwait 1 #{}", "x".repeat(MAX_LINE_BYTES - 7));
        let err = parse(&too_long).unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("bytes"), "{err}");
    }

    #[test]
    fn step_count_is_capped() {
        let full = "wait 1\n".repeat(MAX_STEPS);
        assert_eq!(parse(&full).unwrap().steps.len(), MAX_STEPS);
        let over = "wait 1\n".repeat(MAX_STEPS + 1);
        let err = parse(&over).unwrap_err();
        assert_eq!(err.line, MAX_STEPS + 1);
        assert!(err.message.contains("too many steps"), "{err}");
    }

    #[test]
    fn orbit_fall_script_parses() {
        let script = parse(ORBIT_FALL).expect("orbit-fall parses");
        assert_eq!(script.steps.len(), 16);
        assert_eq!(
            script.steps[0],
            (
                3,
                Step::Until {
                    cond: cond(CondKind::Ready),
                    secs: 30.0
                }
            )
        );
        assert_eq!(
            script.steps[4],
            (
                8,
                Step::Goto {
                    x: 0.0,
                    y: -24000.0,
                    z: 0.0
                }
            )
        );
        assert_eq!(
            script.steps[12],
            (
                20,
                Step::Until {
                    cond: cond(CondKind::Near {
                        x: 0.0,
                        y: 8.0,
                        z: 0.0,
                        r: 200.0
                    }),
                    secs: 60.0
                }
            )
        );
    }

    #[test]
    fn portal_loop_script_parses() {
        let script = parse(PORTAL_LOOP).expect("portal-loop parses");
        assert_eq!(script.steps.len(), 18);
        assert_eq!(
            script.steps[4],
            (
                9,
                Step::Through {
                    portal: "home".into()
                }
            )
        );
        assert_eq!(
            script.steps[6],
            (
                12,
                Step::Until {
                    cond: not(CondKind::Travelling),
                    secs: 60.0
                }
            )
        );
    }

    #[test]
    fn smoke_script_parses() {
        let script = parse(SMOKE).expect("smoke parses");
        assert_eq!(script.steps.len(), 16);
        assert_eq!(
            script.steps[12],
            (
                14,
                Step::Look {
                    yaw: 90.0,
                    pitch: -10.0
                }
            )
        );
    }
}

#[cfg(test)]
mod runner_tests {
    use super::*;

    fn facts<'a>(status: &'a str, world: &'a str, url: &'a str, pos: [f32; 3]) -> Facts<'a> {
        Facts {
            ready: true,
            travelling: false,
            status,
            world,
            url,
            pos,
        }
    }

    fn cond(negated: bool, kind: CondKind) -> Cond {
        Cond { negated, kind }
    }

    #[test]
    fn witness_runner_holds_each_condition() {
        let f = Facts {
            ready: true,
            travelling: false,
            status: "In Limbo",
            world: "Limbo",
            url: "wss://vox.fail/w/7780/ws",
            pos: [1.0, 2.0, 2.0],
        };
        assert!(holds(&cond(false, CondKind::Ready), &f));
        assert!(!holds(&cond(false, CondKind::Travelling), &f));
        assert!(holds(&cond(false, CondKind::Status("In".into())), &f));
        assert!(holds(&cond(false, CondKind::World("Lim".into())), &f));
        assert!(holds(&cond(false, CondKind::Url("/w/7780".into())), &f));
        // 1, 2, 2 is 3 blocks from the origin
        assert!(holds(&cond(false, CondKind::Near { x: 0.0, y: 0.0, z: 0.0, r: 3.0 }), &f));
        assert!(!holds(&cond(false, CondKind::Near { x: 0.0, y: 0.0, z: 0.0, r: 2.9 }), &f));
    }

    #[test]
    fn witness_runner_not_negates_any_condition() {
        let f = facts("In Limbo", "Limbo", "", [0.0; 3]);
        assert!(!holds(&cond(true, CondKind::Ready), &f));
        assert!(holds(&cond(true, CondKind::Travelling), &f));
        assert!(!holds(&cond(true, CondKind::Status("In".into())), &f));
        assert!(holds(&cond(true, CondKind::Url("/w/".into())), &f));
    }

    #[test]
    fn witness_runner_status_is_a_prefix() {
        // a failed trip reads "Can't reach the world: ..."; `status In` must not hold for it
        let failed = facts("Can't reach the world: refused", "Limbo", "", [0.0; 3]);
        assert!(!holds(&cond(false, CondKind::Status("In".into())), &failed));
        assert!(holds(&cond(false, CondKind::Status("Can't reach".into())), &failed));
        assert!(!holds(&cond(false, CondKind::Status("reach".into())), &failed));
    }

    #[test]
    fn witness_runner_commands_match_the_world() {
        // commands.rs: goto:x:y:z, look:yaw:pitch, walk:x:y:seconds (x right, y forward), portal:<name>
        assert_eq!(goto_command(0.0, -24000.0, 0.5), "goto:0:-24000:0.5");
        assert_eq!(look_command(90.0, -10.0), "look:90:-10");
        assert_eq!(walk_command(Dir::Forward, 4.0), "walk:0:1:4");
        assert_eq!(walk_command(Dir::Back, 1.0), "walk:0:-1:1");
        assert_eq!(walk_command(Dir::Left, 2.0), "walk:-1:0:2");
        assert_eq!(walk_command(Dir::Right, 3.0), "walk:1:0:3");
        assert_eq!(portal_command("home"), "portal:home");
    }

    #[test]
    fn witness_runner_through_warns_without_a_move() {
        assert!(through_warning(false).is_some_and(|w| w.contains("no goto or walk")));
        assert_eq!(through_warning(true), None);
    }

    #[test]
    fn witness_runner_edge_waits_for_its_ask() {
        assert!(edge_may_ask(None, 5.0));
        assert!(!edge_may_ask(Some(5.0), 9.9));
        assert!(edge_may_ask(Some(5.0), 15.0));
    }

    #[test]
    fn witness_runner_exit_codes() {
        assert_eq!(exit_code(&Verdict::Held), 0);
        assert_eq!(exit_code(&Verdict::Failed("timed out after 30 s".into())), 1);
        assert_eq!(exit_code(&Verdict::Error("line 3: unknown command".into())), 2);
        assert!(AppExit::from_code(exit_code(&Verdict::Held)).is_success());
        assert!(AppExit::from_code(exit_code(&Verdict::Failed(String::new()))).is_error());
    }

    #[test]
    fn witness_runner_log_line_format() {
        let f = facts("In Limbo", "Limbo", "wss://vox.fail/w/7780/ws", [1.0, -2.5, 0.126]);
        let line = step_line(12.5, 14, "until ready 30", &f, "ok");
        assert_eq!(
            line,
            "    12.50s line    14  until ready 30  | world \"Limbo\" url \"wss://vox.fail/w/7780/ws\" pos 1.00 -2.50 0.13 | ok"
        );
        let failed = step_line(0.0, 3, "expect status In", &f, "FAIL: not true now: status In");
        assert!(failed.ends_with("| FAIL: not true now: status In"));
        assert_eq!(event_line(1.0, "all 3 steps held: exit 0"), "     1.00s all 3 steps held: exit 0");
    }

    #[test]
    fn witness_runner_describes_steps_and_conditions() {
        let until = Step::Until {
            cond: cond(true, CondKind::Travelling),
            secs: 60.0,
        };
        assert_eq!(describe(&until), "until not travelling 60");
        let world = Step::Until {
            cond: cond(false, CondKind::World("atlas-home".into())),
            secs: 120.0,
        };
        assert_eq!(describe(&world), "until world atlas-home 120");
        assert_eq!(describe(&Step::Walk { dir: Dir::Forward, secs: 4.0 }), "walk forward 4");
        assert_eq!(describe(&Step::Edge { side: EdgeSide::Down }), "edge down");
        assert_eq!(describe(&Step::Shot { name: "landed".into() }), "shot landed");
    }

    #[test]
    fn witness_runner_script_bytes_are_capped_and_parsed() {
        assert!(check_size(MAX_SCRIPT_BYTES).is_ok());
        assert!(check_size(MAX_SCRIPT_BYTES + 1).is_err());
        let script = script_from_bytes(b"ready\n").err();
        assert!(script.is_some(), "a bare condition is not a command");
        let ok = script_from_bytes(b"until ready 30\nexpect not travelling\n").expect("parses");
        assert_eq!(ok.steps.len(), 2);
        // the parser's error names the line, and the bytes give it on
        let bad = script_from_bytes(b"until ready 30\n\nwait x\n").expect_err("a bad number");
        assert!(bad.starts_with("line 3: "), "{bad}");
        assert!(script_from_bytes(&[0xff, 0xfe]).is_err());
    }

    /// A run's end is written to its log and its outcome: an app that ends before the script does fails
    /// the run ("ended early", exit 1), and a sign-in that is refused is exit 2 (the caller exits).
    #[test]
    fn an_end_the_script_did_not_reach_fails_the_run() {
        let dir = std::env::temp_dir().join(format!("witness-ended-{}", std::process::id()));
        let script = dir.join("early.witness");
        std::fs::create_dir_all(&dir).expect("a temp folder");
        std::fs::write(&script, "wait 1\nexpect ready\n").expect("a script");
        let out = dir.join("out");
        let runner = Runner::open(&script, &out).expect("opens");
        let outcome = runner.outcome();
        drop(runner);
        assert_eq!(outcome.verdict(), Some(Verdict::Failed("ended early at line 1".into())));
        assert!(!outcome.own(), "the app ended the run, not the script");
        let log = std::fs::read_to_string(out.join(LOG_FILE)).expect("the log");
        assert!(log.contains("ended early") && log.contains("exit 1"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);

        let dir = std::env::temp_dir().join(format!("witness-refused-{}", std::process::id()));
        let script = dir.join("refused.witness");
        std::fs::create_dir_all(&dir).expect("a temp folder");
        std::fs::write(&script, "expect ready\n").expect("a script");
        let out = dir.join("out");
        let mut runner = Runner::open(&script, &out).expect("opens");
        let outcome = runner.outcome();
        runner.refuse("no token");
        drop(runner);
        assert_eq!(outcome.verdict(), Some(Verdict::Error("no token".into())));
        assert!(outcome.own());
        let log = std::fs::read_to_string(out.join(LOG_FILE)).expect("the log");
        assert!(log.contains("sign-in failed: no token: exit 2"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn land_parses_three_numbers_like_goto() {
        let script = parse("land 1.5 -2 0").expect("parses");
        assert_eq!(script.steps[0].1, Step::Land { x: 1.5, y: -2.0, z: 0.0 });
        assert_eq!(describe(&script.steps[0].1), "land 1.5 -2 0");
        let err = parse("land 1 2").expect_err("two numbers");
        assert!(err.message.contains("`land` needs 3 numbers"), "{err}");
        assert!(parse("land 1 2 3 4").is_err());
        assert!(parse("land 1 nan 3").is_err());
    }

    #[test]
    fn land_waits_for_the_ground_then_settles() {
        // the ground is in, and the body is where it landed: teleport again at once, whatever the time
        assert_eq!(land_settle(true, 0.0, true), LandSettle::Settled { teleport: true, warn: false });
        assert_eq!(land_settle(true, LAND_WAIT_S + 5.0, true), LandSettle::Settled { teleport: true, warn: false });
        // not in yet: wait until the time is up, then teleport again with a WARN
        assert_eq!(land_settle(false, 0.0, true), LandSettle::Wait);
        assert_eq!(land_settle(false, LAND_WAIT_S - 0.01, true), LandSettle::Wait);
        assert_eq!(land_settle(false, LAND_WAIT_S, true), LandSettle::Settled { teleport: true, warn: true });
        // a world change or a crossing ends the wait at once, with no second teleport, loaded or not
        assert_eq!(land_settle(false, 0.0, false), LandSettle::Settled { teleport: false, warn: false });
        assert_eq!(land_settle(true, 0.0, false), LandSettle::Settled { teleport: false, warn: false });
        assert_eq!(land_settle(false, LAND_WAIT_S, false), LandSettle::Settled { teleport: false, warn: false });
    }

    #[test]
    fn land_needs_ground_under_the_target() {
        use vox_core::{CHUNK, World};
        let mut view = World::new(vox_core::Bounds::default(), 2);
        // a stand 30 blocks above a river: its own chunk is air, so it is never sent
        let river = [38.0, 40.0, -496.0];
        assert!(!ground_loaded(&view, river), "nothing loaded");
        // the water's chunk arrives: that is the ground under the stand
        view.set([38, 10, -496], 1);
        assert!(ground_loaded(&view, river));
        // a stand 7 blocks into chunk 44, the ground in chunk 43 (the chunk below)
        let high = [5.5, (CHUNK * 44 + 7) as f32, -3.0];
        assert!(!ground_loaded(&view, high), "another column's blocks do not count");
        view.set([5, CHUNK * 43 + 3, -3], 1);
        assert!(ground_loaded(&view, high));
        // blocks above the stand do not count: a stand in chunk 40 with ground only in chunk 41
        let low = [5.5, (CHUNK * 40 + 2) as f32, -3.0];
        view.set([5, CHUNK * 41 + 1, -3], 1);
        assert!(!ground_loaded(&view, low), "ground above the stand is not under it");
        view.set([5, CHUNK * 39, -3], 1);
        assert!(ground_loaded(&view, low));
    }
}
