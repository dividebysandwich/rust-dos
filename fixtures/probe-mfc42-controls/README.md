# MFC42 command arguments and controls on Windows 98 SE

The helper parses sample argument vectors in its own process. It saves
and restores its CRT's argument count and vector. No command is run.
Each row reports the four integer fields at offsets 4 through 16 and
the four strings at offsets 20 through 32 of a fresh CCommandLineInfo.
The helper matches virtual slot 5 to ordinal 5220 and records the
constructor defaults. A derived parser logs the argument text, flag,
last marker and object identity for the print-to case. It does not
forward to the default method. The fields retain their defaults.

The modal dialog calls SetWindowPos with each of the four standard
CWnd z-order objects. The probe checks the wrapper handle at offset
32, presence of the table pointer, success and the resulting size.
It checks that ordinal 6379 has no export named CWnd_wndTop.

The modal dialog looks up a child twice and checks its window handle,
then looks up a missing ID. The helper disables and enables the button
through MFC42, then repeats both operations twice through USER32 and
through MFC42. Both paths give 8 for a previously disabled control.
It also sets the caption, checks and clears the checkbox, selects
each radio button in turn, and reads those states back through MFC.
A message map supplied by the dialog handles two checkbox clicks.
The double-click notification in between does not match the entry.
The helper moves the entry to a base map and checks that a third
click still reaches it. The helper posts Cancel. The last line before
completion counts calls whose explicit arguments did not balance.

Use an x86 Visual Studio 2019 developer shell. In PowerShell set
`$root` to the checkout, `$build` to an empty build folder, `$box`
to 86Box, `$image` to the standard Windows 98 SE image and `$work` to
a new private working directory. This uses the image's ANSI MFC42.DLL.

```powershell
$src = "$root/fixtures/probe-mfc42-controls"
Push-Location $build
rust-dos-lock shared --name controls-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name controls-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results.txt"
```
