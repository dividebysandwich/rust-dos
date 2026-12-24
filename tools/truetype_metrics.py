"""Convert between src/win32/gdi32/truetype.txt, the text that holds the
metrics of Arial, Times New Roman and Courier New, and truetype.bin
beside it, which the program is built with:

    python tools/truetype_metrics.py            # truetype.txt to .bin
    python tools/truetype_metrics.py --check    # fail if they differ
    python tools/truetype_metrics.py --to-text  # truetype.bin to .txt

Run it from anywhere in the checkout. After changing a number in the
text, run it without an option and commit both files. --text FILE and
--binary FILE name other files, each on its own: the one left out stays
the committed one. The text's header explains its layout.

The binary is what `data` in src/win32/gdi32/truetype.rs reads,
little-endian:

- "W98T", then u16: the number of characters, n, and n u16: the
  characters, in increasing order;
- for each of the twelve fonts, the seven numbers of FIELDS, 16 bits
  each; n u16, the advances; 255 pairs of u8, the ascent and descent at
  the pixel sizes 1 to 255; u8, the number of pixel sizes with hinted
  widths; and for each of these sizes, from 1 up, u16, a count, and that
  many u16, each a character's index (bits 0-8) and how many pixels
  wider than its scaled advance it is (bits 9-15, signed), in increasing
  order of the index.
"""

import argparse
import os
import re
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDER = os.path.join(ROOT, "src", "win32", "gdi32")
TEXT = os.path.join(FOLDER, "truetype.txt")
BINARY = os.path.join(FOLDER, "truetype.bin")

MAGIC = b"W98T"
FONTS = [
    family + style
    for family in ("Arial", "Times New Roman", "Courier New")
    for style in ("", " Bold", " Italic", " Bold Italic")
]
# Each font-wide number, its format in the binary and its limits. The
# program divides by the em and by the ascent and descent together.
FIELDS = [
    ("units_per_em", "H", 1, 0xFFFF),
    ("win_ascent", "H", 1, 0xFFFF),
    ("win_descent", "H", 0, 0xFFFF),
    ("external", "h", -0x8000, 0x7FFF),
    ("average", "H", 0, 0xFFFF),
    ("box_width", "H", 0, 0xFFFF),
    ("missing", "H", 0, 0xFFFF),
]
HEIGHTS = 255
# A character's index has 9 bits, a width difference 7.
MAX_CHARS = 512
MIN_DIFF, MAX_DIFF = -64, 63

# What stands for the characters that can't be seen.
LABELS = {0x20: "SPACE", 0xA0: "NBSP", 0xAD: "SHY"}

HEADER = """\
# The numbers GDI lays out text in Arial, Times New Roman and Courier New
# with. They are measured numbers only: sizes, heights and widths. There
# is no font data here, and no outlines: the characters are drawn with
# other fonts (truetype.rs).
#
# truetype.bin, which the program is built with, is made from this file.
# After a change here, run
#
#     python tools/truetype_metrics.py
#
# and commit both files. With --check it says whether they match, as CI
# does, and with --to-text it writes this file from truetype.bin, which
# drops comments other than these.
#
# Lines that start with # and empty lines are skipped. The twelve fonts
# follow each other in a fixed order, each with these parts:
#
# font NAME
#
# units_per_em and the other names: the font-wide numbers, in design
# units, of which units_per_em make the em. win_ascent and win_descent
# are the height above and below the baseline, external the space between
# lines, average the average width, box_width the width of the box that
# holds any glyph, missing the width of the glyph drawn for a character
# the font lacks. hinted_sizes is the last pixel size with hinted widths
# (below).
#
# heights: SIZE: ASCENT DESCENT, in pixels, for the pixel sizes 1 to 255.
#
# widths: U+CODE CHARACTER ADVANCE [SIZES:DIFFERENCE ...], a line for each
# character, in increasing order and the same characters in every font.
# ADVANCE is in design units. At most pixel sizes the width in pixels is
# the advance scaled and rounded. SIZES is a pixel size or a range of them
# where it isn't, and DIFFERENCE how many pixels wider (+) or narrower (-)
# it is there: "10:+1 12-14:-1" is a pixel wider at 10 pixels and a pixel
# narrower at 12, 13 and 14.
"""


