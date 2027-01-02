//! Choosing the pack entries this client uses (from a pack's manifest, only the files a device at
//! this texture size and GPU format draws, and only the kinds the client has a decoder for), and
//! fetching them: a state machine per pack that asks a [`Fetcher`] for the signed manifest and
//! then for each wanted file, checks what comes back, keeps it in a [`Cache`] and hands it to
//! [`crate::files`] (docs/design/signed-packs.md, sections 4 and 9).
//!
//! The state machine does no I/O of its own and never blocks: the network is behind [`Fetcher`]
//! and the disk behind [`Cache`], and the caller drives it by calling [`PackFetch::poll`].

use std::collections::HashMap;
use std::hash::Hash;
use std::io::Read;
use std::path::{Path, PathBuf};

use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::prelude::{DetectChanges, NonSendMut, Res, Resource};
use vox_core::signed_pack::{
    Entry, HighWater, Kind, Manifest, PackId, PackRef, PackUse, Trust, Verified, accepts, check_file, check_uses,
    key_from_hex, key_hex, official_key, verify, verify_list, MAX_BODY_BYTES, MAX_LIST_BYTES, MAX_MARK_BYTES,
};

use crate::detail::Detail;
use crate::files;
use crate::materials::{PackFormat, effective_px, pick_format};

/// The kinds this client reads from a pack. `shapes` and `reactions` are not built yet
/// (signed-packs.md, section 2), so no decoder for them exists and no entry of those kinds is
/// fetched. `materials` is the texture pack's index: it is fetched so that `materials::network_set`
/// can check its slots against `data/materials.json`. Models, sounds, images and props are not
/// read from a pack (the client's own come with it, and the browser's through the start-up list,
/// by hash), so they are not fetched: the base pack's models alone are 173 MB, which the browser
/// would hold in memory and which held the textures back for minutes. A kind joins this list when
/// something reads it from [`PackDriver::ready_pack`].
pub const USED_KINDS: [Kind; 5] = [Kind::Blocks, Kind::Materials, Kind::Texture, Kind::Font, Kind::Data];

/// The entries of `m` this client uses for `kind`.
///
/// For [`Kind::Texture`] only the entries at `px` whose tag is `ktx2-<format>` (`format` is the
/// bare name, such as `bc`) are kept; without both, none are. Other kinds return every entry of
/// that kind, `px` and `format` ignored. A kind the client does not use gives none.
pub fn select<'a>(m: &'a Manifest, kind: Kind, px: Option<u32>, format: Option<&str>) -> Vec<&'a Entry> {
    if !USED_KINDS.contains(&kind) {
        return Vec::new();
    }
    m.entries
        .iter()
        .filter(|e| e.kind == kind)
        .filter(|e| match kind {
            Kind::Texture => match (px, format) {
                // the tag is `ktx2-` and the format name; strip_prefix avoids building a string per entry
                (Some(px), Some(f)) => e.px as u32 == px && e.format.strip_prefix("ktx2-") == Some(f),
                _ => false,
            },
            _ => true,
        })
        .collect()
}

/// The texture entries for a device that draws at `px` in `fmt`. The size is the one the device
/// actually draws ([`effective_px`]: raw is capped), so a request for 1024 raw gets the 256 raw set.
pub fn texture_entries(m: &Manifest, px: u32, fmt: PackFormat) -> Vec<&Entry> {
    select(m, Kind::Texture, Some(effective_px(px, fmt)), Some(fmt.as_str()))
}

/// The address the official packs are served from, before any other (signed-packs.md, section 4).
/// The server keeps the same string (`bins/vox-server/src/signed_packs.rs`).
pub const OFFICIAL_HOST: &str = "https://vox.fail/packs";

/// The most a signed manifest may take: the body cap and its 64-byte signature, plus one byte so
/// that a longer file reaches [`verify`] and is refused there rather than cut short.
const MANIFEST_READ: u64 = MAX_BODY_BYTES as u64 + 64 + 1;

/// Answers from background work (a thread, or the page's queue), kept until the driver takes them.
/// [`Mailbox::forget`] drops what is held and the answers still to come from work started before
/// it: they belong to a list that has since changed, so nobody would take them.
pub struct Mailbox<K, V> {
    epoch: u64,
    held: HashMap<K, V>,
}

impl<K, V> Default for Mailbox<K, V> {
    fn default() -> Self {
        Mailbox { epoch: 0, held: HashMap::new() }
    }
}

impl<K: Eq + Hash, V> Mailbox<K, V> {
    /// The epoch to note before the work starts; pass it back to [`Mailbox::put`].
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Keeps `value` for `key`, unless [`Mailbox::forget`] has run since `epoch` was noted.
    pub fn put(&mut self, epoch: u64, key: K, value: V) {
        if epoch == self.epoch {
            self.held.insert(key, value);
        }
    }

    /// The answer for `key`, if it has come in (it is taken once).
    pub fn take(&mut self, key: &K) -> Option<V> {
        self.held.remove(key)
    }

    pub fn forget(&mut self) {
        self.epoch += 1;
        self.held.clear();
    }
}

/// Fetches addresses without blocking. [`Fetcher::request`] starts one and returns at once;
/// [`Fetcher::take`] hands the answer over once it has come in. The browser and native drivers
/// implement it (step R4.5); tests use a fake.
pub trait Fetcher {
    /// Starts a fetch of `url`, reading at most `max_bytes`. The caller checks the length and the
    /// hash of what comes back; the fetcher only stops reading.
    fn request(&mut self, url: &str, max_bytes: u64);
    /// The answer to an earlier `request` of `url`, or `None` while it is still pending.
    fn take(&mut self, url: &str) -> Option<Result<Vec<u8>, String>>;
    /// Drops the answers held, and those still to come from requests made before this call.
    fn forget(&mut self);
}

/// Files kept by their BLAKE3 hash. Reads are asked for and taken back, as [`Fetcher`] does, so a
/// disk read never holds the frame. What comes back is checked again before use, so a damaged copy
/// is fetched again.
pub trait Cache {
    /// Starts reading the copy of `hash`, at most `max_bytes` of it.
    fn request(&mut self, hash: &[u8; 32], max_bytes: u64);
    /// The answer to an earlier `request`: `None` while it is pending, `Some(None)` when there is no
    /// copy.
    fn take(&mut self, hash: &[u8; 32]) -> Option<Option<Vec<u8>>>;
    fn put(&mut self, hash: &[u8; 32], bytes: &[u8]);
    /// Drops the answers held, and those still to come from reads made before this call.
    fn forget(&mut self);
}

/// Where one pack is in its fetch (signed-packs.md, section 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackState {
    /// listed by the world; nothing asked yet
    Needed,
    /// the signed manifest is being fetched (or read from the cache)
    Manifest,
    /// the manifest is accepted; `done` of `total` files are in
    Files { done: usize, total: usize },
    /// every file the device uses is in [`crate::files`]
    Ready,
    /// it cannot be had, and why; a new fetch tries again
    Missing(String),
}

/// What one [`PackFetch::poll`] found. The caller stops polling once `done`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub ready: usize,
    pub missing: usize,
    /// every pack is ready or missing
    pub done: bool,
}

/// One pack of the world's list, with its state and what the current step is doing.
struct Pack {
    usage: PackUse,
    /// the publisher's key and the pack id, parsed from the list (checked by `check_uses`)
    key: [u8; 32],
    id: PackId,
    state: PackState,
    /// the addresses to try in order, and the index of the one in use
    bases: Vec<String>,
    base: usize,
    /// the files the manifest says the device uses, and the index of the one being fetched
    wanted: Vec<Entry>,
    next: usize,
    /// bytes of the world's budget this pack takes (set when its manifest is accepted)
    need: u64,
    /// the verified manifest, kept once accepted, so the client can read a ready pack's entries
    manifest: Option<Manifest>,
}

impl Pack {
    fn new(usage: PackUse) -> Result<Pack, String> {
        Ok(Pack {
            key: key_from_hex(&usage.publisher)?,
            id: PackId::from_hex(&usage.id)?,
            usage,
            state: PackState::Needed,
            bases: Vec::new(),
            base: 0,
            wanted: Vec::new(),
            next: 0,
            need: 0,
            manifest: None,
        })
    }
}

/// The entries a manifest says this device uses (see [`wanted_for`]).
type Wanted = Box<dyn Fn(&Manifest) -> Vec<Entry>>;

/// The fetch for one world's packs. Each pack runs its own state machine; [`PackFetch::poll`]
/// drives them. Only one request is outstanding at a time, for the first pack that is not
/// finished, so the fetcher's answers never meet two packs asking for one address.
pub struct PackFetch {
    packs: Vec<Pack>,
    trust: Trust,
    high: HighWater,
    /// the files a manifest says this device uses ([`select`] and [`texture_entries`] pick them)
    wanted: Wanted,
    /// the most bytes the world's packs may take together
    budget: u64,
    inflight: bool,
    /// the hash of the cache read asked for and not yet taken (its answer is waited for, not asked again)
    cache_asked: Option<[u8; 32]>,
    /// set when an accepted manifest moved a high-water mark; [`PackFetch::high_water_changed`] reads it
    changed: bool,
}

