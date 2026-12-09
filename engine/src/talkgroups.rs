//! The talkgroup list: a name for each talkgroup number, from FreeSTAR's list.
//! A copy is kept on disk and in memory, fetched on a thread of its own so that
//! nothing waits for it. Only a plain GET is made: nothing about the user is sent.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

use serde_json::Value;
use shackline_core::{clean, directory};

use crate::store;

/// FreeSTAR's list, in the form it publishes for programs.
pub const SOURCE: &str = "https://freestar.network/downloads/talkgroup_ids.json";

const FILE: &str = "talkgroups.json";
/// A list older than this is fetched again when the program starts.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);
/// Far more than the list needs.
const LARGEST: usize = 4 * 1024 * 1024;
/// Longest name kept.
const NAME: usize = 48;
/// For tests: where to fetch the list from.
const TEST_SOURCE: &str = "SHACKLINE_GROUPS_URL";

#[derive(Debug, Default)]
pub struct Groups {
    names: BTreeMap<u32, String>,
}

impl Groups {
    /// Reads the list: `{"results": [{"tgid": 91, "callsign": "Worldwide"}, ...]}`.
    /// (The list calls the name "callsign".)
    pub fn parse(data: &[u8]) -> Result<Groups, String> {
        if data.len() > LARGEST {
            return Err("this is too large to be the talkgroup list".into());
        }
        let text = String::from_utf8_lossy(data);
        let text = text.trim_start_matches('\u{FEFF}');
        if text.trim_start().starts_with('<') {
            return Err("this is a web page, not the talkgroup list".into());
        }
        let json: Value = serde_json::from_str(text).map_err(|e| format!("this is not the talkgroup list: {e}"))?;
        let rows = json.get("results").and_then(Value::as_array).ok_or("this is not the talkgroup list: it has no \"results\"")?;
        let mut names = BTreeMap::new();
        for row in rows {
            let number = match row.get("tgid") {
                Some(Value::Number(n)) => n.as_u64(),
                Some(Value::String(s)) => s.trim().parse().ok(),
                _ => None,
            };
            let Some(number) = number.filter(|n| (1..=0xff_ffff).contains(n)) else { continue };
            let name = row.get("callsign").or_else(|| row.get("name")).and_then(Value::as_str).unwrap_or_default();
            let name: String = clean(name.trim()).chars().take(NAME).collect();
            if !name.is_empty() {
                names.insert(number as u32, name);
            }
        }
        if names.is_empty() {
            return Err("the talkgroup list holds nothing".into());
        }
        Ok(Groups { names })
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// Talkgroups for what was typed: nothing typed gives them all, by number;
    /// digits give the numbers that start so; anything else gives the names that
    /// hold it, those that start with it first.
    pub fn find(&self, text: &str, most: usize) -> Vec<(u32, &str)> {
        let wanted = text.trim().to_lowercase();
        let mut found: Vec<(u32, &str)> = if wanted.is_empty() {
            self.names.iter().map(|(&id, n)| (id, n.as_str())).collect()
        } else if wanted.bytes().all(|b| b.is_ascii_digit()) {
            self.names.iter().filter(|(id, _)| id.to_string().starts_with(&wanted)).map(|(&id, n)| (id, n.as_str())).collect()
        } else {
            let mut by_name: Vec<(u32, &str)> = self.names.iter().filter(|(_, n)| n.to_lowercase().contains(&wanted)).map(|(&id, n)| (id, n.as_str())).collect();
            by_name.sort_by_key(|&(id, n)| {
                let lower = n.to_lowercase();
                (lower != wanted, !lower.starts_with(&wanted), lower, id)
            });
            by_name
        };
        found.truncate(most);
        found
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Work {
    Loading,
    Downloading,
}

#[derive(Default)]
struct State {
    list: Arc<Groups>,
    started: bool,
    busy: Option<Work>,
    problem: Option<String>,
    /// When the copy on disk was written, in seconds since 1970.
    updated: Option<u64>,
    /// Goes up whenever the list changes.
    revision: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard: MutexGuard<'_, Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

#[derive(Debug, Clone)]
pub struct Status {
    pub count: usize,
    pub updated: Option<u64>,
    pub busy: Option<Work>,
    pub problem: Option<String>,
    pub revision: u64,
}

fn path() -> Result<PathBuf, String> {
    store::data_file(FILE).map_err(|e| e.to_string())
}

fn source() -> Option<String> {
    if cfg!(feature = "test-hooks") && store::testing() {
        return env::var(TEST_SOURCE).ok();
    }
    if store::testing() {
        return None;
    }
    Some(SOURCE.into())
}

fn written(path: &Path) -> Option<u64> {
    fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs())
}

fn stale(updated: Option<u64>) -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    updated.is_none_or(|then| now.saturating_sub(then) >= STALE.as_secs())
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut data = Vec::new();
    file.take(LARGEST as u64 + 1).read_to_end(&mut data).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(data)
}

/// Takes `data` into use, and keeps a copy. A copy already there is only replaced
/// by something that reads as the list.
fn adopt(data: &[u8]) -> Result<(), String> {
    let list = Groups::parse(data)?;
    let path = path()?;
    let part = path.with_extension(format!("part.{}", std::process::id()));
    let kept = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&part, data)).and_then(|()| {
        let mut r = fs::rename(&part, &path);
        for wait in 1..=5 {
            if r.is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(15 * wait));
            r = fs::rename(&part, &path);
        }
        if r.is_err() {
            let _ = fs::remove_file(&part);
        }
        r
    });
    with(|s| {
        s.list = Arc::new(list);
        s.revision += 1;
        s.updated = written(&path);
    });
    kept.map_err(|e| format!("the talkgroup list is in use but could not be saved: {e}"))
}

