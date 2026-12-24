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

A crate that this workspace's manifests ask for counts as there when a
version Debian has meets what they ask, even if Cargo.lock has another. The
other crates are only asked for by crates from the registry, and one of
those that Debian has in an incompatible version isn't always work:
Debian's package of the crate that asks may ask for the one Debian has.

Cargo also looks for the crates that the manifests name for a feature left
out, another system, or the tests and benchmarks, though the build doesn't
compile them. The last list has those that Debian lacks, which the
package's patches take out of the manifests.
"""

import argparse
import io
import json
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


def numbers(version):
    """1.2.3 as (1, 2, 3), without a pre-release or build part."""
    return tuple(int(n) for n in re.split(r"[-+~]", version)[0].split("."))


def meets(version, requirement):
    """Whether `version` meets a requirement as `cargo metadata` writes it,
    such as "^1.2" or ">=0.15, <0.17"."""
    have = numbers(version)
    for part in requirement.split(","):
        operator, wanted = re.fullmatch(r"\s*([\^~=<>]*)\s*([\d.]+)\S*\s*", part).groups()
        want = numbers(wanted)
        same = have[:len(want)] == want
        if operator == "^":
            size = len(numbers(compatible(wanted)))
            met = have >= want and have[:size] == want[:size]
        elif operator == "~":
            met = have >= want and have[:2] == want[:2]
        elif operator == "=":
            met = same
        else:
            met = {">=": have >= want, ">": have > want and not same,
                   "<": have < want, "<=": have < want or same}[operator]
        if not met:
            return False
    return True


def packaged(index):
    """Every librust-* name that the packages have or provide, with the
    versions of the crate under that name."""
    names = {}
    ours = False
    for line in lzma.open(index, "rt", encoding="utf-8"):
        if line.startswith("Package: "):
            ours = line.startswith("Package: librust-")
            package = line.split()[1]
        elif ours and line.startswith("Version: "):
            # "1.2.3-4": Debian's own number comes last.
            version = line.split()[1].split(":")[-1].rsplit("-", 1)[0]
            names.setdefault(package, set()).add(version)
        elif ours and line.startswith("Provides: "):
            for name in re.findall(r"librust-[^\s,]+", line):
                names.setdefault(name, set()).add(version)
    return names


def requirements():
    """What the workspace's manifests ask of each crate from the registry,
    for the program and for anything else."""
    metadata = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout
    asked = {}
    for package in json.loads(metadata)["packages"]:
        for dependency in package["dependencies"]:
            if dependency["source"]:
                asked.setdefault(dependency["name"], set()).add(dependency["req"])
    return asked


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


def debian_versions(names, crate):
    """The versions of `crate` that `packaged` found."""
    package = "librust-" + crate.lower().replace("_", "-")
    any_version = re.compile(re.escape(package) + r"(-\d[\d.]*)?-dev")
    return set().union(*(v for n, v in names.items() if any_version.fullmatch(n)))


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
    asked = requirements()
    other, missing = [], []
    for name, version in needed:
        have = debian_versions(names, name)
        # Those the locked version is for: the same crate can be there in
        # another version that only a crate from the registry asks for.
        ours = [r for r in asked.get(name, ()) if meets(version, r)]
        if ours:
            there = any(all(meets(v, r) for r in ours) for v in have)
        else:
            package = "librust-" + name.lower().replace("_", "-")
            there = f"{package}-{compatible(version)}-dev" in names
        if not there:
            (other if have else missing).append(f"{name} {version}")
    print(f"{len(needed)} crates, {len(needed) - len(other) - len(missing)} in Debian")
    print(f"\nNot in Debian ({len(missing)}):")
    print("".join(f"  {crate}\n" for crate in missing))
    print(f"In Debian in an incompatible version ({len(other)}):")
    print("".join(f"  {crate}\n" for crate in other))
    unbuilt = []
    for name in sorted(asked):
        have = debian_versions(names, name)
        for r in sorted(asked[name]):
            built = any(n == name and meets(v, r) for n, v in needed)
            if not built and not any(meets(v, r) for v in have):
                unbuilt.append(f"{name} {r}")
    print(f"Not built, but named in the manifests and not in Debian ({len(unbuilt)}):")
    print("".join(f"  {crate}\n" for crate in unbuilt), end="")


if __name__ == "__main__":
    main()
