# Retained Mode frame identity and ownership

The helper creates three generations of frames through each root
interface on Windows 98 SE. See Microsoft DirectX 7 SDK (700.1),
`include/d3drm.h`, IDirect3DRM, IDirect3DRM2 and IDirect3DRM3 for the
CreateFrame signatures, and `include/d3drmobj.h`, IDirect3DRMFrame,
IDirect3DRMFrame2, IDirect3DRMFrame3, IDirect3DRMObject and
IDirect3DRMObject2 for the interface IDs and vtable slots.

The query indices are Frame, Frame2, Frame3, Object, Visual, Object2
and IUnknown, in that order. The alias is the earliest equal pointer.
The helper checks all 49 pairs against the initial pointers. A missing
IID leaves the sentinel unchanged. AddRef returns two through each
view. The balancing Release through the next view returns one.

A frame keeps its child alive. Releasing the parent leaves an externally
held child as its own scene. GetParent and GetScene return Frame on
the first two interfaces and Frame3 on the third. The sibling case holds
two separate trees, then drops the children's external references
before the parent.

The final case uses two Direct3DRMCreate instances. Each frame adds
one reference to its creating instance's first interface. The first
live frame takes one additional reference that lasts until all frames
are gone. The two counts are three and two with separate scenes or a
parent in the first scene and its child made by the second instance.
After the parent is released the counts are two and two. Once both
frames are gone, creating a frame with the second instance instead
gives counts of one and three.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name frame-build -- cmd.exe /c "$root/fixtures/probe-d3drm-frames/build.cmd"
Pop-Location
rust-dos-lock shared --name frame-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/frame.exe=C:\FRAME.EXE" --run 'C:\FRAME.EXE' --log 'C:\FRAME.TXT' --done done --work $work --out "$build/results.txt"
```

## Retained Mode frame lights

Set the MSVC environment variable `CL=/arch:IA32 /DFRAME_LIGHT` for
the same build. Use Windows 98 SE with DirectX 6.1 and the Voodoo3
3000 PCI driver 4.11.01.1151. Add `--set Video.gfxcard=voodoo3_3k_pci`
to the reference command. Compare with `light-win98se.txt`.

Each root creates a frame and a white type 1 light through CreateLightRGB.
The first root interface gains one reference for the light. The query
indices are Object, Visual, Object2 and IUnknown. Object returns the
light pointer. Visual fails with 0x80040111. Object2 and IUnknown both
succeed with pointers different from the light pointer.

AddLight leaves the frame count at one and takes a reference to the
light. Dropping the caller's light reference leaves one until the frame
is released. Dropping the frame first leaves the caller's reference.

The multiple case attaches a white light twice to frame A, adds a red
light to A and then attaches the white light to B. Each AddLight
succeeds and reports a light count of two. Releasing A drops the red
light count to one and leaves white at two. Releasing B drops white
to one too. The caller then releases both lights.

For an emulator restore check, add `/DFRAME_RESTORE` to that build.
Two ten-second waits in the first case bracket light creation and
attachment. The first leaves a live frame before CreateLightRGB.
The second leaves the attached light and both caller references live.

Add `/DFRAME_LIGHT_ID` to `/DFRAME_LIGHT` for `light-id-win98se.txt`.
The ABI reference for IDirect3DRMLight is MinGW-w64's
`mingw-w64-headers/include/d3drmobj.h`, Git blob
`f37b0f38bb3825537cc6da50cb31b7447775d0b6`. GetColor and GetType use
slots 26 and 27. The identity rows use Light, Object, Object2 and
IUnknown in that order. Each alias is the earliest equal pointer.
The low four bits in each match mask compare a query from that view
with each of those four pointers. The Visual query starts with the
original pointer in its output and leaves it there on failure.

Both constructors give type 1 red as 0xffff0000. The type 0 RGB
components 0.5, 0.25 and 0.75 give 0xff7f3fbf. The packed input
0x407f3fbf gives the same opaque result. Both red lights attach to
one frame, retain distinct identities and have one remaining caller
reference each when that frame is released.
