# Probe: what lies behind a buffer that Glide locked

Myth: The Fallen Lords, in its own 3Dfx mode, locks a 640x480 buffer with
grLfbLock and clears 600 rows of it (#5642). `glview.c` shows what a
program finds there with 3dfx's driver, and how much memory the driver
leaves for textures. Through GLIDE2X.DLL and then GLIDE3X.DLL it

- opens nine resolutions with two and three colour buffers, with and
  without an auxiliary buffer, on two desktops, and prints
  lfbMemoryConfig and what grTexMinAddress and grTexMaxAddress say for
  both texture units;
- opens 640x480 and 800x600, locks each buffer, finds how far the pointer
  can be read and written, writes a mark into rows inside the buffer and
  behind it, downloads two textures with marks, and looks for all marks in
  the card's window.

`build.sh` builds it with MinGW-w64. It writes `C:\GLVIEW.TXT`, and runs
on Windows 98, where a program may read the card's I/O ports.

- `results-win98se-86box-voodoo3-1151.txt`: Windows 98 SE in 86Box with a
  Voodoo 3 3000 and 3dfx's driver 4.11.01.1151.
- `results-win98se-86box-voodoo3-666.txt`: the same with 4.12.01.0666.
- `results-rust-dos-voodoo3.txt`: the built-in Windows 98 SE.

## What the driver does

- **The view:** the driver maps the card's whole window. A pointer can be
  read and written far behind the buffer's last row, to the end of the
  window's 32 MB.
- **Rows behind a buffer** are the next buffer's in memory. In
  double-buffered displays that is the other colour buffer for the lower
  one, and the auxiliary buffer's place for the upper one.
- **The buffers' places** go down from the memory's end: the auxiliary
  buffer on an odd page, then each colour buffer on an even one. With
  1151, all 140 displays that opened follow this. Glide 2 keeps the
  auxiliary buffer's place free in a display of two colour buffers without
  one. Glide 3 doesn't, and neither does with three colour buffers.
- **Textures** start at address 0. Each unit has half of the memory in
  front of the buffers, less FF000h that the driver keeps, and
  grTexMaxAddress is 16 less than that. At 1600x1200 with three buffers it
  says 2 MB for each unit, which is more than half of what is left. The
  desktop's size changes nothing.
- **Behind the memory's 16 MB** a mark came out at the memory's start,
  where the driver has textures. That is how 86Box's card decodes the
  address. This probe can't tell whether a real card does the same.

The driver 666 has another tile width in the window (lfbMemoryConfig's
stride field) and swaps which buffer comes first. The places' start and
the texture memory are the same.

## rust-dos

The buffers start where the driver's do, and grTexMaxAddress is the same,
for displays and desktops up to 800x600 in 16 bits. The textures start
behind the desktop's picture, which is at the memory's start here. A larger
display or desktop, or one of 32 bits, takes more than the driver's FF000h,
so there

- two colour buffers with Glide 2 have no free room behind them, and the
  texture memory is still the driver's;
- a display of three buffers has less for textures than with the driver:
  at 1024x768, 4FFFF0h instead of 53F7F0h for each unit.

Rows behind the memory's end go nowhere, so they don't change the
desktop's picture. The Banshee has the same places here as the Voodoo 3,
and one unit with all of the texture memory. The probe hasn't run on one.
