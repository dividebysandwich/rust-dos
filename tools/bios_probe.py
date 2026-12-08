#!/usr/bin/env python3
"""Run a BIOS probe on real BIOSes in 86Box and on rust-dos, and compare.

    python tools/bios_probe.py PROBE.asm --rust-dos RUST_DOS [--86box 86BOX]
        [--cards vga,et4000ax,...] [--record N] [--out RESULTS.txt]

PROBE.asm is a boot-sector probe built on tools/bios_probe/boot.inc
(copy tools/bios_probe/template.asm). The script assembles it with NASM,
puts it on a 1.44 MB floppy image, and boots one copy of the image in
86Box for each video card, each card with its own original BIOS ROM, and
one in rust-dos (`rust-dos run BOOT`). All of them run at once, with no
input: each one is stopped once its results are on its image, or after
--timeout seconds. It then prints each machine's bytes, --record bytes a
line, and marks where rust-dos differs from the real BIOSes.

86Box runs the real BIOS of an AMI 286 board with each card. The script
writes the board's CMOS, so the BIOS boots without asking for its setup.
86Box opens a window for each machine. Nothing is typed into it.

Needs NASM (`--nasm`, or on PATH) and 86Box with its ROM set
(`--86box`, or the RUST_DOS_86BOX environment variable). docs/
real-behaviour.md ("BIOS probes") says how to set them up. Without
86Box (`--no-86box`) it runs rust-dos alone.
"""

import argparse
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
INCLUDE = HERE / "bios_probe"
MAGIC = b"RDPROBE1"
IMAGE_SIZE = 1474560
RESULT_OFFSET = 18 * 512
RESULT_SECTORS = 8
RESULT_MAX = RESULT_SECTORS * 512 - 10

# 86Box's names of the cards, with what their BIOS is. Five vendors'
# BIOSes, all ISA, all in 86Box's ROM set.
CARDS = {
    "vga": "IBM VGA",
    "et4000ax": "Tseng Labs ET4000AX",
    "cl_gd5428_isa": "Cirrus Logic GD5428",
    "tvga8900d": "Trident TVGA8900D",
    "pvga1a": "Paradise PVGA1A",
}
MACHINE = "ami286"
MACHINE_NVR = "ami286.nvr"
MEMORY_KB = 640


def at_cmos(size=128, base_kb=MEMORY_KB):
    """A valid AT CMOS: one 1.44 MB floppy drive, EGA or VGA, base_kb of
    base memory and no extended memory, so the BIOS boots without its
    setup's prompt."""
    c = bytearray(size)
    c[0x0A], c[0x0B], c[0x0D] = 0x26, 0x02, 0x80  # RTC running, CMOS valid
    c[0x10] = 0x40  # drive A: 1.44 MB, no drive B:
    c[0x14] = 0x01  # one floppy drive; display 00, EGA or VGA
    c[0x15], c[0x16] = base_kb & 0xFF, base_kb >> 8
    c[0x32] = 0x19  # the century, BCD
    total = sum(c[0x10:0x2E])
    c[0x2E], c[0x2F] = total >> 8, total & 0xFF
    return bytes(c)


def config(card, image):
    return f"""[General]
confirm_exit = 0
confirm_reset = 0
confirm_save = 0
sound_muted = 1
update_check = 0
vid_renderer = qt_software

[Machine]
machine = {MACHINE}
mem_size = {MEMORY_KB}

[Video]
gfxcard = {card}

[Floppy and CD-ROM drives]
fdd_01_type = 35_2hd
fdd_01_fn = {pathlib.Path(image).as_posix()}
fdd_02_type = none
"""


def results(image):
    """The probe's bytes from an image, or None before it has written them.
    Raises ValueError if the probe stored more than the results' sectors
    hold."""
    with open(image, "rb") as f:
        f.seek(RESULT_OFFSET)
        block = f.read(RESULT_SECTORS * 512)
    if not block.startswith(MAGIC):
        return None
    count = int.from_bytes(block[8:10], "little")
    if count > RESULT_MAX:
        raise ValueError(f"the probe stored {count} bytes, more than the {RESULT_MAX} it may")
    return block[10 : 10 + count]


def assemble(nasm, source, out):
    subprocess.run(
        [nasm, "-f", "bin", "-w+error", f"-I{INCLUDE}{os.sep}", str(source), "-o", str(out)],
        check=True,
    )
    code = pathlib.Path(out).read_bytes()
    if len(code) > 17 * 512:
        sys.exit(f"{source}: {len(code)} bytes of code, more than the 17 sectors boot.inc loads")
    return code


def write_image(path, code):
    with open(path, "wb") as f:
        f.write(code.ljust(IMAGE_SIZE, b"\0"))


