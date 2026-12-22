//! Fetching and checking the content packs a world requires (docs/design/content-packs.md, steps
//! 8 and 10): the client's half of "a client missing a pack fetches it by hash, or refuses".
//!
//! A pack is named by the BLAKE3 of its `pack.json`, which pins every other file by SHA-256 and
//! size. A [`Loader`] gets `pack.json` first (from the [`Store`], else the directory's public
//! route `/api/packs/<blake3>/files/<path>`), checks its hash and rules, then gets and checks each
//! listed file the same way, and reads the pack's block list. It is a state machine that never
//! blocks: [`Loader::poll`] is called each frame, and a [`Fetcher`] answers on a later call. The
//! desktop's fetcher runs a request on a thread; the browser's queues the URL for the page
//! plumbing in `vox-client` ([`take_requests`], [`deliver`]). Checked files are kept by the
//! [`Store`]: in `<player folder>/packs/<blake3>/` on the desktop, in memory in the browser.
//!
//! Everything a pack holds came from a stranger's server: no byte is used before its hash and
//! size match, and a name from the network never reaches a path before [`PackRef::valid`] or
//! [`PackSource::valid`] has passed it.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use vox_core::pack::{PackBlocks, RangeTable, merge};
use vox_core::wire::{MAX_PACKS, PackRef, PackSource};
use vox_dist::pack::{PackKind, PackManifest};
use vox_dist::sha256_hex;

use crate::blocks::TileSources;

/// `pack.json`, at most this many bytes (content-packs.md, i: tighter than vox-dist's 1 MiB).
const PACK_JSON_MAX: usize = 64 * 1024;
/// Files one pack lists.
const FILES_MAX: usize = 1024;
/// All the files of one pack, in bytes.
const TOTAL_MAX: u64 = 64 * 1024 * 1024;
/// One file of a pack: the largest allowed is a `.voxp` of 1 MiB.
const FILE_MAX: u64 = 1024 * 1024;
/// One block tile PNG.
const TILE_MAX: u64 = 96 * 1024;
/// One `scripts/<stem>.luau` and `triggers.json`: the caps the server checks them against
/// (content-packs.md, l). The client never runs them, but it refuses a pack that is over them.
const SCRIPT_MAX: u64 = vox_format::script::MAX_SCRIPT as u64;
const TRIGGERS_MAX: u64 = vox_core::trigger::MAX_PACK_TRIGGERS_FILE as u64;
/// The pixels a block tile is square (`blocks::TILE`).
const TILE_PX: u32 = 128;
/// Requests in flight at once.
const IN_FLIGHT: usize = 4;
/// A request that has not answered in this many seconds has failed.
const REQUEST_S: f64 = 30.0;
/// All of one load, in seconds.
const TOTAL_S: f64 = 120.0;
/// All of one load for a portal's packs, in seconds. The world's ticket is issued before the
/// fetch and is good for [`vox_core::auth::TICKET_LIFETIME`] seconds, so the fetch must end well
/// inside it or the world there would refuse the ticket.
pub const TRAVEL_S: f64 = 45.0;
const _: () = assert!((TRAVEL_S as u64) < vox_core::auth::TICKET_LIFETIME);
/// The directory's address when the player did not give one (the desktop; the browser is
/// same-origin).
#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_DIRECTORY: &str = "https://vox.fail";

static DIRECTORY: OnceLock<String> = OnceLock::new();

/// The directory to fetch packs from, as `--directory` says it (`https://host`). Set once, at
/// start; ignored when it is not an http or https address.
pub fn set_directory(base: &str) {
    let b = base.trim().trim_end_matches('/');
    if (b.starts_with("https://") || b.starts_with("http://")) && !b.chars().any(|c| c.is_control() || c.is_whitespace()) {
        let _ = DIRECTORY.set(b.to_string());
    }
}

/// The address `/api/packs/...` hangs under: the directory on the desktop, nothing in the
/// browser (the page's own origin).
pub fn directory() -> String {
    if let Some(d) = DIRECTORY.get() {
        return d.clone();
    }
    #[cfg(not(target_arch = "wasm32"))]
    return DEFAULT_DIRECTORY.to_string();
    #[cfg(target_arch = "wasm32")]
    String::new()
}

// ------------------------------------------------------------------------------------------
// What the loader talks to
// ------------------------------------------------------------------------------------------

/// Gets bytes from a URL without blocking.
pub trait Fetcher {
    /// Starts `GET url`, reading at most `max` bytes. The answer comes from [`Fetcher::poll`].
    fn start(&mut self, url: &str, max: usize);
    /// The answers that have come since the last call, each with the URL it is for.
    fn poll(&mut self) -> Vec<(String, Result<Vec<u8>, String>)>;
}

/// Keeps checked pack files by pack hash and path.
pub trait Store {
    fn get(&self, hash: &str, path: &str) -> Option<Vec<u8>>;
    fn put(&mut self, hash: &str, path: &str, bytes: &[u8]) -> Result<(), String>;
    /// The folder the pack's files are read from (a tile's PNG is read from under it).
    fn root(&self, hash: &str) -> PathBuf;
}

/// The store this platform uses: the player's folder on the desktop, memory in the browser. With
/// no player folder set (`files::set_user_dir`) the desktop's folder is the install folder, so
/// the cache is `<install folder>/packs`.
pub fn platform_store() -> Box<dyn Store> {
    #[cfg(not(target_arch = "wasm32"))]
    return Box::new(DiskStore(crate::files::user_dir().join("packs")));
    #[cfg(target_arch = "wasm32")]
    Box::new(FilesStore)
}

