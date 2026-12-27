"""Extract the lines of the repeated runs of EMFPRBD.EXE that vary.

For each card's group of depth logs, a line's key is the text before its
first ": " and how many lines of that text came before it in its log. A
key varies when its answers differ between any two logs of the group
(the newest full log included) or when the newest full log doesn't have
it. Every line of a label family (its first three words, numbers masked)
with a key that varies in either group is kept, in order, under its
run's file name, so counts over the runs can be read off the file. It
made results-depth-runs-win98se-86box.txt from the logs of commit
2268cdafa:

    python runs.py FOLDER --write results-depth-runs-win98se-86box.txt
"""

import collections
import pathlib
import re
import sys

GROUPS = [
    ("results-depth-win98se-86box.txt",
     [f"results-depth-run{n}-win98se-86box.txt" for n in range(2, 21)]
     + ["results-depth-boot2-win98se-86box.txt"]),
    ("results-depth-trio64-win98se-86box.txt",
     [f"results-depth-trio64-run{n}-win98se-86box.txt" for n in range(2, 21)]),
]


def label(line):
    i = line.find(": ")
    return line if i < 0 else line[:i]


def family(label_text):
    """A label's first three words, its numbers masked: "set run 3, 50
    bytes" and "set run 1, 87 bytes" are one family, and so are all the
    "first SetDIBitsToDevice ys ..." lines, so a count's denominator is
    in the file too."""
    return " ".join(re.sub(r"[0-9]+", "#", label_text).split()[:3])


def lines_of(path):
    """The log's lines, each with its key: its label and how many lines
    of that label came before it, as the depth probe repeats its labels
    on each desktop."""
    seen = collections.Counter()
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        k = label(line)
        out.append(((k, seen[k]), line))
        seen[k] += 1
    return out


def main():
    folder = pathlib.Path(sys.argv[1])
    out = None
    if "--write" in sys.argv:
        out = pathlib.Path(sys.argv[sys.argv.index("--write") + 1])
    parts, removed, kept_total = [], 0, 0
    # The families with a key that varies in any group: every line of
    # such a family is kept, in every group, so that counts over the runs
    # and both cards can be read off the file.
    families = set()
    every = []
    for base, runs in GROUPS:
        logs = {name: lines_of(folder / name) for name in [base] + runs}
        every.append((base, runs, logs))
        answers = collections.defaultdict(set)
        for lines in logs.values():
            for k, line in lines:
                answers[k].add(line)
        in_base = {k for k, _ in logs[base]}
        varying = {
            k for k, v in answers.items() if len(v) > 1 or k not in in_base
        }
        families |= {family(k[0]) for k in varying}
        print(f"{base}: {len(varying)} varying keys")
    for base, runs, logs in every:
        for name in runs:
            keep = [line for k, line in logs[name] if family(k[0]) in families]
            kept_total += len(keep)
            removed += (folder / name).stat().st_size
            parts.append(f"== {name}: {len(keep)} of {len(logs[name])} lines")
            parts.extend(keep)
    text = "\n".join(parts) + "\n"
    print(f"removed {removed / 1048576:.1f} MiB, kept {kept_total} lines, "
          f"{len(text.encode()) / 1048576:.2f} MiB")
    if out:
        out.write_text(text, encoding="utf-8", newline="\n")


main()
