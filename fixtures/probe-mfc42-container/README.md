# MFC42 control containment on Windows 98 SE

In CWinApp::InitInstance the helper calls AfxEnableControlContainer
(ordinal 1134) twice with NULL, then with its own manager identity, then
with NULL again. It creates no controls. It checks stack balance after
the caller drops one argument. To locate the manager it looks for its
own pointer in the fields after the ANSI module state's unregister
list, using AfxGetModuleState. The results report the byte offset and
comparisons only.

Both Windows 98 SE's stock runtime and 4.21.7022 started with a null
manager at offset 4180. Passing NULL installed a non-null default,
reused on the next call and restored after a custom manager. Neither
run changed the application pointer. This checks manager selection,
not the behavior of individual ActiveX controls.

Use the x86 Visual Studio 2019 developer environment with PowerShell.
Set $src to this folder, $build to an empty private folder, $root to
the checkout, $image to the Windows 98 SE image, $box to 86Box and
$mfc to MFC42.DLL version 4.21.7022. Use two new folders for $work
and $otherWork.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-container-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-container -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-container -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```
