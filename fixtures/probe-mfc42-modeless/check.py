"""Confirm missing ordinal on main and the modeless dialog transcript."""

import re
import sys
from pathlib import Path


def check(run, expected_exit):
    log = (run / "emulator.log").read_text(errors="replace")
    exits = re.findall(r"PRB\.EXE ended with exit code ([0-9A-Fa-f]+)", log)
    if [int(code, 16) for code in exits] != [expected_exit]:
        raise SystemExit(f"{run.name}: expected exit {expected_exit}, got {exits}")


def main():
    if len(sys.argv) not in (3, 4) or (len(sys.argv) == 4 and sys.argv[3] != "actions"):
        raise SystemExit("usage: python check.py MISSING_RUN FIXED_RUN [actions]")
    missing, fixed = map(Path, sys.argv[1:3])
    check(missing, 3)
    check(fixed, 0)
    actual = (fixed / "overlay-C" / "PRB.TXT").read_bytes().splitlines()[1:]
    cases = ["results-win98se"] if len(sys.argv) == 3 else ["actions-421", "actions-win98se"]
    for case in cases:
        expected = Path(__file__).with_name(f"{case}.txt").read_bytes().splitlines()[1:]
        if actual != expected:
            raise SystemExit(f"{fixed.name}: dialog results differ from {case}")
    print(f"Exits 3 and 0, all {len(actual)} lines after the runtime path match.")


if __name__ == "__main__":
    main()
