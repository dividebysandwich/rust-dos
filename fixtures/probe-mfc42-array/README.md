# CObArray on Windows 98 SE

The guest helper loads MFC42.DLL, counts names for ordinals 414 and
713 and calls them on two objects. The constructor writes a shared
table and clears the four fields after it. The first virtual call
returns the shared runtime class. Its factory also makes an empty
array through CRuntimeClass::CreateObject (2233).

One array gets a two-slot buffer from MFC operator new (823) with a
pointer to the second object. The helper checks object storage after
destruction without reading the old buffer. It also checks the scalar
destructor with flag zero on a local object and flag one on a factory
object. The helper reports unbalanced stack cleanup.

The class record is the unnamed export at ordinal 1870. Its parent
accessor returns the CObject descriptor at ordinal 1871. For both
the factory object and its separately tested backing buffer, the
helper first obtains another live allocation of the same kind at a
distinct address. It then destroys the first and sees a subsequent
allocation reuse its address. This checks release without requiring
a particular reuse order from the built-in allocator.

See the runtime versions and hashes in the
[control manager probe](../probe-mfc42-container/README.md).

Use the x86 Visual Studio 2019 developer environment with PowerShell.
Set $src to this folder, $build to an empty private folder, $root to
the checkout, $image to the Windows 98 SE image, $box to 86Box and
$mfc to MFC42.DLL version 4.21.7022. Use two new folders for $work
and $otherWork.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-array-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-array -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-array -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```
