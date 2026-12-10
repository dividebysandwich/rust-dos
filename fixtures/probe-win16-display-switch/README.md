# The display switch around a Win16 program's own VGA mode

This probe was for #3664. The Animation Compatibility Test of The Magic
School Bus Explores the Human Body's setup sets VGA mode 13h itself and
draws its animation at A000h. Before that it calls INT 2Fh AX=4001h,
and after it AX=4002h and AX=4006h, then InvalidateRect(0) twice. It
calls no INT 10h to set a mode again: the desktop has to come back by
itself. The probe does the same and shows what Windows 98 SE does.

`dswitch.c` runs as `C:\PRB\DSWITCH.EXE`. It shows a window and waits
a second, then calls INT 2Fh AX=4001h, sets mode 13h as the game does
(INT 10h, with the BIOS data area's equipment bits changed through
selector 0040h), fills the screen and waits one and a half seconds. It
then calls INT 2Fh AX=4002h and AX=4006h and InvalidateRect(0) twice,
and waits three seconds. `C:\PRB\DSWITCH.TXT` gets the mode INT 10h
AH=0Fh gives before, during and after, and the AX each INT 2Fh call
returns. During the test it also logs the screen's size from
GetSystemMetrics and how many bytes of the DAC (read through ports 3C7h
and 3C9h) a palette of 16 new colours changes as it is realized in the
foreground; after the test it logs how many WM_DISPLAYCHANGE messages
its window got, and realizes the palette again.

`build.sh` builds `DSWITCH.EXE` with Open Watcom 2.0 (set `WATCOM` to
its folder) and marks it for Windows 3.10.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program on the `run=` line of `WIN.INI`.
Its log is `results-win98se-86box.txt`, with CRLF turned into LF.

```
rust-dos-lock shared --name guest-probe-dswitch -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put DSWITCH.EXE='C:\PRB\DSWITCH.EXE' \
    --run 'C:\PRB\DSWITCH.EXE' --log 'C:\PRB\DSWITCH.TXT' --done done \
    --out results-win98se-86box.txt --shot end.png
```

## What it shows

- INT 2Fh AX=4001h, 4002h and 4006h return with AX as it was.
- The mode is 13h during the test. After AX=4002h, AX=4006h and the
  two InvalidateRect(0) calls the desktop is back: the screen taken as
  86Box stopped (`--shot`, not committed) shows the whole desktop drawn
  again, the taskbar with DSWITCH's button and the windows on it, and
  INT 10h AH=0Fh gives what it gave before the test (E9h, the display
  driver's mode). The probe reads the mode only after all of these, so
  it doesn't show which of them sets it.
- The screen stays 640 by 480 for GetSystemMetrics in mode 13h, and the
  window gets no WM_DISPLAYCHANGE.
- Realizing the palette changes no byte of the DAC, during the test or
  after it. As it doesn't reach the DAC on the desktop either, the probe
  doesn't show what GDI's palette does between the switches.
