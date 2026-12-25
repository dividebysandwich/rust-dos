#!/usr/bin/env python3
"""Instruction counts of the benchmarks in benches/icount.rs, on a base
commit and on the working tree, and the change for each benchmark.

    python tools/icount.py [--base REF] [--jobs N] [--work DIR]
                           [--distro NAME] [--markdown FILE] [FILTER]
    python tools/icount.py program --until-ms MS [--top N] [--sdl3-lib DIR]
                           [--config FILE] [--fresh DIR]...
                           [--base REF] [--jobs N] [--work DIR]
                           [--distro NAME] -- RUST-DOS ARGUMENTS

The benchmarks run under Valgrind, so on Windows the script runs them in
WSL: it reads the base commit and the working tree's files with git on
Windows, then runs itself in WSL to build and count. On Linux it does it
all itself. docs/benchmarks.md says how to set up WSL once.

--base is the commit to compare with: by default the merge base of HEAD
and origin/main. The working tree is what is checked out now, with its
uncommitted changes and new files that git doesn't ignore. FILTER is a
gungraun wildcard pattern over FILE::GROUP::FUNCTION::ID, such as
"icount::cpu::*" or "*::interpreter".

Both trees are copied into the work folder (--work, or
RUST_DOS_ICOUNT_DIR, by default ~/cargo-targets/icount on the Linux
side), each with a target directory of its own, which later runs reuse.
A file is rewritten there only when its contents changed, so cargo
rebuilds what changed. The gungraun-runner each tree's Cargo.lock names
is installed into the work folder on first use.

The table gives each benchmark's instructions (Callgrind's Ir) on the
base and on the tree, and the change. The counts repeat exactly from run
to run, so any change is the code's. --markdown FILE appends the table
to FILE as Markdown (the Benchmarks workflow's summary).

`program` builds rust-dos itself from both trees instead, with the sdl
feature alone, and runs each under Callgrind from power-on to MS
emulated milliseconds of a deterministic run (PROGRAM_ARGS are added to
the arguments). Callgrind counts only inside the function that runs
the machine for an emulated millisecond (COUNTED_FN): the front end's
work per host frame follows the host's speed. It prints both totals and
the TOP functions whose own counts changed most. The arguments are
rust-dos's, with Linux paths.

The runs read no configuration file, unless --config names one: a
program that needs its own machine, drives or [autoexec] (a Windows game
on the built-in Windows) runs from one, whose paths are Linux paths.
--fresh DIR, on the Linux side and given as often as needed, is a folder
the script empties before each side's run, such as the folder of a
drive's -overlay: each build then starts from the same drives, as the
base's run would otherwise leave its writes for the tree's. It refuses a
folder near the root or a home, and one that holds the work folder or
the checkout (fresh_folders).

Exit codes: 0 done, 1 a build or a run failed, 2 a missing tool or a bad
argument. It needs Valgrind 3.22 or later (valgrind_bin).
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

SETUP_HINT = """Valgrind 3.22 or later, and Rust, in WSL (docs/benchmarks.md): on Ubuntu
24.04, `sudo apt install valgrind`; on 22.04, whose valgrind is 3.18,
unpack 24.04's package into WORK/valgrind as the docs show.
Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"""


def fail(message, code=2):
    print(f"icount: {message}", file=sys.stderr)
    sys.exit(code)


def git(repo, *args, binary=False):
    out = subprocess.run(
        ["git", "-C", str(repo), *args], check=True, capture_output=True
    ).stdout
    return out if binary else out.decode().strip()


def default_base(repo):
    try:
        return git(repo, "merge-base", "HEAD", "origin/main")
    except subprocess.CalledProcessError:
        fail("no merge base with origin/main: give --base")


def gather(repo, base, staging):
    """The base commit as a tar and the tree's file list, in `staging`.
    Returns the base's full hash."""
    try:
        sha = git(repo, "rev-parse", "--verify", f"{base}^{{commit}}")
    except subprocess.CalledProcessError:
        fail(f"{base} isn't a commit")
    with open(staging / "base.tar", "wb") as out:
        subprocess.run(["git", "-C", str(repo), "archive", sha], check=True, stdout=out)
    files = git(repo, "ls-files", "-z", "-co", "--exclude-standard", binary=True)
    (staging / "files").write_bytes(files)
    return sha


