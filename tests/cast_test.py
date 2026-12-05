"""Casting, driven through the engine's C interface against a stand-in Cast device
and the stand-in radio server, both on this computer.

usage: python -I cast_test.py <shackline_engine.dll> <folder with in.pcm, ref.ser>
A pass here says nothing about a real Cast device.
"""
import array, ctypes, importlib.util, json, os, queue, socket, ssl, struct, subprocess, sys, tempfile, threading, time, urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mock_server", os.path.join(HERE, "mock_server.py"))
mock = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mock)
check = mock.check

dll_path, reference = sys.argv[1], sys.argv[2]
US, THEM = int(mock.ISSI), 2222222
ser = array.array("h", open(os.path.join(reference, "ref.ser"), "rb").read())

CONNECTION = "urn:x-cast:com.google.cast.tp.connection"
HEARTBEAT = "urn:x-cast:com.google.cast.tp.heartbeat"
RECEIVER = "urn:x-cast:com.google.cast.receiver"
MEDIA = "urn:x-cast:com.google.cast.media"


def block(n):
    bits = [0] * 8 + list(ser[2 * n * 138 + 1:(2 * n + 1) * 138]) + list(ser[(2 * n + 1) * 138 + 1:(2 * n + 2) * 138]) + [0] * 6
    return bytes(sum(bits[i + j] << (7 - j) for j in range(8)) for i in range(0, 288, 8))


# The radio side.
link = []


def serve_radio(c, number):
    c.settimeout(120)
    link.append(c)
    while True:
        op, data = mock.read_frame(c)
        if op == 9:
            mock.send_frame(c, 10, data)
        elif op == 8:
            return mock.send_frame(c, 8, data)


def radio(message):
    mock.send_frame(link[-1], 2, message)


def speak(call, blocks=20):
    radio(bytes([0xF1, 2]) + call + struct.pack("<IIBBH", THEM, 91, 0, 0, 0))
    for n in range(blocks):
        radio(bytes([0xF2, 0]) + call + struct.pack("<H", 288) + block(n))
        time.sleep(0.06)
    radio(bytes([0xF1, 3]) + call + bytes([0]))


# The Cast device.
def number(value):
    out = b""
    while value >= 0x80:
        out += bytes([value & 0x7F | 0x80])
        value >>= 7
    return out + bytes([value])


def encode(source, destination, namespace, body):
    text = lambda field, value: bytes([field << 3 | 2]) + number(len(value.encode())) + value.encode()
    message = b"\x08\x00" + text(2, source) + text(3, destination) + text(4, namespace) + b"\x28\x00" + text(6, json.dumps(body))
    return struct.pack(">I", len(message)) + message


def decode(data):
    fields, at = {}, 0

    def read():
        nonlocal at
        value = shift = 0
        while True:
            octet = data[at]
            at += 1
            value |= (octet & 0x7F) << shift
            shift += 7
            if octet < 0x80:
                return value

    while at < len(data):
        tag = read()
        if tag & 7 == 0:
            read()
        else:
            length = read()
            fields[tag >> 3] = data[at:at + length].decode()
            at += length
    return fields[2], fields[3], fields[4], json.loads(fields[6])


