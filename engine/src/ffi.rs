//! The C interface the app calls. Text in both directions is JSON, as UTF-8.
//! Every returned pointer must be given back to `tx_free`.

use std::ffi::{CStr, CString, c_char};
use std::panic::{self, UnwindSafe};
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};
use shackline_core::call::Phase;
use shackline_core::text::Note;

use crate::engine::{Engine, Link, NO_VOICE, Options, Snapshot};
use crate::station::Command;
use crate::library::{Clip, Library};
use crate::{audio, cast, directory, library, record, replay, store, update, voice};
use shackline_codec::Step;

const SERVER: &str = "https://tetra.freestar.network";

/// There is only one connection.
static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn engine() -> MutexGuard<'static, Option<Engine>> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}

fn reply(f: impl FnOnce() -> Result<Value, String> + UnwindSafe) -> *mut c_char {
    let value = panic::catch_unwind(f)
        .unwrap_or_else(|_| Err("the program hit a fault".into()))
        .unwrap_or_else(|e| json!({ "error": e }));
    // JSON text never contains a zero octet.
    CString::new(value.to_string()).unwrap_or_default().into_raw()
}

/// # Safety
/// `text` must be null or point to a zero-terminated string.
unsafe fn read<'a>(text: *const c_char) -> Result<&'a str, String> {
    if text.is_null() {
        return Err("nothing was given".into());
    }
    // SAFETY: as required above.
    unsafe { CStr::from_ptr(text) }.to_str().map_err(|_| "not valid text".into())
}

#[derive(Deserialize)]
struct Start {
    id: u32,
    /// Zero for none.
    #[serde(default)]
    essid: u8,
    /// Empty to use the remembered one.
    #[serde(default)]
    password: String,
    #[serde(default)]
    groups: Vec<u32>,
    #[serde(default)]
    talk: Option<u32>,
    #[serde(default)]
    remember: bool,
    // The rest are for testing.
    #[serde(default)]
    server: Option<String>,
    #[serde(default)]
    silent: bool,
    #[serde(default)]
    send: Option<String>,
}

