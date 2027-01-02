//! Connections: the status page, the WebSocket upgrade, admitting players (their sign-in), the
//! connection tasks for players and watchers, and the link to the directory.

#[allow(unused_imports)]
use super::*;

pub(super) async fn status_page(State(server): State<Server>) -> Json<serde_json::Value> {
    // (which neighbours a world links to is not shown: the page is public; `Server::neighbours`
    // tells the host and the tests)
    let Some(page) = server.status().await.map(|s| s.json()) else { return Json(serde_json::json!({ "error": "stopped" })) };
    Json(page)
}

pub(super) async fn link(State(server): State<Server>, ws: WebSocketUpgrade) -> Response {
    server.accept_link(ws)
}

pub(super) async fn connect(State(server): State<Server>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(MAX_MESSAGE).on_upgrade(move |socket| run_connection(server, socket))
}

pub(super) fn clean(s: &str, max: usize) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(max).collect()
}

pub(super) fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Who may come in: the directory's key (None: anyone, under any name), whether guests may too,
/// this world's id (what tickets must name), and the tickets already used.
pub(super) struct Gate {
    pub key: Option<vox_core::auth::VerifyingKey>,
    pub guests: bool,
    /// local names that are witnesses when there is no key (`--witnesses`)
    pub witnesses: Vec<String>,
    /// `--no-witness`: witness tokens and tickets are refused
    pub no_witness: bool,
    /// a sign-in token or a guest's name is refused: only tickets (and witnesses) come in, at the
    /// spawn (a session is joined, not walked into)
    pub tickets_only: bool,
    pub world: String,
    /// the world secret (`Config::world_secret`): what resume tokens are signed with
    /// (`vox_core::resume`); none, no resume
    pub secret: Option<String>,
    /// ticket nonces seen, with when each ticket runs out (forgotten after that)
    pub used: Mutex<HashMap<u64, u64>>,
}

/// Tickets remembered at most; more than this many unexpired at once and new ones are refused
/// (a minute's worth of arrivals is far fewer).
const MAX_USED_TICKETS: usize = 100_000;

/// Someone let in: the name they go by, their account, and where a ticket says they arrive.
#[derive(Debug, PartialEq)]
pub(super) struct Admitted {
    pub name: String,
    pub account: Option<u64>,
    pub arrive: Option<[f32; 3]>,
    /// how they were moving as they crossed (`Ticket::motion`), from a verified ticket only
    pub motion: Option<vox_core::travel::Motion>,
    /// admitted as a witness (witness.md section 2): a `w1.` token, a `wt1.` ticket, or a local name
    /// that `--witnesses` lists
    pub witness: bool,
    /// who the verified sign-in or ticket says they look like (ADR 0022); `None` for a guest
    pub character: Option<vox_core::auth::Character>,
}

/// What a witness looks like to everyone, whatever it asked for or its account names: the cat, which
/// the clients draw as a black, smoky ghost (`vox_world::ghost`; witness.md section 4).
pub(super) const WITNESS_MODEL: &str = "models/cat.glb";

/// What others are shown of a player (`ToClient::Joined`'s `avatar`): a witness is always the cat
/// ([`WITNESS_MODEL`], nothing worn); else the look the verified sign-in names, else, for a guest,
/// only the model they asked for. The client's own bytes are never passed on.
pub(super) fn look_bytes(character: Option<&vox_core::auth::Character>, hello: &[u8], witness: bool) -> Vec<u8> {
    match character {
        _ if witness => vox_core::wire::Look { model: WITNESS_MODEL.into(), wear: Vec::new() }.encode(),
        Some(c) => vox_core::wire::Look::of(c).encode(),
        None => vox_core::wire::Look::from_guest(hello).encode(),
    }
}

/// What someone is called when their name is nothing to show: a blank token name, or one made
/// only of spaces or control characters. The world's own fallback (`player <id>`) needs the
/// connection number, which is not known here.
const NAMELESS: &str = "someone";

/// A name fit to show: trimmed, without control characters, capped, and never empty. Every way in
/// goes through this, tokens and tickets included: their names come from the directory, but a
/// name is shown to other players, written to the log and sent in `Joined`, so none of them may
/// be blank or carry control characters.
fn shown(name: &str) -> String {
    let n = clean(name, 24);
    if n.is_empty() { NAMELESS.into() } else { n }
}

/// May this player in, and under what name? With a directory key, a good token gives their
/// name and account, and a ticket also where they arrive (once: a ticket used before is
/// refused); without either they're a guest (if guests are let in). Without a key, any name
/// goes.
pub(super) fn admit(gate: &Gate, name: String, token: Option<&str>, now: u64) -> Result<Admitted, String> {
    // a witness's token or ticket is refused outright where the world does not take witnesses
    let witness_proof = token.is_some_and(|t| t.trim().starts_with("w1.") || vox_core::auth::is_witness_ticket(t));
    if gate.no_witness && witness_proof {
        return Err("this world does not take witnesses".into());
    }
    let Some(key) = &gate.key else {
        // no directory, so no accounts: a guest, and a witness when the operator named it
        let witness = !gate.no_witness && gate.witnesses.iter().any(|w| *w == clean(&name, 32));
        return Ok(Admitted { name, account: None, arrive: None, motion: None, witness, character: None });
    };
    match token {
        Some(t) if vox_core::auth::is_witness_ticket(t) => {
            let t = vox_core::auth::verify_witness_ticket(t, key, &gate.world, now)?;
            take_nonce(gate, &t, now)?;
            Ok(Admitted { name: t.claims.name, account: Some(t.claims.account), arrive: Some(t.arrive), motion: Some(t.motion), witness: true, character: Some(t.claims.character) })
        }
        Some(t) if vox_core::auth::is_ticket(t) => {
            let t = vox_core::auth::verify_ticket(t, key, &gate.world, now)?;
            take_nonce(gate, &t, now)?;
            // a session is joined, never walked into: its players start at its spawn
            let arrive = (!gate.tickets_only).then_some(t.arrive);
            // a session is joined, never walked into: no motion carries into it either
            let motion = (!gate.tickets_only).then_some(t.motion);
            Ok(Admitted { name: shown(&t.claims.name), account: Some(t.claims.account), arrive, motion, witness: false, character: Some(t.claims.character) })
        }
        Some(t) if t.trim().starts_with("w1.") => {
            vox_core::auth::verify_witness(t, key, now).map(|c| Admitted { name: shown(&c.name), account: Some(c.account), arrive: None, motion: None, witness: true, character: Some(c.character) })
        }
        _ if gate.tickets_only => Err("this world is joined through the directory".into()),
        Some(t) => vox_core::auth::verify(t, key, now).map(|c| Admitted { name: shown(&c.name), account: Some(c.account), arrive: None, motion: None, witness: false, character: Some(c.character) }),
        None if gate.guests => {
            let n = clean(&name, 24);
            Ok(Admitted { name: if n.is_empty() { "guest".into() } else { format!("{n} (guest)") }, account: None, arrive: None, motion: None, witness: false, character: None })
        }
        None => Err("this world needs you to sign in first".into()),
    }
}

