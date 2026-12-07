//! What can be done to the microphone's sound before it is sent, at 8 kHz. Everything
//! is off, and the volume 100%, until the user chooses otherwise; then the sound
//! passes through untouched.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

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

static SETTINGS: AtomicU64 = AtomicU64::new(USUAL as u64);

pub fn set(volume: u32, options: u32) {
    let packed = (u64::from(options & ALL) << 32) | u64::from(volume.min(LOUDEST));
    SETTINGS.store(packed, Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params {
    pub gain: f32,
    pub options: u32,
}

impl Params {
    pub fn now() -> Self {
        let packed = SETTINGS.load(Ordering::Relaxed);
        Params { gain: (packed as u32) as f32 / 100.0, options: (packed >> 32) as u32 }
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
    hold: usize,
    open: bool,
    gate: f32,
    // Levelling
    power: f32,
    level: f32,
}

impl Default for Processor {
    fn default() -> Self {
        Processor { z: [0.0; 2], hold: 0, open: false, gate: 0.0, power: TARGET * TARGET, level: 1.0 }
    }
}

struct Coeffs {
    b: [f32; 3],
    a: [f32; 2],
    rise: f32,
    fall: f32,
    power_rise: f32,
    power_fall: f32,
    more: f32,
    less: f32,
}

fn coeffs() -> &'static Coeffs {
    static COEFFS: OnceLock<Coeffs> = OnceLock::new();
    COEFFS.get_or_init(|| {
        let (b, a) = high_pass();
        Coeffs { b, a, rise: step(0.004), fall: step(0.12), power_rise: step(0.03), power_fall: step(0.35), more: step(0.8), less: step(0.03) }
    })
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
const HOLD_SAMPLES: usize = (SAMPLE_RATE as usize * 60) / 1000;
const TARGET: f32 = 0.12; // the speech level aimed at, as an average (about -18 dB)
const FLOOR: f32 = 0.004; // quieter than this is not speech, and is not raised

fn flush_subnormal(v: f32) -> f32 {
    if v.abs() < 1e-15 { 0.0 } else { v }
}

impl Processor {
    pub fn run(&mut self, samples: &mut [i16], p: Params) {
        if p.untouched() {
            *self = Self::default();
            return;
        }
        let c = coeffs();
        for s in samples {
            let mut x = f32::from(*s) / 32768.0 * p.gain;
            if p.options & RUMBLE != 0 {
                let y = c.b[0] * x + self.z[0];
                self.z[0] = flush_subnormal(c.b[1] * x - c.a[0] * y + self.z[1]);
                self.z[1] = flush_subnormal(c.b[2] * x - c.a[1] * y);
                x = y;
            } else {
                self.z = [0.0; 2];
            }
            if p.options & GATE != 0 {
                let abs_x = x.abs();
                if abs_x > OPEN_AT {
                    self.open = true;
                    self.hold = HOLD_SAMPLES;
                } else if self.open {
                    if abs_x > CLOSE_AT {
                        self.hold = HOLD_SAMPLES;
                    } else if self.hold > 0 {
                        self.hold -= 1;
                    } else {
                        self.open = false;
                    }
                }
                let target = if self.open { 1.0 } else { 0.0 };
                self.gate = flush_subnormal(self.gate + (target - self.gate) * if target > self.gate { c.rise } else { c.fall });
                x *= self.gate;
            } else {
                self.open = false;
                self.hold = 0;
                self.gate = 0.0;
            }
            if p.options & LEVEL != 0 {
                let sq = x * x;
                let step = if sq > self.power { c.power_rise } else { c.power_fall };
                self.power = flush_subnormal(self.power + (sq - self.power) * step);
                let rms = self.power.sqrt();
                if rms > FLOOR {
                    let wanted = (TARGET / rms).clamp(0.5, 4.0);
                    self.level += (wanted - self.level) * if wanted > self.level { c.more } else { c.less };
                }
                x *= self.level;
            } else {
                self.power = TARGET * TARGET;
                self.level = 1.0;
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
        assert!(hiss[..100].iter().all(|&v| v == 0));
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
