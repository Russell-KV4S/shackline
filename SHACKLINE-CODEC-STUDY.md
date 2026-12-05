# TETRA voice codec study

Date: 3 December 2026. A desk study, followed by a build and test of ETSI's reference code on Windows (section 8). This is not legal advice.

## 1. Summary

- Voice is TETRA ACELP: 8 kHz audio, 137 bits per 30 ms, 4567 bit/s.
- Brew carries two speech frames (60 ms) in a 36-octet block.
- We need only the **speech** coder and decoder. The radio channel coding in the standard is for the air interface and is not part of the Brew voice block.
- The processing load is tiny for any PC or phone.
- The reference code builds and runs on 64-bit Windows unmodified. It needs a one-line change for 64-bit Linux, macOS and phones, and care in full duplex.
- The main uncertainty is **permission to distribute**, not the technology.

## 2. How the codec works (EN 300 395-2, clause 4)

| Property | Value |
|---|---|
| Audio | 16-bit signed linear PCM, 8 kHz, mono |
| Speech frame | 30 ms = 240 samples |
| Sub-frames | 4 of 60 samples (7.5 ms) |
| Method | Algebraic code-excited linear prediction (ACELP) |
| Spectral envelope | 10th-order linear prediction, sent as three codebook indices |
| Excitation | Pitch (adaptive codebook) plus a 4-pulse algebraic codebook |
| Output | 137 bits per frame |
| Algorithmic delay | 35 ms (30 ms frame and 5 ms look-ahead) |
| Reference load | Speech encoder about 9.6 MOPS, speech decoder about 1.0 MOPS |

### Bit allocation (Table 3, page 24)

| Part | Bits |
|---|---|
| Spectrum: three indices | 8 + 9 + 9 = 26 (B1 to B26) |
| Sub-frame 1: pitch 8, pulses 14, sign 1, shift 1, gains 6 | 30 (B27 to B56) |
| Sub-frames 2 to 4: pitch 5, pulses 14, sign 1, shift 1, gains 6 | 27 each (B57 to B137) |
| Total | 137 |

The printed table is inconsistent in sub-frame 3: the bit ranges for pulse 2 (B95 to B99) and pulse 1 (B100 to B102) do not match their stated widths of 3 and 5. Follow the C code there.

### Bad or lost frames (clause 4.2.3.2)

The decoder takes a bad frame indicator. When it is set, the decoder reuses the last good spectrum, pitch period and pulse indices, and lowers the gain energies by 1.5 dB. Our jitter buffer should set it for missing frames, and mute after a long gap.

## 3. Reference C code (clause 8, Annex E)

The standard says the C code is attached to it and is an integral part of it: fixed point and bit exact. Annex E names the archive `en_30039502v010302a0.zip`.

| Purpose | Files |
|---|---|
| Encoder program | `scoder.c`, `scod_tet.c` |
| Decoder program | `sdecoder.c`, `sdec_tet.c` |
| Shared routines | `sub_sc_d.c`, `sub_dsp.c` |
| Maths and basic operators | `fbas_tet.c`, `fexp_tet.c`, `fmat.c`, `tetra_op.c` |
| Tables | `source.h` and `.tab` files |

In the reference file format each speech frame is 138 16-bit words: a bad frame indicator followed by 137 words holding one bit each. We need a small adapter between that and the packed Brew bytes.

The downloaded V1.3.3 archive differs from that description: the speech and channel code is in a `C-CODE` folder (file names in capitals, `FMAT_TET.C` rather than `fmat.c`), alongside `AMR-Code` and `C-WORD` folders. We used only `C-CODE`. The source files showed no licence notice in a keyword search.

Two things found in the code (tests in section 8):

- **Shared state.** The encoder and decoder each declare `last_ener_cod` and `last_ener_pit`. Linked into one program they become the same variables and corrupt each other. Keeping a copy for each side and swapping them around every frame fixes it without editing ETSI's files. The two sides must then run on one thread, or under one lock. All other state is also global, so one program can run only one encoder and one decoder.
- **Integer width.** `Word32` is declared as `long`, which is 32 bits on Windows but 64 bits on 64-bit Linux, macOS, Android and iOS. Declaring it as `int` gives identical output on Windows. The build must make that change for those platforms.

## 4. Voice in Brew

Brew message class `0xf2`, type 0: a 16-byte call identifier, a 16-bit length in bits (little-endian), then the speech block.

