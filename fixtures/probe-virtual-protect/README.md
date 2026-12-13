# VirtualProtect's result and the protections Windows 98 SE keeps

This probe was for Devastation, whose start-up calls VirtualProtect
many times (#2696). A comparison of its calls on the built-in Windows
and on Windows 98 SE booted in rust-dos showed Windows 98 SE's
VirtualProtect returning 4 where the built-in returned 1.

`vprot.c` commits three pages with VirtualAlloc and calls
VirtualProtect on them, on its own code and on its image's header
with each protection in turn: PAGE_READWRITE, PAGE_READONLY,
PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_READ, PAGE_NOACCESS,
PAGE_EXECUTE, PAGE_WRITECOPY, PAGE_EXECUTE_WRITECOPY, PAGE_READWRITE
with PAGE_GUARD and with PAGE_NOCACHE, an address that isn't the
program's and a value that isn't a protection. For each it logs what
VirtualProtect returns, what it writes to `*lpflOldProtect` (set to
DEADBEEF before the call) and GetLastError. Between some of them it
logs VirtualQuery's MEMORY_BASIC_INFORMATION. It writes
`C:\VPROT\VPROT.TXT` after each call and shuts Windows down at the end.

Build it with MinGW (WSL's was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows vprot.c -o VPROT.EXE \
    -lkernel32 -luser32
```

## The runs

Windows 98 SE (GetVersion C0000A04) ran the probe twice, from the
`run=` line of its WIN.INI, and both logs are the same:

- `results-win98se-86box.txt`: in 86Box, on `tools/guest_probe.py`'s
  standard machine (an AOpen AX6BC with a Pentium II at 350 MHz),
  started with

  ```sh
  python tools/guest_probe.py --kind windows --image w98se.img \
      --put 'VPROT.EXE=C:\VPROT\VPROT.EXE' --run 'C:\VPROT\VPROT.EXE' \
      --log 'C:\VPROT\VPROT.TXT' --done done \
      --out fixtures/probe-virtual-protect/results-win98se-86box.txt
  ```

- `results-win98se-s3.txt`: installed on a disk image and booted inside
  rust-dos on a Pentium II with 128 MB and an S3 Trio64. The log was
  read from the disk image after the run, with CRLF turned into LF.

## The image's end

`vqend.c` logs VirtualQuery's MEMORY_BASIC_INFORMATION and IsBadReadPtr
for the last page of its own image and for each page after SizeOfImage,
up to the next 64 KB boundary and the page there. It writes
`C:\VQEND\VQEND.TXT` and shuts Windows down. It is built as `vprot.c`
is, with `vqend.c` and `VQEND.EXE` in the command, and ran in 86Box on
the same machine, started as `vprot.c` was with VQEND in place of VPROT:
`results-vqend-win98se-86box.txt`.

## VirtualAlloc's protections

`valloc.c` commits two pages with VirtualAlloc for each of the eight
protections, logs the result, the last error and VirtualQuery's
MEMORY_BASIC_INFORMATION, protects the first page PAGE_READWRITE and
logs the old protection and VirtualQuery again. It then reserves two
pages with each protection, commits the first PAGE_READWRITE, and
queries it. Last, it protects a page PAGE_EXECUTE and queries it. It
writes `C:\VALLOC\VALLOC.TXT`, is built as `vprot.c` is, and ran in
86Box on Windows 98 SE without DirectX, started as `vprot.c` was:
`results-valloc-win98se-86box.txt`.

## Results

- VirtualProtect returns the old protection of the first page, the
  value it writes to `*lpflOldProtect`, where Microsoft's VirtualProtect
  reference (Return value) promises only a nonzero value.
- The pages keep no execute permission: after PAGE_EXECUTE or
  PAGE_EXECUTE_READ the old protection and VirtualQuery's `Protect`
  say PAGE_READONLY (2), after PAGE_EXECUTE_READWRITE PAGE_READWRITE
  (4). PAGE_NOCACHE is dropped. VirtualAlloc does the same with them:
  memory committed with PAGE_EXECUTE or PAGE_EXECUTE_READ gives 2 as its
  `AllocationProtect` and `Protect`, and memory reserved with them 2 as
  its `AllocationProtect`, with PAGE_EXECUTE_READWRITE 4 (valloc). After
  VirtualProtect with PAGE_EXECUTE, VirtualQuery says 2.
- PAGE_WRITECOPY, PAGE_EXECUTE_WRITECOPY and PAGE_GUARD are refused
  with ERROR_INVALID_PARAMETER (87), as are an address outside the
  program's memory and a value that isn't a protection. VirtualAlloc
  refuses PAGE_WRITECOPY and PAGE_EXECUTE_WRITECOPY with 87 too, to
  reserve or to commit (valloc).
- VirtualQuery's run of pages ends where the protection it reports
  changes: after PAGE_EXECUTE_READWRITE on the first of three pages of
  PAGE_READWRITE, the run is the three pages.
- VirtualQuery calls the program's image private memory (MEM_PRIVATE)
  reserved with PAGE_NOACCESS: AllocationProtect is 1 for its pages and
  for the reserved pages after SizeOfImage, up to the next 64 KB. The
  page at that boundary starts another allocation, which the probe
  doesn't identify.
