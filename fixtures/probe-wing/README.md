# What WinG recommends on Windows 98

This probe is for #2578. It asks WinG's `WinGRecommendDIBFormat` which
DIB format it recommends on Windows 98 SE, at 8 and at 16 bits a pixel.
The emulator's built-in WinG answered a top-down DIB (a height of -1)
everywhere.

`wingprb.c` logs the display's depth (`GetDeviceCaps` BITSPIXEL, PLANES
and RASTERCAPS), the display driver in SYSTEM.INI's [boot] section and
WIN.INI's [WinG] section. Then it loads `WING.DLL`, looks up
`WinGRecommendDIBFormat` by its ordinal, 1002, and calls it twice with
a BITMAPINFO filled with 55h bytes, logging the return and the header
each time, so that a field the call doesn't write shows as 55555555. It
logs [WinG] again at the end, and adds each run to `WINGPRB.TXT` in its
own folder. No test checks the results. `EXPECT.md` says what each
result would mean, and was written before the compile, except that a
remark about the game was taken out of its first case afterwards.

`WINGPRB.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder. Its XXH3-128 is given in the pull request.
WinG's files aren't committed: they came from the game's disc
(`Install\WING`, dated 1999-04-23) and from the game's own install.

It ran in two boots of Windows 98 SE in rust-dos, started from
Start > Run each time, on an S3 Trio32/64 PCI (`machine=svga_s3`) at
640 by 480. `results-win98se.txt` holds both boots' logs, one after the
other. The two lines that start with `#` are ours, and name the boot.
The probe writes CRLF line ends, and the file is committed with LF.
GetVersion gives 070A5F03, as Windows 98 reports to a 16-bit program.

## Results

- **First boot.** With WinG's six files next to the probe, and then
  also copied into `C:\WINDOWS\SYSTEM`, `LoadLibrary("WING.DLL")`
  returned 0 on all four runs, at 8 bits a pixel. The probe doesn't
  show why. This boot gives no answer from WinG.
- **Second boot.** The game's own setup (the Windows 3.1 version's,
  with its QuickTime) installed WinG. Then `WING.DLL` loaded from
  `C:\WINDOWS\SYSTEM`, and on both runs at 8 bits (RASTERCAPS EFB9)
  and both runs at 16 bits (RASTERCAPS EEB9, after a restart with High
  Color), both calls returned 1 and wrote: `biSize` 40, `biWidth` 1,
  `biHeight` +1, `biPlanes` 1, `biBitCount` 8, `biCompression` 0
  (BI_RGB), and 0 in `biSizeImage`, the two resolutions, `biClrUsed`
  and `biClrImportant`. The first entry of the colour table after the
  header kept its 55h bytes. The probe logs no other part of the table.
- WIN.INI's [WinG] section had no keys before or after any run.
- The game itself wasn't run in this Windows: it looked for its disc
  in the drive it was installed from, and the boot ended there.

So WinG on Windows 98 SE recommends an 8-bit bottom-up DIB at 8 and at
16 bits a pixel on this card. The probe ran on one card and driver
only, and doesn't show what WinG answers on others.
