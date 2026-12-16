//! Test program: log in to TetraX, stay connected, take part in group and individual calls.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use shackline_codec::{Decoder, Encoder, Step};
use shackline_core::call::Calls;
use shackline_core::client::{self, Config, Stats};
use shackline_core::text::Texts;
use shackline_core::transmit::Transmitter;
use shackline_core::voice::Receiver;

use shackline_engine::station::{self, Sinks, Station, Talk};
use shackline_engine::{audio, record, say};

const USAGE: &str = "\
usage: shackline --id <7 digit DMR ID> [options]

  --essid <01-99>    add this ESSID suffix to the login name (optional)
  --group <GSSI>     join a talkgroup (may be repeated)
  --talk <GSSI>      allow push-to-talk on this talkgroup: Enter starts and stops
  --calls            allow individual calls: c <ID> calls, d <ID> full duplex,
                     a answers, h hangs up
  --call <ID>        call this station once connected (implies --calls)
  --duplex           make the --call full duplex (use a headset)
  --trace            show the octets of individual call messages
  --limit <seconds>  transmit time-out, 5 to 180, default 60
  --send <file.wav>  on Enter, transmit this recording (8 kHz mono) instead of the microphone
  --minutes <n>      stop by itself after n minutes
  --server <url>     default https://tetra.freestar.network
  --save <folder>    where recordings go; default Shackline-recordings in your user folder
  --no-save          do not record calls
  --no-play          do not play calls
  --password-stdin   read the password from standard input instead of asking
  --setup-voice      fetch and build the voice codec, then stop (needed once)

The password is asked for at start-up and is not saved anywhere. Calls are\nplayed and recorded. Nothing is transmitted without --talk, --calls or --call,\nexcept automatic delivery receipts for private text messages that ask for one.\nCtrl+C stops.";

struct Options {
    config: Config,
    minutes: Option<u64>,
    password_stdin: bool,
    save: Option<PathBuf>,
    play: bool,
    talk: Option<u32>,
    calls: bool,
    dial: Option<(u32, bool)>,
    limit: Duration,
    send: Option<Vec<i16>>,
}

fn options() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let mut config = Config {
        server: "https://tetra.freestar.network".into(),
        issi: 0,
        essid: None,
        password: String::new(),
        groups: Vec::new(),
        trace: false,
        ping_every: Duration::from_secs(15),
        silence_limit: Duration::from_secs(45),
    };
    let (mut minutes, mut password_stdin) = (None, false);
    let mut save = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join("Shackline-recordings"));
    let mut play = true;
    let (mut talk, mut limit, mut send) = (None, Duration::from_secs(60), None);
    let (mut calls, mut dial, mut duplex) = (false, None, false);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        let number = |v: String| v.parse::<u64>().map_err(|_| format!("not a number: {v}"));
        match arg.as_str() {
            "--id" => {
                let v = value()?;
                if v.len() != 7 || !v.bytes().all(|b| b.is_ascii_digit()) || v.starts_with('0') {
                    return Err("the DMR ID must be 7 digits; give an ESSID with --essid".into());
                }
                config.issi = number(v)? as u32;
            }
            "--essid" => {
                let e = number(value()?)?;
                if !(1..=99).contains(&e) {
                    return Err("an ESSID is a number from 01 to 99".into());
                }
                config.essid = Some(e as u8);
            }
            "--group" => {
                let g = number(value()?)? as u32;
                if g == 0 || g > 0xff_ffff {
                    return Err("a talkgroup number must be between 1 and 16777215".into());
                }
                if !config.groups.contains(&g) {
                    config.groups.push(g);
                }
            }
            "--minutes" => minutes = Some(number(value()?)?.min(100_000)),
            "--server" => config.server = value()?,
            "--password-stdin" => password_stdin = true,
            "--save" => save = Some(PathBuf::from(value()?)),
            "--no-save" => save = None,
            "--no-play" => play = false,
            "--talk" => {
                let g = number(value()?)?;
                if g == 0 || g > 0xff_ffff {
                    return Err("a talkgroup number must be between 1 and 16777215".into());
                }
                talk = Some(g as u32);
            }
            "--calls" => calls = true,
            "--trace" => config.trace = true,
            "--duplex" => duplex = true,
            "--call" => {
                let id = number(value()?)?;
                if id == 0 || id > 0xff_ffff {
                    return Err("an ID to call must be between 1 and 16777215".into());
                }
                dial = Some(id as u32);
                calls = true;
            }
            "--limit" => limit = Duration::from_secs(number(value()?)?.clamp(5, 180)),
            "--send" => {
                let path = PathBuf::from(value()?);
                send = Some(record::read_wav(&path).map_err(|e| format!("{}: {e}", path.display()))?);
            }
            // Short timers, for testing against a stand-in server.
            "--silence-seconds" => {
                let s = number(value()?)?.clamp(3, 3600);
                config.silence_limit = Duration::from_secs(s);
                config.ping_every = Duration::from_secs(s / 3);
            }
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown option: {other}")),
        }
    }
    if config.issi == 0 {
        return Err("--id is required".into());
    }
    if let Some(g) = talk
        && !config.groups.contains(&g)
    {
        config.groups.push(g);
    }
    if send.is_some() && talk.is_none() && !calls {
        return Err("--send needs --talk or --calls".into());
    }
    if duplex && dial.is_none() {
        return Err("--duplex needs --call".into());
    }
    if dial == Some(config.issi) {
        return Err("--call is your own ID".into());
    }
    let dial = dial.map(|id| (id, duplex));
    Ok(Options { config, minutes, password_stdin, save, play, talk, calls, dial, limit, send })
}

