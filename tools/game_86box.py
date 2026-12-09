#!/usr/bin/env python3
"""Write an 86Box machine for running a game, from a named preset.

    python tools/game_86box.py --list
    python tools/game_86box.py PRESET FOLDER --disk DISK.img [--cd GAME.iso]
        [--cd2 OTHER.cue] [--floppy BOOT.img] [--set SECTION.KEY=VALUE]
    python tools/game_86box.py [PRESET] --disk DISK.img [--dos-config 6.22|7.1]
        [--boot EMS|NOEMS|XMS|CLEAN] [--copy-in HOST=GUEST] [--fix-heads]

The presets are the machines that earlier comparisons with rust-dos ran
games on (docs/86box-games.md says which to take for a game). Each is
written into FOLDER as its 86box.cfg, with a valid CMOS for boards whose
BIOS would otherwise stop at a checksum error. Start it with
`86Box -P FOLDER`. The machine uses DISK itself, not a copy: copy the
image first if it has to stay as it is.

--dos-config writes CONFIG.SYS and AUTOEXEC.BAT with a boot menu (EMS,
upper memory without EMS, XMS only, no memory manager) and a Sound
Blaster's BLASTER line into a disk or floppy image with MS-DOS 6.22 or
7.1 installed, keeping the old files as CONFIG.OLD and AUTOEXEC.OLD.
For 7.1, the DOS of Windows 95 and 98, it also sets BootGUI=0 and
Logo=0 in MSDOS.SYS, so the machine starts at the DOS prompt with no
logo. A second run keeps the .OLD files of the first. --boot picks the
menu's item that starts without a key, and --copy-in copies a game's
files or folder onto the image (a file into a folder when GUEST ends
with a backslash or is a folder there). Without a folder, the script
only makes these changes to the image.

86Box has no headless mode, and doesn't take the run lock: start it
under `rust-dos-lock shared`.
"""

import argparse
import pathlib
import re
import sys

import fat_image
import guest_probe
import run_86box

AX6BC = {
    "machine": "ax6bc",
    "cpu_family": "pentium2_deschutes",
    "cpu_speed": "350000000",
    "cpu_multi": "3.5",
    "cpu_use_dynarec": "1",
    "fpu_type": "internal",
}
PS2 = {"keyboard_type": "keyboard_ps2", "mouse_type": "ps2"}
VIRGE = {"Video": {"gfxcard": "virge_pci"}, "S3 ViRGE PCI": {"bios": "virge325_pci"}}
# A Sound Blaster 16 without Plug and Play, set as DOS games expect it.
# The PnP card holds no resources until a PnP utility or Windows sets it
# up, so plain DOS can't use it.
SB16 = {"Sound Blaster 16 #1": {"base": "0220", "irq": "5", "dma": "1", "dma16": "5"}}

