"""Check the exits, version differences and all CString search cases."""

import re
import sys
from pathlib import Path


def check(run, expected_exit):
    log = (run / "emulator.log").read_text(errors="replace")
    exits = re.findall(r"PRB\.EXE ended with exit code ([0-9A-Fa-f]+)", log)
    if [int(code, 16) for code in exits] != [expected_exit]:
        raise SystemExit(f"{run.name}: expected exit {expected_exit}, got {exits}")


def transcript(path):
    return [s for s in path.read_bytes().splitlines() if not s.startswith(b"loaded=")]


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python check.py MISSING_RUN FIXED_RUN")
    missing, fixed = map(Path, sys.argv[1:])
    check(missing, 3)
    check(fixed, 0)
    actual = transcript(fixed / "overlay-C" / "PRB.TXT")
    game = transcript(Path(__file__).with_name("results-421.txt"))
    system = transcript(Path(__file__).with_name("results-win98se.txt"))
    if len(game) != 22 or len(system) != len(game):
        raise SystemExit("Incomplete native transcript")
    # The built-in library models the Windows 98 SE system version.
    if actual != system:
        raise SystemExit(f"{fixed.name}: CString search differs from Windows 98 SE")
    differences = [(a, b) for a, b in zip(game, system) if a != b]
    expected = [
        (b"default end offset=0", b"default end offset=-1"),
        (b"empty shared=0 length=0 capacity=8", b"empty shared=0 length=0 capacity=64"),
        (b"buffer end offset=0", b"buffer end offset=-1"),
        (b"empty end offset=0", b"empty end offset=-1"),
    ]
    if [(a.split(b" last=")[0], b.split(b" last=")[0]) for a, b in differences] != expected:
        raise SystemExit("Unexpected version differences")
    print(f"Exits 3 and 0, all {len(actual)} results match Windows 98 SE.")


if __name__ == "__main__":
    main()
