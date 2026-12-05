//! Shackline core: the Brew protocol, with no interface code.

pub mod call;
pub mod client;
pub mod proto;
pub mod sds;
pub mod text;
pub mod transmit;
pub mod voice;

/// Replaces control characters so that text from the network cannot drive the terminal.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() || is_direction_override(c) { '\u{FFFD}' } else { c })
        .collect()
}

fn is_direction_override(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}
