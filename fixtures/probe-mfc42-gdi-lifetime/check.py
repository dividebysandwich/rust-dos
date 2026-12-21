"""Compare the handle lifetime probe against both Windows 98 SE runs."""

import re
import sys
from pathlib import Path


def check(run, expected_exit):
    log = (run / "emulator.log").read_text(errors="replace")
    exits = re.findall(r"PRB\.EXE ended with exit code ([0-9A-Fa-f]+)", log)
    if [int(code, 16) for code in exits] != [expected_exit]:
        raise SystemExit(f"{run.name}: expected exit {expected_exit}, got {exits}")


def transcript(path):
    lines = path.read_bytes().splitlines()
    if len(lines) != 29 or not lines[0].startswith(b"loaded=") or lines[-1] != b"done":
        raise SystemExit(f"Incomplete output from {path}")
    return lines[1:]


if len(sys.argv) != 3:
    raise SystemExit("usage: python check.py MISSING_RUN FIXED_RUN")
missing, fixed = map(Path, sys.argv[1:])
check(missing, 3)
check(fixed, 0)
baseline = (missing / "overlay-C" / "PRB.TXT").read_bytes().splitlines()
if baseline[1:] != [b"stock pen clear=1 live=1 same=1 field=0"]:
    raise SystemExit("Expected the old temporary stock pen lookup to return a cleared field")
actual = transcript(fixed / "overlay-C" / "PRB.TXT")
for edition in ("421", "win98se"):
    if actual != transcript(Path(__file__).with_name(f"results-{edition}.txt")):
        raise SystemExit(f"Object state differs from {edition}")
print(f"Exits 3 and 0, {len(actual)} lines match both Windows 98 SE runs.")
