# How much memory Windows 98 SE lets a program commit

These probes are for #1065. Midtown Madness (1999) starts with 32 MB on
rust-dos's main at 407b0836c and says it has too little virtual memory
with 16 or 24 MB. The page file there was twice the RAM.

## The programs

`memstat.c` writes to `C:\PRB\PRB.TXT` what GlobalMemoryStatus reports
and what is free on C:, then commits blocks of 4 MB with VirtualAlloc
until one fails, touches 24 MB of them and frees them all, with a report
after each step.

`grow.c` commits 64 MB in steps and touches it in steps, frees it, and
then commits all there is. Each report adds what GetDiskFreeSpaceEx gives,
the length of `WIN386.SWP`, Find Swap File (VWIN32, INT 21h AX=440Dh
CX=086Eh), and Win32's GlobalCompact(0), GlobalCompact(-1) and
LocalCompact(0). With a number in `C:\PRB\ARG.TXT` it first makes a file
that leaves that many MB free on C:.

They were built with Open Watcom C 2.0:

    wcl386 -bt=nt -l=nt memstat.c
    wcl386 -bt=nt -l=nt grow.c

## Where they ran

Windows 98 SE (English) in 86Box 6.0, on the standard machine of
`tools/guest_probe.py`, with Windows managing its own virtual memory:
`grow.c` found no paging line in SYSTEM.INI's `[386Enh]`. The disk is
2 GB, with 1816384 KB free.

- `results-win98se-86box-<MB>mb.txt`: `memstat.c` with 16, 32, 64 and
  128 MB (`--set Machine.mem_size=16384` and so on).
- `grow-win98se-86box-<MB>mb.txt`: `grow.c` with 16, 64 and 128 MB, and
  the same with about 1 GB and 300 MB left free (`-1gb-free`,
  `-300mb-free`).
- `results-rust-dos-main-<MB>mb.txt`: `memstat.c` on main at 407b0836c.
- `results-rust-dos-branch-<MB>mb.txt` and
  `grow-rust-dos-branch-<MB>mb.txt`: both on the built-in Windows with
  this change.

      rust-dos-lock shared --name pagefile-86box-16MB -- \
          python tools/guest_probe.py --kind windows --image w98se.img \
          --set Machine.mem_size=16384 \
          --put 'GROW.EXE=C:\PRB\GROW.EXE' \
          --run 'C:\PRB\GROW.EXE' --log 'C:\PRB\PRB.TXT' --done done

## What they found

With 1.7 GB free on the disk:

| RAM | Page file, 98 SE | Committed, 98 SE | Committed, main | Committed, this change |
|---|---|---|---|---|
| 16 MB | 1845056 KB | 1780 MB | 44 MB | 1036 MB |
| 32 MB | 1845056 KB | 1792 MB | 92 MB | 1052 MB |
| 64 MB | 1845056 KB | 1824 MB | 188 MB | 1084 MB |
| 128 MB | 1845056 KB | 1880 MB | 380 MB | 1148 MB |

- **The page file's total** is the disk's free space and the file's own
  size together, whatever the RAM is. With about 1 GB left free it is
  1078016 KB and a program commits 1075 MB. With 300 MB left free it is
  336640 KB, and 316 MB with 16 MB of RAM.
- **What is left of it** falls as memory is committed. Touching that
  memory lowers the free physical memory and leaves it nearly as it was.
- **The memory load** rises with committed memory, by its share of twice
  the RAM, up to 100, and not with touching it.
- **The file** starts at 28 MB with 16, 64 and 128 MB of RAM, and grows
  in multiples of 4 MB to hold what is committed. Find Swap File gives
  its length. It keeps its size when the memory is freed.
- **Win32's GlobalCompact and LocalCompact** give 0 every time.

## What the built-in Windows does

It follows all of these, with these differences:

- Its page file is always 1 GB, about what Windows has with 1 GB free.
  It isn't a file on C:, so C:'s free space doesn't limit it, or fall as
  it fills. The pages written to it take the emulator's own memory and
  are part of save states.
- It uses less memory itself: the load starts at 1 with 64 MB, where
  Windows' starts at 24.
- The size that Find Swap File gives falls when memory is freed.
- With everything committed, less physical memory is left, since main and
  this change give a commit past the page file its physical pages at once.
- It reports all of the RAM, 16384 KB of 16 MB, where Windows reports
  15836 KB.

No probe ran on a disk with more than 2 GB free.