/// The resume token a hello brought, if it may be used: this world signs them (a secret), `admitted`
/// is a signed-in player (not a witness) who came in on a day-long sign-in token (not a ticket), the
/// world is not `tickets_only`, and the token is this world's, not run out, and the same account's.
/// Whether it is the newest the world gave that account is the world thread's to say
/// (`WorldState::accept_resume`). A resume that fails any of this is ignored, never refused: the
/// player joins at the normal start.
pub(super) fn resume_of(gate: &Gate, resume: Option<&str>, token: Option<&str>, admitted: &Admitted, now: u64) -> Option<vox_core::resume::ResumeBody> {
    let (secret, resume, token) = (gate.secret.as_deref()?, resume?, token?);
    let account = admitted.account?;
    let day_long = !(vox_core::auth::is_ticket(token) || vox_core::auth::is_witness_ticket(token) || token.trim().starts_with("w1."));
    if admitted.witness || gate.tickets_only || !day_long {
        return None;
    }
    let body = vox_core::resume::verify(resume, secret, &gate.world, now).ok()?;
    (body.account == account).then_some(body)
}

/// Remember a ticket's nonce, so it is used once: a ticket seen before is refused. Player and
/// witness tickets share the one list. Forgotten once the ticket runs out.
fn take_nonce(gate: &Gate, t: &vox_core::auth::Ticket, now: u64) -> Result<(), String> {
    let mut used = gate.used.lock().unwrap_or_else(|e| e.into_inner());
    used.retain(|_, until| *until > now);
    if used.len() >= MAX_USED_TICKETS {
        return Err("too many arrivals at once: try again in a minute".into());
    }
    if used.insert(t.nonce, t.claims.expires).is_some() {
        return Err("that ticket has been used: go through again".into());
    }
    Ok(())
}

/// A watcher's connection: the world goes out, and one message may come in: [`ToServer::Promote`],
/// which makes the socket a player's (admitted as a `Hello` is, then the player's own loop). Anything
/// else they send ends it.
pub(super) async fn watch_connection(
    server: Server,
    conn: u64,
    protocol: u32,
    view: Option<vox_core::wire::View>,
    mut sink: futures_util::stream::SplitSink<WebSocket, Message>,
    mut stream: futures_util::stream::SplitStream<WebSocket>,
) {
    let (tx, mut rx) = mpsc::channel::<Message>(QUEUE);
    // weak: a Bye can still be queued for a refused promote, but this does not keep the writer (and so
    // the socket) open once the world drops its sender, as it does when it refuses a watcher itself
    let refuse = tx.downgrade();
    let (written, mut written_rx) = tokio::sync::oneshot::channel::<()>();
    let writer = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            if sink.send(m).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
        let _ = written.send(());
    });
    if server.tx.send(Event::Watch { conn, tx, protocol, view }).await.is_err() {
        return;
    }
    // the loop ends when the writer has finished (the world dropped its sender, a refusal's Bye is out),
    // so a refused watcher's socket does not wait on the client to close it
    loop {
        let m = tokio::select! {
            m = stream.next() => m,
            _ = &mut written_rx => break,
        };
        let Some(Ok(m)) = m else { break };
        match m {
            Message::Binary(b) => {
                // only a promotion; the bytes come from the network, so a message that does not decode ends it
                let Ok(ToServer::Promote { protocol, name, avatar, token }) = wire::decode::<ToServer>(&b) else { break };
                let Admitted { name, account, arrive, motion, witness, character } = match admit(&server.gate, name, token.as_deref(), unix_now()) {
                    Ok(x) => x,
                    Err(why) => {
                        if let Some(refuse) = refuse.upgrade() {
                            let _ = refuse.try_send(Message::Binary(wire::encode(&ToClient::Bye { why }).into()));
                        }
                        break;
                    }
                };
                let name = clean(&name, 32);
                let avatar = look_bytes(character.as_ref(), &avatar, witness);
                if server.tx.send(Event::Promote { conn, protocol, name, avatar, account, arrive, motion, witness }).await.is_err() {
                    return;
                }
                return player_loop(&server, conn, stream, writer).await;
            }
            Message::Text(_) | Message::Close(_) => break,
            _ => {}
        }
        if writer.is_finished() {
            break;
        }
    }
    let _ = server.tx.send(Event::Leave { conn }).await;
    // a Bye queued above goes out before the socket closes: the world drops its sender on `Leave`
    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
}

/// Views a player may send in a second (see the cap in [`run_connection`]).
const MAX_VIEWS_PER_SECOND: u32 = 10;

/// One message before a connection's hello. A view is kept (the latest one): a client may send a
/// second view ahead of its hello, when its link came up with one (vox-world's `receive`), and the
/// second replaces the first instead of ending the wait with a Bye. Anything else ends the wait
/// and is returned.
pub(super) fn before_hello(view: &mut Option<vox_core::wire::View>, m: ToServer) -> Option<ToServer> {
    match m {
        ToServer::View(v) => {
            *view = Some(v.sane());
            None
        }
        other => Some(other),
    }
}

