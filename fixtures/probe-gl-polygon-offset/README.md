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

## What 3dfx's drivers gave in these runs

The next section says why this isn't evidence of what a real PC does.

| File | Driver | `GL_RENDERER`'s date |
|---|---|---|
| `results-win98se-booted-voodoo3-1151.txt` | 4.11.01.1151 | Jul 13 1999 |
| `results-win98se-booted-voodoo3-0666.txt` | 4.12.01.0666 | Nov 2 2000 |

- **The one of 1999 went by a filled polygon's slope**, the larger of the
  two changes: a slope of 10 with a factor of -1 and -2 units came 12 steps
  nearer, one of 60 across and 80 up came 82, and a flat polygon moved by
  the units alone.
- **The one of 2000 left the factor out for a filled polygon.** Only the
  units moved it, whatever its slope, which isn't what the specification
  asks for. Drawn as its edges or its corners, a polygon moved by both: 14
  steps for a slope of 10, a factor of 1 and 4 units.
- **Both** went by the switch of the mode a polygon is drawn in, and left
  lines and points where they were. With -40000 units both wrapped round
  16 bits and moved the polygon 25536 steps away.
- **Neither** took the factor as so many whole steps on every polygon.

The cases with units between two steps don't show whether a driver cuts
them before it adds them, as all are at one depth.

`results-rust-dos.txt` is the built-in Windows of rust-dos 4428f545b, with
a Voodoo3 drawn in software and 128 MB. It follows the specification, also
past 16 bits: -40000 units move the polygon to the near end of the range.

## What the runs stand for

The two are runs of Windows 98 SE booted in rust-dos on its emulated
Voodoo3, from an installed image, with `game_fixes=false`. They are no
evidence of the kind that `docs/real-behaviour.md` asks for, as that keeps
what a display driver answers out of such runs. They are here because they
show how two of 3dfx's drivers took the factor. The card that added the bias
and stored the depth was rust-dos's. Nobody has run the probe on a real
card or in 86Box, or with the drivers of other 3dfx cards.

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
