//! The launcher's sign-in: a device credential kept in the OS keychain, and the launch token a
//! start trades it for (docs/design/launcher.md, "Sign-in").
//!
//! The system browser signs the player in once. The launcher makes a PKCE verifier and a random
//! `state`, listens on 127.0.0.1, and opens `<base>/launcher?port&state&challenge&device`. The
//! signed-in page sends the browser back to `http://127.0.0.1:<port>/cb?code&state`; the launcher
//! trades the one-time code and its verifier for a credential and puts it in the keychain. The
//! `vox://login/cb?code&state` link is a second way for the same code to arrive. Both are
//! accepted only with the `state` of the one sign-in that is pending, so a page or another
//! program cannot sign the player in as someone else.
//!
//! The credential, the verifier, the code and the launch token are never logged and never sent
//! to the page; error texts here carry only a status or a system message.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::blocking::Client;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::dl;

mod pair;
pub use pair::{Shown as PairShown, sign_in_with_code};

/// Where the credential is kept in the OS keychain.
const SERVICE: &str = "fail.vox.launcher";
const KEY: &str = "device";
/// The account's name, which is not secret, beside the launcher's other files.
const ACCOUNT_FILE: &str = "account.json";
/// How long a sign-in waits for the browser.
const SIGN_IN_WAIT: Duration = Duration::from_secs(5 * 60);
/// A request to the loopback listener is read up to this many bytes.
const REQUEST_MAX: usize = 8 * 1024;
/// A connection to the loopback listener has this long to send its request.
const REQUEST_WINDOW: Duration = Duration::from_secs(3);
/// The longest one-time code taken from a callback or a link.
const CODE_MAX: usize = 256;
/// The device name is cut to what the directory takes.
const DEVICE_MAX: usize = 64;
/// How much of a directory answer is read.
const ANSWER_MAX: usize = 64 * 1024;
/// What the page and the log say when the credential is no longer good.
pub const SIGNED_OUT: &str = "signed out: sign in again";

/// The PKCE verifier alphabet (RFC 7636): unreserved characters.
const VERIFIER_CHARS: &[u8; 66] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";

const DONE_PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Vox</title></head><body><p>The Vox launcher has your sign-in code and is finishing the sign-in. Go back to the launcher: it tells you there if the sign-in fails. You can close this tab.</p></body></html>";

/// Equal bytes, compared without stopping at the first difference.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn random_bytes(n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(buf)
}

/// 64 characters of the verifier alphabet from the system's randomness. A byte is used only
/// below 198 (three times 66), so every character is equally likely.
pub fn new_verifier() -> Result<String, String> {
    let mut out = String::with_capacity(64);
    while out.len() < 64 {
        for b in random_bytes(64)? {
            if b < 198 && out.len() < 64 {
                out.push(VERIFIER_CHARS[usize::from(b) % VERIFIER_CHARS.len()] as char);
            }
        }
    }
    Ok(out)
}

/// The PKCE challenge: base64url without padding of the SHA-256 of the verifier.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The `state`: 32 random bytes, base64url.
pub fn new_state() -> Result<String, String> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes(32)?))
}

/// The device's name as the account page will show it: no control characters, at most 64
/// characters, and "This computer" when nothing is left.
pub fn clean_device(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
    let cut: String = clean.trim().chars().take(DEVICE_MAX).collect();
    let cut = cut.trim();
    if cut.is_empty() {
        "This computer".to_string()
    } else {
        cut.to_string()
    }
}

/// This computer's name, from the environment or `/etc/hostname`.
pub fn device_name() -> String {
    let raw = ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()))
        .or_else(|| fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    clean_device(&raw)
}

/// The address the browser is sent to.
fn login_url(
    base: &str,
    port: u16,
    state: &str,
    challenge: &str,
    device: &str,
) -> Result<String, String> {
    let mut url = Url::parse(&format!("{}/launcher", base.trim_end_matches('/')))
        .map_err(|e| format!("the sign-in address: {e}"))?;
    url.query_pairs_mut()
        .append_pair("port", &port.to_string())
        .append_pair("state", state)
        .append_pair("challenge", challenge)
        .append_pair("device", device);
    Ok(url.into())
}

/// The code and state of a request `GET /cb?code=..&state=..`, or nothing for any other request.
/// Only the request line is read; other parameters and the headers are ignored.
pub fn parse_callback(request: &[u8]) -> Option<(String, String)> {
    let end = request.windows(2).position(|w| w == b"\r\n")?;
    let line = std::str::from_utf8(&request[..end]).ok()?;
    let mut parts = line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if method != "GET" || !version.starts_with("HTTP/1.") || parts.next().is_some() {
        return None;
    }
    if !target.starts_with('/') {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/cb" {
        return None;
    }
    pairs(&url)
}

/// The `code` and `state` of a URL's query, when both are there and the code is plausible.
fn pairs(url: &Url) -> Option<(String, String)> {
    let (mut code, mut state) = (None, None);
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" if code.is_none() => code = Some(v.into_owned()),
            "state" if state.is_none() => state = Some(v.into_owned()),
            _ => {}
        }
    }
    let (code, state) = (code?, state?);
    let plausible =
        !code.is_empty() && code.len() <= CODE_MAX && !code.chars().any(char::is_control);
    plausible.then_some((code, state))
}

/// The code in a `vox://login/cb?code=..&state=..` link, only when its state is `expected`. Every
/// other link (including the old `vox://login/<token>`) gives nothing.
pub fn deep_link_code(link: &str, expected: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    if url.scheme() != "vox" || url.host_str() != Some("login") || url.path() != "/cb" {
        return None;
    }
    let (code, state) = pairs(&url)?;
    same(state.as_bytes(), expected.as_bytes()).then_some(code)
}

/// What a link may be called in the log: its scheme and host, never its path or query (the old
/// `vox://login/<token>` form carries a token in the path).
pub fn link_label(link: &str) -> String {
    match Url::parse(link) {
        Ok(url) => format!("{}://{}", url.scheme(), url.host_str().unwrap_or("")),
        Err(_) => "an unreadable link".to_string(),
    }
}

/// The one sign-in that may be waiting, and how a deep link reaches it.
#[derive(Default)]
pub struct Account {
    pending: Mutex<Option<Pending>>,
}

struct Pending {
    state: String,
    code: Sender<String>,
    cancel: Arc<AtomicBool>,
}

/// A sign-in that is waiting. Dropping it clears the pending state, however it ended.
struct Waiting<'a> {
    account: &'a Account,
    rx: Receiver<String>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        *self.account.lock() = None;
    }
}

impl Account {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Pending>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records `state` as the pending sign-in, or refuses when one is already waiting.
    fn begin(&self, state: &str) -> Result<Waiting<'_>, String> {
        let mut pending = self.lock();
        if pending.is_some() {
            return Err("a sign-in is already waiting".to_string());
        }
        let (code, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        *pending = Some(Pending {
            state: state.to_string(),
            code,
            cancel: cancel.clone(),
        });
        Ok(Waiting {
            account: self,
            rx,
            cancel,
        })
    }