fn start(request: &str) -> Result<Value, String> {
    let s: Start = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    if !shackline_codec::ready() {
        return Err(NO_VOICE.into());
    }
    let password = if s.password.is_empty() {
        store::password(s.id).ok_or("a password is needed")?
    } else {
        s.password
    };
    let send = s.send.map(|path| record::read_wav(path.as_ref()).map_err(|e| format!("{path}: {e}"))).transpose()?;
    let folder = store::recordings_folder();
    let before = store::load();
    let settings = store::Settings { id: s.id, essid: s.essid, groups: s.groups.clone(), talk: s.talk, remember: s.remember, ..before.clone() };

    let mut running = engine();
    if let Some(old) = running.take() {
        old.stop();
    }
    *running = Some(Engine::start(Options {
        server: s.server.unwrap_or_else(|| SERVER.into()),
        issi: s.id,
        essid: (s.essid != 0).then_some(s.essid),
        password,
        groups: s.groups,
        talk: s.talk,
        record: folder,
        play: !s.silent,
        limit: settings.time_limit(),
        scan: !settings.no_scan,
        send,
        remember: s.remember,
    })?);
    // A password no longer to be remembered goes at once.
    let mut warning = None;
    if before.remember && (!s.remember || before.id != s.id) {
        warning = store::forget_password(before.id).err();
    }
    if let Err(e) = store::save(&settings) {
        warning = Some(e.to_string());
    }
    Ok(json!({ "ok": true, "warning": warning }))
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Request {
    /// The talk button, pressed and let go.
    Press,
    Release,
    /// Start or stop talking; mute or unmute in full duplex.
    Talk,
    Call { id: u32, #[serde(default)] duplex: bool },
    Answer,
    Hangup,
    Group { id: u32 },
    /// Whether received audio is muted. Works connected or not, and sends nothing.
    Mute { on: bool },
    /// A text message to a station, or with `group` to a talkgroup.
    Text { r#ref: u32, to: u32, #[serde(default)] group: bool, text: String },
}

fn command(request: &str) -> Result<Value, String> {
    let request: Request = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    let number = |id: u32| if (1..=0xff_ffff).contains(&id) { Ok(id) } else { Err("the number must be between 1 and 16777215".to_string()) };
    let command = match request {
        Request::Press => Command::Press,
        Request::Release => Command::Release,
        Request::Talk => Command::Talk,
        Request::Call { id, duplex } => Command::Call { peer: number(id)?, duplex },
        Request::Answer => Command::Answer,
        Request::Hangup => Command::HangUp,
        Request::Group { id } => {
            let id = number(id)?;
            let mut settings = store::load();
            settings.talk = Some(id);
            // Remembering the choice is a convenience; failing to is not worth a message.
            let _ = store::save(&settings);
            Command::SelectGroup(id)
        }
        Request::Mute { on } => {
            audio::set_muted(on);
            return Ok(json!({ "ok": true }));
        }
        Request::Text { r#ref, to, group, text } => Command::Text { id: r#ref, to: number(to)?, group, text },
    };
    engine().as_ref().ok_or("not connected")?.command(command);
    Ok(json!({ "ok": true }))
}

/// Only what is given is changed.
#[derive(Deserialize)]
struct Preferences {
    latch: Option<bool>,
    callsign: Option<String>,
    hide_menu: Option<bool>,
    messages: Option<bool>,
    /// Whether to save what is heard and sent.
    record: Option<bool>,
    /// Most recordings kept.
    recordings: Option<u32>,
    /// A colour theme's name, or "system".
    theme: Option<String>,
    /// The transmit time-out in seconds.
    timeout: Option<u32>,
    /// Whether to listen to every joined group.
    scan: Option<bool>,
}

fn callsign(text: &str) -> Result<String, String> {
    let call = text.trim().to_ascii_uppercase();
    if call.len() <= 12 && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-') {
        Ok(call)
    } else {
        Err("a callsign is up to 12 letters and numbers".into())
    }
}

/// The name as kept. Which names mean anything is the screens' business.
fn theme(name: &str) -> Result<String, String> {
    if name.len() > 32 || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("that is not the name of a theme".into());
    }
    Ok(if name == "system" { String::new() } else { name.into() })
}

fn prefer(request: &str) -> Result<Value, String> {
    let p: Preferences = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    let mut settings = store::load();
    if let Some(latch) = p.latch {
        settings.latch = latch;
    }
    if let Some(call) = p.callsign {
        settings.callsign = callsign(&call)?;
    }
    if let Some(hide) = p.hide_menu {
        settings.hide_menu = hide;
    }
    if let Some(open) = p.messages {
        settings.messages = open;
    }
    if let Some(record) = p.record {
        settings.no_recordings = !record;
    }
    if let Some(most) = p.recordings {
        settings.recordings = most.clamp(library::FEWEST, library::MOST);
    }
    if let Some(name) = p.theme {
        settings.theme = theme(&name)?;
    }
    if let Some(seconds) = p.timeout {
        settings.timeout = seconds.clamp(store::SHORTEST, store::LONGEST);
    }
    if let Some(scan) = p.scan {
        settings.no_scan = !scan;
    }
    store::save(&settings).map_err(|e| e.to_string())?;
    if let Some(running) = engine().as_ref() {
        if p.timeout.is_some() {
            running.command(Command::Limit(settings.time_limit()));
        }
        if p.scan.is_some() {
            running.command(Command::Scan(!settings.no_scan));
        }
    }
    if p.recordings.is_some() {
        library()?.limit(settings.most_recordings()).map_err(|e| e.to_string())?;
    }
    Ok(json!({ "ok": true }))
}

/// Most stations named in one reply to a search.
const MATCHES: usize = 6;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum About {
    /// How the callsign list stands.
    Status,
    /// Fetch it now.
    Update,
    /// Take it from a file.
    Import { path: String },
    /// Whether it updates by itself.
    Auto { on: bool },
    /// Who these IDs belong to.
    Lookup { ids: Vec<u32> },
    /// Stations by the start of a callsign.
    Find { text: String },
}

fn station(id: u32, entry: &shackline_core::directory::Entry) -> Value {
    json!({ "id": id, "call": entry.callsign, "name": entry.name, "place": entry.place })
}

fn about(request: &str) -> Result<Value, String> {
    let request: About = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    match request {
        About::Status => {}
        About::Update => directory::update(),
        About::Import { path } => {
            let path = path.trim().trim_matches('"');
            if path.is_empty() {
                return Err("name the file to import".into());
            }
            directory::import(path.into());
        }
        About::Auto { on } => {
            let mut settings = store::load();
            settings.manual_list = !on;
            store::save(&settings).map_err(|e| e.to_string())?;
        }
        About::Lookup { ids } => {
            let list = directory::list();
            return Ok(json!({ "stations": ids.iter().filter_map(|&id| list.get(id).map(|e| station(id, e))).collect::<Vec<_>>() }));
        }
        About::Find { text } => {
            let list = directory::list();
            return Ok(json!({ "stations": list.find(&text, MATCHES).into_iter().map(|(id, e)| station(id, e)).collect::<Vec<_>>() }));
        }
    }
    let s = directory::status();
    Ok(json!({
        "count": s.count,
        "updated": s.updated,
        "busy": s.busy.map(|w| match w {
            directory::Work::Loading => "loading",
            directory::Work::Downloading => "downloading",
            directory::Work::Importing => "importing",
        }),
        // Not "error", which would mean the request itself was refused.
        "problem": s.problem,
        "revision": s.revision,
        "auto": !store::load().manual_list,
    }))
}

fn library() -> Result<Library, String> {
    store::recordings_folder().map(Library::new).ok_or_else(|| "no folder for recordings".to_string())
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Recordings {
    /// Everything kept.
    List,
    /// What is playing.
    Status,
    Play { id: String },
    Stop,
    Delete { ids: Vec<String> },
    Clear,
    Combine { ids: Vec<String>, #[serde(default)] title: String },
    /// Show a recording in the file manager, to copy or share it.
    Reveal { id: String },
}

fn clip(c: &Clip) -> Value {
    serde_json::to_value(c).unwrap_or_default()
}

/// Opens the file manager with `path` picked out.
fn reveal(path: &std::path::Path) -> Result<(), String> {
    use std::process::Command as Program;
    #[cfg(windows)]
    let started = {
        use std::os::windows::process::CommandExt;
        // Explorer reads its argument its own way; a Windows file name cannot hold a quote.
        Program::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn()
    };
    #[cfg(target_os = "macos")]
    let started = Program::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let started = Program::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
    started.map(drop).map_err(|e| format!("cannot open the file manager: {e}"))
}

fn recordings(request: &str) -> Result<Value, String> {
    let request: Recordings = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    let library = library()?;
    let said = |e: std::io::Error| e.to_string();
    let found = |id: &str| library.path(id).ok_or("that recording is no longer there");
    let settings = store::load();
    let mut combined = None;
    let mut listing = false;
    match request {
        Recordings::List => listing = true,
        Recordings::Status => {}
        Recordings::Play { id } => {
            replay::play(id.clone(), &found(&id)?)?;
            library.heard(&id).map_err(said)?;
        }
        Recordings::Stop => replay::stop(),
        Recordings::Delete { ids } => {
            if replay::playing().is_some_and(|p| ids.contains(&p.id)) {
                replay::stop();
            }
            library.delete(&ids).map_err(said)?;
        }
        Recordings::Clear => {
            replay::stop();
            library.clear().map_err(said)?;
        }
        Recordings::Combine { ids, title } => combined = Some(library.combine(&ids, &title, settings.most_recordings())?.id),
        Recordings::Reveal { id } => reveal(&found(&id)?)?,
    }
    let mut value = json!({
        "revision": library::revision(),
        "playing": replay::playing().map(|p| json!({ "id": p.id, "at": p.at, "of": p.of })),
        // Not "error", which would mean the request itself was refused.
        "problem": replay::problem(),
        "combined": combined,
    });
    if listing {
        value["clips"] = library.list().map_err(said)?.iter().map(clip).collect();
        value["on"] = (!settings.no_recordings).into();
        value["most"] = settings.most_recordings().into();
        value["folder"] = library.folder().display().to_string().into();
    }
    Ok(value)
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Voice {
    Status,
    /// Fetch what is needed and build the codec.
    Setup,
}

fn speech(request: &str) -> Result<Value, String> {
    let request: Voice = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    if matches!(request, Voice::Setup) {
        voice::set_up();
    }
    let s = voice::status();
    Ok(json!({
        "ready": s.ready,
        "busy": s.busy.map(|step| match step {
            Step::Compiler => "compiler",
            Step::Source => "source",
            Step::Building => "building",
            Step::Checking => "checking",
        }),
        "problem": s.problem,
        "folder": shackline_codec::folder().map(|f| f.display().to_string()),
    }))
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Updates {
    Status,
    /// Look for a newer release now.
    Check,
    /// Whether to look by itself.
    Auto { on: bool },
    /// Fetch the newer release found.
    Download,
    /// Install it once the program has ended; the interface then ends it.
    Restart,
}

fn updates(request: &str) -> Result<Value, String> {
    let request: Updates = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    match request {
        Updates::Status => {}
        Updates::Check => update::check(),
        Updates::Auto { on } => {
            let mut settings = store::load();
            settings.manual_update = !on;
            store::save(&settings).map_err(|e| e.to_string())?;
        }
        Updates::Download => update::download()?,
        Updates::Restart => update::restart()?,
    }
    let s = update::status();
    Ok(json!({
        "version": s.version,
        "busy": s.busy.map(|w| match w {
            update::Work::Checking => "checking",
            update::Work::Downloading => "downloading",
        }),
        "problem": s.problem,
        "newer": s.newer.map(|r| json!({ "version": r.version, "page": r.page })),
        "checked": s.checked,
        "ready": s.ready,
        "installable": s.installable,
        "auto": !store::load().manual_update,
    }))
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Casting {
    Status,
    /// Look for devices on the local network.
    Search,
    Start { address: String, #[serde(default)] port: Option<u16>, #[serde(default)] name: String },
    Stop,
    /// Whether to play on this computer too.
    Here { on: bool },
}

fn casting(request: &str) -> Result<Value, String> {
    let request: Casting = serde_json::from_str(request).map_err(|e| format!("request not understood: {e}"))?;
    match request {
        Casting::Status => {}
        Casting::Search => cast::search(),
        Casting::Start { address, port, name } => cast::start(&address, port.unwrap_or(cast::PORT), &name)?,
        Casting::Stop => cast::stop(),
        Casting::Here { on } => cast::set_here(on),
    }
    let s = cast::status();
    Ok(json!({
        "searching": s.searching,
        "devices": s.devices.iter().map(|d| json!({ "name": d.name, "model": d.model, "address": d.address.to_string(), "port": d.port })).collect::<Vec<_>>(),
        "state": match s.state { cast::State::Off => "off", cast::State::Connecting => "connecting", cast::State::Casting => "casting" },
        "device": s.device,
        "here": s.here,
        // Not "error", which would mean the request itself was refused.
        "problem": s.problem,
    }))
}

fn phase(p: Phase) -> &'static str {
    match p {
        Phase::Idle => "idle",
        Phase::Calling => "calling",
        Phase::Ringing => "ringing",
        Phase::Incoming => "incoming",
        Phase::Answering => "answering",
        Phase::Connected => "connected",
    }
}

fn note(n: &Note) -> Value {
    match n {
        Note::Received { from, to, group, text } => json!({ "kind": "received", "from": from, "to": to, "group": group, "text": text }),
        Note::Sent { id } => json!({ "kind": "sent", "ref": id }),
        Note::Delivered { id } => json!({ "kind": "delivered", "ref": id }),
        Note::Failed { id, why } => json!({ "kind": "failed", "ref": id, "why": why }),
    }
}

fn describe(s: Snapshot) -> Value {
    let status = s.status;
    json!({
        "running": s.link != Link::Stopped,
        "link": match s.link { Link::Connecting => "connecting", Link::Online => "online", Link::Stopped => "stopped" },
        "error": s.error,
        "log": s.log,
        "texts": s.texts.iter().map(note).collect::<Vec<_>>(),
        "recordings": library::revision(),
        "talk_group": status.talk_group,
        "transmitting": status.transmitting,
        "left": status.left,
        "muted": status.muted,
        "heard": status.heard.map(|(group, source, private)| json!({ "group": group, "source": source, "private": private })),
        "call": {
            "phase": phase(status.call.phase),
            "peer": status.call.peer,
            "duplex": status.call.duplex,
            "theirs": status.call.theirs,
        },
    })
}

/// The saved settings, and whether a password is remembered.
#[unsafe(no_mangle)]
pub extern "C" fn tx_load() -> *mut c_char {
    reply(|| {
        let s = store::load();
        let has_password = s.remember && store::password(s.id).is_some();
        let mut value = serde_json::to_value(&s).map_err(|e| e.to_string())?;
        value["has_password"] = has_password.into();
        Ok(value)
    })
}

/// Connects, replacing any earlier connection.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_start(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || start(request?))
}

/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_command(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || command(request?))
}

/// Saves how the user likes things, connected or not.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_prefer(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || prefer(request?))
}

/// The callsign list, connected or not.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_directory(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || about(request?))
}

/// The recordings, and replaying them, connected or not.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_recordings(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || recordings(request?))
}

/// The voice codec: whether it is there, and building it.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_voice(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || speech(request?))
}

/// Newer releases of Shackline: looking for them and fetching them.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_update(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || updates(request?))
}

