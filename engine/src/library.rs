//! The recordings the app keeps: WAV files and an index of them, newest first.
//! The oldest are deleted beyond a limit. Nothing here leaves the computer.
//!
//! Only files named in the index are ever deleted.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use shackline_core::voice::SAMPLE_RATE;

use crate::record::{read_wav, wav};

const INDEX: &str = "index.json";
pub const KEEP: u32 = 50;
pub const FEWEST: u32 = 10;
pub const MOST: u32 = 200;
/// Shorter than this is a stray key press, not worth keeping.
const SHORTEST: usize = SAMPLE_RATE as usize * 3 / 10;
/// Silence put between recordings that are joined.
const GAP: usize = SAMPLE_RATE as usize * 400 / 1000;
/// Longest joined recording: two hours.
const LONGEST: usize = SAMPLE_RATE as usize * 7200;
const TITLE: usize = 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub id: String,
    /// When it began, in milliseconds since 1970.
    pub time: u64,
    /// We transmitted it.
    pub sent: bool,
    /// Joined from others.
    pub combined: bool,
    /// An individual call.
    pub private: bool,
    /// The talkgroup, or for an individual call the other station. Zero if mixed.
    pub group: u32,
    /// Who spoke. Zero if more than one.
    pub source: u32,
    pub seconds: f64,
    pub file: String,
    pub size: u64,
    /// Received and not yet replayed.
    pub unheard: bool,
    /// A name the user gave a joined recording.
    pub title: String,
}

/// What is known of a recording before it is written.
#[derive(Debug, Clone, Copy)]
pub struct About {
    pub time: SystemTime,
    pub sent: bool,
    pub private: bool,
    pub group: u32,
    pub source: u32,
}

/// One reader or writer of an index at a time.
static LOCK: Mutex<()> = Mutex::new(());
static REVISION: AtomicU64 = AtomicU64::new(1);

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Goes up whenever the recordings change.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn seconds(samples: usize) -> f64 {
    (samples as f64 * 100.0 / f64::from(SAMPLE_RATE)).round() / 100.0
}

/// A file name from the index, which must not lead out of the folder.
fn plain(name: &str) -> bool {
    name.ends_with(".wav") && Path::new(name).file_name().is_some_and(|f| f == name) && !name.contains(['/', '\\', ':'])
}

pub struct Library {
    folder: PathBuf,
}