# Each preset: what it is for, its sections, the BLASTER and ULTRASND
# lines that match its cards, and a note printed when it is written.
PRESETS = {
    "dos": {
        "about": "DOS games from about 1993 on: Pentium II 350, 64 MB, S3 ViRGE, "
        "Sound Blaster 16 at 220h",
        "sections": {
            "Machine": {**AX6BC, "mem_size": "65536"},
            "Video": VIRGE["Video"],
            "Input devices": PS2,
            "Sound": {"sndcard": "sb16"},
            **SB16,
            "S3 ViRGE PCI": VIRGE["S3 ViRGE PCI"],
        },
        "blaster": "SET BLASTER=A220 I5 D1 H5 P330 T6",
    },
    "dos-486": {
        "about": "DOS games that need a 486's speed (up to about 1994): 486DX2-66 "
        "on a VLB board, 16 MB, Cirrus Logic GD5428, Sound Blaster 16 and "
        "Gravis UltraSound, VLB IDE, serial mouse on COM1",
        "sections": {
            "Machine": {
                "machine": "ami471",
                "cpu_family": "i486dx2",
                "cpu_speed": "66666666",
                "cpu_multi": "2",
                "cpu_use_dynarec": "0",
                "fpu_type": "internal",
                "mem_size": "16384",
            },
            "Video": {"gfxcard": "cl_gd5428_migrated_vlb"},
            "Input devices": {"keyboard_type": "keyboard_at", "mouse_type": "msserial"},
            "Sound": {"gus": "2", "sndcard": "sb16", "sndcard2": "gus"},
            "Sound Blaster 16 #1": {"base": "0220", "irq": "7", "dma": "1", "dma16": "5"},
            "Gravis UltraSound #1": {"base": "0240", "irq": "5", "dma": "3"},
            # The board has no IDE controller of its own.
            "Storage controllers": {"hdc_1": "ide_vlb_2ch"},
            "Cirrus Logic GD5428 (VLB)": {"bios": "cl_gd5428_vlb"},
        },
        "blaster": "SET BLASTER=A220 I7 D1 H5 P330 T6",
        "ultrasnd": "SET ULTRASND=240,3,3,5,5",
        "note": "The AMI BIOS of this board stops at its first start with a CMOS "
        "error: press F1, or Del for its setup, and save it there (Auto Configuration "
        "with BIOS Defaults, then Write to CMOS and Exit). 86Box keeps the CMOS in "
        "FOLDER/nvr, so this is needed once per folder.",
    },
    "win98": {
        "about": "Windows 95/98 games that need no 3dfx card: Pentium II 350, 128 MB, "
        "S3 ViRGE, Sound Blaster 16 PnP (the guest probes' machine)",
        "sections": {
            "Machine": {**AX6BC, "mem_size": "131072"},
            "Video": VIRGE["Video"],
            "Input devices": PS2,
            "Sound": {"sndcard": "sb16_pnp"},
            "S3 ViRGE PCI": VIRGE["S3 ViRGE PCI"],
        },
    },
    "win98-voodoo3": {
        "about": "Windows 95/98 games with Glide, Direct3D or OpenGL: as win98, "
        "with a Voodoo3 3000 PCI",
        "sections": {
            "Machine": {**AX6BC, "mem_size": "131072"},
            "Video": {"gfxcard": "voodoo3_3k_pci"},
            "Input devices": PS2,
            "Sound": {"sndcard": "sb16_pnp"},
        },
    },
    "win98-voodoo2": {
        "about": "Windows 95/98 games for a Voodoo2 add-on card beside a 2D card: "
        "as win98, with an S3 Trio64 and a Voodoo2 with 4+4 MB",
        "sections": {
            "Machine": {**AX6BC, "mem_size": "131072"},
            "Video": {"gfxcard": "s3_trio64_pci", "voodoo": "1"},
            "Input devices": PS2,
            "Sound": {"sndcard": "sb16_pnp"},
            "3dfx Voodoo Graphics": {
                "type": "2",
                "framebuffer_memory": "4",
                "texture_memory": "4",
                "sli": "0",
                "bilinear": "1",
                "dithersub": "1",
                "dacfilter": "0",
                "render_threads": "2",
                "recompiler": "1",
            },
        },
    },
}


def sections(preset, disk, cds, floppy, overrides):
    """The 86box.cfg's sections for `preset`, with `disk` as the primary
    IDE master, `cds` in IDE CD-ROM drives on the secondary channel and
    `floppy` in drive A:."""
    out = {name: dict(keys) for name, keys in PRESETS[preset]["sections"].items()}
    if disk:
        out["Hard disks"] = {
            "hdd_01_fn": run_86box.path_value(disk),
            "hdd_01_ide_channel": "0:0",
            "hdd_01_parameters": f"{guest_probe.SECTORS_PER_TRACK}, {guest_probe.HEADS}, "
            f"{guest_probe.cylinders(disk.stat().st_size)}, 0, ide",
            "hdd_01_speed": "1997_5400rpm",
        }
    drives = {"fdd_01_type": "35_2hd", "fdd_02_type": "none"}
    if floppy:
        drives["fdd_01_fn"] = run_86box.path_value(floppy)
    for i, cd in enumerate(cds, 1):
        drives[f"cdrom_0{i}_ide_channel"] = f"1:{i - 1}"
        drives[f"cdrom_0{i}_parameters"] = "8, atapi"
        if cd:
            drives[f"cdrom_0{i}_image_path"] = run_86box.path_value(cd)
    out["Floppy and CD-ROM drives"] = drives
    for section, key, value in overrides:
        out.setdefault(section, {})[key] = value
    return out


def is_floppy(disk):
    """Whether an image is a floppy's: a FAT volume with no partition
    table, of a floppy's size."""
    try:
        return guest_probe.disk_kind(disk, disk.stat().st_size) == "floppy"
    except fat_image.FatError:
        return False


