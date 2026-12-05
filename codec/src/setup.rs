//! Builds the codec on the user's computer: ETSI's source is fetched from ETSI,
//! changed in a working copy as little as needed, and compiled. On Windows the
//! compiler (TinyCC) is fetched too. Both archives must match known checksums.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{env, fs};

use sha2::{Digest, Sha256};

/// An archive to fetch.
pub struct Archive {
    pub name: &'static str,
    pub address: &'static str,
    sha256: &'static str,
    /// The most that will be read.
    most: u64,
}

pub const ETSI: Archive = Archive {
    name: "en_30039502v010303p0.zip",
    address: "https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p0.zip",
    sha256: "06fa7611fc92d46a2c0fb173aa3e007dc80a0c3f03b94eb8ed181c9b7e5f3034",
    most: 4 << 20,
};

/// The site publishes no checksum; this is that of the copy tested.
pub const COMPILER: Archive = Archive {
    name: "tcc-0.9.27-win64-bin.zip",
    address: "https://download.savannah.gnu.org/releases/tinycc/tcc-0.9.27-win64-bin.zip",
    sha256: "34a721949a2583fdff725312da092fa0f5f1f284b702e6f811c6954714faabb2",
    most: 4 << 20,
};

/// A folder that may already hold the archives, to build without the network.
const LOCAL: &str = "SHACKLINE_CODEC_DOWNLOADS";
const SHIM: &str = include_str!("../shim.c");
const SOURCES: [&str; 8] = ["scod_tet.c", "sdec_tet.c", "sub_sc_d.c", "sub_dsp.c", "fbas_tet.c", "fexp_tet.c", "fmat_tet.c", "tetra_op.c"];
/// The codec's short global names would otherwise collide with the C library (`round` above all).
const RENAMED: [&str; 14] = ["round", "add", "sub", "mult", "negate", "shl", "shr", "pow2", "Log2", "inv_sqrt", "norm_l", "norm_s", "Overflow", "Carry"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Compiler,
    Source,
    Building,
    Checking,
}

fn fetch(archive: &Archive, folder: &Path) -> Result<PathBuf, String> {
    let to = folder.join(archive.name);
    let data = match env::var_os(LOCAL).map(|f| PathBuf::from(f).join(archive.name)).filter(|f| f.is_file()) {
        Some(file) => fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?,
        None => download(archive)?,
    };
    check(archive, &data)?;
    fs::write(&to, data).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(to)
}

fn check(archive: &Archive, data: &[u8]) -> Result<(), String> {
    if hex(&Sha256::digest(data)) == archive.sha256 {
        Ok(())
    } else {
        Err(format!("{} is not the expected file (checksum differs)", archive.name))
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn download(archive: &Archive) -> Result<Vec<u8>, String> {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    // A download mirror may hand on to plain http; the checksum is what is trusted then.
    let config = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).timeout_global(Some(Duration::from_secs(120)));
    let agent: ureq::Agent = config.build().into();
    let failed = |e: ureq::Error| format!("cannot fetch {}: {e}", archive.address);
    let mut response = agent.get(archive.address).header("User-Agent", concat!("Shackline/", env!("CARGO_PKG_VERSION"))).call().map_err(failed)?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("{} answered HTTP {status}", archive.address));
    }
    response.body_mut().with_config().limit(archive.most).read_to_vec().map_err(failed)
}

fn run(command: &mut Command, what: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up behind the app.
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|e| format!("{what}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let last: Vec<&str> = said.lines().rev().take(3).collect();
    Err(format!("{what} failed: {}", last.into_iter().rev().collect::<Vec<_>>().join(" | ")))
}

fn unpack(zip: &Path, into: &Path, only: Option<&str>) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    #[cfg(windows)]
    let mut command = {
        // Windows' own tar reads zip files. Named in full so that no other is picked up.
        let root = env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        let mut c = Command::new(root.join("System32").join("tar.exe"));
        c.arg("-xf").arg(zip).arg("-C").arg(into);
        if let Some(only) = only {
            c.arg(only);
        }
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new("unzip");
        c.arg("-oq").arg(zip);
        if let Some(only) = only {
            c.arg(format!("{only}/*"));
        }
        c.arg("-d").arg(into);
        c
    };
    run(&mut command, "unpacking")
}

