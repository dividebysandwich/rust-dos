# MFC42 extension library construction on Windows 98 SE

The driver loads three DLLs that use the same code. Each initializes
an extension during process attach as in the
[initialization probe](../probe-mfc42-extension/README.md), allocates
64 bytes with MFC42 and calls ordinal 342 on that storage. The first
two set the system flag. The third registers two classes, uses the
first DLL as its resource handle and clears the system flag.

Both runtimes return the receiver, remove both arguments and write
all 16 words. Offsets in the output are in bytes. At 0, the shared
table's first virtual call returns the descriptor exported at 1828,
with CCmdTarget as its base. The other word marked `other`, at 60,
points to the previous head. The default module puts the new object
at the front of its list at offset 4168. The extension's own class
list stays in place. No helper registers OLE factories.

MFC42 itself is the original system library. The probe checks the
relative order of two serial classes in that list, CObList followed by
CObArray. The built-in list has CStringList before them
(fixtures/probe-mfc42-string-list) and no others.

The middle DLL registers a system node and a second node with the
system flag clear. FreeLibrary unloads that DLL, then the third. Each
calls ordinal 1253 on detach with a zero second argument. Both middle
nodes leave together. Even when the third DLL shares the first DLL's
resource handle, only the third DLL's node leaves the list. Repeating
each call preserves the complete sequence of node addresses and the
null tail, with three nodes left the first time and two the second.

The driver reloads the middle DLL before unloading the first. With 2
as the second argument the first DLL clears all remaining nodes,
including both middle nodes and MFC itself. The middle DLL then
detaches with an empty list. Each call removes both arguments and
clears the last error seeded with 4242. All five extension fields
retain their values on the first call for each nonempty list.

A same-size allocation before cleanup serves as a live control. The
next pair of 64-byte allocations reuses the address of the last node
the departing DLL allocated. This checks only that address at each
step. It does not show which other allocations were released.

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
rust-dos-lock shared --name cfs-dynlink-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/middle.dll=C:\MIDDLE.DLL" --put "$build/class.dll=C:\CLASS.DLL"  --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name cfs-dynlink-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/empty.dll=C:\EMPTY.DLL" --put "$build/middle.dll=C:\MIDDLE.DLL" --put "$build/class.dll=C:\CLASS.DLL" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $other --out "$build/results-421.txt"
```

## Built-in replay

Set $drive to a folder containing just the four helper files from
the build above. Set $runs to a private output folder, $exe to the
emulator and $name to a new run name. Run from the checkout. Pin
the local helper build because the linker adds timestamps.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_bytes((json.dumps({'args': {'installed': {f.name.lower():xxhash.xxh3_128_hexdigest(f.read_bytes()) for f in sorted(p.iterdir())}}},indent=2)+'\n').encode())"
rust-dos-lock shared --name term-check -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
Get-ChildItem "$runs/$name" -Recurse -Filter prb.txt | Get-Content
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Check the two exits (12 for the missing ordinal,
zero on success) and all lines of the fixed PRB.TXT against both
native logs, excluding the paths of the loaded runtimes.

```powershell
rust-dos-lock shared --name term-results -- python "$src/check.py" $missing $fixed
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
