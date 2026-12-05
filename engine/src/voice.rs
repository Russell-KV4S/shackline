//! Setting up the voice codec on a thread of its own, so that nothing waits for it.

use std::sync::{Mutex, MutexGuard};
use std::thread;

use shackline_codec::Step;

struct State {
    busy: Option<Step>,
    problem: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { busy: None, problem: None });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Status {
    pub ready: bool,
    /// How far a set-up in progress has got.
    pub busy: Option<Step>,
    pub problem: Option<String>,
}

pub fn status() -> Status {
    let (busy, problem) = {
        let s = state();
        (s.busy, s.problem.clone())
    };
    // Not looked at while it is being built.
    Status { ready: busy.is_none() && shackline_codec::ready(), busy, problem }
}

/// Starts building the codec, unless that is under way or done.
pub fn set_up() {
    {
        let mut s = state();
        if s.busy.is_some() || shackline_codec::ready() {
            return;
        }
        s.busy = Some(first_step());
        s.problem = None;
    }
    let spawned = thread::Builder::new().name("voice".into()).spawn(|| {
        let result = std::panic::catch_unwind(|| shackline_codec::set_up(&mut |step| state().busy = Some(step)))
            .unwrap_or_else(|_| Err("setting up the voice codec failed".into()));
        let mut s = state();
        s.busy = None;
        s.problem = result.err();
    });
    if let Err(e) = spawned {
        let mut s = state();
        s.busy = None;
        s.problem = Some(e.to_string());
    }
}

fn first_step() -> Step {
    if cfg!(windows) { Step::Compiler } else { Step::Source }
}
