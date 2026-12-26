"""analyse.py RUN: the checks of RULES.md for v3z.c's run, except control 1
(control1.py has that one). It prints each case's registers, what differs
from bias 0's, and what Z's and W's levels follow. W's aren't in the
result, because its W is NaN (RULES-W.md). The first version was written
before any run. Every check but those of the markers, the cases' calls
and orders A and B was added after the results (README.md). Exits 1 if a
check fails, and says which.
"""

import os
import sys
from fractions import Fraction

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import records as R  # noqa: E402

OTHER = ("path", "alpha", "fog", "setup", "drgb")
# The documented values that were tried. The others are judged apart.
IN_RANGE = (0, 1, 2, 8, 16)


def group_of(c):
    return c["mode"], c["order"], c["set"], c["depth"]


def compared(t):
    """The registers that RULES.md compares."""
    return {"fbz": t["fbz"], "za": t["za"], "z": t["z"], "w": t["w"],
            "vertices": tuple(v[:2] for v in t["S"])}


def bases(rows):
    """Each group's first bias 0 triangle."""
    out = {}
    for c, t in rows:
        if int(c["bias"], 16) == 0:
            out.setdefault(group_of(c), t)
    return out


def analyse(run, expected):
    """What RULES.md asks of the first two programs. Returns V3Z.TXT's
    lines, (case, triangle) for each case, and what's wrong."""
    lines, rows, bad = R.read_run(run, R.FIELDS, expected)
    for line in lines:
        if not line.startswith("case "):
            print(line)
    drivers = [x for x in lines if x.startswith("driver=")]
    if len(drivers) != 1 or " version=4.11.1.1151 " not in drivers[0]:
        bad.append("the driver isn't version 4.11.1.1151")

    base = bases(rows)
    for c, t in rows:
        v = compared(t)
        b = base.get(group_of(c))
        diff = "no bias 0 to compare with" if b is None else \
            ",".join(k for k in v if v[k] != compared(b)[k]) or "same as bias 0"
        fbz = int(t["fbz"], 16)
        print(f"{' '.join(group_of(c))} bias={int(c['bias'], 16):X} read={int(c['read'], 16):X} "
              f"fbz={fbz:08X} (W={fbz >> 3 & 1} depth={fbz >> 4 & 1} func={fbz >> 5 & 7} "
              f"write={fbz >> 10 & 1} BIAS={fbz >> 16 & 1} source={fbz >> 20 & 1} "
              f"float_z={fbz >> 21 & 1}) level={R.level(t)} za={t['za']} z={t['z']} w={t['w']} "
              f"vertices={[(R.f32(z), R.f32(w)) for z, w in v['vertices']]} [{diff}]")
        if R.fbz_bit(t, 3) != (c["mode"] == "W"):
            bad.append(f"case {c['n']}: fbzMode bit 3 doesn't match the mode")

    print("== CONTROL 2, orders A and B")
    seen = {"A": {}, "B": {}}
    for c, t in rows:
        if c["order"] in seen:
            seen[c["order"]][c["mode"], c["set"], c["depth"], c["bias"]] = compared(t)
    for key in sorted(seen["A"].keys() | seen["B"].keys()):
        a, b = seen["A"].get(key), seen["B"].get(key)
        if a is None or b is None:
            bad.append(f"control 2: {key} isn't there in both orders")
        elif a != b:
            bad.append(f"control 2: {key} differs: {a} and {b}")
    print(len(seen["A"].keys() & seen["B"].keys()), "pairs compared")

    print("== other registers, every value with its groups")
    for k in OTHER:
        values = {}
        for c, t in rows:
            values.setdefault(t[k], set()).add((c["mode"], c["set"]))
        for value, groups in values.items():
            print(k, value, sorted(groups))
    return lines, rows, bad


def linear(rows):
    """RULES.md's outcome 1. Returns every k, and why it isn't met."""
    ks, why = set(), []
    base = bases(rows)
    for c, t in rows:
        name, bias, level = f"case {c['n']}", int(c["bias"], 16), R.level(t)
        on = R.fbz_bit(t, 16)
        if R.fbz_bit(t, 20):
            why.append(f"{name}: fbzMode bit 20 is on")
        if bias:
            ks.add(Fraction(-level, bias))
            if not on:
                why.append(f"{name}: fbzMode bit 16 is off")
        elif on and level:
            why.append(f"{name}: ZBIAS 0 has the level {level}")
        b = base.get(group_of(c))
        if b is None:
            why.append(f"{name}: no bias 0 to compare with")
            continue
        changed = [k for k in ("z", "w", "vertices") if compared(t)[k] != compared(b)[k]]
        if changed:
            why.append(f"{name}: these differ from bias 0's: {changed}")
    if len(ks) != 1 or ks == {0}:
        why.append("there isn't one k")
    return sorted(ks), why


def main():
    lines, rows, bad = analyse(sys.argv[1], R.FIRST)
    print("== OUTCOME 1 (LINEAR), ZBIAS 0, 1, 2, 8 and 16")
    for mode in "ZW":
        ks, why = linear([(c, t) for c, t in rows if c["mode"] == mode and c["order"] in ("A", "B")
                          and int(c["bias"], 16) in IN_RANGE])
        print(f"by {mode}: k is {' and '.join(map(str, ks)) or 'not there'};", why or "it's met")
        if mode == "Z":
            bad += [f"by Z: {x}" for x in why]
        else:
            print("W's outcome isn't used: its W is NaN (RULES-W.md).")
    print("== judged apart, or only recorded")
    for c, t in rows:
        bias = int(c["bias"], 16)
        if bias and (bias not in IN_RANGE or c["read"] != c["bias"]):
            print(*group_of(c), f"bias={bias:X} read={int(c['read'], 16):X} level={R.level(t)}")
    R.finish(bad)


if __name__ == "__main__":
    main()
