#!/usr/bin/env python3
"""The on-screen keyboard (config_ui/osk.rs) typing with a gamepad alone.

The debug server's virtual host gamepad (`POST /api/host/pad`) is the only
input: it holds Select and R to open the keyboard, types DOOM and Enter at
the DOS prompt, opens DOOM's menu with the keyboard's Esc, starts a game,
saves it in the first slot under a name typed on the keyboard, and closes
the keyboard with the bottom button. The run passes when DOOMSAV0.DSG in
the overlay holds that name.

The pad is the host's, which the emulator reads at its host frames, and
the keyboard's hold and repeat go by the host's clock: the run isn't
deterministic, so it waits for the machine where it can, and checks
what has to hold in place of hashes.

    python fixtures/doom/osk.py --exe RUST-DOS --game DIR --work WORK

WORK is a new folder for the run: its configuration, the overlay of C:,
the log and the pictures (osk-*.png), which stay out of the repository.
"""

import argparse
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
NAME = "PAD"

# The keyboard's first page as osk.rs lays it out: each key's name here and
# the cells its label takes. The script moves over it as the keyboard does,
# to the key in the next row whose middle is nearest.
MAX_ROW = 34
MAIN = [
    [("esc", 3), ("`", 1)] + [(c, 1) for c in "1234567890-="] + [("bksp", 4)],
    [("tab", 3)] + [(c, 1) for c in "qwertyuiop[]\\"],
    [("caps", 4)] + [(c, 1) for c in "asdfghjkl;'"] + [("enter", 5)],
    [("shift", 5), ("<>", 1)] + [(c, 1) for c in "zxcvbnm,./"] + [("up", 1), ("fn", 2)],
    [("ctrl", 4), ("alt", 3), ("space", 9), ("altgr", 5), ("left", 1), ("down", 1), ("right", 1)],
]


def middle(row, col):
    """Twice a key's middle, in cells from the panel's inside edge."""
    keys = MAIN[row]
    width = sum(w + 1 for _, w in keys) - 1
    start = (MAX_ROW - width) // 2 + sum(w + 1 for _, w in keys[:col])
    return start * 2 + keys[col][1]


def find(name):
    for r, keys in enumerate(MAIN):
        for c, (n, _) in enumerate(keys):
            if n == name:
                return r, c
    sys.exit(f"no key {name!r} on the keyboard")


class Pad:
    def __init__(self, host):
        self.host = host
        self.at = (0, 0)

    def post(self, path, body=None, method="POST"):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.host + path, data=data, method=method)
        req.add_header("Content-Type", "application/json")
        with urllib.request.urlopen(req, timeout=30) as reply:
            return reply.read()

    def hold(self, names, seconds):
        self.post("/api/host/pad", {"held": names})
        time.sleep(seconds)
        self.post("/api/host/pad", {"held": []})
        time.sleep(0.15)

    def tap(self, name):
        self.hold([name], 0.12)

    def go(self, name):
        """Move the keyboard's selection to the key `name`."""
        row, col = find(name)
        r, c = self.at
        while r != row:
            step = 1 if row > r else -1
            self.tap("down" if step > 0 else "up")
            mid = middle(r, c)
            r += step
            c = min(range(len(MAIN[r])), key=lambda k: abs(middle(r, k) - mid))
        while c != col:
            self.tap("right" if col > c else "left")
            c += 1 if col > c else -1
        self.at = (r, c)

    def key(self, name):
        self.go(name)
        self.tap("a")

    def type(self, text):
        for ch in text.lower():
            self.key(ch)


def get(host, path):
    with urllib.request.urlopen(host + path, timeout=30) as reply:
        return reply.read()


def screen_text(host):
    try:
        return get(host, "/api/screen/text?format=text").decode("utf-8", errors="replace")
    except urllib.error.HTTPError as e:
        if e.code == 409:
            return None
        raise


def wait_for(what, check, timeout):
    end = time.time() + timeout
    while time.time() < end:
        if check():
            return
        time.sleep(0.25)
    raise SystemExit(f"timed out waiting for {what}")


