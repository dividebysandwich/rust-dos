"""What tools/bios_probe.py and tools/guest_probe.py share to run 86Box.

86Box's program comes from --86box or the RUST_DOS_86BOX environment
variable. Each machine gets a folder of its own with its 86box.cfg and
its nvr folder, and 86Box starts with `-P FOLDER -N`: the folder is the
machine, and -N stops it asking before it quits. 86Box has no headless
mode, so each machine opens a window. Nothing is typed into it.

docs/real-behaviour.md says how to set up 86Box and its ROM set.
"""

import os
import pathlib
import subprocess

ENVIRONMENT = "RUST_DOS_86BOX"

# What every machine's [General] section holds: no questions before a
# reset or quitting, no sound, no update check, and the software
# renderer, which needs no OpenGL and which PrintWindow can capture.
GENERAL = {
    "confirm_exit": "0",
    "confirm_reset": "0",
    "confirm_save": "0",
    "sound_muted": "1",
    "update_check": "0",
    "vid_renderer": "qt_software",
}


def add_argument(parser):
    """Add --86box, which defaults to RUST_DOS_86BOX, to an argparse
    parser. Its value is in the parser's result as `box`."""
    parser.add_argument(
        "--86box",
        dest="box",
        default=os.environ.get(ENVIRONMENT),
        help=f"86Box's program [{ENVIRONMENT}]",
    )


def config(sections):
    """The text of an 86box.cfg: GENERAL in [General], then `sections`,
    a dict of section names to dicts of keys and values, in their order.
    A [General] in `sections` adds to GENERAL or replaces its keys."""
    sections = dict(sections)
    general = {**GENERAL, **sections.pop("General", {})}
    out = []
    for name, keys in [("General", general)] + list(sections.items()):
        if out:
            out.append("")
        out.append(f"[{name}]")
        out.extend(f"{k} = {v}" for k, v in keys.items())
    return "\n".join(out) + "\n"


def path_value(path):
    """A host path as 86box.cfg takes it: absolute, with forward slashes."""
    return pathlib.Path(path).resolve().as_posix()


def write_config(path, text):
    """Write `text`, an 86box.cfg, to `path` in UTF-8, which 86Box reads
    it as on Windows too. Python's default there is the ANSI code page,
    which writes a path's letters outside ASCII as bytes 86Box misreads,
    and can't write some at all."""
    pathlib.Path(path).write_text(text, encoding="utf-8", newline="\n")


def start(box, folder, text, nvr=None):
    """Write `text` as FOLDER/86box.cfg, and `nvr`, a dict of file names
    to bytes, into FOLDER/nvr, then start 86Box on that machine with no
    console input or output. Returns the process."""
    folder = pathlib.Path(folder)
    (folder / "nvr").mkdir(parents=True, exist_ok=True)
    for name, data in (nvr or {}).items():
        (folder / "nvr" / name).write_bytes(data)
    write_config(folder / "86box.cfg", text)
    return subprocess.Popen(
        [box, "-P", str(folder), "-N"],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def stop(proc):
    """Stop a process that start() or subprocess.Popen started, by its
    handle, if it is still running, and wait for it to end."""
    if proc.poll() is None:
        proc.kill()
    proc.wait()
