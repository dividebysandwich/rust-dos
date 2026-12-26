# Directory functions with a bad buffer on Windows 98 SE

This probe was for #3026, Star Wars: Yoda Stories, which ships WaveMix
(`WAVMIX32.DLL`). As the DLL loads, WaveMix calls GetCurrentDirectoryA
with its two arguments swapped: a size of 0x10006DC0 and a buffer at
address 0x104. The probe asks Windows 98 SE's KERNEL32 what
GetCurrentDirectoryA, GetWindowsDirectoryA and GetSystemDirectoryA do
with a buffer the program can't write to, and what the program's own
reads and writes in the first page give.

`dirprb.c` runs each case in a process of its own (`DIRPRB.EXE n`),
with its own exception handler registered around the call, and logs a
line for it to `DIRPRB.TXT` next to the program: the return value, the
last error, which it sets to 1234h (4660) before each call, and the
code of the exception the call raised (0 for none). A case whose
process the handler doesn't save, because it ends at an exception
Windows doesn't pass to it, gets "no answer" after 10 seconds.

`build.cmd` builds `DIRPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`, from
`C:\YODAPRB`. Its log is `results-win98se-86box.txt`, with CRLF turned
into LF. The program that ran returned the byte each read found; the
log's read lines have 0 in its place, which the committed source gives,
so that nothing of the system's memory is kept.

An earlier version had one more case, GetCurrentDirectoryA(MAX_PATH,
C0001000h), a buffer in the system's memory. It stopped Windows 98:
the clock stopped and nothing ran after it. That case is left out.

## Results

- **A buffer the program can't write to** (0x104) makes all three
  functions return 0 with ERROR_INVALID_PARAMETER (87). No exception
  reaches the program, and nothing is written. That is WaveMix's call.
- **A NULL buffer** gives the same for GetWindowsDirectoryA and
  GetSystemDirectoryA. GetCurrentDirectoryA with a NULL buffer and a
  size the path fits in faults in a way the program's handler doesn't
  get: Windows ends the program.
- **GetCurrentDirectoryA(0, NULL)** returns the size the path needs,
  11 for `C:\YODAPRB` and its NUL, and sets ERROR_BUFFER_OVERFLOW
  (111).
- **The first page** is there for the program to read, but not to
  write: the reads at 0 and 104h raise no exception, and the write at
  104h raises an access violation (C0000005h).

The built-in Windows has the first page for the system only, so the
program's reads there raise an access violation too (#3038), and its
GetCurrentDirectoryA with a buffer too small leaves the last error
(#3039).
