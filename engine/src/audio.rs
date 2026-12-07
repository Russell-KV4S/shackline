//! The default output (to play calls) and input (the microphone), at 8 kHz on our side.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use shackline_core::voice::SAMPLE_RATE;

const GROUP_LAG_MS: usize = 3000;

/// The user has muted received audio. It lasts while the program runs, over any
/// number of connections.
static MUTED: AtomicBool = AtomicBool::new(false);

pub fn set_muted(on: bool) {
    MUTED.store(on, Ordering::Relaxed);
}

pub fn muted() -> bool {
    MUTED.load(Ordering::Relaxed)
}

/// How loud received audio is played here, in percent. Over 100 is a gain, and what
/// it pushes past full scale is cut off rather than wrapped.
static VOLUME: AtomicU32 = AtomicU32::new(100);

pub fn set_volume(percent: u32) {
    VOLUME.store(percent.min(200), Ordering::Relaxed);
}

pub fn volume() -> u32 {
    VOLUME.load(Ordering::Relaxed)
}

/// Received audio is being heard on a cast device instead of here.
static ELSEWHERE: AtomicBool = AtomicBool::new(false);

pub fn set_elsewhere(on: bool) {
    ELSEWHERE.store(on, Ordering::Relaxed);
}

/// We are transmitting in half duplex: received audio must be silenced and flushed.
static ON_AIR: AtomicBool = AtomicBool::new(false);

pub fn set_on_air(on: bool) {
    ON_AIR.store(on, Ordering::Release);
}

#[derive(Default)]
struct Queue {
    samples: VecDeque<f32>,
    playing: bool,
    /// Set when a call has ended, so a short remainder is played too.
    flush: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    played: AtomicU64,
    /// Plays what is received, so the mute applies. A replay is asked for, and is heard.
    mutable: AtomicBool,
}

pub struct Player {
    pub description: String,
    rate: u32,
    resampler: Resampler,
    shared: Arc<Shared>,
    /// Most audio kept waiting, in milliseconds.
    most_ms: usize,
    _stream: cpal::Stream,
}

impl Player {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host().default_output_device().ok_or("no output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config = supported.config();
        let rate = config.sample_rate;
        if rate == 0 || config.channels == 0 {
            return Err("invalid output device format".into());
        }
        // Wait for 240 ms before starting, to ride over uneven arrival.
        let prime = rate as usize * 240 / 1000;
        let shared = Arc::new(Shared { queue: Mutex::new(Queue::default()), played: AtomicU64::new(0), mutable: AtomicBool::new(false) });
        let stream = match format {
            SampleFormat::F32 => stream::<f32>(&device, config, shared.clone(), prime),
            SampleFormat::I16 => stream::<i16>(&device, config, shared.clone(), prime),
            SampleFormat::I32 => stream::<i32>(&device, config, shared.clone(), prime),
            SampleFormat::U16 => stream::<u16>(&device, config, shared.clone(), prime),
            other => Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Player {
            description: format!("the default output, {rate} Hz"),
            rate,
            resampler: Resampler::new(SAMPLE_RATE, rate),
            shared,
            most_ms: GROUP_LAG_MS,
            _stream: stream,
        })
    }

    /// Makes this the player of received audio, silenced while muted.
    pub fn obey_mute(&self) {
        self.shared.mutable.store(true, Ordering::Relaxed);
    }

    pub fn push(&mut self, samples: &[i16]) {
        let converted = self.resampler.run(samples);
        let mut q = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.samples.extend(converted);
        q.flush = false;
        // Never fall further behind than this.
        let most = self.rate as usize * self.most_ms / 1000;
        if q.samples.len() > most {
            let excess = q.samples.len() - most;
            q.samples.drain(..excess);
        }
    }

    /// In a two way conversation, delay matters more than a lost fragment.
    pub fn set_conversation(&mut self, on: bool) {
        self.most_ms = if on { 600 } else { GROUP_LAG_MS };
    }

    /// Audio handed over and not yet played, in milliseconds.
    pub fn queued_ms(&self) -> usize {
        self.shared.queue.lock().unwrap_or_else(|e| e.into_inner()).samples.len() * 1000 / self.rate as usize
    }

    pub fn end(&mut self) {
        let tail = self.resampler.run(&[0; 16]);
        self.resampler = Resampler::new(SAMPLE_RATE, self.rate);
        let mut q = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.samples.extend(tail);
        q.flush = true;
    }

