//! For making releases. Not part of the download.
//!
//! usage: shackline_sign new <key file>
//!        shackline_sign sign <key file> <version> <sha256> <signature file>

use std::process::ExitCode;
use std::{env, fs};

use shackline_updater as updater;

fn run() -> Result<(), String> {
    let given: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["new", file] => {
            // Never replaced: copies of Shackline already out trust only this key.
            if fs::exists(file).map_err(|e| e.to_string())? {
                return Err(format!("{file} is there already"));
            }
            let (secret, public) = updater::new_key()?;
            fs::write(file, secret).map_err(|e| format!("{file}: {e}"))?;
            println!("public key: {public}");
        }
        ["sign", file, version, sha256, out, any @ ..] => {
            let secret = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            let (signature, public) = updater::sign(&secret, version, &sha256.to_lowercase())?;
            // --any-key is for the tests, which have a key of their own.
            if public != updater::RELEASE_KEY && any != ["--any-key"] {
                return Err("this key is not the one built into Shackline".into());
            }
            fs::write(out, signature).map_err(|e| format!("{out}: {e}"))?;
        }
        _ => return Err("usage: shackline_sign new <key file> | sign <key file> <version> <sha256> <signature file>".into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
