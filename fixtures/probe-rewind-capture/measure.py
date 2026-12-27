"""What rewind's captures cost a running game: one run of a build from a
scene of tools/timing.py, with rewind on or off, at the game's own pace
(the frame cap on), as a player sees it.

The run loads the state the build made itself (`timing.py prepare`),
warms up, then counts every host frame of a window (`/api/frames`) and
the sound device's dry checks and drops (`/api/underruns`), and after
that takes a profile of the same length (`/api/profile`), whose `rewind`
zone is the capture's own time and `voodoo.wait` the 3dfx card's flush
before it. With --samply NAME and --samply-request SCRIPT, the script
(a request to a samply recorder that takes a name, a process ID and
seconds) records the profile's window too.

These are timing measurements: run them only under an exclusive hold of
the run lock, on a quiet machine, with a real audio device, muted:

    rust-dos-lock exclusive --wait 600 --name rewind-capture -- \\
        python -I -B -X utf8 measure.py --scene DIR --side main \\
        --exe PATH --out DIR --label main-on --rewind on

Everything it writes goes in OUT/LABEL: the run's configuration, log,
stdout, the overlays the load used, and result.json.
"""

import argparse
import http.client
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import time

LOCK_ENV = {"RUST_DOS_RUN_LOCK_HELD", "RUST_DOS_RUN_LOCK_DIR", "RUST_DOS_QUIET_FLAG"}


class Server:
    def __init__(self, port):
        self.port = port

    def ask(self, method, path, body=None, timeout=120):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=timeout)
        try:
            c.request(method, path, None if body is None else json.dumps(body),
                      {"Connection": "close", "Content-Type": "application/json"})
            r = c.getresponse()
            data = r.read()
            if r.status != 200:
                sys.exit("%s %s: %d %r" % (method, path, r.status, data[:300]))
            return data
        finally:
            c.close()

    def json(self, method, path, body=None, timeout=120):
        return json.loads(self.ask(method, path, body, timeout))


def wait_port(p, stdout, deadline):
    pattern = re.compile(rb"(?m)^\[DEBUG\] Debug server listening on "
                         rb"http://127\.0\.0\.1:([1-9]\d{0,4})/\r?\n")
    while time.monotonic() < deadline:
        if p.poll() is not None:
            sys.exit("the emulator ended before it gave its address")
        with open(stdout, "rb") as f:
            found = pattern.findall(f.read())
        if found:
            return int(found[0])
        time.sleep(0.2)
    sys.exit("no address in time")


def config(scene, home, rewind, interval, memory):
    with open(os.path.join(scene, "time.conf"), encoding="utf-8") as f:
        text = f.read().replace("{live}", home)
    # The scene's own rewind settings give way to the run's.
    text = "\n".join(l for l in text.split("\n")
                     if l.split("=")[0].strip() not in ("rewind", "rewind_memory",
                                                        "rewind_interval"))
    lines = ["rewind=%s" % ("true" if rewind else "false"), "rewind_memory=%d" % memory]
    if interval is not None:
        lines.append("rewind_interval=%s" % interval)
    if "[emulator]\n" not in text:
        sys.exit("the scene's time.conf has no [emulator] section")
    return text.replace("[emulator]\n", "[emulator]\n" + "\n".join(lines) + "\n", 1)


def frame_summary(ms):
    if not ms:
        return {"frames": 0}
    s = sorted(ms)
    rank = lambda q: s[min(len(s) - 1, int(q * len(s)))]
    return {"frames": len(ms), "p50_ms": rank(0.5), "p90_ms": rank(0.9),
            "p99_ms": rank(0.99), "max_ms": s[-1], "mean_ms": statistics.fmean(ms),
            "over_16_7": sum(x > 16.7 for x in ms), "over_33_3": sum(x > 33.3 for x in ms),
            "over_50": sum(x > 50 for x in ms)}


