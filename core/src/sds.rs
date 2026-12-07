//! Best-effort reading of text messages (SDS type 4 PDUs, ETSI EN 300 392-2).
//! The caller should always show the raw octets as well.

use crate::clean_multiline;

/// Returns the text of a message if its layout is one we recognise.
pub fn text(data: &[u8]) -> Option<String> {
    match *data.first()? {
        // Simple text messaging: protocol identifier, coding scheme, [3-byte timestamp], text.
        0x02 | 0x09 => {
            let coding = *data.get(1)?;
            let start = if coding & 0x80 != 0 { 5 } else { 2 };
            decode(coding & 0x7f, data.get(start..)?)
        }
        // Text messaging with the transport layer (SDS-TL).
        0x82 | 0x89 => {
            let flags = *data.get(1)?;
            // Only SDS-TRANSFER (type 0) without storage fields is handled.
            if flags >> 4 != 0 || flags & 1 != 0 {
                return None;
            }
            // data[2] is the message reference.
            let coding = *data.get(3)?;
            let start = if coding & 0x80 != 0 { 7 } else { 4 };
            decode(coding & 0x7f, data.get(start..)?)
        }
        _ => None,
    }
}

/// Protocol identifier of text messaging with the transport layer.
const TEXT_TL: u8 = 0x82;
/// Most characters in a message, by coding. A type 4 message holds 2047 bits.
pub const LONGEST: usize = 160;
const LONGEST_WIDE: usize = 80;

/// A delivery report from the station that received our message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Report {
    pub reference: u8,
    /// Zero: received.
    pub status: u8,
}

pub fn report(data: &[u8]) -> Option<Report> {
    match data {
        [0x82 | 0x89, flags, status, reference, ..] if flags >> 4 == 1 => Some(Report { reference: *reference, status: *status }),
        _ => None,
    }
}

/// The reference to quote if the sender of this message asks to be told it arrived.
pub fn report_wanted(data: &[u8]) -> Option<(u8, u8)> {
    match data {
        [pid @ (0x82 | 0x89), flags, reference, ..] if flags >> 4 == 0 && flags & 0x0c != 0 => Some((*pid, *reference)),
        _ => None,
    }
}

pub fn build_report(pid: u8, reference: u8) -> Vec<u8> {
    vec![pid, 0x10, 0, reference]
}

/// A text message: Latin-1 where every character fits, otherwise UCS-2.
pub fn build(text: &str, reference: u8, ask_report: bool) -> Result<Vec<u8>, String> {
    let length = text.chars().count();
    if length == 0 {
        return Err("the message is empty".into());
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err("the message holds characters that cannot be sent".into());
    }
    let narrow = text.chars().all(|c| u32::from(c) <= 0xff);
    let longest = if narrow { LONGEST } else { LONGEST_WIDE };
    let units = if narrow { length } else { text.encode_utf16().count() };
    if units > longest {
        return Err(format!("the message is too long: {longest} characters at most"));
    }
    let mut data = vec![TEXT_TL, if ask_report { 0x04 } else { 0 }, reference, if narrow { 0x01 } else { 0x1a }];
    if narrow {
        data.extend(text.chars().map(|c| c as u8));
    } else {
        data.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    }
    Ok(data)
}

fn decode(scheme: u8, body: &[u8]) -> Option<String> {
    let text = match scheme {
        0x00 => seven_bit(body),
        0x01 => body.iter().map(|&b| b as char).collect(),
        0x1a => {
            let units: Vec<u16> = body.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        _ => return None,
    };
    Some(clean_multiline(text.trim_end_matches('\0')))
}

/// Seven bit characters packed least significant bit first. Basic Latin only is reliable.
fn seven_bit(body: &[u8]) -> String {
    (0..body.len() * 8 / 7)
        .map(|i| {
            let bit = i * 7;
            let low = body[bit / 8] as u16;
            let high = *body.get(bit / 8 + 1).unwrap_or(&0) as u16;
            ((((high << 8 | low) >> (bit % 8)) & 0x7f) as u8) as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_and_transport_text() {
        assert_eq!(text(b"\x02\x01Hello").unwrap(), "Hello");
        assert_eq!(text(b"\x02\x81\x11\x22\x33Hello").unwrap(), "Hello");
        assert_eq!(text(b"\x02\x9a\x11\x22\x33\x00H\x00i").unwrap(), "Hi");
        assert_eq!(text(b"\x82\x04\x07\x01Hello").unwrap(), "Hello");
        assert_eq!(text(b"\x82\x00\x07\x81\x00\x00\x00Hi").unwrap(), "Hi");
        assert_eq!(text(b"\x02\x1a\x00H\x00i").unwrap(), "Hi");
        assert_eq!(text(&[0x02, 0x00, 0xe8, 0x32, 0x9b, 0xfd, 0x06]).unwrap(), "hello");
        let multiline = build("line 1\nline 2", 1, false).unwrap();
        assert_eq!(text(&multiline).unwrap(), "line 1\nline 2");
    }

    #[test]
    fn what_we_send() {
        let data = build("Hello", 7, true).unwrap();
        assert_eq!(data, b"\x82\x04\x07\x01Hello");
        assert_eq!(text(&data).unwrap(), "Hello");
        assert_eq!(report_wanted(&data), Some((0x82, 7)));
        assert_eq!(report_wanted(&build("Hello", 7, false).unwrap()), None);
        assert_eq!(report(&build_report(0x82, 7)), Some(Report { reference: 7, status: 0 }));
        assert_eq!(report(&data), None);
        let wide = build("73 \u{3a9}", 1, false).unwrap();
        assert_eq!((wide[3], text(&wide).unwrap().as_str()), (0x1a, "73 \u{3a9}"));
        assert!(build("", 0, false).is_err());
        assert!(build(&"x".repeat(161), 0, false).is_err());
        assert!(build(&"x".repeat(160), 0, false).is_ok());
        assert!(build(&"\u{3a9}".repeat(81), 0, false).is_err());
        assert!(build("a\u{1b}", 0, false).is_err());
    }

    #[test]
    fn unknown_or_truncated() {
        assert_eq!(text(b""), None);
        assert_eq!(text(b"\x82\x10\x07\x00"), None);
        assert_eq!(text(b"\x0a\x01\x02"), None);
        assert_eq!(text(b"\x82\x00\x07\x81"), None);
    }

    #[test]
    fn control_characters_are_replaced() {
        assert_eq!(text(b"\x02\x01a\x1bb").unwrap(), "a\u{FFFD}b");
    }
}
