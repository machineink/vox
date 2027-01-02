//! The pack folder a server reads its packs from (signed-packs.md sections 4 and 6): files named
//! by their BLAKE3 hash (`<hash>`), signed manifests named by their pack id, head pointers at
//! `heads/<publisher hex>/<name>`, and the high-water marks in `highwater`. A reference is
//! resolved to one manifest, which is verified, accepted and checked against the mark before any
//! of its files is opened; the mark moves up only after all of that passes. What the folder lacks
//! is fetched by [`PackStore::fetch`] over `https` (signed-packs.md sections 4 and 10), through
//! the [`Fetcher`] trait so tests use a fake; nothing is stored until it passes the same checks.
//! The marks are read again under a process-wide lock on every write, so any number of stores on
//! one folder in one process agree: a store opened earlier cannot write an older mark over a newer.

use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use reqwest::{Url, header::LOCATION, redirect::Policy};

use vox_core::signed_pack::{
    self, FileCheck, HighWater, MAX_BODY_BYTES, MAX_LIST_BYTES, MAX_MARK_BYTES, PackRef, PackUse, Trust,
    Verified, check_name, key_hex, verify_list,
};

/// The Ed25519 signature at the end of a signed manifest. `vox_core::signed_pack` keeps its own copy
/// private, so the folder reader states it again for the read cap.
const SIG_BYTES: u64 = 64;

/// The high-water file, beside the pack files.
const HIGHWATER: &str = "highwater";

/// The publisher list's cached file, beside the pack files: the signed bytes last verified.
const PUBLISHERS: &str = "publishers";

/// A publisher list more than this many seconds past its `issued` is not trusted for anyone but the
/// official key (signed-packs.md section 5: 30 days, proposed there).
const LIST_MAX_AGE: u64 = 30 * 24 * 60 * 60;

/// The built-in official host (signed-packs.md section 4 names it). Official packs' head pointers
/// come only from here, and their files are tried here first.
pub const OFFICIAL_HOST: &str = "https://vox.fail/packs";

/// Time caps (section 10): ten seconds to connect, ten minutes for one file. Section 10 marks them
/// proposed; they are used as written.
const CONNECT_CAP: Duration = Duration::from_secs(10);
const FILE_CAP: Duration = Duration::from_secs(600);

/// The longest wait for the headers, or for one read of the body (reqwest's client timeout covers
/// both). A host that goes quiet for this long is given up on. The whole body is capped by
/// [`FILE_CAP`] through [`DeadlineReader`], since a host sending a byte at a time would otherwise
/// keep a body going for ever.
const READ_CAP: Duration = Duration::from_secs(30);

/// Redirects followed for one file, each under the same address rules (section 10).
const MAX_REDIRECTS: usize = 3;

/// Serialises the read, check and write of the marks within this process. Each write re-reads the
/// marks under this lock, so a store opened earlier cannot write an older mark over a newer one.
/// Writes are rare, so one lock serves every folder.
static MARKS_LOCK: Mutex<()> = Mutex::new(());

/// Counts the temporary files made here, so two writes never share a temporary name.
static TMP_COUNT: AtomicU64 = AtomicU64::new(0);

/// A folder of packs. It keeps no copy of the high-water marks: each load reads them from the
/// folder under [`MARKS_LOCK`], so any number of stores on one folder agree.
pub struct PackStore {
    dir: PathBuf,
}

impl PackStore {
    /// Opens the folder, made if missing, and checks that its marks read back. A missing
    /// `highwater` file means no marks yet. A file that does not read back as the marks
    /// `HighWater::to_text` writes is an error: treating it as empty would let an old manifest in
    /// again.
    pub fn open(dir: &Path) -> Result<PackStore, String> {
        fs::create_dir_all(dir)
            .map_err(|e| format!("can't make the pack folder {}: {e}", dir.display()))?;
        read_marks(dir)?;
        Ok(PackStore {
            dir: dir.to_path_buf(),
        })
    }

    /// Loads the pack a reference names: the file named by its pin, or else the head pointer of
    /// its publisher and name. The steps run in this order, each before the next relies on it:
    /// the manifest is read with a size cap and verified (its publisher trusted, its signature
    /// checked); `accepts` takes it for the reference (publisher, name, pin or minimum version);
    /// the high-water mark refuses it if it is below what this store has accepted; each of its
    /// files is streamed through [`FileCheck`], and a missing one is named. Only then does the
    /// mark move up: under [`MARKS_LOCK`] it is read again, checked and written to disk, so a
    /// refused pack never moves the mark.
    pub fn load(&mut self, r: &PackRef, trust: &Trust) -> Result<Loaded, String> {
        // the name becomes a path under heads/, so it is checked before it is joined
        check_name(&r.name)?;
        let manifest_path = self.manifest_path(r);
        let bytes = read_capped(&manifest_path, MAX_BODY_BYTES as u64 + SIG_BYTES)
            .map_err(|e| format!("{}: no manifest in the pack folder ({e})", r.name))?;
        let v = signed_pack::verify(&bytes, |k| trust.trusts(k))?;
        signed_pack::accepts(r, &v, trust)?;
        // a cheap refusal before any file is read; the same check runs again under the lock below
        read_marks(&self.dir)?.check(&v)?;
        for e in v.manifest.entries.iter().filter(|e| server_reads(e)) {
            self.check_entry(e)?;
        }
        // the marks are read again here, under the lock, right before the check and the write, so a
        // copy taken earlier (by this store or another on the folder) can never lower a mark
        let _guard = MARKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut marks = read_marks(&self.dir)?;
        marks.check(&v)?;
        marks.note(&v);
        write_atomic(&self.dir.join(HIGHWATER), marks.to_text().as_bytes())?;
        Ok(Loaded {
            verified: v,
            dir: self.dir.clone(),
        })
    }

    /// Loads the pack a reference names, fetching what the folder lacks first (signed-packs.md
    /// section 4). The manifest comes from the first base whose bytes verify and are accepted: for
    /// a pin, the official host (official packs only), then the reference's `urls`; for a head, the
    /// official host (official packs) or the reference's `urls`. A head is asked for on every call,
    /// since it is how the newest version is found; when no host gives a good one, the folder's
    /// head is used. Each file the folder lacks, or holds damaged, is fetched from the official host
    /// (official packs), the reference's `urls`, then the manifest's `mirrors`, and is written only
    /// once [`FileCheck`] passes. The head or pin file is written last, after every file is in
    /// place, and then the pack goes through [`PackStore::load`], so a fetched pack is checked the
    /// same way as one already in the folder.
    pub fn fetch(
        &mut self,
        r: &PackRef,
        trust: &Trust,
        net: &dyn Fetcher,
    ) -> Result<Loaded, String> {
        check_name(&r.name)?;
        let official = is_official(r, trust);
        match self.fetch_manifest(r, trust, official, net)? {
            Some((v, bytes)) => {
                self.fetch_files(r, &v, official, net)?;
                self.store_manifest(r, &v, &bytes)?;
            }
            None => {
                // the folder holds this manifest already, but not necessarily its files: a file
                // it lacks or holds damaged is repaired from the hosts, as for a new pack
                let bytes = read_capped(&self.manifest_path(r), MAX_BODY_BYTES as u64 + SIG_BYTES)?;
                let v = self.verify_manifest(r, trust, &bytes)?;
                self.fetch_files(r, &v, official, net)?;
            }
        }
        self.load(r, trust)
    }

    /// The file in this folder that holds the manifest `r` names: its pin's file, or the head of
    /// its publisher and name.
    fn manifest_path(&self, r: &PackRef) -> PathBuf {
        match r.pin {
            Some(pin) => self.dir.join(pin.to_hex()),
            None => self
                .dir
                .join("heads")
                .join(key_hex(&r.publisher))
                .join(&r.name),
        }
    }

    /// The manifest for `r` from the hosts, verified and accepted, with its bytes. `None` when there
    /// is nothing to fetch: a pin the folder already holds, or a head no host gave (the folder's head
    /// is then loaded, and [`PackStore::load`] checks it).
    fn fetch_manifest(
        &self,
        r: &PackRef,
        trust: &Trust,
        official: bool,
        net: &dyn Fetcher,
    ) -> Result<Option<(Verified, Vec<u8>)>, String> {
        let head = self
            .dir
            .join("heads")
            .join(key_hex(&r.publisher))
            .join(&r.name);
        let (rel, bases): (String, Vec<&str>) = match r.pin {
            Some(pin) => {
                if self.dir.join(pin.to_hex()).is_file() {
                    return Ok(None);
                }
                let mut bases = Vec::new();
                if official {
                    bases.push(OFFICIAL_HOST);
                }
                bases.extend(r.urls.iter().map(String::as_str));
                (pin.to_hex(), bases)
            }
            None => {
                let rel = format!("heads/{}/{}", key_hex(&r.publisher), r.name);
                // a head of an official pack comes from the built-in host only (section 4), so a
                // world's owner cannot steer which official version is the newest
                let bases = if official {
                    vec![OFFICIAL_HOST]
                } else {
                    r.urls.iter().map(String::as_str).collect()
                };
                (rel, bases)
            }
        };
        let mut last = String::from("no host to ask");
        for base in bases {
            let url = join_url(base, &rel);
            // a manifest is at most the body cap plus its signature, as in `load`
            let bytes = match net.get(&url, MAX_BODY_BYTES as u64 + SIG_BYTES) {
                Ok(bytes) => bytes,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            match self.verify_manifest(r, trust, &bytes) {
                Ok(v) => return Ok(Some((v, bytes))),
                Err(e) => last = format!("{url}: {e}"),
            }
        }
        if r.pin.is_none() && head.is_file() {
            return Ok(None);
        }
        Err(format!("{}: no manifest from any host ({last})", r.name))
    }

    /// The three checks a manifest must pass before it is written: it verifies, it is accepted for
    /// the reference, and it is not below the high-water mark. [`PackStore::load`] runs the same.
    fn verify_manifest(
        &self,
        r: &PackRef,
        trust: &Trust,
        bytes: &[u8],
    ) -> Result<Verified, String> {
        let v = signed_pack::verify(bytes, |k| trust.trusts(k))?;
        signed_pack::accepts(r, &v, trust)?;
        read_marks(&self.dir)?.check(&v)?;
        Ok(v)
    }

    /// Fetches each file the folder lacks or holds damaged, and writes it once it passes
    /// [`FileCheck`]. A file that no base gives is named, and nothing more is written.
    fn fetch_files(
        &self,
        r: &PackRef,
        v: &Verified,
        official: bool,
        net: &dyn Fetcher,
    ) -> Result<(), String> {
        for e in v.manifest.entries.iter().filter(|e| server_reads(e)) {
            if self.check_entry(e).is_ok() {
                continue;
            }
            let hex = key_hex(&e.hash);
            let mut bases: Vec<&str> = Vec::new();
            if official {
                bases.push(OFFICIAL_HOST);
            }
            bases.extend(r.urls.iter().map(String::as_str));
            bases.extend(v.manifest.mirrors.iter().map(String::as_str));
            let mut last = String::from("no host to ask");
            let mut got = None;
            for base in bases {
                let url = join_url(base, &hex);
                // at most len + 1 bytes: a longer body fails the length check below
                let bytes = match net.get(&url, e.len.saturating_add(1)) {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        last = err;
                        continue;
                    }
                };
                match signed_pack::check_file(e, &bytes) {
                    Ok(()) => {
                        got = Some(bytes);
                        break;
                    }
                    Err(err) => last = format!("{url}: {err}"),
                }
            }
            let bytes =
                got.ok_or_else(|| format!("{}: the file {hex} is missing ({last})", e.path))?;
            write_atomic(&self.dir.join(&hex), &bytes)?;
        }
        Ok(())
    }

    /// Writes a verified manifest under its id, and as the head of its publisher and name when it
    /// came from a head. Called only once its files are all in place.
    fn store_manifest(&self, r: &PackRef, v: &Verified, bytes: &[u8]) -> Result<(), String> {
        write_atomic(&self.dir.join(v.id.to_hex()), bytes)?;
        if r.pin.is_none() {
            let head = self
                .dir
                .join("heads")
                .join(key_hex(&r.publisher))
                .join(&r.name);
            let parent = head.parent().unwrap_or(&self.dir);
            fs::create_dir_all(parent)
                .map_err(|e| format!("can't make {}: {e}", parent.display()))?;
            write_atomic(&head, bytes)?;
        }
        Ok(())
    }

    /// Streams one entry's file through its length and hash check. The file is read in pieces, so
    /// a file longer than its entry says is refused as soon as it passes that length.
    fn check_entry(&self, e: &signed_pack::Entry) -> Result<(), String> {
        let hex = key_hex(&e.hash);
        let mut f = File::open(self.dir.join(&hex)).map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                format!(
                    "the file {hex} for {} is missing from the pack folder",
                    e.path
                )
            } else {
                format!("can't open {hex} for {}: {err}", e.path)
            }
        })?;
        let mut check = FileCheck::new(e);
        let mut buf = [0u8; 64 << 10];
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|err| format!("can't read {hex} for {}: {err}", e.path))?;
            if n == 0 {
                break;
            }
            check
                .update(&buf[..n])
                .map_err(|err| format!("{}: {err}", e.path))?;
        }
        check.finish().map_err(|err| format!("{}: {err}", e.path))
    }
}

/// A pack that loaded and verified. Its files stay in the folder; [`Loaded::file`] reads one and
/// checks it again, since the folder may change after the load.
#[derive(Debug)]
pub struct Loaded {
    pub verified: Verified,
    dir: PathBuf,
}

impl Loaded {
    /// The bytes of the file at logical path `path` (`textures/a.png`), checked against its entry.
    /// Refused if the pack has no such path, or the file is missing or no longer matches.
    pub fn file(&self, path: &str) -> Result<Vec<u8>, String> {
        let e = self
            .verified
            .manifest
            .entries
            .iter()
            .find(|e| e.path == path)
            .ok_or_else(|| {
                format!(
                    "the pack {} has no file {path}",
                    self.verified.manifest.name
                )
            })?;
        let hex = key_hex(&e.hash);
        // the entry's length is capped when the manifest is decoded, so this read is bounded
        let bytes =
            read_capped(&self.dir.join(&hex), e.len).map_err(|err| format!("{path}: {err}"))?;
        signed_pack::check_file(e, &bytes).map_err(|err| format!("{path}: {err}"))?;
        Ok(bytes)
    }
}

