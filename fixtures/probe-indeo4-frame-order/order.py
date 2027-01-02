#!/usr/bin/env python3
"""Show which picture each packet of a probe's log gave, or compare the
order of the pictures in two logs.

    python order.py LOG            each case of the codecs in LOG
    python order.py LOG RUST-DOS   the packets where rust-dos's log differs

A picture has the name of the packet of INTRO (45 to 59 for MIX's 0 to
14) after which the codec first gave it when it decoded that film in
order, or `new` and a number. `-` is an output that the codec left alone.
An answer other than 0 follows in brackets.

Two codecs convert a picture's colours differently, so their CRCs differ
for the same one. The comparison pairs a picture of one log with one of the
other at the first packet where both have one not paired yet, and a packet
differs when its two pictures aren't a pair. So it shows pictures that come
at the wrong time, and pixels.py compares what is in them. It compares the
answers too, and of a case in which Windows' codec crashed, only the
packets before that.
"""

import re
import sys

CALL = re.compile(r"(\d+)(.) type (\d) field (\d) len (\d+) ret (-?\d+) crc (\w+)")


def load(path):
    """The codecs of a log: {name: {case: [(packet, type, answer, CRC or
    None)]}}."""
    codecs = {}
    for line in open(path):
        if line.startswith("codec"):
            cases = codecs.setdefault(line[6:].strip(), {})
        elif line.startswith("=="):
            name, rest = line[3:].split(": ", 1)
            calls = cases.setdefault(name, [])
            unwritten = rest.split()[1]
        elif m := CALL.match(line):
            packet, how, kind, _, _, answer, crc = m.groups()
            crc = None if crc == unwritten else crc
            calls.append((packet + how.strip(), kind, int(answer), crc))
    return codecs


def show(cases):
    names = {}
    for packet, _, _, crc in cases["INTRO 0-104"]:
        names.setdefault(crc, packet)
    names[None] = "-"
    for name, calls in cases.items():
        if re.fullmatch(r"\w+ 0-\d+", name):
            continue
        out = []
        for packet, kind, answer, crc in calls:
            picture = names.setdefault(crc, f"new{len(names)}")
            out.append(f"{packet}/{kind}:{picture}" + (f"({answer})" if answer else ""))
        print(f"{name}\n    {' '.join(out)}")


def paired(real, here):
    """[(case, packet, type, whether the pictures are a pair, the two
    answers)] of the two codecs' calls."""
    pairs, out = {}, []
    for name, calls in real.items():
        # DrawDibDraw may draw in other colours than ICDecompress gives.
        there, back = pairs.setdefault("DrawDib" in name, ({None: None}, {None: None}))
        for (packet, kind, a, x), (_, _, b, y) in zip(calls, here[name], strict=True):
            if x not in there and y not in back:
                there[x], back[y] = y, x
            same = x in there and there[x] == y
            out.append((name, packet, kind, same, a, b))
    return out


def cut(cases, real):
    """`cases` with as many calls in each as `real` has."""
    return {name: calls[: len(real[name])] for name, calls in cases.items()}


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    logs = [load(p) for p in sys.argv[1:]]
    if len(logs) == 1:
        for codec, cases in logs[0].items():
            print(f"codec {codec}")
            show(cases)
        return
    (ours,) = logs[1].values()
    for codec, cases in logs[0].items():
        calls = paired(cases, cut(ours, cases))
        apart = [c for c in calls if not c[3] or c[4] != c[5]]
        print(
            f"codec {codec}: of {len(calls)} packets, "
            f"{sum(not c[3] for c in calls)} give another picture and "
            f"{sum(c[4] != c[5] for c in calls)} another answer"
        )
        for name, packet, kind, same, a, b in apart:
            picture = "the same picture" if same else "another picture"
            print(f"    {name}: packet {packet}, type {kind}: {picture}, answers {a} and {b}")


if __name__ == "__main__":
    main()
