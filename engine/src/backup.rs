//! Backing the settings up to a file, and putting them back.
//!
//! A backup is the settings and nothing else. Passwords are not among them: they
//! are only ever in the operating system's secure store.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

use crate::store::{self, Settings};
use crate::{library, say};

/// How every backup's name begins.
const STEM: &str = "Shackline-settings";
/// The form of the file. A later one is not guessed at.
const FORM: u32 = 1;
/// A file larger than this is not a backup of ours.
const LARGEST: u64 = 64 * 1024;
/// Most backups offered for restoring.
const LISTED: usize = 8;
/// Most talkgroups taken from a file.
const GROUPS: usize = 200;

#[derive(Serialize, Deserialize)]
struct File {
    shackline_backup: u32,
    /// The version of Shackline that wrote it.
    #[serde(default)]
    version: String,
    /// When, in milliseconds since 1970.
    #[serde(default)]
    saved: u64,
    settings: Settings,
}

/// A backup, as read from its file.
pub struct Backup {
    pub path: PathBuf,
    pub version: String,
    pub saved: u64,
    pub settings: Settings,
}

/// One writer at a time, and why the last automatic backup failed.
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);

fn problem_lock() -> MutexGuard<'static, Option<String>> {
    PROBLEM.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why the last automatic backup failed, if it did.
pub fn problem() -> Option<String> {
    problem_lock().clone()
}

/// Where backups go unless another folder is chosen.
fn usual() -> Option<PathBuf> {
    if store::testing() {
        store::data_file("backups").ok()
    } else {
        store::home().map(|h| h.join("Shackline-backups"))
    }
}

pub fn folder(settings: &Settings) -> Result<PathBuf, String> {
    match settings.backup_folder.as_str() {
        "" => usual().ok_or_else(|| "no folder for backups".to_string()),
        chosen => Ok(chosen.into()),
    }
}

/// This computer's name, so that two sharing a folder keep separate backups.
fn computer() -> String {
    let name = env::var("COMPUTERNAME").or_else(|_| env::var("HOSTNAME")).unwrap_or_default();
    name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(32).collect()
}

/// The backups Shackline names itself, one of each to a computer: the one kept
/// up to date, the one it set aside, and what a restore replaced.
const AUTOMATIC: &str = "automatic";
const PREVIOUS: &str = "previous";
const BEFORE_RESTORE: &str = "before-restore";

fn kept_name(kind: &str) -> String {
    match computer().as_str() {
        "" => format!("{STEM}-{kind}.json"),
        name => format!("{STEM}-{kind}-{name}.json"),
    }
}

/// Which of those a file is, by its name; "manual" for one the user asked for.
pub fn kind(path: &Path) -> &'static str {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    [AUTOMATIC, PREVIOUS, BEFORE_RESTORE].into_iter().find(|k| name.starts_with(&format!("{STEM}-{k}"))).unwrap_or("manual")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// What goes in a file. Where this computer keeps its backups is its own affair.
fn portable(settings: &Settings) -> Settings {
    Settings { auto_backup: false, backup_folder: String::new(), remember: false, ..settings.clone() }
}

/// Writes all of it or none: a half-written file never takes a good one's place.
fn write(path: &Path, settings: &Settings) -> io::Result<()> {
    use std::io::Write;
    let file = File { shackline_backup: FORM, version: env!("CARGO_PKG_VERSION").into(), saved: now(), settings: portable(settings) };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = path.with_extension(format!("part.{}", std::process::id()));
    let data = serde_json::to_vec_pretty(&file)?;
    {
        let mut f = fs::File::create(&part)?;
        f.write_all(&data)?;
        f.sync_all()?;
    }
    let mut result = fs::rename(&part, path);
    for wait in 1..=5 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15 * wait));
        result = fs::rename(&part, path);
    }
    result.inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}

fn said(path: &Path, e: io::Error) -> String {
    format!("cannot write {}: {e}", path.display())
}

/// A new file in the chosen folder, named for the moment.
pub fn now_to(settings: &Settings) -> Result<PathBuf, String> {
    let _one = problem_lock();
    let folder = folder(settings)?;
    let when = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut path = folder.join(format!("{STEM}-{when}.json"));
    for n in 2.. {
        if !path.exists() {
            break;
        }
        path = folder.join(format!("{STEM}-{when}-{n}.json"));
    }
    write(&path, settings).map_err(|e| said(&path, e))?;
    Ok(path)
}