    /// Ends the waiting sign-in, if any.
    pub fn cancel(&self) {
        if let Some(p) = self.lock().as_ref() {
            p.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_pending(&self) -> bool {
        self.lock().is_some()
    }

    /// Hands a `vox://` link to the waiting sign-in. True only when the link carries that
    /// sign-in's state; any other link changes nothing.
    pub fn deliver(&self, link: &str) -> bool {
        let pending = self.lock();
        let Some(p) = pending.as_ref() else {
            return false;
        };
        match deep_link_code(link, &p.state) {
            Some(code) => p.code.send(code).is_ok(),
            None => false,
        }
    }
}

/// Answers one connection to the listener. Gives the code only for a good callback with the
/// pending state; everything else gets a 404 and the wait goes on.
fn serve(mut stream: TcpStream, state: &str) -> Option<String> {
    // Some systems hand an accepted socket the listener's non-blocking mode.
    stream.set_nonblocking(false).ok()?;
    let started = Instant::now();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    // Read to the end of the headers, so the browser is not reset before it reads the answer.
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let left = REQUEST_WINDOW.checked_sub(started.elapsed())?;
        stream
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .ok()?;
        let n = match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() >= REQUEST_MAX {
            let _ = respond(&mut stream, "404 Not Found", "");
            return None;
        }
    }
    match parse_callback(&buf) {
        Some((code, got)) if same(got.as_bytes(), state.as_bytes()) => {
            let _ = respond(&mut stream, "200 OK", DONE_PAGE);
            Some(code)
        }
        _ => {
            let _ = respond(&mut stream, "404 Not Found", "");
            None
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

/// Waits for the code: from the listener, or from a deep link through `rx`.
fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    waiting: &Waiting,
    limit: Duration,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("the sign-in listener: {e}"))?;
    // Each connection is answered on its own thread, so a spare or idle connection (a browser's,
    // or another program's) cannot hold up the real callback behind it.
    let (found, from_listener) = mpsc::channel::<String>();
    let end = Instant::now() + limit;
    loop {
        if waiting.cancel.load(Ordering::Relaxed) {
            return Err("sign-in cancelled".to_string());
        }
        if let Ok(code) = waiting.rx.try_recv() {
            return Ok(code);
        }
        if let Ok(code) = from_listener.try_recv() {
            return Ok(code);
        }
        if Instant::now() >= end {
            return Err("sign-in timed out; try again".to_string());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let (found, state) = (found.clone(), state.to_string());
                std::thread::spawn(move || {
                    if let Some(code) = serve(stream, &state) {
                        // The wait may have ended already; then nobody needs the code.
                        let _ = found.send(code);
                    }
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("the sign-in listener: {e}")),
        }
    }
}

/// The credential's place: the OS keychain, or a fake in tests.
pub trait Keychain: Send + Sync {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, secret: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

/// The system keychain (Credential Manager, Keychain, the Secret Service).
pub struct OsKeychain;

impl OsKeychain {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, KEY).map_err(|e| format!("the system keychain: {e}"))
    }
}

impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        match Self::entry()?.get_password() {
            Ok(secret) => Ok(Some(secret).filter(|s| !s.is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("the system keychain: {e}")),
        }
    }

    fn set(&self, secret: &str) -> Result<(), String> {
        Self::entry()?
            .set_password(secret)
            .map_err(|e| format!("the system keychain: {e}"))
    }

    fn delete(&self) -> Result<(), String> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("the system keychain: {e}")),
        }
    }
}

/// What `account_state` answers.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct AccountState {
    pub signed_in: bool,
    pub name: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct AccountFile {
    name: String,
}

fn account_file(root: &Path) -> PathBuf {
    root.join(ACCOUNT_FILE)
}

/// Whether a credential is kept, and the name saved with it. A keychain that cannot be read
/// counts as signed out here; a start says why it failed.
pub fn state(keychain: &dyn Keychain, root: &Path) -> AccountState {
    if !matches!(keychain.get(), Ok(Some(_))) {
        return AccountState {
            signed_in: false,
            name: None,
        };
    }
    let name = fs::read_to_string(account_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<AccountFile>(&text).ok())
        .map(|f| f.name);
    AccountState {
        signed_in: true,
        name,
    }
}

fn save(keychain: &dyn Keychain, root: &Path, credential: &str, name: &str) -> Result<(), String> {
    keychain.set(credential)?;
    fs::create_dir_all(root).map_err(|e| format!("could not save the account name: {e}"))?;
    let text = serde_json::to_string(&AccountFile {
        name: name.to_string(),
    })
    .map_err(|e| e.to_string())?;
    fs::write(account_file(root), text).map_err(|e| format!("could not save the account name: {e}"))
}

/// Removes the credential and the saved name. The file goes even when the keychain fails; the
/// keychain's error is returned.
fn forget(keychain: &dyn Keychain, root: &Path) -> Result<(), String> {
    let file = fs::remove_file(account_file(root));
    let key = keychain.delete();
    if let Err(e) = file
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(format!("could not remove the account name: {e}"));
    }
    key
}

/// What the directory's answers come to for the launcher.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// 401: the credential is not (or no longer) good.
    Unauthorized,
    Failed(String),
}

