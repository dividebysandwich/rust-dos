#!/usr/bin/env python3
"""Tests of tools/truetype_metrics.py, on small made-up fonts. That the
two committed files match is the tool's own --check, which CI runs."""

import contextlib
import io
import os
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import truetype_metrics as tm  # noqa: E402

CHARS = [0x20, 0x23, 0x41, 0xA0, 0xAD, 0x153]


def made_up():
    """Twelve fonts whose numbers all differ from their neighbours'."""
    fonts = []
    for i in range(12):
        font = tm.Font()
        font.fields = [2048, 1800 + i, 400 + i, -5 - i, 900 + i, 5000 + i, 1500 + i]
        font.heights = [(size, (size + i) % 256) for size in range(1, 256)]
        font.hinted_sizes = 0 if i == 11 else 20
        font.advances = [500 + 10 * i + k for k in range(len(CHARS))]
        font.diffs = [{} for _ in CHARS]
        if font.hinted_sizes:
            font.diffs[2] = {3: 1, 10: -64, 11: -64, 12: -64, 13: 63, 20: 2}
            font.diffs[5] = {3: -1, 12: 1, 14: 1}
        fonts.append(font)
    return CHARS, fonts


TEXT = tm.to_text(*made_up())
BINARY = tm.to_binary(*made_up())


class FormatTest(unittest.TestCase):
    def test_the_binary_has_the_layout_truetype_rs_reads(self):
        self.assertEqual(BINARY[:6], b"W98T\x06\x00")
        self.assertEqual(struct.unpack_from("<6H", BINARY, 6), tuple(CHARS))
        at = 18
        self.assertEqual(
            struct.unpack_from("<3Hh3H", BINARY, at),
            (2048, 1800, 400, -5, 900, 5000, 1500),
        )
        at += 14
        self.assertEqual(
            struct.unpack_from("<6H", BINARY, at), (500, 501, 502, 503, 504, 505)
        )
        at += 12
        self.assertEqual(BINARY[at : at + 4], bytes([1, 1, 2, 2]))
        at += 510
        self.assertEqual(BINARY[at], 20)
        # Nothing at the sizes 1 and 2, two characters at 3.
        self.assertEqual(
            struct.unpack_from("<5H", BINARY, at + 1),
            (0, 0, 2, 2 | 1 << 9, 5 | 0x7F << 9),
        )

    def test_the_text_and_the_binary_give_each_other(self):
        self.assertEqual(tm.to_binary(*tm.from_text(TEXT)), BINARY)
        self.assertEqual(tm.to_text(*tm.from_binary(BINARY)), TEXT)

    def test_a_character_has_one_line_with_ranges_of_sizes(self):
        lines = TEXT.split("\n")
        self.assertIn("U+0041 A 502 3:+1 10-12:-64 13:+63 20:+2", lines)
        self.assertIn("U+0020 SPACE 500", lines)
        self.assertIn("U+0023 # 501", lines)
        self.assertIn("U+00A0 NBSP 503", lines)
        self.assertIn("U+00AD SHY 504", lines)

    def test_a_bad_binary_is_refused(self):
        hinted = 18 + 14 + 12 + 510 + 1
        for data, message in [
            (b"W98X" + BINARY[4:], "W98T"),
            (BINARY[:-1], "ends early"),
            (BINARY + b"\0", "1 bytes after its end"),
            (BINARY[:6] + b"\x24\x00" + BINARY[8:], "increasing order"),
            # The first entry at size 3: no difference, then a character
            # past the last.
            (BINARY[: hinted + 6] + b"\x02\x00" + BINARY[hinted + 8 :], "size 3"),
            (BINARY[: hinted + 6] + b"\x06\x02" + BINARY[hinted + 8 :], "size 3"),
        ]:
            with self.subTest(message), self.assertRaisesRegex(tm.FormatError, message):
                tm.from_binary(data)