/// Brings the automatic backup up to date, if the user wants one. Called
/// whenever the settings are saved.
pub fn saved(settings: &Settings) {
    let mut problem = problem_lock();
    // Before the first login there is nothing worth keeping, and writing would
    // put nothing over what an earlier installation saved.
    if !settings.auto_backup || settings.id == 0 {
        *problem = None;
        return;
    }
    let result = folder(settings).and_then(|folder| {
        let path = folder.join(kept_name(AUTOMATIC));
        // Left alone while it already says the same.
        if read(&path).is_ok_and(|b| b.settings == portable(settings)) {
            return Ok(());
        }
        write(&path, settings).map_err(|e| said(&path, e))
    });
    match result {
        Ok(()) => *problem = None,
        Err(why) => {
            if problem.as_ref() != Some(&why) {
                say(format!("Automatic backup failed: {why}"));
            }
            *problem = Some(why);
        }
    }
}

/// Sets aside the automatic backup already in the folder, before one that may
/// say something quite different takes its place.
pub fn set_aside(settings: &Settings) -> Result<(), String> {
    let _one = problem_lock();
    let folder = folder(settings)?;
    let kept = folder.join(kept_name(AUTOMATIC));
    if let Ok(existing) = read(&kept)
        && existing.settings != portable(settings)
    {
        let aside = folder.join(kept_name(PREVIOUS));
        write(&aside, &existing.settings).map_err(|e| said(&aside, e))?;
    }
    Ok(())
}

/// Saves the settings about to be replaced by a restore, so that it can be undone.
pub fn before_restore(settings: &Settings) -> Result<PathBuf, String> {
    let _one = problem_lock();
    let path = folder(settings)?.join(kept_name(BEFORE_RESTORE));
    write(&path, settings).map_err(|e| said(&path, e))?;
    Ok(path)
}

/// Takes from a file only what makes sense.
fn checked(mut s: Settings) -> Result<Settings, &'static str> {
    if s.id != 0 && !(1_000_000..=9_999_999).contains(&s.id) {
        return Err("the DMR ID in it is not one");
    }
    if s.essid > 99 {
        return Err("the ESSID in it is not one");
    }
    let mut groups = Vec::new();
    for group in s.groups {
        if (1..=0xff_ffff).contains(&group) && !groups.contains(&group) && groups.len() < GROUPS {
            groups.push(group);
        }
    }
    s.groups = groups;
    s.talk = s.talk.filter(|t| s.groups.contains(t));
    let call = s.callsign.trim().to_ascii_uppercase();
    s.callsign = if call.len() <= 12 && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-') { call } else { String::new() };
    if s.theme.len() > 32 || !s.theme.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        s.theme.clear();
    }
    if s.timeout != 0 {
        s.timeout = s.timeout.clamp(store::SHORTEST, store::LONGEST);
    }
    if s.recordings != 0 {
        s.recordings = s.recordings.clamp(library::FEWEST, library::MOST);
    }
    s.volume = s.volume.map(|v| v.min(store::LOUDEST));
    s.mic_volume = s.mic_volume.map(|v| v.min(crate::mic::LOUDEST));
    Ok(portable(&s))
}

pub fn read(path: &Path) -> Result<Backup, String> {
    use std::io::Read;
    let refused = |why: &str| format!("{}: {why}", path.display());
    let file_handle = fs::File::open(path).map_err(|e| refused(&e.to_string()))?;
    let mut data = Vec::new();
    file_handle.take(LARGEST + 1).read_to_end(&mut data).map_err(|e| refused(&e.to_string()))?;
    if data.len() as u64 > LARGEST {
        return Err(refused("not a Shackline backup"));
    }
    let file: File = serde_json::from_slice(&data).map_err(|_| refused("not a Shackline backup"))?;
    if file.shackline_backup == 0 {
        return Err(refused("not a Shackline backup"));
    }
    if file.shackline_backup != FORM {
        return Err(refused("made by a newer Shackline; update this one first"));
    }
    let settings = checked(file.settings).map_err(refused)?;
    Ok(Backup { path: path.into(), version: file.version.chars().take(20).collect(), saved: file.saved, settings })
}

/// The backups in the chosen folder, newest first.
pub fn list(settings: &Settings) -> Vec<Backup> {
    let Ok(entries) = folder(settings).and_then(|f| fs::read_dir(f).map_err(|e| e.to_string())) else {
        return Vec::new();
    };
    let mut found: Vec<Backup> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(STEM) && name.ends_with(".json")
        })
        .filter_map(|e| read(&e.path()).ok())
        .collect();
    found.sort_by(|a, b| (b.saved, &b.path).cmp(&(a.saved, &a.path)));
    found.truncate(LISTED);
    found
}

/// The settings as they would be after restoring `backup` over `current`.
pub fn merged(current: &Settings, backup: &Settings) -> Settings {
    let mut next = backup.clone();
    next.auto_backup = current.auto_backup;
    next.backup_folder = current.backup_folder.clone();
    if backup.id == 0 {
        // Made before any login: the login here stays.
        next.id = current.id;
        next.essid = current.essid;
        next.groups = current.groups.clone();
        next.talk = current.talk;
    }
    if next.id == current.id && current.id != 0 {
        // Whether this computer holds the password is not for a file to say.
        next.remember = current.remember;
    }
    next
}