/// Why a connection ended before its hello. The server logs one line for it (see [`NoHello::line`]).
#[derive(Debug, PartialEq)]
pub(super) enum NoHello {
    /// no hello (or watch) within [`HELLO_WITHIN`]
    Timeout,
    /// the socket closed or failed before a hello
    Closed,
    /// a binary message that does not decode as a `ToServer`
    Undecodable,
    /// the first message was neither a hello nor a watch: its variant's name
    First(&'static str),
}

impl NoHello {
    /// The log line: why, and how many milliseconds after the socket opened. `conn` is the
    /// connection's number (`next_conn`), so two lines about one socket can be told apart.
    pub(super) fn line(&self, conn: u64, ms: u128) -> String {
        let why = match self {
            NoHello::Timeout => "timeout".to_string(),
            NoHello::Closed => "closed".to_string(),
            NoHello::Undecodable => "undecodable".to_string(),
            NoHello::First(name) => format!("first={name}"),
        };
        format!("[conn {conn}] no hello: {why} after {ms} ms")
    }
}

/// The name of a message's variant, as the enum spells it, for the log line only. No wildcard
/// arm: a new variant must be named here before the crate builds.
fn to_server_name(msg: &ToServer) -> &'static str {
    match msg {
        ToServer::Hello { .. } => "Hello",
        ToServer::Edit { .. } => "Edit",
        ToServer::Pose { .. } => "Pose",
        ToServer::Climate(_) => "Climate",
        ToServer::Watch { .. } => "Watch",
        ToServer::Through { .. } => "Through",
        ToServer::Voice(_) => "Voice",
        ToServer::Put { .. } => "Put",
        ToServer::Remove { .. } => "Remove",
        ToServer::Build { .. } => "Build",
        ToServer::Unbuild { .. } => "Unbuild",
        ToServer::View(_) => "View",
        ToServer::Fill { .. } => "Fill",
        ToServer::Respawn => "Respawn",
        ToServer::Use { .. } => "Use",
        ToServer::UseBlock { .. } => "UseBlock",
        ToServer::PutScript { .. } => "PutScript",
        ToServer::Copy { .. } => "Copy",
        ToServer::SaveTemplate { .. } => "SaveTemplate",
        ToServer::Paste { .. } => "Paste",
        ToServer::GoTo { .. } => "GoTo",
        ToServer::Talk { .. } => "Talk",
        ToServer::Choose { .. } => "Choose",
        ToServer::TalkEnd { .. } => "TalkEnd",
        ToServer::GoToFar { .. } => "GoToFar",
        ToServer::GoWorld { .. } => "GoWorld",
        ToServer::Promote { .. } => "Promote",
        ToServer::Order { .. } => "Order",
        ToServer::Ability { .. } => "Ability",
        ToServer::EquipItem { .. } => "EquipItem",
        ToServer::UnequipItem { .. } => "UnequipItem",
        ToServer::UseItem { .. } => "UseItem",
        ToServer::DropItem { .. } => "DropItem",
        ToServer::Pickup { .. } => "Pickup",
        ToServer::Stamp { .. } => "Stamp",
        ToServer::Input { .. } => "Input",
    }
}

/// A connection that ends before its hello: log why and when, and say so to the client unless the
/// socket has already closed (there is nobody to tell).
async fn no_hello(sink: &mut futures_util::stream::SplitSink<WebSocket, Message>, conn: u64, opened: Instant, why: NoHello) {
    tracing::info!("{}", why.line(conn, opened.elapsed().as_millis()));
    if why != NoHello::Closed {
        let bye = wire::encode(&ToClient::Bye { why: "say hello first".into() });
        let _ = sink.send(Message::Binary(bye.into())).await;
    }
}

pub(super) async fn run_connection(server: Server, socket: WebSocket) {
    let opened = Instant::now();
    let conn = server.next_conn.fetch_add(1, Ordering::Relaxed);
    let (mut sink, mut stream) = socket.split();
    // the first message must be a hello (or a watch), with at most a view before it: a client
    // that streams by view says so first, so joining sends only what it asked for
    let mut view = None;
    let hello: Result<ToServer, NoHello> = match tokio::time::timeout(HELLO_WITHIN, async {
        while let Some(Ok(m)) = stream.next().await {
            if let Message::Binary(b) = m {
                // (a message that does not decode ends the wait too: it is answered with a Bye)
                let m = match wire::decode::<ToServer>(&b) {
                    Ok(m) => m,
                    Err(_) => return Err(NoHello::Undecodable),
                };
                if let Some(other) = before_hello(&mut view, m) {
                    return Ok(other);
                }
            }
        }
        Err(NoHello::Closed)
    })
    .await
    {
        Ok(hello) => hello,
        Err(_) => Err(NoHello::Timeout),
    };
    let (protocol, name, avatar, token, resume) = match hello {
        Ok(ToServer::Hello { protocol, name, avatar, token, resume }) => (protocol, name, avatar, token, resume),
        Ok(ToServer::Watch { protocol }) => return watch_connection(server, conn, protocol, view, sink, stream).await,
        Ok(other) => return no_hello(&mut sink, conn, opened, NoHello::First(to_server_name(&other))).await,
        Err(why) => return no_hello(&mut sink, conn, opened, why).await,
    };
    // who they are: from their sign-in, when this world checks it
    let admitted = match admit(&server.gate, name, token.as_deref(), unix_now()) {
        Ok(x) => x,
        Err(why) => {
            let bye = wire::encode(&ToClient::Bye { why });
            let _ = sink.send(Message::Binary(bye.into())).await;
            return;
        }
    };
    let resume = resume_of(&server.gate, resume.as_deref(), token.as_deref(), &admitted, unix_now());
    let Admitted { name, account, arrive, motion, witness, character } = admitted;
    let (tx, mut rx) = mpsc::channel::<Message>(QUEUE);
    let writer = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            if sink.send(m).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    let name = clean(&name, 32);
    let avatar = look_bytes(character.as_ref(), &avatar, witness);
    if server.tx.send(Event::Join { conn, tx, protocol, name, avatar, account, arrive, motion, view, witness, resume }).await.is_err() {
        return;
    }
    player_loop(&server, conn, stream, writer).await;
}

/// A player's messages in, until the socket ends: capped here before they reach the world thread
/// (poses, views and voice), then `Leave`. Shared by a joined connection and a promoted watcher.
async fn player_loop(server: &Server, conn: u64, mut stream: futures_util::stream::SplitStream<WebSocket>, writer: tokio::task::JoinHandle<()>) {
    // poses and voice have no limit further on: cap them here, before they queue. Each has its
    // own count in the same one-second window.
    let (mut window, mut poses, mut voices, mut views, mut inputs) = (Instant::now(), 0u32, 0u32, 0u32, 0u32);
    while let Some(Ok(m)) = stream.next().await {
        match m {
            Message::Binary(b) => match wire::decode::<ToServer>(&b) {
                Ok(ToServer::Hello { .. }) | Err(_) => break,
                Ok(msg) => {
                    if let ToServer::Pose { blob, .. } = &msg {
                        if blob.len() > MAX_POSE_BLOB {
                            break;
                        }
                        if window.elapsed() >= Duration::from_secs(1) {
                            (window, poses, voices, views, inputs) = (Instant::now(), 0, 0, 0, 0);
                        }
                        poses += 1;
                        if poses > MAX_POSES_PER_SECOND {
                            continue;
                        }
                    }
                    // a view is sent on crossing a chunk border: a few a second even flying fast;
                    // more is someone making the world thread work for nothing
                    if let ToServer::View(_) = &msg {
                        if window.elapsed() >= Duration::from_secs(1) {
                            (window, poses, voices, views, inputs) = (Instant::now(), 0, 0, 0, 0);
                        }
                        views += 1;
                        if views > MAX_VIEWS_PER_SECOND {
                            continue;
                        }
                    }
                    // move commands are counted like poses: a client sends one batch a tick
                    if let ToServer::Input { cmds, .. } = &msg {
                        if window.elapsed() >= Duration::from_secs(1) {
                            (window, poses, voices, views, inputs) = (Instant::now(), 0, 0, 0, 0);
                        }
                        inputs += 1;
                        if !input_allowed(cmds, inputs) {
                            continue;
                        }
                    }
                    if let ToServer::Voice(packet) = &msg {
                        // a packet of any other size is dropped, not a reason to disconnect
                        if packet.data.len() > wire::VOICE_BYTES {
                            continue;
                        }
                        if window.elapsed() >= Duration::from_secs(1) {
                            (window, poses, voices, views, inputs) = (Instant::now(), 0, 0, 0, 0);
                        }
                        voices += 1;
                        if voices > MAX_VOICE_PER_SECOND {
                            continue;
                        }
                    }
                    if server.tx.send(Event::Msg { conn, msg }).await.is_err() {
                        break;
                    }
                }
            },
            Message::Close(_) => break,
            _ => {}
        }
        if writer.is_finished() {
            break;
        }
    }
    let _ = server.tx.send(Event::Leave { conn }).await;
    let _ = writer.await;
}

