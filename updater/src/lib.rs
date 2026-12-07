//! What updating needs on both sides: checking that a download was signed by the
//! author of Shackline, and putting its files in place of the old ones.

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io, thread};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// The public half of the key that releases are signed with. The other half stays
/// on the author's computer.
pub const RELEASE_KEY: &str = "3ffbf012fd77ae3a7ab989a9b63134f5358d35276e708a865c0f9e70fb24219d";

/// Where the files about to be replaced are kept until all are in place.
const BACKUP: &str = ".update-old";

/// What is signed. The version is part of it, so that an older release cannot be
/// passed off as a newer one.
pub fn statement(version: &str, sha256: &str) -> String {
    format!("shackline windows-x64 {version} {sha256}\n")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Whether `signature` is the key's signature of this version with these contents.
pub fn verify(key: &str, version: &str, sha256: &str, signature: &str) -> bool {
    if version.is_empty() || version.chars().any(char::is_whitespace) || unhex::<32>(sha256).is_none() {
        return false;
    }
    let Some(key) = unhex::<32>(key).and_then(|k| VerifyingKey::from_bytes(&k).ok()) else { return false };
    let Some(signature) = unhex::<64>(signature) else { return false };
    key.verify_strict(statement(version, sha256).as_bytes(), &Signature::from_bytes(&signature)).is_ok()
}

/// A new signing key: the secret half and the public half.
pub fn new_key() -> Result<(String, String), String> {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
    Ok((hex(&seed), hex(SigningKey::from_bytes(&seed).verifying_key().as_bytes())))
}

/// The signature, and the public half of the key that made it.
pub fn sign(secret: &str, version: &str, sha256: &str) -> Result<(String, String), String> {
    if version.is_empty() || version.chars().any(char::is_whitespace) {
        return Err("version must not be empty or contain whitespace".into());
    }
    if unhex::<32>(sha256).is_none() {
        return Err("sha256 must be 64 hex characters".into());
    }
    let key = SigningKey::from_bytes(&unhex::<32>(secret).ok_or("that is not a signing key")?);
    let signature = key.sign(statement(version, sha256).as_bytes());
    Ok((hex(&signature.to_bytes()), hex(key.verifying_key().as_bytes())))
}

fn files(folder: &Path, under: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder.join(under))? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "refusing symlink in update"));
        }
        let name = under.join(entry.file_name());
        if ft.is_dir() {
            files(folder, &name, found)?;
        } else {
            found.push(name);
        }
    }
    Ok(())
}

/// Tries again for a while: a program that has just ended, or a scanner, may still
/// hold a file.
fn patiently<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..40 {
        match act() {
            Ok(done) => return Ok(done),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(e),
            Err(_) => thread::sleep(Duration::from_millis(250)),
        }
    }
    act()
}

/// Puts every file in `from` into `to`. If one cannot be placed, `to` is put back
/// as it was. Files in `to` that `from` does not have are left alone.
pub fn apply(from: &Path, to: &Path) -> Result<(), String> {
    let mut new = Vec::new();
    files(from, Path::new(""), &mut new).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
    if new.is_empty() {
        return Err("there is nothing to install".into());
    }
    // Clear any stale backups from earlier runs.
    if let Ok(entries) = fs::read_dir(to) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(BACKUP) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    let backup = to.join(format!("{BACKUP}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&backup);
    // What has been done: the file, and whether an old one was moved aside.
    let mut done: Vec<(&PathBuf, bool)> = Vec::new();
    let result = new.iter().try_for_each(|name| {
        let (target, old) = (to.join(name), backup.join(name));
        let failed = |e: io::Error| format!("cannot replace {}: {e}", target.display());
        for path in [&target, &old] {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(failed)?;
            }
        }
        // A running program's file can be renamed, though not written over.
        let moved = match patiently(|| fs::rename(&target, &old)) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(failed(e)),
        };
        done.push((name, moved));
        patiently(|| fs::copy(from.join(name), &target)).map_err(failed)?;
        Ok(())
    });
    let mut restored = true;
    if result.is_err() {
        for (name, moved) in done.iter().rev() {
            let target = to.join(name);
            let removed = patiently(|| match fs::remove_file(&target) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            });
            if removed.is_err() {
                restored = false;
            }
            if *moved && patiently(|| fs::rename(backup.join(name), &target)).is_err() {
                restored = false;
            }
        }
    }
    // Only discard the backup if installation succeeded or every original file was put back.
    if result.is_ok() || restored {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_signed_version_and_contents() {
        let (secret, public) = new_key().unwrap();
        let sha = "ab".repeat(32);
        let other_sha = "cd".repeat(32);
        let (signature, same) = sign(&secret, "1.2.3", &sha).unwrap();
        assert_eq!(public, same);
        assert!(verify(&public, "1.2.3", &sha, &signature));
        assert!(!verify(&public, "1.2.4", &sha, &signature));
        assert!(!verify(&public, "1.2.3", &other_sha, &signature));
        assert!(!verify(&new_key().unwrap().1, "1.2.3", &sha, &signature));
        assert!(!verify(&public, "1.2.3", &sha, "00"));
        assert!(!verify("not a key", "1.2.3", &sha, &signature));
        assert!(!verify(&public, "1.2.3\n", &sha, &signature));
        assert!(!verify(&public, "1.2.3", "abc", &signature));
        assert!(sign(&secret, "1.2.3", "abc").is_err());
        assert!(sign(&secret, "1.2.3\n", &sha).is_err());
    }

    #[test]
    fn the_built_in_key_is_a_key() {
        assert!(unhex::<32>(RELEASE_KEY).is_some_and(|k| VerifyingKey::from_bytes(&k).is_ok()));
    }

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("shackline-updater-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("from/data")).unwrap();
        fs::create_dir_all(path.join("to/data")).unwrap();
        path
    }

    #[test]
    fn replaces_and_adds_and_leaves_the_rest() {
        let at = scratch("apply");
        fs::write(at.join("from/app.exe"), "new").unwrap();
        fs::write(at.join("from/data/more"), "added").unwrap();
        fs::write(at.join("to/app.exe"), "old").unwrap();
        fs::write(at.join("to/data/mine"), "kept").unwrap();
        apply(&at.join("from"), &at.join("to")).unwrap();
        assert_eq!(fs::read_to_string(at.join("to/app.exe")).unwrap(), "new");
        assert_eq!(fs::read_to_string(at.join("to/data/more")).unwrap(), "added");
        assert_eq!(fs::read_to_string(at.join("to/data/mine")).unwrap(), "kept");
        assert!(!fs::read_dir(at.join("to")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(BACKUP)));
        let _ = fs::remove_dir_all(at);
    }

    #[test]
    fn puts_everything_back_if_one_file_cannot_be_placed() {
        let at = scratch("back");
        for name in ["a", "b"] {
            fs::write(at.join("from").join(name), "new").unwrap();
            fs::write(at.join("to").join(name), "old").unwrap();
        }
        // A file where a folder is needed.
        fs::create_dir_all(at.join("from/z")).unwrap();
        fs::write(at.join("from/z/inside"), "new").unwrap();
        fs::write(at.join("to/z"), "in the way").unwrap();
        assert!(apply(&at.join("from"), &at.join("to")).is_err());
        for name in ["a", "b"] {
            assert_eq!(fs::read_to_string(at.join("to").join(name)).unwrap(), "old");
        }
        assert_eq!(fs::read_to_string(at.join("to/z")).unwrap(), "in the way");
        let _ = fs::remove_dir_all(at);
    }
}
