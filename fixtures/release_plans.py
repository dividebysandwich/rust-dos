#!/usr/bin/env python3
"""Play the release plans on two builds and compare what they show.

    python fixtures/release_plans.py --old EXE --old-fixtures DIR --new EXE
                                     --args FILE --work DIR
                                     [--jobs N] [--core | --only PLAN...]

The plans are the ones in release-plans.json, beside this script, with the
setup, the host's time and what each covers. EXE is an emulator: --old is
the last release, --new the build to be released. Each build plays the
plans of its own version, since a plan can wait for the exact picture that
its version draws. DIR of --old-fixtures is the `fixtures` folder of the old
build's version, such as in a worktree of its tag:

    git worktree add ../last-release v1.11.0

FILE is JSON with the paths on this computer that each plan's --arg
options need (run.py), and isn't committed:

    {"nhl-2000/opening": {"installed": "D:/...", "disc": "D:/..."}}

DIR of --work is a new folder outside the checkout. Each plan gets a folder
in it, named by plan and setup with "-" for "/", with the runs `old` and
`new`, which compare.py reads. They keep the pictures, the answers and the
logs, without the copies of drives. --jobs is how many plans play at once
(1 by default). --core plays just the plans that the list marks so, which
take about 20 minutes for one build, and --only just the ones it names.

Each plan ends as one of these, on the screen and in DIR/report.html:

    FAILED  the new run doesn't end, its pictures are all of one color, one
            of them is where the old one isn't, it is silent up to a stop
            where the old one has sound since the stop before, or its stops
            aren't the old ones though the plan is the same; or something
            went wrong here
    LOOK    the pictures or the stops differ, the old run doesn't end or has
            the one color, or there is nothing to compare with: the page has
            the pictures, for somebody to look at
    ok      no picture differs

The page also says which plans don't check the sound: their setups don't
save it (audio_peak, in run.py). It is written after each plan, so a check
that is stopped leaves what it found by then.

"compare": false in the list is for a plan whose pictures aren't the same
from run to run, as where the host's graphics card draws at its own pace.
Only the new build plays it, and it is a LOOK unless it fails.

Exit codes: 0 when no plan failed, 1 when one did, 20 when the arguments
or the files don't fit. It needs what run.py needs, Python 3.11 and xxhash.
"""

import argparse
import concurrent.futures
import html
import json
import os
import pathlib
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
RUNNER = HERE / "run.py"
sys.path.insert(0, str(HERE))
import compare  # noqa: E402
from run import hash_file  # noqa: E402


class Refused(Exception):
    """The arguments or the files don't fit (exit code 20)."""


def need(ok, why):
    if not ok:
        raise Refused(why)


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Refused(f"{path}: {error}") from None


def folder_name(entry):
    return f"{entry['plan']}-{entry['setup']}".replace("/", "-")


def plan_file(fixtures, entry):
    return fixtures / f"{entry['plan']}.plan.json"


def clear(folder):
    """Delete `folder` as far as it goes, files that a program marked
    read-only included."""

    def writable(function, path, _):
        try:
            os.chmod(path, 0o666)
            function(path)
        except OSError:
            pass

    shutil.rmtree(folder, onerror=writable)


def play(entry, side, exe, fixtures, work, paths):
    """Play the entry's plan of `fixtures` with run.py, as the run `side`
    in `work`. Returns why the run doesn't count, or None."""
    command = [sys.executable, str(RUNNER), str(plan_file(fixtures, entry))]
    command += ["--setup", entry["setup"], "--exe", str(exe), "--work", str(work)]
    command += ["--name", side, "--no-state-cache"]
    for key, path in sorted(paths.items()):
        command += ["--arg", f"{key}={path}"]
    # A path can have characters that the console's code page hasn't.
    done = subprocess.run(
        command,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        env={**os.environ, "PYTHONUTF8": "1"},
    )
    # The copied drives and overlays can be gigabytes. run.py plays in "run",
    # which stays when it can't even start the emulator.
    clear(work / "run")
    if (work / side).is_dir():
        for folder in [path for path in (work / side).iterdir() if path.is_dir()]:
            clear(folder)
    if done.returncode == 0:
        return None
    lines = (done.stderr.strip() or done.stdout.strip()).splitlines()
    return lines[-1] if lines else f"run.py ended with {done.returncode}"


