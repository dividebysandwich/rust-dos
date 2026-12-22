#!/usr/bin/env python3
"""run_board.py NAME MACHINE_DIR EXE BPP

Runs EXE.EXE of this folder (RES16) on a copy of an 86Box
machine folder with Windows 98 SE installed (86box.cfg, nvr, the
image), such as a board that isn't tools/guest_probe.py's standard
AX6BC: copies the folder to work-NAME, puts EXE.EXE as C:\\CAL.EXE and
DEPTH<BPP>.EXE as C:\\DEPTH.EXE on the copy's image, sets WIN.INI's
run= to C:\\DEPTH.EXE, starts 86Box (RUST_DOS_86BOX) on the copy, waits
for the log's "done" and writes it to results/NAME.txt. The machine
folder isn't changed. PROBE_LOG names the log (RES.LOG unless set) and
TIMEOUT the seconds it may take. With BPP 0, for Windows 3.1, which
has no ChangeDisplaySettings, run= starts the probe itself, at the
driver's depth. As fixtures/probe-gdi-upload's run_board.py, which
runs on Linux only.
"""
import configparser
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent.parent / "tools"))
import fat_image  # noqa: E402
import guest_probe  # noqa: E402

name, machine, exe, bpp = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4]
log_name = "\\" + os.environ.get("PROBE_LOG", "RES.LOG")
work = here / f"work-{name}"
if work.exists():
    # The machine folder's CMOS file may be read-only, and so its copy.
    for f in work.rglob("*"):
        f.chmod(0o666 if f.is_file() else 0o777)
    shutil.rmtree(work)
work.mkdir()
cfg = configparser.ConfigParser()
cfg.optionxform = str
cfg.read(machine / "86box.cfg", encoding="utf-8-sig")
image_name = cfg["Hard disks"]["hdd_01_fn"]
image = work / pathlib.Path(image_name).name
cfg["Hard disks"]["hdd_01_fn"] = image.name
with open(work / "86box.cfg", "w") as f:
    cfg.write(f)
shutil.copytree(machine / "nvr", work / "nvr")
shutil.copyfile(machine / image_name, image)
puts = [(here / f"{exe}.EXE", "\\CAL.EXE")]
if bpp != "0":
    puts.append((here / f"DEPTH{bpp}.EXE", "\\DEPTH.EXE"))
with fat_image.Volume(str(image), write=True) as v:
    guest_probe.install(
        v, "windows", puts, [], "C:\\CAL.EXE" if bpp == "0" else "C:\\DEPTH.EXE",
        log_name, "C:\\WINDOWS")
    v.delete("\\DEPTH.LOG")

posix = os.name == "posix"
box = subprocess.Popen(
    [os.environ["RUST_DOS_86BOX"], "-P", str(work)], cwd=work, stdin=subprocess.DEVNULL,
    stdout=open(work / "86box.out", "w"), stderr=subprocess.STDOUT, start_new_session=posix)
print(f"86Box started, process {box.pid}", flush=True)
try:
    deadline = time.monotonic() + float(os.environ.get("TIMEOUT", "2400"))
    log = None
    while time.monotonic() < deadline:
        time.sleep(5)
        depth = guest_probe.read_log(str(image), "\\DEPTH.LOG")
        if depth and not depth.rstrip().endswith(b")=0"):
            sys.exit("depth failed: " + depth.decode("latin-1"))
        data = guest_probe.read_log(str(image), log_name)
        lines = data.splitlines() if data else []
        if lines and lines[-1].strip() == b"done":
            log = data
            break
        if box.poll() is not None:
            sys.exit("86Box ended")
    if log is None:
        sys.exit("timed out")
    (here / "results").mkdir(exist_ok=True)
    (here / "results" / f"{name}.txt").write_bytes(guest_probe.to_lf(log))
    print(guest_probe.to_lf(log).decode("latin-1"))
finally:
    if box.poll() is None:
        if posix:
            # 86Box and whatever started it (an AppImage's AppRun) are
            # one group.
            os.killpg(box.pid, signal.SIGKILL)
        else:
            box.kill()
    box.wait()
