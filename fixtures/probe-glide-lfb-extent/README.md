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
  the card's window;
- opens 640x480 with two and three colour buffers, with and without an
  auxiliary buffer, and prints where each buffer is at first and after each
  of four swaps, what the other calls say about texture memory, and where
  marks land that are right of the picture, or go through a write lock from
  the lower left, in 8888 or through the pixel pipeline;
- asks grTexMaxAddress again with no display open.

`build.sh` builds it with MinGW-w64. It writes `C:\GLVIEW.TXT`, and runs
on Windows 98, where a program may read the card's I/O ports.

- `results-win98se-86box-voodoo3-1151.txt`: Windows 98 SE in 86Box with a
  Voodoo 3 3000 and 3dfx's driver 4.11.01.1151.
- `results-win98se-86box-voodoo3-666.txt`: the same with 4.12.01.0666.

## What the driver does

- **The view:** a pointer can be read and written far behind the buffer's
  last row, at least to 32 MB from the window's start. The probe didn't
  look further.
- **Rows behind a buffer** are the next buffer's in memory. In
  double-buffered displays that is the other colour buffer for the lower
  one, and the auxiliary buffer's place for the upper one. With Glide 3
  and no auxiliary buffer the upper one ends at the memory's end or a page
  before it. Pixels right of the picture, past a row's tiles, are in the
  next row of tiles.
- **The first front and back buffer** depend on what is behind the colour
  buffers. With an auxiliary buffer, or the room Glide 2 keeps for one, the
  front buffer is the last colour buffer and the back one the first.
  Without, the back one is the last and the front one the one before it.
  Each swap goes on to the next buffer, and from the last to the first. The
  driver 666 follows this too, except in Glide 3's displays with an
  auxiliary buffer: there the front one is the last but one and the back
  one the last.
- **The buffers' places** go down from the memory's end: the auxiliary
  buffer on an odd page, then each colour buffer on an even one. All 140
  displays that opened follow this, with both drivers. Glide 2 keeps the
  auxiliary buffer's place free in a display of two colour buffers without
  one, but not in one of three. Glide 3 doesn't.
- **Textures** start at address 0. Each unit has half of the memory in
  front of the buffers, less FF000h that the driver keeps, and
  grTexMaxAddress is 16 less than that. At 1600x1200 with three buffers it
  says 2 MB for each unit, which is more than half of what is left. The
  desktop's size changes nothing. guTexMemQueryAvail and Glide 3's
  grGet(GR_MEMORY_TMU) give the unit's whole part, and
  guTexAllocateMemory fills it. grGet(GR_MEMORY_FB) gives the bytes from
  the first buffer to the memory's end, and GR_MEMORY_UMA 16 MB. After the
  display is closed, grTexMaxAddress gives the same as before with Glide 2
  and 0 with Glide 3.
- **Behind the memory's 16 MB** it depends on the way there. Through the
  tiled window (Glide 3, two colour buffers, no auxiliary one) the marks
  came out nowhere, and the rows read back 000000FFh. Through the 3D
  engine's own frame buffer, which write locks give, they came out at the
  memory's start, where the driver has textures. (In the "order" part only
  Glide 3's first display shows this. The addresses 000000h to 01EC20h in
  its later displays are that one's marks, still there.) That is how
  86Box's card decodes the addresses. This probe can't tell whether a real
  card does the same.
- **A write lock's rows** wrap after 2048 in 565: row 2100 is row 52. A
  lock from the lower left without the pixel pipeline writes its rows from
  the top, on 86Box's card.

The driver 666 has rows of 8192 bytes in the window, where 1151 has 4096
(lfbMemoryConfig's stride field). The places' start and the texture memory
are the same.

## rust-dos

rust-dos follows the driver 1151, with rows of 4096 bytes. Its view starts
at the first buffer and reaches to the end of a window of 32 MB.

The buffers start where the driver's do, and grTexMaxAddress is the same,
for displays and desktops up to 800x600 in 16 bits. The buffers behind the
first one follow it without the driver's gaps of a page, so they start up
to three pages lower than there.

The textures start behind the desktop's picture, which is at the memory's
start here. A larger display or desktop, or one of 32 bits, takes more than
the driver's FF000h, so there

- two colour buffers with Glide 2 have no free room behind them. The
  texture memory is still the driver's where the desktop's picture fits in
  FF000h and that room: for a display of 640x480, on a desktop of 1024x768
  in 16 bits, but not in 32, where each unit has 5E9FF0h instead of
  69E7F0h;
- any other display has less for textures than with the driver: one of
  three buffers at 1024x768 has 4FFFF0h instead of 53F7F0h for each unit.

Rows behind the memory's end go nowhere here through either way, so they
don't change the desktop's picture, and read as all ones, where the driver
gives 000000FFh. Pixels right of the picture in the last row of tiles still
come out at the memory's start here.

These answers aren't the driver's here: grGet(GR_MEMORY_FB) and
GR_MEMORY_UMA, and grTexMaxAddress without a display. The Banshee has the
same places here as the Voodoo 3, and one unit with all of the texture
memory. The probe hasn't run on one.
