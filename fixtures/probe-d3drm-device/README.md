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
