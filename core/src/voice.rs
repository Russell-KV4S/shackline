//! Group call reception: follows one call at a time and turns voice blocks into audio.

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use crate::proto::{self, CallId, Message};

pub const FRAME_BITS: usize = 137;
pub const FRAME_SAMPLES: usize = 240;
pub const SAMPLE_RATE: u32 = 8000;
pub const BLOCK_OCTETS: usize = 36;
const BLOCK_MS: u64 = 60;
/// After this long without voice, another group may take over.
const QUIET: Duration = Duration::from_secs(3);
/// A call with no voice and no end message for this long is closed. Talkers have been
/// seen to pause for several seconds before the server ends the call.
const END: Duration = Duration::from_secs(15);
/// Longest single recording, in samples (ten minutes).
const LONGEST: usize = SAMPLE_RATE as usize * 600;

pub trait SpeechEncoder {
    fn reset(&mut self);
    fn encode(&mut self, samples: &[i16; FRAME_SAMPLES]) -> [u8; FRAME_BITS];
}

pub trait SpeechDecoder {
    fn reset(&mut self);
    fn decode(&mut self, bits: &[u8; FRAME_BITS], bad: bool) -> [i16; FRAME_SAMPLES];
}

/// One 60 ms voice block: a control octet and two speech frames.
pub struct Block {
    pub control: u8,
    pub frames: [[u8; FRAME_BITS]; 2],
    /// A frame is unusable if it was taken for signalling or marked bad.
    pub bad: [bool; 2],
}

/// Packs two speech frames as TetraX sends them: control octet and padding zero.
pub fn pack(frames: &[[u8; FRAME_BITS]; 2]) -> [u8; BLOCK_OCTETS] {
    let mut data = [0; BLOCK_OCTETS];
    for (n, &bit) in frames.iter().flatten().enumerate() {
        data[1 + n / 8] |= (bit & 1) << (7 - n % 8);
    }
    data
}

pub fn unpack(data: &[u8]) -> Option<Block> {
    if data.len() != BLOCK_OCTETS {
        return None;
    }
    let bit = |n: usize| (data[n / 8] >> (7 - n % 8)) & 1;
    let control = data[0];
    // Control bits C1 to C5 follow the top bit (TS 100 392-3-6 clause 7.5).
    let stolen = (control >> 4) & 7;
    Some(Block {
        control,
        frames: [0, 1].map(|f| std::array::from_fn(|i| bit(8 + f * FRAME_BITS + i))),
        bad: [stolen != 0 || control & 0x08 != 0, stolen >= 3 || control & 0x04 != 0],
    })
}

#[derive(Debug, Clone)]
pub struct Report {
    pub call: CallId,
    /// The talkgroup, or for an individual call the other station.
    pub group: u32,
    pub source: u32,
    pub private: bool,
    pub blocks: u32,
    pub bad_frames: u32,
    pub controls: BTreeSet<u8>,
    /// Time from the first block to the end of the last, by arrival.
    pub span_ms: u64,
    pub longest_gap_ms: u64,
    /// From the last block to the end of the call.
    pub tail_ms: u64,
    pub why: &'static str,
}

impl Report {
    pub fn audio_ms(&self) -> u64 {
        u64::from(self.blocks) * BLOCK_MS
    }
}

pub enum Output<'a> {
    Started { group: u32, source: u32, private: bool },
    /// Decoded audio, with the octets it came from.
    Audio { data: &'a [u8], samples: &'a [i16] },
    Ended { report: Report },
    Note(String),
}

struct Call {
    report: Report,
    opened: Instant,
    first: Option<Instant>,
    last: Option<Instant>,
    samples: usize,
}

pub struct Receiver {
    decoder: Box<dyn SpeechDecoder>,
    current: Option<Call>,
    /// Recently announced calls: identifier, group, source.
    known: VecDeque<(CallId, u32, u32)>,
    ignored: BTreeSet<CallId>,
    /// While in an individual call: its identifier and the other station.
    private: Option<(CallId, u32)>,
    /// With scanning off, the one group that is played.
    only: Option<u32>,
}

impl Receiver {
    pub fn new(decoder: Box<dyn SpeechDecoder>) -> Self {
        Receiver { decoder, current: None, known: VecDeque::new(), ignored: BTreeSet::new(), private: None, only: None }
    }

