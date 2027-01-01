# Retained Mode devices made from immediate-mode devices

`device.c` exercises CreateDeviceFromD3D on Windows 98 SE with the
86Box Pentium II, Voodoo3 3000 PCI, 4.11.01.1151 driver and DirectX
6.1. `win98se.txt` records the software RGB device on 16-bit 5:6:5
system-memory surfaces and the HAL on a 640 by 480 flip chain.
These are API observations, not a comparison of card rendering.

For the interface definitions see the Microsoft DirectX 7 SDK
(700.1), `include/d3drm.h`, IDirect3DRM, IDirect3DRM2 and IDirect3DRM3,
`include/d3drmobj.h`, IDirect3DRMDevice, IDirect3DRMDevice2,
IDirect3DRMDevice3, IDirect3DRMObject and IDirect3DRMObject2, and
`include/d3drmwin.h`, IDirect3DRMWinDevice. The immediate-mode
interfaces are those in `include/d3d.h`.

The first root accepts a device made by querying a surface. It clears
the output and returns E_NOINTERFACE for the same interface obtained
from a Direct3D 2 device instead. Roots 2 and 3 accept that latter
device through its Direct3D 2 interface. The query indices are Device,
Device2, Device3, Object, Object2, WinDevice and IUnknown. Each of
the seven views yields the same seven pointers, with Object equal to
Device. A missing IID leaves the sentinel untouched.

The 160 by 80 and 192 by 96 devices give back both immediate-mode
interfaces with a reference each. For the 128 by 64 surface-created
device, GetDirect3DDevice2 clears the output and returns success
from Device2 and D3DRMERR_BADVALUE from Device3. Changing the
immediate render target leaves the original dimensions in place.

Each wrapper adds two references to the original Retained Mode root
and two to the immediate device. A surface-created device gains two
target and two DirectDraw references. The Direct3D 2 cases gain one
target and three DirectDraw references. The first wrapper takes one
extra DirectDraw reference. The pair cases release the first wrapper
before the second. With two separate DirectDraw instances the first
keeps that extra reference until both wrappers are gone.

The lifetime case switches from target A to B, creates the wrapper,
then switches to C. The wrapper keeps B's size and one reference to
B until released. Its getter still returns the immediate device after
the caller releases its original reference. The HAL case repeats that
ordering on the back buffer.

The mixed cases put one device of each generation on separate
DirectDraw objects, release caller handles, then drop the newer
wrapper first. The extra reference stays with the first DirectDraw
object in either creation order. With a separate owner argument both
roots take the references on that owner. Querying the surface-created
device for Device2 fails before wrapping. A Device2 view of a third
generation device wraps through either newer root and retains the
target's Surface1 view, leaving Surface4's count alone.

The alternate third owner case repeats the separate-owner check on
the third root. The supplied owner's count goes from three to seven
and back. The device owner's count stays at two.

The draw4 cases create Surface4 directly. The first generation setup
fails before wrapping. On the newer roots the wrapper holds two
device references. When Surface1 is already held, the first interface
gains one reference. When it had no references, querying Surface1
while the wrapper exists gives one. After the wrapper is released,
a balanced count check gives zero and releasing the caller's view
returns 0xffffffff. Surface4 remains live. Fresh queries and balanced
AddRef and Release calls then give the same counts as the controls
without a wrapper. Dropping the wrapper before querying the first
interface also gives the control counts.

The texture_control and special_target cases use 128 by 128 RGB system
memory textures that are also render targets. The first query for each
texture interface selects the counter it shares. Querying Texture2 first
through Surface1 makes it use Surface1 even when later queried through
Surface4. Texture1 on that same object can use Surface4. Cases 3 and 4
query both texture interfaces through Surface1 first, then through
Surface4. Case 3 creates the target with DirectDraw4 and case 4 with
DirectDraw. Both keep the Surface1 counter in the second query. With a
wrapper, only the texture views sharing Surface1 see its offset. The runs
do not establish this rule for other surface versions or textures without
the render target capability.

The fullscreen special_target cases use Device3 on a Surface4
backbuffer. GetAttachedSurface still returns the same buffer after
wrapping. As on a standalone target, the last Release on Surface1
returns 0xffffffff after the wrapper goes. Without the wrapper, or
when releasing a fresh view afterward, it returns zero.