/// Voice packets per connection per second. Over this, packets are dropped here, before they
/// reach the world thread.
const MAX_VOICE_PER_SECOND: u32 = 120;

/// [`ToServer::Input`] messages per connection per second, counted like poses. Over this they
/// are dropped here (the connection stays), before they reach the world thread.
const MAX_INPUTS_PER_SECOND: u32 = 40;

/// Whether an `Input` that is the `n`th this second goes on to the world: within the cap and
/// sane ([`wire::sane_input`]). One that is not is dropped, not a reason to disconnect.
fn input_allowed(cmds: &[vox_core::movement::MoveCmd], n: u32) -> bool {
    n <= MAX_INPUTS_PER_SECOND && wire::sane_input(cmds)
}

/// Raid parties from the directory's rules: an array of arrays of account ids. A missing or
/// malformed key is no parties; non-numeric members are skipped. Capped, because the list
/// comes from over the network: at most 500 parties of 24 members each.
fn parse_parties(v: &serde_json::Value) -> Vec<Vec<u64>> {
    const MAX_PARTIES: usize = 500;
    const MAX_MEMBERS: usize = 24;
    let Some(parties) = v.as_array() else { return Vec::new() };
    parties
        .iter()
        .take(MAX_PARTIES)
        .filter_map(|p| {
            let members: Vec<u64> = p.as_array()?.iter().filter_map(|m| m.as_u64()).take(MAX_MEMBERS).collect();
            (!members.is_empty()).then_some(members)
        })
        .collect()
}

/// The directory's answer on the doorways' addresses on other hosts (`ways`): by address. A
/// missing key is no answer (an older directory), so None. Capped like the request: at most 64
/// addresses of at most 512 bytes; the rest are left out.
fn parse_ways(v: &serde_json::Value) -> Option<std::collections::HashMap<String, doors::Remote>> {
    const MAX_WAYS: usize = 64;
    const MAX_URL: usize = 512;
    let ways = v.as_array()?;
    Some(
        ways.iter()
            .take(MAX_WAYS)
            .filter_map(|w| {
                let url = w["url"].as_str().filter(|u| u.len() <= MAX_URL)?;
                let r = doors::Remote { known: w["known"].as_bool().unwrap_or(false), live: w["live"].as_bool().unwrap_or(false) };
                Some((url.to_string(), r))
            })
            .collect(),
    )
}

/// Talking to the directory: rules every `rules_every`, a report every `report_every`, and the
/// rules at once when `rules_now` is woken (the directory's portals changed, or the doorways'
/// addresses on other hosts did: `door_urls`, which the rules request asks about). A directory
/// that's down is tried again next time; the world goes on meanwhile.
pub(super) async fn directory_link(
    tx: mpsc::Sender<Event>,
    (url, secret, world, report_every, rules_every): (String, String, String, Duration, Duration),
    rules_now: Arc<Notify>,
    door_urls: Arc<std::sync::Mutex<Vec<String>>>,
) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(10)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory: {e}"),
    };
    let mut next_report = Instant::now() + report_every;
    let mut next_rules = Instant::now();
    let mut said = false;
    loop {
        if Instant::now() >= next_rules {
            next_rules = Instant::now() + rules_every;
            let started = Instant::now();
            // the doorways' addresses on other hosts ride in the query (capped by the directory)
            let asked = door_urls.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let asked = serde_json::to_string(&asked).unwrap_or_default();
            let got = http.get(format!("{url}/api/world/{world}/rules")).query(&[("urls", asked)]).bearer_auth(&secret).send().await;
            match got {
                Ok(r) if r.status().is_success() => {
                    if let Ok(v) = r.json::<serde_json::Value>().await {
                        let plots = v["plots"].as_array().map(|a| a.iter().filter_map(Plot::from_json).collect()).unwrap_or_default();
                        let portals = v["portals"].as_array().cloned().unwrap_or_default();
                        let parties = parse_parties(&v["parties"]);
                        let ways = parse_ways(&v["ways"]);
                        if tx.send(Event::Rules(plots, portals, parties, ways, started)).await.is_err() {
                            return;
                        }
                        said = false;
                    }
                }
                Ok(r) if !said => {
                    tracing::info!("the directory said {} to this world ({world}): check --directory-url, --name and VOX_WORLD_SECRET", r.status());
                    said = true;
                }
                Err(e) if !said => {
                    tracing::warn!("can't reach the directory at {url}: {e}");
                    said = true;
                }
                _ => {}
            }
        }
        if Instant::now() >= next_report {
            next_report = Instant::now() + report_every;
            let (rtx, rrx) = oneshot::channel();
            if tx.send(Event::Report(rtx)).await.is_err() {
                return;
            }
            if let Ok(body) = rrx.await {
                let _ = http.post(format!("{url}/api/world/report")).bearer_auth(&secret).json(&body).send().await;
            }
        }
        let wake = next_rules.min(next_report);
        let nap = tokio::time::sleep(wake.saturating_duration_since(Instant::now()).max(Duration::from_millis(20)));
        tokio::select! {
            _ = nap => {}
            _ = rules_now.notified() => next_rules = Instant::now(),
        }
    }
}

/// Telling the directory a world's objective was reached, and by whom (it decides what that
/// wins: a raid on the dungeon). Tried a few times; a directory that stays down misses it.
pub(super) async fn objective_reached(mut goals: mpsc::Receiver<Vec<u64>>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(10)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory for objectives: {e}"),
    };
    while let Some(players) = goals.recv().await {
        let body = serde_json::json!({ "world": world, "players": players });
        for attempt in 0..3u64 {
            match http.post(format!("{url}/api/world/objective")).bearer_auth(&secret).json(&body).send().await {
                Ok(r) if r.status().is_success() || r.status().is_client_error() => break,
                _ => tokio::time::sleep(Duration::from_secs(2 << attempt)).await,
            }
        }
    }
}