class BadTextTest(unittest.TestCase):
    def refuse(self, old, new, message, on=None):
        """Change the first `old` line to `new`, and expect an error on
        that line, or on the first line that is `on` after it."""
        lines = TEXT.split("\n")
        at = lines.index(old)
        lines[at : at + 1] = new
        if on is not None:
            at = lines.index(on, at)
        with self.assertRaises(tm.FormatError) as caught:
            tm.from_text("\n".join(lines))
        self.assertRegex(str(caught.exception), f"^line {at + 1}: .*{message}")

    def test_wrong_counts(self):
        self.refuse("255: 255 255", [], '"255:"', on="widths")
        self.refuse("255: 255 255", ["255: 255 255", "256: 1 1"], '"widths"',
                    on="256: 1 1")
        self.refuse("7: 7 7", ["7: 7"], "an ascent and a descent")
        self.refuse("average 900", [], '"average"', on="box_width 5000")
        self.refuse("average 900", ["average 900 1"], '"average" and a number')
        # A character that only the second font lacks, or has.
        self.refuse("U+0041 A 512 3:+1 10-12:-64 13:+63 20:+2", [], "U\\+0041",
                    on="U+00A0 NBSP 513")
        self.refuse("U+0153 \u0153 515 3:-1 12:+1 14:+1", [], "U\\+0153",
                    on="font Arial Italic")
        self.refuse("U+0020 SPACE 510", ["U+0020 SPACE 510", "U+0021 ! 1"],
                    "U\\+0023", on="U+0021 ! 1")

    def test_values_out_of_range(self):
        self.refuse("7: 7 7", ["7: 256 7"], "256, not 0 to 255")
        self.refuse("units_per_em 2048", ["units_per_em 0"], "not 1 to 65535")
        self.refuse("external -5", ["external -32769"], "not -32768 to 32767")
        self.refuse("average 900", ["average x"], "not a number")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 65536"], "not 0 to 65535")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 3:+64"], "not -64 to 63")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 3:+0"], "no difference")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 21:+1"], "not 1 to 20")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 5-4:+1"], "not 5 to 20")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 5:1"], "FIRST-LAST")

    def test_out_of_order(self):
        self.refuse("U+0041 A 502 3:+1 10-12:-64 13:+63 20:+2",
                    ["U+0022 \" 502"], "out of order")
        self.refuse("U+0041 A 502 3:+1 10-12:-64 13:+63 20:+2",
                    ["U+0023 # 502"], "there twice")
        self.refuse("U+0020 SPACE 500", ["U+0020 SPACE 500 4-6:+1 6:+2"],
                    "size 6 is out of order")
        self.refuse("font Arial Bold", ["font Arial Italic"], "font Arial Bold")

    def test_the_character_has_to_be_the_code_s(self):
        self.refuse("U+0023 # 501", ["U+0023 $ 501"], "U\\+0023 is '#', not '\\$'")
        self.refuse("U+0023 # 501", ["U+0023 501"], "the character and its advance")

    def test_a_text_that_ends_early_or_goes_on(self):
        end = TEXT.count("\n") + 1
        last = TEXT.rstrip("\n").rsplit("\n", 1)[0] + "\n"
        with self.assertRaisesRegex(tm.FormatError, f"^line {end - 1}: .*U\\+0153"):
            tm.from_text(last)
        with self.assertRaisesRegex(tm.FormatError, f"^line {end}: .*nothing after"):
            tm.from_text(TEXT + "font Arial\n")


class CommandTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.text = os.path.join(self.tmp.name, "t.txt")
        self.binary = os.path.join(self.tmp.name, "t.bin")
        self.write(self.text, TEXT.encode())
        self.write(self.binary, BINARY)

    def write(self, path, data):
        with open(path, "wb") as f:
            f.write(data)

    def read(self, path):
        with open(path, "rb") as f:
            return f.read()

    def run_tool(self, *options):
        with contextlib.redirect_stdout(io.StringIO()):
            tm.main([*options, "--text", self.text, "--binary", self.binary])

    def fail_tool(self, *options):
        with self.assertRaises(SystemExit) as caught:
            self.run_tool(*options)
        # A message, which Python prints before it exits with 1.
        self.assertIsInstance(caught.exception.code, str)
        return caught.exception.code

    def test_check_passes_on_files_that_match(self):
        self.run_tool("--check")

    def test_check_names_a_number_that_differs_and_writes_nothing(self):
        changed = TEXT.replace("U+0023 # 511", "U+0023 # 512").encode()
        self.write(self.text, changed)
        message = self.fail_tool("--check")
        self.assertIn("first difference in Arial Bold:", message)
        self.assertIn("text:   U+0023 # 512", message)
        self.assertIn("binary: U+0023 # 511", message)
        self.assertEqual(self.read(self.text), changed)
        self.assertEqual(self.read(self.binary), BINARY)
        self.run_tool()
        self.run_tool("--check")

    def test_check_fails_on_a_binary_that_cannot_be_read(self):
        self.write(self.binary, BINARY[:100])
        self.assertIn("ends early", self.fail_tool("--check"))
        os.remove(self.binary)
        self.assertIn("t.bin", self.fail_tool("--check"))

    def test_line_endings_and_a_byte_order_mark_do_not_matter(self):
        crlf = b"\xef\xbb\xbf" + TEXT.replace("\n", "\r\n").encode()
        self.write(self.text, crlf)
        self.run_tool("--check")
        self.fail_line(crlf.replace(b"\r\n7: 7 7\r\n", b"\r\n7: 7 x\r\n", 1))

    def fail_line(self, data):
        self.write(self.text, data)
        line = data.split(b"\r\n").index(b"7: 7 x") + 1
        self.assertIn(f"t.txt: line {line}: ", self.fail_tool("--check"))

    def test_to_text_writes_lf(self):
        os.remove(self.text)
        self.run_tool("--to-text")
        self.assertEqual(self.read(self.text), TEXT.encode())

    def test_a_bad_text_leaves_the_binary_alone(self):
        self.write(self.text, TEXT.replace("average 900", "average").encode())
        self.assertIn("line ", self.fail_tool())
        self.assertEqual(self.read(self.binary), BINARY)

    def test_a_file_without_its_option_is_refused_and_kept(self):
        # Taken as the text, the binary to read would be overwritten.
        with contextlib.redirect_stderr(io.StringIO()) as err:
            with self.assertRaises(SystemExit) as caught:
                tm.main(["--to-text", self.binary])
        self.assertEqual(caught.exception.code, 2)
        self.assertIn("unrecognized arguments", err.getvalue())
        self.assertEqual(self.read(self.binary), BINARY)


if __name__ == "__main__":
    unittest.main()
