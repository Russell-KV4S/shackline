//! Following text messages: what arrives, what we send, and whether ours got there.
//!
//! The layouts follow the Brew specification and what `brew-server` and
//! TetraTerminal do. Sending has not yet been seen against TetraX.

use std::collections::HashMap;

use crate::proto::{self, CallId, Message};
use crate::sds;

/// Most entries kept in each table.
const KEPT: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// `to` is our own ID, or a talkgroup. `text` is absent if we cannot read it.
    Received { from: u32, to: u32, group: bool, text: Option<String> },
    /// Our message `id` has been handed to the connection.
    Sent { id: u32 },
    Delivered { id: u32 },
    Failed { id: u32, why: String },
}

#[derive(Default)]
pub struct Texts {
    issi: u32,
    /// Source and destination announced, by call identifier.
    announced: HashMap<CallId, (u32, u32)>,
    /// Our messages to stations, by call identifier and by station and reference.
    calls: HashMap<CallId, u32>,
    references: HashMap<(u32, u8), u32>,
    reference: u8,
}

impl Texts {
    pub fn new(issi: u32) -> Self {
        Texts { issi, ..Texts::default() }
    }

    /// Sends `text` to a station, or to a talkgroup. `call` is a new identifier.
    pub fn send(&mut self, id: u32, to: u32, group: bool, text: &str, call: CallId, out: &mut Vec<Vec<u8>>) -> Note {
        if to == 0 || to > 0xff_ffff || (!group && to == self.issi) {
            return Note::Failed { id, why: "that number cannot be sent to".into() };
        }
        self.reference = self.reference.wrapping_add(1);
        // A talkgroup is not asked for reports: every listener would send one.
        let data = match sds::build(text, self.reference, !group) {
            Ok(d) => d,
            Err(why) => return Note::Failed { id, why },
        };
        if !group {
            if self.calls.len() >= KEPT {
                self.calls.clear();
                self.references.clear();
            }
            self.calls.insert(call, id);
            self.references.insert((to, self.reference), id);
        }
        out.push(proto::short_transfer(&call, self.issi, to));
        out.push(proto::sds_frame(&call, &data));
        Note::Sent { id }
    }

    /// Takes a message from the server. `fresh` is a new identifier, for a report
    /// if one is due. (The receipt to the server is sent by the connection itself.)
    pub fn message(&mut self, message: &Message, fresh: CallId, out: &mut Vec<Vec<u8>>) -> Option<Note> {
        match message {
            Message::ShortTransfer { call, source, destination } => {
                if self.announced.len() >= KEPT {
                    self.announced.clear();
                }
                self.announced.insert(*call, (*source, *destination));
                None
            }
            Message::Frame { call, kind: proto::FRAME_SDS, data, .. } => {
                let (from, to) = self.announced.remove(call).unwrap_or((0, 0));
                if from == self.issi {
                    return None; // our own talkgroup message, sent back
                }
                if let Some(report) = sds::report(data) {
                    let id = self.references.remove(&(from, report.reference))?;
                    return Some(match report.status {
                        0..0x20 => Note::Delivered { id },
                        status => Note::Failed { id, why: format!("the other station reported status 0x{status:02x}") },
                    });
                }
                let private = to == self.issi;
                if private
                    && from != 0
                    && let Some((pid, reference)) = sds::report_wanted(data)
                {
                    out.push(proto::short_transfer(&fresh, self.issi, from));
                    out.push(proto::sds_frame(&fresh, &sds::build_report(pid, reference)));
                }
                Some(Note::Received { from, to, group: !private && to != 0, text: sds::text(data) })
            }
            Message::Frame { call, kind: proto::FRAME_SDS_REPORT, data, .. } => {
                let id = self.calls.remove(call)?;
                match data.first() {
                    Some(0) => Some(Note::Delivered { id }),
                    Some(status) => Some(Note::Failed { id, why: format!("the network reported status {status}") }),
                    None => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: u32 = 1234567;
    const THEM: u32 = 7654321;

    fn deliver(texts: &mut Texts, messages: &[Vec<u8>]) -> (Vec<Note>, Vec<Vec<u8>>) {
        let mut out = Vec::new();
        let notes = messages.iter().filter_map(|m| texts.message(&proto::parse(m), [9; 16], &mut out)).collect();
        (notes, out)
    }

    #[test]
    fn a_message_and_its_report() {
        let (mut ours, mut theirs) = (Texts::new(US), Texts::new(THEM));
        let mut sent = Vec::new();
        assert_eq!(ours.send(5, THEM, false, "Hi", [1; 16], &mut sent), Note::Sent { id: 5 });
        assert_eq!((sent[0].len(), sent[1].len()), (58, 26));
        let (got, reply) = deliver(&mut theirs, &sent);
        assert_eq!(got, [Note::Received { from: US, to: THEM, group: false, text: Some("Hi".into()) }]);
        assert_eq!(deliver(&mut ours, &reply).0, [Note::Delivered { id: 5 }]);
    }

    #[test]
    fn the_network_receipt() {
        let mut ours = Texts::new(US);
        ours.send(6, THEM, false, "Hi", [2; 16], &mut Vec::new());
        assert_eq!(deliver(&mut ours, &[proto::sds_report(&[2; 16], 0)]).0, [Note::Delivered { id: 6 }]);
    }

    #[test]
    fn talkgroups_are_not_asked_for_reports() {
        let (mut ours, mut theirs) = (Texts::new(US), Texts::new(THEM));
        let mut sent = Vec::new();
        ours.send(7, 91, true, "CQ", [3; 16], &mut sent);
        let (got, reply) = deliver(&mut theirs, &sent);
        assert_eq!(got, [Note::Received { from: US, to: 91, group: true, text: Some("CQ".into()) }]);
        assert!(reply.is_empty());
        assert!(deliver(&mut ours, &sent).0.is_empty(), "our own message sent back");
    }

    #[test]
    fn bad_requests_send_nothing() {
        let mut ours = Texts::new(US);
        let mut out = Vec::new();
        for (to, text) in [(0, "x"), (US, "x"), (THEM, "")] {
            assert!(matches!(ours.send(1, to, false, text, [0; 16], &mut out), Note::Failed { .. }));
        }
        assert!(out.is_empty());
    }
}