/// Asking the directory for tickets: the world thread hands over trips ([`Trip`]) and this asks
/// the directory for each, then tells the world how it went ([`Event::Ticket`]). A directory
/// that's down or doesn't know the way gives no ticket; the player is then sent on without one.
pub(super) async fn ticket_office(tx: mpsc::Sender<Event>, mut trips: mpsc::Receiver<Trip>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(5)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory for tickets: {e}"),
    };
    while let Some(trip) = trips.recv().await {
        let http = http.clone();
        let (tx, url, secret, world) = (tx.clone(), url.clone(), secret.clone(), world.clone());
        // one at a time would hold everyone up behind a slow answer
        tokio::spawn(async move {
            let body = serde_json::json!({ "world": world, "account": trip.account, "to": trip.to, "arrive": trip.arrive, "motion": trip.motion });
            // a dungeon's copy is made and started for the trip: more time than a ticket takes
            let wait = Duration::from_secs(if trip.to.starts_with("dungeon:") { 30 } else { 5 });
            let got = http.post(format!("{url}/api/world/travel")).timeout(wait).bearer_auth(&secret).json(&body).send().await;
            let mut refused = None;
            let answer = match got {
                Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok(),
                Ok(r) => {
                    let status = r.status();
                    tracing::warn!("the directory gave no ticket to {} ({status})", trip.to);
                    let why = r.json::<serde_json::Value>().await.ok().and_then(|v| v["error"].as_str().map(String::from));
                    refused = refusal(status.as_u16(), &trip.to, why);
                    None
                }
                Err(e) => {
                    tracing::warn!("can't reach the directory for a ticket: {e}");
                    // a dungeon's address means nothing without the directory's ticket and url
                    refused = refusal(0, &trip.to, None);
                    None
                }
            };
            let ticket = answer.as_ref().and_then(|a| a["ticket"].as_str()).map(String::from);
            let to = answer.as_ref().and_then(|a| a["url"].as_str()).map_or(trip.to, String::from);
            let _ = tx.send(Event::Ticket { conn: trip.conn, url: to, ticket, arrive: trip.arrive, motion: trip.motion, frame: trip.frame, door: trip.door, refused }).await;
        });
    }
}

/// What a player is told when the directory gave no ticket, or None to go on as before (an address
/// the directory does not know, or a directory that can't be reached, is tried without a ticket, as
/// local play does). A raid party's door, a party at its limit and a directory that can't open the
/// dungeon are refusals the player must hear; a dungeon's own address (`dungeon:<name>`) is no place
/// to dial, so it is never sent on bare.
fn refusal(status: u16, to: &str, why: Option<String>) -> Option<String> {
    let dungeon = to.starts_with("dungeon:");
    if !dungeon && !matches!(status, 403 | 429 | 503) {
        return None;
    }
    Some(why.filter(|w| !w.trim().is_empty()).map_or_else(|| if status == 0 || status == 503 { "The way is not ready: try again" } else { "The way is closed" }.to_string(), |w| clean(&w, 120)))
}

/// Asking the directory whether an account may make advanced edits here. Each question runs on
/// its own task, so one slow answer holds nobody else up. Any failure (no answer in five
/// seconds, an error, a non-200) is `None`, which the world refuses the edit for: advanced
/// rights fail closed.
pub(super) async fn editor_office(tx: mpsc::Sender<Event>, mut asks: mpsc::Receiver<Asking>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(5)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory for editors: {e}"),
    };
    while let Some(ask) = asks.recv().await {
        let (http, tx, url, secret, world) = (http.clone(), tx.clone(), url.clone(), secret.clone(), world.clone());
        tokio::spawn(async move {
            let editor = ask_editor(&http, &url, &secret, &world, ask.account).await;
            let _ = tx.send(Event::Editor { conn: ask.conn, account: ask.account, editor }).await;
        });
    }
}

/// Whether the directory says `account` is an editor of `world` (`None`: no answer in time, or an
/// error). The account is a number the world holds, not text from a player.
async fn ask_editor(http: &reqwest::Client, url: &str, secret: &str, world: &str, account: u64) -> Option<bool> {
    let got = http.get(format!("{url}/api/world/{world}/editor?account={account}")).bearer_auth(secret).send().await;
    match got {
        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok().and_then(|v| v["editor"].as_bool()),
        Ok(r) => {
            tracing::warn!("the directory gave no editor answer ({})", r.status());
            None
        }
        Err(e) => {
            tracing::warn!("can't reach the directory for an editor check: {e}");
            None
        }
    }
}

