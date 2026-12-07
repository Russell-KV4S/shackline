//! Keeps the callsign list: a copy on disk and in memory, fetched or imported on
//! a thread of its own so that nothing waits for it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

use shackline_core::directory::{self, Directory};

use crate::store;

const FILE: &str = "user.csv";
/// A list older than this is fetched again when the program starts.
const STALE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// For tests: where to fetch the list from.
const TEST_SOURCE: &str = "SHACKLINE_DIRECTORY_URL";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Work {
    Loading,
    Downloading,
    Importing,
}

#[derive(Default)]
struct State {
    list: Arc<Directory>,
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
    Some(directory::SOURCE.into())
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
    file.take(directory::LARGEST + 1).read_to_end(&mut data).map_err(|e| format!("{}: {e}", path.display()))?;
    if data.len() as u64 > directory::LARGEST {
        return Err(format!("{} is too large to be the list", path.display()));
    }
    Ok(data)
}

/// Takes `data` into use, and keeps a copy. A copy already there is only replaced
/// by something that reads as the list.
fn adopt(data: &[u8]) -> Result<(), String> {
    let list = Directory::parse(data)?;
    let path = path()?;
    let part = path.with_extension(format!("part.{}", std::process::id()));
    let kept = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&part, data)).and_then(|()| {
        let mut r = fs::rename(&part, &path);
        for wait in 1..=5 {
            if r.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15 * wait));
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
    kept.map_err(|e| format!("the list is in use but could not be saved: {e}"))
}

fn fetch() -> Result<(), String> {
    let address = source().ok_or("no address to fetch the list from")?;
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
    let spawned = thread::Builder::new().name("directory".into()).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Err("reading the list failed".into()));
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
/// or old and the user lets the list update by itself.
fn start() {
    if with(|s| std::mem::replace(&mut s.started, true)) {
        return;
    }
    let automatic = !store::load().manual_list;
    run(Work::Loading, move || {
        let path = path()?;
        let mut loaded = Ok(());
        if path.exists() {
            loaded = read(&path).and_then(|data| Directory::parse(&data)).map(|list| {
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

/// Takes the list from a file the user has downloaded.
pub fn import(file: PathBuf) {
    with(|s| s.started = true);
    run(Work::Importing, move || adopt(&read(&file)?));
}

/// The list as it is now.
pub fn list() -> Arc<Directory> {
    start();
    with(|s| s.list.clone())
}
