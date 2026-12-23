# Where GDI draws after a DirectDraw flip

Grom: Terror in Tibet flips between two buffers in its menu, then draws
its film through GDI: `GetDC` of its window, `DrawDibBegin` with
`DDF_JUSTDRAWIT`, and `DrawDibDraw` 30 times a second. In some runs the
film is black (#5021). The probe shows where GDI's drawing goes on
Windows 98 SE after an odd and an even number of flips.

`flipdib.c` makes the game's calls in the game's order: a topmost popup
window, `SetCooperativeLevel` with 813h, 800x600 at 16 bits, and a
primary surface with one back buffer. It then draws a green 640x480 DIB,
stretched to the screen, with `DrawDibDraw`, and red with `PatBlt`:
before any flip (`DrawDibDraw` alone), after one, two and three, and
after `FlipToGDISurface` (`DrawDibDraw` alone). Before each it fills both
buffers with blue, and after it reads the middle pixel of both with
`Lock`. It leaves out the game's Direct3D device and its film's codec:
the DIB is uncompressed. It flips with `DDFLIP_WAIT`, so that each flip
is made. The game flips with `DDFLIP_DONOTWAIT`, which can fail, and just
before the film it flips back to the first buffer if its own count of the
flips is odd. The probe has neither, so it shows where GDI draws, and not
how often the game's film is black on Windows 98 SE.

At the end it flips once more, writes `done` and goes on drawing, so that
`guest_probe.py --shot` takes a picture of the screen.

It writes `C:\PRB\FLIPDIB.TXT`. "First buffer" is the one on the screen
before any flip.

## Results on Windows 98 SE

`results-win98se-dx9c-86box.txt`: Windows 98 SE 4.10.2222 A with DirectX
9.0c in 86Box 6.0 (build 9001), on the standard machine of
`tools/guest_probe.py`, whose card is an S3 ViRGE. The mode has 5 bits a
color, so the log calls 03E0h (green) and 7C00h (red) another color.

| Flips | On the screen | GDI draws on |
|---|---|---|
| 0 | first buffer | first buffer |
| 1 | second buffer | first buffer, not shown |
| 2 | first buffer | first buffer |
| 3 | second buffer | first buffer, not shown |
| 3, then `FlipToGDISurface` | first buffer | first buffer |

- GDI draws on the first buffer whichever one is shown.
- `DrawDibDraw` returns TRUE when nobody sees what it drew.
- `GetPixel` of the screen's DC reads the first buffer too, so a program
  can't tell this way.
- The picture taken at the end, after one more flip, was blue but for the
  mouse pointer.

The built-in Windows 98 SE (main 4645954a9, `svga_toadforce`) gives the
same log but for the colors, which it has at 5, 6 and 5 bits.

## Running

Build `flipdib.exe` with `build.cmd` in a Visual Studio x86 command
prompt, then run:

```sh
rust-dos-lock shared --name guest-probe-flipdib -- \
    python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put flipdib.exe='C:\PRB\FLIPDIB.EXE' \
    --run 'C:\PRB\FLIPDIB.EXE' --log 'C:\PRB\FLIPDIB.TXT' --done done \
    --shot screen.png \
    --out fixtures/probe-gdi-after-flip/results-win98se-dx9c-86box.txt
```
