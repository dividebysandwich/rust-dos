# Direct3DRM interface identity on Windows 98 SE

The helper starts with two independent objects. It asks for IUnknown and
versions 1, 2 and 3 of the root interface, checks pointer equality and
logs the counts returned by AddRef and Release. It releases version 1
while holding version 2, then repeats with the order reversed on a
fresh object. Finally it releases both while holding only version 3
and reacquires each through that pointer. An unsupported IID starts
with a non-null output slot.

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

## Interface layouts

See Microsoft DirectX 7 SDK (700.1), `include/d3drm.h`, declarations
of IDirect3DRM, IDirect3DRM2 and IDirect3DRM3. Counting IUnknown as
the first three slots gives 35, 36 and 41 methods. Slot 24 takes
a resource handle on version 1 and a module, name and type on 2 and
3. Version 2 appends CreateProgressiveMesh. Version 3 adds the two
client methods, CreateClippedVisual, SetOptions and GetOptions. In
slot 15 it inserts a DWORD of flags before the output device pointer.

## Device creation argument count

The second executable calls slot 15, CreateDeviceFromSurface, on each
interface with a fresh 64 by 64 DirectDraw surface. The stack pointer
before and after each call agrees for five words including the object
on versions 1 and 2, and six words on version 3 with flags set to zero.
See `surface-win98se.txt`. All three calls returned 8876023c.
This establishes the stack cleanup only. The built-in methods remain
unimplemented.

Use the same build and variables with a fresh work directory.

```powershell
rust-dos-lock shared --name rm-surf -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/surf.exe=C:\SURF.EXE" --run 'C:\SURF.EXE' --log 'C:\SURF.TXT' --done done --work $work --out "$build/surface.txt"
```
