//! The game's release notes, for the Vox page's Patch notes tab.
//!
//! The notes are the ones the release ships with: `docs/releases/<version>.md` at the release's tag
//! in the public repository, or, for a release without that file, the GitHub release's own text.
//! A tag is asked for by name (the version the player's channel offers); with no version (Steam
//! mode, or the channel could not be read) the newest game release is taken, skipping the
//! launcher's and the stream's (`launcher-v*`, `stream-v*`) and pre-releases.
//!
//! The last notes read are kept in the data folder (`release-notes.json`), so a launcher without a
//! network still shows them, marked as such, and a launcher opened again within the hour does not
//! ask GitHub again (its unauthenticated API allows 60 requests an hour).
//!
//! Everything read is capped, the tag is checked with `vox_dist::valid_version_id` before it goes
//! into an address, and only https is followed. The page gets plain text and renders it itself
//! (no HTML).

use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use vox_dist::valid_version_id;

/// The GitHub API for the repository the game is released from.
const API: &str = "https://api.github.com/repos/machineink/vox";
/// The repository's files at a tag.
const RAW: &str = "https://raw.githubusercontent.com/machineink/vox";
/// A release's page, for "Open on GitHub".
const PAGE: &str = "https://github.com/machineink/vox/releases/tag";

/// The cache file in the launcher's data folder.
pub const CACHE_FILE: &str = "release-notes.json";
/// How long kept notes for the same tag are used without asking again.
const FRESH_SECS: u64 = 60 * 60;
/// How long one request may take. The tab says "could not be read" rather than wait longer.
const TIMEOUT: Duration = Duration::from_secs(10);
/// One release's JSON, or the list of the newest thirty.
const RELEASES_MAX: usize = 2 * 1024 * 1024;
/// The notes themselves; the longest so far is about 10 KiB.
const NOTES_MAX: usize = 128 * 1024;

/// Notes as the page shows them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReleaseNotes {
    /// The release's tag, such as `v0.7.1`.
    pub tag: String,
    /// The release's title on GitHub (the tag when it has none).
    pub name: String,
    /// When it was published (RFC 3339), if GitHub says.
    pub published: Option<String>,
    /// Markdown: the release's notes file, or the GitHub release's text.
    pub text: String,
    /// Unix seconds of the read these notes came from.
    pub fetched: u64,
    /// The notes are the kept copy because GitHub could not be reached.
    #[serde(default)]
    pub offline: bool,
}

/// The fields of a GitHub release the launcher reads.
#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The path of a version's notes file in the repository: `v0.7.1` is `docs/releases/0.7.1.md`.
pub fn notes_path(tag: &str) -> Option<String> {
    valid_version_id(tag).then(|| format!("docs/releases/{}.md", &tag[1..]))
}

/// The release's page on GitHub, or None for a tag that is not a game version.
pub fn release_page(tag: &str) -> Option<String> {
    valid_version_id(tag).then(|| format!("{PAGE}/{tag}"))
}

/// The newest published game release in a list of releases (newest first, as GitHub lists them).
fn newest_game_release(list: Vec<GhRelease>) -> Option<GhRelease> {
    list.into_iter()
        .find(|r| !r.draft && !r.prerelease && valid_version_id(&r.tag_name))
}

/// The notes from a release and its notes file, when the file could be read. A notes file that is
/// empty, or is not text, falls back to the release's own text.
fn notes_from(release: GhRelease, file: Option<String>, now: u64) -> ReleaseNotes {
    let text = file
        .filter(|f| !f.trim().is_empty())
        .or(release.body)
        .unwrap_or_default();
    let name = release
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| release.tag_name.clone());
    ReleaseNotes {
        tag: release.tag_name,
        name,
        published: release.published_at,
        text: text.replace("\r\n", "\n"),
        fetched: now,
        offline: false,
    }
}

