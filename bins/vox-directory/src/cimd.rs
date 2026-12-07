//! Client ID Metadata Documents (ADR 0015, A10): a third-party app (an MCP client, say) names
//! itself with an https URL, and the document at that URL says what it is called and where its
//! codes may go. The directory fetches it, so the URL is a stranger's say-so and the fetch is
//! guarded:
//!
//! - **https only**, with no user name, no fragment, a path, no `.` or `..` segments and at most
//!   256 characters. (`http` to a loopback address passes only with `allow_loopback`, for local
//!   play and the tests.)
//! - **The address is checked after DNS** ([`vox_core::netguard`]): every address the name gives
//!   must be public, and the request is sent to those addresses only, so a name cannot answer
//!   again with another. An address written in the URL is checked the same way.
//! - **No redirect is followed.** A document that moved is not the document at the client's id.
//! - **At most 5 KiB, in 5 seconds** for the whole answer, a `200` with a JSON content type.
//! - **No proxy, no cookies, no credentials** go out with the request.
//! - The document's own `client_id` must equal the URL, and it may not ask for a client secret:
//!   every client is public (PKCE only).
//!
//! What was read is cached (five minutes; a failure for one minute, so a dead or slow address is
//! not asked again at once), in at most 256 entries. Errors say what is wrong with the document in
//! our words and never repeat what the far end sent.
//!
//! The scopes a third-party app may ask for are the operators' list (`--oauth-cimd-scope`): what
//! the document asks for beyond it is dropped, and with an empty list the feature is off.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;
use url::Url;
use vox_core::netguard::{forbidden, is_loopback};

/// The most a document may be, in bytes (the MCP profile's own suggestion).
pub const DOCUMENT_MOST: usize = 5 * 1024;
/// The whole fetch, resolving and body included.
const FETCH_CAP: Duration = Duration::from_secs(5);
/// How long a document read is kept.
const KEEP: Duration = Duration::from_secs(300);
/// How long a failure is kept.
const KEEP_FAILED: Duration = Duration::from_secs(60);
/// The most documents (and failures) held.
const CACHE_MOST: usize = 256;
/// The longest client id (its URL) taken.
const ID_MOST: usize = 256;
/// The most redirect URIs a document may list.
const REDIRECTS_MOST: usize = 10;
/// The longest name shown.
const NAME_MOST: usize = 100;

/// What a document says, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientDocument {
    /// the URL it was fetched from, which is also the client's id
    pub client_id: String,
    /// what people see it called
    pub name: String,
    /// where codes may be sent, matched exactly
    pub redirect_uris: Vec<String>,
    /// the scopes it may ask for: its own `scope`, cut down to the operators' list
    pub scopes: Vec<String>,
    /// its home page, when it gave a web one (shown as text, never fetched)
    pub client_uri: Option<String>,
}

/// What a fetch came to: the document, or why not.
type Answer = Result<Arc<ClientDocument>, String>;

/// The fetcher and its cache. Make one with the scopes third-party apps may ask for.
pub struct Cimd {
    allowed_scopes: Vec<String>,
    allow_loopback: bool,
    /// the whole fetch's time (`FETCH_CAP`; shorter in tests)
    cap: Duration,
    cache: Mutex<HashMap<String, (Instant, Answer)>>,
}

impl Cimd {
    /// `allowed_scopes`: what a third-party app may ever ask for. `allow_loopback`: local play and
    /// tests only, which lets `http://127.0.0.1:...` documents through.
    pub fn new(allowed_scopes: Vec<String>, allow_loopback: bool) -> Cimd {
        Cimd { allowed_scopes, allow_loopback, cap: FETCH_CAP, cache: Mutex::new(HashMap::new()) }
    }

    #[cfg(test)]
    fn with_cap(mut self, cap: Duration) -> Cimd {
        self.cap = cap;
        self
    }

