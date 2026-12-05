# Shackline: project plan

Shackline is an independent multiplatform client that works with FreeSTAR TetraX.

Date: 4 December 2026. Status: stage 0 done apart from the licence question. Stage 1 ran against TetraX for 30 minutes; a real network drop is still untried. Stage 2 done on 4 December: live calls received, saved and reported clear; the fault that split a paused call is fixed. Stage 3 done on 4 December: a microphone transmission came back from the parrot and was reported to sound good. Stage 4 (individual calls, half duplex): a call to the parrot worked on TetraX on 4 December; incoming calls from another station connected and its speech was received; calls end after about 5 seconds with nobody talking. Our speech was heard there too. An outgoing call to another station is still untried. Stage 6 (app): a Windows app with a Flutter interface is built; on 4 December it connected to TetraX, and the parrot and a talkgroup QSO sounded good. Individual calls from the app are untried. The Android app is not started. Stage 5 (full duplex): a live call carried audio both ways with headset-only handling; echo cancellation remains. Details in [SHACKLINE-PROJECT-SPEC.md](SHACKLINE-PROJECT-SPEC.md).

## 1. Goal

A non-commercial amateur radio app that connects to FreeSTAR TetraX over the internet, with no TETRA radio, on Windows, Android, Linux, macOS and iOS. Windows comes first.

## 2. Scope

**First release:** log in as a terminal, ACELP voice, group calls (GSSI), individual calls (ISSI) in half and full duplex, parrot test.

**Later:** ESSID (the DMR ID with a two-digit suffix), if TetraX supports it (see section 6); text messages (SDS), location (LIP), priority and pre-emption, contact lookup, audio device options.

**Not planned:** radio (RF) operation, packet data, commercial use.

## 3. What we know

| Item | Detail | Source |
|---|---|---|
| Server | `tetra.freestar.network`, port 443, TLS | FreeSTAR, a TetraX contact |
| Login | 7-digit DMR ID as the ISSI (registered on RadioID.net) and the shared network password. No SSID suffix in terminal mode. One ID per terminal | FreeSTAR, a TetraX contact |
| Parrot | 9990 | FreeSTAR |
| Connection | `GET /brew/` with `User-Agent`, `X-Brew-Version: 1`, `X-Brew-Mode: Terminal`; HTTP Digest login; reply gives a `/brew/<uuid>` path for the WebSocket | Brew spec |
| Messages | Binary, 2-byte header (class, type), little-endian. Classes: `0xf0` subscriber, `0xf1` call control, `0xf2` voice and data, `0xf3` errors, `0xf4` services | Brew spec |
| Voice | TETRA ACELP, sent in 60 ms frames | A TetraX contact, Brew spec |
| Codec standard | ETSI EN 300 395-2 V1.3.3 (February 2025), with reference C code | ETSI |

Gaps: the spec marks the subscriber control section "TBD" and gives no keepalive or reconnect rules. The `brew-server` project (Apache-2.0) is the reference to check these against.

## 4. Design

```
Flutter interface (all five platforms)
            |  C interface, JSON text
Rust engine: connection thread, audio, recordings, settings
            |
Rust core: login, messages, calls, jitter buffer, SDS
       |                    |
TLS WebSocket       ACELP codec, audio in and out, echo cancellation
```

- Chosen 4 December 2026: the interface is Flutter, over the Rust core.
- The core stays in Rust. The user is content for the whole app to be Rust (4 December 2026). A .NET requirement mentioned that day was withdrawn: it belonged to another project.
- The core is a library with no interface code, so it can be tested from the command line.
- The codec sits behind one small boundary, so it can be replaced or shipped separately if its terms require.
- The password is typed in by the user and kept in the operating system's secure store. It is never written into source code or logs.
- TLS certificate checking stays on. If the server's certificate is not publicly trusted, we find out why and trust that specific certificate only.
- We write our own code from the specifications. Code under Apache-2.0 may be reused with its notices. TetraTerminal showed no licence, so it is not copied without the author's permission.

## 5. Stages

| # | Stage | Done when |
|---|---|---|
| 0 | Study the ETSI specifications; choose the codec | Frame format understood; codec and app licence decided |
| 1 | Windows command-line login | Logs in, stays connected 30 minutes, prints decoded messages including any incoming text, reconnects after a network drop |
| 2 | Group calls, receive | Joins a GSSI; a live call is clearly audible and saves to a WAV file |
| 3 | Group calls, transmit | Push-to-talk to the parrot (9990) plays back intelligibly |
| 4 | Individual calls, half duplex | Calls to and from another ISSI work, including ringing, answer and hang-up |
| 5 | Individual calls, full duplex | Both sides talk at once without disruptive echo |
| 6 | Windows and Android app | Settings, talkgroup list, dialler, talk button, caller display; installable builds |
| 7 | Linux | Same features, packaged |
| 8 | macOS and iOS | Same features; signed test builds |
| 9 | Text messages (SDS) | Sends and receives, with delivery reports. Built 4 December 2026; not yet seen against TetraX |