/// The directory's own words for a 4xx answer (`{"error": "..."}`), cleaned for showing: control
/// characters out, at most 200 characters. None when the body has no such text. The directory
/// writes these for players ("too many devices; remove one on your account page"), so they say
/// more than a status code does.
fn directory_message(status: StatusCode, bytes: &[u8]) -> Option<String> {
    if !status.is_client_error() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let text: String = value
        .get("error")?
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The directory's launcher routes. Redirects are not followed: a credential must go to the
/// address it was meant for and nowhere else.
pub struct Api {
    base: String,
    client: Client,
}

#[derive(Deserialize)]
struct SessionAnswer {
    credential: String,
    name: String,
}

#[derive(Deserialize)]
struct TokenAnswer {
    token: String,
}

impl Api {
    /// `base` is https, or in a debug build plain http to the loopback address.
    pub fn new(base: &str) -> Result<Api, String> {
        let base = base.trim_end_matches('/').to_string();
        let allow_local = cfg!(debug_assertions);
        if !dl::url_ok(&base, allow_local) {
            return Err("sign-in needs an https address".to_string());
        }
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none());
        if !base.starts_with("https://") {
            // A proxy setting must not stand between the launcher and a local test server.
            builder = builder.no_proxy();
        }
        let client = builder.build().map_err(|e| format!("http client: {e}"))?;
        Ok(Api { base, client })
    }

    /// One POST. The answer is read up to `ANSWER_MAX` bytes.
    fn post(
        &self,
        path: &str,
        json: Option<&serde_json::Value>,
        bearer: Option<&str>,
    ) -> Result<(StatusCode, Vec<u8>), String> {
        let mut request = self.client.post(format!("{}{path}", self.base));
        if let Some(body) = json {
            request = request
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(serde_json::to_vec(body).map_err(|e| e.to_string())?);
        }
        if let Some(credential) = bearer {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {credential}"),
            );
        }
        self.read(request, path)
    }

    /// One GET with the device credential: the account routes the launcher reads for the Account
    /// and Friends pages.
    fn get(&self, path: &str, credential: &str) -> Result<(StatusCode, Vec<u8>), String> {
        let request = self.client.get(format!("{}{path}", self.base)).header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {credential}"),
        );
        self.read(request, path)
    }

    /// One PUT of JSON with the device credential.
    fn put(
        &self,
        path: &str,
        json: &serde_json::Value,
        credential: &str,
    ) -> Result<(StatusCode, Vec<u8>), String> {
        let request = self
            .client
            .put(format!("{}{path}", self.base))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {credential}"),
            )
            .body(serde_json::to_vec(json).map_err(|e| e.to_string())?);
        self.read(request, path)
    }

    /// One GET of a public file (no credential), up to `max` bytes: the catalogue's portraits.
    fn public_file(&self, path: &str, max: usize) -> Result<Vec<u8>, String> {
        let response = self
            .client
            .get(format!("{}{path}", self.base))
            .send()
            .map_err(|e| format!("could not reach the server for {path}: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("the server answered {} for {path}", response.status()));
        }
        let mut bytes = Vec::new();
        response
            .take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not read the answer for {path}: {e}"))?;
        if bytes.len() > max {
            return Err(format!("the answer for {path} is too long"));
        }
        Ok(bytes)
    }

    /// Sends a request and reads its answer, up to `ANSWER_MAX` bytes.
    fn read(
        &self,
        request: reqwest::blocking::RequestBuilder,
        path: &str,
    ) -> Result<(StatusCode, Vec<u8>), String> {
        let response = request
            .send()
            .map_err(|e| format!("could not reach the server for {path}: {e}"))?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(ANSWER_MAX as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not read the answer for {path}: {e}"))?;
        if bytes.len() > ANSWER_MAX {
            return Err(format!("the answer for {path} is too long"));
        }
        Ok((status, bytes))
    }

    /// `POST /api/launcher/session`: the code and its verifier, for a credential and the name.
    fn exchange(&self, code: &str, verifier: &str) -> Result<(String, String), String> {
        let body = serde_json::json!({ "code": code, "verifier": verifier });
        let (status, bytes) = self.post("/api/launcher/session", Some(&body), None)?;
        session_answer(status, &bytes)
    }

    /// `POST /api/launcher/steam` (Steam mode): a Steam ticket for `app`, traded for a credential
    /// and the name, as `exchange` gives them. The device name is checked by the directory.
    fn steam_exchange(&self, ticket_hex: &str, app: u32, device: &str) -> Result<(String, String), String> {
        let body = serde_json::json!({ "ticket": ticket_hex, "app": app, "device": device });
        let (status, bytes) = self.post("/api/launcher/steam", Some(&body), None)?;
        session_answer(status, &bytes)
    }

    /// `POST /api/launcher/token`: a launch token for the credential.
    fn launch_token(&self, credential: &str) -> Result<String, Reply> {
        let (status, bytes) = self
            .post("/api/launcher/token", None, Some(credential))
            .map_err(Reply::Failed)?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(Reply::Unauthorized);
        }
        if !status.is_success() {
            return Err(Reply::Failed(match directory_message(status, &bytes) {
                Some(m) => format!("the server would not give a launch token: {m}"),
                None => format!("the server would not give a launch token (it answered {status})"),
            }));
        }
        let answer: TokenAnswer = serde_json::from_slice(&bytes).map_err(|_| {
            Reply::Failed("the server's launch token answer was not understood".into())
        })?;
        if answer.token.is_empty() || answer.token.chars().any(char::is_control) {
            return Err(Reply::Failed(
                "the server's launch token answer was not understood".into(),
            ));
        }
        Ok(answer.token)
    }

    /// `POST /api/launcher/signout`: the server forgets this credential.
    fn sign_out(&self, credential: &str) -> Result<(), String> {
        self.post("/api/launcher/signout", None, Some(credential))
            .map(|_| ())
    }

    /// One account route with the credential: a GET when `body` is None, else a POST of that JSON.
    /// The answer must be JSON; a 401 is `Unauthorized`, and the directory's own words are kept.
    fn call(
        &self,
        credential: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, Reply> {
        self.call_with(credential, path, body, body.is_some())
    }

    /// `call`, but with `post` false a body is sent with PUT instead of POST (the character is
    /// saved with `PUT /api/character`). No body is a GET either way.
    fn call_with(
        &self,
        credential: &str,
        path: &str,
        body: Option<&serde_json::Value>,
        post: bool,
    ) -> Result<serde_json::Value, Reply> {
        let (status, bytes) = match body {
            Some(json) if post => self.post(path, Some(json), Some(credential)),
            Some(json) => self.put(path, json, credential),
            None => self.get(path, credential),
        }
        .map_err(Reply::Failed)?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(Reply::Unauthorized);
        }
        if !status.is_success() {
            return Err(Reply::Failed(match directory_message(status, &bytes) {
                Some(m) => m,
                None => format!("the server answered {status} for {path}"),
            }));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| Reply::Failed(format!("the server's answer for {path} was not understood")))
    }
}

/// Signs in through the system browser and keeps the credential. `open` shows a URL in the
/// browser. Gives the account's name. Only one sign-in waits at a time.
pub fn sign_in(
    account: &Account,
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    open: &dyn Fn(&str) -> Result<(), String>,
    wait: Duration,
) -> Result<String, String> {
    let verifier = new_verifier()?;
    let state = new_state()?;
    let waiting = account.begin(&state)?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("could not listen for the browser: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("the sign-in listener: {e}"))?
        .port();
    let url = login_url(
        &api.base,
        port,
        &state,
        &challenge(&verifier),
        &device_name(),
    )?;
    open(&url).map_err(|e| format!("could not open the browser: {e}"))?;
    let code = wait_for_code(&listener, &state, &waiting, wait)?;
    // The browser has its answer; the listener is not needed for the trade.
    drop(listener);
    let (credential, name) = api.exchange(&code, &verifier)?;
    keep(keychain, root, api, &credential, &name)
}

/// Signs in with a Steam ticket (Steam mode, steam_mode.rs): the directory trades `ticket` (Steam's
/// bytes for the `vox-directory` identity, for `app`) for a device credential, which is kept as the
/// browser sign-in keeps one. Gives the account's name.
pub fn sign_in_with_steam(
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    app: u32,
    ticket: &[u8],
) -> Result<String, String> {
    let (credential, name) = api.steam_exchange(&hex(ticket), app, &device_name())?;
    keep(keychain, root, api, &credential, &name)
}

/// Lower-case hex, the form the directory takes a Steam ticket in.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Keeps a new credential and the account's name, and tells the server to forget the credential it
/// replaces (best effort). Gives the name. Shared by the browser sign-in and Steam mode's.
fn keep(keychain: &dyn Keychain, root: &Path, api: &Api, credential: &str, name: &str) -> Result<String, String> {
    // Read before saving, because saving replaces the earlier credential in the keychain.
    let earlier = keychain.get().ok().flatten();
    if let Err(e) = save(keychain, root, credential, name) {
        // save sets the keychain before it writes the name, so a failure after that leaves the new
        // credential in the keychain. Put the earlier one back (or remove the new one) first, and
        // tell the server to forget the new credential only once the keychain no longer holds it:
        // signing it out while the keychain still held it would leave a dead credential there.
        let holds_new = keychain.get().ok().flatten().as_deref() == Some(credential);
        if holds_new {
            let restored = match &earlier {
                Some(old) => keychain.set(old),
                None => keychain.delete(),
            };
            if restored.is_err() {
                return Err(format!(
                    "{e}; the keychain still holds the new sign-in, so it is kept"
                ));
            }
        }
        let _ = api.sign_out(credential);
        return Err(e);
    }
    // The new credential is kept, so the earlier one is replaced; the server is told, best effort.
    if let Some(old) = earlier.filter(|old| old != credential) {
        let _ = api.sign_out(&old);
    }
    Ok(name.to_string())
}

/// [`sign_in`] with the waiting time a player gets: five minutes.
pub fn sign_in_waiting(
    account: &Account,
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    open: &dyn Fn(&str) -> Result<(), String>,
) -> Result<String, String> {
    sign_in(account, keychain, api, root, open, SIGN_IN_WAIT)
}

/// What a sign-in answer (`/api/launcher/session` or `/api/launcher/steam`) comes to: the credential
/// and the name, or the reason it was refused. The credential must look like one of ours.
fn session_answer(status: StatusCode, bytes: &[u8]) -> Result<(String, String), String> {
    if !status.is_success() {
        let mut message = match directory_message(status, bytes) {
            Some(m) => format!("the sign-in was refused: {m}"),
            None => format!("the sign-in was refused (the server answered {status}); try again"),
        };
        if status == StatusCode::CONFLICT {
            // This launcher may be one of the devices that fill the account; its own
            // sign-out frees a place, and signing in again then works.
            message.push_str("; if this launcher is one of them, sign out here first, then sign in again");
        }
        return Err(message);
    }
    let answer: SessionAnswer = serde_json::from_slice(bytes)
        .map_err(|_| "the server's sign-in answer was not understood".to_string())?;
    let credential_ok = answer.credential.starts_with("vl1_")
        && answer.credential.len() <= 200
        && answer.credential.bytes().all(|b| b.is_ascii_graphic());
    if !credential_ok {
        return Err("the server's sign-in answer was not understood".to_string());
    }
    let name: String = answer
        .name
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    Ok((answer.credential, name))
}

/// Why a start could not get a launch token.
#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The credential was refused; it and the saved name are gone.
    SignedOut,
    Failed(String),
}

