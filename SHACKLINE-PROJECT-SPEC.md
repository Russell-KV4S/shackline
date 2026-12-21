# Shackline: project specification (what is built)

Shackline is an independent client that works with FreeSTAR TetraX. It was called "TetraX client" until 4 December 2026; "TetraX" below means the network. Not affiliated with FreeSTAR, TetraX or TetraPack. Own code: GPL-3.0.

Date: 4 December 2026. Covers stage 1 (login), stage 2 (receiving group calls), stage 3 (transmitting) stage 4 (half duplex individual calls) stage 5 (full duplex, without echo cancellation) and the Windows part of stage 6 (app). The plan is in [SHACKLINE-PLAN.md](SHACKLINE-PLAN.md), the codec study in [SHACKLINE-CODEC-STUDY.md](SHACKLINE-CODEC-STUDY.md), run instructions in [README.md](README.md).

## 1. Status

| Item | Built | Tested on this PC | Seen against TetraX |
|---|---|---|---|
| Login, certificate check, WebSocket, registration | yes | yes | yes, 3 December |
| 30-minute session | yes | not applicable | yes: 1798 of 1800 s |
| Clean stop (time limit and Ctrl+C) | yes | time limit | yes, both |
| Joining a talkgroup and receiving calls | yes | yes | yes: group 91, 4 December |
| Reconnect after a lost or silent link | yes | yes | **no** |
| Text messages to a person: receive, show and acknowledge | yes | yes | yes: the owner reports it tested, 4 December; no output captured |
| Text messages to a person: send (section 7a) | yes | yes, against the stand-in server | yes: the owner reports it tested, 4 December; no output captured. Delivery state not mentioned |
| Text messages to a talkgroup | yes | yes, against the stand-in server | **no** |
| Talkgroup list from FreeSTAR: find a talkgroup by name or number when joining or messaging, names in the menu (section 7b-2) | yes, from release 0.1.13 (9 December); longer list from 0.1.14 | yes: unit tests, `groups_test.py`, screen tests; the real file was fetched over TLS once and read (165 talkgroups; the 0.1.14 list, 417) | not applicable; **whether the list's numbers are TetraX's talkgroups is not known** |
| Callsigns from the RadioID list (section 7b) | yes | yes, with made-up lists | yes: the owner reports it tested, 4 December; no output captured. Whether the app fetched the list or it was imported was not said |
| Voice decoding, WAV recording | yes | yes, identical to ETSI's decoder | yes: four recordings on 4 December |
| Playback on the default output | yes | audio reached the device | yes: reported clear on 4 December |
| Voice set-up on the user's computer (section 8) | yes | yes; on 4 December the owner's use of the button built it, downloading from both sites | not applicable |
| Updating itself from GitHub releases (section 8a) | yes, from 0.1.1 | yes, against a stand-in site; and on 5 December a throwaway copy told it was 0.1.0 fetched the published 0.1.1 from GitHub, installed it and started again, with a script in place of the button presses; later that day a throwaway copy of the released 0.1.1, as published, did the same to 0.1.2, and after that a copy of the released 0.1.2 did the same to 0.1.3, and one of 0.1.3 to 0.1.4, and one of 0.1.4 to 0.1.5, and one of 0.1.5 to 0.1.6, and one of 0.1.6 to 0.1.7, and one of 0.1.7 to 0.1.8, and one of 0.1.8 to 0.1.9, and one of 0.1.9 to 0.1.10, the last done this way: a released copy from 0.1.10 on has no test overrides, so the script cannot point it at a throwaway folder, and 0.1.10 to 0.1.11 was checked only by `update_test.py` against a stand-in site (the download from 0.1.8 took about 90 s, and the test now waits up to 240 s; the cause was not looked into) | not applicable; **not tried on another computer, nor with the buttons in the real window** |
| Release zip without the codec (section 8) | yes; 0.1.0 published 4 December | the owner tried it on this PC and reported it seemed to all work; **not tried on another computer** | the owner's report only; no output captured |
| Recordings and replay in the app (section 7c) | yes | yes: against the stand-in server, and a silent file played on the real output | yes: the owner reports it tested, 4 December; no output captured |
| Optional ESSID suffix at login (section 3) | yes, from release 0.1.1 (5 December) | yes, against the stand-in server | yes: another user reported on 5 December that login with a suffix works; no log or octets seen |
| Mute button for received audio (section 9) | yes, from release 0.1.2 (5 December) | yes: screens, engine interface and a test of the muted output samples; **not listened to** | not applicable; **not tried** |
| Casting received audio to a Google Cast device (section 7d) | yes, from release 0.1.2 (5 December) | yes, against a stand-in device on this computer. Searching found nine real devices on the owner's network | not applicable. **Not yet played on a real device** |
| Colour themes, following the system by default (section 11) | yes, from release 0.1.2 (5 December) | yes: screen tests, contrast checked, screenshots of each theme from the test renderer; **not looked at in the real window** | not applicable |
| Selectable time-out up to 180 s, with a countdown on the talk button | yes, from release 0.1.3 (5 December) | yes: against the stand-in server (stopping tried at 5 s; the 180 s figure by a unit test) and screen tests | **no** |
| Turning scanning of talkgroups off (section 6) | yes, from release 0.1.4 (5 December) | yes: against the stand-in server and screen tests | **no** |
| Backup and restore of settings, by hand or automatic, in a chosen folder (section 7e) | yes, from release 0.1.7 (5 December) | yes: engine, screen and stand-in server tests; the system's folder and file windows were opened and answered by a script; **the section has not been looked at in the real window** | not applicable |
| Volume sliders for received audio and the microphone, and microphone options: cut low rumble, noise gate, automatic gain control (section 6) | yes, from release 0.1.8 (5 December) | yes: unit tests on generated tones, engine and screen tests; **not heard with a real voice** | **no** |
| TX and RX lights with level bars under the sliders (section 6) | yes, from release 0.1.15 (16 December) | yes: unit tests of the meter, engine and screen tests; **not looked at in the real window** | **no** |
| The window opens where it was last, at the same size (section 11) | yes, from release 0.1.16 (21 December) | yes: by script against the built app on three screens at the same scaling; **mixed scaling and unplugging a screen not tried** | not applicable |
| Recent stations to pick in the message panel's To field, each marked on or not on now by asking the server (section 7a) | yes, from release 0.1.9 (7 December) | yes: unit, engine and screen tests against stand-ins | **no: whether TetraX answers the question is not known** |
| **TetraX dashboard** link in the left menu, opening the network's site (https://tetra.freestar.network) in the computer's browser | yes, from release 0.1.10 (7 December); the address corrected in 0.1.11 | yes: screen test; **not clicked in the real window** | not applicable |
| Callsign boxes (login, Settings, call box, message To field) turn what is typed into capitals | yes, from release 0.1.12 (9 December) | yes: screen test; **not looked at in the real window** | not applicable |
| Fixes from a full code review: talk-key and talk-state guards, reconnect and replay timing, updater roll-back, codec loading, storage writes, Cast stopping, text time stamps; test hooks compiled out of releases | yes, from release 0.1.10 (7 December) | yes: unit, engine, screen and stand-in server tests | **no** |
| Push-to-talk on a talkgroup | yes | yes, with a file as the source: identical to ETSI's encoder | yes: parrot 9990 on 4 December |
| Microphone capture | yes | not by an automated test | yes: parrot playback reported good on 4 December |
| Individual calls, half duplex | yes | yes, against the stand-in server | yes on 4 December: a call to parrot 9990; incoming calls from another station, with its speech received. the user reports our speech was heard there |
| Individual calls, full duplex | yes, headset only: no echo cancellation | yes, against the stand-in server | yes: user reports audio both ways on 4 December |

