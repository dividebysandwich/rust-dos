#!/usr/bin/env python3
"""Play a scene's plan in rust-dos and save what it shows.

    python fixtures/run.py PLAN --setup NAME --exe FILE --work DIR --name NAME
                           [--arg KEY=PATH]... [--limit SECONDS]
                           [--voodoo-workers 0|default]
                           [--allow-warning TEXT]... [--state-at N
                           [--state-cache CACHE | --no-state-cache]]

It starts the emulator FILE with --deterministic and --mute, plays PLAN
from power-on, or from a cached state (below), and saves the pictures,
answers and records in DIR/NAME. --mute keeps the host's speakers
silent, while the audio peak, /ws/audio and the recordings still get
the sound. compare.py compares two such folders.
docs/test-resources.md has the rules for plans and their files. It
needs Python 3.11 and the xxhash package:

    python -m pip install xxhash

At the end it says "played, nothing checked" of a plan without a
wait_frame or wait_text, since such a run also ends as "complete" where the
program showed nothing: look at its pictures or compare them.
result.json's "screens_checked" is how many of those waits were met.

It only does deterministic runs. It doesn't do live runs (OpenGL's timing,
cycles=max or auto) yet.

PLAN is a JSON file. Beside it are files.json and, for each setup,
NAME.conf. It has:

  "cycles"      the fixed --cycles, a number
  "start_time"  the --start-time, such as "1999-06-01 12:00:00"
  "drives"      {"C": {"arg": KEY, "how": HOW, "options": TEXT}}: the
                drive's --arg, with HOW one of
                  overlay    a folder, with -overlay to a folder of the run
                  copy       a folder, which the run copies and writes to
                  read-only  a folder, or an .iso, CUE sheet (.cue),
                             BlindWrite descriptor (.b5t or .b6t) or
                             Alcohol 120% descriptor (.mds) with "cdrom"
                             in options
                Optional "options": cdrom, then -label NAME, then
                -pregap unreadable (for a disc whose first pregap a drive
                can't read). Disk images and archives that a run could
                write to aren't supported.
                A CD-ROM drive ("read-only", options "cdrom" and no
                -label, which would give every disc the same label) can
                take a list of two or more KEYs, each a supported image:
                the discs in order, the first in from power-on.
                A "swap" event in a stop's input puts the next one in
                (see the input below).
  "setups"      {NAME: {"window": "hidden" or "none", "renderer":
                [PATH, VALUE], "answers": {REQUEST: [PATH, ...]}}}.
                "hidden" has OpenGL without showing its window, and
                "none" takes SDL's dummy video driver. With "hidden",
                the configuration of a machine with a 3dfx card or a
                ToadForce has to say what draws it: renderer=software
                where hashes of its pictures are waited for or written
                down, as they are the same on every host, and
                renderer=opengl where the scene is about OpenGL, whose
                pictures are the host GPU's (its README says that their
                hashes hold on one host only). Older plans have a
                "toadforce_gl", which does nothing. The value at PATH
                in /api/status ("video.toadforce.renderer") has to be
                VALUE at every stop. "answers" are GET requests such as
                "/api/status", made at every stop, in lower case:
                "/api/memory?addr=lin:006e80f0&len=12&format=json" reads
                a program's own counters. All of each answer is saved,
                and compare.py compares the values at the paths.
                Each setup has its own, with the counters of its card:
                a value that isn't there counts as a difference.
                Optional "audio_peak": true saves the loudest sample of
                the mixed sound (0 to 32768) at every stop. It covers
                the time since the stop before, or since the startup
                pause: at the end of each pause, run.py reads
                "audio.peak" with /api/status?reset_peak=true, which
                sets it back to 0, and other readers of /api/status
                don't change it. In the "answers", "audio.peak" is the
                same running value, read earlier in the pause. 0 means
                the mixer made only silence, and equal peaks don't show
                that the sound is the same. result.json's
                "audio_peak_reset" is "every_read" for a build from
                before reset_peak, which sets the peak back to 0 at
                every /api/status: its peaks come from the stop's first
                status, its answers show 0, and anything else that read
                /api/status during the run shortened its windows.
                compare.py says when a run's build is one of those.
                Leave monitor_effects off, as it is by default: its
                sounds count too, and start at the host's frames, so
                they could change a peak from run to run.
  "stops"       the stops in order, each with one of
                  "ms": N    emulated milliseconds since power-on
                  "break": {"lin": ADDR, "code": HEX, "limit_ms": N,
                            "host_s": N}
                             run to the linear address ADDR, where the
                             code bytes have to be HEX before the run
                             there. It has to be reached by emulated
                             time N ms and within host_s seconds.
                  "after": {"wait": LABEL, "ms": N, "limit_ms": N}
                             stop N ms (0 or more) after the start of
                             the emulated millisecond in which the wait
                             LABEL was met. That wait is in the input of
                             an earlier stop. The wait has to be met, and
                             the stop has to come, by limit_ms.
                and optionally
                  "shot": NAME   save the picture as NAME.png
                  "input": [...] send these events (the events of
                             POST /api/input/batch) after the picture and
                             the answers. The last stop has none. A plan
                             presses Caps Lock and Num Lock each an even
                             number of times, as plain key events or as
                             their scan codes (3Ah and 45h, "down" or
                             "press"), so that both are off at the end.
  "click_settle_ms"  optional, how long the pointer rests where a mouse
                event's click or down moved it before the button goes
                down. The runner sends such an event as a move, a wait
                of this many ms if it isn't 0, and the press with no
                move, unless the event gives its own settle_ms (POST
                /api/input/batch). So the plan plays alike on builds
                from before the debug server waited by itself, which
                refuse settle_ms. Without it the press comes in the
                frame of the move, as the plans written before it were
                recorded. Give a new plan 50, the debug server's own
                default: programs that act on a button only once they
                have seen the pointer over it miss a press that comes
                with the move.

The input can wait for the machine: wait_address, wait_text, wait_mode,
wait_frame and wait_poll (docs/llm-debugging.md, "Scripts that wait for
the machine"). In a plan, each such wait has a "label" that is a name,
used by no other wait of the plan. The events after a wait go in once it
is met. In a plan with waits, the runner reads the journal's wait_met
entries at every stop, and the result saves each wait's label, event,
emulated time, instruction count and waited_ms. A wait that times out
fails the run with the emulator's error, which names the wait. A stop
"after" a wait is the same stop as one in "ms" at its time: the emulator
pauses there itself (resume's until_wait), and not in between.

The input can change discs: {"type": "swap"} puts the next disc in every
drive with a list, as Ctrl+F4 does, and {"type": "swap", "drive": "D"}
in that drive alone. After the last disc comes the first again. It goes
in at an input point, as the other events do, so a run that swaps
repeats. A plan's swap needs a drive with a list, and its "drive" is the
letter of one. Put a wait (wait_text or wait_frame) for the setup's request
for the disc before it, so that the swap comes when the setup asks.

"drives" are the drives the machine starts with. They aren't the
"folders" in the rules for cached states: those are the ones a load of a
state mounts, and only plain folder drives can be there.

files.json lists the files that the scene depends on. A scene whose
files differ from those of the program's other scenes, X.plan.json, has
its own list, X.files.json, which the runner reads in place of
files.json, and whose name its messages give. Both lists have this form:

  {"args": {KEY: {PATH: XXH3-128 or null}},
   "glide": {"GLIDE2X.OVL": XXH3-128 or null}}

PATH is ASCII, and relative to the --arg folder, or "." for an --arg that
is a file. For a CUE sheet, "." is the sheet, and each file it names is
listed too, by that name. Those files are next to the sheet, and their
names are ASCII, with no folders. A sheet with a line that the emulator
could read differently is refused: each line that isn't blank starts with
a usual word, such as FILE, TRACK, INDEX or REM, and a space or tab. An
.iso that starts as a BlindWrite, Alcohol 120% or CloneCD image does is
refused too. So is one of up to 64 KiB that could be a CUE sheet: its
lines' first words, without their quotes, include FILE and TRACK. With an
.iso or a CUE sheet, the run is refused if there is a subchannel file
(.sub or .subcode) that the emulator would look for. For a BlindWrite
descriptor (.b5t or .b6t), "." is the descriptor, and each data file it
names and its .bwa file, if there is one, are listed too, by their
names. For an Alcohol 120% descriptor (.mds), "." is the descriptor,
and each data file it names is listed too, and so is each subchannel
file (.sub or .subcode, by the name of the descriptor or of a data file)
that is there, since the emulator reads one. Those files are next to the
descriptor, and their names are ASCII, with no folders. In a drive's
folder, the case of PATH doesn't matter, since the emulator's drives
ignore it.
If two names in a folder match one part of PATH, the run is refused. null
means that there must be no such file. Other names that the emulator
finds a file by, such as its 8.3 name, aren't checked. Each --arg that
the plan uses has to be given and listed. The --args mt32roms, sc55roms
and awe32rom can be given and listed too. They aren't drives, so a name
in one that differs from PATH in case is refused. Without them, each is
set to an empty folder.
"glide" is for a Voodoo Graphics (GLIDE2X.OVL) or Voodoo2
(GLIDE2X-VOODOO2.OVL): the overlay that the emulator takes from its own
folder.

The setup's configuration is UTF-8 without a byte order mark, and names
no host path and no drives. It sets keyboard_layout (not auto), and its
[autoexec] starts with CLS. The run uses a copy with the drives and these
settings added before [autoexec]: save_history=false, capture_dir,
mt32roms, sc55roms and awe32rom. The runner doesn't see whether CLS ran,
so look at each scene's first picture. A value with a slash or a
backslash counts as a path outside [autoexec] and [launch], and MOUNT and
IMGMOUNT are refused in [autoexec]. The runner doesn't find other host
paths.

A timed stop, or one after a wait, can be late: one instruction or one
call of the emulator's own code can take more emulated time than is left.
The emulator gives no limit, so the runner has its own: a stop more than
200 ms (LATE_MS) late makes the run incomplete. An early stop, or one for
another reason, always does. Every stop's planned time, exact emulated
time and instruction count are saved, and so is the time at which each
input was sent and delivered. Input at a late stop is sent late, so a late
stop can change a scene's own timing.

At the startup pause the runner turns off Caps Lock and Num Lock, which
the emulator takes from the host, and saves the emulated time. That pause
isn't the start of emulated time: the emulator has already set up its
hardware, which takes some. Whether code of the emulator read the locks
before is unknown. Its window takes them again when it gets the focus and
when the settings window closes, so don't touch a run's window. The
runner reads them again at the end. It doesn't see a change that was
undone in between.

Every run works in DIR/run, so that the paths are the same in each run
that shares DIR, and then renames that folder to DIR/NAME. Runs that are
to be compared share DIR and run one after the other. DIR is outside any
checkout. An incomplete run gets its name too. DIR/run stays if the folder
can't be filled or the emulator can't be started (both exit with 20). It
also stays if the runner is stopped, a saved file can't be hashed,
result.json can't be written, or the rename fails. No later run changes,
renames, reuses or deletes it, and none starts in DIR until its owner has
dealt with it. A run only counts once DIR/NAME has finished.json. The
records have host paths and the pictures are the program's: don't commit
them.

Pictures and answers are samples at the stops, and don't show everything
that happened in between. An audio peak covers the time since the stop
before, or, at the first stop, since the startup pause. Counters are
saved as they are. Files that files.json doesn't list aren't hashed: the
run compares only their names, sizes and times, which doesn't show that
their contents are unchanged. The loaded SDL library is hashed on Windows
and Linux, and is "unknown" on macOS.

A run sets RUST_DOS_VOODOO_THREADS=0 unless --voodoo-workers says
otherwise, so the Voodoo cards' software renderer starts no workers and
draws each job as it's submitted. With workers, in builds without the fix
of https://github.com/dividebysandwich/rust-dos/issues/2428, a Banshee's
or Voodoo3's triangle can read a texture that others are still drawing
to, so a picture could depend on the host's threads. Such a run can't
catch a bug in how the workers share the drawing: a change to them needs
tests of its own. It doesn't show that the rest of a run always repeats,
and does nothing for OpenGL.

--voodoo-workers default leaves the variable out of the emulator's
environment, so the emulator chooses its usual number of workers. That
depends on the host, and can be none. The runner's own environment never
decides it. result.json and manifest.json save what was set: "0", or null
where the variable was left out. The emulator doesn't report its workers,
so they don't confirm it.

--state-at N starts the run from a state saved at the plan's stop N,
counted from 0 as result.json and compare.py count them: an "ms" or an
"after" stop that isn't the last. It comes from a cache of states
(docs/test-resources.md, "Save states"). The cache is the folder CACHE, or the one the environment
variable RUST_DOS_STATE_CACHE names when --state-cache isn't given. It is
outside any checkout, DIR and the --args. Without a cache, or with
--no-state-cache, the run plays the plan from power-on. A check whose
claim needs a run from power-on gives --no-state-cache.

The cache holds one state for each set of everything that can change the
run: the emulator, the runner, the plan, the configuration, files.json,
the hashes and listing of the --args, the disc images' and the ROMs' paths
(the cache's no-roms for a ROM no --arg gives), the run's command and
environment (but for its folders, log and port), the stop's number, and
the SDL libraries that the emulator loaded and, where OpenGL draws,
/api/status's "display" (the GPU and its driver). A state that fits is
loaded at the startup pause, with strict_match and check_files: the
overlay's copy goes in a new folder, DIR/run/state-overlay-X, and the
cache's copy of a "copy" drive replaces the run's DIR/run/copy-X, which
the emulator mounted, before the load. A load that is refused, or
leaves a drive unchecked, or whose "debugger_reset" says it cleared
anything, ends that emulator, and the run starts again from power-on,
with the state left as it is. A state can't be saved
where the input before the stop leaves a key, a mouse button or a pad
input held down: the run is refused.

Where no state fits, the run plays from power-on and saves one at the
stop, before its input, with strict_match and check_files, in a new
tmp-* folder of the cache, with a copy of each "copy" drive. The save
needs every input sent before it delivered and every wait met. After
the run, a fresh emulator loads the state, sends the stop's input and
plays to the next stop, of whatever kind, whose emulated time,
instruction count and picture have to be the run's. Only then is the
folder renamed into the cache in one step. A state that fails, or
another run made first, is deleted. The runner never changes or deletes
a state in the cache, and doesn't touch other runs' tmp-* folders.

A run from a state has only the stops from the save on, and the inputs
and waits before it from the record of the run that made it, with
stops_before: the "after" of each stop it skipped. Its first stop, the
one of the save, keeps the "after" and "target_ms" it had in the run
that made the state. result.json's same.start is "power-on" or
{"state_at": N}, and its "cache" says whether a state was used or made,
and why not. compare.py compares only runs that started in the same way.
Counters that a state doesn't hold start at the load, so the first
stop's audio peak covers no sound.

--limit is how long the emulator can take, its wait for the run lock
included (3600 seconds unless given). Hashing and copying aren't limited.
With a cache, each emulator the run starts has a --limit of its own: the
run's, the one that starts again from power-on after a refused load, and
the one that checks a new state.

A warning the emulator gives ends the run as incomplete: a line in its
output as it starts, such as "[CONFIG] Warning: ...", or one in the
"warnings" of /api/status at a stop. It says that the run isn't set up
as the plan meant, such as a line of the configuration that couldn't be
used. --allow-warning TEXT lets the warnings that contain TEXT through;
it can be given more than once. result.json's "allowed_warnings" lists
the TEXTs given.

Exit codes:
  0   complete: every stop and check passed
  20  refused before the emulator started
  21  incomplete: it started, and a stop or check failed, or finished.json
      couldn't be written. Nothing in the run counts.
Anything else is a failure of Python (1), of the run lock (3) and so on.
"""

