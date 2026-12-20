# MFC42 extension DLL startup on Windows 98 SE

The console-free helper loads MFC42 and two copies of a test DLL with
distinct filenames. During process attach the first initializes an
empty extension. The second registers two CRuntimeClass records first,
using the constructor from the [class probe](../probe-mfc42-registration).
Both call ordinal 1182 twice on their own static extension record.

Neither runtime names this export. The call removes both arguments,
returns true and sets the initialization flag and both handles. The
extension gets the module's class list with the newest class first.
The module head becomes null. The second DLL then registers a third
class before calling ordinal 1182 again. The module still points to
that third class after the repeat. The extension still points to the
second class, whose next link points to the first. The first class's
next link is null after both calls. Both examples have no OLE factories.
The probe uses only the default module state. It does not construct
a CDynLinkLibrary or test extension unloading.

See [control containment](../probe-mfc42-container) for versions and
hashes of the two runtimes. Use PowerShell from a Visual Studio 2019
x86 developer shell. Set $root to the checkout, $build to an empty
folder, $box to 86Box, $image to a Windows 98 SE disk and $mfc to
MFC42.DLL version 4.21.7022. Use two new folders for $work and $other.

```powershell
$src = "$root/fixtures/probe-mfc42-extension"
Push-Location $build
rust-dos-lock shared --name extension-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name cfs-extension-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/class.dll=C:\CLASS.DLL"  --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name cfs-extension-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/class.dll=C:\CLASS.DLL" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $other --out "$build/results-421.txt"
```