Stage 1 needs no codec. FreeSTAR's page says a first login may cause a personal password to be sent by text, so stage 1 must at least display incoming text.

### ETSI documents to study

| Document | For |
|---|---|
| [EN 300 395-2](https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p.pdf) | ACELP codec |
| EN 300 395-4 | Codec conformance tests |
| TS 100 392-3-6 | Speech frame format used by Brew |
| EN 300 392-2 | Call procedures and field values |

### Codec choices

The full study is in [SHACKLINE-CODEC-STUDY.md](SHACKLINE-CODEC-STUDY.md). It recommends developing with the ETSI reference code fetched from ETSI at build time, and asking ETSI before sharing any build. The code has been built and tested on Windows; it needs the fixes described there for full duplex and for other 64-bit platforms.

| Option | For | Against |
|---|---|---|
| ETSI reference C code | The standard implementation | Distribution and patent terms not yet checked |
| [OpenACELP](https://github.com/sp5wwp/OpenACELP) | States it contains no ETSI code; has encoder and decoder | GPL-3.0-or-later, so the app would have to be GPL-compatible, which is likely to be a problem for the iOS App Store. Encoder is not claimed to match ETSI's bit for bit. Patents not addressed |

## 6. Questions

**Answered by a TetraX contact:** connect to `tetra.freestar.network` port 443 with TLS, as a terminal, using the 7-digit DMR ID. The client should speak ACELP and offer group calls and individual calls in half and full duplex. SDS can come later.

**Still open:**

- **ESSID:** wanted eventually (4 December 2026), if it works. The user reports it did not seem to work for private messages (which program, and whether calls or texts, not recorded). The contact said no suffix in terminal mode. A TETRA ISSI is 24 bits (largest 16777215), so a 9-digit ID with suffix cannot be one, although Brew's ID fields are 32 bits. Our programs accept only a 7-digit login and call numbers up to 16777215. The user's view, from DMR (4 December): the suffix only tells devices apart on the network, so the same ID can be on a phone and a PC, while calls use the 7-digit ID. Checked the same day: FreeSTAR's page uses a suffix for base station logins and the 7-digit ID for terminals; the Brew specification says nothing about suffixes; `brew-server` (not necessarily what TetraX runs) refuses logins over 7 digits, and when an ID registers on a second connection the newer one takes over its calls. To ask the contact: can one DMR ID be on two terminals at once, and if so how, and which one rings? **5 December:** on another user's request an optional suffix was added, used in the login name only (specification, section 3); not tried on TetraX.

1. **TetraPack:** their Brew spec calls software without a radio module unsupported, bars commercial use, and requires authorisation to interconnect amateur networks. Does any of this apply to a client that connects only to FreeSTAR?
2. **ETSI codec:** may the reference code be distributed in a free app? Are there patent or app store conditions?
3. **App licence:** are you happy to publish the app as open source (needed if OpenACELP is used)?
4. **TetraTerminal author:** would they license the code or accept help adding desktop versions?

## 7. Risks

| Risk | Effect | Response |
|---|---|---|
| Codec terms forbid distribution | Cannot publish a voice app as designed | Settle before stage 6; keep codec separable |
| Server differs from the spec | Login or calls fail | Test early (stage 1); compare with `brew-server` |
| Protocol changes | App stops working | Keep message handling in one module; log unknown messages |
| Faulty transmit disturbs other users | Complaints or a blocked ID | Test on the parrot first; transmit time-out timer |
| Echo in full duplex | Calls unpleasant or unusable | Add echo cancellation; test with a headset first |
| Mobile systems stop background apps | Missed calls on phones | Design for this in stages 6 and 8 |

## 8. What is needed

- A valid amateur licence and a DMR ID.
- On the PC: Rust, Git, Visual Studio Professional 2026 with the C++ workload, the Android SDK.
- For macOS and iOS: a Mac or cloud build service, and a paid Apple developer account for distribution.

## 9. Sources

- FreeSTAR TETRA: https://freestar.network/tetra/
- Brew specification: https://wiki.tetrapack.online/tetra/specifications/brew/
- ETSI EN 300 395-2: https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p.pdf
- OpenACELP: https://github.com/sp5wwp/OpenACELP
- brew-server: https://github.com/ysamouhos/brew-server
- TetraTerminal: https://github.com/sebastianmadl/TetraTerminal
- TETRALink: https://hamlink.app/tetralink/
- Z3DMR: https://z3dmr.com/
