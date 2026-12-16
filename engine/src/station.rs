//! Ties calls to the speaker, recordings, microphone and typed commands.

use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use shackline_core::call::{Calls, Notice, View};
use shackline_core::client::Event;
use shackline_core::proto::{self, CallId};
use shackline_core::text::{self, Texts};
use shackline_core::transmit::{Sent, Transmitter};
use shackline_core::voice::{Output, Receiver};

use crate::audio::{Microphone, Player};
use crate::library::About;
use crate::meter::Meter;
use crate::presence::{self, Profile};
use crate::record::Recorder;
use crate::{cast, hint, keyboard, say};

/// Where received audio goes.
pub struct Sinks {
    pub player: Option<Player>,
    pub recorder: Option<Recorder>,
    /// Set while transmitting, so that the speaker does not feed the microphone.
    pub mute: bool,
    /// How loud received audio is as it arrives, before the RX volume.
    pub meter: Meter,
}

impl Sinks {
    fn take(&mut self, o: Output) {
        match o {
            Output::Started { group, source, private } => {
                say(if private { format!("call: listening to {source}") } else { format!("group {group}: listening to {source}") });
                if let Some(r) = &mut self.recorder {
                    r.start(group, source, private);
                }
            }
            Output::Audio { data, samples } => {
                self.meter.take(samples, Instant::now());
                if !self.mute {
                    if let Some(p) = &mut self.player {
                        p.push(samples);
                    }
                    cast::heard(samples);
                }
                if let Some(r) = &mut self.recorder {
                    r.add(data, samples);
                }
            }
            Output::Ended { report } => {
                if let Some(p) = &mut self.player {
                    p.end();
                }
                let on = if report.private { "call".into() } else { format!("group {}", report.group) };
                say(format!(
                    "{on}: {} finished ({}): {:.2} s of audio in {} blocks, arrived over {:.2} s, longest gap {} ms, ended {} ms after the last block",
                    report.source,
                    report.why,
                    report.audio_ms() as f64 / 1000.0,
                    report.blocks,
                    report.span_ms as f64 / 1000.0,
                    report.longest_gap_ms,
                    report.tail_ms
                ));
                let controls: Vec<String> = report.controls.iter().map(|c| format!("{c:02x}")).collect();
                say(format!("  control octets [{}], unusable frames {}", controls.join(" "), report.bad_frames));
                if let Some(r) = &mut self.recorder {
                    match r.finish() {
                        Ok(Some(path)) => say(format!("  saved {}", path.display())),
                        Ok(None) => {}
                        Err(e) => say(format!("  could not save: {e}")),
                    }
                }
            }
            Output::Note(text) => say(text),
        }
    }
}

enum Source {
    Microphone(Box<Microphone>),
    /// A recording sent at the speed it would be spoken.
    File { started: Instant, sent: usize },
    /// Muted in a full duplex call: silence keeps the call up, with the microphone closed.
    Silence { started: Instant, sent: usize },
}

/// Something the user asked for, typed or pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Enter on its own: start or stop talking.
    Talk,
    Call { peer: u32, duplex: bool },
    Answer,
    HangUp,
    /// The talk button went down, or came up. In full duplex they do nothing.
    Press,
    Release,
    /// Where the talk button transmits when not in an individual call.
    SelectGroup(u32),
    /// Send a text message. `id` is the interface's own name for it.
    Text { id: u32, to: u32, group: bool, text: String },
    /// The transmit time-out, from the next transmission on.
    Limit(Duration),
    /// Whether to listen to every joined group, or only the one chosen to transmit on.
    Scan(bool),
    /// Ask the server whether these stations are on. Nothing goes on air.
    Query(Vec<u32>),
    Unknown,
}

/// What an interface shows.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Status {
    pub talk_group: Option<u32>,
    pub transmitting: bool,
    /// Whole seconds left before the time-out stops this transmission, rounded up.
    pub left: Option<u32>,
    /// The microphone is closed in a full duplex call.
    pub muted: bool,
    /// Talkgroup (or other station), source, individual call.
    pub heard: Option<(u32, u32, bool)>,
    pub call: View,
    /// How loud received audio is, 0 to 100 (a dB scale), while a station is heard.
    pub rx_level: u8,
    /// How loud what we send is, 0 to 100, while on the air with the microphone open.
    pub tx_level: u8,
}