def main():
    a = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    a.add_argument("--scene", required=True, help="a scene folder of tools/timing.py")
    a.add_argument("--side", required=True, choices=["main", "branch"],
                   help="whose state of the scene to load")
    a.add_argument("--exe", required=True)
    a.add_argument("--out", required=True)
    a.add_argument("--label", required=True)
    a.add_argument("--rewind", required=True, choices=["on", "off"])
    a.add_argument("--interval", help="rewind_interval in seconds; none leaves the default")
    a.add_argument("--memory", type=int, default=1024, help="rewind_memory in MB")
    a.add_argument("--cycles", help="the speed; the scene's own by default")
    a.add_argument("--warm", type=float, default=5, help="host seconds before the window")
    a.add_argument("--seconds", type=float, default=30, help="the window, host seconds")
    a.add_argument("--samply", help="a name for a samply recording of the profile's window")
    a.add_argument("--samply-request", help="the script that asks for that recording")
    o = a.parse_args()

    scene = os.path.abspath(o.scene)
    with open(os.path.join(scene, "scene.json"), encoding="utf-8") as f:
        s = json.load(f)
    home = os.path.join(os.path.abspath(o.out), o.label).replace("\\", "/")
    made = os.path.join(scene, "states", o.side)
    shutil.copytree(os.path.join(made, "seed"), home)  # fails if the label was used
    with open(home + "/run.conf", "x", encoding="utf-8") as f:
        f.write(config(scene, home, o.rewind == "on", o.interval, o.memory))
    cycles = o.cycles or str(s["cycles"])
    env = {k: v for k, v in os.environ.items()
           if k.upper() in LOCK_ENV or not k.upper().startswith(("RUST_DOS_", "SDL_"))}
    env.update(SDL_AUDIO_DRIVER="wasapi",
               PATH=os.path.dirname(o.exe) + os.pathsep + env["PATH"])
    if cycles == "auto":
        env["RUST_DOS_AUTO_TRACE"] = "1"
    args = [o.exe, "--config", home + "/run.conf", "--log", home + "/run.log", "--hidden",
            "--mute", "--cycles", cycles, "--debug-server", "127.0.0.1:0"]
    result = {"label": o.label, "side": o.side, "exe": o.exe, "rewind": o.rewind,
              "interval": o.interval, "memory": o.memory, "cycles": cycles}
    p = None
    try:
        with open(home + "/stdout.txt", "xb") as out:
            p = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=out, stderr=out,
                                 env=env, cwd=home)
        result["pid"] = p.pid
        server = Server(wait_port(p, home + "/stdout.txt", time.monotonic() + 300))
        server.json("POST", "/api/control/pause", {})
        load = {"path": os.path.join(made, "scene.state").replace("/", "\\")}
        letters = [f.split(".")[1] for f in os.listdir(made)
                   if f.startswith("scene.") and f.endswith(".overlay")]
        if letters:
            load["overlays"] = {x: ("%s/loaded-%s" % (home, x)).replace("/", "\\")
                                for x in letters}
        result["load"] = server.json("POST", "/api/state/load", load, timeout=660)
        server.json("POST", "/api/control/resume", {})
        time.sleep(o.warm)

        # The frames of the window, asked for every two seconds, well
        # within the ring's 1024.
        status = server.json("GET", "/api/status")
        start_ns = status["activity"]["emulated_ns"]
        under0 = server.json("GET", "/api/underruns")
        count = server.json("GET", "/api/frames?after=0")["count"]
        ms, dropped, end = [], 0, time.monotonic() + o.seconds
        while time.monotonic() < end:
            time.sleep(2)
            f = server.json("GET", "/api/frames?after=%d" % count)
            dropped += f["first"] - count
            ms += f["ms"]
            count = f["count"]
        status = server.json("GET", "/api/status")
        under1 = server.json("GET", "/api/underruns")
        result["window"] = dict(frame_summary(ms), frames_not_seen=dropped,
                                host_s=o.seconds,
                                emulated_s=(status["activity"]["emulated_ns"] - start_ns) / 1e9)
        result["underruns"] = {
            "audio_driver": under1["audio_driver"],
            "events": under1["events"] - under0["events"],
            "dry_checks": under1["dry_checks"] - under0["dry_checks"],
            "drops": under1["drops"] - under0["drops"],
            "dropped_ms": under1["dropped_ms"] - under0["dropped_ms"]}
        result["frame_ms"] = ms

        # Then a profile of the same length, with samply's if asked for.
        rec = None
        if o.samply:
            rec = subprocess.Popen(["sh", o.samply_request, o.samply,
                                    str(p.pid), str(int(o.seconds))],
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        server.json("POST", "/api/profile",
                    {"enabled": True, "hz": 2000, "duration_ms": int(o.seconds * 1000)})
        wait = int(o.seconds * 1000) + 20000
        result["profile"] = server.json("GET", "/api/profile?wait_ms=%d" % wait,
                                        timeout=wait / 1000 + 30)
        with open(home + "/profile.txt", "wb") as f:
            f.write(server.ask("GET", "/api/profile?format=text&timeline=true"))
        if rec is not None:
            result["samply"] = rec.communicate(timeout=300)[0].decode(errors="replace")
        result["stats"] = server.json("GET", "/api/stats")
        result["status"] = server.json("GET", "/api/status")
    finally:
        if p is not None and p.poll() is None:
            p.kill()
        if p is not None:
            p.wait(timeout=60)
    with open(home + "/result.json", "x", encoding="utf-8") as f:
        json.dump(result, f, indent=1)
    w, u = result["window"], result["underruns"]
    print("%s: %d frames, p50 %.1f ms, p99 %.1f ms, max %.1f ms, over 16.7 ms %d, over 33.3 ms"
          " %d; underrun events %d, drops %d (%s)"
          % (o.label, w["frames"], w.get("p50_ms", 0), w.get("p99_ms", 0), w.get("max_ms", 0),
             w.get("over_16_7", 0), w.get("over_33_3", 0), u["events"], u["drops"],
             u["audio_driver"]))


if __name__ == "__main__":
    main()
