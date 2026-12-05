//! The framing of Google Cast's CASTV2 channel: a four octet length, then a small
//! protobuf message whose text payload is JSON.

/// More than any message we expect; a longer one means the stream is not what we think.
const MOST: usize = 256 * 1024;

pub const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
pub const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub const MEDIA: &str = "urn:x-cast:com.google.cast.media";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    pub source: String,
    pub destination: String,
    pub namespace: String,
    /// Empty for a binary payload, which we have no use for.
    pub text: String,
}

fn number(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn text(field: u8, value: &str, out: &mut Vec<u8>) {
    out.push(field << 3 | 2);
    number(value.len() as u64, out);
    out.extend_from_slice(value.as_bytes());
}

/// The message with its length in front, ready to send.
pub fn encode(m: &Message) -> Vec<u8> {
    // Protocol version 0, then the names, then payload type 0 (text) and the text.
    let mut body = vec![1 << 3, 0];
    text(2, &m.source, &mut body);
    text(3, &m.destination, &mut body);
    text(4, &m.namespace, &mut body);
    body.extend_from_slice(&[5 << 3, 0]);
    text(6, &m.text, &mut body);
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend(body);
    frame
}

fn read_number(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&first, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(first & 0x7f) << shift;
        if first < 0x80 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(data: &mut &'a [u8], length: u64) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(usize::try_from(length).ok()?)?;
    *data = rest;
    Some(head)
}

fn decode(mut data: &[u8]) -> Option<Message> {
    let mut m = Message::default();
    while !data.is_empty() {
        let tag = read_number(&mut data)?;
        match tag & 7 {
            0 => {
                read_number(&mut data)?;
            }
            2 => {
                let length = read_number(&mut data)?;
                let value = take(&mut data, length)?;
                let into = match tag >> 3 {
                    2 => &mut m.source,
                    3 => &mut m.destination,
                    4 => &mut m.namespace,
                    6 => &mut m.text,
                    _ => continue,
                };
                *into = std::str::from_utf8(value).ok()?.to_string();
            }
            1 => {
                take(&mut data, 8)?;
            }
            5 => {
                take(&mut data, 4)?;
            }
            _ => return None,
        }
    }
    (!m.namespace.is_empty()).then_some(m)
}

/// Takes the next whole message off the front of what has arrived, if one is there.
pub fn next(arrived: &mut Vec<u8>) -> Result<Option<Message>, &'static str> {
    let Some(head) = arrived.first_chunk::<4>() else { return Ok(None) };
    let length = u32::from_be_bytes(*head) as usize;
    if length == 0 || length > MOST {
        return Err("the device sent something that is not a Cast message");
    }
    if arrived.len() < 4 + length {
        return Ok(None);
    }
    let message = decode(&arrived[4..4 + length]).ok_or("the device sent a message that cannot be read")?;
    arrived.drain(..4 + length);
    Ok(Some(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Message {
        Message { source: "sender-0".into(), destination: "receiver-0".into(), namespace: HEARTBEAT.into(), text: "{\"type\":\"PING\"}".repeat(20) }
    }

    #[test]
    fn a_message_comes_back_as_sent_however_it_arrives() {
        let frame = encode(&sample());
        let mut arrived = Vec::new();
        let mut got = Vec::new();
        for piece in [&frame[..], &frame[..]].concat().chunks(7) {
            arrived.extend_from_slice(piece);
            while let Some(m) = next(&mut arrived).unwrap() {
                got.push(m);
            }
        }
        assert_eq!(got, [sample(), sample()]);
        assert!(arrived.is_empty());
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(next(&mut vec![0xff; 8]).is_err());
        assert!(next(&mut vec![0, 0, 0, 3, 0xff, 0xff, 0xff]).is_err());
        // A length running past the end of the message.
        assert!(next(&mut vec![0, 0, 0, 3, 0x12, 0x40, b'a']).is_err());
    }
}
