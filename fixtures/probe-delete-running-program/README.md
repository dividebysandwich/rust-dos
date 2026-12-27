# Deleting the file of a running program on Windows 98 SE

`lockp.c` is a Win32 program that copies itself to `CHILDA.EXE` and
`CHILDB.EXE` and starts both, which wait. It then opens, renames and
deletes `CHILDA.EXE`, and deletes its own file, through KERNEL32, and
runs `dosdel.asm` (`DOSDEL.COM`), which does the same to `CHILDB.EXE`
through int 21h: 41h and 7141h delete, 56h and 7156h rename, 3Dh opens
with four modes, 6C00h opens to read and write, and 3Ch creates over
it. DOSDEL.COM has an int 24h handler that answers Fail and notes that
it was called. Once both children have ended, LOCKP.EXE deletes their
files again.

Smart Steps 2nd Grade's InstallShield 3 setup needs what this shows: its
helper `_ISDEL.EXE` deletes the engine's file (`_INS0432._MP`) while
the engine runs, and the engine later starts itself again from that
file to install QuickTime.

`build.cmd` builds both with Visual Studio 2019's x86 tools and fasm.
`tools/guest_probe.py` ran them on Windows 98 SE in 86Box, from
`C:\LOCK`, with the log `C:\LOCK\LOCK.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log, and
`results-rust-dos-main.txt` the log of main (83c8abc2c).

What Windows 98 SE does while a process runs from the file:

- **Delete and rename fail with access denied (5)**: DeleteFileA,
  MoveFileA, and int 21h 41h, 7141h, 56h and 7156h. The file stays.
- **An open for writing fails**: CreateFileA with GENERIC_WRITE gives
  ERROR_SHARING_VIOLATION (32), int 21h 3D42h and 6C00h (read and write,
  deny none) give 05h.
- **In compatibility mode DOS asks int 24h first**: 3D01h and 3Ch call
  the critical error handler, and with Fail the call returns 05h.
- **An open to read works**, through KERNEL32 and int 21h (3D00h,
  3D40h).
- **Once the process has ended**, the delete works.

On main every delete and rename succeeds, and the later calls find no
file.
