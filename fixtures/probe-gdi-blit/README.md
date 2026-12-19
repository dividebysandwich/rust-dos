# How long GDI's blits take

`blt.c` times GDI's BitBlt (SRCCOPY) and PatBlt on Windows 98 SE, as a
Win16 program (`BLT16.EXE`) and a Win32 one (`BLT32.EXE`). Each case
runs the same call for half a second, twice, and logs the calls made
and the time a call took (`ns_per_call`):

- `window`: from a bitmap of the display's format in a memory DC to a
  window, at 1x1, 64x64, 416x158 (a helmet frame of Konami's NFL
  Football, #4236), 208x316 and 640x480;
- `memory`: from one such bitmap to another, at 1x1, 64x64, 416x158 and
  640x480;
- `within`: from the window to itself, at 1x1 and 416x158;
- `hidden` and `hidden_memory`: a 64x64 blit at (2000, 2000), which the
  window's and the bitmap's clip hide all of;
- `pattern`: PatBlt (PATCOPY) of the window, at 1x1 and 416x158;
- `window` at 1x1 again, a check that the machine's state didn't drift;
- `timer`, first: the loop with no call, its `timeGetTime` and count,
  whose time is in every other case's and which `fit.py` takes off.

It makes its window topmost first, so that no other window, such as
Windows 98's welcome window, clips the blits. `bench` is the game-like
loop of `fixtures/probe-gdi-upload/cal.c`, without its float multiply
in the Win16 build, for the CPU's speed.

The results drive the 486's blit costs in `src/win32/gdi32/draw.rs`
(`I486`, #4368).

## Building

```sh
WATCOM=/path/to/openwatcom sh build.sh
```

`build.sh` also builds `DEPTH8.EXE` and `DEPTH16.EXE` from
`fixtures/probe-gdi-upload/depth.c`, which set the desktop's depth and
start the probe. Win16 programs built with Open Watcom 2.0's beta of
October 2026 that use floating point or `sprintf` import `WIN87EM` or
`KEYBOARD`, and Windows 98 SE refused to start them ("Access to the
specified device, path, or file is denied"), so the Win16 build uses
`wsprintf` and integer arithmetic only.

## Running

On `tools/guest_probe.py`'s standard machine, a Pentium II 350 with an
S3 ViRGE, at the image's 8 bits a pixel:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-gdi-blit/BLT16.EXE='C:\CAL.EXE' --run 'C:\CAL.EXE' \
    --log 'C:\BLT.LOG' --done done --out blt16-pii350-virge-8.txt
```

On another board, a folder with an 86Box machine and Windows 98 SE
(`86box.cfg`, `nvr`, the image), which it copies first:

```sh
RUST_DOS_86BOX=/path/to/86Box ./run_board.py blt16-486-trio64-8 MACHINE BLT16 8
```

The 486 runs were on a 486DX2-66 (Lucky Star LS-486E, 32 MB) with an
S3 Trio64 at 640x480, the board of `fixtures/probe-gdi-upload`'s 486,
with the BIOS's optimal settings (both caches on). Its `bench` ran as
fast as that probe's 486: 10,529 passes in 2 s in the Win32 build,
where `probe-gdi-upload` had 10,312 to 10,516. `fit.py` takes the
`timer` case off the others, fits each kind of copy to a cost a call
and a cost a byte and prints the misses:

```sh
python3 fit.py results/*.txt
```

## Results

`results/`: `blt16-486-trio64-8.txt`, `blt16-486-trio64-16.txt`,
`blt32-486-trio64-8.txt`, `blt16-pii350-virge-8.txt` and
`blt32-pii350-virge-8.txt`.

On the 486 with the Trio64, less the loop's own 18.2 us (40.1 us in
the Win32 build), the driver keeps the bitmaps in memory, and a blit of
one to the window is the CPU's copy over the PCI bus: from a Win16
program 50 us a call and 42.9 ns a byte (23 MB a second), at 8 and at
16 bits a pixel; 2.9 ms for 416x158 at 8 bits and 13.2 ms for 640x480.
One between bitmaps takes 43.3 us and 12.1 ns a byte. The fit misses
the 64x64 blits by 16 to 20 us (7 to 16%): a cost a line of about 0.2
us, which 416x158 against 208x316 shows too, and which rust-dos leaves
out, as it knows only a blit's pixels. A fill of the window and a copy
within it are the card's blitter's: 17.6 and 31 us, whatever the size.
A blit that the clip hides takes 21 us, to the window or to a bitmap.
Each of a Win32 program's calls takes about 6.3 us more.

On the Pentium II with the ViRGE, less the loop's own 5.0 us (7.3 us
in the Win32 build), the driver keeps compatible bitmaps in the card's
memory and its blitter copies them: a blit took 5.4 to 6.9 us from a
Win16 program, whatever its size, and 6.1 to 7.6 us from a Win32 one;
one that the clip hides 2.0 and 2.8 us. A Voodoo3's driver under
Windows 95 copied with the CPU (#680), and rust-dos keeps those costs
for the Pentium II.
