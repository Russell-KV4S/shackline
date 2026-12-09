"""The talkgroup list through the real engine, fetched from a stand-in web server
with made-up talkgroups. FreeSTAR's own site is not contacted.

usage: python -I groups_test.py <shackline_engine.dll>
       (an engine built with --features test-hooks, which lets the address be set)
"""
import ctypes, http.server, json, os, subprocess, sys, tempfile, threading, time

LIST = json.dumps({"results": [
    {"tgid": 91, "callsign": "Worldwide", "id": "91"},
    {"tgid": 310, "callsign": "TAC 310", "id": "310"},
    {"tgid": 3100, "callsign": "Worldwide Chat", "id": "3100"},
    {"tgid": 9990, "callsign": "Parrot", "id": "9990"},
]}).encode()
BIGGER = json.dumps({"results": [{"tgid": n, "callsign": "Group %d" % n} for n in range(1, 8)]}).encode()
PAGE = b"<!DOCTYPE html><title>Checking your browser</title>"

failed = []
asked = []
answer = [200, LIST]


def check(what, passed):
    print(("ok   " if passed else "FAIL ") + what)
    if not passed:
        failed.append(what)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        asked.append((self.path, self.headers.get("User-Agent", ""), self.headers.get("Cookie"), self.headers.get("Authorization")))
        status, body = answer
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class Engine:
    def __init__(self, path):
        self.dll = ctypes.CDLL(path)
        self.dll.tx_directory.restype = ctypes.c_void_p
        self.dll.tx_directory.argtypes = [ctypes.c_char_p]
        self.dll.tx_free.argtypes = [ctypes.c_void_p]

    def ask(self, cmd, **more):
        pointer = self.dll.tx_directory(json.dumps({"cmd": cmd, **more}).encode())
        text = ctypes.string_at(pointer).decode()
        self.dll.tx_free(pointer)
        return json.loads(text)

    def settled(self):
        end = time.time() + 20
        while time.time() < end:
            status = self.ask("status")
            if status["groups"]["busy"] is None:
                return status["groups"]
            time.sleep(0.05)
        raise SystemExit("the talkgroup list never settled")


def first(dll):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as folder:
        os.environ["SHACKLINE_DATA_DIR"] = folder
        os.environ["SHACKLINE_GROUPS_URL"] = "http://127.0.0.1:%d/downloads/talkgroup_ids.json" % server.server_address[1]
        engine = Engine(dll)
        copy = os.path.join(folder, "talkgroups.json")

        status = engine.settled()
        check("fetches a missing list by itself", status["count"] == 4 and status["problem"] is None and len(asked) == 1)
        check("names itself, and sends nothing about the user", asked[0][1].startswith("Shackline/") and asked[0][2:] == (None, None))
        check("keeps a copy", open(copy, "rb").read() == LIST and status["updated"] > 0)

        names = engine.ask("names", ids=[3100, 7, 91])["groups"]
        check("names talkgroups", names == [{"id": 3100, "name": "Worldwide Chat"}, {"id": 91, "name": "Worldwide"}])
        found = engine.ask("findgroup", text="")["groups"]
        check("nothing typed gives them all, by number", [g["id"] for g in found] == [91, 310, 3100, 9990])
        check("finds by the start of the number", [g["id"] for g in engine.ask("findgroup", text="31")["groups"]] == [310, 3100])
        check("finds by part of the name, any case", [g["id"] for g in engine.ask("findgroup", text="WORLD")["groups"]] == [91, 3100])
        check("finds nothing for nonsense", engine.ask("findgroup", text="zzz")["groups"] == [])
        check("refuses a malformed request", "error" in engine.ask("names", ids="x"))

        answer[:] = [200, PAGE]
        engine.ask("updategroups")
        status = engine.settled()
        check("refuses a web page and keeps what it had", "web page" in status["problem"] and status["count"] == 4 and open(copy, "rb").read() == LIST)
        answer[:] = [403, b"no"]
        engine.ask("updategroups")
        status = engine.settled()
        check("says when the site refuses", "403" in status["problem"] and status["count"] == 4)

        before = status["revision"]
        answer[:] = [200, BIGGER]
        engine.ask("updategroups")
        status = engine.settled()
        check("updates on request", status["count"] == 7 and status["problem"] is None and status["revision"] > before)
        check("and keeps the new copy", open(copy, "rb").read() == BIGGER)

        # Later runs of the program, each a process of its own.
        def later(expect):
            count = len(asked)
            run = subprocess.run([sys.executable, "-I", os.path.abspath(__file__), dll, "later"], capture_output=True, text=True)
            status = json.loads(run.stdout)
            return status["count"] == expect[0] and len(asked) - count == expect[1]

        answer[:] = [200, LIST]
        check("leaves a fresh copy alone at the next start", later((7, 0)))
        old = time.time() - 2 * 24 * 3600
        os.utime(copy, (old, old))
        check("fetches a two day old copy at the next start", later((4, 1)))

        settings_file = os.path.join(folder, "settings.json")
        settings = json.load(open(settings_file)) if os.path.exists(settings_file) else {}
        settings["manual_list"] = True
        json.dump(settings, open(settings_file, "w"))
        os.utime(copy, (old, old))
        check("reads the old copy without fetching when updates are left to the user", later((4, 0)))

        os.environ.pop("SHACKLINE_GROUPS_URL")
        settings["manual_list"] = False
        json.dump(settings, open(settings_file, "w"))
        os.remove(copy)
        check("never reaches the real site under test", later((0, 0)))
    server.shutdown()


if __name__ == "__main__":
    if sys.argv[2:] == ["later"]:
        print(json.dumps(Engine(sys.argv[1]).settled()))
    else:
        first(sys.argv[1])
        print("%d failed" % len(failed))
        sys.exit(1 if failed else 0)
