# How long Win16's resource functions take

`res.c` (`RES16.EXE`) times a Win16 program's FindResource,
LoadResource and LockResource on Windows 98 SE. Its resources
(`genres.py`, `res.rc`) are 8-bit bitmaps of 1,320, 4,136, 10,280,
16,424, 33,832 and 66,792 bytes, MOVEABLE and PURE but not
DISCARDABLE, as Konami's NFL Football's are (#4236), and a DISCARDABLE
copy of the 10 KB one (`D10K`).

It first loads each once, the largest first, and logs the time in
whole milliseconds (`first_`). Then, for each resource, it runs each
step for half a second, twice, and logs the calls made and the time a
call took (`ns_per_call`):

- `find`: FindResource;
- `load_free`: FindResource, LoadResource and FreeResource;
- `load_lock_free`: those with LockResource and GlobalUnlock, as a game
  that loads a picture a frame does;
- `timer`: the loop with no call, its `timeGetTime` and count, whose
  time is in each step's.

`find` calls SizeofResource too, as the steps after it use the size.

`bench` is the game-like loop of `fixtures/probe-gdi-upload/cal.c`,
without its float multiply, for the CPU's speed. The results drive the
costs in `src/win16/resource.rs` (#4369).

## Building and running

```sh
WATCOM=/path/to/openwatcom sh build.sh
```

`build.sh` makes the bitmaps, builds `RES16.EXE` and binds them to it,
and builds `DEPTH8.EXE` from `fixtures/probe-gdi-upload/depth.c`.
Win16 programs built with Open Watcom 2.0's beta of October 2026 that
use floating point or `sprintf` didn't start on Windows 98 SE, so
`res.c` uses `wsprintf` and integer arithmetic only.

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
BIOS's optimal settings (both caches on); its `bench` ran 1,566 passes
in 2 s.

`fit.py` splits the steps into the calls' costs, less the loop's own
time, and fits a read to a fixed cost and a cost a byte. Given each
CPU's rate (#4248's), it gives them in instructions too:

```sh
python3 fit.py results/res16-486-trio64-8.txt 13569 \
    results/res16-pii350-virge-8.txt 102494
```

## Results

`results/res16-486-trio64-8.txt` and `results/res16-pii350-virge-8.txt`.
Each call's time, less the loop's (16.8 us on the 486, 4.9 us on the
Pentium II):

| | 486DX2-66 | Pentium II 350 |
|---|---|---|
| FindResource (and SizeofResource) | 74 us | 6.3 us |
| LoadResource and FreeResource, 1,320 bytes | 487 us | 54 us |
| the same, 10,280 bytes | 1.02 ms | 126 us |
| the same, 66,792 bytes | 4.39 ms | 582 us |
| fitted: fixed, a byte | 428 us, 58.5 ns | 45.6 us, 7.9 ns |
| LoadResource and FreeResource, discardable, in memory | 39 us | 3 us |
| LockResource and GlobalUnlock | 6 us | 0.6 us |
| first load of the discardable one, whole ms | 15 ms | 9 ms |

FindResource takes longer the further down the table its resource is
(64 to 83 us on the 486). A non-discardable resource's FreeResource
frees its block, so each LoadResource reads it from the module's file
again, from Windows' disk cache: the straight-line fit misses the 4 KB
read by 13% on both CPUs (about 100 us on the 486) and the others by
up to 5%. A discardable one stays in memory after its FreeResource.
The first loads of the non-discardable resources took little longer
than the later ones, as the file was in the cache from the program's
start; the discardable one's first load came from the disk, which
rust-dos doesn't time (#4700).

In instructions of each CPU (its time by #4248's rates, 13,569 and
102,494 a ms), a byte of a read costs the two CPUs about the same, and
the Pentium II takes fewer for the rest: FindResource 1,003 and 648, a
read 5,810 and 4,677 and 0.79 and 0.81 a byte, a load in memory 534
and 309, a lock 87 and 64.
