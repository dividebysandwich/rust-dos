"""Play the DOOM capture scene, and check what the entry capture wrote.

    python fixtures/doom/capture.py --exe FILE --work DIR --name NAME \
        --arg game=DIR [--limit SECONDS]
    python fixtures/doom/capture.py --compare RUN_A RUN_B

The first form plays capture.plan.json with fixtures/run.py, setup svga,
and adds what a plan can't do: while the machine is paused at the 12000
ms stop, it arms an entry capture (POST /api/capture), stops three times
at a breakpoint on one of the entries, reads the registers and four
stretches of memory there, writes a dump of the address space (POST
/api/memory/dump) and deletes the breakpoint. Then the runner goes on to
its next stop. After a complete run it rebuilds the address space at the
breakpoint from the capture's base and records, compares it with what
was read and dumped there, and writes capture-result.json in the run's
folder: the XXH3-128 of each file the capture and the dump wrote, the
counts, and the result of each comparison. That file holds no host path.

The second form compares the capture-result.json of two runs, after
compare.py has compared the runs themselves. Exit codes are run.py's,
and for --compare 0 when they are the same, 22 when they differ.

The run's folder holds the program's memory: don't commit or publish it.
"""

import argparse
import json
import pathlib
import statistics
import struct
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import run as runner  # noqa: E402  fixtures/run.py

PLAN = HERE / "capture.plan.json"
SETUP = "svga"
ARM_AT_MS = 12000  # the stop at which the capture is armed
NEXT_MS = 16000  # the stop after it; the breakpoints are before this one
# Six functions of DOOM.EXE that files.json names, by linear address: the
# most called ones in a trace of 100 ms after 12 s. Each is reached 50 times
# before NEXT_MS, which shows that the program is where the plan expects.
ENTRIES = ["00262180", "00278860", "0027A510", "0027B3E0", "0027DD00", "0027E9B0"]
LIMITS = {"max_per_entry": 50, "max_total": 400, "stack_bytes": 64}
BREAK_ENTRY = 2  # the entry with the breakpoint
BREAK_HITS = 3  # the machine stops at its third call
REGISTERS = 392
FILES = ("capture/base.bin", "capture/base.json", "capture/captures.bin")
FILES += ("capture/capture.json", "stop/stop.bin", "stop/stop.json")


def hex32(value):
    return int(value, 16)


def at_breakpoint(server, run):
    """Arm the capture and look at the machine at the breakpoint."""
    target = runner.MS * NEXT_MS
    plan = {"dir": str(run / "capture"), "entries": ENTRIES, **LIMITS}
    server.ask("POST", "/api/capture", plan)
    before = server.ask("GET", "/api/breakpoints").get("breakpoints")
    runner.need(before == [], "there is another breakpoint", runner.Incomplete)
    addr = f"lin:{ENTRIES[BREAK_ENTRY]}"
    server.ask("POST", "/api/breakpoints", {"addr": addr})
    for hit in range(BREAK_HITS):
        reply = server.ask("POST", "/api/control/resume", {"until_ms": NEXT_MS})
        reason = server.wait(f"op={runner.at_path(reply, 'op')}&").get("reason")
        why = f"break {hit}: the machine stopped for {reason!r}"
        runner.need(reason == "breakpoint", why, runner.Incomplete)
    server.ask("DELETE", f"/api/breakpoints?addr={addr}")
    _, ns, icount = server.now()
    runner.need(ns < target, "the breakpoint was after the next stop", runner.Incomplete)
    registers = server.ask("GET", "/api/registers")
    segments = runner.at_path(registers, "system.segments")
    at = hex32(segments["cs"]["base"]) + hex32(registers["eip"])
    runner.need(at == hex32(ENTRIES[BREAK_ENTRY]), "not at the entry", runner.Incomplete)
    stack = hex32(segments["ss"]["base"]) + hex32(registers["esp"])
    spans = {
        "stack": (stack, 512),
        "code": (at, 256),
        "data": (hex32(segments["ds"]["base"]) + 0x1000, 4096),
        "high": (0x100000, 65536),
    }
    reads = {}
    for name, (lin, size) in spans.items():
        path = f"/api/memory?addr=lin:{lin:X}&len={size}&format=raw"
        data = server.ask("GET", path, kind="application/octet-stream")
        runner.need(len(data) == size, f"{name}: short read", runner.Incomplete)
        reads[name] = [lin, data.hex()]
    dump = {"dir": str(run / "stop"), "name": "stop"}
    server.ask("POST", "/api/memory/dump", dump)
    check = {"ns": ns, "icount": icount, "registers": registers, "reads": reads}
    runner.write_json(run / "check.json", check)


