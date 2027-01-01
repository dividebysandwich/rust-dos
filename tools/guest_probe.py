#!/usr/bin/env python3
"""Run a DOS or Windows probe in 86Box, and on rust-dos if asked.

    python tools/guest_probe.py --kind windows --image W98SE.img \\
        --put fixtures/probe-x/x.exe='C:\\X\\X.EXE' --run 'C:\\X\\X.EXE' \\
        --log 'C:\\X\\X.TXT' --done done --out fixtures/probe-x/results.txt \\
        [--rust-dos RUST_DOS] [--work FOLDER] [--shot END.png]

The image is an installed system the user made once: Windows 98 SE on
a hard disk image for --kind windows, MS-DOS on a hard disk or a floppy
image for --kind dos (docs/guest-probes.md says how to make it). The
script never changes it. It copies it into a work folder,
puts the probe's files in the copy (--put HOST=GUEST, as often as
needed), deletes the log of an earlier run, and makes the system start
the probe: the `run=` line of WIN.INI for Windows, a last line of
AUTOEXEC.BAT for DOS. It then boots the copy in 86Box on the standard
machine of that kind (MACHINES below), waits until the probe's log
(--log) is on the image and complete, stops 86Box, and prints the log
or writes it to --out, with CRLF turned into LF.

A log is complete when one of its lines is the text --done gives, or
else once it has stayed the same for --settle seconds. The probe should
write a last line such as "done" and close its file: Windows 98 writes
a file's data to the disk some seconds after the program wrote it. Only
a complete log is written to --out, so a run that fails leaves the
file there as it was.

A hard disk image gets whole cylinders of 16 heads and 63 sectors, and
the heads in its FAT boot sector are set to what the BIOS makes of
that, as Windows 98 boots through them. A disk image made by rust-dos
has 128 there, where 86Box's BIOS gives 64 for a 2 GB disk.

With --rust-dos, the same files go into a folder that is the guest's
drive, and rust-dos runs the same line on its built-in DOS, or on its
built-in Windows for --kind windows, at the same time. The script then
prints how its log differs from 86Box's.

--cd puts a disc in an IDE CD-ROM drive of both machines. A CUE sheet's
tracks are linked or copied into the work folder under plain names
first, with its FILE lines rewritten to match; another image is used
where it is. In 86Box, a batch file that the system starts before the
probe lists the drive's root (--cd-letter) into a file on the boot
drive, and a run in which it didn't list a CD with something on it
counts as failed: the guest couldn't read the disc.

86Box opens a window for its machine. Nothing is typed into it.
86Box doesn't take the run lock, so run the script under
`rust-dos-lock shared`.
"""

import argparse
import datetime
import difflib
import functools
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

import fat_image
import run_86box

SECTORS_PER_TRACK = 63
HEADS = 16
FLOPPY_SIZES = {368640, 737280, 1228800, 1474560, 2949120}

# The standard machine of each kind: an AOpen AX6BC (Intel 440BX, Award
# BIOS) with a Pentium II at 350 MHz, an S3 ViRGE and a Sound Blaster 16,
# as the probes in fixtures/ ran on. MS-DOS's HIMEM.SYS uses 64 MB at
# most, so the DOS machine has that.
BOARD = {
    "machine": "ax6bc",
    "cpu_family": "pentium2_deschutes",
    "cpu_speed": "350000000",
    "cpu_multi": "3.5",
    "cpu_use_dynarec": "1",
    "fpu_type": "internal",
}
DEVICES = {
    "Video": {"gfxcard": "virge_pci"},
    "Input devices": {"keyboard_type": "keyboard_ps2", "mouse_type": "ps2"},
    "Sound": {"sndcard": "sb16_pnp"},
    "S3 ViRGE PCI": {"bios": "virge325_pci"},
}
MACHINES = {
    "windows": {"Machine": {**BOARD, "mem_size": "131072"}, **DEVICES},
    "dos": {"Machine": {**BOARD, "mem_size": "65536"}, **DEVICES},
}


# The bytes of the AX6BC's setup options that it needs to boot from its
# floppy drive or its first IDE disk: the values that its "Load Setup
# Defaults" leaves at 41h to 4Bh, which turn on the PCI IDE controller
# among other things, type 47 (Auto) for the two disks of the primary
# IDE channel at 19h and 1Ah, and FFh at 79h, which gives the disks
# their LBA mode. Found by booting 86Box with these bytes and without
# them; the other options stay 0.
AX6BC_SETUP = {
    0x19: 0x2F, 0x1A: 0x2F,
    0x41: 0x0C, 0x42: 0x85, 0x43: 0x0C, 0x44: 0x04, 0x45: 0x80,
    0x46: 0x08, 0x47: 0x9D, 0x49: 0x14, 0x4A: 0x62, 0x4B: 0x25,
    0x79: 0xFF,
}


