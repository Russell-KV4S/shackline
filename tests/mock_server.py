"""Stand-in Brew server on this computer, used to test the shackline program.

Login checks follow the brew-server project. It is not TetraX: passing here
shows the program matches our reading of the protocol, no more.
usage: python mock_server.py <shackline.exe>
"""
import base64, hashlib, os, re, secrets, socket, ssl, struct, subprocess, sys, tempfile, threading, time

ISSI = "1234567"
ESSID_LOGIN = ISSI + "07"  # the same ID with a two-digit suffix
PASSWORD = secrets.token_hex(8)  # throwaway, exists only while the test runs
REALM = "mock-brew"
events, nonces, tokens = [], set(), set()
checks = []


def md5(s):
    return hashlib.md5(s.encode()).hexdigest()


def check(name, ok):
    checks.append(ok)
    print(("PASS  " if ok else "FAIL  ") + name)


def read_request(c):
    data = b""
    while b"\r\n\r\n" not in data:
        part = c.recv(4096)
        if not part:
            return None
        data += part
    lines = data.split(b"\r\n\r\n")[0].decode().split("\r\n")
    headers = {k.lower(): v.strip() for k, v in (l.split(":", 1) for l in lines[1:])}
    return lines[0].split()[1], headers


def http(c, status, headers=(), body=b""):
    head = [f"HTTP/1.1 {status}", f"Content-Length: {len(body)}", "Connection: close", *headers]
    c.sendall(("\r\n".join(head) + "\r\n\r\n").encode() + body)


def recv_exact(c, n):
    data = b""
    while len(data) < n:
        part = c.recv(n - len(data))
        if not part:
            raise ConnectionError
        data += part
    return data


def read_frame(c):
    a, b = recv_exact(c, 2)
    n = b & 0x7F
    if n == 126:
        n = struct.unpack(">H", recv_exact(c, 2))[0]
    mask = recv_exact(c, 4) if b & 0x80 else bytes(4)
    return a & 0x0F, bytes(x ^ mask[i % 4] for i, x in enumerate(recv_exact(c, n)))


def send_frame(c, op, data):
    head = bytes([0x80 | op, len(data)]) if len(data) < 126 else bytes([0x80 | op, 126]) + struct.pack(">H", len(data))
    c.sendall(head + data)


def traffic(c):
    call, sms = bytes(range(16)), bytes(range(100, 116))
    send = lambda m: send_frame(c, 2, m)
    send(bytes([0xF1, 2]) + call + struct.pack("<IIBBH", 7654321, 91, 0, 0, 0))
    for _ in range(3):
        send(bytes([0xF2, 0]) + call + struct.pack("<H", 288) + bytes(36))
    send(bytes([0xF1, 3]) + call + bytes([0]))
    send(bytes([0xF1, 11]) + sms + struct.pack("<II", 9990, int(ISSI)) + bytes(32))
    text = b"\x82\x04\x01\x01Hello from the mock\x1b[31m"
    send(bytes([0xF2, 1]) + sms + struct.pack("<H", len(text) * 8) + text)
    send(bytes([0xF0, 0]) + struct.pack("<I", 7654321) + bytes(12))    # someone else
    send(bytes([0xF0, 0]) + struct.pack("<I", int(ISSI)) + bytes(12))  # us
    send(b"\x99\x01\x02")
    send(b"\xf1")


def websocket(c, number):
    opened = time.time()
    c.settimeout(30)
    if number == 2:
        traffic(c)
    while True:
        op, data = read_frame(c)
        events.append((number, op, data, time.time() - opened))
        if op == 9 and number != 3:  # connection 3 goes silent: no pongs
            send_frame(c, 10, data)
        if number == 2 and op == 2 and data[:2] == b"\xf2\x02":
            time.sleep(0.5)
            c.shutdown(socket.SHUT_RDWR)  # abrupt loss, no close frame
            return
        if number == 4 and op == 2:
            send_frame(c, 8, struct.pack(">H", 1001) + b"restarting")
            time.sleep(0.5)
            return
        if op == 8:
            send_frame(c, 8, data)
            return


