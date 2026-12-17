//! The vox MCP server (ADR 0015 section 6, ADR 0017; task C7): lets a person's own AI (Claude,
//! ChatGPT, any MCP client) read their vox account, workspaces and the listings they may see.
//!
//! It is a resource server, not part of the directory. A client signs the person in with
//! vox.directory's OAuth 2.1 server (authorization code with PKCE, `resource` set to this server's
//! URL) and sends the access token on every request. This server:
//!
//! - publishes its RFC 9728 metadata at `/.well-known/oauth-protected-resource` (and the same with
//!   its endpoint's path after it), naming the directory as its authorization server;
//! - answers a request without a token, or with one it can't accept, with 401 and a
//!   `WWW-Authenticate: Bearer resource_metadata=...` challenge, and a tool call whose scope the
//!   token lacks with 403 `error="insufficient_scope"` naming the scope (`auth`);
//! - checks each token itself with `vox-oauth` (signature, issuer, audience: this server alone,
//!   expiry) against the directory's JWKS;
//! - never passes a token on: everything it shows comes from the directory's reads for APIs
//!   (`/api/oauth/reads/*`, `vox-directory/src/oauth/reads.rs`), which take this server's own
//!   secret and send the token back only to the server that issued it, where its sign-in is checked
//!   again (signed out on `/apps` means refused at once, not in ten minutes).
//!
//! It speaks MCP over Streamable HTTP, JSON answers only (no event streams), with no sessions:
//! the 2026-07-28 revision (`server/discover`, the version in every request's `_meta`) and, for
//! clients from before it, the older `initialize` handshake (2025-03-26 to 2025-11-25) on the
//! same endpoint (`rpc`). The tools (`tools`): who am I, my workspaces, browse listings, and the
//! person's own support bundles: list, read analysed, delete (`bundles`). Sessions come with C4; creation tools (C7b) later.

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::routing::get;

mod auth;
mod bundles;
mod message;
mod rpc;
mod tools;

/// The revision this server is built to, and the older ones it still answers.
pub const PROTOCOL: &str = "2026-07-28";
pub const LEGACY_PROTOCOLS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

/// How the server is set up.
#[derive(Debug, Clone)]
pub struct Config {
    /// This server's resource URL, exactly as the directory lists it (`--oauth-resource`): the
    /// `aud` of its tokens, and the endpoint's path (e.g. `https://vox.directory/mcp`).
    pub resource: String,
    /// The directory's issuer (e.g. `https://vox.directory`).
    pub issuer: String,
    /// Where this server reaches the directory (e.g. `http://127.0.0.1:7700` in the container);
    /// the issuer when it is the same. Tokens go there and nowhere else.
    pub directory: String,
    /// Where the support bundles are served (the Worker, e.g. `https://vox.directory`); the issuer
    /// when it is the same. Only a one-use grant goes there, never a token.
    pub bundles: String,
    /// This server's own secret, whose SHA-256 the directory lists for its resource
    /// (`VOX_OAUTH_INTROSPECT`). Never logged.
    pub secret: String,
    /// Web pages allowed to call it (their `Origin`); a request from any other page is refused.
    /// Requests without an `Origin` (clients that aren't browsers) are not affected.
    pub origins: Vec<String>,
}

/// The server: cheap to clone.
#[derive(Clone)]
pub struct Mcp(Arc<Inner>);

struct Inner {
    cfg: Config,
    /// The endpoint's path, from the resource URL.
    path: String,
    /// Where the metadata is, for challenges.
    metadata: String,
    checker: vox_oauth::Checker,
    http: reqwest::Client,
    keys: tokio::sync::RwLock<Keys>,
}

#[derive(Default)]
struct Keys {
    jwks: vox_oauth::Jwks,
    fetched: Option<Instant>,
}

/// An http(s) URL with no fragment, query or credentials: https, or http to this machine.
fn check_url(what: &str, s: &str) -> Result<url::Url, String> {
    let u = url::Url::parse(s).map_err(|_| format!("{what} isn't a URL"))?;
    let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let scheme_ok = u.scheme() == "https" || (u.scheme() == "http" && local);
    if !scheme_ok || u.fragment().is_some() || u.query().is_some() || !u.username().is_empty() || u.password().is_some() || u.host_str().is_none() {
        return Err(format!("{what} must be an https URL (http only to this machine) with no query, fragment or credentials"));
    }
    Ok(u)
}

impl Mcp {
    /// Checks the settings; errors never echo the secret.
    pub fn new(cfg: Config) -> Result<Mcp, String> {
        let resource = check_url("the resource", &cfg.resource)?;
        check_url("the issuer", &cfg.issuer)?;
        check_url("the directory", &cfg.directory)?;
        check_url("the bundle store", &cfg.bundles)?;
        if cfg.secret.len() < 32 {
            return Err("the secret must be at least 32 characters".into());
        }
        let path = match resource.path() {
            "" => "/".to_string(),
            p => p.to_string(),
        };
        if path == "/" || path.starts_with("/.well-known/") {
            return Err("the resource URL needs a path for the endpoint, such as /mcp".into());
        }
        let origin = resource.origin().ascii_serialization();
        let metadata = format!("{origin}/.well-known/oauth-protected-resource{path}");
        let checker = vox_oauth::Checker::new(cfg.issuer.trim_end_matches('/'), cfg.resource.clone());
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("can't make an HTTP client: {e}"))?;
        Ok(Mcp(Arc::new(Inner { cfg, path, metadata, checker, http, keys: Default::default() })))
    }

    /// The routes: the endpoint (POST; GET and DELETE answer 405) and the metadata.
    pub fn router(&self) -> Router {
        let path = self.0.path.clone();
        Router::new()
            .route(&path, axum::routing::post(rpc::post).get(rpc::refuse_method).delete(rpc::refuse_method))
            .route("/.well-known/oauth-protected-resource", get(auth::metadata))
            .route(&format!("/.well-known/oauth-protected-resource{path}"), get(auth::metadata))
            .layer(axum::extract::DefaultBodyLimit::max(rpc::BODY_MOST))
            .with_state(self.clone())
    }

    /// The bundle store's base URL, without a trailing slash.
    fn bundles(&self) -> &str {
        self.0.cfg.bundles.trim_end_matches('/')
    }

    /// The directory's base URL, without a trailing slash.
    fn directory(&self) -> &str {
        self.0.cfg.directory.trim_end_matches('/')
    }
}
