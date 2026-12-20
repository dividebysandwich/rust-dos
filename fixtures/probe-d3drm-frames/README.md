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
