//! Connection to a Brew server: Digest login over HTTPS, then a WebSocket.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tungstenite::client::IntoClientRequest;
use tungstenite::error::{ProtocolError, SubProtocolError};
use tungstenite::http::HeaderValue;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, HandshakeError, Message as Ws};
use url::Url;

use crate::proto::{self, CallId, Message};
use crate::{clean, hex_limit, is_this_computer, sds};

const USER_AGENT: &str = concat!("shackline-terminal/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Pause when there is nothing to read; short enough to pace voice.
const IDLE: Duration = Duration::from_millis(10);

pub struct Config {
    /// For example `https://tetra.freestar.network`. Plain `http` is accepted for this computer only.
    pub server: String,
    pub issi: u32,
    /// Optional two-digit ESSID suffix, 1 to 99, added to the login name only. The
    /// ISSI that is registered, called and heard stays the seven-digit ID.
    pub essid: Option<u8>,
    pub password: String,
    pub groups: Vec<u32>,
    /// Log the octets of individual call control, both ways.
    pub trace: bool,
    pub ping_every: Duration,
    /// The link is treated as dead if nothing at all arrives for this long.
    pub silence_limit: Duration,
}

impl Config {
    /// The name given at login.
    pub fn login_name(&self) -> String {
        match self.essid {
            Some(suffix) => format!("{}{suffix:02}", self.issi),
            None => self.issi.to_string(),
        }
    }
}

/// What an interface needs in order to follow calls.
pub enum Event<'a> {
    /// Registered; sending is possible from now on.
    Connected,
    Received(&'a Message),
    /// Sent many times a second while connected.
    Tick,
    /// About to deregister and close: last chance to send.
    Stopping,
    Disconnected,
}

#[derive(Debug)]
pub enum Failure {
    /// Trying again would not help (wrong password, refused, bad settings).
    Fatal(String),
    Retry(String),
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub sessions: u32,
    pub messages: u64,
    pub voice_frames: u64,
    pub texts: u64,
    pub connected: Duration,
    pub longest: Duration,
}

fn server_url(text: &str) -> Result<Url, Failure> {
    let fatal = |m: &str| Failure::Fatal(m.to_string());
    let url = Url::parse(text).map_err(|_| fatal("server address is not a valid URL"))?;
    let local = is_this_computer(&url);
    match url.scheme() {
        "https" => Ok(url),
        "http" if local => Ok(url),
        _ => Err(fatal("only https is allowed (http only for this computer)")),
    }
}

/// Logs in and returns the address of the WebSocket for this session.
fn discover(config: &Config, log: &mut dyn FnMut(String)) -> Result<Url, Failure> {
    let base = server_url(&config.server)?;
    let url = base.join("/brew/").map_err(|e| Failure::Fatal(e.to_string()))?;

    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(CONNECT_TIMEOUT))
        .build()
        .into();

    let get = |authorization: Option<&str>| {
        let mut request = agent
            .get(url.as_str())
            .header("User-Agent", USER_AGENT)
            .header("X-Brew-Version", "1")
            .header("X-Brew-Mode", "Terminal");
        if let Some(a) = authorization {
            request = request.header("Authorization", a);
        }
        request.call().map_err(|e| Failure::Retry(format!("cannot reach server: {e}")))
    };

    let mut response = get(None)?;
    if response.status().as_u16() == 401 {
        let mut first = None;
        let mut found = None;
        for s in response.headers().get_all("www-authenticate").iter().filter_map(|v| v.to_str().ok()) {
            first.get_or_insert(s);
            if s.trim_start().get(..6).is_some_and(|p| p.eq_ignore_ascii_case("digest")) {
                found = Some(s);
                break;
            }
        }
        let challenge = found
            .or(first)
            .ok_or_else(|| Failure::Fatal("server asked for a login but sent no challenge".into()))?
            .to_string();
        let mut prompt = digest_auth::parse(&challenge)
            .map_err(|e| Failure::Fatal(format!("login challenge not understood ({}): {}", clean(&e.to_string()), clean(&challenge))))?;
        log(format!("login challenge: realm \"{}\"", clean(&prompt.realm)));
        let context = digest_auth::AuthContext::new(config.login_name(), config.password.clone(), url.path().to_string());
        let answer = prompt
            .respond(&context)
            .map_err(|e| Failure::Fatal(format!("cannot answer login challenge: {}", clean(&e.to_string()))))?
            .to_string();
        response = get(Some(&answer))?;
        if response.status().as_u16() == 401 {
            let why = match config.essid {
                Some(_) => "login rejected: check the DMR ID and password, or try without the ESSID",
                None => "login rejected: check the DMR ID and password",
            };
            return Err(Failure::Fatal(why.into()));
        }
    }

    let status = response.status().as_u16();
    let body = response.body_mut().with_config().limit(8192).read_to_string().unwrap_or_default();
    let shown: String = clean(body.trim()).chars().take(200).collect();
    match status {
        200 => {}
        403 | 404 | 426 => return Err(Failure::Fatal(format!("server refused: HTTP {status} {shown}"))),
        300..=399 => {
            let to = response.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or("?");
            return Err(Failure::Fatal(format!("server redirects to {}; not followed", clean(to))));
        }
        _ => return Err(Failure::Retry(format!("server answered HTTP {status} {shown}"))),
    }

    socket_url(&base, &body)
}

