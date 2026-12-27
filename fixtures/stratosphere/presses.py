"""Press B in a Stratosphere mission over and over, and count the presses
that toggle build mode.

    python presses.py HOST [--start MS] [--count N] [--gap MS] [--hold MS]
        [--free] [--shots DIR]

HOST is the debug server's address (127.0.0.1:PORT). Each press holds B
(scancode 30h) for --hold ms of emulated time. A run started with
--deterministic is paused at each press and resumed to the next, --gap ms
of emulated time apart, from --start: emulated ms from power-on, which
has to be later than the emulator's time when the script starts. With
--free the emulator runs on, --start is ignored, and the presses are
--gap ms of host time apart: for a booted Windows, which can't run
deterministically.

Build mode shows as the top of the right panel: in normal play, the
fortress's name ("Eagle Might") and its numbers in green on a dark
panel, and in build mode, the dark preview of the build panel. A press
counts as taken when the mode after it differs from the mode before it.
--shots saves the picture after each press as DIR/bNN.png. The pictures
are read with Pillow (python -m pip install pillow).
"""

import argparse
import io
import json
import sys
import time
import urllib.error
import urllib.request

from PIL import Image

ap = argparse.ArgumentParser(
    description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
)
ap.add_argument("host")
ap.add_argument("--start", type=int, default=0)
ap.add_argument("--count", type=int, default=16)
ap.add_argument("--gap", type=int, default=2000)
ap.add_argument("--hold", type=int, default=120)
ap.add_argument("--free", action="store_true")
ap.add_argument("--shots")
args = ap.parse_args()
H = "http://" + args.host


def api(method, path, body=None, raw=False):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(H + path, data=data, method=method,
                                 headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=600) as r:
            b = r.read()
    except urllib.error.HTTPError as e:
        # The server says why in the body, such as an until_ms that has
        # passed.
        sys.exit(f"{method} {path}: {e.code} {e.read().decode(errors='replace')}")
    return b if raw else json.loads(b or b"null")


def until(ms):
    if args.free:
        time.sleep(args.gap / 1000)
        return
    op = api("POST", "/api/control/resume", {"until_ms": ms})["op"]
    api("GET", f"/api/control/wait?op={op}&timeout_ms=600000")


def shot():
    return api("GET", "/api/screenshot", raw=True)


def mode(png):
    im = Image.open(io.BytesIO(png)).convert("RGB")
    px = [im.getpixel((x, y)) for x in range(520, 636, 4) for y in range(14, 60, 4)]
    green = sum(1 for p in px if p[1] > 150 and p[0] < 150)
    return "normal" if green > 3 else "build"


if not args.free:
    until(args.start)
taken = 0
for i in range(args.count):
    t = args.start + i * args.gap
    if i and not args.free:
        until(t)
    before = mode(shot())
    api("POST", "/api/input/batch?wait=false", [
        {"type": "key", "scancode": 48, "action": "down"},
        {"type": "wait", "ms": args.hold},
        {"type": "key", "scancode": 48, "action": "up"}])
    until(t + args.gap - 50)
    png = shot()
    after = mode(png)
    if args.shots:
        with open(f"{args.shots}/b{i:02}.png", "wb") as f:
            f.write(png)
    taken += before != after
    print(t, before, "->", after, "taken" if before != after else "IGNORED", flush=True)
print("taken", taken, "of", args.count)