def award_cmos(base_kb=640):
    """The AX6BC's CMOS, both banks, as 86Box keeps it in nvr/ax6bc.nvr:
    a valid one, so its Award BIOS boots without stopping at "CMOS
    checksum error - Defaults loaded" for a key, as it does with the
    CMOS that 86Box makes. The BIOS checks two sums: the AT's, of 10h to
    2Dh, at 2Eh (high byte first), and its own, of 40h to 7Ah, at 7Dh
    (high byte first)."""
    c = bytearray(256)
    c[0x0A], c[0x0B], c[0x0D] = 0x26, 0x02, 0x80  # RTC running, CMOS valid
    c[0x10] = 0x40  # drive A: 1.44 MB, no drive B:
    c[0x14] = 0x01  # one floppy drive; display 00, EGA or VGA
    c[0x15], c[0x16] = base_kb & 0xFF, base_kb >> 8
    c[0x32] = 0x19  # the century, BCD
    for at, value in AX6BC_SETUP.items():
        c[at] = value
    at = sum(c[0x10:0x2E])
    c[0x2E], c[0x2F] = at >> 8, at & 0xFF
    own = sum(c[0x40:0x7B])
    c[0x7D], c[0x7E] = own >> 8, own & 0xFF
    return bytes(c)


NVR = {"ax6bc.nvr": award_cmos()}

# What rust-dos runs the probe on for each kind: the built-in Windows
# 98 SE on an S3 card with a Pentium II, or the built-in DOS. The desktop
# is 640x480, as on the Windows 98 SE image in 86Box the probes so far
# ran on, where the built-in 98 SE would start at 800x600.
RUST_DOS_EMULATOR = {
    "windows": {
        "builtin_windows": "true",
        "windows_version": "98se",
        "windows_resolution": "640x480",
        "machine": "svga_s3",
        "cpu": "pentium_ii",
        "memsize": "64",
    },
    "dos": {},
}


# The disk.

def cylinders(size):
    """The cylinders of 16 heads and 63 sectors that hold `size` bytes."""
    per = HEADS * SECTORS_PER_TRACK * 512
    return (size + per - 1) // per


def bios_heads(cyls):
    """The heads the BIOS gives a disk of `cyls` cylinders of 16 heads
    in its LBA mode (LBA-assisted translation): the fewest of 16, 32,
    64, 128 and 255 that keep it within 1024 cylinders."""
    sectors = cyls * HEADS * SECTORS_PER_TRACK
    for heads in (16, 32, 64, 128):
        if sectors <= 1024 * heads * SECTORS_PER_TRACK:
            return heads
    return 255


def patch_bpb_heads(f, volume, heads):
    """Set the heads of a FAT boot sector at byte `volume` of an open
    image, and of a FAT32 volume's backup boot sector. Returns the heads
    it had, or None if it had `heads` already."""
    f.seek(volume)
    boot = f.read(512)
    old = int.from_bytes(boot[26:28], "little")
    if old == heads:
        return None
    sectors = [0]
    fat32 = int.from_bytes(boot[22:24], "little") == 0
    backup = int.from_bytes(boot[50:52], "little")
    if fat32 and backup not in (0, 0xFFFF):
        sectors.append(backup)
    bps = int.from_bytes(boot[11:13], "little")
    for sector in sectors:
        f.seek(volume + sector * bps + 26)
        f.write(heads.to_bytes(2, "little"))
    return old


def disk_kind(image, size):
    """'floppy' or 'disk', from the image's size and its first sector."""
    offset = fat_image.find_volume(image)
    if offset == 0:
        if size not in FLOPPY_SIZES:
            raise fat_image.FatError(
                f"{image}: a FAT volume with no partition table, but not a floppy's size"
            )
        return "floppy"
    return "disk"


def copy_image(image, work, kind):
    """Copy the image into the work folder as 86Box will run it: a hard
    disk padded to whole cylinders, with its boot sector's heads set to
    the BIOS's. Returns (path, 'floppy' or 'disk', cylinders, a note)."""
    size = image.stat().st_size
    what = disk_kind(image, size)
    if what == "floppy" and kind == "windows":
        raise fat_image.FatError(f"{image}: a floppy image can't hold Windows")
    out = work / ("floppy.img" if what == "floppy" else "disk.img")
    shutil.copyfile(image, out)
    if what == "floppy":
        return out, what, 0, None
    cyls = cylinders(size)
    note = None
    with open(out, "r+b") as f:
        f.truncate(cyls * HEADS * SECTORS_PER_TRACK * 512)
        old = patch_bpb_heads(f, fat_image.find_volume(out), bios_heads(cyls))
    if old is not None:
        note = f"set the boot sector's heads from {old} to {bios_heads(cyls)}"
    return out, what, cyls, note


