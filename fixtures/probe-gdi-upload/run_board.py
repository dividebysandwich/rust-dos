#!/usr/bin/env python3
"""run_board.py NAME MACHINE_DIR EXE BPP [cfg overrides SECTION.KEY=VALUE ...]

Runs a probe on a machine folder's Windows 98 SE image whose board
isn't guest_probe.py's standard AX6BC (the 486, the Pentiums, the
Pentium Pro, the K6-2): copies the folder (86box.cfg, nvr, image) to a
work folder, puts EXE.EXE as CAL.EXE and DEPTH<BPP>.EXE as DEPTH.EXE on
the copy, sets WIN.INI's run=, starts 86Box (RUST_DOS_86BOX, set up as
for tools/guest_probe.py) on the display DISPLAY names, waits
for the log's "done" and writes it to results/NAME.txt. PROBE_LOG names
the log (CAL.LOG unless set), TIMEOUT the seconds it may take, and
BOOT_ESC set presses Escape (xkey.py) for the first minute, for boards
whose BIOS waits at a prompt each start. With BPP 0, for Windows 3.1,
which has no ChangeDisplaySettings, run= starts the probe itself, at
the driver's depth; COLOR_FORMAT sets that depth first, as SYSTEM.INI's
[display] color-format (S3's Windows 3.1 driver takes 8, 16 and 32).
WORK names the folder the copy goes in, work-NAME here unless set; the
script replaces it only if it is empty or an earlier run's copy.
BOOT_ESC needs Linux; the rest runs on Windows too.
"""
import configparser
import os
import pathlib
import shutil
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parent
tools = here.parent.parent / "tools"
sys.path.insert(0, str(tools))
import fat_image  # noqa: E402
import guest_probe  # noqa: E402

name, machine, exe, bpp = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4]
overrides = sys.argv[5:]
work = pathlib.Path(os.environ.get("WORK", here / f"work-{name}"))
# A folder that WORK names goes only if it is empty or a copy this script
# made, which it marks: a WORK that names some other folder stops the run.
mark = work / ".run_board"
if "WORK" in os.environ and work.exists() and any(work.iterdir()) and not mark.exists():
    sys.exit(f"WORK={work} isn't empty or a copy run_board.py marked: not removing it")
if work.exists():
    # The machine folder's CMOS file may be read-only, and so its copy.
    for f in work.rglob("*"):
        f.chmod(0o666 if f.is_file() else 0o777)
    shutil.rmtree(work)
work.mkdir(parents=True)
mark.touch()
cfg = configparser.ConfigParser()
cfg.optionxform = str
cfg.read(machine / "86box.cfg", encoding="utf-8-sig")
for o in overrides:
    key, value = o.split("=", 1)
    section, k = key.split(".", 1)
    if not cfg.has_section(section):
        cfg.add_section(section)
    cfg[section][k] = value
image_name = cfg["Hard disks"]["hdd_01_fn"]
with open(work / "86box.cfg", "w") as f:
    cfg.write(f)
shutil.copytree(machine / "nvr", work / "nvr")
image = work / image_name
posix = os.name == "posix"
if posix:
    subprocess.run(["cp", "--sparse=always", str(machine / image_name), str(image)], check=True)
else:
    shutil.copyfile(machine / image_name, image)
# EXE names a probe of this folder, or a path to one that ends in .EXE.
exe_path = pathlib.Path(exe) if exe.upper().endswith(".EXE") else here / f"{exe}.EXE"
puts = [(exe_path, "\\CAL.EXE")]
if bpp != "0":
    puts.append((here / f"DEPTH{bpp}.EXE", "\\DEPTH.EXE"))
with fat_image.Volume(str(image), write=True) as v:
    guest_probe.install(
        v, "windows", puts, [], "C:\\CAL.EXE" if bpp == "0" else "C:\\DEPTH.EXE",
        "\\" + os.environ.get("PROBE_LOG", "CAL.LOG"), "C:\\WINDOWS")
    v.delete("\\DEPTH.LOG")
    if os.environ.get("COLOR_FORMAT"):
        ini = v.read_file("\\WINDOWS\\SYSTEM.INI").split(b"\r\n")
        section, set_it = b"", False
        for i, line in enumerate(ini):
            if line.startswith(b"["):
                section = line.strip().lower()
            elif (section == b"[display]"
                  and line.split(b"=", 1)[0].strip().lower() == b"color-format"):
                ini[i] = b"color-format=" + os.environ["COLOR_FORMAT"].encode()
                set_it = True
        # Without the key the driver keeps its depth, which the log's name
        # would then misstate.
        if not set_it:
            sys.exit("COLOR_FORMAT: SYSTEM.INI's [display] has no color-format")
        v.write_file("\\WINDOWS\\SYSTEM.INI", b"\r\n".join(ini))

env = dict(os.environ, ALSOFT_DRIVERS="null")
box = subprocess.Popen(
    [os.environ["RUST_DOS_86BOX"], "-P", str(work), "-N"],
    cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=open(work / "86box.out", "w"),
    stderr=subprocess.STDOUT, start_new_session=posix)
try:
    deadline = time.monotonic() + float(os.environ.get("TIMEOUT", "2400"))
    log = None
    # Boards whose BIOS stops at a prompt each start (the VS440FX's
    # "NVRAM cleared, <ESC> to Boot") get Escape for their first minute.
    keys_until = time.monotonic() + 60 if os.environ.get("BOOT_ESC") else 0
    while time.monotonic() < deadline:
        if time.monotonic() < keys_until:
            # 86Box's window is named for the folder it runs in.
            subprocess.run(["python3", "-I", str(here / "xkey.py"), f"{work.name} ", "Escape"],
                           env=env)
        time.sleep(5)
        # A quiet window (docs/run-lock.md, "Poll loops") ends the run.
        quiet = os.environ.get("RUST_DOS_QUIET_FLAG")
        if quiet and os.path.exists(quiet):
            sys.exit("quiet flag")
        depth = guest_probe.read_log(str(image), "\\DEPTH.LOG")
        if depth and not depth.rstrip().endswith(b")=0"):
            (here / "results").mkdir(exist_ok=True)
            (here / "results" / f"{name}.txt").write_bytes(b"depth failed: " + depth)
            sys.exit("depth failed: " + depth.decode("latin-1"))
        data = guest_probe.read_log(str(image), "\\" + os.environ.get("PROBE_LOG", "CAL.LOG"))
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
    # 86Box and whatever started it (an AppImage's AppRun) are one group.
    if posix:
        try:
            os.killpg(box.pid, 9)
        except ProcessLookupError:
            pass
    elif box.poll() is None:
        box.kill()
    box.wait()
