#!/usr/bin/python3
"""Make the tree of bundled crates from the output of `cargo vendor`.

    debian/bundle-crates.py VENDORED OUTPUT

Copies the crates that debian/bundled-crates lists out of VENDORED, the
folder `cargo vendor` wrote, to OUTPUT. From each copy's Cargo.toml it
takes the dependencies that no Linux system uses and the development
dependencies, since Cargo looks for all of them, and Debian has few. It
also leaves out the crates' tests, examples and prebuilt libraries.
"""

import json
import os
import re
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
LISTED = os.path.join(HERE, "bundled-crates")
LEFT_OUT = re.compile(
    r"(Cargo\.lock|Cargo\.toml\.orig|tests|benches|examples|assets|.*\.(a|lib|dll|so|dylib|o|obj|exe|wasm))$"
)

# Optional dependencies that rust-dos doesn't use and Cargo would still look
# for, since a feature that is on names them (`defmt?/alloc`).
UNUSED = {"smoltcp": {"defmt"}, "heapless": {"defmt"}}

# What Rust calls a Linux system of Debian's. The rest, such as the
# architecture, isn't known here.
TRUE = {"unix"}
FALSE = {"windows", "miri", "loom"}
VALUES = {
    "target_os": "linux",
    "target_family": "unix",
    "target_env": "gnu",
    "target_vendor": "unknown",
}


def parse(text):
    """A cfg() condition as nested lists: all(unix, x = "y") as
    ["all", "unix", ("x", "y")]."""
    tokens = re.findall(r'"[^"]*"|\w+|[(),=]', text)

    def term(at):
        name = tokens[at]
        after = tokens[at + 1] if at + 1 < len(tokens) else ""
        if after == "=":
            return (name, tokens[at + 2].strip('"')), at + 3
        if after != "(":
            return name, at + 1
        node, at = [name], at + 2
        while tokens[at] != ")":
            item, at = term(at)
            node.append(item)
            if tokens[at] == ",":
                at += 1
        return node, at + 1

    return term(0)[0]


def holds(node):
    """True or False, or None when it depends on the architecture."""
    if isinstance(node, str):
        return True if node in TRUE else False if node in FALSE else None
    if isinstance(node, tuple):
        if node[0] == "target_arch" and node[1].startswith("wasm"):
            return False
        known = VALUES.get(node[0])
        return None if known is None else known == node[1]
    parts = [holds(part) for part in node[1:]]
    if node[0] == "not":
        return None if parts[0] is None else not parts[0]
    decided = node[0] == "any"
    if decided in parts:
        return decided
    return None if None in parts else not decided


def wanted(header, unused):
    """Whether the table with this header stays in a Cargo.toml."""
    if header.startswith("dependencies.") and header.split(".")[1] in unused:
        return False
    if re.search(r"(^|\.)dev-dependencies(\.|$)", header):
        return False
    if re.match(r"(\[?)(test|bench|example)$", header):
        return False
    target = re.match(r"""target\.(?:'([^']*)'|"((?:[^"\\]|\\.)*)"|([\w-]+))""", header)
    if not target:
        return True
    spec = (target[1] or target[2] or target[3]).replace('\\"', '"')
    if spec.startswith("cfg("):
        return holds(parse(spec[4:-1])) is not False
    return "linux-gnu" in spec


def trim(path, unused):
    with open(path, encoding="utf-8") as file:
        lines = file.read().split("\n")
    kept, keep = [], True
    for line in lines:
        header = re.match(r"\[+(.*?)\]+\s*$", line)
        if header and not line.startswith(" "):
            keep = wanted(header[1], unused)
        if keep:
            kept.append(line)
    text = "\n".join(kept).rstrip("\n") + "\n"
    with open(path, "w", encoding="utf-8") as file:
        file.write(trim_features(text))


def trim_features(text):
    """Takes what no longer exists out of the lists in [features]."""
    dependency = re.compile(r"^\[(?:target\..*\.)?(?:build-)?dependencies\.([\w-]+)\]", re.M)
    names = set(dependency.findall(text))
    start = text.find("\n[features]\n")
    if start < 0:
        return text
    end = text.find("\n[", start + 2)
    end = len(text) if end < 0 else end
    features = text[start:end]
    names_and_features = names | set(re.findall(r'^"?([\w.+-]+)"? = \[', features, re.M))

    def exists(item):
        name = re.match(r"(?:dep:)?([^/?]+)", item)[1]
        return name in (names if re.search(r"dep:|/", item) else names_and_features)

    def clean(match):
        items = [item for item in re.findall(r'"([^"]*)"', match[2]) if exists(item)]
        return match[1] + "[" + ", ".join(f'"{item}"' for item in items) + "]"

    features = re.sub(r"^(\S+ = )\[([^\]]*)\]", clean, features, flags=re.M)
    return text[:start] + features + text[end:]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    vendored, output = sys.argv[1:]
    with open(LISTED, encoding="utf-8") as file:
        crates = [line.split("#")[0].split() for line in file]
    for name, version in (crate for crate in crates if crate):
        # `cargo vendor` adds the version to all but one of several.
        for folder in (f"{name}-{version}", name):
            source = os.path.join(vendored, folder)
            if os.path.isdir(source):
                break
        else:
            sys.exit(f"{name} isn't in {vendored}")
        with open(os.path.join(source, "Cargo.toml"), encoding="utf-8") as file:
            have = re.search(r'^version = "([^"]*)"', file.read(), re.M)[1]
        if have != version:
            sys.exit(f"{name}: {vendored} has {have}, not {version}")
        target = os.path.join(output, f"{name}-{version}")
        shutil.copytree(
            source,
            target,
            ignore=lambda _, names: [name for name in names if LEFT_OUT.match(name)],
        )
        trim(os.path.join(target, "Cargo.toml"), UNUSED.get(name, set()))
        # Cargo wants this file, but the checksums no longer hold.
        with open(os.path.join(target, ".cargo-checksum.json"), "w") as file:
            json.dump({"files": {}}, file)
        print(f"{name} {version}")


if __name__ == "__main__":
    main()
