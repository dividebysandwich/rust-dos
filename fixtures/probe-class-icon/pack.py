"""Shorten the probe's logs into one: python pack.py NAME=LOG...

A picture that an earlier one has pixel for pixel is written as the line
"same as" and the earlier one's title. The icons at their own size and
CopyImage's on white, which only served to find the rules, are left out.
"""
import sys

sys.stdout.reconfigure(newline="\n")
seen = {}
for arg in sys.argv[1:]:
    name, path = arg.split("=", 1)
    title, rows = None, []
    for line in open(path).read().splitlines() + ["=="]:
        if line.startswith("  "):
            rows.append(line[2:])
            continue
        if title and rows and not ("The icon" in title or "white" in title):
            print(title)
            key = tuple(rows)
            if key in seen:
                print("same as", seen[key])
            else:
                seen[key] = title[3:]
                print("\n".join(rows))
        rows = []
        title = None
        if line.startswith("== ") and line.endswith((": 0", ": -2")):
            print(line.replace("== ", f"== {name}, "))
        elif line.startswith("== "):
            title = line.replace("== ", f"== {name}, ")
        elif line.startswith("small"):
            print(line)