| Windows app (Flutter) | yes | yes: engine interface and screens tested; the built app starts and shows its login screen | yes on 4 December: the user reports it connected, the parrot sounded good, and a talkgroup QSO sounded good. Later that day the owner reported individual calls from the app tested too (type and direction not said) |

Platforms: Windows x64 only so far.

## 2. Parts

| Folder | Content |
|---|---|
| `core` (`shackline-core`) | `proto` messages, `client` login and connection, `sds` text, `voice` call reception, `call` individual calls, `transmit` push-to-talk. No interface or audio device code |
| `codec` (`shackline-codec`) | Builds and loads ETSI's speech coder and decoder (section 8), behind the `SpeechEncoder` and `SpeechDecoder` traits |
| `engine` (`shackline-engine`) | `audio` playback and microphone, `record` WAV files, `library` the app's recordings, `replay` playing them, `station` ties calls to them and acts on commands, `engine` runs a connection on its own thread, `store` settings and password, `ffi` the C interface |
| `cli` (`shackline`) | Command line program |
| `app` | Flutter interface (section 11); `tools/build-app.ps1` builds it outside the project |
| `updater` (`shackline-updater`) | Checks a release's signature and swaps the files (section 8a); `shackline_update` finishes an update, `shackline_sign` signs releases |
| `tools/package-release.ps1` | Makes and signs the release zip (section 8) |
| `tests` | Stand-in server (`mock_server.py`) and the tests that use it |
| `codec-test` | Stage 0 codec experiments and audio samples |

## 3. Server and login

