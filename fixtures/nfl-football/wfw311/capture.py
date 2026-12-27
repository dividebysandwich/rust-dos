"""Time NFL Football's helmet animation on Windows for Workgroups 3.11
in 86Box, from what 86Box's window shows.

    python capture.py --box 86BOX_EXE --machine MACHINE --installed DIR \\
        --runner NFLRUN16.EXE --out OUT [--seconds 30]

MACHINE is a kept 86Box machine folder with WfW 3.11 installed
(86box.cfg, nvr/ and the disk image that 86box.cfg names); it is only
read. DIR is the folder that NFL's setup installed to C:, as for
fixtures/run.py's `installed` argument: its NFL\\ files are checked
against ../files.json. NFLRUN16.EXE is built by build.sh. OUT is a new
folder outside the checkout.

The script copies the machine to OUT, writes NFL's files to C:\\NFL and
NFLRUN16.EXE to C:\\RUN.EXE on the copy's disk, makes WIN.INI's run=
start it, and starts 86Box on the copy. NFLRUN16 waits 20 s, logs
"done", waits 15 s more and starts NFL.EXE. Once the log has "done",
the script copies the part of 86Box's window that shows the emulated
screen into a bitmap as fast as it can for SECONDS, with BitBlt from
the window's device context, and hashes it (XXH3-128 of its 32-bit
BGRA pixels); at each change of the picture it also copies the window
above the screen, where 86Box's toolbar shows its speed. 86Box runs
with Qt's display scaling off, so it draws the screen at 1:1 whatever
the host display's scale. 86Box's window has to stay visible, at its
size, while that runs: nothing here moves it, gives it input or takes
the focus.

It writes, in OUT:

- changes.txt: a header with the run's settings and the grabs' spacing,
  then a line for each grab whose picture differs from the grab before:
  the grab's time in ms from the first grab, the time of the grab before
  it, and the picture's hash. The change came between those two times.
  It holds hashes and times only, and can be committed.
- frames.txt: every grab's time and hash (local only, large).
- shots/: each distinct picture as a PNG, the emulated screen alone,
  and window/: the window above the screen at each change, where
  86Box's toolbar shows its speed (local only: never commit them).

86Box is stopped by the process ID this script started."""

import argparse
import configparser
import json
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import time

import xxhash

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import fat_image  # noqa: E402
import guest_probe  # noqa: E402
import window_shot  # noqa: E402

RUNLOG = "\\NFLRUN.LOG"
SRCCOPY = 0x00CC0020


def parse():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--box", required=True, type=pathlib.Path, help="86Box.exe")
    p.add_argument("--machine", required=True, type=pathlib.Path,
                   help="the kept machine's folder, only read")
    p.add_argument("--installed", required=True, type=pathlib.Path,
                   help="the folder NFL's setup installed to C:")
    p.add_argument("--runner", required=True, type=pathlib.Path, help="NFLRUN16.EXE")
    p.add_argument("--out", required=True, type=pathlib.Path, help="a new folder")
    p.add_argument("--seconds", type=float, default=30.0,
                   help="how long to grab after the log's \"done\" (default 30)")
    p.add_argument("--screen", default="640x480",
                   help="the emulated screen's size in the window (default 640x480)")
    p.add_argument("--crop", help="X,Y of the emulated screen in the window, where "
                   "the script can't find it")
    p.add_argument("--wait", type=float, default=900.0,
                   help="seconds to wait for the log's \"done\" (default 900)")
    return p.parse_args()


def check_game(installed):
    """Check NFL's files against files.json; stop if one differs."""
    want = json.loads((HERE.parent / "files.json").read_text())["args"]["installed"]
    for rel, digest in want.items():
        path = installed / rel
        if not path.is_file():
            sys.exit(f"missing: {rel} in --installed")
        h = xxhash.xxh3_128()
        with open(path, "rb") as f:
            for part in iter(lambda: f.read(1 << 20), b""):
                h.update(part)
        if h.hexdigest() != digest:
            sys.exit(f"{rel} differs from files.json")


def copy_hashed(src, dst):
    """Copy a file and return its XXH3-128."""
    h = xxhash.xxh3_128()
    with open(src, "rb") as i, open(dst, "wb") as o:
        for part in iter(lambda: i.read(1 << 22), b""):
            h.update(part)
            o.write(part)
    return h.hexdigest()