impl PackFetch {
    /// A fetch for `uses` (the list a `Welcome` carries; checked here by `check_uses`). `high` is
    /// the caller's high-water marks, read from its file; a version below a mark is refused. Read
    /// it back with [`PackFetch::high_water`] to save the marks this fetch moved.
    pub fn new(
        uses: Vec<PackUse>,
        trust: Trust,
        high: HighWater,
        wanted: impl Fn(&Manifest) -> Vec<Entry> + 'static,
        budget_bytes: u64,
    ) -> Result<PackFetch, String> {
        Ok(PackFetch { packs: packs_of(uses)?, trust, high, wanted: Box::new(wanted), budget: budget_bytes, inflight: false, cache_asked: None, changed: false })
    }

    /// A new list (a `Travel` to another world). Ready packs that the new list holds again keep
    /// their state; the files of every other id are forgotten, so a pack not listed any more is
    /// not read from [`crate::files`].
    pub fn set_uses(&mut self, uses: Vec<PackUse>) -> Result<(), String> {
        let fresh = packs_of(uses)?;
        let mut old = std::mem::take(&mut self.packs);
        let mut kept = Vec::with_capacity(fresh.len());
        for f in fresh {
            match old.iter().position(|p| p.id == f.id && p.state == PackState::Ready) {
                Some(j) => kept.push(old.swap_remove(j)),
                None => kept.push(f),
            }
        }
        for p in &old {
            if !kept.iter().any(|q| q.id == p.id) {
                files::forget(&pack_dir(p.id));
            }
        }
        self.packs = kept;
        // the request in hand (if any) was for a pack that may now be gone, so its answer is not
        // waited for. The fetcher may still hold that answer; a driver should drop it too. Every
        // answer is checked before use, so a stale one can only cost a retry.
        self.inflight = false;
        self.cache_asked = None;
        Ok(())
    }

    /// The high-water marks, with the ones this fetch accepted.
    pub fn high_water(&self) -> &HighWater {
        &self.high
    }

    /// Whether an accepted manifest has moved a high-water mark since the last call. Reading it
    /// clears the flag, so a driver writes [`PackFetch::high_water`] to its file only when this is
    /// true (and keeps the marks in memory if that write fails).
    pub fn high_water_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Each pack of the list with its state, in list order.
    pub fn states(&self) -> impl Iterator<Item = (&PackUse, &PackState)> {
        self.packs.iter().map(|p| (&p.usage, &p.state))
    }

    /// The manifest of the first pack named `name` that is Ready, and its folder under
    /// [`crate::files`] (`packs/<id>/`, the files it holds are checked and kept there).
    pub fn ready_pack(&self, name: &str) -> Option<(String, &Manifest)> {
        let p = self.packs.iter().find(|p| p.usage.name == name && p.state == PackState::Ready)?;
        Some((pack_dir(p.id), p.manifest.as_ref()?))
    }

    /// Moves the fetch on as far as the fetcher's answers and the cache allow, then says where it
    /// stands. Never blocks: a pack waiting for an answer returns at once, and the next call takes
    /// it up. Call it until [`Progress::done`].
    ///
    /// Every manifest comes first, in list order (so the byte budget is shared out in list order),
    /// then the files, the pack needing the fewest bytes first. The base pack's models are most of
    /// two hundred megabytes, and the textures, which show on every block, would otherwise wait
    /// behind them for minutes.
    pub fn poll(&mut self, fetcher: &mut dyn Fetcher, cache: &mut dyn Cache) -> Progress {
        for i in 0..self.packs.len() {
            if !matches!(self.packs[i].state, PackState::Needed | PackState::Manifest) {
                continue;
            }
            // `drive` returns only when the pack has its files to fetch, is finished, or is waiting
            if self.drive(i, true, fetcher, cache) {
                return self.progress();
            }
        }
        let mut fetching: Vec<usize> = (0..self.packs.len()).filter(|&i| matches!(self.packs[i].state, PackState::Files { .. })).collect();
        fetching.sort_by_key(|&i| (self.packs[i].need, i));
        for i in fetching {
            if self.drive(i, false, fetcher, cache) {
                break;
            }
        }
        self.progress()
    }

    fn progress(&self) -> Progress {
        let ready = self.packs.iter().filter(|p| p.state == PackState::Ready).count();
        let missing = self.packs.iter().filter(|p| matches!(p.state, PackState::Missing(_))).count();
        Progress { ready, missing, done: ready + missing == self.packs.len() }
    }

    /// Runs pack `i` until it is finished (false) or waiting for an answer (true); with
    /// `manifest_only`, also until it has its manifest and files to fetch (false).
    fn drive(&mut self, i: usize, manifest_only: bool, fetcher: &mut dyn Fetcher, cache: &mut dyn Cache) -> bool {
        loop {
            let waiting = match self.packs[i].state {
                PackState::Needed => {
                    self.begin(i);
                    false
                }
                PackState::Manifest => self.manifest_step(i, fetcher, cache),
                PackState::Files { .. } if manifest_only => return false,
                PackState::Files { .. } => self.file_step(i, fetcher, cache),
                PackState::Ready | PackState::Missing(_) => return false,
            };
            if waiting {
                return true;
            }
        }
    }

    /// Starts pack `i`: its manifest is asked for at each address its use lists.
    fn begin(&mut self, i: usize) {
        let official = self.packs[i].key == self.trust.official;
        let p = &mut self.packs[i];
        p.bases = addresses(&p.usage, official, &[]);
        p.base = 0;
        p.state = PackState::Manifest;
    }

    /// The cache's copy of `hash`, asked for and then taken back: `None` while the read is pending
    /// (the caller waits), else `Some(bytes)` or `Some(None)` for no copy. Asking once per hash is
    /// what keeps a frame from waiting on the disk.
    fn cached(&mut self, hash: &[u8; 32], max_bytes: u64, cache: &mut dyn Cache) -> Option<Option<Vec<u8>>> {
        if self.cache_asked != Some(*hash) {
            cache.request(hash, max_bytes);
            self.cache_asked = Some(*hash);
            return None;
        }
        let answer = cache.take(hash)?;
        self.cache_asked = None;
        Some(answer)
    }

    /// One step of a pack fetching its manifest: the cache first (a copy is checked as a fetched
    /// one is), then the next address.
    fn manifest_step(&mut self, i: usize, fetcher: &mut dyn Fetcher, cache: &mut dyn Cache) -> bool {
        let id = self.packs[i].id;
        if !self.inflight && self.packs[i].base == 0 {
            match self.cached(&id.0, MANIFEST_READ, cache) {
                None => return true,
                Some(Some(bytes)) => match self.check_manifest(i, &bytes) {
                    Ok(v) => {
                        self.accept(i, v);
                        return false;
                    }
                    Err(e) => crate::note!("{}: the cached manifest is damaged ({e}); fetching it again", self.packs[i].usage.name),
                },
                Some(None) => {}
            }
        }
        let base = self.packs[i].base;
        let Some(root) = self.packs[i].bases.get(base).cloned() else {
            self.refuse(i, "no address has its signed manifest".into());
            return false;
        };
        let url = format!("{root}/{}", id.to_hex());
        if !self.inflight {
            fetcher.request(&url, MANIFEST_READ);
            self.inflight = true;
            return true;
        }
        match fetcher.take(&url) {
            None => true,
            Some(answer) => {
                self.inflight = false;
                match answer.and_then(|bytes| self.check_manifest(i, &bytes).map(|v| (v, bytes))) {
                    Ok((v, bytes)) => {
                        cache.put(&id.0, &bytes);
                        self.accept(i, v);
                    }
                    Err(e) => {
                        crate::note!("{}: {e} from {root}; trying the next address", self.packs[i].usage.name);
                        self.packs[i].base += 1;
                    }
                }
                false
            }
        }
    }