def to_wsl(path):
    """C:\\a\\b as /mnt/c/a/b, WSL's default mount."""
    path = os.path.abspath(path)
    m = re.match(r"^([A-Za-z]):[\\/](.*)$", path)
    if not m:
        fail(f"can't name {path} in WSL")
    return f"/mnt/{m.group(1).lower()}/" + m.group(2).replace("\\", "/")


def arg_to_wsl(arg):
    """A rust-dos argument as WSL sees it: a Windows path (D:\\games) as
    /mnt/d/games, and a WSL path under /mnt, /home or /root that Git Bash
    turned into one under its own folder (C:/Program Files/Git/mnt/d/games,
    C:/Program Files/Git/home/me/x) back into /mnt/d/games or /home/me/x.
    Anything else stays as it is."""
    m = re.match(r"^[A-Za-z]:[\\/].*?[\\/]Git[\\/]((?:mnt[\\/][a-z]|home|root)(?:[\\/].*)?)$",
                 arg)
    if m:
        return "/" + m.group(1).replace("\\", "/")
    if re.match(r"^[A-Za-z]:[\\/]", arg):
        return to_wsl(arg)
    return arg


def path_to_wsl(path):
    """A path that the script itself opens in WSL (--config, --fresh), as
    WSL sees it: arg_to_wsl's, with a relative path taken from the
    current folder first, as WSL can't read one with backslashes."""
    return arg_to_wsl(path if path.startswith("/") else os.path.abspath(path))


def sync(files, dst):
    """Makes `dst` hold exactly `files` (relative path -> source path),
    writing only those whose contents differ."""
    dst.mkdir(parents=True, exist_ok=True)
    wanted = set()
    written = 0
    for rel, src in files.items():
        wanted.add(rel)
        target = dst / rel
        data = src.read_bytes()
        if target.is_file() and target.read_bytes() == data:
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        written += 1
    for path in sorted(dst.rglob("*"), reverse=True):
        rel = path.relative_to(dst).as_posix()
        if path.is_file() and rel not in wanted:
            path.unlink()
        elif path.is_dir() and not any(path.iterdir()):
            path.rmdir()
    return written


def runner_version(tree):
    lock = (tree / "Cargo.lock").read_text()
    m = re.search(r'name = "gungraun-runner"\nversion = "([^"]+)"', lock)
    return m.group(1) if m else None


def has_icount(tree):
    manifest = (tree / "Cargo.toml").read_text()
    return re.search(r'\[\[bench\]\]\s*name = "icount"', manifest) is not None


def install_runner(work, version, env):
    root = work / "runners" / version
    exe = root / "bin" / "gungraun-runner"
    if not exe.exists():
        print(f"icount: installing gungraun-runner {version}", file=sys.stderr)
        subprocess.run(
            ["cargo", "install", "gungraun-runner", "--version", version, "--locked",
             "--root", str(root)],
            check=True, env=env,
        )
    return root / "bin"


def total_ir(summary):
    """Callgrind's Ir over the whole benchmark, from one JSON summary."""
    for profile in summary["profiles"]:
        if profile.get("tool") != "Callgrind":
            continue
        return int(profile["data"]["total"]["metrics"]["Ir"]["values"]["new"])
    raise ValueError("no Callgrind profile in the summary")


def bench_name(summary):
    # icount::GROUP::FUNCTION -> GROUP/FUNCTION
    name = "/".join(summary["module_path"].split("::")[1:])
    if summary.get("id"):
        name += "/" + summary["id"]
    return name


