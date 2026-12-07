//! Looking for a newer release on GitHub, and fetching it. Nothing is installed
//! unless it is signed with the key built into this program, and not before the
//! user asks.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use std::{env, fs, thread};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use shackline_updater as updater;

use crate::store;

/// Where releases are announced.
const LATEST: &str = "https://api.github.com/repos/Russell-KV4S/shackline/releases/latest";
const AGENT: &str = concat!("shackline/", env!("CARGO_PKG_VERSION"));
const PROGRAM: &str = "shackline_app.exe";
const HELPER: &str = "shackline_update.exe";
/// Far more than a release is.
const LARGEST: u64 = 200 * 1024 * 1024;

// For tests, and heeded only when the test data folder is set.
const TEST_SOURCE: &str = "SHACKLINE_UPDATE_URL";
const TEST_KEY: &str = "SHACKLINE_UPDATE_KEY";
const TEST_PROGRAM_FOLDER: &str = "SHACKLINE_UPDATE_APP";
const TEST_VERSION: &str = "SHACKLINE_UPDATE_VERSION";
const WORK: &str = "SHACKLINE_UPDATE_HOME";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Work {
    Checking,
    Downloading,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    /// Its page, for those who would rather fetch it themselves.
    pub page: String,
    package: String,
    signature: String,
}

#[derive(Clone)]
struct Ready {
    version: String,
    zip: PathBuf,
    signature: String,
}