    /// Waits, briefly, for queued audio to be played.
    pub fn drain(&self) {
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until && !self.shared.queue.lock().unwrap_or_else(|e| e.into_inner()).samples.is_empty() {
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn played_seconds(&self) -> f64 {
        self.shared.played.load(Ordering::Relaxed) as f64 / f64::from(self.rate)
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Arc<Shared>,
    prime: usize,
) -> Result<cpal::Stream, String> {
    let channels = usize::from(config.channels);
    device
        .build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                let on_air = shared.mutable.load(Ordering::Relaxed) && ON_AIR.load(Ordering::Acquire);
                let quiet = on_air || (shared.mutable.load(Ordering::Relaxed) && (muted() || ELSEWHERE.load(Ordering::Relaxed)));
                let gain = volume() as f32 / 100.0;
                let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                if on_air {
                    q.samples.clear();
                    q.playing = false;
                }
                let played = fill(&mut q, out, channels, prime, quiet, gain);
                shared.played.fetch_add(played, Ordering::Relaxed);
            },
            |e| crate::say(format!("audio output problem: {e}")),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Gives the device its next samples and returns how many were taken. When quiet,
/// audio is used up at the same rate, so unmuting carries on with what is current.
fn fill<T: SizedSample + FromSample<f32>>(q: &mut Queue, out: &mut [T], channels: usize, prime: usize, quiet: bool, gain: f32) -> u64 {
    if !q.playing && (q.samples.len() >= prime || (q.flush && !q.samples.is_empty())) {
        q.playing = true;
    }
    let mut played = 0;
    for frame in out.chunks_mut(channels) {
        let next = if q.playing { q.samples.pop_front() } else { None };
        match next {
            Some(_) => played += 1,
            None => q.playing = false,
        }
        frame.fill(T::from_sample(if quiet { 0.0 } else { (next.unwrap_or(0.0) * gain).clamp(-1.0, 1.0) }));
    }
    played
}

/// Captures from the default input device while it exists.
pub struct Microphone {
    pub description: String,
    captured: Arc<Mutex<Vec<f32>>>,
    scratch: Vec<f32>,
    /// Times the system reported that captured audio was lost.
    gaps: Arc<AtomicU64>,
    resampler: Resampler,
    processor: crate::mic::Processor,
    _stream: cpal::Stream,
}

impl Microphone {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host().default_input_device().ok_or("no microphone")?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config = supported.config();
        let rate = config.sample_rate;
        if rate == 0 || config.channels == 0 {
            return Err("invalid microphone device format".into());
        }
        let cap = (rate as usize / 2).max(256);
        let captured = Arc::new(Mutex::new(Vec::with_capacity(cap)));
        let gaps = Arc::new(AtomicU64::new(0));
        let stream = match format {
            SampleFormat::F32 => input::<f32>(&device, config, captured.clone(), gaps.clone()),
            SampleFormat::I16 => input::<i16>(&device, config, captured.clone(), gaps.clone()),
            SampleFormat::I32 => input::<i32>(&device, config, captured.clone(), gaps.clone()),
            SampleFormat::U16 => input::<u16>(&device, config, captured.clone(), gaps.clone()),
            other => Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Microphone {
            description: format!("the default microphone, {rate} Hz"),
            captured,
            scratch: Vec::with_capacity(cap),
            gaps,
            resampler: Resampler::new(rate, SAMPLE_RATE),
            processor: crate::mic::Processor::default(),
            _stream: stream,
        })
    }

    pub fn gaps(&self) -> u64 {
        self.gaps.load(Ordering::Relaxed)
    }

    /// What has arrived since the last read, as 8 kHz audio.
    pub fn read(&mut self) -> Vec<i16> {
        self.scratch.clear();
        {
            let mut queue = self.captured.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::swap(&mut self.scratch, &mut *queue);
        }
        let mut heard: Vec<i16> = self.resampler.run_f32(&self.scratch).into_iter().map(|s| (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16).collect();
        self.processor.run(&mut heard, crate::mic::Params::now());
        heard
    }
}

fn input<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    captured: Arc<Mutex<Vec<f32>>>,
    gaps: Arc<AtomicU64>,
) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let most = config.sample_rate as usize * 5;
    let gaps_in = gaps.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let mut queue = captured.lock().unwrap_or_else(|e| e.into_inner());
                if queue.len() < most {
                    queue.extend(data.chunks(channels).map(|f| f.iter().map(|&s| f32::from_sample_(s)).sum::<f32>() / f.len() as f32));
                } else {
                    gaps_in.fetch_add(1, Ordering::Relaxed);
                }
            },
            move |e| {
                if e.kind() == cpal::ErrorKind::Xrun {
                    gaps.fetch_add(1, Ordering::Relaxed);
                } else {
                    crate::say(format!("microphone problem: {e}"));
                }
            },
            None,
        )
        .map_err(|e| e.to_string())
}

