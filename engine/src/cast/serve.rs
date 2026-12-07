//! A very small web server that hands the received audio to the Cast device, as a
//! WAV file with no end. It is open only while casting, answers only that device,
//! and only under a name made up for the occasion.

use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use shackline_core::voice::SAMPLE_RATE;

const PATIENCE: Duration = Duration::from_secs(5);
/// Pieces held for a device slow to take them, before pieces are dropped.
const WAITING: usize = 100;
/// Most listeners at once: a device may open a second before closing the first.
const MOST: usize = 3;
const MAX_WORKERS: usize = 8;

type Listeners = Arc<Mutex<Option<Vec<SyncSender<Vec<u8>>>>>>;

pub struct Server {
    pub url: String,
    listener: TcpListener,
    device: IpAddr,
    path: String,
    listeners: Listeners,
    workers: Arc<AtomicUsize>,
    /// Set once the device has asked for the audio.
    fetched: Arc<AtomicBool>,
}

struct WorkerGuard(Arc<AtomicUsize>);

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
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
    let deadline = Instant::now() + PATIENCE;
    while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return Err(io::ErrorKind::TimedOut.into());
        };
        stream.set_read_timeout(Some(left))?;
        let n = stream.read(&mut piece)?;
        if n == 0 || asked.len() + n > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        asked.extend_from_slice(&piece[..n]);
    }
    let text = String::from_utf8_lossy(&asked);
    Ok(text.lines().next().unwrap_or_default().to_string())
}

fn answer(mut stream: TcpStream, path: &str, listeners: Listeners, fetched: &AtomicBool) -> io::Result<()> {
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
        let mut guard = listeners.lock().unwrap_or_else(|e| e.into_inner());
        let Some(all) = guard.as_mut() else {
            return Ok(());
        };
        if all.len() >= MOST {
            all.remove(0);
        }
        all.push(give);
    }
    // Drop our handle to `listeners` before blocking on `pieces`, so `Server::drop`
    // always closes the channel even if it raced with header parsing.
    drop(listeners);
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
        Ok(Server {
            url,
            listener,
            device,
            path,
            listeners: Arc::new(Mutex::new(Some(Vec::new()))),
            workers: Arc::new(AtomicUsize::new(0)),
            fetched: Default::default(),
        })
    }

    /// Lets in whoever is waiting. Call often.
    pub fn accept(&self) {
        for _ in 0..8 {
            let Ok((stream, from)) = self.listener.accept() else { break };
            if from.ip() != self.device {
                continue;
            }
            if self.workers.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < MAX_WORKERS).then_some(n + 1)).is_err() {
                continue;
            }
            let guard = WorkerGuard(self.workers.clone());
            let (path, listeners, fetched) = (self.path.clone(), self.listeners.clone(), self.fetched.clone());
            // A device that goes away is not worth a message: the control channel says why.
            if thread::Builder::new()
                .name("cast-audio".into())
                .spawn(move || {
                    let _guard = guard;
                    let _ = answer(stream, &path, listeners, &fetched);
                })
                .is_err()
            {
                break;
            }
        }
    }

    pub fn fetched(&self) -> bool {
        self.fetched.load(Ordering::Relaxed)
    }

    pub fn send(&self, samples: &[i16]) {
        let piece: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        if let Some(all) = self.listeners.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            all.retain(|l| !matches!(l.try_send(piece.clone()), Err(TrySendError::Disconnected(_))));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        *self.listeners.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_closes_active_listener() {
        let here = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
        let server = Server::open(here, here).unwrap();
        let addr = server.listener.local_addr().unwrap();
        let path = server.path.clone();
        let mut client = TcpStream::connect(addr).unwrap();
        server.accept();
        client.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0u8; 256];
        let n = client.read(&mut buf).unwrap();
        assert!(n > 0);
        drop(server);
        // After drop, the handler closes the connection promptly instead of deadlocking.
        let mut rest = Vec::new();
        let _ = client.read_to_end(&mut rest);
    }
}
