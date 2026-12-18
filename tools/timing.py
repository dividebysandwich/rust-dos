#!/usr/bin/env python3
"""Timing runs of two rust-dos builds, main and a branch, on Windows.

    python -I -B -X utf8 tools/timing.py [FOLDERS] prepare SESSION SCENE SIDE
    python -I -B -X utf8 tools/timing.py [FOLDERS] pin SCENE
    python -I -B -X utf8 tools/timing.py [FOLDERS] trial SESSION SCENE
    python -I -B -X utf8 tools/timing.py [FOLDERS] run [RUN OPTIONS] SESSION SCENE...

  prepare  plays the scene's plan and saves SIDE's state (a shared hold)
  pin      fixes every input of the scene, once
  trial    both builds for a few seconds, with no figures (a shared hold)
  run      the timing (one exclusive hold a pair); with --first-pair, one
           pair of each scene, the branch first, whatever the scene's mode

FOLDERS are --work DIR (or RUST_DOS_TIMING_DIR), with the scenes in
DIR/scenes, the runs' folders in DIR/live and the sessions in DIR/out.
--scenes, --live and --out (or RUST_DOS_TIMING_SCENES, _LIVE and _OUT)
name one of them elsewhere. RUN OPTIONS are --other-cpu CORES (or
RUST_DOS_TIMING_OTHER_CPU, by default 0.5), --settle SECONDS (or
RUST_DOS_TIMING_SETTLE, by default 120), --quiet-flag FILE (or
RUST_DOS_QUIET_FLAG) and --first-pair. docs/timing-tool.md describes
the scenes, the steps and the rules.

A failed check ends the session, nothing is moved after a failure, and
no process is ended but this script's own children. A pair in which the
other processes used more processor time than --other-cpu allows isn't
counted and is run again, at most MAX_RERUNS times a scene. The rules
are in judge_check, judge_series and verdict. It needs Python 3.11 and
64-bit Windows, and the run lock's rust-dos-lock on PATH.
"""

import argparse
import ctypes
import hashlib
import http.client
import json
import math
import os
import re
import shutil
import stat
import statistics
import struct
import subprocess
import sys
import time

SELF = os.path.abspath(__file__)
LOCK_WAIT, GAP, POLL, LOOK = 300, 5, 0.25, 1.0  # s; LOOK: between process lists in a window
TRIAL = (2000, 3000)  # ms: the warm-up and window of a trial
LATE_NS, WAIT_MS = 200_000_000, 590_000
LOCKS = 0x60  # Caps Lock and Num Lock in the byte at phys:417
LIMIT, FULL_SPEED, CLOCK = 2.0, 0.995, 0.5  # %, emulated s per host s, s
OTHER_CPU, SETTLE, MAX_RERUNS = 0.5, 120, 3  # cores, s, pairs a scene
SHOWN_CPU = 0.05  # s: a process that used less in a window is only summed
# The settle time's limits (settle()): the share of --other-cpu that the
# other processes may use in it, the processor time that one process
# started in it may use, and how much longer than --settle it may wait
# for a quiet stretch.
SETTLE_SHARE, NEW_CPU, SETTLE_MORE = 0.8, 1.0, 600  # -, s, s
THREADS = "RUST_DOS_VOODOO_THREADS"
LOCK_ENV = {"RUST_DOS_RUN_LOCK_HELD", "RUST_DOS_RUN_LOCK_DIR"}
PAIRS, T = 6, {4: 3.182, 6: 2.571, 8: 2.365}  # t of a 95% interval for n pairs
KEYS = {"builds", "cycles", "start_time", "mode", "measure", "warm_ms", "window_ms",
        "limit_s", "status", "work", "differences", "frame_limit", "reaches", "env",
        "env_reason", "files", "save_ms"}
LIMITS = """Limits of these results:
- One pair at -2% or better is only an indication.
- "check" looks at its pairs up to three times, so a wrong answer is more likely than one 95% \
interval suggests."""
# A first pair's limits in place of the two above.
FIRST_LIMITS = """Limits of these results:
- A first pair is one pair, the branch first: only an indication, with the drift between its two \
runs counting for the branch."""
LIMITS_REST = """
- A pair over the other processes' limit was run again. Leaving it out assumes that the other \
processes' load doesn't depend on the build.
- The record of other processes misses what starts and ends between two looks (1 s), though \
the limit counts its processor time. The disk's load isn't checked.
- The clock check may miss a sleep. No sleep was detected, which isn't the same as no sleep.
- A slower result has to be explained or fixed, even when it isn't over 2%."""

# The folders of the scenes, the runs and the sessions. main() or a job
# sets them.
DIRS = {"scenes": None, "live": None, "out": None}


class Stop(Exception):
    pass


# ---- files -----------------------------------------------------------------

