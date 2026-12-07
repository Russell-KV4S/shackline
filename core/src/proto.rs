//! Brew binary messages. A two octet header (class, type), little-endian integers.
//!
//! Sources: the Brew specification and, where it says "TBD" or is silent, the
//! `brew-server` project. Anything not understood is kept as `Message::Unknown`.

use crate::{clean, hex};

pub const CLASS_SUBSCRIBER: u8 = 0xf0;
pub const CLASS_CALL: u8 = 0xf1;
pub const CLASS_FRAME: u8 = 0xf2;
pub const CLASS_ERROR: u8 = 0xf3;
pub const CLASS_SERVICE: u8 = 0xf4;

pub const GROUP_IDLE: u8 = 3;
pub const SETUP_REQUEST: u8 = 4;
pub const SETUP_ACCEPT: u8 = 5;
pub const SETUP_REJECT: u8 = 6;
pub const ALERTING: u8 = 7;
pub const CONNECT_REQUEST: u8 = 8;
pub const CONNECT_CONFIRM: u8 = 9;
pub const RELEASE: u8 = 10;
pub const SIMPLEX_GRANTED: u8 = 12;
pub const SIMPLEX_IDLE: u8 = 13;
pub const SHORT_TRANSFER: u8 = 11;

/// Transmission grant values (EN 300 392-2).
pub const GRANTED: u8 = 0;
pub const NOT_GRANTED: u8 = 1;
pub const QUEUED: u8 = 2;
pub const GRANTED_TO_ANOTHER: u8 = 3;

pub const SUB_DEREGISTER: u8 = 0;
pub const SUB_REGISTER: u8 = 1;
pub const SUB_AFFILIATE: u8 = 8;

/// Service messages: asking about stations, and the answer.
pub const SERVICE_QUERY: u8 = 1;
pub const SERVICE_PROFILES: u8 = 2;

pub const FRAME_TRAFFIC: u8 = 0;
pub const FRAME_SDS: u8 = 1;
pub const FRAME_SDS_REPORT: u8 = 2;

pub type CallId = [u8; 16];

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Subscriber { kind: u8, issi: u32, groups: Vec<u32> },
    GroupTx { call: CallId, source: u32, group: u32, priority: u8 },
    /// Group idle, setup reject or release: a call state with a cause octet.
    CallEnd { call: CallId, state: u8, cause: u8 },
    CallSetup { call: CallId, state: u8, source: u32, destination: u32, number: String, priority: u8, duplex: bool, method: u8 },
    ShortTransfer { call: CallId, source: u32, destination: u32 },
    /// Other call control: accept, alert, connect confirm, simplex grant and so on.
    CallOther { call: CallId, state: u8, payload: Vec<u8> },
    Frame { call: CallId, kind: u8, bits: u16, data: Vec<u8> },
    Error { kind: u8, data: Vec<u8> },
    Service { kind: u8, json: String },
    Unknown(Vec<u8>),
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

pub fn parse(b: &[u8]) -> Message {
    try_parse(b).unwrap_or_else(|| Message::Unknown(b.to_vec()))
}

fn try_parse(b: &[u8]) -> Option<Message> {
    let (&class, &kind) = (b.first()?, b.get(1)?);
    Some(match class {
        CLASS_SUBSCRIBER => {
            let issi = u32_at(b, 2)?;
            let groups = b.get(18..)?.chunks_exact(4).filter_map(|c| u32_at(c, 0)).collect();
            Message::Subscriber { kind, issi, groups }
        }
        CLASS_CALL => {
            let call: CallId = b.get(2..18)?.try_into().ok()?;
            match kind {
                2 => Message::GroupTx { call, source: u32_at(b, 18)?, group: u32_at(b, 22)?, priority: *b.get(26)? },
                3 | 6 | 10 => Message::CallEnd { call, state: kind, cause: *b.get(18)? },
                4 | 8 => {
                    let number = b.get(26..58)?;
                    let number = number.split(|&c| c == 0).next().unwrap_or_default();
                    Message::CallSetup {
                        call,
                        state: kind,
                        source: u32_at(b, 18)?,
                        destination: u32_at(b, 22)?,
                        number: clean(&String::from_utf8_lossy(number)),
                        priority: *b.get(58)?,
                        duplex: *b.get(61)? != 0,
                        method: *b.get(62)?,
                    }
                }
                11 => Message::ShortTransfer { call, source: u32_at(b, 18)?, destination: u32_at(b, 22)? },
                _ => Message::CallOther { call, state: kind, payload: b[18..].to_vec() },
            }
        }
        CLASS_FRAME => Message::Frame {
            call: b.get(2..18)?.try_into().ok()?,
            kind,
            bits: u16::from_le_bytes(b.get(18..20)?.try_into().ok()?),
            data: b[20..].to_vec(),
        },
        CLASS_ERROR => Message::Error { kind, data: b[2..].to_vec() },
        CLASS_SERVICE => {
            let json = b[2..].split(|&c| c == 0).next().unwrap_or_default();
            Message::Service { kind, json: String::from_utf8_lossy(json).into_owned() }
        }
        _ => return None,
    })
}