fn read_password(from_stdin: bool) -> std::io::Result<String> {
    if from_stdin {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        Ok(line.trim_end_matches(['\r', '\n']).to_string())
    } else {
        rpassword::prompt_password("TetraX password (hidden): ")
    }
}

fn summary(stats: &Stats, ran: Duration) -> String {
    format!(
        "ran {} s, connected {} s, longest session {} s, sessions {}, messages {}, voice frames {}, texts {}",
        ran.as_secs(),
        stats.connected.as_secs(),
        stats.longest.as_secs(),
        stats.sessions,
        stats.messages,
        stats.voice_frames,
        stats.texts
    )
}

fn setup_voice() -> ExitCode {
    let result = shackline_codec::set_up(&mut |step| {
        say(
            match step {
                Step::Compiler => "fetching the compiler",
                Step::Source => "fetching ETSI's codec source",
                Step::Building => "building the codec",
                Step::Checking => "checking it",
            }
            .into(),
        )
    });
    match result {
        Ok(()) => {
            say(format!("voice is set up in {}", shackline_codec::folder().unwrap_or_default().display()));
            ExitCode::SUCCESS
        }
        Err(e) => {
            say(e);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.as_slice() == ["--setup-voice"] {
        return setup_voice();
    }
    let mut options = match options() {
        Ok(o) => o,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if !shackline_codec::ready() {
        eprintln!("voice is not set up yet: run with --setup-voice first");
        return ExitCode::FAILURE;
    }
    options.config.password = match read_password(options.password_stdin) {
        Ok(p) if !p.is_empty() => p,
        _ => {
            eprintln!("no password given");
            return ExitCode::from(2);
        }
    };

    let stop = Arc::new(AtomicBool::new(false));
    let handler = stop.clone();
    if let Err(e) = ctrlc::set_handler(move || handler.store(true, Ordering::Relaxed)) {
        eprintln!("cannot watch for Ctrl+C: {e}");
    }
    let started = Instant::now();
    if let Some(m) = options.minutes {
        let timer = stop.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(m * 60));
            timer.store(true, Ordering::Relaxed);
        });
    }

    say(format!("connecting to {} as {}", options.config.server, options.config.login_name()));
    let mut stats = Stats::default();
    let (Some(decoder), Some(encoder)) = (Decoder::new(), Encoder::new()) else {
        say("cannot start the speech codec".into());
        return ExitCode::FAILURE;
    };
    let player = options.play.then(audio::Player::open).and_then(|p| match p {
        Ok(p) => {
            say(format!("playing on {}", p.description));
            Some(p)
        }
        Err(e) => {
            say(format!("no audio playback: {e}"));
            None
        }
    });
    let recorder = options.save.clone().map(record::Recorder::new);
    if let Some(folder) = &options.save {
        say(format!("recording calls to {}", folder.display()));
    }
    let transmits = options.talk.is_some() || options.calls;
    let talk = transmits.then(|| {
        let transmitter = Transmitter::new(Box::new(encoder), options.config.issi, options.limit);
        Talk::new(transmitter, options.talk, options.send.take())
    });
    let keys = transmits.then(|| {
        let (typed, keys) = mpsc::channel();
        thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if typed.send(station::command(&line)).is_err() {
                    break;
                }
            }
        });
        keys
    });
    let mut station = Station {
        scan: true,
        receiver: Receiver::new(Box::new(decoder)),
        sinks: Sinks { player, recorder, mute: false, meter: Default::default() },
        talk,
        calls: options.calls.then(|| Calls::new(options.config.issi)),
        dial: options.dial,
        keys,
        texts: Texts::new(options.config.issi),
        notes: Vec::new(),
        profiles: Vec::new(),
    };
    let result = client::run(&options.config, &stop, &mut stats, &mut say, &mut |event, out| station.handle(event, out));
    if let Some(p) = &station.sinks.player {
        p.drain();
        say(format!("played {:.1} s of audio", p.played_seconds()));
    }
    say(summary(&stats, started.elapsed()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(format!("stopped: {why}"));
            ExitCode::FAILURE
        }
    }
}