def load_dump(folder, name):
    index = json.loads((folder / f"{name}.json").read_text(encoding="utf-8"))
    blob = (folder / index["blob"]).read_bytes()
    pages = {}
    for span in index["ranges"]:
        for page in range(span["len"] // 4096):
            at = span["offset"] + page * 4096
            pages[(span["lin"] >> 12) + page] = [span["flags"], bytearray(blob[at : at + 4096])]
    return pages


def records(path):
    data = path.read_bytes()
    runner.need(data[:8] == b"RDCAPT01", "captures.bin has no header", runner.Incomplete)
    version, size = struct.unpack_from("<II", data, 8)
    runner.need((version, size) == (1, REGISTERS), "another format", runner.Incomplete)
    at = 16
    while at < len(data):
        (size,) = struct.unpack_from("<I", data, at)
        p = at + 4
        number, entry, hit, icount, emu_ns = struct.unpack_from("<IIIQQ", data, p)
        p += 28
        registers = data[p : p + REGISTERS]
        p += REGISTERS
        (n,) = struct.unpack_from("<I", data, p)
        p += 4 + n
        (m,) = struct.unpack_from("<I", data, p)
        p += 4
        maps = [struct.unpack_from("<III", data, p + 12 * i) for i in range(m)]
        p += 12 * m
        (k,) = struct.unpack_from("<I", data, p)
        p += 4
        runs = []
        for _ in range(k):
            lin, length = struct.unpack_from("<II", data, p)
            runs.append((lin, data[p + 8 : p + 8 + length]))
            p += 8 + length
        runner.need(p == at + 4 + size, f"record {number} has the wrong size", runner.Incomplete)
        yield {
            "entry": entry,
            "hit": hit,
            "icount": icount,
            "registers": registers,
            "maps": maps,
            "runs": runs,
            "bytes": 4 + size,
        }
        at = p


def apply(pages, record):
    for lin, _, flags in record["maps"]:
        if flags == 0:
            pages.pop(lin >> 12, None)
        else:
            pages[lin >> 12] = [flags, bytearray(4096)]
    for lin, data in record["runs"]:
        for i, byte in enumerate(data):
            pages[(lin + i) >> 12][1][(lin + i) & 0xFFF] = byte


def read(pages, lin, size):
    out = bytearray()
    for a in range(lin, lin + size):
        page = pages.get(a >> 12)
        out.append(page[1][a & 0xFFF] if page else 0xFF)
    return bytes(out)


def same_registers(block, registers):
    """The record's registers against /api/registers at the stop."""
    names = ("eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "eip", "eflags")
    values = struct.unpack_from("<10I", block, 0)
    same = all(values[i] == hex32(registers[n]) for i, n in enumerate(names))
    segments = registers["system"]["segments"]
    for i, name in enumerate(("es", "cs", "ss", "ds", "fs", "gs")):
        selector, attr, base, limit = struct.unpack_from("<HHII", block, 40 + 12 * i)
        want = segments[name]
        got = (selector, attr, base, limit)
        same &= got == tuple(hex32(want[k]) for k in ("selector", "attr", "base", "limit"))
    return same


def check(target):
    """What the capture wrote, and whether it rebuilds the machine."""
    stop = json.loads((target / "check.json").read_text(encoding="utf-8"))
    plan = json.loads((target / "capture/capture.json").read_text(encoding="utf-8"))
    pages = load_dump(target / "capture", "base")
    sizes, at_stop = [], None
    for record in records(target / "capture/captures.bin"):
        sizes.append(record["bytes"])
        if record["icount"] <= stop["icount"]:
            apply(pages, record)
            entry = f"{record['entry']:08X}" == ENTRIES[BREAK_ENTRY]
            if entry and record["icount"] == stop["icount"]:
                at_stop = record
    runner.need(at_stop is not None, "no record at the breakpoint", runner.Incomplete)
    spans = {}
    for name, (lin, data) in stop["reads"].items():
        spans[name] = read(pages, lin, len(data) // 2) == bytes.fromhex(data)
    dumped = load_dump(target / "stop", "stop")
    ram = sum(1 for flags, _ in dumped.values() if not flags & 16)
    ram_differ = sum(
        1 for n, (f, b) in dumped.items() if not f & 16 and (n not in pages or pages[n][1] != b)
    )
    other_differ = sum(
        1 for n, (f, b) in dumped.items() if f & 16 and (n not in pages or pages[n][1] != b)
    )
    return {
        "files": {name: runner.hash_file(target / name) for name in FILES},
        "captures": plan["captures"],
        "stopped": plan["stopped"],
        "hits": {f"{e['lin']:08X}": e["hits"] for e in plan["entries"]},
        "captures_bin_bytes": (target / "capture/captures.bin").stat().st_size,
        "median_record_bytes": statistics.median(sizes),
        "breakpoint": {"entry": ENTRIES[BREAK_ENTRY], "hit": at_stop["hit"], **stop_time(stop)},
        "rebuilt": {
            "spans_equal": spans,
            "registers_equal": same_registers(at_stop["registers"], stop["registers"]),
            "stop_dump_pages": len(dumped),
            "ram_pages": ram,
            "ram_pages_differing": ram_differ,
            "other_pages_differing": other_differ,
        },
    }


def stop_time(stop):
    return {"ns": stop["ns"], "icount": stop["icount"]}


def play(options):
    work = options.work.resolve()
    run = work / "run"  # where run.py works before it renames the folder
    original = runner.stop_at_time

    def stop_at_time(server, ms, now_ns):
        if ms == NEXT_MS:
            _, ns, _ = server.now()
            runner.need(ns // runner.MS == ARM_AT_MS, "not at the arming stop", runner.Incomplete)
            at_breakpoint(server, run)
        return original(server, ms, now_ns)

    runner.stop_at_time = stop_at_time
    argv = [str(PLAN), "--setup", SETUP, "--exe", str(options.exe), "--work", str(work)]
    argv += ["--name", options.name, "--limit", str(options.limit)]
    argv += [x for arg in options.arg for x in ("--arg", arg)]
    code = runner.main(argv)
    if code != 0:
        return code
    target = work / options.name
    try:
        result = {"driver": runner.hash_file(pathlib.Path(__file__)), **check(target)}
    except (runner.Incomplete, OSError, KeyError, ValueError) as error:
        print(f"incomplete: the capture can't be checked: {error!r}", file=sys.stderr)
        return 21
    runner.write_json(target / "capture-result.json", result)
    print(json.dumps(result, indent=1))
    rebuilt = result["rebuilt"]
    good = all(rebuilt["spans_equal"].values()) and rebuilt["registers_equal"]
    good &= rebuilt["ram_pages_differing"] == 0
    return 0 if good else 22


def compare(first, second):
    a, b = (
        json.loads((run / "capture-result.json").read_text(encoding="utf-8"))
        for run in (first, second)
    )
    differ = sorted(key for key in a.keys() | b.keys() if a.get(key) != b.get(key))
    for key in differ:
        print(f"{key}: {a.get(key)!r} != {b.get(key)!r}")
    print("different" if differ else "the same")
    return 22 if differ else 0


def main():
    raw = argparse.RawDescriptionHelpFormatter
    parser = runner.Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    parser.add_argument("--compare", nargs=2, type=pathlib.Path, metavar="RUN")
    parser.add_argument("--exe", type=pathlib.Path)
    parser.add_argument("--work", type=pathlib.Path)
    parser.add_argument("--name")
    parser.add_argument("--arg", action="append", default=[], metavar="KEY=PATH")
    parser.add_argument("--limit", type=float, default=3600, metavar="SECONDS")
    options = parser.parse_args()
    if options.compare:
        return compare(*options.compare)
    if not (options.exe and options.work and options.name):
        parser.error("--exe, --work and --name are needed")
    return play(options)


if __name__ == "__main__":
    sys.exit(main())
