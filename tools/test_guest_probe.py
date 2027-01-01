#!/usr/bin/env python3
"""Tests of guest_probe.py, fat_image.py, run_86box.py and window_shot.py's
own logic, on made-up disk images, with no 86Box, rust-dos or windows:

    python tools/test_guest_probe.py
"""

import argparse
import contextlib
import datetime
import io
import importlib.util
import pathlib
import struct
import sys
import tempfile
import unittest
import zlib
from unittest import mock

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


fat_image = load("fat_image")
run_86box = load("run_86box")
window_shot = load("window_shot")
guest_probe = load("guest_probe")

WHEN = datetime.datetime(1999, 5, 5, 12, 0, 0)


def boot_sector(kind, total, spc, fat_sectors, reserved, root_entries, hidden=0, heads=2):
    b = bytearray(512)
    b[0:3] = b"\xeb\x3c\x90"
    b[3:11] = b"TESTFAT "
    struct.pack_into("<HBHBH", b, 11, 512, spc, reserved, 2, root_entries)
    struct.pack_into("<H", b, 19, total if total < 0x10000 and kind != 32 else 0)
    b[21] = 0xF8 if hidden else 0xF0
    struct.pack_into("<H", b, 22, 0 if kind == 32 else fat_sectors)
    struct.pack_into("<HHI", b, 24, 63 if hidden else 18, heads, hidden)
    struct.pack_into("<I", b, 32, total if total >= 0x10000 or kind == 32 else 0)
    if kind == 32:
        struct.pack_into("<IHHIHH", b, 36, fat_sectors, 0, 0, 2, 1, 6)
    b[510:512] = b"\x55\xaa"
    return b


def make_image(path, kind, partitioned=False, heads=None):
    """A freshly formatted FAT12 floppy, or a FAT16 or FAT32 volume, in a
    partition of a disk with an MBR if `partitioned`."""
    if kind == 12:
        total, spc, fat_sectors, reserved, root = 2880, 1, 9, 1, 224
    elif kind == 16:
        total, spc, fat_sectors, reserved, root = 20000, 1, 80, 1, 32
    else:
        total, spc, fat_sectors, reserved, root = 70000, 1, 560, 32, 0
    hidden = 63 if partitioned else 0
    heads = heads or (16 if partitioned else 2)
    size = (hidden + total) * 512
    data = bytearray(size)
    base = hidden * 512
    data[base : base + 512] = boot_sector(kind, total, spc, fat_sectors, reserved, root, hidden,
                                          heads)
    fat = base + reserved * 512
    media = data[base + 21]
    for i in range(2):
        f = fat + i * fat_sectors * 512
        if kind == 12:
            data[f : f + 3] = bytes([media, 0xFF, 0xFF])
        elif kind == 16:
            data[f : f + 4] = bytes([media, 0xFF, 0xFF, 0xFF])
        else:
            struct.pack_into("<III", data, f, 0x0FFFFF00 | media, 0x0FFFFFFF, 0x0FFFFFFF)
    if kind == 32:
        fsinfo = base + 512
        data[fsinfo : fsinfo + 4] = b"RRaA"
        data[fsinfo + 484 : fsinfo + 488] = b"rrAa"
        struct.pack_into("<II", data, fsinfo + 488, 1000, 3)
        data[fsinfo + 510 : fsinfo + 512] = b"\x55\xaa"
        data[base + 6 * 512 : base + 7 * 512] = data[base : base + 512]
    if partitioned:
        e = 446
        data[e] = 0x80
        data[e + 4] = 0x0C if kind == 32 else 0x06
        struct.pack_into("<II", data, e + 8, hidden, total)
        data[510:512] = b"\x55\xaa"
    pathlib.Path(path).write_bytes(bytes(data))


class Images(unittest.TestCase):
    def path(self, name="disk.img"):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        return pathlib.Path(folder.name) / name