/// The desktop's cache: `<root>/<blake3>/<path>`. Everything read from it is checked again.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct DiskStore(pub PathBuf);

impl Store for DiskStore {
    fn get(&self, hash: &str, path: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut out = Vec::new();
        // never read more than a file may hold, whatever is on the disk
        std::fs::File::open(self.0.join(hash).join(path)).ok()?.take(FILE_MAX + 1).read_to_end(&mut out).ok()?;
        Some(out)
    }

    fn put(&mut self, hash: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        let file = self.0.join(hash).join(path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("can't keep {path}: {e}"))?;
        }
        // whole or not at all: a half-written file would fail its hash, but never leave one
        let part = file.with_extension("part");
        std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| format!("can't keep {path}: {e}"))
    }

    fn root(&self, hash: &str) -> PathBuf {
        self.0.join(hash)
    }
}

/// The browser's cache: `packs/<blake3>/<path>` in [`crate::files`], so the tile reader finds it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct FilesStore;

impl Store for FilesStore {
    fn get(&self, hash: &str, path: &str) -> Option<Vec<u8>> {
        crate::files::read(&self.root(hash).join(path))
    }

    fn put(&mut self, hash: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        crate::files::put(&format!("packs/{hash}/{path}"), bytes.to_vec());
        Ok(())
    }

    fn root(&self, hash: &str) -> PathBuf {
        PathBuf::from("packs").join(hash)
    }
}

type Answer = (String, Result<Vec<u8>, String>);

/// Answers that have come and nobody has taken (threads on the desktop, the page in the browser).
static ANSWERS: Mutex<Vec<Answer>> = Mutex::new(Vec::new());
/// URLs the browser's page should fetch.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
static REQUESTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The URLs asked for since the last call (the browser plumbing in `vox-client` fetches them and
/// calls [`deliver`]).
pub fn take_requests() -> Vec<String> {
    std::mem::take(&mut *REQUESTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The page's answer to a URL from [`take_requests`].
pub fn deliver(url: &str, answer: Result<Vec<u8>, String>) {
    ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).push((url.to_string(), answer));
}

/// The platform's fetcher: a thread per request on the desktop (no more than the loader's
/// [`IN_FLIGHT`]), the page's `fetch` in the browser.
pub struct Net;

impl Fetcher for Net {
    fn start(&mut self, url: &str, max: usize) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = max;
            REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).push(url.to_string());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let url = url.to_string();
            std::thread::spawn(move || {
                let answer = get_blocking(&url, max);
                deliver(&url, answer);
            });
        }
    }

    fn poll(&mut self) -> Vec<Answer> {
        std::mem::take(&mut *ANSWERS.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// One `GET`, on its own thread: a timeout, and a cap on the body.
#[cfg(not(target_arch = "wasm32"))]
fn get_blocking(url: &str, max: usize) -> Result<Vec<u8>, String> {
    use std::time::Duration;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(REQUEST_S as u64)))
        .build()
        .into();
    let mut r = agent.get(url).call().map_err(|e| e.to_string())?;
    let status = r.status().as_u16();
    if status != 200 {
        return Err(format!("the directory answered {status}"));
    }
    r.body_mut().with_config().limit(max as u64).read_to_vec().map_err(|e| e.to_string())
}

// ------------------------------------------------------------------------------------------
// The loader
// ------------------------------------------------------------------------------------------

/// One pack to have: what a world's `Packs` ([`PackRef`]) or a portal's list ([`PackSource`]) says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub id: String,
    pub version: String,
    pub blake3: String,
    /// how many blocks the pack must have (known from a [`PackRef`] only)
    pub count: Option<u16>,
}

impl From<&PackRef> for Want {
    fn from(r: &PackRef) -> Self {
        Want { id: r.id.clone(), version: r.version.clone(), blake3: r.blake3.clone(), count: Some(r.count) }
    }
}

impl From<&PackSource> for Want {
    fn from(r: &PackSource) -> Self {
        Want { id: r.id.clone(), version: r.version.clone(), blake3: r.blake3.clone(), count: None }
    }
}

/// A pack that is here and checked.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub id: String,
    pub blake3: String,
    /// its block list, if it has blocks
    pub blocks: Option<PackBlocks>,
    /// where its files are
    pub root: PathBuf,
    /// its props' catalogue and palette, if it lists `props/catalogue.json` (section j)
    pub props: Option<PropFiles>,
}

/// The bytes of a pack's `props/catalogue.json` and, if it has one, `props/palette.json`. They
/// were checked against the pins in `pack.json` before they were kept; the blobs they name are
/// read from `<root>/props/<hash>.voxp` when a prop is shown (`crate::props`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropFiles {
    pub catalogue: Vec<u8>,
    pub palette: Option<Vec<u8>>,
}

/// Where a load stands.
#[derive(Debug)]
pub enum Poll {
    Pending,
    /// every pack is here and checked, in the order asked
    Done(Vec<Loaded>),
    /// the player-facing reason, naming the pack
    Failed(String),
}

enum Phase {
    Start,
    /// `pack.json` is on its way
    Manifest,
    /// `todo` are the listed files still to ask for; `left` counts those not yet checked
    Files { m: PackManifest, todo: VecDeque<usize>, left: usize },
    Done(Loaded),
}

struct Job {
    want: Want,
    phase: Phase,
}

struct Req {
    job: usize,
    /// the index in the manifest's files; none for `pack.json`
    file: Option<usize>,
    max: usize,
    started: f64,
    tries: u8,
}