def file_hash(path):
    return xxhash.xxh3_128(path.read_bytes()).hexdigest()


class Grabber:
    """Copies the whole window, the emulated screen's part of it or
    the part above the screen into bitmaps kept for the whole run."""

    def __init__(self, win, hwnd, screen):
        self.win, self.hwnd = win, hwnd
        ctypes, w, u, g = win.ctypes, win.w, win.user, win.gdi
        g.BitBlt.argtypes = [w.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                             w.HDC, ctypes.c_int, ctypes.c_int, w.DWORD]
        u.GetClientRect.argtypes = [w.HWND, ctypes.POINTER(w.RECT)]
        r = w.RECT()
        u.GetWindowRect(hwnd, ctypes.byref(r))
        self.rect = (r.left, r.top, r.right, r.bottom)
        self.width, self.height = r.right - r.left, r.bottom - r.top
        self.wdc = u.GetWindowDC(hwnd)
        self.dc = g.CreateCompatibleDC(self.wdc)
        self.bitmap = g.CreateCompatibleBitmap(self.wdc, self.width, self.height)
        self.info = (ctypes.c_char * 40).from_buffer_copy(
            struct.pack("<IiiHHIIiiII", 40, self.width, -self.height, 1, 32, 0, 0, 0, 0, 0, 0))
        self.pixels = ctypes.create_string_buffer(self.width * self.height * 4)
        self.crop = self.find_screen(screen)

    def grab(self):
        """The whole window's BGRA pixels, or None if a call failed."""
        u, g = self.win.user, self.win.gdi
        r = self.win.w.RECT()
        u.GetWindowRect(self.hwnd, self.win.ctypes.byref(r))
        if (r.left, r.top, r.right, r.bottom) != self.rect:
            sys.exit("86Box's window moved or changed its size while grabbing")
        old = g.SelectObject(self.dc, self.bitmap)
        drawn = g.BitBlt(self.dc, 0, 0, self.width, self.height, self.wdc, 0, 0, SRCCOPY)
        g.SelectObject(self.dc, old)
        if not drawn:
            return None
        rows = g.GetDIBits(self.dc, self.bitmap, 0, self.height, self.pixels, self.info, 0)
        return self.pixels.raw if rows == self.height else None

    def dib(self, width, height):
        """A DC with a DIB section of WIDTH x HEIGHT selected, and a view
        of its pixels. BitBlt writes straight into that memory, which
        Python reads, so no GetDIBits or copy of the rows is needed."""
        ctypes, w, g = self.win.ctypes, self.win.w, self.win.gdi
        g.CreateDIBSection.argtypes = [w.HDC, ctypes.c_void_p, ctypes.c_uint,
                                       ctypes.POINTER(ctypes.c_void_p), w.HANDLE, w.DWORD]
        g.CreateDIBSection.restype = w.HBITMAP
        g.SelectObject.argtypes = [w.HDC, w.HGDIOBJ]
        g.SelectObject.restype = w.HGDIOBJ
        info = (ctypes.c_char * 40).from_buffer_copy(
            struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0))
        bits = ctypes.c_void_p()
        dc = g.CreateCompatibleDC(self.wdc)
        bitmap = g.CreateDIBSection(dc, info, 0, ctypes.byref(bits), None, 0)
        if not bitmap:
            sys.exit("CreateDIBSection failed")
        g.SelectObject(dc, bitmap)
        return dc, memoryview((ctypes.c_char * (width * height * 4)).from_address(bits.value))

    def set_crop(self, crop):
        """Set the emulated screen's place, and make the bitmaps that
        grab_screen copies it into and grab_top copies the window above
        it into: 86Box's menu and toolbar, which shows its speed."""
        self.crop = crop
        _, y, w, h = crop
        self.sdc, self.sview = self.dib(w, h)
        self.top_h = y
        self.tdc, self.tview = self.dib(self.width, y)

    def check_place(self):
        u = self.win.user
        r = self.win.w.RECT()
        u.GetWindowRect(self.hwnd, self.win.ctypes.byref(r))
        if (r.left, r.top, r.right, r.bottom) != self.rect:
            sys.exit("86Box's window moved or changed its size while grabbing")

    def grab_screen(self):
        """The emulated screen's BGRA pixels, as a view of the DIB
        section that the next grab overwrites, or None if a call
        failed."""
        self.check_place()
        x, y, w, h = self.crop
        if not self.win.gdi.BitBlt(self.sdc, 0, 0, w, h, self.wdc, x, y, SRCCOPY):
            return None
        self.win.gdi.GdiFlush()
        return self.sview

    def grab_top(self):
        """A copy of the window's BGRA pixels above the emulated screen,
        or None if the call failed. It is a small part of the window, so
        it delays the next screen grab little."""
        if not self.win.gdi.BitBlt(self.tdc, 0, 0, self.width, self.top_h, self.wdc, 0, 0,
                                   SRCCOPY):
            return None
        self.win.gdi.GdiFlush()
        return bytes(self.tview)

    def find_screen(self, screen):
        """The client area's left, top and height in the window, and the
        emulated screen's size and left edge: 86Box draws the screen at
        1:1, centred across the client area, with its menu and toolbar
        above it and its status bar below."""
        want_w, want_h = (int(v) for v in screen.split("x"))
        ctypes, w, u = self.win.ctypes, self.win.w, self.win.user
        client = w.RECT()
        u.GetClientRect(self.hwnd, ctypes.byref(client))
        origin = w.POINT(0, 0)
        u.ClientToScreen.argtypes = [w.HWND, ctypes.POINTER(w.POINT)]
        u.ClientToScreen(self.hwnd, ctypes.byref(origin))
        cx, cy = origin.x - self.rect[0], origin.y - self.rect[1]
        cw, ch = client.right, client.bottom
        if cw < want_w or ch < want_h:
            sys.exit(f"86Box's client area {cw}x{ch} is smaller than {screen}")
        return cx + (cw - want_w) // 2, cy, ch, want_w, want_h


