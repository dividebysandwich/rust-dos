# MFC42 containers, graphics objects and strings on Windows 98 SE

The guest helper creates a list with two entries. It checks the head,
tail, both links, data pointers and remaining free list, then destroys
the list. It also chains two CPlex allocations and releases both. The
first line records the fields following the vtable for ordinal 415.
The final 77 is the untouched sentinel after the block size.

A compatible memory DC tests attachment, lookup, setting the background
mode and detachment. The helper deletes the detached DC itself. A brush
starts with a borrowed wrapper. The permanent attachment takes precedence
on the next lookup. DeleteObject clears the handle and fails on a second
call. The string test requests a writable buffer for 261 bytes, writes a
shorter string and releases the buffer with an implicit length. It then
appends a character and concatenates a prefix. The helper checks ESP
after each exported call.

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

The runtime supplied with Sorry! allocates exactly 261 characters. The
system runtime rounds up to 512. The built-in runtime targets the latter.
