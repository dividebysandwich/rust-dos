#!/usr/bin/env python3
"""Make the index that lets the browser version mount a directory on a web
server as a drive (`?dir=`, see web/README.md).

A web server can't be asked what a directory holds, so the page reads it
from rust-dos-index.json at the directory's top: each file's path, size
and the local time it was last changed. Run this on the directory before
uploading it, and again after changing its files:

    python3 tools/web_dir_index.py games/PQ3

It writes games/PQ3/rust-dos-index.json, or with --output another file.
Files and directories whose names start with a dot are left out, as are
links that point outside the directory.
"""

import argparse
import datetime
import json
import os
import sys

INDEX_NAME = "rust-dos-index.json"


def make_index(root):
    """The index of the directory `root`, as the dict the JSON file
    holds: {"files": [{"path", "size", "time"}], "dirs": [path]}, with
    "dirs" naming only the directories that hold nothing listed."""
    root = os.path.realpath(root)
    files = []
    dirs = []
    for here, subdirs, names in os.walk(root, followlinks=False):
        subdirs[:] = sorted(d for d in subdirs if not d.startswith("."))
        rel = os.path.relpath(here, root)
        prefix = "" if rel == "." else rel.replace(os.sep, "/") + "/"
        listed = 0
        for name in sorted(names):
            path = os.path.join(here, name)
            if name.startswith(".") or (not prefix and name == INDEX_NAME):
                continue
            real = os.path.realpath(path)
            if os.path.commonpath([root, real]) != root or not os.path.isfile(real):
                continue
            stat = os.stat(real)
            time = datetime.datetime.fromtimestamp(stat.st_mtime)
            files.append(
                {
                    "path": prefix + name,
                    "size": stat.st_size,
                    "time": time.strftime("%Y-%m-%dT%H:%M:%S"),
                }
            )
            listed += 1
        if prefix and not listed and not subdirs:
            dirs.append(prefix.rstrip("/"))
    return {"files": files, "dirs": dirs}


def to_json(index):
    """The index as JSON text, one file to a line."""

    def lines(items):
        return ",\n".join(json.dumps(item, ensure_ascii=False) for item in items)

    return '{"files": [\n%s\n],\n"dirs": [\n%s\n]}\n' % (
        lines(index["files"]),
        lines(index["dirs"]),
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("directory", help="the directory to index")
    parser.add_argument(
        "--output",
        help=f"where to write the index (default: {INDEX_NAME} in the directory)",
    )
    args = parser.parse_args(argv)
    if not os.path.isdir(args.directory):
        parser.error(f"{args.directory} is not a directory")
    index = make_index(args.directory)
    output = args.output or os.path.join(args.directory, INDEX_NAME)
    with open(output, "w", encoding="utf-8", newline="\n") as f:
        f.write(to_json(index))
    total = sum(file["size"] for file in index["files"])
    print(f"{output}: {len(index['files'])} files, {total} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
