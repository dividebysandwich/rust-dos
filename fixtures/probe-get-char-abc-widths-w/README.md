# GetCharABCWidthsA and W on Windows 98 SE

`abcw.c` is a Win32 program that calls GDI32's GetCharABCWidthsA and
GetCharABCWidthsW on Arial, Times New Roman and MS Sans Serif, and logs
what each call returns, its error, and the ABC widths it wrote. Disney's
Magic Artist Studio calls GetCharABCWidthsW as it lays out text, and
stopped on main, where the built-in Windows had no such function.

`build.cmd` builds `abcw.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\ABC\ABCW.EXE` and its log `C:\ABC\ABC.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log. On main, the
program stops at its first GetCharABCWidthsW, which the built-in
Windows didn't have. The program appends each line and closes the log,
so that a call that ends it leaves the lines before it.

What Windows 98 SE does:

- **GetCharABCWidthsW is a stub.** It returns 0 with
  ERROR_CALL_NOT_IMPLEMENTED (120) for every font, range and buffer.
- **GetCharABCWidthsA takes a range past FFh.** A code is taken modulo
  10000h: 10041h gives the ABC of 41h. Each code from 100h to FFFFh
  gives the ABC of 7Fh, which has no character in code page 1252.
- **It fails with no error set** for a range that ends before it
  starts, and for a raster font (MS Sans Serif).
- With no buffer, GetCharABCWidthsA ends the program, so the probe
  doesn't call it that way.

The probe ran on code page 1252 only. It doesn't show what a
double-byte code page does past FFh, a range that crosses 10000h, or
GetCharWidthA past FFh (#3693).

The ABC widths themselves are Windows 98's fonts', which rust-dos's
fonts don't match to the pixel, so a log of rust-dos differs from this
one in the widths and sums.