/// Gets and checks a list of packs. See the module doc.
pub struct Loader {
    jobs: Vec<Job>,
    base: String,
    reqs: HashMap<String, Req>,
    begun: f64,
    /// seconds the whole load may take
    limit: f64,
}

impl Loader {
    /// A load of `wants` from the directory at `base` (nothing in the browser). At most
    /// [`MAX_PACKS`], and no pack id or hash twice: a list that is not so is refused.
    pub fn new(wants: Vec<Want>, base: String, now: f64) -> Result<Loader, String> {
        let twice = wants.iter().enumerate().any(|(i, a)| wants[..i].iter().any(|b| a.id == b.id || a.blake3 == b.blake3));
        if wants.len() > MAX_PACKS || twice {
            return Err("The world's list of packs is not one to use".into());
        }
        Ok(Loader { jobs: wants.into_iter().map(|want| Job { want, phase: Phase::Start }).collect(), base, reqs: HashMap::new(), begun: now, limit: TOTAL_S })
    }

    /// The same load, over in `seconds` (a portal's: [`TRAVEL_S`]).
    pub fn within(mut self, seconds: f64) -> Loader {
        self.limit = seconds;
        self
    }

    /// Takes in the answers that have come, asks for what is next, and says where it stands.
    pub fn poll(&mut self, net: &mut dyn Fetcher, store: &mut dyn Store, now: f64) -> Poll {
        match self.step(net, store, now) {
            Ok(true) => Poll::Done(self.jobs.iter().filter_map(|j| if let Phase::Done(l) = &j.phase { Some(l.clone()) } else { None }).collect()),
            Ok(false) => Poll::Pending,
            Err(e) => Poll::Failed(e),
        }
    }

    /// The player-facing text for pack `job` failing.
    fn why(&self, job: usize, why: &str) -> String {
        let w = &self.jobs[job].want;
        format!("This world needs pack `{}` version {}: {why}", w.id, w.version)
    }

    fn step(&mut self, net: &mut dyn Fetcher, store: &mut dyn Store, now: f64) -> Result<bool, String> {
        if now - self.begun > self.limit {
            let job = self.jobs.iter().position(|j| !matches!(j.phase, Phase::Done(_))).unwrap_or(0);
            return Err(self.why(job, "it took too long to fetch (try again: what came is kept)"));
        }
        for (url, answer) in net.poll() {
            // not asked for by this load (an earlier one's, or a repeat): ignored
            let Some(req) = self.reqs.remove(&url) else { continue };
            match answer {
                Ok(bytes) => self.got(&req, bytes, store)?,
                // one retry for a network error; a bad hash below is never retried
                Err(e) if req.tries == 0 => {
                    net.start(&url, req.max);
                    self.reqs.insert(url, Req { tries: 1, started: now, ..req });
                    crate::note!("[packs] retrying after: {e}");
                }
                Err(e) => return Err(self.why(req.job, &format!("couldn't fetch it ({e})"))),
            }
        }
        if let Some((url, r)) = self.reqs.iter().find(|(_, r)| now - r.started > REQUEST_S) {
            crate::note!("[packs] {url} timed out");
            return Err(self.why(r.job, "the directory did not answer in time"));
        }
        for i in 0..self.jobs.len() {
            // a pack's `pack.json` is a request too: no more than the limit are in flight
            if matches!(self.jobs[i].phase, Phase::Start) && self.reqs.len() < IN_FLIGHT {
                self.begin(i, net, store, now)?;
            }
        }
        // ask for the next files, up to the limit in flight
        for i in 0..self.jobs.len() {
            while self.reqs.len() < IN_FLIGHT {
                let Phase::Files { m, todo, .. } = &mut self.jobs[i].phase else { break };
                let Some(f) = todo.pop_front() else { break };
                let (path, size) = (m.files[f].path.clone(), m.files[f].size as usize);
                let url = self.url(i, &path);
                net.start(&url, size);
                self.reqs.insert(url, Req { job: i, file: Some(f), max: size, started: now, tries: 0 });
            }
        }
        for i in 0..self.jobs.len() {
            if matches!(self.jobs[i].phase, Phase::Files { left: 0, .. }) {
                self.finish(i, store)?;
            }
        }
        Ok(self.jobs.iter().all(|j| matches!(j.phase, Phase::Done(_))))
    }

    fn url(&self, job: usize, path: &str) -> String {
        format!("{}/api/packs/{}/files/{path}", self.base, self.jobs[job].want.blake3)
    }

    /// A pack from the cache if it is all there and checks, else its `pack.json` is asked for.
    fn begin(&mut self, i: usize, net: &mut dyn Fetcher, store: &mut dyn Store, now: f64) -> Result<(), String> {
        let hash = self.jobs[i].want.blake3.clone();
        if let Some(bytes) = store.get(&hash, "pack.json") {
            // a cache that does not check is as good as none
            if self.manifest(i, &bytes).is_ok() {
                return self.enter_files(i, bytes, store);
            }
        }
        self.jobs[i].phase = Phase::Manifest;
        let url = self.url(i, "pack.json");
        net.start(&url, PACK_JSON_MAX);
        self.reqs.insert(url, Req { job: i, file: None, max: PACK_JSON_MAX, started: now, tries: 0 });
        Ok(())
    }

