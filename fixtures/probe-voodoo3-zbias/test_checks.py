"""test_checks.py FOLDER: runs the checking scripts here on made-up records,
which it writes to FOLDER (it must not exist yet). No value in them comes
from a run. The good ones have to pass. Each bad one has to make its
script exit with 1 and give the reason, without a Python error. With
only=True, that reason has to be the only one. Exits 1 if a test fails.
"""

import copy
import json
import os
import re
import struct
import subprocess
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
import cases_p as P  # noqa: E402
import records as R  # noqa: E402
from control1 import STOPS  # noqa: E402

folder = os.path.abspath(sys.argv[1])
os.mkdir(folder)
tests = failures = 0


def bits(x):
    return struct.pack(">f", x).hex().upper()


NAN = "FFC00000"
# Each depth's three vertices: z, wb and w0.
VERTICES = {
    "near": [[bits(0.25 + i / 64), bits(0.5 - i / 16), bits(0.5 - i / 16)] for i in range(3)],
    "far": [[bits(0.75 + i / 64), bits(0.0625 - i / 256), bits(0.0625 - i / 256)] for i in range(3)],
    "X": [[bits(0.5 + i / 64), bits(0.25 - i / 32), bits(0.25 - i / 32)] for i in range(3)],
}


def matrix_text():
    q = 100.0 / 99.0
    m = [0.0] * 16
    m[0] = m[5] = m[11] = 1.0
    m[10], m[14] = q, -q
    return " ".join("%.9g" % struct.unpack("<f", struct.pack("<f", x))[0] for x in m)


def matrix_bits(name):
    m = ["00000000"] * 16
    m[0] = m[5] = m[11] = bits(1.0)
    m[10], m[14] = (bits(x) for x in P.matrix(name))
    return ",".join(m)


class Record:
    """A made-up run of program 1, 2 or 3 that passes."""

    def __init__(self, program):
        self.program = program
        self.head = [
            "Windows 4.10.2222",
            "EnumDevices: 00000000",
            "driver=made.dll description=Made up version=4.11.1.1151 vendor=121A device=0005",
            "depth format: flags=00000400 bits=16 mask=0000FFFF stencil=0",
            "the device's GUID: 00000000-0000-0000-0000000000000000",
            "line raster=00000001 triangle raster=00000001 ZBIAS=1 WBUFFER=1 caps=00000001",
        ]
        if program == 2:
            self.head += ["SetTransform, projection: 00000000", "GetTransform, projection: 00000000",
                          f"projection read back: {matrix_text()} same"]
        if program == 3:
            block = None
            for case in P.CASES:
                names = list(case[3])
                if case[0] != block:
                    block = case[0]
                    names = [P.BEGIN[block]] * (P.BEGIN[block] is not None) + names
                for name in names:
                    self.head.append(f"projection {name} set_hr=00000000 get_hr=00000000 same=1 "
                                     f"bits={matrix_bits(name)}")
        self.head += ["Clear: 00000000", "BeginScene: 00000000"]
        self.cases, self.triangles = [], []
        if program == 3:
            for n, case, bias, _ in P.triangles():
                self.add({"block": str(case[0]), "name": case[1], "fvf": "00000044", "v": "0:0:0:0,0:0:0:0,0:0:0:0"},
                         bias, case[5], VERTICES.get(case[1], VERTICES["X"]))
        else:
            for c in R.FIRST if program == 1 else R.SECOND:
                vertices = VERTICES[c["depth"]]
                if program == 1:
                    vertices = [[v[0], NAN, NAN] if c["mode"] == "W" else v for v in vertices]
                self.add({k: c[k] for k in ("mode", "order", "set", "depth")}, int(c["bias"], 16), c["mode"], vertices)
        self.foot = [f"every call worked: yes, cases: {len(self.cases)}", "end"]

    def add(self, fields, bias, mode, vertices):
        n = len(self.cases)
        left, top = P.place(n)
        self.cases.append({"n": n, **fields, "bias": "%08X" % bias, "marker": R.marker(n), "set_hr": "00000000",
                           "get_hr": "00000000", "read": "%08X" % bias, "draw_hr": "00000000"})
        self.triangles.append({
            "S": copy.deepcopy(vertices), "fbz": "00010E79" if mode == "W" else "00010E71",
            "za": "%08X" % (-2 * bias & 0xFFFF), "path": "04000000", "alpha": "00005110", "fog": "00000000",
            "setup": "0001000B", "rgb": f"{(n & 255) << 12},{(128 + n // 256) << 12},{0x5A << 12}",
            "drgb": "0,0,0,0,0,0", "z": "1000,10,-20", "w": "2000,-10,20",
            "a": f"{left * 16 + 8},{top * 16 + 8}", "b": f"{left * 16 + 328},{top * 16 + 8}",
            "c": f"{left * 16 + 8},{top * 16 + 328}"})

    def rows(self, **want):
        """The numbers of the cases with these fields. bias is a number."""
        return [c["n"] for c in self.cases
                if all((int(c["bias"], 16) if k == "bias" else c[k]) == v for k, v in want.items())]

    def texts(self):
        text = list(self.head)
        for c in self.cases:
            text.append(f"case {c['n']} " + " ".join(f"{k}={v}" for k, v in c.items() if k != "n"))
        log = []
        for t in self.triangles:
            if t is None:
                continue
            if t["S"]:
                log.append(f"S setup={t['setup']} | "
                           + " | ".join(f"z={z} wb={w} w0={w0} rgba=0,0,0,0" for z, w, w0 in t["S"]))
            log.append("T " + " ".join(f"{k}={v}" for k, v in t.items() if k != "S"))
        return "".join(x + "\n" for x in text + self.foot), "".join(x + "\n" for x in log)


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="latin-1", newline="") as f:
        f.write(text)


