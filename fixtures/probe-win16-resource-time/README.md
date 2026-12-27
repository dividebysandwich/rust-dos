# How long Win16's resource functions take

`res.c` (`RES16.EXE`) times a Win16 program's FindResource,
SizeofResource, LoadResource and LockResource on Windows 98 SE. Its
resources (`genres.py`, `res.rc`):

- `R65K` to `R1K`: 8-bit bitmaps of 66,792, 33,832, 16,424, 10,280,
  4,136 and 1,320 bytes, MOVEABLE and PURE but not DISCARDABLE, as
  Konami's NFL Football's are (#4236);
- `P10K`: the 10 KB one, PRELOAD; `N10L`: plain; `D10F` and `D10K`:
  DISCARDABLE;
- `C200` to `C8300`: RCDATA of 200, 1,000, 4,000, 4,200, 8,100 and
  8,300 bytes, around 4 and 8 KB;
- RCDATA's table: 60 entries numbered 100 to 159 and 60 named `T00`
  to `T59`, of 16 bytes each.

The linker put the bitmaps in the file and in the resource table in
this order, with the two DISCARDABLE ones last (after the RCDATA in the
file), whatever their order in `res.rc`; the `offset_` lines show it.

It first logs where each resource is in the file (`offset_`, from
AccessResource) and the time of its first load and lock, in whole
milliseconds (`first_`). Then it runs each step for half a second,
twice, and logs the calls made and the time a call took
(`ns_per_call`):

- `timer`: the loop with no call, its `timeGetTime` and count, whose
  time is in each step's and which `fit.py` takes off;
- for each resource, `find`: FindResource and SizeofResource;
  `find_only`: FindResource; `load_free`: those with LoadResource and
  FreeResource; `load_lock_free`: and LockResource and GlobalUnlock,
  as a game that loads a picture a frame does;
- `load_held`: LoadResource and FreeResource of `R10K` while the
  program holds a handle to it;
- `discarded`: a load and lock of `D10K`, then GlobalDiscard and
  FreeResource;
- `cycle`: loads of the six `R` bitmaps in turn, as an animation does;
- `lookup`: FindResource of the table's first, middle and last
  numbered and named entries, and of a number and a name it doesn't
  have;
- `load_bitmap`: LoadBitmap of `R10K` and DeleteObject.

`bench` is the game-like loop of `fixtures/probe-gdi-upload/cal.c`,
without its float multiply, for the CPU's speed. The results drive the
costs in `src/win16/resource.rs` (#4369).

## Building and running

```sh
WATCOM=/path/to/openwatcom sh build.sh
```

`build.sh` makes the resources' files, builds `RES16.EXE` and binds
them to it, and builds `DEPTH8.EXE` from
`fixtures/probe-gdi-upload/depth.c`. Win16 programs built with Open
Watcom 2.0's beta of October 2026 that use floating point didn't start
on Windows 98 SE or on Windows for Workgroups 3.11, so `res.c` uses
integer arithmetic only.

On `tools/guest_probe.py`'s standard machine, a Pentium II 350:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win16-resource-time/RES16.EXE='C:\CAL.EXE' \
    --run 'C:\CAL.EXE' --log 'C:\RES.LOG' --done done \
    --out res16-pii350-virge-8.txt
```

On another board, a folder with an 86Box machine and Windows 98 SE
(`86box.cfg`, `nvr`, the image), which it copies first:

```sh
RUST_DOS_86BOX=/path/to/86Box ./run_board.py res16-486-trio64-8 MACHINE RES16 8
```

The 486 run was on a 486DX2-66 (Lucky Star LS-486E, 32 MB) with an S3
Trio64, the board of `fixtures/probe-gdi-upload`'s 486, with the
BIOS's optimal settings (both caches on); its `bench` ran 1,551 and
1,565 passes in 2 s.

`fit.py` splits the steps into the calls' costs, less the loop's own
time, fits them as `src/win16/resource.rs` charges them and prints the
misses. Given each CPU's rate (#4248's), it gives them in instructions
too:

```sh
python3 fit.py results/res16-486-trio64-8.txt 13569 \
    results/res16-pii350-virge-8.txt 102494
```

## Results

`results/res16-486-trio64-8.txt` and `results/res16-pii350-virge-8.txt`.
Each call's time, less the loop's (17.0 us on the 486, 4.9 us on the
Pentium II):

| | 486DX2-66 | Pentium II 350 |
|---|---|---|
| FindResource by number: fixed, an entry before it | 26.2 us, 0.28 us | 2.5 us, 0.03 us |
| FindResource by name: fixed, a named entry before it | 48.6 us, 3.7 us | 4.2 us, 0.26 us |
| SizeofResource | 17.0 us | 1.4 us |
| LoadResource and FreeResource, read: fixed, a byte | 468 us, 57.9 ns | 48.8 us, 7.9 ns |
| the same, 10 KB / 67 KB | 1.06 ms / 4.40 ms | 129 us / 581 us |
| LoadResource and FreeResource, discardable, in memory | 40.7 us | 3.2 us |
| the same, of a resource whose handle is held | 31.0 us | 2.4 us |
| LockResource and GlobalUnlock | 9.8 us | 1.1 us |
| a discarded one's load and lock | 1.20 ms | 141 us |
| LoadBitmap of 10 KB and DeleteObject | 3.14 ms | 303 us |

A non-discardable resource's FreeResource frees its block, so each
LoadResource reads it from the module's file again, from Windows' disk
cache. The straight line misses the sizes from 200 bytes to 65 KB by
up to 11% on the 486 and 9% on the Pentium II, with no step at 4 KB: 4,000 and 4,200 bytes
took 743 and 774 us on the 486, 8,100 and 8,300 bytes 1,028 and 989.
A discardable one stays in memory after its FreeResource; after
GlobalDiscard its next lock reads it again, in a read's time.

FindResource scans its type's entries: by number about 0.28 us each on
the 486, the 126th (a number the table doesn't have) 61 us; by name
3.7 us for each named entry it passes, where these have the length and
first letter of the name it looks for (`T00` to `T59`). The model, a
fixed cost, one for each named entry and the number's cost for each
numbered entry, misses the named lookups past the 60 numbered entries
by 12 to 31% (the table's first named one, `T00`, 127 us against 87; a
name it doesn't have, 268 us against 308), and charges the bitmaps'
lookups, whose names differ more, 11 to 14% more than they took (the
last, `D10K`, 81.7 us against 72.9). All three lookups by number had
six named entries before them, so the fixed cost of one with none
rests on a named entry costing a number's lookup what a numbered one
does (#4716). SizeofResource takes 17 us on its own.

Loading the six bitmaps in turn took 1.87 ms a load on the 486, 2.8%
more than the same loads one resource at a time on average (1.82 ms);
on the Pentium II 234 us against 229.

The first loads, in whole milliseconds, show what the steps don't: the
non-discardable resources' first loads took about a read's time (4 ms
for 67 KB on the 486), as the file was in the cache from the program's
start; `P10K`, PRELOAD, 0 ms,
as Windows loaded it with the module; and the discardable ones 19 ms
(`D10F`, the program's first) and 5 ms (`D10K`), 9 and 1 ms on the
Pentium II. rust-dos's Windows 98 costs charge neither of these first
loads as they took (#4716, #4737); `Win31ResourceCosts` charges
`P10K`'s as a load of a resource in memory (#4700).

In instructions of each CPU (#4248's rates, 13,569 and 102,494 a ms),
a byte of a read costs the two about the same (0.79 and 0.81), and the
Pentium II fewer for the rest.

## Windows for Workgroups 3.11

`results/res16-486-trio64-8-wfw311.txt` is `RES16.EXE` on the same
486DX2-66 board with English Windows for Workgroups 3.11 on MS-DOS 6.22,
S3's Windows 3.1 driver for the Trio64 at 8 bits a pixel, the same disk
model (86Box's `1997_5400rpm`) and the cache that WfW's Setup leaves:
SMARTDrive 5.0 from AUTOEXEC.BAT and 32-bit file access (VCACHE) on,
32-bit disk access off. `run_board.py` with the depth 0 starts the probe
itself, as Windows 3.1 has no ChangeDisplaySettings:

```sh
RUST_DOS_86BOX=/path/to/86Box ./run_board.py res16-486-trio64-8-wfw311 MACHINE RES16 0
```

`results/res16-486-trio64-8-wfw311-no32bfa.txt` is the same with the
`ifsmgr.386`, `vcache.386` and `vshare.386` lines of SYSTEM.INI
commented out, so that Windows reads files through DOS and SMARTDrive
alone, as Windows 3.1 without the workgroup edition does. It gave the
same times within 5%, but for LockResource with GlobalUnlock (7.9
against 3.5 us).

Its `bench` ran 1,581 to 1,606 passes in 2 s, where Windows 98 SE's ran
1,551 and 1,565. Each call's time, less the loop's (13.7 us on WfW,
17.0 us on Windows 98 SE):

| | Windows 98 SE | WfW 3.11 |
|---|---|---|
| FindResource by number: fixed, an entry before it | 26.2 us, 0.28 us | 11.4 us, 0.28 us |
| FindResource by name: fixed, a named entry before it | 48.6 us, 3.7 us | 21.4 us, 3.7 us |
| SizeofResource | 17.0 us | 4.0 us |
| LoadResource and FreeResource, read, 200 to 4,200 bytes | 437 to 775 us | 279 to 538 us |
| the same, 8,100 bytes to 67 KB | 0.99 to 4.40 ms | 7.61 to 11.51 ms |
| the same, 10 KB / 67 KB | 1.06 ms / 4.40 ms | 7.84 ms / 11.51 ms |
| LoadResource and FreeResource, discardable, in memory | 40.7 us | 18.8 us |
| the same, of a resource whose handle is held | 31.0 us | 12.8 us |
| LockResource and GlobalUnlock | 9.8 us | 3.5 us |
| a discarded one's load and lock | 1.20 ms | 0.80 ms |
| loads of the six bitmaps in turn, a load | 1.87 ms | 5.13 ms |
| LoadBitmap of 10 KB and DeleteObject | 3.14 ms | 19.06 ms |

WfW's KERNEL takes less than half of Windows 98's fixed time for each
call, while each entry that FindResource passes costs the same, so a
lookup past the 60 numbered entries took about 90% of Windows 98's time
(`T59`, 315 us against 344). The reads cost more: a non-discardable
resource of 8,100 bytes or more took 7.14 ms and 65.0 ns a byte to load
again after FreeResource (the line misses each size by 1% or less), where
Windows 98 SE took 0.47 ms and 57.9 ns a byte, 7.4 times as long for a 10
KB one and 2.6 times for 67 KB. One of 4,200 bytes or less took 0.28 to
0.54 ms, less than on Windows 98. The step lies between 4,200 and 8,100
bytes. A discardable 10 KB one that GlobalDiscard dropped loaded again in
0.80 ms, so the step isn't the size of the read alone ("The 7 ms step,
and the Pentium II" below). LoadBitmap adds GDI's conversion of
the bitmap with its 256 colours (`fixtures/probe-gdi-upload`, WfW 3.11).

The first loads (`first_`), in whole milliseconds, were the same as
the later loads: 8 to 12 ms for the non-discardable resources of 8 KB
or more, 0 to 1 ms for the smaller ones, 0 for `P10K` (PRELOAD), and
16 and 3 ms for `D10F` (the program's first) and `D10K` (7 and 3 ms
without 32-bit file access). On Windows 98 SE the first loads of the
non-discardable resources took 1 to 4 ms, as its cache held the file
from the program's start, and the discardable ones 19 and 5 ms.

### The 7 ms step, and the Pentium II

`fit.py --split 8100` fits the reads below 8,100 bytes and from it as
two lines, as `src/win16/resource.rs` charges them:

```sh
python fit.py --split 8100 results/res16-486-trio64-8-wfw311.txt 13569 \
    results/res16-pii350-trio64-8-wfw311.txt 102494
```

On the 486 a read of up to 4,200 bytes took 356 us and 33.5 ns a byte
(the line misses the six sizes by up to 30%), one of 8,100 bytes or
more 7.14 ms and 65.0 ns a byte (by 1% or less).
`res16-486-trio64-8-wfw311-again.txt` is a second run, which gave the
same times.

`STEP16.EXE` (`step.c`, with `step.rc`'s resources: blobs of 5,000 to
7,500 bytes, discardable copies of each, and `L10K`, the RLE8 picture
of `fixtures/probe-gdi-upload`'s `LOAD16.EXE`) looks for what decides
the step. It allocates a 16 KB block as it starts and keeps it. With
that block, no load took the step: blobs of 4,200 to 7,500 bytes took
0.51 to 0.89 ms, `C8100` 0.57 ms, `R10K` 0.69 ms and `L10K` 0.67 ms, as
in `LOAD16.EXE`'s 0.81 ms; discarded ones 0.84 to 1.03 ms. Its `grow_`
steps allocate and free a block of each size with GlobalAlloc and
GlobalFree: 0.38 to 0.47 ms from 8 KB to 96 KB, 7.07 to 7.16 ms from
128 KB up (`step16-486-trio64-8-wfw311.txt`). `RESP16.EXE` (`res.c`
with `-dPARTS`) is `RES16.EXE` with the parts of a load timed at its
end: there `C8100` and `R10K` loaded in 0.61 and 0.68 ms, where its own
loop had taken the 7 ms step (`resp16-486-trio64-8-wfw311.txt`); but
`RESP16.EXE` allocates a 16 KB block after its loop, before its parts,
which then ran without the step, so they don't say where the 7 ms go.
`STEP16.EXE` is another module with a block held from the start, so
these runs don't tell which difference removed the step: the block, the
module or its file's layout. What decides it is open (#4731). `Win31ResourceCosts` charges the step from 8,100 bytes, the
smallest size RES16's loop took it at; nothing between 4,200 and 8,100
bytes was timed in that loop's state.

`res16-pii350-trio64-8-wfw311.txt` and `step16-pii350-trio64-8-wfw311.txt`
are the same programs on a Pentium II 350 with the board, memory and
card of the Windows 98 SE results and the same WfW. Its step is CPU
work: 0.60 ms for 128 KB with `grow_`, and a read of 8,100 bytes or more
604 us and 9.7 ns a byte, where one of up to 4,200 bytes took 40.5 us
and 4.3 ns a byte. FindResource took 1.11 us and 0.03 us an entry by
number, 1.83 us and 0.30 us a named entry by name; SizeofResource 0.31
us, a load in memory 1.56 us, of a held one 1.13 us, LockResource 0.54
us.
