"""What the checking scripts here share. It reads a run's V3Z.TXT and
reg.log, and checks what the records of all three programs need. Written
after the measurements (README.md, "Checking the results").
"""

import os
import re
import struct
import sys

HEX = "[0-9A-F]{8}"


def _ints(n):
    return ",".join([r"-?\d+"] * n)


# reglog.patch's two kinds of line.
TRIANGLE = re.compile(
    "T "
    + " ".join(
        [f"{k}={HEX}" for k in ("fbz", "za", "path", "alpha", "fog", "setup")]
        + [f"{k}={_ints(n)}" for k, n in (("rgb", 3), ("drgb", 6), ("z", 3), ("w", 3))]
        + [f"{k}={_ints(2)}" for k in "abc"]
    )
)
VERTICES = re.compile(rf"S setup={HEX}(?: \| z={HEX} wb={HEX} w0={HEX} rgba=\S+){{3}}")

# The fields of a case line. Those in HEX_FIELDS are eight hex digits.
CALLS = ("set_hr", "get_hr", "draw_hr")
FIELDS = ["mode", "order", "set", "depth", "bias", "marker", "set_hr", "get_hr", "read", "draw_hr"]
P_FIELDS = ["block", "name", "fvf", "v", "bias", "marker", "set_hr", "get_hr", "read", "draw_hr"]
HEX_FIELDS = ("fvf", "bias", "read") + CALLS


def _cases(biases, modes):
    """The cases of v3z.c and v3w.c, in the order they draw them."""
    out = []
    for mode, sets, depths in modes:
        for states in sets:
            for depth in depths:
                for order, values in biases:
                    for bias in values:
                        out.append({"mode": mode, "order": order, "set": states, "depth": depth,
                                    "bias": "%08X" % bias})
    return out


SETS, DEPTHS = ("opaque", "blend"), ("near", "far")
FIRST = _cases(
    (("A", (0, 1, 2, 8, 16, 17)), ("B", (17, 8, 0, 16, 2, 1)), ("outside", (32, 0, 255, 0, 0xFFFFFFFE, 0))),
    (("Z", SETS, DEPTHS), ("W", SETS, DEPTHS)),
)
SECOND = _cases(
    (("A", (0, 1, 2, 16, 17)), ("B", (17, 0, 16, 2, 1))),
    (("Z", SETS[:1], DEPTHS[:1]), ("W", SETS, DEPTHS)),
)


def f32(digits):
    return struct.unpack(">f", bytes.fromhex(digits))[0]


def marker(n):
    """Case n's colour."""
    return "%02X%02X5A" % (n & 255, 128 + n // 256)


def failed(hr):
    return int(hr, 16) >> 31 == 1


def level(t):
    """zaColor's low 16 bits as a signed number."""
    low = int(t["za"], 16) & 0xFFFF
    return low - 0x10000 if low & 0x8000 else low


def fbz_bit(t, n):
    return int(t["fbz"], 16) >> n & 1


def read_text(path):
    try:
        with open(path, encoding="latin-1") as f:
            return f.read()
    except OSError as e:
        sys.exit(f"can't read a file: {e}")


def text_lines(run):
    """V3Z.TXT's lines that aren't empty."""
    text = read_text(os.path.join(run, "V3Z.TXT"))
    return [x.strip() for x in text.split("\n") if x.strip()]


def read_case(line, fields, bad):
    """A case line's fields with its number as "n", or None."""
    m = re.fullmatch(r"case (\d+)((?: \w+=\S+)+)", line)
    pairs = re.findall(r"(\w+)=(\S+)", m[2]) if m else []
    c = dict(pairs)
    if [k for k, _ in pairs] != fields or not re.fullmatch("[0-9A-F]{6}", c["marker"]) \
            or not all(re.fullmatch(HEX, c[k]) for k in HEX_FIELDS if k in c):
        bad.append(f"not a whole case line: {line[:60]}")
        return None
    c["n"] = int(m[1])
    return c


def read_log(run, bad):
    """reg.log's triangles by their colour, and how many there are. Each is
    the T line's fields, with "S" the z, wb and w0 of its three vertices,
    which is empty if the setup unit's S line isn't there."""
    text = read_text(os.path.join(run, "reg.log"))
    if not text.endswith("\n"):
        bad.append("reg.log doesn't end with a whole line")
    found, setup, total = {}, None, 0
    for line in text.splitlines():
        if VERTICES.fullmatch(line):
            setup = line
        elif TRIANGLE.fullmatch(line):
            total += 1
            t = dict(re.findall(r"(\w+)=(\S+)", line))
            t["S"] = re.findall(r" z=(\w+) wb=(\w+) w0=(\w+)", setup) if setup else []
            setup = None
            rgb = [int(x) >> 12 for x in t["rgb"].split(",")]
            if all(0 <= x < 256 for x in rgb):
                found.setdefault("%02X%02X%02X" % tuple(rgb), []).append(t)
        else:
            bad.append(f"not a whole line in reg.log: {line[:60]}")
    return found, total


def read_run(run, fields, expected):
    """Returns V3Z.TXT's lines, (case, triangle) for each case that has
    one, and a list of what's wrong. EXPECTED has each case's fields that
    are known, in order."""
    bad = []
    lines = text_lines(run)
    count = len(expected)
    if lines[-1:] != ["end"]:
        bad.append("V3Z.TXT doesn't end with end")
    if lines.count(f"every call worked: yes, cases: {count}") != 1:
        bad.append(f"V3Z.TXT doesn't say once that every call worked, with {count} cases")
    for line in lines:
        m = re.fullmatch(f"[^:=]+: ({HEX})", line)
        if line.startswith("FAILED") or m and failed(m[1]):
            bad.append(f"a call failed: {line}")

    cases = [c for x in lines if x.startswith("case ") and (c := read_case(x, fields, bad))]
    numbers = [c["n"] for c in cases]
    for what, some in (("missing", set(range(count)) - set(numbers)),
                       ("there more than once", {n for n in numbers if numbers.count(n) > 1}),
                       ("not expected", set(numbers) - set(range(count)))):
        if some:
            bad.append(f"cases {what}: {sorted(some)}")
    if numbers != sorted(numbers):
        bad.append("the cases are out of order")

    found, total = read_log(run, bad)
    print(f"== {len(cases)} cases, {total} triangles in the log")
    rows = []
    for c in cases:
        n = c["n"]
        if n < count and any(c[k] != v for k, v in expected[n].items()):
            bad.append(f"case {n} isn't the expected one: {expected[n]}")
        if c["marker"] != marker(n):
            bad.append(f"case {n} has another case's marker: {c['marker']}")
        if any(failed(c[k]) for k in CALLS):
            bad.append(f"case {n}: a call failed")
            continue
        hits = found.get(c["marker"], [])
        if len(hits) != 1:
            bad.append(f"case {n}: its marker is in the log {len(hits)} times")
        elif not hits[0]["S"]:
            bad.append(f"case {n}: no vertices in the log")
        else:
            rows.append((c, hits[0]))
    return lines, rows, bad


def finish(bad):
    """Ends the script. It exits with 1 if anything is wrong."""
    print("== RESULT:", "every check passes" if not bad else "FAILED")
    for what in bad:
        print("FAILED:", what)
    sys.exit(1 if bad else 0)