def machine(kind, disk, what, cyls, overrides=(), cd=None):
    """The sections of the 86box.cfg that boots `disk` on the standard
    machine of `kind`, with `cd` in an IDE CD-ROM drive if given, and
    --set's overrides (section, key, value)."""
    sections = {name: dict(keys) for name, keys in MACHINES[kind].items()}
    drives = {"fdd_01_type": "35_2hd", "fdd_02_type": "none"}
    if cd is not None:
        drives.update(cd_drive(cd))
    if what == "floppy":
        drives["fdd_01_fn"] = run_86box.path_value(disk)
    else:
        sections["Hard disks"] = {
            "hdd_01_fn": run_86box.path_value(disk),
            "hdd_01_ide_channel": "0:0",
            "hdd_01_parameters": f"{SECTORS_PER_TRACK}, {HEADS}, {cyls}, 0, ide",
            "hdd_01_speed": "1997_5400rpm",
        }
    sections["Floppy and CD-ROM drives"] = drives
    for section, key, value in overrides:
        sections.setdefault(section, {})[key] = value
    return sections


def cd_drive(image):
    """The keys of an IDE CD-ROM drive, the secondary channel's master,
    with `image` in it."""
    return {
        "cdrom_01_ide_channel": "1:0",
        "cdrom_01_parameters": "8, atapi",
        "cdrom_01_image_path": run_86box.path_value(image),
    }


# The CD.

class CdError(Exception):
    pass


# A CUE sheet is read as Latin-1 text of its bytes, which keeps every
# byte as it is; this is a UTF-8 byte order mark read that way.
UTF8_BOM = "\xef\xbb\xbf"


def cue_lines(text):
    """A CUE sheet's lines, split at CR LF, LF or CR alone. str.splitlines
    also splits at 85h, an ellipsis in Windows-1252, and at other
    control characters a title can hold."""
    lines = re.split(r"\r\n|\n|\r", text)
    if lines and lines[-1] == "":
        lines.pop()
    return lines


def cue_file_name(line):
    """The file name of a CUE sheet's FILE line, quoted or not, or None
    for another line. Returns (name, what follows it)."""
    words = re.split(r"[ \t]+", line.strip(), maxsplit=1)
    if words[0].upper() != "FILE":
        return None
    rest = words[1] if len(words) > 1 else ""
    if rest.startswith('"'):
        end = rest.find('"', 1)
        if end < 0:
            raise CdError(f"a FILE line without its closing quote: {line.strip()}")
        return rest[1:end], rest[end + 1:].strip()
    name, *kind = re.split(r"[ \t]+", rest, maxsplit=1)
    return name, "".join(kind).strip()


def rewrite_cue(text):
    """A CUE sheet's text with each FILE line's file renamed to a plain
    name, track01.bin, track02.bin and so on, keeping each file's
    extension and its type, and without a UTF-8 byte order mark. Returns
    the new text and a list of (old name, new name) in the order of the
    FILE lines."""
    if text.startswith(UTF8_BOM):
        text = text[len(UTF8_BOM):]
    newline = "\r\n" if "\r\n" in text else "\n"
    out, names = [], []
    for line in cue_lines(text):
        found = cue_file_name(line)
        if found is None:
            out.append(line)
            continue
        old, kind = found
        suffix = pathlib.PurePath(old.replace("\\", "/")).suffix.lower() or ".bin"
        new = f"track{len(names) + 1:02d}{suffix}"
        names.append((old, new))
        indent = line[: len(line) - len(line.lstrip())]
        out.append(f'{indent}FILE "{new}" {kind}'.rstrip())
    if not names:
        raise CdError("the CUE sheet has no FILE line")
    return newline.join(out) + newline, names


def link_or_copy(src, dst):
    """A hard link to `src` at `dst` where the file system allows it,
    else a copy: a disc image is large, and the run only reads it."""
    try:
        os.link(src, dst)
    except OSError:
        shutil.copyfile(src, dst)


def host_names(name):
    """The ways to read a CUE sheet's file name, held as Latin-1 text of
    its bytes: as UTF-8, which rust-dos reads, then as Windows-1252 and
    Latin-1, which rippers on Windows write."""
    raw = name.encode("latin-1")
    names = []
    for codec in ("utf-8", "cp1252", "latin-1"):
        try:
            text = raw.decode(codec)
        except UnicodeDecodeError:
            continue
        if text not in names:
            names.append(text)
    return names


def find_in(folder, name, is_dir=False):
    """`name` in `folder`, as written or in any case, a folder if
    `is_dir` and a file if not, or None."""
    def kind(p):
        return p.is_dir() if is_dir else p.is_file()

    path = folder / name
    if kind(path):
        return path
    try:
        entries = list(folder.iterdir())
    except OSError:
        return None
    return next((p for p in entries if p.name.lower() == name.lower() and kind(p)), None)


def cue_track(folder, name):
    """The file that a CUE sheet in `folder` names `name`, found in the
    places rust-dos looks (find_file in src/cdrom/image.rs): by its
    relative path below the sheet's folder, else by its file name beside
    the sheet, each part as written or in any case. It finds more than
    rust-dos, which reads the name as UTF-8 and folds only ASCII letters;
    both machines read the staged sheet, so that changes nothing. An absolute path, or one
    that climbs out of the folder with "..", counts by its file name
    alone, as it is the ripping machine's. None if it isn't there."""
    for text in host_names(name):
        parts = [p for p in re.split(r"[\\/]", text) if p]
        if not parts:
            continue
        relative = not text.startswith(("\\", "/")) and ":" not in text and ".." not in parts
        if relative and len(parts) > 1:
            below = folder
            for part in parts[:-1]:
                below = below and find_in(below, part, is_dir=True)
            found = below and find_in(below, parts[-1])
            if found:
                return found
        found = find_in(folder, parts[-1])
        if found:
            return found
    return None


