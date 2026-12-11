# The video BIOS's functions with a buffer, from a Win16 program

This probe was for #3664. The Magic School Bus Explores the Human Body
plays its full-screen animations in VGA mode 13h, which it sets itself
between INT 2Fh AX=4001h and AX=4002h. It sets their colours with INT
10h AX=1012h from a buffer it addresses by selector, in ES:DX, ES its SS
or DS. The probe makes the same calls and shows what Windows 98 SE does
with them.

`vbuf.c` runs as `C:\PRB\VBUF.EXE`. It calls INT 2Fh AX=4001h and sets
mode 13h. It sets DAC registers 1 to 4 with AX=1012h from twelve bytes
on its stack, reads them back with AX=1017h into another buffer on the
stack, and reads them again through ports 3C7h and 3C9h. It then calls
AX=1130h with BH=6 (the 8x16 font) and logs ES before and after, BP,
whether ES is a readable selector, with its base and limit, and DS. At
the end it sets mode 3 and calls AX=4002h. Each line of
`C:\PRB\VBUF.TXT` is written with the file closed after it, so that a
fault leaves the lines before it.

`build.sh` builds `VBUF.EXE` with Open Watcom 2.0 (set `WATCOM` to its
folder) and marks it for Windows 3.10.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program on the `run=` line of `WIN.INI`.
Its log is `results-win98se-86box.txt`, with CRLF turned into LF.

```
rust-dos-lock shared --name guest-probe-vbuf -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put VBUF.EXE='C:\PRB\VBUF.EXE' \
    --run 'C:\PRB\VBUF.EXE' --log 'C:\PRB\VBUF.TXT' --done done \
    --settle 60 --out results-win98se-86box.txt
```

## What it shows

- AX=1012h takes the colours from the program's buffer: AX=1017h and
  the ports give the same twelve bytes. Windows copies both buffers
  between the program's memory and the BIOS's.
- DX, the buffer's offset, comes back as the program passed it:
  21C4h for AX=1012h. For AX=1017h the log has only DX after the call,
  21D0h, twelve bytes past the first buffer, where the second one is on
  the stack.
- AX=1130h gives the font's real-mode offset in BP (67E5h) and leaves
  ES as the program had it: 26EFh before and after, the probe's DS.
  ES:BP doesn't reach the font.