def count(tree, target, work, jobs, filt, env):
    """Runs the benchmarks in `tree`; their counts by name, or None when
    the tree has none."""
    if not has_icount(tree):
        return None
    version = runner_version(tree)
    if version is None:
        fail(f"{tree}/Cargo.lock has no gungraun-runner")
    env = dict(env)
    env["PATH"] = f"{install_runner(work, version, env)}:{env['PATH']}"
    env["CARGO_TARGET_DIR"] = str(target)
    cmd = ["cargo", "bench", "--locked", "--no-default-features", "--bench", "icount"]
    if jobs:
        cmd += ["-j", str(jobs)]
    cmd += ["--", "--output-format=json"]
    if filt:
        cmd.append(filt)
    print(f"icount: {' '.join(cmd)} in {tree}", file=sys.stderr)
    run = subprocess.run(cmd, cwd=tree, env=env, stdout=subprocess.PIPE, text=True)
    if run.returncode != 0:
        fail(f"the benchmarks failed in {tree}", 1)
    counts = {}
    for line in run.stdout.splitlines():
        line = line.strip()
        if line.startswith("{"):
            summary = json.loads(line)
            counts[bench_name(summary)] = total_ir(summary)
    # Callgrind starts counting at gungraun's wrapper functions, found by
    # their demangled names. A Valgrind that can't demangle Rust's v0
    # symbols (3.18, Ubuntu 22.04's) never starts, and counts nothing.
    if counts and not any(counts.values()):
        fail("every count is 0: this Valgrind can't read Rust's symbol names; "
             "use Valgrind 3.22 or later (docs/benchmarks.md)", 1)
    return counts


def change(base, head):
    if base is None or head is None:
        return ""
    diff = head - base
    pct = f" ({diff / base:+.3%})" if base else ""
    return f"{diff:+,}{pct}"


def table(base_sha, base, head, markdown):
    names = sorted(set(head or {}) | set(base or {}))
    rows = [
        (n, f"{base[n]:,}" if base and n in base else "",
         f"{head[n]:,}" if head and n in head else "",
         change((base or {}).get(n), (head or {}).get(n)))
        for n in names
    ]
    header = ("Benchmark", f"Base {base_sha[:9]}", "This tree", "Change")
    if markdown:
        lines = ["| " + " | ".join(header) + " |", "|---|---:|---:|---:|"]
        lines += ["| " + " | ".join(r) + " |" for r in rows]
    else:
        widths = [max(len(r[i]) for r in [header, *rows]) for i in range(4)]
        lines = ["  ".join(c.ljust(w) if i == 0 else c.rjust(w)
                           for i, (c, w) in enumerate(zip(r, widths)))
                 for r in [header, *rows]]
    if base is None:
        lines += ["", "The base has no instruction-count benchmarks."]
    return "\n".join(lines)


def tools_env():
    env = dict(os.environ)
    cargo_bin = Path.home() / ".cargo" / "bin"
    if cargo_bin.is_dir():
        env["PATH"] = f"{cargo_bin}:{env['PATH']}"
    if not shutil.which("cargo", path=env["PATH"]):
        fail("cargo isn't installed\n" + SETUP_HINT)
    return env


def work_dir(args):
    return Path(args.work or os.environ.get("RUST_DOS_ICOUNT_DIR")
                or Path.home() / "cargo-targets" / "icount")


def valgrind_bin(work):
    """The Valgrind to run: GUNGRAUN_VALGRIND_BIN, else WORK/valgrind/vg.sh
    (docs/benchmarks.md), else the one on PATH. It has to be 3.22 or
    later: older ones (3.18, Ubuntu 22.04's) can't demangle Rust's v0
    symbol names, so gungraun's toggle never starts the count."""
    unpacked = work / "valgrind" / "vg.sh"
    found = (os.environ.get("GUNGRAUN_VALGRIND_BIN")
             or (str(unpacked) if unpacked.exists() else None)
             or shutil.which("valgrind"))
    if not found:
        fail("valgrind isn't installed\n" + SETUP_HINT)
    out = subprocess.run([found, "--version"], capture_output=True, text=True).stdout
    m = re.search(r"valgrind-(\d+)\.(\d+)", out)
    if not m or (int(m.group(1)), int(m.group(2))) < (3, 22):
        fail(f"{found} is {out.strip() or 'not Valgrind'}; it has to be 3.22 or later\n"
             + SETUP_HINT)
    return found


