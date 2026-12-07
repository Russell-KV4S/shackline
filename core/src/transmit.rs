//! Transmission: turns microphone audio into the messages of one "over" on a
//! talkgroup, a turn in a half duplex call, or our side of a full duplex call.

use std::time::{Duration, Instant};

use crate::proto::{self, CallId, Message};
use crate::voice::{FRAME_SAMPLES, SAMPLE_RATE, SpeechEncoder, pack};

const BLOCK_SAMPLES: usize = 2 * FRAME_SAMPLES;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sent {
    /// The talkgroup, or for an individual call the other station.
    pub to: u32,
    pub private: bool,
    pub blocks: u32,
    /// Largest sample value heard, to show whether the microphone works.
    pub peak: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Group,
    Turn,
    /// Full duplex: no messages to start or end, and no time-out (the call has its own).
    Duplex,
}

struct Over {
    call: CallId,
    to: u32,
    kind: Kind,
    started: Instant,
    /// The time-out this transmission began with.
    limit: Duration,
    pending: Vec<i16>,
    blocks: u32,
    peak: u16,
}

pub struct Transmitter {
    encoder: Box<dyn SpeechEncoder>,
    issi: u32,
    /// The transmit time-out timer.
    limit: Duration,
    over: Option<Over>,
}

impl Transmitter {
    pub fn new(encoder: Box<dyn SpeechEncoder>, issi: u32, limit: Duration) -> Self {
        Transmitter { encoder, issi, limit, over: None }
    }

    /// Our own ID.
    pub fn issi(&self) -> u32 {
        self.issi
    }

    /// Changes the time-out for transmissions begun from now on.
    pub fn set_limit(&mut self, limit: Duration) {
        self.limit = limit;
    }

