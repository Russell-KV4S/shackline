//! One session with a Cast device: open its control channel, start its own media
//! player, point that at our audio, and keep the two going until told to stop.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::{Value, json};
use shackline_core::voice::SAMPLE_RATE;

use super::proto::{self, CONNECTION, HEARTBEAT, MEDIA, Message, RECEIVER};
use super::serve::Server;

/// Google's own media player, on every Cast device without registering anything.
const PLAYER: &str = "CC1AD845";
const US: &str = "sender-0";
const DEVICE: &str = "receiver-0";
const CONNECT: Duration = Duration::from_secs(8);
/// How long the device has to start the player, and then to ask for the audio.
const STARTING: Duration = Duration::from_secs(20);
const PING: Duration = Duration::from_secs(5);
const SILENT_TOO_LONG: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_millis(20);
const GOODBYE: Duration = Duration::from_millis(500);

/// What the session needs from outside.
pub trait Feed {
    /// The next `count` samples to send, silence where nothing has been received.
    fn take(&mut self, count: usize) -> Vec<i16>;
    /// Whether the device should be silent now.
    fn quiet(&mut self) -> bool;
    /// The device has begun, or stopped, playing.
    fn playing(&mut self, on: bool);
    /// Shown under the program's name on a device with a screen.
    fn subtitle(&self) -> String;
}

