"""Check /api/win9x and process breakpoints on a booted Windows 9x with
two Notepads.

    python fixtures/windows-9x-notepad/check.py --setup SETUP --exe FILE
        --work DIR --state FILE --arg KEY=PATH... [CHECK...]

SETUP is win98se or win95. Each CHECK (all of them by default) starts its
own emulator in DIR/CHECK with the setup's configuration and the disk
images of the --args, loads the state FILE (a saved scene, see README.md)
and talks to the debug server. It prints a PASS or FAIL line for each
condition, and exits with 0 when all pass, 1 when one fails, and 20 when
it refuses to start. -v also prints the values it read, which come from
Windows' memory: don't commit them.

  scoped   breakpoints scoped to one Notepad, the module list
  ended    closing a Notepad removes its breakpoint
  count    KERNEL32's double words at FFFC0000h or above
  repeat   two --deterministic runs stop at the same instruction counts

It needs Python 3.11 and the xxhash package.
"""

import argparse
import json
import os
import pathlib
import re
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request

import xxhash

HERE = pathlib.Path(__file__).resolve().parent
CHECKS = ("scoped", "ended", "count", "repeat")

# The drives of each setup: (drive, --arg, options). The overlay goes in
# the check's folder.
DRIVES = {
    "win98se": [("C", "disk98", "-boot -overlay"), ("D", "cd98", "cdrom")],
    "win95": [("2", "disk95", "-boot -overlay")],
}

# The type byte at 00h of a process database.
PDB_TYPE = {"98": 6, "95": 5}

# What a deterministic run takes.
CYCLES = "200000"

verbose = False
failed = False


class Refused(Exception):
    pass


def check(cond, what):
    global failed
    print(("PASS " if cond else "FAIL ") + what, flush=True)
    failed = failed or not cond


def detail(*items):
    if verbose:
        print("    ", *items, flush=True)


def hash_file(path):
    h = xxhash.xxh3_128()
    with open(path, "rb") as file:
        while block := file.read(1 << 22):
            h.update(block)
    return h.hexdigest()


