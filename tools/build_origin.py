#!/usr/bin/env python3
"""Check which worktree a build came from, from cargo's saved -v output.

    python -I tools/build_origin.py --worktree DIR --target-dir DIR \\
        --part rust_dos:src/lib.rs --part rust_dos:src/main.rs LOG...

It makes the two checks of AGENTS.md ("Several agents on one machine"),
and only reads the logs and the worktree's manifests. The result is the
last log's. The logs before it are those of the commands before it, in
order, from the first one after the touch. Give each command a log of its
own. A part is a crate's name and its source file, with :test after it if
it's built as a test, such as rust_dos:src/lib.rs:test. Name every part
that the result rests on. It needs Python 3.11.

Exit codes: 0 both checks pass, 1 a check failed or something is unclear,
2 an argument, a log or a manifest can't be read.
"""

import argparse
import dataclasses
import pathlib
import posixpath
import re
import sys
import tomllib

LIMITS = """\
A pass means only that the logs meet both checks for the named parts. It
can't show:
  - that every file was touched, or that git status ran before the build
  - that the logs are complete and in order, or of this target directory's
    only commands since the touch (another checkout may have used it)
  - which files rustc or a build script read: a crate can have the right
    lines here and another checkout's files in it (#818)
  - which worktree made a library, when two give it the same path
  - that each part was named, that the options are right, that cargo
    exited with 0, or that a program on disk is the one in the log
  - builds of libretro/ or web/, which aren't in the root's workspace
"""
STATES = ("Compiling", "Checking", "Fresh", "Dirty")
STATUS = re.compile(r"\s*([A-Z][\w-]*) (\S+) v\d\S*(?: \((.*?)\))?(?:: .*)?")
# A status line with other text before it, which STATUS doesn't match.
HIDDEN = re.compile(rf"(?:{'|'.join(STATES)}) \S+ v\d")
FINISHED = re.compile(r"\s*Finished .* target\(s\) in .*")
# Up to the next double quote, the backslashes just before it, and it.
QUOTED = re.compile(r'((?:[^"\\]|\\+(?=[^"\\]))*)(\\*)("?)')
LIBRARY = re.compile(r"(?:lib)?((\w+)-[0-9a-f]+)\.\w+")
ESCAPES = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\].*?(?:\x1b\\|\x07)")


class Unclear(Exception):
    """A line that can't be read for certain."""


@dataclasses.dataclass(eq=False)
class Command:
    """A rustc command for a part of the workspace."""

    where: str
    package: str
    part: tuple
    unit: pathlib.PurePath | None
    externs: list
    options: str


def path_dependencies(manifest):
    """The folders that a manifest's path dependencies name, in its
    dependency tables and those of its targets."""
    tables = [manifest]
    tables += [t for t in manifest.get("target", {}).values() if isinstance(t, dict)]
    folders = []
    for table in tables:
        for kind in ("dependencies", "build-dependencies", "dev-dependencies"):
            for spec in table.get(kind, {}).values():
                if isinstance(spec, dict) and "path" in spec:
                    folders.append(spec["path"])
    return folders


def read_packages(worktree):
    """The workspace's packages: {name: (folder, library's crate name)}."""

    def load(folder):
        with open(folder / "Cargo.toml", "rb") as file:
            return tomllib.load(file)

    root = load(worktree)
    # Cargo's exclude takes paths, and a folder in or under one isn't a
    # member: the copies of crates in vendor/ are kept out this way
    # (vendor/README.md).
    excluded = [worktree / path for path in root["workspace"].get("exclude", [])]
    manifests = {"": root}
    for pattern in root["workspace"]["members"]:
        folders = [path for path in worktree.glob(pattern) if path.is_dir()]
        if not folders:
            raise ValueError(f"no folder matches the member {pattern}")
        for folder in folders:
            if any(folder == out or out in folder.parents for out in excluded):
                continue
            manifests[folder.relative_to(worktree).as_posix()] = load(folder)
    # A path dependency outside the workspace, such as a copy of a crate in
    # vendor/, is built from the worktree as a member is, whether the root,
    # another member or another such copy names it.
    waiting = list(manifests)
    while waiting:
        folder = waiting.pop()
        for path in path_dependencies(manifests[folder]):
            key = posixpath.normpath(posixpath.join(folder, path))
            key = "" if key == "." else key
            if key not in manifests:
                manifests[key] = load(worktree / key)
                waiting.append(key)
    packages = {}
    for folder, manifest in manifests.items():
        name = manifest["package"]["name"]
        if name in packages:
            raise ValueError(f"two packages are named {name}")
        library = manifest.get("lib", {}).get("name", name.replace("-", "_"))
        packages[name] = (folder, library)
    return packages