class FormatError(Exception):
    """A text or a binary that isn't in its format."""


class Font:
    def __init__(self):
        self.fields = []  # as FIELDS
        self.heights = []  # (ascent, descent) at each size from 1 up
        self.hinted_sizes = 0
        self.advances = []  # for each character
        self.diffs = []  # for each character, {size: difference}


def label(char):
    if char in LABELS:
        return LABELS[char]
    return chr(char) if chr(char).isprintable() else "--"


# The binary.


def from_binary(data):
    """The characters and the fonts of a binary."""
    at = 0

    def take(fmt):
        nonlocal at
        size = struct.calcsize("<" + fmt)
        if at + size > len(data):
            raise FormatError(f"the binary ends early, at byte {len(data)}")
        values = struct.unpack_from("<" + fmt, data, at)
        at += size
        return values

    if data[:4] != MAGIC:
        raise FormatError("the binary doesn't start with W98T")
    at = 4
    (n,) = take("H")
    if not 1 <= n <= MAX_CHARS:
        raise FormatError(f"the binary has {n} characters, not 1 to {MAX_CHARS}")
    chars = list(take(f"{n}H"))
    if any(a >= b for a, b in zip(chars, chars[1:])):
        raise FormatError("the binary's characters aren't in increasing order")
    fonts = []
    for name in FONTS:
        font = Font()
        font.fields = list(take("".join(f[1] for f in FIELDS)))
        font.advances = list(take(f"{n}H"))
        pairs = take(f"{2 * HEIGHTS}B")
        font.heights = list(zip(pairs[::2], pairs[1::2]))
        (font.hinted_sizes,) = take("B")
        font.diffs = [{} for _ in chars]
        for size in range(1, font.hinted_sizes + 1):
            (count,) = take("H")
            last = -1
            for entry in take(f"{count}H"):
                index = entry & 0x1FF
                diff = (entry >> 9) - (128 if entry & 0x8000 else 0)
                # What the text can't say, so it would be lost there.
                if not last < index < n or diff == 0:
                    raise FormatError(
                        f"the binary has a bad hinted width in {name} at size {size}"
                    )
                last = index
                font.diffs[index][size] = diff
        fonts.append(font)
    if at != len(data):
        raise FormatError(f"the binary has {len(data) - at} bytes after its end")
    return chars, fonts


def to_binary(chars, fonts):
    out = bytearray(MAGIC)
    out += struct.pack(f"<H{len(chars)}H", len(chars), *chars)
    for font in fonts:
        out += struct.pack("<" + "".join(f[1] for f in FIELDS), *font.fields)
        out += struct.pack(f"<{len(chars)}H", *font.advances)
        for pair in font.heights:
            out += struct.pack("<2B", *pair)
        out.append(font.hinted_sizes)
        for size in range(1, font.hinted_sizes + 1):
            entries = [
                index | (diffs[size] & 0x7F) << 9
                for index, diffs in enumerate(font.diffs)
                if size in diffs
            ]
            out += struct.pack(f"<H{len(entries)}H", len(entries), *entries)
    return bytes(out)


# The text.


def ranges(diffs):
    """{size: difference} as the text's SIZES:DIFFERENCE words."""
    runs = []
    for size, diff in sorted(diffs.items()):
        if runs and runs[-1][1] == size - 1 and runs[-1][2] == diff:
            runs[-1][1] = size
        else:
            runs.append([size, size, diff])
    return [
        (f"{first}" if first == last else f"{first}-{last}") + f":{diff:+d}"
        for first, last, diff in runs
    ]


