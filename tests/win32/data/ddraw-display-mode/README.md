# DirectDraw GetDisplayMode buffer sizes

Run on Windows 98 SE in 86Box 6.0 build 9001 (AOpen AX6BC, Pentium II
350 MHz, S3 ViRGE, 128 MB). The stock DirectX 6.1 image offers
IDirectDraw, IDirectDraw2 and IDirectDraw4. The DirectX 7 image also
offers IDirectDraw7.

With Open Watcom's Win32 headers and libraries configured, build with:

    wcl386 -q -bt=nt -l=nt_win -fe=DDMODE.EXE ddmode.c ddraw.lib

Run with the matching Windows image. The runner copies the image and
starts the probe from WIN.INI:

    rust-dos-lock shared --name ddraw-display-mode -- python tools/guest_probe.py --kind windows --image W98SE-DX7.img --put 'DDMODE.EXE=C:\PRB\DDMODE.EXE' --run 'C:\PRB\DDMODE.EXE' --log 'C:\PRB\DDMODE.TXT' --done done

Each interface is queried at the 640x480x8 desktop and in a 640x480x16
exclusive mode. The null pointer and the sizes 0, 107, 109, 123 and
125 return E_INVALIDARG. A 108-byte or 124-byte buffer succeeds.
The returned size is 108 for interfaces 1 and 2, and 124 for
interfaces 4 and 7.

The guarded calls start with nonzero bytes after the size field and
retain an additional canary after the input buffer. On failure,
tail counts modified bytes after the size field. On success it counts
modified bytes after the original size, and the words after tail are
every DWORD in the input buffer after dwSize, in offset order. The
exact calls also repeat each mismatched size with a heap allocation of
that size. The successful buffers contain the mode fields, a zeroed
remainder and, for the 124-byte input, four zeroed extra DWORDs. All
guarded calls preserve the canary. The 16-bit pixel masks describe
the reference machine's S3 ViRGE mode.