    /// The scopes any third-party app may ask for.
    pub fn allowed_scopes(&self) -> &[String] {
        &self.allowed_scopes
    }

    /// Is `id` shaped like a client id this module fetches (an https URL)? Cheap: no I/O. Ids
    /// that aren't are looked up among the registered apps only.
    pub fn is_document_id(id: &str) -> bool {
        id.starts_with("https://") || id.starts_with("http://")
    }

    /// The document at `id`, from the cache or fetched. Err: why not, in our words.
    pub async fn resolve(&self, id: &str) -> Answer {
        if let Some(hit) = self.cached(id) {
            return hit;
        }
        let answer = self.fetch(id).await.map(Arc::new);
        self.remember(id, answer.clone());
        answer
    }

    /// Does a document read lately list a redirect URI on `origin`? (`on_origin` says whether a
    /// redirect URI is.) A browser app of that origin may then read the token endpoint's answers.
    /// Anyone can get an origin in here for five minutes by naming a document; that grants only
    /// reading an answer the caller already needs a code and its PKCE verifier for, sent without
    /// credentials.
    pub fn knows_redirect_origin(&self, origin: &str, on_origin: fn(&str, &str) -> bool) -> bool {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.values().any(|(at, a)| at.elapsed() < KEEP && a.as_ref().is_ok_and(|d| d.redirect_uris.iter().any(|r| on_origin(r, origin))))
    }

    /// The name a document read lately gave, without fetching.
    pub fn name_if_cached(&self, id: &str) -> Option<String> {
        self.cached(id)?.ok().map(|d| d.name.clone())
    }

    fn cached(&self, id: &str) -> Option<Answer> {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let (at, answer) = cache.get(id)?;
        let life = if answer.is_ok() { KEEP } else { KEEP_FAILED };
        (at.elapsed() < life).then(|| answer.clone())
    }