pub fn command(line: &str) -> Command {
    let mut words = line.split_whitespace();
    let Some(first) = words.next() else { return Command::Talk };
    let rest: Vec<&str> = words.collect();
    match (first.to_ascii_lowercase().as_str(), &rest[..]) {
        ("a" | "answer", []) => Command::Answer,
        ("h" | "hang" | "hangup" | "r" | "reject", []) => Command::HangUp,
        (word @ ("c" | "call" | "d" | "duplex"), [id]) => match id.parse() {
            Ok(peer @ 1..=0xff_ffff) => Command::Call { peer, duplex: word.starts_with('d') },
            _ => Command::Unknown,
        },
        _ => Command::Unknown,
    }
}

/// Seen on TetraX: a half duplex call ends soon after nobody is talking.
const HURRY: &str = "  (a call can end after about 5 seconds with nobody talking)";

const TRY_CALLS: &str = "individual calls need --calls";

pub const CALL_HELP: &str = "calls: type  c <ID>  to call (half duplex), d <ID>  full duplex, a  answer, h  hang up or reject, then Enter. Enter alone: talk, or mute in full duplex";

pub struct Talk {
    pub transmitter: Transmitter,
    /// Where Enter transmits when not in an individual call.
    group: Option<u32>,
    /// Send this instead of the microphone.
    file: Option<Vec<i16>>,
    source: Option<Source>,
    /// Gaps reported by microphones closed during this transmission.
    gaps: u64,
    /// Muted by the user in a full duplex call.
    muted: bool,
    /// Where the present transmission goes, and when it began; and its audio so far.
    over: Option<(u32, bool, SystemTime)>,
    voice: Vec<i16>,
    /// Transmissions finished and waiting to be saved.
    recorded: Vec<(About, Vec<i16>)>,
    /// How loud what we send is, after the TX volume and the microphone options.
    meter: Meter,
}

/// Longest single recording of our own transmission (five minutes).
const LONGEST_OWN: usize = 8000 * 300;

enum Target {
    Group(u32),
    Turn(CallId, u32),
}

impl Talk {
    pub fn new(transmitter: Transmitter, group: Option<u32>, file: Option<Vec<i16>>) -> Self {
        Talk { transmitter, group, file, source: None, gaps: 0, muted: false, over: None, voice: Vec::new(), recorded: Vec::new(), meter: Meter::default() }
    }

    fn begin(&mut self, to: u32, private: bool) {
        self.over = Some((to, private, SystemTime::now()));
        self.voice.clear();
    }

    /// Sets aside what has been transmitted, to be saved.
    fn set_aside(&mut self) {
        let Some((group, private, time)) = self.over else { return };
        if !self.voice.is_empty() {
            let about = About { time, sent: true, private, group, source: 0 };
            self.recorded.push((about, std::mem::take(&mut self.voice)));
        }
    }

    /// Transmits `samples`, and keeps them for the recording.
    fn send_voice(&mut self, samples: &[i16], out: &mut Vec<Vec<u8>>) {
        self.meter.take(samples, Instant::now());
        self.transmitter.push(samples, out);
        self.voice.extend_from_slice(samples);
        if self.voice.len() >= LONGEST_OWN
            && let Some((to, private, _)) = self.over
        {
            self.set_aside();
            self.begin(to, private);
        }
    }

    fn open_source(&self, now: Instant) -> Option<Source> {
        if self.file.is_some() {
            return Some(Source::File { started: now, sent: 0 });
        }
        match Microphone::open() {
            Ok(m) => {
                say(format!("using {}", m.description));
                Some(Source::Microphone(Box::new(m)))
            }
            Err(e) => {
                say(format!("cannot transmit: {e}"));
                None
            }
        }
    }

    /// Our side of a full duplex call: the microphone stays open until mute or hang-up.
    fn open_duplex(&mut self, call: CallId, peer: u32, now: Instant) {
        let source = self.open_source(now);
        let live = source.is_some();
        self.muted = !live;
        self.source = Some(source.unwrap_or(Source::Silence { started: now, sent: 0 }));
        self.transmitter.start_duplex(call, peer, now);
        self.begin(peer, true);
        say(if live {
            hint(">>> YOUR MICROPHONE IS LIVE.", " Press Enter to mute or unmute; type h and Enter to hang up.")
        } else {
            hint("sending silence", "; press Enter to try the microphone again")
        });
    }

