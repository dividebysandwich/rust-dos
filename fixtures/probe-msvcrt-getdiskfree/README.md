# MSVCRT's _getdiskfree on Windows 98 SE

`gdf.c` is a Win32 program that calls Windows 98's own MSVCRT.DLL
_getdiskfree for the current drive, C:, Q: (which the machine doesn't
have), Z:, 27 and FFFFFFFFh, and logs what it returns, errno, _doserrno
and the four fields of the `_diskfree_t`, next to what
GetDiskFreeSpaceA gives for the same drives. Reader Rabbit Learn to
Read with Phonics 1st and 2nd Grade calls _getdiskfree as it starts,
and stopped on main, where the built-in MSVCRT had no such function.

`build.cmd` builds `gdf.exe` with Visual Studio 2019's x86 tools.
`msvcrt.def` makes an import library of the system's MSVCRT.DLL, so the
program uses Windows 98's own. `tools/guest_probe.py` ran it on Windows
98 SE in 86Box, with `C:\GDF\GDF.EXE` and its log `C:\GDF\GDF.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the change's. On main the program stops
at its first _getdiskfree.

What Windows 98 SE does:

- **It returns 0 and fills the `_diskfree_t`** with what
  GetDiskFreeSpaceA gives: total clusters, free clusters, sectors per
  cluster and bytes per sector. Drive 0 is the current drive, 1 is A:.
- **A drive that isn't there gives 15** (ERROR_INVALID_DRIVE), the
  error GetDiskFreeSpaceA sets for it, and **a number past 26 gives
  87** (ERROR_INVALID_PARAMETER). The `_diskfree_t` stays as it was.
- **errno and _doserrno stay 0** in every case.

The free space itself is the probe machine's disk, so the branch's log
differs from this one in those numbers. It differs for Z: too, which
rust-dos has as a drive of its own and the probe machine doesn't have.
