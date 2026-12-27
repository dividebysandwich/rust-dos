# MFC42 runtime class registration on Windows 98 SE

The guest helper supplies two distinct static CRuntimeClass records.
It calls ordinal 266 on each during startup. Both DLLs export this
constructor only by ordinal. Both calls return their receiver and
leave the four words of receiver storage and the first five fields
of each record unchanged. The helper reports any stack imbalance.

The probe uses the default module context. The head at offset 32 of
AfxGetModuleState starts empty. Before registration the first record
links to the second. Registration replaces that link at offset 20 with
null. Registering the second record leaves all six words of the first
unchanged and makes the second point to the first. Each registration
sets the module head to the new record. The built-in DLL uses one
module state. Alternate module contexts are outside this check.

See the runtime versions and hashes in the
[control manager probe](../probe-mfc42-container/README.md).

Use the x86 Visual Studio 2019 developer environment with PowerShell.
Set $src to this folder, $build to an empty private folder, $root to
the checkout, $image to the Windows 98 SE image, $box to 86Box and
$mfc to MFC42.DLL version 4.21.7022. Use two new folders for $work
and $otherWork.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-registration-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-registration -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-registration -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```