def main():
    a = parse()
    # 86Box starts in OUT and would read a relative -P from there, so it
    # gets OUT as an absolute path.
    a.out = a.out.resolve()
    check_game(a.installed)
    if a.out.exists() and any(a.out.iterdir()):
        sys.exit(f"{a.out} isn't empty")
    (a.out / "shots").mkdir(parents=True, exist_ok=True)
    (a.out / "window").mkdir()
    cfg = configparser.ConfigParser()
    cfg.optionxform = str
    cfg.read(a.machine / "86box.cfg", encoding="utf-8-sig")
    image_name = cfg["Hard disks"]["hdd_01_fn"]
    if pathlib.Path(image_name).name != image_name:
        sys.exit("86box.cfg's image isn't in the machine's folder")
    cfg_hash = file_hash(a.machine / "86box.cfg")
    with open(a.out / "86box.cfg", "w") as f:
        cfg.write(f)
    shutil.copytree(a.machine / "nvr", a.out / "nvr")
    image = a.out / image_name
    image_hash = copy_hashed(a.machine / image_name, image)
    puts = [(a.runner, "\\RUN.EXE")]
    puts += [(p, "\\NFL\\" + p.name) for p in (a.installed / "NFL").iterdir() if p.is_file()]
    with fat_image.Volume(str(image), write=True) as v:
        guest_probe.install(v, "windows", puts, [], "C:\\RUN.EXE", RUNLOG, "C:\\WINDOWS")

    win = window_shot.Windows()
    # Qt would scale 86Box's window by the display's scale (150% draws
    # the screen at 960x720), and the screen's pixels would then differ
    # from helmets.txt's. Without it, 86Box draws at 1:1 at any scale.
    env = dict(os.environ, QT_ENABLE_HIGHDPI_SCALING="0")
    box = subprocess.Popen([str(a.box), "-P", str(a.out)], cwd=a.out, env=env,
                           stdin=subprocess.DEVNULL,
                           stdout=open(a.out / "86box.out", "w"), stderr=subprocess.STDOUT)
    (a.out / "pid").write_text(str(box.pid))
    print(f"86Box {box.pid}", flush=True)
    try:
        deadline = time.monotonic() + a.wait
        log = None
        while time.monotonic() < deadline:
            time.sleep(1)
            log = guest_probe.read_log(str(image), RUNLOG)
            if log and b"done" in log:
                break
            if box.poll() is not None:
                sys.exit("86Box ended")
        else:
            sys.exit("timed out waiting for NFLRUN.LOG")
        print(log.decode("latin-1").strip(), flush=True)
        hwnd = win.main_window(box.pid)
        if hwnd is None:
            sys.exit("86Box has no visible window")
        grabber = Grabber(win, hwnd, a.screen)
        x, top, client_h, w, h = grabber.crop
        first = grabber.grab()
        if first is None:
            sys.exit("the first grab failed")
        if a.crop:
            x, y = (int(v) for v in a.crop.split(","))
        else:
            y = screen_top(first, grabber.width, x, top, client_h, h)
        if y < top or y + h > top + client_h:
            sys.exit(f"the screen's top row {y} is outside the client area; give --crop")
        grabber.set_crop((x, y, w, h))
        print(f"screen at {x},{y} {w}x{h} in a {grabber.width}x{grabber.height} window",
              flush=True)
        run(a, grabber, box, cfg_hash, image_hash)
    finally:
        if box.poll() is None:
            win.stop(box.pid, grace=2)


