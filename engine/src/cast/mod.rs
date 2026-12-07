//! Casting: what is received is also played on a Google Cast device (a TV,
//! Chromecast or speaker) on the local network. Nothing is sent to the radio
//! network, and the device is only silent while our microphone is open.

mod device;
mod proto;
mod serve;

use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use shackline_core::voice::SAMPLE_RATE;

use crate::{audio, say, store};

pub const PORT: u16 = 8009;
const SERVICE: &str = "_googlecast._tcp.local.";
const SEARCH: Duration = Duration::from_secs(4);
/// Received audio is held this long before sending, to ride over uneven arrival.
const PRIME: usize = SAMPLE_RATE as usize * 240 / 1000;
const MOST: usize = SAMPLE_RATE as usize * 3;
const GOODBYE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub name: String,
    pub model: String,
    pub address: Ipv4Addr,
    pub port: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum State {
    #[default]
    Off,
    Connecting,
    Casting,
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub searching: bool,
    pub devices: Vec<Device>,
    pub state: State,
    /// The device being cast to.
    pub device: Option<String>,
    /// Also play on this computer while casting.
    pub here: bool,
    /// Why the last search or session failed.
    pub problem: Option<String>,
}

#[derive(Default)]
struct Shared {
    status: Status,
    /// Which session this is; an older one sees that it has been replaced.
    turn: u64,
    running: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    queue: VecDeque<i16>,
    primed: bool,
    microphone: bool,
    duplex: bool,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard: MutexGuard<'_, Option<Shared>> = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(Shared::default);
    let result = f(s);
    // While the device plays, this computer is silent unless asked otherwise. A full
    // duplex call is always heard here: the device is silent while we speak.
    audio::set_elsewhere(s.status.state == State::Casting && !s.status.here && !s.duplex);
    result
}

pub fn status() -> Status {
    with(|s| s.status.clone())
}

/// Received audio, to be sent on if a session is running.
pub fn heard(samples: &[i16]) {
    with(|s| {
        if s.status.state != State::Off {
            s.queue.extend(samples);
            let excess = s.queue.len().saturating_sub(MOST);
            s.queue.drain(..excess);
        }
    });
}

/// Whether our microphone is open, and whether we are in a full duplex call.
pub fn on_air(microphone: bool, duplex: bool) {
    with(|s| (s.microphone, s.duplex) = (microphone, duplex));
}

pub fn set_here(on: bool) {
    with(|s| s.status.here = on);
}

/// Looks for devices for a few seconds. Asked again while looking, it does nothing.
pub fn search() {
    let already = with(|s| std::mem::replace(&mut s.status.searching, true));
    if already {
        return;
    }
    with(|s| s.status.problem = None);
    let started = thread::Builder::new().name("cast-search".into()).spawn(|| {
        let result = look();
        with(|s| {
            s.status.searching = false;
            if let Err(why) = result {
                s.status.problem = Some(format!("could not search the network: {why}"));
            }
        });
    });
    if started.is_err() {
        with(|s| s.status.searching = false);
    }
}

fn look() -> Result<(), String> {
    // Tests have no network to search, and must not depend on what is on this one.
    if store::testing() {
        return Ok(());
    }
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let events = match daemon.browse(SERVICE) {
        Ok(events) => events,
        Err(e) => {
            let _ = daemon.shutdown();
            return Err(e.to_string());
        }
    };
    let mut found = BTreeMap::new();
    let until = Instant::now() + SEARCH;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        let Ok(event) = events.recv_timeout(left) else { break };
        let ServiceEvent::ServiceResolved(info) = event else { continue };
        let Some(address) = info.get_addresses_v4().into_iter().filter(|a| local(*a)).min() else { continue };
        let property = |key| info.get_property_val_str(key).filter(|v| !v.is_empty()).map(str::to_string);
        let name = property("fn").unwrap_or_else(|| info.fullname.split('.').next().unwrap_or_default().to_string());
        found.insert(
            (name.to_lowercase(), address, info.port),
            Device { name, model: property("md").unwrap_or_default(), address, port: info.port },
        );
        with(|s| s.status.devices = found.values().cloned().collect());
    }
    with(|s| s.status.devices = found.values().cloned().collect());
    let _ = daemon.shutdown();
    Ok(())
}

/// Only devices on the local network: their certificates cannot be checked.
fn local(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local() || (cfg!(feature = "test-hooks") && store::testing() && address.is_loopback())
}

