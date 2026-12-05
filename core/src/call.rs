//! Individual (ISSI to ISSI) calls: set-up, answer, turns to talk and hang-up.
//!
//! In a full duplex call both sides send voice all the time and there are no turns.
//!
//! Sources: the Brew specification and `brew-server`, which relays these messages
//! between the two parties without ordering them.
//!
//! Turns to talk: we send "transmit granted" with grant 0 to take one and "transmit
//! idle" to give it up, as `brew-server`'s parrot does. TetraX (seen 4 December 2026)
//! answers our request with grant 0, and announces the other side's turn with grant 3.
//! `brew-server` instead passes the other side's grant 0 straight to us. So grant 0
//! means "the other side" only while we are not talking.

use std::time::{Duration, Instant};

use crate::proto::{self, CallId, Message};

/// How long a call may ring, in either direction.
const RING: Duration = Duration::from_secs(60);
/// How long to wait for the caller to confirm after we answer.
const CONFIRM: Duration = Duration::from_secs(15);
/// The other side's turn is taken to be over after this long without voice.
const TURN: Duration = Duration::from_secs(5);
/// A full duplex call keeps the microphone open, so it is ended if the other side
/// goes silent (no voice blocks at all) or if it runs very long.
const LOST: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(600);

// Disconnect causes (EN 300 392-2).
pub const CAUSE_HANG_UP: u8 = 1;
pub const CAUSE_BUSY: u8 = 2;
pub const CAUSE_REJECTED: u8 = 11;
pub const CAUSE_TIMER: u8 = 13;

