"""Check both PRB.EXE exits and the entire normalized control ID transcript log."""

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
    for edition in ("421", "win98se"):
        expected = transcript(Path(__file__).with_name(f"results-{edition}.txt"))
        if actual != expected:
            raise SystemExit(f"{fixed.name}: control ID transcript differs from {edition}")
    print(f"Exits 3 and 0, both references match all {len(actual)} normalized lines.")


if __name__ == "__main__":
    main()
