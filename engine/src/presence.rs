//! Which stations are on the network now, as the server answers when asked about
//! them (Brew service messages 1 and 2). There is no way to ask who is on: only
//! whether given stations are.

use serde_json::Value;

/// What the server says about one station.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: u32,
    /// Registered now. The specification gives a status only "when registered".
    pub on: bool,
    /// The callsign the server knows, if it gave one.
    pub call: Option<String>,
}

/// Most stations asked about at once.
pub const MOST: usize = 50;

/// Reads the answer, an object keyed by ISSI. Anything not understood is left out.
pub fn profiles(json: &str) -> Vec<Profile> {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    map.iter()
        .filter_map(|(key, entry)| {
            let id: u32 = key.trim().parse().ok().filter(|id| (1..=0xff_ffff).contains(id))?;
            let entry = entry.as_object()?;
            let blocked = entry.get("active").and_then(Value::as_bool) == Some(false);
            let registered = match entry.get("status") {
                Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
                Some(Value::Bool(b)) => *b,
                Some(Value::String(s)) => {
                    let t = s.trim();
                    !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")
                }
                _ => false,
            };
            let call = entry
                .get("call")
                .and_then(Value::as_str)
                .map(|c| c.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '-').take(16).collect::<String>())
                .filter(|c| !c.is_empty());
            Some(Profile { id, on: registered && !blocked, call })
        })
        .take(MOST * 4)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_as_specified() {
        let json = r#"{
            "2345678": { "call": "N0CALL", "text": "APRS text", "active": true, "status": 1, "date": "2025-03-10T00:00:00.000000Z" },
            "3456789": { "call": "M0ABC" },
            "4567890": { "status": 1, "active": false },
            "nonsense": { "status": 1 },
            "0": { "status": 1 }
        }"#;
        let mut got = profiles(json);
        got.sort_by_key(|p| p.id);
        assert_eq!(
            got,
            vec![
                Profile { id: 2345678, on: true, call: Some("N0CALL".into()) },
                Profile { id: 3456789, on: false, call: Some("M0ABC".into()) },
                Profile { id: 4567890, on: false, call: None },
            ]
        );
    }

    #[test]
    fn nonsense_gives_nothing() {
        for json in ["", "[]", "{", "null", r#"{"2345678": 5}"#] {
            assert!(profiles(json).is_empty(), "{json}");
        }
    }

    #[test]
    fn callsigns_are_cleaned() {
        let got = profiles(r#"{"2345678": {"call": " G4\u001b[31mXYZ/P "}}"#);
        assert_eq!(got[0].call.as_deref(), Some("G431mXYZ/P"));
        let off = profiles(r#"{"2345678": {"status": "false"}, "3456789": {"status": " 0 "}}"#);
        assert!(!off[0].on && !off[1].on);
    }
}