pub fn cause_name(cause: u8) -> &'static str {
    match cause {
        0 => "no reason given",
        1 => "hung up",
        2 => "busy",
        3 => "not reachable",
        5 => "congestion",
        6 => "not allowed",
        7 => "incompatible",
        8 => "not supported",
        9 => "pre-empted",
        11 => "rejected",
        13 => "timed out",
        14 => "ended by the network",
        _ => "other reason",
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Floor {
    Free,
    Mine,
    Theirs { heard: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// We are calling.
    Dialling { call: CallId, peer: u32, since: Instant, ringing: bool, duplex: bool },
    /// We are being called.
    Incoming { call: CallId, peer: u32, since: Instant, priority: u8, duplex: bool, method: u8 },
    /// We answered and await the caller's confirmation.
    Answering { call: CallId, peer: u32, since: Instant, duplex: bool },
    Active { call: CallId, peer: u32, caller: bool, floor: Floor },
    /// Connected, full duplex. `heard` is when voice last arrived.
    Open { call: CallId, peer: u32, since: Instant, heard: Instant },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// The station we are calling is ringing.
    Ringing { peer: u32 },
    /// Someone is calling us.
    Incoming { peer: u32, duplex: bool },
    Connected { call: CallId, peer: u32, duplex: bool },
    /// The other side has started its turn.
    TheyTalk { peer: u32 },
    /// The other side's turn is over.
    TurnOver { call: CallId },
    /// The other side took the turn while we had it: stop sending.
    Yield,
    /// The network refused our turn: stop sending.
    Refused,
    Ended { call: CallId, peer: u32, why: String },
    Info(String),
}

/// Where a call has got to, for showing to the user.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Calling,
    Ringing,
    Incoming,
    Answering,
    Connected,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct View {
    pub phase: Phase,
    /// The other station; zero when there is no call.
    pub peer: u32,
    pub duplex: bool,
    /// The other side has the turn (half duplex).
    pub theirs: bool,
}

pub struct Calls {
    issi: u32,
    state: State,
}

impl Calls {
    pub fn new(issi: u32) -> Self {
        Calls { issi, state: State::Idle }
    }

    pub fn idle(&self) -> bool {
        self.state == State::Idle
    }

    /// Whether a call is waiting for us to answer.
    pub fn ringing_here(&self) -> bool {
        matches!(self.state, State::Incoming { .. })
    }

    pub fn view(&self) -> View {
        let (phase, peer, duplex, theirs) = match self.state {
            State::Idle => return View::default(),
            State::Dialling { peer, duplex, ringing, .. } => (if ringing { Phase::Ringing } else { Phase::Calling }, peer, duplex, false),
            State::Incoming { peer, duplex, .. } => (Phase::Incoming, peer, duplex, false),
            State::Answering { peer, duplex, .. } => (Phase::Answering, peer, duplex, false),
            State::Active { peer, floor, .. } => (Phase::Connected, peer, false, matches!(floor, Floor::Theirs { .. })),
            State::Open { peer, .. } => (Phase::Connected, peer, true, false),
        };
        View { phase, peer, duplex, theirs }
    }

    /// The connected call, if any.
    pub fn connected(&self) -> Option<(CallId, u32)> {
        match self.state {
            State::Active { call, peer, .. } | State::Open { call, peer, .. } => Some((call, peer)),
            _ => None,
        }
    }

    pub fn dial(&mut self, peer: u32, call: CallId, duplex: bool, now: Instant, out: &mut Vec<Vec<u8>>) -> Result<(), &'static str> {
        if !self.idle() {
            return Err("already in a call");
        }
        if peer == self.issi {
            return Err("that is your own ID");
        }
        out.push(proto::call_setup(&call, self.issi, peer, duplex));
        self.state = State::Dialling { call, peer, since: now, ringing: false, duplex };
        Ok(())
    }

    pub fn answer(&mut self, now: Instant, out: &mut Vec<Vec<u8>>) -> Result<(), &'static str> {
        let State::Incoming { call, peer, priority, duplex, method, .. } = self.state else { return Err("no call to answer") };
        out.push(proto::connect_request(&call, peer, self.issi, priority, duplex, method));
        self.state = State::Answering { call, peer, since: now, duplex };
        Ok(())
    }

    /// Rejects a ringing call, gives up on one being set up, or ends a connected one.
    pub fn hang_up(&mut self, out: &mut Vec<Vec<u8>>) -> Option<Notice> {
        match self.state {
            State::Idle => None,
            State::Incoming { call, peer, .. } => Some(self.end(call, peer, proto::SETUP_REJECT, CAUSE_REJECTED, "you rejected it", out)),
            State::Dialling { call, peer, .. }
            | State::Answering { call, peer, .. }
            | State::Active { call, peer, .. }
            | State::Open { call, peer, .. } => {
                Some(self.end(call, peer, proto::RELEASE, CAUSE_HANG_UP, "you hung up", out))
            }
        }
    }

    fn end(&mut self, call: CallId, peer: u32, state: u8, cause: u8, why: &str, out: &mut Vec<Vec<u8>>) -> Notice {
        out.push(proto::call_cause(&call, state, cause));
        self.state = State::Idle;
        Notice::Ended { call, peer, why: why.into() }
    }

    /// Forgets the call without sending anything (the link has gone).
    pub fn lost(&mut self) -> Option<Notice> {
        let (call, peer) = self.current()?;
        self.state = State::Idle;
        Some(Notice::Ended { call, peer, why: "connection lost".into() })
    }

    fn current(&self) -> Option<(CallId, u32)> {
        match self.state {
            State::Idle => None,
            State::Dialling { call, peer, .. }
            | State::Incoming { call, peer, .. }
            | State::Answering { call, peer, .. }
            | State::Active { call, peer, .. }
            | State::Open { call, peer, .. } => Some((call, peer)),
        }
    }

    /// Whether we may take a turn in a half duplex call now.
    pub fn may_talk(&self) -> Result<(CallId, u32), &'static str> {
        match self.state {
            State::Active { floor: Floor::Theirs { .. }, .. } => Err("the other side is talking"),
            State::Active { call, peer, .. } => Ok((call, peer)),
            _ => Err("the call is not connected yet"),
        }
    }

    /// Records that our turn has started or finished.
    pub fn set_talking(&mut self, on: bool) {
        if let State::Active { floor, .. } = &mut self.state {
            if on {
                *floor = Floor::Mine;
            } else if *floor == Floor::Mine {
                *floor = Floor::Free;
            }
        }
    }

    pub fn message(&mut self, message: &Message, now: Instant, out: &mut Vec<Vec<u8>>, notices: &mut Vec<Notice>) {
        match *message {
            Message::CallSetup { call, state: proto::SETUP_REQUEST, source, destination, priority, duplex, method, .. } if destination == self.issi => {
                if self.current().is_some_and(|c| c.0 == call) {
                    return;
                }
                if !self.idle() {
                    out.push(proto::call_cause(&call, proto::SETUP_REJECT, CAUSE_BUSY));
                    notices.push(Notice::Info(format!("{source} called while you were in a call; told them you are busy")));
                } else {
                    // Accept first; ring the caller unless it asked for a direct call.
                    // Either way nothing is answered until the user says so.
                    out.push(proto::call_signal(&call, proto::SETUP_ACCEPT));
                    if method != 0 {
                        out.push(proto::call_signal(&call, proto::ALERTING));
                    }
                    self.state = State::Incoming { call, peer: source, since: now, priority, duplex, method };
                    notices.push(Notice::Incoming { peer: source, duplex });
                }
            }
            Message::CallSetup { call, state: proto::CONNECT_REQUEST, duplex: answered, .. } => {
                if let State::Dialling { call: ours, peer, duplex, .. } = self.state
                    && ours == call
                {
                    // Full duplex only if both ends say so: it opens the microphone.
                    let duplex = duplex && answered;
                    // In half duplex we called, so we have the first turn.
                    let grant = if duplex { proto::GRANTED } else { proto::NOT_GRANTED };
                    out.push(proto::connect_confirm(&call, grant, 0));
                    self.connect(call, peer, true, duplex, now, notices);
                }
            }
            Message::CallEnd { call, state, cause } if state != proto::GROUP_IDLE => {
                if let Some((ours, peer)) = self.current()
                    && ours == call
                {
                    self.state = State::Idle;
                    notices.push(Notice::Ended { call, peer, why: format!("{} by the other end: {}", proto::state_name(state), cause_name(cause)) });
                }
            }
            Message::CallOther { call, state, ref payload } => match state {
                proto::SETUP_ACCEPT | proto::ALERTING => {
                    if let State::Dialling { call: ours, peer, ringing, .. } = &mut self.state
                        && *ours == call
                        && !*ringing
                    {
                        *ringing = true;
                        notices.push(Notice::Ringing { peer: *peer });
                    }
                }
                proto::CONNECT_CONFIRM => self.confirmed(call, now, notices),
                proto::SIMPLEX_GRANTED => {
                    self.confirmed(call, now, notices);
                    match payload.first().copied().unwrap_or(proto::GRANTED) {
                        proto::GRANTED_TO_ANOTHER => self.their_turn(call, now, true, notices),
                        proto::NOT_GRANTED | proto::QUEUED => self.refused(call, notices),
                        // While we are talking this is the answer to our own request.
                        _ if self.talking() => {}
                        _ => self.their_turn(call, now, false, notices),
                    }
                }
                proto::SIMPLEX_IDLE => {
                    if let State::Active { call: ours, floor, .. } = &mut self.state
                        && *ours == call
                        && matches!(floor, Floor::Theirs { .. })
                    {
                        *floor = Floor::Free;
                        notices.push(Notice::TurnOver { call });
                    }
                }
                _ => {}
            },
            Message::Frame { call, kind: proto::FRAME_TRAFFIC, .. } => {
                // Voice shows the call is up, even if the confirmation never came.
                self.confirmed(call, now, notices);
                if let State::Open { call: ours, heard, .. } = &mut self.state
                    && *ours == call
                {
                    *heard = now;
                }
                self.their_turn(call, now, false, notices);
            }
            _ => {}
        }
    }

    fn talking(&self) -> bool {
        matches!(self.state, State::Active { floor: Floor::Mine, .. })
    }

    fn refused(&mut self, call: CallId, notices: &mut Vec<Notice>) {
        if let State::Active { call: ours, floor, .. } = &mut self.state
            && *ours == call
            && *floor == Floor::Mine
        {
            *floor = Floor::Free;
            notices.push(Notice::Refused);
        }
    }

    fn confirmed(&mut self, call: CallId, now: Instant, notices: &mut Vec<Notice>) {
        if let State::Answering { call: ours, peer, duplex, .. } = self.state
            && ours == call
        {
            self.connect(call, peer, false, duplex, now, notices);
        }
    }

    fn connect(&mut self, call: CallId, peer: u32, caller: bool, duplex: bool, now: Instant, notices: &mut Vec<Notice>) {
        self.state = if duplex {
            State::Open { call, peer, since: now, heard: now }
        } else {
            State::Active { call, peer, caller, floor: Floor::Free }
        };
        notices.push(Notice::Connected { call, peer, duplex });
    }

    /// `decided` is set when the network has said that the turn is theirs.
    fn their_turn(&mut self, call: CallId, now: Instant, decided: bool, notices: &mut Vec<Notice>) {
        let State::Active { call: ours, peer, caller, floor } = &mut self.state else { return };
        if *ours != call {
            return;
        }
        match floor {
            Floor::Theirs { heard } => *heard = now,
            // If voice shows both started at once, the caller keeps the turn.
            Floor::Mine if *caller && !decided => {}
            _ => {
                if *floor == Floor::Mine {
                    notices.push(Notice::Yield);
                }
                *floor = Floor::Theirs { heard: now };
                notices.push(Notice::TheyTalk { peer: *peer });
            }
        }
    }

    /// Call regularly.
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Vec<u8>>, notices: &mut Vec<Notice>) {
        match self.state {
            State::Dialling { call, peer, since, .. } if now.duration_since(since) >= RING => {
                notices.push(self.end(call, peer, proto::RELEASE, CAUSE_TIMER, "no answer", out));
            }
            State::Incoming { call, peer, since, .. } if now.duration_since(since) >= RING => {
                notices.push(self.end(call, peer, proto::SETUP_REJECT, CAUSE_TIMER, "missed call", out));
            }
            State::Answering { call, peer, since, .. } if now.duration_since(since) >= CONFIRM => {
                notices.push(self.end(call, peer, proto::RELEASE, CAUSE_TIMER, "the caller did not confirm", out));
            }
            State::Active { call, floor: Floor::Theirs { heard }, .. } if now.duration_since(heard) >= TURN => {
                if let State::Active { floor, .. } = &mut self.state {
                    *floor = Floor::Free;
                }
                notices.push(Notice::TurnOver { call });
            }
            State::Open { call, peer, heard, .. } if now.duration_since(heard) >= LOST => {
                notices.push(self.end(call, peer, proto::RELEASE, CAUSE_TIMER, "nothing heard for 30 s", out));
            }
            State::Open { call, peer, since, .. } if now.duration_since(since) >= LONGEST => {
                notices.push(self.end(call, peer, proto::RELEASE, CAUSE_TIMER, "ten minute limit for full duplex", out));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: u32 = 1111111;
    const THEM: u32 = 2222222;
    const ID: CallId = [4; 16];

    fn feed(c: &mut Calls, bytes: Vec<u8>, now: Instant) -> (Vec<Vec<u8>>, Vec<Notice>) {
        let (mut out, mut notices) = (Vec::new(), Vec::new());
        c.message(&proto::parse(&bytes), now, &mut out, &mut notices);
        (out, notices)
    }

    #[test]
    fn we_call_and_take_turns() {
        let (mut c, now, mut out) = (Calls::new(US), Instant::now(), Vec::new());
        c.dial(THEM, ID, false, now, &mut out).unwrap();
        assert_eq!(out, [proto::call_setup(&ID, US, THEM, false)]);
        assert!(c.may_talk().is_err());
        assert_eq!(feed(&mut c, proto::call_signal(&ID, proto::ALERTING), now).1, [Notice::Ringing { peer: THEM }]);
        let (out, notices) = feed(&mut c, proto::connect_request(&ID, US, THEM, 0, false, 1), now);
        assert_eq!(out, [proto::connect_confirm(&ID, 1, 0)]);
        assert_eq!(notices, [Notice::Connected { call: ID, peer: THEM, duplex: false }]);
        c.set_talking(true);
        // Both at once: as the caller we keep the turn.
        assert!(feed(&mut c, proto::simplex(&ID, proto::SIMPLEX_GRANTED, 0), now).1.is_empty());
        c.set_talking(false);
        assert_eq!(feed(&mut c, proto::simplex(&ID, proto::SIMPLEX_GRANTED, 0), now).1, [Notice::TheyTalk { peer: THEM }]);
        assert!(c.may_talk().is_err());
        assert_eq!(feed(&mut c, proto::simplex(&ID, proto::SIMPLEX_IDLE, 1), now).1, [Notice::TurnOver { call: ID }]);
        assert_eq!(c.may_talk(), Ok((ID, THEM)));
        let (_, notices) = feed(&mut c, proto::call_cause(&ID, proto::RELEASE, 1), now);
        assert!(matches!(&notices[..], [Notice::Ended { why, .. }] if why.contains("hung up")));
        assert!(c.idle());
    }

    #[test]
    fn they_call_we_answer_and_yield() {
        let (mut c, now) = (Calls::new(US), Instant::now());
        let (out, notices) = feed(&mut c, proto::call_setup(&ID, THEM, US, false), now);
        assert_eq!(out, [proto::call_signal(&ID, proto::SETUP_ACCEPT), proto::call_signal(&ID, proto::ALERTING)]);
        assert_eq!(notices, [Notice::Incoming { peer: THEM, duplex: false }]);
        let (out, _) = feed(&mut c, proto::call_setup(&[5; 16], 3333333, US, false), now);
        assert_eq!(out, [proto::call_cause(&[5; 16], proto::SETUP_REJECT, CAUSE_BUSY)]);
        let mut out = Vec::new();
        c.answer(now, &mut out).unwrap();
        assert_eq!(out, [proto::connect_request(&ID, THEM, US, 0, false, 1)]);
        assert_eq!(feed(&mut c, proto::connect_confirm(&ID, 1, 0), now).1, [Notice::Connected { call: ID, peer: THEM, duplex: false }]);
        c.set_talking(true);
        let (_, notices) = feed(&mut c, proto::traffic(&ID, &[0; 36]), now);
        assert_eq!(notices, [Notice::Yield, Notice::TheyTalk { peer: THEM }]);
        let (mut out, mut notices) = (Vec::new(), Vec::new());
        c.tick(now + TURN, &mut out, &mut notices);
        assert_eq!(notices, [Notice::TurnOver { call: ID }]);
        assert!(matches!(c.hang_up(&mut out), Some(Notice::Ended { .. })));
        assert_eq!(out, [proto::call_cause(&ID, proto::RELEASE, CAUSE_HANG_UP)]);
    }

    /// The exchange seen with TetraX's parrot, and the same from the called side.
    #[test]
    fn turns_as_tetrax_grants_them() {
        for we_called in [true, false] {
            let (mut c, now, mut out) = (Calls::new(US), Instant::now(), Vec::new());
            if we_called {
                c.dial(THEM, ID, false, now, &mut out).unwrap();
                feed(&mut c, proto::connect_request(&ID, US, THEM, 0, false, 1), now);
            } else {
                feed(&mut c, proto::call_setup(&ID, THEM, US, false), now);
                c.answer(now, &mut out).unwrap();
                feed(&mut c, proto::connect_confirm(&ID, 1, 0), now);
            }
            c.set_talking(true);
            assert!(feed(&mut c, proto::simplex(&ID, 12, 0), now).1.is_empty(), "our grant");
            c.set_talking(false);
            let mut theirs = proto::simplex(&ID, 12, 3);
            theirs[19] = 1;
            assert_eq!(feed(&mut c, theirs.clone(), now).1, [Notice::TheyTalk { peer: THEM }]);
            feed(&mut c, proto::simplex(&ID, 13, 1), now);
            c.set_talking(true);
            assert_eq!(feed(&mut c, theirs, now).1, [Notice::Yield, Notice::TheyTalk { peer: THEM }]);
            feed(&mut c, proto::simplex(&ID, 13, 1), now);
            c.set_talking(true);
            assert_eq!(feed(&mut c, proto::simplex(&ID, 12, 1), now).1, [Notice::Refused]);
            assert!(c.may_talk().is_ok());
        }
    }

    #[test]
    fn a_direct_call_is_accepted_without_ringing_and_answered_in_kind() {
        let (mut c, now) = (Calls::new(US), Instant::now());
        let mut setup = proto::call_setup(&ID, THEM, US, false);
        (setup[58], setup[62]) = (5, 0);
        assert_eq!(feed(&mut c, setup, now).0, [proto::call_signal(&ID, proto::SETUP_ACCEPT)]);
        let mut out = Vec::new();
        c.answer(now, &mut out).unwrap();
        assert_eq!(out, [proto::connect_request(&ID, THEM, US, 5, false, 0)]);
    }

    #[test]
    fn full_duplex_both_ways_without_turns() {
        let now = Instant::now();
        let (mut c, mut out) = (Calls::new(US), Vec::new());
        c.dial(THEM, ID, true, now, &mut out).unwrap();
        assert_eq!(out[0][61], 1);
        let (out, notices) = feed(&mut c, proto::connect_request(&ID, US, THEM, 0, true, 1), now);
        assert_eq!(out, [proto::connect_confirm(&ID, 0, 0)]);
        assert_eq!(notices, [Notice::Connected { call: ID, peer: THEM, duplex: true }]);
        assert!(c.may_talk().is_err());
        for m in [proto::simplex(&ID, 12, 3), proto::simplex(&ID, 13, 1), proto::traffic(&ID, &[0; 36])] {
            assert_eq!(feed(&mut c, m, now + Duration::from_secs(20)), (vec![], vec![]));
        }
        let (mut out, mut notices) = (Vec::new(), Vec::new());
        c.tick(now + Duration::from_secs(49), &mut out, &mut notices);
        assert!(!c.idle());
        c.tick(now + Duration::from_secs(50), &mut out, &mut notices);
        assert_eq!(out, [proto::call_cause(&ID, proto::RELEASE, CAUSE_TIMER)]);

        // Answering one, up to the ten minute limit.
        let (_, incoming) = feed(&mut c, proto::call_setup(&ID, THEM, US, true), now);
        assert_eq!(incoming, [Notice::Incoming { peer: THEM, duplex: true }]);
        let mut out = Vec::new();
        c.answer(now, &mut out).unwrap();
        assert_eq!(out, [proto::connect_request(&ID, THEM, US, 0, true, 1)]);
        feed(&mut c, proto::connect_confirm(&ID, 0, 0), now);
        feed(&mut c, proto::traffic(&ID, &[0; 36]), now + LONGEST);
        let mut ended = Vec::new();
        c.tick(now + LONGEST, &mut out, &mut ended);
        assert!(matches!(&ended[..], [Notice::Ended { why, .. }] if why.contains("ten minute")));

        // An answer without duplex turns ours into half duplex.
        c.dial(THEM, ID, true, now, &mut out).unwrap();
        let (out, _) = feed(&mut c, proto::connect_request(&ID, US, THEM, 0, false, 1), now);
        assert_eq!(out, [proto::connect_confirm(&ID, 1, 0)]);
        assert!(c.may_talk().is_ok());
    }

    #[test]
    fn calls_not_for_us_and_time_outs() {
        let (mut c, now) = (Calls::new(US), Instant::now());
        assert_eq!(feed(&mut c, proto::call_setup(&ID, THEM, 7777777, false), now), (vec![], vec![]));
        let (mut out, mut notices) = (Vec::new(), Vec::new());
        c.dial(THEM, ID, false, now, &mut out).unwrap();
        out.clear();
        // A group going idle is nothing to do with this call.
        c.message(&Message::CallEnd { call: ID, state: proto::GROUP_IDLE, cause: 0 }, now, &mut out, &mut notices);
        c.tick(now + RING, &mut out, &mut notices);
        assert_eq!(out, [proto::call_cause(&ID, proto::RELEASE, CAUSE_TIMER)]);
        assert!(c.idle());
    }
}
