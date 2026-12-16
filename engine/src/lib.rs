//! What the command line program and the app share: audio devices, recordings,
//! call handling, and (for the app) a running connection behind a C interface.

pub mod audio;
pub mod backup;
pub mod cast;
pub mod directory;
pub mod engine;
mod ffi;
pub mod library;
pub mod meter;
pub mod mic;
pub mod pick;
pub mod presence;
pub mod record;
pub mod replay;
pub mod station;
pub mod store;
pub mod talkgroups;
pub mod update;
pub mod voice;

use std::sync::Mutex;

type Sink = Box<dyn Fn(String) + Send>;

static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// Where messages for the user go. Without a sink they are printed.
pub fn set_log_sink(sink: Option<Sink>) {
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = sink;
}

/// Whether the user is at a terminal, as opposed to an interface that takes the messages.
pub fn keyboard() -> bool {
    SINK.lock().unwrap_or_else(|e| e.into_inner()).is_none()
}

/// A message, followed by what to type if the user is at a terminal.
pub fn hint(message: &str, keys: &str) -> String {
    if keyboard() { format!("{message}{keys}") } else { message.to_string() }
}

/// Reports a line to the user, with the time.
pub fn say(line: String) {
    let line = format!("{}  {line}", chrono::Local::now().format("%H:%M:%S"));
    match &*SINK.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(sink) => sink(line),
        None => println!("{line}"),
    }
}
