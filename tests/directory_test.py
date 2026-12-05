"""The callsign list through the real engine, fetched from a stand-in web server
with made-up stations. RadioID's own site is not contacted.

usage: python -I directory_test.py <shackline_engine.dll>
"""
import ctypes, http.server, json, os, subprocess, sys, tempfile, threading, time

LIST = (b"RADIO_ID,CALLSIGN,FIRST_NAME,LAST_NAME,CITY,STATE,COUNTRY\r\n"
        b"1000001,N0CALL,Alex,Example,Springfield,Illinois,United States\r\n"
        b"1000002,N0CALL,Alex,Example,,,\r\n"
        b"1000003,M0ABC,Sam,Sample,Town,,England\r\n")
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
        asked.append((self.path, self.headers.get("User-Agent", "")))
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
            if status["busy"] is None:
                return status
            time.sleep(0.05)
        raise SystemExit("the list never settled")


def first(dll):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as folder:
        os.environ["SHACKLINE_DATA_DIR"] = folder
        os.environ["SHACKLINE_DIRECTORY_URL"] = "http://127.0.0.1:%d/static/user.csv" % server.server_address[1]
        engine = Engine(dll)
        copy = os.path.join(folder, "user.csv")

        status = engine.settled()
        check("fetches a missing list by itself", status["count"] == 3 and status["problem"] is None and len(asked) == 1)
        check("names itself, and nothing about the user", asked[0][1].startswith("Shackline/") and asked[0][0] == "/static/user.csv")
        check("keeps a copy", open(copy, "rb").read() == LIST and status["updated"] > 0)
        check("updates by itself unless told not to", status["auto"] is True)

        found = engine.ask("lookup", ids=[1000003, 7, 1000001])["stations"]
        check("looks up IDs", [s["id"] for s in found] == [1000003, 1000001])
        check("gives callsign, name and place", found[0] == {"id": 1000003, "call": "M0ABC", "name": "Sam Sample", "place": "Town, England"})
        found = engine.ask("find", text="n0c")["stations"]
        check("finds by callsign", [s["id"] for s in found] == [1000001, 1000002])

        answer[:] = [200, PAGE]
        engine.ask("update")
        status = engine.settled()
        check("refuses a web page and keeps what it had", "web page" in status["problem"] and status["count"] == 3 and open(copy, "rb").read() == LIST)
        answer[:] = [403, PAGE]
        engine.ask("update")
        status = engine.settled()
        check("says when the site refuses", "403" in status["problem"] and status["count"] == 3)

        other = os.path.join(folder, "mine.csv")
        open(other, "wb").write(LIST + b"1000004,G0XYZ,Jo,,,,\r\n")
        before = status["revision"]
        engine.ask("import", path='"%s"' % other)
        status = engine.settled()
        check("imports a file", status["count"] == 4 and status["problem"] is None and status["revision"] > before)
        engine.ask("import", path=os.path.join(folder, "absent.csv"))
        status = engine.settled()
        check("says when there is no such file", "absent.csv" in status["problem"] and status["count"] == 4)
        check("asks for a file name", "error" in engine.ask("import", path="  "))

        check("can be left to the user", engine.ask("auto", on=False)["auto"] is False)
        settings = json.load(open(os.path.join(folder, "settings.json")))
        check("remembers that", settings["manual_list"] is True)

        # Later runs of the program, each a process of its own.
        def later(expect):
            count = len(asked)
            run = subprocess.run([sys.executable, "-I", os.path.abspath(__file__), dll, "later"], capture_output=True, text=True)
            status = json.loads(run.stdout)
            return status["count"] == expect[0] and len(asked) - count == expect[1]

        answer[:] = [200, LIST]
        old = time.time() - 8 * 24 * 3600
        os.utime(copy, (old, old))
        check("reads the copy at the next start, without fetching when told not to", later((4, 0)))
        engine.ask("auto", on=True)
        check("fetches a week old list at the next start", later((3, 1)))
        check("leaves a fresh one alone", later((3, 0)))

        os.environ.pop("SHACKLINE_DIRECTORY_URL")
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
