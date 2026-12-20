"""Rank rust-dos build and temporary paths by observed logical bytes."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import stat
import subprocess
import sys
import time


def linked(info):
    # A Windows junction can report a directory mode even without following
    # symlinks. Skip all reparse points, including directory mount points.
    return stat.S_ISLNK(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


def absolute(path):
    # Normalizing link/../name first could hide a link from checked()
    # and measure a different directory.
    if ".." in path.parts:
        raise OSError(f"parent components are unsupported: {path}")
    return Path(os.path.abspath(path))


def checked(path):
    """Check every component, including links above an explicit root."""
    for part in (*reversed(path.parents), path):
        info = part.lstat()
        if linked(info):
            raise OSError(f"skipping link or reparse point {part}")
    return info


def children(path, prefix=""):
    path = absolute(path)
    if not stat.S_ISDIR(checked(path).st_mode):
        raise OSError(f"not a directory: {path}")
    with os.scandir(path) as entries:
        for entry in entries:
            if not entry.name.startswith(prefix):
                continue
            try:
                info = entry.stat(follow_symlinks=False)
            except OSError:
                # The caller retries and reports inaccessible paths.
                info = None
            if info is None or not linked(info):
                yield Path(entry.path), info


def temp_root():
    # tempfile.gettempdir() creates a file to test writability.
    for name in ("TMPDIR", "TEMP", "TMP"):
        if os.environ.get(name):
            path = absolute(Path(os.environ[name]))
            break
    else:
        if os.name != "posix":
            return None
        path = Path("/tmp")
    # Use the standard physical names on macOS, where /tmp and /var
    # are aliases. No user-supplied link is resolved.
    if sys.platform == "darwin" and path.parts[1:2] in (("tmp",), ("var",)):
        return Path("/private", *path.parts[1:])
    return path


def discover():
    target = os.environ.get("CARGO_TARGET_DIR")
    if target:
        yield Path(target), None
    for name in ("CARGO_SLOT_FAST", "CARGO_SLOT_SLOW"):
        for slot in os.environ.get(name, "").split():
            yield Path(slot), None

    try:
        temp = temp_root()
        if temp is not None:
            yield from children(temp, "rust-dos-")
    except OSError as error:
        print(error, file=sys.stderr)

    # Probe the workspace and standalone build roots directly. Do not
    # walk source, vendor, fixture or dependency trees to find targets.
    try:
        repo = Path(__file__).absolute().parents[4]
        checked(repo)
        result = subprocess.run(
            ["git", "--no-optional-locks", "worktree", "list", "--porcelain", "-z"],
            cwd=repo,
            stdout=subprocess.PIPE,
            check=True,
        )
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"Worktree discovery failed: {error}", file=sys.stderr)
        return
    for field in result.stdout.split(b"\0"):
        if field.startswith(b"worktree "):
            tree = Path(os.fsdecode(field[len(b"worktree "):]))
            for folder in ("", "libretro", "web"):
                yield tree / folder / "target", None


def measure(path, depth, info):
    """Count files in the root and up to depth subdirectories below it."""
    if stat.S_ISREG(info.st_mode):
        return info.st_size, info.st_mtime, 0
    total = newest = errors = 0
    stack = [(path, depth)]
    while stack:
        folder, left = stack.pop()
        try:
            with os.scandir(folder) as entries:
                for entry in entries:
                    try:
                        # Windows supplies size and time in the listing.
                        # On POSIX avoid a stat for skipped directories.
                        if os.name != "nt" and entry.is_dir(follow_symlinks=False):
                            if left:
                                stack.append((entry.path, left - 1))
                            continue
                        item = entry.stat(follow_symlinks=False)
                        if linked(item):
                            continue
                        if stat.S_ISDIR(item.st_mode):
                            if left:
                                stack.append((entry.path, left - 1))
                        elif stat.S_ISREG(item.st_mode):
                            total += item.st_size
                            newest = max(newest, item.st_mtime)
                    except OSError:
                        errors += 1
        except OSError:
            errors += 1
    return total, newest, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--root", type=Path, action="append",
                        help="measure this file or directory only (repeatable)")
    source.add_argument("--detail", type=Path,
                        help="rank immediate children of this directory only")
    parser.add_argument("--depth", type=int, default=4,
                        help="directory levels below each ranked path (default 4)")
    parser.add_argument("--jobs", type=int, default=4,
                        help="parallel paths (1 to 8, default 4)")
    args = parser.parse_args()
    if args.depth < 0 or not 1 <= args.jobs <= 8:
        parser.error("depth must be nonnegative and jobs must be between 1 and 8")

    if args.root:
        paths = ((path, None) for path in args.root)
    elif args.detail:
        paths = children(args.detail)
    else:
        paths = discover()
    try:
        return report(paths, args)
    except OSError as error:
        print(error, file=sys.stderr)
        return 1


def report(paths, args):
    rows = {}
    failed = False
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for path, info in paths:
            try:
                path = absolute(path)
                if path in rows:
                    continue
                info = info or checked(path)
            except OSError as error:
                if args.root or args.detail:
                    failed = True
                if args.root or args.detail or not isinstance(error, FileNotFoundError):
                    print(error, file=sys.stderr)
                continue
            if stat.S_ISREG(info.st_mode) or stat.S_ISDIR(info.st_mode):
                rows[path] = pool.submit(measure, path, args.depth, info)

    print(f"Report only. Depth {args.depth}. Links and reparse points excluded.")
    print("Logical byte counts are lower bounds. Reclaimable space may differ.")
    print("Rows can overlap. Age is for the newest observed file.")
    print(f"{'Bytes':>16}  {'Age (days)':>10}  {'Errors':>6}  Path")
    now = time.time()
    for path in sorted(rows, key=lambda p: (-rows[p].result()[0], p)):
        total, newest, errors = rows[path].result()
        if errors and (args.root or args.detail):
            failed = True
        age = f"{(now - newest) / 86400:.2f}" if newest else "-"
        print(f"{total:16,d}  {age:>10}  {errors:6}  {path}")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
