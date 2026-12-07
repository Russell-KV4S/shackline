//! Plays a recording through the speaker, connected or not. It never transmits,
//! and it stops as soon as the microphone is on the air, so that it cannot be
//! picked up and sent.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use shackline_core::voice::SAMPLE_RATE;

use crate::{audio, record};

/// For tests: keep time without opening the speaker.
const SILENT: &str = "SHACKLINE_SILENT_REPLAY";
/// Audio handed to the speaker ahead of need, in milliseconds.
const AHEAD: usize = 400;
const PIECE: usize = SAMPLE_RATE as usize / 25;

#[derive(Debug, Clone)]
pub struct Playing {
    pub id: String,
    /// Seconds played, and in all.
    pub at: f64,
    pub of: f64,
}

#[derive(Default)]
struct State {
    /// Which request this is; an older player sees that it has been replaced.
    turn: u64,
    playing: Option<Playing>,
    problem: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static ON_AIR: AtomicBool = AtomicBool::new(false);
static TURN: AtomicU64 = AtomicU64::new(0);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard: MutexGuard<'_, Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

/// Tells the player whether the microphone is on the air.
pub fn on_air(on: bool) {
    ON_AIR.store(on, Ordering::Release);
    if on {
        stop();
    }
}

pub fn stop() {
    with(|s| {
        s.turn = s.turn.wrapping_add(1);
        TURN.store(s.turn, Ordering::Release);
        s.playing = None;
    });
}

pub fn playing() -> Option<Playing> {
    with(|s| s.playing.clone())
}

/// Why the last replay failed, once.
pub fn problem() -> Option<String> {
    with(|s| s.problem.take())
}

pub fn play(id: String, path: &Path) -> Result<(), String> {
    if ON_AIR.load(Ordering::Acquire) {
        return Err("not while you are transmitting".into());
    }
    let samples = record::read_wav(path).map_err(|e| format!("cannot open the recording: {e}"))?;
    let of = samples.len() as f64 / f64::from(SAMPLE_RATE);
    let turn = with(|s| {
        if ON_AIR.load(Ordering::Acquire) {
            return Err("not while you are transmitting".to_string());
        }
        s.turn = s.turn.wrapping_add(1);
        let turn = s.turn;
        TURN.store(turn, Ordering::Release);
        s.problem = None;
        s.playing = Some(Playing { id, at: 0.0, of });
        Ok(turn)
    })?;
    if let Err(e) = thread::Builder::new().name("replay".into()).spawn(move || {
        let result = run(&samples, turn);
        with(|s| {
            if s.turn == turn {
                s.playing = None;
                s.problem = result.err();
            }
        });
    }) {
        with(|s| {
            if s.turn == turn {
                s.playing = None;
            }
        });
        return Err(e.to_string());
    }
    Ok(())
}

fn run(samples: &[i16], turn: u64) -> Result<(), String> {
    let mut speaker = if std::env::var_os(SILENT).is_some() { None } else { Some(audio::Player::open()?) };
    let started = Instant::now();
    let total = (samples.len() as u64 * 1000 / u64::from(SAMPLE_RATE)) as usize;
    let (mut given, mut ended) = (0, false);
    let (mut last, mut moved) = (0, Instant::now());
    while TURN.load(Ordering::Acquire) == turn && !ON_AIR.load(Ordering::Acquire) {
        let handed = (given as u64 * 1000 / u64::from(SAMPLE_RATE)) as usize;
        let waiting = match &speaker {
            Some(p) => p.queued_ms(),
            None => handed.saturating_sub(started.elapsed().as_millis() as usize),
        };
        let played = handed.saturating_sub(waiting);
        with(|s| {
            if let Some(p) = s.playing.as_mut().filter(|_| s.turn == turn) {
                p.at = played.min(total) as f64 / 1000.0;
            }
        });
        if played > last {
            (last, moved) = (played, Instant::now());
        } else if moved.elapsed() > Duration::from_secs(3) {
            return Err("the speaker is not taking audio".into());
        }
        if given < samples.len() && waiting < AHEAD {
            let next = (given + PIECE).min(samples.len());
            if let Some(p) = &mut speaker {
                p.push(&samples[given..next]);
            }
            given = next;
            continue;
        }
        if given == samples.len() && !ended {
            if let Some(p) = &mut speaker {
                p.end();
            }
            ended = true;
        }
        if ended && waiting == 0 {
            // The last of it is still on its way out of the device.
            for _ in 0..6 {
                if TURN.load(Ordering::Acquire) != turn || ON_AIR.load(Ordering::Acquire) {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_air_blocks_play_and_stop_syncs_turn() {
        on_air(true);
        let err = play("id".into(), Path::new("nonexistent.wav")).unwrap_err();
        assert!(err.contains("transmitting"), "{err}");
        on_air(false);
        stop();
        let t1 = TURN.load(Ordering::Acquire);
        with(|s| assert_eq!(s.turn, t1));
    }
}
