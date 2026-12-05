//! Saves each call as a WAV file, with the voice blocks it was made from.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use shackline_core::voice::SAMPLE_RATE;

struct Call {
    name: String,
    started: Instant,
    samples: Vec<i16>,
    /// For each block: milliseconds since the start (u32, little-endian) and its 36 octets.
    blocks: Vec<u8>,
}

pub struct Recorder {
    folder: PathBuf,
    call: Option<Call>,
}

impl Recorder {
    pub fn new(folder: PathBuf) -> Self {
        Recorder { folder, call: None }
    }

    pub fn start(&mut self, group: u32, source: u32, private: bool) {
        let with = if private { format!("private-{source}") } else { format!("g{group}-{source}") };
        let name = format!("{}-{with}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        self.call = Some(Call { name, started: Instant::now(), samples: Vec::new(), blocks: Vec::new() });
    }

    pub fn add(&mut self, data: &[u8], samples: &[i16]) {
        if let Some(call) = &mut self.call {
            call.samples.extend_from_slice(samples);
            call.blocks.extend((call.started.elapsed().as_millis() as u32).to_le_bytes());
            call.blocks.extend_from_slice(data);
        }
    }

    /// Writes the call, if it had any audio, and returns the WAV file's path.
    pub fn finish(&mut self) -> io::Result<Option<PathBuf>> {
        let Some(call) = self.call.take().filter(|c| !c.samples.is_empty()) else { return Ok(None) };
        fs::create_dir_all(&self.folder)?;
        // Never overwrite: two calls can share a second.
        let (path, mut file) = (1..)
            .map(|n| self.folder.join(if n == 1 { format!("{}.wav", call.name) } else { format!("{}-{n}.wav", call.name) }))
            .find_map(|path| match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => Some(Ok((path, file))),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            })
            .expect("endless search")?;
        file.write_all(&wav(&call.samples))?;
        fs::write(path.with_extension("blocks"), &call.blocks)?;
        Ok(Some(path))
    }
}

/// 16 bit mono PCM.
fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(SAMPLE_RATE.to_le_bytes());
    w.extend((SAMPLE_RATE * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    for s in samples {
        w.extend(s.to_le_bytes());
    }
    w
}

/// Reads a 16 bit mono 8 kHz WAV file.
pub fn read_wav(path: &std::path::Path) -> Result<Vec<i16>, String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut at, mut right) = (12, false);
    while at + 8 <= data.len() {
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &data[at + 8..(at + 8).saturating_add(size).min(data.len())];
        match &data[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                let field = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                right = field(0) == 1 && field(2) == 1 && u32::from_le_bytes(body[4..8].try_into().unwrap()) == SAMPLE_RATE && field(14) == 16;
            }
            b"data" if right => return Ok(body.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()),
            _ => {}
        }
        at = at.saturating_add(8 + size + size % 2);
    }
    Err("the file must be 16 bit mono at 8000 Hz".into())
}
