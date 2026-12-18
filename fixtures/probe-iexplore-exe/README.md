# Internet Explorer's program and App Paths key, Windows 98 SE

This probe is for the Intel Indeo 5.11 setup on F1 World Grand Prix's
CD (`\indeo\iv5setup.exe`). Its InstallShield script finds Internet
Explorer by the default value of the App Paths key of `iexplore.exe`,
puts its browser plugin in the `Plugins` folder beside that file, and
installs its DirectShow filter when the file's version is 4.71.913.4 or
later. Only when it finds no such browser does it read the ActiveMovie
Control's class and check that its file's ProductName is `DirectShow`.
On rust-dos main the built-in Windows 98 SE had neither the key nor the
file, so the setup said no browser was installed and left out its
plugin and its filter (#4545, #4546). The probe asks Windows 98 SE what a
program finds.

`iexplore.c` logs to `C:\IEPROBE\IEPROBE.TXT`:

1. the values of `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App
   Paths\iexplore.exe`, and the attributes and version resource of the
   file its default value names (the fixed part and the translation);
2. the attributes of `C:\Program Files\Internet Explorer`, its short
   name, the version resource of `IEXPLORE.EXE` there by the long path,
   the attributes of its `Plugins` folder, and whether
   `SearchPathA(NULL, "IEXPLORE.EXE")` finds the file;
3. CreateProcessA of the file the key names with a page of the probe's,
   whether the process ends within 15 seconds and its exit code, and
   the browser windows (classes `IEFrame` and `CabinetWClass`) open
   then, which it closes, and how the process then ends;
4. the same for ShellExecuteExA of the bare name `IEXPLORE.EXE` with
   SEE_MASK_NOCLOSEPROCESS;
5. the ActiveMovie Control's class key and its `InprocServer32` key,
   and the version resource of the file that names, with the length of
   its ProductName and whether it is `DirectShow`. Windows' own text
   stays out of the log.

`build.cmd` builds `IEPROBE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of a fresh
installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, and that of the
built-in Windows on the same files, from a build of the branch, is
`results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-iexplore -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-iexplore-exe/ieprobe.exe='C:\IEPROBE\IEPROBE.EXE' \
    --run 'C:\IEPROBE\IEPROBE.EXE' --log 'C:\IEPROBE\IEPROBE.TXT' --done done \
    --out fixtures/probe-iexplore-exe/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-iexplore-exe/results-rust-dos.txt
```

## What it shows

On Windows 98 SE the key's default value is
`C:\PROGRA~1\INTERN~1\iexplore.exe` and its `Path` value
`C:\PROGRA~1\INTERN~1;`, both REG_SZ, in that order. The file is there
(attributes 20h), with file and product version 5.0.2614.3500, flags
mask 3Fh, VOS_NT_WINDOWS32 and VFT_APP. `C:\Program Files\Internet
Explorer` is a folder whose short name is `C:\PROGRA~1\INTERN~1`, and
its `Plugins` folder is there. The search path doesn't find
`IEXPLORE.EXE`. Started either way, Internet Explorer opens a visible
`IEFrame` window and runs until that window is closed, then ends with
exit code 0. ShellExecuteExA finds the bare name through the App Paths
key. The ActiveMovie Control's class is registered to
`C:\WINDOWS\SYSTEM\msdxm.ocx`, threading model Apartment, whose
ProductName is `DirectShow`.

The built-in Windows has no browser window of its own (#4461), so its
`IEXPLORE.EXE` opens none and ends at once with exit code 0, the code
the real one ends with. Its version resource has the same fixed part,
with strings of its own under the translation 0409 04E4 that every
built-in file has (the real one's is 0409 04B0), and no ProductName.
The setup reads only the version. ShellExecuteExA of a bare name
doesn't look in App Paths on the built-in Windows (#4551), and the
ActiveMovie Control isn't registered there (#4546).
