#!/usr/bin/env python3
"""Compare two runs that run.py made, or print one run's results.

    python fixtures/compare.py RUN_A RUN_B [--repeat | --workers-differ]
    python fixtures/compare.py --table RUN

RUN is a folder with a run's name, as run.py leaves it. It needs Python
3.11 and the xxhash package:

    python -m pip install xxhash

Both runs have to be complete and deterministic, with their saved files
unchanged. Live runs aren't compared yet. They need the same runner, plan,
configuration, files.json, setup, arguments, paths, environment, input
hashes, names, sizes and times of the other files, SDL library, emulated
time at which the lock keys were cleared, and start: power-on, or a state
saved at the same stop (run.py's --state-at), whose stops are numbered as
the plan numbers them. The emulators have to be different programs, or
with --repeat the same one. On macOS, and where SDL's libraries couldn't
be listed, SDL is reported as not checked. Files that files.json doesn't
list aren't hashed, so nothing shows that their contents were the same.
Both records have to have the same RUST_DOS_VOODOO_THREADS (run.py says
why): 0, or null for the emulator's default. A run whose record doesn't
have it is refused. With --workers-differ, the emulators have to be the
same program, and one run has 0 and the other the default. Nothing else
may differ. The report says what each run used.

At every stop, a stop with only input included, it compares:

  the machine's results   the exact emulated time, the instruction count,
                          and the picture's size and pixels. The times at
                          which each input was sent and delivered are
                          compared too.
  the named answers       the values at the paths that the plan names for
                          the setup. A value that a run doesn't have is a
                          difference, even where neither run has it.
  the audio peaks         for a setup with "audio_peak" (run.py says what
                          each covers). Runs of which only one has peaks
                          aren't comparable, and neither is a run that
                          has them at only some of its stops. A run whose
                          build set the peak back to 0 at every
                          /api/status ("every_read" in run.py's help) is
                          named in the report: another reader of the
                          status during that run would have lowered its
                          peaks.

A stop "after" a wait (run.py) is compared by its time and instruction
count since the wait was met, and so are the times at which its input
was sent and delivered: those are what the plan fixes, while the wait
itself can come earlier or later in a build that changes the timing.
The waits' own times are another group: for each wait label, the
emulated time and instruction count at which each run met it, and the
difference in emulated time, which is the shift between the two builds
up to that point.

It reports each of them separately. For pictures of one size it gives how
many pixels differ, and the largest difference in one channel. For others
it gives both sizes. Pictures and answers are samples at the stops, and
don't show everything that happened in between. An audio peak covers the
time since the stop before, or, at the first stop, since the startup
pause, or the load of a run from a state.

--table prints the results for a README, with the XXH3-128 of each
picture's size and decoded pixels, and of its named answers. A picture's
hash doesn't depend on how its PNG file was compressed. A run without one
of the named values gets no table: comparing it would show a difference.
A stop after a wait is given as LABEL+MS. A run with waits gets a second
table, of the waits.

Exit codes:
  0   identical (or the table was printed)
  20  refused: wrong arguments, or no xxhash
  21  not comparable: a run isn't complete or was changed, the runs had
      different inputs or stops, a picture can't be decoded, an audio
      peak is missing (see above), or a table's named value is missing
  22  something differs. It doesn't by itself mean that a change is wrong:
      a named counter can be meant to change, and a build that changes
      the timing meets the waits at other times. Read which of the groups
      differs, and explain every difference.
Anything else is a failure of Python (1) and so on.
"""

import argparse
import json
import pathlib
import struct
import sys
import zlib


WORKERS = "RUST_DOS_VOODOO_THREADS"


class Missing:
    """A value that isn't there. No JSON value is equal to it."""

    def __repr__(self):
        return "missing"


MISSING = Missing()


def same(a, b):
    """Whether two JSON values are equal. To ==, 1, 1.0 and true are."""
    return json.dumps(a, sort_keys=True) == json.dumps(b, sort_keys=True)


