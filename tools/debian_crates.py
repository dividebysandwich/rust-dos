#!/usr/bin/env python3
"""List the crates that Debian lacks for building rust-dos.

    python tools/debian_crates.py                  # the `distro` feature
    python tools/debian_crates.py --features sdl,gl,vr
    python tools/debian_crates.py --suite testing

A package in Debian builds without the network, from crates that Debian
has packaged. This compares the crates that the program needs on x86-64
Linux, in Cargo.lock's versions, with the package index of a Debian
suite, which it downloads (about 10 MB; --index reads a saved
Packages.xz instead). Run it on Linux: elsewhere, Cargo counts the build
dependencies of the system it runs on.

A crate that Debian has in an incompatible version isn't always work:
another crate asks for that version, and Debian's package of that crate
may ask for the one Debian has.
"""

import argparse
import io
import lzma
import os
import re
import subprocess
import sys
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = "https://deb.debian.org/debian/dists/{}/main/binary-amd64/Packages.xz"


def compatible(version):
    """The part of a version that Cargo keeps to: 1 of 1.2.3, 0.4 of
    0.4.1, 0.0.3 of 0.0.3. Debian's packages have it in their names."""
    numbers = re.split(r"[-+]", version)[0].split(".")
    for count, number in enumerate(numbers, 1):
        if number != "0":
            return ".".join(numbers[:count])
    return ".".join(numbers)


def packaged(index):
    """Every librust-* name that the packages have or provide."""
    names = set()
    ours = False
    for line in lzma.open(index, "rt", encoding="utf-8"):
        if line.startswith("Package: "):
            ours = line.startswith("Package: librust-")
        if ours and line.startswith(("Package: ", "Provides: ")):
            names.update(re.findall(r"librust-[^\s,]+", line))
    return names


def crates(features):
    """The registry's crates, as (name, version), that the build needs."""
    tree = subprocess.run(
        ["cargo", "tree", "--locked", "--target", "x86_64-unknown-linux-gnu",
         "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
         "--no-default-features", "--features", features],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout
    found = set()
    for line in tree.splitlines():
        # "name v1.2.3", with "(path)" after it for the workspace's own.
        words = line.replace("(proc-macro)", "").replace("(*)", "").split()
        if len(words) == 2:
            found.add((words[0], words[1].removeprefix("v")))
    return sorted(found)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--features", default="distro")
    parser.add_argument("--suite", default="sid")
    parser.add_argument("--index", help="a Packages.xz to read")
    args = parser.parse_args()
    if args.index:
        names = packaged(args.index)
    else:
        with urllib.request.urlopen(INDEX.format(args.suite), timeout=60) as answer:
            names = packaged(io.BytesIO(answer.read()))
    if sys.platform != "linux":
        print("Not on Linux: the lists have this system's build dependencies too\n",
              file=sys.stderr)
    if not names:
        sys.exit("the index has no Rust crates")
    needed = crates(args.features)
    other, missing = [], []
    for name, version in needed:
        package = "librust-" + name.lower().replace("_", "-")
        if f"{package}-{compatible(version)}-dev" in names:
            continue
        any_version = re.compile(re.escape(package) + r"(-\d[\d.]*)?-dev")
        has = any(any_version.fullmatch(n) for n in names)
        (other if has else missing).append(f"{name} {version}")
    print(f"{len(needed)} crates, {len(needed) - len(other) - len(missing)} in Debian")
    print(f"\nNot in Debian ({len(missing)}):")
    print("".join(f"  {crate}\n" for crate in missing))
    print(f"In Debian in an incompatible version ({len(other)}):")
    print("".join(f"  {crate}\n" for crate in other), end="")


if __name__ == "__main__":
    main()