| Octets (from 0) | Content |
|---|---|
| 0 | Control octet: top bit, then C1 to C5, then two zero bits |
| 1 to 17, and bit 7 of 18 | First 30 ms frame, 137 bits |
| Bits 6 to 0 of 18, 19 to 34, bits 7 and 6 of 35 | Second 30 ms frame, 137 bits |
| Rest of 35 | Padding |

So one block is 60 ms: 480 samples (960 bytes of PCM). The length field in `brew-server` is 288 bits.

**The sources disagree:**

| Item | Brew specification | `brew-server` code |
|---|---|---|
| Control octet for normal speech | `0x80` | `0x00` |
| Padding bits in octet 35 | ones (`0x3f`) | zeros |

Plan: when receiving, ignore the top bit and padding; when sending, follow the specification and confirm on the parrot. `brew-server` packs the 137 bits in order, most significant bit first, with no reordering. Confirm this against live audio.

### Control bits (TS 100 392-3-6, clause 7.5)

C1 to C3 say whether either half has been "stolen" for signalling:

| C1 C2 C3 | First frame | Second frame |
|---|---|---|
| 000 | speech | speech |
| 001 | C stolen | speech |
| 010 | U stolen | speech |
| 011 | C stolen | C stolen |
| 100 | C stolen | U stolen |
| 101 | U stolen | C stolen |
| 110 | U stolen | U stolen |
| 111 | maintenance block | |

C4 marks the first frame as bad and C5 the second. A stolen or bad frame goes to error concealment.

The ETSI document defines a longer 8 kbit/s line format with synchronisation bits. Brew uses its own compact block and borrows the control bits.

## 5. Copyright and patents

### Copyright