    /// How long this transmission may still last; nothing if there is none, or in
    /// full duplex, where only the call itself is timed.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        let over = self.over.as_ref().filter(|o| o.kind != Kind::Duplex)?;
        Some(over.limit.saturating_sub(now.duration_since(over.started)))
    }

    /// Whether we are sending in an individual call.
    pub fn in_call(&self) -> bool {
        self.over.as_ref().is_some_and(|o| o.kind != Kind::Group)
    }

    pub fn duplex(&self) -> bool {
        self.over.as_ref().is_some_and(|o| o.kind == Kind::Duplex)
    }

    pub fn active(&self) -> bool {
        self.over.is_some()
    }

    /// Starts a transmission on a talkgroup, under a new call identifier.
    pub fn start(&mut self, group: u32, call: CallId, now: Instant, out: &mut Vec<Vec<u8>>) {
        if self.over.is_none() {
            out.push(proto::group_tx(&call, self.issi, group));
            self.begin(call, group, Kind::Group, now);
        }
    }

    /// Takes our turn in a connected individual call.
    pub fn start_turn(&mut self, call: CallId, peer: u32, now: Instant, out: &mut Vec<Vec<u8>>) {
        if self.over.is_none() {
            out.push(proto::simplex(&call, proto::SIMPLEX_GRANTED, proto::GRANTED));
            self.begin(call, peer, Kind::Turn, now);
        }
    }

    /// Starts our side of a connected full duplex call.
    pub fn start_duplex(&mut self, call: CallId, peer: u32, now: Instant) {
        if self.over.is_none() {
            self.begin(call, peer, Kind::Duplex, now);
        }
    }

    fn begin(&mut self, call: CallId, to: u32, kind: Kind, now: Instant) {
        self.encoder.reset();
        self.over = Some(Over { call, to, kind, started: now, limit: self.limit, pending: Vec::new(), blocks: 0, peak: 0 });
    }

    /// Takes 8 kHz audio and adds a message for every full 60 ms.
    pub fn push(&mut self, samples: &[i16], out: &mut Vec<Vec<u8>>) {
        let Some(over) = &mut self.over else { return };
        let most = if over.kind == Kind::Duplex { u32::MAX } else { u32::try_from(over.limit.as_millis() / 60).unwrap_or(u32::MAX) };
        if over.blocks >= most {
            return;
        }
        over.pending.extend_from_slice(samples);
        let mut used = 0;
        while over.pending.len() - used >= BLOCK_SAMPLES && over.blocks < most {
            let block = &over.pending[used..used + BLOCK_SAMPLES];
            over.peak = over.peak.max(block.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
            let frames = [0, 1].map(|f| {
                self.encoder.encode(block[f * FRAME_SAMPLES..(f + 1) * FRAME_SAMPLES].try_into().expect("one frame"))
            });
            out.push(proto::traffic(&over.call, &pack(&frames)));
            over.blocks += 1;
            used += BLOCK_SAMPLES;
        }
        over.pending.drain(..used);
    }

    /// Whether the time-out timer has run out, by audio sent or by the clock.
    pub fn overdue(&self, now: Instant) -> bool {
        self.over.as_ref().filter(|o| o.kind != Kind::Duplex).is_some_and(|o| {
            u128::from(o.blocks) >= o.limit.as_millis() / 60 || now.duration_since(o.started) >= o.limit.saturating_add(Duration::from_secs(1))
        })
    }

    /// Sends what is left, padded with silence, and ends the transmission.
    pub fn stop(&mut self, out: &mut Vec<Vec<u8>>) -> Option<Sent> {
        let left = self.over.as_ref()?.pending.len();
        if left > 0 && !left.is_multiple_of(BLOCK_SAMPLES) {
            self.push(&vec![0; BLOCK_SAMPLES - left % BLOCK_SAMPLES], out);
        }
        let over = self.over.take()?;
        match over.kind {
            Kind::Group => out.push(proto::group_idle(&over.call)),
            Kind::Turn => out.push(proto::simplex(&over.call, proto::SIMPLEX_IDLE, proto::NOT_GRANTED)),
            Kind::Duplex => {}
        }
        Some(over.sent())
    }

    /// Ends without sending anything (the link has gone, or the server took the channel).
    pub fn abort(&mut self) -> Option<Sent> {
        self.over.take().map(Over::sent)
    }

    /// Whether a message means we no longer have the channel. (Turns within an
    /// individual call are judged by `call::Calls`.)
    pub fn interrupted_by(&self, message: &Message) -> bool {
        let Some(over) = &self.over else { return false };
        match message {
            Message::CallEnd { call, .. } => *call == over.call,
            Message::GroupTx { call, group, .. } => over.kind == Kind::Group && *group == over.to && *call != over.call,
            _ => false,
        }
    }
}

impl Over {
    fn sent(self) -> Sent {
        Sent { to: self.to, private: self.kind != Kind::Group, blocks: self.blocks, peak: self.peak }
    }
}