impl Library {
    pub fn new(folder: PathBuf) -> Self {
        Library { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn read(&self) -> io::Result<Vec<Clip>> {
        let path = self.folder.join(INDEX);
        let data = match fs::read(&path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        match serde_json::from_slice::<Vec<Clip>>(&data) {
            Ok(mut clips) => {
                clips.retain(|c| plain(&c.file) && self.folder.join(&c.file).is_file());
                Ok(clips)
            }
            // Set aside rather than written over.
            Err(_) => fs::rename(&path, self.folder.join("index.damaged.json")).map(|()| Vec::new()),
        }
    }

    fn write(&self, clips: &[Clip]) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let part = self.folder.join("index.part");
        {
            let mut file = fs::File::create(&part)?;
            file.write_all(&serde_json::to_vec_pretty(clips)?)?;
            file.sync_all()?;
        }
        let target = self.folder.join(INDEX);
        // A virus scanner may hold the old index for a moment.
        let mut result = fs::rename(&part, &target);
        for wait in 1..=5 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15 * wait));
            result = fs::rename(&part, &target);
        }
        if result.is_ok() {
            REVISION.fetch_add(1, Ordering::Relaxed);
        } else {
            let _ = fs::remove_file(&part);
        }
        result
    }

    fn discard(&self, clip: &Clip) {
        if plain(&clip.file) {
            let _ = fs::remove_file(self.folder.join(&clip.file));
        }
    }

    fn prune(&self, clips: &mut Vec<Clip>, most: u32, removed: &mut Vec<Clip>) -> bool {
        let most = most.clamp(FEWEST, MOST) as usize;
        let over = clips.len() > most;
        while clips.len() > most {
            if let Some(oldest) = clips.pop() {
                removed.push(oldest);
            }
        }
        over
    }

    /// Writes `samples` under a new name beginning with `stem`; never over a file.
    fn create(&self, stem: &str, samples: &[i16]) -> io::Result<(String, u64)> {
        fs::create_dir_all(&self.folder)?;
        for n in 1.. {
            let name = if n == 1 { format!("{stem}.wav") } else { format!("{stem}-{n}.wav") };
            match OpenOptions::new().write(true).create_new(true).open(self.folder.join(&name)) {
                Ok(mut file) => {
                    let data = wav(samples);
                    file.write_all(&data)?;
                    return Ok((name, data.len() as u64));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        unreachable!("endless search")
    }

    fn insert(&self, mut clip: Clip, stem: &str, samples: &[i16], most: u32) -> io::Result<Option<Clip>> {
        let _held = lock();
        let mut clips = self.read()?;
        (clip.file, clip.size) = self.create(stem, samples)?;
        clip.id = uuid::Uuid::new_v4().simple().to_string();
        clip.seconds = seconds(samples.len());
        // By when it began: an over that ends late is not newer than one begun since.
        let at = clips.iter().position(|c| c.time <= clip.time).unwrap_or(clips.len());
        clips.insert(at, clip.clone());
        let mut removed = Vec::new();
        self.prune(&mut clips, most, &mut removed);
        if let Err(e) = self.write(&clips) {
            self.discard(&clip);
            return Err(e);
        }
        let kept = clips.iter().any(|c| c.id == clip.id);
        for gone in &removed {
            self.discard(gone);
        }
        Ok(kept.then_some(clip))
    }

    /// Keeps a recording, unless it is too short to be one. Returns its file.
    pub fn add(&self, about: About, samples: &[i16], most: u32) -> io::Result<Option<PathBuf>> {
        if samples.len() < SHORTEST {
            return Ok(None);
        }
        let when = chrono::DateTime::<chrono::Local>::from(about.time).format("%Y%m%d-%H%M%S");
        let stem = match (about.sent, about.private) {
            (false, false) => format!("{when}-g{}-{}", about.group, about.source),
            (false, true) => format!("{when}-private-{}", about.source),
            (true, false) => format!("{when}-sent-g{}", about.group),
            (true, true) => format!("{when}-sent-private-{}", about.group),
        };
        let clip = Clip {
            time: millis(about.time),
            sent: about.sent,
            private: about.private,
            group: about.group,
            source: about.source,
            unheard: !about.sent,
            ..Clip::default()
        };
        Ok(self.insert(clip, &stem, samples, most)?.map(|c| self.folder.join(c.file)))
    }

    /// Newest first.
    pub fn list(&self) -> io::Result<Vec<Clip>> {
        let _held = lock();
        self.read()
    }

    pub fn path(&self, id: &str) -> Option<PathBuf> {
        self.list().ok()?.into_iter().find(|c| c.id == id).map(|c| self.folder.join(c.file))
    }

    fn change(&self, f: impl FnOnce(&mut Vec<Clip>, &mut Vec<Clip>) -> bool) -> io::Result<()> {
        let _held = lock();
        let mut clips = self.read()?;
        let mut removed = Vec::new();
        if f(&mut clips, &mut removed) {
            self.write(&clips)?;
            for gone in &removed {
                self.discard(gone);
            }
        }
        Ok(())
    }

    pub fn heard(&self, id: &str) -> io::Result<()> {
        self.change(|clips, _| clips.iter_mut().find(|c| c.id == id && c.unheard).map(|c| c.unheard = false).is_some())
    }

    pub fn delete(&self, ids: &[String]) -> io::Result<()> {
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        self.change(|clips, removed| {
            let before = clips.len();
            let mut i = 0;
            while i < clips.len() {
                if ids.contains(clips[i].id.as_str()) {
                    removed.push(clips.remove(i));
                } else {
                    i += 1;
                }
            }
            clips.len() != before
        })
    }

    pub fn clear(&self) -> io::Result<()> {
        self.change(|clips, removed| {
            removed.append(clips);
            true
        })
    }

    pub fn limit(&self, most: u32) -> io::Result<()> {
        self.change(|clips, removed| self.prune(clips, most, removed))
    }

    /// Joins recordings, oldest first, into a new one. The originals stay.
    pub fn combine(&self, ids: &[String], title: &str, most: u32) -> Result<Clip, String> {
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut chosen: Vec<Clip> = self.list().map_err(|e| e.to_string())?.into_iter().filter(|c| ids.contains(c.id.as_str())).collect();
        if chosen.len() < 2 {
            return Err("choose at least two recordings to combine".into());
        }
        let approx = chosen.iter().map(|c| c.seconds).sum::<f64>() + (chosen.len() - 1) as f64 * (GAP as f64 / 8000.0);
        if approx > 7201.0 {
            return Err("together they would be over two hours long".into());
        }
        chosen.sort_by(|a, b| (a.time, &a.id).cmp(&(b.time, &b.id)));
        let mut samples = Vec::new();
        for (n, clip) in chosen.iter().enumerate() {
            if n > 0 {
                samples.resize(samples.len() + GAP, 0);
            }
            samples.extend(read_wav(&self.folder.join(&clip.file)).map_err(|e| format!("{}: {e}", clip.file))?);
            if samples.len() > LONGEST {
                return Err("together they would be over two hours long".into());
            }
        }
        // What they all share is kept.
        let shared = |f: fn(&Clip) -> u32| if chosen.iter().all(|c| f(c) == f(&chosen[0])) { f(&chosen[0]) } else { 0 };
        let now = SystemTime::now();
        let clip = Clip {
            time: millis(now),
            combined: true,
            private: chosen.iter().all(|c| c.private),
            group: shared(|c| c.group),
            source: shared(|c| c.source),
            title: shackline_core::clean(title.trim()).chars().take(TITLE).collect(),
            ..Clip::default()
        };
        let when = chrono::DateTime::<chrono::Local>::from(now).format("%Y%m%d-%H%M%S");
        self.insert(clip, &format!("{when}-combined-{}", chosen.len()), &samples, most)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "the combined recording was older than the limit".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("shackline-library-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn about(second: u64, sent: bool) -> About {
        About { time: UNIX_EPOCH + Duration::from_secs(second), sent, private: false, group: 91, source: 1000001 }
    }

    #[test]
    fn keeps_newest_first_and_only_so_many() {
        let folder = Folder::new("limit");
        let library = Library::new(folder.0.clone());
        assert!(library.list().unwrap().is_empty());
        assert_eq!(library.add(about(1, false), &[1; SHORTEST - 1], KEEP).unwrap(), None);
        // A file the index does not name is never touched.
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(folder.0.join("older.wav"), b"mine").unwrap();
        for n in 0..14 {
            library.add(about(100 + n, n % 2 == 1), &vec![n as i16; 8000], FEWEST).unwrap().unwrap();
        }
        let clips = library.list().unwrap();
        assert_eq!(clips.len(), FEWEST as usize);
        assert_eq!((clips[0].time, clips[9].time), (113_000, 104_000));
        assert_eq!((clips[0].sent, clips[0].unheard, clips[1].unheard, clips[0].seconds), (true, false, true, 1.0));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 10 + 2);
        assert!(folder.0.join("older.wav").exists());
        library.heard(&clips[1].id).unwrap();
        assert!(!library.list().unwrap()[1].unheard);
    }

    #[test]
    fn combines_in_order_and_deletes() {
        let folder = Folder::new("combine");
        let library = Library::new(folder.0.clone());
        library.add(about(200, false), &[2; 4000], KEEP).unwrap();
        library.add(about(100, false), &[1; 4000], KEEP).unwrap();
        let ids: Vec<String> = library.list().unwrap().iter().map(|c| c.id.clone()).collect();
        assert!(library.combine(&ids[..1], "", KEEP).is_err());
        let joined = library.combine(&ids, "  A\u{7}net ", KEEP).unwrap();
        assert_eq!((joined.combined, joined.group, joined.source, joined.title.as_str(), joined.unheard), (true, 91, 1000001, "A\u{FFFD}net", false));
        let samples = read_wav(&folder.0.join(&joined.file)).unwrap();
        assert_eq!((samples.len(), samples[0], samples[4000], samples[4000 + GAP]), (8000 + GAP, 1, 0, 2));
        assert_eq!(library.list().unwrap().len(), 3);
        library.delete(&ids).unwrap();
        assert_eq!(library.list().unwrap(), [joined]);
        library.clear().unwrap();
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn does_not_trust_the_index() {
        let folder = Folder::new("index");
        let library = Library::new(folder.0.clone());
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(folder.0.join(INDEX), br#"[{"id":"a","file":"..\\x.wav"},{"id":"b","file":"gone.wav"}]"#).unwrap();
        assert!(library.list().unwrap().is_empty());
        fs::write(folder.0.join(INDEX), b"not an index").unwrap();
        assert!(library.list().unwrap().is_empty());
        assert!(folder.0.join("index.damaged.json").exists());
        assert!(!plain("../x.wav") && !plain("C:x.wav") && !plain("x.txt") && plain("x.wav"));
    }
}