upgrades = []


def handle(c):
    try:
        request = read_request(c)
        if not request:
            return
        path, h = request
        if h.get("upgrade", "").lower() == "websocket":
            token = path.rsplit("/", 1)[-1]
            if token not in tokens:
                return http(c, "401 Unauthorized")
            tokens.discard(token)
            upgrades.append((h.get("sec-websocket-protocol"), h.get("x-brew-mode"), "authorization" in h))
            number = len(upgrades)
            accept = base64.b64encode(hashlib.sha1((h["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
            # The first upgrade deliberately ignores the requested subprotocol.
            c.sendall(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                       f"Sec-WebSocket-Accept: {accept}\r\n\r\n").encode())
            if number == 1:
                time.sleep(1)
                return
            return websocket(c, number)
        auth = h.get("authorization")
        if not auth:
            nonce = secrets.token_hex(16)
            nonces.add(nonce)
            return http(c, "401 Unauthorized", [f'WWW-Authenticate: Digest realm="{REALM}", nonce="{nonce}", qop="auth", opaque="x"'])
        d = {k: a or b for k, a, b in re.findall(r'(\w+)=(?:"([^"]*)"|([^,\s]+))', auth)}
        events.append(("auth", d.get("username"), h.get("x-brew-mode"), h.get("x-brew-version")))
        name = d.get("username") if d.get("username") in (ISSI, ESSID_LOGIN) else ISSI
        ha1, ha2 = md5(f"{name}:{REALM}:{PASSWORD}"), md5(f"GET:{path}")
        good = md5(f"{ha1}:{d.get('nonce')}:{d.get('nc')}:{d.get('cnonce')}:auth:{ha2}")
        if d.get("username") != name or d.get("uri") != path or d.get("nonce") not in nonces or d.get("response") != good:
            return http(c, "401 Unauthorized")
        nonces.discard(d["nonce"])
        token = secrets.token_hex(16)
        tokens.add(token)
        http(c, "200 OK", ["Content-Type: text/plain"], f"/brew/session/{token}".encode())
    except (ConnectionError, OSError):
        pass
    finally:
        c.close()


def serve(context=None):
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    s.listen()

    def loop():
        while True:
            c, _ = s.accept()
            if context:
                try:
                    c = context.wrap_socket(c, server_side=True)
                except (ssl.SSLError, OSError):
                    continue
            threading.Thread(target=handle, args=(c,), daemon=True).start()

    threading.Thread(target=loop, daemon=True).start()
    return s.getsockname()[1]


def client(exe, server, password, *extra, timeout=100):
    return subprocess.run([exe, "--id", ISSI, "--server", server, "--password-stdin", *extra],
                          input=password + "\n", capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    exe = sys.argv[1]
    port = serve()
    url = f"http://127.0.0.1:{port}"

    r = client(exe, url, "wrong-" + PASSWORD, "--minutes", "1", timeout=30)
    check("wrong password stops at once", r.returncode == 1 and "login rejected" in r.stdout)
    check("wrong password tried only once", len([e for e in events if e[0] == "auth"]) == 1)
    events.clear()

    r = client(exe, url, PASSWORD, "--group", "91", "--minutes", "1", "--silence-seconds", "6")
    out = r.stdout + r.stderr
    print("\n----- program output -----\n" + out + "--------------------------\n")
    binary = lambda n: [e[2] for e in events if e[0] == n and e[1] == 2]
    auth = [e for e in events if e[0] == "auth"]
    check("exit code 0", r.returncode == 0)
    check("digest login accepted, terminal mode, version 1", bool(auth) and auth[0][1:] == (ISSI, "Terminal", "1"))
    check("falls back when subprotocol is not echoed", [u[0] for u in upgrades[:2]] == ["brew", None])
    check("password digest not repeated on the upgrade", not any(u[2] for u in upgrades))
    first = binary(2)
    check("registers with its ISSI first", first[0][:6] == bytes([0xF0, 1]) + struct.pack("<I", int(ISSI)) and len(first[0]) == 18)
    check("joins group 91", first[1][:2] == b"\xf0\x08" and first[1][18:] == struct.pack("<I", 91))
    check("acknowledges the text message", first[2] == bytes([0xF2, 2]) + bytes(range(100, 116)) + b"\x08\x00\x00")
    check("shows group call and counts voice", "group 91: 7654321 transmitting" in out and "3 voice frames" in out)
    check("warns when our own ID is deregistered", out.count("WARNING: the server deregistered your ID 1234567") == 1)
    check("no warning for another ID", "subscriber message type 0 for 7654321" in out)
    check("shows the text", "text: Hello from the mock" in out)
    check("strips terminal control characters", "\x1b" not in out)
    check("reports unrecognised messages", "unrecognised message: 99 01 02" in out and "unrecognised message: f1" in out)
    check("reconnects after abrupt loss", "connection lost" in out)
    quiet = re.search(r"nothing heard for (\d+) s", out)
    check("detects a silent link on time", bool(quiet) and 6 <= int(quiet.group(1)) <= 8)
    check("reconnects after server close", "server closed the connection 1001 restarting" in out)
    check("sends keepalive pings", any(e[1] == 9 for e in events if e[0] == 5))
    last = binary(5)
    check("deregisters when stopping", bool(last) and last[-1][:2] == b"\xf0\x00")
    check("password never printed", PASSWORD not in out)

    events.clear()
    r = client(exe, url, PASSWORD, "--essid", "7", "--group", "91", "--minutes", "1", "--silence-seconds", "6")
    names = [e[1] for e in events if e[0] == "auth"]
    registered = [e[2] for e in events if e[0] != "auth" and e[1] == 2 and e[2][:2] == b"\xf0\x01"]
    check("an ESSID is added to the login name, in two digits", bool(names) and set(names) == {ESSID_LOGIN})
    check("with an ESSID the registered ISSI is still the 7 digit ID",
          bool(registered) and all(m[2:6] == struct.pack("<I", int(ISSI)) for m in registered))
    r = client(exe, url, PASSWORD, "--essid", "100", "--minutes", "1", timeout=20)
    check("refuses an ESSID over 99", r.returncode == 2 and "01 to 99" in r.stdout + r.stderr)

    r = subprocess.run([exe, "--id", ISSI, "--server", "http://example.invalid", "--password-stdin"],
                       input="x\n", capture_output=True, text=True, timeout=20)
    check("refuses unencrypted remote server", r.returncode == 1 and "only https" in r.stdout)

    openssl = r"C:\Program Files\Git\mingw64\bin\openssl.exe"
    with tempfile.TemporaryDirectory() as d:
        key, cert = os.path.join(d, "k.pem"), os.path.join(d, "c.pem")
        subprocess.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=127.0.0.1",
                        "-addext", "subjectAltName=IP:127.0.0.1", "-keyout", key, "-out", cert], check=True, capture_output=True)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cert, key)
        events.clear()
        tls = serve(context)
        p = subprocess.Popen([exe, "--id", ISSI, "--server", f"https://127.0.0.1:{tls}", "--password-stdin"],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
        p.stdin.write(PASSWORD + "\n"); p.stdin.close()
        time.sleep(5)
        p.kill()
        out = p.stdout.read()
        print(out)
        check("rejects an untrusted certificate", "certificate" in out.lower() or "UnknownIssuer" in out)
        check("sends no login over an untrusted link", not events)
        u = subprocess.run(["cargo", "test", "-p", "shackline-core", "--", "--ignored"], capture_output=True, text=True,
                           env={**os.environ, "SHACKLINE_TEST_WSS": f"wss://127.0.0.1:{tls}/brew/x"}, timeout=600)
        print(u.stdout[-600:])
        check("secure WebSocket also rejects the certificate", u.returncode == 0 and "1 passed" in u.stdout)

    print(f"\n{sum(checks)} of {len(checks)} checks passed")
    sys.exit(0 if all(checks) else 1)


if __name__ == "__main__":
    main()
