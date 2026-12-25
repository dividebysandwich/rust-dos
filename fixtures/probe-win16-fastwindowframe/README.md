# What GDI's FastWindowFrame does, on Windows 98 SE

This probe was for Barkanoid (1997), which ended after its About box on
the built-in Windows (#5338). It calls GDI's ordinal 400, FastWindowFrame,
which has no documentation for programs. The call passes a DC, a rectangle,
two widths and a raster operation, and the game goes another way when it
gives 0.

`frame.c` is a Win16 program. It calls the function on a white bitmap with
a red brush and writes the call, the low word of what it gave, the
rectangle after it and the bitmap's pixels, a letter for each. The calls
have:

- 15 pairs of widths, 0, negative ones and ones wider than the rectangle
  included;
- rectangles that are empty, small, swapped or partly outside;
- eight other raster operations;
- a pattern brush, with the DC's colors, a transparent background and
  another brush origin, and the null brush;
- a mapping mode, a clip region, no DC, a brush for the DC, and the
  screen's DC.

It logs to `C:\PRB\FRAME.TXT`. `build.sh` builds `FRAME.EXE` with Open
Watcom.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from an installed disk
image, by `tools/guest_probe.py`. Its log is `results-win98se-86box.txt`,
and the branch's is `results-rust-dos-branch.txt`. All have CRLF turned
into LF. Main lacks the function, and the probe, which looks it up by
number, says so and ends.

Windows 98 SE leaves the rectangle as it was in all of them and gives 0 in
AX. DX isn't logged. It draws nothing in any call whose picture the log
has, which is all but those with nothing in the clip region, with no DC and
with a brush for the DC. The pattern brush does draw with PatBlt in a DC
set up the same way, so the picture would show a frame.

The branch's log is the same but for that PatBlt: its pattern starts 3 rows
off Windows'. FastWindowFrame has no part in it.
