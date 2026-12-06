"""Checks updating, against a stand-in for GitHub on this computer, with a made-up
signing key and a made-up program folder.

usage: python update_test.py <shackline_engine.dll> <shackline_sign.exe> <shackline_update.exe>
"""
import ctypes, hashlib, http.server, io, json, os, shutil, subprocess, sys, tempfile, threading, time, zipfile

checks = []


def check(name, ok):
    checks.append(ok)
    print(("PASS  " if ok else "FAIL  ") + name)


class Engine:
    def __init__(self, path):
        self.dll = ctypes.CDLL(path)
        self.dll.tx_update.restype = ctypes.c_void_p
        self.dll.tx_update.argtypes = [ctypes.c_char_p]
        self.dll.tx_free.argtypes = [ctypes.c_void_p]

    def ask(self, cmd, **more):
        reply = self.dll.tx_update(json.dumps({"cmd": cmd, **more}).encode())
        try:
            return json.loads(ctypes.string_at(reply))
        finally:
            self.dll.tx_free(reply)

    def settled(self, cmd="status", seconds=240):
        reply = self.ask(cmd)
        until = time.time() + seconds
        while reply.get("busy") and time.time() < until:
            time.sleep(0.05)
            reply = self.ask("status")
        return reply


def child(dll, what):
    """A stand-in for the app: a process that updates and then ends."""
    e = Engine(dll)
    first = e.settled()
    if what == "note":
        print(json.dumps(first), flush=True)
        return
    fetched = e.settled("download")
    print(json.dumps(fetched), flush=True)
    print(json.dumps(e.ask("restart")), flush=True)
    sys.stdin.readline()  # ends only when told