def prepare_trees(args):
    """Copies the base and the tree into the work folder; returns it."""
    work = work_dir(args)
    work.mkdir(parents=True, exist_ok=True)
    repo, staging = Path(args.repo), Path(args.staging)
    names = [n for n in (staging / "files").read_bytes().decode().split("\0") if n]
    files = {n: repo / n for n in names if (repo / n).is_file()}
    print(f"icount: {sync(files, work / 'head')} files changed in the tree's copy",
          file=sys.stderr)
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        with tarfile.open(staging / "base.tar") as tar:
            tar.extractall(tmp, filter="data")
        tmp = Path(tmp)
        base_files = {p.relative_to(tmp).as_posix(): p for p in tmp.rglob("*") if p.is_file()}
        print(f"icount: {sync(base_files, work / 'base')} files changed in the base's copy",
              file=sys.stderr)
    return work


def inner_benches(args):
    env = tools_env()
    env["GUNGRAUN_VALGRIND_BIN"] = valgrind_bin(work_dir(args))
    work = prepare_trees(args)
    base = count(work / "base", work / "base-target", work, args.jobs, args.filter, env)
    head = count(work / "head", work / "head-target", work, args.jobs, args.filter, env)
    if head is None:
        fail("this tree has no instruction-count benchmarks (benches/icount.rs)")
    # The base may lack a benchmark that the tree adds, but a tree that
    # ran none has nothing to compare: say so instead of an empty table.
    if not head:
        fail("no benchmark ran in this tree"
             + (f": FILTER {args.filter} matches none" if args.filter else ""), 1)
    print(table(args.base_sha, base, head, markdown=False))
    if args.markdown:
        with open(args.markdown, "a") as out:
            out.write(table(args.base_sha, base, head, markdown=True) + "\n")


# What `program` adds to the rust-dos command line: no configuration file
# (unless --config names one, which takes --no-config's place), no window
# or sound, emulated time alone, the debug server on a free port
# to stop the run, and no run lock (the WSL side has none).
PROGRAM_ARGS = ["--no-config", "--hidden", "--audio-output", "null", "--deterministic",
                "--debug-server", "127.0.0.1:0", "--no-run-lock"]

# Callgrind counts only inside the function that runs the machine for an
# emulated millisecond, called the same number of times in every run.
# What the front end does per host frame (drawing, presenting, pumping
# the sound, the debug server) follows the host's speed, so counting it
# would make two runs of one build differ.
COUNTED_FN = "<rust_dos::deterministic::Deterministic>::step"
COUNTED = ["--collect-atstart=no", f"--toggle-collect={COUNTED_FN}"]


def program_features(tree):
    """The features the program is counted with: its window, and the
    Gravis patches, as in the builds people play, for the games that play
    them. A tree from before they were a feature always has them."""
    manifest = (tree / "Cargo.toml").read_text(encoding="utf-8")
    patches = re.search(r"^gravis-patches\s*=", manifest, re.MULTILINE)
    return "sdl,gravis-patches" if patches else "sdl"


def build_program(tree, target, jobs, env):
    cmd = ["cargo", "build", "--release", "--locked", "--no-default-features",
           "--features", program_features(tree), "--bin", "rust-dos"]
    if jobs:
        cmd += ["-j", str(jobs)]
    env = dict(env, CARGO_TARGET_DIR=str(target))
    print(f"icount: {' '.join(cmd)} in {tree}", file=sys.stderr)
    if subprocess.run(cmd, cwd=tree, env=env).returncode != 0:
        fail(f"the build failed in {tree}", 1)
    return target / "release" / "rust-dos"