    fn close_source(&mut self) {
        if let Some(Source::Microphone(m)) = self.source.take() {
            self.gaps += m.gaps();
        }
    }

    fn toggle_mute(&mut self, now: Instant) {
        if self.muted {
            if let Some(source) = self.open_source(now) {
                self.source = Some(source);
                self.muted = false;
                say(">>> microphone live".into());
            }
        } else {
            self.close_source();
            self.source = Some(Source::Silence { started: now, sent: 0 });
            self.muted = true;
            say(hint("--- muted (microphone closed)", ". Press Enter to unmute"));
        }
    }

    /// Returns whether transmission began.
    fn start(&mut self, target: Target, now: Instant, out: &mut Vec<Vec<u8>>) -> bool {
        let Some(source) = self.open_source(now) else { return false };
        self.source = Some(source);
        let to = match target {
            Target::Group(group) => {
                self.transmitter.start(group, uuid::Uuid::new_v4().into_bytes(), now, out);
                self.begin(group, false);
                format!("on group {group}")
            }
            Target::Turn(call, peer) => {
                self.transmitter.start_turn(call, peer, now, out);
                self.begin(peer, true);
                format!("to {peer}")
            }
        };
        say(hint(&format!(">>> TRANSMITTING {to}"), ". Press Enter to stop."));
        true
    }

    /// Moves audio from the source into messages; true once a file has all gone.
    fn feed(&mut self, now: Instant, out: &mut Vec<Vec<u8>>) -> bool {
        match &mut self.source {
            Some(Source::Microphone(m)) => {
                let heard = m.read();
                self.send_voice(&heard, out);
                false
            }
            Some(Source::File { started, sent }) => {
                let file = self.file.as_deref().unwrap_or_default();
                let length = file.len();
                let due = ((now.duration_since(*started).as_millis() as usize) * 8).min(length);
                let next = file[*sent..due].to_vec();
                *sent = due;
                self.send_voice(&next, out);
                if due < length {
                    return false;
                }
                if !self.transmitter.duplex() {
                    return true;
                }
                say("end of file; sending silence".into());
                self.source = Some(Source::Silence { started: now, sent: 0 });
                false
            }
            Some(Source::Silence { started, sent }) => {
                let due = (now.duration_since(*started).as_millis() as usize).saturating_mul(8);
                let delta = due.saturating_sub(*sent);
                if delta > 8000 {
                    *started = now;
                    *sent = 0;
                    self.transmitter.push(&[0; 480], out);
                } else if delta > 0 {
                    self.transmitter.push(&vec![0; delta], out);
                    *sent = due;
                }
                false
            }
            None => false,
        }
    }

    /// Ends a transmission properly, if there is one.
    fn stop(&mut self, why: &str, out: &mut Vec<Vec<u8>>) {
        let sent = self.transmitter.stop(out);
        self.finished(sent, why);
    }

    /// Ends a transmission without sending anything more.
    fn abort(&mut self, why: &str) {
        let sent = self.transmitter.abort();
        self.finished(sent, why);
    }

    fn finished(&mut self, sent: Option<Sent>, why: &str) {
        self.close_source();
        self.meter.clear();
        let gaps = std::mem::take(&mut self.gaps);
        self.set_aside();
        self.over = None;
        let Some(sent) = sent else { return };
        let level = u32::from(sent.peak) * 100 / 32767;
        let to = if sent.private { format!("to {}", sent.to) } else { format!("to group {}", sent.to) };
        say(format!("<<< stopped transmitting ({why}): {:.2} s {to}, loudest sample {level}%", sent.seconds()));
        if sent.blocks > 0 && sent.peak < 500 {
            say("  that was almost silent: check the microphone and its privacy setting".into());
        }
        if gaps > 0 {
            say(format!("  the system reported {gaps} short gap(s) in the microphone audio"));
        }
    }
}

