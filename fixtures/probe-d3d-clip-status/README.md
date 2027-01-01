# What Direct3D's clip status holds

`CLIPSTAT.EXE` shows what `GetClipStatus` gives after `SetClipStatus`,
draws, `ProcessVertices` and execute buffers. Issues #2905, #2888, #2907
and #2908.

It runs one list of cases on `IDirect3DDevice2`, `IDirect3DDevice3` and
`IDirect3DDevice7`, on Direct3D's RGB device and on the card's HAL device,
without a depth buffer and with one of 16 bits. All matrices are the
identity and the viewport is all of a 64x64 target, so a vertex's position
is its clip position with a w of 1. Each case sets the clip status, makes
its calls and logs the result: `f` is `dwFlags`, `s` is `dwStatus`, then
the least and the greatest x and y. `z - -` says that `GetClipStatus` left
`dvMinZ` and `dvMaxZ` as they were. `big` is the 1000000 that a case sets
for an empty rectangle. `ex` lines are execute buffers, with what
`GetExecuteData` gives and then the device's own clip status.

The shapes are triangles inside the view volume (`in`, `frac`), outside of
one side or two (`left`, `lefttop`), across a side (`xleft`, `xboth`,
`xfront`) and with corners on the edges (`edge`). `rhw` ones have
transformed vertices. `w` cases have a projection of their own, with
corners behind the eye.

After that list come eight others without a depth buffer, each in a
process of its own. Lists 1 to 6 make one call on a new device before
anything sets or reads its clip status. List 7 has the other draw calls,
draws from vertex buffers, far corners, a smaller viewport and
D3DRENDERSTATE_CLIPPING off, and list 8 has more indexed draws and clip
planes. Their `pixels` lines say how many of the target's pixels a
triangle drew.

## Running it

In WSL or on Linux:

    i686-w64-mingw32-gcc-win32 -O1 -o clipstat.exe clipstat.c \
        -lddraw -ldxguid -static -static-libgcc

From the repository's root, with the images that `docs/real-behaviour.md`
describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'clipstat.exe=C:\PRB\CLIPSTAT.EXE' \
        --run 'C:\PRB\CLIPSTAT.EXE' --log 'C:\PRB\CLIPSTAT.TXT' \
        --done done --timeout 900 --out OUT --work WORK

- `results-win98se-dx7-86box.txt`: Windows 98 SE with DirectX 7.0 and
  3dfx's driver 4.12.01.0666 on a Voodoo3.
- `results-win98se-dx61-86box.txt`: the same card with DirectX 6.1, which
  has no `IDirect3DDevice7`, and 3dfx's driver 4.11.01.1151. That driver
  faults on the HAL device 2 and 3 once the program sets
  D3DRENDERSTATE_EXTENTS, which DirectX 6.1 doesn't have, or, in
  lists 7 and 8, turns D3DRENDERSTATE_CLIPPING off, which it doesn't have
  either, so the cases after those are missing there.
- `results-win98se-dx7-640-86box.txt`: the first system again, built with
  `-DSIDE=640` for a target of 640x640. It runs the RGB devices only.
- `results-rust-dos.txt`: rust-dos with a Voodoo3 (`svga_voodoo3`).

## What it shows

The two runtimes agree wherever both have a result, but for the `pixels` of
the HAL device. Those vary from run to run in 86Box, whose card may still be
drawing when the target is locked, so only the RGB device's count.

- A new device has a status of 01FFF000h (D3DSTATUS_DEFAULT) and a rectangle
  from 2048 to 0, and draws, `ProcessVertices` and execute buffers change
  them from the first one on (lists 1 to 6).
- `GetClipStatus` gives `dwFlags` 2 (D3DCLIPSTATUS_EXTENTS2) whatever the
  program set or passed, and doesn't write `dvMinZ` and `dvMaxZ`.
- `SetClipStatus` takes the status with bit 0 of `dwFlags` and the rectangle
  with bit 1. `IDirect3DDevice3` and `IDirect3DDevice7` refuse bit 2 with
  DDERR_INVALIDPARAMS, and `IDirect3DDevice2` takes the rectangle with it.
  The bits above are passed over.
- A draw ORs the bits of the sides that any vertex is outside of into the
  union, and ANDs those that all are outside of into the intersection. The
  vertices of an indexed draw that no index names count too. It leaves
  D3DSTATUS_ZNOTVISIBLE as it is, with every depth test tried. The strided
  draws, and `Begin` to `End`, are the same.
- Transformed vertices have bits by the viewport's four sides, where the
  right and the bottom edge are outside, and none for their depth.
- Before Direct3D 7, D3DDP_DONOTCLIP turns clipping off, and
  D3DRENDERSTATE_CLIPPING does nothing. In Direct3D 7 it is the other way
  round. That goes for what is drawn too: a triangle to transform behind the
  far plane shows only with clipping off (`pixels`), and one of transformed
  vertices always (at a depth of 2, with the depth test off). Without
  clipping, the vertices to transform count as inside and transformed ones
  change nothing in the status.
