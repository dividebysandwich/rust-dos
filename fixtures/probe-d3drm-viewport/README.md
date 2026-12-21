# Retained Mode viewport creation

`view.c` exercises the Retained Mode viewport interfaces on Windows 98 SE
with DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151 in 86Box.
The declarations are in the Microsoft DirectX 7 SDK (700.1),
`include/d3drm.h`, IDirect3DRM, IDirect3DRM2 and IDirect3DRM3, and
`include/d3drmobj.h`, IDirect3DRMViewport and IDirect3DRMViewport2.

The three RGB cases use 128 by 64 system-memory surfaces. The first
takes a Direct3D device obtained from Surface1. The others use a
Direct3D 2 device, with a second wrapper around that same device. The
HAL case uses a 640 by 480 flip chain with Retained Mode 2. Like LEGO
Island, it passes the device and camera returned by the second root
interface and requests a viewport at (0, 0) covering the whole target.

`first` in the reference counts is the original root, and `root` the
calling interface. Each viewport adds two to the first root and one
to the camera. It holds no reference on the device wrapper. After the
device goes away GetDevice succeeds with a null output. The other
wrapper's viewport still returns its own device.

The query indices are Viewport, Viewport2, IUnknown, Object and
Object2. Each row labelled `query from` reports a bit per matching
pointer. Object returns the first viewport interface. Asking for
the second root interface fails without changing the sentinel.

GetCamera (25) and GetDevice (26) return one reference. `same` compares
with the camera or device passed to CreateViewport. `expected` compares
with the interface declared by the getter, Frame and Device on Viewport
or Frame3 and Device3 on Viewport2. Uniform scaling starts enabled and
projection starts at zero. This probe does no drawing.

Slots 6 and 7 store and return a 32-bit application value. It starts
at zero and both viewport interfaces and Object read the same value.
The second viewport on the same device starts at zero and takes an
independent value. Destroying it leaves the first value unchanged.

A half-sized rectangle at (4, 8) and the one-pixel bottom right
corner succeed. The same offset with the full dimensions returns
0x88760316 and clears the output. A zero width or height on its own
is accepted and reads back as zero. Sizes in this log are decimal
width and height separated by the letter x.

The edge rows vary one axis at a time. Moving the full rectangle one
pixel right or down fails with 0x88760316 and clears the output. A zero
extent fits at the endpoint of that axis but fails one pixel beyond it.
A rectangle with both extents zero succeeds at both corners. For each
successful call the next row gives the reported origin and size. These
tests use a live camera and device throughout.

In an x86 Visual Studio developer shell, set `$root` to the checkout,
`$build` to an empty build folder, `$image` to the reference disk,
`$box` to 86Box and `$work` to a new private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name view-build -- cmd.exe /c "$root/fixtures/probe-d3drm-viewport/build.cmd"
Pop-Location
rust-dos-lock shared --name view-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/view.exe=C:\VIEW.EXE" --run 'C:\VIEW.EXE' --log 'C:\VIEW.TXT' --done done --work $work --out "$build/results.txt"
```

For the separate emulator restore check, compile with
`/DVIEW_RESTORE`. This adds two waits of ten seconds in the first
exercise, one with the device and camera alive before CreateViewport
and one with the viewport alive before its first interface query.
The ordinary reference run omits both waits.

## Viewport destruction notifications

Compile in the same shell with `/DVIEW_CALLBACK` for `callbacks-win98se.txt`.
The SDK's `d3drmobj.h` declares D3DRMOBJECTCALLBACK as a cdecl function
taking an Object pointer and caller data. The registrations through
Viewport and Viewport2 share one list. They do not retain the viewport.
On final release through Viewport2, each callback gets the first
interface pointer. For both hardware and software devices with the
second root interface the most recent registration runs first.

The first root case deletes key 10 via the other view. The third root
case deletes key 20 twice, both times successfully. In both cases only
the remaining registration runs. These are non-reentrant controls for
the viewport methods, without testing Object2's separate slots.

Add `/DVIEW_DUPLICATE` to `/DVIEW_CALLBACK` to produce
`callbacks-duplicate-win98se.txt`. The two registrations through
Viewport use the same function and argument. One deletion through
Viewport2 leaves one notification at final release, on each device.

Combining `/DVIEW_CALLBACK` with `/DVIEW_RESTORE` adds ten-second pauses
before registration, after removal and inside the first notification
for key 20. This permits testing an already mapped DLL, a live
registration and the callback's return across save and load.

## Viewport clipping distances and field

Set the MSVC environment variable `CL=/arch:IA32 /DVIEW_DEPTH`
for the build above. The IA32 target uses x87 floating point on the
reference CPU. This test uses only the full-screen HAL case, with
a 16-bit depth surface attached to the back buffer, quality 0x89
and dithering off. The SDK's `d3drmobj.h` declares SetFront,
SetBack and SetField with D3DVALUE arguments on both views.
The three getters return D3DVALUE, a float in `d3dtypes.h`.

Compare `depth-win98se.txt`. The getters return front 1, back 100
and field 0.5 initially. The first view sets 0.1, 250 and 0.75
respectively. The second view sees the same settings. It then
sets 2, 500 and 1.25, with the first view reporting each change.
The output records float bits in hexadecimal. The base case checks ordinary
positive settings with the front plane closer than the back plane.
It does not exercise drawing or geometry clipping.

Add `/DVIEW_RESTORE` for two ten-second waits in the emulator,
one before the initial getters and one after the first three setters.

For an emulator lifetime check, add `/DVIEW_SECOND_RELEASE` to
`/DVIEW_DEPTH`. This drops the last reference through Viewport2
instead of Viewport and logs its return value.

Add `/DVIEW_RANGE` to `/DVIEW_DEPTH` for `depth-range-win98se.txt`.
The DirectX 3 Retained Mode Reference, IDirect3DRMViewport::SetFront
and SetField, specifies D3DRMERR_BADVALUE for nonpositive values.
The 700.1 SDK `d3drm.h` defines that error as MAKE_DDHRESULT(790),
distinct from BADOBJECT (781).

Both 0 and -1 return 0x88760316 for front and field. With front 2,
setting back to 2, 1, 0 or -1 gives the same error. All three
readbacks stay unchanged after each failure. Setting back to 10 then
succeeds. Setting front to 10 and then 12 also succeeds and leaves
back at 10. The probe resets front to 1 without rendering.

Add `/DVIEW_SPECIAL` to `/DVIEW_DEPTH` for `depth-special-win98se.txt`.
A second viewport on the same HAL device and camera starts with the
defaults. Changing it to 3, 300 and 1.5 leaves the first viewport at
2, 500 and 1.25, including after releasing the second viewport.
A cdecl destroy callback receives the second viewport's pointer and
reads its settings as 3, 300 and 1.5 during final release.

For each setter, the quiet NaN (0x7fc00000) and negative infinity
return 0x88760316 and leave the settings unchanged. Positive infinity
succeeds and reads back as 0x7f800000. Setting back to 200 after the
rejected front NaN succeeds. Setting back to 100 after the accepted
infinite front fails. Setting back to positive infinity with that
same front also fails, leaving back at 200. This control does not
render or test other NaN encodings.