- Default `https://tetra.freestar.network` (port 443). Plain HTTP is accepted only for this computer.
- `GET /brew/` with `User-Agent: shackline-terminal/<version>`, `X-Brew-Version: 1`, `X-Brew-Mode: Terminal`.
- HTTP Digest. Username is the 7-digit DMR ID. TetraX's realm is `TetraX`.
- Optional ESSID, 01 to 99 (`--essid`, or the box beside the DMR ID): added to the Digest username only, giving nine digits. The registered ISSI, calls and texts keep the 7-digit ID (a nine-digit number does not fit TETRA's 24 bits), and the password is looked up and remembered under it. Blank by default. Reported working on TetraX by another user on 5 December; not tried by the owner. What is known (read 5 December 2026):
  - FreeSTAR's [TetraX page](https://freestar.network/tetra) gives a terminal's username as the 7-digit ID, and uses ID plus suffix as the username of a base station. A TetraX contact said a terminal needs no suffix. So TetraX may refuse it from us, or treat it as something else.
  - `brew-server` (not necessarily what TetraX runs) refuses usernames over 7 digits.
  - In `brew-server`, calls and texts go by ISSI: when two terminals register the same ID, the newer one gets its individual calls and texts, whatever their login names. Both can hear talkgroups. The suffix alone is therefore not expected to let two devices share an ID for private traffic.
- The 200 reply body is the WebSocket path. Redirects are not followed.
- WebSocket upgrade asks for subprotocol `brew`; if the server does not echo it, the next attempt omits it. TetraX accepted it.
- Certificates are checked against the system's trusted roots. No system proxy is used.
- The password is typed at each start and kept in memory only. (The finished app is to use the system's secure store.)

## 4. Connection

- After connecting: register (`f0 01`), then affiliate (`f0 08`) if groups were given.
- The socket does not block; the program pauses 10 ms when there is nothing to read.
- Ping every 15 s; the link is dead after 45 s with nothing received.
- Retries wait 2 s, doubling to 60 s; reset after a session of over a minute. Login rejection and refusals stop the program.
- On stop: deregister (`f0 00`) and close.

## 5. Messages

Two octets (class, type), then little-endian fields. Offsets are from the start of the message.

| Message | Layout used | Handling |
|---|---|---|
| Subscriber `f0` | ISSI at 2, time at 6, fraction at 14, groups from 18 | Sent; shown if received; a deregistration of our own ID raises a warning |
| Group transmit `f1 02` | call id 2 to 17, source 18, group 22, priority 26, access 27, service 28 | Starts a call; sent with the last three zero, 30 octets |
| Group idle, reject, release `f1 03/06/0a` | call id, cause 18 | Ends a call; group idle sent with cause 0 |
| Setup, connect request `f1 04/08` | source 18, destination 22, number 26 to 57, then priority 58, service, mode, duplex 61, method, communication, grant, permission, time-out, ownership, queued 68 | See individual calls. Set-up is sent as 103 octets (empty mnemonic) with all fields zero except method 1. Connect request is sent as 69 octets: source the calling station, destination ourselves, priority, duplex and method copied from the set-up. Number empty |
| Setup accept, alerting `f1 05/07` | nothing further | Accept then alerting sent when we are called (no alerting if the set-up's method is 0); either one received means the other end is ringing |
| Connect confirm `f1 09` | grant 18, permission 19 | Sent with grant 1, permission 0 |
| Transmit granted, idle `f1 0c/0d` | grant 18, permission 19 | Sent as 0, 0 to take the turn and 1, 0 to give it up |
| Short transfer `f1 0b` | source 18, destination 22 | Remembered for the text that follows |
| Voice `f2 00` | call id, bit length 18, data from 20 | Decoded; sent as 288 bits |
| Text `f2 01` | as above | Shown; report `f2 02` with status 0 sent back. See section 7a |
| Error `f3`, service `f4` | data from 2; service is NUL-ended JSON | Shown, except subscriber profiles `f4 02`, which go to the interface |
| Query subscribers `f4 01` | a JSON array of ISSIs, then NUL | Sent when the interface asks about stations (section 7a) |
| Anything else | | Shown as raw octets |

Sources: the [Brew specification](https://wiki.tetrapack.online/tetra/specifications/brew/) and [brew-server](https://github.com/ysamouhos/brew-server). Control characters in text from the network are replaced before display.

## 6. Voice

- A voice block is 36 octets: control octet, two 137-bit speech frames packed most significant bit first, 6 padding bits. 60 ms, 480 samples at 8 kHz.
- Control octet: top bit ignored; C1 to C5 follow (TS 100 392-3-6 clause 7.5). A frame that is stolen or marked bad is decoded as bad.
- One call is followed at a time. A new transmission on the same group replaces the current one. Another group is ignored while the current call has had voice in the last 3 s.
- That scanning can be turned off in the app (**Scan**, above the talkgroup list; on as installed): only the group chosen to transmit on is then played and recorded. All groups stay joined, so changing the choice or the switch applies at once, picks up a call already going on, and sends nothing. Individual calls and texts are not affected. Added because another station's reply could be lost when a different group spoke in the gap before it.
- A call ends on idle or release, on replacement, after 15 s without voice, on disconnect, or at ten minutes. Late voice for a recently announced call reopens it.
- The decoder is reset at the start of each call.
- Playback: resampled to the device rate; starts after 240 ms is queued (or the call ends); never more than 3 s behind.
- Recordings made by the command line program (the app's are in section 7c): `<date>-<time>-g<group>-<source>.wav` (16-bit mono, 8 kHz) and a `.blocks` file holding, per block, milliseconds since the call started (u32, little-endian) and the 36 octets. Default folder `Shackline-recordings` in the user folder.
- After each call the program reports audio length, arrival span, longest gap, delay before the end, control octets seen and unusable frames.

### Transmitting

- Only with `--talk`; Enter starts and stops. The microphone is open only while transmitting.
- Sends group transmit with a new random call identifier, one voice block per 60 ms (control octet and padding zero, as in traffic received from TetraX), then group idle. The last part block is padded with silence.
- Stops by itself at the time-out (default 60 s; in the app 30, 60, 90, 120 or 180 s can be chosen, and the engine accepts 5 to 180), or without sending more if the server ends our call or announces another station on the group.
- Will not start while another station has had voice on the group in the last 3 s. Speaker output is muted while transmitting.
- Closing the program sends group idle first. As with brew-server, the one live transmission showed no grant or acknowledgement from TetraX to the talker.
- Gaps in captured audio reported by the system are counted and shown after the transmission.

## 7. Individual calls

Only with `--calls` or `--call <ID>`. Otherwise a set-up request is shown and nothing is sent back.

| Typed, then Enter | Effect |
|---|---|
| `c <ID>` | Call a station |
| `d <ID>` | Call a station in full duplex |
| `a` | Answer |
| `h` | Hang up, give up, or reject |
| nothing | Half duplex: start or stop talking. Full duplex: mute or unmute |

| Step | We are calling | We are called |
|---|---|---|
| 1 | send set-up `04` | receive set-up addressed to our ID |
| 2 | receive accept `05` or alerting `07` | send accept `05`, then alerting `07` unless the method is 0; ring here either way |
| 3 | receive connect request `08` | on `a`, send connect request `08` |
| 4 | send connect confirm `09`: connected | receive confirm `09` (or the first turn or voice): connected |

- A turn: send `0c`, voice blocks under the call's identifier, then `0d`. Nothing is sent until the user presses Enter, including after answering.
- While the other side has the turn we may not talk. It ends on `0d`, or after 5 s without a grant or voice.
- A received `0c` is read by its grant octet: 3, the other side has the turn (we stop if talking); 1 or 2, our turn is refused (we stop); 0, the answer to our own request if we are talking, otherwise the other side taking the turn (as brew-server relays it).
- If voice shows that both started at once, the caller keeps the turn and the called station stops.
- Ringing lasts 60 s each way. After answering we wait 15 s for the confirmation. brew-server has no ringing time-out of its own.
- Reject `06` and release `0a` carry a cause. We send 1 hung up, 2 busy (a second caller), 11 rejected, 13 timed out.
- During a call, group transmissions are neither played nor recorded. One still running when the call ends is picked up again.
- Each turn heard is saved as `<date>-<time>-private-<ID>.wav`. The transmit time-out applies to each turn.
- Closing the program releases the turn and the call before deregistering.

What we send to take and give up the turn follows brew-server's parrot; TetraX accepted it. What a radio or Z3DMR sends is not known.

### Full duplex

- Started with `d <ID>` or `--call <ID> --duplex` (set-up with duplex 1, method 1), or by answering a full duplex set-up. If the answer to our call does not say duplex, the call runs as half duplex.
- As caller we confirm with grant 0, permission 0.
- From connection until release both sides send voice blocks under the call's identifier. No `0c` or `0d` is sent, and any received is ignored.
- The microphone opens at connection, never while ringing. Enter mutes: the microphone is closed and silence is sent. If a microphone cannot be opened, silence is sent.
- The speaker stays on while sending. There is **no echo cancellation**: use a headset.
- Playback keeps at most 600 ms waiting.
- We release (cause 13) if no voice block arrives for 30 s, or after 10 minutes. The transmit time-out does not apply.
- What the other side says is recorded as for other calls.
- The layout and behaviour follow TetraTerminal and brew-server. On 4 December the user reported that a full duplex call on TetraX carried audio both ways and worked better than half duplex. No output was captured, so the direction of the call and the message values are not recorded.

## 7a. Text messages

- Sending: short transfer `f1 0b` (call id, source 18, destination 22, 32 zero octets: 58 octets), then `f2 01` with the same call id.
- Data (SDS-TL): `82`, flags (`04` asks for a delivery report), message reference, coding (`01` Latin-1 where every character fits, else `1a` UCS-2), text. At most 160 characters, or 80 in UCS-2.
- To a talkgroup the destination is the group number and no report is asked for. FreeSTAR's [TetraX page](https://freestar.network/tetra) (read 4 December 2026) says short data can be sent to the stations affiliated to a group, and brew-server's `router.rs` does that. Not yet seen.
- A report from the other station is `82 10 <status> <reference>`: status below `20` is shown as delivered. A `f2 02` with status 0 under our call id is also taken as delivered.
- A text sent to our own ID that asks for a report gets one back automatically. Our own talkgroup texts sent back to us are ignored.
- Sources: the Brew specification, `brew-server` and TetraTerminal's code, read on 4 December 2026. The owner reports texts to a person tested on TetraX that day; texts to a talkgroup have not been tried, and no octets were captured.

Who is on (7 December 2026):
- Brew gives a terminal no way to ask who is on, and the server need not tell a terminal of others' registrations. It can only ask about given stations: "query subscribers" `f4 01` with a JSON array of ISSIs (`[2345678,3456789]`, then NUL). The specification's answer, "subscriber profiles" `f4 02`, is an object keyed by ISSI as a string, each with `call`, `text`, `active` (false when blocked) and, "when registered", `status` (shown as 1) and `date`. It gives no limits and no other values of `status`.
- Shackline counts a station as on when `status` is present and not 0 and `active` is not false. A callsign the server gives is cleaned and shown where the RadioID list has none. At most 50 stations are asked about at once.
- With the Station kind chosen and the To field empty, the message panel offers up to 8 recent stations (texted, heard, or called; not talkgroups, not our own ID), newest first, with a filled dot for on, an empty one for not on, and none where it is not known or the answer is over 3 minutes old. Tapping one puts its ID in the field. Where a typed callsign has several IDs, those offered are marked too.
- While the panel is open and connected, the app asks about the offered stations, each no more than once a minute. Nothing goes on air: it is a question to the server, like the ping.
- Tested only against stand-ins: whether TetraX answers, what it puts in `status`, and how it treats stations never seen are not known.

## 7b. Callsign list (RadioID)

Turns DMR IDs into callsigns and names. Automated tests use made-up lists from a stand-in web server and files; on 4 December the owner reported callsigns from the RadioID list tested in the app.

- Source: `https://radioid.net/static/user.csv`, one request, `User-Agent: Shackline/<version>`. The whole list is fetched and looked up locally, so no ID that is heard leaves the computer.
- Found in other software (4 December 2026): TetraTerminal fetches the same address, in the background, when its copy is over 7 days old; a community tool (lazywalker/radioid) uses `database.radioid.net/static/user.csv`; Pi-Star fetches its own mirror. RadioID's pages put a browser check in front of automated readers, and no terms for programs fetching the list were found.
- When: at program start if there is no copy or it is over 7 days old (setting "Update by itself", on unless turned off), or on **Update now**. Fallback: **Import file** takes a `user.csv` downloaded in a browser.
- Columns are found by name in the first line: `RADIO_ID`, `CALLSIGN` (required), `FIRST_NAME`, `LAST_NAME`, `CITY`, `STATE`, `COUNTRY`. A web page, or anything without those two names, is refused and the copy in use stays.
- Only https (plain http for this computer), certificates checked, at most 100 MB. The copy is `user.csv` beside the settings. It holds real people's details: never commit it.
- A made-up list of 300,000 rows (21 MB) was taken in in 1.2 s; a callsign search took 16 ms.
- Code: `core/src/directory.rs` (read, search, fetch), `engine/src/directory.rs` (copy on disk, background thread).

## 7b-2. Talkgroup list (FreeSTAR)

Names the talkgroups, and lets a talkgroup be found by name instead of typed by number. Released in 0.1.13; added after 0.1.12 at the owner's request (9 December 2026), pointing at the list's address.

- Source: `https://api.freestar.network/v1/talkgroup_ids.json` (from 0.1.14; 0.1.13 itself reads the older `freestar.network/downloads/talkgroup_ids.json`), one plain GET, `User-Agent: Shackline/<version>`, nothing about the user sent. Form: `{"results": [{"tgid": 91, "callsign": "Worldwide", "id": "91"}, ...]}`; the list calls the name "callsign". `tgid` may be a number or a string; numbers outside 1 to 16777215 and empty names are skipped; names are cleaned and cut to 48 characters; a web page or anything without `results` is refused and the copy in use stays; at most 4 MB.
- **Which list (9 December 2026, read by the assistant):** the JSON file (last modified 20 January 2026) holds 165 talkgroups. The page `freestar.network/resources/systemx-api.php`, which the owner first named, is an HTML table "generated by the System X API", live, with 417 talkgroups on the System X DMR network; the CSV beside the JSON (`talkgroup_ids.csv`) holds 1082, in Latin-1. The three differ (the JSON lacks, for example, the Utah groups the page has). The owner then named the JSON, which is what is used. Whether TetraX uses the System X numbering was not checked. **12 December 2026:** FreeSTAR (M0VUB, by e-mail through a user) pointed to `https://api.freestar.network/v1/talkgroup_ids.json` as the correct static file. Fetched that day: 417 talkgroups, last modified 5 December, same form with `country` and `mcc` added (ignored). Shackline now reads this one; up to 1000 are listed (the earlier 300 would have cut it short). Released in 0.1.14. The two files differ both ways: 73 numbers in the older one are not in the newer (among them 91, 100 FreeSTAR EVENTS and 325 FreeSTAR International), and 325 are new.
- When: at program start if there is no copy or it is over a day old (the same "Update by itself" switch as the callsign list), or on **Update talkgroups now** in Settings. The copy is `talkgroups.json` beside the settings.
- Use: **Join a talkgroup** (left menu, Add talkgroup) takes a number or part of a name and lists the matches (all of them while nothing is typed); tapping one fills in its number. A name that fits just one talkgroup is enough; one that fits several is not (the box asks to choose). The To field of a message to a talkgroup works the same way. The menu shows each joined talkgroup's name beside its number. With no list, a number can still be typed.
- Code: `engine/src/talkgroups.rs` (read, search, copy on disk, background thread; the https-only download is the callsign list's), `app/lib/stations.dart` (`GroupField`), `Session.groupName`, `findGroups`, `resolveGroup`.

## 7c. Recordings in the app

Modelled on the replay in the owner's NodeX app. The owner reports it tested on 4 December.

- What is received and what we send are saved as 16-bit mono 8 kHz WAV files in `Shackline-recordings` in the user folder, listed in `index.json` there. **Saving is on unless turned off** (Settings > Recordings). The earlier "Save calls" choice is ignored.
- Names: `YYYYMMDD-HHMMSS-g<group>-<source>.wav`, `...-private-<source>.wav`, `...-sent-g<group>.wav`, `...-sent-private-<ID>.wav`.
- Received audio is what the decoder produced. Our own is what the microphone gave, one clip per transmission or turn, at most 5 minutes; silence sent while muted in full duplex is left out. Clips under 300 ms are not kept.
- Limit: 25, 50 (default), 100 or 200. The oldest go first; lowering the limit asks before deleting.
- Combine: two or more, oldest first, 400 ms apart, at most 2 hours, optional name. The originals are kept; the result counts toward the limit.
- Only files named in the index are ever deleted or listed, so WAV files saved there before (and the command line program's) are left alone. A damaged index is set aside as `index.damaged.json`.
- Replay plays on the default output and transmits nothing. It stops on talking, an incoming call, leaving the page or disconnecting, and is refused while transmitting. Live audio that arrives during a replay is not muted.
- Screen: a replay button on the top bar (and on the login screen), with a dot while something received has not been replayed; "Last received" with one button; All / Received / Sent; per recording play, show the file, delete; select to combine or delete; **Clear** asks first.
- Code: `engine/src/library.rs`, `engine/src/replay.rs`, `app/lib/recordings.dart`. The files hold other people's voices: never commit them.

## 7d. Casting

Modelled on the casting in the owner's NodeX app, its zero-registration mode. NodeX's had not been tried on a real device when this was written.

- Received voice is also played on a Google Cast device (TV, Chromecast, speaker or group) on the local network, by way of Google's own Default Media Receiver (`CC1AD845`). Nothing is registered with Google, and nothing extra goes to the radio network.
- The device is found by mDNS (`_googlecast._tcp`), only when the cast list is opened or **Search again** is pressed, or is given by IP address. Only private and link-local IPv4 addresses are accepted.
- Control is CASTV2 over TLS to the device's port 8009. **Its certificate is self-made and is not checked** (the handshake signature is). The owner accepted this on 5 December. No password or ID goes over it.
- The audio is an endless 8 kHz WAV over plain HTTP from this computer, on a random port, under a random path, answering only the device's address, and only while casting. Others on the network could see it pass. Windows Firewall may ask on first use; without permission the device cannot fetch it, and the session ends with that explanation.
- The title card shows "Shackline" and the callsign, if one is set.
- Sound on this computer is off while the device plays, unless **Also play on this computer** is on. A full duplex call is heard here too.
- The device's player (not its volume) is muted while our microphone is open, and while **Sound off** is chosen. The device runs some seconds behind (not yet measured), so what it was about to say is lost then.
- Not cast: replays, the incoming call ring, the message alert, what we send.
- Casting carries on over a new login (talkgroup change) and ends on disconnecting, closing, a failed connection, another app taking the device, or 20 s without an answer from it.
- Code: `engine/src/cast/`, `app/lib/cast.dart`.

## 7e. Backup and restore

**Settings > Backup and restore.** A backup is a JSON file holding the settings (`settings.json`) and the version and time it was written. **No password is in it**: passwords are only ever in the secure store. Recordings, the callsign list and the codec are not in it either. It does hold the DMR ID, callsign and talkgroups.

- The folder is `Shackline-backups` in the user folder unless another is chosen, in the system's folder window (`engine/src/pick.rs`; Windows only so far).
- **Back up now** writes a new `Shackline-settings-<date>-<time>.json`; none is written over.
- **Back up by itself** keeps `Shackline-settings-automatic-<computer>.json` up to date each time settings are saved. It writes nothing before the first login. When it is turned on, or the folder changed, a different one already there is first copied to `…-previous-…`. A failure is shown in the section and logged.
- **Restore** lists the newest 8 backups in the folder, or takes another file, and says what will happen before doing it. It disconnects, copies the present settings to `…-before-restore-…`, and replaces them. This computer's backup folder and automatic choice stay. For the same DMR ID, whether the password is remembered stays too; for another ID the password saved for the old one is removed, as when logging in with another. If the backup keeps fewer recordings, the oldest are deleted, which the question says.
- A file is refused if it is not a backup, is over 64 KB, or comes from a later form of the file. Values out of range are dropped or held to range.
- Code: `engine/src/backup.rs`.

## 8. The codec and releases

Shackline holds none of ETSI's code, as source or compiled (since 4 December 2026). It is built on each user's computer and loaded while the program runs.

- Set-up (**Set up voice** in the app, `--setup-voice` on the command line): fetch `en_30039502v010303p0.zip` from etsi.org and, on Windows, `tcc-0.9.27-win64-bin.zip` (TinyCC, LGPL, 2017) from download.savannah.gnu.org; both must match SHA-256 values in `codec/src/setup.rs` (the compiler's site publishes none: it is that of the copy tested). Unpacked with Windows' `tar.exe`.
- The build works on copies: lower case file names, `Word32` changed from `long` to `int`, short global names (such as `round`) renamed so they cannot replace C library functions. The two variables both sides declare are defined once, and `codec/shim.c` keeps a value for each side and exports four functions.
- The library goes to `.shackline\codec\v1` in the user folder (`SHACKLINE_CODEC_HOME` moves it). It is kept only if a made-up signal through coder and decoder gives the expected checksum, which TinyCC and Visual Studio builds both produce. The rest of the work folder is deleted.
- TinyCC's build matched ETSI's own programs on all 465 reference frames, coder and decoder, twice with a reset between.
- Reference state is global: one encoder and one decoder per program, and their calls take turns under one lock.
- Until the codec is there the app will not connect, and says why.
- `SHACKLINE_CODEC_DOWNLOADS` names a folder holding the two archives, to set up without the network (still checked).
- Release: `tools/package-release.ps1` builds in `.shackline\release-build` and writes `.shackline\release\Shackline-<version>-windows-x64.zip`: the app, the engine, Flutter, the Visual C++ runtime, licences and a read-me. It stops unless every crate and `pubspec.yaml` carry the same version, starts each time from an empty Flutter build (the `build` folder and its `.dart_tool` cache cleared together), refuses to include codec, compiler, source or debug-symbol files (Flutter's own `data\app.so` excepted), and builds with the builder's folder names mapped away. The engine it packages has no test overrides (the `test-hooks` feature is off). It publishes nothing. Windows sees the program as unsigned (no code-signing certificate); the zip carries Shackline's own signature (section 8a).
- Not tried: another computer; antivirus software's view of a program that compiles code; user folder names outside the Windows code page; Linux and macOS (which would use the system's `cc`).
- **Do not pass the built codec on** until ETSI has confirmed the terms. An enquiry was sent to ETSI on 4 December 2026.

## 8a. Updating

- Shackline asks `https://api.github.com/repos/Russell-KV4S/shackline/releases/latest` when it starts and once a day, unless **Settings > Updates** turns that off. The request carries only the program's name and version; GitHub sees the computer's address, as with any download.
- A release counts if its tag is a later `vX.Y.Z` and it has `Shackline-X.Y.Z-windows-x64.zip` and `.zip.sig`.
- The `.sig` is an Ed25519 signature of the version and the zip's SHA-256, checked against the public key in `updater/src/lib.rs`. An unsigned or altered download, or one signed for another version, is not used.
- Nothing is downloaded until the user presses **Update**, and nothing restarts until **Restart to finish**, which is off while transmitting or in a call.
- Unpacked into `.shackline\update` in the user folder. On restart `shackline_update.exe` waits for the program to end, renames the old files aside, copies in the new ones (putting the old back if any fails), and starts Shackline. Files the release does not have are left. A failure is reported at the next start.
- A copy built from source has no `shackline_update.exe` beside it: it only says where the release is. So does 0.1.0, which has no updater at all: 0.1.1 must be fetched by hand once.
- **The signing key** is on the owner's computer only, in `.shackline\signing\release.key` in the user folder; `tools/package-release.ps1` signs with it. If it is lost, copies already out cannot be updated and must be replaced by hand. If it leaks, whoever also controls the GitHub releases could push a program to users. Never commit, copy or print it.
- Not tried: another computer; a folder the user may not write to (it is refused with a message before restarting); antivirus software's view of the swap.

## 9. Tests

| Command | What it shows |
|---|---|
| `cargo test` | Message parsing, text decoding, voice block layout, control bits, call handling, individual calls, transmission, typed commands, resampler, settings backups |
| `python -I tests\call_test.py <shackline.exe> <reference folder>` | 60 checks of individual calls, with the stand-in server as the other station |
| `cargo test -p shackline-codec -- --ignored identical` | Coder and decoder identical to ETSI's programs, run together and after reset (needs `SHACKLINE_TEST_PCM`, `_SER`, `_OUT`) |
| `python -I tests\talk_test.py <shackline.exe> <reference folder>` | 18 checks of push-to-talk against the stand-in server acting as parrot |
| `python -I tests\mock_server.py <shackline.exe>` | 28 checks: login, with and without an ESSID, reconnect, silence, text, certificate rejection |
| `python -I tests\voice_test.py <shackline.exe> <sdecoder.exe> <speech.ser>` | Recordings identical, sample for sample, to ETSI's unmodified decoder |
| `python -I tests\engine_test.py <shackline_engine.dll> <reference folder>` | 133 checks of the app's C interface against the stand-in server |
| `python -I tests\update_test.py <shackline_engine.dll> <shackline_sign.exe> <shackline_update.exe>` | 16 checks of updating, against a stand-in site with a test key and a made-up program folder |
| `python -I tests\cast_test.py <shackline_engine.dll> <reference folder>` | 29 checks of casting, against a stand-in Cast device and radio server |
| `python -I tests\setup_test.py <shackline_engine.dll> <folder with both archives>` | 7 checks of voice set-up, into a folder with a space and a non-English letter |
| `python -I tests\directory_test.py <shackline_engine.dll>` | 18 checks of the callsign list against a stand-in web server |
| `python -I tests\groups_test.py <shackline_engine.dll>` | 17 checks of the talkgroup list against a stand-in web server |
| `flutter test` (in `app`) | 69 checks of the screens against a stand-in engine, themes and their contrast among them; `test/native_test.dart` calls the real engine if `SHACKLINE_DATA_DIR` is set and the DLL is on the `PATH` |

All but `cargo test`, `flutter test` and the directory and set-up tests need the codec set up first. `update_test.py`, `cast_test.py`, `directory_test.py` and `groups_test.py` require an engine DLL built with `cargo build --features test-hooks -p shackline-engine` (test overrides are compiled out of release builds).

The voice test needs the reference programs and encoded speech made by `codec-test\test_codec.py`. Add `--play` for a one-second playback check. The stand-in server reflects our reading of the protocol, not TetraX itself.

## 10. Observed on TetraX, and open questions

- On 4 December, calls on group 91 arrived without any profile being created.
- On 4 December the server sent a deregistration for our ID one second after registering, with Z3DMR set up on the phone. Likely, not proven: the same ID in use twice.
- One transmission was replaced by another from the same station with no idle in between.
- With the stage 1 program, one call showed 49 voice blocks (2.9 s) over about 6 s, and another 16 blocks (about 1 s) over 4 s. Cause unknown; the new per-call report should show it.
- TetraX sends control octet `0x00` (as brew-server does, not the `0x80` of the specification). No unusable frames in 191 blocks.
- Live on a regional talkgroup, 4 December: audio arrived in real time; the end of call came about 0.1 s after the last block in three of four recordings.
- One call paused for more than 3 s and was split into two recordings; the wait is now 15 s. One 808 ms gap was also seen.
- Individual call to 9990 on 4 December: TetraX sent setup accept `05`, alerting `07` and connect request `08` within the same second. In the connect request the source was our ID and the destination 9990 (brew-server's parrot swaps them). We confirmed.
- Our turn: TetraX answered our `0c 00 00` with `0c 00 00`. After our `0d` it sent `0c 03 01`, 137 voice blocks over 8.33 s (longest gap 72 ms, control `00`, no unusable frames), then `0d 01 00`. We had sent 8.22 s. Our hang-up ended the call.
- Incoming calls from another station on 4 December: TetraX delivered them. We answered two with alerting then connect request (source ourselves, destination the caller); TetraX sent connect confirm `00 00` and transmit idle `00 00`, and 5 s later a release, cause 1. The user reports it dropped by itself on the other end, with no audio either way. Neither side had taken a turn.
- Changed afterwards: accept is sent before alerting, and the connect request keeps the caller as source (as TetraX did when answering our call, and as TetraTerminal does; brew-server's notes suggest the other order). `--trace` logs the octets of call control both ways.
- Second trial the same day with the changed answer and `--trace`. The other station's set-up had priority, duplex, method (0, direct), grant and the other option octets all zero, so we sent accept without alerting. In six calls the release (cause 1) came: 5 s after connect when nobody took a turn (four calls); 5 s after the end of the other station's turn; 5 s after the end of ours. So a half duplex call ends after about 5 s with nobody talking. Whether TetraX or the other app does this is not known, and the earlier drops were probably the same thing rather than a fault in the answer.
- In that trial the other station took the turn with `0c 00 00`, relayed to us, and we received 140 blocks (8.40 s, longest gap 145 ms, no unusable frames). We then sent a 5.22 s turn in another call; TetraX sent us no grant in reply, unlike the parrot call. The user reports that the other station heard it.
- Not seen: an outgoing call to another station.
- Parrot test on 4 December: 126 blocks (7.56 s) sent to group 9990 while affiliated to it. The reply came from source 9990 as soon as the transmission ended: 126 blocks over 7.66 s, longest gap 64 ms, control octet `00`, no unusable frames, ended by the server. The user reported it sounded good. The loudest sample sent was only 6% of full scale.
- In that test Windows reported one microphone buffer gap. Length and cause unknown.
- Does TetraPack's restriction on software without a radio affect a client of FreeSTAR?
- May ETSI's codec be distributed in a free app?
- What profile did the user's contact mean?
- Do radios and Z3DMR interoperate with our individual calls?

## 11. The app

### Engine interface

The Flutter interface calls the engine DLL through `tx_load`, `tx_start`, `tx_command`, `tx_poll`, `tx_stop`, `tx_forget`, `tx_prefer`, `tx_directory`, `tx_recordings`, `tx_voice`, `tx_update`, `tx_cast`, `tx_backup` and `tx_free`. Requests and replies are JSON. It asks for the state and new messages ten times a second. It uses no Flutter plugins.

- Commands: `press`, `release`, `talk` (mute in full duplex), `call`, `answer`, `hangup`, `group`, `text` (`ref`, `to`, `group`, `text`), `query` (`ids`: 1 to 50 stations, asks the server whether they are on), and `mute` (`on`), which works connected or not.
- `tx_poll` also returns `texts`: `received` (`from`, `to`, `group`, `text`), `sent`, `delivered`, `failed` (`ref`, `why`); and `presence`: the server's answers since the last poll, each `id`, `on`, `call` (or null).
- `tx_update`: `{"cmd": "status" | "check" | "auto" (on) | "download" | "restart"}` gives `version`, `busy` (`checking`, `downloading`), `problem`, `newer` (`version`, `page`), `checked`, `ready`, `installable`, `auto`. After `restart` succeeds the interface must end the program.
- `tx_cast`: `{"cmd": "status" | "search" | "start" (address, port, name) | "stop" | "here" (on)}` gives `searching`, `devices` (`name`, `model`, `address`, `port`), `state` (`off`, `connecting`, `casting`), `device`, `here`, `problem`.
- `tx_backup`: `{"cmd": "status" | "auto" (on) | "folder" (path; empty for the usual one) | "browse" (what: `folder` or `file`) | "now" | "look" (path) | "restore" (path)}` gives `folder`, `usual`, `auto`, `choosing`, `chosen` (`what`, `path`; told once), `problem`, `backups`; `now` adds `written`, `look` adds `found` (with `forgets`, `deletes`, `keeps`), `restore` adds `before` and closes any connection. `tx_load` gives `auto_backup` and `backup_folder`.
- `tx_voice`: `{"cmd": "status" | "setup"}` gives `ready`, `busy` (`compiler`, `source`, `building`, `checking`), `problem`, `folder`.
- `tx_start` takes `id`, `essid` (0 for none), `password`, `groups`, `talk` and `remember`; `tx_load` gives them back as saved.
- `tx_prefer` changes only what is given: `latch`, `callsign` (up to 12 letters, digits, `/` or `-`; stored in capitals, never sent), `hide_menu`, `messages`, `record`, `recordings` (the limit; applied at once), `theme` (a theme's name, or `system`; kept as empty for `system`), `timeout` (seconds, held to 5 to 180), `scan` (applied at once; `tx_load` gives it back as `no_scan`), `mic_volume` (percent, held to 0 to 300), `mic_rumble`, `mic_gate`, `mic_level` (booleans; all applied at once; see section 6), `volume` (percent, held to 0 to 200, applied at once to what is played on this computer; `tx_load` gives it as `volume`, absent for the usual 100).
- `tx_recordings`: `{"cmd": "list" | "status" | "play" (id) | "stop" | "delete" (ids) | "clear" | "combine" (ids, title) | "reveal" (id)}`. Replies give `revision`, `playing` (`id`, `at`, `of`) and `problem`; `list` adds `clips`, `on`, `most`, `folder`. `tx_poll` also gives `recordings`, the revision. Showing a file is only tried on Windows.
- `tx_directory` works the callsign list and the talkgroup list, connected or not: `{"cmd": "status" | "update" | "import" (path) | "auto" (on) | "lookup" (ids) | "find" (text) | "names" (ids) | "findgroup" (text) | "updategroups"}`. Status gives `count`, `updated`, `busy`, `problem`, `revision`, `auto`, and `groups` of the same (without `auto`); names and findgroup give `groups` of `id`, `name`; lookup and find give `stations` of `id`, `call`, `name`, `place`.

### Screens

- Look (chosen 4 December 2026): a light operator console, Segoe UI and Consolas, with Shackline's own mark (a roof over three bars) in the bar and as the program icon (`tools/make-icon.py`). The earlier icon was Flutter's default logo.
- Top bar: menu button, mark and name, callsign and DMR ID, connection state, replay button (section 7c), message button with a count of unread messages.
- Left menu (hideable; remembered): talkgroups, add, call a station; at its foot **TetraX dashboard** (opens `https://tetra.freestar.network` in the computer's browser), **Settings** and **Disconnect**. Below 820 pixels wide it opens over the screen. Leaving a talkgroup asks first, because it restarts the connection.
- Middle: a banner for who is speaking or the state of a call, "Last heard" with the engine's log behind a second tab, and the talk bar (dark when ready, red only on air). Every callsign box (login, Settings, the call box and the message To field) turns what is typed into capitals as it goes (a formatter; the keyboard hint alone does nothing on Windows). Clicking a station puts its ID in the call box; the speech-bubble button on a row starts a message to it.
- Right: message panel (hideable; remembered). Send to a station or talkgroup, reply, delivery state. It shares the width when the middle keeps at least 460 pixels, otherwise it covers the screen. Messages are kept only while the program runs.
- Settings screen: **Support Shackline** (first: a short description and Buy Me a Coffee's own button, which opens the author's page in the computer's browser; the image is theirs, not under the GPL), **Login** (ID, network, talkgroups, password, callsign, change login details, forget password), **Talk button** (a "Hold to talk" switch, with what on and off mean), **Backup and restore** (section 7e), **Recordings** (save on or off, how many to keep, space used, folder, open), **Callsigns** (list size and date, update, automatic updating, import), **About**. An incoming call closes it.
- On startup the app connects by itself when the ID is saved and the password is remembered; otherwise, or if the login is refused, it shows the login screen. Connecting transmits nothing.

- Where the list knows an ID, the callsign is shown in its place (receiving banner, call titles, last heard, messages, talk button), with name and ID beneath. Stations can be called or written to by callsign; where a callsign has several IDs the user picks one. With no callsign typed, the user's own is taken from the list.

### Behaviour

- One connection at a time. Individual calls are always allowed.
- Volume slider above the talk button (0 to 200%, steps of 5; 100% as installed): scales what is played on this computer, and above 100% is a gain with the result cut off at full scale. Recordings, what is sent and what is cast are not scaled. Asked for by another ham.
- Microphone processing (`engine/src/mic.rs`), applied to what the microphone gives, after it is brought to 8 kHz and before it is encoded. As installed the sound is passed through unchanged, bit for bit. The **TX slider** (0 to 300%, steps of 5, next to the RX slider above the talk button) is a gain. **Settings > Microphone** has three switches, all off: *Cut low rumble* (second order high-pass at 120 Hz), *Noise gate* (opens above about -38 dB of full scale, closes below about -43 dB, 60 ms of hold, quick to open and slower to close) and *Automatic gain control (AGC)* (a slow gain aiming at about -18 dB, between half and four times, not raised in silence). Then a soft limit at 0.8 of full scale whenever any of this is on. The order is gain, rumble, gate, levelling, limit. Tested on tones in unit tests only; **not tried with a real voice or on TetraX**, and the thresholds are guesses to be tuned from reports.
- **TX and RX lights** (`app/lib/radio_page.dart` `_SignalPanel`, `engine/src/meter.rs`), between the TX slider and the talk button. Asked for by another ham (16 December 2026). TX is lit exactly when the talk button is red; RX while a station is heard. Each has a bar for the loudest recent sample on a dB scale, 0 at 48 dB below full scale and 100 at full scale, falling back at 150 points a second; amber from 90 (about 5 dB below full scale). TX measures what is sent, after the TX slider and the microphone options; RX measures decoded audio as it arrives, before the RX slider and whether or not the sound is muted. `tx_poll` gives them as `tx_level` and `rx_level`, 0 when not transmitting (or muted in full duplex) and when nobody is heard. TetraX carries no radio signal strength, so this is audio level only. The app polls every 100 ms, so the bars move about ten times a second. **Not tried on TetraX.**
- Talk button and space bar (not while typing): held, or with "Hold to talk" off, pressed to start and again to stop. Neither answers a call. In full duplex a press mutes or unmutes. Losing the window's focus or opening the settings releases it. The transmit time-out applies (**Settings > Talk button > Time limit**, kept as `timeout`; a change takes effect from the next transmission). While transmitting, the talk button counts down the time left, filled in for the last 10 s; `tx_poll` gives it as `left`. Neither applies to a full duplex call. Whether TetraX allows a transmission as long as 180 s has not been tried. A latched press is let go if the engine ends the transmission, or has not begun it after ten polls (about 1 s).
- The button beside the talk bar (**Sound on** / **Sound off**, amber when off) mutes received voice at once. Recording carries on; replays, the incoming-call ring and the message alert are not muted. It lasts over new logins while the program runs and is not saved. It is not the microphone mute of a full duplex call.
- Colour themes (`app/lib/themes.dart`), chosen under **Settings > Appearance**. The default, Follow system, is Shackline's light or dark as the computer is set, and changes with it. Also Light, Dark, Solarized Light and Dark, Catppuccin Latte and Mocha, Dracula, Nord, Gruvbox and Tokyo Night, with shades moved where the originals are faint; `test/theme_test.dart` holds text to a contrast of 4.5. The window's own title bar goes by the computer's setting, not the theme.
- "Last heard" is built by the app from the polled state: at most 200 entries, kept until the program closes or the ID changes.
- Changing the set of talkgroups logs in again (leaving a group without that has not been checked against the protocol).
- The window opens where it was last, at the same size, maximized if it was (`app/windows/runner/window_place.cpp`, noted in `%APPDATA%\Shackline\window.txt` after each move or resize and on closing). If the screens have changed so that the title bar would be out of reach, or the window too big, it opens as it did the first time. Checked on 21 December by script on three screens, all at the same scaling; **mixed scaling and unplugging a screen not tried**.
- Settings are in `%APPDATA%\Shackline\settings.json`. The password is saved only on request, in Windows Credential Manager, and only after the server has accepted it. Settings and a password saved under the old name "TetraX" are carried over (settings checked; moving the password not tested).
- The app is built in `.shackline\app-build` in the user folder, outside the project. The codec is not in it (section 8).
- Until voice is set up, the login screen shows a **Set up voice first** panel and **Connect** is off.
- The server is now sent `shackline-terminal/<version>` as User-Agent. TetraX has only been seen with the old string.
- Not yet: Android, an installer, choice of audio devices, echo cancellation.