class Run:
    """What a finished run shows: its pictures by name, in order, and the
    loudest samples up to each stop with one, where the setup saves them."""

    def __init__(self, folder):
        self.folder = folder
        self.result = read_json(folder / "result.json")
        stops = self.result["stops"]
        self.shots = [stop["shot"] for stop in stops if "shot" in stop]
        with_both = [stop for stop in stops if "shot" in stop and "audio_peak" in stop]
        self.peaks = {stop["shot"]: stop["audio_peak"] for stop in with_both}

    def picture(self, name):
        return compare.decode_png((self.folder / name).read_bytes())


def one_color(picture):
    """Whether a decoded picture has a single color."""
    _, _, pixels = picture
    return pixels == pixels[:4] * (len(pixels) // 4)


def same_scene(old, new):
    """Whether two runs played the same plan with the same files."""
    a, b = (run.result.get("same", {}) for run in (old, new))
    return all(a.get(name) == b.get(name) for name in ("plan", "config", "files", "setup"))


def look_alone(new):
    """The failures that show without another run."""
    if new.shots and all(one_color(new.picture(name)) for name in new.shots):
        return ["every picture is of one color"]
    return []


def look(old, new):
    """Compare two runs. Returns what fails, what is worth a look, and the
    names of the pictures that differ."""
    failures, notes, differ = [], [], []
    both = [name for name in new.shots if name in old.shots]
    if old.shots != new.shots:
        # A plan that changed since can stop at other times.
        words = f"the stops differ: {', '.join(old.shots)} and {', '.join(new.shots)}"
        (failures if same_scene(old, new) else notes).append(words)
    for name in both:
        a, b = old.picture(name), new.picture(name)
        if a == b:
            continue
        differ.append(name)
        if one_color(b) and not one_color(a):
            failures.append(f"{name} is of one color on the new side alone")
        elif one_color(a) and not one_color(b):
            notes.append(f"{name} is of one color on the old side alone")
    if differ:
        notes.append(f"{len(differ)} of {len(both)} pictures differ")
    # The new version's plan can have pictures that nothing is compared with.
    alone = [name for name in new.shots if name not in old.shots]
    dark = [name for name in alone if one_color(new.picture(name))]
    if dark:
        notes.append(f"{', '.join(dark)}, which the old run hasn't, is of one color")
    silent = [name for name in new.peaks if old.peaks.get(name) and not new.peaks[name]]
    if silent:
        failures.append(f"silent up to {', '.join(silent)} on the new side alone")
    return failures, notes, differ


def screen_checks(entry):
    """How many of the plan's waits check what the screen shows."""
    stops = read_json(plan_file(HERE, entry))["stops"]
    events = [event for stop in stops for event in stop.get("input", ())]
    kinds = ("wait_frame", "wait_text")
    return sum(isinstance(event, dict) and event.get("type") in kinds for event in events)


def check_entry(entry, options, args):
    """Play one plan on both builds and compare the runs. Returns its row
    of the report, whatever goes wrong: the others' runs still count."""
    row = {"entry": entry, "failures": [], "notes": [], "differ": [], "shots": {}, "sound": "no"}
    try:
        check_runs(row, options, args[entry["plan"]])
    except Exception as error:  # noqa: BLE001
        row["failures"].append(f"{type(error).__name__}: {error}")
    row["word"] = "FAILED" if row["failures"] else "LOOK" if row["notes"] else "ok"
    text = "; ".join(row["failures"] + row["notes"]) or "no picture differs"
    row["text"] = text
    print(f"{row['word']} {folder_name(entry)}: {text}", flush=True)
    return row


def check_runs(row, options, paths):
    entry, runs = row["entry"], {}
    work = options.work / folder_name(entry)
    work.mkdir()
    builds = [("new", options.new, HERE)]
    if not entry.get("compare", True):
        row["notes"].append("its pictures aren't the same from run to run, so nothing is compared")
    elif not plan_file(options.old_fixtures, entry).is_file():
        row["notes"].append("the old version has no such plan, so nothing is compared")
    else:
        builds.insert(0, ("old", options.old, options.old_fixtures))
    for side, exe, fixtures in builds:
        why = play(entry, side, exe, fixtures, work, paths)
        if why:
            row["failures" if side == "new" else "notes"].append(f"the {side} build: {why}")
        folder = work / side
        if (folder / "result.json").is_file():
            runs[side] = run = Run(folder)
            # A run that stopped names pictures it hasn't taken.
            row["shots"][side] = [name for name in run.shots if (folder / name).is_file()]
        if why:
            runs.pop(side, None)
    if "new" in runs:
        row["failures"] += look_alone(runs["new"])
        if len(runs) == 2 and runs["new"].peaks and runs["old"].peaks:
            row["sound"] = "yes"
    if len(runs) == 2:
        failures, notes, row["differ"] = look(runs["old"], runs["new"])
        row["failures"] += failures
        row["notes"] += notes


def report(options, rows, lines):
    """Write report.html with `lines` and the rows so far: a line for each
    plan, then the pictures: the pairs that differ and those that one side
    alone has, or all of both runs where they weren't compared."""

    def link(row, side, shot):
        path = options.work / folder_name(row["entry"]) / side / shot
        source = html.escape(path.resolve().as_uri())
        return f'<img src="{source}" alt="{side} {html.escape(shot)}" title="{side}">'

    out = ["<!doctype html><meta charset=utf-8><title>Release plans</title>"]
    out.append("<style>body{font:14px sans-serif}td,th{text-align:left;padding:2px 8px}")
    out.append(".FAILED{color:#b00}.LOOK{color:#950}img{width:480px;margin:2px}</style>")
    out.append("<h1>Release plans</h1>")
    out += [f"<p>{html.escape(line)}" for line in lines]
    out.append("<table><tr><th>Result<th>Plan<th>Covers<th>Why<th>Waits that check the screen")
    out.append("<th>Sound compared")
    for row in rows:
        name = html.escape(folder_name(row["entry"]))
        out.append(f'<tr class="{row["word"]}"><td>{row["word"]}<td><a href="#{name}">{name}</a>')
        out.append(f"<td>{html.escape(row['entry']['covers'])}<td>{html.escape(row['text'])}")
        out.append(f"<td>{row['entry']['waits'] or 'none: played, nothing checked'}")
        out.append(f"<td>{row['sound']}")
    out.append("</table>")
    for row in rows:
        if row["word"] == "ok":
            continue
        name = html.escape(folder_name(row["entry"]))
        out.append(f'<h2 id="{name}">{name}</h2><p>{html.escape(row["text"])}')
        sides = row["shots"]
        every = list(dict.fromkeys(name for names in sides.values() for name in names))
        alone = [name for name in every if any(name not in names for names in sides.values())]
        shown = [name for name in every if name in row["differ"] or name in alone] or every
        for shot in shown:
            has = [side for side in sides if shot in sides[side]]
            out.append(f"<p>{html.escape(shot)} ({', '.join(has)})<br>")
            out += [link(row, side, shot) for side in has]
    (options.work / "report.html").write_text("\n".join(out), encoding="utf-8")


def read_entries(options):
    """The list's entries to play, checked before the first one plays."""
    entries = read_json(options.list)["plans"]
    names = {entry["plan"] for entry in entries}
    for name in options.only:
        need(name in names, f"--only {name} isn't in {options.list.name}")
    if options.only:
        entries = [entry for entry in entries if entry["plan"] in options.only]
    if options.core:
        entries = [entry for entry in entries if entry.get("core")]
    need(entries, "no plan is left to play")
    folders = [folder_name(entry) for entry in entries]
    twice = {name for name in folders if folders.count(name) > 1}
    need(not twice, f"in {options.list.name} twice: {', '.join(sorted(twice))}")
    for entry in entries:
        need(entry.get("covers"), f"{entry['plan']} doesn't say what it covers")
        setups = read_json(plan_file(HERE, entry))["setups"]
        need(entry["setup"] in setups, f"{entry['plan']} has no setup {entry['setup']}")
        entry["waits"] = screen_checks(entry)
    return entries


def read_args(options, entries):
    """The paths of each plan's --arg options, which must exist."""
    args = read_json(options.args)
    for name in sorted({entry["plan"] for entry in entries}):
        need(name in args, f"{options.args.name} has no paths for {name}")
        for key, path in args[name].items():
            need(pathlib.Path(path).exists(), f"{name}: {key} is {path}, which doesn't exist")
    return args


class Arguments(argparse.ArgumentParser):
    def error(self, message):
        self.exit(20, f"refused: {message}\n")


def main(argv=None):
    raw = argparse.RawDescriptionHelpFormatter
    parser = Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    for name in ("--old", "--old-fixtures", "--new", "--args", "--work"):
        parser.add_argument(name, type=pathlib.Path, required=True)
    parser.add_argument("--jobs", type=int, default=1)
    which = parser.add_mutually_exclusive_group()
    which.add_argument("--core", action="store_true")
    which.add_argument("--only", action="append", default=[], metavar="PLAN")
    parser.add_argument("--list", type=pathlib.Path, default=HERE / "release-plans.json")
    options = parser.parse_args(argv)
    for stream in (sys.stdout, sys.stderr):
        # A path can have characters that the console's code page hasn't.
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")
    try:
        for name in ("old", "old_fixtures", "new", "work"):
            setattr(options, name, getattr(options, name).resolve())
        for exe in (options.old, options.new):
            need(exe.is_file(), f"{exe} isn't a file")
        need(options.old_fixtures.is_dir(), f"{options.old_fixtures} isn't a folder")
        entries = read_entries(options)
        args = read_args(options, entries)
        need(not options.work.exists(), f"{options.work} exists")
        need(HERE.parent not in options.work.parents, "--work is in the checkout")
        need(options.jobs > 0, "--jobs isn't above 0")
        digests = {side: digest(getattr(options, side)) for side in ("old", "new")}
        need(digests["old"] != digests["new"], "--old and --new are the same program")
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20
    options.work.mkdir(parents=True)
    lines, rows = [], []
    for side, before in digests.items():
        lines.append(f"{side}: {getattr(options, side)}, XXH3-128 {before}")
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for row in pool.map(lambda entry: check_entry(entry, options, args), entries):
            rows.append(row)
            left = len(entries) - len(rows)
            report(options, rows, [*lines, f"plans still to come: {left}"] if left else lines)
    changed = [side for side in digests if digest(getattr(options, side)) != digests[side]]
    for side in changed:
        lines.append(f"FAILED: {getattr(options, side)} changed while the plans played")
        print(lines[-1])
    report(options, rows, lines)
    failed, to_look = (sum(row["word"] == word for row in rows) for word in ("FAILED", "LOOK"))
    page = options.work / "report.html"
    print(f"{len(rows)} plans, {failed} failed, {to_look} to look at: {page}")
    return 1 if failed or changed else 0


def digest(exe):
    try:
        return hash_file(exe) or "none: it is gone"
    except OSError as error:
        return f"none: {error}"


if __name__ == "__main__":
    sys.exit(main())
