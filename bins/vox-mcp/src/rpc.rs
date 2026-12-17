//! MCP over Streamable HTTP: one endpoint that takes a JSON-RPC message by POST and answers in
//! JSON, with no sessions and no event streams.
//!
//! Two eras share it. A request whose `params._meta` names its protocol version is the
//! 2026-07-28 revision's: the `MCP-Protocol-Version`, `Mcp-Method` and (for `tools/call`)
//! `Mcp-Name` headers must agree with the body, and every result says `resultType`. A request
//! without it is from an older client, which starts with `initialize` and is told the version it
//! asked for when this server knows it; no session id is minted, since nothing is kept between
//! requests.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use crate::message::{self, Kind, Message};
use crate::tools::{self, Fail};
use crate::{LEGACY_PROTOCOLS, Mcp, PROTOCOL, auth};

/// The longest request read: the router refuses a longer one (`Mcp::router`), and so does `post`.
pub(crate) const BODY_MOST: usize = 64 * 1024;

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";
/// How long a client may keep the tool list (an hour; it changes only with a release).
const LIST_TTL_MS: u64 = 3_600_000;

// JSON-RPC's codes, and the 2026-07-28 revision's
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;

const INSTRUCTIONS: &str = "Reads the signed-in person's vox account, the workspaces they belong to, and the vox listings (worlds, packs, structures) they may see, and the support bundles (crash and performance reports) they sent while signed in: list, read analysed, delete. Only delete_support_bundle changes anything.";

fn server_info() -> Value {
    json!({ "name": "vox-mcp", "title": "Vox", "version": env!("CARGO_PKG_VERSION") })
}

fn supported() -> Vec<&'static str> {
    std::iter::once(PROTOCOL).chain(LEGACY_PROTOCOLS.iter().copied()).collect()
}

fn reply(status: StatusCode, v: Value) -> Response {
    (status, [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], Json(v)).into_response()
}

fn error(status: StatusCode, id: &Value, code: i64, message: &str, data: Option<Value>) -> Response {
    let mut e = json!({ "code": code, "message": message });
    if let Some(d) = data {
        e["data"] = d;
    }
    reply(status, json!({ "jsonrpc": "2.0", "id": id, "error": e }))
}

/// `GET` and `DELETE` on the endpoint: there is no stream to open and no session to end.
pub(crate) async fn refuse_method() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, HeaderValue::from_static("POST"))]).into_response()
}

fn header<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| v.to_str().ok())
}

/// Whether a `Content-Type` is JSON's (parameters such as a charset aside).
fn is_json(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|c| c.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/json"))
}