    /// Parses `pack.json`'s bytes and checks them against what was asked for.
    fn manifest(&self, i: usize, bytes: &[u8]) -> Result<PackManifest, String> {
        let want = &self.jobs[i].want;
        if bytes.len() > PACK_JSON_MAX {
            return Err("its pack.json is too big".into());
        }
        let (m, hash) = PackManifest::parse(bytes).map_err(|e| format!("its pack.json is bad ({e})"))?;
        if hash != want.blake3 {
            return Err("its pack.json is not the one the world named (hash differs)".into());
        }
        if m.kind != PackKind::Content || m.id != want.id || m.version != want.version {
            return Err("its pack.json names another pack or version".into());
        }
        if !m.supports(vox_core::wire::PROTOCOL) {
            return Err("it is not made for this version of the game".into());
        }
        let total: u64 = m.files.iter().map(|f| f.size).sum();
        if m.files.len() > FILES_MAX || total > TOTAL_MAX {
            return Err("it is over the size limits".into());
        }
        for f in &m.files {
            // an unknown file is refused, not ignored (content-packs.md, i)
            if !content_path_ok(&f.path) {
                return Err(format!("{} is not a file a content pack may hold", f.path));
            }
            let cap = match f.path.as_str() {
                p if p.starts_with("blocks/tiles/") => TILE_MAX,
                "triggers.json" => TRIGGERS_MAX,
                p if p.starts_with("scripts/") => SCRIPT_MAX,
                _ => FILE_MAX,
            };
            if f.size > cap {
                return Err(format!("{} is over the size limit", f.path));
            }
        }
        Ok(m)
    }

    /// `pack.json` is good: keep what is already here and checks, and queue the rest.
    fn enter_files(&mut self, i: usize, pack_json: Vec<u8>, store: &mut dyn Store) -> Result<(), String> {
        let m = self.manifest(i, &pack_json).map_err(|e| self.why(i, &e))?;
        let hash = self.jobs[i].want.blake3.clone();
        let mut todo = VecDeque::new();
        for (n, f) in m.files.iter().enumerate() {
            let here = store.get(&hash, &f.path).is_some_and(|b| file_ok(&f.path, f.size, &f.sha256, &b));
            if !here {
                todo.push_back(n);
            }
        }
        let left = todo.len();
        self.jobs[i].phase = Phase::Files { m, todo, left };
        Ok(())
    }

    /// An answer came for `req`.
    fn got(&mut self, req: &Req, bytes: Vec<u8>, store: &mut dyn Store) -> Result<(), String> {
        let job = req.job;
        let hash = self.jobs[job].want.blake3.clone();
        match req.file {
            None => {
                self.manifest(job, &bytes).map_err(|e| self.why(job, &e))?;
                store.put(&hash, "pack.json", &bytes).map_err(|e| self.why(job, &e))?;
                self.enter_files(job, bytes, store)
            }
            Some(f) => {
                let Phase::Files { m, left, .. } = &mut self.jobs[job].phase else { return Ok(()) };
                let file = &m.files[f];
                let (path, ok) = (file.path.clone(), file_ok(&file.path, file.size, &file.sha256, &bytes));
                if ok {
                    *left -= 1;
                } else {
                    return Err(self.why(job, &format!("{path} does not match its hash or size")));
                }
                store.put(&hash, &path, &bytes).map_err(|e| self.why(job, &e))
            }
        }
    }

    /// Every file is here: read the block list and check it has the blocks the world counts on.
    fn finish(&mut self, i: usize, store: &mut dyn Store) -> Result<(), String> {
        let Phase::Files { m, .. } = &self.jobs[i].phase else { return Ok(()) };
        let has_blocks = m.files.iter().any(|f| f.path == "blocks.json");
        let want = self.jobs[i].want.clone();
        let blocks = if has_blocks {
            let text = store.get(&want.blake3, "blocks.json").and_then(|b| String::from_utf8(b).ok()).ok_or_else(|| self.why(i, "blocks.json can't be read"))?;
            Some(PackBlocks::parse(&want.id, &text).map_err(|e| self.why(i, &e))?)
        } else {
            None
        };
        // read only what the manifest lists, so a stray file in the store is never used
        let listed = |path: &str| m.files.iter().any(|f| f.path == path);
        let props = if listed("props/catalogue.json") {
            let catalogue = store.get(&want.blake3, "props/catalogue.json").ok_or_else(|| self.why(i, "props/catalogue.json can't be read"))?;
            let palette = if listed("props/palette.json") {
                // listed but unreadable: the same refusal as the catalogue, not a silent base palette
                Some(store.get(&want.blake3, "props/palette.json").ok_or_else(|| self.why(i, "props/palette.json can't be read"))?)
            } else {
                None
            };
            Some(PropFiles { catalogue, palette })
        } else {
            None
        };
        let n = blocks.as_ref().map_or(0, |b| b.names().len());
        if want.count.is_some_and(|c| usize::from(c) != n) {
            return Err(self.why(i, &format!("it has {n} blocks, the world counts on {}", want.count.unwrap_or(0))));
        }
        let root = store.root(&want.blake3);
        self.jobs[i].phase = Phase::Done(Loaded { id: want.id, blake3: want.blake3, blocks, root, props });
        Ok(())
    }
}