/// The marks in the folder's `highwater` file: none if the file is missing, an error if it is
/// damaged. At most `MAX_MARK_BYTES + 1` bytes are read; `from_text` refuses a longer file.
fn read_marks(dir: &Path) -> Result<HighWater, String> {
    let path = dir.join(HIGHWATER);
    match File::open(&path) {
        Ok(f) => {
            let mut text = String::new();
            // one byte past the cap, so an oversized file is refused by `from_text`, not read whole
            f.take(MAX_MARK_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|e| format!("can't read {}: {e}", path.display()))?;
            HighWater::from_text(&text)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(HighWater::default()),
        Err(e) => Err(format!("can't open {}: {e}", path.display())),
    }
}

/// Reads a file of at most `cap` bytes. A longer one is refused, and at most `cap + 1` bytes are
/// ever read.
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let f = File::open(path).map_err(|e| format!("can't open {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    f.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    if bytes.len() as u64 > cap {
        return Err(format!("{} is longer than {cap} bytes", path.display()));
    }
    Ok(bytes)
}

/// Whether a reference's pack is official: signed by the official key, or by the key that succeeds
/// it. Official packs' heads come only from the built-in host (section 4), so a successor counts.
fn is_official(r: &PackRef, trust: &Trust) -> bool {
    r.publisher == trust.official || trust.speaks_for(&trust.official, &r.publisher)
}

/// `base` and `rel` joined by one slash; `base` may or may not end in one.
fn join_url(base: &str, rel: &str) -> String {
    format!("{}/{rel}", base.trim_end_matches('/'))
}

/// Gets the bytes at a URL: at most `max_bytes` of them, and a longer body is an error, not a cut.
/// The network sits behind this trait so the fetching rules can be tested with a fake. `Sync`, so
/// that `open_world` can call it from its own thread.
pub trait Fetcher: Sync {
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String>;
}

/// The network fetcher (section 10). `allow_loopback` is `--signed-packs-allow-loopback`, for local play:
/// with it, loopback addresses may be fetched from, over http as well. It blocks while it fetches,
/// `open_world` calls it from a plain thread, so the caller may be async.
pub struct HttpsFetcher {
    pub allow_loopback: bool,
}

impl Fetcher for HttpsFetcher {
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        follow(
            url,
            max_bytes,
            self.allow_loopback,
            &system_resolve,
            &mut send_once,
        )
    }
}

/// Fetches the publisher list from the directory (`--directory-url`). The directory address is the
/// operator's own configuration, not data a world names, so it is not held to the pack fetcher's
/// address rules ([`HttpsFetcher`]): plain http is allowed, and loopback too, since a directory on
/// the same machine is how deploy/docker/host.args runs it. The list is signed by the official key,
/// and that is what is checked, whatever address it came from. No proxy and no redirect, so the
/// address the operator wrote is the one asked. It blocks, so it runs on the plain thread
/// [`open_world`] uses, never on the runtime.
pub struct DirectoryFetcher;

/// The whole list fetch, body included, once per world open.
const DIRECTORY_CAP: Duration = Duration::from_secs(30);

impl Fetcher for DirectoryFetcher {
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        let parsed = Url::parse(url).map_err(|e| format!("bad URL {url}: {e}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(format!("{url}: the directory is reached over http or https only"));
        }
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(CONNECT_CAP)
            .timeout(DIRECTORY_CAP)
            .build()
            .map_err(|e| format!("can't start a connection: {e}"))?;
        let resp = client
            .get(parsed)
            .send()
            .map_err(|e| format!("{url}: request failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("{url}: HTTP {status}"));
        }
        // the client's timeout covers the headers and each read, not the whole body: the deadline
        // bounds the body as the pack fetcher's does
        read_body(DeadlineReader { inner: resp, deadline: Instant::now() + DIRECTORY_CAP }, max_bytes)
    }
}

/// How a host name becomes addresses: the system resolver, or a fake in tests.
type Resolver<'a> = dyn Fn(&str, u16) -> Result<Vec<IpAddr>, String> + 'a;

/// One request: its URL, the addresses it may connect to, the body cap, and the time left.
type Sender<'a> = dyn FnMut(&Url, &[SocketAddr], u64, Duration) -> Result<Reply, String> + 'a;

/// What one request came back with, before any redirect is followed.
enum Reply {
    Body(Vec<u8>),
    Redirect(String),
}

/// Fetches `start`, and the redirects it leads to, under the same rules. Each URL's addresses are
/// checked before a request goes to it, and the request is sent to the checked addresses only, so
/// a name cannot answer again with another address. `send` makes one request and is given the time
/// left for the whole file.
fn follow(
    start: &str,
    max_bytes: u64,
    allow_loopback: bool,
    resolve: &Resolver<'_>,
    send: &mut Sender<'_>,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + FILE_CAP;
    let mut url = Url::parse(start).map_err(|e| format!("bad URL {start}: {e}"))?;
    let mut redirects = 0;
    loop {
        let addrs = checked_addrs(&url, allow_loopback, resolve)?;
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                format!(
                    "{start}: no answer within {} minutes",
                    FILE_CAP.as_secs() / 60
                )
            })?;
        match send(&url, &addrs, max_bytes, left)? {
            Reply::Body(bytes) => return Ok(bytes),
            Reply::Redirect(to) => {
                redirects += 1;
                if redirects > MAX_REDIRECTS {
                    return Err(format!("{start}: more than {MAX_REDIRECTS} redirects"));
                }
                url = url
                    .join(&to)
                    .map_err(|e| format!("bad redirect to {to}: {e}"))?;
            }
        }
    }
}

/// The addresses a URL may be fetched from, or why not. The scheme must be https, or http to a
/// loopback address when `allow_loopback` is on. The host is resolved here, and every address it
/// gives must pass [`forbidden`]; loopback passes only under `allow_loopback`.
fn checked_addrs(
    url: &Url,
    allow_loopback: bool,
    resolve: &Resolver<'_>,
) -> Result<Vec<SocketAddr>, String> {
    // no credentials: a URL that carries them is not one a world should name
    if !url.username().is_empty() || url.password().is_some() {
        return Err("a URL with a user name is not fetched".into());
    }
    let port = url
        .port_or_known_default()
        .ok_or_else(|| "the URL has no port".to_string())?;
    let host = url
        .host_str()
        .ok_or_else(|| "the URL has no host".to_string())?;
    // an IPv6 literal comes with brackets, which name no address
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let ips = match bare.parse::<IpAddr>() {
        Ok(ip) => vec![ip],
        Err(_) => resolve(bare, port)?,
    };
    if ips.is_empty() {
        return Err(format!("{bare} has no address"));
    }
    for ip in &ips {
        if is_loopback(*ip) {
            if !allow_loopback {
                return Err(format!("{bare} is a loopback address; not fetched"));
            }
        } else if forbidden(*ip) {
            return Err(format!(
                "{bare} is at {ip}, an address packs are not fetched from"
            ));
        }
    }
    match url.scheme() {
        "https" => {}
        "http" if allow_loopback && ips.iter().all(|ip| is_loopback(*ip)) => {}
        other => {
            return Err(format!(
                "{other} is not fetched here: https only, http to loopback in local play"
            ));
        }
    }
    Ok(ips
        .into_iter()
        .map(|ip| SocketAddr::new(ip, port))
        .collect())
}

/// The addresses a host name gives, from the system resolver. The lookup runs on its own thread and
/// is given up on after [`CONNECT_CAP`]: the resolver has no timeout of its own, and a slow name
/// server must not hold the caller. A lookup given up on finishes (or hangs) on its thread alone.
fn system_resolve(host: &str, port: u16) -> Result<Vec<IpAddr>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let name = host.to_string();
    std::thread::spawn(move || {
        let found = (name.as_str(), port)
            .to_socket_addrs()
            .map(|addrs| addrs.map(|a| a.ip()).collect::<Vec<_>>());
        // the receiver is gone after a timeout; the result is then not wanted
        let _ = tx.send(found);
    });
    match rx.recv_timeout(CONNECT_CAP) {
        Ok(Ok(ips)) => Ok(ips),
        Ok(Err(e)) => Err(format!("can't resolve {host}: {e}")),
        Err(_) => Err(format!(
            "{host} did not resolve within {} seconds",
            CONNECT_CAP.as_secs()
        )),
    }
}

use vox_core::netguard::is_loopback;

pub use vox_core::netguard::forbidden;

/// Reads a body of at most `max` bytes. One byte past the cap is read, so a longer body is refused
/// and is never read whole.
fn read_body(body: impl Read, max: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    body.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("can't read the body: {e}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("the body is longer than {max} bytes"));
    }
    Ok(bytes)
}

/// Reads from `inner` until `deadline`, then fails. [`READ_CAP`] bounds each read, but a body
/// trickling in one byte per read would never reach a byte cap in time, so the whole body is
/// bounded here.
struct DeadlineReader<R> {
    inner: R,
    deadline: Instant,
}

impl<R: Read> Read for DeadlineReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(std::io::Error::new(
                ErrorKind::TimedOut,
                "the body did not finish within the time allowed",
            ));
        }
        self.inner.read(buf)
    }
}

/// One GET to `url`, connected only to `addrs` (those [`checked_addrs`] passed), with no redirect
/// followed, so each hop is checked by [`follow`]. No cookies and no headers beyond the client's own.
fn send_once(
    url: &Url,
    addrs: &[SocketAddr],
    max_bytes: u64,
    left: Duration,
) -> Result<Reply, String> {
    let deadline = Instant::now() + left;
    let mut builder = reqwest::blocking::Client::builder()
        // A proxy from the environment (HTTPS_PROXY and the like) would connect for us and resolve
        // the name itself, so the checked addresses below would not be the ones connected to.
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(CONNECT_CAP.min(left))
        .timeout(READ_CAP.min(left));
    if let Some(host) = url.host_str() {
        builder =
            builder.resolve_to_addrs(host.trim_start_matches('[').trim_end_matches(']'), addrs);
    }
    let client = builder
        .build()
        .map_err(|e| format!("can't start a connection: {e}"))?;
    let resp = client
        .get(url.as_str())
        .send()
        .map_err(|e| format!("request failed: {e}"))?;
    let status = resp.status();
    if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
        let to = resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or("a redirect with no usable location")?;
        return Ok(Reply::Redirect(to.to_string()));
    }
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    Ok(Reply::Body(read_body(
        DeadlineReader {
            inner: resp,
            deadline,
        },
        max_bytes,
    )?))
}

/// Writes `bytes` to `path` through a temporary file in the same folder, then renames it over
/// `path`, so a crash leaves the old bytes or the new ones, never a half-written file. The
/// temporary name is unique to this write (process id and a counter), so writers never share one.
/// A failed write removes its temporary file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        TMP_COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(name);
    let written = File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't write {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't move {} into place: {e}", path.display()));
    }
    sync_dir(path.parent())
}

/// Syncs a folder, so that a rename into it survives a crash (Unix). Elsewhere a folder cannot be
/// opened to sync, so this does nothing there.
#[cfg(unix)]
fn sync_dir(dir: Option<&Path>) -> Result<(), String> {
    match dir.filter(|d| !d.as_os_str().is_empty()) {
        None => Ok(()),
        Some(d) => File::open(d)
            .and_then(|f| f.sync_all())
            .map_err(|e| format!("can't sync {}: {e}", d.display())),
    }
}

#[cfg(not(unix))]
fn sync_dir(_dir: Option<&Path>) -> Result<(), String> {
    Ok(())
}

/// A pack a world opened with, as the world keeps it (signed-packs.md section 6; `Welcome` sends
/// this list in R4.2). Hex strings, as the wire carries them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub name: String,
    /// the publisher's key, hex
    pub publisher: String,
    pub version: u32,
    /// the pack id (the signed manifest's hash), hex
    pub id: String,
    /// the reference's `urls` (none for an official default)
    pub urls: Vec<String>,
    /// the block definitions this pack adds to the palette, each named `<pack>:<name>` (see
    /// [`pack_block_defs`]); empty for the base pack `vox`, whose blocks are the bare names
    pub blocks: Vec<serde_json::Value>,
    /// the circuit parts this pack adds, each named `<pack>:<name>` (see [`pack_rows`])
    pub circuits: Vec<serde_json::Value>,
    /// the reaction rows this pack adds (see [`pack_rows`])
    pub reactions: Vec<serde_json::Value>,
}

/// A resolved pack as a `Welcome` carries it (`PackUse`): the same fields, in the same order.
/// The world's list goes to every player, so the client checks its fetch against these.
pub fn to_use(r: &Resolved) -> PackUse {
    PackUse {
        name: r.name.clone(),
        publisher: r.publisher.clone(),
        version: r.version,
        id: r.id.clone(),
        urls: r.urls.clone(),
    }
}

/// The name of the official base pack. Its blocks are the palette's bare names (block-catalogue
/// section 1, item 5), already in every palette, so it adds none.
const BASE_PACK: &str = "vox";

/// The largest `blocks` file a pack may hold, from its manifest's length. A block list is a few
/// kilobytes; the file cap for any pack is 256 MiB, and a publisher's list parsed into a JSON value
/// at that size would cost the server far more memory than its blocks need.
const MAX_BLOCKS_FILE_BYTES: u64 = 1 << 20;

/// The largest `circuits` or `reactions` file a pack may hold: the base files' own cap, so a pack
/// cannot carry more rows than the base table reads (`circuit::MAX_JSON`, `reaction::MAX_JSON`).
const MAX_CIRCUITS_FILE_BYTES: u64 = vox_core::circuit::MAX_JSON as u64;
const MAX_REACTIONS_FILE_BYTES: u64 = vox_core::reaction::MAX_JSON as u64;

/// The rows one pack adds: its blocks, its circuit parts and its reaction rows (signed-packs.md
/// section 7).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PackRows {
    pub blocks: Vec<serde_json::Value>,
    pub circuits: Vec<serde_json::Value>,
    pub reactions: Vec<serde_json::Value>,
}

/// Whether the server reads this entry's file: the block rules, circuit parts and reactions
/// (`pack_rows`). Only these are checked and fetched into the folder. The textures, models and
/// sounds are the clients': each client fetches them from the pack's hosts and checks every file
/// against the same signed manifest, so the server need not hold them. It would otherwise download a
/// pack's hundreds of megabytes and hash them again at each world's open, a planet's tiles included.
fn server_reads(e: &signed_pack::Entry) -> bool {
    matches!(e.kind, signed_pack::Kind::Blocks | signed_pack::Kind::Circuits | signed_pack::Kind::Reactions)
}

