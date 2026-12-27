#!/usr/bin/env python3
"""Compare rust-dos's logs of DDMIP.EXE, DDMIP2.EXE, DDMIP3.EXE and
DDMIP6.EXE with Windows 98 SE's, line by line.

    python fixtures/probe-ddraw-attach-mipmap/compare.py

Each pair below is a rust-dos log and the Windows log it has to match.
A line that differs must be one of ALLOWED, which says why, or the
script prints it and exits with 1. With every line matched or allowed
it prints how many lines it compared and exits with 0.

rust-dos's logs come from tools/guest_probe.py with --no-86box and
--rust-dos-set windows_color_depth=8, the desktop depth of the 86Box machine,
but DDMIP3.EXE's, which runs with 16 (README.md says why).
rust-dos's default card has texture memory, so DDMIP3.EXE's log goes
against the run with the Voodoo 3, whose card has some too: the S3
ViRGE has none, and refuses textures and depth buffers in video memory.
"""

import difflib
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

# (rust-dos's log, Windows' log)
PAIRS = [
    ("results-rust-dos.txt", "results-win98se-dx8a-86box.txt"),
    ("more-rust-dos.txt", "more-win98se-dx8a-86box.txt"),
    ("more2-rust-dos.txt", "voodoo3-3-win98se-86box.txt"),
    ("ddmip6-rust-dos.txt", "ddmip6-win98se-dx8a-86box.txt"),
]

# The differences that are allowed: (rust-dos's log, the start of the
# Windows line, the start of rust-dos's line, why).
ALLOWED = []

# A Lock of a mipmap in the Voodoo 3's memory fails with 3dfx's driver,
# and ddmip3.c's bytes() then gives DEADBEEF, its mark of a failed Lock.
# rust-dos's Lock succeeds, and gives what Load wrote, or zeros where
# Load failed. ddmip5.c finds Load's bytes in a draw with the texture.
LOCK_SEES_LOAD = ("more2-rust-dos.txt", "pixels DEADBEEF DEADBEEF")


# At 16 bits a pixel, a surface in system memory that is neither plain
# nor a texture takes 555 alone on Windows. Which format the probe's
# desktop had isn't logged (#4479), so rust-dos takes its desktop's 565
# too, and DDMIP6.EXE's line for such caps has DD_OK in the column of
# 565 here. The columns are none, P8, 565, 555, and the rest.
NO = "88760091"
DESKTOP_555 = (
    "ddmip6-rust-dos.txt",
    f": 00000000 {NO} {NO} 00000000 " + " ".join([NO] * 5),
    f": 00000000 {NO} 00000000 00000000 " + " ".join([NO] * 5),
)


def allowed(log, windows, rust):
    for name, w, r, _ in ALLOWED:
        if name == log and windows.startswith(w) and rust.startswith(r):
            return True
    name, w, r = DESKTOP_555
    if name == log and windows.endswith(w) and rust.endswith(r):
        return windows[: -len(w)] == rust[: -len(r)]
    name, mark = LOCK_SEES_LOAD
    if name == log and windows.endswith(mark):
        head = windows[: -len(mark)]
        return rust.startswith(head) and rust[len(head):] in (
            "pixels 11111111 22222222",
            "pixels 00000000 00000000",
        )
    return False


def main():
    bad = 0
    compared = 0
    for rust_name, windows_name in PAIRS:
        rust = (HERE / rust_name).read_text().splitlines()
        windows = (HERE / windows_name).read_text().splitlines()
        compared += len(windows)
        blocks = difflib.SequenceMatcher(None, windows, rust, autojunk=False)
        for op, w0, w1, r0, r1 in blocks.get_opcodes():
            if op == "equal":
                continue
            pairs = zip(windows[w0:w1], rust[r0:r1])
            same_size = w1 - w0 == r1 - r0
            if op == "replace" and same_size and all(
                allowed(rust_name, w, r) for w, r in pairs
            ):
                continue
            bad += 1
            print(f"{rust_name} against {windows_name}, Windows' lines {w0 + 1}-{w1}:")
            for line in windows[w0:w1]:
                print(f"  - {line}")
            for line in rust[r0:r1]:
                print(f"  + {line}")
    if bad:
        print(f"{bad} differences that ALLOWED doesn't have")
        return 1
    print(f"{compared} lines of Windows' logs, all matched or allowed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