def screen_top(px, width, x, top, client_h, h):
    """The emulated screen's top row in the window. Below the screen,
    86Box's status bar is one plain colour in the screen's first column,
    down to the client area's bottom. The screen's last row is the first
    row up from there whose pixel in that column differs."""
    stride = width * 4

    def at(row):
        o = row * stride + x * 4
        return px[o:o + 3]

    row = top + client_h - 1
    bar = at(row)
    while row > top and at(row) == bar:
        row -= 1
    return row - h + 1


def run(a, grabber, box, cfg_hash, image_hash):
    start = time.perf_counter()
    frames = open(a.out / "frames.txt", "w")
    changes = []
    seen = {}
    windows = {}
    last_hash, last_t = None, None
    gaps = []
    grabs = 0
    while True:
        t = (time.perf_counter() - start) * 1000.0
        if t >= a.seconds * 1000.0:
            break
        view = grabber.grab_screen()
        if view is None:
            continue
        digest = xxhash.xxh3_128(view).hexdigest()
        grabs += 1
        frames.write(f"{t:.1f} {digest}\n")
        if last_t is not None:
            gaps.append(t - last_t)
        if digest != last_hash:
            changes.append((t, last_t, digest))
            if digest not in seen:
                seen[digest] = (t, bytes(view))
            # 86Box's toolbar, with its speed, only at a change: it costs
            # a grab of its own, after the screen's.
            top = grabber.grab_top()
            if top is not None:
                windows[t] = top
        last_hash, last_t = digest, t
        if box.poll() is not None:
            sys.exit("86Box ended while grabbing")
    frames.close()
    x, y, w, h = grabber.crop
    for digest, (t, shot) in seen.items():
        (a.out / "shots" / f"{t:08.1f}-{digest}.png").write_bytes(window_shot.png(w, h, shot))
    for t, px in windows.items():
        (a.out / "window" / f"{t:08.1f}.png").write_bytes(
            window_shot.png(grabber.width, grabber.top_h, px))
    gaps.sort()
    with open(a.out / "changes.txt", "w", newline="\n") as out:
        out.write("# NFL Football's start on WfW 3.11 in 86Box, grabbed by capture.py\n")
        out.write(f"# 86box.cfg {cfg_hash}, disk image {image_hash} (XXH3-128, as kept)\n")
        out.write(f"# NFLRUN16.EXE {file_hash(a.runner)}\n")
        out.write(f"# screen {w}x{h}, {grabs} grabs in {a.seconds:.0f} s, grab spacing "
                  f"median {gaps[len(gaps) // 2]:.2f} ms, max {gaps[-1]:.2f} ms\n")
        out.write("# ms, ms of the grab before, picture (XXH3-128 of BGRA pixels)\n")
        for t, before, digest in changes:
            b = "-" if before is None else f"{before:.1f}"
            out.write(f"{t:.1f} {b} {digest}\n")
    print(f"{grabs} grabs, {len(changes)} changes, {len(seen)} pictures", flush=True)


if __name__ == "__main__":
    main()