pub struct Station {
    pub receiver: Receiver,
    pub sinks: Sinks,
    pub talk: Option<Talk>,
    /// Present when individual calls are allowed.
    pub calls: Option<Calls>,
    /// A station to call as soon as we are connected, once.
    pub dial: Option<(u32, bool)>,
    /// What the user asks for; absent when nothing may be transmitted.
    pub keys: Option<mpsc::Receiver<Command>>,
    pub texts: Texts,
    /// Listen to every joined group. Otherwise only to the one chosen to transmit on.
    pub scan: bool,
    /// News of text messages, for an interface to take.
    pub notes: Vec<text::Note>,
    /// What the server said about stations we asked about, for an interface to take.
    pub profiles: Vec<Profile>,
}

/// Most notes kept for a program that never takes them.
const NOTES: usize = 200;

impl Station {
    pub fn status(&self, now: Instant) -> Status {
        let talk = self.talk.as_ref();
        let transmitting = talk.is_some_and(|t| t.transmitter.active());
        let muted = talk.is_some_and(|t| t.transmitter.duplex() && t.muted);
        let heard = self.receiver.hearing(now);
        Status {
            talk_group: talk.and_then(|t| t.group),
            transmitting,
            left: talk.and_then(|t| t.transmitter.remaining(now)).map(|d| d.as_millis().div_ceil(1000) as u32),
            muted,
            heard,
            call: self.calls.as_ref().map(Calls::view).unwrap_or_default(),
            rx_level: if heard.is_some() { self.sinks.meter.percent(now) } else { 0 },
            tx_level: match talk {
                Some(t) if transmitting && !muted => t.meter.percent(now),
                _ => 0,
            },
        }
    }

    pub fn handle(&mut self, event: Event, out: &mut Vec<Vec<u8>>) {
        let now = Instant::now();
        match event {
            Event::Connected => {
                let queued: Vec<Command> = self.keys.iter().flat_map(|k| k.try_iter()).collect();
                for c in queued {
                    match c {
                        Command::SelectGroup(_) | Command::Limit(_) | Command::Scan(_) => self.command(c, now, out),
                        Command::Text { id, .. } => self.note(text::Note::Failed { id, why: "not connected".into() }),
                        Command::Press | Command::Release | Command::Talk | Command::Call { .. } | Command::Answer | Command::HangUp | Command::Query(_) | Command::Unknown => {}
                    }
                }
                if keyboard() {
                    if let Some(group) = self.talk.as_ref().and_then(|t| t.group) {
                        say(format!("press Enter to talk on group {group}"));
                    }
                    if self.calls.is_some() {
                        say(CALL_HELP.into());
                    }
                }
                if let Some((peer, duplex)) = self.dial.take() {
                    self.call(peer, duplex, now, out);
                }
            }
            Event::Received(message) => {
                if let Some(t) = &mut self.talk
                    && !matches!(message, proto::Message::CallEnd { state: proto::RELEASE, .. } if t.transmitter.in_call())
                    && t.transmitter.interrupted_by(message)
                {
                    t.abort("the server gave the channel away");
                    if let Some(c) = &mut self.calls {
                        c.set_talking(false);
                    }
                }
                if let Some(n) = self.texts.message(message, uuid::Uuid::new_v4().into_bytes(), out) {
                    self.note(n);
                }
                if let proto::Message::Service { kind: proto::SERVICE_PROFILES, json } = message {
                    self.profiles.extend(presence::profiles(json));
                    let extra = self.profiles.len().saturating_sub(presence::MOST * 4);
                    self.profiles.drain(..extra);
                }
                let mut notices = Vec::new();
                if let Some(c) = &mut self.calls {
                    c.message(message, now, out, &mut notices);
                } else if let proto::Message::CallSetup { state: proto::SETUP_REQUEST, source, .. } = message {
                    say(hint(&format!("{source} is calling"), "; start with --calls to be able to answer"));
                }
                for n in notices {
                    self.notice(n, now);
                }
                let Station { receiver, sinks, .. } = self;
                receiver.message(message, now, &mut |o| sinks.take(o));
            }
            Event::Tick => {
                let typed: Vec<Command> = self.keys.iter().flat_map(|k| k.try_iter()).collect();
                for c in typed {
                    self.command(c, now, out);
                }
                let mut notices = Vec::new();
                if let Some(c) = &mut self.calls {
                    c.tick(now, out, &mut notices);
                }
                for n in notices {
                    self.notice(n, now);
                }
                if let Some(t) = &mut self.talk
                    && t.transmitter.active()
                {
                    let done = t.feed(now, out);
                    if done || t.transmitter.overdue(now) {
                        t.stop(if done { "end of file" } else { "time-out timer" }, out);
                        if let Some(c) = &mut self.calls {
                            c.set_talking(false);
                        }
                    }
                }
                let Station { receiver, sinks, .. } = self;
                receiver.tick(now, &mut |o| sinks.take(o));
            }
            Event::Stopping => {
                if let Some(t) = &mut self.talk {
                    t.stop("closing", out);
                }
                if let Some(n) = self.calls.as_mut().and_then(|c| c.hang_up(out)) {
                    self.notice(n, now);
                }
            }
            Event::Disconnected => {
                if let Some(t) = &mut self.talk {
                    t.abort("connection lost");
                }
                if let Some(n) = self.calls.as_mut().and_then(Calls::lost) {
                    self.notice(n, now);
                }
                let Station { receiver, sinks, .. } = self;
                receiver.finish("disconnected", now, &mut |o| sinks.take(o));
            }
        }
        self.save_own();
        // The speaker is silenced while we talk, except in full duplex (use a headset).
        let live_half_duplex = self.talk.as_ref().is_some_and(|t| t.transmitter.active() && !t.transmitter.duplex());
        self.sinks.mute = live_half_duplex;
        crate::audio::set_on_air(live_half_duplex);
    }