class Emulator:
    """One emulator, started in its own folder, with its own port and log."""

    def __init__(self, options, folder, deterministic):
        self.pages = None
        self.table_place = None
        folder.mkdir()
        lines = []
        for drive, key, opts in DRIVES[options.setup]:
            path = options.args[key]
            if "-overlay" in opts:
                (folder / "overlay").mkdir()
                opts = f"{opts} {folder / 'overlay'}"
            lines.append(f"{drive}={path} {opts}")
        conf = (HERE / f"{options.setup}.conf").read_text(encoding="utf-8")
        (folder / "run.conf").write_text(
            conf.rstrip("\n") + "\n\n[drives]\n" + "\n".join(lines) + "\n", encoding="utf-8"
        )
        command = [str(options.exe), "--config", str(folder / "run.conf")]
        command += ["--log", str(folder / "emulator.log"), "--debug-server", "127.0.0.1:0"]
        command += ["--mute"]
        if deterministic:
            command += ["--deterministic", "--cycles", CYCLES]
        env = dict(os.environ, SDL_VIDEO_DRIVER="dummy")
        with open(folder / "output.txt", "xb") as out:
            self.child = subprocess.Popen(
                command, cwd=folder, env=env, stdin=subprocess.DEVNULL,
                stdout=out, stderr=subprocess.STDOUT,
            )
        deadline = time.monotonic() + 600
        while True:
            text = (folder / "output.txt").read_text(encoding="utf-8", errors="replace")
            found = re.search(r"listening on http://(127\.0\.0\.1:\d+)/", text)
            if found:
                self.host = found[1]
                break
            if self.child.poll() is not None or time.monotonic() > deadline:
                raise Refused(f"the emulator didn't start: see {folder / 'output.txt'}")
            time.sleep(0.1)
        self.post("/api/control/pause")
        reply = self.post("/api/state/load", {"path": str(options.state)})
        if not isinstance(reply, dict) or reply.get("error"):
            self.stop()
            raise Refused(f"the state wasn't loaded: {str(reply)[:200]}")

    def req(self, method, path, body=None):
        data = json.dumps(body).encode() if body is not None else None
        r = urllib.request.Request("http://" + self.host + path, data=data, method=method)
        if data is not None:
            r.add_header("content-type", "application/json")
        try:
            with urllib.request.urlopen(r, timeout=180) as f:
                raw = f.read()
        except urllib.error.HTTPError as e:
            raw = e.read()
        try:
            return json.loads(raw)
        except ValueError:
            return raw

    def get(self, path):
        return self.req("GET", path)

    def post(self, path, body=None):
        return self.req("POST", path, body if body is not None else {})

    def read(self, addr, n):
        url = "http://%s/api/memory?addr=lin:%08X&len=%d&format=raw" % (self.host, addr, n)
        with urllib.request.urlopen(url, timeout=60) as f:
            return f.read()

    def lin(self, addr, n):
        """Reads through a cache of whole pages while `pages` is a dict:
        only while the machine stays paused."""
        if self.pages is None:
            return self.read(addr, n)
        out = b""
        while n > 0:
            page = addr & ~0xFFF
            if page not in self.pages:
                self.pages[page] = self.read(page, 0x1000)
            take = min(n, page + 0x1000 - addr)
            out += self.pages[page][addr - page : addr - page + take]
            addr, n = addr + take, n - take
        return out

    def d(self, addr):
        return struct.unpack("<I", self.lin(addr, 4))[0]

    def cstr(self, addr, n=64):
        return self.lin(addr, n).split(b"\0")[0].decode("latin1")

    def seq(self):
        return self.get("/api/status")["seq"]

    def wait(self, after, ms):
        return self.get("/api/control/wait?after=%d&timeout_ms=%d" % (after, ms))

    def stop(self):
        if self.child.poll() is None:
            try:
                self.post("/api/control/quit")
                self.child.wait(30)
            except Exception:  # End it through its handle below.
                pass
        if self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(10)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()


def notepads(emu):
    v = emu.get("/api/win9x")
    check(v.get("found") is True, "a Windows 9x is found")
    pads = [p for p in v["processes"] if p["name"] == "NOTEPAD.EXE"]
    check(len(pads) == 2, "two NOTEPAD.EXE processes are listed")
    detail("version", v.get("version"), "Notepads", [(p["id"], p["pdb"]) for p in pads])
    return v, pads


def kernel32(v):
    return [m for p in v["processes"] for m in p["modules"] if m["name"] == "KERNEL32.DLL"][0]


def module_table(emu, v):
    """Where KERNEL32's image points to the module table: the first double
    word whose table has an IMTE with KERNEL32's base and name. Returns
    that place and the image."""
    k32 = kernel32(v)
    base, size = int(k32["base"], 16), int(k32["size"], 16)
    emu.pages = {}
    try:
        image = emu.lin(base, size)
        return find_table(emu, base, image), image
    finally:
        emu.pages = None


def find_table(emu, base, image):
    if emu.table_place is not None:
        return emu.table_place
    for i in range(0, len(image), 4):
        t = struct.unpack_from("<I", image, i)[0]
        if t < 0x80000000 or t & 3 or t >= 0xFFFC0000:
            continue
        raw = emu.lin(t, 4 * 64)
        for j in range(64):
            m = struct.unpack_from("<I", raw, 4 * j)[0]
            if m < 0x80000000 or m & 3 or m >= 0xFFFF0000:
                continue
            imte = emu.lin(m, 0x28)
            if struct.unpack_from("<I", imte, 0x24)[0] != base:
                continue
            if emu.cstr(struct.unpack_from("<I", imte, 0x10)[0], 16) == "KERNEL32.DLL":
                emu.table_place = base + i
                return emu.table_place
    return None


