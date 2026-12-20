# Main thread entry on Windows 98 SE

The program reads its own stack base at FS:[4] and subtracts ESP before
a C prologue or an API call. It reports the distance, including the
return address, and exits. Both the Windows executable (1 MB stack
reserve, results.txt) and the console executable (64 KB reserve,
console.txt) measured 452 bytes on Windows 98 SE in 86Box.

Only the initial distance is measured. This says nothing about the
contents of the frame, the layout on Windows 95 or the entry frame
of a thread created with CreateThread.

Use an x86 Visual Studio 2019 developer shell with PowerShell. Set
$root to the checkout, $build to an empty private folder, $image
to a Windows 98 SE disk, $box to 86Box and $work to a new private
directory. Build and run the Windows version first.

```powershell
$src = "$root/fixtures/probe-win98-entry-stack"
Push-Location $build
rust-dos-lock shared --name entry-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name entry-ref -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/entry.exe=C:\ENTRY.EXE" --run 'C:\ENTRY.EXE' --log 'C:\ENTRY.TXT' --done done --work "$work/gui" --out "$build/results.txt"
Push-Location $build
rust-dos-lock shared --name entry-build -- cmd.exe /c "$src/build.cmd" /SUBSYSTEM:CONSOLE /STACK:65536,4096
Pop-Location
rust-dos-lock shared --name entry-ref -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/entry.exe=C:\ENTRY.EXE" --run 'C:\ENTRY.EXE' --log 'C:\ENTRY.TXT' --done done --work "$work/console" --out "$build/console.txt"
```