/// Rechecking the editors who own Account triggers (scripting.md, Authority, B11b). The world sends
/// a batch of owners a minute; each is asked on its own task, as `editor_office` asks, and the
/// answer goes back as `Event::Owner` (None: no answer, which the world takes as no change).
pub(super) async fn owner_office(tx: mpsc::Sender<Event>, mut asks: mpsc::Receiver<Vec<u64>>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(5)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("no link to the directory for owner checks: {e}"),
    };
    while let Some(owners) = asks.recv().await {
        for account in owners {
            let (http, tx, url, secret, world) = (http.clone(), tx.clone(), url.clone(), secret.clone(), world.clone());
            tokio::spawn(async move {
                let editor = ask_editor(&http, &url, &secret, &world, account).await;
                let _ = tx.send(Event::Owner { account, editor }).await;
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{before_hello, parse_parties};
    use serde_json::json;

    /// A client that sent its view as it connected may send another before its hello: the second
    /// replaces the first (it used to end the wait with a Bye, "say hello first"). The hello after
    /// them is what the wait returns; a Pose ends it too.
    #[test]
    fn a_repeated_view_before_hello_replaces_the_first() {
        let view = |x: i32| vox_core::wire::View { centre: vox_core::world::ChunkKey([x, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let mut kept = None;
        assert!(before_hello(&mut kept, ToServer::View(view(1))).is_none());
        assert!(before_hello(&mut kept, ToServer::View(view(2))).is_none(), "a second view is taken, not a Bye");
        assert_eq!(kept.map(|v| v.centre.0), Some([2, 0, 0]), "the second one is the view");
        let hello = ToServer::Hello { protocol: 1, name: "a".into(), avatar: Vec::new(), token: None, resume: None };
        assert!(matches!(before_hello(&mut kept, hello), Some(ToServer::Hello { .. })));
        assert!(matches!(before_hello(&mut kept, ToServer::Pose { at: [0.0; 3], blob: Vec::new() }), Some(ToServer::Pose { .. })));
    }

    #[test]
    fn no_hello_lines_say_why_and_when() {
        use super::NoHello;
        assert_eq!(NoHello::Timeout.line(7, 10_003), "[conn 7] no hello: timeout after 10003 ms");
        assert_eq!(NoHello::Closed.line(7, 120), "[conn 7] no hello: closed after 120 ms");
        assert_eq!(NoHello::Undecodable.line(7, 4), "[conn 7] no hello: undecodable after 4 ms");
        assert_eq!(NoHello::First("Edit").line(7, 0), "[conn 7] no hello: first=Edit after 0 ms");
    }

    #[test]
    fn connection_input_cap_drops_the_forty_first_in_a_second() {
        use super::{MAX_INPUTS_PER_SECOND, input_allowed};
        let cmds = [vox_core::movement::MoveCmd::default(); 4];
        assert_eq!(MAX_INPUTS_PER_SECOND, 40);
        assert!((1..=MAX_INPUTS_PER_SECOND).all(|n| input_allowed(&cmds, n)));
        assert!(!input_allowed(&cmds, MAX_INPUTS_PER_SECOND + 1));
    }

    #[test]
    fn connection_input_cap_drops_an_insane_list_whole() {
        use super::input_allowed;
        use vox_core::movement::MoveCmd;
        assert!(!input_allowed(&[MoveCmd::default(); 17], 1), "more than 16 commands");
        assert!(!input_allowed(&[MoveCmd { dir: [0, 0], flags: 0x80 }], 1), "an unknown flag");
        assert!(input_allowed(&[], 1));
    }

    #[test]
    fn the_first_message_is_named_by_its_variant() {
        use super::to_server_name;
        assert_eq!(to_server_name(&ToServer::Respawn), "Respawn");
        assert_eq!(to_server_name(&ToServer::Pose { at: [0.0; 3], blob: Vec::new() }), "Pose");
        assert_eq!(to_server_name(&ToServer::Input { first: 0, cmds: Vec::new() }), "Input");
        let view = vox_core::wire::View { centre: vox_core::world::ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        assert_eq!(to_server_name(&ToServer::View(view)), "View");
    }

    #[test]
    fn a_refused_trip_says_why_and_a_bare_dungeon_address_is_never_dialled() {
        use super::refusal;
        let why = Some("dungeons are for raid parties: go with yours".to_string());
        assert_eq!(refusal(403, "dungeon:crypt", why.clone()).as_deref(), Some("dungeons are for raid parties: go with yours"));
        assert_eq!(refusal(429, "dungeon:crypt", None).as_deref(), Some("The way is closed"));
        assert_eq!(refusal(0, "dungeon:crypt", None).as_deref(), Some("The way is not ready: try again"));
        // a dungeon with no answer at all (the directory down) is still no address to dial
        assert!(refusal(0, "dungeon:crypt", None).is_some());
        // an ordinary world the directory does not know, or cannot be asked about, is tried bare as before
        assert_eq!(refusal(404, "/w/yard/ws", None), None);
        assert_eq!(refusal(0, "/w/yard/ws", None), None);
        assert!(refusal(503, "/w/yard/ws", why).is_some());
    }

    #[test]
    fn parses_parties() {
        let v = json!([[1, 2, 3], [4]]);
        assert_eq!(parse_parties(&v), vec![vec![1, 2, 3], vec![4]]);
    }

    #[test]
    fn missing_or_wrong_shape_is_empty() {
        assert!(parse_parties(&serde_json::Value::Null).is_empty());
        assert!(parse_parties(&json!({ "a": 1 })).is_empty());
        assert!(parse_parties(&json!("[1,2]")).is_empty());
        assert!(parse_parties(&json!([])).is_empty());
    }

    #[test]
    fn skips_non_numeric_members_and_empty_parties() {
        let v = json!([[1, "x", -5, 2.5, null, 7], ["a"], [], 9, [8]]);
        assert_eq!(parse_parties(&v), vec![vec![1, 7], vec![8]]);
    }

    #[test]
    fn caps_parties_and_members() {
        let many: Vec<Vec<u64>> = (0..600u64).map(|i| vec![i]).collect();
        assert_eq!(parse_parties(&json!(many)).len(), 500);
        let big = json!([(0..100u64).collect::<Vec<_>>()]);
        let got = parse_parties(&big);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].len(), 24);
    }

    use super::*;
    use vox_core::auth::{Character, Claims, LIFETIME, Ticket, TICKET_LIFETIME, WITNESS_LIFETIME};

    const NOW: u64 = 1_000_000;
    const WORLD: &str = "yard";

    fn key() -> vox_core::auth::SigningKey {
        vox_core::auth::key_from_seed([3; 32])
    }

    fn claims(life: u64) -> Claims {
        Claims { account: 7, name: "Sam".into(), character: Character::default(), issued: NOW, expires: NOW + life }
    }

    fn ticket(nonce: u64) -> Ticket {
        Ticket { claims: claims(TICKET_LIFETIME), world: WORLD.into(), arrive: [1.0, 0.0, 2.0], nonce, motion: vox_core::travel::Motion { velocity: [0.0; 3], yaw: 0.0 } }
    }

    fn gate(keyed: bool, guests: bool, witnesses: &[&str], no_witness: bool) -> Gate {
        Gate {
            key: keyed.then(|| key().verifying_key()),
            guests,
            witnesses: witnesses.iter().map(|w| w.to_string()).collect(),
            no_witness,
            tickets_only: false,
            world: WORLD.into(),
            secret: None,
            used: Mutex::new(HashMap::new()),
        }
    }

    #[test]
    fn what_others_see_comes_from_the_token_not_the_hello() {
        let hello = vox_core::wire::Look { model: "models/cat.glb".into(), wear: vec!["crown".into()] }.encode();
        let c = Character { model: "models/blue.glb".into(), wear: vec!["cowboy".into()] };
        assert_eq!(vox_core::wire::Look::decode(&look_bytes(Some(&c), &hello, false)), Some(vox_core::wire::Look::of(&c)));
        // a guest keeps their model, and wears nothing
        let g = vox_core::wire::Look::decode(&look_bytes(None, &hello, false)).unwrap();
        assert_eq!((g.model.as_str(), g.wear.len()), ("models/cat.glb", 0));
    }

    #[test]
    fn a_witness_is_the_cat_whatever_it_asks_for() {
        let hello = vox_core::wire::Look { model: "models/blue.glb".into(), wear: vec!["crown".into()] }.encode();
        let c = Character { model: "models/dwarf.glb".into(), wear: vec!["cowboy".into()] };
        for character in [Some(&c), None] {
            let l = vox_core::wire::Look::decode(&look_bytes(character, &hello, true)).unwrap();
            assert_eq!((l.model.as_str(), l.wear.len()), (WITNESS_MODEL, 0));
        }
    }

    fn sam(witness: bool) -> Admitted {
        Admitted { name: "Sam".into(), account: Some(7), arrive: None, motion: None, witness, character: Some(Character::default()) }
    }

    #[test]
    fn admit_keeps_v1_and_t1_as_before() {
        let g = gate(true, true, &[], false);
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&v1), NOW), Ok(sam(false)));
        let t1 = vox_core::auth::sign_ticket(&ticket(1), &key());
        assert_eq!(
            admit(&g, "x".into(), Some(&t1), NOW),
            Ok(Admitted { name: "Sam".into(), account: Some(7), arrive: Some([1.0, 0.0, 2.0]), motion: Some(vox_core::travel::Motion::still(0.0)), witness: false, character: Some(Character::default()) })
        );
        assert_eq!(admit(&g, "x".into(), Some(&t1), NOW), Err("that ticket has been used: go through again".into()));
        // a guest, as before: no account, and a name cleaned and marked
        assert_eq!(admit(&g, " Ann ".into(), None, NOW).unwrap().name, "Ann (guest)");
        // without a key, any name goes and nobody is a witness
        assert_eq!(admit(&gate(false, false, &[], false), "Ann".into(), None, NOW), Ok(Admitted { name: "Ann".into(), account: None, arrive: None, motion: None, witness: false, character: None }));
    }

    #[test]
    fn a_ticket_carries_its_motion_into_admission() {
        let g = gate(true, true, &[], false);
        let moving = vox_core::travel::Motion { velocity: [2.0, -1.5, 0.5], yaw: 1.25 };
        let t1 = vox_core::auth::sign_ticket(&Ticket { motion: moving, ..ticket(9) }, &key());
        assert_eq!(admit(&g, "x".into(), Some(&t1), NOW).unwrap().motion, Some(moving));
        // a day-long token has no crossing, so no motion
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&v1), NOW).unwrap().motion, None);
    }

    #[test]
    fn a_tickets_only_world_refuses_tokens_and_guests() {
        let g = Gate { tickets_only: true, ..gate(true, true, &[], false) };
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert!(admit(&g, "x".into(), Some(&v1), NOW).is_err());
        assert!(admit(&g, "Ann".into(), None, NOW).is_err());
        // a ticket from the directory, and a witness, still come in
        let t1 = vox_core::auth::sign_ticket(&ticket(4), &key());
        assert_eq!(admit(&g, "x".into(), Some(&t1), NOW).map(|a| (a.account, a.arrive)), Ok((Some(7), None)), "in at the spawn");
        let w1 = vox_core::auth::sign_witness(&claims(WITNESS_LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&w1), NOW), Ok(sam(true)));
    }

    fn resume_token(world: &str, account: u64, issued: u64) -> String {
        let body = vox_core::resume::ResumeBody { world: world.into(), account, name: "Sam".into(), at: [3.0, 4.0, 5.0], motion: vox_core::travel::Motion::still(0.0), issued, nonce: 1 };
        vox_core::resume::sign(&body, "s3cret")
    }

    /// What `resume_of` makes of `resume` brought with `token` to `g` (a world with a secret).
    fn resumed(g: &Gate, resume: &str, token: &str) -> Option<u64> {
        let admitted = admit(g, "x".into(), Some(token), NOW).ok()?;
        resume_of(g, Some(resume), Some(token), &admitted, NOW).map(|b| b.nonce)
    }

    #[test]
    fn a_resume_is_taken_only_with_a_day_long_token_of_its_account_for_this_world() {
        let g = Gate { secret: Some("s3cret".into()), ..gate(true, true, &[], false) };
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert_eq!(resumed(&g, &resume_token(WORLD, 7, NOW), &v1), Some(1));
        // another account's, another world's, an old one, one made with another secret, and rubbish
        assert_eq!(resumed(&g, &resume_token(WORLD, 8, NOW), &v1), None);
        assert_eq!(resumed(&g, &resume_token("sea", 7, NOW), &v1), None);
        assert_eq!(resumed(&g, &resume_token(WORLD, 7, NOW - vox_core::resume::LIFE), &v1), None);
        let body = vox_core::resume::ResumeBody { world: WORLD.into(), account: 7, name: "Sam".into(), at: [0.0; 3], motion: vox_core::travel::Motion::still(0.0), issued: NOW, nonce: 1 };
        assert_eq!(resumed(&g, &vox_core::resume::sign(&body, "other"), &v1), None);
        assert_eq!(resumed(&g, "r1.nope", &v1), None);
        // a ticket or a witness's token is no sign-in for a resume; nor is no token
        let t1 = vox_core::auth::sign_ticket(&ticket(31), &key());
        assert_eq!(resumed(&g, &resume_token(WORLD, 7, NOW), &t1), None);
        let w1 = vox_core::auth::sign_witness(&claims(WITNESS_LIFETIME), &key());
        assert_eq!(resumed(&g, &resume_token(WORLD, 7, NOW), &w1), None);
        let guest = admit(&g, "Ann".into(), None, NOW).unwrap();
        assert_eq!(resume_of(&g, Some(&resume_token(WORLD, 7, NOW)), None, &guest, NOW), None);
    }

    #[test]
    fn a_resume_is_ignored_where_the_world_has_no_secret_or_takes_only_tickets() {
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        let none = gate(true, true, &[], false);
        assert_eq!(resumed(&none, &resume_token(WORLD, 7, NOW), &v1), None);
        let only = Gate { secret: Some("s3cret".into()), tickets_only: true, ..gate(true, true, &[], false) };
        let t1 = vox_core::auth::sign_ticket(&ticket(32), &key());
        assert_eq!(resumed(&only, &resume_token(WORLD, 7, NOW), &t1), None);
    }

    #[test]
    fn admit_witness_token_and_ticket_admit_as_witness() {
        let g = gate(true, false, &[], false);
        let w1 = vox_core::auth::sign_witness(&claims(WITNESS_LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&w1), NOW), Ok(sam(true)));
        let wt1 = vox_core::auth::sign_witness_ticket(&ticket(2), &key());
        assert_eq!(
            admit(&g, "x".into(), Some(&wt1), NOW),
            Ok(Admitted { name: "Sam".into(), account: Some(7), arrive: Some([1.0, 0.0, 2.0]), motion: Some(vox_core::travel::Motion::still(0.0)), witness: true, character: Some(Character::default()) })
        );
        // a witness ticket is for one use, and its own world only
        assert!(admit(&g, "x".into(), Some(&wt1), NOW).is_err());
        let other = Ticket { world: "sea".into(), nonce: 3, ..ticket(3) };
        assert!(admit(&g, "x".into(), Some(&vox_core::auth::sign_witness_ticket(&other, &key())), NOW).is_err());
        // a witness token past its life is refused
        assert!(admit(&g, "x".into(), Some(&w1), NOW + 2 * WITNESS_LIFETIME).is_err());
    }

    #[test]
    fn admit_refuses_a_token_relabelled_as_the_other_kind() {
        let g = gate(true, false, &[], false);
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert!(admit(&g, "x".into(), Some(&v1.replacen("v1.", "w1.", 1)), NOW).is_err());
        let t1 = vox_core::auth::sign_ticket(&ticket(9), &key());
        assert!(admit(&g, "x".into(), Some(&t1.replacen("t1.", "wt1.", 1)), NOW).is_err());
        let w1 = vox_core::auth::sign_witness(&claims(WITNESS_LIFETIME), &key());
        assert!(admit(&g, "x".into(), Some(&w1.replacen("w1.", "v1.", 1)), NOW).is_err());
    }

    #[test]
    fn admit_no_witness_refuses_witness_tokens_and_tickets() {
        let refused = || Err::<Admitted, String>("this world does not take witnesses".into());
        let g = gate(true, false, &[], true);
        let w1 = vox_core::auth::sign_witness(&claims(WITNESS_LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&w1), NOW), refused());
        let wt1 = vox_core::auth::sign_witness_ticket(&ticket(4), &key());
        assert_eq!(admit(&g, "x".into(), Some(&wt1), NOW), refused());
        // players still come in
        let v1 = vox_core::auth::sign(&claims(LIFETIME), &key());
        assert_eq!(admit(&g, "x".into(), Some(&v1), NOW), Ok(sam(false)));
        // and a listed local name is no witness here
        assert!(!admit(&gate(false, false, &["Sam"], true), "Sam".into(), None, NOW).unwrap().witness);
    }

    #[test]
    fn admit_a_listed_local_name_is_a_witness() {
        let g = gate(false, false, &["Sam"], false);
        assert!(admit(&g, " Sam ".into(), None, NOW).unwrap().witness);
        assert!(!admit(&g, "Ann".into(), None, NOW).unwrap().witness);
        // with a key, a guest of that name is a guest, not a witness
        let keyed = gate(true, true, &["Sam"], false);
        let guest = admit(&keyed, "Sam".into(), None, NOW).unwrap();
        assert_eq!((guest.name.as_str(), guest.witness), ("Sam (guest)", false));
    }

    /// One witness account holds one place: its second connection replaces the first (the first is
    /// told why and dropped). A player of the same account is not a witness, so is never replaced.
    #[tokio::test(flavor = "multi_thread")]
    async fn admit_a_second_witness_connection_replaces_the_first() {
        let server = Server::start(Config::new(":memory:", vec![])).unwrap();
        let join = |conn: u64, tx: mpsc::Sender<Message>, witness: bool| Event::Join {
            conn,
            tx,
            protocol: vox_core::wire::PROTOCOL,
            name: "Sam".into(),
            avatar: Vec::new(),
            account: Some(7),
            arrive: None,
            motion: None,
            view: None,
            witness,
            resume: None,
        };
        let (tx1, mut rx1) = mpsc::channel::<Message>(4096);
        let (tx2, _rx2) = mpsc::channel::<Message>(4096);
        server.tx.send(join(1, tx1, true)).await.unwrap();
        server.tx.send(join(2, tx2, true)).await.unwrap();
        // a witness is not named on the status page (witness.md section 3); one witness is here,
        // the second connection having replaced the first
        let st = server.status().await.unwrap();
        assert_eq!(st.players, Vec::<String>::new());
        assert_eq!(st.witnesses, 1, "the second connection replaced the first");
        let mut said = Vec::new();
        while let Ok(m) = rx1.try_recv() {
            if let Message::Binary(b) = m {
                said.push(wire::decode::<ToClient>(&b));
            }
        }
        assert!(said.iter().any(|m| matches!(m, Ok(ToClient::Bye { .. }))), "the old connection is told why");
        // a player (not a witness) of the same account joins beside the witness: nobody is replaced
        let (tx3, _rx3) = mpsc::channel::<Message>(4096);
        server.tx.send(join(3, tx3, false)).await.unwrap();
        let st = server.status().await.unwrap();
        assert_eq!(st.players, vec!["Sam".to_string()]);
        assert_eq!(st.witnesses, 1, "the witness stays beside the player");
    }
}