/// Casting received audio to a device on the local network.
///
/// # Safety
/// `request` must be null or point to a zero-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_cast(request: *const c_char) -> *mut c_char {
    // SAFETY: passed on from the caller.
    let request = unsafe { read(request) };
    reply(move || casting(request?))
}

/// The state of the connection, and new messages.
#[unsafe(no_mangle)]
pub extern "C" fn tx_poll() -> *mut c_char {
    reply(|| Ok(describe(engine().as_ref().map(Engine::poll).unwrap_or(Snapshot { link: Link::Stopped, ..Snapshot::default() }))))
}

/// Hangs up, logs off and closes.
#[unsafe(no_mangle)]
pub extern "C" fn tx_stop() -> *mut c_char {
    reply(|| {
        replay::stop();
        cast::stop();
        let old = engine().take();
        if let Some(old) = old {
            old.stop();
        }
        Ok(json!({ "ok": true }))
    })
}

/// Removes the remembered password.
#[unsafe(no_mangle)]
pub extern "C" fn tx_forget() -> *mut c_char {
    reply(|| {
        let mut settings = store::load();
        store::forget_password(settings.id)?;
        settings.remember = false;
        store::save(&settings).map_err(|e| e.to_string())?;
        Ok(json!({ "ok": true }))
    })
}

/// # Safety
/// `text` must be a pointer returned by one of the functions above, not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tx_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: as required above.
        drop(unsafe { CString::from_raw(text) });
    }
}
