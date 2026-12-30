# How far OpenGL's polygon offset moves a polygon on a Voodoo3

`offset.c` is a Win32 program that measures `glPolygonOffset`. For each
case it draws a quad of 29 by 29 pixels without an offset and with it, and
reads the depth of four pixels back with `glReadPixels`. The quad's depth
changes by a number of steps of a 16-bit buffer from a pixel to the next,
across and up. `C:\PRB\OFFSET.TXT` gets a line for each case: the depths
without the offset, and how far each moved. 65535 is a pixel that the
shape doesn't cover: the two below for a filled quad, the two above for
lines, and all but the first for points. The last lines draw a quad as its
edges and its corners (`glPolygonMode` 1B01 and 1B00), a line and a point,
with the switches named by `on`: 1 `GL_POLYGON_OFFSET_FILL`, 2 `_LINE`,
4 `_POINT`. Build it with MinGW:

    i686-w64-mingw32-gcc -O1 -nostdlib -mno-stack-arg-probe -fno-builtin \
        -o offset.exe offset.c -Wl,-e,_start \
        -Wl,--subsystem,windows:4.0 -Wl,--major-os-version,4 \
        -Wl,--minor-os-version,0 -lopengl32 -lgdi32 -luser32 -lkernel32

It changes the display mode, so don't run it on the host.

## What the rule is

The OpenGL 1.3 specification, section 3.5.5: a polygon's depth moves by
`m * factor + r * units`. m is the larger of `abs(dz/dx)` and
`abs(dz/dy)`, or the length of the two together. r is the smallest
difference of depth that counts, a step here. Each polygon mode has its own
switch, and lines and points don't move. This is what the change rests on.

## What 3dfx's drivers do

| File | Driver | `GL_RENDERER`'s date |
|---|---|---|
| `results-win98se-booted-voodoo3-1151.txt` | 4.11.01.1151 | Jul 13 1999 |
| `results-win98se-booted-voodoo3-0666.txt` | 4.12.01.0666 | Nov 2 2000 |

- **The one of 1999 goes by the polygon's slope**, the larger of the two
  changes: a slope of 10 with a factor of -1 and -2 units is 12 steps
  nearer, one of 60 across and 80 up is 82, and a flat polygon has the units
  alone.
- **The one of 2000 leaves the factor out.** Only the units move a polygon,
  whatever its slope. That isn't what the specification asks for.
- **Both** go by the switch of the mode a polygon is drawn in, and leave
  lines and points where they are. Units between two steps are cut to a
  whole one by the older driver and rounded by the newer. -40000 units wrap
  round 16 bits and move a polygon away.
- **Neither** takes the factor as so many whole steps on every polygon.

## What the runs stand for

The two are runs of Windows 98 SE booted in rust-dos on its emulated
Voodoo3, from an installed image, with `game_fixes=false`. They are no
evidence of the kind that `docs/real-behaviour.md` asks for, as that keeps
what a display driver answers out of such runs. They are here because they
show what 3dfx's own code does with the factor: the driver works out what
it puts on the vertices and in the card's bias, and the card, which is
rust-dos's, adds the bias and stores the depth. Nobody has run the probe on
a real card or in 86Box.

- rust-dos a707e54e8 (main), `--deterministic --cycles 100000 --start-time
  "2026-12-20 12:00:00"`, `machine=svga_voodoo3`, `cpu=pentium_ii`,
  `memsize=256`, `renderer=software`, `builtin_windows=false`, and the
  image as drive 2 with `-boot -inplace`, on a copy made for the runs. The
  log has `[BOOT] Booting from drive 2 (unit 80h)`.
- The program started from `WIN.INI`'s `run=` line, and its log was read
  from the image after the run.
- `ChoosePixelFormat` fails with both drivers, so the program took format 1,
  of 16 bits of colour and of depth.
- With the driver of 2000, the first case's depths make no sense: it is the
  first thing that is drawn and read. The other cases are as they should be.