#[cfg(test)]
mod admit_tests {
    use super::*;
    use vox_core::auth::{Claims, Ticket, key_from_seed, sign, sign_ticket};

    fn gate() -> (Gate, vox_core::auth::SigningKey) {
        let key = key_from_seed([7; 32]);
        let gate = Gate {
            key: Some(key.verifying_key()),
            guests: true,
            world: "yard".into(),
            secret: None,
            used: Mutex::new(HashMap::new()),
            witnesses: Vec::new(),
            no_witness: false,
            tickets_only: false,
        };
        (gate, key)
    }

    fn claims(name: &str, now: u64) -> Claims {
        Claims { account: 9, name: name.into(), character: vox_core::auth::Character::default(), issued: now, expires: now + 600 }
    }

    /// A name is shown to other players, written to the log and sent in `Joined`, so no way in may
    /// leave it blank or carry control characters: a token or ticket that holds one of those
    /// (the log had bare "joined (1 here)" lines) gives a name to show instead.
    #[test]
    fn a_blank_name_in_a_token_becomes_one_to_show() {
        let (g, key) = gate();
        let now = 1_000;
        for name in ["", "   ", "\t\n", "\u{7}"] {
            let token = sign(&claims(name, now), &key);
            assert_eq!(admit(&g, String::new(), Some(&token), now).unwrap().name, NAMELESS, "token name {name:?}");
        }
        let token = sign(&claims("  Ada\u{7}  ", now), &key);
        assert_eq!(admit(&g, String::new(), Some(&token), now).unwrap().name, "Ada");
    }

    #[test]
    fn a_blank_name_in_a_ticket_becomes_one_to_show() {
        let (g, key) = gate();
        let now = 1_000;
        let mut t = Ticket {
            claims: Claims { expires: now + vox_core::auth::TICKET_LIFETIME, ..claims("", now) },
            world: "yard".into(),
            arrive: [1.0, 2.0, 3.0],
            nonce: 1,
            motion: vox_core::travel::Motion::default(),
        };
        assert_eq!(admit(&g, String::new(), Some(&sign_ticket(&t, &key)), now).unwrap().name, NAMELESS);
        t.claims.name = " Ada ".into();
        t.nonce = 2;
        assert_eq!(admit(&g, String::new(), Some(&sign_ticket(&t, &key)), now).unwrap().name, "Ada");
    }

    /// A guest keeps the name they ask for, as before.
    #[test]
    fn a_guest_without_a_name_is_a_guest() {
        let (g, _) = gate();
        assert_eq!(admit(&g, "  ".into(), None, 1_000).unwrap().name, "guest");
        assert_eq!(admit(&g, " Sam ".into(), None, 1_000).unwrap().name, "Sam (guest)");
    }
}
