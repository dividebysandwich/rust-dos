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

For the native membership check add `/DFRAME_LIGHT_LIST` to the build
with both `/DFRAME_LIGHT` and `/DFRAME_LIGHT_ID`. Compare with
`light-list-win98se.txt`. This variant uses GetLights on Windows to
inspect ownership. It releases each element and the array before
measuring reference counts. GetLights itself is outside the built-in
implementation tested here.

For each of the three root versions the two constructors separately
raise the first root's count from one to two for the lifetime of the
light. Types 0 through 4 read back unchanged. RGB (0, 1, 0.5) gives
0xff00ff7f. Packed 0x0000ff00 gives 0xff00ff00. The unrelated GUID from
the frame check returns 0x80040111 without changing the output pointer.
The RGB observations cover ordinary normalized components only.

Transferring a light between two frames leaves the old list empty.
Dropping the new frame first releases the attachment. In the parent and
child cases a duplicate attachment and a second light leave one entry
for each light on the parent. After transfer only the child lists the
first light. When the parent releases its last reference to the child,
both attachment references disappear unless the caller kept the child.
In that case the child keeps the transferred light until its own last
release.

The cross cases use two distinct Direct3DRMCreate roots. Both frames
use the original frame interface. The first root creates the light and
the first frame. Moving the light to the second root's frame leaves
only that frame listing it. Attachment leaves root counts at four and
two. Releasing the first frame first leaves two references to the light.
Releasing the destination first leaves one. After both frames release,
the light still holds its creating root until its own last release.

## Frame transforms

Use `CL=/arch:IA32 /DFRAME_TRANSFORM` for `transform-win98se.txt`. Add
`/DFRAME_RELATIVE` for `relative-win98se.txt` or `/DFRAME_CHAIN` for
`chain-win98se.txt`. Use the same Windows 98 SE DirectX 6.1 and Voodoo3
setup described above. Each run repeats the calls through all three
root versions. Each successful read prints four rows of float bits.

For the ABI see MinGW-w64's d3drmobj.h identified above, interface
methods AddTransform (slot 14) and GetTransform (slot 29). Frame3
takes a reference frame before the output matrix. D3DRMCOMBINETYPE
is in `mingw-w64-headers/include/d3drmdef.h`, Git blob
`aa77c2c5a730a8ebce7e7a617176aadb7f76ec5a`.

The initial matrix is identity. With row vectors, REPLACE (0) sets
the local matrix. BEFORE (1) puts the input on its left, AFTER (2) on
its right. Scaling the translated frame by (2, 3, 4) leaves (3, -4, 5)
for BEFORE and gives (6, -12, 20) for AFTER.

Frame and Frame2 return the local matrix. Frame3 with no reference
returns the world matrix. With the parent as reference it returns the
local matrix. With the frame itself it returns 0x88760316. For the
other tested references the result is the inverse of the reference's
world matrix times the target's world matrix. The sibling, grandparent
and separate tree cases distinguish this order. The matrices here
are nonsingular affine transforms.

The chain changes a parent's transform after reading one branch but
before reading the other. When the parent dies, both surviving children
keep their composed world matrices. The local matrix is still available
through Frame. A new REPLACE on a detached frame sets its world matrix.

A second chain leaves both the grandchild and a later child untouched.
It releases the intermediate first, then the root. Both survivors
retain the composed world matrix. Compare local matrices numerically.
The detached grandchild has a Y translation of 0x33000000 (about
0.00000003) where it started at zero. In the relative case, one
detached local element changes from positive zero to negative zero.
The edge cases below show where these come from.

Add `/DFRAME_DETACH` to the basic transform build for
`detach-win98se.txt`. This variant initializes every element of
the result to 1.0 and prints it even on error. The self-reference
error leaves the output untouched. AFTER and BEFORE on a surviving
child combine with the local transform. Both its local and world
reads then give the combined matrix. A combine value of 3 succeeds
without changing the translated frame.

For two independent frames a reference with zero Z scale gives the
target's world transform. So does one with zero X scale, translation
and unequal Y and Z scales. References across two Direct3DRMCreate
roots follow the same inverse order as the earlier separate trees.

Add `/DFRAME_EDGES` to the basic transform build for
`edges-win98se.txt`. Every read starts from a matrix of ones and is
printed even on error. `local`, `second` and `world` are the reads
through Frame, Frame2 and Frame3 with a null reference.

- On a child of a moved and scaled root, BEFORE and AFTER combine with
  the local matrix. The world matrix follows from the parent's.
- The combine values 3, 4, 5, 100, 0x7fffffff, 0x80000000 and
  0xffffffff succeed and change nothing.
- A matrix whose last column isn't (0, 0, 0, 1) is refused with
  0x88760316 by every combine value tried (0 to 3), as is a null
  matrix (0 to 4). The frame keeps its matrix.
- GetTransform with a null output returns 0 from Frame and Frame2, and
  0x80070057 from Frame3 (tried with a null reference). The log ends
  after the first two, for a reason the probe doesn't show. Run the
  helper with `--settle 45` instead of `--done done`.
- A relative read uses a general inverse. The tilted reference under an
  unevenly scaled parent has axes that aren't perpendicular.
- A reference whose own inverse existed before its parent collapsed
  gives the target's world matrix, here a child whose local matrix is
  another one. A collapsed parent as the reference still gives the
  child's local matrix.
- References scaled by 0.01 down to 1e-14 have an inverse, and one
  scaled by 1e-16 counts as collapsed. At 1e-14 the result is 0.05%
  off, which a determinant rounded to a single gives.
- A child that outlives its parent gets a new local matrix: its world
  matrix times the inverse of the parent's, or its world matrix alone
  after a collapsed parent, which leaves the child flat. The next
  BEFORE or AFTER starts from that one. Rounding only the sum of each
  entry gives the three detached local matrices in these logs bit for
  bit, but for the sign of one zero.

Add `/DFRAME_OUTLIVED` to those two for `outlived-win98se.txt`, with
`--settle 45` again. After the edge cases of the first root interface it
adds these, and ends at the second null output, before the other two
root interfaces. The log doesn't show why. Two runs wrote it: one of a
source with more calls after that output, then one of this source.

- A relative read uses the place in the scene of a child that outlived
  its parent, as the reference and as the target.
- A combine value of 3 on such a child does change something: its place
  in the scene becomes its local matrix. The local matrix stays. The
  second value, 0xffffffff, follows on the same child, so the log doesn't
  show whether it does the same.
- The last column has to be exactly (0, 0, 0, 1) in every row. Corners
  one and two units in the last place off are refused, and so is the
  smallest denormal in place of a zero. A negative zero is taken in the
  first three rows. The third row's reads back as a positive one, and the
  others weren't read back.

For a restore check, add `/DFRAME_RESTORE` to the basic transform
build. The first run through the helper waits ten seconds before the
default read, then ten more after replacing both frame matrices.