    /// Saves what we have finished transmitting.
    fn save_own(&mut self) {
        let Some(talk) = &mut self.talk else { return };
        for (mut about, samples) in talk.recorded.drain(..) {
            about.source = talk.transmitter.issi();
            if let Some(r) = &self.sinks.recorder
                && let Err(e) = r.sent(about, &samples)
            {
                say(format!("could not save what you sent: {e}"));
            }
        }
    }

    fn command(&mut self, command: Command, now: Instant, out: &mut Vec<Vec<u8>>) {
        match command {
            Command::Talk => self.toggle_talk(now, out),
            Command::Press | Command::Release => {
                let Some(t) = &self.talk else { return };
                if !t.transmitter.duplex() && t.transmitter.active() == (command == Command::Release) {
                    self.toggle_talk(now, out);
                }
            }
            Command::SelectGroup(group) => {
                let Some(t) = &mut self.talk else { return };
                if t.transmitter.active() && !t.transmitter.in_call() {
                    t.stop("changed talkgroup", out);
                }
                t.group = Some(group);
                self.tune(now);
            }
            Command::Call { peer, duplex } => self.call(peer, duplex, now, out),
            Command::Answer => {
                let Some(c) = &mut self.calls else { return say(TRY_CALLS.into()) };
                if !c.ringing_here() {
                    return say("no call to answer".into());
                }
                // Finish any group transmission before taking the call.
                if let Some(t) = &mut self.talk {
                    t.stop("answering a call", out);
                }
                match c.answer(now, out) {
                    Ok(()) => say("answering".into()),
                    Err(e) => say(e.into()),
                }
            }
            Command::HangUp => {
                let Some(c) = &mut self.calls else { return say(TRY_CALLS.into()) };
                if c.idle() {
                    return say("no call to hang up".into());
                }
                if c.connected().is_some()
                    && let Some(t) = &mut self.talk
                {
                    t.stop("hanging up", out);
                }
                if let Some(n) = c.hang_up(out) {
                    self.notice(n, now);
                }
            }
            Command::Text { id, to, group, text } => {
                let n = self.texts.send(id, to, group, &text, uuid::Uuid::new_v4().into_bytes(), out);
                match &n {
                    text::Note::Failed { why, .. } => say(format!("message not sent: {why}")),
                    _ => say(format!("text message sent to {to}")),
                }
                self.note(n);
            }
            Command::Limit(limit) => {
                if let Some(t) = &mut self.talk {
                    t.transmitter.set_limit(limit);
                }
            }
            Command::Scan(on) => {
                self.scan = on;
                self.tune(now);
            }
            Command::Query(mut ids) => {
                ids.retain(|id| (1..=0xff_ffff).contains(id));
                ids.sort_unstable();
                ids.dedup();
                ids.truncate(presence::MOST);
                if !ids.is_empty() {
                    out.push(proto::query_subscribers(&ids));
                }
            }
            Command::Unknown => say(if self.calls.is_some() { CALL_HELP.into() } else { "press Enter alone to talk".into() }),
        }
    }

