# MFC42 control containment on Windows 98 SE

The helper runs CWinApp::InitInstance in two fresh processes. The
first selects the default manager with NULL. The second begins with
a custom manager and replaces it with another. Both check that NULL
selects a distinct stable default after custom calls. They check
the manager at byte offset 4180 in AfxGetModuleState, the application
identity after each call and stack balance after caller cleanup.

GetModuleFileName records the guest path in each process. These are
the FileVersion values and XXH3-128 hashes of the files at those
paths. The first is from the reference image. The second is the
file copied next to the helper.

| Guest path | FileVersion | XXH3-128 |
|---|---|---|
| `C:\WINDOWS\SYSTEM\MFC42.DLL` | 6.00.8447.0 | `83dff857ccfa37362d81befe34ff0ae0` |
| `C:\MFC42.DLL` | 4.21.7022 | `479e27d6f9f3809c1ea99ecfe6f00495` |

Both runtimes agreed. The check compares identities only. It never
dereferences the selected manager or creates an ActiveX control.
The built-in default provides an identity, with no callable manager
methods.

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
