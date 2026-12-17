# InstallShield 5.5 32-bit engine handoff

*Battleship: Surface Thunder* v1.0 (2000) ships a Win16 InstallShield 5.5
setup launcher (`SETUP.EXE`, 61,440 bytes, 1999-01-13) whose argument
table stores ` -x1"` followed by `"` instead of ` -x1`.

To capture the exact handoff arguments on real Windows 98 SE without
racing the real engine's deletion of `_INS0432.INI`, `installshield55-logcmd.c`
is compiled and packed into entry 0 (`INSTALL.EXE` -> `_INS5576._MP`) of a
copy of the disc's `_INST32I.EX_` archive, preserving the remaining entries.
`installshield55-handoff.c` then starts the unmodified `SETUP.EXE` in four
configurations:

1. A non-root subdirectory (`C:\STCD\SETUP.EXE`) with `SETUP.LID`.
2. A drive root (`C:\SETUP.EXE`) with `SETUP.LID`.
3. A directory whose long name contains a space (`C:\Test Folder\SETUP.EXE`)
   with `SETUP.LID`.
4. A subdirectory with an extra launcher command-line argument (`1`).

Build from an x86 Visual Studio developer prompt in this directory:

```cmd
cl /nologo /O1 /GS- /Zl installshield55-logcmd.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib /OUT:logcmd.exe
python ..\..\..\fixtures\probe-kernel32-win98\subsys.py logcmd.exe
cl /nologo /O1 /GS- /Zl installshield55-handoff.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib /OUT:is55-runner.exe
python ..\..\..\fixtures\probe-kernel32-win98\subsys.py is55-runner.exe
```

In 86Box 6.0 (Windows 98 SE, `tools/guest_probe.py --kind windows`), place
`is55-runner.exe` as `C:\IS55.EXE` and the disc's setup files (`SETUP.EXE`,
`SETUP.INS`, `SETUP.LID`, `SETUP.INI`, `LANG.DAT`, `OS.DAT`, `_SETUP.DLL`,
`LAYOUT.BIN`, `DATA.TAG`, `_SYS1.HDR`, `_SYS1.CAB`, `_USER1.HDR`,
`_USER1.CAB`, plus the modified `_INST32I.EX_`) in `C:\STCD\`, and run
`C:\IS55.EXE`.

`installshield55-handoff-win98se.txt` records the resulting `C:\IS55.TXT`
from 86Box 6.0 on Windows 98 SE (two runs: subdirectory + drive root, then
spaced directory + own argument). In every case:

- `-f` and `-x` are unquoted and `-f` uses 8.3 short names (`C:\TESTFO~1\SETUP.INS`);
- `-x1` is quoted with a trailing backslash inside the quotes and uses 8.3
  short names (`-x1"C:\"`, `-x1"C:\STCD\"`, `-x1"C:\TESTFO~1\"`);
- the launcher's own command-line argument (`1`) precedes `-f`;
- `-q10009` follows `-x1"..."`.

`src/win32/launcher.rs` continues to unpack directly into `TEMP` (keeping
`-x<temp>\` with a single space before `-x1`, matching InstallShield
5.0/5.1) and keeps the existing missing-`SETUP.LID` behaviour (omitting
`-q1`) unchanged from main.