/// Register, deregister or affiliate.
pub fn subscriber(kind: u8, issi: u32, unix_time: u64, groups: &[u32]) -> Vec<u8> {
    let mut m = vec![CLASS_SUBSCRIBER, kind];
    m.extend(issi.to_le_bytes());
    m.extend(unix_time.to_le_bytes());
    m.extend(0u32.to_le_bytes());
    for g in groups {
        m.extend(g.to_le_bytes());
    }
    m
}

/// Asks the server about stations: a JSON array of ISSIs, ended by a NUL. The
/// answer, if any, is a `SERVICE_PROFILES` message.
pub fn query_subscribers(issis: &[u32]) -> Vec<u8> {
    let list: Vec<String> = issis.iter().map(u32::to_string).collect();
    let mut m = vec![CLASS_SERVICE, SERVICE_QUERY];
    m.extend(format!("[{}]", list.join(",")).bytes());
    m.push(0);
    m
}

/// Starts a group transmission (priority, access and service zero).
pub fn group_tx(call: &CallId, source: u32, group: u32) -> Vec<u8> {
    let mut m = vec![CLASS_CALL, 2];
    m.extend(call);
    m.extend(source.to_le_bytes());
    m.extend(group.to_le_bytes());
    m.extend([0; 4]);
    m
}

pub fn group_idle(call: &CallId) -> Vec<u8> {
    let mut m = vec![CLASS_CALL, 3];
    m.extend(call);
    m.push(0);
    m
}

/// The circular call fields shared by set-up and connect requests, for a speech call.
/// `method` 1 means the called party is rung. Fields not set here are zero.
fn circular(state: u8, call: &CallId, source: u32, destination: u32, priority: u8, duplex: bool, method: u8) -> Vec<u8> {
    let mut m = vec![CLASS_CALL, state];
    m.extend(call);
    m.extend(source.to_le_bytes());
    m.extend(destination.to_le_bytes());
    m.extend([0; 32]); // dialled number: not needed to call an ISSI
    // priority, service, mode, duplex, method, communication, grant, permission,
    // time-out, ownership, queued
    m.extend([priority, 0, 0, u8::from(duplex), method, 0, 0, 0, 0, 0, 0]);
    m
}

/// Calls another station (with the empty mnemonic of protocol version 1).
pub fn call_setup(call: &CallId, source: u32, destination: u32, duplex: bool) -> Vec<u8> {
    let mut m = circular(SETUP_REQUEST, call, source, destination, 0, duplex, 1);
    m.extend([0; 34]);
    m
}

/// Answers a call. The source stays the calling station and the destination the
/// called one, as in TetraX's own answer to us; priority, duplex and method repeat the set-up.
pub fn connect_request(call: &CallId, calling: u32, called: u32, priority: u8, duplex: bool, method: u8) -> Vec<u8> {
    circular(CONNECT_REQUEST, call, calling, called, priority, duplex, method)
}

pub fn connect_confirm(call: &CallId, grant: u8, permission: u8) -> Vec<u8> {
    let mut m = call_signal(call, CONNECT_CONFIRM);
    m.extend([grant, permission]);
    m
}

/// Takes (`SIMPLEX_GRANTED`) or gives up (`SIMPLEX_IDLE`) the turn to talk.
pub fn simplex(call: &CallId, state: u8, grant: u8) -> Vec<u8> {
    let mut m = call_signal(call, state);
    m.extend([grant, 0]);
    m
}

/// Call control with no further fields, such as alerting.
pub fn call_signal(call: &CallId, state: u8) -> Vec<u8> {
    let mut m = vec![CLASS_CALL, state];
    m.extend(call);
    m
}

/// A reject or release, with its cause.
pub fn call_cause(call: &CallId, state: u8, cause: u8) -> Vec<u8> {
    let mut m = call_signal(call, state);
    m.push(cause);
    m
}

/// One block of voice.
pub fn traffic(call: &CallId, block: &[u8]) -> Vec<u8> {
    let mut m = vec![CLASS_FRAME, FRAME_TRAFFIC];
    m.extend(call);
    m.extend((block.len() as u16 * 8).to_le_bytes());
    m.extend(block);
    m
}

