# MFC42 startup operations on Windows 98 SE

The guest helper builds an empty pointer list and an unbound
synchronization base. Both are destroyed while still empty. Their
derived classes in a program replace the first word on construction.
The probe checks that it was set, the remaining fields and a sentinel
just beyond each object. This does not establish virtual dispatch
through the base tables or destruction with allocated nodes or live
handles.

The string tests cover sharing, self-assignment, detaching before
changing case, substring search and slicing, concatenation and null
construction. Negative and past-end indexes check the boundary cases.
The string result occupies the hidden first argument. The helper
checks the return pointer and stack balance for ordinary calls. It
checks string IDs 117 and 118, present and absent respectively, in
InitInstance. It checks case conversion on ANSI code page 1252 and
releases a writable buffer at a length spanning an embedded NUL.

Two calls to the CRT clock bracket the four-byte time result. For a
fixed instant at 01:00 UTC on January 1, 2000 the reference CRT's
local time is December 31 at 17:00. The helper checks the local day
and hour alongside the MFC formatted result. The built-in CRT uses
UTC, so both results there should give January 1 at 01:00. A second
format at noon UTC checks the weekday and month names.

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

The built-in runtime targets the first result. Version 4.21 gave the
same visible strings but used the exact lengths as capacities and
copied whole slices where 6.00 shared the source allocation.
