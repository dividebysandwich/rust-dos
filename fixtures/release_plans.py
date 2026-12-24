#!/usr/bin/env python3
"""Play the release plans on two builds and compare what they show.

    python fixtures/release_plans.py --old EXE --new EXE --args FILE --work DIR
                                     [--jobs N] [--core] [--only PLAN]...
    python fixtures/release_plans.py --kept DIR --new EXE --args FILE --work DIR
                                     [--jobs N] [--core] [--only PLAN]...

The plans are the ones in release-plans.json, beside this script, with the
setup, the host's time and what each covers. EXE is an emulator. With
--old, both builds play each plan, such as the last release and the build
to be released. With --kept, only the new one plays, and is compared with
the runs in DIR, which the last such run left there; afterwards DIR holds
the new runs in their place, for the next time. A plan without a kept run,
or whose plan, configuration or files.json changed since, isn't compared.
A new run that didn't end, or has a picture of one color where the kept one
doesn't, isn't kept, so the next one fails too until that is fixed.

FILE is JSON with the paths on this computer that each plan's --arg
options need (run.py), and isn't committed:

    {"nhl-2000/opening": {"installed": "D:/...", "disc": "D:/..."}}

DIR of --work is a folder outside the checkout. A run in it is DIR/old or
DIR/new, then the plan and the setup with "-" for "/". The script doesn't
overwrite one: give a new folder. Of each run it leaves the pictures, the
answers and the logs, without the copies of drives. --jobs is how many
emulators play at once (1 by default). --core plays just the plans
that the list marks so, which take one build about 20 minutes, and --only
just the ones it names.

A plan fails when a run doesn't end, when the runs have different stops,
or when a stop's picture is all one color on one side alone. A plan with
"compare": false draws with the host's graphics card, so its pictures
aren't the same from run to run: it fails when the new run doesn't end, or
when all of its pictures are of one color. Other differences don't fail:
DIR/report.html shows those pictures side by side, for somebody to look
at. It also says which plans have no wait that checks a picture.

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
sys.path.insert(0, str(HERE))
import compare  # noqa: E402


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


def play(entry, exe, side, args):
    """Play the entry's plan with run.py into the folder `side`. Returns
    why the run doesn't count, or None."""
    # run.py plays in a folder "run" in its --work, one run at a time.
    work = side / (folder_name(entry) + ".work")
    work.mkdir(parents=True)
    command = [sys.executable, str(HERE / "run.py"), str(HERE / f"{entry['plan']}.plan.json")]
    command += ["--setup", entry["setup"], "--exe", str(exe), "--work", str(work)]
    command += ["--name", "played", "--no-state-cache"]
    for key, path in sorted(args.get(entry["plan"], {}).items()):
        command += ["--arg", f"{key}={path}"]
    done = subprocess.run(command, capture_output=True, text=True, errors="replace")
    if (work / "played").exists():
        run = side / folder_name(entry)
        (work / "played").rename(run)
        # The copied drives and overlays can be gigabytes.
        for folder in [path for path in run.iterdir() if path.is_dir()]:
            clear(folder)
        clear(work)
    if done.returncode == 0:
        return None
    lines = (done.stderr.strip() or done.stdout.strip()).splitlines()
    if not lines:
        return f"run.py ended with {done.returncode}"
    # The run has moved since run.py named its folder.
    return lines[-1].replace(str(work / "played"), str(side / folder_name(entry)))