/// The rows a loaded pack adds: [`pack_block_defs`] for its blocks, and for its `circuits` and
/// `reactions` files the rows they list. A pack may add rows for its own blocks only:
///
/// - a circuit part's `name` is `<pack>:<name>`, a block of this pack;
/// - a reaction row's `when` names one of this pack's blocks (no tag: a tag could match a base
///   block), and its `set_block` actions name this pack's blocks; its actions act on the cell the row
///   was decided on (`on` is `cell` or missing), so a pack row never changes a base block;
/// - a reaction row's `near` may name any block, base or its own, and a tag: it only reads them.
///
/// Names are written in full (`<pack>:<name>`), so a base name never needs a prefix. A file that
/// does not read, or that holds a key the pack's file may not have, refuses the pack. The base pack
/// `vox` adds no rows.
pub fn pack_rows(got: &Loaded) -> Result<PackRows, String> {
    let m = &got.verified.manifest;
    if m.name == BASE_PACK {
        return Ok(PackRows::default());
    }
    let blocks = pack_block_defs(got)?;
    let circuits = pack_json_rows(got, signed_pack::Kind::Circuits, "parts", MAX_CIRCUITS_FILE_BYTES)?;
    let reactions = pack_json_rows(got, signed_pack::Kind::Reactions, "reactions", MAX_REACTIONS_FILE_BYTES)?;
    for part in &circuits {
        let name = part.get("name").and_then(|n| n.as_str()).unwrap_or_default();
        if !is_own(&m.name, name) {
            return Err(format!("{}: circuit part {name:?} is not one of this pack's blocks (<pack>:<name>)", m.name));
        }
    }
    for row in &reactions {
        check_pack_row(&m.name, row)?;
    }
    Ok(PackRows { blocks, circuits, reactions })
}

/// Whether `name` is one of `pack`'s own blocks: `<pack>:` and a non-empty name after it.
fn is_own(pack: &str, name: &str) -> bool {
    name.strip_prefix(pack).and_then(|r| r.strip_prefix(':')).is_some_and(|bare| !bare.is_empty())
}

/// The rows of every `kind` file of a pack under `field` (`parts` or `reactions`). The file is
/// `{"version": 1, "<field>": [...]}` and no other key; its length is checked from the manifest
/// before it is read, as the blocks file is.
fn pack_json_rows(got: &Loaded, kind: signed_pack::Kind, field: &str, cap: u64) -> Result<Vec<serde_json::Value>, String> {
    let mut rows = Vec::new();
    for e in got.verified.manifest.entries.iter().filter(|e| e.kind == kind) {
        if e.len > cap {
            return Err(format!("{}: a {field} file is larger than {cap} bytes", e.path));
        }
        let bytes = got.file(&e.path)?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", e.path))?;
        let obj = v.as_object().ok_or_else(|| format!("{}: not a JSON object", e.path))?;
        if let Some(k) = obj.keys().find(|k| *k != "version" && *k != field) {
            return Err(format!("{}: {k:?} is not a key a pack's {field} file may have", e.path));
        }
        if obj.get("version").and_then(|x| x.as_u64()) != Some(1) {
            return Err(format!("{}: version must be 1", e.path));
        }
        let list = obj.get(field).and_then(|l| l.as_array()).ok_or_else(|| format!("{}: no {field} list", e.path))?;
        rows.extend(list.iter().cloned());
    }
    Ok(rows)
}

/// Checks one reaction row of pack `pack` against the rules in [`pack_rows`].
fn check_pack_row(pack: &str, row: &serde_json::Value) -> Result<(), String> {
    let id = row.get("id").and_then(|x| x.as_str()).unwrap_or("?");
    let when = row.get("when").and_then(|w| w.get("block")).and_then(|b| b.as_str());
    match when {
        Some(b) if is_own(pack, b) => {}
        _ => return Err(format!("{pack}: reaction {id:?}: when must name one of this pack's blocks (<pack>:<name>)")),
    }
    if let Some(b) = row.get("near").and_then(|n| n.get("block")).and_then(|b| b.as_str()) {
        // a tag is read-only by nature; a name with a colon must be the pack's own
        if !b.starts_with("tag:") && b.contains(':') && !is_own(pack, b) {
            return Err(format!("{pack}: reaction {id:?}: near names {b:?}, which is not this pack's block"));
        }
    }
    for a in row.get("then").and_then(|t| t.as_array()).into_iter().flatten() {
        if let Some(b) = a.get("set_block").and_then(|b| b.as_str())
            && !is_own(pack, b)
        {
            return Err(format!("{pack}: reaction {id:?}: set_block {b:?} is not this pack's block"));
        }
        match a.get("on").and_then(|o| o.as_str()) {
            None | Some("cell") => {}
            Some(o) => return Err(format!("{pack}: reaction {id:?}: on {o:?} would change a neighbour; a pack row acts on its cell only")),
        }
    }
    Ok(())
}

/// The circuit file a world runs with: the base file `base` with every pack's parts after its own,
/// in pack order. None when no pack adds a part, so the base file is used as it is. The base
/// file's `conducts_tag` and version stay; the solver's own checks (names, kinds, the caps) run on
/// the result, and a refusal there refuses the world (see `circuit_rules_for`).
pub fn merged_circuits(base: &str, packs: &[Resolved]) -> Result<Option<String>, String> {
    if packs.iter().all(|p| p.circuits.is_empty()) {
        return Ok(None);
    }
    let mut v: serde_json::Value = serde_json::from_str(base).map_err(|e| format!("the base circuits file: {e}"))?;
    let parts = v
        .get_mut("parts")
        .and_then(|p| p.as_array_mut())
        .ok_or_else(|| "the base circuits file has no parts list".to_string())?;
    for p in packs {
        parts.extend(p.circuits.iter().cloned());
    }
    Ok(Some(v.to_string()))
}

/// The reaction file a world runs with: the base rows `base` (`data/reactions.json`, None for no
/// file) and every pack's rows after them, in pack order. A salt or a row id that is already used,
/// by the base or by an earlier pack, refuses the open with the name of the owner, so two rows never
/// roll the same salt and a pack never replaces a base row. None when no pack adds a row.
pub fn merged_reactions(base: Option<&str>, packs: &[Resolved]) -> Result<Option<String>, String> {
    if packs.iter().all(|p| p.reactions.is_empty()) {
        return Ok(None);
    }
    let mut rows: Vec<serde_json::Value> = match base {
        Some(t) => {
            let v: serde_json::Value = serde_json::from_str(t).map_err(|e| format!("the base reactions file: {e}"))?;
            v.get("reactions").and_then(|r| r.as_array()).cloned().ok_or_else(|| "the base reactions file has no reactions list".to_string())?
        }
        None => Vec::new(),
    };
    // who holds each salt and id: the base file's rows, then each pack's as it is added
    let mut salts: std::collections::HashMap<u64, String> = std::collections::HashMap::new();
    let mut ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for r in &rows {
        if let Some(s) = r.get("salt").and_then(|s| s.as_u64()) {
            salts.insert(s, "the base reactions".to_string());
        }
        if let Some(i) = r.get("id").and_then(|i| i.as_str()) {
            ids.insert(i.to_string(), "the base reactions".to_string());
        }
    }
    for p in packs {
        for r in &p.reactions {
            let id = r.get("id").and_then(|i| i.as_str()).ok_or_else(|| format!("{}: a reaction has no id", p.name))?;
            let salt = r.get("salt").and_then(|s| s.as_u64()).ok_or_else(|| format!("{}: reaction {id:?} has no salt", p.name))?;
            if let Some(who) = salts.get(&salt) {
                return Err(format!("{}: reaction {id:?} salt {salt} is already used by {who}", p.name));
            }
            if let Some(who) = ids.get(id) {
                return Err(format!("{}: reaction {id:?} is already listed by {who}", p.name));
            }
            salts.insert(salt, p.name.clone());
            ids.insert(id.to_string(), p.name.clone());
            rows.push(r.clone());
        }
    }
    Ok(Some(serde_json::json!({ "version": 1, "reactions": rows }).to_string()))
}

/// The block definitions a loaded pack adds to the palette (signed-packs.md section 7): every
/// `blocks` file's `blocks` list, each named `<pack>:<name>`. The base pack adds none. A file that
/// does not read as `{"blocks": [...]}` refuses the pack.
pub fn pack_block_defs(got: &Loaded) -> Result<Vec<serde_json::Value>, String> {
    let m = &got.verified.manifest;
    if m.name == BASE_PACK {
        return Ok(Vec::new());
    }
    let mut defs = Vec::new();
    for e in m.entries.iter().filter(|e| e.kind == signed_pack::Kind::Blocks) {
        // refused from the manifest's length, before the file is read or parsed
        if e.len > MAX_BLOCKS_FILE_BYTES {
            return Err(format!("{}: a blocks file is larger than {MAX_BLOCKS_FILE_BYTES} bytes", e.path));
        }
        let bytes = got.file(&e.path)?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", e.path))?;
        let list = v
            .get("blocks")
            .and_then(|b| b.as_array())
            .ok_or_else(|| format!("{}: no blocks list", e.path))?;
        defs.extend(list.iter().cloned());
    }
    name_blocks(&m.name, defs)
}

/// Names each block `<pack>:<name>`. A block name is bare in its file and has no `:` (section 7):
/// one with a `:`, an empty one, or a name listed twice is refused, so a pack can never put a
/// block in another pack's name space.
pub fn name_blocks(pack: &str, defs: Vec<serde_json::Value>) -> Result<Vec<serde_json::Value>, String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(defs.len());
    for mut d in defs {
        let bare = d
            .get("name")
            .and_then(|n| n.as_str())
            .ok_or_else(|| format!("{pack}: a block has no name"))?
            .to_string();
        if bare.is_empty() || bare.contains(':') || bare.chars().any(char::is_control) {
            return Err(format!("{pack}: block name {bare:?} is not a bare name (no ':', not empty)"));
        }
        let full = format!("{pack}:{bare}");
        if !seen.insert(full.clone()) {
            return Err(format!("{pack}: block {bare:?} is listed twice"));
        }
        d["name"] = serde_json::Value::String(full);
        out.push(d);
    }
    Ok(out)
}

/// Appends the names of the packs' blocks to a world's palette, in pack order, each name the
/// palette does not hold yet. Only the end grows, so every id the palette had keeps its block; a
/// reopened world, whose stored palette already has these names, gets the same ids again. Returns
/// how many names were added.
pub fn add_block_names(palette: &mut Vec<String>, packs: &[Resolved]) -> Result<usize, String> {
    let mut added = 0;
    for d in packs.iter().flat_map(|p| p.blocks.iter()) {
        let Some(name) = d.get("name").and_then(|n| n.as_str()) else {
            continue;
        };
        if palette.iter().any(|p| p == name) {
            continue;
        }
        // block ids are u16 and 0 is air, so at most u16::MAX names
        if palette.len() >= usize::from(u16::MAX) {
            return Err(format!("the palette is full; {name} has no id"));
        }
        palette.push(name.to_string());
        added += 1;
    }
    Ok(added)
}

/// Whether a world's Settings JSON has a `signed_packs` key.
fn names_signed_packs(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json).is_ok_and(|v| v.get("signed_packs").is_some())
}

/// Whether a Settings change would change the world's packs: its `signed_packs` key (or its absence)
/// differs from the one the world holds. The editor cannot change packs live: changing them is a
/// level edit and a restart, because a live change would let an editor pick the addresses the
/// server fetches from (signed-packs.md section 6).
pub fn packs_changed(stored: &serde_json::Value, new: &serde_json::Value) -> bool {
    stored.get("signed_packs") != new.get("signed_packs")
}

/// Opens a world's packs when the world opens (signed-packs.md section 6). `folder` is the pack
/// folder (`Config::packs`), `official` the official key (`Config::official_key`), `directory` the
/// directory's address (`Config::directory_url`) for the publisher list, `settings` the
/// world's Settings JSON, and `world` its name for the log.
///
/// A world whose settings have a `signed_packs` key gets every pack it lists. A pack that cannot be
/// fetched or verified, or a missing dependency, is an error, and the world does not open. A world
/// with no `signed_packs` key gets the defaults `vox` and `vox-textures`, each loaded when the folder
/// holds it; one it lacks, or cannot verify, is skipped with a note, and the world uses its built-in
/// data for it. The defaults that load are used together: if one needs another that did not load,
/// the world uses its built-in data for both.
/// Without an official key the defaults are skipped, and a world that lists packs does not open,
/// since its list always includes `vox`. The server passes the built-in key (`Config::official_key`).
///
/// Fetching may block for seconds, so this runs in `WorldState::open`, before the world starts,
/// and never in the tick loop.
pub fn open_world(
    folder: Option<&Path>,
    official: Option<&[u8; 32]>,
    directory: Option<&str>,
    settings: &str,
    world: &str,
    net: &dyn Fetcher,
) -> Result<Vec<Resolved>, String> {
    // Fetching blocks in `reqwest::blocking`, which must not run on an async runtime's thread. The
    // single-world server opens its world on its `#[tokio::main]` thread, so the whole resolution
    // runs on a plain thread here and the caller waits for it. The thread is scoped because `net`
    // is borrowed.
    std::thread::scope(|s| {
        s.spawn(|| open_here(folder, official, directory, settings, world, net))
            .join()
            .unwrap_or_else(|_| Err(format!("{world}: opening the packs failed")))
    })
}

/// The publisher list (signed-packs.md section 5) and the trust it gives. The list is fetched from
/// `<dir_url>/api/signed-packs/publishers` (none when `dir_url` is None), checked with the official key, and
/// taken when its serial is not lower than the cached one's; then it is written to `cache`. When the
/// fetch or the check fails, the cached list is used, and with no list only the official key is
/// trusted. A list more than [`LIST_MAX_AGE`] past its `issued` is dropped as well. The list is read
/// each time a world opens; a running world keeps the trust it opened with. Blocks in `fetcher`
/// (the server passes [`DirectoryFetcher`]).
pub fn publisher_list(
    dir_url: Option<&str>,
    fetcher: &dyn Fetcher,
    cache: &Path,
    official: &[u8; 32],
    now: u64,
) -> Trust {
    let mut trust = Trust {
        official: *official,
        list: None,
    };
    if let Ok(bytes) = read_capped(cache, MAX_LIST_BYTES as u64) {
        match verify_list(&bytes, official) {
            // a Trust with no list yet takes any verified list
            Ok(l) => {
                let _ = trust.accept_newer(l);
            }
            Err(e) => tracing::warn!("the cached publisher list is refused ({e})"),
        }
    }
    if let Some(base) = dir_url {
        let url = join_url(base, "api/signed-packs/publishers");
        // a little past the list cap, so an oversized body is read far enough for `verify_list` to
        // see it and refuse it, rather than being cut to a size that might pass
        match fetcher.get(&url, MAX_LIST_BYTES as u64 + 64) {
            Err(e) => tracing::warn!("the publisher list can't be fetched ({e}); using the cached one"),
            Ok(bytes) => match verify_list(&bytes, official) {
                Err(e) => tracing::warn!("the publisher list from {url} is refused ({e}); using the cached one"),
                Ok(l) => match trust.accept_newer(l) {
                    Ok(()) => {
                        if let Err(e) = write_atomic(cache, &bytes) {
                            tracing::warn!("the publisher list can't be cached ({e})");
                        }
                    }
                    Err(e) => tracing::info!("{e}; using the cached one"),
                },
            },
        }
    }
    if trust.list.is_some() && !trust.fresh(now, LIST_MAX_AGE) {
        tracing::info!("the publisher list is more than 30 days old; only the official key is trusted");
        trust.list = None;
    }
    trust
}