impl LaunchError {
    pub fn message(self) -> String {
        match self {
            LaunchError::SignedOut => SIGNED_OUT.to_string(),
            LaunchError::Failed(m) => m,
        }
    }
}

/// The launch token for a start: none when nobody is signed in (a guest start), the token when
/// the server gives one. A refused credential is forgotten. `log` gets a line when the keychain
/// cannot be read and no account is saved: the start goes on as a guest, since a guest needs no
/// credential. With a saved account the keychain may only be locked, so the start is refused.
pub fn launch_token(
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    log: &dyn Fn(&str),
) -> Result<Option<String>, LaunchError> {
    let credential = match keychain.get() {
        Ok(Some(c)) => c,
        Ok(None) => return Ok(None),
        Err(e) if !account_file(root).exists() => {
            log(&format!("{e}; no account is saved, starting as a guest"));
            return Ok(None);
        }
        Err(e) => return Err(LaunchError::Failed(e)),
    };
    match api.launch_token(&credential) {
        Ok(token) => Ok(Some(token)),
        Err(Reply::Unauthorized) => {
            // Already refused; a failure to remove it here is not worth stopping for.
            let _ = forget(keychain, root);
            Err(LaunchError::SignedOut)
        }
        Err(Reply::Failed(m)) => Err(LaunchError::Failed(m)),
    }
}

/// One account route for the signed-in account (`Api::call`). A refused credential is forgotten,
/// as a launch token's is, and the answer is `SignedOut`; with no credential saved, `Failed`.
pub fn call(
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    path: &str,
    body: Option<&serde_json::Value>,
) -> Result<serde_json::Value, LaunchError> {
    let credential = match keychain.get() {
        Ok(Some(c)) => c,
        Ok(None) => return Err(LaunchError::Failed("sign in first".to_string())),
        Err(e) => return Err(LaunchError::Failed(e)),
    };
    match api.call(&credential, path, body) {
        Ok(answer) => Ok(answer),
        Err(Reply::Unauthorized) => {
            // Already refused; a failure to remove it here is not worth stopping for.
            let _ = forget(keychain, root);
            Err(LaunchError::SignedOut)
        }
        Err(Reply::Failed(m)) => Err(LaunchError::Failed(m)),
    }
}

/// `call` for a body sent with PUT: a refused credential is forgotten and gives `SignedOut`.
pub fn call_put(
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    path: &str,
    body: &serde_json::Value,
) -> Result<serde_json::Value, LaunchError> {
    let credential = match keychain.get() {
        Ok(Some(c)) => c,
        Ok(None) => return Err(LaunchError::Failed("sign in first".to_string())),
        Err(e) => return Err(LaunchError::Failed(e)),
    };
    match api.call_with(&credential, path, Some(body), false) {
        Ok(answer) => Ok(answer),
        Err(Reply::Unauthorized) => {
            let _ = forget(keychain, root);
            Err(LaunchError::SignedOut)
        }
        Err(Reply::Failed(m)) => Err(LaunchError::Failed(m)),
    }
}

/// A public file from the directory's site (no credential), up to `max` bytes.
pub fn public_file(api: &Api, path: &str, max: usize) -> Result<Vec<u8>, String> {
    api.public_file(path, max)
}

