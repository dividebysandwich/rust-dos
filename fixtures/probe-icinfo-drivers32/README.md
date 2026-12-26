# ICInfo and SYSTEM.INI's [drivers32], on Windows 98 SE

This probe was for #3876. Close Combat (Microsoft, 1996) checks for
Indeo 4.1 by counting the video codecs with ICInfo(vidc, index) and
looking for `yvu9` among them. Its setup installs that codec by writing
`VIDC.YVU9=iyvu9_32.dll` in SYSTEM.INI's `[drivers32]`. The built-in
MSVFW32 listed only its own decoders, so the game stopped with "Close
Combat requires Indeo 4.1".

`icenum.c` first logs `[drivers32]`. Then, three times, it starts itself
again as a new process, which lists the video codecs by index with
ICInfo(vidc, index), with all of ICINFO's fields, and calls
ICInfo(vidc, yvu9) and ICOpen(vidc, yvu9, ICMODE_DECOMPRESS). The three
runs are:

1. Windows as installed.
2. With `VIDC.YVU9=iyvu9_32.dll` written in `[drivers32]` by
   WritePrivateProfileStringA. That driver's file isn't on the machine.
3. With `VIDC.YVU9=ir32_32.dll`, Indeo 3's driver, which is there.

At the end the line is taken out again. Each list is taken in a new
process because an earlier version of the probe, which ran every list in
one process, saw no change in the list by index after writing the line,
while the next process did: MSVFW32 keeps the list it read first. The
probe logs to `C:\ICENUM\ICENUM.TXT`.

`build.cmd` builds `ICENUM.EXE` with Visual Studio 2022's compiler
(14.44) for x86, without the C runtime.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`, by `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`. Main's is `results-rust-dos-main.txt` and
the branch's is `results-rust-dos-branch.txt`, all three with CRLF
turned into LF. ICINFO is zeroed before each call.

- Windows 98 SE's list by index is the `VIDC.` lines of `[drivers32]`,
  the prefix in either case, in the file's order and with the FourCC in
  lower case. Only fccType, fccHandler, dwVersionICM and szDriver are
  filled. The built-in Windows lists the six codecs it decodes first
  (`src/win32/vfw/codec.rs` says why).
- With the line in SYSTEM.INI, Windows 98 SE lists `yvu9` by index
  after the others, and ICInfo(vidc, yvu9) returns TRUE, with szDriver
  as the line names it, whether or not that file is there. Main lists
  it neither way. The branch lists it after its own six.
- As installed, ICInfo(vidc, yvu9) returns FALSE, but it has written
  fccType `vidc`, fccHandler `yvu9` and dwVersionICM 104h. Main writes
  nothing, and the branch writes the same three.
- ICOpen(vidc, yvu9) gives no handle while the line names a file that
  isn't there. With Indeo 3's driver named, Windows 98 SE loads it and
  gives a handle. The built-in Windows doesn't load codec drivers, so it
  gives none.