import argparse
import ctypes
import http.client
import json
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import types

LATE_MS = 200  # Ours, not the emulator's: see the docstring.
MS = 1_000_000
LOCKS = 0x60  # Caps Lock and Num Lock in the byte at phys:417.
NAME = re.compile(r"[a-z0-9][a-z0-9_-]*")
ROMS = ("mt32roms", "sc55roms", "awe32rom")
GLIDE = {"voodoo1": "GLIDE2X.OVL", "voodoo2": "GLIDE2X-VOODOO2.OVL"}
KEPT_ENV = ("RUST_DOS_RUN_LOCK_HELD", "RUST_DOS_RUN_LOCK_DIR")
# The state cache's folder when the caller gives none (--state-cache).
CACHE_ENV = "RUST_DOS_STATE_CACHE"


class Refused(Exception):
    """The run can't start (exit code 20)."""


class Incomplete(Exception):
    """The run started and doesn't count (exit code 21)."""


def need(ok, why, error=Refused):
    if not ok:
        raise error(why)


def new_hash():
    try:
        import xxhash
    except ImportError:
        raise Refused("the xxhash package is missing: python -m pip install xxhash") from None
    return xxhash.xxh3_128()


def hash_file(path):
    """The file's XXH3-128, read in parts, or None if there is no file."""
    state = new_hash()
    try:
        with open(path, "rb") as file:
            while part := file.read(1 << 20):
                state.update(part)
    except FileNotFoundError:
        return None
    return state.hexdigest()


def write_json(path, value):
    with open(path, "x", encoding="utf-8", newline="\n") as file:
        json.dump(value, file, indent=1)
        file.write("\n")


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Refused(f"{path}: {error}") from None


def is_text(value, pattern):
    """Whether the value is a string that the whole pattern matches."""
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def is_number(value):
    return type(value) is int and value > 0


def fields(value, required, optional, where):
    need(isinstance(value, dict), f"{where} isn't an object")
    for key in required:
        need(key in value, f"{where} has no {key!r}")
    for key in value:
        need(key in required or key in optional, f"{where} has an unknown {key!r}")


WAITS = ("wait_address", "wait_text", "wait_mode", "wait_frame", "wait_poll")
# The lock keys' scan codes (src/keyboard.rs), and their names.
LOCK_CODES = {0x3A: "capslock", 0x45: "numlock"}


def lock_press(event):
    """The lock key that the event presses, or None. Each press toggles
    the lock once. The end of the run checks that both are off, so a plan
    presses each an even number of times: as a whole press of a key
    name, or a scan code that goes down (and up)."""
    if not isinstance(event, dict) or event.get("type", "key") != "key":
        return None
    key, code, action = event.get("key"), event.get("scancode"), event.get("action", "press")
    if isinstance(key, str) and key.lower() in LOCK_CODES.values():
        name, presses, plain = key.lower(), True, action == "press"
    elif type(code) is int and code in LOCK_CODES and not event.get("extended"):
        name, presses = LOCK_CODES[code], action in ("press", "down")
        plain = action in ("press", "down", "up")
    else:
        return None
    need(
        plain and not event.get("mods"),
        "a plan presses Caps Lock or Num Lock only as a plain key event or scan code",
    )
    return name if presses else None


def drive_args(drive):
    """The --arg keys of a drive: one, or a CD drive's list of discs."""
    keys = drive["arg"]
    return list(keys) if isinstance(keys, list) else [keys]


def check_swap(event, drives):
    """Refuse a swap event that would change nothing. The emulator takes
    one for a drive with no list, or with none at all, and does nothing,
    so the run would go on with the disc it had."""
    fields(event, ("type",), ("drive",), "a swap")
    lists = sorted(letter for letter, drive in drives.items() if isinstance(drive["arg"], list))
    need(lists, "a swap in a plan with no drive that has a list of discs")
    if "drive" in event:
        need(
            event["drive"] in lists,
            f"a swap of drive {event['drive']!r}: the plan's drives with a list are {lists}",
        )


