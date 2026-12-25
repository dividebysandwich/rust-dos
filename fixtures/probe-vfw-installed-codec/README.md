# A video codec that SYSTEM.INI's [drivers32] names, on Windows 98 SE

This probe was for #3444 and Mayday: Conflict Earth (1998), whose setup
installs the codec of its films, `vidc.pvez=pvez32.drv`. The game asks
ICLocate for it when a campaign starts, and asks again without end when
there is none. The built-in MSVFW32 had only its own decoders.

`iccodec.c` is a codec of our own, which logs every message its
DriverProc gets. `icdrv.c` copies it to the system directory twice, as
PRBCODEC.DLL for the FourCC PRB1 and PRBCODE2.DLL for PRB2, and adds a
line to `[drivers32]` for each, one whose file isn't there (PRB3), and
one for a DLL without a DriverProc (PRB4). Then it runs six groups of
calls, each in a new process:

1. ICOpen in every mode, ICGetInfo, ICSendMessage, ICDecompress and
   ICClose.
2. ICLocate by the handler, by the frames' biCompression and by neither,
   in every mode.
3. Drivers that refuse DRV_LOAD, DRV_ENABLE or either DRV_OPEN.
4. AVIStreamGetFrame's functions on T.AVI, four frames of PRB1.
5. DrawDib's functions.
6. MCI's AVIVideo device on T.AVI, also with a codec that refuses the
   film.

At the end the lines and the files are taken out again. The log is
`C:\PRB\ICDRV.TXT`. `make_avi.py` writes T.AVI, and `build.cmd` builds
the programs with Visual Studio 2022's compiler (14.44) for x86, without
the C runtime.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) with an S3 ViRGE, from a
copy of an installed disk image with DirectX 7, with the program started
from the `run=` line of `WIN.INI`, by `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF.

- ICOpen opens the driver with OpenDriver, without a parameter: the DLL
  loads, and gets DRV_LOAD, DRV_ENABLE and a DRV_OPEN whose first parameter
  is an empty text and whose second is 0. Then MSVFW32 calls the DriverProc
  itself with a second DRV_OPEN, whose second parameter is an ICOPEN: its
  size (36), `vidc`, the FourCC in lower case, a dwVersion that is what the
  stack had, the mode as dwFlags, and zeros. What that returns is the id of
  every later message. The first DRV_OPEN has the id 3, or 4 while the DLL
  is open already; two DLLs weren't tried. DRV_LOAD, DRV_ENABLE, DRV_DISABLE
  and DRV_FREE have the id 0.
- The mode doesn't matter: ICMODE_COMPRESS, ICMODE_DRAW and ICMODE_QUERY
  open the codec too. The type `VIDC` does as `vidc`, and 0 opens
  nothing.
- A driver that returns 0 to DRV_LOAD or to either DRV_OPEN isn't opened,
  and its DLL goes again: at once after DRV_LOAD, after DRV_DISABLE and
  DRV_FREE for the first DRV_OPEN, and after CloseDriver's messages for
  the second. One that returns 0 to DRV_ENABLE is opened all the same.
  With no file, ICOpen returns 0 and the last error is 2, and with no
  DriverProc 127.
- ICClose sends DRV_CLOSE with the id of the second DRV_OPEN, and
  CloseDriver then one with that of the first, and with the DLL's last
  handle DRV_DISABLE and DRV_FREE.
- ICGetInfo fills in ICINFO's dwSize and szDriver, the path of the file
  that loaded, then sends ICM_GETINFO, whatever `cb` is. ICM_GETINFO by
  ICSendMessage fills in neither. The codec logs these two only, so other
  fields that MSVFW32 sets wouldn't show.
- ICSendMessage passes every message on, and returns what the driver
  returns. ICDecompress sends ICM_DECOMPRESS with an ICDECOMPRESS of 24
  bytes, whose ckid is 0.
- ICLocate asks the codec `fccHandler`, then that of `lpbiIn`'s
  biCompression (T.AVI has the same in both, so the log doesn't show which
  of the film's two MCI gives first), then every line of `[drivers32]` in
  order, also those it has asked before. It opens each with ICOpen and
  closes it when it refuses. The question is ICM_DECOMPRESS_QUERY for
  ICMODE_DECOMPRESS and ICMODE_FASTDECOMPRESS, ICM_COMPRESS_QUERY for the
  two modes that compress, and ICM_DRAW_QUERY for ICMODE_DRAW. ICMODE_QUERY
  asks nobody and finds nothing.
- MCI's AVIVideo device asks the codecs in ICMODE_FASTDECOMPRESS and,
  when all refuse the film, in ICMODE_DECOMPRESS. If they refuse again,
  the open fails with error 6. T.AVI has no sound, so the log doesn't
  show what a film with sound does then.
- The device asks the codec for its own format, then for pictures of 8, 16
  and 24 bits (the colors read back from the screen look like those of a
  desktop of 256 colors; no other was tried) in the window's size and, when
  the codec refuses those, in the film's. It decodes every frame of a play,
  the last one included, and a seek with `wait` has decoded its frame when
  it returns.

The built-in Windows plays a film with fewer messages. Its device opens
the codec once, asks it for its own format and then for 24, 32, 16 and 8
bits in the film's size, never for 16 bits with BI_BITFIELDS, and
stretches the picture itself. It sends no ICM_DRAW_BEGIN,
ICM_DECOMPRESS_SET_PALETTE or ICM_DECOMPRESSEX_END, and not the messages
4012h and 4013h.

One earlier observation isn't in the log: ICGetInfo with no ICINFO
ended the program with a page fault.
