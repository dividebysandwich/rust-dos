#!/usr/bin/env python3
"""run_board.py NAME MACHINE_DIR BPP [full]

Runs the probe on a copy of an 86Box machine folder with Windows 98 SE
installed (86box.cfg, nvr, the image): copies the folder to work-NAME,
puts GDB16.EXE as C:\\CAL.EXE, GDB32.EXE as C:\\GDB32.EXE and
DEPTH<BPP>.EXE as C:\\DEPTH.EXE on the copy's image, sets WIN.INI's
run= to C:\\DEPTH.EXE, starts 86Box (RUST_DOS_86BOX) on the copy, waits
for the log's "done" and writes it to results/NAME.txt. The machine
folder isn't changed. With "full", it runs FULL.EXE as C:\\CAL.EXE
instead, waits for FULL.LOG, and copies the files of indices it
writes (F8.BIN and the rest, full.c says which) to NAME-F8.BIN and so
on in WORK_DIR, for check.py.
WORK_DIR is where the copy goes (this folder unless set), and TIMEOUT
is the seconds it may take. Made from fixtures/probe-gdi-blit's
run_board.py.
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

name, machine, bpp = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3]
full = sys.argv[4:] == ["full"]
log_name = "\\FULL.LOG" if full else "\\GDB.LOG"
if full:
    probes = [(here / "FULL.EXE", "\\CAL.EXE")]
else:
    probes = [(here / "GDB16.EXE", "\\CAL.EXE"), (here / "GDB32.EXE", "\\GDB32.EXE")]
work = pathlib.Path(os.environ.get("WORK_DIR", here)) / f"work-{name}"
if work.exists():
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
# copyfile leaves a read-only base's flag behind, so a later run can
# delete the copy.
shutil.copytree(machine / "nvr", work / "nvr", copy_function=shutil.copyfile)
shutil.copyfile(machine / image_name, image)
with fat_image.Volume(str(image), write=True) as v:
    guest_probe.install(
        v, "windows",
        probes + [(here / f"DEPTH{bpp}.EXE", "\\DEPTH.EXE")],
        [], "C:\\DEPTH.EXE", log_name, "C:\\WINDOWS")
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
    if full:
        for part in ("F8", "F4", "F1", "C8", "C4", "C1", "P8", "P4", "P1", "K8", "S8",
                     "B8"):
            bits = guest_probe.read_log(str(image), f"\\{part}.BIN")
            target = work.parent / f"{name}-{part}.BIN"
            if bits is None:
                # At a depth other than 16 bits FULL.EXE writes none. At
                # 16 bits a file that can't be read stops the run, so that
                # check.py never reads one an earlier run left.
                if bpp == "16":
                    sys.exit(f"{part}.BIN can't be read")
                target.unlink(missing_ok=True)
                continue
            target.write_bytes(bits)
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
