# A Win16 task's file handles on Windows 98

This probe was for #2554 and #2556. It asks Windows 98 which handles a
16-bit task starts with, and what `SetHandleCount` returns and does to
the task's table. It also answers why Where in the U.S.A. Is Carmen
Sandiego fails to open its settings file, `MOHAWK.WIN`, with error 4
before its QuickTime component calls `SetHandleCount`.

`hndprb.c` reads its own PDB (`GetCurrentPDB`): the parent at 16h, the
first 20 bytes of the table at 18h, its size at 32h and its far pointer
at 34h. It counts how many times it can open its own EXE with INT 21h
AH=3Dh before an open fails, and closes them again. Then it calls
`SetHandleCount` with 10, 30, 10 and 300, reads the PDB after each, and
counts the opens again after 30 and after 300. It keeps its results in
memory and writes `HNDPRB.TXT` at the end, when it has no file of its
own open. No test checks the results. `EXPECT.md` says what each result
would mean, and was written before the compile.

`HNDPRB.EXE` was built with Open Watcom. With the compiler's folder in
`WATCOM`, `build.sh` builds it in the current folder. It ran once, in
one boot of Windows 98 SE in rust-dos, started from Start > Run. The
log, `results-win98se.txt`, says Windows 3.95 on DOS 7.10 (GetVersion
070A5F03), as Windows 98 reports to a 16-bit program.

## Results

- **A task starts with handles 0 to 4 in use** (`01 01 01 00 02`) and
  15 free of a table of 20 in its PDB. 15 opens worked, handles 5 to 19,
  and the 16th failed with error 4. The emulator's KERNEL gives a task
  the same. So a program that has 15 files open before it calls
  `SetHandleCount`, as the Carmen game has when it opens `MOHAWK.WIN`,
  gets error 4 on Windows 98 too.
- **`SetHandleCount(10)`** returned 20 and left the table as it was.
- **`SetHandleCount(30)`** returned 30, and the table moved to a block
  of its own with a size of 30. 25 opens worked, handles 5 to 29.
- **`SetHandleCount(10)` after it** returned 30 and left the table of
  30.
- **`SetHandleCount(300)`** returned 255, the table moved again, with a
  size of 255. Only 120 opens worked, handles 5 to 124, before error 4:
  that is the system file table's limit, which the other open files of
  the machine share.

After a move, the first bytes at PDB:18h aren't the table any more and
hold other values. The probe doesn't show what they are.
