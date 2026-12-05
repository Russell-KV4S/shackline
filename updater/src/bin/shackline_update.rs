//! Finishes an update: waits for Shackline to close, puts the new files in place
//! and starts it again. Shackline checks the download before running this.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Read;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs, io};

/// usage: shackline_update <new files> <program folder> <program> <note of failure>
/// and a standard input that closes when the program has ended.
fn main() {
    let given: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [from, to, program, note] = given.as_slice() else { return };
    let _ = io::stdin().read_to_end(&mut Vec::new());
    match shackline_updater::apply(from, to) {
        Ok(()) => {
            let _ = fs::remove_file(note);
        }
        // Shackline shows this when it is next started.
        Err(why) => {
            let _ = fs::write(note, why);
        }
    }
    // Started either way: if the update failed, the old program is still there.
    let _ = Command::new(to.join(program)).current_dir(to).spawn();
}
