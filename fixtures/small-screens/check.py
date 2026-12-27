"""The settings window drawn bigger by ui_scale (#3034).

A probe of our own, VESA.COM (its bytes are below), sets the VESA mode
105h, 1024x768 in 256 colours, and waits for a key. The debug server's
virtual host gamepad holds Select and Start to open the settings window,
and the script saves the picture the debug server gives, which has the
window drawn in it: WORK/ui.png. Run it with --set ui_scale=2 (or 3, 4)
and without, and compare the two pictures.

The emulator's window can't be made smaller than the picture (SDL keeps
a window that isn't resizable at its size), so `auto` stays at its size
here, on a desktop. What `auto` picks for a handheld's screen, shown in
fullscreen, is tested by `the_zoom_keeps_the_font_readable` in
src/config_ui/draw.rs.

    python fixtures/small-screens/check.py --exe RUST-DOS --work WORK
        [--set ui_scale=2]

WORK is a new folder for the run: its configuration, the drive C: with
the probe, the log and the picture, which stay out of the repository.
"""

import argparse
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


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", required=True, type=pathlib.Path)
    ap.add_argument("--work", required=True, type=pathlib.Path, help="a new folder for the run")
    ap.add_argument("--set", action="append", default=[], help="an [emulator] line, such as ui_scale=2")
    args = ap.parse_args()
    work = args.work.resolve()
    drive = work / "C"
    drive.mkdir(parents=True)
    (drive / "VESA.COM").write_bytes(VESA_COM)
    conf = CONF.format(extra="\n".join(args.set), drive=drive)
    (work / "run.conf").write_text(conf, encoding="utf-8", newline="\n")
    out = open(work / "stdout.txt", "w")
    proc = subprocess.Popen(
        [str(args.exe), "--config", str(work / "run.conf"), "--debug-server", "127.0.0.1:0",
         "--log", str(work / "rust-dos.log"), "--mute"],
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
        post(host, "/api/host/pad", {"held": []})
        time.sleep(1)
        post(host, "/api/host/pad", {"held": ["select", "start"]})
        time.sleep(1.4)
        post(host, "/api/host/pad", {"held": []})
        time.sleep(1)
        (work / "ui.png").write_bytes(get(host, "/api/screenshot"))
        print("picture: ui.png")
    finally:
        try:
            post(host, "/api/control/quit", {})
            proc.wait(timeout=20)
        except Exception:
            proc.kill()


if __name__ == "__main__":
    main()