fn socket_url(base: &Url, body: &str) -> Result<Url, Failure> {
    let path = body.trim();
    let shown: String = clean(path).chars().take(200).collect();
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') || path.contains(char::is_whitespace) {
        return Err(Failure::Retry(format!("unexpected login reply: {shown}")));
    }
    let mut socket = base.join(path).map_err(|e| Failure::Retry(e.to_string()))?;
    if socket.origin() != base.origin() {
        return Err(Failure::Retry(format!("unexpected login reply: {shown}")));
    }
    let scheme = if base.scheme() == "https" { "wss" } else { "ws" };
    socket.set_scheme(scheme).map_err(|_| Failure::Fatal("bad server address".into()))?;
    Ok(socket)
}

type Socket = tungstenite::WebSocket<MaybeTlsStream<TcpStream>>;

fn set_nonblocking(socket: &Socket, on: bool) -> std::io::Result<()> {
    // Set on the stream in use. (Short read timeouts are unreliable on Windows.)
    match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s.set_nonblocking(on),
        MaybeTlsStream::Rustls(s) => s.sock.set_nonblocking(on),
        _ => Err(ErrorKind::Unsupported.into()),
    }
}

fn set_shutdown_timeout(socket: &Socket) {
    let short = Some(Duration::from_secs(2));
    let _ = match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s.set_write_timeout(short),
        MaybeTlsStream::Rustls(s) => s.sock.set_write_timeout(short),
        _ => Ok(()),
    };
}

