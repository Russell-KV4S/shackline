//! Who a DMR ID belongs to, from RadioID.net's list of registered users.
//!
//! The whole list is fetched and looked up on this computer, so no ID that has
//! been heard is ever sent anywhere.

use std::collections::HashMap;
use std::time::Duration;

use crate::{clean, is_this_computer};

/// The list as RadioID publishes it for programs.
pub const SOURCE: &str = "https://radioid.net/static/user.csv";

const USER_AGENT: &str = concat!("Shackline/", env!("CARGO_PKG_VERSION"));
const TIMEOUT: Duration = Duration::from_secs(300);
/// Far more than the list needs, and little enough to hold.
pub const LARGEST: u64 = 100 * 1024 * 1024;
/// Longest piece of text kept from the list.
const FIELD: usize = 48;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub callsign: String,
    pub name: String,
    /// City, state and country, as far as given.
    pub place: String,
}

#[derive(Debug, Default)]
pub struct Directory {
    entries: HashMap<u32, Entry>,
}

/// Splits one line of comma separated values. A field in quotes may hold commas,
/// and two quotes there stand for one.
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted => {
                if chars.next_if_eq(&'"').is_some() {
                    field.push('"');
                } else {
                    quoted = false;
                }
            }
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out
}

fn tidy(text: &str) -> String {
    clean(text.trim()).chars().take(FIELD).collect()
}

