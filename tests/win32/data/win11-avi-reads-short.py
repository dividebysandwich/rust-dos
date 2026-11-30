"""Shortens the output of win11-avi-reads.py.

python -I -B win11-avi-reads-short.py RAW.txt > win11-avi-reads.txt

Reads only RAW.txt. It relies on the format of its lines, and stops with
an error if one isn't as expected, as when a case didn't end normally or
a read wrote past its count. So it finds those only as far as
win11-avi-reads.py prints them. It also stops if cases with the same
chunks have different results for the same read. That shows that
dwSampleSize and dwLength change no read, but only at the starts that
those cases share. It leaves out:
  - the process ID,
  - W, U and S, the starts of the three rules, which
    win11-avi-reads.py works out from the chunks' sizes.
It can't make the raw lines again.
"""
import hashlib
import re
import sys

READS = {
    "one": "1 cb 65536", "three": "3 cb 65536", "many": "1000 cb 65536",
    "conv": "-1 cb 65536", "zero": "0 cb 65536", "one-small": "1 cb SMALL",
    "three-part": "3 cb PART", "conv-small": "-1 cb SMALL", "conv-part": "-1 cb PART",
    "three-null": "3 cb 0", "conv-null": "-1 cb 0",
}
CASE = re.compile(r"== case (\d+): (align (\d+), .+ \[[\d, ]+\]), dwSampleSize (\d+), dwLength (\d+)")
INFO = re.compile(r"info 00000000 (scale \d+ rate \d+ start \d+ length \d+ buffer \d+ sample size \d+)")
READ = re.compile(
    r" *(\d+) (\S+) +n +(-?\d+) cb +(\d+) -> ([0-9A-F]{8}) bytes (\d+) samples (\d+)"
    r"(?: \[([^\]]*)\])?(?: W=\w+ U=\w+ S=\w+)?")


def cell(code, size, samples, runs):
    """A result: the code of an error, or BYTES/SAMPLES@FROM."""
    if code != "00000000":
        assert (size, samples, runs or "") == ("0", "0", ""), (code, size, samples, runs)
        return code
    if not runs:
        assert runs is None or size == "0", (size, samples)
        return size + "/" + samples
    start, _, length = runs.partition("+")
    if length == size:
        return "%s/%s@%s" % (size, samples, start)
    return "%s/%s@[%s]" % (size, samples, runs.replace(" ", "&"))


def spans(numbers):
    """Numbers in order as ranges: "0-3, 8"."""
    out = []
    for n in numbers:
        if out and out[-1][1] == n - 1:
            out[-1][1] = n
        else:
            out.append([n, n])
    return ", ".join(str(a) if a == b else "%d-%d" % (a, b) for a, b in out)


def main():
    sys.stdout.reconfigure(newline="\n")
    with open(sys.argv[1], "rb") as f:
        raw = f.read()
    lines = raw.decode("ascii").splitlines()
    first = re.fullmatch(r"pid \d+ (windows .*)", lines[0])
    assert first and lines[-1] == "== end"
    groups = {}
    at, reads = 1, 0
    while lines[at] != "== end":
        number, group, align, size, length = CASE.fullmatch(lines[at]).groups()
        assert lines[at + 1] == "open 00000000"
        info = INFO.fullmatch(lines[at + 2])[1]
        times = re.fullmatch(r"AVIStreamLength \d+ TimeToSample\(1000\) \d+", lines[at + 3])[0]
        at += 4
        starts = {}
        while lines[at] != "done":
            start, name, n, cb, *result = READ.fullmatch(lines[at]).groups()
            wanted = READS[name].replace("SMALL", str(int(align) - 1))
            assert "%s cb %s" % (n, cb) == wanted.replace("PART", str(2 * int(align) + 1))
            row = starts.setdefault(int(start), {})
            assert name not in row
            row[name] = cell(*result)
            at += 1
            reads += 1
        assert lines[at + 1] == "exit 0"
        at += 2
        cases, rows = groups.setdefault(group, ([], {}))
        for start, row in starts.items():
            assert list(row) == list(READS), (number, start)
            assert rows.setdefault(start, row) == row, (number, start)
        cases.append("case %s: dwSampleSize %s, dwLength %s: %s, %s, starts %s" % (
            number, size, length, info, times, spans(sorted(starts))))

    print("From win11-avi-reads.py, shortened by win11-avi-reads-short.py.")
    print("SHA-256 of the raw output (%d bytes, CRLF):" % len(raw))
    print(hashlib.sha256(raw).hexdigest())
    print("%s, %d reads" % (first[1], reads))
    print()
    print("Each case is a file, and the table under a group is the same for all")
    print("of its cases. A row is for a start or a range of starts. A case has")
    print("only the starts in its own line. The results are BYTES/SAMPLES@FROM,")
    print("where FROM is where in the sound the bytes are from, or BYTES/SAMPLES")
    print("if there are no bytes or no buffer, or an error's code (with 0 bytes")
    print("and 0 samples). The reads of each row, in order, with their samples")
    print("and their buffer's bytes (SMALL is a block less 1 byte, PART is two")
    print("blocks and 1 byte, and 0 is no buffer):")
    for name, what in READS.items():
        print("  %s: %s" % (name, what.replace(" cb ", ", ")))
    for group, (cases, rows) in groups.items():
        print()
        print("==", group)
        print("\n".join(cases))
        same = {}
        for start in sorted(rows):
            same.setdefault(" ".join(rows[start].values()), []).append(start)
        for row, starts in same.items():
            print("%s: %s" % (spans(starts), row))


main()