#[derive(Default)]
struct State {
    started: bool,
    busy: Option<Work>,
    problem: Option<String>,
    /// A release newer than this program.
    newer: Option<Release>,
    /// The program has been told, since it started, how things stand.
    checked: bool,
    /// The verified download, waiting for a restart.
    ready: Option<Ready>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard: MutexGuard<'_, Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

#[derive(Debug, Clone)]
pub struct Status {
    pub version: String,
    pub busy: Option<Work>,
    pub problem: Option<String>,
    pub newer: Option<Release>,
    pub checked: bool,
    pub ready: bool,
    /// Whether this copy can replace itself.
    pub installable: bool,
}

fn test(name: &str) -> Option<String> {
    if cfg!(feature = "test-hooks") && store::testing() { env::var(name).ok() } else { None }
}

fn version() -> String {
    test(TEST_VERSION).unwrap_or_else(|| env!("CARGO_PKG_VERSION").into())
}

fn source() -> Option<String> {
    match test(TEST_SOURCE) {
        Some(url) => Some(url),
        // Tests never reach the real site by themselves.
        None if store::testing() => None,
        None => Some(LATEST.into()),
    }
}

fn key() -> String {
    test(TEST_KEY).unwrap_or_else(|| updater::RELEASE_KEY.into())
}

fn program_folder() -> Option<PathBuf> {
    match test(TEST_PROGRAM_FOLDER) {
        Some(folder) => Some(folder.into()),
        None => env::current_exe().ok()?.parent().map(Path::to_path_buf),
    }
}

/// A copy built from source has no helper beside it, and is left alone.
fn installable() -> bool {
    cfg!(windows) && program_folder().is_some_and(|f| f.join(HELPER).is_file() && f.join(PROGRAM).is_file())
}

fn work_folder() -> Result<PathBuf, String> {
    if cfg!(feature = "test-hooks")
        && store::testing()
        && let Some(chosen) = env::var_os(WORK)
    {
        return Ok(PathBuf::from(chosen));
    }
    store::home().map(|h| h.join(".shackline").join("update")).ok_or_else(|| "no folder to download into".to_string())
}

fn failure_note() -> Result<PathBuf, String> {
    work_folder().map(|f| f.join("failed.txt"))
}

/// Numbers separated by dots, as in 0.1.1; anything else is not a release of ours.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

#[derive(Deserialize)]
struct Announced {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The release announced, if it is newer than `current`.
fn newer(announcement: &[u8], current: &str) -> Result<Option<Release>, String> {
    let a: Announced = serde_json::from_slice(announcement).map_err(|e| format!("the list of releases was not understood: {e}"))?;
    let version = a.tag_name.strip_prefix('v').unwrap_or(&a.tag_name).to_string();
    let theirs = numbers(&version).ok_or_else(|| format!("the latest release is named {:?}", a.tag_name))?;
    let Some(ours) = numbers(current) else {
        return Ok(None);
    };
    if theirs <= ours {
        return Ok(None);
    }
    let name = format!("Shackline-{version}-windows-x64.zip");
    let find = |wanted: &str| a.assets.iter().find(|x| x.name == wanted).map(|x| x.browser_download_url.clone());
    let package = find(&name).ok_or_else(|| format!("release {version} has no Windows download"))?;
    let signature = find(&format!("{name}.sig")).ok_or_else(|| format!("release {version} is not signed"))?;
    let page = shackline_core::clean(&a.html_url);
    if !(page.starts_with("https://github.com/Russell-KV4S/shackline/") || cfg!(feature = "test-hooks") && store::testing()) {
        return Err("the release page is not on GitHub".into());
    }
    Ok(Some(Release { version, page, package, signature }))
}

fn get(url: &str, most: u64) -> Result<Vec<u8>, String> {
    // Only a test on this computer may do without TLS.
    let local = cfg!(feature = "test-hooks") && store::testing() && url.starts_with("http://127.0.0.1:");
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!local)
        .timeout_global(Some(Duration::from_secs(600)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut response = agent.get(url).header("User-Agent", AGENT).call().map_err(|e| format!("cannot fetch from GitHub: {e}"))?;
    let mut data = Vec::new();
    response.body_mut().as_reader().take(most + 1).read_to_end(&mut data).map_err(|e| format!("the download stopped: {e}"))?;
    if data.len() as u64 > most {
        return Err("the download is far too large".into());
    }
    Ok(data)
}

fn look() -> Result<(), String> {
    let address = source().ok_or("no address to look for releases at")?;
    let found = newer(&get(&address, 1024 * 1024)?, &version())?;
    with(|s| {
        // New files waiting stay waiting, unless something newer still has come out.
        let changed = s.newer.as_ref().map(|r| &r.version) != found.as_ref().map(|r| &r.version);
        if changed {
            s.ready = None;
        }
        s.newer = found;
        s.checked = true;
    });
    Ok(())
}

fn unpack(zip: &Path, into: &Path) -> Result<(), String> {
    let root = env::var_os("SystemRoot").map(PathBuf::from).ok_or("Windows' folder is not known")?;
    let mut tar = Command::new(root.join("System32").join("tar.exe"));
    tar.arg("-xf").arg(zip).arg("-C").arg(into);
    quiet(&mut tar);
    let done = tar.output().map_err(|e| format!("cannot unpack the download: {e}"))?;
    if !done.status.success() {
        return Err(format!("cannot unpack the download: {}", String::from_utf8_lossy(&done.stderr).trim()));
    }
    Ok(())
}

fn quiet(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Downloads a release, verifies its signature and contents, and keeps the signed archive
/// ready for a restart.
fn fetch(release: &Release) -> Result<Ready, String> {
    let new = work_folder()?.join("new");
    if new.exists() {
        fs::remove_dir_all(&new).map_err(|e| format!("cannot clear {}: {e}", new.display()))?;
    }
    fs::create_dir_all(&new).map_err(|e| format!("cannot make {}: {e}", new.display()))?;
    let signature_bytes = get(&release.signature, 1024)?;
    let signature = String::from_utf8_lossy(&signature_bytes).into_owned();
    let package = get(&release.package, LARGEST)?;
    let sha256 = updater::hex(&Sha256::digest(&package));
    if !updater::verify(&key(), &release.version, &sha256, &signature) {
        return Err("the download is not signed by Shackline's author, so it was not used".into());
    }
    let zip = new.join("package.zip");
    fs::File::create(&zip).and_then(|mut f| f.write_all(&package)).map_err(|e| format!("cannot save the download: {e}"))?;
    let preview = new.join("preview");
    fs::create_dir_all(&preview).map_err(|e| format!("cannot make {}: {e}", preview.display()))?;
    unpack(&zip, &preview)?;
    let files = preview.join(format!("Shackline-{}-windows-x64", release.version));
    for name in [PROGRAM, HELPER, "shackline_engine.dll"] {
        if !files.join(name).is_file() {
            return Err(format!("the download has no {name}"));
        }
    }
    let _ = fs::remove_dir_all(&preview);
    Ok(Ready { version: release.version.clone(), zip, signature })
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
    let done = |result: Result<(), String>| {
        with(|s| {
            s.busy = None;
            s.problem = result.err();
        })
    };
    let spawned = thread::Builder::new().name("update".into()).spawn(move || {
        done(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Err("updating failed".into())));
    });
    if let Err(e) = spawned {
        done(Err(e.to_string()));
    }
}

/// Once per run: tidies up after an earlier update, says if it failed, and looks
/// for a release if the user lets Shackline look by itself.
fn start() {
    if with(|s| std::mem::replace(&mut s.started, true)) {
        return;
    }
    if let Ok(work) = work_folder() {
        let _ = fs::remove_dir_all(work.join("new"));
        let _ = fs::remove_dir_all(work.join("install"));
        let _ = fs::remove_file(work.join(HELPER));
    }
    if let Ok(note) = failure_note()
        && let Ok(why) = fs::read_to_string(&note)
    {
        let _ = fs::remove_file(&note);
        with(|s| s.problem = Some(format!("the last update did not go in: {why}")));
        return;
    }
    if !store::load().manual_update && source().is_some() {
        run(Work::Checking, look);
    }
}

pub fn status() -> Status {
    start();
    let installable = installable();
    with(|s| Status {
        version: version(),
        busy: s.busy,
        problem: s.problem.clone(),
        newer: s.newer.clone(),
        checked: s.checked,
        ready: s.ready.is_some(),
        installable,
    })
}

/// Looks for a release now.
pub fn check() {
    start();
    run(Work::Checking, look);
}

/// Fetches the newer release found, ready for a restart.
pub fn download() -> Result<(), String> {
    start();
    if !installable() {
        return Err("this copy of Shackline cannot update itself".into());
    }
    let release = with(|s| {
        s.ready = None;
        s.newer.clone()
    })
    .ok_or("there is no newer release to fetch")?;
    run(Work::Downloading, move || {
        let files = fetch(&release)?;
        with(|s| s.ready = Some(files));
        Ok(())
    });
    Ok(())
}

/// Starts the helper that installs what was fetched once this program has ended,
/// and starts it again. The caller must then end the program.
pub fn restart() -> Result<(), String> {
    let ready = with(|s| {
        if s.busy.is_some() {
            return Err("an update is already in progress".to_string());
        }
        s.ready.clone().ok_or_else(|| "no update is ready".to_string())
    })?;
    let folder = program_folder().filter(|_| installable()).ok_or("this copy of Shackline cannot update itself")?;
    // Re-verify the signed archive right before unpacking to avoid staging TOCTOU.
    let package = fs::read(&ready.zip).map_err(|e| format!("cannot read the downloaded update: {e}"))?;
    let sha256 = updater::hex(&Sha256::digest(&package));
    if !updater::verify(&key(), &ready.version, &sha256, &ready.signature) {
        return Err("the downloaded update failed verification".into());
    }
    let work = work_folder()?;
    let install = work.join("install");
    if install.exists() {
        fs::remove_dir_all(&install).map_err(|e| format!("cannot prepare {}: {e}", install.display()))?;
    }
    fs::create_dir_all(&install).map_err(|e| format!("cannot make {}: {e}", install.display()))?;
    unpack(&ready.zip, &install)?;
    let files = install.join(format!("Shackline-{}-windows-x64", ready.version));
    for name in [PROGRAM, HELPER, "shackline_engine.dll"] {
        if !files.join(name).is_file() {
            return Err(format!("the download has no {name}"));
        }
    }
    // Found out now, while there is still someone to tell.
    let probe = folder.join(".update-probe");
    fs::write(&probe, b"").map_err(|e| format!("{} cannot be written to: {e}", folder.display()))?;
    let _ = fs::remove_file(&probe);
    // Run the already-installed helper from outside the folders it copies between.
    let helper = work.join(HELPER);
    fs::copy(folder.join(HELPER), &helper).map_err(|e| format!("cannot prepare the update: {e}"))?;
    let mut command = Command::new(&helper);
    command.arg(&files).arg(&folder).arg(PROGRAM).arg(failure_note()?).current_dir(work_folder()?);
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    quiet(&mut command);
    let mut child = command.spawn().map_err(|e| format!("cannot start the update: {e}"))?;
    // Held open until this program ends, which is what the helper waits for.
    std::mem::forget(child.stdin.take());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announcement(tag: &str, assets: &[&str]) -> Vec<u8> {
        let assets: Vec<_> = assets.iter().map(|n| serde_json::json!({ "name": n, "browser_download_url": format!("https://example.invalid/{n}") })).collect();
        serde_json::to_vec(&serde_json::json!({ "tag_name": tag, "html_url": "https://github.com/Russell-KV4S/shackline/releases/tag/v0.10.0", "assets": assets })).unwrap()
    }

    #[test]
    fn offers_only_a_later_signed_release() {
        let full = ["Shackline-0.10.0-windows-x64.zip", "Shackline-0.10.0-windows-x64.zip.sig"];
        let found = newer(&announcement("v0.10.0", &full), "0.9.5").unwrap().unwrap();
        assert_eq!(found.version, "0.10.0");
        assert!(newer(&announcement("v0.10.0", &full), "0.10.0").unwrap().is_none());
        assert!(newer(&announcement("v0.10.0", &full), "1.0.0").unwrap().is_none());
        assert!(newer(&announcement("v0.10.0", &full), "0.9.5-rc1").unwrap().is_none());
        assert!(newer(&announcement("v0.10.0", &full[..1]), "0.9.5").is_err());
        assert!(newer(&announcement("v0.10.0/..", &full), "0.9.5").is_err());
        assert!(newer(b"{}", "0.9.5").is_err());
    }
}
