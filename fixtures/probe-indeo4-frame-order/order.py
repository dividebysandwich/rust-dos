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
for the same one. The comparison gives each codec's pictures numbers as
they first appear in its log, and compares those: whether the codecs give
the same one of their pictures again, or a new one. pixels.py compares
what is in the pictures. It compares the answers too, and of a case in
which Windows' codec crashed, only the packets before that.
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


def numbered(cases):
    """{(case, place, packet, type): (the picture's number, the answer)}"""
    seen = {None: None}
    return {
        (name, at, packet, kind): (seen.setdefault(crc, len(seen)), answer)
        for name, calls in cases.items()
        for at, (packet, kind, answer, crc) in enumerate(calls)
    }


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
        real, here = numbered(cases), numbered(cut(ours, cases))
        if real.keys() != here.keys():
            sys.exit("the logs aren't of the same calls")
        pictures = [k for k in real if real[k][0] != here[k][0]]
        answers = [k for k in real if real[k][1] != here[k][1]]
        print(
            f"codec {codec}: of {len(real)} packets, {len(pictures)} give another "
            f"picture and {len(answers)} another answer"
        )
        for key in real:
            if real[key] != here[key]:
                name, _, packet, kind = key
                print(
                    f"    {name}: packet {packet}, type {kind}: picture and answer "
                    f"{real[key]} there, {here[key]} here"
                )


if __name__ == "__main__":
    main()