def one_color(picture):
    """Whether a decoded picture has a single color."""
    _, _, pixels = picture
    return pixels == pixels[:4] * (len(pixels) // 4)


def shots(run):
    """The names of a run's pictures, in order."""
    return [stop["shot"] for stop in read_json(run / "result.json")["stops"] if "shot" in stop]


def picture(run, name):
    return compare.decode_png((run / name).read_bytes())


def same_scene(old, new):
    """Whether two runs played the same plan with the same files."""
    a, b = (read_json(run / "result.json").get("same", {}) for run in (old, new))
    return all(a.get(name) == b.get(name) for name in ("plan", "config", "files", "setup"))


def look(entry, old, new):
    """Compare the runs' pictures. Returns the plan's failures, the names
    of the pictures that differ, and whether the new run shows less."""
    names = shots(new)
    if not entry.get("compare", True):
        blank = [name for name in names if one_color(picture(new, name))]
        whole = bool(names) and len(blank) == len(names)
        return (["every picture is of one color"] if whole else []), [], whole
    if old is None:
        return [], [], False
    before = shots(old)
    if before != names:
        return [f"the stops differ: {before} and {names}"], [], True
    failures, differ, less = [], [], False
    for name in names:
        if (old / name).read_bytes() == (new / name).read_bytes():
            continue
        a, b = picture(old, name), picture(new, name)
        if a == b:
            continue
        differ.append(name)
        if one_color(a) != one_color(b):
            side = "new" if one_color(b) else "old"
            less |= side == "new"
            failures.append(f"{name} is of one color on the {side} side alone")
    return failures, differ, less


def checks(entry):
    """How many of the plan's waits check a picture."""
    plan = read_json(HERE / f"{entry['plan']}.plan.json")
    events = [event for stop in plan["stops"] for event in stop.get("input", ())]
    return sum(isinstance(e, dict) and e.get("type") == "wait_frame" for e in events)


def report(work, rows):
    """Write report.html: a line for each plan, then the pairs."""
    out = ["<!doctype html><meta charset=utf-8><title>Release plans</title>"]
    out.append("<style>body{font:14px sans-serif}td,th{text-align:left;padding:2px 8px}")
    out.append(".failed{color:#b00}img{width:480px;margin:2px}</style><h1>Release plans</h1>")
    out.append("<table><tr><th>Plan<th>Covers<th>Result<th>Waits that check a picture")
    for row in rows:
        entry, name = row["entry"], folder_name(row["entry"])
        text = "; ".join(row["failures"]) or row["note"]
        kind = ' class="failed"' if row["failures"] else ""
        out.append(f'<tr{kind}><td><a href="#{html.escape(name)}">{html.escape(name)}</a>')
        out.append(f"<td>{html.escape(entry['covers'])}<td>{html.escape(text)}")
        out.append(f"<td>{checks(entry) or 'none: played, nothing checked'}")
    out.append("</table>")
    for row in rows:
        name = folder_name(row["entry"])
        out.append(f'<h2 id="{html.escape(name)}">{html.escape(name)}</h2>')
        sides = [row["old"], row["new"]] if row["differ"] else [row["new"]]
        for shot in row["differ"] or row["alone"]:
            out.append(f"<p>{html.escape(shot)}<br>")
            for side in sides:
                source = (side / shot).resolve().as_uri()
                out.append(f'<img src="{html.escape(source)}" alt="">')
    (work / "report.html").write_text("\n".join(out), encoding="utf-8")


def check_entry(entry, options, args):
    """Play and compare one plan. Returns its row of the report."""
    name, failures = folder_name(entry), []
    new, old = options.work / "new" / name, None
    if options.old and entry.get("compare", True):
        old = options.work / "old" / name
        why = play(entry, options.old, options.work / "old", args)
        failures += [f"the old build: {why}"] if why else []
    elif options.kept and (options.kept / name).is_dir():
        old = options.kept / name
    why = play(entry, options.new, options.work / "new", args)
    failures += [f"the new build: {why}"] if why else []
    row = {"entry": entry, "old": old, "new": new, "differ": [], "alone": [], "note": ""}
    row["keep"] = not failures
    if not failures:
        if options.kept and old is not None and not same_scene(old, new):
            row["old"] = old = None
        failures, row["differ"], less = look(entry, old, new)
        row["keep"] = not less
        # With nothing to compare with, the page shows the new pictures.
        if old is None:
            row["alone"] = shots(new)
        total = len(shots(new))
        row["note"] = (
            f"{len(row['differ'])} of {total} pictures differ"
            if old is not None
            else f"ended, {total} pictures, not compared"
        )
    elif (new / "result.json").is_file():
        row["alone"] = [name for name in shots(new) if (new / name).is_file()]
    row["failures"] = failures
    word = "FAILED" if failures else "ok"
    print(f"{word} {name}: {'; '.join(failures) or row['note']}", flush=True)
    return row


def keep(options, rows):
    """Put the new runs that ended in the kept ones' place. The pictures
    the page shows move with them, so it has copies of the old ones."""
    options.kept.mkdir(parents=True, exist_ok=True)
    for row in rows:
        name = folder_name(row["entry"])
        if row["old"] is not None:
            copy = options.work / "old" / name
            shutil.copytree(row["old"], copy)
            row["old"] = copy
        if not row["keep"]:
            continue
        shutil.rmtree(options.kept / name, ignore_errors=True)
        shutil.copytree(row["new"], options.kept / name)


class Arguments(argparse.ArgumentParser):
    def error(self, message):
        self.exit(20, f"refused: {message}\n")


def main(argv=None):
    raw = argparse.RawDescriptionHelpFormatter
    parser = Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    against = parser.add_mutually_exclusive_group(required=True)
    against.add_argument("--old", type=pathlib.Path)
    against.add_argument("--kept", type=pathlib.Path)
    parser.add_argument("--new", type=pathlib.Path, required=True)
    parser.add_argument("--args", type=pathlib.Path, required=True)
    parser.add_argument("--work", type=pathlib.Path, required=True)
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--core", action="store_true")
    parser.add_argument("--only", action="append", default=[], metavar="PLAN")
    parser.add_argument("--list", type=pathlib.Path, default=HERE / "release-plans.json")
    options = parser.parse_args(argv)
    try:
        entries = read_json(options.list)["plans"]
        names = {entry["plan"] for entry in entries}
        for name in options.only:
            need(name in names, f"--only {name} isn't in {options.list.name}")
        entries = [e for e in entries if not options.only or e["plan"] in options.only]
        entries = [e for e in entries if not options.core or e.get("core")]
        need(entries, "no plan is left to play")
        args = read_json(options.args)
        for exe in filter(None, (options.old, options.new)):
            need(exe.is_file(), f"{exe} isn't a file")
        for side in ("old", "new"):
            need(not (options.work / side).exists(), f"{options.work / side} exists")
        need(options.jobs > 0, "--jobs isn't above 0")
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20
    options.work.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        rows = list(pool.map(lambda entry: check_entry(entry, options, args), entries))
    if options.kept:
        keep(options, rows)
    report(options.work, rows)
    failed = sum(bool(row["failures"]) for row in rows)
    print(f"{failed} of {len(rows)} plans failed: see {options.work / 'report.html'}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