- `IDirect3DDevice7`'s draws of triangles to transform are an exception,
  where they have no indices. On the HAL device they leave no intersection
  bit, whatever the vertices. On the RGB device they leave those of the four
  sides, but none once a vertex is past the near or far plane or one of the
  user's planes. With indices they leave the vertices' own (`indexed`,
  `strided indexed`, `src vb`; lists of triangles, without a user's plane).
- The rectangle grows by each draw, except with D3DDP_DONOTUPDATEEXTENTS
  before Direct3D 7, and in Direct3D 7 only with D3DRENDERSTATE_EXTENTS on.
  A draw of vertices to transform then widens all of it by a pixel on each
  side, at 64, 40 and 640 pixels of viewport alike, and moves a side that
  passes the viewport's edge back to it: its least x is never left of the
  viewport, and its greatest never right of it. One draw outside of the left
  edge from an empty rectangle gives 0 to -31.
- A vertex that is cut away counts with the corners that the cut makes in
  its place, in the viewport: those past the near and far planes and the
  user's planes, and on the HAL device, which reports no guard band, those
  past the sides too. The RGB devices cut at a guard band of their own, of
  4096 pixels in Direct3D 7 and of 32768 before, which `IDirect3DDevice2`
  doesn't report (`band`).
- `ProcessVertices` changes the status with D3DVOP_CLIP and the rectangle
  with D3DVOP_EXTENTS, whatever the render states say. Without D3DVOP_CLIP
  every vertex counts in the rectangle, one behind the eye where the
  division by its w puts it. `ProcessVerticesStrided` is the same.
- A draw of the transformed vertices from the buffer leaves the status. It
  grows the rectangle by the corners of its cuts alone, if they were
  processed with D3DVOP_CLIP, and doesn't widen it (`vb`).
- An execute buffer uses the device's clip status. The one that
  `SetExecuteData` gives is ignored, SETSTATUS sets the device's,
  BRANCHFORWARD tests it, and `GetExecuteData` gives it after the Execute.
  The rectangle is then in the nearest whole numbers, a half going to the
  even one, and widened once more: 14.5 to 50.5 gives 13 to 51, and 15.5 to
  49.5 gives 15 to 51 on the RGB device. Two PROCESSVERTICES grow one
  rectangle. D3DPROCESSVERTICES_COPY takes its vertices as inside, whatever
  side they are past, and doesn't widen the rectangle.

## Where rust-dos differs

These lines of `results-rust-dos.txt` differ from DirectX 7's:

- **`IDirect3DDevice7`'s draws without indices, the union bits only.**
  DirectX 7 mixes in bits that the vertices don't have. On the RGB device a
  triangle in front of the near plane gives 18h, one behind the far plane
  38h, and with D3DRENDERSTATE_EXTENTS on that one gives 20h. On the HAL
  device each draw's union keeps the bits of the draws before it, over a
  `SetClipStatus` between them. The same triangle gives different bits in
  different places of the list, so rust-dos gives the bits of the vertices,
  as the other two interfaces and `ProcessVertices` do.
- **`left, one in front, EXTENTS on` on `IDirect3DDevice7`'s RGB device.**
  Without indices, DirectX 7 leaves all three vertices out of the rectangle.
  With indices, and in rust-dos either way, the two that are behind the near
  plane count.
- **`draw vb in+in made without CLIP` on the HAL device.** DirectX 7 adds 64
  to 64 and 0 to 0, which no vertex has. The same draw in list 7 (`vb in
  twice, no CLIP`) adds nothing, as rust-dos does.
- **One corner on a half on the HAL device.** `TRANSFORM half` and
  `TRANSFORMLIGHT half` give 14 for a least x that the log has as 14.50. The
  same instructions on the RGB device give 13, and `COPY half` gives what
  rounding to the even number gives, so the HAL's number is taken to be a
  little over 14.5. rust-dos gives 13 on both.
- **Lists 1 to 6.** rust-dos counts a device's draws and `ProcessVertices`
  only once the program has called `SetClipStatus` or `GetClipStatus`, so
  that programs which never do don't pay for it. A draw that isn't counted
  takes the intersection bits away, and its union bits and extents are
  missing. Execute buffers always count in the status, and in the rectangle
  from the first instruction with D3DPROCESSVERTICES_UPDATEEXTENTS on, or
  once the program has called one of the two.
- **`pixels` of `rhw back`.** With clipping on, rust-dos cuts transformed
  vertices at the depths 0 and 1 and draws nothing (#5757). It draws them
  where the program set D3DRENDERSTATE_CLIPPING off or D3DDP_DONOTCLIP,
  whichever the version goes by.
- **The number of `pixels` on the RGB devices.** A triangle shows in the
  same cases but for `rhw back`, with other pixels on its edges: 496 in
  place of 528 or 512, and as the HAL device's.
- **`band` on the RGB devices.** rust-dos doesn't cut at their guard band,
  so a corner thousands of pixels out counts where it is, and it reports no
  guard band for them (#3592).