/// `POST` on the endpoint: one JSON-RPC message, its shape checked by `message::read` before
/// anything acts on it.
pub(crate) async fn post(State(m): State<Mcp>, h: HeaderMap, body: Bytes) -> Response {
    // a web page may call only if the operators allowed it (DNS rebinding, ADR 0015)
    if let Some(origin) = h.get(header::ORIGIN)
        && !m.0.cfg.origins.iter().any(|o| origin.as_bytes() == o.as_bytes())
    {
        return error(StatusCode::FORBIDDEN, &Value::Null, INVALID_REQUEST, "requests from this page aren't allowed", None);
    }
    let (token, claims) = match auth::check(&m, &h).await {
        Ok(t) => t,
        Err(r) => return *r,
    };
    if let Some(accept) = header(&h, "accept")
        && !(accept.contains("application/json") || accept.contains("*/*"))
    {
        return error(StatusCode::NOT_ACCEPTABLE, &Value::Null, INVALID_REQUEST, "this server answers in application/json", None);
    }
    // a body in another format is not read as JSON (and a page's form can't post here)
    if !is_json(header(&h, "content-type")) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, &Value::Null, INVALID_REQUEST, "send the message as application/json", None);
    }
    // the router's limit stops a longer body before this; checked here too, beside the reader
    if body.len() > BODY_MOST {
        return error(StatusCode::PAYLOAD_TOO_LARGE, &Value::Null, INVALID_REQUEST, "the message is too long", None);
    }
    let (id, method, params) = match message::read(&body) {
        Ok(Message::Request { id, method, params }) => (id, method, params),
        // notifications (initialized, cancelled): nothing is kept, so nothing to do
        Ok(Message::Notification) => return StatusCode::ACCEPTED.into_response(),
        Err(bad) => {
            let (status, code) = match bad.kind {
                Kind::Parse => (StatusCode::BAD_REQUEST, PARSE_ERROR),
                Kind::Request => (StatusCode::BAD_REQUEST, INVALID_REQUEST),
                Kind::Params => (StatusCode::OK, INVALID_PARAMS),
            };
            return error(status, &bad.id, code, bad.why, None);
        }
    };
    let (method, params) = (method.as_str(), &params);

    let said_version = params.get("_meta").and_then(|m| m.get(META_VERSION));
    let modern = said_version.is_some();
    if modern {
        let asked = said_version.and_then(Value::as_str).unwrap_or_default();
        if header(&h, "mcp-protocol-version") != Some(asked) {
            return error(StatusCode::BAD_REQUEST, &id, HEADER_MISMATCH, "MCP-Protocol-Version must match the request's protocol version", None);
        }
        if asked != PROTOCOL {
            return error(StatusCode::BAD_REQUEST, &id, UNSUPPORTED_VERSION, "Unsupported protocol version", Some(json!({ "supported": supported(), "requested": asked })));
        }
        if header(&h, "mcp-method") != Some(method) {
            return error(StatusCode::BAD_REQUEST, &id, HEADER_MISMATCH, "Mcp-Method must match the request's method", None);
        }
        if method == "tools/call" && header(&h, "mcp-name") != params.get("name").and_then(Value::as_str) {
            return error(StatusCode::BAD_REQUEST, &id, HEADER_MISMATCH, "Mcp-Name must match the tool's name", None);
        }
    } else if method != "initialize"
        && let Some(v) = header(&h, "mcp-protocol-version")
        && !LEGACY_PROTOCOLS.contains(&v)
    {
        return error(StatusCode::BAD_REQUEST, &id, UNSUPPORTED_VERSION, "Unsupported protocol version", Some(json!({ "supported": supported(), "requested": v })));
    }

    let result = match (method, modern) {
        ("initialize", false) => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            let version = if LEGACY_PROTOCOLS.contains(&asked) { asked } else { LEGACY_PROTOCOLS[0] };
            Ok(json!({ "protocolVersion": version, "capabilities": { "tools": { "listChanged": false } }, "serverInfo": server_info(), "instructions": INSTRUCTIONS }))
        }
        ("server/discover", true) => Ok(json!({
            "supportedVersions": [PROTOCOL],
            "capabilities": { "tools": { "listChanged": false } },
            "instructions": INSTRUCTIONS,
            "ttlMs": LIST_TTL_MS,
            "cacheScope": "public",
        })),
        ("ping", _) => Ok(json!({})),
        ("tools/list", _) => {
            let mut r = json!({ "tools": tools::list() });
            if modern {
                r["ttlMs"] = json!(LIST_TTL_MS);
                r["cacheScope"] = json!("public");
            }
            Ok(r)
        }
        ("tools/call", _) => call(&m, &id, &token, &claims, params).await.map_err(|r| *r),
        _ => Err(error(StatusCode::OK, &id, METHOD_NOT_FOUND, "no such method", None)),
    };
    match result {
        Ok(mut r) => {
            if modern {
                r["resultType"] = json!("complete");
                r["_meta"] = json!({ META_SERVER: server_info() });
            }
            reply(StatusCode::OK, json!({ "jsonrpc": "2.0", "id": id, "result": r }))
        }
        Err(response) => response,
    }
}

/// `tools/call`: a tool's result, or the answer to send instead (an error or a challenge).
async fn call(m: &Mcp, id: &Value, token: &str, claims: &vox_oauth::Claims, params: &Map<String, Value>) -> Result<Value, Box<Response>> {
    let Some(t) = params.get("name").and_then(Value::as_str).and_then(tools::find) else {
        return Err(Box::new(error(StatusCode::OK, id, INVALID_PARAMS, "no such tool", None)));
    };
    let empty = Map::new();
    let args = match params.get("arguments") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(a)) => a,
        Some(_) => return Err(Box::new(error(StatusCode::OK, id, INVALID_PARAMS, "arguments is an object", None))),
    };
    // the scopes the token has (of this server's) and the one this tool needs, asked for at once,
    // so a client that swaps its token for the challenge's scope keeps what it could already do
    let more = |need: &str| -> String {
        let mut s: Vec<&str> = tools::SCOPES.iter().copied().filter(|s| claims.has_scope(s)).collect();
        if !s.contains(&need) {
            s.push(need);
        }
        s.join(" ")
    };
    if !claims.has_scope(t.scope) {
        return Err(Box::new(auth::challenge(m, StatusCode::FORBIDDEN, Some("insufficient_scope"), &more(t.scope))));
    }
    match tools::call(m, t, token, args).await {
        Ok(v) => Ok(json!({ "content": [{ "type": "text", "text": v.to_string() }], "structuredContent": v, "isError": false })),
        Err(Fail::Arguments(why) | Fail::Said(why)) => Ok(json!({ "content": [{ "type": "text", "text": why }], "isError": true })),
        Err(Fail::Token) => Err(Box::new(auth::challenge(m, StatusCode::UNAUTHORIZED, Some("invalid_token"), &tools::SCOPES.join(" ")))),
        Err(Fail::Scope(s)) => Err(Box::new(auth::challenge(m, StatusCode::FORBIDDEN, Some("insufficient_scope"), &more(&s)))),
    }
}
