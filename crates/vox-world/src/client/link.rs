//! The link to a world server: addresses (portals, proxies), and how the desktop dials one
//! (the connection itself is vox-link's; the browser's is in `web_link`).

use super::*;

/// `ws://host:port` as given, or with `/ws` added; `http(s)://` becomes `ws(s)://`.
/// A portal's address: `:7781` is the world on port 7781 of the same host as `current`, or,
/// behind a proxy that puts worlds at `/w/<name>/ws` (as vox.fail does, by port or by a named
/// world such as an atlas tile), the same host's `/w/7781/ws`. `/some/path` is a path on the same
/// host. Anything else is a full address.
pub fn portal_url(current: Option<&str>, target: &str) -> String {
    let t = target.trim();
    let cur = current.unwrap_or("ws://127.0.0.1:7780/ws");
    let (scheme, rest) = cur.split_once("://").unwrap_or(("ws", cur));
    let (hostport, path) = rest.split_once('/').unwrap_or((rest, ""));
    if t.starts_with('/') {
        return format!("{scheme}://{hostport}{t}");
    }
    let Some(port) = t.strip_prefix(':') else { return t.to_string() };
    // worlds behind a proxy, by name or port in the path: the same kind of path leads on
    if path.strip_prefix("w/").and_then(|p| p.split('/').next()).is_some_and(|n| !n.is_empty()) {
        return format!("{scheme}://{hostport}/w/{port}/ws");
    }
    // the host without its port (an IPv6 address keeps its brackets)
    let host = match hostport.rfind(':') {
        Some(i) if !hostport[i..].contains(']') => &hostport[..i],
        _ => hostport,
    };
    format!("{scheme}://{host}:{port}/ws")
}

/// The host of a world address, without scheme, port or path.
pub(super) fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let hostport = rest.split('/').next().unwrap_or("");
    match hostport.rfind(':') {
        Some(i) if !hostport[i..].contains(']') => &hostport[..i],
        _ => hostport,
    }
    .to_ascii_lowercase()
}

/// The websocket form of an address: `http://` becomes `ws://`, `https://` becomes `wss://`, an
/// existing `ws://` or `wss://` stays as it is, and a bare host gets `ws://`. Nothing is trimmed;
/// the caller does that. Shared by the game and the avatar app, so the rewrite lives in one place
/// (vox-link is native-only and this runs in the browser too).
pub fn ws_scheme(url: &str) -> String {
    if let Some(r) = url.strip_prefix("http://") {
        format!("ws://{r}")
    } else if let Some(r) = url.strip_prefix("https://") {
        format!("wss://{r}")
    } else if url.starts_with("ws://") || url.starts_with("wss://") {
        url.to_string()
    } else {
        format!("ws://{url}")
    }
}

pub fn ws_url(url: &str) -> String {
    let u = ws_scheme(url.trim().trim_end_matches('/'));
    if u.ends_with("/ws") { u } else { format!("{u}/ws") }
}

/// What may go out on a new socket before its Hello (`first_on_socket`). Plain, so the browser's
/// link (`web_link`) and the desktop's (vox-link's `Opening`) share the rule.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum First {
    /// a View: the server takes one before the Hello, so it goes out and the rest wait
    Send,
    /// a Hello or a Watch: the server takes it first; from here everything goes
    Opens,
    /// anything else, or what does not decode: the server would answer it with a Bye
    Drop,
}

/// The rule for a message queued before a socket is open: only a View, then a Hello or a Watch,
/// may go out (`allowed_before_hello`, and the one View the connection sends ahead of its Hello).
pub(super) fn first_on_socket(bytes: &[u8]) -> First {
    match wire::decode::<ToServer>(bytes) {
        Ok(ToServer::View(_)) => First::Send,
        Ok(ToServer::Hello { .. } | ToServer::Watch { .. }) => First::Opens,
        _ => First::Drop,
    }
}

/// How the desktop dials a world server (vox-link does the rest): the "Can't reach" status is
/// what a portal trip watches for to turn back, a goodbye ends it, and anything queued while
/// disconnected is stale because the hello must go first.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct WorldDial {
    pub url: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl vox_link::Dial<()> for WorldDial {
    fn address(&mut self, _: &dyn Fn(())) -> Result<String, String> {
        Ok(self.url.clone())
    }
    fn refused(&mut self, _status: u16, error: &str) -> String {
        format!("Can't reach the world: {error}")
    }
    fn goodbye(&self, message: &[u8]) -> bool {
        matches!(wire::decode::<ToClient>(message), Ok(ToClient::Bye { .. }))
    }
    fn drop_stale(&self) -> bool {
        true
    }
    fn opening(&self, message: &[u8]) -> vox_link::Opening {
        match first_on_socket(message) {
            First::Send => vox_link::Opening::Send,
            First::Opens => vox_link::Opening::Opens,
            First::Drop => vox_link::Opening::Drop,
        }
    }
}


