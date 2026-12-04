"""Import Jungle Jack's eXoDOS configuration and measure how evenly the
first level scrolls.

    python fixtures/jungle-jack/scroll_check.py --exe FILE --conf FILE
                                                --work DIR [--seconds N]

It runs `rust-dos --import CONF` with a configuration of its own in WORK,
so the game runs with the profile the import made, at the `cycles` the
import gave it. It chooses the Sound Blaster at the game's launcher,
goes past the intro to the main menu, starts a one-player game, holds
Right and records a video (Ctrl+F7) of the walk. Then it reads the video
back with ffmpeg and prints the horizontal step between each pair of
frames, in the game's pixels.

The run can't be deterministic: `cycles=max` and `auto` are what it
compares, and deterministic mode runs at a fixed speed. The video is
taken at 60 frames a second of the machine's time, so the machine isn't
paused for it, as a breakpoint at each frame would.

Windows only: Ctrl+F7 is a hotkey of the window, which the debug server
doesn't send, so the script posts the keys to the window as messages.
The window doesn't have to be in front, and no other window gets them.
It needs ffmpeg on PATH, numpy and Pillow.
"""

import argparse
import glob
import json
import os
import re
import subprocess
import time
import urllib.request

import numpy as np
from PIL import Image


def api(url, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(url + path, data=data, method="GET" if data is None else "POST")
    if data is not None:
        req.add_header("Content-Type", "application/json")
    with urllib.request.urlopen(req, timeout=60) as f:
        return json.loads(f.read())


def key(url, name, action=None):
    body = {"key": name}
    if action:
        body["action"] = action
    api(url, "/api/input/key", body)


CTRL_F7 = r"""
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class P {
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
$h = (Get-Process -Id PID).MainWindowHandle
if ($h -eq [IntPtr]::Zero) { exit 1 }
# WM_KEYDOWN and WM_KEYUP; lParam has the repeat count (1), the scan
# code in bits 16 to 23, and for a key-up, bits 30 and 31.
[void][P]::PostMessage($h, 0x100, [IntPtr]0x11, [IntPtr]0x001D0001)
[void][P]::PostMessage($h, 0x100, [IntPtr]0x76, [IntPtr]0x00410001)
Start-Sleep -Milliseconds 50
[void][P]::PostMessage($h, 0x101, [IntPtr]0x76, [IntPtr]([int64]0xC0410001))
[void][P]::PostMessage($h, 0x101, [IntPtr]0x11, [IntPtr]([int64]0xC01D0001))
"""


def ctrl_f7(pid):
    """Post Ctrl+F7 to the emulator's window."""
    r = subprocess.run(["powershell", "-NoProfile", "-Command", CTRL_F7.replace("PID", str(pid))])
    if r.returncode != 0:
        raise SystemExit("the emulator has no window")


def steps(frames):
    """The step to the left between each pair of frames, in game pixels."""
    result = []
    for a, b in zip(frames, frames[1:]):
        w = a.shape[1]
        diffs = [np.abs(a[:, d : w - 8 + d] - b[:, 0 : w - 8]).mean() for d in range(9)]
        result.append(int(np.argmin(diffs)))
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--exe", required=True, help="the rust-dos build")
    p.add_argument("--conf", required=True, help="eXoDOS's dosbox.conf for the game")
    p.add_argument("--work", required=True, help="an empty folder for the run")
    p.add_argument("--seconds", type=float, default=5, help="how long to walk and record")
    a = p.parse_args()

    work = os.path.abspath(a.work)
    os.makedirs(work)
    cap = os.path.join(work, "cap").replace("\\", "/")
    with open(os.path.join(work, "rust-dos.conf"), "w") as f:
        f.write(f"[emulator]\ncapture_dir={cap}\n")
    out = open(os.path.join(work, "stdout.txt"), "w")
    args = [a.exe, "--config", os.path.join(work, "rust-dos.conf"), "--import", a.conf]
    args += ["--debug-server", "127.0.0.1:0", "--log", os.path.join(work, "run.log"), "--mute"]
    proc = subprocess.Popen(args, stdout=out, stderr=subprocess.STDOUT, cwd=work)
    try:
        url = None
        for _ in range(150):
            time.sleep(0.2)
            m = re.search(r"listening on (http://[0-9.:]+)/", open(os.path.join(work, "stdout.txt")).read())
            if m:
                url = m.group(1)
                break
        if url is None:
            raise SystemExit("no debug server")
        profile = glob.glob(os.path.join(work, "games", "*.conf"))[0]
        cycles = [line.strip() for line in open(profile) if line.startswith("cycles=")]
        print("imported:", ", ".join(cycles) or "no cycles line")

        # The launcher's menu, the intro, the title and its pan, the main
        # menu, and a one-player game. The waits are the host's.
        time.sleep(3)
        api(url, "/api/input/type", {"text": "1"})
        time.sleep(15)
        for _ in range(5):
            key(url, "space")
            time.sleep(5)
        for _ in range(2):
            key(url, "enter")
            time.sleep(6)
        api(url, "/api/input/key", {"key": "right", "hold_ms": 1500})
        time.sleep(15)
        key(url, "enter")
        time.sleep(6)

        key(url, "right", "down")
        time.sleep(1)
        ctrl_f7(proc.pid)
        # The speed the machine runs at during the walk, every quarter of
        # a second of the host's.
        speeds = []
        end = time.time() + a.seconds
        while time.time() < end:
            speeds.append(api(url, "/api/status").get("cycles_per_ms"))
            time.sleep(0.25)
        if not glob.glob(os.path.join(cap, "*.avi")):
            raise SystemExit("Ctrl+F7 started no recording")
        ctrl_f7(proc.pid)
        time.sleep(2)
        key(url, "right", "up")
    finally:
        proc.kill()
        proc.wait()

    video = glob.glob(os.path.join(cap, "*.avi"))[0]
    pictures = os.path.join(work, "frames")
    os.makedirs(pictures)
    subprocess.run(["ffmpeg", "-v", "error", "-i", video, "-fps_mode", "passthrough",
                    os.path.join(pictures, "%04d.png")], check=True)
    # The playfield below the status bar, in game pixels (the video is
    # at twice the size).
    frames = [np.asarray(Image.open(f).convert("L"), dtype=np.int16)[60:440:2, ::2]
              for f in sorted(glob.glob(os.path.join(pictures, "*.png")))]
    s = steps(frames)
    # The walk ends where the first tree stump blocks it: count the
    # frames up to the last that moved.
    moving = s[: max(i for i, d in enumerate(s) if d) + 1]
    hist = {d: moving.count(d) for d in sorted(set(moving))}
    print(json.dumps({"frames": len(moving), "histogram": hist,
                      "mean": round(sum(moving) / len(moving), 3),
                      "largest": max(moving), "cycles_per_ms": speeds, "steps": moving}))


if __name__ == "__main__":
    main()