def fit_disk(disk, fix_heads):
    """Pad a hard disk image to whole cylinders of 16 heads, as 86Box
    needs, and check the heads in its FAT boot sector against what the
    AX6BC's BIOS gives it. Returns a warning, or None. A floppy image
    stays as it is. A disk with no FAT volume is padded, and its heads
    aren't checked."""
    if is_floppy(disk):
        return None
    cyls = guest_probe.cylinders(disk.stat().st_size)
    heads = guest_probe.bios_heads(cyls)
    with open(disk, "r+b") as f:
        f.truncate(cyls * guest_probe.HEADS * guest_probe.SECTORS_PER_TRACK * 512)
        try:
            offset = fat_image.find_volume(disk)
        except fat_image.FatError as e:
            return f"no FAT volume found ({e}): fine for a disk not yet formatted"
        f.seek(offset + 26)
        old = int.from_bytes(f.read(2), "little")
        if old in (0, heads):
            return None
        if fix_heads:
            guest_probe.patch_bpb_heads(f, offset, heads)
            return f"set the boot sector's heads from {old} to {heads}"
    return (
        f"the boot sector gives {old} heads where the BIOS gives {heads}: a disk made "
        "by rust-dos won't boot in 86Box until --fix-heads sets them"
    )


# The DOS files that --dos-config writes. {dos} is the folder with
# HIMEM.SYS and EMM386.EXE, {cmd} the one with MSCDEX.EXE, and {clean}
# what the CLEAN item holds.

CONFIG_SYS = r"""[MENU]
MENUITEM=EMS, EMS and XMS: most DOS games
MENUITEM=NOEMS, XMS and upper memory, no EMS
MENUITEM=XMS, XMS only, no EMM386: games that refuse V86 mode
MENUITEM=CLEAN, No memory manager
MENUDEFAULT=EMS,3

[EMS]
DEVICE={dos}\HIMEM.SYS /TESTMEM:OFF
DEVICE={dos}\EMM386.EXE RAM I=B000-B7FF
DOS=HIGH,UMB

[NOEMS]
DEVICE={dos}\HIMEM.SYS /TESTMEM:OFF
DEVICE={dos}\EMM386.EXE NOEMS I=B000-B7FF
DOS=HIGH,UMB

[XMS]
DEVICE={dos}\HIMEM.SYS /TESTMEM:OFF
DOS=HIGH

[CLEAN]
{clean}
[COMMON]
FILES=40
BUFFERS=30
STACKS=9,256
LASTDRIVE=Z
DEVICEHIGH=C:\DRIVERS\CDROM.SYS /D:MSCD001
"""

AUTOEXEC_BAT = r"""@ECHO OFF
PROMPT $P$G
PATH {path}
{blaster}
{ultrasnd}
IF EXIST C:\DRIVERS\MOUSE.COM LH C:\DRIVERS\MOUSE.COM
LH {cmd}\MSCDEX.EXE /D:MSCD001 /L:D
"""

BOOT_ITEMS = ["EMS", "NOEMS", "XMS", "CLEAN"]

# The IO.SYS of MS-DOS 7.1 loads HIMEM.SYS, IFSHLP.SYS and SETVER.EXE
# and sets DOS=HIGH by itself when CONFIG.SYS doesn't, unless CONFIG.SYS
# says DOS=NOAUTO, as the Windows 95 Resource Kit says. So the CLEAN
# item of 7.1 says it, and MS-DOS 6.22, which doesn't know it, gets an
# empty CLEAN item.
DOS_DIRS = {
    "6.22": {"dos": "C:\\DOS", "cmd": "C:\\DOS", "path": "C:\\DOS", "clean": ""},
    "7.1": {
        "dos": "C:\\WINDOWS",
        "cmd": "C:\\WINDOWS\\COMMAND",
        "path": "C:\\WINDOWS;C:\\WINDOWS\\COMMAND",
        "clean": "DOS=NOAUTO\n",
    },
}


def dos_files(version, preset):
    """CONFIG.SYS and AUTOEXEC.BAT for MS-DOS `version`, with the BLASTER
    and ULTRASND lines of `preset`, as bytes with CRLF line ends."""
    names = DOS_DIRS[version]
    p = PRESETS[preset]
    config = CONFIG_SYS.format(**names)
    autoexec = AUTOEXEC_BAT.format(
        blaster=p.get("blaster", "REM no Sound Blaster set up for this preset"),
        ultrasnd=p.get("ultrasnd", "REM no Gravis UltraSound in this preset"),
        **names,
    )
    return [
        ("\\CONFIG.SYS", config.replace("\n", "\r\n").encode("ascii")),
        ("\\AUTOEXEC.BAT", autoexec.replace("\n", "\r\n").encode("ascii")),
    ]


def ours(path, data):
    """Whether `data` is a CONFIG.SYS or AUTOEXEC.BAT that dos_files
    writes, for any version and preset, with any --boot item."""
    default = re.compile(rb"(?im)^MENUDEFAULT=[^\r\n]*")
    data = default.sub(b"MENUDEFAULT=", data)
    return any(
        default.sub(b"MENUDEFAULT=", written) == data
        for version in DOS_DIRS
        for preset in PRESETS
        for name, written in dos_files(version, preset)
        if name == path
    )


