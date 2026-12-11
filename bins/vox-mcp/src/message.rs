//! The shape of one JSON-RPC message, checked as it is read: everything the endpoint is sent
//! comes from the network, so nothing past this module sees a body that is too deep, has members
//! JSON-RPC doesn't name, names one twice, or carries an id or method no client of ours sends.
//!
//! The body's length is capped before this (`rpc::BODY_MOST`); a tool's own arguments are
//! checked after it (`tools`).

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::error::Category;
use serde_json::{Map, Value};

/// The longest id taken when it is a string (a UUID is 36 characters). It is sent back in the
/// answer, so it is kept short.
pub(crate) const ID_MOST: usize = 128;
/// The longest method name taken (MCP's longest is under 40 characters).
pub(crate) const METHOD_MOST: usize = 64;
/// How deep `params` may nest, itself included. The requests this server answers need four.
pub(crate) const DEPTH_MOST: usize = 16;

/// What a body turned out to be.
#[derive(Debug, PartialEq)]
pub(crate) enum Message {
    /// A request: answer it.
    Request { id: Value, method: String, params: Map<String, Value> },
    /// A notification: nothing is kept between requests, so there is nothing to do.
    Notification,
}

/// Which JSON-RPC error a refused body gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Not JSON.
    Parse,
    /// JSON, but not a request or notification this server takes.
    Request,
    /// A request whose `params` aren't right.
    Params,
}

/// A refused body: why, and the id to answer with (null unless the request's own id was read
/// and is one this server would echo).
#[derive(Debug, PartialEq)]
pub(crate) struct Bad {
    pub(crate) kind: Kind,
    pub(crate) id: Value,
    pub(crate) why: &'static str,
}

fn bad(kind: Kind, id: Value, why: &'static str) -> Bad {
    Bad { kind, id, why }
}

/// The members of a message, each as it was sent, read from a JSON object only.
#[derive(Default)]
struct Raw {
    jsonrpc: Option<Value>,
    id: Option<Value>,
    method: Option<Value>,
    params: Option<Value>,
    /// It has `result` or `error`: a response.
    response: bool,
    /// It has a member JSON-RPC doesn't name.
    unknown: bool,
    /// It names a member twice.
    twice: bool,
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Raw, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = Raw;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("one JSON-RPC message (an object)")
            }

            // only `visit_map`: an array (a batch, or a struct written as a list) is refused
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Raw, A::Error> {
                let mut raw = Raw::default();
                while let Some(key) = map.next_key::<String>()? {
                    let slot = match key.as_str() {
                        "jsonrpc" => &mut raw.jsonrpc,
                        "id" => &mut raw.id,
                        "method" => &mut raw.method,
                        "params" => &mut raw.params,
                        "result" | "error" => {
                            raw.response = true;
                            map.next_value::<IgnoredAny>()?;
                            continue;
                        }
                        _ => {
                            raw.unknown = true;
                            map.next_value::<IgnoredAny>()?;
                            continue;
                        }
                    };
                    if slot.is_some() {
                        raw.twice = true;
                        map.next_value::<IgnoredAny>()?;
                    } else {
                        *slot = Some(map.next_value::<Value>()?);
                    }
                }
                Ok(raw)
            }
        }
        d.deserialize_map(Members)
    }
}

/// Whether `v` nests deeper than `left` levels of arrays and objects.
fn deeper(v: &Value, left: usize) -> bool {
    match v {
        Value::Array(a) => left == 0 || a.iter().any(|x| deeper(x, left - 1)),
        Value::Object(o) => left == 0 || o.values().any(|x| deeper(x, left - 1)),
        _ => false,
    }
}

/// Whether an id is one this server takes, and so echoes: an integer, or a short string.
fn id_ok(id: &Value) -> bool {
    match id {
        Value::String(s) => s.len() <= ID_MOST,
        n => n.is_i64() || n.is_u64(),
    }
}