class Device:
    """Behaves like a Cast device running its own media player."""

    def __init__(self, context, fetches=True):
        self.listener = socket.socket()
        self.listener.bind(("127.0.0.1", 0))
        self.listener.listen()
        self.port = self.listener.getsockname()[1]
        self.context, self.fetches = context, fetches
        self.got = queue.Queue()
        self.heard = []
        self.audio = bytearray()
        self.url = None
        self.ended = threading.Event()
        self.clean = False
        self.gone = False
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        try:
            c = self.context.wrap_socket(self.listener.accept()[0], server_side=True)
            self.c = c
            c.settimeout(0.1)
            arrived = b""
            while not self.gone:
                try:
                    piece = c.recv(4096)
                    if not piece:
                        self.clean = True
                        break
                    arrived += piece
                except TimeoutError:
                    continue
                while len(arrived) >= 4 and len(arrived) >= 4 + struct.unpack(">I", arrived[:4])[0]:
                    length = struct.unpack(">I", arrived[:4])[0]
                    self.answer(*decode(arrived[4:4 + length]))
                    arrived = arrived[4 + length:]
            c.close()
        except (OSError, ssl.SSLError) as e:
            print("device:", e)
        self.ended.set()

    def say(self, source, namespace, body):
        self.c.sendall(encode(source, "sender-0", namespace, body))

    def player(self, state, **more):
        self.say("web-1", MEDIA, {"type": "MEDIA_STATUS", "status": [{"mediaSessionId": 7, "playerState": state, **more}]})

    def answer(self, source, destination, namespace, body):
        if namespace != HEARTBEAT:
            self.got.put((destination, namespace, body))
            self.heard.append((destination, namespace, body))
        if namespace == HEARTBEAT and body["type"] == "PING":
            self.say("receiver-0", HEARTBEAT, {"type": "PONG"})
        elif body["type"] == "LAUNCH":
            app = {"appId": body["appId"], "sessionId": "s-1", "transportId": "web-1"}
            self.say("receiver-0", RECEIVER, {"type": "RECEIVER_STATUS", "status": {"applications": [app]}})
        elif body["type"] == "LOAD":
            self.url = body["media"]["contentId"]
            self.player("BUFFERING")
            if self.fetches:
                threading.Thread(target=self.fetch, daemon=True).start()

    def fetch(self):
        where = urllib.parse.urlsplit(self.url)
        with socket.create_connection((where.hostname, where.port), timeout=10) as s:
            s.sendall(f"GET {where.path} HTTP/1.1\r\nHost: {where.netloc}\r\nRange: bytes=0-\r\n\r\n".encode())
            data = b""
            while b"\r\n\r\n" not in data:
                data += s.recv(4096)
            self.head, rest = data.split(b"\r\n\r\n", 1)
            self.audio += rest
            playing = False
            try:
                while piece := s.recv(4096):
                    self.audio += piece
                    if not playing and len(self.audio) > 3000:
                        playing = True
                        self.player("PLAYING")
            except OSError:
                pass

    def next(self, kind, timeout=10):
        end = time.time() + timeout
        while time.time() < end:
            try:
                message = self.got.get(timeout=max(0.01, end - time.time()))
            except queue.Empty:
                break
            if message[2]["type"] == kind:
                return message
        print("waited for", kind, "heard", [m[2]["type"] for m in self.heard])
        return None

    def loud(self, since=0):
        sound = array.array("h", bytes(self.audio[44 + since:][: (len(self.audio) - 44 - since) & ~1]))
        return sum(1 for s in sound if abs(s) > 500)


class Engine:
    def __init__(self, path):
        self.dll = ctypes.CDLL(path)
        for name in ("tx_start", "tx_command", "tx_poll", "tx_stop", "tx_cast"):
            getattr(self.dll, name).restype = ctypes.c_void_p
        self.dll.tx_free.argtypes = [ctypes.c_void_p]
        self.dll.tx_start.argtypes = self.dll.tx_command.argtypes = self.dll.tx_cast.argtypes = [ctypes.c_char_p]
        self.log = []

    def call(self, name, request=None):
        function = getattr(self.dll, name)
        pointer = function() if request is None else function(json.dumps(request).encode())
        text = ctypes.string_at(pointer).decode()
        self.dll.tx_free(pointer)
        return json.loads(text)

    def cast(self, cmd, **more):
        return self.call("tx_cast", {"cmd": cmd, **more})

    def wait(self, test, timeout=10):
        end = time.time() + timeout
        while time.time() < end:
            poll = self.call("tx_poll")
            self.log += poll["log"]
            if test(poll):
                return True
            time.sleep(0.05)
        print(self.cast("status"), *self.log[-10:], sep="\n")
        return False


mock.websocket = serve_radio
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
url = f"http://127.0.0.1:{mock.serve()}"