    /// One step of a pack fetching its files: the next file from the cache (checked again), or the
    /// next address for it.
    fn file_step(&mut self, i: usize, fetcher: &mut dyn Fetcher, cache: &mut dyn Cache) -> bool {
        let p = &self.packs[i];
        let entry = p.wanted[p.next].clone();
        let base = p.base;
        if !self.inflight && base == 0 {
            match self.cached(&entry.hash, entry.len, cache) {
                None => return true,
                Some(Some(bytes)) => match check_file(&entry, &bytes) {
                    Ok(()) => {
                        self.file_done(i, bytes);
                        return false;
                    }
                    Err(e) => crate::note!("a cached copy of {} is damaged ({e}); fetching it again", entry.path),
                },
                Some(None) => {}
            }
        }
        let Some(root) = self.packs[i].bases.get(base).cloned() else {
            self.refuse(i, format!("{} is at no address that has it", entry.path));
            return false;
        };
        let url = format!("{root}/{}", key_hex(&entry.hash));
        if !self.inflight {
            // one byte more than the entry's length, so a longer file is seen and refused
            fetcher.request(&url, entry.len.saturating_add(1));
            self.inflight = true;
            return true;
        }
        match fetcher.take(&url) {
            None => true,
            Some(answer) => {
                self.inflight = false;
                match answer.and_then(|bytes| check_file(&entry, &bytes).map(|()| bytes)) {
                    Ok(bytes) => {
                        cache.put(&entry.hash, &bytes);
                        self.file_done(i, bytes);
                    }
                    Err(e) => {
                        crate::note!("{}: {e} from {root}; trying the next address", entry.path);
                        self.packs[i].base += 1;
                    }
                }
                false
            }
        }
    }

    /// Checks a signed file as the pack's manifest: it verifies (trusted key, signature, canonical
    /// body), and it is the file the list's id names. A wrong id is a bad address, not a refusal.
    fn check_manifest(&self, i: usize, bytes: &[u8]) -> Result<Verified, String> {
        let v = verify(bytes, |k| self.trust.trusts(k))?;
        if v.id != self.packs[i].id {
            return Err("the file is not the one its id names".into());
        }
        Ok(v)
    }

    /// Takes a verified manifest for pack `i`: the list's name and publisher (a pin on its id), the
    /// trust rules, the high-water mark, and the world's budget. Then its files are wanted, or it
    /// is ready when none are.
    fn accept(&mut self, i: usize, v: Verified) {
        let p = &self.packs[i];
        let r = PackRef { name: p.usage.name.clone(), publisher: p.key, min_version: 0, pin: Some(p.id), urls: Vec::new() };
        if let Err(e) = accepts(&r, &v, &self.trust).and_then(|()| self.high.check(&v)) {
            return self.refuse(i, e);
        }
        let wanted = (self.wanted)(&v.manifest);
        let need = wanted.iter().fold(0u64, |sum, e| sum.saturating_add(e.len));
        let held = self.packs.iter().fold(0u64, |sum, p| sum.saturating_add(p.need));
        if held.saturating_add(need) > self.budget {
            let left = self.budget.saturating_sub(held);
            return self.refuse(i, format!("its files need {need} bytes; the world's byte budget has {left} left"));
        }
        // the mark moves only now: the manifest has verified and been accepted
        let before = self.high.clone();
        self.high.note(&v);
        self.changed |= self.high != before;
        let official = self.packs[i].key == self.trust.official;
        let bases = addresses(&self.packs[i].usage, official, &v.manifest.mirrors);
        let p = &mut self.packs[i];
        p.bases = bases;
        p.base = 0;
        p.need = need;
        p.next = 0;
        p.wanted = wanted;
        p.state = if p.wanted.is_empty() {
            PackState::Ready
        } else {
            PackState::Files { done: 0, total: p.wanted.len() }
        };
        let version = v.manifest.version;
        crate::note!("{} version {}: {} files to get", p.usage.name, version, p.wanted.len());
        p.manifest = Some(v.manifest);
    }

    /// A verified file of pack `i` (the bytes are checked): it goes into [`crate::files`] under the
    /// pack's id, so two packs of one name never share an entry.
    fn file_done(&mut self, i: usize, bytes: Vec<u8>) {
        let p = &mut self.packs[i];
        let path = format!("{}{}", pack_dir(p.id), p.wanted[p.next].path);
        files::put(&path, bytes);
        p.next += 1;
        p.base = 0;
        p.state = if p.next == p.wanted.len() {
            PackState::Ready
        } else {
            PackState::Files { done: p.next, total: p.wanted.len() }
        };
    }

    /// Pack `i` cannot be had: its state says why, and its share of the budget is released.
    fn refuse(&mut self, i: usize, why: String) {
        let p = &mut self.packs[i];
        crate::note!("pack {} is missing: {why}", p.usage.name);
        p.need = 0;
        p.wanted.clear();
        p.state = PackState::Missing(why);
    }
}

/// The most bytes one world's packs may take together. A first guess to measure (signed-packs.md,
/// section 9). The browser holds every byte in memory, so it gets less.
#[cfg(target_arch = "wasm32")]
const BUDGET: u64 = 256 << 20;
#[cfg(not(target_arch = "wasm32"))]
const BUDGET: u64 = 1 << 30;

/// The packs the world named in its `Welcome`, kept until the next one. A `Travel` leaves them as they
/// are until the new world's `Welcome` replaces them, so a trip that fails and returns to the old
/// world finds its list again; the driver then forgets the files of any pack the new list drops.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct WorldPacks(pub Vec<PackUse>);

/// The entries a device at `px` in `fmt` uses: its texture size and format, and every entry of the
/// other kinds the client reads ([`select`]).
fn wanted_for(px: u32, fmt: PackFormat) -> impl Fn(&Manifest) -> Vec<Entry> + 'static {
    let px = effective_px(px, fmt);
    move |m: &Manifest| -> Vec<Entry> {
        USED_KINDS.iter().flat_map(|k| select(m, *k, Some(px), Some(fmt.as_str()))).cloned().collect()
    }
}

/// The high-water marks from `path`. A missing file gives none, as on a first run or in a new cache
/// folder. A file that is damaged or cannot be read is an error: a version below a mark the client
/// cannot read could then come back, so the caller fetches nothing (signed-packs.md, section 4).
fn load_high(path: Option<&Path>) -> Result<HighWater, String> {
    let Some(path) = path else { return Ok(HighWater::default()) };
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HighWater::default()),
        Err(e) => return Err(format!("the high-water file {} can't be opened ({e})", path.display())),
    };
    // one byte past the cap, so a longer file is refused by from_text rather than cut short
    let mut text = String::new();
    file.take(MAX_MARK_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("the high-water file {} can't be read ({e})", path.display()))?;
    HighWater::from_text(&text).map_err(|e| format!("the high-water file {} is damaged ({e})", path.display()))
}

/// Keeps a world's packs fetched: the app's fetcher, the cache, and the [`PackFetch`] for the list
/// in use. It is a non-send resource, since the browser's fetcher holds `Rc`s. [`drive_packs`] feeds
/// it the list and polls it each frame.
pub struct PackDriver {
    /// the built-in official key (`vox_core::signed_pack::official_key`), or None in a test with no official key
    official: Option<[u8; 32]>,
    fetcher: Box<dyn Fetcher>,
    cache: Box<dyn Cache>,
    /// where the high-water marks are written; none in the browser, which keeps no mark of its own
    high_path: Option<PathBuf>,
    fetch: Option<PackFetch>,
    /// the list in use has finished and been reported
    reported: bool,
    /// the directory's address (no trailing slash), where the publisher list is asked for; None: no
    /// list is asked for, and the cached list (if any) is all there is
    directory: Option<String>,
    /// the signed publisher list as last verified, kept on disk (native only; none in the browser)
    list_cache: Option<PathBuf>,
    /// a world's list waiting for its publisher list (see [`PackDriver::take_list`])
    pending: Option<Pending>,
}

impl PackDriver {
    pub fn new(
        official: Option<[u8; 32]>,
        fetcher: Box<dyn Fetcher>,
        cache: Box<dyn Cache>,
        high_path: Option<PathBuf>,
    ) -> PackDriver {
        PackDriver { official, fetcher, cache, high_path, fetch: None, reported: false, directory: None, list_cache: None, pending: None }
    }

    /// Asks the directory at `base` (`https://vox.fail`) for the publisher list (signed-packs.md,
    /// section 5) before a world's packs are fetched. Without it only the cached list is used.
    pub fn with_directory(mut self, base: &str) -> PackDriver {
        self.directory = Some(base.to_string());
        self
    }

