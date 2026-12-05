"""Round trip, Brew packing, bad frame, duplex and integer width tests."""
import array, hashlib, math, os, shutil, subprocess, sys, time, wave

BUILD = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(os.path.dirname(BUILD), "etsi-src", "C-CODE")
VCVARS = r"E:\ProgramInstalls\Visual Studio 2026\VC\Auxiliary\Build\vcvars64.bat"
os.chdir(BUILD)

ENC = ["SCOD_TET.C"]
DEC = ["SDEC_TET.C"]
SHARED = ["SUB_SC_D.C", "SUB_DSP.C", "FBAS_TET.C", "FEXP_TET.C", "FMAT_TET.C", "TETRA_OP.C"]


def compile_(outdir, exe, files):
    os.makedirs(outdir, exist_ok=True)
    bat = os.path.join(outdir, exe + ".bat")
    srcs = " ".join(f'"{f}"' for f in files)
    with open(bat, "w") as f:
        f.write(f'@echo off\ncall "{VCVARS}" >nul 2>&1\ncd /d "{BUILD}"\n'
                f'cl /nologo /O2 /Fe"{outdir}\\{exe}" /Fo"{outdir}\\\\" {srcs}\n')
    r = subprocess.run(["cmd", "/c", bat], capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stdout + r.stderr)
    return os.path.join(outdir, exe)


def run(*a):
    subprocess.run(list(a), check=True, stdout=subprocess.DEVNULL)


def words(path):
    a = array.array("h")
    with open(path, "rb") as f:
        a.frombytes(f.read())
    return a


def save(path, a):
    with open(path, "wb") as f:
        f.write(a.tobytes())


def save_wav(path, a):
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
        w.writeframes(a.tobytes())


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:16]


def rms(a):
    return math.sqrt(sum(x * x for x in a) / max(len(a), 1))


# --- input
with wave.open("test_in.wav", "rb") as w:
    assert (w.getframerate(), w.getnchannels(), w.getsampwidth()) == (8000, 1, 2)
    pcm = array.array("h", w.readframes(w.getnframes()))
pcm = pcm[: len(pcm) // 240 * 240]
save("in.pcm", pcm)
frames = len(pcm) // 240
print(f"input: {frames} frames, {frames * 0.03:.1f} s")

# --- 1. reference programs
t = time.perf_counter(); run(r"enc\scoder.exe", "in.pcm", "ref.ser", "ref_local.pcm"); te = time.perf_counter() - t
t = time.perf_counter(); run(r"dec\sdecoder.exe", "ref.ser", "ref_dec.pcm"); td = time.perf_counter() - t
ser = words("ref.ser")
assert len(ser) == frames * 138
assert all(b in (0, 1) for b in ser)
assert all(ser[i * 138] == 0 for i in range(frames))
print(f"encode {te:.3f} s, decode {td:.3f} s (includes start-up and printing)")
print("decoder output equals encoder local synthesis:", sha("ref_dec.pcm") == sha("ref_local.pcm"))
dec = words("ref_dec.pcm")
print(f"level in {rms(pcm):.0f} rms, out {rms(dec):.0f} rms")
save_wav("decoded.wav", dec)


# --- 2. Brew 36 octet block
def pack(f1, f2):
    bits = [1, 0, 0, 0, 0, 0, 0, 0] + list(f1) + list(f2) + [1] * 6
    assert len(bits) == 288
    return bytes(sum(bits[i + j] << (7 - j) for j in range(8)) for i in range(0, 288, 8))


def unpack(block):
    bits = [(byte >> (7 - j)) & 1 for byte in block for j in range(8)]
    return bits[8:145], bits[145:282]


usable = frames - frames % 2
back = array.array("h")
for i in range(0, usable, 2):
    block = pack(ser[i * 138 + 1:(i + 1) * 138], ser[(i + 1) * 138 + 1:(i + 2) * 138])
    assert len(block) == 36 and block[0] == 0x80 and block[35] & 0x3F == 0x3F
    for frame in unpack(block):
        back.append(0); back.extend(frame)
print(f"Brew pack/unpack of {usable // 2} blocks preserves all bits:", back == ser[: usable * 138])

# --- 3. lost frames
for name, lost in (("loss5", lambda i: i % 20 == 10), ("loss_gap", lambda i: 100 <= i < 133)):
    s = array.array("h", ser)
    n = 0
    for i in range(frames):
        if lost(i):
            s[i * 138:(i + 1) * 138] = array.array("h", [1] + [0] * 137); n += 1
    save(name + ".ser", s)
    run(r"dec\sdecoder.exe", name + ".ser", name + ".pcm")
    out = words(name + ".pcm")
    save_wav(name + ".wav", out)
    print(f"{name}: {n} frames flagged bad, output {len(out) // 240} frames, rms {rms(out):.0f}")
    if name == "loss_gap":
        for label, a in (("without loss", dec), ("with 1 s gap", out)):
            print(f"  rms by 8 frame step, {label}:",
                  [round(rms(a[i * 240:(i + 8) * 240])) for i in range(100, 132, 8)])

# --- 4. encoder and decoder in one process
save("other.pcm", pcm[240 * 47:])
run(r"enc\scoder.exe", "other.pcm", "other.ser", "other_local.pcm")
run(r"dec\sdecoder.exe", "other.ser", "other_dec.pcm")
harness = [os.path.join(BUILD, "harness.c")] + [os.path.join(SRC, f) for f in ENC + DEC + SHARED]
incl = os.path.join(BUILD, "inc"); os.makedirs(incl, exist_ok=True)
shutil.copy(os.path.join(SRC, "SOURCE.H"), os.path.join(incl, "source.h"))
os.environ["CL"] = f'/I"{incl}"'
exe = compile_(os.path.join(BUILD, "dup"), "duplex.exe", harness)
del os.environ["CL"]
for mode in ("naive", "swap"):
    run(exe, "in.pcm", "other.ser", mode + ".ser", mode + ".pcm", mode)
    print(f"one process, {mode}: encoder bits match {sha(mode + '.ser') == sha('ref.ser')}, "
          f"decoder audio matches {sha(mode + '.pcm') == sha('other_dec.pcm')}")

# --- 5. width of Word32 (copies of the source; originals untouched)
for ctype in ("int", "long long"):
    tag = ctype.replace(" ", "_")
    d = os.path.join(BUILD, "w_" + tag)
    shutil.rmtree(d, ignore_errors=True); shutil.copytree(SRC, d)
    p = os.path.join(d, "SOURCE.H")
    text = open(p, "rb").read()
    assert text.count(b"typedef long  Word32;") == 1
    open(p, "wb").write(text.replace(b"typedef long  Word32;", f"typedef {ctype}  Word32;".encode()))
    e = compile_(os.path.join(d, "enc"), "scoder.exe", [os.path.join(d, f) for f in ["SCODER.C"] + ENC + SHARED])
    x = compile_(os.path.join(d, "dec"), "sdecoder.exe", [os.path.join(d, f) for f in ["SDECODER.C"] + DEC + SHARED])
    run(e, "in.pcm", tag + ".ser", tag + "_local.pcm")
    run(x, "ref.ser", tag + ".pcm")
    print(f"Word32 as {ctype}: encoder matches {sha(tag + '.ser') == sha('ref.ser')}, "
          f"decoder matches {sha(tag + '.pcm') == sha('ref_dec.pcm')}")

print("hashes: ref.ser", sha("ref.ser"), "ref_dec.pcm", sha("ref_dec.pcm"))
