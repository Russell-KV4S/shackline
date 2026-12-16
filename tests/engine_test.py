"""The C interface the app uses, driven against the stand-in server.

usage: python -I engine_test.py <shackline_engine.dll> <folder with in.pcm, ref.ser>
Settings and recordings go to a temporary folder. The "remember the password"
checks store a throwaway password under "Shackline test" in the system's secure
store, and remove it again.
"""
import array, ctypes, importlib.util, json, os, queue, struct, sys, tempfile, time, wave

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mock_server", os.path.join(HERE, "mock_server.py"))
mock = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mock)

dll_path, reference = sys.argv[1], sys.argv[2]
US, THEM = int(mock.ISSI), 2222222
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


def quiet(seconds=0.7):
    time.sleep(seconds)
    return received.empty()


def until(kind, timeout=10):
    """The next message of this class and type, and the voice blocks before it."""
    voice = []
    while True:
        m = next_message(timeout)
        if m[:2] == kind:
            return m, voice
        voice.append(m)


def msg(state, call, rest=b""):
    return bytes([0xF1, state]) + call + rest


def circular(state, call, source, destination, duplex=0, method=1, extra=0):
    return msg(state, call, struct.pack("<II", source, destination) + bytes(32) + bytes([0, 0, 0, duplex, method, 0, 0, 0, 0, 0, 0]) + bytes(extra))


def voice(call, data):
    send(bytes([0xF2, 0]) + call + struct.pack("<H", 288) + data)


class Engine:
    def __init__(self, path):
        self.dll = ctypes.CDLL(path)
        for name in ("tx_load", "tx_start", "tx_command", "tx_poll", "tx_stop", "tx_forget", "tx_prefer", "tx_recordings", "tx_backup"):
            getattr(self.dll, name).restype = ctypes.c_void_p
        self.dll.tx_free.argtypes = [ctypes.c_void_p]
        self.dll.tx_start.argtypes = self.dll.tx_command.argtypes = self.dll.tx_prefer.argtypes = self.dll.tx_recordings.argtypes = self.dll.tx_backup.argtypes = [ctypes.c_char_p]
        self.log = []
        self.texts = []
        self.last = {}

    def call(self, name, request=None):
        function = getattr(self.dll, name)
        pointer = function() if request is None else function(json.dumps(request).encode())
        text = ctypes.string_at(pointer).decode()
        self.dll.tx_free(pointer)
        return json.loads(text)

    def command(self, cmd, **more):
        return self.call("tx_command", {"cmd": cmd, **more})

    def poll(self):
        self.last = self.call("tx_poll")
        self.log += self.last["log"]
        self.texts += self.last.get("texts", [])
        return self.last

    def wait(self, test, timeout=20):
        end = time.time() + timeout
        while time.time() < end:
            if test(self.poll()):
                return True
            time.sleep(0.05)
        print(json.dumps(self.last), *self.log[-15:], sep="\n")
        return False

    def said(self, text, timeout=10):
        return self.wait(lambda _: any(text in line for line in self.log), timeout)


check = mock.check
mock.websocket = serve_client
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
url = f"http://127.0.0.1:{mock.serve()}"