    /// Tells the receiver which groups to play.
    pub fn tune(&mut self, now: Instant) {
        let only = if self.scan { None } else { Some(self.talk.as_ref().and_then(|t| t.group).unwrap_or(0)) };
        let Station { receiver, sinks, .. } = self;
        receiver.listen_only(only, now, &mut |o| sinks.take(o));
    }

    fn note(&mut self, note: text::Note) {
        if self.notes.len() >= NOTES {
            self.notes.remove(0);
        }
        self.notes.push(note);
    }

    fn call(&mut self, peer: u32, duplex: bool, now: Instant, out: &mut Vec<Vec<u8>>) {
        let Some(c) = &mut self.calls else { return say(TRY_CALLS.into()) };
        if !c.idle() {
            return say(hint("already in a call", "; type h to hang up first"));
        }
        if let Some(t) = &mut self.talk {
            t.stop("making a call", out);
        }
        match c.dial(peer, uuid::Uuid::new_v4().into_bytes(), duplex, now, out) {
            Ok(()) if duplex => say(hint(&format!("calling {peer} in full duplex: your microphone opens when they answer. Use a headset."), " (h and Enter to give up)")),
            Ok(()) => say(hint(&format!("calling {peer} ..."), " (h and Enter to give up)")),
            Err(e) => say(format!("cannot call: {e}")),
        }
    }

    fn toggle_talk(&mut self, now: Instant, out: &mut Vec<Vec<u8>>) {
        let Some(t) = &mut self.talk else { return };
        if t.transmitter.duplex() {
            t.feed(now, out);
            return t.toggle_mute(now);
        }
        if t.transmitter.active() {
            t.feed(now, out);
            t.stop(if keyboard() { "Enter" } else { "released" }, out);
            if let Some(c) = &mut self.calls {
                c.set_talking(false);
                if c.connected().is_some() {
                    say(HURRY.into());
                }
            }
            return;
        }
        if let Some(c) = &mut self.calls
            && !c.idle()
        {
            match c.may_talk() {
                Ok((call, peer)) => {
                    // Close the recording of their last turn before ours.
                    let sinks = &mut self.sinks;
                    self.receiver.finish("your turn", now, &mut |o| sinks.take(o));
                    if t.start(Target::Turn(call, peer), now, out) {
                        c.set_talking(true);
                    }
                }
                Err(e) if c.ringing_here() => say(hint(e, "; type a and Enter to answer")),
                Err(e) => say(e.into()),
            }
            return;
        }
        match t.group {
            Some(group) if self.receiver.busy(group, now) => say(format!("group {group} is busy; wait for the other station to finish")),
            Some(group) => {
                t.start(Target::Group(group), now, out);
            }
            None => say(hint("not in a call, and no talkgroup chosen: nothing to talk to", " (--talk)")),
        }
    }