files = {}


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = files.get(self.path)
        self.send_response(200 if body is not None else 404)
        self.send_header("Content-Length", str(len(body or b"")))
        self.end_headers()
        self.wfile.write(body or b"")

    def log_message(self, *args):
        pass


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if sys.argv[1] == "--child":
        return child(sys.argv[2], sys.argv[3])
    dll, signer, helper = (os.path.abspath(a) for a in sys.argv[1:4])
    folder = tempfile.mkdtemp(prefix="shackline-update-")
    program = os.path.join(folder, "Zoë's radio shack")
    os.makedirs(os.path.join(program, "data"))

    def put(name, data):
        with open(os.path.join(program, name), "wb") as f:
            f.write(data)

    def got(name):
        with open(os.path.join(program, name), "rb") as f:
            return f.read()

    put("shackline_app.exe", b"old app")
    put("shackline_engine.dll", b"old engine")
    shutil.copy(helper, os.path.join(program, "shackline_update.exe"))
    put("data/mine.txt", b"kept")

    key = os.path.join(folder, "test.key")
    public = subprocess.run([signer, "new", key], capture_output=True, text=True, check=True).stdout.split()[-1]

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{server.server_port}"

    # What stands in for the new app must be a real program, since it gets started.
    with open(os.path.join(os.environ["SystemRoot"], "System32", "whoami.exe"), "rb") as f:
        new_app = f.read()

    def package(version):
        inside = f"Shackline-{version}-windows-x64"
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr(f"{inside}/shackline_app.exe", new_app)
            z.writestr(f"{inside}/shackline_engine.dll", b"new engine")
            z.write(helper, f"{inside}/shackline_update.exe")
            z.writestr(f"{inside}/data/added.txt", b"added")
        return out.getvalue()

    def signature(version, data):
        out = os.path.join(folder, "sig")
        subprocess.run([signer, "sign", key, version, hashlib.sha256(data).hexdigest(), out, "--any-key"], check=True)
        with open(out, "rb") as f:
            return f.read()

    def announce(version, data=None, signed=None):
        files.clear()
        assets = []
        name = f"Shackline-{version}-windows-x64.zip"
        for suffix, body in (("", data), (".sig", signed)):
            if body is not None:
                files[f"/{name}{suffix}"] = body
                assets.append({"name": name + suffix, "browser_download_url": f"{site}/{name}{suffix}"})
        files["/latest"] = json.dumps({"tag_name": "v" + version, "html_url": site + "/page", "assets": assets}).encode()

    os.environ.update(
        SHACKLINE_DATA_DIR=os.path.join(folder, "data"),
        SHACKLINE_UPDATE_HOME=os.path.join(folder, "work"),
        SHACKLINE_UPDATE_APP=program,
        SHACKLINE_UPDATE_URL=site + "/latest",
        SHACKLINE_UPDATE_KEY=public,
        SHACKLINE_UPDATE_VERSION="1.0.0",
    )
    good = package("1.0.1")
    untouched = lambda: got("shackline_app.exe") == b"old app" and got("shackline_engine.dll") == b"old engine"

    announce("1.0.0", package("1.0.0"), b"")
    e = Engine(dll)
    s = e.settled()
    check("looks by itself at the start, and the same version is not newer", s["checked"] and s["newer"] is None and s["problem"] is None)
    check("knows this copy can update itself", s["installable"] and s["version"] == "1.0.0")

    announce("1.0.1", good)
    s = e.settled("check")
    check("a release without a signature is not offered", s["newer"] is None and "not signed" in (s["problem"] or ""))

    announce("1.0.1", good, signature("1.0.1", good))
    s = e.settled("check")
    check("offers a newer signed release", (s["newer"] or {}).get("version") == "1.0.1" and not s["ready"])
    files["/Shackline-1.0.1-windows-x64.zip"] = package("1.0.1") + b"x"
    s = e.settled("download")
    check("refuses a download that was changed", not s["ready"] and "not signed" in (s["problem"] or ""))
    files["/Shackline-1.0.1-windows-x64.zip"] = good
    files["/Shackline-1.0.1-windows-x64.zip.sig"] = signature("1.0.0", good)
    s = e.settled("download")
    check("refuses a signature made for another version", not s["ready"] and "not signed" in (s["problem"] or ""))
    check("will not restart with nothing ready", "error" in e.ask("restart"))
    check("none of that touched the program", untouched())
    check("looking by itself can be turned off", e.ask("auto", on=False)["auto"] is False and e.ask("auto", on=True)["auto"] is True)

    announce("1.0.1", good, signature("1.0.1", good))
    app = subprocess.Popen([sys.executable, "-I", os.path.abspath(__file__), "--child", dll, "update"],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    fetched = json.loads(app.stdout.readline())
    check("fetches and unpacks the signed release", fetched["ready"] and fetched["problem"] is None)
    check("starts the installer", "error" not in json.loads(app.stdout.readline()))
    time.sleep(2)
    check("the installer waits while the program runs", untouched())
    app.stdin.write("end\n"); app.stdin.close(); app.wait(30)
    until = time.time() + 30
    while time.time() < until and (untouched() or os.path.exists(os.path.join(program, ".update-old"))):
        time.sleep(0.2)
    time.sleep(1)
    check("then puts the new files in place", got("shackline_app.exe") == new_app and got("shackline_engine.dll") == b"new engine"
          and got("data/added.txt") == b"added")
    check("keeps what the release does not have", got("data/mine.txt") == b"kept")
    check("clears up, and records no failure", not os.path.exists(os.path.join(program, ".update-old"))
          and not os.path.exists(os.path.join(folder, "work", "failed.txt")))

    with open(os.path.join(folder, "work", "failed.txt"), "w") as f:
        f.write("cannot replace something")
    told = subprocess.run([sys.executable, "-I", os.path.abspath(__file__), "--child", dll, "note"],
                          capture_output=True, text=True, encoding="utf-8", timeout=60)
    check("says at the next start that an update did not go in", "cannot replace something" in (json.loads(told.stdout)["problem"] or ""))

    server.shutdown()
    shutil.rmtree(folder, ignore_errors=True)
    print(f"\n{sum(checks)} of {len(checks)} checks passed")
    sys.exit(0 if all(checks) else 1)


if __name__ == "__main__":
    main()
