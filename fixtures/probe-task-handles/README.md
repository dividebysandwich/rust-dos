# A Win16 task's file handles on Windows 98

This probe was for #2554 and #2556. It asks Windows 98 which handles a
16-bit task starts with, and what `SetHandleCount` returns and does to
the task's table. It also asks whether Where in the U.S.A. is Carmen
Sandiego? would have a free handle on Windows 98 for its settings file,
`MOHAWK.WIN`, which it fails to open with error 4 in the emulator before
its QuickTime component calls `SetHandleCount`.

`hndprb.c` reads its own PDB (`GetCurrentPDB`): the parent at 16h, the
first 20 bytes of the table at 18h, its size at 32h and its far pointer
at 34h. It counts how many times it can open its own EXE with INT 21h
AH=3Dh before an open fails, and closes them again. Then it calls
`SetHandleCount` with 10, 30, 10 and 300, reads the PDB after each, and
counts the opens again after 30 and after 300. It keeps its results in
memory and writes `HNDPRB.TXT` at the end, when it has no file of its
own open. No test checks the results. `EXPECT.md` says what each result
would mean, and was written before the compile.

`HNDPRB.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder. It ran once, in one boot of Windows 98 SE in
rust-dos, started from Start > Run. The log, `results-win98se.txt`, says
Windows 3.95 on DOS 7.10 (GetVersion 070A5F03), as Windows 98 reports to
a 16-bit program. The probe writes it with CRLF line ends, and it is
committed with LF.

## Results

- **A task starts with handles 0 to 4 in use** (`01 01 01 00 02`) and
  15 free, with a size of 20 at 32h. 15 opens worked, handles 5 to 19,
  and the 16th failed with error 4. The emulator's KERNEL gives a task
  the same (`dos_files::init_task_psp`). So a program that has 15 files
  of its own open before it calls `SetHandleCount` gets error 4 on
  Windows 98 too. That the Carmen game has 15 open when it opens
  `MOHAWK.WIN` comes from its run in the emulator, not from this probe,
  and holds on Windows 98 only if the game's own calls open the same
  files there.
- **The table's pointer** at 34h was 19B6:0018: a real-mode segment, as
  DOS reads it, and not the selector 27E7 that `GetCurrentPDB` returned.
  So it doesn't match `EXPECT.md`'s "PDB:0018" as written. Its offset
  and the bytes at PDB:18h fit a table in the PDB, with 19B6 the PDB's
  segment, but the probe doesn't log the selector's base, and it reads
  PDB:18h only while none of its own files are open, so it doesn't show
  that. The emulator points a task's table at its PDB's segment, offset
  18h.
- **`SetHandleCount(10)`** returned 20 and left the table as it was.
- **`SetHandleCount(30)`** returned 30. The size at 32h became 30 and
  the pointer 193C:0000. 25 opens worked, handles 5 to 29.
- **`SetHandleCount(10)` after it** returned 30 and left the table of
  30.
- **`SetHandleCount(300)`** returned 255. The size became 255 and the
  pointer 19DA:0000. Only 120 opens worked, handles 5 to 124, before
  error 4. That is a limit outside the task's table, which the probe
  doesn't name: it reads neither FILES= nor the system file table, and
  doesn't count the machine's other open files. The emulator's system
  file table has 127 entries (`disk::FILES`), three of them the devices.

After each move, the first two bytes at PDB:18h changed, to `67 28` and
then to `07 25`, and the other 18 stayed as they were at the start. The
probe doesn't read the moved table, so it doesn't show what those two
bytes are. The parent at 16h was 00DF in every line, and the probe
doesn't show whether that is a selector or a segment. The emulator
writes the segment of the Windows process's PSP there.
