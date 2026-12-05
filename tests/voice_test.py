"""Sends encoded speech through the stand-in server and compares the recordings,
sample for sample, with ETSI's own unmodified decoder program.

usage: python -I voice_test.py <shackline.exe> <sdecoder.exe> <encoded speech .ser> [--play]
The .ser file is the reference encoder's output (138 words per frame).
"""
import array, glob, importlib.util, os, struct, subprocess, sys, tempfile, time, wave

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mock_server", os.path.join(HERE, "mock_server.py"))
mock = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mock)

exe, sdecoder, speech = sys.argv[1:4]
ser = array.array("h", open(speech, "rb").read())
frames = [list(ser[i + 1:i + 138]) for i in range(0, len(ser), 138)]


def block(a, b, control):
    bits = [(control >> (7 - i)) & 1 for i in range(8)] + a + b + [1] * 6
    return bytes(sum(bits[i + j] << (7 - j) for j in range(8)) for i in range(0, 288, 8))


def reference(chosen, bad, folder):
    data = array.array("h")
    for n, f in enumerate(chosen):
        data.append(1 if n in bad else 0)
        data.extend(f)
    path = os.path.join(folder, "ref.ser")
    open(path, "wb").write(data.tobytes())
    subprocess.run([sdecoder, path, path + ".pcm"], check=True, stdout=subprocess.DEVNULL)
    return open(path + ".pcm", "rb").read()


# name: (source, speech frames, control octet by block number)
SHORT = "--play" in sys.argv
if SHORT:
    CALLS = [(1000001, frames[:34], lambda n: 0x80)]
else:
    CALLS = [(1000001, frames[:200], lambda n: 0x80),
             (1000002, frames[:200], lambda n: 0x00),                          # same speech: decoder must restart
             (1000003, frames[200:264], lambda n: 0x90 if n % 7 == 3 else 0x80),  # some first halves stolen
             (1000004, frames[264:300], lambda n: 0x80)]                       # replaces 3, then just stops


def talk(c, number):
    c.settimeout(90)
    for _ in range(2):
        mock.read_frame(c)  # register, affiliate
    time.sleep(0.5)
    for i, (source, chosen, control) in enumerate(CALLS):
        call = bytes([i + 1]) * 16
        mock.send_frame(c, 2, bytes([0xF1, 2]) + call + struct.pack("<IIBBH", source, 91, 0, 0, 0))
        for n in range(len(chosen) // 2):
            mock.send_frame(c, 2, bytes([0xF2, 0]) + call + struct.pack("<H", 288) + block(chosen[2 * n], chosen[2 * n + 1], control(n)))
            time.sleep(0.06 if SHORT else 0.02)
        if i < 2:
            mock.send_frame(c, 2, bytes([0xF1, 3]) + call + bytes([0]))
    while True:
        op, data = mock.read_frame(c)
        if op == 9:
            mock.send_frame(c, 10, data)
        if op == 8:
            return mock.send_frame(c, 8, data)


mock.websocket = talk
port = mock.serve()
with tempfile.TemporaryDirectory() as folder:
    saved = os.path.join(folder, "saved")
    args = ["--group", "91", "--minutes", "1", "--save", saved] + ([] if SHORT else ["--no-play"])
    r = mock.client(exe, f"http://127.0.0.1:{port}", mock.PASSWORD, *args)
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    print(r.stdout, r.stderr)
    mock.check("exit code 0", r.returncode == 0)
    for source, chosen, control in CALLS:
        files = glob.glob(os.path.join(saved, f"*-g91-{source}.wav"))
        if len(files) != 1:
            mock.check(f"one recording for {source}", False)
            continue
        with wave.open(files[0], "rb") as w:
            fmt = (w.getframerate(), w.getnchannels(), w.getsampwidth())
            audio = w.readframes(w.getnframes())
        usable = chosen[: len(chosen) // 2 * 2]
        bad = {2 * n for n in range(len(usable) // 2) if control(n) == 0x90}
        mock.check(f"{source}: 8 kHz mono, {len(audio) // 2} samples identical to ETSI's decoder",
                   fmt == (8000, 1, 2) and audio == reference(usable, bad, folder))
        records = open(files[0][:-4] + ".blocks", "rb").read()
        mock.check(f"{source}: raw blocks kept", len(records) == 40 * (len(usable) // 2))
    if SHORT:
        mock.check("audio reached the output device", "played 1." in r.stdout)
    else:
        mock.check("replaced call reported", "replaced by a new transmission" in r.stdout)
        mock.check("call that just stops is closed", "no voice for 15 s" in r.stdout)
print(f"\n{sum(mock.checks)} of {len(mock.checks)} checks passed")
sys.exit(0 if all(mock.checks) else 1)
