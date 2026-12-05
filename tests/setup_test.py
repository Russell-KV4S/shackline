"""Setting up the voice codec through the app's C interface, without the network.

usage: python -I setup_test.py <shackline_engine.dll> <folder holding the two archives>
Builds into a temporary folder whose name has a space and a non-English letter.
"""
import ctypes, json, os, shutil, sys, tempfile, time

dll_path, archives = sys.argv[1], sys.argv[2]
ETSI = "en_30039502v010303p0.zip"
COMPILER = "tcc-0.9.27-win64-bin.zip"
passed = failed = 0


def check(name, good, detail=None):
    global passed, failed
    passed, failed = passed + bool(good), failed + (not good)
    print("PASS" if good else "FAIL", "", name)
    if not good and detail is not None:
        print("      ", detail)


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as top:
    folder = os.path.join(top, "Zoë's radio shack")
    bad = os.path.join(top, "bad")
    os.makedirs(bad)
    for name in (ETSI, COMPILER):
        # A file under the right name that is not the right file.
        open(os.path.join(bad, name), "wb").write(b"not the file expected")
    os.environ["SHACKLINE_DATA_DIR"] = os.path.join(folder, "data")
    os.environ["SHACKLINE_CODEC_HOME"] = os.path.join(folder, "codec")
    os.environ["SHACKLINE_CODEC_DOWNLOADS"] = bad

    dll = ctypes.CDLL(dll_path)
    for name in ("tx_voice", "tx_start", "tx_poll"):
        getattr(dll, name).restype = ctypes.c_void_p
    dll.tx_free.argtypes = [ctypes.c_void_p]
    dll.tx_voice.argtypes = dll.tx_start.argtypes = [ctypes.c_char_p]

    def call(name, request=None):
        function = getattr(dll, name)
        pointer = function() if request is None else function(json.dumps(request).encode())
        text = ctypes.string_at(pointer).decode()
        dll.tx_free(pointer)
        return json.loads(text)

    def voice(cmd="status"):
        return call("tx_voice", {"cmd": cmd})

    def finished():
        end = time.time() + 90
        while time.time() < end:
            s = voice()
            if s["busy"] is None:
                return s
            time.sleep(0.05)
        return voice()

    first = voice()
    check("starts without voice", first["ready"] is False and first["busy"] is None and first["problem"] is None, first)
    refused = call("tx_start", {"id": 1234567, "password": "throwaway", "server": "http://127.0.0.1:9", "silent": True})
    check("will not connect without voice", "not set up" in refused.get("error", ""), refused)

    # The new folder name has characters the compiler's own file handling might not take.
    voice("setup")
    s = finished()
    check("refuses a file that is not the expected one", s["ready"] is False and "checksum" in (s["problem"] or ""), s)
    kept = [f for _, _, files in os.walk(os.environ["SHACKLINE_CODEC_HOME"]) for f in files]
    check("keeps nothing after a failure", kept == [], kept)

    for name in (ETSI, COMPILER):
        shutil.copy(os.path.join(archives, name), os.path.join(bad, name))
    began = time.time()
    voice("setup")
    s = finished()
    check("builds the codec", s["ready"] is True and s["problem"] is None, s)
    print("       took %.1f s" % (time.time() - began))
    kept = [f for _, _, files in os.walk(os.environ["SHACKLINE_CODEC_HOME"]) for f in files]
    check("keeps only the built library", len(kept) == 1 and kept[0].startswith("shackline_codec."), kept)
    check("setting up again changes nothing", voice("setup")["busy"] is None)

print("\n%d of %d checks passed" % (passed, passed + failed))
sys.exit(1 if failed else 0)
