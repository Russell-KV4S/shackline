"""Individual calls against the stand-in server, which plays the other station.

usage: python -I call_test.py <shackline.exe> <folder with in.pcm, ref.ser, dec\\sdecoder.exe>
"""
import array, glob, importlib.util, os, queue, struct, subprocess, sys, tempfile, threading, time, wave

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mock_server", os.path.join(HERE, "mock_server.py"))
mock = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mock)

exe, reference = sys.argv[1], sys.argv[2]
US, PARROT, THEM, OTHER = int(mock.ISSI), 9990, 2222222, 3333333
FRAMES = 100  # three seconds
pcm = open(os.path.join(reference, "in.pcm"), "rb").read()[: FRAMES * 480]
ser = array.array("h", open(os.path.join(reference, "ref.ser"), "rb").read())


def block(n):
    bits = [0] * 8 + list(ser[2 * n * 138 + 1:(2 * n + 1) * 138]) + list(ser[(2 * n + 1) * 138 + 1:(2 * n + 2) * 138]) + [0] * 6
    return bytes(sum(bits[i + j] << (7 - j) for j in range(8)) for i in range(0, 288, 8))


EXPECTED = [block(n) for n in range(FRAMES // 2)]
received = queue.Queue()
link = []


def serve_client(c, number):
    c.settimeout(100)
    link.append(c)
    while True:
        op, data = mock.read_frame(c)
        if op == 9:
            mock.send_frame(c, 10, data)
        elif op == 2:
            received.put(data)
        elif op == 8:
            return mock.send_frame(c, 8, data)


def send(message):
    mock.send_frame(link[-1], 2, message)


def next_message(timeout=20):
    return received.get(timeout=timeout)


def quiet(seconds=1):
    time.sleep(seconds)
    return received.empty()


def msg(state, call, rest=b""):
    return bytes([0xF1, state]) + call + rest


def circular(state, call, source, destination, duplex=0, method=1, extra=0):
    return msg(state, call, struct.pack("<II", source, destination) + bytes(32) + bytes([0, 0, 0, duplex, method, 0, 0, 0, 0, 0, 0]) + bytes(extra))


def voice(call, data):
    send(bytes([0xF2, 0]) + call + struct.pack("<H", 288) + data)


def ring(call, method=1, duplex=0):
    """An incoming call; returns what the program sends while ringing."""
    send(circular(4, call, THEM, US, duplex=duplex, method=method, extra=34))
    return [next_message() for _ in range(2 if method else 1)]


def turn_of_other(call, blocks, finish=True):
    send(msg(12, call, bytes([0, 0])))
    for b in blocks:
        voice(call, b)
        time.sleep(0.005)
    if finish:
        send(msg(13, call, bytes([1, 0])))


def start(url, folder, *extra):
    path = os.path.join(folder, "say.wav")
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(pcm)
    p = subprocess.Popen([exe, "--id", mock.ISSI, "--server", url, "--password-stdin", "--send", path, "--no-play",
                          "--save", os.path.join(folder, "saved"), *extra],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
    lines = []
    threading.Thread(target=lambda: lines.extend(iter(p.stdout.readline, "")), daemon=True).start()

    def type_(text=""):
        p.stdin.write(text + "\n"); p.stdin.flush()

    def wait_for(text, timeout=30):
        until = time.time() + timeout
        while time.time() < until:
            for i, line in enumerate(lines):
                if text in line:
                    lines[i] = line.replace(text, "[seen]", 1)
                    return True
            time.sleep(0.05)
        print("".join(lines[-15:]))
        return False

    type_(mock.PASSWORD)
    return p, lines, type_, wait_for


def collect(call, seconds):
    """Messages received over a while: (voice blocks of this call, other messages)."""
    until, blocks, other = time.time() + seconds, [], []
    while time.time() < until:
        try:
            m = received.get(timeout=max(0.01, until - time.time()))
        except queue.Empty:
            break
        (blocks if m[0] == 0xF2 and m[2:18] == call else other).append(m)
    return blocks, other


def whole_turn(call):
    """Our turn from the take to the release: (take, voice messages, release).
    The take is answered with a grant, as TetraX does."""
    take, blocks = next_message(), []
    send(msg(12, call, bytes([0, 0])))
    while True:
        m = next_message()
        if m[0] != 0xF2:
            return take, blocks, m
        blocks.append(m)


def is_our_turn(call, take, blocks, release):
    return (take == msg(12, call, bytes([0, 0])) and release == msg(13, call, bytes([1, 0]))
            and [m[20:] for m in blocks] == EXPECTED and all(m[2:18] == call for m in blocks))


mock.websocket = serve_client
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
url = f"http://127.0.0.1:{mock.serve()}"
check = mock.check

with tempfile.TemporaryDirectory() as folder:
    p, lines, type_, wait_for = start(url, folder, "--call", str(PARROT), "--minutes", "2")
    check("registers", next_message()[:2] == b"\xf0\x01")
    setup = next_message()
    call = setup[2:18]
    check("--call sends a half duplex set-up", setup == circular(4, call, US, PARROT, extra=34))
    send(msg(5, call))
    send(circular(8, call, PARROT, US, method=0))
    check("confirms the answer", next_message() == msg(9, call, bytes([1, 0])))
    check("says connected", wait_for("CONNECTED to 9990"))
    check("sends nothing until asked", quiet())

    type_()
    take, blocks, release = whole_turn(call)
    check("our turn: take, voice identical to ETSI's encoder, release", is_our_turn(call, take, blocks, release))

    group_call = bytes([8]) * 16
    send(msg(2, group_call, struct.pack("<IIBBH", OTHER, 91, 0, 0, 0)))
    send(msg(12, call, bytes([3, 1])))
    voice(group_call, EXPECTED[0])
    for b in [m[20:] for m in blocks]:
        voice(call, b)
        time.sleep(0.005)
    send(msg(13, call, bytes([1, 0])))
    check("hears the reply", wait_for("call: 9990 finished"))
    check("is told it is our turn", wait_for("your turn"))
    ser_path = os.path.join(folder, "back.ser")
    open(ser_path, "wb").write(ser[: FRAMES * 138].tobytes())
    subprocess.run([os.path.join(reference, "dec", "sdecoder.exe"), ser_path, ser_path + ".pcm"], check=True, stdout=subprocess.DEVNULL)
    files = glob.glob(os.path.join(folder, "saved", "*-private-9990.wav"))
    check("reply decodes identically to ETSI's decoder, without the group call", len(files) == 1
          and wave.open(files[0], "rb").readframes(10**7) == open(ser_path + ".pcm", "rb").read())

    type_("h")
    check("hang-up sends release", next_message() == msg(10, call, bytes([1])))

    type_(f"c {THEM}")
    setup = next_message()
    call = setup[2:18]
    check("typed call sends set-up", setup == circular(4, call, US, THEM, extra=34))
    send(msg(7, call))
    check("shows ringing", wait_for(f"{THEM} is ringing"))
    send(msg(6, call, bytes([2])))
    check("shows busy", wait_for("setup reject by the other end: busy"))

    type_(f"c {THEM}")
    call = next_message()[2:18]
    type_("h")
    check("gives up an unanswered call", next_message() == msg(10, call, bytes([1])))

    call = bytes([5]) * 16
    check("accepts and rings for an incoming call", ring(call) == [msg(5, call), msg(7, call)])
    check("says who", wait_for(f"INCOMING CALL from {THEM}"))
    check("does not answer by itself", quiet())
    type_()
    check("Enter alone does not answer", wait_for("type a and Enter to answer") and quiet(0.5))
    type_("a")
    check("answers", next_message() == circular(8, call, THEM, US))
    send(msg(9, call, bytes([1, 0])))
    check("connected", wait_for(f"CONNECTED to {THEM}"))
    second = bytes([6]) * 16
    send(circular(4, second, OTHER, US, extra=34))
    check("tells a second caller it is busy", next_message() == msg(6, second, bytes([2])))
    turn_of_other(call, EXPECTED[:10], finish=False)
    check("sees the other side's turn", wait_for(f"{THEM} has the turn"))
    type_()
    check("will not talk over them", wait_for("the other side is talking") and quiet(0.5))
    send(msg(13, call, bytes([1, 0])))
    wait_for("your turn")
    type_()
    take, blocks, release = whole_turn(call)
    check("our turn in an answered call", is_our_turn(call, take, blocks, release))
    type_()
    check("takes another turn", next_message() == msg(12, call, bytes([0, 0])))
    time.sleep(0.3)
    send(msg(12, call, bytes([0, 0])))
    time.sleep(0.5)
    check("keeps talking when the network grants the turn", not any("the other side took" in l for l in lines))
    send(msg(12, call, bytes([3, 1])))
    check("yields if the turn goes to the caller", wait_for("the other side took the turn"))
    time.sleep(0.5)
    while not received.empty():
        last = received.get()
        assert last[0] == 0xF2, last
    check("and then sends nothing", quiet())
    send(msg(10, call, bytes([1])))
    check("sees them hang up", wait_for("release by the other end: hung up"))

    call = bytes([7]) * 16
    ring(call)
    type_("h")
    check("rejects", next_message() == msg(6, call, bytes([11])))

    ring(call)
    send(msg(10, call, bytes([1])))
    check("stops ringing if the caller gives up", wait_for("release by the other end: hung up"))
    type_("a")
    check("nothing left to answer", wait_for("no call to answer") and quiet(0.5))
    direct = bytes([3]) * 16
    check("does not ring back a direct call", ring(direct, method=0) == [msg(5, direct)] and quiet(0.5))
    type_("a")
    check("answers it in kind", next_message() == circular(8, direct, THEM, US, method=0))
    p.kill()

    while not received.empty():
        received.get()
    p, lines, type_, wait_for = start(url, folder, "--call", str(THEM), "--duplex", "--minutes", "3")
    next_message()
    setup = next_message()
    call = setup[2:18]
    check("--duplex asks for full duplex", setup == circular(4, call, US, THEM, duplex=1, extra=34))
    send(msg(5, call))
    check("microphone stays closed while ringing", quiet())
    send(circular(8, call, US, THEM, duplex=1))
    check("confirms with a grant for both", next_message() == msg(9, call, bytes([0, 0])))
    check("says the microphone is live", wait_for("YOUR MICROPHONE IS LIVE"))
    reply = [EXPECTED[i % 50] for i in range(50)]
    began = time.time()
    for b in reply:  # the other side talks while we do
        voice(call, b)
        time.sleep(0.06)
    send(msg(12, call, bytes([3, 1])))  # turn messages mean nothing in full duplex
    send(msg(13, call, bytes([1, 0])))
    blocks, other = collect(call, 1.5)
    sending = time.time() - began
    check(f"sends voice while receiving, and no turn messages ({len(blocks)} blocks, {len(other)} others)", not other)
    check("what it sends is identical to ETSI's encoder", [m[20:] for m in blocks[:50]] == EXPECTED)
    check("carries on with silence after the file", wait_for("sending silence") and len(blocks) > 60)
    check(f"paced like speech ({len(blocks)} blocks in {sending:.1f} s)", abs(len(blocks) * 0.06 - sending) < 0.8)
    type_()
    check("Enter mutes", wait_for("muted"))
    blocks, other = collect(call, 2)
    check(f"muted keeps sending, without turn messages ({len(blocks)})", 25 <= len(blocks) <= 40 and not other)
    type_()
    check("Enter unmutes", wait_for("microphone live"))
    time.sleep(1)
    type_("h")
    blocks, other = collect(call, 1.5)
    check(f"hang-up stops voice and releases {[m[:2].hex() for m in other]}", other == [msg(10, call, bytes([1]))])
    check("nothing after the release", quiet())
    check("records what the other side said", wait_for("call: 2222222 finished"))
    files = glob.glob(os.path.join(folder, "saved", "*-private-2222222.wav"))
    longest = max((wave.open(f, "rb").getnframes() for f in files), default=0)
    check("recording holds all of it", longest == len(reply) * 480)

    call = bytes([2]) * 16
    check("rings for a full duplex call", ring(call, duplex=1) == [msg(5, call), msg(7, call)])
    check("warns that answering opens the microphone", wait_for("answering opens your microphone") and quiet())
    type_("a")
    check("answers in full duplex", next_message() == circular(8, call, THEM, US, duplex=1))
    check("still silent until confirmed", quiet(0.5))
    send(msg(9, call, bytes([0, 0])))
    blocks, other = collect(call, 1.5)
    check("then sends voice", len(blocks) > 15 and not other)
    send(msg(10, call, bytes([1])))
    time.sleep(0.5)
    collect(call, 0.5)
    check("stops when they hang up", quiet())

    call = bytes([1]) * 16
    ring(call, duplex=1)
    type_("a")
    next_message()
    send(msg(9, call, bytes([0, 0])))
    opened = time.time()
    other = []
    while not other and time.time() - opened < 40:
        other = collect(call, 1)[1]
    took = time.time() - opened
    check(f"ends a full duplex call that has gone silent ({took:.0f} s)", other == [msg(10, call, bytes([13]))] and 29 <= took <= 33)
    p.kill()

    while not received.empty():
        received.get()
    p, lines, type_, wait_for = start(url, folder, "--calls", "--trace", "--minutes", "1")
    next_message()
    call = bytes([4]) * 16
    wait_for("calls: type")
    opened = time.time()
    ring(call)
    type_("a")
    next_message()
    send(msg(9, call, bytes([1, 0])))
    wait_for("CONNECTED")
    check("--trace shows call messages both ways", wait_for("received: f1 04") and wait_for("sent: f1 08"))
    time.sleep(max(0, 55 - (time.time() - opened)))
    type_()
    seen = []
    while not seen or seen[-1][:2] != b"\xf0\x00":
        seen.append(next_message())
    check("closing during our turn releases the turn, the call, then deregisters",
          [m[:2] for m in seen[-3:]] == [b"\xf1\x0d", b"\xf1\x0a", b"\xf0\x00"])
    p.wait(timeout=30)
    check("exit code 0", p.returncode == 0)

    while not received.empty():
        received.get()
    p, lines, type_, wait_for = start(url, folder, "--talk", "91")
    next_message(), next_message()
    wait_for("press Enter to talk")
    send(circular(4, call, THEM, US, extra=34))
    check("without --calls an incoming call is only shown", wait_for("start with --calls") and quiet())
    p.kill()

print(f"\n{sum(mock.checks)} of {len(mock.checks)} checks passed")
sys.exit(0 if all(mock.checks) else 1)
