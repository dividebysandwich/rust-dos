# CWnd handle association on Windows 98 SE

The guest helper creates two static popup windows and calls Attach
(1651), Detach (2463) and FromHandle (2864) in InitInstance. Attach
records the handle at byte offset 32 without changing the window
procedure. The permanent wrapper takes priority until Detach returns
the original handle. The temporary wrapper then reappears. The call
helper reports any stack imbalance.

Both DLLs reject NULL without changing a previous association. Two
wrappers can name the same window. The newer wins the lookup, but
detaching the older clears the mapping and leaves the newer wrapper's
handle in place. Attaching the same wrapper to a second window leaves
both lookups pointing to that wrapper.

Detach on the temporary wrapper itself clears its handle. FromHandle
returns that same wrapper with its handle restored. A closed window
handle also works with Attach and Detach.

On fresh windows, CWnd::DestroyWindow destroys the window but leaves
the association in place. Detach still returns the handle. After
destruction by the base destructor the lookup also returns the old
identity. The helper compares addresses only for that last check.

Both DLLs export these two calls only by ordinal. The helper counts
matching indices in the export name table. Looking up the original
window restores a temporary wrapper's handle even after Attach gave
it a different one. Both lookups then return that same wrapper.

Detach after SubclassWindow clears the handle and mapping but leaves
the saved and installed procedures intact. UnsubclassWindow after a
plain Attach removes the mapping and keeps the original procedure.

See the runtime versions and hashes in the
[control manager probe](../probe-mfc42-container/README.md).

Use the x86 Visual Studio 2019 developer environment with PowerShell.
Set $src to this folder, $build to an empty private folder, $root to
the checkout, $image to the Windows 98 SE image, $box to 86Box and
$mfc to MFC42.DLL version 4.21.7022. Use two new folders for $work
and $otherWork.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-attach-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-attach -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-attach -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```