def sha(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read_json(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def save_new(path, data):
    with open(path, "xb") as f:
        f.write(data if isinstance(data, bytes) else json.dumps(data, indent=1).encode())


def replace(path, value):
    save_new(path + ".new", value)
    os.replace(path + ".new", path)


def plain(path):
    st = os.lstat(path)
    if stat.S_ISLNK(st.st_mode) or getattr(st, "st_file_attributes", 0) & 0x400:
        raise Stop("a link: %s" % path)  # 0x400 is a junction or another reparse point
    return path


def contents(root):
    """Every file's hash and every folder in `root`. A link is a Stop."""
    def fail(e):
        raise e
    out = {}
    for folder, dirs, files in os.walk(plain(root), onerror=fail):
        for name in dirs + files:
            path = plain(os.path.join(folder, name))
            out[os.path.relpath(path, root).replace("\\", "/")] = (
                None if name in dirs else sha(path))
    return out


def note_stop(folder, text):
    with open(folder + "/stopped.txt", "a", encoding="utf-8", newline="\n") as f:
        f.write("%s %s\n" % (time.strftime("%Y-%m-%d %H:%M:%S"), text))


def folders(work=None, scenes=None, live=None, out=None):
    """The three folders: each one given, else from its variable, else in
    the work folder."""
    work = work or os.environ.get("RUST_DOS_TIMING_DIR")
    found = {}
    for name, given in (("scenes", scenes), ("live", live), ("out", out)):
        path = given or os.environ.get("RUST_DOS_TIMING_" + name.upper())
        if not path and not work:
            raise Stop("no folder for %s: give --work or RUST_DOS_TIMING_DIR" % name)
        found[name] = os.path.abspath(path or os.path.join(work, name)).replace("\\", "/")
    if len(set(found.values())) != 3:
        raise Stop("the scenes, live and out folders have to differ")
    return found


# ---- scenes ----------------------------------------------------------------

def name_ok(name):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", name):
        raise Stop("not a name: %r" % name)
    return name


def home_of(name):
    return "%s/%s" % (DIRS["scenes"], name_ok(name))


def check_scene(s):
    if set(s) != KEYS:
        raise Stop("the scene's fields differ: %s" % sorted(set(s) ^ KEYS))
    if s["mode"] not in ("check", "series") or s["measure"] not in ("speed", "cpu") \
            or set(s["builds"]) != {"main", "branch"}:
        raise Stop("a bad mode, measure or builds")
    if any(type(s[k]) is not int or s[k] <= 0
           for k in ("cycles", "warm_ms", "window_ms", "limit_s", "save_ms")):
        raise Stop("a number of the scene isn't a whole number above 0")
    f = s["frame_limit"]
    if set(f) != {"what", "below"} or not f["what"] or not s["reaches"] \
            or (s["measure"] == "speed" and not f["below"]):
        raise Stop("the frame limit or the code it reaches isn't described, or speed can't be used")
    if not s["status"] or not s["work"] or "icount" not in s["work"]:
        raise Stop("no status values, or no icount in work")
    for k, limit in s["work"].items():
        if limit is not None and not (type(limit) in (int, float) and 0 < limit <= 1):
            raise Stop("%s: a work limit is over 0 and at most 1 %%, or null" % k)
    names = {k.upper() for k in s["env"]}
    if any(not k.startswith("RUST_DOS_") or "RUN_LOCK" in k for k in names):
        raise Stop("a scene only sets RUST_DOS_ variables, and not the lock's")
    if THREADS in names and not s["env_reason"]:
        raise Stop("%s needs a reason" % THREADS)
    return s


def scene_of(name):
    return check_scene(read_json(home_of(name) + "/scene.json"))


def plan_stops(plan, s):
    """The stops before save_ms of a plan for fixtures/run.py, which
    `prepare` plays at the plan's cycles. Its drives, setups and answers
    aren't used: save.conf is the configuration."""
    if type(plan.get("cycles")) is not int or plan["cycles"] <= 0 \
            or plan.get("start_time") != s["start_time"]:
        raise Stop("the plan's cycles aren't a whole number above 0, "
                   "or its start time isn't the scene's")
    if not isinstance(plan.get("stops"), list):
        raise Stop("the plan has no stops")
    settle = plan.get("click_settle_ms", 0)
    if type(settle) is not int or settle < 0:
        raise Stop("the plan's click_settle_ms isn't a whole number, 0 or more")
    out, last, down = [], 0, set()
    for stop in plan["stops"]:
        if "break" in stop:
            raise Stop("a plan can't have a break stop before save_ms")
        if set(stop) - {"shot", "input"} != {"ms"} or type(stop["ms"]) is not int \
                or stop["ms"] <= last:
            raise Stop("not a stop, or not after %d: %s" % (last, stop))
        last = stop["ms"]
        if last >= s["save_ms"]:
            break
        if "input" in stop and not (isinstance(stop["input"], list) and stop["input"]):
            raise Stop("the input at %d isn't a list of events" % last)
        for e in stop.get("input", ()):
            if str(e.get("key")).lower() in ("capslock", "numlock") or "scancode" in e:
                raise Stop("a plan can't press Caps Lock or Num Lock, or use scancode")
            if e.get("type") == "key":
                keys = {("key", k.lower()) for k in [e["key"], *e.get("mods", ())]}
            elif e.get("type") == "mouse":
                keys = ({("button", e.get("button", "left"))}
                        if e.get("action", "move") != "move" else set())
            else:
                continue
            # A press or a click ends with the key or button up.
            down = down | keys if e.get("action") == "down" else down - keys
        out.append(stop)
    if down:
        raise Stop("still held at save_ms: %s" % sorted(down))
    return out


MOVE_FIELDS = ("x", "y", "dx", "dy", "coords")


def settled(events, settle):
    """fixtures/run.py's settled(): each click or down that moves the
    pointer and gives no settle_ms of its own goes as the move, a wait of
    `settle` ms (the plan's click_settle_ms) if that isn't 0, and the
    press with no move. A plan without click_settle_ms presses in the
    frame of the move, as it was recorded, on builds from before the
    debug server let the pointer rest by itself too: they refuse
    settle_ms."""
    out = []
    for e in events:
        if e.get("type") != "mouse" or e.get("action") not in ("click", "down") \
                or "settle_ms" in e or not any(k in e for k in ("x", "dx", "dy")):
            out.append(e)
            continue
        out.append(dict({"type": "mouse", "action": "move"},
                        **{k: v for k, v in e.items() if k in MOVE_FIELDS}))
        if settle:
            out.append({"type": "wait", "ms": settle})
        out.append({k: v for k, v in e.items() if k not in MOVE_FIELDS})
    return out


def base_inputs(name):
    """The scene's inputs, without what `prepare` makes."""
    home, s = home_of(name), scene_of(name)
    plan_stops(read_json(home + "/plan.json"), s)
    names = ("scene.json", "time.conf", "save.conf", "plan.json")
    out = {"files": {n: sha("%s/%s" % (home, n)) for n in names},
           "seed": contents(home + "/seed"), "builds": {}}
    for side, b in s["builds"].items():
        got = {"exe": sha(b["exe"]), "sdl3": sha(os.path.dirname(b["exe"]) + "/SDL3.dll")}
        if got != {k: b.get(k + "_sha256") for k in got}:
            raise Stop("%s's program or SDL3.dll has another hash" % side)
        out["builds"][side] = got
    out["sizes"] = {p: [os.stat(p).st_size, os.stat(p).st_mtime_ns] for p in s["files"]}
    return out


def all_inputs(name):
    base = base_inputs(name)
    out = dict(base, states={})
    for side in ("main", "branch"):
        made = "%s/states/%s" % (home_of(name), side)
        if read_json(made + "/inputs.json") != base:
            raise Stop("%s's state was made from other inputs" % side)
        out["states"][side] = {"state": sha(made + "/scene.state"),
                               "seed": contents(made + "/seed")}
    return out


def check_pins(name):
    pins = read_json(home_of(name) + "/pins.json")
    if all_inputs(name) != pins:
        raise Stop("%s's inputs aren't the pinned ones" % name)
    return pins


# ---- the PC ----------------------------------------------------------------

def clocks():
    k, t = ctypes.WinDLL("kernelbase"), [ctypes.c_ulonglong(), ctypes.c_ulonglong()]
    for f, x in zip((k.QueryInterruptTime, k.QueryUnbiasedInterruptTime), t):
        f.restype = None
        f(ctypes.byref(x))
    return {"wall": time.time(), "with_sleep": t[0].value / 1e7, "without": t[1].value / 1e7}


def check_clocks(first, last, now):
    slept = (now["with_sleep"] - now["without"]) - (first["with_sleep"] - first["without"])
    moved = (now["wall"] - last["wall"]) - (now["with_sleep"] - last["with_sleep"])
    if abs(slept) > CLOCK or abs(moved) > CLOCK:
        raise Stop("a sleep was detected, or the wall clock was changed")
    return now


def times(call, handle, count, use):
    """FILETIMEs from `call`, in seconds."""
    t = [ctypes.c_ulonglong() for _ in range(count)]
    if not call(*handle, *map(ctypes.byref, t)):
        raise Stop("Windows gave no processor times")
    return [x.value / 1e7 for x in t][use]


def cpu_s(p):
    return sum(times(ctypes.windll.kernel32.GetProcessTimes,
                     [ctypes.c_void_p(int(p._handle))], 4, slice(2, 4)))


def busy_s():
    idle, kernel, user = times(ctypes.windll.kernel32.GetSystemTimes, [], 3, slice(0, 3))
    return kernel + user - idle  # the kernel time has the idle time in it


def others_busy_s():
    """The machine's busy time less this process's own. -1 is the handle
    of the calling process."""
    own = sum(times(ctypes.windll.kernel32.GetProcessTimes, [ctypes.c_void_p(-1)], 4,
                    slice(2, 4)))
    return busy_s() - own


# The fields of SYSTEM_PROCESS_INFORMATION on 64-bit Windows that
# processes() reads: the offset of the next entry, the creation time, the
# user and kernel times, the image name's length and buffer, the process
# ID and the parent's.
ENTRY = ((0, "<I"), (32, "<qqq"), (56, "<H"), (64, "<Q"), (80, "<QQ"))
BUFFER = [None]  # processes()'s, kept so that a look allocates nothing new


def parse_processes(raw, base):
    """The processes in the buffer of NtQuerySystemInformation's
    SystemProcessInformation, which was at address `base`. The idle
    process (0), whose times are the idle time, is left out."""
    out, off = [], 0
    while True:
        (step,), (start, user, kernel), (length,), (name_at,), (pid, parent) = (
            struct.unpack_from(f, raw, off + at) for at, f in ENTRY)
        if pid:
            name = (raw[name_at - base:name_at - base + length].decode("utf-16-le")
                    if name_at else "")
            out.append({"pid": pid, "parent": parent, "name": name, "start": start,
                        "cpu": (user + kernel) / 1e7})
        if not step:
            return out
        off += step


def processes():
    """Every process, from one call: no process is started to list them."""
    if ctypes.sizeof(ctypes.c_void_p) != 8:
        raise Stop("the process list needs 64-bit Python")
    query, got = ctypes.WinDLL("ntdll").NtQuerySystemInformation, ctypes.c_ulong()
    BUFFER[0] = BUFFER[0] or ctypes.create_string_buffer(1 << 20)
    while True:
        buf = BUFFER[0]
        status = query(5, buf, len(buf), ctypes.byref(got)) & 0xFFFFFFFF
        if status != 0xC0000004:  # too small
            break
        BUFFER[0] = ctypes.create_string_buffer(max(2 * len(buf), got.value + 65536))
    if status:
        raise Stop("Windows gave no process list (0x%08X)" % status)
    procs = parse_processes(ctypes.string_at(buf, got.value), ctypes.addressof(buf))
    if len({p["pid"] for p in procs}) != len(procs) \
            or os.getpid() not in {p["pid"] for p in procs}:
        raise Stop("the process list isn't whole")
    return procs


def key(p):
    return (p["pid"], p["start"])


def chain(procs, pid):
    """The process and its parents. A parent has to be older than its child."""
    by, out = {p["pid"]: p for p in procs}, []
    p = by[pid]
    while p and p not in out:
        out.append(p)
        up = by.get(p["parent"])
        p = up if up and 0 < up["start"] <= p["start"] else None
    return out


QUERY = ("[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-CimInstance Win32_Process "
         "-Filter '%s' | ForEach-Object { [pscustomobject]@{ pid = $_.ProcessId; "
         "line = $_.CommandLine; start = $(if ($_.CreationDate) "
         "{ $_.CreationDate.ToFileTimeUtc() } else { 0 }) } } | ConvertTo-Json -Compress")


def powershell(query):
    p = subprocess.Popen(["pwsh", "-NoProfile", "-NonInteractive", "-Command", query],
                         stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        out, _ = p.communicate(timeout=60)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        raise Stop("a PowerShell query took over 60 s")
    if p.returncode:
        raise Stop("a PowerShell query failed")
    return out.decode("utf-8"), p.pid


def command_lines(procs):
    """{key: command line} of the processes that still run, by PID and
    start. Windows keeps the start to the microsecond."""
    pids = sorted({p["pid"] for p in procs})
    text, _ = powershell(QUERY % " or ".join("ProcessId=%d" % pid for pid in pids))
    found = json.loads(text) if text.strip() else []
    found = found if isinstance(found, list) else [found]
    out = {}
    for p in procs:
        for f in found:
            if f["pid"] == p["pid"] and f["start"] // 10 == p["start"] // 10:
                out[key(p)] = f["line"]
    return out


def parent_of(p, seen):
    """The parent of `p` among the processes `seen`, or None when it has
    ended. A parent has to be older than its child. `seen` can hold
    processes that have ended, and Windows reuses their PIDs: of those
    with the parent's PID, the parent is the last to start before the
    child, as the others had ended when it started."""
    return max((q for q in seen.values() if q["pid"] == p["parent"]
                and 0 < q["start"] <= p["start"]), key=lambda q: q["start"], default=None)


def disturbance(seen, first, used, allowed):
    """What disturbed a settle stretch, or None: a process that started in
    it and used NEW_CPU or more, or the other processes together over the
    stretch's allowance `allowed` (s). `first` has each process's
    processor time at the stretch's start; `used` is the machine's busy
    time since then, less the tool's own."""
    cpu = {k: p["cpu"] - first.get(k, 0) for k, p in seen.items()}
    heavy = [k for k in seen if k not in first and cpu[k] >= NEW_CPU]
    if heavy:
        why = "a process that started in it used %g s of processor time or more" % NEW_CPU
    elif used > allowed:
        why = "the other processes used %.1f s of processor time, over %.1f s" % (used, allowed)
        heavy = [k for k in sorted(cpu, key=lambda k: -cpu[k]) if cpu[k] >= SHOWN_CPU][:5]
    else:
        return None
    named = []
    for k in sorted(heavy, key=lambda k: -cpu[k]):
        p, up = seen[k], parent_of(seen[k], seen)
        named.append({"name": p["name"], "pid": p["pid"], "start": p["start"],
                      "new": k not in first,
                      "parent": [up["name"], up["pid"]] if up else [None, p["parent"]],
                      "cpu_s": round(cpu[k], 3)})
    return {"why": why, "other_cpu_s": round(used, 3), "processes": named}


def told(d):
    return "; ".join("%s (%d)%s, started by %s, used %.2f s" % (
        p["name"], p["pid"], " (new)" if p["new"] else "",
        "%s (%d)" % tuple(p["parent"]) if p["parent"][0] else
        "a process that has ended (%d)" % p["parent"][1], p["cpu_s"])
        for p in d["processes"]) or "no process is named: the time was spent between two looks"


def settle(folder, seconds, other_cpu):
    """Wait for a quiet stretch of `seconds` before the first pair. It's
    judged by processor time, not by which processes start: a stretch is
    disturbed when a process that started in it uses NEW_CPU or more, or
    when the other processes together use more than SETTLE_SHARE of
    `other_cpu` over it. Short commands, a loop's `sleep` and Windows'
    own small tasks pass. A disturbance starts the stretch again, and
    once no quiet stretch can end within `seconds` + SETTLE_MORE the
    session stops, naming the last disturbance with its parents' command
    lines."""
    # The stretch and the deadline are host time, not a count of looks, as
    # each look takes time of its own on top of POLL.
    allowed, most, deadline = SETTLE_SHARE * other_cpu * seconds, seconds + SETTLE_MORE, None
    found, record = [], {
        "seconds": seconds, "other_cpu_limit": SETTLE_SHARE * other_cpu,
        "new_process_cpu_s": NEW_CPU, "most_s": most}
    ever = {}  # every process seen, for the parents' command lines
    while True:
        procs, busy, began = processes(), others_busy_s(), time.monotonic()
        deadline = began + most if deadline is None else deadline
        if began + seconds > deadline:
            break  # a whole stretch no longer fits before the deadline
        seen, first = {key(p): p for p in procs}, {key(p): p["cpu"] for p in procs}
        while True:
            time.sleep(POLL)
            procs, used, now = processes(), others_busy_s() - busy, time.monotonic()
            seen.update((key(p), p) for p in procs)
            ever.update(seen)
            d = disturbance(seen, first, used, allowed)
            if d:
                found.append(dict(d, after_s=round(now - began, 2)))
                print("settle: %s: %s. Starting the %d s again."
                      % (d["why"], told(d), seconds), flush=True)
                break
            if now - began >= seconds:
                save_new(folder + "/settle.json", dict(record, quiet=True, disturbances=found))
                return found
    last = found[-1] if found else {"why": "no stretch ended", "processes": []}
    try:
        ups = [parent_of(ever[(p["pid"], p["start"])], ever) for p in last["processes"]]
        lines = command_lines([up for up in ups if up]) if any(ups) else {}
    except Stop as e:
        lines = {}
        last["command_lines_error"] = str(e)
    last["parent_command_lines"] = sorted({(k[0], v) for k, v in lines.items()})
    save_new(folder + "/settle.json", dict(record, quiet=False, disturbances=found))
    raise Stop("no quiet %d s in %d s. The last disturbance: %s: %s. Parents' command lines: %s"
               % (seconds, most, last["why"], told(last),
                  "; ".join("%d: %s" % x for x in last["parent_command_lines"]) or "none"))


class Watch:
    """The other processes in a timed window: which started or ended in
    it, and how much processor time each used. Only names are kept, no
    command lines."""

    def __init__(self, emulator):
        self.emulator, self.first, self.seen, self.last = emulator, None, {}, set()

    def see(self, procs):
        now = {key(p): p for p in procs}
        if self.first is None:
            self.first = now
        for k, p in now.items():
            self.seen.setdefault(k, dict(p))["cpu"] = p["cpu"]
        self.last = set(now)

    def report(self):
        def name_of(p):
            up = parent_of(p, self.seen)
            return up["name"] if up else None

        used, out = {}, {"started": [], "ended": [], "cpu": []}
        for k, p in self.seen.items():
            if p["pid"] == self.emulator:
                continue
            used[k] = round(p["cpu"] - (self.first[k]["cpu"] if k in self.first else 0), 3)
            if k not in self.first:
                out["started"].append([p["name"], p["pid"], name_of(p),
                                       used[k]])
            if k not in self.last:
                out["ended"].append([p["name"], p["pid"], used[k]])
        for k, s in sorted(used.items(), key=lambda x: -x[1]):
            if s >= SHOWN_CPU:
                out["cpu"].append([self.seen[k]["name"], k[0], s])
        out["cpu_s"] = round(sum(used.values()), 3)
        return out


# ---- the emulator ----------------------------------------------------------

class Server:
    """Sends each request once, and nothing after one has failed."""

    def __init__(self, port, deadline):
        self.port, self.deadline, self.failed = port, deadline, False

    def ask(self, method, path, body=None, limit=30):
        left = self.deadline - time.monotonic()
        if self.failed or left <= 0:
            raise Stop("%s %s: not sent (an earlier failure, or the run's limit)" % (method, path))
        self.failed = True
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=min(limit, left))
        try:
            c.request(method, path, None if body is None else json.dumps(body),
                      {"Connection": "close", "Content-Type": "application/json"})
            r = c.getresponse()
            chunked, data = r.chunked, r.read()
            if r.status != 200 or not (chunked or r.getheader("Content-Length") == str(len(data))):
                raise Stop("%s %s: code %d, or a cut-off reply: %r"
                           % (method, path, r.status, data[:200]))
        except (OSError, http.client.HTTPException) as e:
            raise Stop("%s %s: %s: %s" % (method, path, type(e).__name__, e)) from e
        finally:
            c.close()
        self.failed = False
        return data

    def json(self, method, path, body=None, limit=30):
        try:
            value = json.loads(self.ask(method, path, body, limit))
        except ValueError as e:
            value = e
        if not isinstance(value, dict):
            self.failed = True
            raise Stop("%s %s: not a JSON object" % (method, path))
        return value


def find_port(text):
    found = re.findall(rb"(?m)^\[DEBUG\] Debug server listening on "
                       rb"http://127\.0\.0\.1:([1-9]\d{0,4})/\r?\n", text)
    if len(found) > 1:
        raise Stop("more than one address")
    return int(found[0]) if found else None


def wait_port(p, home, deadline):
    while True:
        with open(home + "/stdout.txt", "rb") as f:
            port = find_port(f.read())
        if p.poll() is not None or time.monotonic() > deadline:
            raise Stop("the emulator ended, or gave no address in time")
        if port:
            owner, _ = powershell("(Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 "
                                  "-LocalPort %d).OwningProcess" % port)
            if owner.split() != [str(p.pid)]:
                raise Stop("port %d isn't our emulator's" % port)
            return port
        time.sleep(POLL)


def field(value, path):
    for k in path.split("."):
        if not isinstance(value, dict) or k not in value:
            raise Stop("the reply has no %s" % path)
        value = value[k]
    return value


def check_setup(s, status, stats):
    wrong = [k for k, want in dict(s["status"], **{"video.fps_cap": None}).items()
             if type(field(status, k)) is not type(want) or field(status, k) != want]
    if wrong or stats.get("audio_driver") != "wasapi":
        raise Stop("not as the scene says, or not WASAPI: %s" % wrong)


def check_load(s, reply):
    # A load that found no differences leaves the field out.
    if reply.get("differences", []) != s["differences"] or reply.get("warnings") \
            or reply.get("missing"):
        raise Stop("the load's answer isn't the expected one: %s" % json.dumps(
            {k: reply.get(k) for k in ("differences", "warnings", "missing")}))


def locks(server):
    got = server.json("GET", "/api/memory?addr=phys:417&len=1&format=json").get("hex")
    if not isinstance(got, str) or not re.fullmatch("[0-9A-F]{2}", got):
        raise Stop("the lock byte can't be read")
    return int(got, 16)


def clear_locks(server):
    """Turn off Caps Lock and Num Lock, which come from the host, as
    fixtures/run.py does. Returns the emulated time."""
    before, byte = field(server.json("GET", "/api/status"), "activity.emulated_ns"), locks(server)
    server.json("PUT", "/api/memory",
                {"addr": "phys:417", "hex": "%02X" % (byte & ~LOCKS), "expect": "%02X" % byte})
    if locks(server) & LOCKS \
            or field(server.json("GET", "/api/status"), "activity.emulated_ns") != before:
        raise Stop("the locks are still on, or emulated time passed at the startup pause")
    return before


def check_inputs(server, inputs, last):
    """Save when the inputs were delivered, as fixtures/run.py does. All
    are by the save, and each one's end comes after its last key-up."""
    for entry in inputs:
        if entry["delivered_ns"] is None:
            op = server.json("GET", "/api/ops/%d" % entry["op"])
            if op.get("state") == "done":
                if field(op, "end.type") != "input_delivered":
                    raise Stop("the input's end isn't its delivery")
                entry["delivered_ns"] = field(op, "end.emu_ns")
        if last and entry["delivered_ns"] is None:
            raise Stop("the input of the stop at %d ms wasn't delivered before the save"
                       % entry["ms"])


def save_state(server, s, name, home):
    """Play the plan's stops before save_ms, and save there."""
    if server.json("GET", "/api/control/wait?timeout_ms=20000").get("reason") != "startup":
        raise Stop("there was no startup pause")
    first = server.json("GET", "/api/status")
    if first.get("paused") is not True \
            or field(first, "deterministic.start_time") != s["start_time"]:
        raise Stop("not paused at power-on, or another start time")
    cleared, stops, inputs = clear_locks(server), [], []
    plan = read_json(home_of(name) + "/plan.json")
    settle = plan.get("click_settle_ms", 0)
    for stop in plan_stops(plan, s) + [{"ms": s["save_ms"]}]:
        t = stop["ms"]
        op = server.json("POST", "/api/control/resume", {"until_ms": t}).get("op")
        r = server.json("GET", "/api/control/wait?op=%d&timeout_ms=%d" % (op, WAIT_MS), limit=660)
        at = server.json("GET", "/api/status")
        ns = field(at, "activity.emulated_ns")
        if r.get("reason") != "time" or at.get("paused") is not True \
                or not 0 <= ns - t * 1_000_000 <= LATE_NS:
            raise Stop("the stop at %d ms isn't there" % t)
        stops.append([t, ns, at["icount"]])
        check_inputs(server, inputs, t == s["save_ms"])
        if "input" in stop:
            events = settled(stop["input"], settle)
            reply = server.json("POST", "/api/input/batch?wait=false", {"events": events})
            if reply.get("held") is not True:
                raise Stop("the input of the stop at %d ms wasn't held" % t)
            inputs.append({"ms": t, "op": field(reply, "op"), "sent_ns": ns, "delivered_ns": None})
    if locks(server) & LOCKS:
        raise Stop("Caps Lock or Num Lock is on at the save")
    save_new(home + "/saved.png", server.ask("GET", "/api/screenshot"))
    server.json("POST", "/api/state/save", {"path": (home + "/scene.state").replace("/", "\\")},
                limit=660)
    return {"stops": stops, "inputs": inputs, "locks_cleared_ns": cleared}


def time_scene(p, server, s, state, home, timed):
    """The timed part. A trial makes the same calls for the processor times
    and frame.cpu_use, throws the values away and reads no host clock.
    Both record the other processes in the window."""
    server.json("POST", "/api/control/pause", {})
    check_load(s, server.json("POST", "/api/state/load", load_request(state, home), limit=660))
    t0 = field(server.json("GET", "/api/status"), "activity.emulated_ns") / 1e6
    if server.json("POST", "/api/speed", {"cycles": str(s["cycles"])}).get("cycles") \
            != str(s["cycles"]):
        raise Stop("other cycles")
    server.json("POST", "/api/fps_cap", {"fps_cap": "off"})
    server.json("POST", "/api/control/resume", {})
    warm, window = (s["warm_ms"], s["window_ms"]) if timed else TRIAL
    ends, watch, look = [], Watch(p.pid), 0
    for mark in (warm, warm + window):
        while True:
            status = server.json("GET", "/api/status")
            host = {"cpu": cpu_s(p), "wall": time.perf_counter() if timed else None,
                    "busy": busy_s()}
            ms = field(status, "activity.emulated_ns") / 1e6 - t0
            if ms >= mark or (ends and time.monotonic() >= look):
                watch.see(processes())
                look = time.monotonic() + LOOK
            if ms >= mark:
                break
            time.sleep(POLL)
        stats = server.json("GET", "/api/stats")
        check_setup(s, status, stats)
        host["cpu_use"] = field(stats, "frame.cpu_use")
        host["frames_drawn"] = status.get("activity", {}).get("frames_drawn")
        ends.append(dict(host if timed else {}, ms=ms,
                         work={k: field(status, k) for k in s["work"]}))
    save_new(home + "/end.png", server.ask("GET", "/api/screenshot"))
    return dict(measure(*ends, timed), processes=watch.report())


def measure(a, b, timed):
    emulated = (b["ms"] - a["ms"]) / 1000
    out = {"from_ms": a["ms"], "to_ms": b["ms"], "work": {
        k: ((b["work"][k] - a["work"][k]) % 2**32 if k != "icount"
            else b["work"][k] - a["work"][k]) / emulated for k in a["work"]}}
    if not all(x > 0 for x in out["work"].values()):
        raise Stop("a work counter didn't move")
    if timed:
        out["frame.cpu_use at the ends"] = [a["cpu_use"], b["cpu_use"]]
        host, cpu = b["wall"] - a["wall"], b["cpu"] - a["cpu"]
        out.update(speed=emulated / host, cpu=cpu / emulated,
                   other_cpu=(b["busy"] - a["busy"] - cpu) / host)
        if not all(math.isfinite(out[k]) and out[k] > 0 for k in ("speed", "cpu")):
            raise Stop("a measure isn't a positive number")
        first, last = a.get("frames_drawn"), b.get("frames_drawn")
        frames = (last - first if type(first) is int and type(last) is int
                  and 0 <= first <= last else None)
        out.update(host_seconds=host, host_cpu_seconds=cpu, guest_frames_drawn=frames,
                   guest_fps=frames / host if frames else None)
    return out


def environment(s, exe, saving):
    """Only the lock's and the scene's own RUST_DOS_ variables are kept, so
    the number of drawing threads is the emulator's default."""
    env = {k: v for k, v in os.environ.items()
           if k.upper() in LOCK_ENV or not k.upper().startswith(("RUST_DOS_", "SDL_"))}
    env.update(s["env"], PATH=os.path.dirname(exe) + os.pathsep + env["PATH"])
    return env if saving else dict(env, SDL_AUDIO_DRIVER="wasapi")


def state_overlays(folder):
    """The drive overlays that a state keeps beside it (scene.C.overlay),
    which states saved since #2597 have, and a load needs."""
    return sorted(f for f in os.listdir(folder)
                  if f.startswith("scene.") and f.endswith(".overlay"))


def load_request(state, home):
    """The body of the load of `state` in the run whose folder is `home`.
    A load never writes the copies of overlays beside the state: it puts
    each in a folder and mounts the drive with that. Without `overlays`
    that folder is in the system's temporary folder, which a killed
    emulator leaves behind, so each one goes in the run's folder
    (`loaded-C`), and the run's kept folder shows what it wrote."""
    body = {"path": state.replace("/", "\\")}
    letters = [f.split(".")[1] for f in state_overlays(os.path.dirname(state))]
    if letters:
        body["overlays"] = {x: ("%s/loaded-%s" % (home, x)).replace("/", "\\") for x in letters}
    return body


def one_run(folder, kind, name, side, label):
    """One emulator. After an error it's ended, and nothing is moved."""
    s, build = scene_of(name), {"control": "main"}.get(side, side)
    home = "%s/%s" % (DIRS["live"], name)
    exe, made = s["builds"][build]["exe"], "%s/states/%s" % (home_of(name), build)
    if os.listdir(plain(DIRS["live"])):
        raise Stop("something is left in %s" % DIRS["live"])
    if sha(exe) != s["builds"][build]["exe_sha256"]:
        raise Stop("%s isn't the pinned program" % exe)
    saving = kind == "prepare"
    seed = (home_of(name) if saving else made) + "/seed"
    want = contents(seed)
    if not saving and want != read_json(home_of(name) + "/pins.json")["states"][build]["seed"]:
        raise Stop("the seed isn't the pinned one")
    shutil.copytree(seed, home)
    if contents(home) != want:
        raise Stop("the new overlay isn't the pinned one")
    # The load reads the state and its overlays' copies where they are, and
    # puts the overlays in the live folder (load_request).
    state = made + "/scene.state"
    with open("%s/%s.conf" % (home_of(name), "save" if saving else "time"), "rb") as f:
        save_new(home + "/run.conf", f.read().replace(b"{live}", home.encode()))
    env = environment(s, exe, saving)
    plan_cycles = read_json(home_of(name) + "/plan.json")["cycles"]
    args = [exe, "--config", home + "/run.conf", "--log", home + "/run.log", "--hidden", "--mute",
            "--cycles", str(plan_cycles if saving else s["cycles"]),
            "--debug-server", "127.0.0.1:0"]
    args += ["--deterministic", "--start-time", s["start_time"]] if saving else ["--fps-cap", "off"]
    deadline, p = time.monotonic() + s["limit_s"], None
    try:
        with open(home + "/stdout.txt", "xb") as out:
            p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=out, stderr=out, env=env,
                                 cwd=home)
        server = Server(wait_port(p, home, deadline), deadline)
        result = (save_state(server, s, name, home) if saving else
                  time_scene(p, server, s, state, home, kind == "run"))
        if p.poll() is not None:
            raise Stop("the emulator ended by itself")
    finally:
        if p is not None and p.poll() is None:
            p.kill()
        if p is not None:
            p.wait(timeout=60)
    kept = "%s/%s" % (folder, label)
    os.rename(home, kept)
    if saving:
        os.makedirs(made)  # fails if this side already has a state
        os.mkdir(made + "/seed")
        for top in os.listdir(seed):
            copy = shutil.copytree if os.path.isdir("%s/%s" % (kept, top)) else shutil.copy2
            copy("%s/%s" % (kept, top), "%s/seed/%s" % (made, top))
        shutil.copy2(kept + "/scene.state", made + "/scene.state")
        for f in state_overlays(kept):
            shutil.copytree("%s/%s" % (kept, f), "%s/%s" % (made, f))
        save_new(made + "/stops.json", result)
        save_new(made + "/inputs.json", base_inputs(name))
    return dict(result, side=side, pid=p.pid, env_reason=s["env_reason"], cycles=s["cycles"],
                plan_cycles=plan_cycles,
                env={k: v for k, v in sorted(env.items()) if k.upper().startswith("RUST_DOS_")})


# ---- sessions --------------------------------------------------------------

def job(folder, index):
    """The runs of one hold, in a process that the lock started."""
    session = read_json(folder + "/session.json")
    DIRS.update(session["dirs"])
    j = read_json("%s/job-%02d.json" % (folder, index))
    if sha(SELF) != session["script"]:
        raise Stop("the script has changed")

    def check():
        mine = chain(processes(), os.getpid())
        if len(mine) < 3 or not mine[1]["name"].lower().startswith("rust-dos-lock") \
                or list(key(mine[2])) != session["driver"]:
            raise Stop("this job wasn't started by the lock and its session")

    check()
    runs = [one_run(folder, session["kind"], j["scene"], side, "%02d-%s" % (index, side))
            for side in j["sides"]]
    check()
    if session["kind"] == "run":
        limit = session["other_cpu_limit"]
        j["over"] = [r["side"] for r in runs if r["other_cpu"] > limit]
        j["counted"] = not j["over"]
    results = read_json(folder + "/results.json")
    results["jobs"].append(dict(j, runs=runs))
    replace(folder + "/results.json", results)


def hold(folder, index, kind, j, limit_s):
    """One job under the lock. Any exit code but 0 is a Stop."""
    save_new("%s/job-%02d.json" % (folder, index), j)
    # A venv's python.exe on Windows is a launcher that starts the base
    # interpreter as its child, which would stand between the job and the
    # lock in job()'s check. The job imports only the standard library.
    python = getattr(sys, "_base_executable", None) or sys.executable
    args = ["rust-dos-lock", "exclusive" if kind == "run" else "shared",
            "--name", os.path.basename(folder), "--wait", str(LOCK_WAIT), "--",
            python, "-I", "-B", "-X", "utf8", SELF, "job", folder, str(index)]
    with open("%s/job-%02d.out" % (folder, index), "xb") as out:
        try:
            code = subprocess.run(args, stdin=subprocess.DEVNULL, stdout=out, stderr=out,
                                  timeout=LOCK_WAIT + limit_s * len(j["sides"]) + 300).returncode
        except subprocess.TimeoutExpired:  # run() ends the lock's wrapper, which ends its job
            raise Stop("the job took too long")
    if code:
        raise Stop("the lock wasn't free in time" if code == 3 else "the job ended with %d" % code)


def raise_flag(path, folder):
    """Create the quiet flag, which agents' loops check and end on. Returns
    whether this session made it: one that was there already is someone
    else's, and stays."""
    if not path:
        return False
    try:
        with open(path, "x", encoding="utf-8") as f:
            f.write("timing session %s\n" % folder)
    except FileExistsError:
        return False
    return True


def lower_flag(path, folder):
    """Remove the flag if it's still this session's."""
    try:
        with open(path, encoding="utf-8") as f:
            ours = f.read() == "timing session %s\n" % folder
    except FileNotFoundError:
        return
    if ours:
        os.remove(path)


def session(kind, name, scenes, side=None, other_cpu=OTHER_CPU, settle_s=SETTLE, flag=None,
            first_pair=False):
    """`first_pair` times one pair of each scene and stops (next_job). It
    changes nothing of the scene, so the same pinned scene then takes its
    check or series."""
    folder = "%s/%s" % (DIRS["out"], name_ok(name))
    if first_pair and kind != "run":
        raise Stop("only a run has a first pair")
    for d in DIRS.values():
        if not os.path.isdir(d):
            raise Stop("no folder %s" % d)
    # A run's folder is renamed from live to out, which can't cross drives.
    if os.stat(DIRS["live"]).st_dev != os.stat(DIRS["out"]).st_dev:
        raise Stop("the live and out folders have to be on one drive")
    if os.path.lexists(folder) or os.listdir(plain(DIRS["live"])) \
            or len(set(scenes)) != len(scenes) or not scenes:
        raise Stop("that session exists, something is in %s, or the scenes are wrong"
                   % DIRS["live"])
    if kind == "prepare" and (side not in ("main", "branch") or os.path.lexists(
            "%s/states/%s" % (home_of(scenes[0]), side))):
        raise Stop("a bad side, or it already has a state")
    if not (math.isfinite(other_cpu) and other_cpu > 0) or settle_s < 0:
        raise Stop("the other processes' limit is over 0 cores, and the settle time 0 s or more")
    for scene in scenes:
        base_inputs(scene) if kind == "prepare" else check_pins(scene)
    own = chain(processes(), os.getpid())
    os.mkdir(folder)
    timed, flagged = kind == "run", False
    try:
        flagged = raise_flag(flag, folder) if timed else False
        save_new(folder + "/session.json", {
            "kind": kind, "scenes": scenes, "script": sha(SELF), "driver": key(own[0]),
            "dirs": DIRS, "at": time.strftime("%Y-%m-%d %H:%M:%S"),
            "other_cpu_limit": other_cpu if timed else None,
            "settle_s": settle_s if timed else None,
            "quiet_flag": [flag, flagged] if timed else None,
            "first_pair": first_pair if timed else None})
        save_new(folder + "/results.json", {"complete": False, "jobs": [], "verdicts": {}})
        if timed and settle_s:
            print("settling for %d s" % settle_s, flush=True)
            settle(folder, settle_s, other_cpu)
        first = last = clocks()
        index, verdicts = 0, {}
        for scene in scenes:
            s = scene_of(scene)
            while True:
                jobs = [j for j in read_json(folder + "/results.json")["jobs"]
                        if j["scene"] == scene]
                counted = [j for j in jobs if j.get("counted", True)]
                if len(jobs) - len(counted) > MAX_RERUNS:
                    raise Stop("%s: the other processes were over %g cores in %d pairs"
                               % (scene, other_cpu, len(jobs) - len(counted)))
                j = next_job(kind, scene, s, counted, side, first_pair)
                if j is None:
                    break
                if index:
                    time.sleep(GAP)
                last = check_clocks(first, last, clocks())
                hold(folder, index, kind, j, s["limit_s"])
                last, index = check_clocks(first, last, clocks()), index + 1
                done = read_json(folder + "/results.json")["jobs"][-1]
                if not done.get("counted", True):
                    print("%s: pair %d isn't counted, as the other processes were over %g "
                          "cores in %s's run: running it again"
                          % (scene, index - 1, other_cpu, " and ".join(done["over"])), flush=True)
            if timed:
                verdicts[scene] = verdict(s, counted, other_cpu,
                                          [j for j in jobs if not j.get("counted", True)],
                                          first_pair)
        for scene in scenes:
            base_inputs(scene) if kind == "prepare" else check_pins(scene)
        check_clocks(first, last, clocks())
        if os.listdir(DIRS["live"]):
            raise Stop("something is left in %s" % DIRS["live"])
        replace(folder + "/results.json",
                dict(read_json(folder + "/results.json"), complete=True, verdicts=verdicts))
    except BaseException as e:
        note_stop(folder, "%s: %s" % (type(e).__name__, e))
        raise
    finally:
        if flagged:
            lower_flag(flag, folder)
    for scene, v in verdicts.items():
        print("%s: %s\n%s" % (scene, v["verdict"], json.dumps(v, indent=1)))
    print((FIRST_LIMITS if first_pair else LIMITS) + LIMITS_REST if timed else
          "%s: every step passed. There are no figures." % kind)


# ---- the rules: a plus is better --------------------------------------------

def next_job(kind, scene, s, jobs, side, first_pair=False):
    """The next hold's runs, or None when the scene is done. `jobs` are
    the counted ones, so a pair that isn't counted is run again in the
    same order.

    A first pair is one real pair, whatever the scene's mode, with the
    branch first. Later runs in a session tend to read slower, so that
    drift counts for the branch: a branch that isn't ahead even so has
    lost its gain, and stops the timing, while a pair that drift put
    ahead goes on to a series, whose order and control pairs catch it."""
    if kind != "run":
        sides = [side] if kind == "prepare" else ["main", "branch"]
        return None if jobs else {"scene": scene, "sides": sides, "pair": kind}
    if first_pair:
        return None if jobs else {"scene": scene, "sides": ["branch", "main"], "pair": "real"}
    n = len(jobs)
    if s["mode"] == "series":
        if n == 2 * PAIRS:
            return None
        k = n // 2
        control = (n % 2 == 1) != (k // 2 % 2 == 1)  # the kinds' order changes every two pairs
    else:
        if n and (full_speed(s, jobs) or work_differs(s, jobs)
                  or judge_check(changes(jobs, s["measure"], "real"))):
            return None
        k, control = n, False
    sides = ["main", "control" if control else "branch"]
    return {"scene": scene, "sides": sides if k % 2 == 0 else sides[::-1],
            "pair": "control" if control else "real"}


def by_side(j):
    """(main's run, the other side's run)"""
    return sorted(j["runs"], key=lambda r: r["side"] != "main")


def changes(jobs, measure_name, pair):
    out = []
    for j in jobs:
        if j["pair"] == pair:
            a, b = (r[measure_name] for r in by_side(j))
            out.append(100 * (b / a - 1 if measure_name == "speed" else 1 - b / a))
    return out


def interval(xs):
    mean, half = statistics.mean(xs), T[len(xs)] * statistics.stdev(xs) / math.sqrt(len(xs))
    return mean, mean - half, mean + half


def against_limit(mean, low, high):
    if high < -LIMIT:
        return "over 2% slower"
    if low > -LIMIT:
        return ("slower, but not over 2%" if high < 0 else
                "not over 2% slower, but the mean is slower" if mean < 0 else
                "not over 2% slower")
    return None


def judge_check(xs):
    """The answer, or None while more pairs are needed. Pair 1 stays in."""
    if len(xs) == 1:
        return "not over 2% slower in one pair (indicative)" if xs[0] >= -LIMIT else None
    if len(xs) not in T:
        return None
    return against_limit(*interval(xs)) or ("can't tell" if len(xs) == max(T) else None)


def judge_series(real, control):
    if len(real) != PAIRS or len(control) != PAIRS:
        raise Stop("the series doesn't have all its pairs")
    mean, low, high = interval(real)
    if low > max(0, abs(statistics.mean(control))):
        return "faster"
    return against_limit(mean, low, high) or "can't tell"


def full_speed(s, jobs):
    return s["measure"] == "speed" and any(r["speed"] >= FULL_SPEED
                                           for j in jobs for r in j["runs"])


def work_differs(s, jobs):
    return sorted({k for j in jobs for k, limit in s["work"].items() if limit is not None
                   and abs(100 * (by_side(j)[1]["work"][k] / by_side(j)[0]["work"][k] - 1))
                   > limit})


def verdict(s, jobs, other_cpu, dropped, first_pair=False):
    """The answer from the counted pairs `jobs`. `dropped` are the pairs
    over the other processes' limit, of which only that is reported. A
    first pair's answer is only whether its figure is above 0."""
    runs = [r for j in jobs for r in j["runs"]]
    out = {k: s[k] for k in ("mode", "measure", "cycles", "frame_limit", "warm_ms", "window_ms",
                             "env", "env_reason")}
    out["first_pair"] = first_pair
    out["plan_cycles"] = runs[0]["plan_cycles"]
    out["other_cpu limit (cores)"] = other_cpu
    out["most other_cpu (cores)"] = max(r["other_cpu"] for r in runs)
    out["pairs not counted (other_cpu of each run)"] = [
        [[r["side"], r["other_cpu"]] for r in j["runs"]] for j in dropped]
    out["frame.cpu_use at the ends"] = [[r["side"]] + r["frame.cpu_use at the ends"] for r in runs]
    real_runs = [r for j in jobs if j["pair"] == "real" for r in j["runs"]]
    has_fps = all(r.get("guest_fps") is not None for r in real_runs)
    metrics = {}
    for side in ("main", "branch"):
        same = [r for r in real_runs if r["side"] == side]
        metrics[side] = {
            "host CPU seconds per emulated second": statistics.median(r["cpu"] for r in same),
            "game-drawn frames per wall second": (
                statistics.median(r["guest_fps"] for r in same) if has_fps else None),
        }
    out["performance by build (median of counted real runs)"] = metrics
    for name in ("speed", "cpu"):
        for pair in ("real", "control"):
            xs = changes(jobs, name, pair)
            if xs:
                out["%s, %s pairs (%%)" % (name, pair)] = {
                    "pairs": xs, "mean": statistics.mean(xs),
                    "interval": interval(xs)[1:] if len(xs) in T else None}
    real = changes(jobs, s["measure"], "real")
    other = "cpu" if s["measure"] == "speed" else "speed"
    bad = work_differs(s, jobs)
    if bad:
        out["verdict"] = "can't tell: the work differs (%s)" % ", ".join(bad)
    elif full_speed(s, jobs):
        out["verdict"] = "can't tell: a run was at full speed"
    elif first_pair:
        out["first pair (%)"] = real[0]
        out["verdict"] = "%s in the first pair: %+.2f%%" % (
            "the branch is ahead" if real[0] > 0 else "the branch isn't ahead", real[0])
    elif s["mode"] == "series":
        out["verdict"] = judge_series(real, changes(jobs, s["measure"], "control"))
    else:
        out["verdict"] = judge_check(real)
    if statistics.mean(changes(jobs, other, "real")) < -LIMIT:
        out["flag"] = "%s, which isn't judged, is over 2%% worse" % other
    return out


# ---- the command line --------------------------------------------------------

def number(text, kind, name):
    try:
        return kind(text)
    except ValueError:
        raise Stop("%s isn't a number: %r" % (name, text)) from None


def main(argv):
    if argv[:1] == ["job"]:
        if len(argv) != 3:
            raise SystemExit(__doc__)
        return job(argv[1], int(argv[2]))
    a = argparse.ArgumentParser(prog="timing.py", description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("work", "scenes", "live", "out"):
        a.add_argument("--" + name, metavar="DIR", dest=name + "_dir")
    steps = a.add_subparsers(dest="step", required=True)
    p = steps.add_parser("prepare")
    p.add_argument("session")
    p.add_argument("scene")
    p.add_argument("side", choices=("main", "branch"))
    steps.add_parser("pin").add_argument("scene")
    p = steps.add_parser("trial")
    p.add_argument("session")
    p.add_argument("scene")
    p = steps.add_parser("run")
    p.add_argument("--other-cpu", metavar="CORES")
    p.add_argument("--settle", metavar="SECONDS")
    p.add_argument("--quiet-flag", metavar="FILE")
    p.add_argument("--first-pair", action="store_true")
    p.add_argument("session")
    p.add_argument("scenes", nargs="+")
    args = a.parse_args(argv)
    DIRS.update(folders(args.work_dir, args.scenes_dir, args.live_dir, args.out_dir))
    if args.step == "prepare":
        session("prepare", args.session, [args.scene], args.side)
    elif args.step == "pin":
        if os.path.lexists(home_of(args.scene) + "/pins.json"):
            raise Stop("%s is pinned already: a scene is pinned once, and a new build or a "
                       "changed file is timed on a new scene" % args.scene)
        save_new(home_of(args.scene) + "/pins.json", all_inputs(args.scene))
        print("pinned: %s" % sha(home_of(args.scene) + "/pins.json"))
    elif args.step == "trial":
        session("trial", args.session, [args.scene])
    else:
        env = os.environ.get
        other = number(args.other_cpu or env("RUST_DOS_TIMING_OTHER_CPU") or OTHER_CPU,
                       float, "--other-cpu")
        settle_s = number(args.settle or env("RUST_DOS_TIMING_SETTLE") or SETTLE, int,
                          "--settle")
        flag = args.quiet_flag or env("RUST_DOS_QUIET_FLAG") or None
        session("run", args.session, args.scenes, other_cpu=other, settle_s=settle_s,
                flag=flag and os.path.abspath(flag), first_pair=args.first_pair)


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Stop as stop:
        sys.exit("STOPPED: %s" % stop)