struct Feed {
    turn: u64,
    subtitle: String,
}

impl device::Feed for Feed {
    fn take(&mut self, count: usize) -> Vec<i16> {
        with(|s| take(&mut s.queue, &mut s.primed, count))
    }

    fn quiet(&mut self) -> bool {
        with(|s| s.microphone) || audio::muted()
    }

    fn playing(&mut self, on: bool) {
        with(|s| {
            if s.turn == self.turn && s.status.state != State::Off {
                let next = if on { State::Casting } else { State::Connecting };
                if on && s.status.state != next {
                    say(format!("casting to {}", s.status.device.as_deref().unwrap_or_default()));
                }
                s.status.state = next;
            }
        });
    }

    fn subtitle(&self) -> String {
        self.subtitle.clone()
    }
}

/// The next `count` samples, filled out with silence.
fn take(queue: &mut VecDeque<i16>, primed: &mut bool, count: usize) -> Vec<i16> {
    *primed |= queue.len() >= PRIME;
    let mut out: Vec<i16> = if *primed { queue.drain(..count.min(queue.len())).collect() } else { Vec::new() };
    if out.len() < count {
        // Run dry: gather a little again before going on.
        *primed = false;
        out.resize(count, 0);
    }
    out
}

/// Starts casting to the device at `address`, ending any earlier session.
pub fn start(address: &str, port: u16, name: &str) -> Result<(), String> {
    if port == 0 {
        return Err("that is not a port number".into());
    }
    let ip: Ipv4Addr = address.trim().parse().map_err(|_| "that is not an IP address, such as 192.168.1.20")?;
    if !local(ip) {
        return Err("casting is only to a device on your own network".into());
    }
    stop();
    let target = SocketAddr::new(IpAddr::V4(ip), port);
    let name = if name.trim().is_empty() { ip.to_string() } else { name.trim().to_string() };
    let callsign = store::load().callsign;
    let subtitle = if callsign.is_empty() { "Received audio".into() } else { format!("{callsign}: received audio") };
    let flag = Arc::new(AtomicBool::new(false));
    let turn = with(|s| {
        s.turn += 1;
        s.status.state = State::Connecting;
        s.status.device = Some(name.clone());
        s.status.problem = None;
        s.queue.clear();
        s.primed = false;
        s.turn
    });
    let stopping = flag.clone();
    let thread = thread::Builder::new()
        .name("cast".into())
        .spawn(move || {
            say(format!("connecting to {name} to cast"));
            let result = device::run(target, &stopping, &mut Feed { turn, subtitle });
            with(|s| {
                if s.turn == turn {
                    s.status.state = State::Off;
                    s.status.device = None;
                    s.queue.clear();
                    if let Err(why) = &result {
                        s.status.problem = Some(why.clone());
                    }
                }
            });
            match result {
                Ok(()) => say(format!("stopped casting to {name}")),
                Err(why) => say(format!("casting to {name} ended: {why}")),
            }
        })
        .map_err(|e| e.to_string())?;
    with(|s| s.running = Some((flag, thread)));
    Ok(())
}

/// Ends the session, if there is one, giving it a moment to tell the device.
pub fn stop() {
    let running = with(|s| {
        s.turn += 1;
        s.status.state = State::Off;
        s.status.device = None;
        s.queue.clear();
        s.running.take()
    });
    if let Some((flag, thread)) = running {
        flag.store(true, Ordering::Relaxed);
        let until = Instant::now() + GOODBYE;
        while !thread.is_finished() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_is_gathered_a_little_then_sent_with_silence_between() {
        let (mut queue, mut primed) = (VecDeque::new(), false);
        queue.extend(vec![7i16; PRIME - 1]);
        assert_eq!(take(&mut queue, &mut primed, 4), [0; 4]);
        queue.push_back(7);
        assert_eq!(take(&mut queue, &mut primed, 4), [7; 4]);
        let rest = take(&mut queue, &mut primed, PRIME);
        assert_eq!((rest[0], rest[PRIME - 1], primed), (7, 0, false));
    }

    #[test]
    fn only_devices_on_this_network_are_accepted() {
        assert!(local(Ipv4Addr::new(192, 168, 1, 20)) && local(Ipv4Addr::new(10, 0, 0, 2)));
        assert!(!local(Ipv4Addr::new(8, 8, 8, 8)));
    }
}