# The subchannel files rust-dos reads beside an image (sub_file_paths
# in src/cdrom/image.rs): the image's name, or a track file's, with one
# of these extensions.
SUBCHANNEL_EXTENSIONS = ("sub", "subcode")

# Companion Track 0 pregap files rust-dos reads beside a CUE sheet
# and the record of that pregap (lead_file_paths and record_path in
# src/cdrom/image.rs).
PREGAP_SUFFIXES = (" (Track 0).bin", " (Track 00).bin", ".pregap.json")


def stage_cd(image, folder):
    """The path of the disc `image` to give both machines. A CUE sheet
    goes into `folder` under plain names that no FILE line has to quote:
    disc.cue, with its tracks as track01.bin and on and its FILE lines
    rewritten, any companion Track 0 pregap file beside it as
    `disc (Track 0).bin` / `disc (Track 00).bin`, the pregap's record as
    `disc.pregap.json`, and the subchannel files beside it under the matching names. Another image (an ISO, an
    Alcohol 120% .mds, a CHD) is used where it is: no name in it needs
    rewriting, 86Box's configuration takes a path as it is, and
    rust-dos's [drives] line quotes it, while a copy would cost the
    disc's size on another drive and leave behind the files that a
    descriptor names."""
    image = pathlib.Path(image)
    if not image.is_file():
        raise CdError(f"no CD image {image}")
    if image.suffix.lower() != ".cue":
        return image.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    text, names = rewrite_cue(image.read_bytes().decode("latin-1"))
    stems = [(image.stem, "disc")]
    listed_tracks = set()
    for old, new in names:
        src = cue_track(image.parent, old)
        if src is None:
            raise CdError(f"{image.name} names {host_names(old)[0]}, which isn't beside it")
        link_or_copy(src, folder / new)
        stems.append((src.stem, pathlib.PurePath(new).stem))
        listed_tracks.add(host_names(old)[0].lower())
    for suffix in PREGAP_SUFFIXES:
        candidate = f"{image.stem}{suffix}"
        if candidate.lower() in listed_tracks:
            continue
        src = find_in(image.parent, candidate)
        dst = folder / f"disc{suffix}"
        if src is not None and not dst.exists():
            link_or_copy(src, dst)
    for old, new in stems:
        for extension in SUBCHANNEL_EXTENSIONS:
            src = find_in(image.parent, f"{old}.{extension}")
            dst = folder / f"{new}.{extension}"
            if src is not None and not dst.exists():
                link_or_copy(src, dst)
    out = folder / "disc.cue"
    out.write_bytes(text.encode("latin-1"))
    return out


# Whether the guest reads the disc: a batch file lists the CD drive's
# root into a file on the boot drive, and the run counts only if that
# list is there.
CD_CHECK_BATCH = "\\GPCD\\CHECK.BAT"
CD_CHECK_LIST = "\\GPCD\\CD.TXT"


def cd_check_lines(boot, letter):
    """The lines that list the CD's root into the check's file."""
    return [
        f"DIR {letter}:\\ > {boot}:{CD_CHECK_LIST}",
        f"ECHO done >> {boot}:{CD_CHECK_LIST}",
    ]


def cd_readable(data, letter):
    """Whether the check's file shows the guest listing a CD's root with
    something in it: DIR's "Directory of D:\\" line, a count of files or
    folders above 0 (Windows 98 SE lists an image of zeros as an empty
    root), and "0 bytes free", which DIR gives for a CD-ROM drive and not
    for a hard disk's volume at that letter. None while the file isn't
    complete."""
    if data is None or not has_line(data, "done"):
        return None
    lines = [line.strip().lower() for line in data.splitlines()]
    want = f"directory of {letter}:\\".lower().encode()
    if not any(want in line for line in lines):
        return False
    free = [line.split() for line in lines if line.endswith(b"bytes free")]
    if not any(len(words) >= 3 and words[-3] == b"0" for words in free):
        return False
    counts = [line.split()[0].replace(b",", b"") for line in lines
              if b"file(s)" in line or b"dir(s)" in line]
    return any(n.isdigit() and int(n) > 0 for n in counts)


# The guest's files.

def guest_drive(path):
    return path[0].upper() if len(path) >= 2 and path[1] == ":" else None


def set_ini_value(text, section, key, value):
    """Set `key` in `[section]` of an INI file's text, adding the key, or
    the section at the end, if it isn't there. Returns the new text and
    the old value (None if there was none). Keeps the file's line ends."""
    newline = "\r\n" if "\r\n" in text else "\n"
    lines = text.splitlines(keepends=True)
    start = None
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            if start is not None:
                break
            if s[1:-1].strip().lower() == section.lower():
                start = i
        elif start is not None and "=" in s:
            k, _, old = s.partition("=")
            if k.strip().lower() == key.lower():
                end = line[len(line.rstrip("\r\n")):] or newline
                lines[i] = f"{key}={value}{end}"
                return "".join(lines), old.strip()
    new = f"{key}={value}{newline}"
    if start is None:
        if lines and not lines[-1].endswith(("\n", "\r")):
            lines[-1] += newline
        lines += [f"[{section}]{newline}", new]
    else:
        lines.insert(start + 1, new)
    return "".join(lines), None