/// Changes sample rate with a windowed sinc filter.
struct Resampler {
    bypass: bool,
    /// Input samples per output sample.
    step: f64,
    position: f64,
    input: Vec<f32>,
    /// Filter reach on each side; longer when reducing the rate.
    half: usize,
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        let bypass = from == to || from == 0 || to == 0;
        let step = if bypass { 1.0 } else { f64::from(from) / f64::from(to) };
        let half = (8.0 * step.max(1.0)).ceil() as usize;
        Resampler { bypass, step, position: half as f64, input: vec![0.0; half], half }
    }

    fn run(&mut self, samples: &[i16]) -> Vec<f32> {
        let converted: Vec<f32> = samples.iter().map(|&s| f32::from(s) / 32768.0).collect();
        self.run_f32(&converted)
    }

    fn run_f32(&mut self, samples: &[f32]) -> Vec<f32> {
        if self.bypass {
            return samples.iter().map(|&s| if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 }).collect();
        }
        self.input.extend(samples.iter().map(|&s| if s.is_finite() { s } else { 0.0 }));
        let half = self.half;
        // Keep below the lower of the two rates' limits.
        let cutoff = 0.95 * (1.0 / self.step).min(1.0);
        let mut out = Vec::new();
        while self.position + (half as f64) < self.input.len() as f64 {
            let base = self.position as usize;
            let (mut sum, mut weight) = (0.0, 0.0);
            for i in base + 1 - half..=base + half {
                let x = i as f64 - self.position;
                let angle = std::f64::consts::PI * x * cutoff;
                let sinc = if angle.abs() < 1e-9 { 1.0 } else { angle.sin() / angle };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * x / half as f64).cos();
                sum += f64::from(self.input[i]) * sinc * window;
                weight += sinc * window;
            }
            let sample = if weight == 0.0 { 0.0 } else { sum / weight };
            out.push(if sample.is_finite() { sample.clamp(-1.0, 1.0) as f32 } else { 0.0 });
            self.position += self.step;
        }
        let used = (self.position as usize).saturating_sub(half).min(self.input.len());
        self.input.drain(..used);
        self.position -= used as f64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reducing_the_rate_removes_what_cannot_be_carried() {
        let level = |frequency: f64| {
            let tone: Vec<f32> = (0..48000).map(|n| (std::f64::consts::TAU * frequency * n as f64 / 48000.0).sin() as f32 * 0.5).collect();
            let mut r = Resampler::new(48000, 8000);
            let out: Vec<f32> = tone.chunks(480).flat_map(|c| r.run_f32(c)).collect();
            assert!((out.len() as i64 - 8000).abs() < 20, "{}", out.len());
            (out[200..].iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / (out.len() - 200) as f64).sqrt()
        };
        let reference = 0.5 / 2f64.sqrt();
        assert!((level(1000.0) / reference - 1.0).abs() < 0.03, "{}", level(1000.0));
        assert!(level(6000.0) / reference < 0.02, "{}", level(6000.0));
    }

    #[test]
    fn muted_audio_is_used_up_but_not_heard() {
        let mut q = Queue { samples: (0..8).map(|_| 0.5).collect(), ..Queue::default() };
        let mut out = [1.0f32; 4];
        assert_eq!(fill(&mut q, &mut out, 2, 1, true, 1.0), 2);
        assert_eq!(out, [0.0; 4]);
        assert_eq!(q.samples.len(), 6);
        assert_eq!(fill(&mut q, &mut out, 2, 1, false, 1.0), 2);
        assert_eq!(out, [0.5; 4]);
    }

    #[test]
    fn volume_scales_and_never_wraps() {
        let mut q = Queue { samples: (0..8).map(|_| 0.5).collect(), ..Queue::default() };
        let mut out = [0.0f32; 4];
        fill(&mut q, &mut out, 2, 1, false, 0.5);
        assert_eq!(out, [0.25; 4]);
        fill(&mut q, &mut out, 2, 1, false, 1.5);
        assert_eq!(out, [0.75; 4]);
        fill(&mut q, &mut out, 2, 1, false, 2.0);
        assert_eq!(out, [1.0; 4]);
        fill(&mut q, &mut out, 2, 1, false, 0.0);
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn resampling_keeps_a_tone() {
        let tone: Vec<i16> = (0..8000).map(|n| (10000.0 * (std::f64::consts::TAU * 1000.0 * n as f64 / 8000.0).sin()) as i16).collect();
        for rate in [48000, 44100, 8000] {
            let mut r = Resampler::new(8000, rate);
            let out: Vec<f32> = tone.chunks(480).flat_map(|c| r.run(c)).collect();
            assert!((out.len() as i64 - i64::from(rate)).abs() < 60, "{rate}: {}", out.len());
            let worst = out
                .iter()
                .enumerate()
                .skip(100)
                .map(|(n, &s)| {
                    let want = 10000.0 / 32768.0 * (std::f64::consts::TAU * 1000.0 * n as f64 / f64::from(rate)).sin();
                    (f64::from(s) - want).abs()
                })
                .fold(0.0, f64::max);
            assert!(worst < 0.01, "{rate}: error {worst}");
        }
    }

    #[test]
    fn on_air_silences_and_flushes_buffered_audio() {
        let mut q = Queue { samples: (0..8).map(|_| 0.5).collect(), playing: true, flush: false };
        let mut out = [1.0f32; 4];
        q.samples.clear();
        q.playing = false;
        assert_eq!(fill(&mut q, &mut out, 2, 1, true, 1.0), 0);
        assert_eq!(out, [0.0; 4]);
        assert!(q.samples.is_empty());
    }
}
