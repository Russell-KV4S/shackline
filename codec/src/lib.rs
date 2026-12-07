//! The TETRA speech coder and decoder, from ETSI's reference code. The code is not
//! part of Shackline: [`set_up`] builds it on the user's computer as a library of
//! its own, which is loaded while the program runs.

mod library;
mod setup;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::{env, fs};

use sha2::{Digest, Sha256};
use shackline_core::voice::{FRAME_BITS, FRAME_SAMPLES, SpeechDecoder, SpeechEncoder};

pub use setup::{COMPILER, ETSI, Step};

use library::Api;

/// Where the built codec is kept, if not in the usual place.
const HOME: &str = "SHACKLINE_CODEC_HOME";
/// Changes when shim.c or the way of building does, so that an old build is not used.
const VERSION: &str = "v1";
#[cfg(windows)]
const FILE: &str = "shackline_codec.dll";
#[cfg(not(windows))]
const FILE: &str = "shackline_codec.so";
/// What [`fingerprint`] gives for a codec that computes exactly as ETSI's own programs do.
const FINGERPRINT: &str = "5de15ee57f0e81419ec0d2c0e9c6b6269431fcb5511a3cfe128e56cccb541237";

static LOADED: Mutex<Option<Api>> = Mutex::new(None);

fn loaded() -> MutexGuard<'static, Option<Api>> {
    LOADED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The folder the codec is built into.
pub fn folder() -> Option<PathBuf> {
    if let Some(chosen) = env::var_os(HOME) {
        return Some(PathBuf::from(chosen).join(VERSION));
    }
    let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".shackline").join("codec").join(VERSION))
}

/// Loads the codec if it has been built. True if it can now be used.
pub fn ready() -> bool {
    api().is_some()
}

fn api() -> Option<Api> {
    let mut slot = loaded();
    if slot.is_none() {
        let file = folder()?.join(FILE);
        if file.is_file()
            && let Ok(loaded_api) = Api::open(&file)
        {
            if fingerprint(loaded_api) == FINGERPRINT {
                *slot = Some(loaded_api);
            } else {
                loaded_api.close();
            }
        }
    }
    *slot
}

/// A fixed made-up signal through both sides, as a checksum of everything that comes out.
fn fingerprint(api: Api) -> String {
    let mut seed: u32 = 0x1234_5678;
    let mut seen = Sha256::new();
    let _turn = turn();
    // SAFETY: the lock keeps every other use of the C globals out, and the arrays are
    // the sizes the entry points read and write.
    unsafe {
        (api.coder_reset)();
        (api.decoder_reset)();
        for frame in 0..200 {
            // Noise under a changing pitch, loud and quiet.
            let samples: [i16; FRAME_SAMPLES] = std::array::from_fn(|i| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let noise = (seed >> 16) as i16 / 8;
                let period = 20 + (frame / 3) % 90;
                let pitch = (((frame * FRAME_SAMPLES + i) % period) as i32 * 24_000 / period as i32 - 12_000) as i16;
                (pitch + noise) / (1 + (frame / 25) % 4) as i16
            });
            let mut bits = [0u8; FRAME_BITS];
            (api.encode)(samples.as_ptr(), bits.as_mut_ptr());
            let mut out = [0i16; FRAME_SAMPLES];
            (api.decode)(bits.as_ptr(), i32::from(frame % 17 == 11), out.as_mut_ptr());
            seen.update(bits);
            for sample in out {
                seen.update(sample.to_le_bytes());
            }
        }
    }
    setup::hex(&seen.finalize())
}

/// Fetches what is needed, builds the codec on this computer, checks that it computes
/// as it should, and takes it into use. `step` hears how far it has got.
pub fn set_up(step: &mut dyn FnMut(Step)) -> Result<(), String> {
    if ready() {
        return Ok(());
    }
    let folder = folder().ok_or("no folder to build the codec in")?;
    let work = folder.join(format!("work-{}", std::process::id()));
    let result = build_into(&folder, &work, step);
    // Nothing but the built library is kept.
    let _ = fs::remove_dir_all(&work);
    result
}

fn build_into(folder: &Path, work: &Path, step: &mut dyn FnMut(Step)) -> Result<(), String> {
    let built = setup::build(work, FILE, step)?;
    step(Step::Checking);
    // Verify the freshly built library inside `work` before installing it atomically.
    let checked = Api::open(&built)?;
    let matches = fingerprint(checked) == FINGERPRINT;
    checked.close();
    if !matches {
        return Err("the codec built here does not compute as ETSI's does, so it was not kept".into());
    }
    let mut slot = loaded();
    let file = folder.join(FILE);
    let part = folder.join(format!("{FILE}.part"));
    fs::copy(&built, &part).map_err(|e| format!("{}: {e}", file.display()))?;
    if let Err(e) = fs::rename(&part, &file) {
        let _ = fs::remove_file(&part);
        return Err(format!("{}: {e}", file.display()));
    }
    *slot = Some(Api::open(&file)?);
    Ok(())
}

/// The reference code works in global variables, some shared by both sides, so calls take turns.
static CODE: Mutex<()> = Mutex::new(());
static DECODER_IN_USE: AtomicBool = AtomicBool::new(false);
static ENCODER_IN_USE: AtomicBool = AtomicBool::new(false);

fn turn() -> MutexGuard<'static, ()> {
    CODE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Only one can exist at a time.
pub struct Decoder(Api);

impl Decoder {
    /// None if the codec has not been set up, or one exists already.
    pub fn new() -> Option<Self> {
        let api = api()?;
        if DECODER_IN_USE.swap(true, Ordering::Acquire) {
            return None;
        }
        let mut decoder = Decoder(api);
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
        unsafe { (self.0.decoder_reset)() }
    }

    fn decode(&mut self, bits: &[u8; FRAME_BITS], bad: bool) -> [i16; FRAME_SAMPLES] {
        let mut out = [0; FRAME_SAMPLES];
        let _turn = turn();
        // SAFETY: as above; the pointers cover the 137 bits read and 240 samples written.
        unsafe { (self.0.decode)(bits.as_ptr(), bad.into(), out.as_mut_ptr()) }
        out
    }
}

/// Only one can exist at a time.
pub struct Encoder(Api);

impl Encoder {
    /// None if the codec has not been set up, or one exists already.
    pub fn new() -> Option<Self> {
        let api = api()?;
        if ENCODER_IN_USE.swap(true, Ordering::Acquire) {
            return None;
        }
        let mut encoder = Encoder(api);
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
        unsafe { (self.0.coder_reset)() }
    }

    fn encode(&mut self, samples: &[i16; FRAME_SAMPLES]) -> [u8; FRAME_BITS] {
        let mut bits = [0; FRAME_BITS];
        let _turn = turn();
        // SAFETY: as above; the pointers cover the 240 samples read and 137 bits written.
        unsafe { (self.0.encode)(samples.as_ptr(), bits.as_mut_ptr()) }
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

    /// For making [`FINGERPRINT`]: prints that of the library named in SHACKLINE_TEST_LIBRARY.
    #[test]
    #[ignore]
    fn show_fingerprint() {
        let file = std::env::var("SHACKLINE_TEST_LIBRARY").expect("SHACKLINE_TEST_LIBRARY");
        println!("fingerprint {}", fingerprint(Api::open(Path::new(&file)).unwrap()));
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