with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
    os.environ["SHACKLINE_DATA_DIR"] = os.path.join(folder, "data")
    os.environ.setdefault("SHACKLINE_CODEC_HOME", os.path.join(os.environ["USERPROFILE"], ".shackline", "codec"))
    os.environ["USERPROFILE"] = folder
    openssl = r"C:\Program Files\Git\mingw64\bin\openssl.exe"
    key, cert = os.path.join(folder, "k.pem"), os.path.join(folder, "c.pem")
    subprocess.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=a-device",
                    "-keyout", key, "-out", cert], check=True, capture_output=True)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    e = Engine(dll_path)

    first = e.cast("status")
    check("starts not casting", first["state"] == "off" and first["devices"] == [] and not first["here"])
    check("refuses a device outside the local network", "own network" in e.cast("start", address="8.8.8.8").get("error", ""))
    check("refuses what is not an address", "IP address" in e.cast("start", address="my tv").get("error", ""))

    request = {"id": US, "password": mock.PASSWORD, "groups": [91], "talk": 91, "server": url, "silent": True}
    check("connects to the radio network", e.call("tx_start", request).get("ok") and e.wait(lambda s: s["link"] == "online"))

    device = Device(context)
    started = e.cast("start", address="127.0.0.1", port=device.port, name="Test TV")
    check("starts casting", started["state"] == "connecting" and started["device"] == "Test TV")
    check("opens the channel", device.next("CONNECT")[:2] == ("receiver-0", CONNECTION))
    check("asks for Google's own player", device.next("LAUNCH")[2]["appId"] == "CC1AD845")
    load = device.next("LOAD")
    media = load[2]["media"]
    check("gives it a live audio address", load[0] == "web-1" and media["streamType"] == "LIVE" and media["contentType"] == "audio/wav"
          and media["metadata"]["title"] == "Shackline")
    check("says when it is playing", e.wait(lambda _: e.cast("status")["state"] == "casting"))
    check("serves a WAV stream", device.head.startswith(b"HTTP/1.1 200") and device.audio[:4] == b"RIFF" and device.audio[24:28] == struct.pack("<I", 8000))
    time.sleep(0.5)
    check("is silent while nothing is received", device.loud() == 0)
    start = len(device.audio)
    time.sleep(2)
    rate = (len(device.audio) - start) / 2
    check(f"keeps to real time ({rate:.0f} octets a second)", 14000 < rate < 18000)

    before = len(device.audio) - 44
    speak(bytes([8]) * 16)
    time.sleep(0.8)
    check("sends on what is received", device.loud(before) > 500)

    where = urllib.parse.urlsplit(device.url)
    with socket.create_connection((where.hostname, where.port), timeout=5) as s:
        s.sendall(b"GET /live.wav HTTP/1.1\r\n\r\n")
        check("gives nothing to who does not know the address", s.recv(100).startswith(b"HTTP/1.1 404"))

    def muted():
        message = device.next("SET_VOLUME", 5)
        return message and message[0] == "web-1" and message[2]["mediaSessionId"] == 7 and message[2]["volume"]["muted"]

    e.call("tx_command", {"cmd": "press"})
    check("silences the device while we talk", muted() is True)
    e.call("tx_command", {"cmd": "release"})
    check("and restores it after", muted() is False)
    e.call("tx_command", {"cmd": "mute", "on": True})
    check("the sound button silences it too", muted() is True)
    e.call("tx_command", {"cmd": "mute", "on": False})
    check("and restores it", muted() is False)

    check("can play here too", e.cast("here", on=True)["here"] is True)
    check("goes on over a new login", e.call("tx_start", request).get("ok") and e.wait(lambda s: s["link"] == "online") and e.cast("status")["state"] == "casting")

    check("stops", e.cast("stop")["state"] == "off")
    stop = device.next("STOP")
    check("and tells the device to stop the player", stop is not None and stop[2]["sessionId"] == "s-1")
    check("closing the connection properly", device.ended.wait(5) and device.clean)

    device = Device(context)
    e.cast("start", address="127.0.0.1", port=device.port)
    check("casts again", e.wait(lambda _: e.cast("status")["state"] == "casting") and e.cast("status")["device"] == "127.0.0.1")
    device.say("receiver-0", RECEIVER, {"type": "RECEIVER_STATUS", "status": {"applications": [{"appId": "other", "sessionId": "x", "transportId": "y"}]}})
    check("ends when something else takes over", e.wait(lambda _: e.cast("status")["state"] == "off") and "something else" in e.cast("status")["problem"])

    device = Device(context)
    e.cast("start", address="127.0.0.1", port=device.port)
    e.wait(lambda _: e.cast("status")["state"] == "casting")
    device.gone = True
    check("ends when the device goes away", e.wait(lambda _: e.cast("status")["state"] == "off") and e.cast("status")["problem"])

    device = Device(context, fetches=False)
    e.cast("start", address="127.0.0.1", port=device.port)
    check("explains when the audio is never fetched", e.wait(lambda _: e.cast("status")["state"] == "off", 30) and "Firewall" in e.cast("status")["problem"])

    unused = socket.socket()
    unused.bind(("127.0.0.1", 0))
    port = unused.getsockname()[1]
    unused.close()
    e.cast("start", address="127.0.0.1", port=port)
    check("says when a device cannot be reached", e.wait(lambda _: e.cast("status")["state"] == "off", 20) and "cannot reach" in e.cast("status")["problem"])

    device = Device(context)
    e.cast("start", address="127.0.0.1", port=device.port)
    e.wait(lambda _: e.cast("status")["state"] == "casting")
    e.call("tx_stop")
    check("disconnecting stops casting", e.cast("status")["state"] == "off" and device.next("STOP") is not None)

total, passed = len(mock.checks), sum(map(bool, mock.checks))
print(f"{passed} of {total} checks passed")
sys.stdout.flush()
os._exit(0 if passed == total else 1)
