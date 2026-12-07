//! What the app remembers: settings in a small file, and the password (only if the
//! user asks) in the operating system's secure store.

use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

use crate::{audio, backup, library, mic};

/// Set by tests, so that they leave the user's settings and passwords alone.
const TEST_FOLDER: &str = "SHACKLINE_DATA_DIR";

/// The folder and secure store name used until 4 December 2026. What is found
/// there is carried over.
const OLD_NAME: &str = "TetraX";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// DMR ID; zero before the first login.
    pub id: u32,
    /// ESSID suffix used at login; zero for none.
    pub essid: u8,
    pub groups: Vec<u32>,
    /// Where the talk button transmits.
    pub talk: Option<u32>,
    /// The user has turned off saving what is heard and sent.
    pub no_recordings: bool,
    /// Most recordings kept; zero for the usual number.
    pub recordings: u32,
    /// Whether the password is in the secure store.
    pub remember: bool,
    /// The talk button is pressed to start and again to stop, instead of held.
    pub latch: bool,
    /// Shown beside the DMR ID. Not sent anywhere.
    pub callsign: String,
    /// The user has hidden the side menu.
    pub hide_menu: bool,
    /// The user keeps the message panel open.
    pub messages: bool,
    /// The callsign list is only fetched when the user asks.
    pub manual_list: bool,
    /// New releases are only looked for when the user asks.
    pub manual_update: bool,
    /// The colour theme chosen, by name; empty to follow the computer.
    pub theme: String,
    /// The transmit time-out in seconds; zero for the usual one.
    pub timeout: u32,
    /// The user has turned scanning off: only the group chosen to transmit on is heard.
    pub no_scan: bool,
    /// A backup is kept up to date as the settings change.
    pub auto_backup: bool,
    /// Where backups go; empty for the usual folder.
    pub backup_folder: String,
    /// How loud received audio is played, in percent; none for the usual 100.
    pub volume: Option<u32>,
    /// How loud the microphone is, in percent; none for the usual 100.
    pub mic_volume: Option<u32>,
    /// Microphone processing the user has turned on.
    pub mic_rumble: bool,
    pub mic_gate: bool,
    pub mic_level: bool,
}

/// Received audio's volume: the usual, and the most. Above 100 is a gain.
pub const VOLUME: u32 = 100;
pub const LOUDEST: u32 = 200;

/// The transmit time-out unless another is chosen, and the range of choice.
pub const TIMEOUT: u32 = 60;
pub const SHORTEST: u32 = 5;
pub const LONGEST: u32 = 180;

impl Settings {
    pub fn time_limit(&self) -> Duration {
        Duration::from_secs(u64::from(match self.timeout {
            0 => TIMEOUT,
            n => n.clamp(SHORTEST, LONGEST),
        }))
    }

    pub fn loudness(&self) -> u32 {
        self.volume.map_or(VOLUME, |v| v.min(LOUDEST))
    }

    pub fn mic_loudness(&self) -> u32 {
        self.mic_volume.map_or(mic::USUAL, |v| v.min(mic::LOUDEST))
    }

    pub fn mic_options(&self) -> u32 {
        [(self.mic_rumble, mic::RUMBLE), (self.mic_gate, mic::GATE), (self.mic_level, mic::LEVEL)].iter().filter(|(on, _)| *on).map(|(_, bit)| bit).sum()
    }

    /// Hands what the audio needs to the audio.
    pub fn apply_audio(&self) {
        audio::set_volume(self.loudness());
        mic::set(self.mic_loudness(), self.mic_options());
    }

    pub fn most_recordings(&self) -> u32 {
        match self.recordings {
            0 => library::KEEP,
            n => n.clamp(library::FEWEST, library::MOST),
        }
    }
}

/// Where recordings go.
pub fn recordings_folder() -> Option<PathBuf> {
    home().map(|h| h.join("Shackline-recordings"))
}

pub fn home() -> Option<PathBuf> {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(PathBuf::from)
}

fn folder(name: &str) -> Option<PathBuf> {
    if let Some(test) = env::var_os(TEST_FOLDER) {
        return Some(test.into());
    }
    match env::var_os("APPDATA") {
        Some(data) => Some(PathBuf::from(data).join(name)),
        None => home().map(|h| h.join(".config").join(name)),
    }
}

/// A file kept beside the settings.
pub fn data_file(name: &str) -> io::Result<PathBuf> {
    folder("Shackline").map(|f| f.join(name)).ok_or_else(|| io::Error::other("no folder for data"))
}

fn file_in(name: &str) -> io::Result<PathBuf> {
    folder(name).map(|f| f.join("settings.json")).ok_or_else(|| io::Error::other("no folder for settings"))
}

fn file() -> io::Result<PathBuf> {
    file_in("Shackline")
}

static SETTINGS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The saved settings, or the defaults if there are none that can be read.
pub fn load() -> Settings {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let data = file().and_then(fs::read).or_else(|e| match e.kind() {
        io::ErrorKind::NotFound => file_in(OLD_NAME).and_then(fs::read),
        _ => Err(e),
    });
    data.ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

pub fn save(settings: &Settings) -> io::Result<()> {
    use std::io::Write;
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = file()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = path.with_extension(format!("part.{}", std::process::id()));
    let data = serde_json::to_vec_pretty(settings)?;
    {
        let mut f = fs::File::create(&part)?;
        f.write_all(&data)?;
        f.sync_all()?;
    }
    let mut result = fs::rename(&part, &path);
    for wait in 1..=5 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15 * wait));
        result = fs::rename(&part, &path);
    }
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result?;
    backup::saved(settings);
    Ok(())
}

pub fn testing() -> bool {
    env::var_os(TEST_FOLDER).is_some()
}

fn entry(name: &str, id: u32) -> Result<keyring::v1::Entry, keyring::v1::Error> {
    let service = if testing() { format!("{name} test") } else { name.to_string() };
    keyring::v1::Entry::new(&service, &id.to_string())
}

fn read(name: &str, id: u32) -> Option<String> {
    entry(name, id).and_then(|e| e.get_password()).ok()
}

fn delete(name: &str, id: u32) -> Result<(), String> {
    match entry(name, id).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(keyring::v1::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn password(id: u32) -> Option<String> {
    if let Some(found) = read("Shackline", id) {
        return Some(found);
    }
    if testing() {
        return None;
    }
    let old = read(OLD_NAME, id)?;
    // Move it; if that fails it stays where it was and is found again next time.
    if set_password(id, &old).is_ok() {
        let _ = delete(OLD_NAME, id);
    }
    Some(old)
}

pub fn set_password(id: u32, password: &str) -> Result<(), String> {
    entry("Shackline", id).and_then(|e| e.set_password(password)).map_err(|e| e.to_string())
}

pub fn forget_password(id: u32) -> Result<(), String> {
    let old = if !testing() { delete(OLD_NAME, id).err() } else { None };
    let current = delete("Shackline", id).err();
    match (old, current) {
        (None, None) => Ok(()),
        (Some(e), None) | (None, Some(e)) => Err(e),
        (Some(a), Some(b)) => Err(format!("{a}; {b}")),
    }
}