    fn remember(&self, id: &str, answer: Answer) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= CACHE_MOST && !cache.contains_key(id) {
            // forget the stale first, then the oldest
            cache.retain(|_, (at, a)| at.elapsed() < if a.is_ok() { KEEP } else { KEEP_FAILED });
            let oldest = cache.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone());
            if let (true, Some(oldest)) = (cache.len() >= CACHE_MOST, oldest) {
                cache.remove(&oldest);
            }
        }
        cache.insert(id.to_string(), (Instant::now(), answer));
    }

    async fn fetch(&self, id: &str) -> Result<ClientDocument, String> {
        let url = self.check_id(id)?;
        let host = url.host_str().ok_or("the client id has no host")?.to_string();
        let port = url.port_or_known_default().ok_or("the client id has no port")?;
        let bare = host.trim_start_matches('[').trim_end_matches(']').to_string();
        let started = Instant::now();
        let ips = match bare.parse::<std::net::IpAddr>() {
            Ok(ip) => vec![ip],
            Err(_) => {
                let found = tokio::time::timeout(self.cap, tokio::net::lookup_host((bare.as_str(), port)))
                    .await
                    .map_err(|_| "the app's address didn't resolve in time".to_string())?
                    .map_err(|_| "the app's address didn't resolve".to_string())?;
                found.map(|a| a.ip()).collect()
            }
        };
        let addrs = self.check_addrs(&ips, url.scheme(), port)?;
        let left = self.cap.checked_sub(started.elapsed()).filter(|d| !d.is_zero()).ok_or("the app took too long to answer")?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(left)
            .user_agent("vox-directory")
            // connect to the addresses just checked and no others
            .resolve_to_addrs(&host, &addrs)
            .build()
            .map_err(|_| "couldn't start a connection".to_string())?;
        let mut resp = client.get(url).header(reqwest::header::ACCEPT, "application/json").send().await.map_err(|e| {
            if e.is_timeout() { "the app took too long to answer" } else { "couldn't reach the app's metadata" }.to_string()
        })?;
        if resp.status().is_redirection() {
            return Err("the app's metadata moved; a client id's document is not followed to another address".into());
        }
        if resp.status() != reqwest::StatusCode::OK {
            return Err("the app's metadata address didn't answer 200".into());
        }
        let json = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap_or_default().trim().to_ascii_lowercase())
            .is_some_and(|t| t == "application/json" || t.ends_with("+json"));
        if !json {
            return Err("the app's metadata isn't JSON".into());
        }
        if resp.content_length().is_some_and(|n| n > DOCUMENT_MOST as u64) {
            return Err("the app's metadata is too big".into());
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| "the app's metadata didn't arrive".to_string())? {
            if body.len() + chunk.len() > DOCUMENT_MOST {
                return Err("the app's metadata is too big".into());
            }
            body.extend_from_slice(&chunk);
        }
        parse(id, &body, &self.allowed_scopes)
    }

    /// The URL `id` names, if it is one this server will fetch.
    fn check_id(&self, id: &str) -> Result<Url, String> {
        let bad = |why: &str| Err(format!("the client id isn't usable: {why}"));
        if id.len() > ID_MOST || id.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return bad("too long, or has spaces");
        }
        let Ok(url) = Url::parse(id) else { return bad("not a URL") };
        // the id is compared as written, so it must be written the way a URL normalises
        if url.as_str() != id {
            return bad("write it the way a URL is normalised");
        }
        let loopback_ok = self.allow_loopback && url.scheme() == "http";
        if url.scheme() != "https" && !loopback_ok {
            return bad("https only");
        }
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() || url.query().is_some() {
            return bad("no user name, query or fragment");
        }
        if url.host_str().is_none_or(str::is_empty) || url.path().len() < 2 {
            return bad("it needs a host and a path");
        }
        if url.path_segments().is_some_and(|mut s| s.any(|p| p == "." || p == ".." || p.is_empty())) {
            return bad("no empty, . or .. parts in the path");
        }
        Ok(url)
    }

    /// The addresses a fetch may go to: every one the name gave must be public (loopback too only
    /// under `allow_loopback`, over http).
    fn check_addrs(&self, ips: &[std::net::IpAddr], scheme: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
        if ips.is_empty() {
            return Err("the app's address has no address".into());
        }
        for ip in ips {
            let loopback = is_loopback(*ip);
            if loopback && !(self.allow_loopback && scheme == "http") || !loopback && forbidden(*ip) || scheme == "http" && !loopback {
                return Err("the app's address isn't one a client's metadata is fetched from".into());
            }
        }
        Ok(ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect())
    }
}

/// Characters with no look of their own that can reorder or hide the text around them (bidi
/// controls, zero-width marks, the byte-order mark): a name made with them could pass for another.
fn unseen(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}')
}

