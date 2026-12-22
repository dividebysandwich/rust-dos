# How much memory Windows 98 SE lets a program commit

This probe is for #1065. Midtown Madness (1999) adds dwAvailPhys and
dwAvailPageFile, as GlobalMemoryStatus gives them, and ends when they
come to less than 80 MB. The built-in Windows had a page file of twice
the RAM, so the game didn't start with 16 or 24 MB.

## The program

`memstat.c` writes to `C:\PRB\PRB.TXT` what GlobalMemoryStatus reports
and what is free on C:, then commits blocks of 4 MB with VirtualAlloc
until one fails, touches 24 MB of them and frees them all, with a report
after each step. It was built with Open Watcom C 2.0:

    wcl386 -bt=nt -l=nt memstat.c

## Where it ran

Windows 98 SE (English) in 86Box 6.0, on the standard machine of
`tools/guest_probe.py`, with 16, 32, 64 and 128 MB
(`--set Machine.mem_size=16384` and so on):
`results-win98se-86box-<MB>mb.txt`. The script ran it on rust-dos's main
at 407b0836c too: `results-rust-dos-main-<MB>mb.txt`.

    rust-dos-lock shared --name pagefile-86box-16MB -- \
        python tools/guest_probe.py --kind windows --image w98se.img \
        --set Machine.mem_size=16384 \
        --put 'MEMSTAT.EXE=C:\PRB\MEMSTAT.EXE' \
        --run 'C:\PRB\MEMSTAT.EXE' --log 'C:\PRB\PRB.TXT' --done done

## What it found

| RAM | Page file, total | Committed, 98 SE | Committed, main |
|---|---|---|---|
| 16 MB | 1845056 KB | 1780 MB | 44 MB |
| 32 MB | 1845056 KB | 1792 MB | 92 MB |
| 64 MB | 1845056 KB | 1824 MB | 188 MB |
| 128 MB | 1845056 KB | 1880 MB | 380 MB |

The disk had 1816384 KB free at the start. Windows 98 SE's page file is
as large whatever the RAM is, a little more than the free space of the
disk, and the program could commit nearly all of it. With everything
committed, about 1 MB was left free on the disk.

The built-in Windows gives its page file 1 GB, what Windows would have
with about that much free on its disk. It is less than the 2 GB its C:
reports as free, because the pages written to it take the emulator's own
memory and are part of save states.