def to_text(chars, fonts):
    lines = [HEADER.rstrip("\n")]
    for name, font in zip(FONTS, fonts):
        lines += ["", f"font {name}"]
        for field, value in zip(FIELDS, font.fields):
            lines.append(f"{field[0]} {value}")
        lines.append(f"hinted_sizes {font.hinted_sizes}")
        lines += ["", "heights"]
        for size, (ascent, descent) in enumerate(font.heights, 1):
            lines.append(f"{size}: {ascent} {descent}")
        lines += ["", "widths"]
        for char, advance, diffs in zip(chars, font.advances, font.diffs):
            words = [f"U+{char:04X}", label(char), str(advance)]
            lines.append(" ".join(words + ranges(diffs)))
    return "\n".join(lines) + "\n"


class Lines:
    """The lines of a text that aren't empty or comments, one at a time."""

    def __init__(self, text):
        self.lines = []
        # Not splitlines, which also splits at other characters.
        for number, line in enumerate(text.split("\n"), 1):
            line = line.strip()
            if line and not line.startswith("#"):
                self.lines.append((number, line))
        self.end = text.count("\n") + 1
        self.at = 0

    def peek(self):
        return self.lines[self.at][1] if self.at < len(self.lines) else None

    def next(self, wanted):
        line = self.peek()
        self.at += 1
        if line is None:
            self.fail(f"the text ends where {wanted} should follow")
        return line

    def fail(self, message):
        """Refuse the line that `next` gave last."""
        number = self.end
        if self.at <= len(self.lines):
            number = self.lines[self.at - 1][0]
        raise FormatError(f"line {number}: {message}")

    def expect(self, wanted):
        line = self.next(f'"{wanted}"')
        if line != wanted:
            self.fail(f'expected "{wanted}", not {ascii(line)}')

    def number(self, word, what, low, high):
        if not re.fullmatch(r"[+-]?[0-9]+", word, re.ASCII):
            self.fail(f"{what} is {ascii(word)}, not a number")
        value = int(word)
        if not low <= value <= high:
            self.fail(f"{what} is {value}, not {low} to {high}")
        return value


def read_field(lines, name, low, high):
    words = lines.next(f'"{name}"').split()
    if len(words) != 2 or words[0] != name:
        lines.fail(f'expected "{name}" and a number')
    return lines.number(words[1], name, low, high)


def read_diffs(lines, words, hinted_sizes):
    diffs = {}
    last = 0
    for word in words:
        match = re.fullmatch(r"([0-9]+)(?:-([0-9]+))?:([+-][0-9]+)", word, re.ASCII)
        if not match:
            lines.fail(f"{ascii(word)} isn't SIZE:+N, SIZE:-N or FIRST-LAST:+N")
        first = lines.number(match[1], "a hinted size", 1, hinted_sizes)
        if first <= last:
            lines.fail(f"size {first} is out of order or there twice")
        last = lines.number(match[2] or match[1], "a hinted size", first, hinted_sizes)
        diff = lines.number(match[3], "a width difference", MIN_DIFF, MAX_DIFF)
        if diff == 0:
            lines.fail(f"{word} is no difference: leave it out")
        for size in range(first, last + 1):
            diffs[size] = diff
    return diffs


def read_width(lines, hinted_sizes):
    """A character's line: the character, its advance and differences."""
    words = lines.next("a character").split()
    if len(words) < 3 or not re.fullmatch(r"U\+[0-9A-F]{4}", words[0], re.ASCII):
        lines.fail("expected U+CODE (four digits), the character and its advance")
    char = int(words[0][2:], 16)
    if words[1] != label(char):
        lines.fail(f"{words[0]} is {ascii(label(char))}, not {ascii(words[1])}")
    advance = lines.number(words[2], "the advance", 0, 0xFFFF)
    return char, advance, read_diffs(lines, words[3:], hinted_sizes)


