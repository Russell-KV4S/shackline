//! A connection that runs by itself, for an interface to start, instruct and ask
//! about. It has its own thread, which owns the codec and the audio devices.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver as Queue, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use shackline_codec::{Decoder, Encoder};
use shackline_core::call::{Calls, Phase};
use shackline_core::client::{self, Config, Event, Stats};
use shackline_core::text::{Note, Texts};
use shackline_core::transmit::Transmitter;
use shackline_core::voice::Receiver;

use crate::presence::{self, Profile};
use crate::station::{Command, Sinks, Station, Status, Talk};
use crate::{audio, cast, record, replay, say, set_log_sink, store};

/// Why nothing connects before the codec is built.
pub const NO_VOICE: &str = "voice is not set up yet";
/// Most messages kept for an interface that is slow to ask.
const LOG: usize = 500;
/// How long a new connection waits for the previous one to let go of the codec.
const PREVIOUS: Duration = Duration::from_secs(40);
/// How long stopping waits for a goodbye to the server.
const GOODBYE: Duration = Duration::from_secs(3);

pub struct Options {
    pub server: String,
    pub issi: u32,
    /// See `Config::essid`.
    pub essid: Option<u8>,
    pub password: String,
    pub groups: Vec<u32>,
    pub talk: Option<u32>,
    /// Where to save calls, if at all.
    pub record: Option<PathBuf>,
    pub play: bool,
    /// The transmit time-out timer.
    pub limit: Duration,
    /// See `Station::scan`.
    pub scan: bool,
    /// For testing: transmit this audio instead of the microphone.
    pub send: Option<Vec<i16>>,
    /// Put the password in the secure store once the server has accepted it.
    pub remember: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Link {
    #[default]
    Connecting,
    Online,
    Stopped,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub link: Link,
    /// Why it stopped, if it did so by itself.
    pub error: Option<String>,
    pub status: Status,
    /// Messages since the last time of asking.
    pub log: Vec<String>,
    /// News of text messages since then.
    pub texts: Vec<Note>,
    /// What the server said since then about stations asked about.
    pub profiles: Vec<Profile>,
}

#[derive(Default)]
struct Shared {
    link: Link,
    error: Option<String>,
    status: Status,
    log: VecDeque<String>,
    texts: Vec<Note>,
    profiles: Vec<Profile>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

pub struct Engine {
    generation: u64,
    stop: Arc<AtomicBool>,
    keys: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
    thread: JoinHandle<()>,
}

impl Engine {
    pub fn start(options: Options) -> Result<Engine, String> {
        if !(1_000_000..=9_999_999).contains(&options.issi) {
            return Err("the DMR ID must be 7 digits; an ESSID goes in its own box".into());
        }
        if options.essid.is_some_and(|e| !(1..=99).contains(&e)) {
            return Err("an ESSID is a number from 01 to 99".into());
        }
        if options.password.is_empty() {
            return Err("a password is needed".into());
        }
        if options.groups.iter().chain(&options.talk).any(|&g| g == 0 || g > 0xff_ffff) {
            return Err("a talkgroup number must be between 1 and 16777215".into());
        }
        let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let sink = shared.clone();
        set_log_sink(Some(Box::new(move |line| {
            if GENERATION.load(Ordering::Acquire) != generation {
                return;
            }
            let mut s = lock(&sink);
            if s.log.len() >= LOG {
                s.log.pop_front();
            }
            s.log.push_back(line);
        })));
        let (keys, typed) = mpsc::channel();
        let (flag, state) = (stop.clone(), shared.clone());
        let thread = thread::Builder::new()
            .name("shackline".into())
            .spawn(move || {
                let _end = End(state.clone(), generation);
                if let Err(why) = run(options, typed, &flag, &state) {
                    say(format!("stopped: {why}"));
                    lock(&state).error = Some(why);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Engine { generation, stop, keys, shared, thread })
    }

    pub fn command(&self, command: Command) {
        // Fails only once the thread has ended, which the interface is told anyway.
        let _ = self.keys.send(command);
    }

    pub fn poll(&self) -> Snapshot {
        let mut s = lock(&self.shared);
        Snapshot { link: s.link, error: s.error.clone(), status: s.status, log: s.log.drain(..).collect(), texts: std::mem::take(&mut s.texts), profiles: std::mem::take(&mut s.profiles) }
    }

    /// Ends transmissions and calls, deregisters and closes. If the server cannot be
    /// reached the thread is left to finish by itself.
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let until = Instant::now() + GOODBYE;
        while !self.thread.is_finished() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        }
        if GENERATION.load(Ordering::Acquire) == self.generation {
            set_log_sink(Some(Box::new(|_| {})));
        }
    }
}

/// Marks the connection as stopped however its thread ends.
struct End(Arc<Mutex<Shared>>, u64);

impl Drop for End {
    fn drop(&mut self) {
        if GENERATION.load(Ordering::Acquire) == self.1 {
            replay::on_air(false);
            cast::on_air(false, false);
            audio::set_on_air(false);
        }
        let mut s = lock(&self.0);
        s.link = Link::Stopped;
        s.status = Status::default();
        if thread::panicking() {
            s.error = Some("the program hit a fault and the connection stopped".into());
        }
    }
}

fn codec(stop: &AtomicBool) -> Result<Option<(Decoder, Encoder)>, String> {
    if !shackline_codec::ready() {
        return Err(NO_VOICE.into());
    }
    let until = Instant::now() + PREVIOUS;
    while !stop.load(Ordering::Relaxed) {
        if let (Some(decoder), Some(encoder)) = (Decoder::new(), Encoder::new()) {
            return Ok(Some((decoder, encoder)));
        }
        if Instant::now() >= until {
            return Err("the speech codec is still in use; restart the program".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(None)
}

fn run(options: Options, typed: Queue<Command>, stop: &AtomicBool, shared: &Mutex<Shared>) -> Result<(), String> {
    let Some((decoder, encoder)) = codec(stop)? else { return Ok(()) };
    let mut groups = options.groups;
    if let Some(g) = options.talk
        && !groups.contains(&g)
    {
        groups.push(g);
    }
    let config = Config {
        server: options.server,
        issi: options.issi,
        essid: options.essid,
        password: options.password,
        groups,
        trace: false,
        ping_every: Duration::from_secs(15),
        silence_limit: Duration::from_secs(45),
    };
    let player = options.play.then(audio::Player::open).and_then(|p| match p {
        Ok(p) => {
            p.obey_mute();
            say(format!("playing on {}", p.description));
            Some(p)
        }
        Err(e) => {
            say(format!("no audio playback: {e}"));
            None
        }
    });
    if let Some(folder) = &options.record
        && !store::load().no_recordings
    {
        say(format!("recording calls to {}", folder.display()));
    }
    let transmitter = Transmitter::new(Box::new(encoder), config.issi, options.limit);
    let mut station = Station {
        receiver: Receiver::new(Box::new(decoder)),
        sinks: Sinks { player, recorder: options.record.map(record::Recorder::indexed), mute: false, meter: Default::default() },
        talk: Some(Talk::new(transmitter, options.talk, options.send)),
        calls: Some(Calls::new(config.issi)),
        dial: None,
        keys: Some(typed),
        texts: Texts::new(config.issi),
        scan: options.scan,
        notes: Vec::new(),
        profiles: Vec::new(),
    };
    station.tune(Instant::now());
    say(format!("connecting to {} as {}", config.server, config.login_name()));
    let mut remember = options.remember;
    let mut was_live = false;
    let mut was_open = (false, false);
    client::run(&config, stop, &mut Stats::default(), &mut say, &mut |event, out| {
        let link = match event {
            Event::Connected => {
                if std::mem::take(&mut remember) {
                    match store::set_password(config.issi, &config.password) {
                        Ok(()) => say("password saved in the system's secure store".into()),
                        Err(e) => say(format!("could not save the password: {e}")),
                    }
                }
                Some(Link::Online)
            }
            Event::Disconnected => Some(Link::Connecting),
            _ => None,
        };
        station.handle(event, out);
        let status = station.status(Instant::now());
        // A replay must not be picked up and transmitted.
        let live = status.transmitting && !status.muted;
        if live != std::mem::replace(&mut was_live, live) {
            replay::on_air(live);
        }
        // Nor may a cast device be.
        let open = (live, status.call.duplex && status.call.phase == Phase::Connected);
        if open != std::mem::replace(&mut was_open, open) {
            cast::on_air(open.0, open.1);
        }
        let mut s = lock(shared);
        s.status = status;
        s.texts.append(&mut station.notes);
        s.profiles.append(&mut station.profiles);
        let extra = s.profiles.len().saturating_sub(presence::MOST * 4);
        s.profiles.drain(..extra);
        if s.texts.len() > LOG {
            let extra = s.texts.len() - LOG;
            s.texts.drain(..extra);
        }
        if let Some(link) = link {
            s.link = link;
        }
    })
}