def save(name, record, cut=lambda text, log: (text, log)):
    """Writes the record's run folder. A text that's None isn't written."""
    run = os.path.join(folder, name)
    os.makedirs(run)
    for file, text in zip(("V3Z.TXT", "reg.log"), cut(*record.texts())):
        if text is not None:
            write(os.path.join(run, file), text)
    return run


def check(what, args, says=None, only=False):
    """Runs a script. It has to pass, or if SAYS is given, to fail with
    that text."""
    global tests, failures
    tests += 1
    r = subprocess.run([sys.executable, "-I", os.path.join(here, args[0]), *args[1:]],
                       capture_output=True, text=True, errors="replace")
    said = r.stdout + r.stderr
    wrong = []
    if r.returncode != (0 if says is None else 1):
        wrong.append(f"exit {r.returncode}")
    if "Traceback" in said:
        wrong.append("a Python error")
    reasons = re.findall("^FAILED: (.*)$", r.stdout, re.M)
    if says is not None and says not in said:
        wrong.append(f"it doesn't say {says!r}")
    if only and (not reasons or any(says not in x for x in reasons)):
        wrong.append("it has other reasons")
    failures += bool(wrong)
    print("ok  " if not wrong else "FAIL", f"{args[0]}: {what}", wrong or "")
    if wrong:
        print("     ", reasons[:4], r.stderr[-300:])


def test(program, what, change, says=None, only=False, cut=None):
    """Checks program's script on a record that CHANGE has changed."""
    record = Record(program)
    change(record)
    run = save(f"{tests:03}-{program}", record, **({"cut": cut} if cut else {}))
    args = {1: ["analyse.py", run], 2: ["analyse_w.py", run], 3: ["controls_p.py", run, *GOOD]}[program]
    check(what, args, says, only)


def put(rows, key, value):
    """A change of KEY in the triangles that ROWS picks. VALUE can be a
    function of the old value."""
    def change(record):
        for n in rows(record):
            t = record.triangles[n]
            t[key] = value(t[key]) if callable(value) else value
    return change