def export(emu, v, module, name):
    """The address of an export, from the copy of the module's NT headers
    that its IMTE points to (04h), and its base (24h)."""
    place, _ = module_table(emu, v)
    if place is None:
        return None
    emu.pages = {}
    try:
        return find_export(emu, emu.d(place), module, name)
    finally:
        emu.pages = None


def find_export(emu, table, module, name):
    for i in range(256):
        imte = emu.d(table + 4 * i)
        if imte < 0x80000000 or emu.cstr(emu.d(imte + 0x10), 16) != module:
            continue
        base, nt = emu.d(imte + 0x24), emu.d(imte + 4)
        ed = base + emu.d(nt + 0x78)
        count = emu.d(ed + 0x18)
        funcs, names, ords = (base + emu.d(ed + off) for off in (0x1C, 0x20, 0x24))
        for k in range(count):
            if emu.cstr(base + emu.d(names + 4 * k)) == name:
                ordinal = struct.unpack("<H", emu.lin(ords + 2 * k, 2))[0]
                return base + emu.d(funcs + 4 * ordinal)
    return None


def current_and_tib(emu):
    """KERNEL32's current process, and the process of the thread's TIB
    (FS:[30h]) at ring 3 in 32-bit code."""
    reg = emu.get("/api/registers")
    s = reg["system"]
    tib = None
    if s["cpl"] == 3 and s.get("code32"):
        tib = "%08X" % emu.d(int(s["segments"]["fs"]["base"], 16) + 0x30)
    return emu.get("/api/win9x")["current"], tib, int(reg["esp"], 16)


def run_scoped(emu):
    v, pads = notepads(emu)
    a, b = pads
    tm = export(emu, v, "USER32.DLL", "TranslateMessage")
    check(tm is not None, "TranslateMessage is found in USER32's exports")
    if tm is None:
        return
    detail("TranslateMessage %08X" % tm)
    emu.req("DELETE", "/api/breakpoints")
    r = emu.post("/api/breakpoints", {"addr": "lin:%08X" % tm, "process": a["id"]})
    check(r.get("breakpoints") == ["lin:%08X@%s" % (tm, a["id"])],
          "the breakpoint is listed with its process")
    # The second Notepad has the focus, so typing goes to it.
    s0 = emu.seq()
    emu.post("/api/control/resume")
    emu.post("/api/input/type?wait=false", {"text": "typed into the second"})
    st = emu.wait(s0, 15000)
    check(st.get("reason") != "breakpoint",
          "typing into the second Notepad doesn't stop at the first's breakpoint in 15 s")
    emu.post("/api/control/pause")

    emu.req("DELETE", "/api/breakpoints")
    emu.post("/api/breakpoints", {"addr": "lin:%08X" % tm})
    s0 = emu.seq()
    emu.post("/api/control/resume")
    emu.post("/api/input/type?wait=false", {"text": "x"})
    st = emu.wait(s0, 15000)
    current, tib, esp = current_and_tib(emu)
    check(st.get("reason") == "breakpoint" and current == b["id"],
          "the same address with no process stops the second Notepad")
    check(tib == b["pdb"], "FS:[30h] agrees with KERNEL32's current process")
    ret = emu.d(esp)
    detail("return address %08X" % ret)
    emu.req("DELETE", "/api/breakpoints")

    # The return address of the message loop's call to TranslateMessage
    # is NOTEPAD.EXE's own code, at the same address in both Notepads.
    want = "lin:%08X@%s" % (ret, a["id"])
    r = emu.post("/api/breakpoints", {"addr": "lin:%08X" % ret, "process": a["id"]})
    check(r.get("breakpoints") == [want], "a breakpoint in NOTEPAD.EXE's code is set for the first")
    s0 = emu.seq()
    emu.post("/api/control/resume")
    emu.post("/api/input/type?wait=false", {"text": "more"})
    st = emu.wait(s0, 15000)
    check(st.get("reason") != "breakpoint",
          "the second Notepad runs through that address without a stop in 15 s")
    emu.post("/api/control/pause")
    s0 = emu.seq()
    emu.post("/api/control/resume")
    emu.post("/api/input/key?wait=false", {"key": "tab", "mods": ["alt"]})
    st = emu.wait(s0, 20000)
    current, tib, _ = current_and_tib(emu)
    check(st.get("reason") == "breakpoint" and current == a["id"] and tib == a["pdb"],
          "after Alt+Tab the breakpoint stops the first Notepad")
    check(st.get("breakpoint") == want, "the stop names the breakpoint with its process")
    dis = emu.get("/api/disasm?addr=lin:%08X&count=1&format=json" % ret)
    check(dis["rows"][0].get("breakpoint") is True, "/api/disasm marks the breakpoint's row")
    rs = emu.get("/api/win9x/resolve?addr=lin:%08X" % ret)
    check(rs.get("module") == "NOTEPAD.EXE" and rs.get("process") == a["id"],
          "/api/win9x/resolve names NOTEPAD.EXE in the first Notepad")

    v = emu.get("/api/win9x")
    mods = [p for p in v["processes"] if p["id"] == a["id"]][0]["modules"]
    compared = 0
    for m in mods:
        base = int(m["base"], 16)
        if emu.lin(base, 2) != b"MZ":
            detail(m["name"], "header page not present")
            continue
        nt = base + emu.d(base + 0x3C)
        size, entry = emu.d(nt + 0x50), emu.d(nt + 0x28)
        same = m["size"] == "%08X" % size and m["entry"] == ("%08X" % (base + entry) if entry else None)
        check(same, "%s's size and entry match its PE header in memory" % m["name"])
        compared += 1
    check(any(m["name"] == "KERNEL32.DLL" for m in mods) and compared >= 1,
          "at least KERNEL32's header was compared")
    print("modules compared with their header: %d of %d" % (compared, len(mods)))
    emu.req("DELETE", "/api/breakpoints")


