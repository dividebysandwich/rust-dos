# What Indeo 3 writes into an 8-bit output

A Fork in the Tale, with its video mode set to DirectX, decodes its
films with ICM_DECOMPRESSEX straight into an 8-bit DirectDraw surface,
whose palette it built from the colours ICM_DECOMPRESS_GET_PALETTE
gave (#1153). The question was which indexes Windows 98 SE's Indeo 3
codec, `ir32_32.dll`, writes there: those of the output's colour table,
or those of its own palette.

`ir32pal.c` loads the DLL given as its first argument and calls its
DriverProc. It makes two pictures of 64 by 64 whose 4 by 4 cells each
have one colour, 256 colours in each and 512 in all, spread over the
RGB cube. It compresses each with the DLL as a key frame, and
decompresses it to 24 bits and three times to 8 bits: with the 256
colours GET_PALETTE gave in the output's colour table, with a 6x6x6
cube and greys there instead, and with GET_PALETTE's colours again
after ICM_DECOMPRESS_SET_PALETTE was given those same colours. It
logs, for each frame, how many of the 8-bit pixels differ from those
of the first 8-bit output, and how many are outside indexes 10 to 245.

`build.sh` builds `IR32PAL.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box as
`C:\IR32PAL.EXE`, with no arguments, so with the system's
`C:\WINDOWS\SYSTEM\IR32_32.DLL` and the log `C:\IR32PAL.TXT`:
`results-win98se-86box.txt` is that log.

What Windows 98 SE's `ir32_32.dll` does: the three 8-bit outputs are
the same in every frame, and every pixel is an index from 10 to 245,
the codec's own colours. It writes indexes of its own palette whatever
the output's colour table holds, and never the system's static
colours. SET_PALETTE was given the codec's own colours, and its answer
isn't logged, so the probe doesn't show what the DLL does with another
palette given that way.
