# Internet Explorer's key on Windows 95 OSR2.5 and Windows 98 SE

This probe was for #4193: Das Geheimnis der Ringe's quiz (QUIZ.EXE)
opens `HKLM\Software\Microsoft\Internet Explorer`, reads its `Version`
and, without it, asks for Internet Explorer 4 or later and quits.

`iever.c` logs, one line a call:

- RegOpenKeyExA on the key, with its result;
- RegQueryValueExA of `Version`, with its result, type, size and data;
- each value RegEnumValueA gives, in its order, with its name, type,
  size and data, until the call fails;
- each subkey RegEnumKeyExA gives, by name, until the call fails;
- the `ProductId` of `HKLM\Software\Microsoft\Windows\CurrentVersion`,
  and whether Internet Explorer's `ProductID` is the same;
- for SHLWAPI, WININET, MSXML, SHFOLDER, SHDOCVW, URLMON, MSHTML,
  COMCTL32 and SHELL32: whether the DLL is in the system folder, its file
  version (GetFileVersionInfoA) and whether LoadLibraryA loads it.

Strings are logged as text and as hex, terminator included, and DWORDs
as hex. A product id is logged as text alone, with each digit as `#`, so
that the log doesn't hold the installation's id. The log is `IEVER.TXT`
in the current directory, ending with `done`.

No test reads the results. The tests of `INTERNET_EXPLORER_95` and
`INTERNET_EXPLORER_98` in `src/win32/registry.rs` check the same values
of the built-in Windows.

`build.sh` builds `IEVER.EXE` with MinGW's 32-bit compiler, without the
C runtime, with the subsystem and OS version 4.0 that Windows 95 and 98
need.

## The runs in 86Box

`tools/guest_probe.py --kind windows` ran the probe in 86Box on the
standard machine of `docs/guest-probes.md`, on two fresh English
installations with nothing else installed:

- Windows 98 SE;
- Windows 95 OSR2.5, a typical setup, which runs its Internet Explorer
  4.0 Active Setup at the first start. Its RealPlayer component stopped
  responding there and was ended from the Close Program list; the rest
  of the Internet Explorer setup finished.

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-ie-version/IEVER.EXE='C:\PRB\IEVER.EXE' \
    --run 'C:\PRB\IEVER.EXE' --log 'C:\PRB\IEVER.TXT' --done done \
    --out fixtures/probe-ie-version/results-win98se-86box.txt
```

and the same with `--image w95osr25.img` and
`--out fixtures/probe-ie-version/results-win95-86box.txt`.

On Windows 98 SE (`results-win98se-86box.txt`) the key has six values,
from Internet Explorer 5: the strings `ChannelLocale` ("0000"), `Build`
("52614.3500") and `Version` ("5.00.2614.3500"), an empty default
value, the DWORD `IntegratedBrowser` (1) and the string `MkEnabled`
("Yes"), in that order, and 18 subkeys of Internet Explorer's own
settings.

On Windows 95 OSR2.5 (`results-win95-86box.txt`) it has seven, from
that Internet Explorer 4: the strings `Build` ("42106.8"), the empty
default, `IVer` ("103"), `ProductID`, `Version` ("4.72.2106.8"), the
DWORD `IntegratedBrowser` (1) and the string `MkEnabled` ("Yes"), in
that order, and 14 subkeys. `ProductID` has the form of Windows' own
`ProductId` (`#####-OEM-#######-#####`) but isn't the same id.

The DLLs: on Windows 95 OSR2.5, SHLWAPI, WININET, MSXML, SHDOCVW,
URLMON, MSHTML, COMCTL32 and SHELL32 are there, all 4.72.2106.x, and
SHFOLDER isn't. On Windows 98 SE all nine are there: 5.0.2614.3500,
COMCTL32 5.80.2614.3500 and SHELL32 4.72.3612.1700. Each loads.

## The runs in rust-dos

The same `IEVER.EXE` ran on rust-dos's built-in Windows, from a folder
with `PRB\IEVER.EXE` in it as drive C:, with this configuration and
`windows_version=98se` or `95`, and the log was then read from the
folder's `PRB\IEVER.TXT`. These show what the emulator gives and aren't
evidence of the real system.

```
[emulator]
machine=svga_voodoo3
cpu=pentium_ii
builtin_windows=true
windows_version=98se

[drives]
C=<the folder>

[autoexec]
C:
CD \PRB
C:\PRB\IEVER.EXE
EXIT
```

- On main at c089430ea, under both versions, RegOpenKeyExA fails with
  2 (ERROR_FILE_NOT_FOUND): `results-rust-dos-main-95.txt` and
  `results-rust-dos-main-98se.txt`.
- On the branch of #4193 at 888f195f4, `results-rust-dos-95.txt` and
  `results-rust-dos-98se.txt` have the values of the 86Box runs, the
  same, in the same order, and no subkeys. `ProductID` has the form the
  86Box run shows, with made-up digits.
- The DLL lines are the same on main and the branch: under `95` none of
  the DLLs Internet Explorer brings, and under `98se` SHLWAPI, WININET,
  MSXML and SHFOLDER, without SHDOCVW, URLMON and MSHTML; COMCTL32 is
  4.70 and SHELL32 4.0.950 under both (#4315).
