//! Reports from the site's Report / Suggest form (`POST /api/report`): problems, ideas, new
//! avatars and new props, filed as GitHub issues on the project's repository so people without a
//! GitHub account can tell us things during the closed alpha.
//!
//! Everything in a report comes from a browser and ends up on a public page, so: the kind and
//! the form's fields are from fixed lists, every text is cut to size and loses control and
//! direction-changing characters, and what people wrote goes into the issue inside code fences
//! (no mentions, links or markup of theirs take effect) with `@` in the title defused. The
//! reporter's name and character come from their session, never from the request, and only when
//! they ask for it; no account id or address is ever written. Reports are limited per address,
//! per account and overall, and a field people can't see catches simple bots.

#[allow(unused_imports)]
use super::*;

/// Where reports go: a GitHub repository, by its REST API, with a token that may write issues.
#[derive(Clone)]
pub struct Reports {
    /// a fine-grained token with Issues: read and write on `repo` (never logged)
    pub token: String,
    /// `owner/name`
    pub repo: String,
    /// the API's address (`https://api.github.com`; a test server in tests)
    pub api: String,
}

impl std::fmt::Debug for Reports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reports").field("repo", &self.repo).field("api", &self.api).finish_non_exhaustive()
    }
}

/// The project's own repository.
pub const REPO: &str = "machineink/vox";

impl Reports {
    /// Issues on GitHub itself, in `repo` (the project's own by default).
    pub fn github(token: String, repo: Option<String>) -> Reports {
        Reports { token, repo: repo.unwrap_or_else(|| REPO.into()), api: "https://api.github.com".into() }
    }
}

/// The title, in characters.
pub const TITLE_MAX: usize = 120;
/// The main text, in characters.
pub const DESCRIPTION_MAX: usize = 4000;
/// Each of the kind's own fields, in characters.
pub const FIELD_MAX: usize = 2000;
/// Everything the reporter wrote together, in characters.
pub const TOTAL_MAX: usize = 8000;
/// The page's errors sent with a report, and the length of each.
const ERRORS_MAX: usize = 20;
const ERROR_LEN: usize = 300;

/// What may be reported: its label on GitHub, how it's shown, the heading of its main text, and
/// its own fields (name in the request, heading in the issue).
struct Kind {
    name: &'static str,
    label: &'static str,
    shown: &'static str,
    describe: &'static str,
    fields: &'static [(&'static str, &'static str)],
}

const KINDS: &[Kind] = &[
    Kind {
        name: "bug",
        label: "bug",
        shown: "Bug",
        describe: "What happened",
        fields: &[("steps", "How to make it happen"), ("expected", "What was expected"), ("actual", "What happened instead")],
    },
    Kind { name: "enhancement", label: "enhancement", shown: "Idea", describe: "The idea", fields: &[("why", "What it would let them do")] },
    Kind {
        name: "avatar",
        label: "avatar",
        shown: "New avatar",
        describe: "More about it",
        fields: &[("creature", "Which animal or creature"), ("look", "How it should look")],
    },
    Kind { name: "prop", label: "prop", shown: "New prop", describe: "More about it", fields: &[("what", "What it is"), ("where", "Where it would go")] },
];

/// Every report's label, besides its kind's.
pub const ALPHA_LABEL: &str = "alpha";

/// Where the report was sent from, as the page saw it. All of it is the browser's say-so.
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Context {
    pub page: String,
    pub browser: String,
    pub screen: String,
    pub time: String,
    pub build: Option<String>,
    pub world: Option<String>,
    /// where the player stood, in blocks (from the browser client)
    pub position: Option<Position>,
    pub errors: Vec<String>,
}

