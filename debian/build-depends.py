#!/usr/bin/python3
"""Print the packages of Rust crates that belong in Build-Depends.

Run it in the unpacked source, with debian/patches applied and Debian's and
the bundled crates in place (`debian/rules debian/cargo_registry`). It lists
what Rust-DOS and the bundled crates ask for themselves; those packages
depend on the rest.
"""

import json
import os
import re
import subprocess


def package_name(name, version, feature):
    name = name.replace("_", "-").lower()
    feature = f"+{feature.replace('_', '-').lower()}" if feature else ""
    return f"librust-{name}{version}{feature}-dev"


def compatible(version):
    """The part of a version that Cargo keeps to: 1 of 1.2.3, 0.4 of 0.4.1."""
    numbers = version.split(".")
    for count, number in enumerate(numbers, 1):
        if number != "0":
            return ".".join(numbers[:count])
    return version


metadata = json.loads(
    subprocess.run(
        ["/usr/bin/cargo", "metadata", "--offline", "--format-version=1"]
        + ["--no-default-features", "--features=distro"]
        + ["--filter-platform=" + os.environ.get("DEB_HOST_RUST_TYPE", "x86_64-unknown-linux-gnu")],
        check=True,
        stdout=subprocess.PIPE,
    ).stdout
)
packages = {package["id"]: package for package in metadata["packages"]}
nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}


def ours(package):
    path = os.path.realpath(package["manifest_path"])
    return not path.startswith("/usr/share/cargo/registry/")


wanted = {}
reached, queue = set(), [metadata["resolve"]["root"]]
queue += [
    package["id"]
    for package in metadata["packages"]
    if package["id"] in metadata["workspace_members"]
]
while queue:
    identity = queue.pop()
    if identity in reached or not ours(packages[identity]):
        continue
    reached.add(identity)
    for used in nodes[identity]["deps"]:
        queue.append(used["pkg"])
        target = packages[used["pkg"]]
        if ours(target):
            continue
        for asked in packages[identity]["dependencies"]:
            if asked["name"] != target["name"]:
                continue
            features = set(asked["features"])
            if asked["uses_default_features"]:
                features.add("default")
            requirement = asked["req"].split(",")[0].strip()
            number = re.search(r"\d[\d.]*", requirement)[0]
            if requirement.startswith(">="):
                name, version = "", number
            else:
                name, version = "-" + compatible(number), number
            for feature in features or {""}:
                key = (target["name"], name, feature)
                old = wanted.get(key, "0")
                wanted[key] = max(old, version, key=lambda v: [int(n) for n in v.split(".")])

for (name, version, feature), least in sorted(wanted.items()):
    package = package_name(name, version, feature)
    bound = "" if version == "-" + least else f" (>= {least}-~~)"
    print(f" {package}{bound},")
