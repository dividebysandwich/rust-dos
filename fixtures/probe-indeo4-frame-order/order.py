#!/usr/bin/env python3
"""Show which picture each packet of a probe's log gave, or compare the
order of the pictures in two logs.

    python order.py LOG            each case of the codecs in LOG
    python order.py LOG RUST-DOS   the packets where rust-dos's log differs

A picture has the name of the packet of INTRO (45 to 59 for MIX's 0 to
14) after which the codec first gave it when it decoded that film in
order, or `new`. Two codecs convert a picture's colours differently, so
their CRCs differ for the same one. The comparison gives each codec's
pictures numbers as they first appear in its log, and compares those.

Where Intel's codec refuses a packet it writes nothing and returns
another code than 0. rust-dos returns 0 and gives the picture before
again, or nothing before the first. The comparison takes those as equal,
and leaves out the packets decoded as preroll, which Intel's codec doesn't
write and rust-dos does.
"""

import sys

FILL = None  # the CRC of an output that wasn't written


def load(path):
    """The codecs of a log: {name: [(film and case, [(packet, type, code,
    crc)])]}."""
    codecs, film = {}, None
    for line in open(path):
        words = line.split()
        if line.startswith("codec"):
            cases = codecs.setdefault(line[6:].strip(), [])
        elif line.startswith("film"):
            film = words[1].strip(":")
        elif line.startswith("=="):
            cases.append((f"{film}, {line[3:].split(': open')[0]}", []))
        elif line.startswith("unwritten"):
            global FILL
            FILL = words[1]
        elif words and words[0].isdigit():
            cases[-1][1].append((int(words[0]), words[4], int(words[8]), words[10]))
    return codecs


def show(cases):
    names = {}
    for packet, _, _, crc in next(c for n, c in cases if n == "INTRO, all packets in order"):
        names.setdefault(crc, str(packet))
    for name, calls in cases:
        if "all packets" in name:
            continue
        print(f"{name}\n   ", end="")
        for packet, kind, code, crc in calls:
            picture = f"refused {code}" if crc == FILL else names.get(crc, "new")
            print(f" {packet}/{kind}:{picture}", end="")
        print()


def numbered(cases):
    seen, out = {}, {}
    for name, calls in cases:
        last = None
        for at, (packet, kind, code, crc) in enumerate(calls):
            if crc != FILL:
                last = seen.setdefault(crc, len(seen))
            out[name, at, packet, kind] = last, code
    return out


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
    ours = numbered(ours)
    for codec, cases in logs[0].items():
        real = numbered(cases)
        if real.keys() != ours.keys():
            sys.exit("the logs aren't of the same calls")
        preroll = {k for k in real if "preroll" in k[0] and real[k][1] == 1}
        bad = [k for k in real if k not in preroll and real[k][0] != ours[k][0]]
        print(f"codec {codec}: {len(bad)} of {len(real) - len(preroll)} packets give another picture")
        for name, _, packet, kind in bad[:40]:
            print(f"    {name}: packet {packet}, type {kind}")


main()
