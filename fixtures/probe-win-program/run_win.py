#!/usr/bin/env python3
"""run_win.py MACHINE_DIR OUT: what `win game` starts from a batch file
on Windows for Workgroups 3.11, on a copy of an 86Box machine folder
(86box.cfg, nvr, the image), made in work/ here. Writes C:\\WIN.TXT to
OUT. TOOLS is the checkout's tools folder, RUST_DOS_86BOX 86Box's
program."""
import configparser
import os
import pathlib
import shutil
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, os.environ["TOOLS"])
import fat_image  # noqa: E402
import guest_probe  # noqa: E402


def com(text):
    """A DOS program that adds `text` to C:\\WIN.TXT and ends with 3."""
    code = bytearray.fromhex(
        "B8013D BA0000 CD21 89C3 B80242 31C9 31D2 CD21 B440 B90000 BA0000 CD21 B43E CD21 B8034C CD21")
    name = 0x100 + len(code)
    text = f"  DOS started {text}\r\n".encode()
    code[4:6] = name.to_bytes(2, "little")
    code[22:24] = len(text).to_bytes(2, "little")
    code[25:27] = (name + 11).to_bytes(2, "little")
    return bytes(code) + b"C:\\WIN.TXT\0" + text


def bat(text):
    return f"@echo   DOS started {text}>>C:\\WIN.TXT\r\n".encode()


exe = (here / "GAME.EXE").read_bytes()
cases = {
    "1": ("GAME.COM alone", ["COM"], "game"),
    "2": ("GAME.EXE alone", ["EXE"], "game one two"),
    "3": ("GAME.COM and GAME.EXE", ["COM", "EXE"], "game"),
    "4": ("GAME.EXE and GAME.BAT", ["EXE", "BAT"], "game"),
    "5": ("GAME.EXE, and GAME.COM in a folder of PATH", ["EXE"], "game"),
    "6": ("GAME.BAT by its full name", ["BAT"], "game.bat"),
    "7": ("GAME.BAT alone", ["BAT"], "game"),
    "8": ("GAME.COM, and GAME.COM in a folder of PATH", ["COM"], "game"),
    "9": ("GAME.BAT, and GAME.EXE in a folder of PATH", ["BAT"], "game"),
    "A": ("only GAME.BAT in a folder of PATH", [], "game"),
    "G": ("GAME.EXE and GAME.BAT, the batch file by its full name", ["EXE", "BAT"], "game.bat"),
    "C": ("GAME.COM and GAME.EXE, the second by its full name", ["COM", "EXE"], "game.exe"),
    "D": ("GAME.EXE in a folder of PATH by its full name", [], "game.exe"),
    "H": ("GAME.BAT in the folder SUB", [], "sub\\game"),
    "F": ("GAME.EXE in the folder SUB, and GAME.COM in one of PATH", [], "sub\\game"),
}
machine, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
work = here / "work"
if work.exists():
    shutil.rmtree(work)
work.mkdir()
cfg = configparser.ConfigParser()
cfg.optionxform = str
cfg.read(machine / "86box.cfg", encoding="utf-8-sig")
image = work / "disk.img"
shutil.copyfile(machine / cfg["Hard disks"]["hdd_01_fn"], image)
cfg["Hard disks"]["hdd_01_fn"] = image.name
with open(work / "86box.cfg", "w") as f:
    cfg.write(f)
shutil.copytree(machine / "nvr", work / "nvr")
paths = {"5": ";C:\\WP", "8": ";C:\\WP", "9": ";C:\\WE", "A": ";C:\\WB", "D": ";C:\\WE",
         "F": ";C:\\WP"}
batch = ["@echo off", "echo win in a batch file>C:\\WIN.TXT"]
with fat_image.Volume(str(image), write=True) as v:
    puts = [(here / "WX.EXE", "C:\\WX.EXE")]
    guest_probe.install(v, "windows", puts, [], "C:\\WX.EXE", "\\WIN.TXT", "C:\\WINDOWS")
    for key, (what, files, line) in cases.items():
        folder = f"C:\\W{key}"
        for kind in files:
            data = {"COM": com, "BAT": bat}.get(kind, lambda _: exe)(f"{folder}\\GAME.{kind}")
            v.write_file(f"{folder}\\GAME.{kind}", data)
        v.write_file(f"{folder}\\X.TXT", b"x")
        batch += ["PATH C:\\WINDOWS;C:\\DOS" + paths.get(key, ""),
                  f"cd {folder}", f"echo {what}: win {line}>>C:\\WIN.TXT", f"win {line}"]
        batch += [f"if errorlevel {n} if not errorlevel {n + 1} echo   errorlevel {n}>>C:\\WIN.TXT"
                  for n in range(7)]
    v.write_file("C:\\WH\\SUB\\GAME.BAT", bat("C:\\WH\\SUB\\GAME.BAT"))
    v.write_file("C:\\WF\\SUB\\GAME.EXE", exe)
    v.write_file("C:\\WP\\GAME.COM", com("C:\\WP\\GAME.COM"))
    v.write_file("C:\\WE\\GAME.EXE", exe)
    v.write_file("C:\\WB\\GAME.BAT", bat("C:\\WB\\GAME.BAT"))
    batch.append("echo done>>C:\\WIN.TXT")
    v.write_file("C:\\RUN.BAT", "\r\n".join(batch + [""]).encode())
    start = v.read_file("\\AUTOEXEC.BAT").decode("latin-1").splitlines()
    assert start[-1].strip().upper() == "WIN" or start[-2].strip().upper() == "WIN", start
    start = [line for line in start if line.strip().upper() not in ("WIN", "")] + ["C:\\RUN.BAT", ""]
    v.write_file("\\AUTOEXEC.BAT", "\r\n".join(start).encode("latin-1"))
box = subprocess.Popen([os.environ["RUST_DOS_86BOX"], "-P", str(work)], cwd=work,
                       stdin=subprocess.DEVNULL, stdout=open(work / "86box.out", "w"),
                       stderr=subprocess.STDOUT)
print("86Box started, process", box.pid, flush=True)
try:
    end = time.monotonic() + float(os.environ.get("TIMEOUT", "900"))
    log = b""
    while time.monotonic() < end and b"\ndone" not in log.replace(b"\r", b""):
        time.sleep(5)
        log = guest_probe.read_log(str(image), "\\WIN.TXT") or log
finally:
    box.kill()
    box.wait()
out.write_bytes(log.replace(b"\r\n", b"\n"))
print(log.decode("latin-1"))
