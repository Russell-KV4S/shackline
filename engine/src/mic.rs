//! What can be done to the microphone's sound before it is sent, at 8 kHz. Everything
//! is off, and the volume 100%, until the user chooses otherwise; then the sound
//! passes through untouched.

use std::sync::atomic::{AtomicU32, Ordering};

use shackline_core::voice::SAMPLE_RATE;

/// The usual volume and the most, in percent. Past 100 is a gain.
pub const USUAL: u32 = 100;
pub const LOUDEST: u32 = 300;

/// Cut low rumble and handling noise below about 120 Hz.
pub const RUMBLE: u32 = 1;
/// Close the microphone between words, so that room noise is not sent.
pub const GATE: u32 = 2;
/// Automatic gain control: even out loud and quiet speaking.
pub const LEVEL: u32 = 4;
const ALL: u32 = RUMBLE | GATE | LEVEL;

static VOLUME: AtomicU32 = AtomicU32::new(USUAL);
static OPTIONS: AtomicU32 = AtomicU32::new(0);

pub fn set(volume: u32, options: u32) {
    VOLUME.store(volume.min(LOUDEST), Ordering::Relaxed);
    OPTIONS.store(options & ALL, Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params {
    pub gain: f32,
    pub options: u32,
}

impl Params {
    pub fn now() -> Self {
        Params { gain: VOLUME.load(Ordering::Relaxed) as f32 / 100.0, options: OPTIONS.load(Ordering::Relaxed) }
    }

    fn untouched(self) -> bool {
        self.options == 0 && (self.gain - 1.0).abs() < 1e-6
    }
}

/// A smoothing step for a time constant, in seconds.
fn step(seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds * SAMPLE_RATE as f32)).exp()
}

pub struct Processor {
    // High-pass filter state (a second order section, transposed direct form 2).
    z: [f32; 2],
    // Gate
    peak: f32,
    open: bool,
    gate: f32,
    // Levelling
    power: f32,
    level: f32,
}

impl Default for Processor {
    fn default() -> Self {
        Processor { z: [0.0; 2], peak: 0.0, open: false, gate: 1.0, power: 0.0, level: 1.0 }
    }
}

/// A second order Butterworth high-pass at 120 Hz, for 8 kHz.
fn high_pass() -> ([f32; 3], [f32; 2]) {
    let w = std::f32::consts::TAU * 120.0 / SAMPLE_RATE as f32;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / std::f32::consts::SQRT_2;
    let a0 = 1.0 + alpha;
    ([(1.0 + cos) / 2.0 / a0, -(1.0 + cos) / a0, (1.0 + cos) / 2.0 / a0], [-2.0 * cos / a0, (1.0 - alpha) / a0])
}

const OPEN_AT: f32 = 0.012; // about -38 dB of full scale
const CLOSE_AT: f32 = 0.007;
const TARGET: f32 = 0.12; // the speech level aimed at, as an average (about -18 dB)
const FLOOR: f32 = 0.004; // quieter than this is not speech, and is not raised