def run_ended(emu):
    v, pads = notepads(emu)
    b = pads[1]
    pdb = int(b["pdb"], 16)
    check(emu.lin(pdb, 1)[0] == PDB_TYPE[v["version"]],
          "the second Notepad's process database has the type byte of Windows %s" % v["version"])
    # NOTEPAD.EXE's entry point, which runs only at the start, so the
    # breakpoint doesn't stop the second Notepad on its way out.
    entry = int([m for m in b["modules"] if m["name"] == "NOTEPAD.EXE"][0]["entry"], 16)
    want = "lin:%08X@%s" % (entry, b["id"])
    r = emu.post("/api/breakpoints", {"addr": "lin:%08X" % entry, "process": b["id"]})
    check(r.get("breakpoints") == [want], "a breakpoint is set for the second Notepad")
    s0 = emu.seq()
    emu.post("/api/control/resume")
    emu.post("/api/input/key?wait=false", {"key": "f4", "mods": ["alt"]})
    deadline = time.monotonic() + 60
    while time.monotonic() < deadline:
        time.sleep(1)
        names = [p["id"] for p in emu.get("/api/win9x")["processes"]]
        if b["id"] not in names and not emu.get("/api/breakpoints")["breakpoints"]:
            break
    emu.post("/api/control/pause")
    v = emu.get("/api/win9x")
    check(b["id"] not in [p["id"] for p in v["processes"]], "Alt+F4 ends the second Notepad")
    check(emu.get("/api/breakpoints")["breakpoints"] == [], "its breakpoint is gone")
    j = emu.get("/api/journal?after=%d" % s0)
    gone = [e for e in j.get("entries") or [] if e.get("type") == "breakpoint_removed"]
    check(any(e.get("addr") == want and e.get("process_ended") is True for e in gone),
          "the journal has breakpoint_removed with process_ended for it")
    check(emu.lin(pdb, 1)[0] == 0, "its freed process database reads 0 in its type byte")