/// Cast devices show a certificate of their own making, which no authority vouches
/// for, so it cannot be checked. This is used for the device on the local network
/// and for nothing else: the connection to the radio network checks certificates
/// as always. The device must still prove it holds the key for what it shows.
#[derive(Debug)]
struct AnyDevice(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyDevice {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signed: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, signed, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signed: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, signed, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

type Tls = StreamOwned<ClientConnection, TcpStream>;

fn open(address: SocketAddr, stop: &AtomicBool) -> Result<Tls, String> {
    let unreachable = |e: std::io::Error| format!("cannot reach the device: {e}");
    let mut socket = TcpStream::connect_timeout(&address, CONNECT).map_err(unreachable)?;
    socket.set_read_timeout(Some(CONNECT)).map_err(unreachable)?;
    socket.set_write_timeout(Some(CONNECT)).map_err(unreachable)?;
    // The same provider the rest of the program uses.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyDevice(provider)))
        .with_no_client_auth();
    let mut tls = ClientConnection::new(Arc::new(config), ServerName::from(address.ip())).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + CONNECT;
    while tls.is_handshaking() {
        if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return Err("stopped".into());
        }
        tls.complete_io(&mut socket).map_err(unreachable)?;
    }
    // From here on reads only wait a moment, so that audio keeps flowing.
    socket.set_read_timeout(Some(TICK)).map_err(unreachable)?;
    Ok(StreamOwned::new(tls, socket))
}

struct Channel {
    tls: Tls,
    arrived: Vec<u8>,
    request: u32,
}

impl Channel {
    fn send(&mut self, namespace: &str, destination: &str, mut body: Value) -> Result<(), String> {
        if namespace == RECEIVER || namespace == MEDIA {
            self.request += 1;
            body["requestId"] = self.request.into();
        }
        let frame = proto::encode(&Message { source: US.into(), destination: destination.into(), namespace: namespace.into(), text: body.to_string() });
        self.tls.write_all(&frame).and_then(|()| self.tls.flush()).map_err(|e| format!("the connection to the device failed: {e}"))
    }

    /// Waits a moment, then gives whatever messages have arrived.
    fn receive(&mut self) -> Result<Vec<Message>, String> {
        let mut piece = [0; 4096];
        match self.tls.read(&mut piece) {
            Ok(0) => return Err("the device closed the connection".into()),
            Ok(n) => self.arrived.extend_from_slice(&piece[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            Err(e) => return Err(format!("the connection to the device failed: {e}")),
        }
        let mut messages = Vec::new();
        while let Some(m) = proto::next(&mut self.arrived)? {
            messages.push(m);
        }
        Ok(messages)
    }
}

#[derive(Default)]
struct Session {
    /// The player once started: the session's name, and where to write to it.
    app: Option<(String, String)>,
    server: Option<Server>,
    media: Option<u64>,
    playing: bool,
    /// What the player was last told about silence.
    quiet: bool,
}

impl Session {
    fn hear(&mut self, channel: &mut Channel, m: Message, address: SocketAddr, feed: &mut dyn Feed) -> Result<(), String> {
        let Ok(body) = serde_json::from_str::<Value>(&m.text) else { return Ok(()) };
        let kind = body["type"].as_str().unwrap_or_default();
        match (m.namespace.as_str(), kind) {
            (HEARTBEAT, "PING") => channel.send(HEARTBEAT, &m.source, json!({ "type": "PONG" }))?,
            (CONNECTION, "CLOSE") if self.app.as_ref().is_some_and(|a| a.1 == m.source) => return Err("the device stopped the player".into()),
            (RECEIVER, "LAUNCH_ERROR") => return Err("the device would not start its media player".into()),
            (RECEIVER, "RECEIVER_STATUS") => {
                let apps = body["status"]["applications"].as_array().cloned().unwrap_or_default();
                if let Some((session, _)) = &self.app {
                    if !apps.iter().any(|a| a["sessionId"].as_str() == Some(session)) {
                        return Err("the device went on to something else".into());
                    }
                } else if let Some(a) = apps.iter().find(|a| a["appId"] == PLAYER)
                    && let (Some(session), Some(transport)) = (a["sessionId"].as_str(), a["transportId"].as_str())
                {
                    let here = channel.tls.sock.local_addr().map_err(|e| e.to_string())?.ip();
                    let server = Server::open(here, address.ip()).map_err(|e| format!("cannot offer the audio to the device: {e}"))?;
                    channel.send(CONNECTION, transport, json!({ "type": "CONNECT" }))?;
                    channel.send(
                        MEDIA,
                        transport,
                        json!({ "type": "LOAD", "autoplay": true, "media": {
                            "contentId": server.url, "streamType": "LIVE", "contentType": "audio/wav",
                            "metadata": { "metadataType": 0, "title": "Shackline", "subtitle": feed.subtitle() },
                        } }),
                    )?;
                    self.app = Some((session.into(), transport.into()));
                    self.server = Some(server);
                }
            }
            (MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED" | "ERROR" | "INVALID_REQUEST") if self.media.is_none() => {
                return Err("the device could not play the audio".into());
            }
            (MEDIA, "MEDIA_STATUS") => {
                for s in body["status"].as_array().into_iter().flatten() {
                    self.media = s["mediaSessionId"].as_u64().or(self.media);
                    match s["playerState"].as_str() {
                        Some("PLAYING") => self.set_playing(true, feed),
                        Some("PAUSED") => self.set_playing(false, feed),
                        Some("IDLE") if s["idleReason"].is_string() => {
                            return Err(match s["idleReason"].as_str() {
                                Some("ERROR") => "the device could not play the audio".into(),
                                _ => "playing was ended on the device".into(),
                            });
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn set_playing(&mut self, on: bool, feed: &mut dyn Feed) {
        self.playing = on;
        feed.playing(on);
    }

    /// Silences or restores the player's own sound, which leaves the device's volume alone.
    fn follow_quiet(&mut self, channel: &mut Channel, quiet: bool) -> Result<(), String> {
        if let (Some((_, transport)), Some(media)) = (&self.app, self.media)
            && quiet != self.quiet
        {
            channel.send(MEDIA, transport, json!({ "type": "SET_VOLUME", "mediaSessionId": media, "volume": { "muted": quiet } }))?;
            self.quiet = quiet;
        }
        Ok(())
    }
}

fn run_channel(channel: &mut Channel, session: &mut Session, address: SocketAddr, stop: &AtomicBool, feed: &mut dyn Feed) -> Result<(), String> {
    channel.send(CONNECTION, DEVICE, json!({ "type": "CONNECT" }))?;
    channel.send(RECEIVER, DEVICE, json!({ "type": "LAUNCH", "appId": PLAYER }))?;
    let started = Instant::now();
    let (mut pinged, mut heard) = (started, started);
    // Since when audio has been sent, and how much.
    let mut flowing: Option<(Instant, usize)> = None;
    while !stop.load(Ordering::Relaxed) {
        for m in channel.receive()? {
            heard = Instant::now();
            session.hear(channel, m, address, feed)?;
        }
        let now = Instant::now();
        if now - heard > SILENT_TOO_LONG {
            return Err("the device stopped answering".into());
        }
        if now - pinged >= PING {
            pinged = now;
            channel.send(HEARTBEAT, DEVICE, json!({ "type": "PING" }))?;
        }
        if let Some(server) = &session.server {
            server.accept();
            if server.fetched() {
                let (since, sent) = flowing.get_or_insert((now, 0));
                let due = (now - *since).as_millis() as usize * SAMPLE_RATE as usize / 1000;
                if due.saturating_sub(*sent) > SAMPLE_RATE as usize {
                    *since = now;
                    *sent = 0;
                } else if due > *sent {
                    server.send(&feed.take(due - *sent));
                    *sent = due;
                }
            }
        }
        if !session.playing && flowing.is_none() && now - started > STARTING {
            return Err(if session.app.is_none() {
                "the device did not start its media player".into()
            } else {
                "the device did not fetch the audio. Allow Shackline through Windows Firewall on private networks, and check that both are on the same network".into()
            });
        }
        session.follow_quiet(channel, feed.quiet())?;
    }
    Ok(())
}

/// Runs a session until `stop` is set, or it fails, for which the reason is given.
pub fn run(address: SocketAddr, stop: &AtomicBool, feed: &mut dyn Feed) -> Result<(), String> {
    let mut channel = Channel { tls: open(address, stop)?, arrived: Vec::new(), request: 0 };
    let mut session = Session::default();
    let result = run_channel(&mut channel, &mut session, address, stop, feed);
    feed.playing(false);
    // Leave nothing running on the device.
    if result.is_ok() {
        if let Some((id, transport)) = &session.app {
            let _ = channel.send(RECEIVER, DEVICE, json!({ "type": "STOP", "sessionId": id }));
            let _ = channel.send(CONNECTION, transport, json!({ "type": "CLOSE" }));
        }
        let _ = channel.send(CONNECTION, DEVICE, json!({ "type": "CLOSE" }));
        channel.tls.conn.send_close_notify();
        let _ = channel.tls.flush();
        let _ = channel.tls.sock.shutdown(Shutdown::Write);
        // Closing with unread data would reset the connection, and the device
        // could then throw away the request to stop before acting on it.
        let until = Instant::now() + GOODBYE;
        while Instant::now() < until && channel.receive().is_ok() {}
    }
    result
}
