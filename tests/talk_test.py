"""Push-to-talk against the stand-in server, which also plays parrot.

What the program sends must be identical to ETSI's unmodified encoder, and what
comes back must decode identically to ETSI's unmodified decoder.
usage: python -I talk_test.py <shackline.exe> <folder with in.pcm, ref.ser, dec\\sdecoder.exe>
"""
import array, glob, importlib.util, os, queue, struct, subprocess, sys, tempfile, threading, time, wave

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mock_server", os.path.join(HERE, "mock_server.py"))
mock = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mock)

exe, reference = sys.argv[1], sys.argv[2]
FRAMES = 464
pcm = open(os.path.join(reference, "in.pcm"), "rb").read()[: FRAMES * 480]
ser = array.array("h", open(os.path.join(reference, "ref.ser"), "rb").read())


def block(n):
    bits = [0] * 8 + list(ser[2 * n * 138 + 1:(2 * n + 1) * 138]) + list(ser[(2 * n + 1) * 138 + 1:(2 * n + 2) * 138]) + [0] * 6
    return bytes(sum(bits[i + j] << (7 - j) for j in range(8)) for i in range(0, 288, 8))


EXPECTED = [block(n) for n in range(FRAMES // 2)]
received = queue.Queue()  # (time, message) from the program
link = []


def serve_client(c, number):
    c.settimeout(100)
    link.append(c)
    while True:
        op, data = mock.read_frame(c)
        if op == 9:
            mock.send_frame(c, 10, data)
        elif op == 2:
            received.put((time.time(), data))
        elif op == 8:
            return mock.send_frame(c, 8, data)


def send(message):
    mock.send_frame(link[-1], 2, message)


def group_tx(call, source, group):
    send(bytes([0xF1, 2]) + call + struct.pack("<IIBBH", source, group, 0, 0, 0))


def voice(call, data):
    send(bytes([0xF2, 0]) + call + struct.pack("<H", 288) + data)


def next_message(timeout=20):
    return received.get(timeout=timeout)


def over(stop_after=None, press=None, interrupt_after=None):
    """Collects one transmission: (header, call, voice messages, idle or None, seconds)."""
    started, head = next_message()
    call, blocks = head[2:18], []
    while True:
        try:
            when, m = next_message(timeout=1.5)
        except queue.Empty:
            return head, call, blocks, None, 0
        if m[0] == 0xF2:
            blocks.append(m)
            if stop_after == len(blocks):
                press()
            if interrupt_after == len(blocks):
                group_tx(bytes([9]) * 16, 7000009, 9990)
        else:
            return head, call, blocks, m, when - started


def well_formed(head, call, blocks):
    return (len(head) == 30 and head[:2] == b"\xf1\x02" and head[18:] == struct.pack("<II", int(mock.ISSI), 9990) + bytes(4)
            and all(len(m) == 56 and m[:2] == b"\xf2\x00" and m[2:18] == call and m[18:20] == struct.pack("<H", 288) for m in blocks))


def start(url, folder, *extra):
    path = os.path.join(folder, "say.wav")
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(pcm)
    p = subprocess.Popen([exe, "--id", mock.ISSI, "--server", url, "--password-stdin", "--talk", "9990", "--send", path,
                          "--no-play", "--save", os.path.join(folder, "saved"), *extra],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
    lines = []
    threading.Thread(target=lambda: lines.extend(iter(p.stdout.readline, "")), daemon=True).start()
    p.stdin.write(mock.PASSWORD + "\n"); p.stdin.flush()

    def press():
        p.stdin.write("\n"); p.stdin.flush()

    def wait_for(text, timeout=30):
        until = time.time() + timeout
        while time.time() < until:
            if any(text in l for l in lines):
                return True
            time.sleep(0.05)
        return False

    return p, lines, press, wait_for


mock.websocket = serve_client
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
url = f"http://127.0.0.1:{mock.serve()}"
check = mock.check

with tempfile.TemporaryDirectory() as folder:
    p, lines, press, wait_for = start(url, folder, "--minutes", "1")
    opened = time.time()
    check("offers push-to-talk", wait_for("press Enter to talk on group 9990"))
    first, second = next_message()[1], next_message()[1]
    check("joins the talk group", first[:2] == b"\xf0\x01" and second[:2] == b"\xf0\x08" and second[18:] == struct.pack("<I", 9990))
    time.sleep(1)
    check("sends nothing until asked", received.empty())

    press()
    head, call, blocks, idle, took = over()
    check("transmission messages are well formed", well_formed(head, call, blocks))
    check(f"all {len(EXPECTED)} voice blocks identical to ETSI's encoder", [m[20:] for m in blocks] == EXPECTED)
    check("ends with group idle", idle == b"\xf1\x03" + call + b"\x00")
    check(f"paced like speech ({took:.2f} s for {FRAMES * 0.03:.2f} s)", abs(took - FRAMES * 0.03) < 0.7)

    echo = bytes([3]) * 16
    group_tx(echo, 9990, 9990)
    for m in blocks:
        voice(echo, m[20:])
        time.sleep(0.005)
    send(b"\xf1\x03" + echo + b"\x00")
    check("receives the parrot's reply", wait_for("9990 finished (ended by server)"))
    files = glob.glob(os.path.join(folder, "saved", "*-g9990-9990.wav"))
    ser_path = os.path.join(folder, "back.ser")
    open(ser_path, "wb").write(ser[: FRAMES * 138].tobytes())
    subprocess.run([os.path.join(reference, "dec", "sdecoder.exe"), ser_path, ser_path + ".pcm"], check=True, stdout=subprocess.DEVNULL)
    same = bool(files) and wave.open(files[0], "rb").readframes(10**7) == open(ser_path + ".pcm", "rb").read()
    check("reply decodes identically to ETSI's decoder", same)

    press()
    head, call, blocks, idle, _ = over(stop_after=20, press=press)
    check(f"Enter stops early ({len(blocks)} blocks)", 20 <= len(blocks) <= 25 and idle == b"\xf1\x03" + call + b"\x00")
    check("second transmission starts afresh", [m[20:] for m in blocks[:20]] == EXPECTED[:20])

    press()
    head, call, blocks, idle, _ = over(interrupt_after=10)
    check(f"stops when the server gives the channel away ({len(blocks)} blocks)", len(blocks) <= 14 and idle is None)
    check("says why", wait_for("the server gave the channel away"))

    other = bytes([9]) * 16
    voice(other, EXPECTED[0])
    time.sleep(0.5)
    press()
    check("will not talk over another station", wait_for("group 9990 is busy"))
    time.sleep(1)
    check("and sends nothing then", received.empty())
    send(b"\xf1\x03" + other + b"\x00")

    time.sleep(max(0, 55 - (time.time() - opened)))
    press()
    head, call, blocks, idle, _ = over()
    after = next_message()[1]
    check("closing while talking sends group idle, then deregisters", idle == b"\xf1\x03" + call + b"\x00" and after[:2] == b"\xf0\x00")
    p.wait(timeout=30)
    check("exit code 0", p.returncode == 0)
    print("".join(lines))

    while not received.empty():
        received.get()
    p, lines, press, wait_for = start(url, folder, "--limit", "5")
    wait_for("press Enter to talk")
    next_message(), next_message()
    press()
    head, call, blocks, idle, took = over()
    check(f"time-out timer stops transmission ({len(blocks)} blocks, {took:.1f} s)",
          len(blocks) == 5000 // 60 and idle == b"\xf1\x03" + call + b"\x00" and wait_for("time-out timer"))
    p.kill()

print(f"\n{sum(mock.checks)} of {len(mock.checks)} checks passed")
sys.exit(0 if all(mock.checks) else 1)