/// The ID whose saved password goes if `next` replaces `current`: as when
/// logging in with another ID.
pub fn forgets(current: &Settings, next: &Settings) -> Option<u32> {
    (current.remember && current.id != 0 && current.id != next.id).then_some(current.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = env::temp_dir().join(format!("shackline-backup-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
        fn settings(&self) -> Settings {
            Settings {
                id: 1234567,
                groups: vec![91, 9990],
                talk: Some(91),
                remember: true,
                latch: true,
                callsign: "N0CALL".into(),
                theme: "nord".into(),
                auto_backup: true,
                backup_folder: self.0.display().to_string(),
                ..Settings::default()
            }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn writes_what_it_reads_back_without_the_folder() {
        let folder = Folder::new("round");
        let settings = folder.settings();
        let path = now_to(&settings).unwrap();
        assert_ne!(now_to(&settings).unwrap(), path, "an earlier backup is never written over");
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.to_lowercase().contains("password"));
        let back = read(&path).unwrap();
        assert_eq!(back.settings, portable(&settings));
        assert_eq!(list(&settings).len(), 2);
    }

    #[test]
    fn keeps_one_automatic_backup_up_to_date() {
        let folder = Folder::new("auto");
        let mut settings = folder.settings();
        saved(&Settings { id: 0, ..settings.clone() });
        assert!(list(&settings).is_empty(), "nothing before the first login");
        saved(&settings);
        let first = list(&settings).remove(0);
        saved(&settings);
        assert_eq!(list(&settings)[0].saved, first.saved, "unchanged, so left alone");
        settings.theme = "dracula".into();
        saved(&settings);
        let found = list(&settings);
        assert_eq!((found.len(), found[0].settings.theme.as_str()), (1, "dracula"));
        // Something quite different is about to take its place.
        settings.theme.clear();
        set_aside(&settings).unwrap();
        saved(&settings);
        let kinds: Vec<&str> = list(&settings).iter().map(|b| kind(&b.path)).collect();
        assert!(kinds.contains(&AUTOMATIC) && kinds.contains(&PREVIOUS));
        let themes: Vec<String> = list(&settings).into_iter().map(|b| b.settings.theme).collect();
        assert!(themes.contains(&"dracula".to_string()) && themes.len() == 2);
        settings.auto_backup = false;
        settings.theme = "light".into();
        saved(&settings);
        assert!(list(&settings).iter().all(|b| b.settings.theme != "light"));
    }

    #[test]
    fn refuses_what_is_not_a_backup_and_tidies_what_is() {
        let folder = Folder::new("bad");
        fs::create_dir_all(&folder.0).unwrap();
        let path = folder.0.join(format!("{STEM}-x.json"));
        let put = |text: &str| fs::write(&path, text).unwrap();
        for bad in ["", "nonsense", "{}", r#"{"id":1234567}"#, r#"{"shackline_backup":2,"settings":{}}"#, r#"{"shackline_backup":1,"settings":{"id":12}}"#] {
            put(bad);
            assert!(read(&path).is_err(), "{bad}");
        }
        put(&" ".repeat(LARGEST as usize + 1));
        assert!(read(&path).is_err());
        put(r#"{"shackline_backup":1,"settings":{"id":1234567,"groups":[0,91,91,99999999],"talk":5,"callsign":"<b>","theme":"No!","timeout":9999,"recordings":1,"auto_backup":true,"backup_folder":"C:\\elsewhere","unknown":1}}"#);
        let s = read(&path).unwrap().settings;
        assert_eq!((s.groups.as_slice(), s.talk, s.callsign.as_str(), s.theme.as_str()), (&[91][..], None, "", ""));
        assert_eq!((s.timeout, s.recordings, s.auto_backup, s.backup_folder.as_str()), (store::LONGEST, library::FEWEST, false, ""));
    }

    #[test]
    fn restoring_leaves_this_computers_choices() {
        let here = Settings { id: 1234567, remember: true, auto_backup: true, backup_folder: "here".into(), ..Settings::default() };
        let same = Settings { id: 1234567, latch: true, ..Settings::default() };
        let next = merged(&here, &same);
        assert!(next.latch && next.remember && next.auto_backup && next.backup_folder == "here");
        assert_eq!(forgets(&here, &next), None);
        let other = Settings { id: 7654321, ..Settings::default() };
        assert_eq!(forgets(&here, &merged(&here, &other)), Some(1234567));
        let empty = Settings { latch: true, ..Settings::default() };
        let next = merged(&here, &empty);
        assert_eq!((next.id, next.latch, forgets(&here, &next)), (1234567, true, None));
    }
}