with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
    os.environ["SHACKLINE_DATA_DIR"] = os.path.join(folder, "data")
    # The codec built for this account (shackline --setup-voice) is used from where it is.
    os.environ.setdefault("SHACKLINE_CODEC_HOME", os.path.join(os.environ["USERPROFILE"], ".shackline", "codec"))
    os.environ["USERPROFILE"] = folder
    os.environ["SHACKLINE_SILENT_REPLAY"] = "1"
    wav = os.path.join(folder, "say.wav")
    with wave.open(wav, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(pcm)
    e = Engine(dll_path)

    first = e.call("tx_load")
    check("starts with empty settings", first["id"] == 0 and first["groups"] == [] and not first["has_password"])
    check("reports stopped before connecting", e.poll()["link"] == "stopped" and not e.last["running"])
    check("refuses a command while not connected", "error" in e.command("press"))
    check("mutes and unmutes while not connected", e.command("mute", on=True).get("ok") and e.command("mute", on=False).get("ok"))
    request = {"id": US, "password": mock.PASSWORD, "groups": [91, 92], "talk": 91,
               "server": url, "silent": True, "send": wav}
    check("refuses a bad ID", "7 digits" in e.call("tx_start", {**request, "id": 12}).get("error", ""))
    check("refuses an ESSID over 99", "01 to 99" in e.call("tx_start", {**request, "essid": 100}).get("error", ""))
    check("refuses to start without a password", "password" in e.call("tx_start", {**request, "password": ""}).get("error", ""))
    check("refuses a request it cannot read", "error" in e.call("tx_start", {"nonsense": 1}))

    check("starts", e.call("tx_start", request).get("ok") is True)
    check("registers", next_message()[:2] == b"\xf0\x01")
    check("joins both groups", next_message()[18:] == struct.pack("<II", 91, 92))
    check("goes online", e.wait(lambda s: s["link"] == "online" and s["running"]))
    saved = e.call("tx_load")
    check("saves the settings", (saved["id"], saved["groups"], saved["talk"], saved["no_recordings"]) == (US, [91, 92], 91, False))
    check("messages carry no keyboard instructions", e.said("connecting to") and not any("Enter" in line for line in e.log))

    check("a release alone does nothing", e.command("release")["ok"] and quiet())
    e.command("press")
    over = next_message()
    call = over[2:18]
    check("press starts a group transmission", over[:2] == b"\xf1\x02" and over[18:26] == struct.pack("<II", US, 91))
    check("shows transmitting", e.wait(lambda s: s["transmitting"]))
    check("and how loud the microphone is", e.wait(lambda s: s["tx_level"] > 0))
    e.command("press")
    time.sleep(0.6)
    e.command("release")
    idle, blocks = until(b"\xf1\x03")
    check("release ends it; a second press changed nothing", idle[2:18] == call and all(m[:2] == b"\xf2\x00" for m in blocks))
    # The last block of an early release is padded with silence, so it is not compared.
    check("voice is identical to ETSI's encoder", len(blocks) > 5 and [m[20:] for m in blocks[:-1]] == EXPECTED[:len(blocks) - 1])
    check("shows not transmitting", e.wait(lambda s: not s["transmitting"]) and e.last["tx_level"] == 0)
    check("says it was released", e.said("(released)"))

    e.command("group", id=92)
    check("remembers the chosen group", e.wait(lambda s: s["talk_group"] == 92) and e.call("tx_load")["talk"] == 92)
    e.command("press")
    over = next_message()
    check("transmits on the chosen group", over[22:26] == struct.pack("<I", 92))
    e.command("release")
    until(b"\xf1\x03")

    group_call = bytes([8]) * 16
    send(msg(2, group_call, struct.pack("<IIBBH", THEM, 91, 0, 0, 0)))
    # Long enough to be kept as a recording.
    for b in EXPECTED[:10]:
        voice(group_call, b)
        time.sleep(0.06)
    check("shows who is heard, and how loud", e.wait(lambda s: s["heard"] == {"group": 91, "source": THEM, "private": False} and s["rx_level"] > 0))
    send(msg(3, group_call, bytes([0])))
    check("and when they stop", e.wait(lambda s: s["heard"] is None and s["rx_level"] == 0))
    check("records the call", e.said("saved ") and any(f.endswith(f"g91-{THEM}.wav") for f in os.listdir(os.path.join(folder, "Shackline-recordings"))))

    def recordings(cmd, **more):
        return e.call("tx_recordings", {"cmd": cmd, **more})

    kept = recordings("list")["clips"]
    heard = [c for c in kept if not c["sent"]]
    ours = [c for c in kept if c["sent"]]
    check("lists what was heard", len(heard) == 1 and (heard[0]["source"], heard[0]["group"], heard[0]["unheard"], heard[0]["seconds"]) == (THEM, 91, True, 0.6))
    check("and what was sent", len(ours) >= 1 and all(c["source"] == US and not c["unheard"] and c["seconds"] >= 0.3 for c in ours)
          and ours[-1]["group"] == 91)
    folder_of = os.path.join(folder, "Shackline-recordings")
    with wave.open(os.path.join(folder_of, ours[-1]["file"])) as w:
        sound = w.readframes(w.getnframes())
    check("what was sent is kept as it was spoken", len(sound) > 9000 and pcm.startswith(sound[:9000]))
    check("the poll tells of changes", e.poll()["recordings"] > 1)

    status = recordings("play", id=heard[0]["id"])
    check("replays", status["playing"]["id"] == heard[0]["id"] and status["playing"]["of"] == 0.6)
    check("gets to the end", e.wait(lambda _: recordings("status")["playing"] is None, 5))
    check("marks it heard", not [c for c in recordings("list")["clips"] if c["unheard"]])
    long = recordings("combine", ids=[heard[0]["id"], ours[-1]["id"]], title="Both")
    joined = [c for c in recordings("list")["clips"] if c["id"] == long["combined"]]
    check("combines two", len(joined) == 1 and joined[0]["title"] == "Both" and abs(joined[0]["seconds"] - heard[0]["seconds"] - ours[-1]["seconds"] - 0.4) < 0.02)
    quiet()
    while not received.empty():
        received.get()
    recordings("play", id=joined[0]["id"])
    check("replaying sends nothing", quiet(1.0))
    e.command("press")
    check("transmitting ends a replay", e.wait(lambda _: recordings("status")["playing"] is None, 3) and e.poll()["transmitting"])
    check("and none can start meanwhile", "transmitting" in recordings("play", id=joined[0]["id"]).get("error", ""))
    time.sleep(0.5)
    e.command("release")
    until(b"\xf1\x03")
    check("says when one is gone", "error" in recordings("play", id="nothing"))
    recordings("delete", ids=[joined[0]["id"]])
    check("deletes", joined[0]["id"] not in [c["id"] for c in recordings("list")["clips"]] and not os.path.exists(os.path.join(folder_of, joined[0]["file"])))
    e.call("tx_prefer", {"record": False})
    count = len(recordings("list")["clips"])
    e.command("press")
    time.sleep(0.6)
    e.command("release")
    until(b"\xf1\x03")
    time.sleep(0.3)
    check("saves nothing when turned off", len(recordings("list")["clips"]) == count and not recordings("list")["on"])
    e.call("tx_prefer", {"record": True})
    recordings("clear")
    check("clears them all", recordings("list")["clips"] == [] and not [f for f in os.listdir(folder_of) if f.endswith(".wav")])

    check("saves a callsign in capitals", e.call("tx_prefer", {"callsign": " n0call "})["ok"] and e.call("tx_load")["callsign"] == "N0CALL")
    check("refuses what is not a callsign", "error" in e.call("tx_prefer", {"callsign": "not a call!"}))
    e.call("tx_prefer", {"latch": True, "hide_menu": True})
    kept = e.call("tx_load")
    check("changes only the preference given", (kept["callsign"], kept["latch"], kept["hide_menu"], kept["messages"], kept["id"]) == ("N0CALL", True, True, False, US))

    e.command("text", ref=1, to=THEM, text="Good signal")
    header, body = next_message(), next_message()
    sent_id = header[2:18]
    check("announces a text message", header == msg(11, sent_id, struct.pack("<II", US, THEM) + bytes(32)))
    data = body[20:]
    check("sends its text", body[:2] == b"\xf2\x01" and body[2:18] == sent_id and struct.unpack("<H", body[18:20])[0] == len(data) * 8
          and data[:2] == b"\x82\x04" and data[3:] == b"\x01Good signal")
    check("says it was sent", e.wait(lambda _: {"kind": "sent", "ref": 1} in e.texts))
    report = bytes([6]) * 16
    send(msg(11, report, struct.pack("<II", THEM, US) + bytes(32)))
    send(bytes([0xF2, 1]) + report + struct.pack("<H", 32) + bytes([0x82, 0x10, 0, data[2]]))
    check("says it was delivered", e.wait(lambda _: {"kind": "delivered", "ref": 1} in e.texts))
    check("acknowledges the report", next_message()[:2] == b"\xf2\x02")
    incoming = bytes([4]) * 16
    send(msg(11, incoming, struct.pack("<II", THEM, US) + bytes(32)))
    send(bytes([0xF2, 1]) + incoming + struct.pack("<H", 56) + b"\x82\x04\x09\x01Yes")
    receipt, back, told = next_message(), next_message(), next_message()
    check("acknowledges a text to the server", receipt[:2] == b"\xf2\x02" and receipt[2:18] == incoming)
    check("tells the sender it arrived", back[18:26] == struct.pack("<II", US, THEM) and told[20:] == bytes([0x82, 0x10, 0, 9]))
    check("hands the text to the app", e.wait(lambda _: {"kind": "received", "from": THEM, "to": US, "group": False, "text": "Yes"} in e.texts))
    e.command("text", ref=2, to=91, group=True, text="CQ")
    header, body = next_message(), next_message()
    check("sends to a talkgroup without asking for a report", header[22:26] == struct.pack("<I", 91) and body[20:22] == b"\x82\x00")
    e.command("text", ref=3, to=THEM, text="x" * 200)
    check("refuses a message too long", e.wait(lambda _: any(t["kind"] == "failed" and t["ref"] == 3 for t in e.texts)) and quiet())

    presence = []
    e.command("query", ids=[THEM, 3333333, THEM])
    asked = next_message()
    check("asks the server about stations, each once", asked == b"\xf4\x01[2222222,3333333]\x00")
    send(b"\xf4\x02" + json.dumps({str(THEM): {"call": "N0CALL", "active": True, "status": 1, "date": "2025-03-10T00:00:00.000000Z"},
                                   "3333333": {"call": "M0ABC"}}).encode() + b"\x00")
    check("says which of them are on", e.wait(lambda s: presence.extend(s.get("presence", [])) or len(presence) >= 2)
          and sorted(presence, key=lambda p: p["id"]) == [{"id": THEM, "on": True, "call": "N0CALL"}, {"id": 3333333, "on": False, "call": "M0ABC"}])
    check("does not log every answer", not any("service message" in line for line in e.log))
    check("refuses to ask about too many or none", "error" in e.command("query", ids=list(range(1000000, 1000051)))
          and "error" in e.command("query", ids=[]) and "error" in e.command("query", ids=[0]) and quiet())

    check("refuses a number out of range", "error" in e.command("call", id=0))
    check("refuses an unknown command", "error" in e.command("explode"))
    e.command("call", id=THEM)
    setup = next_message()
    call = setup[2:18]
    check("call sends a set-up", setup == circular(4, call, US, THEM, extra=34))
    check("shows calling", e.wait(lambda s: s["call"] == {"phase": "calling", "peer": THEM, "duplex": False, "theirs": False}))
    send(msg(7, call))
    check("shows ringing", e.wait(lambda s: s["call"]["phase"] == "ringing"))
    send(circular(8, call, THEM, US, method=0))
    check("confirms the answer", next_message() == msg(9, call, bytes([1, 0])))
    check("shows connected", e.wait(lambda s: s["call"]["phase"] == "connected"))
    e.command("press")
    check("press takes the turn", next_message() == msg(12, call, bytes([0, 0])))
    time.sleep(0.4)
    e.command("release")
    release, blocks = until(b"\xf1\x0d")
    check("release gives it up", release == msg(13, call, bytes([1, 0])) and len(blocks) > 2)
    send(msg(12, call, bytes([3, 1])))
    voice(call, EXPECTED[0])
    check("shows their turn", e.wait(lambda s: s["call"]["theirs"] and s["heard"] and s["heard"]["private"]))
    e.command("press")
    check("will not talk over them", e.said("the other side is talking") and quiet())
    send(msg(13, call, bytes([1, 0])))
    check("their turn ends", e.wait(lambda s: not s["call"]["theirs"]))
    e.command("hangup")
    check("hang up releases the call", next_message() == msg(10, call, bytes([1])))
    check("shows no call", e.wait(lambda s: s["call"]["phase"] == "idle"))

    call = bytes([5]) * 16
    send(circular(4, call, THEM, US, duplex=1, extra=34))
    check("accepts and rings", [next_message(), next_message()] == [msg(5, call), msg(7, call)])
    check("shows an incoming full duplex call", e.wait(lambda s: s["call"] == {"phase": "incoming", "peer": THEM, "duplex": True, "theirs": False}))
    e.command("press")
    check("the talk button does not answer it", quiet() and not e.poll()["transmitting"])
    e.command("answer")
    check("answers", next_message()[:2] == b"\xf1\x08")
    send(msg(9, call, bytes([1, 0])))
    check("full duplex transmits by itself", e.wait(lambda s: s["transmitting"] and s["call"]["phase"] == "connected" and not s["muted"]))
    e.command("release")
    e.command("press")
    time.sleep(0.3)
    check("the talk button leaves full duplex alone", e.poll()["transmitting"] and not e.last["muted"])
    e.command("talk")
    check("mutes", e.wait(lambda s: s["muted"] and s["transmitting"] and s["tx_level"] == 0))
    e.command("talk")
    check("unmutes", e.wait(lambda s: not s["muted"]))
    while not received.empty():
        received.get()
    started = time.time()
    check("stop answers", e.call("tx_stop")["ok"] is True)
    release, _ = until(b"\xf1\x0a")
    goodbye, _ = until(b"\xf0\x00")
    check("stop hangs up, then deregisters", release == msg(10, call, bytes([1])) and time.time() - started < 6)
    check("shows stopped", e.poll()["link"] == "stopped" and not e.last["transmitting"])

    check("a wrong password stops", e.call("tx_start", {**request, "password": "wrong-" + mock.PASSWORD, "remember": True}).get("ok") is True
          and e.wait(lambda s: not s["running"]) and "login rejected" in (e.last["error"] or ""))
    check("and is not remembered", not e.call("tx_load")["has_password"])

    e.log.clear()
    check("starts again after stopping", e.call("tx_start", {**request, "remember": True}).get("ok") is True
          and e.wait(lambda s: s["link"] == "online"))
    check("remembers the password once accepted", e.said("password saved") and e.call("tx_load")["has_password"])
    check("connects with the remembered password", e.call("tx_start", {**request, "password": "", "remember": True}).get("ok") is True
          and e.wait(lambda s: s["link"] == "online", 30))
    written = open(os.path.join(folder, "data", "settings.json"), encoding="utf-8").read()
    check("password is not in the settings file or messages", mock.PASSWORD not in written and not any(mock.PASSWORD in line for line in e.log))
    check("forgets it when asked", e.call("tx_forget")["ok"] is True and not e.call("tx_load")["has_password"])
    e.call("tx_stop")

    # Backup and restore. Passwords are never in a backup.
    def backup(cmd, **more):
        return e.call("tx_backup", {"cmd": cmd, **more})

    saves = os.path.join(folder, "saves")
    check("keeps backups where chosen", backup("folder", path=saves)["folder"] == saves)
    check("connects and remembers again", e.call("tx_start", {**request, "remember": True}).get("ok") is True
          and e.wait(lambda s: s["link"] == "online", 30) and e.wait(lambda _: e.call("tx_load")["has_password"]))
    kinds = lambda reply: sorted(b["kind"] for b in reply["backups"])
    check("backs up by itself once asked", kinds(backup("auto", on=True)) == ["automatic"])
    e.call("tx_prefer", {"theme": "nord"})
    automatic = os.path.join(saves, next(n for n in os.listdir(saves) if "-automatic" in n))
    check("and follows a change", json.load(open(automatic, encoding="utf-8"))["settings"]["theme"] == "nord")
    mine = backup("now")["written"]
    check("no backup holds the password", all(mock.PASSWORD not in open(os.path.join(saves, n), encoding="utf-8").read() for n in os.listdir(saves)))

    other = os.path.join(saves, "other.json")
    json.dump({"shackline_backup": 1, "settings": {"id": 7654321, "groups": [91], "talk": 91, "theme": "dracula", "remember": True}},
              open(other, "w", encoding="utf-8"))
    found = backup("look", path=other)["found"]
    check("says what a restore would cost", found["forgets"] == US and found["id"] == 7654321 and e.poll()["link"] == "online")
    while not received.empty():
        received.get()
    done = backup("restore", path=other)
    check("restoring logs off first", until(b"\xf0\x00")[0][:2] == b"\xf0\x00" and e.poll()["link"] == "stopped")
    now = e.call("tx_load")
    check("puts the settings back", (now["id"], now["groups"], now["theme"], now["has_password"]) == (7654321, [91], "dracula", False))
    check("keeps this computer's backup choices", now["auto_backup"] is True and now["backup_folder"] == saves)
    check("keeps what it replaced", json.load(open(done["before"], encoding="utf-8"))["settings"]["id"] == US)
    check("the old login's password has gone", e.call("tx_start", {**request, "password": ""}).get("error") == "a password is needed")
    check("a backup by hand brings the first back", backup("restore", path=mine).get("folder") == saves and e.call("tx_load")["theme"] == "nord")
    check("refuses what is not a backup", "not a Shackline backup" in backup("restore", path=wav).get("error", "")
          and e.call("tx_load")["id"] == US)
    backup("auto", on=False)
    backup("folder", path="")

    mock.events.clear()
    check("connects with an ESSID", e.call("tx_start", {**request, "essid": 7}).get("ok") is True
          and e.wait(lambda s: s["link"] == "online", 30))
    names = [x[1] for x in mock.events if x[0] == "auth"]
    check("logs in as the ID and the suffix", bool(names) and set(names) == {mock.ESSID_LOGIN})
    check("saves the ESSID", e.call("tx_load")["essid"] == 7)
    e.call("tx_stop")

    # Scanning off: of the groups joined, only the one chosen to transmit on is heard.
    def talks(n, group):
        c = bytes([n]) * 16
        send(msg(2, c, struct.pack("<IIBBH", THEM, group, 0, 0, 0)))
        for b in EXPECTED[:10]:
            voice(c, b)
            time.sleep(0.06)
        return c

    def hears(group):
        return e.wait(lambda s: s["heard"] == {"group": group, "source": THEM, "private": False}, 5)

    def silent():
        time.sleep(0.3)
        return e.poll()["heard"] is None

    check("scans as installed", e.call("tx_load")["no_scan"] is False)
    check("keeps scanning turned off", e.call("tx_prefer", {"scan": False})["ok"] and e.call("tx_load")["no_scan"] is True)
    check("connects with it off", e.call("tx_start", {**request, "talk": 91}).get("ok") is True and e.wait(lambda s: s["link"] == "online", 30))
    other = talks(21, 92)
    check("does not play another group", silent())
    ours = talks(22, 91)
    check("plays the chosen group", hears(91))
    send(msg(3, ours, bytes([0])))
    check("which ends", e.wait(lambda s: s["heard"] is None))
    other = talks(23, 92)
    e.command("group", id=92)
    voice(other, EXPECTED[10])
    check("choosing the other group picks it up", hears(92))
    e.command("group", id=91)
    check("and leaving it drops it", e.wait(lambda s: s["heard"] is None, 2))
    check("scanning can be turned on without reconnecting", e.call("tx_prefer", {"scan": True})["ok"])
    other = talks(24, 92)
    check("then another group is heard", hears(92))
    check("and turned off again while it talks", e.call("tx_prefer", {"scan": False})["ok"] and e.wait(lambda s: s["heard"] is None, 2))
    e.call("tx_prefer", {"scan": True})
    e.call("tx_stop")

    # The transmit time-out, with the shortest there is so as not to wait long.
    check("keeps a chosen time-out", e.call("tx_prefer", {"timeout": 180})["ok"] and e.call("tx_load")["timeout"] == 180)
    check("keeps a chosen volume", e.call("tx_prefer", {"volume": 150})["ok"] and e.call("tx_load")["volume"] == 150)
    check("holds the volume to 200 per cent", e.call("tx_prefer", {"volume": 900})["ok"] and e.call("tx_load")["volume"] == 200)
    check("and lets it be silent", e.call("tx_prefer", {"volume": 0})["ok"] and e.call("tx_load")["volume"] == 0)
    e.call("tx_prefer", {"volume": 100})
    check("keeps a microphone volume held to 300", e.call("tx_prefer", {"mic_volume": 900})["ok"] and e.call("tx_load")["mic_volume"] == 300)
    check("keeps the microphone options", e.call("tx_prefer", {"mic_rumble": True, "mic_gate": True, "mic_level": True})["ok"]
          and [e.call("tx_load")[k] for k in ("mic_rumble", "mic_gate", "mic_level")] == [True] * 3)
    e.call("tx_prefer", {"mic_volume": 100, "mic_rumble": False, "mic_gate": False, "mic_level": False})
    check("holds a time-out to 180 seconds", e.call("tx_prefer", {"timeout": 900})["ok"] and e.call("tx_load")["timeout"] == 180)
    long = os.path.join(folder, "long.wav")
    with wave.open(long, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(pcm * 4)
    check("connects with it", e.call("tx_start", {**request, "send": long}).get("ok") is True and e.wait(lambda s: s["link"] == "online", 30))
    check("nothing is counted down while quiet", e.poll()["left"] is None)
    while not received.empty():
        received.get()
    e.command("press")
    check("counts down from the time-out", e.wait(lambda s: s["transmitting"] and 176 <= s["left"] <= 180))
    e.command("release")
    until(b"\xf1\x03")
    check("a change applies without reconnecting", e.call("tx_prefer", {"timeout": 5})["ok"])
    e.log.clear()
    e.command("press")
    started = time.time()
    check("counts down from the new one", e.wait(lambda s: s["transmitting"] and 1 <= (s["left"] or 0) <= 5))
    idle, blocks = until(b"\xf1\x03", 15)
    check("stops by itself at the time-out", 4.5 <= time.time() - started <= 7.5 and len([m for m in blocks if m[:2] == b"\xf2\x00"]) <= 83)
    check("says the time-out stopped it", e.said("(time-out timer)"))
    check("the countdown ends with it", e.wait(lambda s: not s["transmitting"] and s["left"] is None))
    e.call("tx_stop")

print(f"\n{sum(mock.checks)} of {len(mock.checks)} checks passed")
sys.exit(0 if all(mock.checks) else 1)
