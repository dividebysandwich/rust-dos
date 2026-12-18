"""The settings window as main draws it, where ui_scale has no zoom.

Runs one rust-dos build with --deterministic at the DOS prompt and, with
--game, in DOOM, opens the settings window with Ctrl+F12 at a fixed
emulated time (the next input point after it), and saves the window's pages one after another
(Tab turns the page): WORK/<scene>-<n>.png, with the pages' hashes in
WORK/hashes.json. A deterministic run keeps the overlays at their size,
so two builds' hashes can be compared page by page: the pages ui_scale
doesn't change are the same. The Stats page shows the host's own
measurements and differs from run to run. Give both builds the same
WORK path in turn, since the window shows the configuration's path.

    python fixtures/small-screens/same_at_zoom_1.py --exe RUST-DOS --work WORK
        [--game DOOM-FOLDER]

WORK is a new folder for the run, out of the repository.
"""

import argparse
import hashlib
import json
import pathlib
import re
import subprocess
import time
import urllib.request

PAGES = 16

SCENES = {
    # The prompt, in an 80x25 text mode.
    "prompt": ("", 3000),
    # DOOM in 320x200, its demo playing 20 s after power-on, with the
    # sound its own setup chose.
    "doom": ("DOOM\n", 20000),
}

CONF = """[emulator]
version_check=never
keyboard_layout=us

[drives]
C="{drive}" -overlay "{overlay}"
[autoexec]
C:
"""


def call(host, method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(host + path, data=data, method=method)
    req.add_header("Content-Type", "application/json")
    with urllib.request.urlopen(req, timeout=120) as reply:
        return reply.read()


def run_scene(exe, work, name, drive, typed, until_ms):
    folder = work / name
    folder.mkdir(parents=True)
    conf = CONF.format(drive=drive, overlay=folder / "overlay-C")
    (folder / "run.conf").write_text(conf, encoding="utf-8", newline="\n")
    out = open(folder / "stdout.txt", "w")
    proc = subprocess.Popen(
        [str(exe), "--config", str(folder / "run.conf"), "--hidden", "--deterministic",
         "--cycles", "10000", "--start-time", "1999-06-01 12:00:00",
         "--debug-server", "127.0.0.1:0", "--log", str(folder / "rust-dos.log"), "--mute"],
        stdout=out, stderr=subprocess.STDOUT,
    )
    print(f"{name}: emulator pid {proc.pid}")
    hashes = []
    try:
        host = None
        end = time.time() + 60
        while host is None and time.time() < end:
            m = re.search(r"127\.0\.0\.1:\d+", (folder / "stdout.txt").read_text(errors="replace"))
            host = f"http://{m.group(0)}" if m else None
            if proc.poll() is not None:
                raise SystemExit("rust-dos exited")
            time.sleep(0.2)
        if host is None:
            raise SystemExit("no debug server")
        if typed:
            call(host, "POST", "/api/input/type", {"text": typed})
        op = json.loads(call(host, "POST", "/api/control/resume", {"until_ms": until_ms}))["op"]
        call(host, "GET", f"/api/control/wait?op={op}&timeout_ms=600000")
        # Taken at the next input point once the machine runs on; the
        # window then pauses it.
        call(host, "POST", "/api/input/key", {"key": "f12", "mods": ["ctrl"]})
        call(host, "POST", "/api/control/resume", {"until_ms": until_ms + 1000})
        end = time.time() + 60
        while not json.loads(call(host, "GET", "/api/status")).get("settings_window"):
            if time.time() > end:
                raise SystemExit("the settings window didn't open")
            time.sleep(0.2)
        time.sleep(0.5)
        for page in range(PAGES):
            picture = call(host, "GET", "/api/screenshot")
            (work / f"{name}-{page:02}.png").write_bytes(picture)
            hashes.append(hashlib.sha256(picture).hexdigest())
            call(host, "POST", "/api/input/key", {"key": "tab"})
            time.sleep(0.5)
    finally:
        try:
            call(host, "POST", "/api/control/quit", {})
            proc.wait(timeout=20)
        except Exception:
            proc.kill()
    return hashes


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", required=True, type=pathlib.Path)
    ap.add_argument("--work", required=True, type=pathlib.Path, help="a new folder for the run")
    ap.add_argument("--game", type=pathlib.Path, help="DOOM 1.9's folder")
    args = ap.parse_args()
    work = args.work.resolve()
    work.mkdir(parents=True)
    empty = work / "empty"
    empty.mkdir()
    result = {"prompt": run_scene(args.exe, work, "prompt", empty, *SCENES["prompt"])}
    if args.game:
        result["doom"] = run_scene(args.exe, work, "doom", args.game.resolve(), *SCENES["doom"])
    (work / "hashes.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(json.dumps(result, indent=1))


if __name__ == "__main__":
    main()