fn fetch() -> Result<(), String> {
    let address = source().ok_or("no address to fetch the talkgroup list from")?;
    adopt(&directory::download(&address)?)
}

/// Runs `job` unless one is running already.
fn run(work: Work, job: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let free = with(|s| {
        let free = s.busy.is_none();
        if free {
            s.busy = Some(work);
            s.problem = None;
        }
        free
    });
    if !free {
        return;
    }
    let spawned = thread::Builder::new().name("talkgroups".into()).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Err("reading the talkgroup list failed".into()));
        with(|s| {
            s.busy = None;
            s.problem = result.err();
        });
    });
    if let Err(e) = spawned {
        with(|s| {
            s.busy = None;
            s.problem = Some(e.to_string());
        });
    }
}

/// Once per run: reads the copy on disk, then fetches a new one if it is missing
/// or old and the user lets the lists update by themselves.
fn start() {
    if with(|s| std::mem::replace(&mut s.started, true)) {
        return;
    }
    let automatic = !store::load().manual_list;
    run(Work::Loading, move || {
        let path = path()?;
        let mut loaded = Ok(());
        if path.exists() {
            loaded = read(&path).and_then(|data| Groups::parse(&data)).map(|list| {
                with(|s| {
                    s.list = Arc::new(list);
                    s.revision += 1;
                    s.updated = written(&path);
                })
            });
        }
        let updated = with(|s| s.updated);
        if automatic && stale(updated) && source().is_some() {
            with(|s| s.busy = Some(Work::Downloading));
            return fetch();
        }
        loaded
    });
}

pub fn status() -> Status {
    start();
    with(|s| Status { count: s.list.len(), updated: s.updated, busy: s.busy, problem: s.problem.clone(), revision: s.revision })
}

/// Fetches the list now.
pub fn update() {
    start();
    run(Work::Downloading, fetch);
}

/// The list as it is now.
pub fn list() -> Arc<Groups> {
    start();
    with(|s| s.list.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up talkgroups.
    const LIST: &str = r#"{"results": [
        {"tgid": 91, "callsign": "Worldwide", "id": "91"},
        {"tgid": 9990, "callsign": "Parrot", "id": "9990"},
        {"tgid": "310", "callsign": "TAC 310"},
        {"tgid": 3100, "callsign": "Worldwide Chat"},
        {"tgid": 0, "callsign": "Not a group"},
        {"tgid": 16777216, "callsign": "Too big"},
        {"tgid": 5, "callsign": "  "},
        {"tgid": "x", "callsign": "Not a number"},
        {"callsign": "No number"}
    ]}"#;

    #[test]
    fn reads_the_list() {
        let list = Groups::parse(format!("\u{FEFF}{LIST}").as_bytes()).unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list.get(91), Some("Worldwide"));
        assert_eq!(list.get(310), Some("TAC 310"));
        assert_eq!(list.get(5), None);
        assert_eq!(list.get(0), None);
    }

    #[test]
    fn names_are_cleaned_and_cut() {
        let long = "x".repeat(200);
        let list = Groups::parse(format!(r#"{{"results": [{{"tgid": 1, "callsign": "a\u0007b"}}, {{"tgid": 2, "name": "{long}"}}]}}"#).as_bytes()).unwrap();
        assert_eq!(list.get(1), Some("a\u{FFFD}b"));
        assert_eq!(list.get(2).unwrap().chars().count(), NAME);
    }

    #[test]
    fn refuses_what_is_not_the_list() {
        for data in ["<!DOCTYPE html><title>Checking</title>", "", "[]", "{}", r#"{"results": []}"#, r#"{"results": [{"tgid": 0, "callsign": "x"}]}"#, "tgid,callsign\n1,x"] {
            assert!(Groups::parse(data.as_bytes()).is_err(), "{data}");
        }
        assert!(Groups::parse(&vec![b' '; LARGEST + 1]).is_err());
    }

    #[test]
    fn finds_by_number_and_by_name() {
        let list = Groups::parse(LIST.as_bytes()).unwrap();
        let ids = |text| list.find(text, 10).iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(ids(""), [91, 310, 3100, 9990]);
        assert_eq!(ids("31"), [310, 3100]);
        assert_eq!(ids("9990"), [9990]);
        assert_eq!(ids("world"), [91, 3100]);
        assert_eq!(ids("  CHAT "), [3100]);
        assert_eq!(ids("tac"), [310]);
        assert_eq!(ids("worldwide"), [91, 3100]);
        assert!(ids("nothing like it").is_empty());
        assert_eq!(list.find("", 2).len(), 2);
    }
}