    pub fn message(&mut self, message: &Message, now: Instant, out: &mut dyn FnMut(Output)) {
        match message {
            &Message::GroupTx { call, source, group, .. } => {
                self.known.retain(|k| k.0 != call);
                self.known.push_back((call, group, source));
                if self.known.len() > 32 {
                    self.known.pop_front();
                }
                // Groups are noted but not played during an individual call, nor
                // when they are not the one being listened to.
                if self.private.is_some() || self.only.is_some_and(|only| only != group) {
                    return;
                }
                match &mut self.current {
                    Some(c) if c.report.call == call => c.report.source = source,
                    Some(c) if c.report.group != group && now.duration_since(c.last.unwrap_or(c.opened)) < QUIET => {
                        out(Output::Note(format!("group {group} also active; staying with group {}", c.report.group)));
                    }
                    _ => {
                        self.finish("replaced by a new transmission", now, out);
                        self.start(call, group, source, now, out);
                    }
                }
            }
            &Message::CallEnd { call, .. } => {
                if self.current.as_ref().is_some_and(|c| c.report.call == call) {
                    self.finish("ended by server", now, out);
                }
                self.known.retain(|k| k.0 != call);
            }
            Message::Frame { call, kind: proto::FRAME_TRAFFIC, data, .. } => self.voice(*call, data, now, out),
            _ => {}
        }
    }

    fn voice(&mut self, call: CallId, data: &[u8], now: Instant, out: &mut dyn FnMut(Output)) {
        match self.private {
            Some((ours, peer)) if ours == call => {
                if self.current.is_none() {
                    self.start(call, peer, peer, now, out);
                }
            }
            Some(_) => return,
            None => {
                if let Some(&(_, group, source)) = self.known.iter().find(|k| k.0 == call) {
                    if self.only.is_some_and(|only| only != group) {
                        return;
                    }
                    if self.current.is_none() {
                        self.start(call, group, source, now, out);
                    }
                }
            }
        }
        let Some(current) = self.current.as_mut().filter(|c| c.report.call == call) else {
            if self.ignored.len() >= 256 {
                self.ignored.clear();
            }
            if self.ignored.insert(call) {
                out(Output::Note(format!("not playing voice of call {}", proto::short_id(&call))));
            }
            return;
        };
        let Some(block) = unpack(data) else {
            out(Output::Note(format!("voice block of unexpected size: {} octets", data.len())));
            return;
        };
        if let Some(last) = current.last {
            current.report.longest_gap_ms = current.report.longest_gap_ms.max(now.duration_since(last).as_millis() as u64);
        }
        current.first.get_or_insert(now);
        current.last = Some(now);
        current.report.blocks += 1;
        current.report.controls.insert(block.control);
        let mut samples = [0; 2 * FRAME_SAMPLES];
        for (i, frame) in block.frames.iter().enumerate() {
            current.report.bad_frames += u32::from(block.bad[i]);
            samples[i * FRAME_SAMPLES..(i + 1) * FRAME_SAMPLES].copy_from_slice(&self.decoder.decode(frame, block.bad[i]));
        }
        current.samples += samples.len();
        let full = current.samples >= LONGEST;
        out(Output::Audio { data, samples: &samples });
        if full {
            self.finish("recording limit reached", now, out);
        }
    }

    fn start(&mut self, call: CallId, group: u32, source: u32, now: Instant, out: &mut dyn FnMut(Output)) {
        self.decoder.reset();
        let private = self.private.is_some();
        let report = Report {
            call,
            group,
            source,
            private,
            blocks: 0,
            bad_frames: 0,
            controls: BTreeSet::new(),
            span_ms: 0,
            longest_gap_ms: 0,
            tail_ms: 0,
            why: "",
        };
        self.current = Some(Call { report, opened: now, first: None, last: None, samples: 0 });
        out(Output::Started { group, source, private });
    }

    /// Plays only this group from now on, or with `None` scans: any group that
    /// speaks while no other is being heard. Individual calls are not affected.
    pub fn listen_only(&mut self, group: Option<u32>, now: Instant, out: &mut dyn FnMut(Output)) {
        self.only = group;
        if self.current.as_ref().is_some_and(|c| !c.report.private && group.is_some_and(|g| g != c.report.group)) {
            self.finish("not the group listened to", now, out);
        }
    }

    /// From now on, play only this individual call.
    pub fn enter_private(&mut self, call: CallId, peer: u32, now: Instant, out: &mut dyn FnMut(Output)) {
        self.finish("individual call started", now, out);
        self.private = Some((call, peer));
    }