/// Reads one message from a request's body.
pub(crate) fn read(body: &[u8]) -> Result<Message, Bad> {
    let raw: Raw = serde_json::from_slice(body).map_err(|e| match e.classify() {
        // well-formed JSON of another shape: an array (a batch), a string, a number
        Category::Data => bad(Kind::Request, Value::Null, "send one JSON-RPC message (no batches)"),
        _ => bad(Kind::Parse, Value::Null, "the body isn't JSON"),
    })?;
    if raw.unknown || raw.twice {
        return Err(bad(Kind::Request, Value::Null, "a JSON-RPC message has jsonrpc, id, method and params, each once"));
    }
    // the id is echoed only once it is known to be one of ours
    let echo = || raw.id.clone().filter(id_ok).unwrap_or(Value::Null);
    if raw.jsonrpc.as_ref().and_then(Value::as_str) != Some("2.0") {
        return Err(bad(Kind::Request, echo(), "jsonrpc is \"2.0\""));
    }
    let method = match raw.method {
        // a response: this server sends no requests, so there's nothing it could answer
        _ if raw.response => return Err(bad(Kind::Request, Value::Null, "send a request or a notification")),
        Some(Value::String(m)) if !m.is_empty() && m.len() <= METHOD_MOST => m,
        Some(Value::String(_)) => return Err(bad(Kind::Request, echo(), "the method is a name of at most 64 characters")),
        _ => return Err(bad(Kind::Request, Value::Null, "send a request or a notification")),
    };
    let Some(id) = raw.id else {
        return Ok(Message::Notification);
    };
    if !id_ok(&id) {
        return Err(bad(Kind::Request, Value::Null, "the id is an integer or a string of at most 128 characters"));
    }
    let params = match raw.params {
        None => Map::new(),
        Some(Value::Object(p)) => p,
        Some(_) => return Err(bad(Kind::Params, id, "params is an object")),
    };
    // `params` itself is the first level
    if params.values().any(|v| deeper(v, DEPTH_MOST - 1)) {
        return Err(bad(Kind::Params, id, "params is nested too deeply"));
    }
    if params.get("_meta").is_some_and(|m| !m.is_object()) {
        return Err(bad(Kind::Params, id, "_meta is an object"));
    }
    Ok(Message::Request { id, method, params })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn refused(body: &str) -> (Kind, Value) {
        let b = read(body.as_bytes()).expect_err(body);
        (b.kind, b.id)
    }

    #[test]
    fn requests_and_notifications_are_read() {
        let got = read(br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"whoami","_meta":{"a":{"b":1}}}}"#).unwrap();
        let Message::Request { id, method, params } = got else { panic!("a request") };
        assert_eq!((id, method.as_str()), (json!(7), "tools/call"));
        assert_eq!(params["name"], "whoami");
        // no params is the same as none given
        assert_eq!(
            read(br#"{"jsonrpc":"2.0","id":"a-1","method":"ping"}"#),
            Ok(Message::Request { id: json!("a-1"), method: "ping".into(), params: Map::new() })
        );
        assert_eq!(read(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), Ok(Message::Notification));
        assert_eq!(read(b" {\"jsonrpc\":\"2.0\",\"method\":\"x\",\"params\":{}}\n"), Ok(Message::Notification));
    }

    #[test]
    fn what_is_not_json_is_a_parse_error() {
        for body in ["", "{nope", "{\"jsonrpc\":\"2.0\"", "{\"jsonrpc\":\"2.0\",}", "{} {}", "\u{feff}{}"] {
            assert_eq!(refused(body), (Kind::Parse, Value::Null), "{body:?}");
        }
        assert_eq!(read(&[0xff, 0xfe, b'{', b'}']).unwrap_err().kind, Kind::Parse);
        // deeper than the reader goes: refused while reading, before anything is built from it
        let deep = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"ping","params":{}{}}}"#, "[".repeat(5000), "]".repeat(5000));
        assert_eq!(refused(&deep).0, Kind::Parse);
    }

    #[test]
    fn other_shapes_are_refused() {
        // batches, and JSON that isn't an object; a struct written as a list isn't taken either
        for body in [r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#, r#"["2.0",1,"ping",{}]"#, "[]", "null", "7", "\"ping\"", "true"] {
            assert_eq!(refused(body), (Kind::Request, Value::Null), "{body}");
        }
        // responses
        for body in [r#"{"jsonrpc":"2.0","id":1,"result":{}}"#, r#"{"jsonrpc":"2.0","id":1,"error":{"code":1,"message":"x"}}"#, r#"{"jsonrpc":"2.0","id":1,"method":"ping","result":{}}"#] {
            assert_eq!(refused(body), (Kind::Request, Value::Null), "{body}");
        }
        // no method, or one that isn't a short name
        assert_eq!(refused(r#"{"jsonrpc":"2.0","id":1}"#).0, Kind::Request);
        assert_eq!(refused(r#"{"jsonrpc":"2.0","id":1,"method":7}"#).0, Kind::Request);
        assert_eq!(refused(r#"{"jsonrpc":"2.0","id":1,"method":""}"#).0, Kind::Request);
        let long = json!({"jsonrpc": "2.0", "id": 1, "method": "m".repeat(METHOD_MOST + 1)}).to_string();
        assert_eq!(refused(&long), (Kind::Request, json!(1)));
        let most = json!({"jsonrpc": "2.0", "id": 1, "method": "m".repeat(METHOD_MOST)}).to_string();
        assert!(read(most.as_bytes()).is_ok());
        // the version, with the id sent back when it is one of ours
        assert_eq!(refused(r#"{"jsonrpc":"1.0","id":4,"method":"ping"}"#), (Kind::Request, json!(4)));
        assert_eq!(refused(r#"{"id":"a","method":"ping"}"#), (Kind::Request, json!("a")));
        assert_eq!(refused(r#"{"jsonrpc":2.0,"id":{"a":[1]},"method":"ping"}"#), (Kind::Request, Value::Null));
    }

    #[test]
    fn unknown_and_repeated_members_are_refused() {
        for body in [
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","extra":1}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","Method":"tools/call"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/call"}"#,
            r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{},"params":{"name":"whoami"}}"#,
            r#"{"jsonrpc":"1.0","jsonrpc":"2.0","id":1,"method":"ping"}"#,
        ] {
            assert_eq!(refused(body), (Kind::Request, Value::Null), "{body}");
        }
    }

    #[test]
    fn ids_are_integers_or_short_strings() {
        for id in [json!(null), json!(1.5), json!(true), json!([1]), json!({"a": 1}), json!("i".repeat(ID_MOST + 1))] {
            let body = json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string();
            assert_eq!(refused(&body), (Kind::Request, Value::Null), "{body}");
        }
        for id in [json!(0), json!(-3), json!(u64::MAX), json!(""), json!("i".repeat(ID_MOST))] {
            let body = json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string();
            assert!(read(body.as_bytes()).is_ok(), "{body}");
        }
    }

    #[test]
    fn params_are_a_shallow_object() {
        for params in [json!([1, 2]), json!("x"), json!(3), json!(null)] {
            let body = json!({"jsonrpc": "2.0", "id": 9, "method": "ping", "params": params}).to_string();
            assert_eq!(refused(&body), (Kind::Params, json!(9)), "{body}");
        }
        assert_eq!(refused(r#"{"jsonrpc":"2.0","id":9,"method":"ping","params":{"_meta":"x"}}"#), (Kind::Params, json!(9)));
        assert_eq!(refused(r#"{"jsonrpc":"2.0","id":9,"method":"ping","params":{"_meta":[]}}"#), (Kind::Params, json!(9)));
        // `params` is level one: DEPTH_MOST levels pass, one more doesn't
        let nested = |levels: usize| {
            let inner = format!("{}{}", "[".repeat(levels - 1), "]".repeat(levels - 1));
            format!(r#"{{"jsonrpc":"2.0","id":9,"method":"ping","params":{{"a":{inner}}}}}"#)
        };
        assert!(read(nested(DEPTH_MOST).as_bytes()).is_ok());
        assert_eq!(refused(&nested(DEPTH_MOST + 1)), (Kind::Params, json!(9)));
        let objects = format!(r#"{{"jsonrpc":"2.0","id":9,"method":"ping","params":{}1{}}}"#, r#"{"a":"#.repeat(DEPTH_MOST + 1), "}".repeat(DEPTH_MOST + 1));
        assert_eq!(refused(&objects), (Kind::Params, json!(9)));
    }
}
