//! The TETRA speech coder and decoder, from ETSI's reference code.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use shackline_core::voice::{FRAME_BITS, FRAME_SAMPLES, SpeechDecoder, SpeechEncoder};

unsafe extern "C" {
    fn shackline_decoder_reset();
    fn shackline_decode(bits: *const u8, bad: i32, out: *mut i16);
    fn shackline_coder_reset();
    fn shackline_encode(samples: *const i16, bits: *mut u8);
}

/// The reference code works in global variables, some shared by both sides, so calls take turns.
static CODE: Mutex<()> = Mutex::new(());
static DECODER_IN_USE: AtomicBool = AtomicBool::new(false);
static ENCODER_IN_USE: AtomicBool = AtomicBool::new(false);

fn turn() -> MutexGuard<'static, ()> {
    CODE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Only one can exist at a time.
pub struct Decoder(());

impl Decoder {
    pub fn new() -> Option<Self> {
        if DECODER_IN_USE.swap(true, Ordering::Acquire) {
            return None;
        }
        let mut decoder = Decoder(());
        decoder.reset();
        Some(decoder)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        DECODER_IN_USE.store(false, Ordering::Release);
    }
}

impl SpeechDecoder for Decoder {
    fn reset(&mut self) {
        let _turn = turn();
        // SAFETY: the lock keeps every other use of the C globals out.
        unsafe { shackline_decoder_reset() }
    }

    fn decode(&mut self, bits: &[u8; FRAME_BITS], bad: bool) -> [i16; FRAME_SAMPLES] {
        let mut out = [0; FRAME_SAMPLES];
        let _turn = turn();
        // SAFETY: as above; the pointers cover the 137 bits read and 240 samples written.
        unsafe { shackline_decode(bits.as_ptr(), bad.into(), out.as_mut_ptr()) }
        out
    }
}

/// Only one can exist at a time.
pub struct Encoder(());

impl Encoder {
    pub fn new() -> Option<Self> {
        if ENCODER_IN_USE.swap(true, Ordering::Acquire) {
            return None;
        }
        let mut encoder = Encoder(());
        encoder.reset();
        Some(encoder)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        ENCODER_IN_USE.store(false, Ordering::Release);
    }
}

impl SpeechEncoder for Encoder {
    fn reset(&mut self) {
        let _turn = turn();
        // SAFETY: the lock keeps every other use of the C globals out.
        unsafe { shackline_coder_reset() }
    }

    fn encode(&mut self, samples: &[i16; FRAME_SAMPLES]) -> [u8; FRAME_BITS] {
        let mut bits = [0; FRAME_BITS];
        let _turn = turn();
        // SAFETY: as above; the pointers cover the 240 samples read and 137 bits written.
        unsafe { shackline_encode(samples.as_ptr(), bits.as_mut_ptr()) }
        bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(variable: &str) -> Vec<i16> {
        let path = std::env::var(variable).expect(variable);
        std::fs::read(path).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
    }

    /// Compares with files made by ETSI's unmodified programs: SHACKLINE_TEST_PCM (speech),
    /// SHACKLINE_TEST_SER (its encoding) and SHACKLINE_TEST_OUT (that, decoded).
    #[test]
    #[ignore]
    fn identical_to_reference_with_both_sides_running() {
        let (pcm, ser, out) = (words("SHACKLINE_TEST_PCM"), words("SHACKLINE_TEST_SER"), words("SHACKLINE_TEST_OUT"));
        let mut encoder = Encoder::new().unwrap();
        let mut decoder = Decoder::new().unwrap();
        for round in 0..2 {
            // The second round shows that a reset really starts afresh.
            encoder.reset();
            decoder.reset();
            for (n, frame) in pcm.chunks_exact(FRAME_SAMPLES).enumerate() {
                let bits = encoder.encode(frame.try_into().unwrap());
                let expected: [u8; FRAME_BITS] = std::array::from_fn(|i| ser[n * 138 + 1 + i] as u8);
                assert_eq!(bits, expected, "round {round}, encoded frame {n}");
                let audio = decoder.decode(&expected, false);
                assert_eq!(audio[..], out[n * FRAME_SAMPLES..(n + 1) * FRAME_SAMPLES], "round {round}, decoded frame {n}");
            }
        }
    }
}