impl Directory {
    /// Reads the list. Columns are found by the names in the first line, so their
    /// order and any others do not matter.
    pub fn parse(data: &[u8]) -> Result<Directory, String> {
        let text = String::from_utf8_lossy(data);
        let text = text.trim_start_matches('\u{FEFF}');
        if text.trim_start().starts_with('<') {
            return Err("this is a web page, not the list".into());
        }
        let mut lines = text.lines();
        let head: Vec<String> = fields(lines.next().unwrap_or_default()).iter().map(|h| h.trim().to_ascii_uppercase()).collect();
        let column = |name: &str| head.iter().position(|h| h == name);
        let (Some(id), Some(call)) = (column("RADIO_ID"), column("CALLSIGN")) else {
            return Err("this is not RadioID's user.csv: its first line does not name RADIO_ID and CALLSIGN".into());
        };
        let (first, last) = (column("FIRST_NAME"), column("LAST_NAME"));
        let place = [column("CITY"), column("STATE"), column("COUNTRY")];

        let mut entries = HashMap::new();
        for line in lines {
            let row = fields(line);
            let at = |i: Option<usize>| i.and_then(|i| row.get(i)).map(|f| tidy(f)).unwrap_or_default();
            let Ok(number) = at(Some(id)).parse::<u32>() else { continue };
            let callsign = at(Some(call)).to_ascii_uppercase();
            if !(1..=0xff_ffff).contains(&number) || callsign.is_empty() {
                continue;
            }
            let join = |parts: &[Option<usize>], by: &str| parts.iter().map(|&i| at(i)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(by);
            entries.insert(number, Entry { callsign, name: join(&[first, last], " "), place: join(&place, ", ") });
        }
        if entries.is_empty() {
            return Err("the list holds nobody".into());
        }
        Ok(Directory { entries })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.get(&id)
    }

    /// Stations whose callsign starts with `text`: exact matches first, then by
    /// callsign and ID. One person often has several IDs.
    pub fn find(&self, text: &str, most: usize) -> Vec<(u32, &Entry)> {
        let wanted = text.trim().to_ascii_uppercase();
        if wanted.len() < 3 {
            return Vec::new();
        }
        let mut found: Vec<(u32, &Entry)> = self.entries.iter().filter(|(_, e)| e.callsign.starts_with(&wanted)).map(|(&id, e)| (id, e)).collect();
        found.sort_by(|a, b| (a.1.callsign != wanted, &a.1.callsign, a.0).cmp(&(b.1.callsign != wanted, &b.1.callsign, b.0)));
        found.truncate(most);
        found
    }
}

/// Fetches the list. Only over https, except from this computer.
pub fn download(address: &str) -> Result<Vec<u8>, String> {
    let url = url::Url::parse(address).map_err(|_| "the list's address is not a valid URL")?;
    let local = is_this_computer(&url);
    if !(url.scheme() == "https" || (url.scheme() == "http" && local)) {
        return Err("the list is only fetched over https".into());
    }
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let mut config = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).https_only(!local).timeout_global(Some(TIMEOUT));
    if local {
        config = config.proxy(None).max_redirects(0);
    }
    let agent: ureq::Agent = config.build().into();
    let mut response = agent.get(url.as_str()).header("User-Agent", USER_AGENT).call().map_err(|e| format!("cannot fetch the list: {e}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("the site answered HTTP {status}"));
    }
    response.body_mut().with_config().limit(LARGEST).read_to_vec().map_err(|e| format!("the list did not arrive whole: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up stations.
    const LIST: &str = "RADIO_ID,CALLSIGN,FIRST_NAME,LAST_NAME,CITY,STATE,COUNTRY\r\n\
        1000001,n0call,Alex,Example,Springfield,Illinois,United States\r\n\
        1000002,N0CALL,Alex,,,,\r\n\
        1000003,N0CALLX,\"Sam \"\"Sparks\"\"\",\"Jones, Jr\",\"Town\",,England\r\n\
        junk,M0ABC,,,,,\r\n\
        1000004,,Nobody,,,,\r\n\
        99999999,M0ABC,,,,,\r\n";

    #[test]
    fn reads_the_list() {
        let list = Directory::parse(format!("\u{FEFF}{LIST}").as_bytes()).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.get(1000001),
            Some(&Entry { callsign: "N0CALL".into(), name: "Alex Example".into(), place: "Springfield, Illinois, United States".into() })
        );
        assert_eq!(list.get(1000002).unwrap().place, "");
        let sam = list.get(1000003).unwrap();
        assert_eq!((sam.name.as_str(), sam.place.as_str()), ("Sam \"Sparks\" Jones, Jr", "Town, England"));
        assert!(list.get(1000004).is_none());
    }

    #[test]
    fn columns_are_found_by_name() {
        let list = Directory::parse(b"callsign,extra,radio_id\nM0ABC,?,2000001\n").unwrap();
        assert_eq!(list.get(2000001).unwrap().callsign, "M0ABC");
        assert_eq!(list.get(2000001).unwrap().name, "");
    }

    #[test]
    fn refuses_what_is_not_the_list() {
        for data in ["<!DOCTYPE html><title>Checking your browser</title>", "", "a,b,c\n1,2,3", "RADIO_ID,CALLSIGN\n"] {
            assert!(Directory::parse(data.as_bytes()).is_err(), "{data}");
        }
    }

    #[test]
    fn finds_by_callsign() {
        let list = Directory::parse(LIST.as_bytes()).unwrap();
        let ids = |text| list.find(text, 8).iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(ids("n0call"), [1000001, 1000002, 1000003]);
        assert_eq!(ids("N0CALLX"), [1000003]);
        assert!(ids("N0").is_empty());
        assert_eq!(list.find("N0C", 2).len(), 2);
    }

    #[test]
    fn fetches_only_securely() {
        assert!(download("http://example.com/user.csv").unwrap_err().contains("https"));
        assert!(download("file:///user.csv").unwrap_err().contains("https"));
    }

    #[test]
    fn space_before_quoted_field_is_trimmed() {
        let list = Directory::parse(b"RADIO_ID,CALLSIGN,FIRST_NAME,LAST_NAME\n1000001,N0CALL, \"Jones, Jr\",Smith\n").unwrap();
        assert_eq!(list.get(1000001).unwrap().name, "Jones, Jr Smith");
    }
}
