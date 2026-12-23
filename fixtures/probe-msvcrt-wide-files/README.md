# MSVCRT's wide and 64-bit file calls on Windows 98 SE

`wfile.c` calls Windows 98's own MSVCRT.DLL and logs what each call
returns, errno, _doserrno and GetLastError, for a set of paths, drives,
buffer sizes and variables:

- `_stat`, `_wstat`, `_stati64`, `_wstati64`, `_fstat` and `_fstati64`,
  with the bytes of the structure, which starts as CCh;
- `_access` and `_waccess`, `rename` and `_wrename`;
- `_fullpath` and `_wfullpath`, `_getdcwd` and `_wgetdcwd`;
- `getenv` and `_wgetenv`, with `_putenv` and `_wputenv`.

The Java runtime in the installer of My Amazing Human Body imports the
`_stati64` family and the wide calls.

`wmove.c` moves files and folders between drives with MoveFileA and
`rename`, one of them from a CD, and reads a variable back through
KERNEL32, `getenv` and `_wgetenv` after `_putenv` and `_wputenv`.

OpenWatcom's `wcl386 -bt=nt -l=nt` builds each. `tools/guest_probe.py`
ran them as `C:\WFILE.EXE` and `C:\WMOVE.EXE`, with their logs beside
them, on Windows 98 SE in 86Box, whose time zone is Pacific, the second
with a CD that holds one file (`--cd`). `results-win98se-86box.txt` and
`results-wmove-win98se-86box.txt` are the logs.

What Windows 98 SE does:

- **The wide calls that name a file always fail.** They call KERNEL32's
  wide functions, which are stubs there that set
  ERROR_CALL_NOT_IMPLEMENTED (120). `_wstat` and `_wstati64` make that
  ENOENT, `_waccess`, `_wrename` and `_wfullpath` EINVAL. `_wfullpath`
  with a buffer of 0 characters says ERANGE, and with an empty path it
  leaves errno alone, as `_wgetdcwd` does for a drive that is there.
- **Some names are refused before KERNEL32 is asked**, in both widths, and
  leave the last error as it was: "C:" and wildcards in the `_stat`
  calls. A drive's number past 26 in `_getdcwd` and `_wgetdcwd` leaves 161.
- **The environment works in both widths.** `_wgetenv` has what `_putenv`
  set and `getenv` what `_wputenv` set, and a name matches in any case.
  `_putenv` sets the variable for the process too (GetEnvironmentVariableA),
  `_wputenv` doesn't and leaves 120. A character that the code page lacks
  stays in `_wgetenv`'s text and is "?" in `getenv`'s.
- **`struct _stati64` has 48 bytes**: the size is 64 bits at 24, and the
  times follow at 32. Neither call writes the bytes between the fields,
  12 bytes in all for `_stati64`.
- **A path that ends with a backslash isn't found**, unless it is a root,
  and neither is `C:`.
- **`_fstat` of a read-only file** says 8124h, no write bits, and 0 as the
  device.
- **`rename` onto a name that is there** gives EEXIST (183), and an empty
  name in `rename` or `_access` gives ENOENT with _doserrno 161. A drive
  that isn't there gives EACCES (5), for a file and a folder.
- **A move from a CD succeeds**: the copy is made, the file on the CD stays,
  and the last error is the delete's, 5.

Not done as there: st_atime is the date the file was last read, at
midnight, and st_ctime the time it was made, where rust-dos gives the time
of the last write for all three, as its drives keep only that one. `NUL`
has a `_stat` on Windows, with a size of 201.
