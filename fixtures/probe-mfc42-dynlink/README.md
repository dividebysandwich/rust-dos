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

## Resource lookup and command dispatch

The second driver runs a CWinApp with four extensions. Each registers
itself using ordinal 342. Ordinal 1146 takes the resource name then its
type. It removes both arguments and clears the last error in every
recorded call. Looking up the application's own resource returns null
before and after construction. Before AfxWinMain, ONE supplies an
extension-only ID. A duplicate in the app and ONE gives null, as does
a miss.

In InitInstance, the app supplies its own ID and wins over ONE. TWO
wins over ONE for their shared resource. ONE wins over the newer system
extension SYS. SYS supplies a resource the others lack. SYSB uses DATA
as a separate resource module. DATA wins over SYS for their shared ID,
and supplies its own ID. An ID in SYSB alone falls back to the app.
The two named types select different DLLs for the same name. A missing
number or type returns the app handle. The probe uses the default module
context without language satellites or an alternate app resource handle.

The first driver calls virtual slot zero. The second checks that slot
5 equals ordinal 4424 for every extension. On SYSB, this method reports
an unhandled command. Repeating it with the [command probe's message
map override](../probe-mfc42-command/README.md) calls slot 12 once and
again reports an unhandled command. The built-in library uses the
existing CCmdTarget map for that case. These checks do not establish
the identity of the original map or cover unrelated message families.

Use fresh work folders and the same paths as above.

```powershell
Push-Location $build
rust-dos-lock shared --name dynlink-resources -- cmd.exe /c "$src/resources.cmd"
Pop-Location
rust-dos-lock shared --name cfs-resource-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/res.exe=C:\RES.EXE" --put "$build/one.dll=C:\ONE.DLL" --put "$build/two.dll=C:\TWO.DLL" --put "$build/data.dll=C:\DATA.DLL" --put "$build/sysb.dll=C:\SYSB.DLL" --put "$build/sys.dll=C:\SYS.DLL"  --run 'C:\RES.EXE' --log 'C:\RES.TXT' --done done --timeout 90 --work $work --out "$build/resources-win98se.txt"
rust-dos-lock shared --name cfs-resource-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/res.exe=C:\RES.EXE" --put "$build/one.dll=C:\ONE.DLL" --put "$build/two.dll=C:\TWO.DLL" --put "$build/data.dll=C:\DATA.DLL" --put "$build/sysb.dll=C:\SYSB.DLL" --put "$build/sys.dll=C:\SYS.DLL" --put "$mfc=C:\MFC42.DLL" --run 'C:\RES.EXE' --log 'C:\RES.TXT' --done done --timeout 90 --work $other --out "$build/resources-421.txt"
```
