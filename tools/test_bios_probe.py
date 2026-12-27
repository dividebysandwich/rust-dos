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
    def test_the_checksum_includes_both_memory_bytes_and_carries(self):
        c = bios_probe.at_cmos()
        self.assertEqual(len(c), 128)
        self.assertEqual(int.from_bytes(c[0x2E:0x30], "big"), sum(c[0x10:0x2E]))
        # Drive type 40h, equipment 01h and 640 KiB (80h, 02h).
        self.assertEqual(c[0x2E:0x30], b"\x00\xc3")
        # At 511 KiB the memory bytes FFh and 01h cause a carry.
        self.assertEqual(bios_probe.at_cmos(base_kb=511)[0x2E:0x30], b"\x01\x41")

    def test_it_names_one_floppy_drive_and_the_base_memory(self):
        c = bios_probe.at_cmos()
        self.assertEqual(c[0x10], 0x40)
        self.assertEqual(c[0x14], 0x01)
        self.assertEqual(c[0x15:0x17], b"\x80\x02")
        self.assertEqual(bios_probe.at_cmos(base_kb=512)[0x15:0x17], b"\x00\x02")


class Results(unittest.TestCase):
    def image(self, block):
        f = tempfile.NamedTemporaryFile(delete=False)
        # boot.inc writes the result header at LBA 18 of a 1.44 MB floppy.
        f.truncate(1474560)
        f.seek(18 * 512)
        f.write(block)
        f.close()
        self.addCleanup(pathlib.Path(f.name).unlink)
        return f.name

    def test_no_results_before_the_probe_writes_them(self):
        self.assertIsNone(bios_probe.results(self.image(b"")))

    def test_the_count_bounds_the_bytes(self):
        block = b"RDPROBE1\x03\x00\x01\x02\x03\x04"
        self.assertEqual(bios_probe.results(self.image(block)), b"\x01\x02\x03")

    def test_an_empty_result_is_distinct_from_an_unwritten_header(self):
        self.assertEqual(bios_probe.results(self.image(b"RDPROBE1\x00\x00")), b"")
        self.assertIsNone(bios_probe.results(self.image(b"RDPROBE0\x00\x00")))

    def test_the_last_byte_of_sector_25_fits(self):
        # Eight sectors less the ten-byte header leave 4086 bytes (0FF6h).
        payload = bytes(4085) + b"!"
        block = b"RDPROBE1\xf6\x0f" + payload
        self.assertEqual(bios_probe.results(self.image(block)), payload)

    def test_a_count_past_the_results_sectors_is_an_error(self):
        block = b"RDPROBE1\xf7\x0f"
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
