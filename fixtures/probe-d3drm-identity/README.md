# Direct3DRM interface identity on Windows 98 SE

The helper creates two independent objects. It asks for IUnknown and
versions 1, 2 and 3 of the root interface, checks pointer equality and
logs the counts returned by AddRef and Release. It releases version 1
while holding version 2, then repeats with the order reversed on a
fresh object. An unsupported IID starts with a non-null output slot.

The first interface supplies IUnknown. Counts are separate, and the
pointers survive a return to zero while another interface is held.
The missing IID gives 80040111 and clears the output. The reverse
case has no third pointer to compare with. There, third=1 on a failed
query means the cleared output also equals the null comparison value.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name rm-build -- cmd.exe /c "$root/fixtures/probe-d3drm-identity/build.cmd"
Pop-Location
rust-dos-lock shared --name rm-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/rm.exe=C:\RM.EXE" --run 'C:\RM.EXE' --log 'C:\RM.TXT' --done done --work $work --out "$build/results.txt"
```

## Device creation argument count

The second executable calls slot 15, CreateDeviceFromSurface, on each
interface with a fresh 64 by 64 DirectDraw surface. The stack pointer
before and after each call agrees for five words including the object
on versions 1 and 2, and six words on version 3 with flags set to zero.
See `surface-win98se.txt`. The driver returned an error on all three.
This establishes the stack cleanup only. The built-in methods remain
unimplemented.

Use the same build and variables with a fresh work directory.

```powershell
rust-dos-lock shared --name rm-surf -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/surf.exe=C:\SURF.EXE" --run 'C:\SURF.EXE' --log 'C:\SURF.TXT' --done done --work $work --out "$build/surface.txt"
```