def split(text):
    """The arguments cargo printed. It quotes them for a Unix shell (in Git
    Bash too) or for Windows, where a backslash outside quotes is itself."""
    words, word, at = [], None, 0
    while at < len(text):
        char = text[at]
        if char == " ":
            if word is not None:
                words.append(word)
            word = None
        elif char == "'":
            end = text.find("'", at + 1)
            if end < 0:
                raise Unclear("a quote isn't closed")
            word = (word or "") + text[at + 1 : end]
            at = end
        elif char == '"':
            word = word or ""
            while True:
                found = QUOTED.match(text, at + 1)
                at = found.end() - 1
                if not found[3]:
                    raise Unclear("a quote isn't closed")
                # Backslashes before a quote count in pairs, and an odd
                # one makes the quote part of the argument.
                word += found[1] + "\\" * (len(found[2]) // 2)
                if len(found[2]) % 2 == 0:
                    break
                word += '"'
        else:
            if char == "\\" and text[at + 1 : at + 2] in ("'", "!"):
                at += 1
                char = text[at]
            word = (word or "") + char
        at += 1
    if word is not None:
        words.append(word)
    return words


class Checker:
    def __init__(self, packages, worktree, target):
        windows = re.match(r"[A-Za-z]:[\\/]|\\\\", worktree)
        self.path = pathlib.PureWindowsPath if windows else pathlib.PurePosixPath
        self.worktree, self.target = self.path(worktree), self.path(target)
        for path in (self.worktree, self.target):
            if not path.is_absolute() or ".." in path.parts:
                raise ValueError(f"not a full path: {path}")
        self.packages = packages
        self.libraries = {library for _, library in packages.values()}
        # Each library's command, by its full path without the lib before
        # its name and its extension. Two folders, such as two profiles',
        # can have libraries with one file name.
        self.units = {}
        self.first, self.reached = True, []
        self.problems = []
        # Problems that count only if the log is the last one.
        self.last = []

    def in_target(self, path):
        path = self.path(path)
        return self.target in path.parents and ".." not in path.parts

    def command(self, text, where):
        """The rustc command in a Running line, or None if it isn't one of
        the workspace's. Doc tests' rustdoc isn't rustc, but also has
        --crate-name and --test."""
        program, found, rest = text.partition(" --crate-name ")
        if not found or re.search(r"rustdoc(?:\.exe)?['\"]?(?: |$)", program):
            return None
        words = split(rest)
        if not words or "--crate-name" in words:
            raise Unclear("not one crate name")

        def values(option):
            return [after for word, after in zip(words, words[1:]) if word == option]

        name = words[0]
        sources = [word for word in words[1:] if re.fullmatch(r"[^-=][^=]*\.rs", word)]
        if len(sources) != 1:
            raise Unclear("not one source file")
        if self.path(sources[0]).is_absolute():
            if name in self.libraries:
                raise Unclear("a workspace crate's source isn't relative")
            return None
        source = self.path(sources[0]).as_posix()
        package = max(
            (found for found, (folder, _) in self.packages.items()
             if not folder or source.startswith(folder + "/")),
            key=lambda found: len(self.packages[found][0]),
        )
        folders = values("--out-dir")
        if len(folders) != 1 or not self.in_target(folders[0]):
            raise Unclear("not one --out-dir in the target directory")
        codegen = [value.partition("=")[::2] for value in values("-C")]
        files = [value for key, value in codegen if key == "extra-filename"]
        if len(files) > 1:
            raise Unclear("more than one extra-filename")
        externs = [unit for value in values("--extern") if (unit := self.extern(value))]
        options = [word for word in words if word.startswith("--emit")]
        options += [f"{key}={value}" for key, value in codegen if key == "opt-level"]
        unit = self.path(folders[0]) / (name + files[0]) if files else None
        return Command(where, package, (name, source, "--test" in words), unit, externs,
                       " ".join(options))

    def extern(self, value):
        """The workspace library that an --extern names, or None."""
        alias, found, path = value.partition("=")
        alias = alias.rpartition(":")[2]
        file = LIBRARY.fullmatch(self.path(path).name) if found else None
        stem = self.path(path).stem.removeprefix("lib")
        if alias not in self.libraries and stem not in self.libraries:
            if not file or file[2] not in self.libraries:
                return None
        if not file or file[2] not in self.libraries or not self.in_target(path):
            raise Unclear(f"can't tell which library this is: {value}")
        return self.path(path).parent / file[1]

    def status(self, state, name, folder):
        """Check a line about a package. Say if it's one of the workspace's."""
        if name not in self.packages:
            if state in STATES and folder and "://" not in folder:
                raise Unclear("a local package that isn't in the workspace")
            return False
        if state not in STATES:
            raise Unclear("an unknown line about a workspace package")
        if not folder or self.path(folder) != self.worktree / self.packages[name][0]:
            raise Unclear("not the package's folder in this worktree")
        return True

    def read(self, label, text):
        """Check a log. The libraries it can use are its own and those of
        the logs before it."""
        lines = ESCAPES.sub("", text).replace("\r", "\n").split("\n")
        made, fresh, commands, finished = {}, {}, [], 0
        for number, line in enumerate(lines, 1):
            where = f"{label}:{number}"
            try:
                status = STATUS.fullmatch(line)
                word = line.split(maxsplit=1)[0] if line.strip() else ""
                if re.match(r"\s*Running `", line):
                    if not line.rstrip().endswith("`"):
                        raise Unclear("a command is cut off")
                    if command := self.command(line.strip()[9:-1], where):
                        commands.append(command)
                        if finished:
                            raise Unclear("a command after Finished")
                elif status and self.status(*status.groups()):
                    state, name, _ = status.groups()
                    if state == "Dirty":
                        print(f"{where}: {line.strip()}")
                    elif name in made or name in fresh or finished:
                        raise Unclear("a second line about a package, or one after Finished")
                    else:
                        (fresh if state == "Fresh" else made)[name] = where
                elif not status and (word in STATES or HIDDEN.search(line)):
                    raise Unclear("a line about a package that can't be read")
                elif FINISHED.fullmatch(line):
                    finished += 1
                elif re.match(r"error(\[|:)", line):
                    raise Unclear("an error")
            except Unclear as problem:
                self.problems.append(f"{where}: {problem}: {line.strip()[:300]}")
        if finished != 1:
            self.problems.append(f"{label}: {finished} Finished lines, not one")
        self.link(label, made, fresh, commands)

    def link(self, label, made, fresh, commands):
        """Check that a log's packages and libraries have their commands."""
        self.last = []
        if not commands:
            (self.problems if self.first else self.last).append(
                f"{label}: no rustc command of the workspace (was -v used?)")
        for command in commands:
            if command.package not in made:
                self.problems.append(
                    f"{command.where}: no Compiling or Checking line for {command.package}")
        for name in made.keys() - {command.package for command in commands}:
            self.problems.append(f"{made[name]}: no rustc command for {name} (was -v used?)")
        units = [command.unit for command in commands if command.unit]
        for unit in {unit for unit in units if units.count(unit) > 1}:
            self.problems.append(f"{label}: two commands for {unit}")
        self.units |= {command.unit: command for command in commands if command.unit}
        # What the log's commands use, also through libraries made before.
        self.reached = list(commands)
        for command in self.reached:
            for unit in command.externs:
                if unit not in self.units:
                    self.problems.append(f"{command.where}: no command for {unit}")
                elif self.units[unit] not in self.reached:
                    self.reached.append(self.units[unit])
        used = {command.package for command in self.reached}
        for name, where in fresh.items():
            if self.first:
                self.problems.append(f"{where}: {name} is Fresh in the first log")
            elif name not in used:
                self.last.append(f"{where}: nothing shows which {name} is Fresh")
        self.first = False

    def part(self, wanted):
        """Check that the last log made or used the part, and only one."""
        shown = ":".join((wanted[0], wanted[1], *["test"] * wanted[2]))
        found = [command for command in self.reached if command.part == wanted]
        for command in found:
            file = command.unit or "no file name"
            print(f"{shown}: {command.where}, {file}, {command.options}")
        if len(found) != 1:
            self.problems.append(
                f"{shown}: {len(found)} commands in or used by the last log, not one")


def part(text):
    name, _, rest = text.partition(":")
    source, colon, test = rest.partition(":")
    good = re.fullmatch(r"\w+", name) and re.fullmatch(r"(?:[\w-]+/)*[\w-]+\.rs", source)
    if not good or (colon and test != "test"):
        raise argparse.ArgumentTypeError(f"not NAME:SOURCE or NAME:SOURCE:test: {text}")
    return name, source, bool(colon)


def main(arguments=None):
    parser = argparse.ArgumentParser(
        description=__doc__, epilog=LIMITS, formatter_class=argparse.RawDescriptionHelpFormatter,
        allow_abbrev=False)
    parser.add_argument("--worktree", required=True, help="its full path, as cargo prints it")
    parser.add_argument("--target-dir", required=True, help="the builds' full target directory")
    parser.add_argument("--part", required=True, action="append", type=part)
    parser.add_argument("logs", nargs="+", metavar="LOG")
    args = parser.parse_args(arguments)
    try:
        packages = read_packages(pathlib.Path(args.worktree))
        checker = Checker(packages, args.worktree, args.target_dir)
        texts = [pathlib.Path(log).read_text("utf-8-sig") for log in args.logs]
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"can't check: {type(error).__name__}: {error}", file=sys.stderr)
        return 2
    for label, text in zip(args.logs, texts):
        checker.read(label, text)
    for wanted in args.part:
        checker.part(wanted)
    problems = checker.problems + checker.last
    for problem in problems:
        print(f"FAIL {problem}")
    if problems:
        return 1
    print("PASS: only AGENTS.md's two log checks, for the parts above. --help lists what"
          " this can't show.")
    return 0


if __name__ == "__main__":
    # A log can have characters that a Windows console or pipe can't take.
    sys.stdout.reconfigure(errors="backslashreplace")
    sys.exit(main())