def write_dos_config(volume, version, preset):
    """Write CONFIG.SYS and AUTOEXEC.BAT into an open fat_image.Volume,
    keeping the old ones as CONFIG.OLD and AUTOEXEC.OLD. Files that this
    script wrote before aren't kept, so a second run doesn't put its own
    files over the system's in the .OLD ones."""
    msdos = None
    if version == "7.1":
        try:
            msdos = volume.read_file("\\MSDOS.SYS").decode("latin-1")
        except fat_image.FatError:
            sys.exit("no MSDOS.SYS on the image: 7.1 needs Windows 95 or 98 on it, "
                     "and MS-DOS 6.22 takes --dos-config 6.22")
    for path, data in dos_files(version, preset):
        try:
            old = volume.read_file(path)
        except fat_image.FatError:
            old = None
        if old is not None and not ours(path, old):
            backup = path.rsplit(".", 1)[0] + ".OLD"
            volume.write_file(backup, old)
            print(f"kept the old {path[1:]} as {backup[1:]}")
        volume.write_file(path, data)
        print(f"wrote {path[1:]}")
    if msdos is not None:
        text, _ = guest_probe.set_ini_value(msdos, "Options", "BootGUI", "0")
        text, _ = guest_probe.set_ini_value(text, "Options", "Logo", "0")
        volume.write_file("\\MSDOS.SYS", text.encode("latin-1"))
        print("set BootGUI=0 and Logo=0 in MSDOS.SYS")


def set_boot(volume, item):
    """Make the CONFIG.SYS menu start `item` by itself after 3 seconds."""
    try:
        text = volume.read_file("\\CONFIG.SYS").decode("latin-1")
    except fat_image.FatError:
        text = ""
    new, n = re.subn(r"(?im)^MENUDEFAULT=[^\r\n]*", f"MENUDEFAULT={item},3", text)
    if n == 0 or not re.search(rf"(?im)^\[{item}\][ \t\r]*$", text):
        sys.exit(f"CONFIG.SYS has no MENUDEFAULT line or no [{item}] item: write it "
                 "with --dos-config first")
    volume.write_file("\\CONFIG.SYS", new.encode("latin-1"))
    print(f"the boot menu starts {item}")


def copy_in(volume, host, guest):
    """Copy a host file, or a folder and everything in it, to `guest`. A
    file whose `guest` ends with a backslash or names a folder on the
    image goes into that folder under its own name."""
    into = guest.endswith(("\\", "/"))
    guest = guest.rstrip("\\/")
    if host.is_file():
        target = volume.lookup(guest) if fat_image.split_path(guest) else None
        if into or not fat_image.split_path(guest) or (target and target.is_dir):
            guest = f"{guest}\\{host.name}"
        files = [host]
    else:
        files = sorted(x for x in host.rglob("*") if x.is_file())
    for f in files:
        rel = [] if f == host else list(f.relative_to(host).parts)
        path = "\\".join([guest] + rel)
        try:
            volume.write_file(path, f.read_bytes())
        except fat_image.FatError as e:
            hint = ""
            if "8.3" in str(e):
                hint = " (the guest takes 8.3 names: rename it on the host first)"
            sys.exit(f"{f}: {e}{hint}")
    print(f"copied {len(files)} file(s) to {guest}")


def copy_arg(text):
    host, sep, guest = text.rpartition("=")
    if not sep or not host or not guest:
        raise argparse.ArgumentTypeError(f"{text!r} isn't HOST=GUEST")
    host = pathlib.Path(host)
    if not host.exists():
        raise argparse.ArgumentTypeError(f"no file or folder {host}")
    return host, guest


def megabytes(text):
    value = int(text)
    if value <= 0:
        raise argparse.ArgumentTypeError(f"{text} isn't more than 0")
    return value


