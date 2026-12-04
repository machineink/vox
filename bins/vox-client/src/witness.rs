//! The witness script parser: a pure function from the text of a `.witness` script to the steps the
//! runner takes, one per line. No engine and no I/O, so it is tested on its own.
//!
//! The grammar is section 5 of docs/design/witness.md. Numbers are blocks; seconds are real time.
//! A `#` starts a comment anywhere on a line, so no text argument can contain `#`.

use std::fmt;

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
