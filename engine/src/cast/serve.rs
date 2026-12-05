//! A very small web server that hands the received audio to the Cast device, as a
//! WAV file with no end. It is open only while casting, answers only that device,
//! and only under a name made up for the occasion.

use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use shackline_core::voice::SAMPLE_RATE;

const PATIENCE: Duration = Duration::from_secs(5);
/// Pieces held for a device slow to take them, before pieces are dropped.
const WAITING: usize = 100;
/// Most listeners at once: a device may open a second before closing the first.
const MOST: usize = 3;

pub struct Server {
    pub url: String,
    listener: TcpListener,
    device: IpAddr,
    path: String,
    listeners: Arc<Mutex<Vec<SyncSender<Vec<u8>>>>>,
    /// Set once the device has asked for the audio.
    fetched: Arc<AtomicBool>,
}

fn header() -> Vec<u8> {
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend(0x7fff_ffffu32.to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes()); // PCM
    h.extend(1u16.to_le_bytes()); // mono
    h.extend(SAMPLE_RATE.to_le_bytes());
    h.extend((SAMPLE_RATE * 2).to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend(0x7fff_ff00u32.to_le_bytes());
    h
}

/// The request line, once the whole request has arrived.
fn request(stream: &mut TcpStream) -> io::Result<String> {
    let mut asked = Vec::new();
    let mut piece = [0; 512];
    while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut piece)?;
        if n == 0 || asked.len() > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        asked.extend_from_slice(&piece[..n]);
    }
    let text = String::from_utf8_lossy(&asked);
    Ok(text.lines().next().unwrap_or_default().to_string())
}

fn answer(mut stream: TcpStream, path: &str, listeners: &Mutex<Vec<SyncSender<Vec<u8>>>>, fetched: &AtomicBool) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.set_nodelay(true)?;
    let line = request(&mut stream)?;
    let mut words = line.split(' ');
    let (method, wanted) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    if wanted.split('?').next() != Some(path) || !matches!(method, "GET" | "HEAD") {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
    let head = b"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
    if method == "HEAD" {
        return stream.write_all(head);
    }
    let (give, pieces) = mpsc::sync_channel::<Vec<u8>>(WAITING);
    {
        let mut all = listeners.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() >= MOST {
            all.remove(0);
        }
        all.push(give);
    }
    stream.write_all(head)?;
    stream.write_all(&header())?;
    fetched.store(true, Ordering::Relaxed);
    // Ends when the server is closed, which drops the sending side.
    for piece in pieces {
        stream.write_all(&piece)?;
    }
    Ok(())
}

impl Server {
    /// Listens on `here`, the address of the interface that reaches `device`.
    pub fn open(here: IpAddr, device: IpAddr) -> io::Result<Server> {
        let listener = TcpListener::bind(SocketAddr::new(here, 0))?;
        listener.set_nonblocking(true)?;
        let path = format!("/{}/live.wav", uuid::Uuid::new_v4().simple());
        let url = format!("http://{}{path}", listener.local_addr()?);
        Ok(Server { url, listener, device, path, listeners: Default::default(), fetched: Default::default() })
    }

    /// Lets in whoever is waiting. Call often.
    pub fn accept(&self) {
        while let Ok((stream, from)) = self.listener.accept() {
            if from.ip() != self.device {
                continue;
            }
            let (path, listeners, fetched) = (self.path.clone(), self.listeners.clone(), self.fetched.clone());
            // A device that goes away is not worth a message: the control channel says why.
            let _ = thread::Builder::new().name("cast-audio".into()).spawn(move || answer(stream, &path, &listeners, &fetched));
        }
    }

    pub fn fetched(&self) -> bool {
        self.fetched.load(Ordering::Relaxed)
    }

    pub fn send(&self, samples: &[i16]) {
        let piece: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.listeners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|l| !matches!(l.try_send(piece.clone()), Err(TrySendError::Disconnected(_))));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.listeners.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}