def parse(argv=None):
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("preset", nargs="?", choices=sorted(PRESETS))
    p.add_argument("folder", nargs="?", type=pathlib.Path,
                   help="the machine's folder, made new; without it only --disk changes")
    p.add_argument("--list", action="store_true", help="list the presets")
    p.add_argument("--disk", type=pathlib.Path,
                   help="a hard disk image, the primary IDE master (C:); for the "
                   "changes below, a floppy image too")
    p.add_argument("--new-disk-mb", type=megabytes, metavar="MB",
                   help="make --disk empty, of this size, for installing a system on it")
    p.add_argument("--fix-heads", action="store_true",
                   help="set the heads in the disk's FAT boot sector to the BIOS's")
    p.add_argument("--cd", type=pathlib.Path, help="a CD image (ISO or CUE) for the first "
                   "IDE CD-ROM drive, D: in DOS")
    p.add_argument("--cd2", type=pathlib.Path, help="a CD image for a second drive")
    p.add_argument("--floppy", type=pathlib.Path, help="a floppy image for drive A:")
    p.add_argument("--set", type=guest_probe.set_arg, action="append", default=[],
                   metavar="SECTION.KEY=VALUE",
                   help="change the 86box.cfg, such as 'Machine.mem_size=32768'")
    p.add_argument("--dos-config", choices=sorted(DOS_DIRS), metavar="VERSION",
                   help="write CONFIG.SYS and AUTOEXEC.BAT for MS-DOS 6.22 or 7.1 into "
                   "--disk, with the sound cards' lines of the preset (or of 'dos')")
    p.add_argument("--boot", choices=BOOT_ITEMS,
                   help="the boot menu's item that --disk starts without a key")
    p.add_argument("--copy-in", type=copy_arg, action="append", default=[],
                   metavar="HOST=GUEST",
                   help="copy a file or folder into --disk, such as game='C:\\GAME'")
    a = p.parse_args(argv)
    if a.list:
        return a
    if a.folder and not a.preset:
        p.error("give a preset before the folder")
    if a.folder and a.folder.exists():
        p.error(f"{a.folder} is there already: give a new folder")
    changes = a.dos_config or a.boot or a.copy_in or a.fix_heads
    if not a.folder and not changes:
        p.error("give a preset and a folder, a change to --disk, or --list")
    if (changes or a.new_disk_mb) and not a.disk:
        p.error("--dos-config, --boot, --copy-in, --fix-heads and --new-disk-mb need --disk")
    if a.new_disk_mb and changes:
        p.error("--new-disk-mb makes an empty disk, with nothing on it to change")
    if a.disk and not a.new_disk_mb and not a.disk.exists():
        p.error(f"{a.disk} isn't there: give --new-disk-mb to make it")
    # 86Box starts with an empty drive, and says nothing, for an image
    # that isn't there.
    for name, image in (("--cd", a.cd), ("--cd2", a.cd2), ("--floppy", a.floppy)):
        if image and not image.is_file():
            p.error(f"{name}: no file {image}")
    if a.folder and a.disk and not a.new_disk_mb and is_floppy(a.disk):
        p.error(f"{a.disk} is a floppy image: give it to the machine with --floppy")
    return a


def main(argv=None):
    a = parse(argv)
    if a.list:
        for name, p in PRESETS.items():
            print(f"{name:14} {p['about']}")
        return
    if a.new_disk_mb:
        if a.disk.exists():
            sys.exit(f"{a.disk} is there already")
        cyls = guest_probe.cylinders(a.new_disk_mb * 1024 * 1024)
        with open(a.disk, "xb") as f:
            f.truncate(cyls * guest_probe.HEADS * guest_probe.SECTORS_PER_TRACK * 512)
        print(f"made {a.disk}, empty: partition and format it in the machine")
    elif a.disk:
        try:
            said = fit_disk(a.disk, a.fix_heads)
        except fat_image.FatError as e:
            said = f"no FAT volume found ({e}): fine for a disk not yet formatted"
        if said:
            print(f"{a.disk.name}: {said}", file=sys.stderr)
    if a.dos_config or a.boot or a.copy_in:
        with fat_image.Volume(a.disk, write=True) as v:
            if a.dos_config:
                write_dos_config(v, a.dos_config, a.preset or "dos")
            if a.boot:
                set_boot(v, a.boot)
            for host, guest in a.copy_in:
                copy_in(v, host, guest)
    if not a.folder:
        return
    cds = [cd for cd in (a.cd, a.cd2) if cd] or [None]
    cfg = run_86box.config(sections(a.preset, a.disk, cds, a.floppy, a.set))
    a.folder.mkdir(parents=True)
    (a.folder / "nvr").mkdir()
    if PRESETS[a.preset]["sections"]["Machine"]["machine"] == "ax6bc":
        (a.folder / "nvr" / "ax6bc.nvr").write_bytes(guest_probe.award_cmos())
    (a.folder / "86box.cfg").write_text(cfg, newline="\n")
    note = PRESETS[a.preset].get("note")
    if note:
        print(note.replace("FOLDER", str(a.folder)))
    print(f"start it with: 86Box -P {a.folder}")


if __name__ == "__main__":
    main()