impl Processor {
    pub fn run(&mut self, samples: &mut [i16], p: Params) {
        if p.untouched() {
            return;
        }
        let (b, a) = high_pass();
        let (rise, fall) = (step(0.004), step(0.12));
        let decay = (-1.0 / (0.06 * SAMPLE_RATE as f32)).exp();
        let power_step = step(0.35);
        let (more, less) = (step(0.8), step(0.03));
        for s in samples {
            let mut x = f32::from(*s) / 32768.0 * p.gain;
            if p.options & RUMBLE != 0 {
                let y = b[0] * x + self.z[0];
                self.z[0] = b[1] * x - a[0] * y + self.z[1];
                self.z[1] = b[2] * x - a[1] * y;
                x = y;
            }
            if p.options & GATE != 0 {
                self.peak = (self.peak * decay).max(x.abs());
                if self.open && self.peak < CLOSE_AT {
                    self.open = false;
                } else if !self.open && self.peak > OPEN_AT {
                    self.open = true;
                }
                let target = if self.open { 1.0 } else { 0.0 };
                self.gate += (target - self.gate) * if target > self.gate { rise } else { fall };
                x *= self.gate;
            } else {
                self.gate = 1.0;
            }
            if p.options & LEVEL != 0 {
                self.power += (x * x - self.power) * power_step;
                let rms = self.power.sqrt();
                if rms > FLOOR {
                    let wanted = (TARGET / rms).clamp(0.5, 4.0);
                    self.level += (wanted - self.level) * if wanted > self.level { more } else { less };
                }
                x *= self.level;
            }
            // A soft limit, so that nothing is cut off hard.
            let m = x.abs();
            if m > 0.8 {
                x = x.signum() * (0.8 + 0.2 * ((m - 0.8) / 0.2).tanh());
            }
            *s = (x * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, amplitude: f32, n: usize) -> Vec<i16> {
        (0..n).map(|i| (amplitude * 32767.0 * (std::f32::consts::TAU * hz * i as f32 / SAMPLE_RATE as f32).sin()) as i16).collect()
    }

    fn rms(s: &[i16]) -> f32 {
        (s.iter().map(|&v| (f32::from(v) / 32768.0).powi(2)).sum::<f32>() / s.len() as f32).sqrt()
    }

    fn with(options: u32, gain: f32) -> Params {
        Params { gain, options }
    }

    #[test]
    fn untouched_sound_is_exactly_as_it_was() {
        let mut s = tone(500.0, 0.5, 800);
        let before = s.clone();
        Processor::default().run(&mut s, with(0, 1.0));
        assert_eq!(s, before);
    }

    #[test]
    fn volume_scales_and_is_limited_softly() {
        let mut s = tone(500.0, 0.1, 800);
        Processor::default().run(&mut s, with(0, 2.0));
        assert!((rms(&s) / (0.1 / 2f32.sqrt()) - 2.0).abs() < 0.05);
        let mut loud = tone(500.0, 0.9, 800);
        Processor::default().run(&mut loud, with(0, 3.0));
        assert!(rms(&loud) < 1.0 && loud.iter().map(|v| v.unsigned_abs()).max().unwrap() >= 30000);
        let mut silent = tone(500.0, 0.5, 100);
        Processor::default().run(&mut silent, with(0, 0.0));
        assert!(silent.iter().all(|&v| v == 0));
    }

    #[test]
    fn rumble_goes_and_speech_stays() {
        let (mut low, mut speech) = (tone(30.0, 0.3, 4000), tone(1000.0, 0.3, 4000));
        let (l, s) = (rms(&low[2000..]), rms(&speech[2000..]));
        Processor::default().run(&mut low, with(RUMBLE, 1.0));
        Processor::default().run(&mut speech, with(RUMBLE, 1.0));
        assert!(rms(&low[2000..]) < l * 0.1, "{}", rms(&low[2000..]));
        assert!((rms(&speech[2000..]) / s - 1.0).abs() < 0.05);
    }

    #[test]
    fn the_gate_shuts_on_noise_and_opens_for_speech() {
        let mut p = Processor::default();
        let mut hiss = tone(2500.0, 0.004, 4000);
        p.run(&mut hiss, with(GATE, 1.0));
        assert!(rms(&hiss[2000..]) < 0.0003);
        let mut speech = tone(800.0, 0.3, 4000);
        p.run(&mut speech, with(GATE, 1.0));
        assert!(rms(&speech[1000..]) > 0.2);
        let mut after = tone(2500.0, 0.004, 8000);
        p.run(&mut after, with(GATE, 1.0));
        assert!(rms(&after[6000..]) < 0.0003);
    }

    #[test]
    fn levelling_raises_quiet_speech_and_leaves_silence() {
        let mut p = Processor::default();
        let mut quiet = tone(800.0, 0.04, 24000);
        let before = rms(&quiet);
        p.run(&mut quiet, with(LEVEL, 1.0));
        assert!(rms(&quiet[20000..]) > before * 2.0, "{}", rms(&quiet[20000..]));
        let mut silence = vec![0i16; 4000];
        p.run(&mut silence, with(LEVEL, 1.0));
        assert!(silence.iter().all(|&v| v == 0));
        let mut loud = tone(800.0, 0.9, 24000);
        p.run(&mut loud, with(LEVEL, 1.0));
        assert!(rms(&loud[20000..]) < 0.9 / 2f32.sqrt());
    }
}