/// The paths a content pack may hold (content-packs.md, i): `pack.json`, `blocks.json`,
/// `blocks/tiles/<n>.png` (also `.height.png` and `.glow.png`), `props/catalogue.json`,
/// `props/palette.json`, `props/<32 hex>.voxp` or `.png`, `triggers.json`, and `scripts/<stem>.luau`.
/// A tile's `<n>` is 1 to 64 of `a-z`, `0-9` and `_`. Nothing else reaches a URL or a path here.
///
/// A script and `triggers.json` are fetched and checked like every other file, and never parsed or
/// run here: the server reads them when a world starts (content-packs.md, l), and a client only
/// needs to hold the same bytes the pack pins.
fn content_path_ok(p: &str) -> bool {
    let name = |s: &str| (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    // a schema 2 pack's look parts are kept with the rest; the client reads them from its own
    // installed packs, not from a world's requirement, so here they are only fetched and pinned
    if matches!(vox_dist::pack::part_of(p), Some(vox_dist::pack::Part::Look(_))) {
        return true;
    }
    if let Some(stem) = p.strip_prefix("scripts/").and_then(|r| r.strip_suffix(".luau")) {
        return vox_core::trigger::is_stem(stem);
    }
    if let Some(stem) = p.strip_prefix("blocks/tiles/").and_then(|r| r.strip_suffix(".png")) {
        return name(stem.strip_suffix(".height").or_else(|| stem.strip_suffix(".glow")).unwrap_or(stem));
    }
    if let Some(rest) = p.strip_prefix("props/") {
        let hex = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        return matches!(rest, "catalogue.json" | "palette.json") || rest.strip_suffix(".voxp").is_some_and(hex) || rest.strip_suffix(".png").is_some_and(hex);
    }
    matches!(p, "pack.json" | "blocks.json" | "triggers.json")
}

/// Whether `bytes` are the file the manifest pins: its size, its SHA-256, and for a block tile
/// a PNG header that says 128 by 128 (checked before any decode, so a small file can't expand
/// into a huge image).
fn file_ok(path: &str, size: u64, sha256: &str, bytes: &[u8]) -> bool {
    bytes.len() as u64 == size && sha256_hex(bytes) == sha256 && (!path.starts_with("blocks/tiles/") || !path.ends_with(".png") || tile_header_ok(bytes))
}

/// A PNG whose `IHDR` says [`TILE_PX`] by [`TILE_PX`].
fn tile_header_ok(b: &[u8]) -> bool {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let be = |i: usize| b.get(i..i + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]));
    b.starts_with(&SIG) && b.get(12..16) == Some(b"IHDR") && be(16) == Some(TILE_PX) && be(20) == Some(TILE_PX)
}