fn replace(text: &str, from: &str, to: &str) -> Result<String, String> {
    if text.matches(from).count() == 1 { Ok(text.replace(from, to)) } else { Err("ETSI's source is not the expected version".into()) }
}

/// The working copy: lower case file names, and two changes.
fn prepare(original: &Path, copy: &Path) -> Result<(), String> {
    let said = |e: std::io::Error| format!("preparing the source: {e}");
    fs::create_dir_all(copy).map_err(said)?;
    for entry in fs::read_dir(original).map_err(said)? {
        let entry = entry.map_err(said)?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".c") || name.ends_with(".h") || name.ends_with(".tab") {
            fs::write(copy.join(name), fs::read(entry.path()).map_err(said)?).map_err(said)?;
        }
    }
    let edit = |name: &str, changes: &[(&str, &str)]| -> Result<(), String> {
        let file = copy.join(name);
        // Kept as bytes outside the lines changed: the comments are not all UTF-8.
        let mut text: String = fs::read(&file).map_err(said)?.into_iter().map(char::from).collect();
        for (from, to) in changes {
            text = replace(&text, from, to)?;
        }
        fs::write(&file, text.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>()).map_err(said)
    };
    // `long` is 64 bits on most 64 bit systems and the codec fails there.
    edit("source.h", &[("typedef long  Word32;", "typedef int  Word32;")])?;
    // Both sides declare these two variables. Leave the decoder's as the definition;
    // shim.c keeps a copy for each side.
    edit("scod_tet.c", &[("\nWord16 last_ener_cod;", "\nextern Word16 last_ener_cod;"), ("\nWord16 last_ener_pit;", "\nextern Word16 last_ener_pit;")])?;
    fs::write(copy.join("shim.c"), SHIM).map_err(said)
}

/// Builds the library in `work` (which is emptied first) and gives its path.
pub(crate) fn build(work: &Path, library: &str, step: &mut dyn FnMut(Step)) -> Result<PathBuf, String> {
    let said = |e: std::io::Error| format!("{}: {e}", work.display());
    if work.exists() {
        fs::remove_dir_all(work).map_err(said)?;
    }
    fs::create_dir_all(work).map_err(said)?;

    #[cfg(windows)]
    let compiler = {
        step(Step::Compiler);
        let zip = fetch(&COMPILER, work)?;
        unpack(&zip, work, None)?;
        work.join("tcc").join("tcc.exe")
    };
    #[cfg(not(windows))]
    let compiler = PathBuf::from("cc");

    step(Step::Source);
    let zip = fetch(&ETSI, work)?;
    let original = work.join("etsi");
    unpack(&zip, &original, Some("C-CODE"))?;
    let copy = work.join("source");
    prepare(&original.join("C-CODE"), &copy)?;

    step(Step::Building);
    // Run in the source folder with short names, so that the compiler need not cope
    // with whatever the user's own folders are called.
    let mut command = Command::new(compiler);
    command.current_dir(&copy).arg("-shared");
    #[cfg(not(windows))]
    command.args(["-fPIC", "-O2", "-w"]);
    command.args(["-o", library, "-I."]);
    command.args(RENAMED.iter().map(|name| format!("-D{name}=etsi_{name}")));
    command.arg("shim.c").args(SOURCES);
    run(&mut command, "compiling the codec")?;
    Ok(copy.join(library))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_other_files() {
        assert!(check(&ETSI, b"something else").is_err());
        assert_eq!(hex(&Sha256::digest(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn changes_only_what_is_expected() {
        assert_eq!(replace("a b c", "b", "x").unwrap(), "a x c");
        assert!(replace("b b", "b", "x").is_err());
        assert!(replace("a", "b", "x").is_err());
    }
}