/// Unix seconds now.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The kept notes, if the file is there and reads.
pub fn read_cache(dir: &Path) -> Option<ReleaseNotes> {
    let bytes = fs::read(dir.join(CACHE_FILE)).ok()?;
    if bytes.len() > NOTES_MAX * 2 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Keeps the notes for the next start. A failure is not the player's problem: the notes are shown
/// anyway, so it is dropped.
fn write_cache(dir: &Path, notes: &ReleaseNotes) {
    let Ok(json) = serde_json::to_vec(notes) else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    // Written beside and renamed, so a launcher closed half way leaves the old copy.
    let tmp = dir.join(format!("{CACHE_FILE}.tmp"));
    if fs::write(&tmp, json).is_ok() {
        let _ = fs::rename(&tmp, dir.join(CACHE_FILE));
    }
}

/// Whether the kept notes answer a request for `tag` (None: the newest) without asking GitHub.
fn cache_answers(kept: &ReleaseNotes, tag: Option<&str>, now: u64) -> bool {
    let same = tag.is_none_or(|t| t == kept.tag);
    same && now.saturating_sub(kept.fetched) < FRESH_SECS
}

/// The notes for `tag` (None: the newest game release): the kept copy when it is fresh, else read
/// from GitHub through `fetch`; when that fails, the kept copy marked offline if it is for the same
/// tag (or any tag, when the newest was asked for), else the failure.
pub fn notes_or_cache(
    dir: &Path,
    tag: Option<&str>,
    fetch: impl FnOnce(Option<&str>) -> Result<ReleaseNotes, String>,
) -> Result<ReleaseNotes, String> {
    if let Some(t) = tag
        && !valid_version_id(t)
    {
        return Err("that is not a game version".to_string());
    }
    let kept = read_cache(dir);
    let now = now();
    if let Some(k) = &kept
        && cache_answers(k, tag, now)
    {
        return Ok(k.clone());
    }
    match fetch(tag) {
        Ok(notes) => {
            write_cache(dir, &notes);
            Ok(notes)
        }
        Err(e) => match kept {
            Some(mut k) if tag.is_none_or(|t| t == k.tag) => {
                k.offline = true;
                Ok(k)
            }
            _ => Err(e),
        },
    }
}

/// An https-only client; GitHub's API wants a User-Agent.
fn client() -> Result<Client, String> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 3 {
            attempt.error("too many redirects")
        } else if attempt.url().scheme() == "https" {
            attempt.follow()
        } else {
            attempt.error("a redirect left https")
        }
    });
    Client::builder()
        .connect_timeout(TIMEOUT)
        .timeout(TIMEOUT)
        .redirect(policy)
        .user_agent(concat!("vox-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("http client: {e}"))
}

/// Reads at most `max` bytes of a successful answer; None for a 404; an error otherwise.
fn get(client: &Client, url: &str, accept: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .send()
        .map_err(|e| format!("the release notes could not be read: {e}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(format!(
            "the release notes could not be read (GitHub answered {status})"
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("the release notes could not be read: {e}"))?;
    if bytes.len() > max {
        return Err("the release notes are too long".to_string());
    }
    Ok(Some(bytes))
}

/// Reads a release and its notes file from GitHub.
pub fn fetch(tag: Option<&str>) -> Result<ReleaseNotes, String> {
    let client = client()?;
    let json = "application/vnd.github+json";
    let release = match tag {
        Some(t) => {
            let bytes = get(
                &client,
                &format!("{API}/releases/tags/{t}"),
                json,
                RELEASES_MAX,
            )?
            .ok_or_else(|| format!("{t} has no release notes yet"))?;
            serde_json::from_slice::<GhRelease>(&bytes)
                .map_err(|e| format!("the release could not be read: {e}"))?
        }
        None => {
            let bytes = get(
                &client,
                &format!("{API}/releases?per_page=30"),
                json,
                RELEASES_MAX,
            )?
            .ok_or_else(|| "there are no releases".to_string())?;
            let list = serde_json::from_slice::<Vec<GhRelease>>(&bytes)
                .map_err(|e| format!("the releases could not be read: {e}"))?;
            newest_game_release(list).ok_or_else(|| "there are no game releases yet".to_string())?
        }
    };
    // GitHub answered for that tag; a different one in the answer is not used.
    if tag.is_some_and(|t| t != release.tag_name) || !valid_version_id(&release.tag_name) {
        return Err("GitHub answered with another release".to_string());
    }
    let path = notes_path(&release.tag_name).unwrap_or_default();
    // A missing or unreadable notes file is not a failure: the release's own text is shown instead.
    let file = get(
        &client,
        &format!("{RAW}/{}/{path}", release.tag_name),
        "text/plain",
        NOTES_MAX,
    )
    .ok()
    .flatten()
    .and_then(|b| String::from_utf8(b).ok());
    Ok(notes_from(release, file, now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> GhRelease {
        GhRelease {
            tag_name: tag.to_string(),
            name: Some(format!("Vox {tag}")),
            published_at: Some("2026-12-14T00:54:18Z".to_string()),
            body: Some("## What's Changed\r\n* a change".to_string()),
            draft: false,
            prerelease: false,
        }
    }

    fn notes(tag: &str, fetched: u64) -> ReleaseNotes {
        ReleaseNotes {
            tag: tag.to_string(),
            name: tag.to_string(),
            published: None,
            text: "# notes".to_string(),
            fetched,
            offline: false,
        }
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn paths_only_for_game_versions() {
        assert_eq!(
            notes_path("v0.7.1").as_deref(),
            Some("docs/releases/0.7.1.md")
        );
        assert_eq!(notes_path("launcher-v0.2.3"), None);
        assert_eq!(notes_path("v0/../../x"), None);
        assert_eq!(
            release_page("v0.7.1").as_deref(),
            Some("https://github.com/machineink/vox/releases/tag/v0.7.1")
        );
        assert_eq!(release_page("stream-v0.1.0"), None);
    }

    #[test]
    fn newest_skips_drafts_prereleases_and_other_products() {
        let mut draft = release("v0.8.0");
        draft.draft = true;
        let mut pre = release("v0.7.2-rc1");
        pre.prerelease = true;
        let list = vec![
            draft,
            pre,
            release("launcher-v0.2.3"),
            release("stream-v0.1.0"),
            release("v0.7.1"),
            release("v0.7.0"),
        ];
        assert_eq!(newest_game_release(list).unwrap().tag_name, "v0.7.1");
        assert!(newest_game_release(vec![release("launcher-v0.2.3")]).is_none());
    }

    #[test]
    fn the_notes_file_wins_over_the_release_text() {
        let n = notes_from(
            release("v0.7.1"),
            Some("# Vox 0.7.1 release notes\n".to_string()),
            5,
        );
        assert_eq!(n.text, "# Vox 0.7.1 release notes\n");
        assert_eq!(n.name, "Vox v0.7.1");
        let n = notes_from(release("v0.7.1"), None, 5);
        assert_eq!(n.text, "## What's Changed\n* a change");
        let n = notes_from(release("v0.7.1"), Some("  \n".to_string()), 5);
        assert!(n.text.starts_with("## What's Changed"));
        let mut bare = release("v0.7.1");
        bare.name = Some(" ".to_string());
        bare.body = None;
        let n = notes_from(bare, None, 5);
        assert_eq!((n.name.as_str(), n.text.as_str()), ("v0.7.1", ""));
    }

    #[test]
    fn fresh_notes_are_kept_and_old_ones_read_again() {
        let dir = temp("fresh");
        write_cache(&dir, &notes("v0.7.1", now()));
        let got = notes_or_cache(&dir, Some("v0.7.1"), |_| panic!("asked GitHub")).unwrap();
        assert_eq!(got.tag, "v0.7.1");
        // The newest is answered by fresh notes of any tag.
        assert!(notes_or_cache(&dir, None, |_| panic!("asked GitHub")).is_ok());
        // Another tag is read, and kept.
        let got = notes_or_cache(&dir, Some("v0.7.2"), |t| Ok(notes(t.unwrap(), now()))).unwrap();
        assert_eq!(got.tag, "v0.7.2");
        assert_eq!(read_cache(&dir).unwrap().tag, "v0.7.2");
        // Old notes are read again.
        write_cache(&dir, &notes("v0.7.2", 1));
        let got = notes_or_cache(&dir, Some("v0.7.2"), |t| Ok(notes(t.unwrap(), 99))).unwrap();
        assert_eq!(got.fetched, 99);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_shows_the_kept_notes_for_the_same_tag_only() {
        let dir = temp("offline");
        let down = |_: Option<&str>| Err("could not connect".to_string());
        // Nothing kept: the failure.
        assert_eq!(
            notes_or_cache(&dir, Some("v0.7.1"), down).unwrap_err(),
            "could not connect"
        );
        write_cache(&dir, &notes("v0.7.1", 1));
        let got = notes_or_cache(&dir, Some("v0.7.1"), down).unwrap();
        assert!(got.offline);
        let got = notes_or_cache(&dir, None, down).unwrap();
        assert!(got.offline);
        // Notes for another version are not shown as these.
        assert!(notes_or_cache(&dir, Some("v0.8.0"), down).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_tag_is_refused_before_any_read() {
        let dir = temp("bad");
        let err = notes_or_cache(&dir, Some("v1/../x"), |_| panic!("asked GitHub")).unwrap_err();
        assert_eq!(err, "that is not a game version");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_cache_file_is_ignored() {
        let dir = temp("broken");
        fs::write(dir.join(CACHE_FILE), b"{not json").unwrap();
        assert!(read_cache(&dir).is_none());
        let got = notes_or_cache(&dir, None, |_| Ok(notes("v0.7.1", 3))).unwrap();
        assert_eq!(got.tag, "v0.7.1");
        let _ = fs::remove_dir_all(&dir);
    }
}