    /// The driver for the desktop: a disk cache and the high-water file under the player's own
    /// folder, not the install's (a Steam install may be read-only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn desktop(fetcher: Box<dyn Fetcher>) -> PackDriver {
        let root = files::user_dir().join("cache");
        let cache = DiskCache::new(root.join("signed-packs"));
        let mut d = PackDriver::new(Some(official_key()), fetcher, Box::new(cache), Some(root.join("high-water.txt")));
        d.list_cache = Some(root.join("signed-packs").join("publishers"));
        d
    }

    /// The driver for the browser: nothing is kept across visits, and no mark is written.
    pub fn browser(fetcher: Box<dyn Fetcher>) -> PackDriver {
        PackDriver::new(Some(official_key()), fetcher, Box::new(NoCache), None)
    }

    /// A world's list, or the empty one after a `Travel`. The first non-empty list starts the fetch;
    /// later ones are handed to it ([`PackFetch::set_uses`] forgets what the new list drops). With
    /// no official key (only a test driver has none), nothing starts.
    pub fn set_list(&mut self, uses: &[PackUse], px: u32, fmt: PackFormat) {
        self.reported = false;
        if let Some(f) = self.fetch.as_mut() {
            if let Err(e) = f.set_uses(uses.to_vec()) {
                crate::note!("packs: {e}");
            }
            // a request in hand belongs to the list that has just gone; its answer is dropped
            self.fetcher.forget();
            self.cache.forget();
            return;
        }
        if uses.is_empty() {
            // a list emptied while the publisher list is still asked for is not wanted any more
            if self.pending.take().is_some() {
                self.fetcher.forget();
            }
            return;
        }
        if self.official.is_none() {
            crate::note!("packs: the world names {} packs, but no official key is set, so none are fetched", uses.len());
            return;
        }
        match self.pending.as_mut() {
            // still waiting for the publisher list: the newest list and device settings are kept
            Some(p) => {
                p.uses = uses.to_vec();
                p.px = px;
                p.fmt = fmt;
            }
            None => self.pending = Some(Pending { uses: uses.to_vec(), px, fmt, asked: false }),
        }
    }

    /// The folder and manifest of a ready pack named `name` in the world's list (see
    /// [`PackFetch::ready_pack`]); none while no list is fetched.
    pub fn ready_pack(&self, name: &str) -> Option<(String, &Manifest)> {
        self.fetch.as_ref()?.ready_pack(name)
    }

    /// One step of the fetch (it never waits). A moved high-water mark is written, and the list's
    /// end is said once.
    pub fn poll(&mut self) {
        self.take_list();
        let PackDriver { fetcher, cache, high_path, fetch, reported, .. } = self;
        let Some(f) = fetch.as_mut() else { return };
        let p = f.poll(&mut **fetcher, &mut **cache);
        if f.high_water_changed()
            && let Some(path) = high_path.as_ref()
            && let Err(e) = write_now(path, f.high_water().to_text().as_bytes())
        {
            crate::note!("packs: the high-water file can't be written ({e}); its marks are kept in memory");
        }
        if p.done && !*reported {
            *reported = true;
            crate::note!("packs: {} ready, {} missing", p.ready, p.missing);
        }
    }

    /// Moves a waiting list on; it never waits. The directory is asked for the publisher list once,
    /// and when the answer is in (or at once, with no directory) the pack fetch starts with the trust
    /// [`publisher_trust`] gives. The list is read once per session, as the first pack fetch is.
    fn take_list(&mut self) {
        let Some(official) = self.official else { return };
        let Some(p) = self.pending.as_mut() else { return };
        let got = match self.directory.as_deref().map(list_url) {
            // no directory to ask: the cached list, if any, is all there is
            None => None,
            Some(url) => {
                if !p.asked {
                    p.asked = true;
                    self.fetcher.request(&url, MAX_LIST_BYTES as u64);
                    return;
                }
                match self.fetcher.take(&url) {
                    None => return,
                    answer => answer,
                }
            }
        };
        let Some(p) = self.pending.take() else { return };
        let trust = publisher_trust(official, self.list_cache.as_deref(), got);
        self.start(p, trust);
    }

    /// Starts the pack fetch for a list, with the trust it is checked against. The high-water marks
    /// are read first; if they cannot be read nothing is fetched, and the next list tries again.
    fn start(&mut self, p: Pending, trust: Trust) {
        let high = match load_high(self.high_path.as_deref()) {
            Ok(h) => h,
            Err(e) => {
                // fail closed: nothing is fetched until the file is mended or removed by hand. Each
                // new list tries again, so a fixed file takes effect at the next Welcome or Travel.
                crate::note!("packs: {e}; no pack is fetched until it is fixed or removed");
                return;
            }
        };
        match PackFetch::new(p.uses, trust, high, wanted_for(p.px, p.fmt), BUDGET) {
            Ok(f) => self.fetch = Some(f),
            Err(e) => crate::note!("packs: {e}"),
        }
    }
}

/// A world's list, waiting for its publisher list (see [`PackDriver::take_list`]).
struct Pending {
    uses: Vec<PackUse>,
    px: u32,
    fmt: PackFormat,
    /// the publisher list has been asked for (once per list)
    asked: bool,
}

/// The trust a pack fetch is checked against (signed-packs.md, section 5): the official key, and
/// the publisher list if one is held. `fetched` is the directory's answer (None: none was asked for).
/// An answer that verifies with the official key and is not lower in serial than the cached list is
/// taken, and written to `cache`. Otherwise the cached list is used; with none, only the official key
/// is trusted. The age rule is the server's, so it is not applied here.
fn publisher_trust(official: [u8; 32], cache: Option<&Path>, fetched: Option<Result<Vec<u8>, String>>) -> Trust {
    let mut trust = Trust { official, list: None };
    if let Some(bytes) = cache.and_then(read_list_cache) {
        match verify_list(&bytes, &official) {
            // a Trust with no list yet takes any verified list
            Ok(l) => {
                let _ = trust.accept_newer(l);
            }
            Err(e) => crate::note!("packs: the cached publisher list is refused ({e})"),
        }
    }
    match fetched {
        None => {}
        Some(Err(e)) => crate::note!("packs: the publisher list can't be fetched ({e}); using the cached one"),
        Some(Ok(bytes)) => match verify_list(&bytes, &official) {
            Err(e) => crate::note!("packs: the publisher list from the directory is refused ({e}); using the cached one"),
            Ok(l) => match trust.accept_newer(l) {
                Ok(()) => {
                    if let Some(path) = cache
                        && let Err(e) = write_now(path, &bytes)
                    {
                        crate::note!("packs: the publisher list can't be cached ({e})");
                    }
                }
                Err(e) => crate::note!("packs: {e}; using the cached one"),
            },
        },
    }
    trust
}

/// The publisher list's address on the directory (signed-packs.md, section 5).
fn list_url(base: &str) -> String {
    format!("{}/api/signed-packs/publishers", base.trim_end_matches('/'))
}