def run_count(emu):
    v, _ = notepads(emu)
    place, image = module_table(emu, v)
    check(place is not None, "KERNEL32's image points to the module table")
    base = int(kernel32(v)["base"], 16)
    before = image[: place - base]
    high = sum(
        1 for i in range(0, len(before), 4)
        if (x := struct.unpack_from("<I", before, i)[0]) >= 0xFFFC0000 and x & 3 == 0
    )
    print("aligned double words at FFFC0000h or above before the module table's pointer: %d" % high)


def run_repeat(emu):
    """Alt+Tab with a breakpoint on TranslateMessage scoped to the first
    Notepad, and three stops."""
    v, pads = notepads(emu)
    a = pads[0]
    tm = export(emu, v, "USER32.DLL", "TranslateMessage")
    emu.post("/api/breakpoints", {"addr": "lin:%08X" % tm, "process": a["id"]})
    emu.post("/api/input/key", {"key": "tab", "mods": ["alt"]})
    stops = []
    for _ in range(3):
        s0 = emu.seq()
        emu.post("/api/control/resume")
        st = emu.wait(s0, 120000)
        s = emu.get("/api/status")
        current = emu.get("/api/win9x")["current"]
        stops.append((st.get("reason"), st.get("icount"), s["activity"]["emulated_ns"], current))
    check(all(r == "breakpoint" and c == a["id"] for r, _, _, c in stops),
          "three stops at the breakpoint, all in the first Notepad")
    detail(stops)
    return [(i, ns) for _, i, ns, _ in stops]


def main():
    global verbose
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("checks", nargs="*", choices=CHECKS, default=[])
    parser.add_argument("--setup", required=True, choices=sorted(DRIVES))
    parser.add_argument("--exe", required=True, type=pathlib.Path)
    parser.add_argument("--work", required=True, type=pathlib.Path)
    parser.add_argument("--state", required=True, type=pathlib.Path)
    parser.add_argument("--arg", action="append", default=[], metavar="KEY=PATH")
    parser.add_argument("-v", action="store_true")
    options = parser.parse_args()
    verbose = options.v
    checks = options.checks or list(CHECKS)
    try:
        options.args = {}
        for text in options.arg:
            key, equals, path = text.partition("=")
            if not equals or not path:
                raise Refused(f"--arg {text} isn't KEY=PATH")
            options.args[key] = pathlib.Path(path).resolve()
        need = {key for _, key, _ in DRIVES[options.setup]}
        if set(options.args) != need:
            raise Refused(f"--setup {options.setup} takes --arg {', '.join(sorted(need))}")
        for name in ("exe", "work", "state"):
            path = getattr(options, name).resolve()
            if not path.exists():
                raise Refused(f"--{name} {path} doesn't exist")
            setattr(options, name, path)
        files = json.loads((HERE / "files.json").read_text(encoding="utf-8"))["args"]
        for key, path in options.args.items():
            got = hash_file(path)
            if got != files[key]["."]:
                raise Refused(f"--arg {key}: XXH3-128 {got}, files.json has {files[key]['.']}")
        for name in checks:
            if name == "repeat":
                for n in ("repeat-1", "repeat-2"):
                    if (options.work / n).exists():
                        raise Refused(f"{options.work / n} exists")
            elif (options.work / name).exists():
                raise Refused(f"{options.work / name} exists")
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20

    try:
        run_checks(options, checks)
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20
    print("ALL PASS" if not failed else "SOME FAILED")
    return 1 if failed else 0


def run_checks(options, checks):
    runs = {"scoped": run_scoped, "ended": run_ended, "count": run_count}
    for name in checks:
        print(f"== {name}", flush=True)
        if name == "repeat":
            got = []
            for n in ("repeat-1", "repeat-2"):
                emu = Emulator(options, options.work / n, deterministic=True)
                try:
                    got.append(run_repeat(emu))
                finally:
                    emu.stop()
            check(got[0] == got[1], "both runs stop at the same instruction counts and times")
            continue
        emu = Emulator(options, options.work / name, deterministic=False)
        try:
            runs[name](emu)
        finally:
            emu.stop()


if __name__ == "__main__":
    sys.exit(main())
