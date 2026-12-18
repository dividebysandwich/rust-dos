# How wide Windows draws a large TrueType glyph

`glyphs.c` is a Win32 program that draws the letters W, M, A and % in
Arial and in Times New Roman, at 192 and at 100 pixels to the em, with
TextOutA into a 512x256 monochrome bitmap. For each it logs the columns
and rows that have ink, measured from where the text starts, and what
GetCharABCWidthsA gives for the same letter. Earthworm Jim 3D draws each
letter of its own TrueType font so, at 192 pixels to the em, and copies
the ink into its textures. Issue #4544.

`build.cmd` builds `glyphs.exe` with Visual Studio 2019's x86 tools,
without the C runtime. From the repository's root, with the images that
`docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put 'fixtures/probe-wide-truetype-glyphs/glyphs.exe=C:\PRB\GLYPHS.EXE' \
        --run 'C:\PRB\GLYPHS.EXE' --log 'C:\PRB\GLYPHS.TXT' \
        --done done --out OUT --work WORK

- `results-win98se-86box.txt`: Windows 98 SE in 86Box.
- `results-rust-dos-main.txt`: rust-dos before the change.
- `results-rust-dos.txt`: rust-dos with the change.

## What Windows does

Every letter is drawn whole, up to 178 pixels wide at 192 pixels to the
em (Arial's W), and GetCharABCWidthsA's B width is the width of the ink
(128 for Arial's A, whose ink is 127 wide). Nothing is cut at 64
pixels.

rust-dos before the change drew every one of these letters into the
same 60x80 box and gave a B width of 60 for all of them: Arial and
Times New Roman fell back to the ROM font above 64 pixels, and a font a
program adds lost what lay right of 64 pixels.

With the change, rust-dos draws the same ink and gives the same ABC
widths on 14 of the 16 lines. Arial's A differs by a column at its
edge: at 192 B is 127 and C 1 (Windows 128 and 0), and at 100 the ink
starts a column later, with A -1 and B 67 (Windows -2 and 69).
