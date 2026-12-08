#!/usr/bin/env python3
"""Tests of bios_probe.py's own logic, with no NASM, 86Box or rust-dos:

    python tools/test_bios_probe.py
"""

import importlib.util
import pathlib
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("bios_probe", HERE / "bios_probe.py")
bios_probe = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bios_probe)


class Cmos(unittest.TestCase):
    def test_the_checksum_covers_10h_to_2dh(self):
        c = bios_probe.at_cmos()
        self.assertEqual(len(c), 128)
        self.assertEqual((c[0x2E] << 8) | c[0x2F], sum(c[0x10:0x2E]))

    def test_it_names_one_floppy_drive_and_the_base_memory(self):
        c = bios_probe.at_cmos(base_kb=640)
        self.assertEqual(c[0x10], 0x40)
        self.assertEqual(c[0x14], 0x01)
        self.assertEqual(c[0x15] | (c[0x16] << 8), 640)


class Results(unittest.TestCase):
    def image(self, block):
        f = tempfile.NamedTemporaryFile(delete=False)
        data = bytearray(bios_probe.IMAGE_SIZE)
        data[bios_probe.RESULT_OFFSET : bios_probe.RESULT_OFFSET + len(block)] = block
        f.write(data)
        f.close()
        self.addCleanup(pathlib.Path(f.name).unlink)
        return f.name

    def test_no_results_before_the_probe_writes_them(self):
        self.assertIsNone(bios_probe.results(self.image(b"")))

    def test_the_count_bounds_the_bytes(self):
        block = bios_probe.MAGIC + (3).to_bytes(2, "little") + b"\x01\x02\x03\x04"
        self.assertEqual(bios_probe.results(self.image(block)), b"\x01\x02\x03")

    def test_a_count_past_the_results_sectors_is_an_error(self):
        count = bios_probe.RESULT_MAX + 1
        block = bios_probe.MAGIC + count.to_bytes(2, "little")
        with self.assertRaises(ValueError):
            bios_probe.results(self.image(block))


class Report(unittest.TestCase):
    def test_it_marks_the_records_where_rust_dos_differs_from_every_bios(self):
        found = {"vga": b"\x0f\x00\x01\x02", "et4000ax": b"\x0f\x00\x01\x03",
                 "rust-dos": b"\x08\x00\x01\x02"}
        lines = bios_probe.report(found, 2).splitlines()
        rust = lines[lines.index(next(l for l in lines if l.startswith("rust-dos"))) + 1:]
        self.assertIn("differs", rust[0])
        self.assertNotIn("differs", rust[1])
        self.assertIn("The real BIOSes differ", lines[-1])

    def test_it_says_when_the_bioses_agree_and_names_a_missing_run(self):
        out = bios_probe.report({"vga": b"\x01", "pvga1a": b"\x01", "tvga8900d": None}, 1)
        self.assertIn("tvga8900d  no results", out)
        self.assertTrue(out.endswith("The real BIOSes agree.\n"))


if __name__ == "__main__":
    unittest.main()
