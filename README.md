# Shackline

An independent radio-amateur client for **FreeSTAR TetraX**: talk on talkgroups, make individual calls and send text messages over the internet, with no TETRA radio.

Shackline is not affiliated with or endorsed by FreeSTAR, TetraX or TetraPack. It is for licensed radio amateurs, for non-commercial use of the network.

**Work in progress.** Windows only so far.

## Download

Get the Windows (64-bit) zip from [Releases](https://github.com/Russell-KV4S/shackline/releases). Unzip the whole folder, run `shackline_app.exe` and press **Set up voice** (see below). The program is not signed, so Windows may warn you: **More info**, then **Run anyway**. `READ-ME-FIRST.txt` in the zip says the rest.

From 0.1.1, Shackline says when a newer release is out and installs it when you press **Update**, after checking the author's signature. **Settings > Updates** can turn the looking off. If you have 0.1.0, download the new zip by hand once.

## State

| Feature | State |
|---|---|
| Talkgroups, push-to-talk, parrot | Used on TetraX |
| Recordings: replay what you heard and sent | Used on TetraX |
| Individual calls, half and full duplex | Used on TetraX |
| Text messages to a station | Used on TetraX |
| Text messages to a talkgroup | Built; **not yet tried on TetraX** |
| Recent stations to pick in the message To field, marked on or not on now (asks the server) | Built; **not yet tried on TetraX** |
| Callsigns and names for DMR IDs (RadioID.net list) | In use |
| Talkgroup list from FreeSTAR: find a talkgroup by name when joining; names in the menu | Yes, from release 0.1.13 (not yet tried on TetraX) |
| TetraX dashboard link in the menu (opens tetra.freestar.network in your browser) | Built |
| Optional ESSID (two-digit suffix) at login | Reported working by another user |
| Updates from GitHub releases | Built; tried on one computer |
| Window opens where it was last, at the same size, on any of several screens | Built; tested on one computer |
| Mute button for received audio | Built |
| Volume sliders above the talk button: RX (to 200%) and TX for the microphone (to 300%) | Built; tested on one computer |
| TX and RX lights under the sliders, each with a level bar (audio level: TetraX gives no radio signal strength) | Built in 0.1.15; **not yet tried on TetraX** |
| Microphone options: cut low rumble, noise gate, automatic gain control (all off as installed) | Built; **not yet tried on TetraX** |
| Scan switch: hear every joined talkgroup, or only the one you talk on | Built; **not yet tried on TetraX** |
| Backup and restore of settings, never passwords; automatic if wanted, in a folder you choose | Built; tested on one computer |
| Colour themes, following the computer by default | Built |
| Selectable transmit time limit (to 180 s) with a countdown | Built; **longer limits not yet tried on TetraX** |
| Casting received audio to a Google TV, Chromecast or Nest speaker | Built; **not yet played on a real device** |
| Echo cancellation | None: wear a headset in full duplex |
| Android, Linux, macOS, iOS | Not started |

## The voice codec

Voice uses ETSI's TETRA ACELP reference code (EN 300 395-2). It is **not** in this repository or in the built program. Each computer builds it once: press **Set up voice** in the app (or run the command line program with `--setup-voice`). That fetches the code from etsi.org and, on Windows, the [TinyCC](https://bellard.org/tcc/) compiler from savannah.gnu.org (about 1.3 MB together), checks both against known checksums, builds the codec in `.shackline\codec` in your user folder, and keeps it only if its output is exactly what ETSI's code gives.

Permission to distribute the codec has not been established, so **do not pass the built codec on**. See [SHACKLINE-CODEC-STUDY.md](SHACKLINE-CODEC-STUDY.md).

## The Windows app

You need Rust, Visual Studio with the C++ workload, and Flutter.

```powershell
.\tools\build-app.ps1 -Run
```

To make a zip to hand to others (built apart, without the codec):

```powershell
.\tools\package-release.ps1
```

The program is built to `.shackline\app-build\build\windows\x64\runner\Release\shackline_app.exe` in your user folder.

1. The first time, press **Set up voice**. Then enter your DMR ID, callsign (optional), the TetraX password and a talkgroup (start with 9990, the parrot), then **Connect**. Tick **Remember the password** and the app connects by itself from then on. The **ESSID** box is optional and normally left empty: a number in it is added to your login name only, and calls still use your 7-digit ID. If the login is refused with it, clear it.
2. Hold the talk bar, or the space bar, to talk. Under **Settings** you can turn "Hold to talk" off, to press once to start and again to stop, and set the time limit (30 to 180 seconds, 60 as installed); the button counts it down while you transmit. The **Sound on** button beside the bar mutes what you receive; calls are still recorded. The **volume slider**, above the talk button, sets how loud received audio is: 100% is as the computer plays it, and up to 200% boosts a quiet signal (a very loud one is cut off rather than wrapped). It is kept, and does not change what is recorded or what is sent. Cast devices have their own volume. Under the sliders, the **TX light** turns red while you are on the air and the **RX light** comes on while a station is heard. The bar beside each shows how loud the audio is: what your microphone sends, and what arrives before the volume slider (so it moves even with the sound off). It turns amber near the top. TetraX gives no radio signal strength, so this is audio level only. The **TX slider** beside it sets how loud your microphone is, and **Settings > Microphone** has three options for the sound sent: cut low rumble, a noise gate, and automatic gain control (AGC), which keeps your level steady. All are off as installed; try them on the parrot (talkgroup 9990) and listen to the replay before using them on air.
3. With more than one talkgroup joined, the app scans: whichever speaks while no other is heard is played. Turn **Scan** off, above the list, to hear only the group marked **Transmit**, so that another cannot cut into your contact; the others are then neither played nor recorded. The menu button shows or hides talkgroups and the dialler. The speech-bubble button shows or hides messages.
4. To call a station, type its ID or callsign and press **Call** or **Full duplex call**.
5. Stations show by callsign once the [RadioID.net](https://radioid.net) list is on your computer. Shackline fetches it when it starts and again when it is over a week old; **Settings > Callsigns** can turn that off, fetch it now, or import a `user.csv` you downloaded yourself.

6. The replay button on the top bar opens your recordings. **What you hear and what you send is saved by default** in `Shackline-recordings` in your user folder, the newest 50; **Settings > Recordings** changes the number or turns saving off. Replaying never transmits.

7. **Settings > Appearance** picks a colour theme: Follow system (the default, light or dark as the computer is set), Light, Dark, Solarized Light and Dark, Catppuccin Latte and Mocha, Dracula, Nord, Gruvbox or Tokyo Night.
8. The cast button on the top bar plays what you receive on a Google TV, Chromecast or Nest speaker on your network, a few seconds behind. If Windows asks, allow Shackline on private networks. A Cast device's certificate cannot be checked, and the audio crosses your network unencrypted.

9. **Settings > Backup and restore** saves your settings to a file, **never your password**. **Back up now** makes one; **Back up by itself** keeps one up to date as you change settings; **Choose folder…** says where (a synced folder, say). To restore, press **Restore** beside a backup, or choose another file; you are told what will change first. A backup holds your DMR ID, callsign and talkgroups.

The password is saved only if you ask, in Windows Credential Manager. Other settings are in `%APPDATA%\Shackline\settings.json`. Use your ID on one program or radio at a time.

FreeSTAR may text you a personal password on first login, so **remove it before showing anyone your messages or log**.

## Command line program

```powershell
cargo run --release -p shackline-cli -- --id 1234567 --talk 9990 --minutes 15
```

Run it once with `--setup-voice` first. `--help` lists the options. The password is asked for and not saved. Nothing is transmitted without `--talk`, `--calls` or `--call`. Test on the parrot (9990) before talking elsewhere.

## Tests

```powershell
cargo test
```

```powershell
cd app; flutter test; cd ..
```

The other tests run against a stand-in server in `tests` and need reference files made from ETSI's programs; see [SHACKLINE-PROJECT-SPEC.md](SHACKLINE-PROJECT-SPEC.md), section 9. Passing them does not show that something works on TetraX.

## Layout

| Folder | Content |
|---|---|
| `core` | Protocol, login, connection, text messages and call handling |
| `codec` | Fetches, builds and loads ETSI's codec on the user's computer |
| `updater` | Checks and installs new releases; signs them |
| `engine` | Audio, recordings, settings; the app's C interface |
| `cli` | The command line program |
| `app` | The Flutter app |
| `tests` | The stand-in server and the tests that use it |
| `tools` | Build the app, package a release, draw the icon |

Documents: [specification](SHACKLINE-PROJECT-SPEC.md), [plan](SHACKLINE-PLAN.md), [codec study](SHACKLINE-CODEC-STUDY.md), [notes for AI assistants](AGENTS.md).

## Licence

Shackline's own code is under the [GNU General Public License, version 3](LICENSE). ETSI's codec is not part of it and is not covered by it, and nor is the Buy Me a Coffee button image (`app/assets/buy-me-a-coffee.png`), which is theirs.
