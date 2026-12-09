# LoadLibraryA with a relative path on Windows 98 SE

This probe was for #3661. The Magic School Bus Explores Bugs runs the
mTropolis player, `System\Player\MTPLAY32.EXE` in its install folder,
with the install folder as the current directory. The player loads its
plug-ins as `LoadLibraryA("mPlugins\Basic.x32")`, and they are in
`System\Player\mPlugins`, beside the player. The built-in Windows
looked for such a path in the current directory alone, didn't find the
plug-in, and the player crashed. The probe asks Windows 98 SE where it
looks for a DLL named by a relative path with a folder in it.

`llrel.c` runs as `C:\PRB\LLREL.EXE`. Each case sets the current
directory, calls LoadLibraryA with GetLastError set to 0 first, and
logs to `C:\PRB\LLREL.TXT` whether the load worked, GetLastError, and
GetModuleFileNameA of the module. All the DLLs are copies of
`LLDLL.DLL`, an empty DLL (`lldll.c`); since every copy wants the same
base, each module is freed before the next case loads one.

| Case | Current directory | Name | The file is at |
|---|---|---|---|
| A | `C:\` | `SUB\PD1.DLL` | `C:\PRB\SUB\PD1.DLL` |
| B | `C:\` | `SUB\PD1.DLL` again, A still loaded | as A |
| C | `C:\` | `.\SUB\PD2.DLL` | `C:\PRB\SUB\PD2.DLL` |
| D | `C:\` | `PRB\SUB\PD3.DLL` | `C:\PRB\SUB\PD3.DLL` |
| E | `C:\` | `PSUB\PD4.DLL` | `C:\WINDOWS\PSUB\PD4.DLL` |
| F | `C:\` | `PSUB\PD5.DLL` | `C:\WINDOWS\SYSTEM\PSUB\PD5.DLL` |
| G | `C:\TOP` | `SUB\PD6.DLL` | `C:\PRB\SUB\PD6.DLL` and `C:\TOP\SUB\PD6.DLL` |
| H | `C:\` | `SUB\NONE.DLL` | nowhere |
| I | `C:\` | `NODIR\PD1.DLL` | nowhere |
| J | `C:\` | `SUB/PD7.DLL` | `C:\PRB\SUB\PD7.DLL` |

`build.cmd` builds `LLREL.EXE` and `LLDLL.DLL` with Visual Studio
2019's compiler (14.29) in an x86 developer command prompt, without the
C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, with CRLF turned
into LF.

```
rust-dos-lock shared --name guest-probe-llrel -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put llrel.exe='C:\PRB\LLREL.EXE' \
    --put lldll.dll='C:\PRB\SUB\PD1.DLL' \
    --put lldll.dll='C:\PRB\SUB\PD2.DLL' \
    --put lldll.dll='C:\PRB\SUB\PD3.DLL' \
    --put lldll.dll='C:\WINDOWS\PSUB\PD4.DLL' \
    --put lldll.dll='C:\WINDOWS\SYSTEM\PSUB\PD5.DLL' \
    --put lldll.dll='C:\PRB\SUB\PD6.DLL' \
    --put lldll.dll='C:\TOP\SUB\PD6.DLL' \
    --put lldll.dll='C:\PRB\SUB\PD7.DLL' \
    --run 'C:\PRB\LLREL.EXE' --log 'C:\PRB\LLREL.TXT' --done done \
    --out results-win98se-86box.txt --rust-dos path/to/rust-dos.exe
```

## What it shows

- A relative path with a folder in it is appended to each folder of
  the search path in turn: the program's folder (A), the current
  directory (D), the system folder (F) and the Windows folder (E). The
  file found loads, and GetModuleFileNameA gives its full path.
  Microsoft's LoadLibraryEx reference says the same in its Remarks.
- The program's folder comes before the current directory: G loads
  the program's copy. No case has a file in two of the other folders,
  so the probe doesn't show their order; the built-in Windows takes
  them in the order of the search path for a bare name.
- Loading the same name again gives the same module (B).
- A path whose first folder is `.` names the current directory alone:
  C fails, although the program's folder has the file.
- A forward slash works as a backslash, and the module's file name has
  a backslash (J).
- When no folder has the file, the load fails with
  ERROR_DLL_NOT_FOUND (1157), as a bare name does (H, I).
