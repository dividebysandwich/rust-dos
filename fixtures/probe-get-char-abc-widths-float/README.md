# GetCharABCWidthsFloatA and W on Windows 98 SE

`abcf.c` is a Win32 program that calls GDI32's GetCharABCWidthsFloatA
and GetCharABCWidthsFloatW on Arial, Times New Roman and MS Sans Serif,
for ranges inside and past FFh and a backwards one, and logs what each
returns, its error and the first and last ABCFLOAT it wrote, as the
bits of the floats in hex. Next to each A call it logs what
GetCharABCWidthsA and GetCharWidthA give for the same range. Smart
Steps 3rd Grade calls GetCharABCWidthsFloatA on its title screen, and
stopped on main, where the built-in Windows had no such function.

`build.cmd` builds `abcf.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\ABCF\ABCF.EXE` and its log `C:\ABCF\ABCF.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log. The program
appends each line and closes the log, so a call that ends it leaves
the lines before it. On main the log ends after its first line, at the
first GetCharABCWidthsFloatA.

What Windows 98 SE does: both functions are stubs. Each returns 0 with
ERROR_CALL_NOT_IMPLEMENTED (120), for every font and range, and leaves
the buffer as it was (55555555h, the probe's mark).

The GetCharABCWidthsA and GetCharWidthA lines are Windows 98's fonts',
which rust-dos's fonts don't match to the pixel, so a log of rust-dos
differs from this one there.