/// The cached publisher list's bytes, at most the list's cap (one byte more is read, so a longer file
/// is refused by `verify_list`, not cut short). None when there is no file.
#[cfg(not(target_arch = "wasm32"))]
fn read_list_cache(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_LIST_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The browser keeps no list between visits.
#[cfg(target_arch = "wasm32")]
fn read_list_cache(_path: &Path) -> Option<Vec<u8>> {
    None
}

/// Hands the world's list to the driver when it changes, then polls the fetch. Runs each frame and
/// never blocks.
pub fn drive_packs(
    worlds: Res<WorldPacks>,
    detail: Option<Res<Detail>>,
    support: Option<Res<CompressedImageFormatSupport>>,
    mut driver: NonSendMut<PackDriver>,
) {
    if worlds.is_changed() {
        let px = Detail::of(detail.as_deref()).texture_px;
        let fmt = pick_format(support.map_or(CompressedImageFormats::NONE, |s| s.0));
        driver.set_list(&worlds.0, px, fmt);
    }
    driver.poll();
}

/// The desktop's cache: one file per hash in `dir`. Reads run on a thread (as the fetcher's do), and
/// what comes back is not hashed here: the caller's `check_file` does that once, and a copy that
/// fails it is fetched again and written over (signed-packs.md, section 9).
#[cfg(not(target_arch = "wasm32"))]
pub struct DiskCache {
    dir: PathBuf,
    answers: CacheAnswers,
}

/// The reads' answers, by hash: `None` for no copy. Shared with the threads that read.
#[cfg(not(target_arch = "wasm32"))]
type CacheAnswers = std::sync::Arc<std::sync::Mutex<Mailbox<[u8; 32], Option<Vec<u8>>>>>;

#[cfg(not(target_arch = "wasm32"))]
impl DiskCache {
    pub fn new(dir: PathBuf) -> DiskCache {
        DiskCache { dir, answers: Default::default() }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Cache for DiskCache {
    fn request(&mut self, hash: &[u8; 32], max_bytes: u64) {
        let path = self.dir.join(key_hex(hash));
        let answers = self.answers.clone();
        let hash = *hash;
        let epoch = answers.lock().unwrap_or_else(|e| e.into_inner()).epoch();
        std::thread::spawn(move || {
            let bytes = std::fs::File::open(&path).ok().and_then(|f| {
                let mut out = Vec::new();
                f.take(max_bytes).read_to_end(&mut out).ok().map(|_| out)
            });
            answers.lock().unwrap_or_else(|e| e.into_inner()).put(epoch, hash, bytes);
        });
    }

    fn take(&mut self, hash: &[u8; 32]) -> Option<Option<Vec<u8>>> {
        self.answers.lock().unwrap_or_else(|e| e.into_inner()).take(hash)
    }

    fn put(&mut self, hash: &[u8; 32], bytes: &[u8]) {
        write_later(self.dir.join(key_hex(hash)), bytes.to_vec());
    }

    fn forget(&mut self) {
        self.answers.lock().unwrap_or_else(|e| e.into_inner()).forget();
    }
}

/// The browser keeps nothing between visits.
pub struct NoCache;

impl Cache for NoCache {
    fn request(&mut self, _hash: &[u8; 32], _max_bytes: u64) {}

    fn take(&mut self, _hash: &[u8; 32]) -> Option<Option<Vec<u8>>> {
        Some(None)
    }

    fn put(&mut self, _hash: &[u8; 32], _bytes: &[u8]) {}

    fn forget(&mut self) {}
}

/// Writes `bytes` to `path` on a thread, so the frame does not wait for the disk. The bytes go to a
/// `.tmp` file first and are renamed into place. Used for cache copies only: two writes of one name
/// can share the temporary file, which leaves a damaged copy that the check on read refuses.
#[cfg(not(target_arch = "wasm32"))]
fn write_later(path: PathBuf, bytes: Vec<u8>) {
    std::thread::spawn(move || {
        let Some(dir) = path.parent() else { return };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    });
}

/// Writes the high-water file: a temporary name of its own, then a rename, so a reader never sees a
/// half file. It runs on the frame, since it is a few bytes and written only when a mark moves; two
/// writes cannot share a temporary file, so the last one written is the file that stays.
#[cfg(not(target_arch = "wasm32"))]
fn write_now(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder for it"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// The browser writes no high-water file (its driver has no path for one).
#[cfg(target_arch = "wasm32")]
fn write_now(_path: &Path, _bytes: &[u8]) -> std::io::Result<()> {
    Ok(())
}

pub use vox_core::netguard::forbidden;

/// The packs of a list, checked (`check_uses`) and in list order.
fn packs_of(uses: Vec<PackUse>) -> Result<Vec<Pack>, String> {
    check_uses(&uses)?;
    uses.into_iter().map(Pack::new).collect()
}

/// The folder a pack's files live in under [`crate::files`]: its id, not its name.
fn pack_dir(id: PackId) -> String {
    format!("signed-packs/{}/", id.to_hex())
}

/// The addresses a pack is asked at, in order (section 4): the official host for a pack the official
/// key signs, then the use's urls, then the manifest's mirrors (none for the manifest itself).
fn addresses(usage: &PackUse, official: bool, mirrors: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if official {
        out.push(OFFICIAL_HOST.into());
    }
    out.extend(usage.urls.iter().cloned());
    out.extend(mirrors.iter().cloned());
    out.into_iter().map(|u| u.trim_end_matches('/').to_string()).collect()
}

#[cfg(test)]
mod select {
    use super::*;

    /// A manifest with the four sizes in four formats (`bc`, `astc`, `etc2`, `raw`), one texture
    /// per size and format, plus one entry of each used and unused kind.
    fn manifest() -> Manifest {
        let mut entries = Vec::new();
        for (px, fmt) in [(128u16, "bc"), (256, "bc"), (512, "bc"), (1024, "bc")]
            .into_iter()
            .chain([(128, "astc"), (256, "astc"), (512, "astc"), (1024, "astc")])
            .chain([(128, "etc2"), (256, "etc2"), (512, "etc2"), (1024, "etc2")])
            .chain([(128, "raw"), (256, "raw"), (512, "raw"), (1024, "raw")])
        {
            entries.push(entry(&format!("textures/colour.{px}.{fmt}.ktx2"), Kind::Texture, &format!("ktx2-{fmt}"), px));
        }
        entries.push(entry("data/blocks.json", Kind::Blocks, "json", 0));
        entries.push(entry("shapes/cube.json", Kind::Shapes, "json", 0));
        entries.push(entry("reactions/fire.json", Kind::Reactions, "json", 0));
        entries.push(entry("materials/index.json", Kind::Materials, "json", 0));
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Manifest {
            format: vox_core::signed_pack::FORMAT,
            name: "vox-textures".into(),
            version: 1,
            publisher: [7; 32],
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        }
    }

    fn entry(path: &str, kind: Kind, format: &str, px: u16) -> Entry {
        Entry { path: path.into(), kind, format: format.into(), px, len: 1, hash: [0; 32] }
    }

    #[test]
    fn asking_for_256_bc_gives_only_that() {
        let m = manifest();
        let got = select(&m, Kind::Texture, Some(256), Some("bc"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "textures/colour.256.bc.ktx2");
        // the same through the device's size and format
        let via = texture_entries(&m, 256, PackFormat::Bc);
        assert_eq!(via.len(), 1);
        assert_eq!(via[0].path, "textures/colour.256.bc.ktx2");
    }

    #[test]
    fn texture_needs_both_px_and_format() {
        let m = manifest();
        assert!(select(&m, Kind::Texture, None, Some("bc")).is_empty());
        assert!(select(&m, Kind::Texture, Some(256), None).is_empty());
        assert!(select(&m, Kind::Texture, Some(300), Some("bc")).is_empty());
        assert_eq!(select(&m, Kind::Texture, Some(256), Some("astc")).len(), 1);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn raw_is_capped_on_native() {
        // raw is drawn at most at 256 on native (materials::effective_px), so 1024 raw gives the 256 set
        let m = manifest();
        let got = texture_entries(&m, 1024, PackFormat::Raw);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "textures/colour.256.raw.ktx2");
    }

    #[test]
    fn kind_the_client_has_no_use_for_gives_none() {
        let m = manifest();
        assert!(select(&m, Kind::Shapes, None, None).is_empty());
        assert!(select(&m, Kind::Reactions, None, None).is_empty());
        for kind in [Kind::Model, Kind::Sound, Kind::Image, Kind::Prop] {
            assert!(select(&m, kind, None, None).is_empty(), "{kind:?} is not read from a pack, so not fetched");
        }
        // materials is used now (the texture pack's index), so it is selected
        assert_eq!(select(&m, Kind::Materials, None, None).len(), 1);
    }

    #[test]
    fn used_kinds_return_all_their_entries() {
        let m = manifest();
        let got = select(&m, Kind::Blocks, None, None);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "data/blocks.json");
    }
}

#[cfg(test)]
mod state {
    use super::*;
    use std::collections::HashMap;
    use std::path::Path;

    use vox_core::auth::key_from_seed;
    use vox_core::signed_pack::{FORMAT, Publisher, PublisherList, pack_id, sign};

    const A: &str = "https://a.example/packs";
    const B: &str = "https://b.example/packs";

    /// Answers from a table of addresses. `late` takes are pending first. `asked` is every
    /// request, with its byte limit.
    #[derive(Clone, Default)]
    struct Fake {
        host: HashMap<String, Vec<u8>>,
        asked: Vec<(String, u64)>,
        answers: HashMap<String, Result<Vec<u8>, String>>,
        late: u32,
    }

    impl Fake {
        fn serve(&mut self, url: String, bytes: Vec<u8>) {
            self.host.insert(url, bytes);
        }

        /// The byte limit of the request for `url`, if it was asked.
        fn was_asked(&self, url: &str) -> Option<u64> {
            self.asked.iter().find(|(u, _)| u == url).map(|(_, max)| *max)
        }
    }

    impl Fetcher for Fake {
        fn request(&mut self, url: &str, max_bytes: u64) {
            self.asked.push((url.to_string(), max_bytes));
            let answer = match self.host.get(url) {
                Some(b) => Ok(b[..(b.len() as u64).min(max_bytes) as usize].to_vec()),
                None => Err(format!("nothing at {url}")),
            };
            self.answers.insert(url.to_string(), answer);
        }

        fn take(&mut self, url: &str) -> Option<Result<Vec<u8>, String>> {
            if self.late > 0 {
                self.late -= 1;
                return None;
            }
            self.answers.remove(url)
        }

        fn forget(&mut self) {
            self.answers.clear();
        }
    }

    /// The files kept in memory; a read is answered at once.
    #[derive(Default)]
    struct Mem {
        files: HashMap<[u8; 32], Vec<u8>>,
        asked: HashMap<[u8; 32], Option<Vec<u8>>>,
    }

    impl Cache for Mem {
        fn request(&mut self, hash: &[u8; 32], max_bytes: u64) {
            let found = self.files.get(hash).map(|b| b[..(b.len() as u64).min(max_bytes) as usize].to_vec());
            self.asked.insert(*hash, found);
        }

        fn take(&mut self, hash: &[u8; 32]) -> Option<Option<Vec<u8>>> {
            self.asked.remove(hash)
        }

        fn put(&mut self, hash: &[u8; 32], bytes: &[u8]) {
            self.files.insert(*hash, bytes.to_vec());
        }

        fn forget(&mut self) {
            self.asked.clear();
        }
    }

    /// The publisher with seed `seed` is approved for `vox-*` names; the official key is another.
    fn trust_for(seed: u8) -> Trust {
        let key = key_from_seed([seed; 32]).verifying_key().to_bytes();
        Trust {
            official: key_from_seed([200; 32]).verifying_key().to_bytes(),
            list: Some(PublisherList {
                serial: 1,
                issued: 0,
                publishers: vec![Publisher { name: "test".into(), key, prefix: "vox".into() }],
                revoked: Vec::new(),
                successions: Vec::new(),
            }),
        }
    }

    struct Published {
        signed: Vec<u8>,
        id: PackId,
        usage: PackUse,
    }

    /// A pack `vox-textures` at `version`, published by seed `seed`, holding `files`, and listed at
    /// two addresses (A, then B).
    fn publish(seed: u8, version: u32, files: &[(&str, &[u8])]) -> Published {
        publish_named("vox-textures", seed, version, files)
    }

    /// [`publish`] under another name.
    fn publish_named(name: &str, seed: u8, version: u32, files: &[(&str, &[u8])]) -> Published {
        let key = key_from_seed([seed; 32]);
        let publisher = key.verifying_key().to_bytes();
        let mut entries: Vec<Entry> = files
            .iter()
            .map(|(path, bytes)| Entry {
                path: path.to_string(),
                kind: Kind::Data,
                format: "json".into(),
                px: 0,
                len: bytes.len() as u64,
                hash: *blake3::hash(bytes).as_bytes(),
            })
            .collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let m = Manifest {
            format: FORMAT,
            name: name.into(),
            version,
            publisher,
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        };
        let signed = sign(&m, &key);
        let id = pack_id(&signed);
        let usage = PackUse {
            name: name.into(),
            publisher: key_hex(&publisher),
            version,
            id: id.to_hex(),
            urls: vec![A.into(), B.into()],
        };
        Published { signed, id, usage }
    }

    fn file_url(base: &str, bytes: &[u8]) -> String {
        format!("{base}/{}", key_hex(blake3::hash(bytes).as_bytes()))
    }

    /// Serves the signed manifest and `files` at `base`.
    fn serve(fake: &mut Fake, base: &str, p: &Published, files: &[(&str, &[u8])]) {
        fake.serve(format!("{base}/{}", p.id.to_hex()), p.signed.clone());
        for (_, bytes) in files {
            fake.serve(file_url(base, bytes), bytes.to_vec());
        }
    }

    fn all(m: &Manifest) -> Vec<Entry> {
        m.entries.clone()
    }

    fn start(uses: Vec<PackUse>, seed: u8, high: HighWater, budget: u64) -> PackFetch {
        PackFetch::new(uses, trust_for(seed), high, all, budget).unwrap()
    }

    /// Polls until the fetch is done, as the frame loop would.
    fn run(f: &mut PackFetch, fake: &mut Fake, cache: &mut Mem) -> Progress {
        for _ in 0..64 {
            let p = f.poll(&mut *fake, &mut *cache);
            if p.done {
                return p;
            }
        }
        panic!("the fetch did not finish");
    }

    /// A file of pack `p` as `files::read` gives it back.
    fn read_back(p: &Published, path: &str) -> Option<Vec<u8>> {
        files::read(Path::new(&format!("signed-packs/{}/{path}", p.id.to_hex())))
    }

    #[test]
    fn a_bad_hash_is_dropped_and_the_next_base_tried() {
        let good: &[u8] = b"{\"a\":1}";
        let bad: &[u8] = b"{\"a\":2}";
        let files = [("data/one.json", good)];
        let p = publish(31, 1, &files);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[]);
        // the first address has the right name and the wrong bytes
        fake.serve(file_url(A, good), bad.to_vec());
        serve(&mut fake, B, &p, &files);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 31, HighWater::default(), 1 << 20);
        let done = run(&mut f, &mut fake, &mut cache);
        assert_eq!((done.ready, done.missing), (1, 0));
        assert!(fake.was_asked(&file_url(A, good)).is_some());
        assert!(fake.was_asked(&file_url(B, good)).is_some());
        assert_eq!(read_back(&p, "data/one.json"), Some(good.to_vec()));
    }

    #[test]
    fn a_cached_file_is_not_fetched_again() {
        let bytes: &[u8] = b"{\"a\":1}";
        let files = [("data/one.json", bytes)];
        let p = publish(32, 1, &files);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[]);
        let mut cache = Mem::default();
        cache.put(blake3::hash(bytes).as_bytes(), bytes);
        let mut f = start(vec![p.usage.clone()], 32, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert!(fake.was_asked(&file_url(A, bytes)).is_none());
        assert_eq!(read_back(&p, "data/one.json"), Some(bytes.to_vec()));
    }

    #[test]
    fn a_damaged_cached_file_is_fetched_again_and_the_cache_mended() {
        let good: &[u8] = b"{\"a\":1}";
        let files = [("data/one.json", good)];
        let p = publish(33, 1, &files);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &files);
        let mut cache = Mem::default();
        // the same length, other bytes: the check on read refuses it
        cache.put(blake3::hash(good).as_bytes(), b"{\"a\":9}");
        let mut f = start(vec![p.usage.clone()], 33, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert!(fake.was_asked(&file_url(A, good)).is_some());
        assert_eq!(read_back(&p, "data/one.json"), Some(good.to_vec()));
        assert_eq!(cache.files.get(blake3::hash(good).as_bytes()), Some(&good.to_vec()));
    }

    #[test]
    fn a_file_over_its_length_is_stopped_and_the_next_base_tried() {
        let good: &[u8] = b"{\"a\":1}";
        let files = [("data/one.json", good)];
        let p = publish(34, 1, &files);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[]);
        let mut long = good.to_vec();
        long.extend_from_slice(b"xxxx");
        fake.serve(file_url(A, good), long);
        serve(&mut fake, B, &p, &files);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 34, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        // the request reads at most the length plus one, so the longer file shows and is refused
        assert_eq!(fake.was_asked(&file_url(A, good)), Some(good.len() as u64 + 1));
        assert_eq!(fake.was_asked(&file_url(B, good)), Some(good.len() as u64 + 1));
        assert_eq!(read_back(&p, "data/one.json"), Some(good.to_vec()));
    }

    #[test]
    fn a_pack_of_the_same_name_and_another_id_gets_its_own_entries() {
        let one: &[u8] = b"one";
        let two: &[u8] = b"two";
        let v1 = publish(35, 1, &[("data/x.json", one)]);
        let v2 = publish(35, 2, &[("data/x.json", two)]);
        assert_ne!(v1.id, v2.id);
        let mut fake = Fake::default();
        serve(&mut fake, A, &v1, &[("data/x.json", one)]);
        serve(&mut fake, A, &v2, &[("data/x.json", two)]);
        let mut cache = Mem::default();
        let mut f1 = start(vec![v1.usage.clone()], 35, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f1, &mut fake, &mut cache).ready, 1);
        let mut f2 = start(vec![v2.usage.clone()], 35, f1.high_water().clone(), 1 << 20);
        assert_eq!(run(&mut f2, &mut fake, &mut cache).ready, 1);
        assert_eq!(read_back(&v1, "data/x.json"), Some(one.to_vec()));
        assert_eq!(read_back(&v2, "data/x.json"), Some(two.to_vec()));
    }

    #[test]
    fn a_lower_version_than_the_mark_is_refused() {
        let one: &[u8] = b"one";
        let new = publish(36, 5, &[("data/x.json", one)]);
        let old = publish(36, 2, &[("data/x.json", one)]);
        let mut hw = HighWater::default();
        hw.note(&verify(&new.signed, |_| true).unwrap());
        let mut fake = Fake::default();
        serve(&mut fake, A, &old, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![old.usage.clone()], 36, hw, 1 << 20);
        let done = run(&mut f, &mut fake, &mut cache);
        assert_eq!((done.ready, done.missing), (0, 1));
        let (_, state) = f.states().next().unwrap();
        assert!(matches!(state, PackState::Missing(why) if why.contains("accepted version 5")), "{state:?}");
        assert!(fake.was_asked(&file_url(A, one)).is_none());
        assert_eq!(read_back(&old, "data/x.json"), None);
    }

    #[test]
    fn the_entries_of_a_pack_the_new_list_lacks_are_forgotten() {
        let one: &[u8] = b"one";
        let p = publish(37, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 37, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert_eq!(read_back(&p, "data/x.json"), Some(one.to_vec()));
        f.set_uses(Vec::new()).unwrap();
        assert_eq!(read_back(&p, "data/x.json"), None);
    }

    #[test]
    fn a_pack_past_the_byte_budget_is_refused() {
        let a: &[u8] = b"0123456789";
        let b: &[u8] = b"abcdefghijklmnopqrst";
        let files = [("data/a.json", a), ("data/b.json", b)];
        let p = publish(38, 1, &files);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &files);
        let mut cache = Mem::default();
        // 30 bytes are needed
        let mut small = start(vec![p.usage.clone()], 38, HighWater::default(), 25);
        let done = run(&mut small, &mut fake, &mut cache);
        assert_eq!((done.ready, done.missing), (0, 1));
        let (_, state) = small.states().next().unwrap();
        assert!(matches!(state, PackState::Missing(why) if why.contains("budget")), "{state:?}");
        assert!(fake.was_asked(&file_url(A, a)).is_none());
        let mut fit = start(vec![p.usage.clone()], 38, HighWater::default(), 30);
        assert_eq!(run(&mut fit, &mut fake, &mut cache).ready, 1);
    }

    #[test]
    fn every_manifest_comes_first_then_the_smallest_packs_files() {
        // the list names the big pack first, as a world names vox before vox-textures
        let big: &[u8] = b"a big pack's model, many bytes long";
        let small: &[u8] = b"tex";
        let pb = publish_named("vox", 41, 1, &[("data/model.json", big)]);
        let ps = publish(41, 1, &[("data/tex.json", small)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &pb, &[("data/model.json", big)]);
        serve(&mut fake, A, &ps, &[("data/tex.json", small)]);
        let mut cache = Mem::default();
        let mut f = start(vec![pb.usage.clone(), ps.usage.clone()], 41, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 2);
        let at = |url: &str| fake.asked.iter().position(|(u, _)| u == url).unwrap();
        let (mb, ms) = (at(&format!("{A}/{}", pb.id.to_hex())), at(&format!("{A}/{}", ps.id.to_hex())));
        let (fb, fs) = (at(&file_url(A, big)), at(&file_url(A, small)));
        assert!(mb < ms && ms < fs && fs < fb, "manifests in list order, then the small pack's files: {:?}", fake.asked);
    }

    #[test]
    fn a_pending_answer_waits_and_the_next_poll_takes_it() {
        let one: &[u8] = b"one";
        let p = publish(39, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        fake.late = 2;
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 39, HighWater::default(), 1 << 20);
        let first = f.poll(&mut fake, &mut cache);
        assert!(!first.done);
        assert_eq!(f.states().next().unwrap().1, &PackState::Manifest);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
    }

    /// Runs one fetch of `p` (served at A and B) under `trust`, and gives the pack's state.
    fn fetch_with(p: &Published, trust: Trust, fake: &mut Fake) -> PackState {
        let mut cache = Mem::default();
        let mut f = PackFetch::new(vec![p.usage.clone()], trust, HighWater::default(), all, 1 << 20).unwrap();
        run(&mut f, fake, &mut cache);
        f.states().next().unwrap().1.clone()
    }

    #[test]
    fn an_official_pack_asks_the_official_host_first() {
        let one: &[u8] = b"one";
        let p = publish(40, 1, &[("data/x.json", one)]);
        // the pack's publisher is the official key, so its pack comes from the official host first
        let trust = Trust { official: key_from_seed([40; 32]).verifying_key().to_bytes(), list: None };
        let mut fake = Fake::default();
        serve(&mut fake, OFFICIAL_HOST, &p, &[("data/x.json", one)]);
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = PackFetch::new(vec![p.usage.clone()], trust, HighWater::default(), all, 1 << 20).unwrap();
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert_eq!(fake.asked[0].0, format!("{OFFICIAL_HOST}/{}", p.id.to_hex()));
        assert!(fake.was_asked(&file_url(OFFICIAL_HOST, one)).is_some());
        // the first address answered, so the use's own url was never asked
        assert!(fake.was_asked(&format!("{A}/{}", p.id.to_hex())).is_none());
        assert_eq!(read_back(&p, "data/x.json"), Some(one.to_vec()));
    }

    #[test]
    fn a_pack_not_signed_by_the_official_key_never_asks_the_official_host() {
        let one: &[u8] = b"one";
        let p = publish(41, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        serve(&mut fake, OFFICIAL_HOST, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 41, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert!(fake.asked.iter().all(|(u, _)| !u.starts_with(OFFICIAL_HOST)));
    }

    #[test]
    fn a_manifest_for_another_id_moves_on_to_the_next_base() {
        let one: &[u8] = b"one";
        let p = publish(42, 1, &[("data/x.json", one)]);
        let other = publish(42, 2, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        // at A, the address of this id holds another, validly signed, manifest
        fake.serve(format!("{A}/{}", p.id.to_hex()), other.signed.clone());
        serve(&mut fake, B, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 42, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        assert!(fake.was_asked(&format!("{B}/{}", p.id.to_hex())).is_some());
        assert_eq!(read_back(&p, "data/x.json"), Some(one.to_vec()));
    }

    #[test]
    fn an_untrusted_revoked_or_badly_signed_manifest_is_dropped() {
        let one: &[u8] = b"one";
        let p = publish(43, 1, &[("data/x.json", one)]);
        let mut good = Fake::default();
        serve(&mut good, A, &p, &[("data/x.json", one)]);
        serve(&mut good, B, &p, &[("data/x.json", one)]);

        // untrusted: the list approves another publisher only
        let mut fake = good.clone();
        assert!(matches!(fetch_with(&p, trust_for(44), &mut fake), PackState::Missing(_)));

        // revoked: approved, but listed as revoked
        let mut revoked = trust_for(43);
        let key = key_from_seed([43; 32]).verifying_key().to_bytes();
        revoked.list.as_mut().unwrap().revoked.push(key);
        let mut fake = good.clone();
        assert!(matches!(fetch_with(&p, revoked, &mut fake), PackState::Missing(_)));

        // a bad signature: the last byte of the signed file is flipped at both addresses
        let mut bad = p.signed.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        let mut fake = Fake::default();
        fake.serve(format!("{A}/{}", p.id.to_hex()), bad.clone());
        fake.serve(format!("{B}/{}", p.id.to_hex()), bad);
        assert!(matches!(fetch_with(&p, trust_for(43), &mut fake), PackState::Missing(_)));
        assert_eq!(read_back(&p, "data/x.json"), None);
    }

    #[test]
    fn a_pack_with_no_address_is_missing() {
        let one: &[u8] = b"one";
        let mut p = publish(45, 1, &[("data/x.json", one)]);
        p.usage.urls.clear();
        let mut fake = Fake::default();
        let state = fetch_with(&p, trust_for(45), &mut fake);
        assert!(matches!(&state, PackState::Missing(why) if why.contains("no address")), "{state:?}");
        assert!(fake.asked.is_empty());
    }

    #[test]
    fn a_ready_pack_the_new_list_still_holds_keeps_its_state() {
        let one: &[u8] = b"one";
        let p = publish(46, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 46, HighWater::default(), 1 << 20);
        assert_eq!(run(&mut f, &mut fake, &mut cache).ready, 1);
        let asked = fake.asked.len();
        f.set_uses(vec![p.usage.clone()]).unwrap();
        let done = f.poll(&mut fake, &mut cache);
        assert_eq!((done.ready, done.done), (1, true));
        assert_eq!(f.states().next().unwrap().1, &PackState::Ready);
        assert_eq!(fake.asked.len(), asked);
        assert_eq!(read_back(&p, "data/x.json"), Some(one.to_vec()));
    }

    #[test]
    fn the_high_water_flag_is_set_once_per_move() {
        let one: &[u8] = b"one";
        let p = publish(47, 3, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        let mut cache = Mem::default();
        let mut f = start(vec![p.usage.clone()], 47, HighWater::default(), 1 << 20);
        assert!(!f.high_water_changed());
        run(&mut f, &mut fake, &mut cache);
        assert!(f.high_water_changed());
        assert!(!f.high_water_changed());
        // the same version again moves no mark
        let mut again = start(vec![p.usage.clone()], 47, f.high_water().clone(), 1 << 20);
        run(&mut again, &mut fake, &mut cache);
        assert!(!again.high_water_changed());
    }

    #[test]
    fn with_no_official_key_no_pack_is_fetched() {
        let one: &[u8] = b"one";
        let p = publish(48, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        let mut d = PackDriver::new(None, Box::new(fake), Box::new(Mem::default()), None);
        d.set_list(std::slice::from_ref(&p.usage), 256, PackFormat::Bc);
        for _ in 0..8 {
            d.poll();
        }
        assert!(d.fetch.is_none());
        assert_eq!(read_back(&p, "data/x.json"), None);
    }

    #[test]
    fn the_driver_fetches_the_list_it_is_given_and_forgets_it_on_an_empty_one() {
        let one: &[u8] = b"one";
        let p = publish(49, 1, &[("data/x.json", one)]);
        let mut fake = Fake::default();
        serve(&mut fake, A, &p, &[("data/x.json", one)]);
        // the publisher is the official key here, so its manifest is asked at the official host first
        let official = key_from_seed([49; 32]).verifying_key().to_bytes();
        let mut d = PackDriver::new(Some(official), Box::new(fake), Box::new(Mem::default()), None);
        d.set_list(std::slice::from_ref(&p.usage), 256, PackFormat::Bc);
        for _ in 0..64 {
            d.poll();
        }
        assert_eq!(read_back(&p, "data/x.json"), Some(one.to_vec()));
        d.set_list(&[], 256, PackFormat::Bc);
        assert_eq!(read_back(&p, "data/x.json"), None);
    }
}

/// Waits for the read of `hash` (a thread's answer) and gives what it found.
#[cfg(all(test, not(target_arch = "wasm32")))]
fn disk_answer(cache: &mut DiskCache, hash: &[u8; 32]) -> Option<Vec<u8>> {
    for _ in 0..10_000 {
        if let Some(answer) = cache.take(hash) {
            return answer;
        }
        std::thread::yield_now();
    }
    panic!("the cache read did not answer");
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod disk {
    use super::*;

    #[test]
    fn the_disk_cache_gives_back_the_copy_as_it_is_and_none_for_a_miss() {
        let dir = std::env::temp_dir().join(format!("vox-packs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good: &[u8] = b"{\"a\":1}";
        let hash = *blake3::hash(good).as_bytes();
        let mut cache = DiskCache::new(dir.clone());
        std::fs::write(dir.join(key_hex(&hash)), good).unwrap();
        cache.request(&hash, 1 << 20);
        assert_eq!(disk_answer(&mut cache, &hash), Some(good.to_vec()));
        // the read is capped: a longer copy gives its first bytes, and the caller's check refuses it
        cache.request(&hash, 3);
        assert_eq!(disk_answer(&mut cache, &hash), Some(good[..3].to_vec()));
        // no copy at all
        let other = *blake3::hash(b"other").as_bytes();
        cache.request(&other, 1 << 20);
        assert_eq!(disk_answer(&mut cache, &other), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_high_water_file_missing_is_none_and_damaged_is_an_error() {
        let dir = std::env::temp_dir().join(format!("vox-packs-hw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("high-water.txt");
        assert!(load_high(Some(path.as_path())).is_ok_and(|h| h == HighWater::default()));
        std::fs::write(&path, "not a mark file\n").unwrap();
        assert!(load_high(Some(path.as_path())).is_err());
        assert!(load_high(None).is_ok_and(|h| h == HighWater::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_high_water_write_replaces_the_file() {
        let dir = std::env::temp_dir().join(format!("vox-packs-write-{}", std::process::id()));
        let path = dir.join("high-water.txt");
        write_now(&path, b"one\n").unwrap();
        write_now(&path, b"two\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod mailbox {
    use super::*;

    #[test]
    fn an_answer_to_a_forgotten_request_is_dropped() {
        let mut m: Mailbox<u8, u8> = Mailbox::default();
        let old = m.epoch();
        m.forget();
        m.put(old, 1, 9);
        assert_eq!(m.take(&1), None);
        let now = m.epoch();
        m.put(now, 1, 7);
        assert_eq!(m.take(&1), Some(7));
        assert_eq!(m.take(&1), None);
    }
}

#[cfg(test)]
mod addresses {
    use super::*;

    #[test]
    fn the_refused_addresses_are_refused() {
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.9", "192.168.1.1", "169.254.1.1", "100.64.0.1", "0.1.2.3", "224.0.0.1",
            "240.0.0.1", "255.255.255.255", "::1", "::", "fe80::1", "fc00::1", "ff02::1", "::ffff:127.0.0.1",
            "::ffff:10.0.0.1", "::127.0.0.1", "64:ff9b::7f00:1", "64:ff9b:1::1", "2002:c000:201::1", "2001::1",
        ] {
            assert!(forbidden(ip.parse().unwrap()), "{ip} should be refused");
        }
    }

    #[test]
    fn public_addresses_are_allowed() {
        for ip in ["8.8.8.8", "1.1.1.1", "100.63.0.1", "172.32.0.1", "2606:4700::1111", "::ffff:8.8.8.8"] {
            assert!(!forbidden(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }
}

/// The publisher list a client holds (`publisher_trust`, signed-packs.md section 5): a list the
/// directory gives is checked with the official key and cached, a lower serial is refused, and a list
/// that fails leaves the cached one or the official key alone. Named `packs::list` so that
/// `cargo test -p vox-world packs::list` runs them.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod list {
    use super::*;
    use vox_core::auth::{SigningKey, key_from_seed};
    use vox_core::signed_pack::{Publisher, PublisherList, sign_list};

    const BASE: &str = "https://dir.test/";
    const URL: &str = "https://dir.test/api/signed-packs/publishers";

    fn official() -> SigningKey {
        key_from_seed([60; 32])
    }

    fn official_bytes() -> [u8; 32] {
        official().verifying_key().to_bytes()
    }

    fn acme() -> [u8; 32] {
        key_from_seed([61; 32]).verifying_key().to_bytes()
    }

    /// A list of one publisher (`acme`, prefix `acme`), signed by `key`.
    fn signed(key: &SigningKey, serial: u32) -> Vec<u8> {
        let l = PublisherList {
            serial,
            issued: 1_800_000_000,
            publishers: vec![Publisher { name: "acme".into(), key: acme(), prefix: "acme".into() }],
            revoked: Vec::new(),
            successions: Vec::new(),
        };
        sign_list(&l, key).unwrap()
    }

    /// A folder for one test, made empty, and the path of its cached list.
    fn folder(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("vox-packs-list-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("publishers");
        (dir, cache)
    }

    /// The serial of the list a trust holds.
    fn serial(t: &Trust) -> Option<u32> {
        t.list.as_ref().map(|l| l.serial)
    }

    #[test]
    fn the_list_is_asked_for_at_the_directorys_address() {
        assert_eq!(list_url(BASE), URL);
        assert_eq!(list_url("https://dir.test"), URL);
    }

    #[test]
    fn a_good_list_is_used_and_cached() {
        let (dir, cache) = folder("good");
        let bytes = signed(&official(), 2);
        let t = publisher_trust(official_bytes(), Some(&cache), Some(Ok(bytes.clone())));
        assert_eq!(serial(&t), Some(2));
        assert!(t.trusts(&acme()));
        assert_eq!(std::fs::read(&cache).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lower_serial_than_the_cache_is_refused_and_the_cache_kept() {
        let (dir, cache) = folder("lower");
        let newer = signed(&official(), 2);
        std::fs::write(&cache, &newer).unwrap();
        let t = publisher_trust(official_bytes(), Some(&cache), Some(Ok(signed(&official(), 1))));
        assert_eq!(serial(&t), Some(2));
        assert_eq!(std::fs::read(&cache).unwrap(), newer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_signature_falls_back_to_the_cache() {
        let (dir, cache) = folder("bad");
        std::fs::write(&cache, signed(&official(), 1)).unwrap();
        let forged = signed(&key_from_seed([62; 32]), 9);
        let t = publisher_trust(official_bytes(), Some(&cache), Some(Ok(forged)));
        assert_eq!(serial(&t), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_fetch_uses_the_cache_and_no_list_is_official_only() {
        let (dir, cache) = folder("none");
        std::fs::write(&cache, signed(&official(), 1)).unwrap();
        let t = publisher_trust(official_bytes(), Some(&cache), Some(Err("offline".into())));
        assert_eq!(serial(&t), Some(1));
        let _ = std::fs::remove_dir_all(&dir);

        let (dir, cache) = folder("none-2");
        let t = publisher_trust(official_bytes(), Some(&cache), None);
        assert!(t.list.is_none());
        assert!(t.trusts(&official_bytes()));
        assert!(!t.trusts(&acme()));
        let t = publisher_trust(official_bytes(), Some(&cache), Some(Err("offline".into())));
        assert!(t.list.is_none());
        assert!(!cache.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Serves `bytes` for any address (none: every address fails).
    #[derive(Default)]
    struct Directory {
        bytes: Option<Vec<u8>>,
    }

    impl Fetcher for Directory {
        fn request(&mut self, _url: &str, _max_bytes: u64) {}

        fn take(&mut self, url: &str) -> Option<Result<Vec<u8>, String>> {
            Some(self.bytes.clone().ok_or_else(|| format!("{url}: not served")))
        }

        fn forget(&mut self) {}
    }

    #[test]
    fn the_driver_asks_the_directory_once_and_caches_the_list() {
        let (dir, cache) = folder("driver");
        let fake = Directory { bytes: Some(signed(&official(), 3)) };
        let one = PackUse {
            name: "acme-castle".into(),
            publisher: key_hex(&acme()),
            version: 1,
            id: PackId([1; 32]).to_hex(),
            urls: Vec::new(),
        };
        let mut d = PackDriver::new(Some(official_bytes()), Box::new(fake), Box::new(NoCache), None).with_directory(BASE);
        d.list_cache = Some(cache.clone());
        d.set_list(&[one], 256, PackFormat::Bc);
        for _ in 0..4 {
            d.poll();
        }
        assert!(d.fetch.is_some());
        assert_eq!(serial(&d.fetch.as_ref().unwrap().trust), Some(3));
        assert!(cache.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