class FatVolumes(Images):
    def round_trip(self, kind, partitioned):
        image = self.path()
        make_image(image, kind, partitioned)
        # Shift each 256-byte ramp by one so all five clusters differ.
        payload = bytes((i + i // 256) % 256 for i in range(2304))
        with fat_image.Volume(image, write=True) as v:
            self.assertEqual(v.kind, kind)
            v.write_file("C:\\PROBE\\SUB\\LOG.TXT", payload, WHEN)
            v.write_file("\\ROOT.BIN", b"x", WHEN)
        # Check the on-disk entry without using Volume's offsets.
        # The floppy root follows sector 0 and two nine-sector FATs.
        # The partitions start at 63, with 1 + 2*80 or 32 + 2*560
        # sectors before the root. FAT32 keeps it in cluster 2.
        root, data = {12: (19, 33), 16: (224, 226), 32: (1215, 1215)}[kind]
        with image.open("rb") as f:
            f.seek(root * 512 + 32)  # second entry, after PROBE
            entry = f.read(32)
            self.assertEqual(entry[:12], b"ROOT    BIN\x20")
            # Last write at noon on 5 May 1999, size one byte.
            self.assertEqual(entry[22:26], b"\x00\x60\xa5\x26")
            self.assertEqual(entry[28:32], b"\x01\x00\x00\x00")
            cluster = int.from_bytes(entry[26:28], "little")
            if kind == 32:
                cluster |= int.from_bytes(entry[20:22], "little") << 16
            f.seek((data + cluster - 2) * 512)
            self.assertEqual(f.read(1), b"x")
        with fat_image.Volume(image) as v:
            self.assertEqual(v.read_file("probe/sub/log.txt"), payload)
            self.assertEqual(v.read_file("ROOT.BIN"), b"x")
            names = [e.name for e in v.entries(v.lookup("PROBE\\SUB").cluster)]
            self.assertEqual(names, [".", "..", "LOG.TXT"])
            # "." and ".." of a folder made here
            sub = v.lookup("PROBE")
            dots = v.read_at(v.cluster_offset(sub.cluster), 64)
            self.assertEqual(dots[0:11], b".          ")
            self.assertEqual(dots[32:43], b"..         ")
            self.assertEqual(struct.unpack_from("<H", dots, 32 + 26)[0], 0)
            first, second = (v.read_at(v.fat_offset + i * v.fat_bytes, v.fat_bytes)
                             for i in range(2))
            self.assertEqual(first, second)
        return image

    def test_fat12_floppy(self):
        self.round_trip(12, False)

    def test_fat16_partition(self):
        self.round_trip(16, True)

    def test_fat32_partition(self):
        image = self.round_trip(32, True)
        with open(image, "rb") as f:
            f.seek(63 * 512 + 512 + 488)
            self.assertEqual(f.read(8), b"\xff" * 8)

    def test_replacing_a_file_frees_its_old_clusters(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("A.TXT", b"a" * 5000, WHEN)
            used = sum(1 for n in range(2, v.clusters + 2) if v.get(n))
            v.write_file("a.txt", b"b" * 10, WHEN)
            self.assertEqual(sum(1 for n in range(2, v.clusters + 2) if v.get(n)), used - 9)
            self.assertEqual(v.read_file("A.TXT"), b"b" * 10)
            self.assertEqual(len(v.entries()), 1)

    def test_delete_frees_clusters_and_marks_the_entry(self):
        image = self.path()
        make_image(image, 16, True)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("GONE.TXT", b"z" * 2000, WHEN)
            self.assertTrue(v.delete("gone.txt"))
            self.assertFalse(v.delete("gone.txt"))
            self.assertEqual(sum(1 for n in range(2, v.clusters + 2) if v.get(n)), 0)
            self.assertEqual(v.entries(), [])
        with image.open("rb") as f:
            f.seek(224 * 512)  # first FAT16 root slot
            self.assertEqual(f.read(1), b"\xe5")

    def test_an_empty_file_has_no_clusters(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("EMPTY", b"", WHEN)
            self.assertEqual(v.read_file("EMPTY"), b"")
            self.assertEqual(v.lookup("EMPTY").cluster, 0)

    def test_a_folder_grows_past_one_cluster(self):
        image = self.path()
        make_image(image, 16, True)
        with fat_image.Volume(image, write=True) as v:
            for i in range(40):  # 16 entries a 512-byte cluster
                v.write_file(f"DIR\\F{i}.TXT", str(i).encode(), WHEN)
            folder = v.lookup("DIR").cluster
            self.assertEqual(len(v.chain(folder)), 3)
            for i in range(40):
                with self.subTest(file=i):
                    self.assertEqual(v.read_file(f"DIR\\F{i}.TXT"), str(i).encode())
            self.assertEqual(len(v.entries(folder)), 42)

    def test_the_fixed_root_folder_fills_up(self):
        image = self.path()
        make_image(image, 16, True)
        with fat_image.Volume(image, write=True) as v:
            for i in range(32):
                v.write_file(f"F{i}", b"", WHEN)
            with self.assertRaises(fat_image.FatError):
                v.write_file("ONEMORE", b"", WHEN)
        with fat_image.Volume(image) as v:
            self.assertCountEqual([e.name for e in v.entries()], [f"F{i}" for i in range(32)])

    def test_fat12_entries_pack_three_nibbles(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            v.set(2, 0xABC)
            v.set(3, 0x123)
            self.assertEqual(v.fat[3:6], bytes([0xBC, 0x3A, 0x12]))
            self.assertEqual((v.get(2), v.get(3)), (0xABC, 0x123))

    def test_a_long_name_finds_its_file(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("MYDOCU~1.TXT", b"hi", WHEN)
            e = v.lookup("MYDOCU~1.TXT")
            name = "My Docs.txt".encode("utf-16-le") + b"\0\0"
            name = name.ljust(26, b"\xff")
            lfn = bytearray(32)
            lfn[0] = 0x41
            lfn[1:11], lfn[11], lfn[14:26], lfn[28:32] = name[:10], 0x0F, name[10:22], name[22:26]
            # Move the short entry down a slot, with its long name
            # before it.
            v.write_at(e.offset + 32, e.raw)
            v.write_at(e.offset, bytes(lfn))
            self.assertEqual(v.read_file("my docs.txt"), b"hi")
            self.assertTrue(v.delete("My Docs.txt"))
            self.assertEqual(v.read_at(e.offset, 1), b"\xe5")

    def test_names_need_an_8_3_form(self):
        for bad in ("LONGFILENAME.TXT", "A.LONG", "SPACE X", "A.B.C", "", "X."):
            with self.assertRaises(fat_image.FatError, msg=bad):
                fat_image.short_name(bad)
        self.assertEqual(fat_image.short_name("chpop.exe"), b"CHPOP   EXE")

    def test_a_bad_name_takes_no_cluster_and_makes_no_folder(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            for bad in ("NEW\\LONG NAME.TXT", "LONG FOLDER\\X.TXT"):
                with self.assertRaises(fat_image.FatError, msg=bad):
                    v.write_file(bad, b"x", WHEN)
            self.assertEqual(v.entries(), [])
            self.assertEqual(sum(1 for n in range(2, v.clusters + 2) if v.get(n)), 0)

    def test_the_active_fat_partition_is_used(self):
        image = self.path()
        make_image(image, 16, True)
        data = bytearray(image.read_bytes())
        data[446:462], data[462:478] = bytes(16), data[446:462]
        data[462] = 0x80
        image.write_bytes(bytes(data))
        self.assertEqual(fat_image.find_volume(image), 63 * 512)

    def test_an_image_without_fat_is_refused(self):
        image = self.path()
        image.write_bytes(bytes(4096))
        with self.assertRaises(fat_image.FatError):
            fat_image.find_volume(image)


class Disk(Images):
    def test_cylinders_round_up(self):
        per = 16 * 63 * 512
        self.assertEqual(guest_probe.cylinders(4064 * per), 4064)
        self.assertEqual(guest_probe.cylinders(2097152000), 4064)

    def test_the_bios_heads_of_a_2gb_disk_are_64(self):
        self.assertEqual(guest_probe.bios_heads(4064), 64)
        self.assertEqual(guest_probe.bios_heads(1024), 16)
        self.assertEqual(guest_probe.bios_heads(1025), 32)
        self.assertEqual(guest_probe.bios_heads(8192), 128)
        self.assertEqual(guest_probe.bios_heads(16383), 255)

    def test_the_copy_is_padded_and_its_heads_set(self):
        image = self.path("w98.img")
        make_image(image, 32, True, heads=128)
        before = image.read_bytes()
        work = image.parent / "work"
        work.mkdir()
        out, what, cyls, note = guest_probe.copy_image(image, work, "windows")
        self.assertEqual(image.read_bytes(), before)
        self.assertEqual((what, cyls), ("disk", 70))
        self.assertEqual(out.stat().st_size, 70 * 16 * 63 * 512)
        self.assertIn("from 128 to 16", note)
        data = out.read_bytes()
        for sector in (63, 63 + 6):
            self.assertEqual(struct.unpack_from("<H", data, sector * 512 + 26)[0], 16)

    def test_a_floppy_is_copied_as_it_is(self):
        image = self.path("dos.img")
        make_image(image, 12)
        work = image.parent / "work"
        work.mkdir()
        out, what, _, note = guest_probe.copy_image(image, work, "dos")
        self.assertEqual((what, note), ("floppy", None))
        self.assertEqual(out.read_bytes(), image.read_bytes())
        with self.assertRaises(fat_image.FatError):
            guest_probe.copy_image(image, work, "windows")


class Machine(unittest.TestCase):
    def test_a_hard_disk_gets_its_geometry(self):
        s = guest_probe.machine("windows", "D:/x/disk.img", "disk", 4064)
        self.assertEqual(s["Hard disks"]["hdd_01_parameters"], "63, 16, 4064, 0, ide")
        self.assertEqual(s["Machine"]["mem_size"], "131072")
        self.assertNotIn("fdd_01_fn", s["Floppy and CD-ROM drives"])

    def test_a_floppy_goes_in_drive_a_and_overrides_apply(self):
        s = guest_probe.machine("dos", "D:/x/floppy.img", "floppy", 0,
                                [("Video", "gfxcard", "voodoo3_3k_pci"), ("New", "k", "v")])
        self.assertNotIn("Hard disks", s)
        self.assertTrue(s["Floppy and CD-ROM drives"]["fdd_01_fn"].endswith("floppy.img"))
        self.assertEqual(s["Video"]["gfxcard"], "voodoo3_3k_pci")
        self.assertEqual(s["New"], {"k": "v"})
        self.assertEqual(guest_probe.MACHINES["dos"]["Video"]["gfxcard"], "virge_pci")

    def test_the_cmos_sums_match(self):
        c = guest_probe.award_cmos()
        self.assertEqual(len(c), 256)
        self.assertEqual((c[0x2E] << 8) | c[0x2F], sum(c[0x10:0x2E]))
        self.assertEqual((c[0x7D] << 8) | c[0x7E], sum(c[0x40:0x7B]))
        self.assertEqual(c[0x15] | (c[0x16] << 8), 640)

    def test_config_puts_general_first_and_merges_it(self):
        text = run_86box.config({"Machine": {"machine": "ax6bc"},
                                 "General": {"vid_renderer": "qt_opengl"}})
        self.assertTrue(text.startswith("[General]\nconfirm_exit = 0\n"))
        self.assertIn("vid_renderer = qt_opengl\n", text)
        self.assertNotIn("qt_software", text)
        self.assertTrue(text.endswith("\n[Machine]\nmachine = ax6bc\n"))


class GuestFiles(Images):
    def test_ini_value_is_replaced_in_its_section_only(self):
        text = "[other]\r\nrun=keep\r\n[Windows]\r\nload=\r\nRUN=old\r\n[x]\r\nrun=y\r\n"
        new, old = guest_probe.set_ini_value(text, "windows", "run", "C:\\P.EXE")
        self.assertEqual(old, "old")
        self.assertEqual(new, "[other]\r\nrun=keep\r\n[Windows]\r\nload=\r\nrun=C:\\P.EXE\r\n"
                              "[x]\r\nrun=y\r\n")

    def test_ini_key_and_section_are_added(self):
        new, old = guest_probe.set_ini_value("[windows]\nload=\n", "windows", "run", "P")
        self.assertEqual((new, old), ("[windows]\nrun=P\nload=\n", None))
        new, _ = guest_probe.set_ini_value("[desktop]\r\nx=1", "windows", "run", "P")
        self.assertEqual(new, "[desktop]\r\nx=1\r\n[windows]\r\nrun=P\r\n")

    def test_append_line_drops_the_end_of_file_mark(self):
        self.assertEqual(guest_probe.append_line("@ECHO OFF\r\nPATH C:\\\x1a", "P"),
                         "@ECHO OFF\r\nPATH C:\\\r\nP\r\n")
        self.assertEqual(guest_probe.append_line("", "P"), "P\r\n")

    def test_install_on_windows_sets_run_and_removes_the_old_log(self):
        image = self.path()
        make_image(image, 32, True)
        host = image.parent / "probe.exe"
        host.write_bytes(b"MZ")
        with fat_image.Volume(image, write=True) as v:
            v.write_file("WINDOWS\\WIN.INI", b"[windows]\r\nload=\r\nrun=OLD.EXE\r\n", WHEN)
            v.write_file("PRB\\PRB.TXT", b"stale", WHEN)
            said = guest_probe.install(v, "windows", [(host, "C:\\PRB\\PRB.EXE")], [],
                                       "C:\\PRB\\PRB.EXE", "C:\\PRB\\PRB.TXT", "C:\\WINDOWS")
            self.assertIn("OLD.EXE", said)
            self.assertEqual(v.read_file("WINDOWS\\WIN.INI"),
                             b"[windows]\r\nload=\r\nrun=C:\\PRB\\PRB.EXE\r\n")
            self.assertIsNone(v.lookup("PRB\\PRB.TXT"))
            self.assertEqual(v.read_file("PRB\\PRB.EXE"), b"MZ")

    def test_install_on_dos_appends_to_autoexec(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("AUTOEXEC.BAT", b"@ECHO OFF\r\n", WHEN)
            v.write_file("BIG.HLP", b"h", WHEN)
            guest_probe.install(v, "dos", [], ["A:\\BIG.HLP"], "A:\\P.COM > A:\\R.TXT",
                                "A:\\R.TXT", "C:\\WINDOWS")
            self.assertEqual(v.read_file("AUTOEXEC.BAT"), b"@ECHO OFF\r\nA:\\P.COM > A:\\R.TXT\r\n")
            self.assertIsNone(v.lookup("BIG.HLP"))
        self.assertIsNone(guest_probe.read_log(image, "A:\\R.TXT"))


class Arguments(unittest.TestCase):
    def test_put_splits_at_the_last_equals_sign(self):
        with tempfile.NamedTemporaryFile(delete=False) as f:
            pass
        self.addCleanup(pathlib.Path(f.name).unlink)
        host, guest = guest_probe.put_arg(f"{f.name}=C:\\X\\X.EXE")
        self.assertEqual((host, guest), (pathlib.Path(f.name), "C:\\X\\X.EXE"))
        with self.assertRaises(argparse.ArgumentTypeError):
            guest_probe.put_arg(f"{f.name}")

    def test_parse_refuses_runs_with_parts_missing(self):
        base = ["--kind", "windows", "--86box", "86Box.exe", "--image", "w.img"]
        for argv in (
            base + ["--log", "C:\\L.TXT"],  # no --run
            ["--kind", "dos", "--run", "P", "--log", "L", "--no-86box"],  # nothing to run
            ["--kind", "dos", "--setup", "m"],  # --setup without --image
        ):
            with self.assertRaises(SystemExit, msg=argv), \
                    contextlib.redirect_stderr(io.StringIO()):
                guest_probe.parse(argv)
        a = guest_probe.parse(base + ["--run", "P", "--log", "L", "--done", "done"])
        self.assertEqual((a.box, a.done, a.settle), ("86Box.exe", "done", 15.0))

    def test_set_takes_a_section_with_spaces(self):
        self.assertEqual(guest_probe.set_arg("Floppy and CD-ROM drives.fdd_02_type=35_2hd"),
                         ("Floppy and CD-ROM drives", "fdd_02_type", "35_2hd"))
        with self.assertRaises(argparse.ArgumentTypeError):
            guest_probe.set_arg("gfxcard=vga")


class Waiting(unittest.TestCase):
    def test_done_ends_the_wait_at_once(self):
        logs = iter([None, b"a\r\n", b"a\r\ndone\r\n"])
        r = guest_probe.Run("86Box", None, lambda: next(logs))
        for now in (0, 2, 4):
            r.check(now, "done", 15)
        self.assertTrue(r.complete)
        self.assertEqual(r.log, b"a\r\ndone\r\n")

    def test_done_has_to_be_a_line_of_its_own(self):
        logs = iter([b"a\r\nabandoned\r\n", b"a\r\nabandoned\r\n  done \r\n"])
        r = guest_probe.Run("86Box", None, lambda: next(logs))
        r.check(0, "done", 15)
        self.assertFalse(r.complete)
        r.check(2, "done", 15)
        self.assertTrue(r.complete)

    def test_without_done_the_log_has_to_settle(self):
        logs = iter([b"a", b"ab", b"ab", b"ab"])
        r = guest_probe.Run("86Box", None, lambda: next(logs))
        r.check(0, None, 5)
        r.check(2, None, 5)
        r.check(6, None, 5)
        self.assertFalse(r.complete)
        r.check(7, None, 5)
        self.assertTrue(r.complete)


class Report(Images):
    def report(self, run):
        out = self.path("out.txt")
        out.write_bytes(b"kept\n")
        a = argparse.Namespace(raw=False, out=out, rust_dos_out=None)
        stdout = io.TextIOWrapper(io.BytesIO(), encoding="cp1252")
        with contextlib.redirect_stdout(stdout):
            ok = guest_probe.report([run], a)
        stdout.flush()
        return ok, out.read_bytes(), stdout.buffer.getvalue()

    def test_an_incomplete_log_is_printed_but_not_written(self):
        r = guest_probe.Run("86Box", None, None)
        r.last = b"half\r\n"
        ok, out, printed = self.report(r)
        self.assertFalse(ok)
        self.assertEqual(out, b"kept\n")
        self.assertIn(b"half\n", printed)

    def test_a_complete_log_is_written_with_its_bytes(self):
        r = guest_probe.Run("86Box", None, None)
        # cp437's e acute, which cp1252 has no character for as latin-1
        r.log, r.complete = b"caf\x82\r\ndone\r\n", True
        ok, out, printed = self.report(r)
        self.assertTrue(ok)
        self.assertEqual(out, b"caf\x82\ndone\n")
        self.assertIn(b"caf\x82\ndone\n", printed)


class Cd(Images):
    def disc(self, name, files):
        """A folder with a disc's files, `files` a dict of names to bytes,
        and the path of `name` in it."""
        folder = self.path("it's a disc")
        folder.mkdir()
        for n, data in files.items():
            (folder / n).write_bytes(data)
        return folder / name

    def test_rewrite_cue_renames_every_file_line(self):
        text = ('FILE "Game\'s Disc (Track 1).bin" BINARY\r\n'
                "  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n"
                "FILE Track2.BIN BINARY\r\n  TRACK 02 AUDIO\r\n"
                '  FILE "audio.wav" WAVE\r\n')
        new, names = guest_probe.rewrite_cue(text)
        self.assertEqual(names, [("Game's Disc (Track 1).bin", "track01.bin"),
                                 ("Track2.BIN", "track02.bin"),
                                 ("audio.wav", "track03.wav")])
        self.assertEqual(new, 'FILE "track01.bin" BINARY\r\n'
                              "  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n"
                              'FILE "track02.bin" BINARY\r\n  TRACK 02 AUDIO\r\n'
                              '  FILE "track03.wav" WAVE\r\n')

    def test_a_cue_without_file_lines_or_a_closing_quote_is_refused(self):
        for text in ("TRACK 01 MODE1/2352\n", 'FILE "a.bin BINARY\n'):
            with self.assertRaises(guest_probe.CdError, msg=text):
                guest_probe.rewrite_cue(text)

    def test_a_cue_and_its_tracks_get_plain_names(self):
        cue = self.disc("Game's Disc.cue", {
            "Game's Disc.cue": b'FILE "Game\'s Disc (Track 1).bin" BINARY\n'
                               b"  TRACK 01 MODE1/2352\n"
                               b'FILE "Game\'s Disc (Track 2).bin" BINARY\n'
                               b"  TRACK 02 AUDIO\n",
            "Game's Disc (Track 1).bin": b"data",
            "Game's Disc (Track 2).bin": b"audio",
        })
        out = guest_probe.stage_cd(cue, cue.parent.parent / "cd")
        self.assertEqual(out.name, "disc.cue")
        self.assertEqual(out.read_bytes(), b'FILE "track01.bin" BINARY\n  TRACK 01 MODE1/2352\n'
                                           b'FILE "track02.bin" BINARY\n  TRACK 02 AUDIO\n')
        self.assertEqual((out.parent / "track01.bin").read_bytes(), b"data")
        self.assertEqual((out.parent / "track02.bin").read_bytes(), b"audio")

    def test_a_missing_track_is_named(self):
        cue = self.disc("d.cue", {"d.cue": b'FILE "gone.bin" BINARY\n'})
        with self.assertRaisesRegex(guest_probe.CdError, "gone.bin"):
            guest_probe.stage_cd(cue, cue.parent.parent / "cd")

    def test_a_byte_order_mark_and_tabs_still_find_the_file_lines(self):
        new, names = guest_probe.rewrite_cue('\xef\xbb\xbfFILE\t"a b.bin"\tBINARY\n'
                                             "FILE\tc.bin\tBINARY\n")
        self.assertEqual(names, [("a b.bin", "track01.bin"), ("c.bin", "track02.bin")])
        self.assertEqual(new, 'FILE "track01.bin" BINARY\nFILE "track02.bin" BINARY\n')

    def test_only_line_ends_split_a_cue(self):
        # 85h is an ellipsis in Windows-1252, and 0Ch a form feed.
        text = 'REM COMMENT "Part\x85 one\x0c"\rFILE "x.bin" BINARY\r'
        new, _ = guest_probe.rewrite_cue(text)
        self.assertEqual(new, 'REM COMMENT "Part\x85 one\x0c"\nFILE "track01.bin" BINARY\n')

    def test_tracks_are_found_as_rust_dos_finds_them(self):
        cue = self.disc("Disc.cue", {
            "Disc.cue": 'FILE "C:\\Rips\\Caf\u00e9\\TRACK 1.BIN" BINARY\n'
                        'FILE "audio\\Track 2.bin" BINARY\n'
                        'FILE "Track 3.bin" BINARY\n'.encode("utf-8"),
            "track 1.bin": b"one",
            "Track 2.bin": b"two",
            "Track 3.bin": b"three",
        })
        (cue.parent / "AUDIO").mkdir()
        (cue.parent / "AUDIO" / "Track 2.bin").write_bytes(b"below")
        (cue.parent / "Disc.SUB").write_bytes(b"sub")
        (cue.parent / "Track 3.subcode").write_bytes(b"subcode")
        out = guest_probe.stage_cd(cue, cue.parent.parent / "cd")
        files = {p.name: p.read_bytes() for p in out.parent.iterdir() if p.name != "disc.cue"}
        self.assertEqual(files, {"track01.bin": b"one", "track02.bin": b"below",
                                 "track03.bin": b"three", "disc.sub": b"sub",
                                 "track03.subcode": b"subcode"})

    def test_stage_cd_copies_companion_pregap_files(self):
        cue = self.disc("Fun&Learning.cue", {
            "Fun&Learning.cue": b'FILE "Fun&Learning.bin" BINARY\n  TRACK 01 MODE1/2352\n',
            "Fun&Learning.bin": b"track1",
            "Fun&Learning (Track 0).bin": b"pregap0",
            "FUN&LEARNING (TRACK 00).BIN": b"pregap00",
            "Fun&Learning.pregap.json": b"record",
        })
        out = guest_probe.stage_cd(cue, cue.parent.parent / "cd")
        files = {p.name: p.read_bytes() for p in out.parent.iterdir() if p.name != "disc.cue"}
        self.assertEqual(files, {
            "track01.bin": b"track1",
            "disc (Track 0).bin": b"pregap0",
            "disc (Track 00).bin": b"pregap00",
            "disc.pregap.json": b"record",
        })

    def test_a_cue_in_windows_1252_finds_its_track(self):
        cue = self.disc("d.cue", {"d.cue": b'FILE "Cabela\x92s.bin" BINARY\n',
                                  "Cabela\u2019s.bin": b"data"})
        out = guest_probe.stage_cd(cue, cue.parent.parent / "cd")
        self.assertEqual((out.parent / "track01.bin").read_bytes(), b"data")

    def test_an_image_other_than_a_cue_is_used_where_it_is(self):
        iso = self.disc("Some Game.ISO", {"Some Game.ISO": b"iso", "Some Game.mds": b"mds"})
        for image in (iso, iso.parent / "Some Game.mds"):
            self.assertEqual(guest_probe.stage_cd(image, iso.parent.parent / "cd"),
                             image.resolve())
        self.assertFalse((iso.parent.parent / "cd").exists())

    def test_the_configurations_name_the_cd_in_utf_8(self):
        # Such an image's own path goes into both configurations. Python's
        # default on Windows, the ANSI code page, writes the e acute as a
        # byte that neither emulator reads as one, and can't write U+2615.
        cd = self.path("Caf\u00e9 \u2615.iso")
        work = self.path("work")
        with mock.patch("subprocess.Popen"):
            guest_probe.start_rust_dos("rust-dos.exe", work, "windows", [], "C:\\P.EXE",
                                       "C:\\P.TXT", cd=cd)
            cfg = run_86box.config(guest_probe.machine("windows", "D:/x/disk.img", "disk",
                                                       4064, cd=cd))
            run_86box.start("86Box.exe", work / "86box", cfg)
        conf = (work / "rust-dos" / "rust-dos.conf").read_bytes()
        self.assertIn(f'D="{cd.resolve().as_posix()}" cdrom'.encode("utf-8"), conf)
        self.assertIn("\u2615".encode("utf-8"), (work / "86box" / "86box.cfg").read_bytes())
        self.assertEqual((work / "86box" / "86box.cfg").read_bytes(), cfg.encode("utf-8"))

    def test_the_machine_gets_the_cd_drive(self):
        s = guest_probe.machine("windows", "D:/x/disk.img", "disk", 4064, cd="D:/x/cd/disc.cue")
        drives = s["Floppy and CD-ROM drives"]
        self.assertEqual(drives["cdrom_01_ide_channel"], "1:0")
        self.assertEqual(drives["cdrom_01_parameters"], "8, atapi")
        self.assertTrue(drives["cdrom_01_image_path"].endswith("/x/cd/disc.cue"))
        s = guest_probe.machine("windows", "D:/x/disk.img", "disk", 4064)
        self.assertNotIn("cdrom_01_image_path", s["Floppy and CD-ROM drives"])

    def test_readable_needs_the_listing_and_the_end(self):
        listed = (b" Volume in drive D is CBGH4_1\r\n Directory of D:\\\r\n\r\n"
                  b"SETUP    EXE        27,136  05-03-00 11:38a Setup.exe\r\n"
                  b"         1 file(s)         27,136 bytes\r\n"
                  b"         0 dir(s)               0 bytes free\r\ndone\r\n")
        self.assertTrue(guest_probe.cd_readable(listed, "D"))
        self.assertIsNone(guest_probe.cd_readable(listed[:-6], "D"))
        self.assertIsNone(guest_probe.cd_readable(None, "D"))
        self.assertFalse(guest_probe.cd_readable(b"done\r\n", "D"))
        self.assertFalse(guest_probe.cd_readable(listed, "E"))
        # What Windows 98 SE lists for an image of zeros: an empty root.
        empty = (b" Volume in drive D is CD\r\n Directory of D:\\\r\n\r\n"
                 b"                                0 bytes free\r\ndone\r\n")
        self.assertFalse(guest_probe.cd_readable(empty, "D"))
        # MS-DOS's DIR has a file(s) line and no dir(s) line.
        dos = (b" Directory of D:\\\r\n\r\nSETUP    <DIR>\r\n        1 file(s)  0 bytes\r\n"
               b"                    0 bytes free\r\ndone\r\n")
        self.assertTrue(guest_probe.cd_readable(dos, "D"))
        # A hard disk's volume at the letter has room left on it.
        disk = listed.replace(b"  0 bytes free", b"  1,048,576 bytes free")
        self.assertFalse(guest_probe.cd_readable(disk, "D"))
        self.assertFalse(guest_probe.cd_readable(listed.replace(b" 0 bytes free", b""), "D"))

    def test_install_on_windows_starts_the_check_from_load(self):
        image = self.path()
        make_image(image, 32, True)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("WINDOWS\\WIN.INI", b"[windows]\r\nload=OLD.EXE\r\nrun=\r\n", WHEN)
            v.write_file("GPCD\\CD.TXT", b"stale", WHEN)
            guest_probe.install(v, "windows", [], [], "C:\\PRB\\PRB.EXE", "C:\\PRB\\PRB.TXT",
                                "C:\\WINDOWS", "D", "C")
            self.assertEqual(v.read_file("WINDOWS\\WIN.INI"),
                             b"[windows]\r\nload=C:\\GPCD\\CHECK.BAT OLD.EXE\r\n"
                             b"run=C:\\PRB\\PRB.EXE\r\n")
            self.assertEqual(v.read_file("GPCD\\CHECK.BAT"),
                             b"DIR D:\\ > C:\\GPCD\\CD.TXT\r\nECHO done >> C:\\GPCD\\CD.TXT\r\n")
            self.assertIsNone(v.lookup("GPCD\\CD.TXT"))

    def test_install_on_dos_lists_the_cd_before_the_probe(self):
        image = self.path()
        make_image(image, 12)
        with fat_image.Volume(image, write=True) as v:
            guest_probe.install(v, "dos", [], [], "A:\\P.COM > A:\\R.TXT", "A:\\R.TXT",
                                "C:\\WINDOWS", "D", "A")
            self.assertEqual(v.read_file("AUTOEXEC.BAT"),
                             b"CALL A:\\GPCD\\CHECK.BAT\r\nA:\\P.COM > A:\\R.TXT\r\n")
            # The batch file makes the folder that its redirection needs.
            self.assertEqual(v.read_file("GPCD\\CHECK.BAT"),
                             b"DIR D:\\ > A:\\GPCD\\CD.TXT\r\nECHO done >> A:\\GPCD\\CD.TXT\r\n")

    def test_without_a_cd_install_adds_no_check(self):
        image = self.path()
        make_image(image, 32, True)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("WINDOWS\\WIN.INI", b"[windows]\r\nload=\r\nrun=\r\n", WHEN)
            guest_probe.install(v, "windows", [], [], "C:\\P.EXE", "C:\\P.TXT", "C:\\WINDOWS")
            self.assertEqual(v.read_file("WINDOWS\\WIN.INI"),
                             b"[windows]\r\nload=\r\nrun=C:\\P.EXE\r\n")
            self.assertIsNone(v.lookup("GPCD\\CHECK.BAT"))

    def test_rust_dos_takes_the_cd_off_c_and_off_the_files_drive(self):
        log = "A:\\R.TXT"
        self.assertEqual(guest_probe.rust_dos_drive([], log, "D"), "A")
        self.assertEqual(guest_probe.rust_dos_drive([], log), "A")
        for letter in ("A", "C"):
            with self.assertRaises(SystemExit, msg=letter):
                guest_probe.rust_dos_drive([], log, letter)

    def test_cd_letter_has_to_be_a_letter(self):
        base = ["--kind", "windows", "--86box", "86Box.exe", "--image", "w.img",
                "--run", "P", "--log", "L"]
        self.assertEqual(guest_probe.parse(base + ["--cd-letter", "e"]).cd_letter, "E")
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            guest_probe.parse(base + ["--cd-letter", "DE"])


class Png(unittest.TestCase):
    def test_png_turns_bgra_into_rgb_rows(self):
        data = window_shot.png(2, 1, bytes([1, 2, 3, 255, 4, 5, 6, 255]))
        self.assertTrue(data.startswith(b"\x89PNG\r\n\x1a\n"))
        width, height = struct.unpack(">II", data[16:24])
        self.assertEqual((width, height), (2, 1))
        start = data.index(b"IDAT") + 4
        length = struct.unpack(">I", data[start - 8 : start - 4])[0]
        rows = zlib.decompress(data[start : start + length])
        self.assertEqual(rows, bytes([0, 3, 2, 1, 6, 5, 4]))


if __name__ == "__main__":
    unittest.main()