def append_line(text, line):
    """Add a line at the end of a batch file's text, after the DOS end of
    file mark (Ctrl+Z) is taken off and the last line is ended."""
    text = text.split("\x1a", 1)[0]
    if text and not text.endswith(("\n", "\r")):
        text += "\r\n"
    return text + line + "\r\n"


def to_lf(data):
    return data.replace(b"\r\n", b"\n")


def install(volume, kind, puts, deletes, run, log, windows_dir, cd_letter=None, boot="C"):
    """Write the probe's files, delete the old log, and make the system
    start `run`. With `cd_letter`, also write CD_CHECK_BATCH, which
    lists that drive's root into CD_CHECK_LIST on the `boot` drive, and
    make the system start it: Windows from WIN.INI's load= line, which
    starts before run=, DOS with a CALL in AUTOEXEC.BAT before `run`.
    Writing the batch file makes its folder, which DIR's redirection
    into CD_CHECK_LIST needs. Returns a line that says what start line
    it replaced."""
    for path in deletes:
        volume.delete(path)
    for host, guest in puts:
        volume.write_file(guest, host.read_bytes())
    volume.delete(log)
    volume.delete(CD_CHECK_LIST)
    start = []
    if cd_letter:
        batch = "".join(line + "\r\n" for line in cd_check_lines(boot, cd_letter))
        volume.write_file(CD_CHECK_BATCH, batch.encode("latin-1"))
        start = [f"{boot}:{CD_CHECK_BATCH}"]
    if kind == "windows":
        ini = windows_dir.rstrip("\\/") + "\\WIN.INI"
        text = volume.read_file(ini).decode("latin-1")
        text, old = set_ini_value(text, "windows", "run", run)
        for load in start:
            text, old_load = set_ini_value(text, "windows", "load", load)
            if old_load:
                text, _ = set_ini_value(text, "windows", "load", f"{load} {old_load}")
        volume.write_file(ini, text.encode("latin-1"))
        return f"WIN.INI's run= was {old!r}" if old else None
    try:
        text = volume.read_file("\\AUTOEXEC.BAT").decode("latin-1")
    except fat_image.FatError:
        text = ""
    for line in [f"CALL {path}" for path in start] + [run]:
        text = append_line(text, line)
    volume.write_file("\\AUTOEXEC.BAT", text.encode("latin-1"))
    return None


def read_log(image, log):
    """The log's bytes on an image, or None while it isn't there or the
    volume is caught in the middle of a write."""
    try:
        with fat_image.Volume(image) as v:
            return v.read_file(log)
    except (fat_image.FatError, OSError, ValueError):
        return None


class Run:
    """One machine running the probe: its process, how to read its log,
    and the log once it is complete."""

    def __init__(self, name, proc, read):
        self.name, self.proc, self.read = name, proc, read
        self.log = None
        self.complete = False
        self.last = None
        self.since = None

    def check(self, now, done, settle):
        data = self.read()
        if data != self.last:
            self.last, self.since = data, now
        if data and (has_line(data, done) if done else now - self.since >= settle):
            self.log, self.complete = data, True


def has_line(data, text):
    """Whether one of the log's lines is `text`, leaving out the spaces
    around it. A line with other text around it, as in "abandoned" or
    "done: 3 of 5", doesn't count, so a log isn't taken as complete
    early."""
    want = text.strip().encode()
    return any(line.strip() == want for line in data.splitlines())


def wait_cd_check(read, proc, letter, settle, poll=2.0):
    """Wait, while 86Box runs, until the CD check's file is complete, for
    `settle` seconds at most. Returns cd_readable's answer: None if the
    file never came."""
    start = time.monotonic()
    while True:
        state = cd_readable(read(), letter)
        if state is not None or proc.poll() is not None:
            return state
        if time.monotonic() - start >= settle:
            return None
        time.sleep(poll)


def wait(runs, timeout, done, settle, poll=2.0):
    """Wait until each run's log is complete, or its process ends, or
    `timeout` seconds pass."""
    start = time.monotonic()
    while time.monotonic() - start < timeout:
        pending = [r for r in runs if not r.complete and r.proc.poll() is None]
        if not pending:
            return
        time.sleep(poll)
        for r in pending:
            r.check(time.monotonic(), done, settle)


# rust-dos.