fn open(url: &Url, subprotocol: &mut bool, stop: &AtomicBool) -> Result<Socket, Failure> {
    let retry = |m: String| Failure::Retry(m);
    let host = url.host_str().ok_or_else(|| retry("no host".into()))?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses = (host.trim_matches(['[', ']']), port)
        .to_socket_addrs()
        .map_err(|e| retry(format!("cannot look up {host}: {e}")))?;
    let mut last = "no address".to_string();
    let mut found = None;
    for addr in addresses {
        if stop.load(Ordering::Relaxed) {
            return Err(retry("stopped".into()));
        }
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(s) => {
                found = Some(s);
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let tcp = found.ok_or_else(|| retry(format!("cannot connect: {last}")))?;
    // The long read timeout covers the handshakes; afterwards the socket does not block.
    let setup = |s: &TcpStream| -> std::io::Result<()> {
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(CONNECT_TIMEOUT))?;
        s.set_write_timeout(Some(CONNECT_TIMEOUT))
    };
    setup(&tcp).map_err(|e| retry(e.to_string()))?;

    let mut request = url.as_str().into_client_request().map_err(|e| retry(e.to_string()))?;
    let headers = request.headers_mut();
    headers.insert("User-Agent", HeaderValue::from_static(USER_AGENT));
    headers.insert("X-Brew-Version", HeaderValue::from_static("1"));
    headers.insert("X-Brew-Mode", HeaderValue::from_static("Terminal"));
    if *subprotocol {
        headers.insert("Sec-WebSocket-Protocol", HeaderValue::from_static("brew"));
    }

    let ws_config = WebSocketConfig::default().max_frame_size(Some(256 * 1024)).max_message_size(Some(256 * 1024));
    match tungstenite::client_tls_with_config(request, tcp, Some(ws_config), None) {
        Ok((socket, _)) => {
            set_nonblocking(&socket, true).map_err(|e| retry(e.to_string()))?;
            Ok(socket)
        }
        Err(HandshakeError::Failure(WsError::Protocol(ProtocolError::SecWebSocketSubProtocolError(
            SubProtocolError::NoSubProtocol,
        )))) => {
            *subprotocol = false;
            Err(retry("server does not use the \"brew\" subprotocol; retrying without it".into()))
        }
        Err(e) => Err(retry(format!("WebSocket upgrade failed: {e}"))),
    }
}

fn unix_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by the test script against a server with an untrusted certificate.
    #[test]
    #[ignore]
    fn secure_websocket_rejects_untrusted_certificate() {
        let url = Url::parse(&std::env::var("SHACKLINE_TEST_WSS").unwrap()).unwrap();
        let stop = AtomicBool::new(false);
        match open(&url, &mut true, &stop) {
            Err(Failure::Retry(why)) => assert!(why.contains("certificate"), "{why}"),
            other => panic!("expected a certificate error, got {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn hex_and_hex_limit_format_cleanly() {
        assert_eq!(crate::hex(&[0x0a, 0xff, 0x00]), "0a ff 00");
        assert_eq!(hex_limit(&[1, 2, 3, 4], 2), "01 02 … (4 bytes)");
    }

    #[test]
    fn discover_rejects_backslash_host_hijack() {
        let base = Url::parse("https://tetra.freestar.network/brew/").unwrap();
        assert!(socket_url(&base, "/brew/1234").is_ok());
        assert!(socket_url(&base, r"/\attacker.example/ws").is_err());
        assert!(socket_url(&base, "//attacker.example/ws").is_err());
    }
}

#[derive(Default)]
struct Session {
    /// Our own ISSI, to recognise messages about us.
    issi: u32,
    /// Source and destination announced for text messages, by call identifier.
    short: HashMap<CallId, (u32, u32)>,
    voice: HashMap<CallId, u64>,
}

impl Session {
    /// Describes a message and returns any reply that is due.
    fn handle(&mut self, message: &Message, stats: &mut Stats, log: &mut dyn FnMut(String)) -> Option<Vec<u8>> {
        use proto::{short_id, state_name};
        match message {
            Message::Subscriber { kind: proto::SUB_DEREGISTER, issi, .. } if *issi == self.issi => {
                log(format!("WARNING: the server deregistered your ID {issi}. Calls and talkgroups will probably stop arriving."));
                log("  It may be in use on another radio or app. Close that one, then restart this program.".into());
            }
            Message::Subscriber { kind, issi, groups } => {
                log(format!("subscriber message type {kind} for {issi}, groups {groups:?}"));
            }
            Message::GroupTx { call, source, group, priority } => {
                log(format!("group {group}: {source} transmitting (priority {priority}, call {})", short_id(call)));
            }
            Message::CallEnd { call, state, cause } => {
                let frames = self.voice.remove(call).unwrap_or(0);
                self.short.remove(call);
                log(format!("{} (cause {cause}, {frames} voice frames, call {})", state_name(*state), short_id(call)));
            }
            Message::CallSetup { call, state, source, destination, number, duplex, .. } => {
                let kind = if *duplex { "full duplex" } else { "half duplex" };
                log(format!(
                    "{}: {source} to {destination} \"{number}\", {kind}, call {}",
                    state_name(*state),
                    short_id(call)
                ));
            }
            Message::ShortTransfer { call, source, destination } => {
                if self.short.len() >= 256 {
                    self.short.clear();
                }
                self.short.insert(*call, (*source, *destination));
                log(format!("text message announced: {source} to {destination}, call {}", short_id(call)));
            }
            Message::CallOther { call, state, payload } => {
                log(format!("{} (type {state}, call {}) {}", state_name(*state), short_id(call), hex_limit(payload, 128)));
            }
            Message::Frame { call, kind: proto::FRAME_TRAFFIC, .. } => {
                stats.voice_frames += 1;
                if self.voice.len() >= 256 {
                    self.voice.clear();
                }
                *self.voice.entry(*call).or_insert(0) += 1;
            }
            Message::Frame { call, kind: proto::FRAME_SDS, bits, data } => {
                stats.texts += 1;
                let (source, destination) = self.short.remove(call).unwrap_or((0, 0));
                log(format!("TEXT MESSAGE from {source} to {destination}, {bits} bits"));
                match sds::text(data) {
                    Some(t) => log(format!("  text: {}", t.replace('\n', " "))),
                    None => log("  text layout not recognised".into()),
                }
                log(format!("  raw:  {}", hex_limit(data, 128)));
                return Some(proto::sds_report(call, 0));
            }
            Message::Frame { call, kind, bits, data } => {
                log(format!("frame type {kind}, {bits} bits, call {}: {}", short_id(call), hex_limit(data, 128)));
            }
            Message::Error { kind, data } => log(format!("SERVER ERROR type {kind}: {}", hex_limit(data, 128))),
            // Answers to our own questions about stations: they come often, and the interface shows them.
            Message::Service { kind: proto::SERVICE_PROFILES, .. } => {}
            Message::Service { kind, json } => {
                let shown: String = clean(json).chars().take(500).collect();
                log(format!("service message type {kind}: {shown}"));
            }
            Message::Unknown(raw) => log(format!("unrecognised message: {}", hex_limit(raw, 128))),
        }
        None
    }
}

fn lost(e: WsError) -> Failure {
    Failure::Retry(format!("connection lost: {e}"))
}

fn would_block(e: &WsError) -> bool {
    matches!(e, WsError::Io(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

/// Queues a message. If the socket cannot take it all yet, the rest goes with a later flush.
fn send_message(socket: &mut Socket, message: Ws) -> Result<(), Failure> {
    match socket.send(message) {
        Err(e) if !would_block(&e) => Err(lost(e)),
        _ => Ok(()),
    }
}

/// Individual call control, as opposed to group calls and everything else.
fn is_call_control(m: &[u8]) -> bool {
    matches!(m, [proto::CLASS_CALL, 4..=10 | 12 | 13, ..])
}

fn send(socket: &mut Socket, m: Vec<u8>) -> Result<(), Failure> {
    send_message(socket, Ws::Binary(m.into()))
}

/// One login and connection. Returns `Ok` only when asked to stop.
fn session(
    config: &Config,
    subprotocol: &mut bool,
    stop: &AtomicBool,
    stats: &mut Stats,
    connected_for: &mut Duration,
    log: &mut dyn FnMut(String),
    events: &mut dyn FnMut(Event, &mut Vec<Vec<u8>>),
) -> Result<(), Failure> {
    let url = discover(config, log)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    log("login accepted".into());
    let mut socket = open(&url, subprotocol, stop)?;
    if stop.load(Ordering::Relaxed) {
        let _ = set_nonblocking(&socket, false);
        set_shutdown_timeout(&socket);
        let _ = socket.close(None);
        let _ = socket.flush();
        return Ok(());
    }
    log("connected".into());

    send(&mut socket, proto::subscriber(proto::SUB_REGISTER, config.issi, unix_time(), &[]))?;
    log(format!("registered ISSI {}", config.issi));
    if !config.groups.is_empty() {
        send(&mut socket, proto::subscriber(proto::SUB_AFFILIATE, config.issi, unix_time(), &config.groups))?;
        log(format!("asked to join groups {:?}", config.groups));
    }

    let started = Instant::now();
    stats.sessions += 1;
    let before = stats.connected;
    let mut state = Session { issi: config.issi, ..Session::default() };
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    let mut outbox = Vec::new();
    events(Event::Connected, &mut outbox);

    let result = 'connected: loop {
        stats.connected = before + started.elapsed();
        stats.longest = stats.longest.max(started.elapsed());
        if stop.load(Ordering::Relaxed) {
            let _ = set_nonblocking(&socket, false);
            set_shutdown_timeout(&socket);
            events(Event::Stopping, &mut outbox);
            for m in outbox.drain(..) {
                let _ = send(&mut socket, m);
            }
            let _ = send(&mut socket, proto::subscriber(proto::SUB_DEREGISTER, config.issi, unix_time(), &[]));
            let _ = socket.close(None);
            let _ = socket.flush();
            log("deregistered and closed".into());
            break Ok(());
        }
        if heard.elapsed() > config.silence_limit {
            break Err(Failure::Retry(format!("nothing heard for {} s", heard.elapsed().as_secs())));
        }
        if pinged.elapsed() >= config.ping_every {
            pinged = Instant::now();
            if let Err(e) = send_message(&mut socket, Ws::Ping(Default::default())) {
                break Err(e);
            }
        }
        events(Event::Tick, &mut outbox);
        for m in outbox.drain(..) {
            if config.trace && is_call_control(&m) {
                log(format!("  sent: {}", hex_limit(&m, 128)));
            }
            if let Err(e) = send(&mut socket, m) {
                break 'connected Err(e);
            }
        }
        match socket.flush() {
            Err(e) if !would_block(&e) => break Err(lost(e)),
            _ => {}
        }
        match socket.read() {
            Ok(received) => {
                heard = Instant::now();
                match received {
                    Ws::Binary(bytes) => {
                        stats.messages += 1;
                        if config.trace && is_call_control(&bytes) {
                            log(format!("  received: {}", hex_limit(&bytes, 128)));
                        }
                        let message = proto::parse(&bytes);
                        let reply = state.handle(&message, stats, log);
                        outbox.extend(reply);
                        events(Event::Received(&message), &mut outbox);
                    }
                    Ws::Text(t) => {
                        let shown: String = clean(t.as_str()).chars().take(500).collect();
                        log(format!("text frame from server: {shown}"));
                    }
                    Ws::Close(frame) => {
                        let why = frame.map(|f| format!("{} {}", f.code, clean(f.reason.as_str())));
                        break Err(Failure::Retry(format!("server closed the connection {}", why.unwrap_or_default())));
                    }
                    _ => {}
                }
            }
            Err(e) if would_block(&e) => thread::sleep(IDLE),
            Err(e) => break Err(lost(e)),
        }
    };
    outbox.clear();
    events(Event::Disconnected, &mut outbox);
    *connected_for = started.elapsed();
    log(format!("session lasted {} s", connected_for.as_secs()));
    result
}

/// Stays logged in until `stop` is set, reconnecting after failures.
pub fn run(
    config: &Config,
    stop: &AtomicBool,
    stats: &mut Stats,
    log: &mut dyn FnMut(String),
    events: &mut dyn FnMut(Event, &mut Vec<Vec<u8>>),
) -> Result<(), String> {
    const FIRST: Duration = Duration::from_secs(2);
    const MOST: Duration = Duration::from_secs(60);
    let mut wait = FIRST;
    let mut subprotocol = true;
    while !stop.load(Ordering::Relaxed) {
        let mut connected_for = Duration::ZERO;
        match session(config, &mut subprotocol, stop, stats, &mut connected_for, log, events) {
            Ok(()) => break,
            Err(Failure::Fatal(why)) => return Err(why),
            Err(Failure::Retry(why)) => {
                // A session that held for a minute earns a quick first retry.
                if connected_for > Duration::from_secs(60) {
                    wait = FIRST;
                }
                log(format!("{why}; trying again in {} s", wait.as_secs()));
                let until = Instant::now() + wait;
                while Instant::now() < until && !stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(100));
                }
                wait = (wait * 2).min(MOST);
            }
        }
    }
    Ok(())
}
