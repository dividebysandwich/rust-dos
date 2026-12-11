# MSXML 3's registration on Windows 98 SE

This probe was for #3891, Etherlords II, whose setup registers MSXML 3.
msxml3.dll's DllMain calls SHLWAPI's ordinals 83 and 51, and its
DllRegisterServer calls ordinal 66 and ADVPACK's RegInstall, with the
INF in its REGINST resource and a table of strings.

`regprobe.c` logs, one line a call:

- ordinals 83 and 51 of SHLWAPI.DLL (Wine names them
  GetModuleHandleWrapW and CreateEventWrapW), whether either is the
  address of KERNEL32's GetModuleHandleA or CreateEventA, what 83 gives
  for four names and NULL beside what GetModuleHandleA gives, and the
  events 51 makes, opened again by name with OpenEventA;
- ordinal 66 (FindResourceWrapW) beside FindResourceA, with numbers on
  SHLWAPI.DLL's version resource and with names on `REGDLL.DLL`'s
  REGINST, the last error set to 1234 before each call;
- RegInstall on the [Reg] section of the INF in `REGDLL.DLL`
  (`regdll.c`, `regdll.rc`, `reginst.inf`), from the probe's folder and
  from a copy in the system folder, with no table and with three
  tables: one that names neither `_MOD_PATH` nor `_SYS_MOD_PATH`, one
  that names both and one that names `_SYS_MOD_PATH` only. After each,
  the values written under `HKCU\Software\RegInstProbe`, with their
  types. Then a section the INF hasn't got, and the probe's own module,
  which has no REGINST.

Each RegInstall runs in a child process of its own (`REGPROBE.EXE n`),
given 60 s. The log is `REGPROBE.TXT` next to the program. No test
reads the results; `tests/win32/win32_dll_files_tests.rs` and
`tests/win32/win32_win98_tests.rs` check the same behaviour of the
built-in Windows.

`build.cmd` builds both files with Visual Studio 2022's compiler
(14.44) in an x86 developer command prompt, without the C runtime, and
sets their subsystem version to 4.0 with `subsys.py` of
`probe-kernel32-win98`.

## The runs

`tools/guest_probe.py --kind windows` ran the probe on the Windows 98
SE image of `docs/guest-probes.md` in 86Box, and on the built-in
Windows 98 SE of rust-dos built from the branch of #3891. The results
are `results-win98se.txt` and `results-rust-dos.txt`, with CRLF turned
into LF. They differ in three places. OpenEventA's last error for a
name that no event has is 123 (ERROR_INVALID_NAME) on Windows 98 SE and
2 in rust-dos (#3900). The built-in SHLWAPI.DLL has no version
resource, so ordinal 66 and FindResourceA find none there. And the
first RegInstall case writes the module's path for `%_SYS_MOD_PATH%`
in rust-dos, which the next paragraph explains.

Two earlier runs on Windows 98 SE, of versions of the probe without
ordinal 66, differ in one value that matters: in both, the first case
(this folder's REGDLL.DLL, a table that doesn't name `_SYS_MOD_PATH`)
wrote the module's path for `%_SYS_MOD_PATH%`, which the run kept here
left as it was. The same case with the copy in the system folder wrote
the path in all three runs, and MSXML 3's registration, whose table is
of that kind, needs it; rust-dos writes the path. The first of those
runs also ran RegInstall on an [Unreg] section with DelReg after
[Reg]'s install. Windows 98 SE stopped answering there in both runs
that had it, and the values that the cases after it logged differed
from the other runs', so that case was taken out.

## Results

- **Ordinal 83** gives what GetModuleHandleA gives for the name
  converted to ANSI, with the same last error: the module's handle for
  "KERNEL32.DLL", "kernel32" and "shlwapi.dll", the program's for NULL,
  and 0 with ERROR_MOD_NOT_FOUND (126) for a module that isn't loaded.
- **Ordinal 51** makes an event as CreateEventA does, but reads the
  name's address as an ANSI string: L"RegProbeEvent" names "R", which
  OpenEventA then opens, and a second call with that name gives another
  handle and ERROR_ALREADY_EXISTS (183). Neither ordinal is KERNEL32's
  function itself.
- **Ordinal 66** gives FindResourceA's handle for the same numbers or
  the names in ANSI, in any case, and 0 where FindResourceA gives 0.
  Neither changes the last error when it finds nothing, where rust-dos
  set ERROR_RESOURCE_TYPE_NOT_FOUND (1813) or ERROR_RESOURCE_NAME_NOT_FOUND
  (1814) before #3891.
- **RegInstall** returns S_OK after an install, S_OK and writes nothing
  for a section the INF hasn't got, and E_FAIL (80004005h) for a module
  without REGINST.
- Its strings: a table's come before the INF's [Strings], and a name
  that neither defines stays as it is (`%NOSUCHSTRING%`, and
  `%SystemRoot%`). RegInstall defines the module's path, from where it
  was loaded, as both `_MOD_PATH` and `_SYS_MOD_PATH` without a table;
  as `_SYS_MOD_PATH` only with a table that doesn't name it (but see
  the runs above), so `%_MOD_PATH%` stays as it is; and as `_MOD_PATH`
  only with a table that names `_SYS_MOD_PATH`, where the table's own
  `_MOD_PATH` isn't used.
- LDIDs 10, 11 and 25 are `C:\WINDOWS`, `C:\WINDOWS\SYSTEM` and
  `C:\WINDOWS`.
- A string in AddReg's flags field isn't put in: `%REG_EXPAND_SZ%` and
  `%REG_DWORD%` there give flags 0, a REG_SZ value. The flags 00020000h
  (FLG_ADDREG_TYPE_EXPAND_SZ) write REG_SZ too, and 00010001h a DWORD.
