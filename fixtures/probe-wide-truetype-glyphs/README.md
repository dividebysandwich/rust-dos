# How wide Windows draws a large TrueType glyph

`glyphs.c` is a Win32 program that draws the letters W, M, A and % in
Arial and in Times New Roman, at 192 and at 100 pixels to the em, then
bold, italic and bold italic letters, Courier New at 192 and Arial at
300, with TextOutA into a 512x400 monochrome bitmap. For each it logs
the columns and rows that have ink, measured from where the text
starts, the count of inked pixels in each 64-column band from 64
columns left of the pen, and what GetCharABCWidthsA and
GetGlyphOutlineA's GGO_METRICS give for the same letter. Earthworm
Jim 3D draws each letter of its own TrueType font so, at 192 pixels to
the em, and copies the ink into its textures. Issue #4544.

`build.cmd` builds `glyphs.exe` with Visual Studio 2019's x86 tools,
without the C runtime. From the repository's root, with the images that
`docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put 'fixtures/probe-wide-truetype-glyphs/glyphs.exe=C:\PRB\GLYPHS.EXE' \
        --run 'C:\PRB\GLYPHS.EXE' --log 'C:\PRB\GLYPHS.TXT' \
        --done done --out OUT --work WORK

- `results-win98se-86box.txt`: Windows 98 SE in 86Box, with its own
  fonts.
- `results-rust-dos-main.txt`: rust-dos before the change.
- `results-rust-dos.txt`: rust-dos with the change.

The rust-dos runs draw from the host's font files, `guest_probe.py`'s
default (`windows_fonts`), here Windows 11's Arial, Times New Roman and
Courier New, which aren't the same versions as Windows 98 SE's, so no
run here tells a difference of a few pixels in a band from the font
files or from the rasterizer.

## What Windows does

Every letter is drawn whole, up to 275 pixels wide (Arial's W at 300).
Nothing is cut at 64 pixels: the bands past the first 64 columns have
ink wherever the glyph reaches them. Italic letters keep the ink that
leans left of the pen or past the advance (Times New Roman's italic f
at 192 from x -32 to 91, with an advance of 53).

rust-dos before the change drew none of these letters wider than 84
columns and gave a B width of 60 or 61 to the upright ones: these fonts
fell back to the ROM font above 64 pixels, and a font a program adds
lost what lay right of 64 pixels.

With the change, rust-dos inks every band that Windows inks, with
counts within 7 pixels of Windows' in each apart from the overhang
below, and gives the same ABC widths and GGO_METRICS boxes on 19 of the 23 letters. The
rest:

- Black boxes: Windows' B width and black box can be one or two
  columns wider than the ink (128 for Arial's A at 192, ink 127 wide;
  69 at 100, ink 67 wide), and rust-dos takes them from the ink:
  Arial's A gives B 127 and C 1 at 192, and A -1 and B 67 at 100
  (Windows -2 and 69); the italic W of Arial and the bold italic W of
  Times New Roman are a column narrower (#4577).
- Overhang: rust-dos draws only the ink inside the text's box, so
  Arial's italic W ends at x 180, Times New Roman's bold italic W at
  170 and its italic f starts at 0, and Arial's upright A at 100 lacks
  the column Windows draws at x -1 (#4576).
- GetGlyphOutlineA with GGO_METRICS returns 0 on Windows and 1 on
  rust-dos (#4577).