def shot(host, path):
    path.write_bytes(get(host, "/api/screenshot"))
    print(f"picture: {path.name}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", required=True, type=pathlib.Path)
    ap.add_argument("--game", required=True, type=pathlib.Path, help="DOOM 1.9's folder")
    ap.add_argument("--work", required=True, type=pathlib.Path, help="a new folder for the run")
    args = ap.parse_args()
    work = args.work.resolve()
    work.mkdir(parents=True)
    overlay = work / "overlay-C"
    conf = (HERE / "svga.conf").read_text(encoding="utf-8")
    drives = f'[drives]\nC="{args.game.resolve()}" -overlay "{overlay}"\n'
    conf = conf.replace("[autoexec]", drives + "[autoexec]")
    (work / "run.conf").write_text(conf, encoding="utf-8", newline="\n")
    out = open(work / "stdout.txt", "w")
    proc = subprocess.Popen(
        [str(args.exe), "--config", str(work / "run.conf"), "--hidden", "--debug-server", "127.0.0.1:0",
         "--log", str(work / "rust-dos.log"), "--mute"],
        stdout=out, stderr=subprocess.STDOUT,
    )
    print(f"emulator pid {proc.pid}")
    host = None
    try:
        end = time.time() + 60
        while host is None and time.time() < end:
            m = re.search(r"127\.0\.0\.1:\d+", (work / "stdout.txt").read_text(errors="replace"))
            host = f"http://{m.group(0)}" if m else None
            if proc.poll() is not None:
                raise SystemExit("rust-dos exited")
            time.sleep(0.2)
        if host is None:
            raise SystemExit("no debug server")
        prompt = lambda: "C:\\>" in (screen_text(host) or "")
        wait_for("the prompt", prompt, 60)
        pad = Pad(host)
        # Plugs the pad in; SDL tells the front end, which opens it.
        pad.post("/api/host/pad", {"held": []})
        time.sleep(1)

        pad.hold(["select", "r"], 1.4)
        shot(host, work / "osk-1-open.png")
        pad.type("doom")
        pad.tap("start")
        wait_for("DOOM's graphics", lambda: screen_text(host) is None, 60)
        time.sleep(6)
        shot(host, work / "osk-2-doom.png")
        # The menu, New Game, the first episode, the default skill.
        pad.key("esc")
        time.sleep(1)
        for _ in range(3):
            pad.tap("start")
            time.sleep(1)
        time.sleep(3)
        # The menu again, down to Save Game, the first slot.
        pad.key("esc")
        time.sleep(1)
        pad.key("down")
        time.sleep(0.4)
        pad.key("down")
        time.sleep(0.4)
        pad.key("down")
        time.sleep(0.4)
        pad.tap("start")
        time.sleep(1)
        pad.tap("start")
        time.sleep(1)
        # DOOM puts "empty slot" there; Backspace (the top button) clears it.
        for _ in range(12):
            pad.tap("x")
        pad.type(NAME)
        shot(host, work / "osk-3-name.png")
        pad.tap("start")
        time.sleep(2)
        pad.tap("b")
        time.sleep(1)
        shot(host, work / "osk-4-closed.png")
        save = overlay / "DOOMSAV0.DSG"
        if not save.is_file():
            raise SystemExit("FAIL: no DOOMSAV0.DSG in the overlay")
        name = save.read_bytes()[:24].split(b"\0")[0].decode("ascii", "replace")
        print(f"DOOMSAV0.DSG's name: {name!r}")
        if name.upper() != NAME:
            raise SystemExit("FAIL: the save has another name")
        print("PASS")
    finally:
        # The emulator this script started, by its process ID.
        try:
            if host is None:
                raise RuntimeError("no debug server")
            req = urllib.request.Request(host + "/api/control/quit", data=b"{}", method="POST")
            urllib.request.urlopen(req, timeout=10).read()
            proc.wait(timeout=20)
        except Exception:
            proc.kill()
        out.close()


if __name__ == "__main__":
    main()
