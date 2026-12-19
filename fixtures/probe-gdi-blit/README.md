# How long GDI's blits take

`blt.c` times GDI's BitBlt, StretchBlt and PatBlt on Windows 98 SE, as
a Win16 program (`BLT16.EXE`) and a Win32 one (`BLT32.EXE`). Each case
runs the same call for half a second, twice, and logs the calls made,
the time a call took (`ns_per_call`), what the last call returned
(`returned`) and the destination's pixel at (0, 0) after it (`pixel`):

- `timer`, first: the loop with no call, its `timeGetTime` and count,
  whose time is in every other case's and which `fit.py` takes off;
- `window`: BitBlt SRCCOPY from a bitmap of the display's format in a
  memory DC to a window, at 1x1, 64x64, 416x158 (a helmet frame of
  Konami's NFL Football, #4236), 208x316 and 640x480;
- `memory`: from one such bitmap to another, at the same sizes;
- `from_window`: from the window to a bitmap, at 1x1, 64x64, 416x158
  and 640x480;
- `within`: from the window to itself, at 1x1, 64x64 and 416x158;
- `invert`: SRCINVERT from a bitmap to the window, which reads the
  window too, at 64x64 and 416x158;
- `mono`: SRCCOPY from a monochrome bitmap to the window, at 64x64 and
  416x158;
- `stretch`: StretchBlt to the window at 416x158, from 416x158 and
  from 208x79 (`_from_`);
- `hidden` and `hidden_memory`: a 64x64 blit at (2000, 2000), which the
  window's and the bitmap's clip hide all of; `hidden_pattern`, a
  PatBlt there; `empty`, a BitBlt of 0x0;
- `pattern` and `pattern_memory`: PatBlt (PATCOPY, a gray stock brush)
  of the window, at 1x1, 416x158 and 640x480, and of a bitmap, at 1x1
  and 416x158;
- `window` at 1x1 again, a check that the machine's state didn't drift.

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

`build.sh` also builds `DEPTH8.EXE`, `DEPTH16.EXE` and `DEPTH32.EXE`
from `fixtures/probe-gdi-upload/depth.c`, which set the desktop's depth
and start the probe. Win16 programs built with Open Watcom 2.0's beta
of October 2026 that use floating point or `sprintf` import `WIN87EM`
or `KEYBOARD`, and Windows 98 SE refused to start them ("Access to the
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
`timer` case off the others, fits each kind of copy to a cost a call,
a cost a byte and a cost a line, prints the misses, and flags a call
that returned 0:

```sh
python3 fit.py results/*.txt
```

## Results

`results/`: BLT16 and BLT32 on the 486 at 8, 16 and 32 bits a pixel
(`blt16-486-trio64-8.txt` and so on), and on the Pentium II at 8
(`blt16-pii350-virge-8.txt`, `blt32-pii350-virge-8.txt`). The last
call of each case's runs returned TRUE (`returned=`; the probe keeps
only the last), and the pixels show the fills' gray and the monochrome
bitmap's black where they drew.

On the 486 with the Trio64, less the loop's own 18.2 us (40.1 us in
the Win32 build), the driver keeps the bitmaps in memory, and a blit
from one to the window is the CPU's copy over the PCI bus. From a
Win16 program at 8 bits a pixel:

| Case | Call | A byte | A line |
|---|---|---|---|
| to the window | 49.8 us | 42.6 ns | 0.25 us |
| between bitmaps | 43.3 us | 11.5 ns | 0.32 us |
| from the window to a bitmap | 49.2 us | 321 ns | 0.23 us |
| SRCINVERT to the window | 84.5 us | 416 ns | |
| from a monochrome bitmap (the card's) | 60.6 us | 34.7 ns a pixel | |
| PatBlt of a bitmap | 28.6 us | 16 ns | |

The costs a byte are about the same at 16 and 32 bits a pixel; a line's
are 0.3 to 0.9 us there. The emulator uses the 8-bit costs at every
depth, apart from the stretch's, which miss some of the deeper cases by up to 13% (#4712). Each
depth's fits of the cases `fit.py` fits miss each size by 1% or less;
SRCINVERT, the monochrome copy, a PatBlt of a bitmap and the stretch
were run at too few sizes to test their lines' shape (#4712). The
monochrome copy's cost a pixel is 39.8 ns from the Win16 program at 16
and 32 bits and 34.4 ns from the Win32 one. Its pixels reached the
screen faster than the CPU's copy writes them: the card's engine
expands the bitmap, and 86Box doesn't time it (below). StretchBlt at
1:1 takes as long as BitBlt; to twice the size it took 27 ns a byte
more at 8 bits, 32 at 16 and none at 32.

A PatBlt of the window took 17.6 us and a copy within it 31 us, at
every size: 86Box doesn't time the S3 engine by the size of its work
(as `fixtures/probe-ddraw-blt-time` found for its Voodoo3), so these
are the calls' own time and the card's work isn't in them (#4712).

A blit that the clip hides takes 20.9 us, to the window or to a
bitmap, a PatBlt that it hides 9.2 us, and an empty BitBlt 10.3 us.
A Win32 program's calls took about 6.4 us more in most cases: 6.5 to
7.1 us at 16 bits, 3.7 to 4.3 us for the PatBlts at 32 bits. The
monochrome copy's differ more: 1.4 and 23 us more at 8 bits, and at
416x158 at 16 and 32 bits about 300 us less. The emulator adds 6.4 us
to each.

The costs a byte across the bus are 86Box's model of the Trio64 on
PCI, which no real card has been checked against (#4712).

On the Pentium II with the ViRGE, less the loop's own 5.0 us (7.3 us
in the Win32 build), the driver keeps compatible bitmaps in the card's
memory and its engine copies and fills them: these blits took 5.4 to
6.9 us from a Win16 program at every size, as 86Box doesn't time that
engine by the work's size either; one that the clip hides 2.0 us. A
copy from a monochrome bitmap took 1.3 ms for 416x158, and StretchBlt
to twice the size 29 ms. A Voodoo3's driver under Windows 95 copied
with the CPU (#680), and rust-dos keeps those costs for the Pentium II.