    fn notice(&mut self, notice: Notice, now: Instant) {
        let Station { receiver, sinks, talk, .. } = self;
        match notice {
            Notice::Ringing { peer } => say(format!("{peer} is ringing")),
            Notice::Incoming { peer, duplex: false } => {
                crate::replay::stop();
                say(hint(&format!("{}*** INCOMING CALL from {peer}", bell()), ": type a and Enter to answer, h and Enter to reject"));
            }
            Notice::Incoming { peer, duplex: true } => {
                crate::replay::stop();
                say(hint(&format!("{}*** INCOMING FULL DUPLEX CALL from {peer}", bell()), ": type a and Enter to answer, h and Enter to reject"));
                say("  answering opens your microphone for the whole call; use a headset".into());
            }
            Notice::Connected { call, peer, duplex } => {
                receiver.enter_private(call, peer, now, &mut |o| sinks.take(o));
                if let Some(p) = &mut sinks.player {
                    p.set_conversation(duplex);
                }
                if duplex {
                    say(format!("*** CONNECTED to {peer}, full duplex"));
                    if let Some(t) = talk {
                        t.open_duplex(call, peer, now);
                    }
                } else {
                    say(hint(&format!("*** CONNECTED to {peer}"), ". Enter starts and stops talking; h and Enter hangs up"));
                    say(HURRY.into());
                }
            }
            Notice::TheyTalk { peer } => say(format!("{peer} has the turn")),
            Notice::TurnOver { call: _ } => {
                receiver.finish("turn over", now, &mut |o| sinks.take(o));
                say(hint("your turn", ": press Enter to talk"));
                say(HURRY.into());
            }
            Notice::Yield => {
                if let Some(t) = talk {
                    t.abort("the other side took the turn");
                }
            }
            Notice::Refused => {
                if let Some(t) = talk {
                    t.abort("the network refused the turn");
                }
            }
            Notice::Ended { call: _, peer, why } => {
                // A group transmission carries on if a call merely stopped ringing.
                if let Some(t) = talk
                    && t.transmitter.in_call()
                {
                    t.abort("call ended");
                }
                receiver.leave_private(now, &mut |o| sinks.take(o));
                if let Some(p) = &mut sinks.player {
                    p.set_conversation(false);
                }
                say(format!("*** call with {peer} ended: {why}"));
            }
            Notice::Info(text) => say(text),
        }
    }
}

/// The control character that sounds a terminal's bell.
fn bell() -> &'static str {
    if keyboard() { "\u{7}" } else { "" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_commands() {
        assert_eq!(command(""), Command::Talk);
        assert_eq!(command("  "), Command::Talk);
        assert_eq!(command("c 2345678"), Command::Call { peer: 2345678, duplex: false });
        assert_eq!(command("d 2345678"), Command::Call { peer: 2345678, duplex: true });
        assert_eq!(command("A"), Command::Answer);
        assert_eq!(command("h"), Command::HangUp);
        for wrong in ["c", "c abc", "c 0", "c 99999999", "x", "a b"] {
            assert_eq!(command(wrong), Command::Unknown, "{wrong}");
        }
    }

    #[test]
    fn connected_applies_settings_and_drops_ptt() {
        struct Noop;
        impl shackline_core::voice::SpeechDecoder for Noop {
            fn reset(&mut self) {}
            fn decode(&mut self, _: &[u8; shackline_core::voice::FRAME_BITS], _: bool) -> [i16; shackline_core::voice::FRAME_SAMPLES] {
                [0; shackline_core::voice::FRAME_SAMPLES]
            }
        }
        impl shackline_core::voice::SpeechEncoder for Noop {
            fn reset(&mut self) {}
            fn encode(&mut self, _: &[i16; shackline_core::voice::FRAME_SAMPLES]) -> [u8; shackline_core::voice::FRAME_BITS] {
                [0; shackline_core::voice::FRAME_BITS]
            }
        }

        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Command::SelectGroup(9990)).unwrap();
        tx.send(Command::Limit(Duration::from_secs(90))).unwrap();
        tx.send(Command::Scan(false)).unwrap();
        tx.send(Command::Press).unwrap();
        tx.send(Command::Text { id: 42, to: 1234567, group: false, text: "hi".into() }).unwrap();

        let mut station = Station {
            receiver: Receiver::new(Box::new(Noop)),
            sinks: Sinks { player: None, recorder: None, mute: false, meter: Meter::default() },
            talk: Some(Talk::new(Transmitter::new(Box::new(Noop), 1111111, Duration::from_secs(60)), Some(91), None)),
            calls: None,
            dial: None,
            keys: Some(rx),
            texts: Texts::new(1111111),
            scan: true,
            notes: Vec::new(),
            profiles: Vec::new(),
        };
        let mut out = Vec::new();
        station.handle(Event::Connected, &mut out);
        assert_eq!(station.talk.as_ref().unwrap().group, Some(9990));
        assert!(!station.scan);
        assert!(!station.talk.as_ref().unwrap().transmitter.active());
        assert!(out.is_empty());
        assert_eq!(station.notes.len(), 1);
        assert!(matches!(&station.notes[0], text::Note::Failed { id: 42, .. }));
    }
}