/// The current Unix time in seconds, for the list's age. None when the clock reads before 1970: a
/// list cannot be aged then, so the caller trusts only the official key rather than every list.
fn unix_now() -> Option<u64> {
    SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// [`open_world`]'s work, on the thread it runs on.
fn open_here(
    folder: Option<&Path>,
    official: Option<&[u8; 32]>,
    directory: Option<&str>,
    settings: &str,
    world: &str,
    net: &dyn Fetcher,
) -> Result<Vec<Resolved>, String> {
    let explicit = names_signed_packs(settings);
    let Some(official) = official else {
        if explicit {
            return Err(format!("{world}: the world names packs, but no official key is set to check them with"));
        }
        tracing::warn!("{world}: no official key is set; the default packs vox and vox-textures are not loaded");
        return Ok(Vec::new());
    };
    let refs = signed_pack::refs_from_settings(settings, official)?;
    let Some(dir) = folder else {
        if explicit {
            return Err(format!("{world}: the world names packs, but it has no pack folder"));
        }
        tracing::warn!("{world}: no pack folder; the default packs vox and vox-textures are not loaded");
        return Ok(Vec::new());
    };
    let mut store = PackStore::open(dir)?;
    // the trust the packs are checked with: the official key and the directory's publisher list. The
    // fetch may block, which is why this runs on the plain thread the packs are fetched on.
    let trust = match unix_now() {
        Some(now) => publisher_list(directory, &DirectoryFetcher, &dir.join(PUBLISHERS), official, now),
        None => {
            tracing::warn!("{world}: the clock reads before 1970, so the publisher list is not used; only the official key is trusted");
            Trust {
                official: *official,
                list: None,
            }
        }
    };
    // a key the list in force revokes: no pack signed by it loads, whatever the folder holds. A world
    // that is already running is not checked again; it is reopened (vox-host reopens idle worlds).
    let revoked = |key: &[u8; 32]| trust.list.as_ref().is_some_and(|l| l.revoked.contains(key));
    let mut resolved = Vec::new();
    let mut verified = Vec::new();
    for r in &refs {
        if revoked(&r.publisher) {
            if explicit {
                tracing::warn!("{world}: pack {} is signed by a revoked key; the world does not open", r.name);
                return Err(format!("{world}: pack {} does not open: its publisher's key is revoked", r.name));
            }
            tracing::warn!("{world}: default pack {} is not loaded (its publisher's key is revoked); the world uses its built-in data", r.name);
            continue;
        }
        let got = if explicit {
            store
                .fetch(r, &trust, net)
                .map_err(|e| format!("{world}: pack {} does not open: {e}", r.name))?
        } else {
            // the folder's copy first, so a world opens without asking the network; a default the
            // folder lacks is fetched from the official host once, and kept for the next open
            match store.load(r, &trust).or_else(|_| store.fetch(r, &trust, net)) {
                Ok(got) => got,
                Err(e) => {
                    tracing::warn!("{world}: default pack {} is not loaded ({e}); the world uses its built-in data", r.name);
                    continue;
                }
            }
        };
        let rows = match pack_rows(&got) {
            Ok(r) => r,
            Err(e) => {
                if explicit {
                    return Err(format!("{world}: pack {} does not open: {e}", r.name));
                }
                tracing::warn!("{world}: default pack {} is not loaded ({e}); the world uses its built-in data", r.name);
                continue;
            }
        };
        let v = got.verified;
        resolved.push(Resolved {
            name: v.manifest.name.clone(),
            publisher: key_hex(&v.manifest.publisher),
            version: v.manifest.version,
            id: v.id.to_hex(),
            urls: r.urls.clone(),
            blocks: rows.blocks,
            circuits: rows.circuits,
            reactions: rows.reactions,
        });
        verified.push(v);
    }
    if let Err(e) = signed_pack::check_deps(&verified) {
        if explicit {
            return Err(format!("{world}: {e}"));
        }
        // the defaults are used together or not at all: a default that needs one that did not
        // load leaves the world on its built-in data, rather than stopping it
        tracing::warn!("{world}: default packs are not loaded ({e}); the world uses its built-in data");
        return Ok(Vec::new());
    }
    // the list is what a Welcome will carry: one that fails the checks a received list gets is a
    // bug in the resolution above, so the world does not open with it
    let uses: Vec<PackUse> = resolved.iter().map(to_use).collect();
    signed_pack::check_uses(&uses).map_err(|e| format!("{world}: the packs do not check: {e}"))?;
    let names: Vec<String> = resolved.iter().map(|p| format!("{} {}", p.name, p.version)).collect();
    tracing::info!("{world}: packs {}", if names.is_empty() { "none".into() } else { names.join(", ") });
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::auth::{SigningKey, key_from_seed};
    use vox_core::signed_pack::{Entry, FORMAT, Kind, Manifest, PackId, pack_id, sign};

    /// A folder for one test, emptied first. Each test has its own tag, so they can run together.
    pub(super) fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-packs-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// The test publisher. Its key is the official one, so `Trust` takes it without a list and
    /// its packs may use the `vox` prefix.
    pub(super) fn official() -> SigningKey {
        key_from_seed([7; 32])
    }

    pub(super) fn trust_for(key: &SigningKey) -> Trust {
        Trust {
            official: key.verifying_key().to_bytes(),
            list: None,
        }
    }

    pub(super) fn reference(key: &SigningKey, name: &str) -> PackRef {
        PackRef {
            name: name.into(),
            publisher: key.verifying_key().to_bytes(),
            min_version: 0,
            pin: None,
            urls: Vec::new(),
        }
    }

    /// Two files for a pack. `tag` changes their bytes, so two versions hold different files.
    pub(super) fn files(tag: u8) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("textures/a.png", vec![tag; 4]),
            ("textures/b.png", vec![tag; 6]),
        ]
    }

    /// The signed manifest for `files` at `version`, and its pack id. Each entry's hash is the
    /// file's BLAKE3, which `pack_id` computes (it is BLAKE3 over its input).
    pub(super) fn build(
        key: &SigningKey,
        name: &str,
        version: u32,
        files: &[(&str, Vec<u8>)],
    ) -> (Vec<u8>, PackId) {
        build_as(key, name, version, files, Kind::Texture)
    }

    /// [`build`] with every entry of `kind`: `Kind::Reactions` makes files the server reads, so
    /// it checks and fetches them (`server_reads`); the textures of [`build`] it leaves to clients.
    pub(super) fn build_as(
        key: &SigningKey,
        name: &str,
        version: u32,
        files: &[(&str, Vec<u8>)],
        kind: Kind,
    ) -> (Vec<u8>, PackId) {
        let entries = files
            .iter()
            .map(|(path, bytes)| Entry {
                path: (*path).into(),
                kind,
                format: "png".into(),
                px: 0,
                len: bytes.len() as u64,
                hash: pack_id(bytes).0,
            })
            .collect();
        let m = Manifest {
            format: FORMAT,
            name: name.into(),
            version,
            publisher: key.verifying_key().to_bytes(),
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        };
        let signed = sign(&m, key);
        let id = pack_id(&signed);
        (signed, id)
    }

    /// Puts a pack's files (by hash) and its signed manifest (by id) into `dir`.
    pub(super) fn put(dir: &Path, files: &[(&str, Vec<u8>)], signed: &[u8], id: PackId) {
        fs::create_dir_all(dir).unwrap();
        for (_, bytes) in files {
            fs::write(dir.join(pack_id(bytes).to_hex()), bytes).unwrap();
        }
        fs::write(dir.join(id.to_hex()), signed).unwrap();
    }

    /// Points the head of `name` by `key` at `signed`.
    pub(super) fn set_head(dir: &Path, key: &SigningKey, name: &str, signed: &[u8]) {
        let p = dir
            .join("heads")
            .join(key_hex(&key.verifying_key().to_bytes()));
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join(name), signed).unwrap();
    }

    #[test]
    fn a_good_pack_loads_and_its_files_read_back() {
        let dir = scratch("good");
        let key = official();
        let f = files(1);
        let (signed, id) = build(&key, "vox-textures", 1, &f);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        let mut store = PackStore::open(&dir).unwrap();
        let loaded = store
            .load(&reference(&key, "vox-textures"), &trust_for(&key))
            .unwrap();
        assert_eq!(loaded.verified.manifest.version, 1);
        assert_eq!(loaded.verified.id, id);
        assert_eq!(loaded.file("textures/b.png").unwrap(), f[1].1);
        assert!(loaded.file("textures/c.png").is_err());
        // the accepted mark is written beside the files
        let text = fs::read_to_string(dir.join(HIGHWATER)).unwrap();
        assert_eq!(
            text,
            format!(
                "{} vox-textures 1\n",
                key_hex(&key.verifying_key().to_bytes())
            )
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pin_loads_that_exact_file_whatever_the_head_says() {
        let dir = scratch("pin");
        let key = official();
        let (f1, f2) = (files(1), files(2));
        let (s1, id1) = build(&key, "vox-textures", 1, &f1);
        let (s2, id2) = build(&key, "vox-textures", 2, &f2);
        put(&dir, &f1, &s1, id1);
        put(&dir, &f2, &s2, id2);
        set_head(&dir, &key, "vox-textures", &s2);
        let mut r = reference(&key, "vox-textures");
        r.pin = Some(id1);
        let mut store = PackStore::open(&dir).unwrap();
        let loaded = store.load(&r, &trust_for(&key)).unwrap();
        assert_eq!(loaded.verified.manifest.version, 1);
        // a pin to a manifest the folder lacks is refused, and the error says which pack
        let mut missing = reference(&key, "vox-textures");
        missing.pin = Some(pack_id(b"not a manifest"));
        let err = store.load(&missing, &trust_for(&key)).unwrap_err();
        assert!(err.starts_with("vox-textures: no manifest"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_refused_and_named() {
        let dir = scratch("missing");
        let key = official();
        let f = files(1);
        let (signed, id) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        let hex = pack_id(&f[1].1).to_hex();
        fs::remove_file(dir.join(&hex)).unwrap();
        let mut store = PackStore::open(&dir).unwrap();
        let err = store
            .load(&reference(&key, "vox-textures"), &trust_for(&key))
            .unwrap_err();
        assert!(err.contains(&hex), "{err}");
        // a refused pack does not write the mark
        assert!(!dir.join(HIGHWATER).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_changed_file_is_refused_and_so_is_one_changed_after_the_load() {
        let dir = scratch("changed");
        let key = official();
        let f = files(1);
        let (signed, id) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        let hex = pack_id(&f[0].1).to_hex();
        let r = reference(&key, "vox-textures");
        let t = trust_for(&key);
        let mut store = PackStore::open(&dir).unwrap();
        // the same length, other bytes
        fs::write(dir.join(&hex), vec![9u8; 4]).unwrap();
        let err = store.load(&r, &t).unwrap_err();
        assert!(err.contains("does not match"), "{err}");
        // longer than the entry says
        fs::write(dir.join(&hex), vec![1u8; 5]).unwrap();
        assert!(store.load(&r, &t).is_err());
        // back to the right bytes: it loads, and a change after the load is caught by `file`
        fs::write(dir.join(&hex), &f[0].1).unwrap();
        let loaded = store.load(&r, &t).unwrap();
        fs::write(dir.join(&hex), vec![9u8; 4]).unwrap();
        let err = loaded.file("textures/a.png").unwrap_err();
        assert!(err.contains("does not match"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_version_below_the_minimum_is_refused() {
        let dir = scratch("minimum");
        let key = official();
        let f = files(1);
        let (signed, id) = build(&key, "vox-textures", 2, &f);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        let mut store = PackStore::open(&dir).unwrap();
        let mut r = reference(&key, "vox-textures");
        r.min_version = 3;
        let err = store.load(&r, &trust_for(&key)).unwrap_err();
        assert!(err.contains("needs 3"), "{err}");
        // the refusal left the store usable, and the mark unmoved
        assert!(!dir.join(HIGHWATER).exists());
        assert!(
            store
                .load(&reference(&key, "vox-textures"), &trust_for(&key))
                .is_ok()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_version_below_the_mark_is_refused_after_a_restart() {
        let dir = scratch("mark");
        let key = official();
        let (f1, f2) = (files(1), files(2));
        let (s1, id1) = build(&key, "vox-textures", 1, &f1);
        let (s2, id2) = build(&key, "vox-textures", 2, &f2);
        put(&dir, &f1, &s1, id1);
        put(&dir, &f2, &s2, id2);
        set_head(&dir, &key, "vox-textures", &s2);
        let r = reference(&key, "vox-textures");
        let t = trust_for(&key);
        {
            let mut store = PackStore::open(&dir).unwrap();
            assert_eq!(store.load(&r, &t).unwrap().verified.manifest.version, 2);
        }
        // the host now answers the older signed manifest from the head, and the store restarts
        set_head(&dir, &key, "vox-textures", &s1);
        let mut store = PackStore::open(&dir).unwrap();
        let err = store.load(&r, &t).unwrap_err();
        assert!(err.contains("accepted version 2"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_stores_on_one_folder_never_lower_a_mark() {
        let dir = scratch("two-stores");
        let key = official();
        let (f4, f5) = (files(4), files(5));
        let (s4, id4) = build(&key, "vox-textures", 4, &f4);
        let (s5, id5) = build(&key, "vox-textures", 5, &f5);
        put(&dir, &f4, &s4, id4);
        put(&dir, &f5, &s5, id5);
        set_head(&dir, &key, "vox-textures", &s5);
        let r = reference(&key, "vox-textures");
        let t = trust_for(&key);
        // B is opened before A loads anything, so B starts with no marks of its own
        let mut a = PackStore::open(&dir).unwrap();
        let mut b = PackStore::open(&dir).unwrap();
        assert_eq!(a.load(&r, &t).unwrap().verified.manifest.version, 5);
        // the head now gives v4; B must refuse it, and the mark on disk must stay at 5
        set_head(&dir, &key, "vox-textures", &s4);
        let err = b.load(&r, &t).unwrap_err();
        assert!(err.contains("accepted version 5"), "{err}");
        let text = fs::read_to_string(dir.join(HIGHWATER)).unwrap();
        assert!(text.ends_with("vox-textures 5\n"), "{text}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pack_from_an_untrusted_key_is_refused() {
        let dir = scratch("untrusted");
        let key = official();
        let f = files(1);
        let (signed, id) = build(&key, "vox-textures", 1, &f);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        // a trust that names some other key as the official one
        let other = trust_for(&key_from_seed([8; 32]));
        let mut store = PackStore::open(&dir).unwrap();
        let err = store
            .load(&reference(&key, "vox-textures"), &other)
            .unwrap_err();
        assert!(err.contains("not trusted"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_changed_manifest_is_refused() {
        let dir = scratch("manifest");
        let key = official();
        let f = files(1);
        let (mut signed, id) = build(&key, "vox-textures", 1, &f);
        put(&dir, &f, &signed, id);
        // one byte of the signed body changes (inside the name)
        signed[10] ^= 1;
        set_head(&dir, &key, "vox-textures", &signed);
        let mut store = PackStore::open(&dir).unwrap();
        let err = store
            .load(&reference(&key, "vox-textures"), &trust_for(&key))
            .unwrap_err();
        assert!(err.contains("signed"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_that_is_not_a_pack_name_is_refused_before_any_read() {
        let dir = scratch("name");
        let key = official();
        let mut store = PackStore::open(&dir).unwrap();
        let err = store
            .load(&reference(&key, "../vox-textures"), &trust_for(&key))
            .unwrap_err();
        assert!(err.contains("pack name"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_high_water_file_stops_the_store() {
        let dir = scratch("marks");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(HIGHWATER), "not a mark\n").unwrap();
        assert!(PackStore::open(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Fetching what the folder lacks (R3.2). The network is a fake [`Fetcher`]: it serves the bytes it
/// holds at each URL, cut at `max_bytes + 1` as the real one reads, and records each URL asked for.
#[cfg(test)]
mod fetch {
    use super::tests::{build, build_as, files, official, reference, scratch, trust_for};
    use super::*;
    use std::{cell::RefCell, collections::HashMap, sync::Mutex};
    use vox_core::auth::{SigningKey, key_from_seed};
    use vox_core::signed_pack::{Kind, Publisher, PublisherList, pack_id};

    const MIRROR: &str = "https://mirror.test/packs";
    const OTHER: &str = "https://packs.other.test/p";

    #[derive(Default)]
    struct Fake {
        files: HashMap<String, Vec<u8>>,
        asked: Mutex<Vec<String>>,
    }

    impl Fake {
        fn with(mut self, url: String, bytes: Vec<u8>) -> Self {
            self.files.insert(url, bytes);
            self
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    impl Fetcher for Fake {
        fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
            self.asked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(url.to_string());
            match self.files.get(url) {
                Some(b) => {
                    let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
                    Ok(b[..b.len().min(cap)].to_vec())
                }
                None => Err(format!("{url}: 404")),
            }
        }
    }

    /// A resolver that gives `ips` for any name.
    fn resolves_to(
        ips: &'static [&'static str],
    ) -> impl Fn(&str, u16) -> Result<Vec<IpAddr>, String> {
        move |_: &str, _: u16| Ok(ips.iter().map(|s| s.parse::<IpAddr>().unwrap()).collect())
    }

    fn head_url(base: &str, key: &SigningKey, name: &str) -> String {
        format!(
            "{base}/heads/{}/{name}",
            key_hex(&key.verifying_key().to_bytes())
        )
    }

    /// The trust of a list that approves one other publisher, `other`, with the prefix `other`.
    fn other_trust(other: &SigningKey) -> Trust {
        Trust {
            official: official().verifying_key().to_bytes(),
            list: Some(PublisherList {
                serial: 1,
                issued: 0,
                publishers: vec![Publisher {
                    name: "Other".into(),
                    key: other.verifying_key().to_bytes(),
                    prefix: "other".into(),
                }],
                revoked: Vec::new(),
                successions: Vec::new(),
            }),
        }
    }

    #[test]
    fn a_bad_file_from_the_first_base_is_dropped_and_the_second_is_used() {
        let dir = scratch("fetch-bad");
        let key = official();
        let f = files(1);
        let (signed, id) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        let (good_a, good_b) = (f[0].1.clone(), f[1].1.clone());
        let (hex_a, hex_b) = (pack_id(&good_a).to_hex(), pack_id(&good_b).to_hex());
        let net = Fake::default()
            .with(head_url(OFFICIAL_HOST, &key, "vox-textures"), signed)
            // the same length, other bytes, from the built-in host: dropped
            .with(format!("{OFFICIAL_HOST}/{hex_a}"), vec![9; 4])
            .with(format!("{MIRROR}/{hex_a}"), good_a.clone())
            .with(format!("{OFFICIAL_HOST}/{hex_b}"), good_b.clone());
        let r = PackRef {
            urls: vec![MIRROR.into()],
            ..reference(&key, "vox-textures")
        };
        let mut store = PackStore::open(&dir).unwrap();
        let loaded = store.fetch(&r, &trust_for(&key), &net).unwrap();
        assert_eq!(loaded.verified.id, id);
        assert_eq!(loaded.file("textures/a.png").unwrap(), good_a);
        assert_eq!(loaded.file("textures/b.png").unwrap(), good_b);
        assert_eq!(
            net.asked(),
            vec![
                head_url(OFFICIAL_HOST, &key, "vox-textures"),
                format!("{OFFICIAL_HOST}/{hex_a}"),
                format!("{MIRROR}/{hex_a}"),
                format!("{OFFICIAL_HOST}/{hex_b}"),
            ]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_longer_than_its_entry_is_cut_and_refused_then_the_next_base_serves() {
        let dir = scratch("fetch-long");
        let key = official();
        let f = files(1);
        let (signed, _) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        let (good_a, good_b) = (f[0].1.clone(), f[1].1.clone());
        let (hex_a, hex_b) = (pack_id(&good_a).to_hex(), pack_id(&good_b).to_hex());
        let net = Fake::default()
            .with(head_url(OFFICIAL_HOST, &key, "vox-textures"), signed)
            .with(format!("{OFFICIAL_HOST}/{hex_a}"), vec![1; 40])
            .with(format!("{MIRROR}/{hex_a}"), good_a.clone())
            .with(format!("{OFFICIAL_HOST}/{hex_b}"), good_b);
        let r = PackRef {
            urls: vec![MIRROR.into()],
            ..reference(&key, "vox-textures")
        };
        let mut store = PackStore::open(&dir).unwrap();
        let loaded = store.fetch(&r, &trust_for(&key), &net).unwrap();
        assert_eq!(loaded.file("textures/a.png").unwrap(), good_a);
        assert!(net.asked().contains(&format!("{MIRROR}/{hex_a}")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_no_base_gives_is_missing_and_nothing_is_stored() {
        let dir = scratch("fetch-missing");
        let key = official();
        let f = files(1);
        let (signed, id) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        let (good_a, good_b) = (f[0].1.clone(), f[1].1.clone());
        let (hex_a, hex_b) = (pack_id(&good_a).to_hex(), pack_id(&good_b).to_hex());
        // b.png is nowhere
        let net = Fake::default()
            .with(head_url(OFFICIAL_HOST, &key, "vox-textures"), signed)
            .with(format!("{OFFICIAL_HOST}/{hex_a}"), good_a);
        let mut store = PackStore::open(&dir).unwrap();
        let err = store
            .fetch(&reference(&key, "vox-textures"), &trust_for(&key), &net)
            .unwrap_err();
        assert!(err.contains(&hex_b) && err.contains("missing"), "{err}");
        // no manifest, no head and no mark: the folder still says nothing about this pack
        assert!(!dir.join(id.to_hex()).exists());
        assert!(!dir.join("heads").exists());
        assert!(!dir.join(HIGHWATER).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_official_head_is_asked_only_of_the_built_in_host() {
        let dir = scratch("fetch-head");
        let key = official();
        let f = files(1);
        let (signed, _) = build(&key, "vox-textures", 1, &f);
        // the head exists only at a mirror, which the world names
        let net = Fake::default().with(head_url(MIRROR, &key, "vox-textures"), signed);
        let r = PackRef {
            urls: vec![MIRROR.into()],
            ..reference(&key, "vox-textures")
        };
        let mut store = PackStore::open(&dir).unwrap();
        let err = store.fetch(&r, &trust_for(&key), &net).unwrap_err();
        assert!(err.contains("no manifest from any host"), "{err}");
        assert_eq!(
            net.asked(),
            vec![head_url(OFFICIAL_HOST, &key, "vox-textures")]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_head_of_another_publisher_comes_from_its_urls() {
        let dir = scratch("fetch-other");
        let other = key_from_seed([9; 32]);
        let f = files(3);
        let (signed, _) = build(&other, "other-textures", 1, &f);
        let r = PackRef {
            urls: vec![OTHER.into()],
            ..reference(&other, "other-textures")
        };
        let mut net = Fake::default().with(head_url(OTHER, &other, "other-textures"), signed);
        for (_, bytes) in &f {
            let hex = pack_id(bytes).to_hex();
            net = net.with(format!("{OTHER}/{hex}"), bytes.clone());
        }
        let mut store = PackStore::open(&dir).unwrap();
        let loaded = store.fetch(&r, &other_trust(&other), &net).unwrap();
        assert_eq!(loaded.verified.manifest.version, 1);
        assert_eq!(net.asked()[0], head_url(OTHER, &other, "other-textures"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pin_is_stored_only_after_it_checks() {
        let dir = scratch("fetch-pin");
        let key = official();
        let f = files(1);
        let (signed, id) = build(&key, "vox-textures", 1, &f);
        // one byte of the signed body changes: the id no longer matches the pin, and the
        // signature fails
        let mut bad = signed.clone();
        bad[10] ^= 1;
        let net = Fake::default().with(format!("{OFFICIAL_HOST}/{}", id.to_hex()), bad);
        let r = PackRef {
            pin: Some(id),
            ..reference(&key, "vox-textures")
        };
        let mut store = PackStore::open(&dir).unwrap();
        let err = store.fetch(&r, &trust_for(&key), &net).unwrap_err();
        assert!(err.contains("no manifest from any host"), "{err}");
        assert!(!dir.join(id.to_hex()).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_fetched_pack_loads_again_from_the_folder_without_the_network() {
        let dir = scratch("fetch-again");
        let key = official();
        let f = files(1);
        let (signed, _) = build(&key, "vox-textures", 1, &f);
        let mut net = Fake::default().with(head_url(OFFICIAL_HOST, &key, "vox-textures"), signed);
        for (_, bytes) in &f {
            let hex = pack_id(bytes).to_hex();
            net = net.with(format!("{OFFICIAL_HOST}/{hex}"), bytes.clone());
        }
        let r = reference(&key, "vox-textures");
        let t = trust_for(&key);
        assert_eq!(
            PackStore::open(&dir)
                .unwrap()
                .fetch(&r, &t, &net)
                .unwrap()
                .verified
                .manifest
                .version,
            1
        );
        // a second start with no host at all: the head is asked once, then the folder's copy serves
        let empty = Fake::default();
        let loaded = PackStore::open(&dir)
            .unwrap()
            .fetch(&r, &t, &empty)
            .unwrap();
        assert_eq!(loaded.verified.manifest.version, 1);
        assert_eq!(
            empty.asked(),
            vec![head_url(OFFICIAL_HOST, &key, "vox-textures")]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_held_pin_with_a_lost_file_is_repaired_from_the_hosts() {
        let dir = scratch("fetch-repair");
        let key = official();
        let f = files(1);
        let (signed, id) = build_as(&key, "vox-textures", 1, &f, Kind::Reactions);
        let hexes: Vec<String> = f.iter().map(|(_, b)| pack_id(b).to_hex()).collect();
        let mut net = Fake::default().with(format!("{OFFICIAL_HOST}/{}", id.to_hex()), signed);
        for ((_, bytes), hex) in f.iter().zip(&hexes) {
            net = net.with(format!("{OFFICIAL_HOST}/{hex}"), bytes.clone());
        }
        let r = PackRef {
            pin: Some(id),
            ..reference(&key, "vox-textures")
        };
        let t = trust_for(&key);
        PackStore::open(&dir).unwrap().fetch(&r, &t, &net).unwrap();
        // the manifest stays in the folder; one of its files is lost
        fs::remove_file(dir.join(&hexes[0])).unwrap();
        let again = Fake::default().with(format!("{OFFICIAL_HOST}/{}", hexes[0]), f[0].1.clone());
        let loaded = PackStore::open(&dir)
            .unwrap()
            .fetch(&r, &t, &again)
            .unwrap();
        assert_eq!(loaded.file("textures/a.png").unwrap(), f[0].1);
        // the held manifest is not asked for again; only the lost file is
        assert_eq!(again.asked(), vec![format!("{OFFICIAL_HOST}/{}", hexes[0])]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_address_rules_refuse_forbidden_hosts_before_any_request() {
        let public = resolves_to(&["8.8.8.8"]);
        let mixed = resolves_to(&["8.8.8.8", "10.0.0.1"]);
        let cgnat = resolves_to(&["100.64.1.1"]);
        let url = |s: &str| Url::parse(s).unwrap();
        // the one good case: https to a public name, on its port, to the address checked
        assert_eq!(
            checked_addrs(&url("https://vox.test/packs"), false, &public).unwrap(),
            vec!["8.8.8.8:443".parse::<SocketAddr>().unwrap()]
        );
        for s in [
            "https://127.0.0.1/",
            "https://10.1.2.3/",
            "https://169.254.169.254/latest",
            "https://[fe80::1]/",
            "https://[fc00::5]/",
            "https://[::ffff:127.0.0.1]/",
            "https://[64:ff9b::a00:1]/",
            "http://8.8.8.8/",
            "ftp://8.8.8.8/",
            "https://user:pw@8.8.8.8/",
        ] {
            assert!(checked_addrs(&url(s), false, &public).is_err(), "{s}");
        }
        // a name with one private address among public ones, and a name in carrier-grade NAT
        assert!(checked_addrs(&url("https://vox.test/"), false, &mixed).is_err());
        assert!(checked_addrs(&url("https://vox.test/"), false, &cgnat).is_err());
        // local play: loopback over http, but nothing private and nothing public over http
        assert_eq!(
            checked_addrs(&url("http://127.0.0.1:7780/packs"), true, &public).unwrap(),
            vec!["127.0.0.1:7780".parse::<SocketAddr>().unwrap()]
        );
        assert!(checked_addrs(&url("http://8.8.8.8/"), true, &public).is_err());
        assert!(checked_addrs(&url("https://10.1.2.3/"), true, &public).is_err());
    }

    #[test]
    fn the_network_fetcher_refuses_forbidden_urls_without_connecting() {
        // every one is refused before a connection (the addresses are literals, so no lookup runs)
        let net = HttpsFetcher {
            allow_loopback: false,
        };
        for s in [
            "https://127.0.0.1:7780/packs/x",
            "https://10.0.0.1/x",
            "https://[fe80::1]/x",
            "http://8.8.8.8/x",
        ] {
            assert!(net.get(s, 10).is_err(), "{s}");
        }
    }

    #[test]
    fn a_redirect_to_a_forbidden_address_is_refused_before_it_is_sent() {
        let seen = RefCell::new(Vec::new());
        let mut send = |u: &Url, _: &[SocketAddr], _: u64, _: Duration| -> Result<Reply, String> {
            seen.borrow_mut().push(u.to_string());
            Ok(match u.path() {
                "/a" => Reply::Redirect("https://127.0.0.1/secret".into()),
                _ => Reply::Body(b"never".to_vec()),
            })
        };
        let err = follow(
            "https://vox.test/a",
            100,
            false,
            &resolves_to(&["8.8.8.8"]),
            &mut send,
        )
        .unwrap_err();
        assert!(err.contains("127.0.0.1"), "{err}");
        assert_eq!(seen.borrow().as_slice(), ["https://vox.test/a"]);
    }

    #[test]
    fn three_redirects_are_followed_each_checked_and_the_fourth_is_refused() {
        let seen = RefCell::new(Vec::new());
        let mut send = |u: &Url, _: &[SocketAddr], _: u64, _: Duration| -> Result<Reply, String> {
            seen.borrow_mut().push(u.to_string());
            let n = seen.borrow().len();
            Ok(if n < 4 {
                // a relative redirect, joined to the URL it came from
                Reply::Redirect(format!("/r{n}"))
            } else {
                Reply::Body(b"ok".to_vec())
            })
        };
        let body = follow(
            "https://vox.test/a",
            100,
            false,
            &resolves_to(&["8.8.8.8"]),
            &mut send,
        );
        assert_eq!(body.unwrap(), b"ok");
        assert_eq!(seen.borrow().len(), 4);
        assert_eq!(seen.borrow()[1], "https://vox.test/r1");

        // a fifth request is never made: the fourth redirect is refused
        let seen = RefCell::new(Vec::new());
        let mut always =
            |u: &Url, _: &[SocketAddr], _: u64, _: Duration| -> Result<Reply, String> {
                seen.borrow_mut().push(u.to_string());
                Ok(Reply::Redirect("/again".into()))
            };
        let err = follow(
            "https://vox.test/a",
            100,
            false,
            &resolves_to(&["8.8.8.8"]),
            &mut always,
        )
        .unwrap_err();
        assert!(err.contains("more than 3 redirects"), "{err}");
        assert_eq!(seen.borrow().len(), 4);
    }

    #[test]
    fn a_redirect_to_plain_http_is_refused() {
        let seen = RefCell::new(Vec::new());
        let mut send = |u: &Url, _: &[SocketAddr], _: u64, _: Duration| -> Result<Reply, String> {
            seen.borrow_mut().push(u.to_string());
            Ok(Reply::Redirect("http://vox.test/b".into()))
        };
        let err = follow(
            "https://vox.test/a",
            100,
            false,
            &resolves_to(&["8.8.8.8"]),
            &mut send,
        )
        .unwrap_err();
        assert!(err.contains("https only"), "{err}");
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn the_request_goes_to_the_checked_address_and_no_other() {
        let addrs_seen = RefCell::new(Vec::new());
        let mut send = |_: &Url, a: &[SocketAddr], _: u64, _: Duration| -> Result<Reply, String> {
            addrs_seen.borrow_mut().extend_from_slice(a);
            Ok(Reply::Body(b"x".to_vec()))
        };
        follow(
            "https://vox.test/a",
            1,
            false,
            &resolves_to(&["8.8.8.8"]),
            &mut send,
        )
        .unwrap();
        assert_eq!(
            addrs_seen.borrow().as_slice(),
            ["8.8.8.8:443".parse::<SocketAddr>().unwrap()]
        );
    }

    #[test]
    fn a_body_is_read_to_its_cap_and_no_further() {
        assert_eq!(read_body(&b"abcd"[..], 4).unwrap(), b"abcd");
        assert!(read_body(&b"abcde"[..], 4).is_err());
        // a body that never ends: at most max + 1 bytes are taken from it
        struct Endless;
        impl Read for Endless {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                buf.fill(b'x');
                Ok(buf.len())
            }
        }
        assert!(read_body(Endless, 10).is_err());
    }

    #[test]
    fn a_body_that_trickles_past_the_deadline_is_refused_by_the_deadline() {
        use std::{cell::Cell, rc::Rc};
        // one byte every 20 ms, never ending: far below the byte cap, so only the deadline can stop it
        struct Trickle(Rc<Cell<usize>>);
        impl Read for Trickle {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_millis(20));
                self.0.set(self.0.get() + 1);
                buf[0] = b'x';
                Ok(1)
            }
        }
        let reads = Rc::new(Cell::new(0));
        let body = DeadlineReader {
            inner: Trickle(reads.clone()),
            deadline: Instant::now() + Duration::from_millis(100),
        };
        let err = read_body(body, 1 << 30).unwrap_err();
        assert!(err.contains("within the time allowed"), "{err}");
        // about five reads fit in 100 ms; a body read past the deadline would show here
        assert!(reads.get() < 20, "{} reads", reads.get());
    }

    #[test]
    fn the_addresses_packs_are_not_fetched_from_are_forbidden() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "0.0.0.0",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "febf::1",
            "fc00::1",
            "fd12:3456::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:7f00:1",
            "::127.0.0.1",
            "64:ff9b::7f00:1",
            "64:ff9b::c0a8:1",
            "64:ff9b:1::1",
            "64:ff9b:1:ffff::7f00:1",
            "2002:7f00:1::",
            "2002:0a00:0001::1",
            "2002:808:808::",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "2001::1",
        ] {
            assert!(forbidden(s.parse().unwrap()), "{s} should be forbidden");
        }
    }

    #[test]
    fn the_public_addresses_are_not_forbidden() {
        for s in [
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "1.1.1.1",
            "2001:4860:4860::8888",
            "2606:4700::1111",
            "fe00::1",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ] {
            assert!(!forbidden(s.parse().unwrap()), "{s} should be allowed");
        }
    }

    #[test]
    fn a_default_pack_the_folder_lacks_is_fetched_without_its_textures() {
        let dir = scratch("fetch-default");
        let key = official();
        let (signed, id) = build(&key, "vox-textures", 1, &files(1));
        // the host serves the head only: the textures are the clients', so none is asked for
        let net = Fake::default().with(head_url(OFFICIAL_HOST, &key, "vox-textures"), signed);
        let official_key = key.verifying_key().to_bytes();
        let got = open_world(Some(&dir), Some(&official_key), None, "{}", "test", &net).unwrap();
        assert_eq!(got.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["vox-textures"], "vox is not served, so only the textures load");
        assert_eq!(got[0].id, id.to_hex());
        assert!(net.asked().iter().all(|u| u.contains("/heads/")), "no file is fetched: {:?}", net.asked());
        // kept: the next open reads the folder and asks nothing
        let again = Fake::default();
        let got = open_world(Some(&dir), Some(&official_key), None, "{}", "test", &again).unwrap();
        assert_eq!(got.len(), 1);
        assert!(!again.asked().iter().any(|u| u.ends_with("/vox-textures")), "{:?}", again.asked());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// The world-opening rules (`open_world`, `packs_changed`) and a Settings Put that would change the
/// packs. Named `packs::world` so `cargo test -p vox-server packs::world` runs them.
#[cfg(test)]
mod world {
    use super::tests::{build, files, official, put, scratch, set_head};
    use super::*;
    use crate::{Config, Edit, WorldState};
    use vox_core::auth::key_from_seed;
    use vox_core::edit::Role;
    use vox_core::entity::{Component, EntityWhy, Settings};

    /// A fetcher that reaches nothing: the tests here must not touch the network.
    struct Offline;

    impl Fetcher for Offline {
        fn get(&self, _url: &str, _max_bytes: u64) -> Result<Vec<u8>, String> {
            Err("no network in tests".into())
        }
    }

    /// The folder holds the official `vox` and `vox-textures` (signed, headed), as a host would.
    pub(super) fn with_defaults(tag: &str) -> PathBuf {
        let dir = scratch(tag);
        let key = official();
        for name in ["vox", "vox-textures"] {
            let (signed, id) = build(&key, name, 1, &files(1));
            put(&dir, &files(1), &signed, id);
            set_head(&dir, &key, name, &signed);
        }
        dir
    }

    pub(super) fn official_bytes() -> [u8; 32] {
        official().verifying_key().to_bytes()
    }

    #[test]
    fn a_world_naming_a_missing_pack_does_not_open() {
        let dir = with_defaults("world-missing");
        let other = key_from_seed([9; 32]);
        let settings = format!(
            r#"{{"signed_packs":[{{"name":"acme-castle","publisher":"{}"}}]}}"#,
            key_hex(&other.verifying_key().to_bytes())
        );
        let err = open_world(Some(&dir), Some(&official_bytes()), None, &settings, "test", &Offline).unwrap_err();
        assert!(err.contains("acme-castle") && err.contains("does not open"), "{err}");
    }

    #[test]
    fn a_world_naming_its_packs_opens_with_them_and_vox_first() {
        let dir = with_defaults("world-named");
        let key = key_hex(&official_bytes());
        let settings = format!(r#"{{"signed_packs":[{{"name":"vox-textures","publisher":"{key}"}}]}}"#);
        let got = open_world(Some(&dir), Some(&official_bytes()), None, &settings, "test", &Offline).unwrap();
        let names: Vec<&str> = got.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["vox", "vox-textures"]);
        assert_eq!(got[0].publisher, key);
        assert_eq!(got[0].version, 1);
        assert_eq!(got[0].id.len(), 64);
        assert!(got.iter().all(|p| p.urls.is_empty()));
    }

    #[test]
    fn a_world_with_no_packs_key_opens_with_the_defaults_present() {
        let dir = with_defaults("world-defaults");
        let got = open_world(Some(&dir), Some(&official_bytes()), None, "{}", "test", &Offline).unwrap();
        let names: Vec<&str> = got.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["vox", "vox-textures"]);
    }

    #[test]
    fn a_world_with_no_packs_key_opens_without_the_defaults_when_absent() {
        let dir = scratch("world-no-defaults");
        let got = open_world(Some(&dir), Some(&official_bytes()), None, "{}", "test", &Offline).unwrap();
        assert!(got.is_empty());
    }

    #[test]
    fn without_an_official_key_the_defaults_are_skipped_and_a_list_is_refused() {
        assert!(open_world(None, None, None, "{}", "test", &Offline).unwrap().is_empty());
        assert!(open_world(None, None, None, r#"{"signed_packs":[]}"#, "test", &Offline).is_err());
    }

    #[test]
    fn a_settings_change_to_packs_is_detected_and_one_that_keeps_them_is_not() {
        let none: serde_json::Value = serde_json::json!({"sky": "earth"});
        let listed: serde_json::Value = serde_json::json!({"signed_packs": []});
        assert!(packs_changed(&none, &listed));
        assert!(packs_changed(&listed, &none));
        assert!(!packs_changed(&none, &serde_json::json!({"sky": "none"})));
        assert!(!packs_changed(&listed, &serde_json::json!({"signed_packs": [], "sky": "none"})));
    }

    #[test]
    fn packs_are_compared_by_value_so_key_order_and_other_keys_do_not_count() {
        let stored = serde_json::json!({"signed_packs": [{"name": "x", "publisher": "00", "urls": []}], "sky": "earth"});
        let reordered = serde_json::json!({"sky": "none", "signed_packs": [{"urls": [], "publisher": "00", "name": "x"}]});
        assert!(!packs_changed(&stored, &reordered));
        let longer = serde_json::json!({"signed_packs": [{"name": "x", "publisher": "00", "urls": []}, {"name": "y", "publisher": "00", "urls": []}]});
        assert!(packs_changed(&stored, &longer));
    }

    /// A fetcher that records, for each call, whether it ran inside a tokio runtime. Packs are fetched
    /// with blocking calls, so none may.
    #[derive(Default)]
    struct OnRuntime(Mutex<Vec<bool>>);

    impl Fetcher for OnRuntime {
        fn get(&self, _url: &str, _max_bytes: u64) -> Result<Vec<u8>, String> {
            let inside = tokio::runtime::Handle::try_current().is_ok();
            self.0.lock().unwrap_or_else(|e| e.into_inner()).push(inside);
            Err("nothing is served".into())
        }
    }

    #[tokio::test]
    async fn packs_are_fetched_off_the_runtime_even_when_the_world_opens_on_it() {
        let dir = scratch("world-runtime");
        let other = key_from_seed([9; 32]);
        let settings = format!(
            r#"{{"signed_packs":[{{"name":"acme-castle","publisher":"{}","urls":["https://packs.test/p"]}}]}}"#,
            key_hex(&other.verifying_key().to_bytes())
        );
        let net = OnRuntime::default();
        let err = open_world(Some(&dir), Some(&official_bytes()), None, &settings, "test", &net).unwrap_err();
        assert!(err.contains("does not open"), "{err}");
        let calls = net.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(calls, vec![false]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_default_that_needs_a_missing_one_is_not_used_and_the_world_still_opens() {
        use vox_core::signed_pack::{Depend, Entry, FORMAT, Kind, Manifest, pack_id, sign};
        // vox-textures depends on vox, and the folder holds only vox-textures
        let dir = scratch("world-dep");
        let key = official();
        let f = files(1);
        let entries = f
            .iter()
            .map(|(path, bytes)| Entry {
                path: (*path).into(),
                kind: Kind::Texture,
                format: "png".into(),
                px: 0,
                len: bytes.len() as u64,
                hash: pack_id(bytes).0,
            })
            .collect();
        let m = Manifest {
            format: FORMAT,
            name: "vox-textures".into(),
            version: 1,
            publisher: key.verifying_key().to_bytes(),
            depends: vec![Depend {
                name: "vox".into(),
                publisher: key.verifying_key().to_bytes(),
                min_version: 0,
            }],
            entries,
            mirrors: Vec::new(),
        };
        let signed = sign(&m, &key);
        let id = pack_id(&signed);
        put(&dir, &f, &signed, id);
        set_head(&dir, &key, "vox-textures", &signed);
        let got = open_world(Some(&dir), Some(&official_bytes()), None, "{}", "test", &Offline).unwrap();
        assert!(got.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_put_that_changes_packs_is_refused() {
        let dir = scratch("world-put");
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("put.db");
        let _ = std::fs::remove_file(&db);
        let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into()]);
        c.name = "unit".into();
        let s = WorldState::open(c).unwrap();
        let put_settings = |json: &str| Edit::Put {
            entity: None,
            expect: None,
            component: Component::Settings(Settings { json: json.into() }),
        };
        let judged = |json: &str| s.judge(&put_settings(json), Role::Editor, None, None, None);
        assert_eq!(judged(r#"{"signed_packs":[]}"#), Err(EntityWhy::NotYours));
        assert_eq!(judged(r#"{"signed_packs":[{"name":"x","publisher":"00"}]}"#), Err(EntityWhy::NotYours));
    }
}

/// The packs a world's `Welcome` carries (`WorldState::send_world`). Named `packs::welcome` so
/// `cargo test -p vox-server packs::welcome` runs them.
#[cfg(test)]
mod welcome {
    use super::world::{official_bytes, with_defaults};
    use super::*;
    use crate::{Config, WorldState};
    use axum::extract::ws::Message;
    use tokio::sync::mpsc;
    use vox_core::wire::{self, ToClient};

    #[test]
    fn to_use_keeps_every_field_in_order() {
        let r = Resolved {
            name: "vox".into(),
            publisher: "ab".repeat(32),
            version: 3,
            id: "cd".repeat(32),
            urls: vec!["https://packs.test/vox".into()],
            blocks: Vec::new(),
            circuits: Vec::new(),
            reactions: Vec::new(),
        };
        let u = to_use(&r);
        assert_eq!(
            (u.name.as_str(), u.publisher.as_str(), u.version, u.id.as_str(), u.urls.clone()),
            (r.name.as_str(), r.publisher.as_str(), r.version, r.id.as_str(), r.urls.clone())
        );
        assert!(u.check().is_ok());
    }

    #[test]
    fn a_world_opened_with_packs_sends_them_in_its_welcome() {
        let dir = with_defaults("welcome");
        let mut c = Config::new(dir.with_extension("db"), vec!["grass".into()]);
        c.name = "welcome".into();
        c.signed_packs = Some(dir.clone());
        c.official_key = Some(official_bytes());
        let s = WorldState::open(c).unwrap();
        // the list the world keeps, as a Welcome must carry it: the defaults, in their order
        let expected: Vec<PackUse> = s.signed_packs.iter().map(to_use).collect();
        let names: Vec<&str> = expected.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["vox", "vox-textures"]);
        let (tx, mut rx) = mpsc::channel::<Message>(64);
        let _ = s.send_world(&tx, 7, "tester", false, [0.0; 3], None);
        let Ok(Message::Binary(first)) = rx.try_recv() else {
            panic!("the world sent no message first");
        };
        match wire::decode::<ToClient>(&first).unwrap() {
            ToClient::Welcome { signed_packs, .. } => assert_eq!(signed_packs, expected),
            _ => panic!("the first message is not a Welcome"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(dir.with_extension("db"));
    }
}

/// The publisher list a world opens with (`publisher_list`, signed-packs.md section 5): a list the
/// directory serves is checked and cached, a lower serial is refused, and a list that fails or is
/// stale leaves the cache, or the official key alone. Named `packs::list` so that
/// `cargo test -p vox-server packs::list` runs them.
#[cfg(test)]
mod list {
    use super::tests::{build, files, official, put, scratch, set_head};
    use super::*;
    use vox_core::auth::{SigningKey, key_from_seed};
    use vox_core::signed_pack::{Publisher, PublisherList, sign_list};

    const BASE: &str = "https://dir.test";
    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 24 * 60 * 60;

    /// Serves `bytes` at the list's address, and refuses every other address.
    struct Serves(Option<Vec<u8>>);

    impl Fetcher for Serves {
        fn get(&self, url: &str, _max_bytes: u64) -> Result<Vec<u8>, String> {
            match &self.0 {
                Some(b) if url == "https://dir.test/api/signed-packs/publishers" => Ok(b.clone()),
                _ => Err(format!("{url}: not served")),
            }
        }
    }

    fn official_bytes() -> [u8; 32] {
        official().verifying_key().to_bytes()
    }

    fn acme() -> [u8; 32] {
        key_from_seed([64; 32]).verifying_key().to_bytes()
    }

    /// A list of one publisher (`acme`, prefix `acme`) that revokes `revoked`, signed by `key`.
    fn list_with(key: &SigningKey, serial: u32, issued: u64, revoked: Vec<[u8; 32]>) -> Vec<u8> {
        let l = PublisherList {
            serial,
            issued,
            publishers: vec![Publisher {
                name: "acme".into(),
                key: acme(),
                prefix: "acme".into(),
            }],
            revoked,
            successions: Vec::new(),
        };
        sign_list(&l, key).unwrap()
    }

    /// A list of one publisher (`acme`, prefix `acme`), signed by `key`, with `serial` and `issued`.
    fn signed(key: &SigningKey, serial: u32, issued: u64) -> Vec<u8> {
        list_with(key, serial, issued, Vec::new())
    }

    /// Answers one request per body with a 200 and that body, as a directory does, on a local port,
    /// and returns the base address. The thread ends with the test process.
    fn serve(bodies: Vec<Vec<u8>>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for body in bodies {
                let Ok((mut s, _)) = listener.accept() else {
                    return;
                };
                // the request is read to its blank line; the reply does not depend on it
                let mut head = Vec::new();
                let mut buf = [0u8; 512];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(n) if n > 0 => head.extend_from_slice(&buf[..n]),
                        _ => break,
                    }
                }
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(reply.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://{addr}")
    }

    /// A folder for one test (made), and the path of its cached list.
    fn cache_in(tag: &str) -> (PathBuf, PathBuf) {
        let dir = scratch(tag);
        fs::create_dir_all(&dir).unwrap();
        let cache = dir.join(PUBLISHERS);
        (dir, cache)
    }

    fn serial(t: &Trust) -> Option<u32> {
        t.list.as_ref().map(|l| l.serial)
    }

    #[test]
    fn a_good_list_is_used_and_cached() {
        let (dir, cache) = cache_in("list-good");
        let bytes = signed(&official(), 2, NOW);
        let t = publisher_list(Some(BASE), &Serves(Some(bytes.clone())), &cache, &official_bytes(), NOW);
        assert_eq!(serial(&t), Some(2));
        assert!(t.trusts(&acme()));
        assert_eq!(fs::read(&cache).unwrap(), bytes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lower_serial_than_the_cache_is_refused_and_the_cache_kept() {
        let (dir, cache) = cache_in("list-lower");
        let newer = signed(&official(), 2, NOW);
        fs::write(&cache, &newer).unwrap();
        let t = publisher_list(Some(BASE), &Serves(Some(signed(&official(), 1, NOW))), &cache, &official_bytes(), NOW);
        assert_eq!(serial(&t), Some(2));
        assert_eq!(fs::read(&cache).unwrap(), newer);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_signature_falls_back_to_the_cache() {
        let (dir, cache) = cache_in("list-bad");
        fs::write(&cache, signed(&official(), 1, NOW)).unwrap();
        let forged = signed(&key_from_seed([65; 32]), 9, NOW);
        let t = publisher_list(Some(BASE), &Serves(Some(forged)), &cache, &official_bytes(), NOW);
        assert_eq!(serial(&t), Some(1));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_list_is_official_only() {
        let (dir, cache) = cache_in("list-none");
        let t = publisher_list(None, &Serves(None), &cache, &official_bytes(), NOW);
        assert!(t.list.is_none());
        assert!(t.trusts(&official_bytes()));
        assert!(!t.trusts(&acme()));
        // a failed fetch with no cache is the same, and writes no file
        let t = publisher_list(Some(BASE), &Serves(None), &cache, &official_bytes(), NOW);
        assert!(t.list.is_none());
        assert!(!cache.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_more_than_thirty_days_old_is_official_only() {
        let (dir, cache) = cache_in("list-stale");
        let old = signed(&official(), 1, NOW - LIST_MAX_AGE - DAY);
        let t = publisher_list(Some(BASE), &Serves(Some(old)), &cache, &official_bytes(), NOW);
        assert!(t.list.is_none());
        assert!(!t.trusts(&acme()));
        assert!(t.trusts(&official_bytes()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_served_over_plain_http_is_used_and_cached() {
        let (dir, cache) = cache_in("list-http");
        let bytes = signed(&official(), 2, NOW);
        let base = serve(vec![bytes.clone()]);
        let t = publisher_list(Some(&base), &DirectoryFetcher, &cache, &official_bytes(), NOW);
        assert_eq!(serial(&t), Some(2));
        assert!(t.trusts(&acme()));
        assert_eq!(fs::read(&cache).unwrap(), bytes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_longer_than_the_cap_is_refused_and_not_cached() {
        let (dir, cache) = cache_in("list-big");
        let base = serve(vec![vec![0u8; MAX_LIST_BYTES + 65]]);
        let t = publisher_list(Some(&base), &DirectoryFetcher, &cache, &official_bytes(), NOW);
        assert!(t.list.is_none());
        assert!(!cache.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pack_whose_key_a_later_list_revokes_does_not_open_the_world() {
        // a named list always includes `vox`, so the folder holds the official defaults too
        let dir = super::world::with_defaults("list-revoked");
        let key = key_from_seed([64; 32]);
        let f = files(1);
        let (pack, id) = build(&key, "acme-castle", 1, &f);
        put(&dir, &f, &pack, id);
        set_head(&dir, &key, "acme-castle", &pack);
        let settings = format!(
            r#"{{"signed_packs":[{{"name":"acme-castle","publisher":"{}"}}]}}"#,
            key_hex(&acme())
        );
        // the first open's list approves acme; the second open's list (serial 2) revokes it
        // issued now: open_world reads the real clock for the age rule, so a fixed date would make
        // this test fail once that date is more than LIST_MAX_AGE in the past
        let now = unix_now().expect("a clock after 1970");
        let base = serve(vec![
            signed(&official(), 1, now),
            list_with(&official(), 2, now, vec![acme()]),
        ]);
        let first = open_world(Some(&dir), Some(&official_bytes()), Some(&base), &settings, "test", &Serves(None));
        assert!(first.is_ok(), "{first:?}");
        let err = open_world(Some(&dir), Some(&official_bytes()), Some(&base), &settings, "test", &Serves(None))
            .unwrap_err();
        assert!(err.contains("revoked") && err.contains("acme-castle"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod palette {
    use super::tests::{official, put, reference, scratch, set_head, trust_for};
    use super::*;
    use crate::{Config, WorldState};
    use vox_core::auth::SigningKey;
    use vox_core::signed_pack::{Entry, FORMAT, Kind, Manifest, pack_id, sign};

    /// The `blocks` list of a `{"blocks": [...]}` file, as a pack's file holds it.
    fn defs(json: &str) -> Vec<serde_json::Value> {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        v["blocks"].as_array().unwrap().clone()
    }

    /// A resolved pack that adds the blocks in `json`, named as `open_here` names them.
    fn resolved_pack(name: &str, json: &str) -> Resolved {
        Resolved {
            name: name.into(),
            publisher: String::new(),
            version: 1,
            id: String::new(),
            urls: Vec::new(),
            blocks: name_blocks(name, defs(json)).unwrap(),
            circuits: Vec::new(),
            reactions: Vec::new(),
        }
    }

    fn base() -> Vec<String> {
        vec!["grass".into(), "stone".into(), "dirt".into()]
    }

    /// Writes a pack of one `blocks.json` file into `folder` and heads it, signed by `key`.
    fn blocks_pack(folder: &Path, key: &SigningKey, name: &str, body: &[u8]) {
        let entries = vec![Entry {
            path: "blocks.json".into(),
            kind: Kind::Blocks,
            format: "json".into(),
            px: 0,
            len: body.len() as u64,
            hash: pack_id(body).0,
        }];
        let m = Manifest {
            format: FORMAT,
            name: name.into(),
            version: 1,
            publisher: key.verifying_key().to_bytes(),
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        };
        let signed = sign(&m, key);
        put(folder, &[("blocks.json", body.to_vec())], &signed, pack_id(&signed));
        set_head(folder, key, name, &signed);
    }

    #[test]
    fn a_pack_block_gets_an_id_at_the_end() {
        let mut p = base();
        let added = add_block_names(&mut p, &[resolved_pack("vox-castle", r#"{"blocks":[{"name":"tower"}]}"#)]).unwrap();
        assert_eq!(added, 1);
        assert_eq!(p, ["grass", "stone", "dirt", "vox-castle:tower"]);
    }

    #[test]
    fn older_ids_do_not_move_and_reopening_keeps_them() {
        let packs = [
            resolved_pack("vox-castle", r#"{"blocks":[{"name":"tower"},{"name":"wall"}]}"#),
            resolved_pack("vox-farm", r#"{"blocks":[{"name":"roof"}]}"#),
        ];
        let mut p = base();
        add_block_names(&mut p, &packs).unwrap();
        // ids are index + 1: the base keeps 1 to 3, and the pack blocks follow in pack order
        assert_eq!(p, ["grass", "stone", "dirt", "vox-castle:tower", "vox-castle:wall", "vox-farm:roof"]);
        // a reopened world has the stored palette; the same packs add nothing and move nothing
        let stored = p.clone();
        let added = add_block_names(&mut p, &packs).unwrap();
        assert_eq!(added, 0);
        assert_eq!(p, stored);
    }

    #[test]
    fn a_bare_name_from_a_pack_is_never_added_bare() {
        let mut p = base();
        add_block_names(&mut p, &[resolved_pack("vox-castle", r#"{"blocks":[{"name":"tower"}]}"#)]).unwrap();
        assert!(!p.iter().any(|n| n == "tower"), "{p:?}");
    }

    #[test]
    fn a_block_name_with_a_colon_or_no_name_is_refused() {
        let colon = name_blocks("vox-castle", defs(r#"{"blocks":[{"name":"acme:tower"}]}"#));
        assert!(colon.unwrap_err().contains("not a bare name"));
        assert!(name_blocks("vox-castle", defs(r#"{"blocks":[{"name":""}]}"#)).is_err());
        assert!(name_blocks("vox-castle", defs(r#"{"blocks":[{"tags":[]}]}"#)).is_err());
    }

    #[test]
    fn a_blocks_file_over_the_cap_is_refused_before_it_is_parsed() {
        let packs = scratch("blocks-cap");
        let key = official();
        let head = br#"{"blocks":[{"name":"tower"}]}"#;
        // the cap's size, the JSON padded with spaces so that only the size decides
        let mut at_cap = head.to_vec();
        at_cap.resize(MAX_BLOCKS_FILE_BYTES as usize, b' ');
        let mut over = head.to_vec();
        over.resize(MAX_BLOCKS_FILE_BYTES as usize + 1, b' ');
        blocks_pack(&packs, &key, "vox-castle", &at_cap);
        let mut store = PackStore::open(&packs).unwrap();
        let got = store.load(&reference(&key, "vox-castle"), &trust_for(&key)).unwrap();
        assert_eq!(pack_block_defs(&got).unwrap().len(), 1);
        fs::remove_dir_all(&packs).unwrap();

        blocks_pack(&packs, &key, "vox-castle", &over);
        let mut store = PackStore::open(&packs).unwrap();
        let got = store.load(&reference(&key, "vox-castle"), &trust_for(&key)).unwrap();
        assert!(pack_block_defs(&got).unwrap_err().contains("larger"));
        fs::remove_dir_all(&packs).unwrap();
    }

    #[test]
    fn a_block_listed_twice_in_one_pack_is_refused() {
        let twice = name_blocks("vox-castle", defs(r#"{"blocks":[{"name":"tower"},{"name":"tower"}]}"#));
        assert!(twice.unwrap_err().contains("listed twice"));
    }

    /// A world whose folder holds the official `vox` (its blocks are the bare names, so it adds
    /// none) and `vox-textures` (its `tower` joins as `vox-textures:tower`). Both are defaults, so
    /// the world needs no settings.
    fn world_with_packs(tag: &str) -> (PathBuf, PathBuf) {
        let packs = scratch(tag);
        let key = official();
        blocks_pack(&packs, &key, "vox", br#"{"blocks":[{"name":"grass"}]}"#);
        blocks_pack(&packs, &key, "vox-textures", br#"{"blocks":[{"name":"tower"}]}"#);
        let db = std::env::temp_dir().join(format!("vox-palette-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&db);
        fs::create_dir_all(&db).unwrap();
        (packs, db.join("world.db"))
    }

    fn open_with(packs: &Path, db: &Path) -> WorldState {
        let mut c = Config::new(db.to_str().unwrap(), base());
        c.name = "palette".into();
        c.signed_packs = Some(packs.to_path_buf());
        c.official_key = Some(official().verifying_key().to_bytes());
        WorldState::open(c).unwrap()
    }

    #[test]
    fn a_world_appends_its_default_packs_blocks_and_keeps_them_on_reopen() {
        let (packs, db) = world_with_packs("palette-world");
        let mut ws = open_with(&packs, &db);
        assert_eq!(ws.cfg.palette, ["grass", "stone", "dirt", "vox-textures:tower"]);
        assert_eq!(ws.world.kinds, 4);
        // the stored palette is written at a flush; the reopened world reads it back
        ws.flush().unwrap();
        drop(ws);
        let again = open_with(&packs, &db);
        assert_eq!(again.cfg.palette, ["grass", "stone", "dirt", "vox-textures:tower"]);
        assert_eq!(again.world.kinds, 4);
    }

    /// Writes a pack of the files `(path, kind, body)` into `folder` and heads it, signed by `key`.
    fn files_pack(folder: &Path, key: &SigningKey, name: &str, files: &[(&str, Kind, &[u8])]) {
        let mut sorted: Vec<(&str, Kind, &[u8])> = files.to_vec();
        sorted.sort_by_key(|f| f.0);
        let entries = sorted
            .iter()
            .map(|(path, kind, body)| Entry {
                path: (*path).into(),
                kind: *kind,
                format: "json".into(),
                px: 0,
                len: body.len() as u64,
                hash: pack_id(body).0,
            })
            .collect();
        let m = Manifest {
            format: FORMAT,
            name: name.into(),
            version: 1,
            publisher: key.verifying_key().to_bytes(),
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        };
        let signed = sign(&m, key);
        let bytes: Vec<(&str, Vec<u8>)> = sorted.iter().map(|(p, _, b)| (*p, b.to_vec())).collect();
        put(folder, &bytes, &signed, pack_id(&signed));
        set_head(folder, key, name, &signed);
    }

    /// The rows of the pack `name` in `folder`, as `open_here` reads them.
    fn rows_of(folder: &Path, key: &SigningKey, name: &str) -> Result<PackRows, String> {
        let mut store = PackStore::open(folder).unwrap();
        let got = store.load(&reference(key, name), &trust_for(key)).unwrap();
        pack_rows(&got)
    }

    /// A pack's rows as a resolved pack carries them.
    fn resolved_rows(name: &str, rows: PackRows) -> Resolved {
        Resolved {
            name: name.into(),
            publisher: String::new(),
            version: 1,
            id: String::new(),
            urls: Vec::new(),
            blocks: rows.blocks,
            circuits: rows.circuits,
            reactions: rows.reactions,
        }
    }

    const BASE_CIRCUITS: &str = r#"{"version": 1, "conducts_tag": "conducts", "parts": []}"#;

    #[test]
    fn a_pack_circuit_part_on_its_own_block_is_merged_after_the_base() {
        let folder = scratch("circuit-own");
        let key = official();
        let blocks = br#"{"blocks":[{"name":"lever"}]}"#;
        let circuits = br#"{"version":1,"parts":[{"name":"vox-castle:lever","kind":"source"}]}"#;
        files_pack(&folder, &key, "vox-castle", &[("blocks.json", Kind::Blocks, blocks), ("circuits.json", Kind::Circuits, circuits)]);
        let rows = rows_of(&folder, &key, "vox-castle").unwrap();
        assert_eq!(rows.circuits.len(), 1);
        let r = resolved_rows("vox-castle", rows);
        let mut palette = base();
        add_block_names(&mut palette, std::slice::from_ref(&r)).unwrap();
        let text = merged_circuits(BASE_CIRCUITS, std::slice::from_ref(&r)).unwrap().expect("the pack adds a part");
        let names: Vec<String> = palette.clone();
        let rules = vox_core::circuit::Rules::from_json(&text, &names, &[]).unwrap();
        let id = u16::try_from(palette.iter().position(|n| n == "vox-castle:lever").unwrap() + 1).unwrap();
        assert_eq!(rules.part(id).map(|p| p.kind), Some(vox_core::circuit::PartKind::Source));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_pack_part_on_a_base_block_is_refused() {
        let folder = scratch("circuit-base");
        let key = official();
        let circuits = br#"{"version":1,"parts":[{"name":"grass","kind":"source"}]}"#;
        files_pack(&folder, &key, "vox-castle", &[("circuits.json", Kind::Circuits, circuits)]);
        let err = rows_of(&folder, &key, "vox-castle").unwrap_err();
        assert!(err.contains("is not one of this pack's blocks"), "{err}");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn pack_rows_refuse_rows_that_change_or_name_a_base_block() {
        let own = |v: serde_json::Value| check_pack_row("vox-castle", &v);
        // a row that fires on a base block, or on a tag that base blocks may carry
        assert!(own(serde_json::json!({"id":"a","when":{"block":"stone"},"then":[]})).is_err());
        assert!(own(serde_json::json!({"id":"a","when":{"block":"tag:burnable"},"then":[]})).is_err());
        // a row that writes a base block, or a neighbour
        let set = |b: &str| serde_json::json!({"id":"a","when":{"block":"vox-castle:tower"},"then":[{"set_block":b}]});
        assert!(own(set("dirt")).is_err());
        assert!(own(set("vox-castle:rust")).is_ok());
        let near = serde_json::json!({"id":"a","when":{"block":"vox-castle:tower"},"then":[{"set_block":"vox-castle:rust","on":"near"}]});
        assert!(own(near).unwrap_err().contains("acts on its cell only"));
        // a neighbour may be read: a base block or a tag
        let read = serde_json::json!({"id":"a","when":{"block":"vox-castle:tower"},"near":{"where":"faces","block":"tag:burnable","count":1},"then":[{"set_block":"vox-castle:rust"}]});
        assert!(own(read).is_ok());
    }

    #[test]
    fn a_pack_reaction_row_on_its_own_block_is_merged_after_the_base_and_fires_the_same_each_time() {
        let folder = scratch("reaction-own");
        let key = official();
        let blocks = br#"{"blocks":[{"name":"tower"},{"name":"rust"}]}"#;
        let reactions = br#"{"version":1,"reactions":[{"id":"castle_tower_rust","salt":150,"chance":200,
            "when":{"block":"vox-castle:tower"},"near":{"where":"faces","block":"grass","count":1},
            "then":[{"set_block":"vox-castle:rust"}]}]}"#;
        files_pack(&folder, &key, "vox-castle", &[("blocks.json", Kind::Blocks, blocks), ("reactions.json", Kind::Reactions, reactions)]);
        let r = resolved_rows("vox-castle", rows_of(&folder, &key, "vox-castle").unwrap());
        let mut palette = base();
        add_block_names(&mut palette, std::slice::from_ref(&r)).unwrap();
        let base_text = r#"{"version":1,"reactions":[{"id":"base_row","salt":100,"chance":10,
            "when":{"block":"stone"},"near":{"where":"faces","block":"grass","count":1},"then":[{"set_block":"dirt"}]}]}"#;
        let text = merged_reactions(Some(base_text), std::slice::from_ref(&r)).unwrap().expect("the pack adds a row");
        assert_eq!(merged_reactions(Some(base_text), std::slice::from_ref(&r)).unwrap().as_deref(), Some(text.as_str()));
        let mut names = palette.clone();
        names.push("air".into());
        let table = vox_core::reaction::Table::parse(&text, &names, &[]).unwrap();
        assert_eq!(table.rows.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["base_row", "castle_tower_rust"]);
        let row = &table.rows[1];
        assert_eq!((row.salt, row.chance), (150, 200));
        // the same cell gives the same answer every time: the row's own block matches, a base one does not
        for _ in 0..3 {
            assert!(vox_core::reaction::matches(&row.when, "vox-castle:tower", &[], |_| 0));
            assert!(!vox_core::reaction::matches(&row.when, "stone", &[], |_| 0));
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_colliding_salt_refuses_the_merge_and_names_the_owner() {
        let key = official();
        let folder = scratch("salt-collide");
        let row = |salt: u32, id: &str| format!(r#"{{"id":"{id}","salt":{salt},"chance":5,"when":{{"block":"vox-castle:tower"}},"near":{{"where":"faces","block":"grass","count":1}},"then":[{{"set_block":"vox-castle:rust"}}]}}"#);
        let file = |rows: &[String]| format!(r#"{{"version":1,"reactions":[{}]}}"#, rows.join(",")).into_bytes();
        let blocks = br#"{"blocks":[{"name":"tower"},{"name":"rust"}]}"#;
        files_pack(&folder, &key, "vox-castle", &[("blocks.json", Kind::Blocks, blocks), ("reactions.json", Kind::Reactions, &file(&[row(100, "castle_a")]))]);
        let castle = resolved_rows("vox-castle", rows_of(&folder, &key, "vox-castle").unwrap());
        let base_text = r#"{"version":1,"reactions":[{"id":"base_row","salt":100,"chance":10,"when":{"block":"stone"},"near":{"where":"faces","block":"grass","count":1},"then":[{"set_block":"dirt"}]}]}"#;
        let err = merged_reactions(Some(base_text), std::slice::from_ref(&castle)).unwrap_err();
        assert_eq!(err, r#"vox-castle: reaction "castle_a" salt 100 is already used by the base reactions"#);
        // two packs: the second one's salt is refused and the first is named
        let other = resolved_rows("vox-farm", PackRows { reactions: vec![serde_json::from_str(&row(100, "farm_a")).unwrap()], ..PackRows::default() });
        let err = merged_reactions(None, &[castle.clone(), other]).unwrap_err();
        assert!(err.contains("salt 100 is already used by vox-castle"), "{err}");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_oversized_circuits_or_reactions_file_is_refused_before_it_is_parsed() {
        let folder = scratch("pack-rows-cap");
        let key = official();
        let head = br#"{"version":1,"parts":[{"name":"vox-castle:lever","kind":"source"}]}"#;
        let mut over = head.to_vec();
        over.resize(MAX_CIRCUITS_FILE_BYTES as usize + 1, b' ');
        files_pack(&folder, &key, "vox-castle", &[("circuits.json", Kind::Circuits, &over)]);
        let err = rows_of(&folder, &key, "vox-castle").unwrap_err();
        assert!(err.contains("larger"), "{err}");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_pack_file_with_a_key_it_may_not_have_is_refused() {
        let folder = scratch("pack-rows-keys");
        let key = official();
        let body = br#"{"version":1,"parts":[],"conducts_tag":"copper"}"#;
        files_pack(&folder, &key, "vox-castle", &[("circuits.json", Kind::Circuits, body)]);
        assert!(rows_of(&folder, &key, "vox-castle").unwrap_err().contains("may have"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_pack_whose_salt_collides_with_the_base_refuses_the_world_at_open() {
        let (packs, db) = world_with_packs("palette-salt");
        // the default pack `vox-textures` carries a reaction row with salt 100
        let key = official();
        let blocks = br#"{"blocks":[{"name":"tower"}]}"#;
        let reactions = br#"{"version":1,"reactions":[{"id":"tower_rust","salt":100,"chance":5,"when":{"block":"vox-textures:tower"},"near":{"where":"faces","block":"grass","count":1},"then":[{"set_block":"vox-textures:tower"}]}]}"#;
        files_pack(&packs, &key, "vox-textures", &[("blocks.json", Kind::Blocks, blocks), ("reactions.json", Kind::Reactions, reactions)]);
        let base_reactions = r#"{"version":1,"reactions":[{"id":"base_row","salt":100,"chance":10,"when":{"block":"stone"},"near":{"where":"faces","block":"grass","count":1},"then":[{"set_block":"dirt"}]}]}"#;
        let mut c = Config::new(db.to_str().unwrap(), base());
        c.name = "palette-salt".into();
        c.signed_packs = Some(packs.clone());
        c.official_key = Some(official().verifying_key().to_bytes());
        c.reactions_json = Some(base_reactions.into());
        let err = match WorldState::open(c) {
            Ok(_) => panic!("a colliding salt must refuse the world"),
            Err(e) => e,
        };
        assert!(err.contains("salt 100 is already used by the base reactions"), "{err}");
        fs::remove_dir_all(&packs).unwrap();
    }
}