/// Signs out: tells the server (network errors are ignored) and forgets the credential.
pub fn sign_out(keychain: &dyn Keychain, api: &Api, root: &Path) -> Result<(), String> {
    if let Ok(Some(credential)) = keychain.get() {
        let _ = api.sign_out(&credential);
    }
    forget(keychain, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicU32;

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[derive(Default)]
    struct Memory(Mutex<Option<String>>);

    impl Keychain for Memory {
        fn get(&self) -> Result<Option<String>, String> {
            Ok(lock(&self.0).clone())
        }
        fn set(&self, secret: &str) -> Result<(), String> {
            *lock(&self.0) = Some(secret.to_string());
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            *lock(&self.0) = None;
            Ok(())
        }
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "vox-launcher-account-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// One request the test server saw.
    #[derive(Clone, Debug)]
    struct Seen {
        method: String,
        path: String,
        authorization: Option<String>,
        content_type: Option<String>,
        body: String,
    }

    /// A tiny HTTP server that answers each path with a status and a JSON body, and records
    /// the requests.
    struct Server {
        base: String,
        seen: Arc<Mutex<Vec<Seen>>>,
    }

    impl Server {
        fn start(routes: &[(&str, u16, &str)]) -> Server {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let table: HashMap<String, (u16, String)> = routes
                .iter()
                .map(|(p, s, b)| (p.to_string(), (*s, b.to_string())))
                .collect();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let log = seen.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let (table, log) = (table.clone(), log.clone());
                    std::thread::spawn(move || handle(stream, &table, &log));
                }
            });
            Server { base, seen }
        }

        fn requests(&self) -> Vec<Seen> {
            lock(&self.seen).clone()
        }
    }

    fn handle(stream: TcpStream, table: &HashMap<String, (u16, String)>, log: &Mutex<Vec<Seen>>) {
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let path = parts.next().unwrap_or("").to_string();
        let (mut authorization, mut content_type, mut length) = (None, None, 0usize);
        loop {
            let mut header = String::new();
            match reader.read_line(&mut header) {
                Ok(0) | Err(_) => break,
                Ok(_) if header == "\r\n" => break,
                Ok(_) => {}
            }
            let Some((name, value)) = header.split_once(':') else {
                continue;
            };
            let value = value.trim().to_string();
            match name.to_ascii_lowercase().as_str() {
                "authorization" => authorization = Some(value),
                "content-type" => content_type = Some(value),
                "content-length" => length = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        let mut body = vec![0u8; length];
        let _ = reader.read_exact(&mut body);
        lock(log).push(Seen {
            method,
            path: path.clone(),
            authorization,
            content_type,
            body: String::from_utf8_lossy(&body).into_owned(),
        });
        let (status, text) = table.get(&path).cloned().unwrap_or((404, String::new()));
        let mut out = &stream;
        let _ = write!(
            out,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        );
    }

    const CRED: &str = "vl1_0000000000000000000000000000000000000000000000000000000000000001";

    /// Sends one request to `port` and returns the status line of the answer.
    fn request(port: u16, target: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer.lines().next().unwrap_or("").to_string()
    }

    #[test]
    fn an_account_call_without_a_credential_asks_to_sign_in() {
        let api = Api::new("https://vox.fail").expect("the api");
        let got = call(&Memory::default(), &api, Path::new("unused"), "/api/me", None);
        assert_eq!(got, Err(LaunchError::Failed("sign in first".to_string())));
    }

    #[test]
    fn a_refused_account_call_forgets_the_credential_and_signs_out() {
        let server = Server::start(&[("/api/me", 401, "{\"error\":\"signed out\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        let got = call(&keychain, &api, &dir.0, "/api/me", None);
        assert_eq!(got, Err(LaunchError::SignedOut));
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].authorization.as_deref(),
            Some(format!("Bearer {CRED}").as_str())
        );
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!dir.0.join("account.json").exists());
        assert!(!state(&keychain, &dir.0).signed_in);
    }

    #[test]
    fn a_put_carries_the_credential_and_json() {
        let server = Server::start(&[("/api/character", 200, "{\"character\":{}}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        let body = serde_json::json!({ "model": "models/blue.glb", "wear": ["crown"] });
        call_put(&keychain, &api, &dir.0, "/api/character", &body).unwrap();
        let r = &server.requests()[0];
        assert_eq!(r.method, "PUT");
        assert_eq!(r.authorization.as_deref(), Some(format!("Bearer {CRED}").as_str()));
        assert!(r.content_type.as_deref().unwrap_or("").starts_with("application/json"));
        assert!(r.body.contains("models/blue.glb"));
    }

    #[test]
    fn a_refused_put_forgets_the_credential() {
        let server = Server::start(&[("/api/character", 401, "{\"error\":\"signed out\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        let got = call_put(&keychain, &api, &dir.0, "/api/character", &serde_json::json!({}));
        assert_eq!(got, Err(LaunchError::SignedOut));
        assert_eq!(keychain.get().unwrap(), None);
    }

    #[test]
    fn a_put_the_directory_refuses_keeps_its_words_and_the_credential() {
        let server = Server::start(&[("/api/character", 400, "{\"error\":\"one hat at a time\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        let got = call_put(&keychain, &api, &dir.0, "/api/character", &serde_json::json!({}));
        match got {
            Err(LaunchError::Failed(m)) => assert!(m.contains("one hat at a time"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(keychain.get().unwrap().is_some());
    }

    #[test]
    fn a_public_file_is_capped() {
        let server = Server::start(&[("/assets/portraits/blue.png", 200, "0123456789")]);
        let api = Api::new(&server.base).unwrap();
        assert_eq!(public_file(&api, "/assets/portraits/blue.png", 10).unwrap().len(), 10);
        assert!(public_file(&api, "/assets/portraits/blue.png", 9).is_err());
        assert!(public_file(&api, "/assets/portraits/none.png", 10).is_err());
    }

    #[test]
    fn an_account_call_that_fails_keeps_the_credential() {
        let server = Server::start(&[("/api/me", 500, "")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        assert!(matches!(
            call(&keychain, &api, &dir.0, "/api/me", None),
            Err(LaunchError::Failed(_))
        ));
        assert!(keychain.get().unwrap().is_some());
    }

    #[test]
    fn pkce_matches_the_rfc_7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn a_verifier_is_64_characters_of_the_allowed_set_and_new_each_time() {
        let (a, b) = (new_verifier().unwrap(), new_verifier().unwrap());
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| VERIFIER_CHARS.contains(&c)));
        assert_ne!(a, b);
        let s = new_state().unwrap();
        assert_eq!(s.len(), 43);
        assert!(
            s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        );
    }

    #[test]
    fn the_device_name_is_cleaned_and_cut() {
        assert_eq!(clean_device("  Sam's\nPC \u{7}"), "Sam'sPC");
        assert_eq!(clean_device(""), "This computer");
        assert_eq!(clean_device("\n \t"), "This computer");
        assert_eq!(clean_device(&"x".repeat(100)).len(), 64);
    }

    #[test]
    fn a_good_callback_gives_its_code_and_state() {
        let req = b"GET /cb?code=abc123&state=st-1 HTTP/1.1\r\nHost: x\r\n\r\n";
        assert_eq!(
            parse_callback(req),
            Some(("abc123".to_string(), "st-1".to_string()))
        );
    }

    #[test]
    fn extra_parameters_are_ignored() {
        let req = b"GET /cb?foo=1&state=s&code=c%2Bd&bar=2 HTTP/1.1\r\n\r\n";
        assert_eq!(
            parse_callback(req),
            Some(("c+d".to_string(), "s".to_string()))
        );
    }

    #[test]
    fn a_callback_without_a_code_or_state_is_refused() {
        assert_eq!(parse_callback(b"GET /cb?state=s HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse_callback(b"GET /cb?code=c HTTP/1.1\r\n\r\n"), None);
        assert_eq!(
            parse_callback(b"GET /cb?code=&state=s HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(parse_callback(b"GET /cb HTTP/1.1\r\n\r\n"), None);
    }

    #[test]
    fn other_paths_and_methods_are_refused() {
        assert_eq!(
            parse_callback(b"GET /other?code=c&state=s HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(
            parse_callback(b"GET /cb/?code=c&state=s HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(
            parse_callback(b"POST /cb?code=c&state=s HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(
            parse_callback(b"GET http://evil/cb?code=c&state=s HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(parse_callback(b"GET /cb?code=c&state=s"), None);
        assert_eq!(parse_callback(b"\xff\xfe\r\n"), None);
    }

    #[test]
    fn a_code_longer_than_the_cap_is_refused() {
        let long = "a".repeat(CODE_MAX + 1);
        let req = format!("GET /cb?code={long}&state=s HTTP/1.1\r\n\r\n");
        assert_eq!(parse_callback(req.as_bytes()), None);
    }

    #[test]
    fn deep_links_match_only_the_pending_state() {
        let link = "vox://login/cb?code=abc&state=mine";
        assert_eq!(deep_link_code(link, "mine"), Some("abc".to_string()));
        assert_eq!(deep_link_code(link, "other"), None);
        assert_eq!(deep_link_code(link, ""), None);
        assert_eq!(deep_link_code("vox://login/cb?code=abc", "mine"), None);
        assert_eq!(deep_link_code("vox://login/cb?state=mine", "mine"), None);
        // The old form carries a token in the path and no state.
        assert_eq!(deep_link_code("vox://login/sometoken", "mine"), None);
        assert_eq!(
            deep_link_code("vox://login/cb/x?code=a&state=mine", "mine"),
            None
        );
        assert_eq!(
            deep_link_code("vox://other/cb?code=a&state=mine", "mine"),
            None
        );
        assert_eq!(
            deep_link_code("https://login/cb?code=a&state=mine", "mine"),
            None
        );
        assert_eq!(deep_link_code("not a url", "mine"), None);
    }

    #[test]
    fn a_log_label_has_no_path_or_query() {
        assert_eq!(link_label("vox://login/secrettoken?x=1"), "vox://login");
        assert_eq!(link_label("garbage"), "an unreadable link");
    }

    #[test]
    fn the_account_matches_links_only_while_one_sign_in_waits() {
        let account = Account::default();
        let link = "vox://login/cb?code=abc&state=mine";
        assert!(!account.deliver(link), "nothing is pending");
        let waiting = account.begin("mine").unwrap();
        assert!(account.is_pending());
        assert!(!account.deliver("vox://login/cb?code=abc&state=wrong"));
        assert!(!account.deliver("vox://login/oldtoken"));
        assert!(waiting.rx.try_recv().is_err());
        assert!(account.deliver(link));
        assert_eq!(waiting.rx.try_recv().unwrap(), "abc");
        drop(waiting);
        assert!(!account.is_pending());
        assert!(!account.deliver(link));
    }

    #[test]
    fn a_second_sign_in_is_refused_while_one_waits() {
        let account = Account::default();
        let _first = account.begin("a").unwrap();
        assert_eq!(
            account.begin("b").err().unwrap(),
            "a sign-in is already waiting"
        );
    }

    #[test]
    fn the_listener_ignores_a_wrong_state_and_takes_the_right_one() {
        let account = Account::default();
        let waiting = account.begin("good-state").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            let wrong = request(port, "/cb?code=x&state=bad");
            let stray = request(port, "/favicon.ico");
            let right = request(port, "/cb?code=thecode&state=good-state");
            (wrong, stray, right)
        });
        let code =
            wait_for_code(&listener, "good-state", &waiting, Duration::from_secs(10)).unwrap();
        assert_eq!(code, "thecode");
        let (wrong, stray, right) = client.join().unwrap();
        assert_eq!(wrong, "HTTP/1.1 404 Not Found");
        assert_eq!(stray, "HTTP/1.1 404 Not Found");
        assert_eq!(right, "HTTP/1.1 200 OK");
    }

    #[test]
    fn an_oversize_request_is_refused() {
        let account = Account::default();
        let waiting = account.begin("s").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            let target = format!("/cb?code=c&state=s&pad={}", "a".repeat(REQUEST_MAX));
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            // The server may answer and close before all of this is written.
            let _ = write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n");
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            answer
        });
        let result = wait_for_code(&listener, "s", &waiting, Duration::from_millis(1500));
        assert_eq!(result.unwrap_err(), "sign-in timed out; try again");
        let answer = client.join().unwrap();
        assert!(
            answer.is_empty() || answer.starts_with("HTTP/1.1 404"),
            "{answer}"
        );
    }

    #[test]
    fn a_deep_link_can_finish_the_wait() {
        let account = Account::default();
        let waiting = account.begin("s").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(account.deliver("vox://login/cb?code=fromlink&state=s"));
        let code = wait_for_code(&listener, "s", &waiting, Duration::from_secs(5)).unwrap();
        assert_eq!(code, "fromlink");
    }

    #[test]
    fn a_wait_can_be_cancelled_and_can_time_out() {
        let account = Account::default();
        let waiting = account.begin("s").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let err = wait_for_code(&listener, "s", &waiting, Duration::from_millis(120)).unwrap_err();
        assert_eq!(err, "sign-in timed out; try again");
        account.cancel();
        let err = wait_for_code(&listener, "s", &waiting, Duration::from_secs(5)).unwrap_err();
        assert_eq!(err, "sign-in cancelled");
    }

    #[test]
    fn signing_in_trades_the_code_and_keeps_the_credential() {
        let server = Server::start(&[(
            "/api/launcher/session",
            200,
            &format!("{{\"credential\":\"{CRED}\",\"name\":\"Sam\"}}"),
        )]);
        let api = Api::new(&server.base).unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        let opened = Mutex::new(String::new());
        // The "browser": follows the URL it is given back to the loopback address.
        let open = |url: &str| -> Result<(), String> {
            *lock(&opened) = url.to_string();
            let parsed = Url::parse(url).map_err(|e| e.to_string())?;
            let get = |k: &str| {
                parsed
                    .query_pairs()
                    .find(|(name, _)| name == k)
                    .map(|(_, v)| v.into_owned())
                    .unwrap()
            };
            let (port, state) = (get("port").parse::<u16>().unwrap(), get("state"));
            std::thread::spawn(move || request(port, &format!("/cb?code=onetime&state={state}")));
            Ok(())
        };
        let name = sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &open,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(name, "Sam");
        assert!(!account.is_pending());
        assert_eq!(keychain.get().unwrap().as_deref(), Some(CRED));
        let saved = fs::read_to_string(dir.0.join("account.json")).unwrap();
        assert_eq!(saved, "{\"name\":\"Sam\"}");
        assert_eq!(
            state(&keychain, &dir.0),
            AccountState {
                signed_in: true,
                name: Some("Sam".into())
            }
        );

        let url = Url::parse(&lock(&opened)).unwrap();
        assert_eq!(url.path(), "/launcher");
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(q["challenge"].len(), 43);
        assert!(!q["device"].is_empty());

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        let r = &requests[0];
        assert_eq!(
            (r.method.as_str(), r.path.as_str()),
            ("POST", "/api/launcher/session")
        );
        assert_eq!(r.content_type.as_deref(), Some("application/json"));
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(body["code"], "onetime");
        // The verifier sent is the one the challenge in the URL came from.
        assert_eq!(
            challenge(body["verifier"].as_str().unwrap()),
            q["challenge"]
        );
    }

    #[test]
    fn steam_mode_trades_the_ticket_and_keeps_the_credential() {
        let server = Server::start(&[(
            "/api/launcher/steam",
            200,
            &format!("{{\"credential\":\"{CRED}\",\"name\":\"Sam\"}}"),
        )]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        let name = sign_in_with_steam(&keychain, &api, &dir.0, 4242, &[0xde, 0xad]).unwrap();
        assert_eq!(name, "Sam");
        assert_eq!(keychain.get().unwrap().as_deref(), Some(CRED));
        assert_eq!(
            fs::read_to_string(dir.0.join("account.json")).unwrap(),
            "{\"name\":\"Sam\"}"
        );
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        let r = &requests[0];
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/api/launcher/steam"));
        // the ticket goes as lower-case hex, with the app it is for
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(body["ticket"], "dead");
        assert_eq!(body["app"], 4242);
    }

    #[test]
    fn a_refused_steam_ticket_keeps_nothing() {
        let server = Server::start(&[(
            "/api/launcher/steam",
            401,
            "{\"error\":\"Steam didn't accept that ticket\"}",
        )]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        let err = sign_in_with_steam(&keychain, &api, &dir.0, 4242, &[0xca, 0xfe]).unwrap_err();
        assert_eq!(err, "the sign-in was refused: Steam didn't accept that ticket");
        assert!(keychain.get().unwrap().is_none());
        assert!(!dir.0.join("account.json").exists());
    }

    #[test]
    fn a_refused_trade_keeps_nothing() {
        let server = Server::start(&[("/api/launcher/session", 400, "{\"error\":\"no\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        let open = |url: &str| -> Result<(), String> {
            let parsed = Url::parse(url).unwrap();
            let port = parsed
                .query_pairs()
                .find(|(k, _)| k == "port")
                .unwrap()
                .1
                .parse::<u16>()
                .unwrap();
            let state = parsed
                .query_pairs()
                .find(|(k, _)| k == "state")
                .unwrap()
                .1
                .into_owned();
            std::thread::spawn(move || request(port, &format!("/cb?code=c&state={state}")));
            Ok(())
        };
        let err = sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &open,
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert!(err.contains("refused"), "{err}");
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!dir.0.join("account.json").exists());
        assert!(!account.is_pending());
    }

    #[test]
    fn the_directorys_own_message_is_shown_for_a_refused_trade() {
        let server = Server::start(&[(
            "/api/launcher/session",
            409,
            "{\"error\":\"too many devices; remove one on your account page\"}",
        )]);
        let api = Api::new(&server.base).unwrap();
        let err = api.exchange("c", "v").unwrap_err();
        assert!(err.contains("too many devices; remove one on your account page"), "{err}");
        assert!(err.contains("sign out here first"), "{err}");
    }

    #[test]
    fn the_directorys_own_message_is_shown_for_a_refused_launch_token() {
        let server = Server::start(&[(
            "/api/launcher/token",
            400,
            "{\"error\":\"make your character first\"}",
        )]);
        let api = Api::new(&server.base).unwrap();
        let err = api.launch_token(CRED).unwrap_err();
        assert_eq!(
            err,
            Reply::Failed("the server would not give a launch token: make your character first".into())
        );
    }

    #[test]
    fn a_browser_that_will_not_open_ends_the_sign_in() {
        let api = Api::new("http://127.0.0.1:9").unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        let err = sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &|_| Err("no browser".to_string()),
            Duration::from_secs(1),
        )
        .unwrap_err();
        assert_eq!(err, "could not open the browser: no browser");
        assert!(!account.is_pending());
    }

    #[test]
    fn a_start_with_no_credential_has_no_token_and_asks_nothing() {
        let server = Server::start(&[]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        assert_eq!(launch_token(&keychain, &api, &dir.0, &|_| {}), Ok(None));
        assert!(server.requests().is_empty());
    }

    #[test]
    fn a_start_trades_the_credential_for_a_token() {
        let server = Server::start(&[(
            "/api/launcher/token",
            200,
            "{\"token\":\"tok.en\",\"expires\":1}",
        )]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        assert_eq!(
            launch_token(&keychain, &api, &dir.0, &|_| {}),
            Ok(Some("tok.en".to_string()))
        );
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].authorization.as_deref(),
            Some(format!("Bearer {CRED}").as_str())
        );
        assert!(keychain.get().unwrap().is_some());
    }

    #[test]
    fn a_refused_credential_is_forgotten_and_the_start_is_refused() {
        let server = Server::start(&[("/api/launcher/token", 401, "{\"error\":\"signed out\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        let err = launch_token(&keychain, &api, &dir.0, &|_| {}).unwrap_err();
        assert_eq!(err, LaunchError::SignedOut);
        assert_eq!(err.message(), "signed out: sign in again");
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!dir.0.join("account.json").exists());
        assert!(!state(&keychain, &dir.0).signed_in);
    }

    #[test]
    fn another_failure_keeps_the_credential() {
        let server = Server::start(&[("/api/launcher/token", 500, "")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        assert!(matches!(
            launch_token(&keychain, &api, &dir.0, &|_| {}),
            Err(LaunchError::Failed(_))
        ));
        assert!(keychain.get().unwrap().is_some());
    }

    #[test]
    fn signing_out_tells_the_server_and_forgets() {
        let server = Server::start(&[("/api/launcher/signout", 200, "{\"ok\":true}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        sign_out(&keychain, &api, &dir.0).unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].path, "/api/launcher/signout");
        assert_eq!(
            requests[0].authorization.as_deref(),
            Some(format!("Bearer {CRED}").as_str())
        );
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!dir.0.join("account.json").exists());
    }

    #[test]
    fn signing_out_works_when_the_server_cannot_be_reached() {
        // Nothing listens on port 9.
        let api = Api::new("http://127.0.0.1:9").unwrap();
        let (keychain, dir) = (Memory::default(), TempDir::new());
        save(&keychain, &dir.0, CRED, "Sam").unwrap();
        sign_out(&keychain, &api, &dir.0).unwrap();
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!dir.0.join("account.json").exists());
    }

    /// A keychain that cannot be read, as on a Linux desktop with no Secret Service.
    struct Unreadable;

    impl Keychain for Unreadable {
        fn get(&self) -> Result<Option<String>, String> {
            Err("the system keychain: no secret service".into())
        }
        fn set(&self, _: &str) -> Result<(), String> {
            Err("the system keychain: no secret service".into())
        }
        fn delete(&self) -> Result<(), String> {
            Err("the system keychain: no secret service".into())
        }
    }

    /// A keychain that keeps the earlier credential but refuses a new one, as a locked one would.
    struct Refusing(Memory);

    impl Keychain for Refusing {
        fn get(&self) -> Result<Option<String>, String> {
            self.0.get()
        }
        fn set(&self, _: &str) -> Result<(), String> {
            Err("the system keychain: locked".into())
        }
        fn delete(&self) -> Result<(), String> {
            self.0.delete()
        }
    }

    /// Stands in for the browser: follows the sign-in address back to the listener with `code`.
    fn browser(code: &'static str) -> impl Fn(&str) -> Result<(), String> {
        move |url: &str| {
            let parsed = Url::parse(url).map_err(|e| e.to_string())?;
            let get = |k: &str| {
                parsed
                    .query_pairs()
                    .find(|(name, _)| name == k)
                    .map(|(_, v)| v.into_owned())
                    .ok_or_else(|| format!("no {k} in the sign-in address"))
            };
            let port = get("port")?.parse::<u16>().map_err(|e| e.to_string())?;
            let state = get("state")?;
            std::thread::spawn(move || request(port, &format!("/cb?code={code}&state={state}")));
            Ok(())
        }
    }

    #[test]
    fn an_unreadable_keychain_with_no_saved_account_starts_as_a_guest() {
        let server = Server::start(&[]);
        let api = Api::new(&server.base).unwrap();
        let dir = TempDir::new();
        let lines = Mutex::new(Vec::new());
        let log = |m: &str| lock(&lines).push(m.to_string());
        assert_eq!(launch_token(&Unreadable, &api, &dir.0, &log), Ok(None));
        assert!(server.requests().is_empty(), "no token is asked for");
        let lines = lock(&lines);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("starting as a guest"), "{}", lines[0]);
    }

    #[test]
    fn an_unreadable_keychain_with_a_saved_account_refuses_the_start() {
        let server = Server::start(&[]);
        let api = Api::new(&server.base).unwrap();
        let dir = TempDir::new();
        fs::write(dir.0.join(ACCOUNT_FILE), "{\"name\":\"Sam\"}").unwrap();
        let err = launch_token(&Unreadable, &api, &dir.0, &|_| {}).unwrap_err();
        assert!(
            matches!(&err, LaunchError::Failed(m) if m.contains("system keychain")),
            "{err:?}"
        );
        assert!(dir.0.join(ACCOUNT_FILE).exists(), "the saved name is kept");
        assert!(server.requests().is_empty());
    }

    #[test]
    fn a_stray_connection_does_not_hold_up_the_callback() {
        let account = Account::default();
        let waiting = account.begin("s").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // Connected first and silent, as a browser's spare connection may be.
        let idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let client = std::thread::spawn(move || request(port, "/cb?code=c&state=s"));
        let started = Instant::now();
        let code = wait_for_code(&listener, "s", &waiting, Duration::from_secs(10)).unwrap();
        assert_eq!(code, "c");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(client.join().unwrap(), "HTTP/1.1 200 OK");
        drop(idle);
    }

    #[test]
    fn a_failed_save_keeps_the_earlier_credential_and_signs_out_only_the_new_one() {
        let cred2 = "vl1_0000000000000000000000000000000000000000000000000000000000000002";
        let server = Server::start(&[
            (
                "/api/launcher/session",
                200,
                &format!("{{\"credential\":\"{cred2}\",\"name\":\"Sam\"}}"),
            ),
            ("/api/launcher/signout", 200, "{\"ok\":true}"),
        ]);
        let api = Api::new(&server.base).unwrap();
        let (account, dir) = (Account::default(), TempDir::new());
        let keychain = Refusing(Memory::default());
        keychain.0.set(CRED).unwrap();
        let err = sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &browser("onetime"),
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert_eq!(err, "the system keychain: locked");
        assert_eq!(keychain.get().unwrap().as_deref(), Some(CRED));
        let signed_out: Vec<String> = server
            .requests()
            .iter()
            .filter(|r| r.path == "/api/launcher/signout")
            .filter_map(|r| r.authorization.clone())
            .collect();
        assert_eq!(signed_out, vec![format!("Bearer {cred2}")]);
    }

    /// A folder where `account.json` should be makes the name's write fail, after the keychain has
    /// taken the new credential.
    fn block_name_file(dir: &Path) {
        fs::create_dir_all(dir.join(ACCOUNT_FILE)).unwrap();
    }

    #[test]
    fn a_failed_name_write_puts_the_earlier_credential_back_and_signs_out_the_new_one() {
        let cred2 = "vl1_0000000000000000000000000000000000000000000000000000000000000002";
        let server = Server::start(&[
            (
                "/api/launcher/session",
                200,
                &format!("{{\"credential\":\"{cred2}\",\"name\":\"Sam\"}}"),
            ),
            ("/api/launcher/signout", 200, "{\"ok\":true}"),
        ]);
        let api = Api::new(&server.base).unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        keychain.set(CRED).unwrap();
        block_name_file(&dir.0);
        let err = sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &browser("onetime"),
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert!(err.contains("could not save the account name"), "{err}");
        assert_eq!(keychain.get().unwrap().as_deref(), Some(CRED));
        assert!(!account.is_pending());
        let signed_out: Vec<String> = server
            .requests()
            .iter()
            .filter(|r| r.path == "/api/launcher/signout")
            .filter_map(|r| r.authorization.clone())
            .collect();
        assert_eq!(signed_out, vec![format!("Bearer {cred2}")]);
    }

    #[test]
    fn a_failed_name_write_with_no_earlier_credential_leaves_none_in_the_keychain() {
        let cred2 = "vl1_0000000000000000000000000000000000000000000000000000000000000002";
        let server = Server::start(&[
            (
                "/api/launcher/session",
                200,
                &format!("{{\"credential\":\"{cred2}\",\"name\":\"Sam\"}}"),
            ),
            ("/api/launcher/signout", 200, "{\"ok\":true}"),
        ]);
        let api = Api::new(&server.base).unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        block_name_file(&dir.0);
        assert!(
            sign_in(
                &account,
                &keychain,
                &api,
                &dir.0,
                &browser("onetime"),
                Duration::from_secs(10),
            )
            .is_err()
        );
        assert_eq!(keychain.get().unwrap(), None);
        let signed_out: Vec<String> = server
            .requests()
            .iter()
            .filter(|r| r.path == "/api/launcher/signout")
            .filter_map(|r| r.authorization.clone())
            .collect();
        assert_eq!(signed_out, vec![format!("Bearer {cred2}")]);
    }

    #[test]
    fn a_saved_sign_in_signs_the_earlier_credential_out_after_it_is_kept() {
        let cred2 = "vl1_0000000000000000000000000000000000000000000000000000000000000002";
        let server = Server::start(&[
            (
                "/api/launcher/session",
                200,
                &format!("{{\"credential\":\"{cred2}\",\"name\":\"Sam\"}}"),
            ),
            ("/api/launcher/signout", 200, "{\"ok\":true}"),
        ]);
        let api = Api::new(&server.base).unwrap();
        let (account, keychain, dir) = (Account::default(), Memory::default(), TempDir::new());
        keychain.set(CRED).unwrap();
        sign_in(
            &account,
            &keychain,
            &api,
            &dir.0,
            &browser("onetime"),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(keychain.get().unwrap().as_deref(), Some(cred2));
        let signed_out: Vec<String> = server
            .requests()
            .iter()
            .filter(|r| r.path == "/api/launcher/signout")
            .filter_map(|r| r.authorization.clone())
            .collect();
        assert_eq!(signed_out, vec![format!("Bearer {CRED}")]);
    }

    #[test]
    fn only_https_or_local_addresses_are_used() {
        assert!(Api::new("https://vox.fail").is_ok());
        assert!(Api::new("http://vox.fail").is_err());
        assert!(Api::new("ftp://vox.fail").is_err());
    }

    #[test]
    fn the_login_address_carries_the_four_parameters() {
        let url = login_url("https://vox.fail/", 4242, "st", "ch", "Sam's PC").unwrap();
        assert!(
            url.starts_with("https://vox.fail/launcher?port=4242&state=st&challenge=ch&device=Sam"),
            "{url}"
        );
    }

    #[test]
    fn a_code_sign_in_shows_the_code_then_keeps_the_credential() {
        let start = "{\"pair\":\"00112233445566778899aabbccddeeff\",\"user_code\":\"BCDFGHJK\",\"path\":\"/pair?code=BCDFGHJK\",\"expires\":0,\"interval\":2}";
        let done = format!("{{\"credential\":\"{CRED}\",\"name\":\"Sam\"}}");
        let server = Server::start(&[("/api/launcher/pair", 200, start), ("/api/launcher/pair/poll", 200, &done)]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir, account) = (Memory::default(), TempDir::new(), Account::default());
        let shown = Mutex::new(None);
        let show = |s: PairShown| *lock(&shown) = Some(s);
        let name = sign_in_with_code(&account, &keychain, &api, &dir.0, &show, Duration::from_secs(10)).unwrap();
        assert_eq!(name, "Sam");
        assert_eq!(keychain.get().unwrap().as_deref(), Some(CRED));
        assert!(!account.is_pending());
        let shown = lock(&shown).clone().unwrap();
        assert_eq!(shown.code, "BCDF-GHJK");
        assert_eq!(shown.url, format!("{}/pair?code=BCDFGHJK", server.base));
        let requests = server.requests();
        assert_eq!(requests[0].path, "/api/launcher/pair");
        let sent: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(sent["challenge"].as_str().unwrap().len(), 43);
        let poll: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
        assert_eq!(poll["pair"], "00112233445566778899aabbccddeeff");
        // the verifier goes to the poll, and it matches the challenge the start sent
        assert_eq!(challenge(poll["verifier"].as_str().unwrap()), sent["challenge"].as_str().unwrap());
    }

    #[test]
    fn a_refused_code_sign_in_ends_with_the_directorys_words() {
        let start = "{\"pair\":\"00112233445566778899aabbccddeeff\",\"user_code\":\"BCDFGHJK\",\"path\":\"/pair?code=BCDFGHJK\",\"expires\":0,\"interval\":2}";
        let server = Server::start(&[("/api/launcher/pair", 200, start), ("/api/launcher/pair/poll", 400, "{\"error\":\"that code has run out or was refused\"}")]);
        let api = Api::new(&server.base).unwrap();
        let (keychain, dir, account) = (Memory::default(), TempDir::new(), Account::default());
        let err = sign_in_with_code(&account, &keychain, &api, &dir.0, &|_| {}, Duration::from_secs(10)).unwrap_err();
        assert!(err.contains("run out or was refused"), "{err}");
        assert_eq!(keychain.get().unwrap(), None);
        assert!(!account.is_pending());
    }
}
