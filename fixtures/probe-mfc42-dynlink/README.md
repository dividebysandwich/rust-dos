# MFC42 extension library construction on Windows 98 SE

The driver loads two DLLs that use the same code. Each initializes
an extension during process attach as in the
[initialization probe](../probe-mfc42-extension/README.md), allocates
64 bytes with MFC42 and calls ordinal 342 on that storage. The first
sets the system flag. The second registers two classes, uses the first
DLL as its resource handle and clears the system flag.

Both runtimes return the receiver, remove both arguments and write
all 16 words. Offsets in the output are in bytes. At 0, the shared
table's first virtual call returns the descriptor exported at 1828,
with CCmdTarget as its base. The other word marked `other`, at 60,
points to the previous head. The default module puts the new object
at the front of its list at offset 4168. The extension's own class
list stays in place. Neither helper registers OLE factories.

MFC42 itself is the original system library. The probe checks the
relative order of the two serial classes the built-in DLL implements
in that list, CObList followed by CObArray. The built-in list only
covers those two. The probe does not test unloading.

Use an x86 Visual Studio 2019 developer shell with PowerShell. See
[control containment](../probe-mfc42-container/README.md) for the
runtime versions and hashes. Set $root to the checkout, $build to
an empty folder, $box to 86Box, $image to a Windows 98 SE disk and
$mfc to MFC42.DLL version 4.21.7022. Use two new folders for $work
and $other.

```powershell
$src = "$root/fixtures/probe-mfc42-dynlink"
Push-Location $build
rust-dos-lock shared --name dynlink-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name cfs-dynlink-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/class.dll=C:\CLASS.DLL"  --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name cfs-dynlink-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/class.dll=C:\CLASS.DLL" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $other --out "$build/results-421.txt"
```
