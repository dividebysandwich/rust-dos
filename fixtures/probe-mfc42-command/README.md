# CCmdTarget and WM_COMMAND on Windows 98 SE

The guest derives a window with a message map and an OnCmdMsg
override at slot 5. The override records the command ID, code and
presence of the two pointer arguments. It forwards to ordinal 4424
except for an explicit handled result on ID 25. The initial direct
calls also test handler lookup without invoking the handler.

A control sends clicks and a double click. The probe checks the
endpoints of two inherited command ranges, a missing entry and a zero
ID. Signature 12 accepts no arguments. Signature 13 receives the ID.
The original procedure returns 17 for unhandled commands. The second
window is subclassed after creation and receives the same cases.
For commands without a child handle, the override records a separate
update callback before the command callback. The update object holds
the command ID and has zero index and count, no menu and no other
window in these cases.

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

Both DLLs gave the results in `results-win98se.txt`.
