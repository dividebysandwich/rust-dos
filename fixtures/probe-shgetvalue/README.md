# SHLWAPI's SHGetValueA on Windows 98 SE

This probe was for Flying Heroes' patch 1.10, which imports SHGetValueA
and didn't start without it. SHGetValueA reads a value of a subkey and
gives a REG_EXPAND_SZ value expanded, through ExpandEnvironmentStringsA,
so the probe has that function's results too.

`shgvprobe.c` makes `HKCU\Software\SHGVProbe` with values of each type,
then logs, one line a call, what SHGetValueA and SHGetValueW return and
write: the result, the type, the size and the buffer, which it fills
with 'x' first, and the last error, which it sets to 1234 before each
call. The cases:

- REG_SZ, REG_DWORD, REG_BINARY, REG_MULTI_SZ and REG_NONE values and
  an empty string, with room to spare, just enough room, too little, no
  buffer, and no type;
- REG_EXPAND_SZ values: one that expands longer than it is
  (`%WINDIR%\x`, also as `%WINDIR%\abcdefghij`), one with no variable,
  one with a variable that isn't there and one that expands shorter,
  each with sizes of buffer around the string's and its expansion's,
  and without a buffer, and `%WINDIR%` and `ab%WINDIR%` with buffers
  that hold the string but cut its expansion after a piece of text or
  before anything, strings of 0 and 1 bytes, and strings stored with
  bytes after their zero or without one;
- a value that isn't there, a subkey that isn't there, a subkey with
  a leading backslash, a key handle that isn't one, the default value
  set and not set, and a NULL and an empty subkey with an open key;
- SHGetValueW on a few of the same;
- RegQueryValueExA on some of the same values, the default value set
  and not set (by NULL and by "", with and without room), a value that
  isn't there, a key deleted under its handle and the NULL key;
- a key handle that isn't one given to each registry function, one key
  opened twice, and a handle closed twice, both while another open of
  its key holds it and when none does;
- the unset default value of a key with no values, of one with only a
  subkey, of one whose default was deleted, and of HKCU, through
  RegQueryValueExA, RegQueryValueA and SHGetValueA, with and without
  room, and SHGetValueA's errors with and without a subkey.

Then ExpandEnvironmentStringsA, on strings with variables, text before,
between and after them, a variable that isn't there, "%%" and a '%'
without a second, with text after it too, names with a space, '=', a
quote or a backslash between two '%', with every size of buffer
from 0 to one more than the expansion needs. The probe sets SHGVE to
"" for a variable with an empty value, but Windows 98 SE removes it
instead, as the SHGVE line shows.

It writes `SHGVPROBE.TXT` next to the program. The unit tests in
`src/win32/kernel32/env.rs` check ExpandEnvironmentStringsA's cases, and
`sh_get_value_expands_a_value_into_the_room_it_has` in
`tests/win32/win32_shell_tests.rs` checks SHGetValueA's REG_EXPAND_SZ
with a buffer that is large enough and one that is too small, the zero
it writes after a REG_SZ string's data, and the empty string it gives
for the default value of a key that has none (RegQueryValueExA gives it
too, without the second zero), a cut expansion that leaves the empty
string, and RegCloseKey's ERROR_BADKEY for a handle that isn't one.

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime, and sets its subsystem
version to 4.0 with `subsys.py` of `probe-kernel32-win98`.

## The runs

`tools/guest_probe.py --kind windows` ran the probe on the Windows 98
SE image in 86Box (`results-win98se.txt`) and on the built-in Windows
98 SE of this branch's build (`results-rust-dos.txt`), with
`--put shgvprobe.exe=C:\SHGV\SHGVPRB.EXE`.

The built-in Windows has SHGetValueW as a missing function still: no
program that needs it is known. Its lines on Windows 98 SE show that a
subkey that isn't there leaves a value in the type that isn't one, an
address in the probe's data. On Windows 98 SE, one key opened twice
gets the same handle, which stays usable after one close (#4497); the
built-in registry gives each open a handle of its own. The other lines
are the same in both.