impl Sent {
    pub fn seconds(&self) -> f64 {
        f64::from(self.blocks) * BLOCK_SAMPLES as f64 / f64::from(SAMPLE_RATE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{FRAME_BITS, unpack};

    struct Fake;
    impl SpeechEncoder for Fake {
        fn reset(&mut self) {}
        fn encode(&mut self, samples: &[i16; FRAME_SAMPLES]) -> [u8; FRAME_BITS] {
            let mut bits = [0; FRAME_BITS];
            bits[0] = u8::from(samples[0] != 0);
            bits
        }
    }

    #[test]
    fn an_over_from_start_to_idle() {
        let mut t = Transmitter::new(Box::new(Fake), 1234567, Duration::from_secs(60));
        let (now, mut out) = (Instant::now(), Vec::new());
        t.start(9990, [5; 16], now, &mut out);
        assert_eq!(out[0].len(), 30);
        assert_eq!(proto::parse(&out[0]), Message::GroupTx { call: [5; 16], source: 1234567, group: 9990, priority: 0 });
        out.clear();
        t.push(&[100; 400], &mut out);
        assert!(out.is_empty());
        t.push(&[-200; 200], &mut out);
        assert_eq!(out.len(), 1);
        let Message::Frame { bits: 288, ref data, .. } = proto::parse(&out[0]) else { panic!("not voice") };
        assert_eq!(unpack(data).unwrap().frames[0][0], 1);
        out.clear();
        let sent = t.stop(&mut out).unwrap();
        assert_eq!((sent.blocks, sent.peak, out.len()), (2, 200, 2));
        assert_eq!(out[1], proto::group_idle(&[5; 16]));
        assert_eq!(out[1].len(), 19);
        assert!(!t.active());
    }

    #[test]
    fn a_turn_in_an_individual_call() {
        let mut t = Transmitter::new(Box::new(Fake), 1, Duration::from_secs(60));
        let mut out = Vec::new();
        t.start_turn([6; 16], 2222222, Instant::now(), &mut out);
        t.push(&[1; 480], &mut out);
        assert!(!t.interrupted_by(&Message::GroupTx { call: [1; 16], source: 2, group: 2222222, priority: 0 }));
        let sent = t.stop(&mut out).unwrap();
        assert!(sent.private && sent.to == 2222222);
        assert_eq!(out[0], proto::simplex(&[6; 16], 12, 0));
        assert_eq!(out[2], proto::simplex(&[6; 16], 13, 1));
    }

    #[test]
    fn full_duplex_sends_only_voice_and_does_not_time_out() {
        let mut t = Transmitter::new(Box::new(Fake), 1, Duration::from_secs(3));
        let (now, mut out) = (Instant::now(), Vec::new());
        t.start_duplex([6; 16], 2, now);
        t.push(&vec![0; 8000 * 6], &mut out);
        assert_eq!(out.len(), 100);
        assert!(t.duplex() && !t.overdue(now + Duration::from_secs(60)));
        out.clear();
        assert_eq!(t.stop(&mut out).unwrap().blocks, 100);
        assert!(out.is_empty());
    }

    #[test]
    fn a_new_time_out_waits_for_the_next_over() {
        let mut t = Transmitter::new(Box::new(Fake), 1, Duration::from_secs(3));
        let (now, mut out) = (Instant::now(), Vec::new());
        assert_eq!(t.remaining(now), None);
        t.start(9990, [1; 16], now, &mut out);
        t.set_limit(Duration::from_secs(180));
        assert_eq!(t.remaining(now + Duration::from_secs(1)), Some(Duration::from_secs(2)));
        assert_eq!(t.remaining(now + Duration::from_secs(9)), Some(Duration::ZERO));
        t.stop(&mut out);
        t.start(9990, [2; 16], now, &mut out);
        assert_eq!(t.remaining(now), Some(Duration::from_secs(180)));
        assert!(!t.overdue(now + Duration::from_secs(180)) && t.overdue(now + Duration::from_secs(181)));
        out.clear();
        t.push(&vec![0; 8000 * 200], &mut out);
        assert_eq!(out.len(), 3000);
        t.stop(&mut out);
        t.start_duplex([3; 16], 2, now);
        assert_eq!(t.remaining(now), None);
    }

    #[test]
    fn time_out_and_interruption() {
        let mut t = Transmitter::new(Box::new(Fake), 1, Duration::from_secs(3));
        let (now, mut out) = (Instant::now(), Vec::new());
        t.start(9990, [1; 16], now, &mut out);
        assert!(!t.overdue(now));
        assert!(t.overdue(now + Duration::from_secs(4)));
        t.push(&vec![0; 8000 * 10], &mut out);
        assert!(t.overdue(now));
        assert_eq!(out.len(), 1 + 50); // never more than the limit
        let tx = |call: u8, group| Message::GroupTx { call: [call; 16], source: 2, group, priority: 0 };
        assert!(t.interrupted_by(&tx(2, 9990)));
        assert!(!t.interrupted_by(&tx(2, 91)));
        assert!(t.interrupted_by(&Message::CallEnd { call: [1; 16], state: 3, cause: 0 }));
        out.clear();
        assert_eq!(t.stop(&mut out).unwrap().blocks, 50);
        assert_eq!(out.len(), 1);
    }
}
