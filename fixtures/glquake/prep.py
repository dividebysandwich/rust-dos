#!/usr/bin/env python3
"""Make the folder that the GLQuake scenes run from an installed Quake.

    python fixtures/glquake/prep.py INSTALLED NEW

It copies the files that files.json lists under "game" from INSTALLED to
the new folder NEW, and nothing else. A file with null isn't copied. It
only reads INSTALLED. NEW must not exist or be in INSTALLED, or in a path
that differs from INSTALLED only in case. It compares the resolved paths'
text, so it can miss other spellings of one folder, such as another
Unicode form. It hashes every source before it makes NEW, and hashes
every copy. It needs the xxhash package (python -m pip install xxhash).
If it stops while copying, NEW stays incomplete: use another name.
"""

import json
import pathlib
import shutil
import sys

import xxhash


def hash_file(path):
    state = xxhash.xxh3_128()
    with open(path, "rb") as file:
        while part := file.read(1 << 20):
            state.update(part)
    return state.hexdigest()


def main(installed, new):
    source, target = pathlib.Path(installed), pathlib.Path(new)
    listed = pathlib.Path(__file__).resolve().with_name("files.json")
    files = json.loads(listed.read_text(encoding="utf-8"))["args"]["game"]
    files = {name: value for name, value in files.items() if value is not None}
    if target.exists():
        sys.exit(f"{target} exists")
    parents = [str(parent).lower() for parent in target.resolve().parents]
    if str(source.resolve()).lower() in parents:
        sys.exit(f"{target} is in {source}, or in a path that differs only in case")
    for name, expected in files.items():
        if not (source / name).is_file() or hash_file(source / name) != expected:
            sys.exit(f"{source / name} is missing or differs from files.json")
    target.mkdir()
    for name, expected in files.items():
        copy = target / name
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / name, copy)
        if hash_file(copy) != expected:
            sys.exit(f"{copy} differs from files.json")
    print(f"{len(files)} files in {target}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