- The standard carries an ETSI copyright notice: no reproduction without written permission. The software is provided without warranty, including of non-infringement.
- The [ETSI IPR Policy](https://www.etsi.org/images/files/IPR/etsi-ipr-policy.pdf) (the copy read is from the ETSI Directives of December 2022) has a software clause:
  - 9.2: using the included software is not required in order to conform.
  - 9.2.1: contributing members license it to implementers for **evaluation and conformance checking**.
  - 9.2.2: that licence **also extends to using the software in any compliant implementation**, unless the contributing member instead undertook at the time to license it on fair, reasonable and non-discriminatory terms.
  - 9.2.4: **no patent licence** is implied.
- Not established: whether clause 9.2 applies to this codec's code, which dates from the 1990s, and whether any contributor chose the fair-terms route. ETSI could answer both.
- Community practice is cautious. The [sq5bpf installer](https://github.com/sq5bpf/install-tetra-codec) downloads the code from ETSI and its author warns that redistributing source or binaries is probably inappropriate.

### Patents

Second-hand, from the [mbelib-neo pull request](https://github.com/arancormonk/mbelib-neo/pull/129), which cites ETSI IPR database exports of October 2026:

- Two declarations bear on the codec: ISLD-200101-005 (Motorola) and ISLD-190001-073 (Thomson-CSF, covering the algebraic codebook family).
- Its author says the family members checked are past their expected expiry.

I have not checked the ETSI database or any patent register myself.

## 6. Implementation options

| Option | Encoder | Decoder | Licence position | Notes |
|---|---|---|---|---|
| ETSI reference code, fetched from ETSI when building | yes | yes | ETSI terms, see section 5 | Bit exact by definition |
| Copy inside [brew-server](https://github.com/ysamouhos/brew-server) | not checked | not checked | Its folder shows no licence or origin beyond naming EN 300 395-2 V1.3.1. The repository's Apache-2.0 label does not show ETSI's rights were granted | Avoid as a source |
| [OpenACELP](https://github.com/sp5wwp/OpenACELP) | yes | yes | GPL-3.0-or-later; copies the numeric tables from the standard | Author reports the decoder matches in nearly all random tests; encoder is its own design, not bit exact |
| [mbelib-neo](https://github.com/arancormonk/mbelib-neo/pull/129) | no | yes | GPL; tables carried separately with no known licence | Author reports passing the ETSI decoder test. Cannot transmit |

## 7. Recommendation

1. **Develop and test with the ETSI reference code**, downloaded from ETSI at build time. Keep it out of any repository and do not share builds.
2. Put it behind a small interface (`encode(240 samples) -> 137 bits`, `decode(137 bits, bad) -> 240 samples`) so it can be swapped.
3. **Before sharing any build, write to ETSI.**
4. Keep OpenACELP as the fallback if you accept GPL. For iPhone, GPL is likely to be a problem for the App Store.

Draft enquiry to ETSI:

> I am a radio amateur writing a free, non-commercial application that implements the TETRA speech codec of EN 300 395-2. Does clause 9.2.2 of the ETSI IPR Policy license me to include the C code attached to that standard in the application and distribute it, as source or compiled? Did any contributor to that code choose the alternative in clause 9.2.2(ii)? Are there any patent declarations on the codec that are still in force?

## 8. Build and test results

Source: https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p0.zip (829,857 bytes, SHA-256 `06fa7611fc92d46a2c0fb173aa3e007dc80a0c3f03b94eb8ed181c9b7e5f3034`). The archive and extracted code are in a temporary folder outside this project, so they may need downloading again. Compiled with Visual Studio 2026, x64, `/O2`; the encoder build gave four warnings and no errors.

Test input: 13.9 s of computer-generated English speech (465 frames).

| Test | Result |
|---|---|
| Encoder and decoder programs | Both run. Decoder output is identical to the encoder's own local synthesis |
| Speed | Encoded in 0.44 s and decoded in 0.22 s, including program start-up |
| Packing into 36-octet Brew blocks and back | All bits preserved. This checks our packing against our own reading of the layout, not against the server |
| 5 % of frames flagged bad | Decoder completes all frames |
| One second of frames flagged bad | Output falls almost to silence |
| Encoder and decoder in one program, as built | Both give wrong output |
| The same, swapping the two shared variables | Both match the separate programs exactly |
| `Word32` declared as `int` | Output identical |
| `Word32` declared 64 bits wide (as `long` is on 64-bit Linux and macOS) | Encoder looped for over six minutes until stopped; decoder crashed |

The 64-bit case was imitated on Windows with `long long`. Nothing has been run on Linux, macOS, ARM or a phone.

Samples to listen to (kept on the development PC, not in the repository): `1-original.wav`, `2-through-codec.wav`, `3-with-5-percent-loss.wav` in [codec-test](codec-test). That folder holds our test script and duplex harness, which contain no ETSI code and expect the temporary folder layout.

Still to prove:

1. Run the conformance test of EN 300 395-4 (not yet read; its test data has not been downloaded).
2. Receive live audio from TetraX.
3. Send to the parrot (9990) and listen to what returns.

**In the application (4 December 2026):** the decoder is built into the program from a copy of the source kept outside the project, with `Word32` as `int` and short global names renamed. Its recordings of speech sent through a stand-in server are identical, sample for sample, to ETSI's unmodified decoder. The encoder is now built in too; with both sides running together, and again after a reset, it matches ETSI's programs bit for bit. Against TetraX on 4 December, live calls were received and a microphone transmission to the parrot returned sounding good. The conformance test of EN 300 395-4 has still not been run.

**Releases (4 December 2026):** the codec is no longer built into Shackline. Each user's computer fetches it from ETSI and builds it with TinyCC (specification, section 8), so a download of Shackline holds none of ETSI's code. This is how the community installer in section 5 works too. It does not settle ETSI's terms for the user's own use, and the patent position is as above. The enquiry above, expanded, was sent to ETSI the same day.

## 9. Not covered

- EN 300 395-4 (conformance testing): located on ETSI's site, not read.
- EN 300 395-1 and -3: not read.
- The AMR codec (optional in the standard, clauses 9 to 12): not needed for ACELP.
- Call set-up and duplex fields: a protocol question. The Brew specification has a `duplex` field in circuit calls but gives no values; `brew-server` treats non-zero as duplex.
- A full review of the reference source. Only the main programs, headers and global state were examined. The `C-WORD` documents and AMR code were not read.

## 10. Sources

- EN 300 395-2 V1.3.3: https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p.pdf
- TS 100 392-3-6 V1.1.1: https://www.etsi.org/deliver/etsi_ts/100300_100399/1003920306/01.01.01_60/ts_1003920306v010101p.pdf
- EN 300 395-4 directory: https://www.etsi.org/deliver/etsi_en/300300_300399/30039504/
- ETSI IPR Policy: https://www.etsi.org/images/files/IPR/etsi-ipr-policy.pdf
- Brew specification: https://wiki.tetrapack.online/tetra/specifications/brew/
- brew-server: https://github.com/ysamouhos/brew-server
- OpenACELP: https://github.com/sp5wwp/OpenACELP
- mbelib-neo pull request: https://github.com/arancormonk/mbelib-neo/pull/129
- sq5bpf installer: https://github.com/sq5bpf/install-tetra-codec