/// The world's merged palette for `refs` and the tile folders its packs are read from. `base_json`
/// is `data/blocks.json` and `base_names` the expanded palette (`vox_core::palette_names_with`).
/// Each pack's range is the one its `offset` says (`2048 + 255 * k`).
///
/// A pack the world gave no blocks (`count` 0, `offset` 0: a pack of props alone) has no range and
/// adds nothing here. The props of every loaded pack are made known to `crate::props` once the
/// merge has worked; no packs at all (the base set) clears them, so leaving a pack world drops its
/// props.
pub fn merge_loaded(base_json: &str, base_names: &[String], refs: &[PackRef], loaded: &[Loaded]) -> Result<(vox_core::pack::Merged, TileSources), String> {
    // `offset` 0 is only a props-only pack's, and `offset - offset(0)` would underflow for it
    let ks: serde_json::Map<String, serde_json::Value> = refs
        .iter()
        .filter(|r| r.count > 0)
        .map(|r| (r.id.clone(), serde_json::json!((usize::from(r.offset) - vox_core::pack::offset(0)) / vox_core::pack::RANGE)))
        .collect();
    let table: RangeTable = serde_json::from_value(serde_json::Value::Object(ks.clone())).map_err(|e| e.to_string())?;
    let with_blocks: Vec<&Loaded> = loaded.iter().filter(|l| ks.contains_key(&l.id)).collect();
    let blocks: Vec<PackBlocks> = with_blocks.iter().filter_map(|l| l.blocks.clone()).collect();
    let merged = merge(base_json, base_names, &table, &blocks)?;
    let mut sources = TileSources::base_only();
    sources.packs = with_blocks.iter().filter(|l| l.blocks.is_some()).map(|l| (l.id.clone(), l.root.join("blocks").join("tiles"))).collect();
    crate::props::use_packs(loaded);
    Ok((merged, sources))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vox_dist::pack::pack_hash;

    /// Files by URL, answering on the next poll.
    #[derive(Default)]
    pub struct FakeNet {
        pub files: HashMap<String, Vec<u8>>,
        pub asked: Vec<String>,
        pub ready: Vec<Answer>,
    }

    impl Fetcher for FakeNet {
        fn start(&mut self, url: &str, _max: usize) {
            self.asked.push(url.to_string());
            let a = self.files.get(url).cloned().ok_or_else(|| "404".to_string());
            self.ready.push((url.to_string(), a));
        }

        fn poll(&mut self) -> Vec<Answer> {
            std::mem::take(&mut self.ready)
        }
    }

    #[derive(Default)]
    pub struct MemStore(pub HashMap<(String, String), Vec<u8>>);

    impl Store for MemStore {
        fn get(&self, hash: &str, path: &str) -> Option<Vec<u8>> {
            self.0.get(&(hash.to_string(), path.to_string())).cloned()
        }
        fn put(&mut self, hash: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
            self.0.insert((hash.to_string(), path.to_string()), bytes.to_vec());
            Ok(())
        }
        fn root(&self, hash: &str) -> PathBuf {
            PathBuf::from("mem").join(hash)
        }
    }

    /// A 128 x 128 RGBA PNG of one colour.
    pub fn png_of(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 128, 128);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = (0..128 * 128).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
        enc.write_header().unwrap().write_image_data(&data).unwrap();
        out
    }

    /// Pack `cave-stone` 1.0.0 with two blocks, as a (hash, URL -> bytes) set the fake directory serves.
    pub fn cave_stone() -> (String, HashMap<String, Vec<u8>>) {
        let blocks = br#"{"blocks":[{"name":"rock","top":"rock"},{"name":"vein","top":"rock","side":"vein"}]}"#.to_vec();
        let tiles = [("rock", png_of([255, 0, 0])), ("vein", png_of([0, 0, 255]))];
        let mut files = vec![("blocks.json".to_string(), blocks)];
        files.extend(tiles.into_iter().map(|(n, b)| (format!("blocks/tiles/{n}.png"), b)));
        let listed: Vec<String> = files.iter().map(|(p, b)| format!(r#"{{"path":"{p}","sha256":"{}","size":{}}}"#, sha256_hex(b), b.len())).collect();
        let pack_json = format!(
            r#"{{"schema":1,"id":"cave-stone","version":"1.0.0","kind":"content","name":"Cave stone","protocol":{{"min":16,"max":{}}},"files":[{}]}}"#,
            vox_core::wire::PROTOCOL,
            listed.join(",")
        )
        .into_bytes();
        let hash = pack_hash(&pack_json);
        let mut served = HashMap::new();
        served.insert(format!("https://dir/api/packs/{hash}/files/pack.json"), pack_json);
        for (p, b) in files {
            served.insert(format!("https://dir/api/packs/{hash}/files/{p}"), b);
        }
        (hash, served)
    }

    pub fn want(hash: &str, count: Option<u16>) -> Want {
        Want { id: "cave-stone".into(), version: "1.0.0".into(), blake3: hash.into(), count }
    }

    /// Polls until the load is not pending (the fake answers at once, so a few rounds).
    pub fn run(l: &mut Loader, net: &mut FakeNet, store: &mut MemStore) -> Poll {
        for i in 0..50 {
            match l.poll(net, store, i as f64) {
                Poll::Pending => {}
                done => return done,
            }
        }
        Poll::Pending
    }

    #[test]
    fn a_good_pack_is_fetched_checked_and_kept() {
        let (hash, served) = cave_stone();
        let mut net = FakeNet { files: served, ..Default::default() };
        let mut store = MemStore::default();
        let mut l = Loader::new(vec![want(&hash, Some(2))], "https://dir".into(), 0.0).unwrap();
        let Poll::Done(loaded) = run(&mut l, &mut net, &mut store) else { panic!("not done") };
        assert_eq!(loaded[0].blocks.as_ref().unwrap().names(), ["rock", "vein"]);
        assert_eq!(net.asked.len(), 4, "pack.json, blocks.json and two tiles");
        assert!(store.get(&hash, "blocks/tiles/rock.png").is_some());
        // a second load finds everything in the store and asks for nothing
        let mut net2 = FakeNet::default();
        let mut l = Loader::new(vec![want(&hash, Some(2))], "https://dir".into(), 0.0).unwrap();
        assert!(matches!(run(&mut l, &mut net2, &mut store), Poll::Done(_)));
        assert!(net2.asked.is_empty());
    }

    #[test]
    fn merging_gives_names_at_the_offset() {
        let (hash, served) = cave_stone();
        let mut net = FakeNet { files: served, ..Default::default() };
        let mut l = Loader::new(vec![want(&hash, Some(2))], "https://dir".into(), 0.0).unwrap();
        let Poll::Done(loaded) = run(&mut l, &mut net, &mut MemStore::default()) else { panic!() };
        let r = PackRef { id: "cave-stone".into(), version: "1.0.0".into(), blake3: hash, offset: 2048, count: 2 };
        let base = include_str!("../../../data/blocks.json");
        let names = vox_core::palette_names_with(base, include_str!("../../../data/shapes.json")).unwrap();
        let (merged, sources) = merge_loaded(base, &names, &[r], &loaded).unwrap();
        assert_eq!(merged.names[2047], "cave-stone:rock"); // id 2048
        assert_eq!(merged.names[2048], "cave-stone:vein"); // id 2049
        assert!(merged.names[names.len()].is_empty(), "a hole between the base and the range");
        assert_eq!(sources.packs[0].0, "cave-stone");
    }

    #[test]
    fn a_wrong_pack_json_hash_is_refused() {
        let (hash, mut served) = cave_stone();
        let url = format!("https://dir/api/packs/{hash}/files/pack.json");
        served.get_mut(&url).unwrap().push(b' ');
        let mut net = FakeNet { files: served, ..Default::default() };
        let mut l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap();
        let Poll::Failed(why) = run(&mut l, &mut net, &mut MemStore::default()) else { panic!("should refuse") };
        assert!(why.contains("`cave-stone`") && why.contains("hash"), "{why}");
    }

    #[test]
    fn a_file_with_the_wrong_sha256_is_refused() {
        let (hash, mut served) = cave_stone();
        // same size, other bytes
        let url = format!("https://dir/api/packs/{hash}/files/blocks.json");
        let b = served.get_mut(&url).unwrap();
        b[3] = b'x';
        let mut net = FakeNet { files: served, ..Default::default() };
        let mut store = MemStore::default();
        let mut l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap();
        let Poll::Failed(why) = run(&mut l, &mut net, &mut store) else { panic!("should refuse") };
        assert!(why.contains("blocks.json") && why.contains("hash"), "{why}");
        assert!(store.get(&hash, "blocks.json").is_none(), "the bad file is not kept");
    }

    #[test]
    fn a_missing_file_and_a_wrong_block_count_are_refused() {
        let (hash, served) = cave_stone();
        let mut gone = served.clone();
        gone.remove(&format!("https://dir/api/packs/{hash}/files/blocks/tiles/vein.png"));
        let mut l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap();
        let Poll::Failed(why) = run(&mut l, &mut FakeNet { files: gone, ..Default::default() }, &mut MemStore::default()) else { panic!() };
        assert!(why.contains("couldn't fetch"), "{why}");
        let mut l = Loader::new(vec![want(&hash, Some(3))], "https://dir".into(), 0.0).unwrap();
        let Poll::Failed(why) = run(&mut l, &mut FakeNet { files: served, ..Default::default() }, &mut MemStore::default()) else { panic!() };
        assert!(why.contains("2 blocks"), "{why}");
    }

    #[test]
    fn a_silent_directory_times_out() {
        struct Mute;
        impl Fetcher for Mute {
            fn start(&mut self, _: &str, _: usize) {}
            fn poll(&mut self) -> Vec<Answer> {
                Vec::new()
            }
        }
        let (hash, _) = cave_stone();
        let mut l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap();
        let mut store = MemStore::default();
        assert!(matches!(l.poll(&mut Mute, &mut store, 1.0), Poll::Pending));
        assert!(matches!(l.poll(&mut Mute, &mut store, REQUEST_S + 2.0), Poll::Failed(_)));
    }

    #[test]
    fn lists_over_the_cap_or_with_repeats_are_refused() {
        let (hash, _) = cave_stone();
        let many: Vec<Want> = (0..=MAX_PACKS).map(|k| Want { id: format!("pack-{k}"), blake3: format!("{k:0>64}"), ..want(&hash, None) }).collect();
        assert!(Loader::new(many, String::new(), 0.0).is_err());
        assert!(Loader::new(vec![want(&hash, None), want(&hash, None)], String::new(), 0.0).is_err());
    }

    #[test]
    fn tile_headers_must_say_128_by_128() {
        assert!(tile_header_ok(&png_of([1, 2, 3])));
        let mut small = Vec::new();
        let mut enc = png::Encoder::new(&mut small, 8, 8);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&[0; 8 * 8 * 4]).unwrap();
        assert!(!tile_header_ok(&small));
        assert!(!tile_header_ok(b"not a png"));
    }

    #[test]
    fn only_four_requests_are_in_flight_at_once() {
        struct Mute(usize);
        impl Fetcher for Mute {
            fn start(&mut self, _: &str, _: usize) {
                self.0 += 1;
            }
            fn poll(&mut self) -> Vec<Answer> {
                Vec::new()
            }
        }
        let (hash, _) = cave_stone();
        let many: Vec<Want> = (0..9).map(|k| Want { id: format!("pack-{k}"), blake3: format!("{k:0>64}"), ..want(&hash, None) }).collect();
        let mut l = Loader::new(many, "https://dir".into(), 0.0).unwrap();
        let mut net = Mute(0);
        assert!(matches!(l.poll(&mut net, &mut MemStore::default(), 0.0), Poll::Pending));
        assert_eq!(net.0, IN_FLIGHT, "the other packs' pack.json wait their turn");
    }

    #[test]
    fn a_load_can_be_given_a_shorter_time() {
        struct Mute;
        impl Fetcher for Mute {
            fn start(&mut self, _: &str, _: usize) {}
            fn poll(&mut self) -> Vec<Answer> {
                Vec::new()
            }
        }
        let (hash, _) = cave_stone();
        let mut l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap().within(TRAVEL_S);
        let mut store = MemStore::default();
        assert!(matches!(l.poll(&mut Mute, &mut store, 1.0), Poll::Pending));
        let Poll::Failed(why) = l.poll(&mut Mute, &mut store, TRAVEL_S + 1.0) else { panic!("should fail") };
        assert!(why.contains("too long"), "{why}");
    }

    #[test]
    fn only_the_paths_of_a_content_pack_are_allowed() {
        let hex = "0123456789abcdef0123456789abcdef";
        for ok in ["pack.json", "blocks.json", "blocks/tiles/rock.png", "blocks/tiles/rock.height.png", "blocks/tiles/rock.glow.png", "props/catalogue.json", "props/palette.json"] {
            assert!(content_path_ok(ok), "{ok}");
        }
        assert!(content_path_ok(&format!("props/{hex}.voxp")) && content_path_ok(&format!("props/{hex}.png")));
        assert!(content_path_ok("scripts/x.luau") && content_path_ok("triggers.json"));
        for bad in ["scripts/../x.luau", "scripts/X.luau", "scripts/x.lua", "scripts/a/b.luau", "shaders/x.wgsl", "blocks/tiles/Rock.png", "blocks/tiles/a?b.png", "blocks/tiles/a#b.png", "blocks/tiles/a%2e.png", "blocks/tiles/.png", "props/abc.voxp", "other.json", "blocks/tiles/x.jpg"] {
            assert!(!content_path_ok(bad), "{bad}");
        }
    }

    #[test]
    fn a_pack_for_another_protocol_or_with_an_unknown_file_is_refused() {
        let (hash, served) = cave_stone();
        let l = Loader::new(vec![want(&hash, None)], "https://dir".into(), 0.0).unwrap();
        let json = served[&format!("https://dir/api/packs/{hash}/files/pack.json")].clone();
        assert!(l.manifest(0, &json).is_ok());
        // a changed pack.json is another hash, so these are checked on a loader that names that hash
        let other = |from: &str, to: &str| {
            let j = String::from_utf8(json.clone()).unwrap().replace(from, to).into_bytes();
            let h = vox_dist::pack::pack_hash(&j);
            (Loader::new(vec![want(&h, None)], "https://dir".into(), 0.0).unwrap(), j)
        };
        let now = vox_core::wire::PROTOCOL;
        // a pack for a newer protocol, and one for an older one
        for (min, max) in [(now + 1, now + 1), (15, now - 1)] {
            let (l, j) = other(&format!(r#""min":16,"max":{now}"#), &format!(r#""min":{min},"max":{max}"#));
            assert!(l.manifest(0, &j).unwrap_err().contains("version of the game"), "{min}..{max}");
        }
        let (l, j) = other("blocks/tiles/rock.png", "shaders/rock.wgsl");
        assert!(l.manifest(0, &j).unwrap_err().contains("not a file"));
    }

    #[test]
    fn a_pack_script_or_triggers_file_over_its_cap_is_refused_by_the_client() {
        let (hash, served) = cave_stone();
        let json = served[&format!("https://dir/api/packs/{hash}/files/pack.json")].clone();
        let sha = sha256_hex(b"x");
        for (path, cap) in [
            ("scripts/x.luau", SCRIPT_MAX),
            ("triggers.json", TRIGGERS_MAX),
        ] {
            // the pack lists the file at `size`; the client checks the size before it fetches anything
            let with_size = |size: u64| {
                let entry = format!(r#"{{"path":"{path}","sha256":"{sha}","size":{size}}}"#);
                let j = String::from_utf8(json.clone())
                    .unwrap()
                    .replace("}]}", &format!("}},{entry}]}}"))
                    .into_bytes();
                let l = Loader::new(vec![want(&pack_hash(&j), None)], "https://dir".into(), 0.0)
                    .unwrap();
                (l, j)
            };
            let (l, j) = with_size(cap);
            assert!(l.manifest(0, &j).is_ok(), "{path} at its cap");
            let (l, j) = with_size(cap + 1);
            assert!(l.manifest(0, &j).unwrap_err().contains("over the size limit"), "{path}");
        }
    }

    /// Pack `props-only` 1.0.0: no blocks, a catalogue with one prop (hash `[0xEE; 16]`) and a palette.
    fn props_only() -> (String, HashMap<String, Vec<u8>>) {
        let mut cat = vox_format::prop::Catalogue::default();
        let entry = vox_format::prop::CatalogueEntry { hash: vox_format::Hash([0xEE; 16]), name: "Crate".into(), tags: vec![] };
        cat.props.insert("crate".into(), entry);
        let files = vec![
            ("props/catalogue.json".to_string(), cat.encode().unwrap()),
            ("props/palette.json".to_string(), br#"{"1":{"version":1,"materials":[]}}"#.to_vec()),
        ];
        let listed: Vec<String> = files.iter().map(|(p, b)| format!(r#"{{"path":"{p}","sha256":"{}","size":{}}}"#, sha256_hex(b), b.len())).collect();
        let pack_json = format!(
            r#"{{"schema":1,"id":"props-only","version":"1.0.0","kind":"content","name":"Props","protocol":{{"min":16,"max":{}}},"files":[{}]}}"#,
            vox_core::wire::PROTOCOL,
            listed.join(",")
        )
        .into_bytes();
        let hash = pack_hash(&pack_json);
        let mut served = HashMap::new();
        served.insert(format!("https://dir/api/packs/{hash}/files/pack.json"), pack_json);
        for (p, b) in files {
            served.insert(format!("https://dir/api/packs/{hash}/files/{p}"), b);
        }
        (hash, served)
    }

    #[test]
    fn a_props_only_pack_loads_with_its_prop_files_and_merges_no_blocks() {
        let (hash, served) = props_only();
        let mut net = FakeNet { files: served, ..Default::default() };
        let mut store = MemStore::default();
        let mut w = want(&hash, Some(0));
        w.id = "props-only".into();
        let mut l = Loader::new(vec![w], "https://dir".into(), 0.0).unwrap();
        let Poll::Done(loaded) = run(&mut l, &mut net, &mut store) else { panic!("not done") };
        assert!(loaded[0].blocks.is_none());
        let files = loaded[0].props.as_ref().expect("its prop files");
        assert!(vox_format::prop::Catalogue::decode(&files.catalogue).is_ok());
        assert!(files.palette.is_some());
        // the server announces it with no range; merging it adds no block and does not underflow
        let r = PackRef { id: "props-only".into(), version: "1.0.0".into(), blake3: hash.clone(), offset: 0, count: 0 };
        let base = include_str!("../../../data/blocks.json");
        let names = vox_core::palette_names_with(base, include_str!("../../../data/shapes.json")).unwrap();
        let (merged, sources) = merge_loaded(base, &names, &[r], &loaded).unwrap();
        let (plain, _) = merge_loaded(base, &names, &[], &[]).unwrap();
        assert_eq!(merged.names, plain.names);
        assert!(sources.packs.is_empty());
        // a world that counts on blocks from a pack that has none is refused
        let mut l = Loader::new(vec![Want { id: "props-only".into(), ..want(&hash, Some(1)) }], "https://dir".into(), 0.0).unwrap();
        assert!(matches!(run(&mut l, &mut FakeNet { files: props_only().1, ..Default::default() }, &mut MemStore::default()), Poll::Failed(_)));
    }
}
