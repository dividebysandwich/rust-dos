# MFC42 profile reads and class registration on Windows 98 SE

The probe starts its own CWinApp and calls SetRegistryKey in
InitInstance. It changes the vendor buffer before reading the first
entry. The probe checks the default and verifies that the section now
exists under the original vendor name and the executable base name.
It writes only its own values to this key in a private guest image.
For values shorter than four bytes only the low bytes supplied are
checked. The bytes beyond them are unspecified. The five-byte value
gives the default. The other entries compare REG_DWORD, REG_SZ and
REG_BINARY under the same section.

AfxRegisterWndClass returns a reusable buffer. The probe checks the
generated names for two simple classes and a third with a stock
cursor, a background color and a stock icon. It reads the fields
through GetClassInfo and repeats registration of the first class.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to the Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. The first run uses the
system's own ANSI runtime 6.00.8447.0. For the second, set `$mfc` to
the MFC42.DLL installed by the English CD of Sorry! (4.21.7160) and
set `$otherWork` to a different new run directory.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-startup-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```

Both DLLs gave the same results in `results-win98se.txt`.
