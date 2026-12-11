# ICInfo and SYSTEM.INI's [drivers32], on Windows 98 SE

This probe was for #3876. Close Combat (Microsoft, 1996) checks for
Indeo 4.1 by asking ICInfo for the video codec `yvu9`, and its setup
installs one by writing `VIDC.YVU9=iyvu9_32.dll` in SYSTEM.INI's
`[drivers32]`. The built-in MSVFW32 listed only its own decoders, so the
game stopped with "Close Combat requires Indeo 4.1".

`icenum.c` lists the video codecs by index with ICInfo(vidc, index), with
all of ICINFO's fields, then calls ICInfo(vidc, yvu9) and
ICOpen(vidc, yvu9, ICMODE_DECOMPRESS). It does this twice: first on
Windows as installed, then after writing `VIDC.YVU9=iyvu9_32.dll` in
`[drivers32]` with WritePrivateProfileStringA. That driver's file isn't
on the machine. At the end it takes the line out again. It logs to
`C:\ICENUM\ICENUM.TXT`.

`build.cmd` builds `ICENUM.EXE` with Visual Studio 2022's compiler
(14.44) for x86, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`, by `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`, and main's is `results-rust-dos-main.txt`,
both with CRLF turned into LF. ICINFO is zeroed before each call.

- Windows 98 SE lists nine codecs by index, with only fccType,
  fccHandler, dwVersionICM and szDriver filled. The built-in Windows
  lists the six it decodes (`src/win32/vfw/codec.rs` says why).
- As installed, ICInfo(vidc, yvu9) returns FALSE, but it has written
  fccType `vidc`, fccHandler `yvu9` and dwVersionICM 104h. Main writes
  nothing.
- With the line in SYSTEM.INI, ICInfo(vidc, yvu9) returns TRUE, with
  szDriver `iyvu9_32.dll`, though the file isn't there. The list by
  index doesn't change. Main returns FALSE.
- ICOpen(vidc, yvu9) gives no handle either way.
