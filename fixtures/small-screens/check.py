"""The settings window and the messages on small screens (#3034).

A probe of our own, VESA.COM (its bytes are below), sets the VESA mode
105h, 1024x768 in 256 colours, and waits for a key. The debug server's
virtual host gamepad holds Select and Start to open the settings window.
The script then sizes the emulator's window to each of the handheld
screens below (its client area, in the screen's pixels) and saves the
picture the debug server gives, which has the settings window drawn in
it as the window shows it: ui-<width>x<height>.png in WORK.

The window is sized through Win32 (SetWindowPos on the emulator's own
window, without activating it), so this runs on Windows only. The run
isn't deterministic: the pictures show what has to hold, the settings
window's size in the picture, rather than hashes.

    python fixtures/small-screens/check.py --exe RUST-DOS --work WORK

WORK is a new folder for the run: its configuration, the drive C: with
the probe, the log and the pictures, which stay out of the repository.
"""

import argparse
import ctypes
import ctypes.wintypes as wt
import json
import pathlib
import re
import subprocess
import time
import urllib.error
import urllib.request

# mov ax,4F02h / mov bx,105h / int 10h / xor ax,ax / int 16h /
# mov ax,3 / int 10h / ret
VESA_COM = bytes.fromhex("B8024F BB0501 CD10 31C0 CD16 B80300 CD10 C3".replace(" ", ""))

SCREENS = [(640, 480), (720, 720), (1280, 720)]

CONF = """[emulator]
version_check=never
keyboard_layout=us
{extra}
[drives]
C="{drive}"
[autoexec]
C:
VESA.COM
"""


def get(host, path):
    with urllib.request.urlopen(host + path, timeout=30) as reply:
        return reply.read()


def post(host, path, body):
    req = urllib.request.Request(host + path, data=json.dumps(body).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    with urllib.request.urlopen(req, timeout=30) as reply:
        return reply.read()


def graphics(host):
    try:
        get(host, "/api/screen/text")
        return False
    except urllib.error.HTTPError as e:
        return e.code == 409


def wait_for(what, check, timeout):
    end = time.time() + timeout
    while time.time() < end:
        if check():
            return
        time.sleep(0.25)
    raise SystemExit(f"timed out waiting for {what}")


def window_of(pid):
    user32 = ctypes.windll.user32
    found = []
    proc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def each(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(proc(each), 0)
    return found[0] if found else None


def size_client(hwnd, width, height):
    """Give the window a client area of `width` by `height` pixels."""
    user32 = ctypes.windll.user32
    outer, inner = wt.RECT(), wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(outer))
    user32.GetClientRect(hwnd, ctypes.byref(inner))
    extra_w = (outer.right - outer.left) - inner.right
    extra_h = (outer.bottom - outer.top) - inner.bottom
    swp_nomove, swp_nozorder, swp_noactivate = 0x2, 0x4, 0x10
    flags = swp_nomove | swp_nozorder | swp_noactivate
    user32.SetWindowPos(hwnd, None, 0, 0, width + extra_w, height + extra_h, flags)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", required=True, type=pathlib.Path)
    ap.add_argument("--work", required=True, type=pathlib.Path, help="a new folder for the run")
    ap.add_argument("--set", action="append", default=[], help="an [emulator] line, such as ui_scale=2")
    args = ap.parse_args()
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
    work = args.work.resolve()
    drive = work / "C"
    drive.mkdir(parents=True)
    (drive / "VESA.COM").write_bytes(VESA_COM)
    conf = CONF.format(extra="\n".join(args.set), drive=drive)
    (work / "run.conf").write_text(conf, encoding="utf-8", newline="\n")
    out = open(work / "stdout.txt", "w")
    proc = subprocess.Popen(
        [str(args.exe), "--config", str(work / "run.conf"), "--debug-server", "127.0.0.1:0",
         "--log", str(work / "rust-dos.log")],
        stdout=out, stderr=subprocess.STDOUT,
    )
    print(f"emulator pid {proc.pid}")
    try:
        host = None
        end = time.time() + 60
        while host is None and time.time() < end:
            m = re.search(r"127\.0\.0\.1:\d+", (work / "stdout.txt").read_text(errors="replace"))
            host = f"http://{m.group(0)}" if m else None
            if proc.poll() is not None:
                raise SystemExit("rust-dos exited")
            time.sleep(0.2)
        if host is None:
            raise SystemExit("no debug server")
        wait_for("the VESA mode", lambda: graphics(host), 60)
        hwnd = window_of(proc.pid)
        if hwnd is None:
            raise SystemExit("no window")
        post(host, "/api/host/pad", {"held": []})
        time.sleep(1)
        post(host, "/api/host/pad", {"held": ["select", "start"]})
        time.sleep(1.4)
        post(host, "/api/host/pad", {"held": []})
        for w, h in SCREENS:
            size_client(hwnd, w, h)
            time.sleep(1.5)
            path = work / f"ui-{w}x{h}.png"
            path.write_bytes(get(host, "/api/screenshot"))
            print(f"picture: {path.name}")
    finally:
        try:
            post(host, "/api/control/quit", {})
            proc.wait(timeout=20)
        except Exception:
            proc.kill()


if __name__ == "__main__":
    main()