def from_text(text):
    """The characters and the fonts of a text."""
    lines = Lines(text)
    chars = []
    fonts = []
    for name in FONTS:
        font = Font()
        lines.expect(f"font {name}")
        font.fields = [read_field(lines, f[0], f[2], f[3]) for f in FIELDS]
        font.hinted_sizes = read_field(lines, "hinted_sizes", 0, 255)
        lines.expect("heights")
        for size in range(1, HEIGHTS + 1):
            words = lines.next(f"the heights at size {size}").split()
            if len(words) != 3 or words[0] != f"{size}:":
                lines.fail(f'expected "{size}:", an ascent and a descent')
            font.heights.append(
                (
                    lines.number(words[1], "the ascent", 0, 255),
                    lines.number(words[2], "the descent", 0, 255),
                )
            )
        lines.expect("widths")
        # The first font's characters are the ones the others have to have.
        own = []
        while (line := lines.peek()) is not None and not line.startswith("font "):
            char, advance, diffs = read_width(lines, font.hinted_sizes)
            if own and char <= own[-1]:
                lines.fail(f"U+{char:04X} is out of order or there twice")
            if fonts and (len(own) == len(chars) or char != chars[len(own)]):
                wanted = "no more characters"
                if len(own) < len(chars):
                    wanted = f"U+{chars[len(own)]:04X}"
                lines.fail(f"expected {wanted}, as in {FONTS[0]}, not U+{char:04X}")
            if len(own) == MAX_CHARS:
                lines.fail(f"more than {MAX_CHARS} characters")
            own.append(char)
            font.advances.append(advance)
            font.diffs.append(diffs)
        if not own or len(own) < len(chars):
            wanted = f"U+{chars[len(own)]:04X}" if chars else "a character"
            lines.next(wanted)
            lines.fail(f"expected {wanted} of {name} first")
        chars = own
        fonts.append(font)
    if lines.peek() is not None:
        lines.next("")
        lines.fail("expected nothing after the last font")
    return chars, fonts


# The files.


def read_text(path):
    # Line endings and a byte order mark don't matter.
    with open(path, encoding="utf-8-sig", newline=None) as f:
        return f.read()


def read_binary(path):
    with open(path, "rb") as f:
        return f.read()


def difference(chars, fonts, data):
    """Where a binary first differs from the text's characters and fonts."""
    try:
        other = to_text(*from_binary(data)).split("\n")
    except FormatError as e:
        return str(e)
    font = ""
    for ours, theirs in zip(to_text(chars, fonts).split("\n"), other):
        if ours != theirs:
            return f"first difference{font}:\n  text:   {ours}\n  binary: {theirs}"
        if ours.startswith("font "):
            font = " in " + ours[len("font ") :]
    return "one has more characters than the other"


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Make truetype.bin from truetype.txt, or check that they match."
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--check", action="store_true", help="write nothing, fail if they differ"
    )
    mode.add_argument(
        "--to-text", action="store_true", help="make the text from the binary"
    )
    # Options, as which file is read and which is overwritten depends on the
    # mode: a file given without its name could be the one that is lost.
    parser.add_argument(
        "--text", default=TEXT, metavar="FILE", help="another file than truetype.txt"
    )
    parser.add_argument(
        "--binary", default=BINARY, metavar="FILE", help="another file than truetype.bin"
    )
    args = parser.parse_args(argv)

    source = args.binary if args.to_text else args.text
    try:
        if args.to_text:
            text = to_text(*from_binary(read_binary(args.binary)))
            with open(args.text, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            print(f"wrote {args.text}")
            return
        chars, fonts = from_text(read_text(args.text))
        data = to_binary(chars, fonts)
        if not args.check:
            with open(args.binary, "wb") as f:
                f.write(data)
            print(f"wrote {args.binary}, {len(data)} bytes")
            return
        current = read_binary(args.binary)
    except (FormatError, UnicodeDecodeError) as e:
        sys.exit(f"{source}: {e}")
    except OSError as e:
        sys.exit(str(e))
    if current != data:
        sys.exit(
            f"{args.binary} isn't what {args.text} gives.\n"
            f"{difference(chars, fonts, current)}\n"
            "After a change to the text, run python tools/truetype_metrics.py "
            "and commit both files."
        )
    print(f"{args.binary} matches {args.text}")


if __name__ == "__main__":
    main()