def check_plan(plan, setup):
    need(
        not (isinstance(plan, dict) and "answers" in plan),
        "the plan has answers: each setup has its own instead",
    )
    required = ("cycles", "start_time", "drives", "setups", "stops")
    fields(plan, required, ("click_settle_ms",), "the plan")
    settle = plan.get("click_settle_ms", 0)
    need(type(settle) is int and settle >= 0, "click_settle_ms isn't a whole number, 0 or more")
    need(
        is_number(plan["cycles"]),
        "cycles isn't a fixed number: this runner doesn't do live runs (auto or max) yet",
    )
    need(
        is_text(plan["start_time"], r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d"),
        "start_time isn't YYYY-MM-DD HH:MM:SS",
    )
    need(isinstance(plan["drives"], dict) and "C" in plan["drives"], "the plan has no drive C")
    for letter, drive in plan["drives"].items():
        need(is_text(letter, "[A-Y]"), f"drive {letter!r} isn't a letter from A to Y")
        fields(drive, ("arg", "how"), ("options",), f"drive {letter}")
        keys = drive["arg"]
        if isinstance(keys, list):
            need(
                len(keys) >= 2 and all(is_text(key, NAME) for key in keys),
                f"drive {letter}'s arg isn't a name or a list of two or more names",
            )
            need(len(set(keys)) == len(keys), f"drive {letter}'s arg names a disc twice")
            # -label would give every disc the same label, so a setup
            # that reads the label to tell its discs apart would never
            # see the next one.
            need(
                drive["how"] == "read-only"
                and drive.get("options") in ("cdrom", "cdrom -pregap unreadable"),
                f"drive {letter}: a list of discs needs read-only and cdrom, with no -label",
            )
        else:
            need(is_text(keys, NAME), f"drive {letter}'s arg isn't a name")
        need(
            not set(drive_args(drive)) & set(ROMS),
            f"drive {letter}'s arg is a ROM's",
        )
        need(
            drive["how"] in ("overlay", "copy", "read-only"),
            f"drive {letter} isn't overlay, copy or read-only",
        )
        need(
            is_text(
                drive.get("options", ""),
                r"(cdrom( -label [A-Za-z0-9_]+)?( -pregap unreadable)?|-label [A-Za-z0-9_]+)?",
            ),
            f"drive {letter}'s options aren't supported",
        )
    need(isinstance(plan["setups"], dict) and setup in plan["setups"], f"no setup {setup!r}")
    for name, value in plan["setups"].items():
        need(is_text(name, NAME), f"setup {name!r} isn't a name")
        required = ("window", "renderer", "answers")
        fields(value, required, ("audio_peak", "toadforce_gl"), f"setup {name}")
        peak = value.get("audio_peak", False)
        need(type(peak) is bool, f"setup {name}'s audio_peak isn't a bool")
        need(value["window"] in ("hidden", "none"), f"setup {name}'s window isn't hidden or none")
        renderer = value["renderer"]
        need(
            isinstance(renderer, list) and len(renderer) == 2 and isinstance(renderer[0], str),
            f"setup {name}'s renderer isn't [PATH, VALUE]",
        )
        need(isinstance(value["answers"], dict), f"setup {name}'s answers isn't an object")
        for request, paths in value["answers"].items():
            need(is_text(request, r"/api/[a-z0-9_/?=&:]+"), f"{request!r} isn't a request")
            # It would end each stop's peak window before run.py's own
            # read does, so every saved peak would be 0.
            need("reset_peak" not in request, f"{request}: an answer can't reset the audio peak")
            need(
                isinstance(paths, list) and paths and all(isinstance(p, str) for p in paths),
                f"{request} has no paths to compare",
            )
    need(isinstance(plan["stops"], list) and plan["stops"], "the plan has no stops")
    last, shots, toggles = 0, set(), {"capslock": 0, "numlock": 0}
    labels, afters = set(), {}
    for stop in plan["stops"]:
        fields(stop, (), ("ms", "break", "after", "shot", "input"), "a stop")
        kinds = [kind for kind in ("ms", "break", "after") if kind in stop]
        need(len(kinds) == 1, "a stop needs one of ms, break or after")
        if "break" in stop:
            spot = stop["break"]
            fields(spot, ("lin", "code", "limit_ms", "host_s"), (), "a break")
            need(is_text(spot["lin"], "[0-9A-F]{8}"), "lin isn't 8 upper case hex digits")
            need(is_text(spot["code"], "([0-9A-F]{2})+"), "code isn't upper case hex")
            need(is_number(spot["host_s"]), "host_s isn't a number above 0")
        if "after" in stop:
            after = stop["after"]
            fields(after, ("wait", "ms", "limit_ms"), (), "an after")
            label = after["wait"]
            need(
                is_text(label, NAME) and label in labels,
                f"the stop after {label!r}: no earlier stop's input has that wait",
            )
            need(type(after["ms"]) is int and after["ms"] >= 0, "an after's ms isn't 0 or more")
            # A stop after the same wait at the same time or earlier
            # would always have passed.
            earlier = afters.get(label, -1)
            need(after["ms"] > earlier, f"the stop after {label!r} isn't after {earlier} ms")
            afters[label] = after["ms"]
        at = stop["ms"] if "ms" in stop else stop[kinds[0]]["limit_ms"]
        need(is_number(at) and at > last, f"stop {at!r} isn't a number after {last}")
        last = at
        if "shot" in stop:
            need(
                is_text(stop["shot"], NAME) and stop["shot"] not in shots,
                f"shot {stop['shot']!r} isn't a new name",
            )
            shots.add(stop["shot"])
        need(
            "input" not in stop or (isinstance(stop["input"], list) and stop["input"]),
            "input isn't a list of events",
        )
        for event in stop.get("input", ()):
            lock = lock_press(event)
            if lock:
                toggles[lock] += 1
            if isinstance(event, dict) and event.get("type") in WAITS:
                label = event.get("label")
                kind = event["type"]
                need(is_text(label, NAME), f"a {kind} in a plan needs a label that is a name")
                need(label not in labels, f"two waits have the label {label!r}")
                labels.add(label)
            if isinstance(event, dict) and event.get("type") == "swap":
                check_swap(event, plan["drives"])
    need("input" not in plan["stops"][-1], "the last stop has input")
    for key, count in toggles.items():
        name = {"capslock": "Caps Lock", "numlock": "Num Lock"}[key]
        need(count % 2 == 0, f"the plan presses {name} an odd number of times")


def section_name(line):
    """The section that the line starts, or None (src/config/parse.rs)."""
    line = line.strip()
    return line[1:-1].strip().lower() if line[:1] == "[" and line[-1:] == "]" else None


def check_config(text, window):
    """Refuse a configuration that isn't as the docstring has it, for a
    setup with this window."""
    need(not text.startswith(chr(0xFEFF)), "the configuration has a byte order mark")
    section, layout, first, card, renderer = "", None, None, False, None
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line[0] in "#;":
            continue
        if section_name(line) is not None:
            section = section_name(line)
            need(section != "drives", "the configuration has [drives]")
            continue
        if section == "autoexec":
            command = line.lstrip("@").split(None, 1)[0].upper() if line.strip("@ ") else ""
            first = first or line.lstrip("@").strip().upper()
            need(command not in ("MOUNT", "IMGMOUNT"), f"[autoexec] has {command}")
            continue
        if section == "launch":
            # Its paths are the emulated machine's.
            continue
        key, _, value = (part.strip() for part in line.partition("="))
        key = key.lower()
        need(
            key not in ("save_history", "capture_dir", *ROMS), f"the runner sets {key} by itself"
        )
        need(not re.search(r"[\\/~]", value), f"{key} looks like a host path")
        if section == "emulator" and key == "keyboard_layout":
            layout = value.lower()
        elif section == "emulator" and key == "renderer":
            renderer = value.lower()
        elif key == "machine":
            card = card or re.search("voodoo|banshee|toadforce", value.lower()) is not None
        elif key == "voodoo":
            card = card or value.lower() not in ("false", "off", "no", "0")
    need(layout and layout != "auto", "keyboard_layout isn't set, or is auto")
    need(first == "CLS", "[autoexec] doesn't start with CLS")
    need(
        window != "hidden" or not card or renderer in ("software", "opengl"),
        "a hidden window has OpenGL, and the configuration doesn't say whether it draws the"
        " 3D card: set renderer=software or renderer=opengl",
    )


def in_any_case(folder, name, where):
    """The path in the folder with this name in any case, or None. The
    emulator's drives ignore the case, and take the first match for each
    part (walk_host in src/disk/paths.rs), so two of one are refused."""
    path = folder
    for part in pathlib.PurePosixPath(name).parts:
        entries = path.iterdir() if path.is_dir() else ()
        # PATH is ASCII, but lower() makes a "k" of U+212A (the Kelvin sign).
        ascii_only = (entry for entry in entries if entry.name.isascii())
        found = [entry for entry in ascii_only if entry.name.lower() == part.lower()]
        need(len(found) < 2, f"{where}: {part} is there more than once, in other cases")
        if not found:
            return None
        path = found[0]
    return path


def is_cue(path):
    return path.suffix.lower() == ".cue" and path.is_file()


BLINDWRITE = (".b5t", ".b6t")
ALCOHOL = (".mds",)
CD_IMAGES = (".iso", ".cue", *BLINDWRITE, *ALCOHOL)


def disc_files(image):
    """Files, beside a descriptor, that the emulator reads with it."""
    if is_cue(image):
        return "CUE sheet", cue_files(image)
    if image.is_file() and image.suffix.lower() in BLINDWRITE:
        return "BlindWrite descriptor", blindwrite_files(image)
    if image.is_file() and image.suffix.lower() in ALCOHOL:
        return "Alcohol 120% descriptor", alcohol_files(image)
    return None, {}


CUE_WORDS = (
    "CATALOG|FILE|FLAGS|INDEX|ISRC|PERFORMER|POSTGAP|PREGAP|REM|SONGWRITER|TITLE|TRACK"
)


def plain_name(name):
    """Whether a disc image's name for a file beside it is one that the
    runner and the emulator find in the same place: printable ASCII, with
    no folder or drive. Windows drops the dots and spaces at the end of a
    name, so those are refused, and spaces at its start too."""
    plain = bool(name) and name.isascii() and name.isprintable()
    plain = plain and not re.search(r"[\\/:]", name)
    return plain and name == name.strip(" ").rstrip(".")


def cue_files(sheet):
    """The files that the CUE sheet names, as {name in lower case: path}.
    The emulator reads more kinds of sheet (sheet and find_file in
    src/cdrom/image.rs, parse_cue in src/cdrom/cue.rs). Its words can have
    quotes anywhere, and what a file starts with can make it another kind
    of image, with other files. So each line that isn't blank has to start
    with a known word and a space or tab, and any other line is refused.
    CDTEXTFILE isn't known, since it names a file that isn't checked."""
    text = sheet.read_bytes().decode("utf-8", errors="replace").removeprefix("\ufeff")
    found = {}
    for number, line in enumerate(text.replace("\r\n", "\n").split("\n"), 1):
        where = f"{sheet.name}, line {number}"
        control = re.search(r"[\x00-\x08\x0a-\x1f\x7f]", line)
        need(not control, f"{where}: {line!r} has a control character")
        if not line.strip(" \t"):
            continue
        if re.match(r'[\s"]*FILE', line, re.IGNORECASE):
            form = r'[ \t]*FILE[ \t]+(?:"([^"]+)"|([^\s"]+))[ \t]+[A-Z0-9]+[ \t]*'
            match = re.fullmatch(form, line, re.IGNORECASE | re.ASCII)
            need(match, f"{where}: {line.strip()!r} isn't a FILE line in the usual form")
        else:
            known = re.match(rf"[ \t]*(?:{CUE_WORDS})[ \t]", line, re.IGNORECASE | re.ASCII)
            need(known, f"{where}: {line!r} doesn't start with a known word and a space or tab")
            need(line.count('"') % 2 == 0, f"{where}: {line!r} has a quote that isn't closed")
            continue
        name = match[1] or match[2]
        need(plain_name(name), f"{where}: {name!r} isn't a plain ASCII name")
        path = in_any_case(sheet.parent, name, sheet.name)
        need(path and path.is_file(), f"{where}: {name} is missing")
        found[name.lower()] = path
    need(found, f"{sheet.name} names no files")
    no_subchannel_files(sheet, found)
    # Companion Track 0 pregap files and the pregap's record that the
    # emulator looks for beside a CUE sheet (lead_file_paths and
    # record_path in src/cdrom/image.rs), skipping any already named in the
    # sheet.
    stem = sheet.name.rpartition(".")[0] or sheet.name
    for suffix in (" (Track 0).bin", " (Track 00).bin", ".pregap.json"):
        lead = f"{stem}{suffix}"
        if lead.lower() in found:
            continue
        path = in_any_case(sheet.parent, lead, sheet.name)
        exact = sheet.parent / lead
        same = not exact.is_file() or (path and exact.samefile(path))
        need(same, f"{sheet.name}: ambiguous name {lead}")
        if path and path.is_file():
            found[lead.lower()] = path
    return found


def no_subchannel_files(image, names=()):
    """Refuse the files that sub_file_paths (src/cdrom/image.rs) looks for
    next to the image, by its name and these names: in any case, and as
    the host finds them, which can match more than lower()."""
    # On any host, it takes only what follows a name's last backslash.
    # Its file_stem takes off the last part even in "..bin", unlike stem.
    files = [name.rpartition("\\")[2] for name in (image.name, *names)]
    stems = {name.rpartition(".")[0] or name for name in files}
    subs = [f"{stem}.{extension}" for stem in stems for extension in ("sub", "subcode")]
    lower = {name.lower() for name in subs}
    there = {path.name for path in image.parent.iterdir() if path.name.lower() in lower}
    there.update(name for name in subs if (image.parent / name).exists())
    need(not there, f"{image.name}: subchannel files aren't supported: {sorted(there)}")


def blindwrite_files(image):
    """The data files that the BlindWrite descriptor names, read as
    parse in src/cdrom/b6t.rs reads them, and its .bwa file if there is
    one (bwa_file in src/cdrom/image.rs), as {name in lower case: path}.
    Only plain names are taken, so the runner and the emulator look for
    each file in the descriptor's folder. The emulator checks the rest of
    the descriptor, its sessions and tracks."""
    need(image.name.isascii(), f"{image.name!r} isn't an ASCII name")
    limit = 1024 * 1024
    with image.open("rb") as file:
        data = file.read(limit + 1)
    why = f"{image.name}: invalid or oversized BlindWrite descriptor"
    need(
        260 <= len(data) <= limit
        and data.startswith(b"BWT5 STREAM SIGN")
        and data.endswith(b"BWT5 STREAM FOOT"),
        why,
    )
    profile, = struct.unpack_from("<H", data, 48)
    pma, atip, cd_text, cd_info, bca = struct.unpack_from("<4HI", data, 96)
    dvd_structures, dvd_info = struct.unpack_from("<2I", data, 120)
    mode_page, unknown = struct.unpack_from("<2I", data, 240)
    cd = profile in (8, 9, 10, 0x20, 0x21, 0x22, 0x80, 0x81, 0x82)
    offset = 260 + sum((mode_page, unknown, pma, atip, cd_text, bca, dvd_structures))
    offset += cd_info if cd else dvd_info
    end = len(data) - 20  # Length and signature at the end of the descriptor.
    need(offset + 8 <= end, why)
    count, path_len = struct.unpack_from("<2I", data, offset)
    offset += 8 + path_len
    need(0 < count <= (end - offset) // 56, why)
    found = {}
    for _ in range(count):
        need(offset + 52 <= end, why)
        name_len, = struct.unpack_from("<I", data, offset + 48)
        offset += 52
        need(name_len % 2 == 0 and offset + name_len + 4 <= end, why)
        name = data[offset:offset + name_len].decode("utf-16-le", errors="replace")
        name = name.rstrip("\0")
        offset += name_len + 4
        need(plain_name(name), f"{image.name}: {name!r} isn't a plain ASCII name")
        path = in_any_case(image.parent, name, image.name)
        need(path and path.is_file(), f"{image.name}: {name} is missing")
        exact = image.parent / name
        need(not exact.is_file() or exact.samefile(path), f"{image.name}: ambiguous name {name}")
        found[name.lower()] = path
    bwa_name = image.with_suffix(".bwa").name
    bwa = in_any_case(image.parent, bwa_name, image.name)
    exact_bwa = image.with_suffix(".bwa")
    need(
        not exact_bwa.is_file() or (bwa and exact_bwa.samefile(bwa)),
        f"{image.name}: ambiguous name {bwa_name}",
    )
    if bwa and bwa.is_file():
        found[bwa_name.lower()] = bwa
    return found


def alcohol_files(image):
    """The data files that the Alcohol 120% descriptor names, read as
    parse in src/cdrom/mds.rs reads them, and the subchannel files beside
    it that the emulator looks for (sub_file_paths in
    src/cdrom/image.rs), as {name in lower case: path}. A track without
    a footer, or one named "*.EXT", is in the descriptor's own name with
    that extension (data_file in src/cdrom/mds.rs). Only plain names are
    taken, so the runner and the emulator look for each file in the
    descriptor's folder. The emulator checks the rest of the descriptor:
    its version, medium, modes and DPM data."""
    need(image.name.isascii(), f"{image.name!r} isn't an ASCII name")
    limit = 16 * 1024 * 1024
    with image.open("rb") as file:
        data = file.read(limit + 1)
    why = f"{image.name}: invalid or oversized Alcohol 120% descriptor"
    need(len(data) <= limit and data.startswith(b"MEDIA DESCRIPTOR"), why)

    def words(form, at):
        need(0 <= at and at + struct.calcsize(form) <= len(data), why)
        return struct.unpack_from(form, data, at)

    sessions, = words("<H", 20)
    sessions_at, = words("<I", 80)
    names = []
    for session in range(sessions):
        blocks, = words("<B", sessions_at + session * 24 + 10)
        blocks_at, = words("<I", sessions_at + session * 24 + 20)
        for block in range(blocks):
            at = blocks_at + block * 80
            need(at + 80 <= len(data), why)
            number, = words("<B", at + 4)
            if not 1 <= number <= 99:
                continue  # Another point of the TOC (A0h to A2h, B0h, C0h).
            files, footer = words("<2I", at + 48)
            if files == 0 or footer == 0:
                name = "*.mdf"
            else:
                need(files == 1, f"{image.name}: track {number} is split into {files} files")
                name_at, wide = words("<2I", footer)
                if wide:
                    units = range(name_at, len(data) - 1, 2)
                    end = next((i for i in units if data[i:i + 2] == b"\0\0"), None)
                    need(end is not None, why)
                    name = data[name_at:end].decode("utf-16-le", errors="replace")
                else:
                    end = data.find(b"\0", name_at)
                    need(name_at < len(data) and end >= 0, why)
                    name = data[name_at:end].decode("latin-1")
            if name.startswith("*."):
                name = image.stem + name[1:]
            if name not in names:
                names.append(name)
    need(names, f"{image.name} names no tracks")
    found = {}
    for name in names:
        need(plain_name(name), f"{image.name}: {name!r} isn't a plain ASCII name")
        path = in_any_case(image.parent, name, image.name)
        need(path and path.is_file(), f"{image.name}: {name} is missing")
        exact = image.parent / name
        need(not exact.is_file() or exact.samefile(path), f"{image.name}: ambiguous name {name}")
        found[name.lower()] = path
    # The emulator looks for the subchannel file by the descriptor's name
    # and by its data files' names, and reads the first that fits, so
    # each one there is listed.
    stems = [image.stem] + [name.rpartition(".")[0] or name for name in names]
    for stem in stems:
        for extension in ("sub", "subcode"):
            sub = f"{stem}.{extension}"
            path = in_any_case(image.parent, sub, image.name)
            # The emulator tries the name as it is spelt first, which the
            # host can match to a file that in_any_case doesn't find.
            exact = image.parent / sub
            same = not exact.is_file() or (path and exact.samefile(path))
            need(same, f"{image.name}: ambiguous name {sub}")
            if path and path.is_file():
                found[sub.lower()] = path
    return found


def check_iso(image):
    """Refuse an .iso that the emulator could open other files for. What
    it starts with can make it a BlindWrite, Alcohol 120% or CloneCD image
    (is_b6t, is_mds and sheet in src/cdrom/image.rs). The emulator looks
    for CloneCD only in files of up to 64 KiB. It also takes a file that
    small for a CUE sheet if parse_cue does, which needs a line whose
    first word is FILE and one whose first word is TRACK. A file that
    small with both is refused, whether or not the rest is a sheet."""
    most = 64 * 1024
    with open(image, "rb") as file:
        start = file.read(most + 1)
    text = start.decode("utf-8", errors="replace").lstrip(chr(0xFEFF)).lstrip()
    other = start.startswith((b"BWT5 STREAM SIGN", b"MEDIA DESCRIPTOR"))
    other = other or text[:9].lower() == "[clonecd]"
    if len(start) <= most:
        # A word can have quotes anywhere. Python has more white space
        # than the emulator, and upper() makes A to Z of more letters, so
        # this can find words that the emulator doesn't, but misses none.
        lines = (line.replace('"', "").split(None, 1) for line in text.split("\n"))
        other = other or {"FILE", "TRACK"} <= {words[0].upper() for words in lines if words}
    need(not other, f"{image.name}: the emulator could read it as another kind of image")
    no_subchannel_files(image)


def check_files(files, args, where="files.json"):
    """Check the files that `where` lists, and return {"KEY:PATH": hash or
    None}."""
    fields(files, ("args",), ("glide",), where)
    need(isinstance(files["args"], dict), f"args in {where} isn't an object")
    groups = {**files["args"], "glide": files.get("glide", {})}
    for group, names in groups.items():
        need(isinstance(names, dict), f"{group} in {where} isn't an object")
        for name, value in names.items():
            good = value is None or is_text(value, "[0-9a-f]{32}")
            need(good, f"{group}:{name} isn't an XXH3-128 or null")
    for key in args:
        need(files["args"].get(key), f"{where} lists no files of --arg {key}")
    for key in files["args"]:
        need(key in args, f"--arg {key}=PATH is missing")
    for name in files.get("glide", {}):
        need(name in GLIDE.values(), f"{name!r} isn't a Glide overlay")
    found = {}
    for key, names in files["args"].items():
        descriptor, tracks = disc_files(args[key])
        if args[key].suffix.lower() == ".iso" and args[key].is_file():
            check_iso(args[key])
        if tracks:
            listed = sorted(name.lower() for name in names)
            why = f"{where} has to list {key}'s {descriptor} and its files, and no others"
            need(listed == sorted([".", *tracks]), why)
        for name, expected in names.items():
            need(name.isascii(), f"{key}:{name!r} isn't ASCII")
            if tracks and name != ".":
                got = hash_file(tracks[name.lower()])
                need(got == expected, f"{key}:{name} is {got}, not {expected}")
                found[f"{key}:{name}"] = got
                continue
            parts = pathlib.PurePosixPath(name)
            need(
                not (parts.is_absolute() or ".." in parts.parts or re.search(r"[\\:]", name)),
                f"{name!r} isn't a path in --arg {key}",
            )
            need(name == "." or args[key].is_dir(), f"--arg {key} isn't a folder")
            path = args[key] if name == "." else in_any_case(args[key], name, f"{key}:{name}")
            if path and key in ROMS:
                # Each kind of ROM is found on the host in its own way.
                same = path.relative_to(args[key]).as_posix() == parts.as_posix()
                need(same, f"{key}:{name} is there in another case")
            got = hash_file(path) if path else None
            need(got == expected, f"{key}:{name} is {got}, not {expected}")
            found[f"{key}:{name}"] = got
    return found


def listing(args):
    """The name, size and time of every file in the --args, unhashed."""
    out = {}
    for key, path in args.items():
        paths = sorted(p for p in path.rglob("*") if p.is_file()) if path.is_dir() else [path]
        for file in paths:
            stat = file.stat()
            name = file.relative_to(path).as_posix()
            out[f"{key}:{name}"] = [stat.st_size, stat.st_mtime_ns]
        _, disc = disc_files(path)
        for name, file in disc.items():
            stat = file.stat()
            out[f"{key}:{name}"] = [stat.st_size, stat.st_mtime_ns]
    return out


def quoted(path):
    need('"' not in str(path) and "\n" not in str(path), f"{path} has a quote in it")
    return f'"{path}"'


def drive_lines(drives, args, run):
    """The [drives] lines, and the folders to copy first."""
    lines, copies = [], []
    for letter, drive in sorted(drives.items()):
        source, options = args[drive_args(drive)[0]], drive.get("options", "")
        cdrom = options.startswith("cdrom")
        if isinstance(drive["arg"], list):
            # The discs in order, the first in at power-on: a "swap"
            # event puts the next in, as Ctrl+F4 does.
            discs = [args[key] for key in drive["arg"]]
            for disc in discs:
                need(
                    disc.is_file() and disc.suffix.lower() in CD_IMAGES,
                    f"drive {letter}: {disc.name} isn't an .iso, .cue, .b5t, .b6t or .mds",
                )
            line = " ".join(quoted(disc) for disc in discs)
        elif drive["how"] == "read-only" and source.is_file():
            need(
                cdrom and source.suffix.lower() in CD_IMAGES,
                f"drive {letter}: only a folder or a supported CD image with cdrom is allowed",
            )
            line = quoted(source)
        else:
            need(source.is_dir(), f"drive {letter}: {source.name} isn't a folder")
            if drive["how"] == "overlay":
                line = f"{quoted(source)} -overlay {quoted(run / f'overlay-{letter}')}"
            elif drive["how"] == "copy":
                copies.append((source, run / f"copy-{letter}"))
                line = quoted(run / f"copy-{letter}")
            else:
                line = quoted(source) + ("" if cdrom else " -ro")
        lines.append(f"{letter}={line} {options}".rstrip())
    return lines, copies


def write_config(text, lines, args, run, no_roms=None):
    """The run's configuration: what the runner sets, before [autoexec].
    The ROMs' folders are written without quotes, which the emulator
    would keep as part of a relative path (expand_host_path in
    src/mount.rs, #3412). Without a ROM's --arg, its folder is
    `no_roms`, an empty folder, by default the run's."""
    added = ["[drives]", *lines, "[shell]", "save_history=false", "[emulator]"]
    added += [f"capture_dir={quoted(run / 'capture')}", "[sound]"]
    no_roms = no_roms or run / "no-roms"
    for rom in ROMS:
        path = str(args.get(rom, no_roms))
        need(path == path.strip() and quoted(path), f"{path} can't be a ROMs' folder")
        added.append(f"{rom}={path}")
    out, done = [], False
    for line in text.splitlines():
        if not done and section_name(line) == "autoexec":
            out += added
            done = True
        out.append(line)
    with open(run / "run.conf", "x", encoding="utf-8", newline="\n") as file:
        file.write("\n".join(out) + "\n")


def emulator_folder(exe):
    """The emulator's own folder (crates/hostdirs/src/lib.rs)."""
    if (exe.parent / "rust-dos.conf").is_file():
        return exe.parent
    if sys.platform == "win32":
        base = os.environ.get("APPDATA")
    elif sys.platform == "darwin":
        base = pathlib.Path.home() / "Library/Application Support"
    else:
        # The emulator's `dirs` crate doesn't take a relative one.
        base = os.environ.get("XDG_CONFIG_HOME", "")
        base = base if os.path.isabs(base) else pathlib.Path.home() / ".config"
    return pathlib.Path(base) / "rust-dos" if base else None


def loaded_sdl(pid):
    """The paths of the SDL libraries the process has loaded, or None if
    they can't be listed here."""
    if sys.platform.startswith("linux"):
        maps = pathlib.Path(f"/proc/{pid}/maps").read_text().splitlines()
        paths = {line.split(None, 5)[5] for line in maps if len(line.split(None, 5)) == 6}
    elif sys.platform == "win32":
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.restype = ctypes.c_void_p
        for name in ("K32EnumProcessModules", "K32GetModuleFileNameExW", "CloseHandle"):
            getattr(kernel, name).argtypes = None
        process = ctypes.c_void_p(kernel.OpenProcess(0x0410, False, pid))
        if not process:
            return None
        modules, used = (ctypes.c_void_p * 1024)(), ctypes.c_ulong()
        listed = kernel.K32EnumProcessModules(
            process, modules, ctypes.sizeof(modules), ctypes.byref(used)
        )
        paths, buffer = set(), ctypes.create_unicode_buffer(32768)
        for module in modules[: used.value // ctypes.sizeof(ctypes.c_void_p)] if listed else ():
            if kernel.K32GetModuleFileNameExW(process, ctypes.c_void_p(module), buffer, 32768):
                paths.add(buffer.value)
        kernel.CloseHandle(process)
    else:
        return None
    sdl = sorted(p for p in paths if re.match(r"(lib)?SDL3", os.path.basename(p), re.I))
    return sdl or None


def at_path(value, path):
    for key in path.split("."):
        need(isinstance(value, dict) and key in value, f"there is no {path}", Incomplete)
        value = value[key]
    return value


class Server:
    """The debug server of the emulator that this run started."""

    def __init__(self, child, address, deadline, allowed=()):
        self.child, self.address, self.deadline = child, address, deadline
        self.allowed = tuple(allowed)

    def unexpected(self, warnings):
        """The warnings that no --allow-warning names."""
        return unexpected(warnings, self.allowed)

    def left(self, most=60.0):
        need(self.child.poll() is None, "the emulator ended by itself", Incomplete)
        left = self.deadline - time.monotonic()
        need(left > 0, "the run took longer than --limit", Incomplete)
        return min(left, most)

    def ask(self, method, path, body=None, kind="application/json", late=False):
        """A reply of the expected type. With `late`, None for a 504."""
        data = None if body is None else json.dumps(body)
        # The extra second lets left() say that --limit has passed.
        link = http.client.HTTPConnection(self.address, timeout=self.left() + 1)
        try:
            link.request(method, path, data, {"Content-Type": "application/json"})
            reply = link.getresponse()
            content = reply.read()
        except (OSError, http.client.HTTPException) as error:
            self.left()
            raise Incomplete(f"{method} {path}: {error!r}") from None
        finally:
            link.close()
        if late and reply.status == 504:
            return None
        got = reply.headers.get_content_type()
        need(
            reply.status == 200 and got == kind,
            f"{method} {path}: {reply.status} {got}: {content[:300]!r}",
            Incomplete,
        )
        if kind != "application/json":
            return content
        try:
            return json.loads(content)
        except ValueError:
            raise Incomplete(f"{method} {path}: the reply isn't JSON") from None

    def state(self, action, body):
        """POST /api/state/ACTION (save or load): its status and reply.
        The request answers once the save or load is over, which can take
        minutes, and gives up after 10 with a 504 while the emulator can
        still finish (docs/llm-debugging.md, "Save states"; #2383). After
        a 504, the machine answers again once it is over, and the
        journal's state_saved entry with this request's X-Request-Id
        says that a save went through. A load's reply can't be read
        again, so a load that got a 504 counts as refused."""
        request = f"run-py-{os.getpid()}-{time.monotonic_ns()}"
        link = http.client.HTTPConnection(self.address, timeout=self.left(660.0) + 1)
        try:
            headers = {"Content-Type": "application/json", "X-Request-Id": request}
            link.request("POST", f"/api/state/{action}", json.dumps(body), headers)
            reply = link.getresponse()
            content = reply.read()
        except (OSError, http.client.HTTPException) as error:
            self.left()
            raise Incomplete(f"POST /api/state/{action}: {error!r}") from None
        finally:
            link.close()
        try:
            answer = json.loads(content)
        except ValueError:
            answer = {"error": content[:300].decode("utf-8", "replace")}
        if reply.status != 504 or action != "save":
            return reply.status, answer
        while self.ask("GET", "/api/status", late=True) is None:
            pass
        entries = self.ask("GET", "/api/journal?after=0&type=state_saved&limit=1000")
        found = [
            entry
            for entry in entries.get("entries") or ()
            if isinstance(entry, dict) and entry.get("request_id") == request
        ]
        return (200, found[0]) if found else (504, answer)

    def wait(self, query, until=None):
        """The stop that the query waits for."""
        while True:
            if until is not None:
                need(time.monotonic() < until, "the breakpoint took longer than host_s", Incomplete)
            stop = self.ask("GET", f"/api/control/wait?{query}timeout_ms=2000", late=True)
            if stop is not None:
                return stop

    def now(self):
        """The paused machine's status, its emulated ns and its count."""
        status = self.ask("GET", "/api/status")
        need(status.get("paused") is True, "the machine isn't paused", Incomplete)
        need(status.get("deterministic"), "the run isn't deterministic", Incomplete)
        # A warning says the run isn't set up as the plan meant: a line of
        # the configuration that couldn't be used, a folder that can't be
        # read. A build from before /api/status had them has none here.
        warned = self.unexpected(status.get("warnings") or [])
        need(not warned, f"the emulator warns: {warned[0] if warned else ''}", Incomplete)
        ns, icount = at_path(status, "activity.emulated_ns"), at_path(status, "icount")
        need(type(ns) is int and type(icount) is int, "the status has no time", Incomplete)
        return status, ns, icount

    def waits_met(self, cursor):
        """The journal's wait_met entries after `cursor`, and the next
        cursor. A cursor whose entries are gone is refused (410)."""
        reply = self.ask("GET", f"/api/journal?after={cursor}&type=wait_met&limit=1000")
        entries, after = reply.get("entries"), reply.get("next")
        good = isinstance(entries, list) and type(after) is int and len(entries) < 1000
        need(good, f"the journal's wait_met entries: {str(reply)[:300]}", Incomplete)
        return entries, after

    def locks(self):
        reply = self.ask("GET", "/api/memory?addr=phys:417&len=1&format=json")
        need(
            isinstance(reply.get("hex"), str) and re.fullmatch("[0-9A-F]{2}", reply["hex"]),
            "the lock byte can't be read",
            Incomplete,
        )
        return int(reply["hex"], 16)


def clear_locks(server):
    """Turn the locks off at the startup pause, and say when."""
    _, before, _ = server.now()
    byte = server.locks()
    body = {"addr": "phys:417", "hex": f"{byte & ~LOCKS:02X}", "expect": f"{byte:02X}"}
    server.ask("PUT", "/api/memory", body)
    need(not server.locks() & LOCKS, "the locks are still on", Incomplete)
    _, after, _ = server.now()
    need(before == after, "emulated time passed at the startup pause", Incomplete)
    return after


def end_peak_window(server):
    """The status, read with the audio peak set back to 0 in the same
    step, so that the next stop's peak counts from here."""
    return server.ask("GET", "/api/status?reset_peak=true")


def peak_reset(status):
    """How the emulator sets the audio peak back to 0: "on_request",
    or "every_read" for a build from before reset_peak, which does at
    every /api/status and ignores the parameter."""
    audio = status.get("audio")
    on_request = isinstance(audio, dict) and audio.get("peak_reset") == "on_request"
    return "on_request" if on_request else "every_read"


def check_glide(status, files, folder, where="files.json"):
    """The Glide overlay that the card would use, checked."""
    card = at_path(status, "video.voodoo")
    name = GLIDE.get(card["model"]) if card else None
    if name is None:
        return None
    need(name in files.get("glide", {}), f"{where} has no glide {name}", Incomplete)
    need(folder is not None, "the emulator's own folder is unknown", Incomplete)
    got, expected = hash_file(folder / name), files["glide"][name]
    need(got == expected, f"{name} is {got}, not {expected}", Incomplete)
    return {name: got}


def stop_at_time(server, ms, now_ns):
    need(now_ns < ms * MS, f"stop {ms} had already passed at {now_ns} ns", Incomplete)
    op = at_path(server.ask("POST", "/api/control/resume", {"until_ms": ms}), "op")
    reason = server.wait(f"op={op}&").get("reason")
    need(reason == "time", f"stop {ms}: the machine stopped for {reason!r}", Incomplete)
    status, ns, icount = server.now()
    need(ns >= ms * MS, f"stop {ms} was early: {ns} ns", Incomplete)
    need(ns <= (ms + LATE_MS) * MS, f"stop {ms} was over {LATE_MS} ms late: {ns} ns", Incomplete)
    return status, ns, icount


def stop_at_code(server, spot, now_ns):
    need(now_ns < spot["limit_ms"] * MS, "the breakpoint's limit has passed", Incomplete)
    until = time.monotonic() + spot["host_s"]
    addr = f"lin:{spot['lin']}"
    size = len(spot["code"]) // 2
    code = server.ask("GET", f"/api/memory?addr={addr}&len={size}&format=json").get("hex")
    need(
        isinstance(code, str) and code.replace(" ", "") == spot["code"],
        f"the code at {addr} is {code}",
        Incomplete,
    )
    before = server.ask("GET", "/api/breakpoints").get("breakpoints")
    need(before == [], "there is another breakpoint", Incomplete)
    server.ask("POST", "/api/breakpoints", {"addr": addr, "once": True})
    reply = server.ask("POST", "/api/control/resume", {"until_ms": spot["limit_ms"]})
    stop = server.wait(f"op={at_path(reply, 'op')}&", until)
    if stop.get("reason") == "time":
        server.ask("DELETE", f"/api/breakpoints?addr={addr}")
    left = server.ask("GET", "/api/breakpoints").get("breakpoints")
    reason = stop.get("reason")
    need(reason == "breakpoint", f"{addr}: the machine stopped for {reason!r}", Incomplete)
    need(left == [], "the breakpoint is still there after its hit", Incomplete)
    registers = at_path(stop, "registers")
    base = int(at_path(registers, "system.segments.cs.base"), 16)
    at = (base + int(at_path(registers, "eip"), 16)) & 0xFFFF_FFFF
    need(at == int(spot["lin"], 16), f"the machine stopped at {at:08X}, not {addr}", Incomplete)
    return server.now()


def check_inputs(server, inputs, last):
    """Save when the inputs were delivered. All are by the last stop. An
    input that failed (a wait that timed out) stops the run."""
    for entry in inputs:
        if entry["delivered_ns"] is None:
            op = server.ask("GET", f"/api/ops/{entry['op']}")
            need(
                op.get("state") != "failed",
                f"the input of stop {entry['stop']} failed: {op.get('error')}",
                Incomplete,
            )
            if op.get("state") == "done":
                need(
                    at_path(op, "end.type") == "input_delivered",
                    "the input's end isn't its delivery",
                    Incomplete,
                )
                entry["delivered_ns"] = at_path(op, "end.emu_ns")
        need(
            entry["delivered_ns"] is not None or not last,
            f"the input of stop {entry['stop']} wasn't delivered",
            Incomplete,
        )


def stop_after_wait(server, after, now_ns, met, inputs):
    """Stop `after` (a stop's "after") the wait it names. Returns what
    stop_at_time does, and the stop's time in ms."""
    label, plus, limit = after["wait"], after["ms"], after["limit_ms"]
    where = f"the stop after {label!r}"
    need(now_ns < limit * MS, f"{where}: its limit had passed at {now_ns} ns", Incomplete)
    if label in met:
        # It was met before the stop before this one.
        target = met[label]["ns"] // MS + plus
        need(target <= limit, f"{where}: {target} ms is after its limit", Incomplete)
        return (*stop_at_time(server, target, now_ns), target)
    body = {"until_wait": label, "after_ms": plus, "until_ms": limit}
    op = at_path(server.ask("POST", "/api/control/resume", body), "op")
    stop = server.wait(f"op={op}&")
    reason = stop.get("reason")
    if reason == "wait" and at_path(stop, "wait.met") is not True:
        # Its input failed: check_inputs gives the emulator's error.
        check_inputs(server, inputs, False)
        raise Incomplete(f"the wait {label!r} timed out, or its input was dropped")
    why = f"the wait wasn't met by then, or less than {plus} ms before"
    need(reason != "time", f"{where} didn't come by {limit} ms: {why}", Incomplete)
    need(reason == "wait", f"{where}: the machine stopped for {reason!r}", Incomplete)
    ended = at_path(stop, "wait.ended_ns")
    need(type(ended) is int, f"{where}: the stop has no time for the wait", Incomplete)
    target = ended // MS + plus
    status, ns, icount = server.now()
    need(ns >= max(target * MS, ended), f"{where} was early: {ns} ns", Incomplete)
    in_time = ns <= (target + LATE_MS) * MS
    need(in_time, f"{where} was over {LATE_MS} ms late: {ns} ns", Incomplete)
    return status, ns, icount, target


def plan_waits(plan):
    """{label: the number of the stop whose input has the wait}."""
    return {
        event["label"]: number
        for number, stop in enumerate(plan["stops"])
        for event in stop.get("input", ())
        if isinstance(event, dict) and event.get("type") in WAITS
    }


def read_waits(server, waits, result, cursor):
    """Save the waits met since `cursor`. Returns the next cursor."""
    entries, cursor = server.waits_met(cursor)
    for entry in entries:
        label = entry.get("label")
        need(label in waits, f"a wait that the plan hasn't: {label!r}", Incomplete)
        twice = any(wait["label"] == label for wait in result["waits"])
        need(not twice, f"the wait {label!r} was met twice", Incomplete)
        saved = {"label": label, "stop": waits[label], "event": entry.get("event")}
        saved |= {"ns": entry.get("emu_ns"), "icount": entry.get("icount")}
        saved["waited_ms"] = entry.get("waited_ms")
        good = all(type(saved[key]) is int for key in ("ns", "icount", "waited_ms"))
        need(good, f"the wait_met entry of {label!r}: {entry}", Incomplete)
        result["waits"].append(saved)
    return cursor


# The fields of a mouse event that move the pointer.
MOVE_FIELDS = ("x", "y", "dx", "dy", "coords")


def settled(events, settle):
    """The events, with each click or down that moves the pointer and
    gives no settle_ms of its own sent as the move, a wait of `settle`
    ms (the plan's click_settle_ms) if that isn't 0, and the press with
    no move. The debug server would let the pointer rest 50 ms before
    such a press by itself, and builds from before it did refuse
    settle_ms. Split this way, the input is the same on both."""
    out = []
    for event in events:
        if (
            not isinstance(event, dict)
            or event.get("type") != "mouse"
            or event.get("action") not in ("click", "down")
            or "settle_ms" in event
            or not any(key in event for key in ("x", "dx", "dy"))
        ):
            out.append(event)
            continue
        move = {key: value for key, value in event.items() if key in MOVE_FIELDS}
        out.append({"type": "mouse", "action": "move", **move})
        if settle:
            out.append({"type": "wait", "ms": settle})
        out.append({key: value for key, value in event.items() if key not in MOVE_FIELDS})
    return out


class Unusable(Exception):
    """The cached state can't be used, after the emulator has started:
    the run starts again from power-on, with new copies of the drives."""


class StateCache:
    """The local cache of save states (docs/test-resources.md, "Save
    states"). One state of a scene sits in FOLDER/KEY/host-HOST: KEY is
    the hash of everything the rules list that the runner knows before
    the emulator starts, HOST that of the SDL libraries it loaded and,
    where OpenGL draws, the GPU and its driver. A state is made in a
    folder tmp-* beside it and renamed to host-* in one step, once a
    fresh emulator has loaded it and played on to the next stop as the
    plan did. A run never writes in a host-* folder."""

    def __init__(self, folder, plan, setup, at, key, context):
        self.folder, self.plan, self.setup, self.at = folder, plan, setup, at
        self.key = key
        self.hash = text_hash(json.dumps(key, sort_keys=True))
        self.context = context  # What a check of a new state needs.
        self.host = None
        self.entry = None  # The host-* folder of the state to load.
        self.making = False  # Whether this run saves a state.
        self.tmp = None
        self.record = None
        self.why = None  # Why the run didn't use or keep a state.
        self.used = False
        self.made = False
        self.blocked = False  # The state didn't fit: play from power-on.

    def drives(self):
        """{letter: how} of the plan's writable folder drives."""
        return {
            letter: drive["how"]
            for letter, drive in self.plan["drives"].items()
            if drive["how"] in ("overlay", "copy")
        }

    def host_of(self, server, status):
        """The hash of the host's part of the state, or None with
        self.why when it can't be checked."""
        sdl = loaded_sdl(server.child.pid)
        if not sdl:
            self.why = "the SDL libraries the emulator loaded can't be listed here"
            return None
        host = {"sdl": {os.path.basename(p): hash_file(p) for p in sdl}}
        if draws_with_opengl(self.plan["setups"][self.setup]):
            display = status.get("display")
            if not isinstance(display, str) or not display:
                self.why = "OpenGL draws, and the status doesn't name the GPU and its driver"
                return None
            host["display"] = display
        return text_hash(json.dumps(host, sort_keys=True)), host

    def start(self, server, status, run):
        """At the startup pause: whether a state fits and is loaded next.
        Otherwise, whether this run makes one."""
        if self.blocked:
            return False
        found = self.host_of(server, status)
        if found is None:
            return False
        self.host, host = found
        entry = self.folder / self.hash / f"host-{self.host}"
        record = None
        try:
            record = read_json(entry / "record.json")
        except (Refused, OSError):
            pass
        if (
            isinstance(record, dict)
            and record.get("key") == self.key
            and record.get("host") == host
            and record.get("stop") == self.at
        ):
            self.entry, self.record = entry, record
            return True
        if entry.exists() or self.why:
            # A state that doesn't fit is kept as it is.
            self.why = self.why or f"{entry.name} doesn't fit and is left as it is"
            return False
        self.making = True
        self.record = {"key": self.key, "host": host, "stop": self.at}
        return False

    def load(self, server, run, result):
        """Load the state with the checks on, and take what the run had
        before it from its record. Returns the machine's status."""
        try:
            body = load_body(self.entry, self.drives(), self.context, run)
        except OSError as error:
            raise Unusable(f"the state's drives can't be copied: {error}") from None
        code, reply = server.state("load", body)
        if code != 200:
            raise Unusable(f"the load was refused: {code} {str(reply.get('error'))[:300]}")
        if reply.get("unchecked"):
            raise Unusable(f"the load left drives unchecked: {reply['unchecked']}")
        cleared = cleared_by_load(reply)
        if cleared:
            raise Unusable(f"the load cleared what the run had set: {cleared}")
        status, ns, icount = server.now()
        if (ns, icount) != (self.record["ns"], self.record["icount"]):
            raise Unusable(f"the state is at {ns} ns, {icount}, not as recorded")
        for name in ("locks_cleared_ns",):
            result["same"][name] = self.record[name]
        result["inputs"] = [dict(entry) for entry in self.record["inputs"]]
        result["waits"] = [dict(entry) for entry in self.record["waits"]]
        result["stops_before"] = [dict(entry) for entry in self.record["stops_before"]]
        result["same"]["start"] = {"state_at": self.at}
        self.used = True
        return status, ns, icount

    def save(self, server, run, result, stop):
        """At the stop of the save, before its input: save the state in a
        new tmp-* folder, with copies of the drives. `stop` is what the
        run saved of that stop."""
        self.making = False
        undelivered = [e["stop"] for e in result["inputs"] if e["delivered_ns"] is None]
        if undelivered:
            self.why = f"the input of stop {undelivered[0]} wasn't delivered by the save"
            return
        pending = set(plan_waits(self.plan)) - {wait["label"] for wait in result["waits"]}
        pending = {label for label in pending if plan_waits(self.plan)[label] < self.at}
        if pending:
            self.why = f"the wait {sorted(pending)[0]!r} wasn't met by the save"
            return
        try:
            (self.folder / self.hash).mkdir(parents=True, exist_ok=True)
            self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="tmp-", dir=self.folder / self.hash))
        except OSError as error:
            self.why = f"the cache can't be written: {error}"
            return
        body = {"path": str(self.tmp / "scene.state"), "strict_match": True, "check_files": True}
        code, reply = server.state("save", body)
        if code != 200:
            self.why = f"the save failed: {code} {str(reply.get('error'))[:300]}"
            return
        try:
            for letter, how in self.drives().items():
                if how == "copy":
                    shutil.copytree(run / f"copy-{letter}", self.tmp / "copies" / letter)
        except OSError as error:
            # keep() and the end of the run delete the folder.
            self.why = f"the drives can't be copied into the cache: {error}"
            return
        self.record |= {"ns": stop["ns"], "icount": stop["icount"]}
        # A stop after a wait: what a run from the state saves of it.
        fields = ("after", "target_ms")
        self.record["at_stop"] = {key: stop[key] for key in fields if key in stop}
        self.record["locks_cleared_ns"] = result["same"]["locks_cleared_ns"]
        self.record["inputs"] = [dict(entry) for entry in result["inputs"]]
        self.record["waits"] = [dict(entry) for entry in result["waits"]]
        # What compare.py needs of the stops a run from the state skips:
        # whether each counts from a wait.
        before = result["stops"][: self.at]
        self.record["stops_before"] = [
            {"after": s["after"]} if "after" in s else {} for s in before
        ]
        self.making = True

    def check_point(self, server, ns, icount):
        """At the stop after the save: what a fresh emulator that loads
        the state has to reach there."""
        picture = server.ask("GET", "/api/screenshot", kind="image/png")
        self.record["check"] = {"ns": ns, "icount": icount, "picture": bytes_hash(picture)}
        self.making = False

    def keep(self, check):
        """After a complete run that saved a state: check it in a fresh
        emulator (`check`, which gives (ns, icount, picture) at the stop
        after the save), then put it in the cache in one step. A failure
        here costs the state and leaves the run as complete as it was."""
        try:
            self.put(check)
        except (OSError, Refused, Incomplete) as error:
            self.why = f"the new state can't be kept: {error}"
        finally:
            self.discard()

    def put(self, check):
        """keep's check of the state, and its rename into the cache."""
        if self.tmp is None or "check" not in self.record:
            return
        got = check(self)
        want = self.record["check"]
        if got[0] is None:
            self.why = f"the check of the new state failed: {got[2]}"
            return
        if got != (want["ns"], want["icount"], want["picture"]):
            self.why = f"a load of the new state reached {got[:2]}, not {want}"
            return
        verify = self.tmp / "check"
        if verify.exists():
            remove(verify)
        write_json(self.tmp / "record.json", self.record)
        target = self.folder / self.hash / f"host-{self.host}"
        # A virus scanner can hold the new files for a while, as in
        # rename().
        for attempt in range(20):
            if target.exists():
                self.why = f"{target.name} was made by another run first"
                return
            try:
                self.tmp.rename(target)
                break
            except OSError as error:
                if attempt == 19:
                    raise
                time.sleep(0.5)
        self.tmp, self.made = None, True

    def discard(self):
        """Delete this run's unfinished state, if any. One that can't be
        deleted is left, and `why` says so: no other run touches it."""
        if self.tmp is not None:
            try:
                remove(self.tmp)
            except Incomplete as error:
                self.why = f"{self.why}; {error}" if self.why else str(error)
            self.tmp = None

    def summary(self):
        return {
            "state_at": self.at,
            "used": self.used,
            "made": self.made,
            "why": self.why,
        }


def text_hash(text):
    state = new_hash()
    state.update(text.encode())
    return state.hexdigest()


def bytes_hash(data):
    state = new_hash()
    state.update(data)
    return state.hexdigest()


def cleared_by_load(reply):
    """What a strict load's "debugger_reset" says it cleared: breakpoints,
    queued input, held keys, a stop under way and the like. A run loads
    at the startup pause, before it has set any, so anything here means
    the machine isn't where the run thinks. Returns the names, or the
    reply's value when it isn't the object that lists them."""
    reset = reply.get("debugger_reset")
    if not isinstance(reset, dict):
        return [repr(reset)]
    return sorted(name for name, value in reset.items() if value)


def load_body(entry, drives, context, run):
    """The body of the load of the state in `entry` into the run in
    `run`: each plain folder drive's folder, a new folder of the run for
    each overlay, and each copied drive's folder, copy-X, which the run
    mounted and which now gets the state's copy in place of its own. A
    strict-match load compares the folder it takes with the one mounted,
    so it has to be that one. No program has run yet to hold its files."""
    folders, overlays = dict(context["folders"]), {}
    for letter, how in drives.items():
        if how == "overlay":
            overlays[letter] = str(run / f"state-overlay-{letter}")
        else:
            copy = run / f"copy-{letter}"
            shutil.rmtree(copy)
            shutil.copytree(entry / "copies" / letter, copy)
            folders[letter] = str(copy)
    body = {"path": str(entry / "scene.state"), "strict_match": True, "check_files": True}
    return body | {"folders": folders, "overlays": overlays}


def play(server, plan, setup, files, folder, run, result, where="files.json", cache=None):
    """Play the plan's stops, and save each in `result`. With `cache`
    (a StateCache), start from its state where it has one that fits, and
    save one where it hasn't."""
    start = server.wait("")
    need(start.get("reason") == "startup", "there was no startup pause", Incomplete)
    status, ns, _ = server.now()
    result["deterministic"] = True
    first, loaded = 0, False
    if cache is not None and cache.start(server, status, run):
        # The machine is at the stop of the save, before its input.
        status, ns, icount = cache.load(server, run, result)
        first, loaded = cache.at, True
    else:
        result["same"]["locks_cleared_ns"] = clear_locks(server)
    result["same"]["glide"] = check_glide(status, files, folder, where)
    # The first stop's peak counts from the startup pause.
    resets = result["audio_peak_reset"] = peak_reset(end_peak_window(server))
    path, value = plan["setups"][setup]["renderer"]
    waits, cursor = plan_waits(plan), 0
    for number, stop in enumerate(plan["stops"]):
        if number < first:
            continue
        last = number == len(plan["stops"]) - 1
        target = None
        if not (loaded and number == first):  # The load reached that one.
            status, ns, icount, target = reach(server, stop, ns, result)
        if waits:
            cursor = read_waits(server, waits, result, cursor)
        got = at_path(status, path)
        need(got == value, f"stop {number}: {path} is {got!r}, not {value!r}", Incomplete)
        saved = {"planned_ms": stop.get("ms"), "ns": ns, "icount": icount}
        if target is not None:
            saved["after"] = {"wait": stop["after"]["wait"], "ms": stop["after"]["ms"]}
            saved["target_ms"] = target
        if loaded and number == first:
            saved |= cache.record["at_stop"]
        if "shot" in stop:
            picture = server.ask("GET", "/api/screenshot", kind="image/png")
            saved["shot"] = f"{stop['shot']}.png"
            with open(run / saved["shot"], "xb") as file:
                file.write(picture)
        answers = {request: server.ask("GET", request) for request in result["answers"]}
        saved["answers"] = f"answers-{number:03}.json"
        write_json(run / saved["answers"], answers)
        # The read that ends the stop's window, after everything else
        # in its pause. A build that sets the peak back to 0 at every
        # read had its window end at the stop's first status.
        ending = end_peak_window(server)
        if plan["setups"][setup].get("audio_peak"):
            read = ending if resets == "on_request" else status
            peak = saved["audio_peak"] = at_path(read, "audio.peak")
            good = type(peak) is int and 0 <= peak <= 32768
            need(good, f"stop {number}: audio.peak is {peak!r}", Incomplete)
        check_inputs(server, result["inputs"], last)
        if cache is not None and cache.making:
            if number == cache.at:
                cache.save(server, run, result, saved)
            elif number == cache.at + 1:
                cache.check_point(server, ns, icount)
        if "input" in stop:
            body = {"events": settled(stop["input"], plan.get("click_settle_ms", 0))}
            reply = server.ask("POST", "/api/input/batch?wait=false", body)
            need(reply.get("held") is True, f"stop {number}: the input wasn't held", Incomplete)
            result["inputs"].append(
                {"stop": number, "op": at_path(reply, "op"), "sent_ns": ns, "delivered_ns": None}
            )
        result["stops"].append(saved)
    need(not server.locks() & LOCKS, "Caps Lock or Num Lock is on at the end", Incomplete)
    check_glide(status, files, folder, where)
    sdl = loaded_sdl(server.child.pid)
    result["same"]["sdl"] = {os.path.basename(p): hash_file(p) for p in sdl} if sdl else "unknown"


def reach(server, stop, ns, result):
    """Run on from `ns` to the plan's `stop`, of any kind. Returns its
    status, time and count, and for a stop after a wait the time in ms
    that it counts to (else None). The waits met and inputs sent so far
    are in `result`."""
    if "break" in stop:
        return (*stop_at_code(server, stop["break"], ns), None)
    if "after" in stop:
        met = {wait["label"]: wait for wait in result["waits"]}
        return stop_after_wait(server, stop["after"], ns, met, result["inputs"])
    return (*stop_at_time(server, stop["ms"], ns), None)


def spawn(command, env, run):
    """Start the emulator. Its output goes to a new file of the run."""
    with open(run / "output.txt", "xb") as out:
        return subprocess.Popen(
            command,
            cwd=run,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=subprocess.STDOUT,
        )


def warning_lines(text):
    """The warnings in the emulator's output: lines such as
    "[CONFIG] Warning: ...", a tag with no space in it, then "Warning: "
    (`is_warning` in src/bus.rs)."""
    return re.findall(r"^\[[^\]\s]+\] Warning: .*$", text, re.M)


def unexpected(warnings, allowed):
    """The `warnings` that no text of `allowed` (--allow-warning) is in."""
    return [w for w in warnings if not any(a in w for a in allowed)]


def find_server(child, run, deadline, allowed=()):
    """Wait for the address that the emulator prints."""
    server = Server(child, None, deadline, allowed)
    while True:
        server.left()
        text = (run / "output.txt").read_text(encoding="utf-8", errors="replace")
        found = re.search(r"listening on http://(127\.0\.0\.1:\d+)/", text)
        if found:
            warned = server.unexpected(warning_lines(text))
            need(not warned, "the emulator warns: see output.txt", Incomplete)
            server.address = found[1]
            return server
        time.sleep(0.05)


def stop_child(child, server):
    """Ask this run's emulator to quit, or end it through its handle.
    Returns whether it was still running and quit when asked."""
    if child.poll() is not None:
        return False
    asked = False
    if server is not None:
        try:
            server.deadline = time.monotonic() + 30
            asked = server.ask("POST", "/api/control/quit", {}).get("shutting_down") is True
        except Exception:  # Whatever the reply is, end the emulator below.
            pass
    try:
        if asked:
            return child.wait(30) == 0
    except subprocess.TimeoutExpired:
        pass
    child.terminate()
    try:
        child.wait(10)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()
    return False


def environment(setup, workers):
    """The emulator's environment, and what the run set in it, with None
    for what it left out."""
    env = {
        key: value
        for key, value in os.environ.items()
        if key.upper() in KEPT_ENV or not key.upper().startswith(("RUST_DOS_", "SDL_"))
    }
    added = {"RUST_DOS_VOODOO_THREADS": None if workers == "default" else "0"}
    if setup["window"] == "none":
        added["SDL_VIDEO_DRIVER"] = "dummy"
    elif setup["renderer"] == ["video.toadforce.renderer", "OpenGL"]:
        # Builds before #4948 need it for a ToadForce on OpenGL.
        added["RUST_DOS_TOADFORCE_GL_DETERMINISTIC"] = "1"
    return {**env, **{key: value for key, value in added.items() if value is not None}}, added


def remove(run):
    """Delete the run's folder. A virus scanner can hold its files for a
    while after the emulator has ended."""
    for attempt in range(20):
        try:
            shutil.rmtree(run)
            return
        except OSError as error:
            if attempt == 19:
                raise Incomplete(f"{run} can't be deleted: {error}") from None
            time.sleep(0.5)


def rename(run, target):
    """Rename the run's folder. A virus scanner can hold it for a while."""
    for attempt in range(20):
        try:
            need(not target.exists(), f"{target} exists", Incomplete)
            run.rename(target)
            return
        except OSError as error:
            if attempt == 19:
                raise Incomplete(f"{run} can't be renamed to {target}: {error}") from None
            time.sleep(0.5)


def draws_with_opengl(setup):
    """Whether the host's GPU draws the setup's 3D card, by the renderer
    that every stop checks. Its pixels are in the states then."""
    path, value = setup["renderer"]
    if path.endswith(".opengl"):
        return value is True
    return str(value).lower() == "opengl"


def scene_files(plan_path):
    """The list of the scene's files: X.files.json for X.plan.json (or
    X.json) when there is one, and the folder's files.json otherwise."""
    name = plan_path.name
    scene = name.removesuffix(".plan.json") if name.endswith(".plan.json") else plan_path.stem
    own = plan_path.parent / f"{scene}.files.json"
    return own if own.is_file() else plan_path.parent / "files.json"


def run_plan(options):
    plan_path, exe = options.plan.resolve(), options.exe.resolve()
    work = options.work.resolve()
    need(NAME.fullmatch(options.name) and options.name != "run", "--name isn't a name")
    need(options.limit > 0, "--limit isn't above 0")
    need(exe.is_file(), f"--exe {exe} isn't a file")
    need(work.is_dir(), f"--work {work} isn't a folder")
    for folder in (work, *work.parents):
        need(not (folder / ".git").exists(), f"--work is in the checkout {folder}")
    run, target = work / "run", work / options.name
    need(not target.exists(), f"{target} exists")
    args = {}
    for text in options.arg:
        key, equals, path = text.partition("=")
        need(equals and path and NAME.fullmatch(key), f"--arg {text} isn't KEY=PATH")
        need(key not in args, f"--arg {key} is given twice")
        args[key] = pathlib.Path(path).resolve()
        need(args[key].exists(), f"--arg {key}: {args[key]} doesn't exist")
        need(
            work != args[key] and args[key] not in work.parents and work not in args[key].parents,
            f"--work and --arg {key} are in each other",
        )
    plan = read_json(plan_path)
    check_plan(plan, options.setup)
    used = {key for drive in plan["drives"].values() for key in drive_args(drive)}
    for key in used:
        need(key in args, f"--arg {key}=PATH is missing")
    for key in args:
        need(key in used or key in ROMS, f"the plan doesn't use --arg {key}")
    conf_path = plan_path.parent / f"{options.setup}.conf"
    files_path = scene_files(plan_path)
    need(conf_path.is_file(), f"{conf_path} is missing")
    try:
        text = conf_path.read_text(encoding="utf-8")
    except ValueError as error:
        raise Refused(f"{conf_path}: {error}") from None
    check_config(text, plan["setups"][options.setup]["window"])
    files = read_json(files_path)
    tools = {"exe": exe, "runner": pathlib.Path(__file__).resolve(), "plan": plan_path}
    tools |= {"config": conf_path, "files": files_path}
    hashes = {name: hash_file(path) for name, path in tools.items()}
    inputs, before = check_files(files, args, files_path.name), listing(args)
    env, added = environment(plan["setups"][options.setup], options.voodoo_workers)
    run_ = types.SimpleNamespace(
        options=options, plan=plan, exe=exe, args=args, text=text, tools=tools,
        hashes=hashes, files=files, files_path=files_path, inputs=inputs, before=before,
        env=env, added=added, run=run, target=target,
    )
    run_.cache = state_cache(run_, work)
    try:
        try:
            result = attempt(run_)
        except Unusable as error:
            # The state didn't fit after all. Start again from power-on,
            # with new copies, and leave the state as it is.
            run_.cache.why, run_.cache.blocked = str(error), True
            remove(run)
            result = attempt(run_)
        if result["status"] == "complete" and run_.cache is not None:
            run_.cache.keep(lambda cache: check_state(run_, cache))
    finally:
        if run_.cache is not None:
            run_.cache.discard()
    if run_.cache is not None:
        result["cache"] = run_.cache.summary()
    checks = ("wait_frame", "wait_text")
    result["screens_checked"] = sum(w["event"] in checks for w in result["waits"])
    return finish(run_, result), result["screens_checked"]


def state_cache(run_, work):
    """The run's StateCache, or None when it has no stop to save at or no
    cache folder (docs/test-resources.md, "Save states")."""
    options, plan, args = run_.options, run_.plan, run_.args
    if options.state_at is None:
        return None
    at = options.state_at
    need(
        0 <= at < len(plan["stops"]) - 1,
        f"--state-at {at} isn't the number of a stop of the plan before its last",
    )
    # A breakpoint stops the machine within an emulated millisecond, and
    # a save and load there isn't shown to give the run from power-on.
    need("break" not in plan["stops"][at], f"--state-at {at}: a breakpoint's stop isn't one")
    held = held_down(plan["stops"][:at])
    need(not held, f"--state-at {at}: the input before it leaves {', '.join(held)} held down")
    folder = options.state_cache
    if folder is None and not options.no_state_cache:
        folder = os.environ.get(CACHE_ENV) or None
    if folder is None or options.no_state_cache:
        return None
    folder = pathlib.Path(folder).resolve()
    need(folder.is_dir(), f"the state cache {folder} isn't a folder")
    for parent in (folder, *folder.parents):
        need(not (parent / ".git").exists(), f"the state cache is in the checkout {parent}")
    for name, path in (("--work", work), *((f"--arg {k}", p) for k, p in args.items())):
        need(
            folder != path and folder not in path.parents and path not in folder.parents,
            f"the state cache and {name} are in each other",
        )
    run = run_.run
    # What the rules list, apart from what every run has of its own:
    # its folders (written as {run}), log and port, and the run lock's
    # variables, which environment() passes on and doesn't set.
    command = command_for(run_.exe, plan, options.setup, run)[1:]
    key = {
        "runner": run_.hashes["runner"],
        "exe": run_.hashes["exe"],
        "plan": run_.hashes["plan"],
        "config": run_.hashes["config"],
        "files": run_.hashes["files"],
        "setup": options.setup,
        "platform": sys.platform,
        "command": [part.replace(str(run), "{run}") for part in command],
        "environment": run_.added,
        "inputs": run_.inputs,
        "listing": run_.before,
        # A load mounts disc images from the paths in the state.
        "images": {k: str(p) for k, p in sorted(args.items()) if p.is_file()},
        # A strict-match load compares the ROMs' folders, as prepare()
        # writes them, by their paths.
        "roms": {rom: str(args.get(rom, folder / "no-roms")) for rom in ROMS},
        "state_at": at,
    }
    folders = {}
    for letter, drive in plan["drives"].items():
        source = args[drive_args(drive)[0]]
        if not isinstance(drive["arg"], list) and source.is_dir() and drive["how"] != "copy":
            folders[letter] = str(source)
    return StateCache(folder, plan, options.setup, at, key, {"folders": folders})


def held_down(stops):
    """What the input of `stops` presses and doesn't release: keys, mouse
    buttons and pad inputs, as "key a", "mouse left" or "pad start". An
    emulator that loads a state ignores the release of what it didn't
    press itself, so a state can't be saved while one is down."""
    down = []
    for stop in stops:
        for event in stop.get("input", ()):
            if not isinstance(event, dict) or event.get("action") not in ("down", "up"):
                continue
            kind = event.get("type")
            if kind == "key":
                names = [f"key {event.get('key')}"]
            elif kind == "mouse":
                names = [f"mouse {event.get('button', 'left')}"]
            elif kind == "pad":
                names = [f"pad {name}" for name in event.get("inputs", ())]
            else:
                continue
            for name in names:
                if event["action"] == "down" and name not in down:
                    down.append(name)
                elif event["action"] == "up" and name in down:
                    down.remove(name)
    return down


def command_for(exe, plan, setup, run):
    command = [str(exe), "--config", str(run / "run.conf"), "--log", str(run / "emulator.log")]
    command += ["--debug-server", "127.0.0.1:0", "--deterministic", "--mute"]
    command += ["--cycles", str(plan["cycles"]), "--start-time", plan["start_time"]]
    command += ["--hidden"] if plan["setups"][setup]["window"] == "hidden" else []
    return command


def prepare(run_, run, sources=True):
    """Fill a run's folder: the copied drives, the configuration. With a
    cache, the ROMs that no --arg gives are looked for in its empty
    no-roms folder, so that every run that loads its states has the same
    settings: a strict-match load compares the ROMs' folders."""
    lines, copies = drive_lines(run_.plan["drives"], run_.args, run)
    no_roms = None
    if run_.cache is not None:
        no_roms = run_.cache.folder / "no-roms"
        no_roms.mkdir(exist_ok=True)
        need(not any(no_roms.iterdir()), f"{no_roms} isn't empty")
    run.mkdir()
    for source, copy in copies:
        shutil.copytree(source, copy)
    for name in ("no-roms", "capture"):
        (run / name).mkdir()
    write_config(run_.text, lines, run_.args, run, no_roms)
    if sources:
        for name in ("plan", "config", "files"):
            path = run_.tools[name]
            shutil.copyfile(path, run / f"source-{path.name}")


def attempt(run_):
    """Play the plan in the run's folder. Returns the result."""
    options, plan, run = run_.options, run_.plan, run_.run
    try:
        prepare(run_, run)
    except FileExistsError:
        raise Refused(
            f"{run} exists: another run is using it, or one left it behind. "
            "Its owner decides what happens to it. This runner doesn't touch it."
        ) from None
    command = command_for(run_.exe, plan, options.setup, run)
    # Each emulator has --limit of its own, from after the copies.
    deadline = time.monotonic() + options.limit
    hashes = run_.hashes
    result = {
        "name": options.name,
        "status": "incomplete",
        "why": None,
        "deterministic": False,
        "captures": "samples",
        "other_files": "files not hashed",
        "exe": hashes["exe"],
        "same": {
            **{name: hashes[name] for name in ("runner", "plan", "config", "files")},
            "setup": options.setup,
            "platform": sys.platform,
            "arguments": {key: str(path) for key, path in sorted(run_.args.items())},
            "run": str(run),
            "command": command[1:],
            "environment": run_.added,
            "run_config": hash_file(run / "run.conf"),
            "inputs": run_.inputs,
            "listing": run_.before,
            "start": "power-on",
        },
        # What --allow-warning let through, which a reader of the
        # evidence has to know. Not in "same": main may warn about what
        # the branch fixes.
        "allowed_warnings": list(options.allow_warning),
        "answers": plan["setups"][options.setup]["answers"],
        "stops": [],
        "inputs": [],
        "waits": [],
    }
    manifest = {"exe": str(run_.exe), "hashes": hashes, "listing": run_.before}
    manifest |= {"command": command, "environment": run_.added}
    write_json(run / "manifest.json", manifest)
    child = spawn([*command, "--exit-with-parent", str(os.getpid())], run_.env, run)
    options.started = True
    server, quit_when_asked = None, False
    folder = emulator_folder(run_.exe)
    try:
        server = find_server(child, run, deadline, options.allow_warning)
        where = run_.files_path.name
        play(server, plan, options.setup, run_.files, folder, run, result, where, run_.cache)
        result["status"] = "complete"
    except Unusable:
        stop_child(child, server)
        raise
    except Incomplete as error:
        result["why"] = str(error)
    except Exception:
        result["why"] = traceback.format_exc()
    finally:
        if child.poll() is None:
            quit_when_asked = stop_child(child, server)
    try:
        need(result["why"] is None, result["why"], Incomplete)
        need(quit_when_asked, "the emulator ended early, or didn't quit when asked", Incomplete)
        # CONFIG -SET in [autoexec] can warn after the server has started.
        output = (run / "output.txt").read_text(encoding="utf-8", errors="replace")
        warned = unexpected(warning_lines(output), options.allow_warning)
        need(not warned, "the emulator warned: see output.txt", Incomplete)
        for name, path in run_.tools.items():
            need(hash_file(path) == hashes[name], f"{path} changed during the run", Incomplete)
        try:
            # listing() reads a disc descriptor again, and can refuse it too.
            after = check_files(run_.files, run_.args, run_.files_path.name)
            now = listing(run_.args)
        except Refused as error:
            raise Incomplete(f"an input changed during the run: {error}") from None
        need(after == run_.inputs, "an input changed during the run", Incomplete)
        before = run_.before
        changed = sorted(n for n in before.keys() | now.keys() if before.get(n) != now.get(n))
        why = f"a file's name, size or time changed in the run ({len(changed)}): {changed[:5]}"
        need(not changed, why, Incomplete)
    except (Incomplete, OSError) as error:
        result["status"], result["why"] = "incomplete", str(error)
    return result


def check_state(run_, cache):
    """A new state's check: a fresh emulator, in a folder of its own
    beside the state, loads it, sends the input of the stop of the save,
    and runs to the next stop. Returns (ns, icount, picture hash) there."""
    plan, setup = run_.plan, run_.options.setup
    run = cache.tmp / "check"
    try:
        prepare(run_, run, sources=False)
    except (Refused, OSError) as error:
        return (None, None, str(error))
    command = command_for(run_.exe, plan, setup, run)
    deadline = time.monotonic() + run_.options.limit
    child = spawn([*command, "--exit-with-parent", str(os.getpid())], run_.env, run)
    server = None
    try:
        server = find_server(child, run, deadline, run_.options.allow_warning)
        start = server.wait("")
        need(start.get("reason") == "startup", "there was no startup pause", Incomplete)
        status, _, _ = server.now()
        found = cache.host_of(server, status)
        need(found is not None and found[0] == cache.host, "the host differs", Incomplete)
        body = load_body(cache.tmp, cache.drives(), cache.context, run)
        code, reply = server.state("load", body)
        need(code == 200 and not reply.get("unchecked"), f"the load: {code} {reply}", Incomplete)
        cleared = cleared_by_load(reply)
        need(not cleared, f"the load cleared what was set: {cleared}", Incomplete)
        _, ns, icount = server.now()
        saved = (cache.record["ns"], cache.record["icount"])
        need((ns, icount) == saved, "not as saved", Incomplete)
        stop = plan["stops"][cache.at]
        sent = {"waits": cache.record["waits"], "inputs": list(cache.record["inputs"])}
        if "input" in stop:
            events = settled(stop["input"], plan.get("click_settle_ms", 0))
            reply = server.ask("POST", "/api/input/batch?wait=false", {"events": events})
            need(reply.get("held") is True, "the input wasn't held", Incomplete)
            op = at_path(reply, "op")
            sent["inputs"].append({"stop": cache.at, "op": op, "delivered_ns": None})
        _, ns, icount, _ = reach(server, plan["stops"][cache.at + 1], ns, sent)
        picture = server.ask("GET", "/api/screenshot", kind="image/png")
        return ns, icount, bytes_hash(picture)
    except (Incomplete, Refused, OSError) as error:
        return (None, None, str(error))
    finally:
        stop_child(child, server)


def finish(run_, result):
    """Save the result, name the run, and say whether it counts."""
    run, target = run_.run, run_.target
    names = [s[key] for s in result["stops"] for key in ("shot", "answers") if key in s]
    result["saved"] = {name: hash_file(run / name) for name in names}
    write_json(run / "result.json", result)
    rename(run, target)
    need(result["status"] == "complete", f"{result['why']} (see {target})", Incomplete)
    try:
        write_json(target / "finished.json", {"result": hash_file(target / "result.json")})
    except OSError as error:
        raise Incomplete(f"finished.json can't be written: {error}") from None
    return target


class Arguments(argparse.ArgumentParser):
    def error(self, message):
        self.exit(20, f"refused: {message}\n")


def main(argv=None):
    raw = argparse.RawDescriptionHelpFormatter
    parser = Arguments(description=__doc__, formatter_class=raw, allow_abbrev=False)
    parser.add_argument("plan", type=pathlib.Path)
    parser.add_argument("--setup", required=True)
    parser.add_argument("--exe", type=pathlib.Path, required=True)
    parser.add_argument("--work", type=pathlib.Path, required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--arg", action="append", default=[], metavar="KEY=PATH")
    parser.add_argument("--limit", type=float, default=3600, metavar="SECONDS")
    parser.add_argument("--voodoo-workers", choices=("0", "default"), default="0")
    parser.add_argument("--allow-warning", action="append", default=[], metavar="TEXT")
    parser.add_argument("--state-at", type=int, metavar="N")
    cache = parser.add_mutually_exclusive_group()
    cache.add_argument("--state-cache", type=pathlib.Path, metavar="DIR")
    cache.add_argument("--no-state-cache", action="store_true")
    options = parser.parse_args(argv)
    options.started = False
    try:
        target, checked = run_plan(options)
        # A black screen ends such a plan as well as a right one.
        note = "" if checked else " (played, nothing checked: no wait of the plan checks the screen)"
        print(f"complete: {target}{note}")
        return 0
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 20
    except Incomplete as error:
        print(f"incomplete: {error}", file=sys.stderr)
        return 21
    except OSError as error:
        word, code = ("incomplete", 21) if options.started else ("refused", 20)
        print(f"{word}: {error}", file=sys.stderr)
        return code


if __name__ == "__main__":
    sys.exit(main())