/// Announces a text message from `source` to a station or talkgroup.
pub fn short_transfer(call: &CallId, source: u32, destination: u32) -> Vec<u8> {
    let mut m = call_signal(call, SHORT_TRANSFER);
    m.extend(source.to_le_bytes());
    m.extend(destination.to_le_bytes());
    m.extend([0; 32]); // external number: not used
    m
}

/// The text message itself, under the identifier just announced.
pub fn sds_frame(call: &CallId, data: &[u8]) -> Vec<u8> {
    let mut m = vec![CLASS_FRAME, FRAME_SDS];
    m.extend(call);
    m.extend((data.len() as u16 * 8).to_le_bytes());
    m.extend(data);
    m
}

/// Tells the server that a text message arrived (status 0 = success).
pub fn sds_report(call: &CallId, status: u8) -> Vec<u8> {
    let mut m = vec![CLASS_FRAME, FRAME_SDS_REPORT];
    m.extend(call);
    m.extend(8u16.to_le_bytes());
    m.push(status);
    m
}

pub fn state_name(state: u8) -> &'static str {
    match state {
        2 => "group transmit",
        3 => "group idle",
        4 => "setup request",
        5 => "setup accept",
        6 => "setup reject",
        7 => "alerting",
        8 => "connect request",
        9 => "connect confirm",
        10 => "release",
        11 => "short data",
        12 => "transmit granted",
        13 => "transmit idle",
        14..=17 => "packet data",
        _ => "unknown",
    }
}

pub fn short_id(call: &CallId) -> String {
    hex(&call[..4]).replace(' ', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_layout() {
        let m = subscriber(SUB_AFFILIATE, 2_345_678, 5, &[91, 9990]);
        assert_eq!(m.len(), 26);
        assert_eq!(&m[..6], &[0xf0, 8, 0xce, 0xca, 0x23, 0x00]);
        assert_eq!(parse(&m), Message::Subscriber { kind: 8, issi: 2_345_678, groups: vec![91, 9990] });
    }

    #[test]
    fn subscriber_query_layout() {
        let m = query_subscribers(&[2_345_678, 91]);
        assert_eq!(m, b"\xf4\x01[2345678,91]\x00");
        assert_eq!(parse(&m), Message::Service { kind: 1, json: "[2345678,91]".into() });
    }

    #[test]
    fn short_messages_do_not_panic() {
        let full: Vec<u8> = [vec![0xf1, 4], vec![7; 101]].concat();
        for class in [0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0x00] {
            for kind in 0..=20 {
                for len in 0..full.len() {
                    let mut m = full[..len].to_vec();
                    if len > 0 {
                        m[0] = class;
                    }
                    if len > 1 {
                        m[1] = kind;
                    }
                    parse(&m);
                }
            }
        }
    }

    #[test]
    fn individual_call_layouts() {
        let m = call_setup(&[2; 16], 1234567, 7654321, false);
        assert_eq!((m.len(), m[61], m[62]), (103, 0, 1));
        let want = Message::CallSetup { call: [2; 16], state: 4, source: 1234567, destination: 7654321, number: String::new(), priority: 0, duplex: false, method: 1 };
        assert_eq!(parse(&m), want);
        assert_eq!(connect_request(&[2; 16], 1, 2, 0, false, 1).len(), 69);
        assert_eq!(connect_request(&[2; 16], 1, 2, 0, true, 1)[61], 1);
        assert_eq!(connect_confirm(&[2; 16], 1, 0).len(), 20);
        assert_eq!(simplex(&[2; 16], SIMPLEX_IDLE, NOT_GRANTED)[18..], [1, 0]);
        assert_eq!(call_signal(&[2; 16], ALERTING).len(), 18);
        assert_eq!(parse(&call_cause(&[2; 16], RELEASE, 1)), Message::CallEnd { call: [2; 16], state: 10, cause: 1 });
    }

    #[test]
    fn group_transmit() {
        let mut m = vec![0xf1, 2];
        m.extend([1; 16]);
        m.extend(1234567u32.to_le_bytes());
        m.extend(91u32.to_le_bytes());
        m.extend([3, 0, 0, 0]);
        assert_eq!(parse(&m), Message::GroupTx { call: [1; 16], source: 1234567, group: 91, priority: 3 });
    }

    #[test]
    fn service_json_preserves_whitespace() {
        let json = "{\n\t\"2345678\": {\"status\": 1}\n}";
        let mut m = vec![CLASS_SERVICE, SERVICE_PROFILES];
        m.extend_from_slice(json.as_bytes());
        m.push(0);
        assert_eq!(parse(&m), Message::Service { kind: SERVICE_PROFILES, json: json.into() });
    }
}