def put_vertex(rows, i, value):
    """The same for value i of the first vertex: z, wb or w0."""
    def change(record):
        for n in rows(record):
            record.triangles[n]["S"][0][i] = value
    return change


def flip(bit):
    return lambda fbz: "%08X" % (int(fbz, 16) ^ 1 << bit)


def set_case(key, value, n=20):
    return lambda r: r.cases[n].__setitem__(key, value)


def nothing(record):
    pass


def swap(record):
    record.cases[20], record.cases[21] = record.cases[21], record.cases[20]


def extra(record):
    n = len(record.cases)
    record.cases.append({**record.cases[-1], "n": n, "marker": R.marker(n)})


def in_head(old, new):
    def change(record):
        found = [i for i, x in enumerate(record.head) if old in x]
        assert found, old
        record.head[found[0]] = record.head[found[0]].replace(old, new, 1)
    return change


def drop_head(start):
    def change(record):
        found = [i for i, x in enumerate(record.head) if x.startswith(start)]
        assert found, start
        del record.head[found[0]]
    return change


GOOD = [save("good1", Record(1)), save("good2", Record(2))]
test(1, "a good record", nothing)
test(2, "a good record", nothing)
test(3, "a good record", nothing)

# What all three records need. Case 21 has a ZBIAS over 0 in each.
for program in (1, 2, 3):
    for what, change, says in (
            ("a case missing", lambda r: r.cases.pop(20), "cases missing: [20]"),
            ("the last case missing", lambda r: r.cases.pop(), "cases missing"),
            ("a case twice", lambda r: r.cases.insert(20, r.cases[20]), "cases there more than once: [20]"),
            ("an extra case", extra, "cases not expected"),
            ("cases out of order", swap, "the cases are out of order"),
            ("another case's ZBIAS", set_case("bias", "00000003"), "case 20 isn't the expected one"),
            ("another case's marker", set_case("marker", R.marker(21)), "case 20 has another case's marker"),
            ("a failed SetRenderState", set_case("set_hr", "80004005"), "case 20: a call failed"),
            ("a failed GetRenderState", set_case("get_hr", "80004005"), "case 20: a call failed"),
            ("a failed draw", set_case("draw_hr", "80004005"), "case 20: a call failed"),
            ("a failed Clear", in_head("Clear: 00000000", "Clear: 80004005"), "a call failed: Clear"),
            ("a failed BeginScene", in_head("BeginScene: 00000000", "BeginScene: 887602E7"), "a call failed: Begin"),
            ("a failed EnumDevices", in_head("EnumDevices: 00000000", "EnumDevices: 80004005"), "a call failed: Enum"),
            ("a FAILED line", lambda r: r.head.append("FAILED ZFUNC=4: 80004005"), "a call failed: FAILED"),
            ("not every call worked", lambda r: r.foot.__setitem__(0, r.foot[0].replace("yes", "NO")),
             "doesn't say once that every call worked"),
            ("another count", lambda r: r.foot.__setitem__(0, r.foot[0] + "0"),
             "doesn't say once that every call worked"),
            ("no end", lambda r: r.foot.pop(), "V3Z.TXT doesn't end with end"),
            ("no triangle", lambda r: r.triangles.__setitem__(20, None), "case 20: its marker is in the log 0 times"),
            ("a triangle twice", lambda r: r.triangles.append(r.triangles[20]), "its marker is in the log 2 times"),
            ("no S line", put(lambda r: [20], "S", []), "case 20: no vertices in the log"),
            ("two vertices", put(lambda r: [20], "S", lambda s: s[:2]), "not a whole line in reg.log: S "),
            ("the wrong depth mode", put(lambda r: [21], "fbz", flip(3)), "fbzMode bit 3 doesn't match the mode"),
            ("another level", put(lambda r: [21], "za", "00001234"), ""),
            ("the bias off", put(lambda r: [21], "fbz", flip(16)), ""),
            ("the source bit", put(lambda r: [21], "fbz", flip(20)), "")):
        test(program, what, change, says)
    for what, cut, says in (
            ("V3Z.TXT stops halfway", lambda a, b: (a[:len(a) // 2], b), "V3Z.TXT doesn't end with end"),
            ("V3Z.TXT stops after a case",
             lambda a, b: (a[:a.index("case 30 ")], b), "cases missing"),
            ("V3Z.TXT stops in a value", lambda a, b: (a[:a.index("case 30 ") - 3], b), "not a whole case line"),
            ("V3Z.TXT is empty", lambda a, b: ("", b), "V3Z.TXT doesn't end with end"),
            ("no V3Z.TXT", lambda a, b: (None, b), "can't read a file"),
            ("reg.log stops halfway", lambda a, b: (a, b[:len(b) // 2]), "in the log 0 times"),
            ("reg.log stops after a triangle",
             lambda a, b: (a, b[:b.index("\nS ", len(b) // 2) + 1]), "in the log 0 times"),
            ("reg.log stops in its last number", lambda a, b: (a, b[:-2]), "doesn't end with a whole line"),
            ("reg.log is empty", lambda a, b: (a, ""), "in the log 0 times"),
            ("no reg.log", lambda a, b: (a, None), "can't read a file")):
        test(program, what, nothing, says, cut=cut)


# The first program.
def in_z(bias):
    return lambda r: r.rows(mode="Z", bias=bias)


def in_range(record):
    return [n for n in record.rows(mode="Z") if record.cases[n]["order"] != "outside" and
            int(record.cases[n]["bias"], 16) in (0, 1, 2, 8, 16)]


def by_k(k):
    def change(record):
        for n in in_range(record):
            record.triangles[n]["za"] = "%08X" % (-k * int(record.cases[n]["bias"], 16) & 0xFFFF)
    return change


for what, change, says in (
        ("another k at ZBIAS 8", put(in_z(8), "za", "0000FFEE"), "by Z: there isn't one k"),
        ("every level 0", by_k(0), "by Z: there isn't one k"),
        ("the bias off at ZBIAS 8", put(in_z(8), "fbz", flip(16)), "fbzMode bit 16 is off"),
        ("the source bit at ZBIAS 8", put(in_z(8), "fbz", flip(20)), "fbzMode bit 20 is on"),
        ("another z at ZBIAS 8", put(in_z(8), "z", "1001,10,-20"), "these differ from bias 0's: ['z']"),
        ("another w at ZBIAS 8", put(in_z(8), "w", "2000,-10,21"), "these differ from bias 0's: ['w']"),
        ("another vertex z at ZBIAS 8", put_vertex(in_z(8), 0, bits(0.125)), "these differ from bias 0's: ['vert"),
        ("another wb at ZBIAS 8", put_vertex(in_z(8), 1, bits(0.125)), "these differ from bias 0's: ['vert"),
        ("a level at ZBIAS 0", put(in_z(0), "za", "00000005"), "ZBIAS 0 has the level 5"),
        ("another driver", in_head("4.11.1.1151", "4.11.1.1150"), "the driver isn't version"),
        ("no driver", drop_head("driver="), "the driver isn't version")):
    test(1, what, change, says, only=True)


def order_b(record):
    return record.rows(mode="W", order="B", bias=2)


for key, value in (("fbz", flip(4)), ("za", "00000007"), ("z", "1,2,3"), ("w", "1,2,3")):
    test(1, f"order B has another {key}", put(order_b, key, value), "control 2:", only=True)
test(1, "order B has another vertex z", put_vertex(order_b, 0, bits(0.125)), "control 2:", only=True)
test(1, "order B has another wb", put_vertex(order_b, 1, bits(0.125)), "control 2:", only=True)
for what, change in (
        ("one k that isn't 2", by_k(3)),
        ("the bias off at ZBIAS 0", put(in_z(0), "fbz", flip(16))),
        ("W has another level at ZBIAS 8", put(lambda r: r.rows(mode="W", bias=8), "za", "00000005")),
        ("ZBIAS 17 has another level", put(in_z(17), "za", "00000007")),
        ("ZBIAS 255 has another level", put(in_z(255), "za", "00000007")),
        ("another ZBIAS is read back", set_case("read", "00000010")),
        ("another Windows", in_head("4.10.2222", "4.10.1998"))):
    test(1, what, change)


# The second program.
def near_w(record):
    return record.rows(mode="W", set="opaque", depth="near")


for what, change, says in (
        ("the projection isn't there", drop_head("projection read back"), "the projection isn't"),
        ("the projection reads back differently", in_head(" same", " DIFFERENT"), "the projection isn't"),
        ("another projection", in_head("-1.0101", "-1.0102"), "the projection isn't"),
        ("no SetTransform", drop_head("SetTransform"), "SetTransform, projection isn't there once"),
        ("no GetTransform", drop_head("GetTransform"), "GetTransform, projection isn't there once"),
        ("wb is NaN", put_vertex(near_w, 1, NAN), "isn't finite, positive and different"),
        ("wb is infinite", put_vertex(near_w, 1, "7F800000"), "isn't finite, positive and different"),
        ("wb is 0", put_vertex(near_w, 1, "00000000"), "isn't finite, positive and different"),
        ("wb is negative", put_vertex(near_w, 1, bits(-0.5)), "isn't finite, positive and different"),
        ("two vertices have the same wb", put_vertex(near_w, 1, VERTICES["near"][1][1]),
         "isn't finite, positive and different"),
        ("near and far have the same wb", put(lambda r: r.rows(mode="W", depth="far"), "S", VERTICES["near"]),
         "near and far don't have different w"),
        ("startW is a failed conversion's", put(near_w, "w", f"{-1 << 63},0,0"), "a failed conversion's value"),
        ("dW/dX is a failed conversion's", put(near_w, "w", f"0,{-1 << 63},0"), "a failed conversion's value"),
        ("dW/dY is a failed conversion's", put(near_w, "w", f"0,0,{-1 << 63}"), "a failed conversion's value"),
        ("Z's fbzMode", put(lambda r: r.rows(mode="Z"), "fbz", "00010E73"), "not 00010E71"),
        ("W with bit 3 off", put(lambda r: r.rows(mode="W"), "fbz", flip(3)), "fbzMode bit 3"),
        ("another driver", in_head("4.11.1.1151", "4.11.1.1150"), "the driver isn't version")):
    test(2, what, change, says, only=True)
REGISTERS = (("za", "0000FFFB"), ("fbz", flip(16)), ("fbz", flip(20)), ("fbz", flip(4)), ("za", "0001FFFC"),
             ("z", "1,2,3"), ("w", "1,2,3"), ("path", "00000001"), ("alpha", "00000001"), ("fog", "00000001"),
             ("setup", "00000001"), ("drgb", "0,0,0,0,0,1"))
for key, value in REGISTERS:
    test(2, f"another {key} at ZBIAS 2", put(lambda r: r.rows(mode="W", bias=2), key, value),
         "it isn't -2 * ZBIAS alone", only=True)
for i in range(2):
    test(2, f"another vertex value {i} at ZBIAS 2", put_vertex(lambda r: r.rows(mode="W", bias=2), i, bits(0.375)),
         "it isn't -2 * ZBIAS alone", only=True)
test(2, "the bias off at ZBIAS 0 and everywhere", put(lambda r: r.rows(mode="W"), "fbz", flip(16)),
     "it isn't -2 * ZBIAS alone", only=True)
test(2, "order B has another w", put(lambda r: r.rows(mode="W", order="B"), "w", "1,2,3"), "control 2:", only=True)


# The third program.
def near(record):
    return record.rows(block="1", name="near")


for what, change, says in (
        ("control 2, another vertex z", put_vertex(near, 0, bits(0.125)), "control 2"),
        ("control 2, another wb", put_vertex(near, 1, bits(0.125)), "control 2"),
        ("control 2, another order of the places",
         lambda r: [r.triangles[n].update(a=r.triangles[n]["b"], b=r.triangles[n]["a"]) for n in near(r)],
         "control 2"),
        ("control 2, a place that isn't a corner", put(near, "a", "0,0"), "control 2"),
        ("control 2, another fbzMode", put(near, "fbz", flip(1)), "control 2"),
        ("control 2, far", put_vertex(lambda r: r.rows(block="1", name="far"), 1, bits(0.125)), "control 2, far"),
        ("control 3, a projection isn't read back", in_head("same=1", "same=0"), "control 3: the projections"),
        ("control 3, other bits", in_head("bits=3F800000", "bits=3F800001"), "control 3: the projections"),
        ("control 3, a projection missing", drop_head("projection P3"), "control 3: the projections"),
        ("control 3, not a whole projection", in_head("same=1 bits=", "bits="), "control 3: the projections"),
        ("control 3, a failed SetTransform", in_head("P1 set_hr=00000000", "P1 set_hr=80004005"), "control 3"),
        ("control 3, a failed GetTransform", in_head("get_hr=00000000 same", "get_hr=80004005 same"), "control 3"),
        ("control 3, ZBIAS isn't read back", set_case("read", "00000001"), "control 3, case 20"),
        ("control 4, another Windows", in_head("4.10.2222", "4.10.1998"), "control 4: the 'Windows ' line"),
        ("control 4, another driver", in_head("4.11.1.1151", "4.11.1.1150"), "control 4: the 'driver=' line"),
        ("control 4, another description", in_head("Made up", "Another"), "control 4: the 'driver=' line"),
        ("control 4, two drivers", lambda r: r.head.append(r.head[2]), "control 4: the 'driver=' line"),
        ("control 4, another GUID", in_head("GUID: 0", "GUID: 1"), "control 4: the \"the device's GUID: \" line"),
        ("control 4, no ZBIAS", in_head("ZBIAS=1", "ZBIAS=0"), "control 4: the device"),
        ("control 4, no WBUFFER", in_head("WBUFFER=1", "WBUFFER=0"), "control 4: the device"),
        ("control 4, no caps", drop_head("line raster"), "control 4: the device"),
        ("control 4, a 24-bit format", in_head("bits=16", "bits=24"), "control 4: there isn't one depth format"),
        ("control 4, two formats", lambda r: r.head.append(r.head[3]), "control 4: there isn't one depth format"),
        ("control 4, no format", drop_head("depth format"), "control 4: there isn't one depth format")):
    test(3, what, change, says, only=True)
for bias, value in ((0, "00000001"), (2, "0000FFFB")):
    test(3, f"control 2, another level at ZBIAS {bias}",
         put(lambda r, b=bias: r.rows(block="1", name="near", bias=b), "za", value), "control 2, near")
second = Record(2)
second.triangles[second.rows(mode="W", set="opaque", depth="near", order="A", bias=2)[0]] = None
third_run = os.path.join(folder, "good3")
check("control 2, the second program has no triangle",
      ["controls_p.py", save("good3", Record(3)), GOOD[0], save("second-missing", second)],
      "no triangle of the second program", only=True)
moved = Record(2)
for n in moved.rows(mode="W", set="opaque", depth="near"):
    t = moved.triangles[n]
    t["a"], t["b"] = t["b"], t["a"]
check("control 2, the second program's order is another",
      ["controls_p.py", third_run, GOOD[0], save("second-order", moved)], "in another order", only=True)
projections = Record(3)
found = [i for i, x in enumerate(projections.head) if x.startswith("projection ")]
projections.head[found[0]], projections.head[found[1]] = projections.head[found[1]], projections.head[found[0]]
check("control 3, projections out of order", ["controls_p.py", save("projections", projections), *GOOD],
      "control 3: the projections", only=True)


def both(record):
    return record.rows(block="4", name="Y")


def biased(record):
    return record.rows(block="4", name="Y", bias=2)


for what, change, says in (
        ("another level at ZBIAS 2", put(biased, "za", "0000FFFB"), "the level is -5"),
        ("a level at ZBIAS 0", put(lambda r: r.rows(block="4", name="Y", bias=0), "za", "00000001"),
         "the level is 1"),
        ("the bias off, at both", put(both, "fbz", flip(16)), "the bias is off"),
        ("the source bit, at both", put(both, "fbz", flip(20)), "the bias is off, or its source bit"),
        ("the wrong mode, at both", put(both, "fbz", flip(3)), "fbzMode bit 3")):
    test(3, what, change, says, only=True)
for key, value in REGISTERS[3:]:
    test(3, f"another {key} at ZBIAS 2", put(biased, key, value), "these change with ZBIAS", only=True)
for i in range(3):
    test(3, f"another vertex value {i} at ZBIAS 2", put_vertex(biased, i, bits(0.375)), "these change with ZBIAS",
         only=True)


def fog_z(record):
    return record.rows(name="fog-off-Z")


def z_and_nan(record):
    put_vertex(fog_z, 1, NAN)(record)
    put(lambda r: r.rows(name="fog-off-Z", bias=2), "path", "00000001")(record)


def nan_and(key, value, bias=2):
    def change(record):
        put_vertex(both, 1, NAN)(record)
        put(lambda r: r.rows(block="4", name="Y", bias=bias), key, value)(record)
    return change


def transformed(record):
    return record.rows(name="xyzP4", bias=2)


test(3, "by Z, another path counts with a NaN W", z_and_nan, "these change with ZBIAS", only=True)
test(3, "another level counts with a NaN W", nan_and("za", "0000FFFB"), "the level is -5", only=True)
test(3, "the bias bit counts with a NaN W", nan_and("fbz", flip(16)), "the bias is off", only=True)
test(3, "block 6, another path", put(transformed, "path", "00000001"), "these change with ZBIAS", only=True)
test(3, "block 6, another vertex", put_vertex(transformed, 1, bits(0.375)), "these change with ZBIAS", only=True)
for what, change in (
        ("the depth buffer's lock fails",
         lambda r: r.head.append("depth lock: lock_hr=887601C2 unlock_hr=00000000 pitch=0")),
        ("another path with a NaN W", nan_and("path", "00000001")),
        ("another start with a NaN W", nan_and("w", "1,2,3")),
        ("one W is NaN and the other isn't", put_vertex(biased, 1, NAN)),
        ("one W is infinite and the other isn't", put_vertex(biased, 1, "7F800000")),
        ("block 6, another z", put(transformed, "z", "1,2,3")),
        ("block 6, another w", put(transformed, "w", "1,2,3")),
        ("block 8 isn't block 1's", put_vertex(lambda r: r.rows(block="8"), 1, bits(0.375))),
        ("fog changes W", put(lambda r: r.rows(name="fog-table-W"), "w", "1,2,3"))):
    test(3, what, change)


# levels.py, with one folder for the three runs.
def levels(what, changes=None, says=None, only=False, cut=None, after=lambda base: None, programs=(1, 2, 3)):
    name = f"{tests:03}-levels"
    for i, program in enumerate(programs):
        record = Record(program)
        if changes and program == changes[0] and program not in programs[:i]:
            changes[1](record)
            save(f"{name}/run{i}", record, **({"cut": cut} if cut else {}))
        else:
            save(f"{name}/run{i}", record)
    base = os.path.join(folder, name)
    after(base)
    check(what, ["levels.py", base], says, only)


levels("good records")
levels("no run", says="is expected", programs=(), after=os.makedirs, only=True)
levels("a run missing", says="is expected", programs=(1, 2), only=True)
levels("a run twice", says="is expected", programs=(1, 2, 3, 1), only=True)
levels("a run without V3Z.TXT", (1, nothing), "run0: there isn't one V3Z.TXT", cut=lambda a, b: (None, b))
levels("two texts", says="run0: there isn't one V3Z.TXT",
       after=lambda base: write(os.path.join(base, "run0", "V3W.TXT"), "end\n"))
levels("a run without the log is skipped",
       after=lambda base: write(os.path.join(base, "run9-nolog", "V3Z.TXT"), "end\n"))
for program in (1, 2, 3):
    for what, change, says in (
            ("another level", put(lambda r: [21], "za", "00001234"), "levels that aren't -2 x ZBIAS"),
            ("the bias off", put(lambda r: [21], "fbz", flip(16)), "the bias is off"),
            ("the source bit", put(lambda r: [21], "fbz", flip(20)), "the bias is off, or its source bit"),
            ("no triangle", lambda r: r.triangles.__setitem__(20, None), "doesn't have one triangle"),
            ("a triangle twice", lambda r: r.triangles.append(r.triangles[20]), "doesn't have one triangle"),
            ("no S line", put(lambda r: [20], "S", []), "doesn't have one triangle")):
        levels(f"program {program}, {what}", (program, change), says, only=True)
    levels(f"program {program}, a marker in two cases", (program, set_case("marker", R.marker(22))),
           "is in 2 cases")
    levels(f"program {program}, a case missing", (program, lambda r: r.cases.pop()), "is expected", only=True)
    levels(f"program {program}, a cut log", (program, nothing), "doesn't end with a whole line",
           cut=lambda a, b: (a, b[:-2]))
    levels(f"program {program}, a cut case", (program, nothing), "not a whole case line",
           cut=lambda a, b: (a[:a.index("case 30 ") - 3], b))
levels("the bias is off at ZBIAS 0, with the level 0", (1, put(in_z(0), "fbz", flip(16))))


# control1.py.
def stops(change=lambda rows: None):
    rows = [{"ms": ms, "icount": ms * 7, "emulated_ns": ms * 1000000, "triangles": 4, "png": f"{ms:x}"}
            for ms in STOPS]
    change(rows)
    return "".join(json.dumps(x) + "\n" for x in [{"start": "00:00:00"}] + rows) + "not JSON\n[1]\n"


def control(program, what, change=lambda rows: None, text="one\r\nend\r\n", says=None, cut=0, only=True):
    base = os.path.join(folder, f"{tests:03}-control")
    args = ["control1.py", str(program)]
    for name, rows, body in (("a", stops(), "one\r\nend\r\n"), ("b", stops(change), text)):
        path = os.path.join(base, name + ".txt")
        write(path, rows[:len(rows) - cut] if name == "b" else rows)
        write(os.path.join(base, name, "V3Z.TXT"), body)
        args += [path, os.path.join(base, name)]
    check(f"program {program}, {what}", args, says, only and says is not None)


def put_stop(key, value):
    return lambda rows: rows[4].__setitem__(key, value)


for program in (1, 2, 3):
    control(program, "the same")
    for key in ("icount", "png"):
        control(program, f"another {key}", put_stop(key, 1), says=f"{key} differs at 73000")
    for key in ("icount", "png", "emulated_ns", "triangles"):
        control(program, f"{key} is null", put_stop(key, None), says=f"no ['{key}'] at 73000", only=False)
    control(program, "a stop missing", lambda rows: rows.pop(), says="the stops aren't the ten", only=False)
    control(program, "stops out of order", lambda rows: rows.reverse(), says="the stops aren't the ten", only=False)
    control(program, "the last stop is cut off", says="the stops aren't the ten", cut=25, only=False)
    control(program, "V3Z.TXT without its end", text="one\r\n", says="V3Z.TXT doesn't end with end", only=False)
    for key in ("emulated_ns", "triangles"):
        control(program, f"another {key}", put_stop(key, 1),
                says=f"{key} differs at 73000" if program == 3 else None)
    control(program, "another V3Z.TXT", text="two\r\nend\r\n",
            says="the two V3Z.TXT files differ" if program == 3 else None)
check("a file that isn't there", ["control1.py", "1", *[os.path.join(folder, "none")] * 4], "can't read a file")

print("==", tests, "tests,", failures, "failed")
sys.exit(1 if failures else 0)