    pub fn leave_private(&mut self, now: Instant, out: &mut dyn FnMut(Output)) {
        if self.private.is_some() {
            self.finish("call ended", now, out);
            self.private = None;
        }
    }

    /// Whether someone is talking on this group now.
    pub fn busy(&self, group: u32, now: Instant) -> bool {
        self.current.as_ref().is_some_and(|c| c.report.group == group && now.duration_since(c.last.unwrap_or(c.opened)) < QUIET)
    }

    /// Who is being heard now: talkgroup (or other station), source, individual call.
    pub fn hearing(&self, now: Instant) -> Option<(u32, u32, bool)> {
        let c = self.current.as_ref().filter(|c| now.duration_since(c.last.unwrap_or(c.opened)) < QUIET)?;
        Some((c.report.group, c.report.source, c.report.private))
    }

    /// Call regularly, so that a call that simply stops is closed.
    pub fn tick(&mut self, now: Instant, out: &mut dyn FnMut(Output)) {
        if self.current.as_ref().is_some_and(|c| now.duration_since(c.last.unwrap_or(c.opened)) >= END) {
            self.finish("no voice for 15 s", now, out);
        }
    }

    pub fn finish(&mut self, why: &'static str, now: Instant, out: &mut dyn FnMut(Output)) {
        let Some(call) = self.current.take() else { return };
        let mut report = call.report;
        if let (Some(first), Some(last)) = (call.first, call.last) {
            report.span_ms = last.duration_since(first).as_millis() as u64 + BLOCK_MS;
            report.tail_ms = now.duration_since(last).as_millis() as u64;
        }
        report.why = why;
        out(Output::Ended { report });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl SpeechDecoder for Fake {
        fn reset(&mut self) {}
        fn decode(&mut self, bits: &[u8; FRAME_BITS], bad: bool) -> [i16; FRAME_SAMPLES] {
            [if bad { -1 } else { bits.iter().map(|&b| i16::from(b)).sum() }; FRAME_SAMPLES]
        }
    }

    fn block(control: u8) -> Vec<u8> {
        let mut data = vec![0; 36];
        data[0] = control;
        data[1] = 0x80; // first bit of frame one
        data[18] = 0x40; // first bit of frame two
        data[35] = 0x7f; // last bit of frame two, then padding
        data
    }

    #[test]
    fn frames_split_at_bit_137() {
        let b = unpack(&block(0x80)).unwrap();
        assert_eq!(b.bad, [false, false]);
        assert_eq!((b.frames[0][0], b.frames[0].iter().sum::<u8>()), (1, 1));
        assert_eq!((b.frames[1][0], b.frames[1][136], b.frames[1].iter().sum::<u8>()), (1, 1, 2));
        assert!(unpack(&[0; 35]).is_none());
    }

    #[test]
    fn packing_round_trip() {
        let frames: [[u8; FRAME_BITS]; 2] = std::array::from_fn(|f| std::array::from_fn(|i| u8::from((i * 7 + f) % 3 == 0)));
        let data = pack(&frames);
        assert_eq!((data[0], data[35] & 0x3f), (0, 0));
        assert_eq!(unpack(&data).unwrap().frames, frames);
    }

    #[test]
    fn control_bits() {
        for (control, bad) in [(0x00, [false, false]), (0x90, [true, false]), (0xa0, [true, false]), (0xb0, [true, true]),
                               (0xf0, [true, true]), (0x88, [true, false]), (0x84, [false, true])] {
            assert_eq!(unpack(&block(control)).unwrap().bad, bad, "control {control:#x}");
        }
    }

    #[test]
    fn an_individual_call_shuts_out_groups() {
        let mut r = Receiver::new(Box::new(Fake));
        let mut seen = Vec::new();
        let mut note = |o: Output| {
            seen.push(match o {
                Output::Started { source, private, .. } => format!("start {source} {private}"),
                Output::Audio { .. } => "audio".into(),
                Output::Ended { report } => format!("end {} {}", report.source, report.why),
                Output::Note(_) => "note".into(),
            })
        };
        let t = Instant::now();
        let tx = Message::GroupTx { call: [1; 16], source: 11, group: 91, priority: 0 };
        let frame = |id: u8| Message::Frame { call: [id; 16], kind: 0, bits: 288, data: block(0) };
        r.enter_private([7; 16], 77, t, &mut note);
        r.message(&tx, t, &mut note);
        r.message(&frame(1), t, &mut note);
        r.message(&frame(7), t, &mut note);
        r.leave_private(t, &mut note);
        r.message(&frame(1), t, &mut note); // the group call, still going, is picked up again
        assert_eq!(seen, ["start 77 true", "audio", "end 77 call ended", "start 11 false", "audio"]);
    }

    #[test]
    fn with_scanning_off_only_one_group_is_played() {
        let mut r = Receiver::new(Box::new(Fake));
        let seen = std::cell::RefCell::new(Vec::new());
        let mut note = |o: Output| {
            seen.borrow_mut().push(match o {
                Output::Started { group, .. } => format!("start {group}"),
                Output::Audio { .. } => "audio".into(),
                Output::Ended { report } => format!("end {} {}", report.group, report.why),
                Output::Note(_) => "note".into(),
            })
        };
        let take = || std::mem::take(&mut *seen.borrow_mut());
        let t = Instant::now();
        let later = |s| t + Duration::from_secs(s);
        let tx = |id: u8, group| Message::GroupTx { call: [id; 16], source: 2, group, priority: 0 };
        let frame = |id: u8| Message::Frame { call: [id; 16], kind: 0, bits: 288, data: block(0) };
        r.listen_only(Some(91), t, &mut note);
        r.message(&tx(1, 91), t, &mut note);
        r.message(&frame(1), t, &mut note);
        r.message(&Message::CallEnd { call: [1; 16], state: 3, cause: 0 }, t, &mut note);
        // Another group in the gap before the reply is left alone, and so does not
        // keep the reply out.
        r.message(&tx(2, 92), later(1), &mut note);
        r.message(&frame(2), later(1), &mut note);
        r.message(&tx(3, 91), later(2), &mut note);
        r.message(&frame(2), later(2), &mut note);
        r.message(&frame(3), later(2), &mut note);
        assert_eq!(take(), ["start 91", "audio", "end 91 ended by server", "start 91", "audio"]);
        // Choosing the other group picks up what is being said there.
        r.listen_only(Some(92), later(3), &mut note);
        r.message(&frame(3), later(3), &mut note);
        r.message(&frame(2), later(3), &mut note);
        assert_eq!(take(), ["end 91 not the group listened to", "start 92", "audio"]);
        // Scanning again, another group takes over once this one is quiet.
        r.listen_only(None, later(4), &mut note);
        r.message(&tx(4, 91), later(9), &mut note);
        assert_eq!(take(), ["end 92 replaced by a new transmission", "start 91"]);
    }

    #[test]
    fn calls_start_replace_and_time_out() {
        let mut r = Receiver::new(Box::new(Fake));
        let mut seen = Vec::new();
        let mut note = |o: Output| {
            seen.push(match o {
                Output::Started { source, .. } => format!("start {source}"),
                Output::Audio { samples, .. } => format!("audio {}", samples.len()),
                Output::Ended { report } => format!("end {} {} {}", report.source, report.blocks, report.why),
                Output::Note(_) => "note".into(),
            })
        };
        let t = Instant::now();
        let tx = |id: u8, source| Message::GroupTx { call: [id; 16], source, group: 91, priority: 0 };
        let frame = |id: u8| Message::Frame { call: [id; 16], kind: 0, bits: 288, data: block(0x80) };
        r.message(&tx(1, 11), t, &mut note);
        r.message(&frame(1), t, &mut note);
        r.message(&tx(2, 22), t, &mut note);
        r.message(&frame(1), t, &mut note); // the replaced call is no longer played
        r.message(&frame(2), t, &mut note);
        r.tick(t + Duration::from_secs(8), &mut note); // a long pause does not split the call
        r.message(&frame(2), t + Duration::from_secs(9), &mut note);
        r.tick(t + Duration::from_secs(25), &mut note);
        r.message(&frame(2), t + Duration::from_secs(26), &mut note); // it resumes after being closed
        r.message(&Message::CallEnd { call: [2; 16], state: 3, cause: 0 }, t + Duration::from_secs(27), &mut note);
        r.message(&frame(2), t + Duration::from_secs(27), &mut note);
        assert_eq!(seen, [
            "start 11", "audio 480", "end 11 1 replaced by a new transmission", "start 22", "note", "audio 480",
            "audio 480", "end 22 2 no voice for 15 s", "start 22", "audio 480", "end 22 1 ended by server", "note",
        ]);
    }
}