def rust_dos_drive(puts, log_path, cd_letter=None):
    """The drive of the probe's files on rust-dos, which has them all on
    one drive: C: if they name none. With `cd_letter`, the CD's drive
    there, which can't be theirs, nor C:: the run gives rust-dos's C:
    with -d, which overrides a [drives] C= line, so a CD there would be
    left out without an error."""
    drives = ({guest_drive(g) for _, g in puts} | {guest_drive(log_path)}) - {None}
    if len(drives) > 1:
        raise SystemExit(f"--rust-dos needs the files on one drive, not {sorted(drives)}")
    letter = drives.pop() if drives else "C"
    if cd_letter == letter:
        raise SystemExit(f"the probe's files and the CD are both on {letter}:")
    if cd_letter == "C":
        raise SystemExit("rust-dos can't put the CD at C:, which is a folder there: give the "
                         "guest's CD another letter (MSCDEX's /L:) and --cd-letter")
    return letter


def start_rust_dos(exe, work, kind, puts, run, log_path, version="98se", cd=None,
                   cd_letter="D", settings=()):
    """Run the probe on rust-dos's built-in DOS or Windows (`version`,
    its windows_version, and `settings` over those of the kind), with a
    folder as the guest's drive and `cd`, if given, in a CD-ROM drive at
    `cd_letter`. Returns (process, the log's host path)."""
    folder = work / "rust-dos"
    letter = rust_dos_drive(puts, log_path, cd_letter if cd is not None else None)
    root = folder / "drive"
    root.mkdir(parents=True)
    for host, guest in puts:
        target = root.joinpath(*fat_image.split_path(guest))
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(host, target)
    lines = ["[emulator]", "version_check=never"]
    emulator = dict(RUST_DOS_EMULATOR[kind])
    if kind == "windows":
        emulator["windows_version"] = version
    emulator.update(settings)
    lines += [f"{k}={v}" for k, v in emulator.items()]
    args = [exe, "--hidden", "--audio-output", "null"]
    mounts = []
    if letter == "C":
        args += ["-d", str(root)]
    else:
        (folder / "c").mkdir()
        args += ["-d", str(folder / "c")]
        mounts.append(f'{letter}="{root.as_posix()}"')
    if cd is not None:
        mounts.append(f'{cd_letter}="{pathlib.Path(cd).resolve().as_posix()}" cdrom')
    if mounts:
        lines += ["", "[drives]"] + mounts
    lines += ["", "[autoexec]", f"{letter}:", run]
    conf = folder / "rust-dos.conf"
    # rust-dos reads a configuration as UTF-8 if it is valid UTF-8, else
    # as code page 437, so the CD's path is written in UTF-8.
    conf.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    args += ["--config", str(conf), "--log", str(folder / "rust-dos.log")]
    proc = subprocess.Popen(
        args,
        cwd=folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return proc, root.joinpath(*fat_image.split_path(log_path))


def read_host(path):
    try:
        return path.read_bytes()
    except OSError:
        return None


# The command.

def put_arg(text):
    host, sep, guest = text.rpartition("=")
    if not sep or not host or not guest:
        raise argparse.ArgumentTypeError(f"{text!r} isn't HOST=GUEST")
    host = pathlib.Path(host)
    if not host.is_file():
        raise argparse.ArgumentTypeError(f"no file {host}")
    return host, guest


def set_arg(text):
    name, sep, value = text.partition("=")
    section, dot, key = name.rpartition(".")
    if not sep or not dot or not section or not key:
        raise argparse.ArgumentTypeError(f"{text!r} isn't SECTION.KEY=VALUE")
    return section, key, value


def setting_arg(text):
    key, sep, value = text.partition("=")
    if not sep or not key.isidentifier() or "\n" in value:
        raise argparse.ArgumentTypeError(f"{text!r} isn't KEY=VALUE")
    return key, value


def positive(text):
    value = float(text)
    if value <= 0:
        raise argparse.ArgumentTypeError(f"{text} isn't more than 0")
    return value


def parse(argv=None):
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("--kind", choices=sorted(MACHINES), required=True,
                   help="the system the image holds")
    p.add_argument("--image", type=pathlib.Path,
                   help="the installed system's disk image, which isn't changed")
    p.add_argument("--put", type=put_arg, action="append", default=[], metavar="HOST=GUEST",
                   help="copy a file into the guest, such as chpop.exe='C:\\CHPOP\\CHPOP.EXE'")
    p.add_argument("--delete", action="append", default=[], metavar="GUEST",
                   help="delete a file from the guest's copy, to make room on a floppy")
    p.add_argument("--run", help="the line that starts the probe, a command line of the guest's")
    p.add_argument("--log", help="the guest's path of the probe's log")
    p.add_argument("--done", help="the line that ends a complete log, such as done")
    p.add_argument("--settle", type=positive, default=15.0,
                   help="without --done, the seconds the log stays the same once complete; "
                        "with --cd, also the seconds 86Box waits for the CD check's list "
                        "after the log [%(default)s]")
    p.add_argument("--timeout", type=positive, default=600.0,
                   help="seconds to wait for the log [%(default)s]")
    p.add_argument("--windows-dir", default="C:\\WINDOWS",
                   help="the guest's Windows folder, with WIN.INI [%(default)s]")
    p.add_argument("--set", type=set_arg, action="append", default=[],
                   metavar="SECTION.KEY=VALUE",
                   help="change the 86box.cfg, such as 'Video.gfxcard=voodoo3_3k_pci'")
    run_86box.add_argument(p)
    p.add_argument("--no-86box", action="store_true", help="run rust-dos alone")
    p.add_argument("--rust-dos", help="also run the probe on this rust-dos program")
    p.add_argument("--windows-version", choices=["95", "98", "98se"], default="98se",
                   help="the version rust-dos's built-in Windows gives, its windows_version "
                   "[98se]; match the image's")
    p.add_argument("--rust-dos-set", type=setting_arg, action="append", default=[],
                   metavar="KEY=VALUE",
                   help="change the [emulator] section of rust-dos's configuration, such as "
                   "'machine=svga_voodoo3'")
    p.add_argument("--out", type=pathlib.Path, help="write 86Box's log here")
    p.add_argument("--rust-dos-out", type=pathlib.Path, help="write rust-dos's log here")
    p.add_argument("--raw", action="store_true", help="keep the logs' CRLF line ends")
    p.add_argument("--shot", type=pathlib.Path,
                   help="save a PNG of 86Box's window as it is stopped (Windows hosts)")
    p.add_argument("--work", type=pathlib.Path,
                   help="the folder for the work copy, made new [a temporary folder]; "
                        "the copy is as large as the image")
    p.add_argument("--keep", action="store_true", help="keep the work folder")
    setup = p.add_argument_group(
        "making the image",
        "--setup writes the standard machine, with --image as its own disk, into a folder "
        "and runs nothing: start 86Box on it yourself to install the system",
    )
    setup.add_argument("--setup", type=pathlib.Path, metavar="FOLDER",
                       help="the machine's folder, made new")
    setup.add_argument("--size-mb", type=int, default=2016,
                       help="the size of a hard disk image that isn't there yet [%(default)s]")
    setup.add_argument("--floppy", type=pathlib.Path, help="a floppy image for drive A:")
    p.add_argument("--cd", type=pathlib.Path,
                   help="a CD image (ISO, CUE sheet or Alcohol 120%% .mds) for an IDE CD-ROM "
                        "drive; a probe run copies a CUE sheet's tracks under plain names, "
                        "and checks in 86Box that the guest reads the disc")
    p.add_argument("--cd-letter", default="D", type=str.upper,
                   help="the CD drive's letter in the guest, for the check [%(default)s]")
    a = p.parse_args(argv)
    if not (len(a.cd_letter) == 1 and "A" <= a.cd_letter <= "Z"):
        p.error(f"--cd-letter {a.cd_letter!r} isn't a drive letter")
    if a.setup:
        if not a.image:
            p.error("--setup needs --image")
        return a
    if not a.run or not a.log:
        p.error("--run and --log are required")
    if a.no_86box and not a.rust_dos:
        p.error("nothing to run: give --rust-dos with --no-86box")
    if not a.no_86box:
        if not a.box:
            p.error(f"no 86Box: give --86box or {run_86box.ENVIRONMENT}, or --no-86box")
        if not a.image:
            p.error("--image is required to run 86Box")
    return a


def write_setup(a):
    """Write the standard machine of a.kind into a.setup, with a.image as
    its hard disk, made empty if it isn't there, and a.cd and a.floppy in
    its drives."""
    if not a.image.exists():
        cyls = cylinders(a.size_mb * 1024 * 1024)
        with open(a.image, "xb") as f:
            f.truncate(cyls * HEADS * SECTORS_PER_TRACK * 512)
    else:
        cyls = cylinders(a.image.stat().st_size)
    sections = machine(a.kind, a.image, "disk", cyls, a.set)
    drives = sections["Floppy and CD-ROM drives"]
    if a.floppy:
        drives["fdd_01_fn"] = run_86box.path_value(a.floppy)
    drives["cdrom_01_ide_channel"] = "1:0"
    drives["cdrom_01_parameters"] = "8, atapi"
    if a.cd:
        drives.update(cd_drive(a.cd))
    a.setup.mkdir(parents=True)
    (a.setup / "nvr").mkdir()
    (a.setup / "nvr" / "ax6bc.nvr").write_bytes(award_cmos())
    run_86box.write_config(a.setup / "86box.cfg", run_86box.config(sections))
    print(f"start it with: 86Box -P {a.setup}")


def shot(proc, path):
    if sys.platform != "win32":
        print("--shot needs a Windows host", file=sys.stderr)
        return
    import window_shot

    # A picture that fails mustn't cost the run its log.
    try:
        if not window_shot.Windows().shot(proc.pid, path):
            print(f"no window of 86Box to save in {path}", file=sys.stderr)
    except OSError as e:
        print(f"no picture in {path}: {e}", file=sys.stderr)


def emit(data):
    """Write a guest's bytes to stdout as they are. Text decoded from
    them can hold characters that the console's code page has no byte
    for, such as a DOS program's cp437 letters at 80h to 9Fh, which
    print() would stop at with UnicodeEncodeError."""
    sys.stdout.flush()
    sys.stdout.buffer.write(data)
    sys.stdout.buffer.flush()


def report(runs, a):
    """Print each run's log and how rust-dos's differs, and write each
    complete log to its --out file. An incomplete one is only printed,
    so it doesn't replace a committed result."""
    logs = {}
    for r in runs:
        data = r.log if r.complete else r.last
        if data is not None and not a.raw:
            data = to_lf(data)
        logs[r.name] = data
        state = "complete" if r.complete else "incomplete" if data else "no log"
        out = a.out if r.name == "86Box" else a.rust_dos_out
        if out and r.complete:
            out.write_bytes(data)
        elif out:
            state += f", {out} not written"
        print(f"== {r.name}: {state}")
        if data:
            emit(data if data.endswith(b"\n") else data + b"\n")
    if logs.get("86Box") and logs.get("rust-dos"):
        diff = list(difflib.unified_diff(
            logs["86Box"].decode("latin-1").splitlines(),
            logs["rust-dos"].decode("latin-1").splitlines(),
            "86Box", "rust-dos", lineterm="", n=1,
        ))
        print("== rust-dos against 86Box: " + ("the same" if not diff else "differ"))
        emit("".join(line + "\n" for line in diff).encode("latin-1"))
    return all(r.complete for r in runs)


def main(argv=None):
    a = parse(argv)
    if a.setup:
        write_setup(a)
        return
    if a.work:
        a.work.mkdir(parents=True)
        work = a.work
    else:
        work = pathlib.Path(tempfile.mkdtemp(prefix="guest-probe-"))
    runs = []
    box = None
    check = None
    try:
        cd = None
        if a.cd:
            try:
                cd = stage_cd(a.cd, work / "cd")
            except CdError as e:
                sys.exit(f"--cd: {e}")
        if a.rust_dos:
            # Before 86Box starts, which takes minutes.
            rust_dos_drive(a.put, a.log, a.cd_letter if cd else None)
        if not a.no_86box:
            try:
                disk, what, cyls, note = copy_image(a.image, work, a.kind)
                if note:
                    print(f"{a.image.name}: {note}", file=sys.stderr)
                boot = "A" if what == "floppy" else "C"
                for path in [g for _, g in a.put] + a.delete + [a.log]:
                    if guest_drive(path) not in (None, boot):
                        raise fat_image.FatError(f"{path} isn't on the boot drive, {boot}:")
                letter = a.cd_letter if cd else None
                with fat_image.Volume(disk, write=True) as v:
                    said = install(v, a.kind, a.put, a.delete, a.run, a.log, a.windows_dir,
                                   letter, boot)
                if said:
                    print(said, file=sys.stderr)
            except fat_image.FatError as e:
                sys.exit(str(e))
            cfg = run_86box.config(machine(a.kind, disk, what, cyls, a.set, cd))
            started = datetime.datetime.now().strftime("%H:%M:%S")
            box = run_86box.start(a.box, work / "86box", cfg, NVR)
            print(f"{started} 86Box started, process {box.pid}", file=sys.stderr)
            runs.append(Run("86Box", box, lambda: read_log(disk, a.log)))
            if cd:
                check = functools.partial(read_log, disk, CD_CHECK_LIST)
        if a.rust_dos:
            proc, path = start_rust_dos(a.rust_dos, work, a.kind, a.put, a.run, a.log,
                                         a.windows_version, cd, a.cd_letter,
                                         a.rust_dos_set)
            print(f"rust-dos started, process {proc.pid}", file=sys.stderr)
            runs.append(Run("rust-dos", proc, lambda: read_host(path)))
        wait(runs, a.timeout, a.done, a.settle)
        readable = None
        if check is not None:
            readable = wait_cd_check(check, box, a.cd_letter, a.settle)
        if box is not None and a.shot:
            shot(box, a.shot)
        for r in runs:
            run_86box.stop(r.proc)
            # Read the log again from the stopped machine's disk, which
            # holds everything the guest wrote before it stopped.
            data = r.read()
            if data is not None:
                if r.complete and len(data) >= len(r.log):
                    r.log = data
                elif not r.complete:
                    r.last = data
        if check is not None:
            final = cd_readable(check(), a.cd_letter)
            if final is not None:
                readable = final
            if not readable:
                runs[0].complete = False
                said = ("never finished its list (within --settle of the log)"
                        if readable is None else
                        "listed no CD with a file or folder in it")
                print(f"== 86Box: at {a.cd_letter}:\\ the guest {said} ({CD_CHECK_LIST[1:]}), "
                      f"so it can't read the disc of --cd {a.cd}; the run counts as failed, "
                      f"and its log isn't written to --out", file=sys.stderr)
        ok = report(runs, a)
    finally:
        # Leave no emulator running after an error or Ctrl+C.
        for r in runs:
            run_86box.stop(r.proc)
        if a.keep:
            print(f"work folder: {work}", file=sys.stderr)
        else:
            shutil.rmtree(work, ignore_errors=True)
    if not ok:
        sys.exit(1)


if __name__ == "__main__":
    main()