def api(address, method, path, body=None, timeout=3600):
    import http.client
    host, port = address.rsplit(":", 1)
    conn = http.client.HTTPConnection(host, int(port), timeout=timeout)
    data = json.dumps(body).encode() if body is not None else None
    conn.request(method, path, body=data, headers={"Content-Type": "application/json"})
    reply = conn.getresponse().read()
    conn.close()
    return json.loads(reply) if reply else {}


def run_program(valgrind, exe, until_ms, rust_dos_args, out_file, env, config=None):
    """Runs `exe` under Callgrind to `until_ms` of emulated time, then
    quits it, with the configuration file `config` if given. Callgrind
    writes `out_file` as the program exits."""
    import threading
    added = PROGRAM_ARGS if config is None else [
        "--config", config, *(a for a in PROGRAM_ARGS if a != "--no-config")]
    cmd = [valgrind, "--tool=callgrind", f"--callgrind-out-file={out_file}",
           *COUNTED, str(exe), *added, *rust_dos_args]
    print(f"icount: {' '.join(cmd)}", file=sys.stderr)
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, text=True)
    found = threading.Event()
    address = []

    def read():
        for line in proc.stdout:
            m = re.search(r"Debug server listening on http://([0-9.]+:[0-9]+)/", line)
            if m and not address:
                address.append(m.group(1))
                found.set()
        found.set()

    threading.Thread(target=read, daemon=True).start()
    try:
        found.wait(1800)
        if not address:
            fail("rust-dos ended or stalled before its debug server started", 1)
        reply = api(address[0], "POST", "/api/control/resume", {"until_ms": until_ms})
        if "op" not in reply:
            fail(f"rust-dos didn't resume: {json.dumps(reply)[:300]}", 1)
        # Under Callgrind a run takes minutes; the server ends each wait
        # after ten at most, with "timed out waiting for the stop", so wait
        # again while the machine still runs (for up to three hours).
        for _ in range(18):
            stop = api(address[0], "GET",
                       f"/api/control/wait?op={reply['op']}&timeout_ms=600000")
            if not str(stop.get("error", "")).startswith("timed out"):
                break
        if stop.get("reason") != "time":
            print(f"icount: the run stopped early: {json.dumps(stop)[:300]}", file=sys.stderr)
        try:
            api(address[0], "POST", "/api/control/quit", {})
        except OSError:
            pass
        if proc.wait(1800) not in (0, 4):
            print(f"icount: rust-dos exited with {proc.returncode}", file=sys.stderr)
        if stop.get("reason") != "time":
            fail("the run didn't reach --until-ms", 1)
    finally:
        # A failure above, or a quit that didn't end it, leaves no
        # Valgrind running.
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def callgrind_costs(path):
    """The total Ir and each function's own Ir, from a Callgrind output
    file with the default `events: Ir`."""
    names, own, total, fn = {}, {}, None, None
    skip_next = False
    with open(path, errors="replace") as f:
        for line in f:
            if skip_next:
                skip_next = False
                continue
            if line.startswith("fn="):
                m = re.match(r"fn=\((\d+)\)(?: (.*))?", line.rstrip("\n"))
                if m:
                    if m.group(2) is not None:
                        names[m.group(1)] = m.group(2)
                    fn = names.get(m.group(1), m.group(1))
                else:
                    fn = line[3:].rstrip("\n")
            elif line.startswith(("cfn=", "cfi=", "cfl=", "cob=")):
                m = re.match(r"cfn=\((\d+)\) (.*)", line.rstrip("\n"))
                if m:
                    names[m.group(1)] = m.group(2)
            elif line.startswith("calls="):
                # The line after it is the call's inclusive cost.
                skip_next = True
            elif line.startswith(("summary:", "totals:")):
                total = int(line.split()[1])
            elif fn is not None and line[:1] in "0123456789+-*":
                parts = line.split()
                if len(parts) >= 2:
                    own[fn] = own.get(fn, 0) + int(parts[1])
    if total is None:
        total = sum(own.values())
    return total, own


