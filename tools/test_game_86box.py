#!/usr/bin/env python3
"""Tests of game_86box.py's own logic, on made-up disk images, with no
86Box:

    python tools/test_game_86box.py
"""

import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import test_guest_probe  # noqa: E402  (loads fat_image, guest_probe, run_86box)

fat_image = test_guest_probe.fat_image
guest_probe = test_guest_probe.guest_probe
game_86box = test_guest_probe.load("game_86box")
make_image = test_guest_probe.make_image


def quiet(fn, *args):
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        return fn(*args)


class Folders(unittest.TestCase):
    def folder(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        return pathlib.Path(folder.name)


class Machines(Folders):
    def read_cfg(self, folder):
        sections, name = {}, None
        for line in (folder / "86box.cfg").read_text().splitlines():
            if line.startswith("["):
                name = line[1:-1]
                sections[name] = {}
            elif " = " in line:
                key, value = line.split(" = ", 1)
                sections[name][key] = value
        return sections

    def test_every_preset_writes_a_machine(self):
        for preset in game_86box.PRESETS:
            with self.subTest(preset=preset):
                out = self.folder() / "vm"
                quiet(game_86box.main, [preset, str(out)])
                cfg = self.read_cfg(out)
                self.assertEqual(cfg["General"]["sound_muted"], "1")
                self.assertIn("machine", cfg["Machine"])
                board = cfg["Machine"]["machine"]
                # The AX6BC gets a CMOS its BIOS accepts; the AMI board's
                # CMOS is saved by its own setup at the first start.
                self.assertEqual((out / "nvr" / "ax6bc.nvr").exists(), board == "ax6bc")

    def test_disk_cds_floppy_and_overrides(self):
        tmp = self.folder()
        disk = tmp / "c.img"
        make_image(disk, 16, partitioned=True, heads=128)
        cd, cd2, floppy = tmp / "game.iso", tmp / "two.cue", tmp / "a.img"
        out = tmp / "vm"
        quiet(game_86box.main, [
            "dos", str(out), "--disk", str(disk), "--cd", str(cd), "--cd2", str(cd2),
            "--floppy", str(floppy), "--set", "Machine.mem_size=32768",
        ])
        cfg = self.read_cfg(out)
        cyls = guest_probe.cylinders(disk.stat().st_size)
        self.assertEqual(disk.stat().st_size, cyls * 16 * 63 * 512)
        self.assertEqual(cfg["Hard disks"]["hdd_01_parameters"], f"63, 16, {cyls}, 0, ide")
        drives = cfg["Floppy and CD-ROM drives"]
        self.assertEqual(drives["cdrom_01_ide_channel"], "1:0")
        self.assertEqual(drives["cdrom_02_ide_channel"], "1:1")
        self.assertTrue(drives["cdrom_02_image_path"].endswith("/two.cue"))
        self.assertTrue(drives["fdd_01_fn"].endswith("/a.img"))
        self.assertEqual(cfg["Machine"]["mem_size"], "32768")
        self.assertEqual(cfg["Sound"]["sndcard"], "sb16")
        self.assertEqual(cfg["Sound Blaster 16 #1"]["irq"], "5")

    def test_heads_are_reported_then_fixed(self):
        disk = self.folder() / "c.img"
        make_image(disk, 16, partitioned=True, heads=128)
        said = game_86box.fit_disk(disk, False)
        self.assertIn("--fix-heads", said)
        self.assertIn("128", game_86box.fit_disk(disk, True))
        self.assertIsNone(game_86box.fit_disk(disk, False))

    def test_a_floppy_stays_its_size(self):
        floppy = self.folder() / "a.img"
        make_image(floppy, 12)
        self.assertIsNone(game_86box.fit_disk(floppy, True))
        self.assertEqual(floppy.stat().st_size, 1474560)

    def test_folder_must_be_new(self):
        out = self.folder()
        with self.assertRaises(SystemExit):
            quiet(game_86box.parse, ["dos", str(out)])


class DosFiles(Folders):
    def disk(self):
        image = self.folder() / "c.img"
        make_image(image, 16, partitioned=True)
        with fat_image.Volume(image, write=True) as v:
            v.write_file("\\CONFIG.SYS", b"FILES=20\r\n")
            v.write_file("\\MSDOS.SYS", b"[Paths]\r\nWinDir=C:\\WINDOWS\r\n[Options]\r\n"
                         b"BootGUI=1\r\n")
        return image

    def test_622_files(self):
        files = dict(game_86box.dos_files("6.22", "dos"))
        config = files["\\CONFIG.SYS"].decode()
        autoexec = files["\\AUTOEXEC.BAT"].decode()
        self.assertNotIn("\n", config.replace("\r\n", ""))
        self.assertIn("DEVICE=C:\\DOS\\EMM386.EXE RAM I=B000-B7FF\r\n", config)
        self.assertIn("MENUDEFAULT=EMS,3\r\n", config)
        for item in game_86box.BOOT_ITEMS:
            self.assertIn(f"\r\n[{item}]\r\n", config)
        self.assertIn("SET BLASTER=A220 I5 D1 H5 P330 T6\r\n", autoexec)
        self.assertIn("LH C:\\DOS\\MSCDEX.EXE /D:MSCD001 /L:D\r\n", autoexec)

    def test_71_files_and_gus(self):
        files = dict(game_86box.dos_files("7.1", "dos-486"))
        self.assertIn("DEVICE=C:\\WINDOWS\\HIMEM.SYS", files["\\CONFIG.SYS"].decode())
        autoexec = files["\\AUTOEXEC.BAT"].decode()
        self.assertIn("C:\\WINDOWS\\COMMAND\\MSCDEX.EXE", autoexec)
        self.assertIn("SET BLASTER=A220 I7 D1 H5 P330 T6\r\n", autoexec)
        self.assertIn("SET ULTRASND=240,3,3,5,5\r\n", autoexec)

    def test_write_boot_and_copy_in(self):
        image = self.disk()
        game = self.folder()
        (game / "SUB").mkdir()
        (game / "GAME.EXE").write_bytes(b"MZ")
        (game / "SUB" / "DATA.DAT").write_bytes(b"data")
        quiet(game_86box.main, ["--disk", str(image), "--dos-config", "7.1", "--boot", "XMS",
                                "--copy-in", f"{game}=C:\\GAME"])
        with fat_image.Volume(image) as v:
            self.assertEqual(v.read_file("\\CONFIG.OLD"), b"FILES=20\r\n")
            self.assertIn(b"MENUDEFAULT=XMS,3\r\n", v.read_file("\\CONFIG.SYS"))
            msdos = v.read_file("\\MSDOS.SYS")
            self.assertIn(b"BootGUI=0\r\n", msdos)
            self.assertIn(b"Logo=0\r\n", msdos)
            self.assertEqual(v.read_file("\\GAME\\GAME.EXE"), b"MZ")
            self.assertEqual(v.read_file("\\GAME\\SUB\\DATA.DAT"), b"data")

    def test_long_names_stop_the_copy(self):
        image = self.disk()
        game = self.folder()
        (game / "LONGFILENAME.DAT").write_bytes(b"x")
        with self.assertRaises(SystemExit) as e:
            quiet(game_86box.main, ["--disk", str(image), "--copy-in", f"{game}=C:\\GAME"])
        self.assertIn("8.3", str(e.exception))

    def test_boot_needs_a_menu(self):
        image = self.disk()
        with self.assertRaises(SystemExit):
            quiet(game_86box.main, ["--disk", str(image), "--boot", "EMS"])


if __name__ == "__main__":
    unittest.main()