class NotComparable(Exception):
    """The runs can't be compared (exit code 21)."""


def need(ok, why):
    if not ok:
        raise NotComparable(why)


def hash_bytes(data):
    import xxhash

    return xxhash.xxh3_128(data).hexdigest()


def unfilter(raw, width, height):
    """The pixels of a PNG's 8-bit RGBA rows, without their filters."""
    stride, out = width * 4, bytearray()
    need(len(raw) == (stride + 1) * height, "the picture's data has the wrong length")
    above = bytes(stride)
    for y in range(height):
        at = y * (stride + 1)
        kind, row = raw[at], bytearray(raw[at + 1 : at + 1 + stride])
        if kind == 1:
            for i in range(4, stride):
                row[i] = (row[i] + row[i - 4]) & 255
        elif kind == 2:
            for i in range(stride):
                row[i] = (row[i] + above[i]) & 255
        elif kind == 3:
            for i in range(stride):
                left = row[i - 4] if i >= 4 else 0
                row[i] = (row[i] + (left + above[i]) // 2) & 255
        elif kind == 4:
            for i in range(stride):
                left, corner = (row[i - 4], above[i - 4]) if i >= 4 else (0, 0)
                guess = left + above[i] - corner
                a, b, c = abs(guess - left), abs(guess - above[i]), abs(guess - corner)
                nearest = left if a <= b and a <= c else above[i] if b <= c else corner
                row[i] = (row[i] + nearest) & 255
        else:
            need(kind == 0, f"the picture has an unknown filter {kind}")
        out += row
        above = row
    return bytes(out)


def decode_png(data):
    """The width, height and RGBA bytes of an 8-bit RGBA PNG."""
    need(data[:8] == b"\x89PNG\r\n\x1a\n", "the picture isn't a PNG")
    at, header, packed, ended = 8, None, b"", False
    while not ended:
        need(at + 12 <= len(data), "the picture is cut off")
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        body, end = data[at + 8 : at + 8 + size], at + 12 + size
        need(end <= len(data), "the picture is cut off")
        crc = struct.unpack(">I", data[end - 4 : end])[0]
        need(zlib.crc32(kind + body) == crc, f"the picture's {kind!r} has a wrong CRC")
        if header is None:
            need(kind == b"IHDR" and size == 13, "the picture doesn't start with its header")
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            packed += body
        else:
            # Lower case says that the picture can be decoded without it.
            known = kind == b"IEND" or kind[0] & 0x20
            need(known, f"the picture has an unknown {kind!r}")
        at, ended = end, kind == b"IEND"
    need(at == len(data), "the picture has something after its end")
    width, height, *form = header
    need(width and height and form == [8, 6, 0, 0, 0], "the picture isn't plain 8-bit RGBA")
    try:
        unpacker = zlib.decompressobj()
        raw = unpacker.decompress(packed) + unpacker.flush()
    except zlib.error as error:
        raise NotComparable(f"the picture's data is damaged: {error}") from None
    need(unpacker.eof and not unpacker.unused_data, "the picture's data has the wrong end")
    return width, height, unfilter(raw, width, height)


def picture_hash(picture):
    width, height, pixels = picture
    return hash_bytes(f"{width}x{height}\n".encode() + pixels)


def compare_pictures(a, b):
    """What differs, in words, or None."""
    if a[:2] != b[:2]:
        return f"sizes {a[0]}x{a[1]} and {b[0]}x{b[1]}"
    if a[2] == b[2]:
        return None
    pixels = largest = 0
    for i in range(0, len(a[2]), 4):
        one, other = a[2][i : i + 4], b[2][i : i + 4]
        if one != other:
            pixels += 1
            largest = max(largest, *(abs(x - y) for x, y in zip(one, other)))
    return f"{pixels} pixels, by up to {largest} in a channel"


class Run:
    """A finished run's records, with its saved files checked."""

    def __init__(self, folder):
        self.folder = folder.resolve()
        finished, text = self.read("finished.json"), self.read("result.json")
        need(
            json.loads(finished).get("result") == hash_bytes(text),
            f"{folder}: result.json isn't the one that the run finished with",
        )
        self.result = json.loads(text)
        need(self.result["name"] == self.folder.name, f"{folder} isn't the run's own folder")
        need(self.result["status"] == "complete", f"{folder} isn't complete")
        need(
            self.result["deterministic"] is True,
            f"{folder} isn't deterministic, and live runs aren't compared yet",
        )
        for name, expected in self.result["saved"].items():
            need(hash_bytes(self.read(name)) == expected, f"{folder}: {name} has changed")
        for group in ("same", "stops", "inputs", "answers"):
            need(group in self.result, f"{folder} has no {group}")
        need(
            type(self.result["same"].get("locks_cleared_ns")) is int,
            f"{folder} has no time at which the lock keys were cleared",
        )
        need(
            WORKERS in self.result["same"].get("environment", {}),
            f"{folder} has no {WORKERS}",
        )
        peaks = {"audio_peak" in stop for stop in self.result["stops"]}
        need(len(peaks) < 2, f"{folder}: only some stops have an audio peak")
        # Runs of a runner before waits have none.
        self.waits = {wait["label"]: wait for wait in self.result.get("waits", [])}
        for stop in self.numbered():
            if "after" in stop:
                label = stop["after"]["wait"]
                need(label in self.waits, f"{folder}: a stop after {label!r}, which wasn't met")

    def anchor(self, number):
        """The emulated time and count that stop `number`'s are counted
        from: the wait's for a stop after one, else 0 (power-on)."""
        stop = self.numbered()[number]
        if "after" not in stop:
            return 0, 0
        wait = self.waits[stop["after"]["wait"]]
        return wait["ns"], wait["icount"]

    def numbered(self):
        """The stops as the plan numbers them. A run from a cached state
        has `stops_before`: what it needs of the stops before the save."""
        return self.result.get("stops_before", []) + self.result["stops"]

    def first(self):
        """The plan's number of the run's first stop."""
        return len(self.result.get("stops_before", []))

    def read(self, name):
        try:
            return (self.folder / name).read_bytes()
        except OSError as error:
            raise NotComparable(f"{error}. The run isn't complete.") from None

    def picture(self, stop):
        return decode_png(self.read(stop["shot"])) if "shot" in stop else None

    def named(self, stop):
        """The values that the plan names, as (request, path): value."""
        answers, out = json.loads(self.read(stop["answers"])), {}
        for request, paths in self.result["answers"].items():
            for path in paths:
                value = answers.get(request, MISSING)
                for key in path.split("."):
                    found = isinstance(value, dict) and key in value
                    value = value[key] if found else MISSING
                out[request, path] = value
        return out


def unequal(one, other):
    """The sorted keys whose values differ, or that only one of them has."""
    keys = sorted(one.keys() | other.keys())
    return [k for k in keys if not (k in one and k in other and same(one[k], other[k]))]


def in_words(one, other):
    """Two values that differ. Objects, such as a listing of thousands of
    files, show only the first five of their keys that differ."""
    if not (isinstance(one, dict) and isinstance(other, dict)):
        return f"{one!r} and {other!r}"
    keys = unequal(one, other)
    one, other = ({key: value[key] for key in keys[:5] if key in value} for value in (one, other))
    more = f" (the first 5 of {len(keys)} differences)" if len(keys) > 5 else ""
    return f"{one!r} and {other!r}{more}"


def compare_setups(a, b, repeat, workers_differ):
    one, other = a.result["same"], b.result["same"]
    values = [same["environment"][WORKERS] for same in (one, other)]
    if workers_differ:
        need(values[0] != values[1], f"--workers-differ needs two values of {WORKERS}")
        one, other = (
            {**same, "environment": {**same["environment"], WORKERS: "not compared"}}
            for same in (one, other)
        )
    for key in unequal(one, other):
        shown = in_words(one.get(key), other.get(key))
        raise NotComparable(f"the runs have different {key}: {shown}")
    for value in values:
        need(value in ("0", None), f"{WORKERS} is {value!r}, not '0' or null")
    same_exe = a.result["exe"] == b.result["exe"]
    for run, value in zip((a, b), values):
        used = "0 (no workers)" if value == "0" else "not set (the emulator's default)"
        print(f"{run.folder.name}: {WORKERS} {used}")
    if workers_differ:
        need(same_exe, "--workers-differ needs two runs of the same program")
    elif repeat:
        need(same_exe, "--repeat needs two runs of the same program")
    else:
        need(not same_exe, "both runs are of the same program (--repeat compares those)")
    if one.get("sdl") == "unknown":
        print("SDL: not checked (unknown)")


def compare(a, b, repeat, workers_differ):
    """Print what differs. Returns whether anything does."""
    compare_setups(a, b, repeat, workers_differ)
    print("Other files: names, sizes and times are the same. Files not hashed.")
    stops = a.result["stops"], b.result["stops"]
    planned = [[stop["planned_ms"] for stop in group] for group in stops]
    need(planned[0] == planned[1], f"the runs have different stops: {planned[0]} and {planned[1]}")
    machine = answers = peaks = 0
    for number, (one, other) in enumerate(zip(*stops), a.first()):
        need(("shot" in one) == ("shot" in other), f"only one run has stop {number}'s picture")
        has = "audio_peak" in one
        need(has == ("audio_peak" in other), f"only one run has stop {number}'s audio peak")
        where = f"stop {number} ({one['ns']} ns)"
        since = [a.anchor(number), b.anchor(number)]
        if "after" in one:
            where = f"stop {number} ({where_after(one)}, {one['ns']} and {other['ns']} ns)"
        found, said = [], " since the wait" if "after" in one else ""
        for index, key in enumerate(("ns", "icount")):
            mine, theirs = one[key] - since[0][index], other[key] - since[1][index]
            if mine != theirs:
                found.append(f"{key}{said}: {mine} and {theirs}")
        if "shot" in one:
            picture = compare_pictures(a.picture(one), b.picture(other))
            found += [f"picture: {picture}"] if picture else []
        for line in found:
            print(f"{where}: {line}")
        machine += bool(found)
        if has and not same(one["audio_peak"], other["audio_peak"]):
            print(f"{where}: audio peak: {one['audio_peak']} and {other['audio_peak']}")
            peaks += 1
        values, others = a.named(one), b.named(other)
        differ = []
        for key, value in values.items():
            if MISSING in (value, others[key]) or not same(value, others[key]):
                differ.append(key)
        for request, path in differ:
            print(f"{where}: {request} {path}: {values[request, path]} and {others[request, path]}")
        answers += bool(differ)
    sent = [
        [(i["stop"], *relative(run, i)) for i in run.result["inputs"]] for run in (a, b)
    ]
    if sent[0] != sent[1]:
        print(f"inputs (stop, sent ns, delivered ns): {sent[0]} and {sent[1]}")
    count = len(stops[0])
    print(f"Machine's results: {machine} of {count} stops differ.", end=" ")
    print("The inputs' times differ." if sent[0] != sent[1] else "The inputs' times are the same.")
    print(f"Named answers: {answers} of {count} stops differ.")
    if any("audio_peak" in stop for stop in stops[0]):
        print(f"Audio peaks: {peaks} of {count} stops differ.")
        for run in (a, b):
            # Records from before run.py saved it came from such builds.
            if run.result.get("audio_peak_reset", "every_read") == "every_read":
                print(
                    f"{run.folder.name}: its build sets the audio peak back to 0 at every "
                    "/api/status, so another reader of it during the run could have lowered its peaks."
                )
    shifted = compare_waits(a, b)
    return bool(machine or answers or peaks or sent[0] != sent[1] or shifted)


def where_after(stop):
    return f"{stop['after']['wait']}+{stop['after']['ms']}"


def relative(run, entry):
    """An input's times, from its stop's wait for a stop after one."""
    since = run.anchor(entry["stop"])[0]
    delivered = entry["delivered_ns"]
    return entry["sent_ns"] - since, None if delivered is None else delivered - since


def compare_waits(a, b):
    """Print each wait's times in both runs. Returns how many differ."""
    labels = list(a.waits) + [label for label in b.waits if label not in a.waits]
    if not labels:
        return 0
    differ = 0
    for label in labels:
        one, other = a.waits.get(label), b.waits.get(label)
        if one is None or other is None:
            print(f"wait {label}: met only in {'the second' if one is None else 'the first'} run")
            differ += 1
            continue
        shift = other["ns"] - one["ns"]
        count = other["icount"] - one["icount"]
        line = f"wait {label}: met at {one['ns']} and {other['ns']} ns"
        print(f"{line}, shift {shift:+} ns ({shift / 1e6:+.3f} ms), {count:+} instructions")
        differ += bool(shift or count)
    print(f"Waits: {differ} of {len(labels)} met at other times.")
    return differ


def table(run):
    peaks = any("audio_peak" in stop for stop in run.result["stops"])
    more = " Audio peak |" if peaks else ""
    rows = ["| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |" + more]
    rows.append("|---|---|---|---|---|" + ("---|" if peaks else ""))
    for number, stop in enumerate(run.result["stops"], run.first()):
        picture = run.picture(stop)
        shown = f"`{picture_hash(picture)}`" if picture else "none"
        named = [[*key, value] for key, value in run.named(stop).items()]
        for request, path, value in named:
            need(value is not MISSING, f"stop {number}: {request} has no {path}")
        answers = f"`{hash_bytes(json.dumps(named, sort_keys=True).encode())}`" if named else "none"
        planned = stop["planned_ms"]
        if planned is None:
            planned = where_after(stop) if "after" in stop else "breakpoint"
        row = f"| {planned} | {stop['ns']} | {stop['icount']} | {shown} | {answers} |"
        rows.append(row + (f" {stop['audio_peak']} |" if peaks else ""))
    if run.waits:
        rows += ["", "| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |"]
        rows.append("|---|---|---|---|---|")
        for label, wait in run.waits.items():
            row = f"| {label} | {wait['event']} | {wait['ns']} | {wait['icount']} |"
            rows.append(f"{row} {wait['waited_ms']} |")
    print("\n".join(rows))


class Arguments(argparse.ArgumentParser):
    def error(self, message):
        self.exit(20, f"refused: {message}\n")


def main(argv=None):
    raw = argparse.RawDescriptionHelpFormatter
    parser = Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    parser.add_argument("runs", nargs="+", type=pathlib.Path, metavar="RUN")
    kind = parser.add_mutually_exclusive_group()
    kind.add_argument("--repeat", action="store_true", help="both runs are of one program")
    kind.add_argument(
        "--workers-differ",
        action="store_true",
        help="the same, one run with 0 Voodoo workers and the other with the default",
    )
    kind.add_argument("--table", action="store_true", help="print one run's results")
    options = parser.parse_args(argv)
    if len(options.runs) != (1 if options.table else 2):
        parser.error("give two runs, or one with --table")
    try:
        import xxhash  # noqa: F401
    except ImportError:
        parser.error("the xxhash package is missing: python -m pip install xxhash")
    try:
        if not options.table and options.runs[0].resolve() == options.runs[1].resolve():
            raise NotComparable("both runs are the same folder")
        runs = [Run(folder) for folder in options.runs]
        if options.table:
            table(*runs)
            return 0
        differs = compare(*runs, options.repeat, options.workers_differ)
    except NotComparable as error:
        print(f"not comparable: {error}", file=sys.stderr)
        return 21
    except (AttributeError, KeyError, TypeError, ValueError) as error:
        print(f"not comparable: a record isn't as run.py writes it: {error!r}", file=sys.stderr)
        return 21
    print("different" if differs else "identical")
    return 22 if differs else 0


if __name__ == "__main__":
    sys.exit(main())