/// Checks a fetched document for the client at `id`. Err: what is wrong, in our words.
pub fn parse(id: &str, body: &[u8], allowed_scopes: &[String]) -> Result<ClientDocument, String> {
    let bad = |why: &str| Err(format!("the app's metadata isn't usable: {why}"));
    if body.len() > DOCUMENT_MOST {
        return bad("too big");
    }
    let Ok(Value::Object(doc)) = serde_json::from_slice::<Value>(body) else { return bad("not a JSON object") };
    if doc.get("client_id").and_then(Value::as_str) != Some(id) {
        return bad("its client_id isn't the address it was fetched from");
    }
    // every client is public, proving itself with PKCE alone
    if doc.keys().any(|k| k.starts_with("client_secret")) {
        return bad("it names a client secret");
    }
    if doc.get("token_endpoint_auth_method").is_some_and(|m| m.as_str() != Some("none")) {
        return bad("its token_endpoint_auth_method isn't none");
    }
    let strings = |key: &str| -> Result<Option<Vec<String>>, ()> {
        match doc.get(key) {
            None => Ok(None),
            Some(Value::Array(a)) => a.iter().map(|v| v.as_str().map(String::from).ok_or(())).collect::<Result<Vec<_>, _>>().map(Some),
            Some(_) => Err(()),
        }
    };
    let Ok(grants) = strings("grant_types") else { return bad("grant_types isn't a list of text") };
    if grants.is_some_and(|g| !g.iter().any(|x| x == "authorization_code") || !g.iter().all(|x| x == "authorization_code" || x == "refresh_token")) {
        return bad("grant_types may only be authorization_code and refresh_token");
    }
    let Ok(responses) = strings("response_types") else { return bad("response_types isn't a list of text") };
    if responses.is_some_and(|r| r != ["code"]) {
        return bad("response_types is code");
    }
    let name = doc.get("client_name").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if name.is_empty() || name.chars().count() > NAME_MOST || name.chars().any(|c| c.is_control() || unseen(c)) {
        return bad("it needs a client_name of up to 100 characters");
    }
    let Ok(Some(redirect_uris)) = strings("redirect_uris") else { return bad("it needs redirect_uris, a list of text") };
    if redirect_uris.is_empty() || redirect_uris.len() > REDIRECTS_MOST || !redirect_uris.iter().all(|r| crate::oauth::redirect_ok(r)) {
        return bad("redirect_uris are 1 to 10 https addresses (or http on loopback, or private-use schemes like app.example:/cb)");
    }
    let asked: Vec<&str> = doc.get("scope").and_then(Value::as_str).map(|s| s.split(' ').filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    let mut scopes: Vec<String> = Vec::new();
    for s in if asked.is_empty() { allowed_scopes.iter().map(String::as_str).collect() } else { asked } {
        if allowed_scopes.iter().any(|a| a == s) && !scopes.iter().any(|x| x == s) {
            scopes.push(s.to_string());
        }
    }
    if scopes.is_empty() {
        return bad("none of the scopes it asks for are offered to apps like it");
    }
    let client_uri = doc.get("client_uri").and_then(Value::as_str).filter(|u| crate::oauth::web_url(u) && u.len() <= 256).map(String::from);
    Ok(ClientDocument { client_id: id.to_string(), name: name.to_string(), redirect_uris, scopes, client_uri })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "https://app.example/client.json";

    fn allowed() -> Vec<String> {
        vec!["vox:profile".into()]
    }

    fn doc(extra: &str) -> String {
        format!(r#"{{"client_id":"{ID}","client_name":"Notes","redirect_uris":["https://app.example/cb"]{extra}}}"#)
    }

    #[test]
    fn a_good_document_reads() {
        let d = parse(ID, doc(r#","scope":"vox:profile vox:play","client_uri":"https://app.example/","logo_uri":"https://x/y.png""#).as_bytes(), &allowed()).unwrap();
        assert_eq!(d.name, "Notes");
        assert_eq!(d.redirect_uris, ["https://app.example/cb"]);
        assert_eq!(d.scopes, ["vox:profile"], "cut down to what apps like it may ask for");
        assert_eq!(d.client_uri.as_deref(), Some("https://app.example/"));
    }

    #[test]
    fn no_scope_means_what_is_offered() {
        let d = parse(ID, doc("").as_bytes(), &allowed()).unwrap();
        assert_eq!(d.scopes, ["vox:profile"]);
    }

    #[test]
    fn documents_that_are_not_good_are_refused() {
        let cases = [
            ("a client_id that isn't the address", doc("").replace(ID, "https://evil.example/client.json")),
            ("a client secret", doc(r#","client_secret":"x""#)),
            ("a secret auth method", doc(r#","token_endpoint_auth_method":"client_secret_basic""#)),
            ("an implicit grant", doc(r#","grant_types":["implicit"]"#)),
            ("a password grant beside code", doc(r#","grant_types":["authorization_code","password"]"#)),
            ("a token response type", doc(r#","response_types":["token"]"#)),
            ("no name", doc("").replace("\"client_name\":\"Notes\",", "")),
            ("a name with a control character", doc("").replace("Notes", "No\\u0007tes")),
            ("a name that reorders its text", doc("").replace("Notes", "No\\u202Etes")),
            ("an http redirect", doc("").replace("https://app.example/cb", "http://app.example/cb")),
            ("a javascript redirect", doc("").replace("https://app.example/cb", "javascript:alert(1)")),
            ("no redirects", doc("").replace("[\"https://app.example/cb\"]", "[]")),
            ("redirects that aren't a list", doc("").replace("[\"https://app.example/cb\"]", "\"https://app.example/cb\"")),
            ("scopes it can't have", doc(r#","scope":"admin""#)),
            ("a list", "[1]".to_string()),
            ("not json", "nope".to_string()),
        ];
        for (what, body) in cases {
            assert!(parse(ID, body.as_bytes(), &allowed()).is_err(), "should refuse {what}");
        }
        assert!(parse(ID, &vec![b' '; DOCUMENT_MOST + 1], &allowed()).is_err(), "too big");
    }

    #[test]
    fn errors_never_repeat_the_documents_text() {
        let e = parse(ID, doc(r#","client_secret":"hunter2""#).as_bytes(), &allowed()).unwrap_err();
        assert!(!e.contains("hunter2"));
        let e = parse(ID, doc("").replace("Notes", "x\\u0007").as_bytes(), &allowed()).unwrap_err();
        assert!(!e.contains('x'));
    }

    #[test]
    fn client_ids_that_are_not_fetched() {
        let c = Cimd::new(allowed(), false);
        assert!(c.check_id(ID).is_ok());
        for id in [
            "http://app.example/client.json",
            "https://app.example/",
            "https://app.example",
            "https://user@app.example/client.json",
            "https://app.example/client.json#frag",
            "https://app.example/client.json?x=1",
            "https://app.example/a/../client.json",
            "https://app.example/a//client.json",
            "https://app.example/a b",
            "ftp://app.example/client.json",
            "app.example",
            "https://APP.example/client.json",
        ] {
            assert!(c.check_id(id).is_err(), "{id}");
        }
        assert!(c.check_id(&format!("https://app.example/{}", "a".repeat(300))).is_err(), "too long");
        // http to loopback only when local play says so
        assert!(c.check_id("http://127.0.0.1:8080/client.json").is_err());
        assert!(Cimd::new(allowed(), true).check_id("http://127.0.0.1:8080/client.json").is_ok());
    }

    #[test]
    fn inward_addresses_are_refused_after_dns() {
        let c = Cimd::new(allowed(), false);
        for ip in ["127.0.0.1", "10.0.0.5", "192.168.1.1", "169.254.169.254", "::1", "fd00::1", "::ffff:10.0.0.1", "100.64.1.1"] {
            assert!(c.check_addrs(&[ip.parse().unwrap()], "https", 443).is_err(), "{ip}");
        }
        // one inward address among public ones refuses the lot (a name may not be half inside)
        assert!(c.check_addrs(&["8.8.8.8".parse().unwrap(), "10.0.0.1".parse().unwrap()], "https", 443).is_err());
        assert!(c.check_addrs(&["8.8.8.8".parse().unwrap()], "https", 443).is_ok());
        assert!(c.check_addrs(&[], "https", 443).is_err());
        // loopback only over http and with local play on
        let local = Cimd::new(allowed(), true);
        assert!(local.check_addrs(&["127.0.0.1".parse().unwrap()], "http", 80).is_ok());
        assert!(local.check_addrs(&["127.0.0.1".parse().unwrap()], "https", 443).is_err());
        assert!(local.check_addrs(&["10.0.0.1".parse().unwrap()], "http", 80).is_err());
        assert!(local.check_addrs(&["8.8.8.8".parse().unwrap()], "http", 80).is_err(), "plain http only ever to loopback");
    }

    #[test]
    fn the_cache_is_bounded_and_remembers_failures() {
        let c = Cimd::new(allowed(), false);
        for i in 0..(CACHE_MOST + 20) {
            c.remember(&format!("https://app.example/{i}"), Err("no".into()));
        }
        assert!(c.cache.lock().unwrap().len() <= CACHE_MOST);
        let last = format!("https://app.example/{}", CACHE_MOST + 19);
        assert!(matches!(c.cached(&last), Some(Err(_))));
        assert!(c.cached("https://app.example/other").is_none());
    }

    use axum::{Router, http::{StatusCode, header}, response::IntoResponse, routing::get};

    /// A metadata server on loopback: `/ok`, `/text`, `/big`, `/moved`, `/gone`, `/slow`.
    async fn serve() -> String {
        let app = Router::new()
            .route("/text", get(|| async { ([(header::CONTENT_TYPE, "text/plain")], "{}") }))
            .route("/big", get(|| async { ([(header::CONTENT_TYPE, "application/json")], "x".repeat(DOCUMENT_MOST + 1)) }))
            .route("/moved", get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/ok")]).into_response() }))
            .route("/gone", get(|| async { StatusCode::NOT_FOUND }))
            .route("/slow", get(|| async {
                tokio::time::sleep(Duration::from_secs(3)).await;
                ([(header::CONTENT_TYPE, "application/json")], "{}")
            }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        // the ok route answers a document naming its own address, so serve it by hand
        let base = format!("http://{addr}");
        let doc = format!(r#"{{"client_id":"{base}/ok","client_name":"Local app","redirect_uris":["https://app.example/cb"],"scope":"vox:profile"}}"#);
        let app = app.route("/ok", get(move || {
            let doc = doc.clone();
            async move { ([(header::CONTENT_TYPE, "application/json; charset=utf-8")], doc) }
        }));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    #[tokio::test]
    async fn a_document_is_fetched_cached_and_checked() {
        let base = serve().await;
        let c = Cimd::new(allowed(), true);
        let d = c.resolve(&format!("{base}/ok")).await.unwrap();
        assert_eq!(d.name, "Local app");
        assert_eq!(d.scopes, ["vox:profile"]);
        // cached: the same answer without asking again
        assert!(Arc::ptr_eq(&d, &c.resolve(&format!("{base}/ok")).await.unwrap()));
    }

    #[tokio::test]
    async fn bad_answers_are_refused() {
        let base = serve().await;
        let c = Cimd::new(allowed(), true).with_cap(Duration::from_secs(1));
        for path in ["text", "big", "moved", "gone", "slow", "missing"] {
            let e = c.resolve(&format!("{base}/{path}")).await.unwrap_err();
            assert!(!e.is_empty(), "{path}");
        }
        // a document at the wrong id: /text isn't JSON, and the id must equal the address
        assert!(c.resolve(&format!("{base}/moved")).await.unwrap_err().contains("moved"));
    }

    #[tokio::test]
    async fn loopback_is_refused_unless_local_play_allows_it() {
        let base = serve().await;
        let e = Cimd::new(allowed(), false).resolve(&format!("{base}/ok")).await.unwrap_err();
        assert!(e.contains("https only"), "{e}");
        // https to a loopback address: refused after the address check, never connected to
        let e = Cimd::new(allowed(), true).resolve(&format!("https{}/ok", &base["http".len()..])).await.unwrap_err();
        assert!(e.contains("isn't one a client's metadata is fetched from"), "{e}");
        // a name that resolves to loopback is refused too
        let port = base.rsplit(':').next().unwrap();
        let e = Cimd::new(allowed(), false).resolve(&format!("https://localhost:{port}/ok")).await.unwrap_err();
        assert!(e.contains("isn't one a client's metadata is fetched from") || e.contains("resolve"), "{e}");
    }
}