// The link itself (moved from client/mod.rs, G2 C0): what comes in, the desktop's and the
// browser's link, opening one, and what may go out before the Hello.

/// What the link brings in: its status, or a message.
pub(super) enum Incoming {
    Status(String),
    Data(Vec<u8>),
}

/// The link to the world server: vox-link's thread on the desktop, the page's WebSocket in
/// the browser (`web_link`). Either way the app queues bytes out and drains [`Incoming`].
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Link(vox_link::Link<()>);

#[cfg(target_arch = "wasm32")]
pub(super) struct Link {
    out: mpsc::Sender<Vec<u8>>,
    inbox: Mutex<mpsc::Receiver<Incoming>>,
    stop: Arc<AtomicBool>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Link {
    pub(super) fn send(&self, bytes: Vec<u8>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.0.send(bytes);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self.out.send(bytes);
        }
    }

    pub(super) fn drain(&self) -> Vec<Incoming> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.0
                .drain()
                .into_iter()
                .filter_map(|e| match e {
                    vox_link::Event::Status(s) => Some(Incoming::Status(s)),
                    vox_link::Event::Data(b, _) => Some(Incoming::Data(b)),
                    vox_link::Event::Text(_) | vox_link::Event::App(()) => None,
                })
                .collect()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.inbox.lock().unwrap_or_else(|e| e.into_inner()).try_iter().collect()
        }
    }
}

/// Opens a link to the world server at `url`, desktop or browser.
pub(super) fn open_link(url: String) -> Link {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Link(vox_link::spawn("world link", link::WorldDial { url }))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        let (in_tx, in_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        web_link::open(url, out_rx, in_tx, stop.clone());
        Link { out: out_tx, inbox: Mutex::new(in_rx), stop }
    }
}

/// What may go out on a new link before its Hello. The server takes a Hello (or a Watch) first and
/// answers anything else with "say hello first" and a Bye. The one View a client sends on
/// connecting goes out raw, ahead of the Hello (`receive`).
pub(super) fn allowed_before_hello(m: &ToServer) -> bool {
    matches!(m, ToServer::Hello { .. } | ToServer::Watch { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::wire::{ToServer, View};
    use vox_core::world::ChunkKey;

    #[test]
    fn only_a_view_then_a_hello_or_a_watch_goes_out_on_a_new_socket() {
        let view = ToServer::View(View { centre: ChunkKey([0; 3]), radius: 4, rings: 0, budget_kbps: 0 });
        assert_eq!(first_on_socket(&wire::encode(&view)), First::Send);
        let hello = ToServer::Hello { protocol: PROTOCOL, name: "me".into(), avatar: Vec::new(), token: None, resume: None };
        assert_eq!(first_on_socket(&wire::encode(&hello)), First::Opens);
        assert_eq!(first_on_socket(&wire::encode(&ToServer::Watch { protocol: PROTOCOL })), First::Opens);
        let pose = ToServer::Pose { at: [0.0; 3], blob: Vec::new() };
        assert_eq!(first_on_socket(&wire::encode(&pose)), First::Drop);
        assert_eq!(first_on_socket(&[0xff, 0x00, 0x13]), First::Drop, "garbage is dropped");
        assert_eq!(first_on_socket(&[]), First::Drop);
    }

    #[test]
    fn a_port_portal_from_a_named_world_path_stays_on_the_proxy() {
        // from a planet's tile, the world is named in the path, not by a port
        assert_eq!(portal_url(Some("wss://vox.fail/w/atlas-home-39-154/ws"), ":7781"), "wss://vox.fail/w/7781/ws");
        assert_eq!(portal_url(Some("wss://vox.fail/w/7780/ws"), ":7781"), "wss://vox.fail/w/7781/ws");
        // a plain path is still a path on the same host
        assert_eq!(portal_url(Some("wss://vox.fail/w/atlas-home-39-154/ws"), "/yard/ws"), "wss://vox.fail/yard/ws");
    }

    #[test]
    fn ws_scheme_takes_the_five_forms() {
        assert_eq!(ws_scheme("http://relay.example:7779"), "ws://relay.example:7779");
        assert_eq!(ws_scheme("https://relay.example"), "wss://relay.example");
        assert_eq!(ws_scheme("ws://127.0.0.1:7780/ws"), "ws://127.0.0.1:7780/ws");
        assert_eq!(ws_scheme("wss://vox.fail/w/7780/ws"), "wss://vox.fail/w/7780/ws");
        assert_eq!(ws_scheme("relay.example:7779"), "ws://relay.example:7779");
    }

    #[test]
    fn ws_url_adds_the_path_after_the_scheme() {
        assert_eq!(ws_url("http://h:7780/"), "ws://h:7780/ws");
        assert_eq!(ws_url("  https://w.example/ "), "wss://w.example/ws");
        assert_eq!(ws_url("ws://h:7780/ws"), "ws://h:7780/ws");
    }
}