front-release.txt transcribes the last lines of a separate incomplete
observation. With the caller's device and backbuffer references gone,
releasing the front returned zero. The wrapper still reported 640 by
480. There was no further output before timeout, so this says nothing
about subsequent destruction. The sequence at OBSERVED_FRONT_RELEASE
is kept for inspection only. The normal probe omits that sequence.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name device-build -- cmd.exe /c "$root/fixtures/probe-d3drm-device/build.cmd"
Pop-Location
rust-dos-lock shared --name device-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/device.exe=C:\DEVICE.EXE" --run 'C:\DEVICE.EXE' --log 'C:\DEVICE.TXT' --done done --work $work --out "$build/results.txt"
```

## Devices on a surface, their end, and triangles

`onsurface.c` has CreateDeviceFromSurface of the three roots and the
functions that a device calls when it goes, and `triangles.c` has
GetTrianglesDrawn, with ReserveSpace of mesh builders. They ran on the same
machine, and use `render.c` of `fixtures/probe-d3drm-render`. The logs are
`onsurface-win98se.txt` and `triangles-win98se.txt`. `more.c`, with the log
`more-win98se.txt`, asks more of GetTrianglesDrawn. In this folder, with
MinGW-w64, and `triangles.c` and `more.c` in the same way with
`C:\TRIS.TXT` and `C:\MORE.TXT`:

```sh
i686-w64-mingw32-gcc-win32 -O1 -ffloat-store -mwindows -o "$build/onsurf.exe" onsurface.c -luuid
rust-dos-lock shared --name onsurface-probe -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/onsurf.exe=C:\ONSURF.EXE" --run 'C:\ONSURF.EXE' --log 'C:\ONSURF.TXT' --done done --work $work --out "$build/onsurf.txt"
```

CreateDeviceFromSurface:

- A surface without a depth buffer gets one of its size with 16 bits, in
  the card's memory for the HAL and in system memory for a software device.
  It stays on the surface when the device goes, except with the third
  version, which takes off the one that it made. That version's flag 1
  leaves it out, and any other flag gives 0x80070057 and leaves the output
  as it was.
- Without a GUID the device is the ramp one. An unknown one gives
  0x80004005 with the first two versions and 0x80070057 with the third.
- The third version makes a device of IDirect3D3 for the HAL and the RGB
  device, which shows in the count of the surface.
- Without a DirectDraw object or a surface it gives 0x88760315, and without
  an output 0x88760316. An error of the surface or the device is the
  answer, and the output is null.
- GetColorModel is 2 for the RGB device and 1 for the others, the HAL's
  included, also for a device made by CreateDeviceFromD3D.

Destroy callbacks:

- The last one added is called first, with the first interface of the
  device and its argument, before the device is changed. The same pair can be
  there more than once.
- DeleteDestroyCallback takes the newest of a pair, and gives 0 without
  one. Both calls give 0x88760316 for a null function.
- The device's functions are called before a viewport's of it, which
  outlives the device.
- One that deletes another from the list faults. rust-dos does what the
  calls ask for, and takes one that adds another too, which isn't in the log.

GetTrianglesDrawn:

- It counts the triangles of each group that a Render or a Tick draws, a
  face of n corners as n - 2, in every fill mode, and 2 for a texture among
  the visuals. Those that face away or are hidden count too. A mesh out of
  the view doesn't. In one that is in the view all groups count, also one
  that isn't itself. A texture beside the view counts, and one before the
  front plane or behind the back one doesn't.
- What the program draws with DrawPrimitive on the immediate mode device
  counts too, in a user visual's function and outside of a Render, also
  beside the view, and indexed ones: a strip or a fan of five vertices as 3,
  transformed or not. Lines don't, and two triangles in an execute buffer
  didn't. It is the number that GetStats gives as dwTrianglesDrawn.
- The HAL, the RGB and the ramp device count alike.
- The count belongs to the immediate mode device: a new wrapper of the
  same one goes on from it, and another immediate mode device has its own.
  Update doesn't change it.

ReserveSpace gives 0 and leaves the builder's counts as they are.
SetVertex then takes a number below the reserved ones, which rust-dos
refuses.

What rust-dos gives differs in these: the depth buffer's count has none of
the device's references, the description of a depth buffer has its pixel
format, a device of the third version has one reference less of the
immediate mode device and of the DirectDraw object, one on the ramp device
of the first version doesn't share the surface's count, and the render
states 4, 29 and 42 of a new device start as 1, 0 and 0. On Windows 42 is
ffffffff for each, and 4 and 29 are 0 and 1, but for the third version's
HAL and RGB devices, where they are 1 and 0, and two later devices with 0
and 0. GetStats has fewer triangles than GetTrianglesDrawn where some are
cut off or face away. While a program has the clip status in use, meshes out
of the view count.

Not in the logs: DrawPrimitiveVB, a device of the third version, the GUIDs
of the MMX and the reference device, and how many bits the depth buffer of a
target with 32 bits a pixel has.
