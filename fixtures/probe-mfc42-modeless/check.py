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
    variant = sys.argv[3] if len(sys.argv) == 4 else "results"
    if len(sys.argv) not in (3, 4) or variant not in ("results", "actions", "defaults", "ddx"):
        raise SystemExit("usage: python check.py MISSING_RUN FIXED_RUN [actions|defaults|ddx]")
    missing, fixed = map(Path, sys.argv[1:3])
    if variant == "ddx":
        check(missing, 0)
        old = (missing / "overlay-C" / "PRB.TXT").read_bytes().splitlines()
        if not any(row.startswith(b"created attached=0 mapped=0 lookup=0") for row in old):
            raise SystemExit("Expected the modeless button to be unbound on main")
    else:
        check(missing, 3)
    check(fixed, 0)
    actual = (fixed / "overlay-C" / "PRB.TXT").read_bytes().splitlines()[1:]
    editions = ["win98se"] if variant == "results" else ["421", "win98se"]
    for edition in editions:
        case = f"{variant}-{edition}"
        expected = Path(__file__).with_name(f"{case}.txt").read_bytes().splitlines()[1:]
        if variant == "defaults":
            # The built-in runtime only has the numeric constructor.
            if expected.count(b"default ctor 326") != 2:
                raise SystemExit(f"{case}: expected two default constructors")
            expected = [b"zero id ctor 324" if row == b"default ctor 326" else row
                        for row in expected]
        if actual != expected:
            raise SystemExit(f"{fixed.name}: dialog results differ from {case}")
    print(f"Exit codes and {len(actual)} lines checked for {variant}.")


if __name__ == "__main__":
    main()
