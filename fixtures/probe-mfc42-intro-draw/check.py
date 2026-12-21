"""Compare the intro drawing probe against both Windows 98 SE runs."""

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
    if len(lines) != 84 or not lines[0].startswith(b"loaded=") or lines[-1] != b"done":
        raise SystemExit(f"Incomplete output from {path}")
    return lines[1:]


if len(sys.argv) != 3:
    raise SystemExit("usage: python check.py MISSING_RUN FIXED_RUN")
missing, fixed = map(Path, sys.argv[1:])
check(missing, 3)
check(fixed, 0)
actual = transcript(fixed / "overlay-C" / "PRB.TXT")
system = transcript(Path(__file__).with_name("results-win98se.txt"))
older = transcript(Path(__file__).with_name("results-421.txt"))
fresh = b"fresh zero=1 last=4242 pop=1 last=4242"
if actual != system or system.count(fresh) != 1:
    raise SystemExit("Drawing state differs from the Windows 98 SE system runtime")
expected = system.copy()
expected[expected.index(fresh)] = b"fresh zero=0 last=4242 pop=1 last=4242"
if older != expected:
    raise SystemExit("Unexpected difference between MFC42 editions")
print(f"Exits 3 and 0, {len(actual)} system lines match, one known 4.21 difference.")
