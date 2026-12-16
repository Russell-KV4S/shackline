//! How loud audio is, for the lights under the volume sliders: received audio as
//! it arrives (before the RX volume), and what the microphone sends (after the TX
//! volume and the microphone options).

use std::time::Instant;

/// The quietest level shown, in dB below full scale. Quieter than this reads as 0.
const FLOOR_DB: f32 = 48.0;

/// How fast the reading falls back, in percent a second, so that it does not
/// flicker between the polls.
const FALL: f32 = 150.0;

/// The loudest recent sample, as 0 to 100 on a dB scale (100 is full scale).
#[derive(Debug, Default, Clone, Copy)]
pub struct Meter {
    level: f32,
    at: Option<Instant>,
}

impl Meter {
    /// Takes in some audio heard or sent at `now`.
    pub fn take(&mut self, samples: &[i16], now: Instant) {
        let fallen = self.read(now);
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        self.level = percent(peak).max(fallen);
        self.at = Some(now);
    }

    /// What to show at `now`.
    pub fn read(&self, now: Instant) -> f32 {
        let Some(at) = self.at else { return 0.0 };
        (self.level - now.saturating_duration_since(at).as_secs_f32() * FALL).max(0.0)
    }

    /// Whole percent, for an interface.
    pub fn percent(&self, now: Instant) -> u8 {
        self.read(now).round() as u8
    }

    pub fn clear(&mut self) {
        *self = Meter::default();
    }
}

/// A peak sample as 0 to 100: 0 at 48 dB below full scale or quieter, 100 at full scale.
fn percent(peak: u16) -> f32 {
    if peak == 0 {
        return 0.0;
    }
    let db = 20.0 * (f32::from(peak) / 32768.0).log10();
    ((db + FLOOR_DB) / FLOOR_DB * 100.0).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn silence_reads_nothing_and_full_scale_reads_full() {
        let now = Instant::now();
        let mut m = Meter::default();
        assert_eq!(m.percent(now), 0);
        m.take(&[0; 160], now);
        assert_eq!(m.percent(now), 0);
        m.take(&[i16::MIN, 0, 0], now);
        assert_eq!(m.percent(now), 100);
    }

    #[test]
    fn levels_follow_decibels() {
        let now = Instant::now();
        let mut m = Meter::default();
        // About 24 dB below full scale: half way.
        m.take(&[2063, -100], now);
        assert_eq!(m.percent(now), 50);
        // 48 dB down or quieter shows nothing.
        let mut quiet = Meter::default();
        quiet.take(&[100], now);
        assert_eq!(quiet.percent(now), 0);
    }

    #[test]
    fn the_reading_falls_back_after_the_audio_stops() {
        let now = Instant::now();
        let mut m = Meter::default();
        m.take(&[i16::MAX], now);
        assert_eq!(m.percent(now + Duration::from_millis(200)), 70);
        assert_eq!(m.percent(now + Duration::from_secs(1)), 0);
        // A quieter block does not pull the reading down faster than it falls.
        m.take(&[0], now + Duration::from_millis(100));
        assert_eq!(m.percent(now + Duration::from_millis(100)), 85);
        m.clear();
        assert_eq!(m.percent(now), 0);
    }
}