/// A point in a world, in blocks.
#[derive(Deserialize, Default, Debug, Clone, Copy)]
pub struct Position {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Furthest a reported position may be from the origin on any axis, in blocks (well past any
/// world: an atlas tile is 1,024 blocks across, a 60 km world 240,000).
const POSITION_MAX: f64 = 10_000_000.0;

impl Position {
    /// As written in an issue, or None when it isn't a believable place (not finite, absurdly far).
    fn text(&self) -> Option<String> {
        let ok = |v: f64| v.is_finite() && v.abs() <= POSITION_MAX;
        (ok(self.x) && ok(self.y) && ok(self.z)).then(|| format!("{:.1}, {:.1}, {:.1} (blocks)", self.x, self.y, self.z))
    }
}

#[derive(Deserialize, Debug)]
pub struct NewReport {
    pub kind: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub include_name: bool,
    #[serde(default)]
    pub context: Context,
    /// the form's hidden field: people leave it empty
    #[serde(default)]
    pub website: String,
    /// a support bundle's id (`support::new_id`), when the player sent one: an id only, the
    /// bundle itself is never in the issue
    #[serde(default)]
    pub support: String,
}

/// Who sent it, as their session says, when they agreed to say.
pub struct Reporter {
    pub name: String,
    pub character: Option<String>,
}

/// A report ready to file.
#[derive(Debug, PartialEq)]
pub struct Issue {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
}

/// `s` without control characters (bar new lines and tabs when `lines`) or the invisible
/// characters that reorder text, trimmed.
pub fn clean(s: &str, lines: bool) -> String {
    // reordering, zero-width and odd line-breaking characters: invisible padding at best
    let bidi = |c: char| {
        matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    let s: String = s
        .replace("\r\n", "\n")
        .chars()
        .filter(|&c| !bidi(c) && (!c.is_control() || (lines && (c == '\n' || c == '\t'))))
        .collect();
    s.trim().to_string()
}

/// At most `n` characters of `s`.
fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `text` in a code fence longer than any run of backticks in it, so nothing in it can close
/// the fence and everything shows as written.
pub fn fenced(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}text\n{text}\n{fence}")
}

/// A title that can't mention anyone: `@` gets a zero-width space after it.
fn defuse(s: &str) -> String {
    s.replace('@', "@\u{200B}")
}

/// Checks a report and writes its issue. `Err` says what's wrong, for the reporter.
pub fn compose(r: &NewReport, who: Option<&Reporter>) -> Result<Issue, String> {
    let kind = KINDS.iter().find(|k| k.name == r.kind).ok_or("say what kind of report it is")?;
    let support = r.support.trim();
    if !support.is_empty() && !super::support::id_ok(support) {
        return Err("the support bundle's id is S- and eight letters or digits".into());
    }
    let title = clean(&r.title, false);
    let description = clean(&r.description, true);
    let (tn, dn) = (title.chars().count(), description.chars().count());
    if !(4..=TITLE_MAX).contains(&tn) {
        return Err(format!("the title is 4 to {TITLE_MAX} characters"));
    }
    if !(4..=DESCRIPTION_MAX).contains(&dn) {
        return Err(format!("the description is 4 to {DESCRIPTION_MAX} characters"));
    }
    let mut total = tn + dn;
    let mut fields = Vec::new();
    for (key, value) in &r.fields {
        let Some(&(_, heading)) = kind.fields.iter().find(|(k, _)| k == key) else {
            return Err(format!("a {} report has no field {}", kind.name, cut(&clean(key, false), 20)));
        };
        let v = clean(value, true);
        let n = v.chars().count();
        if n > FIELD_MAX {
            return Err(format!("{} is at most {FIELD_MAX} characters", heading.to_lowercase()));
        }
        total += n;
        if n > 0 {
            fields.push((heading, v));
        }
    }
    if total > TOTAL_MAX {
        return Err(format!("that's too long: {TOTAL_MAX} characters in all at most"));
    }
    // the kind's own fields in the form's order, whatever order they came in
    fields.sort_by_key(|(h, _)| kind.fields.iter().position(|(_, x)| x == h));

    let mut body = String::new();
    body.push_str("_Sent from the Report / Suggest form on vox.fail during the closed alpha. What the reporter wrote is quoted as written._\n\n");
    body.push_str(&format!("**Kind:** {}\n", kind.shown));
    if !support.is_empty() {
        // the bundle itself is private (kept 30 days, read by maintainers and moderators only)
        body.push_str(&format!("**Support bundle:** {support} (private; not in this issue)\n"));
    }
    match who {
        Some(w) => {
            // names are letters, digits, spaces, `_ - .` (check_name): no backticks, so code spans
            // keep them from becoming links (`www.example.com`) or emphasis
            body.push_str(&format!("**Reported by:** `{}`", w.name.replace('`', "")));
            if let Some(c) = &w.character {
                body.push_str(&format!(" (playing `{}`)", c.replace('`', "")));
            }
            body.push('\n');
        }
        None => body.push_str("**Reported by:** someone who didn't give their name\n"),
    }
    body.push_str(&format!("\n### {}\n\n{}\n", kind.describe, fenced(&description)));
    for (heading, v) in &fields {
        body.push_str(&format!("\n### {heading}\n\n{}\n", fenced(v)));
    }
    let c = &r.context;
    let mut ctx = String::new();
    let mut line = |k: &str, v: &str, n: usize| {
        let v = clean(v, false);
        if !v.is_empty() {
            ctx.push_str(&format!("{k}: {}\n", cut(&v, n)));
        }
    };
    line("Page", &c.page, 300);
    line("World", c.world.as_deref().unwrap_or(""), 80);
    line("Position", &c.position.and_then(|p| p.text()).unwrap_or_default(), 80);
    line("Browser", &c.browser, 300);
    line("Screen", &c.screen, 60);
    line("Time", &c.time, 40);
    line("Build", c.build.as_deref().unwrap_or(""), 40);
    let errors: Vec<String> = c.errors.iter().take(ERRORS_MAX).map(|e| cut(&clean(e, false), ERROR_LEN)).filter(|e| !e.is_empty()).collect();
    if errors.is_empty() {
        ctx.push_str("Recent errors: none\n");
    } else {
        ctx.push_str(&format!("Recent errors ({}):\n", errors.len()));
        for e in &errors {
            ctx.push_str(&format!("  {e}\n"));
        }
    }
    body.push_str(&format!("\n### Where it was sent from\n\n{}\n", fenced(ctx.trim_end())));
    Ok(Issue {
        title: format!("[{}] {}", kind.shown, defuse(&title)),
        body,
        labels: vec![ALPHA_LABEL.into(), kind.label.into()],
    })
}

/// Reports sent lately, by key (an address, an account, or everyone), to keep them few. Times in
/// seconds; a test can pass its own.
#[derive(Default)]
pub struct Limiter {
    sent: HashMap<String, Vec<u64>>,
}

/// How many reports a key may send: (in an hour, in a day).
pub type Allowance = (usize, usize);

/// A guest (no session) from one address.
pub const GUEST: Allowance = (3, 10);
/// An address when signed in (a household may share one).
pub const ADDRESS: Allowance = (10, 30);
/// One account.
pub const ACCOUNT: Allowance = (5, 20);
/// Everyone together: a ceiling on what the repository receives.
pub const EVERYONE: Allowance = (60, 200);
/// Keys tracked at once; past that, new keys wait (refusing beats running out of memory).
const KEYS_MAX: usize = 50_000;

impl Limiter {
    /// May every one of `keys` send one more at time `now`? If so it's counted for all of them.
    pub fn allow(&mut self, now: u64, keys: &[(String, Allowance)]) -> bool {
        const HOUR: u64 = 3600;
        const DAY: u64 = 24 * HOUR;
        self.sent.retain(|_, times| {
            times.retain(|&t| now.saturating_sub(t) < DAY);
            !times.is_empty()
        });
        for (key, (hourly, daily)) in keys {
            let times = self.sent.get(key).map(Vec::as_slice).unwrap_or(&[]);
            if times.is_empty() && self.sent.len() >= KEYS_MAX {
                return false;
            }
            let in_hour = times.iter().filter(|&&t| now.saturating_sub(t) < HOUR).count();
            if in_hour >= *hourly || times.len() >= *daily {
                return false;
            }
        }
        for (key, _) in keys {
            self.sent.entry(key.clone()).or_default().push(now);
        }
        true
    }
}

/// Files `issue` in the repository; its number and page. If GitHub refuses the labels (422: a
/// label that doesn't exist and a token that can't make it), files it again without them.
async fn file(http: &reqwest::Client, to: &Reports, issue: &Issue) -> Result<(u64, String), String> {
    let url = format!("{}/repos/{}/issues", to.api.trim_end_matches('/'), to.repo);
    let mut labels = issue.labels.clone();
    loop {
        let r = http
            .post(&url)
            .bearer_auth(&to.token)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .json(&json!({ "title": issue.title, "body": issue.body, "labels": labels }))
            .send()
            .await
            .map_err(|e| format!("couldn't reach GitHub: {e}"))?;
        let status = r.status();
        if status == StatusCode::UNPROCESSABLE_ENTITY && !labels.is_empty() {
            labels.clear();
            continue;
        }
        if !status.is_success() {
            return Err(format!("GitHub answered {status}"));
        }
        let v: Value = r.json().await.map_err(|e| format!("GitHub's answer wasn't JSON: {e}"))?;
        let number = v.get("number").and_then(Value::as_u64).ok_or("GitHub's answer had no issue number")?;
        // the link shown to the reporter: GitHub's own if it looks like one, else made here
        let page = v
            .get("html_url")
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://github.com/"))
            .map(String::from)
            .unwrap_or_else(|| format!("https://github.com/{}/issues/{number}", to.repo));
        return Ok((number, page));
    }
}

pub(crate) async fn report(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(r): Json<NewReport>,
) -> Res<Response> {
    json_only(&h)?;
    // a bot filled in the field people can't see: say thanks and file nothing
    if !r.website.trim().is_empty() {
        return Ok((StatusCode::ACCEPTED, Json(json!({}))).into_response());
    }
    let Some(to) = d.0.reports.clone() else {
        return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "reports aren't switched on here".into()));
    };
    let account = d.account(&h);
    let who = match (&account, r.include_name) {
        (Some((id, name)), true) => {
            let character = d.character(*id).map(|c| {
                // the catalogue's name for the model ("Blue"), else the model's file name
                d.0.catalogue
                    .characters
                    .iter()
                    .find(|x| x.get("model").and_then(Value::as_str) == Some(c.model.as_str()))
                    .and_then(|x| x.get("name").and_then(Value::as_str))
                    .map(String::from)
                    .unwrap_or_else(|| c.model.rsplit('/').next().unwrap_or("").trim_end_matches(".glb").to_string())
            });
            Some(Reporter { name: name.clone(), character })
        }
        _ => None,
    };
    let issue = compose(&r, who.as_ref()).map_err(bad)?;
    let visitor = d.visitor(addr, &h);
    let mut keys = vec![("everyone".to_string(), EVERYONE)];
    match &account {
        Some((id, _)) => {
            keys.push((format!("address:{visitor}"), ADDRESS));
            keys.push((format!("account:{id}"), ACCOUNT));
        }
        None => keys.push((format!("guest:{visitor}"), GUEST)),
    }
    if !d.0.sent.lock().unwrap_or_else(|e| e.into_inner()).allow(now(), &keys) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "that's a lot of reports: try again later".into()));
    }
    match file(&d.0.http, &to, &issue).await {
        Ok((number, url)) => {
            tracing::info!("vox-directory: report filed as issue #{number}");
            Ok(Json(json!({ "number": number, "url": url })).into_response())
        }
        Err(e) => {
            tracing::warn!("vox-directory: couldn't file a report: {e}");
            Err(ApiError(StatusCode::BAD_GATEWAY, "couldn't send it to GitHub just now: try again later".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(kind: &str, title: &str, description: &str) -> NewReport {
        NewReport {
            kind: kind.into(),
            title: title.into(),
            description: description.into(),
            fields: Default::default(),
            include_name: true,
            context: Context::default(),
            website: String::new(),
            support: String::new(),
        }
    }

    #[test]
    fn cleaning_drops_controls_and_reordering() {
        assert_eq!(clean("  a\u{0007}b\u{202E}c\r\nd\te ", true), "abc\nd\te");
        assert_eq!(clean("a\nb\tc", false), "abc");
        assert_eq!(clean("x\u{200B}y\u{2028}z\u{FEFF}", false), "xyz");
    }

    #[test]
    fn fences_outlast_the_backticks_inside() {
        assert_eq!(fenced("hi"), "```text\nhi\n```");
        assert_eq!(fenced("a ```` b"), "`````text\na ```` b\n`````");
    }

    #[test]
    fn kinds_titles_and_fields_are_checked() {
        assert!(compose(&report("spam", "A title", "Some text"), None).is_err());
        assert!(compose(&report("bug", "no", "Some text"), None).is_err());
        assert!(compose(&report("bug", "A title", "x"), None).is_err());
        assert!(compose(&report("bug", &"t".repeat(TITLE_MAX + 1), "Some text"), None).is_err());
        let mut r = report("avatar", "A red panda", "Please!");
        r.fields.insert("steps".into(), "not an avatar's field".into());
        assert!(compose(&r, None).is_err());
        let mut r = report("bug", "A title", &"d".repeat(DESCRIPTION_MAX));
        r.fields.insert("steps".into(), "s".repeat(FIELD_MAX));
        r.fields.insert("actual".into(), "a".repeat(FIELD_MAX + 1));
        assert!(compose(&r, None).unwrap_err().contains("at most"));
        r.fields.insert("actual".into(), "a".repeat(FIELD_MAX));
        assert!(compose(&r, None).unwrap_err().contains("too long"));
    }

    #[test]
    fn an_issue_quotes_the_reporter_and_mentions_nobody() {
        let mut r = report("bug", "Blocks vanish @everyone", "It went `away` [click](https://evil.example) @johnbellone");
        r.fields.insert("actual".into(), "gone".into());
        r.fields.insert("steps".into(), "1. place\n2. wait".into());
        r.context = Context {
            page: "/play?world=yard".into(),
            browser: "Firefox\u{0000}".into(),
            world: Some("The Yard (yard)".into()),
            position: Some(Position { x: 12.34, y: -5.0, z: 1000.06 }),
            errors: (0..30).map(|i| format!("err {i}")).collect(),
            ..Default::default()
        };
        let who = Reporter { name: "Sam Hill".into(), character: Some("Blue".into()) };
        let i = compose(&r, Some(&who)).unwrap();
        assert_eq!(i.title, "[Bug] Blocks vanish @\u{200B}everyone");
        assert_eq!(i.labels, vec!["alpha", "bug"]);
        assert!(i.body.contains("**Reported by:** `Sam Hill` (playing `Blue`)"));
        assert!(i.body.contains("```text\nIt went `away` [click](https://evil.example) @johnbellone\n```"));
        // the kind's fields in the form's order
        let steps = i.body.find("### How to make it happen").unwrap();
        let actual = i.body.find("### What happened instead").unwrap();
        assert!(steps < actual);
        assert!(i.body.contains("World: The Yard (yard)"));
        assert!(i.body.contains("Position: 12.3, -5.0, 1000.1 (blocks)"));
        // impossible places are left out, not refused
        r.context.position = Some(Position { x: 1e12, y: 0.0, z: 0.0 });
        assert!(!compose(&r, None).unwrap().body.contains("Position:"));
        assert!(i.body.contains("Browser: Firefox\n"));
        assert!(i.body.contains("Recent errors (20):"));
        assert!(!i.body.contains("err 20"));
        let anon = compose(&r, None).unwrap();
        assert!(anon.body.contains("someone who didn't give their name"));
        assert!(!anon.body.contains("Sam"));
    }

    #[test]
    fn the_limiter_counts_by_hour_and_day_for_every_key() {
        let mut l = Limiter::default();
        let guest = |ip: &str| vec![("everyone".to_string(), EVERYONE), (format!("guest:{ip}"), GUEST)];
        let t = 1_000_000;
        for _ in 0..GUEST.0 {
            assert!(l.allow(t, &guest("1.2.3.4")));
        }
        assert!(!l.allow(t, &guest("1.2.3.4")), "an hour's worth");
        assert!(l.allow(t, &guest("5.6.7.8")), "another address is its own");
        // an hour on: again, up to the day's
        let mut sent = GUEST.0;
        let mut at = t;
        while sent < GUEST.1 {
            at += 3600;
            for _ in 0..GUEST.0 {
                if sent < GUEST.1 {
                    assert!(l.allow(at, &guest("1.2.3.4")));
                    sent += 1;
                }
            }
        }
        assert!(!l.allow(at + 3600, &guest("1.2.3.4")), "a day's worth");
        assert!(l.allow(t + 24 * 3600 + 1, &guest("1.2.3.4")), "the next day");
        // a refusal for one key counts against none
        let mut l = Limiter::default();
        let both = vec![("a".to_string(), (1, 1)), ("b".to_string(), (5, 5))];
        assert!(l.allow(t, &both));
        assert!(!l.allow(t, &both));
        assert!(l.allow(t, &[("b".to_string(), (2, 2))]));
        assert!(!l.allow(t, &[("b".to_string(), (2, 2))]));
    }

    #[test]
    fn a_support_id_is_checked_and_written_as_one_line() {
        let mut r = report("bug", "The game closed", "It closed on the splash screen.");
        r.support = "S-ABCDEFGH".into();
        let issue = compose(&r, None).expect("a bug with a bundle");
        let lines: Vec<&str> = issue.body.lines().filter(|l| l.contains("Support bundle")).collect();
        assert_eq!(lines, vec!["**Support bundle:** S-ABCDEFGH (private; not in this issue)"]);
        r.support = "S-ABCDEFG".into();
        assert!(compose(&r, None).is_err(), "seven characters");
        r.support = "S-ABCDEFGI".into();
        assert!(compose(&r, None).is_err(), "I is not an id letter");
        r.support = "S-ABCD\n@x".into();
        assert!(compose(&r, None).is_err(), "no text in the id");
        r.support = String::new();
        let plain = compose(&r, None).expect("no bundle");
        assert!(!plain.body.contains("Support bundle"));
    }
}