def start_86box(box, work, card, code):
    vm = work / card
    (vm / "nvr").mkdir(parents=True)
    image = vm / "probe.img"
    write_image(image, code)
    (vm / "nvr" / MACHINE_NVR).write_bytes(at_cmos())
    (vm / "86box.cfg").write_text(config(card, image))
    proc = subprocess.Popen(
        [box, "-P", str(vm), "-N"],
        cwd=vm,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return proc, image


def start_rust_dos(exe, work, code):
    folder = work / "rust-dos"
    folder.mkdir()
    image = folder / "probe.img"
    write_image(image, code)
    # `rust-dos run` types its standard input at the emulated keyboard:
    # give it none, so nothing from the caller's console reaches the probe.
    proc = subprocess.Popen(
        [exe, "run", "-d", str(folder), "BOOT", "probe.img"],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return proc, image


def wait_all(runs, timeout):
    """Wait until each run's results are on its image, then stop it. The
    caller stops the runs still going if this raises."""
    found = {}
    start = time.monotonic()
    while len(found) < len(runs) and time.monotonic() - start < timeout:
        time.sleep(1)
        for name, (proc, image) in runs.items():
            if name in found:
                continue
            data = results(image)
            if data is not None:
                found[name] = data
                time.sleep(1)  # let the emulator finish the write
                found[name] = results(image)
                proc.kill()
            elif proc.poll() is not None:
                found[name] = None
    stop_all(runs)
    return {name: found.get(name) for name in runs}


def stop_all(runs):
    """Stop every run's process that is still going, and wait for it."""
    for proc, _ in runs.values():
        if proc.poll() is None:
            proc.kill()
        proc.wait()


def report(found, record, rust_name="rust-dos"):
    """The table of results, one machine a block, `record` bytes a line.
    A line of rust-dos's is marked where it matches no real BIOS's."""
    lines = []
    real = {n: d for n, d in found.items() if n != rust_name and d is not None}
    width = max([len(n) for n in found] + [8])
    for name, data in found.items():
        label = CARDS.get(name, name)
        if data is None:
            lines.append(f"{name:<{width}}  no results ({label})")
            continue
        lines.append(f"{name:<{width}}  {len(data)} bytes ({label})")
        for i in range(0, len(data), record):
            chunk = data[i : i + record]
            mark = ""
            if name == rust_name and real:
                others = {d[i : i + record] for d in real.values()}
                if chunk not in others:
                    mark = "  <- differs from every real BIOS"
            lines.append(f"{'':<{width}}  {i // record:3}: {chunk.hex(' ')}{mark}")
    agree = len({d for d in real.values()}) == 1
    if real:
        lines.append(
            "The real BIOSes agree."
            if agree
            else "The real BIOSes differ: say which one rust-dos follows, and why."
        )
    return "\n".join(lines) + "\n"


def positive(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError(f"{text} isn't 1 or more")
    return value


def main():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("probe", type=pathlib.Path, help="the probe's .asm file")
    p.add_argument("--rust-dos", help="the rust-dos program to compare")
    p.add_argument("--86box", dest="box", default=os.environ.get("RUST_DOS_86BOX"),
                   help="86Box's program [RUST_DOS_86BOX]")
    p.add_argument("--no-86box", action="store_true", help="run rust-dos alone")
    p.add_argument("--cards", default=",".join(CARDS),
                   help="86Box's video cards, comma-separated [%(default)s]")
    p.add_argument("--nasm", default=shutil.which("nasm") or "nasm", help="NASM's program")
    p.add_argument("--record", type=positive, default=16, help="bytes a line [%(default)s]")
    p.add_argument("--timeout", type=positive, default=120,
                   help="seconds a run may take [%(default)s]")
    p.add_argument("--out", type=pathlib.Path, help="also write the table to this file")
    p.add_argument("--keep", action="store_true", help="keep the work folder")
    a = p.parse_args()

    if not a.no_86box and not a.box:
        sys.exit("no 86Box: give --86box or RUST_DOS_86BOX, or --no-86box")
    if a.no_86box and not a.rust_dos:
        sys.exit("nothing to run: give --rust-dos")

    work = pathlib.Path(tempfile.mkdtemp(prefix="bios-probe-"))
    runs = {}
    try:
        code = assemble(a.nasm, a.probe, work / "probe.bin")
        if not a.no_86box:
            for card in a.cards.split(","):
                runs[card] = start_86box(a.box, work, card, code)
        if a.rust_dos:
            runs["rust-dos"] = start_rust_dos(a.rust_dos, work, code)
        try:
            found = wait_all(runs, a.timeout)
        except ValueError as e:
            sys.exit(f"{a.probe}: {e}")
        table = report(found, a.record)
        sys.stdout.write(table)
        if a.out:
            a.out.write_text(table, newline="\n")
    finally:
        # Leave no emulator running after a failed start, an error or
        # Ctrl+C.
        stop_all(runs)
        if a.keep:
            print(f"work folder: {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