def program_report(base_sha, base, head, top):
    (base_total, base_own), (head_total, head_own) = base, head
    lines = [f"Total Ir: base {base_sha[:9]} {base_total:,}, this tree {head_total:,}, "
             f"change {change(base_total, head_total)}"]
    deltas = []
    for name in set(base_own) | set(head_own):
        d = head_own.get(name, 0) - base_own.get(name, 0)
        if d:
            deltas.append((abs(d), d, name))
    deltas.sort(reverse=True)
    if not deltas:
        lines.append("No function's own count changed.")
        return "\n".join(lines)
    added = sum(d for _, d, _ in deltas if d > 0)
    removed = -sum(d for _, d, _ in deltas if d < 0)
    lines.append(f"Functions with more: {added:+,} in all; with fewer: {-removed:+,} in all.")
    lines.append(f"The {min(top, len(deltas))} largest changes of a function's own Ir:")
    for _, d, name in deltas[:top]:
        lines.append(f"  {d:+15,}  {base_own.get(name, 0):>15,} -> "
                     f"{head_own.get(name, 0):>15,}  {name}")
    return "\n".join(lines)


def fresh_folders(args, work):
    """The --fresh folders, resolved. One is refused when emptying it
    could take more than a run's writes: a folder fewer than three levels
    below the root, or below a Windows drive's root in /mnt (so neither
    /home/NAME nor /mnt/c/Users/NAME, which are homes), and one that holds
    the home folder, the work folder, the checkout or the current folder.
    The depth is checked on the path as given and as resolved, so that a
    link to a shallower folder (or a deeper name for a shallow one, as
    macOS gives /home) can't pass either way."""
    kept = [Path.home(), work, Path.cwd()] + ([Path(args.repo)] if args.repo else [])
    folders = []
    for given in args.fresh or []:
        folder = Path(given).resolve()
        for path in (Path(os.path.abspath(given)), folder):
            parts = path.parts
            on_drive = len(parts) > 2 and parts[1] == "mnt" and len(parts[2]) == 1
            if len(parts) < (6 if on_drive else 4):
                fail(f"--fresh {given} is too near the root to empty")
        for keep in kept:
            if keep.resolve().is_relative_to(folder):
                fail(f"--fresh {given} holds {keep}, which emptying it would delete")
        folders.append(folder)
    return folders


def empty_folders(folders):
    """Removes each folder with all it holds and makes it again, empty."""
    for folder in folders:
        if folder.exists():
            try:
                shutil.rmtree(folder)
            except OSError as e:
                fail(f"can't empty --fresh {folder}: {e}", 1)
        folder.mkdir(parents=True)


def inner_program(args):
    env = tools_env()
    valgrind = valgrind_bin(work_dir(args))
    # Checked before the builds, which take minutes.
    if args.config and not Path(args.config).is_file():
        fail(f"--config {args.config} isn't a file")
    fresh = fresh_folders(args, work_dir(args))
    work = prepare_trees(args)
    lib = args.sdl3_lib or os.environ.get("SDL3_LIB_DIR") or str(Path.home() / "sdl3" / "lib")
    for var in ("LIBRARY_PATH", "LD_LIBRARY_PATH"):
        env[var] = f"{lib}:{env[var]}" if env.get(var) else lib
    run_env = dict(env, SDL_VIDEO_DRIVER="dummy")
    results = {}
    for side in ("base", "head"):
        exe = build_program(work / side, work / f"{side}-target", args.jobs, env)
        out = work / f"{side}.callgrind.out"
        empty_folders(fresh)
        run_program(valgrind, exe, args.until_ms, args.rust_dos_args, out, run_env, args.config)
        results[side] = callgrind_costs(out)
        if not results[side][0]:
            fail(f"the {side}'s run counted nothing: its rust-dos has no function "
                 f"{COUNTED_FN} (renamed, or inlined)", 1)
    print(program_report(args.base_sha, results["base"], results["head"], args.top))


def main():
    argv = sys.argv[1:]
    rust_dos_args = []
    if "--" in argv:
        i = argv.index("--")
        argv, rust_dos_args = argv[:i], argv[i + 1:]
    program = bool(argv) and argv[0] == "program"
    if program:
        argv = argv[1:]
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    if not program:
        p.add_argument("filter", nargs="?", metavar="FILTER")
    p.add_argument("--base", help="the commit to compare with")
    p.add_argument("--jobs", "-j", type=int, help="cargo's -j")
    p.add_argument("--work", help="the work folder, on the Linux side")
    p.add_argument("--distro", help="the WSL distribution (default: WSL's own)")
    if program:
        p.add_argument("--until-ms", type=int, required=True,
                       help="the emulated milliseconds to run for")
        p.add_argument("--top", type=int, default=20, help="the functions to list")
        p.add_argument("--sdl3-lib", help="the folder with libSDL3.so, on the Linux side")
        p.add_argument("--config", help="the rust-dos configuration file to run with")
        p.add_argument("--fresh", action="append", metavar="DIR",
                       help="a folder on the Linux side to empty before each run")
    else:
        p.add_argument("--markdown", help="append the table to this file as Markdown")
    # Set by the Windows side when it runs this script in WSL.
    p.add_argument("--inner", action="store_true", help=argparse.SUPPRESS)
    p.add_argument("--repo", help=argparse.SUPPRESS)
    p.add_argument("--staging", help=argparse.SUPPRESS)
    p.add_argument("--base-sha", help=argparse.SUPPRESS)
    args = p.parse_args(argv)
    args.rust_dos_args = rust_dos_args
    if program and not rust_dos_args:
        p.error("program needs the rust-dos arguments after --")

    if args.inner:
        (inner_program if program else inner_benches)(args)
        return
    repo = Path(git(Path.cwd(), "rev-parse", "--show-toplevel"))
    base = args.base or default_base(repo)
    with tempfile.TemporaryDirectory(prefix="icount-") as staging:
        staging = Path(staging)
        sha = gather(repo, base, staging)
        windows = os.name == "nt"
        rest = ["program"] if program else []
        for flag in ("jobs", "work", "markdown", "until_ms", "top", "sdl3_lib", "config"):
            value = getattr(args, flag, None)
            if value is not None:
                if flag == "markdown" and windows:
                    value = to_wsl(value)
                if flag == "config":
                    value = path_to_wsl(value) if windows else os.path.abspath(value)
                rest += [f"--{flag.replace('_', '-')}", str(value)]
        for folder in getattr(args, "fresh", None) or []:
            rest += ["--fresh", path_to_wsl(folder) if windows else os.path.abspath(folder)]
        if not program and args.filter:
            rest.append(args.filter)
        if windows:
            wsl = ["wsl.exe"] + (["-d", args.distro] if args.distro else [])
            # --exec: no shell between, so the arguments arrive as given.
            cmd = wsl + ["--exec", "python3", to_wsl(__file__), *rest, "--inner",
                         "--repo", to_wsl(repo), "--staging", to_wsl(staging),
                         "--base-sha", sha]
        else:
            cmd = [sys.executable, __file__, *rest, "--inner", "--repo", str(repo),
                   "--staging", str(staging), "--base-sha", sha]
        if rust_dos_args:
            cmd += ["--", *(map(arg_to_wsl, rust_dos_args) if windows else rust_dos_args)]
        sys.exit(subprocess.run(cmd).returncode)


if __name__ == "__main__":
    main()
