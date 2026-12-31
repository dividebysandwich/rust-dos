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
transformed vertices.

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
  D3DRENDERSTATE_EXTENTS, which DirectX 6.1 doesn't have, so the cases
  after it are missing there.
- `results-win98se-dx7-640-86box.txt`: the first system again, built with
  `-DSIDE=640` for a target of 640x640. It runs the RGB devices only.
- `results-rust-dos.txt`: rust-dos with a Voodoo3 (`svga_voodoo3`).

## What it shows

The two runtimes agree wherever both have a result.

- A new device has a status of 01FFF000h (D3DSTATUS_DEFAULT) and a
  rectangle from 2048 to 0.
- `GetClipStatus` gives `dwFlags` 2 (D3DCLIPSTATUS_EXTENTS2) whatever the
  program set or passed, and doesn't write `dvMinZ` and `dvMaxZ`.
- `SetClipStatus` takes the status with bit 0 of `dwFlags` and the
  rectangle with bit 1. `IDirect3DDevice3` of both and
  `IDirect3DDevice7` refuse flags of 4 and up with DDERR_INVALIDPARAMS.
  `IDirect3DDevice2` of both takes the rectangle with bit 2 too.
- A draw ORs the bits of the sides that any vertex is outside of into the
  union, and ANDs those that all are outside of into the intersection. It
  leaves D3DSTATUS_ZNOTVISIBLE as it is, with every depth test tried.
  With D3DDP_DONOTCLIP or D3DRENDERSTATE_CLIPPING off the vertices to
  transform count as inside.
- Transformed vertices have bits by the viewport's four sides, where the
  right and the bottom edge are outside, and none for their depth. Without
  clipping they change nothing.
- The rectangle grows by each draw, except with D3DDP_DONOTUPDATEEXTENTS
  before Direct3D 7, and in Direct3D 7 only with D3DRENDERSTATE_EXTENTS
  on. A draw of vertices to transform then widens all of it by a pixel on
  each side, at 64, 40 and 640 pixels of viewport alike, and moves a side
  that passes the viewport's edge back to it: its least x is never left of
  the viewport, and its greatest never right of it. One draw outside of
  the left edge from an empty rectangle gives 0 to -31.
- A vertex that is cut away counts with the corners that the cut makes in
  its place: those in front of and behind the view volume, and on the HAL
  device, which reports no guard band, those past the sides too.
- `ProcessVertices` changes the status with D3DVOP_CLIP and the rectangle
  with D3DVOP_EXTENTS, whatever the render states say. A draw of the
  transformed vertices from the buffer then changes neither.
- An execute buffer uses the device's clip status. The one that
  `SetExecuteData` gives is ignored, SETSTATUS sets the device's,
  BRANCHFORWARD tests it, and `GetExecuteData` gives it after the Execute.
  The rectangle is then in the nearest whole numbers, a half going to the
  even one, and widened once more: 14.5 to 50.5 gives 13 to 51, and 15.5
  to 49.5 gives 15 to 51 on the RGB device. Two PROCESSVERTICES grow one
  rectangle. D3DPROCESSVERTICES_COPY takes its vertices as inside,
  whatever side they are past, and doesn't widen the rectangle.

## Where rust-dos differs

In `results-rust-dos.txt`, `IDirect3DDevice2` gives what DirectX 7 gives
in every line but one kind on the HAL device, and so do all RGB devices
but `IDirect3DDevice7`'s. These lines differ:

- **`IDirect3DDevice7`'s own draws, the status only.** DirectX 7 mixes in
  bits that the vertices don't have. On the RGB device a triangle in front
  of the near plane gives 18h, one behind the far plane 38h, and with
  D3DRENDERSTATE_EXTENTS on that one gives 20h; none of them leaves the
  intersection bits. On the HAL device each draw's union keeps the bits of
  the draws before it, over a `SetClipStatus` between them, and the
  intersection is 0. The same triangle gives different bits in different
  places of the list, so nothing can be told from them, and rust-dos gives
  the bits of the vertices, as the other two interfaces and
  `IDirect3DDevice7`'s `ProcessVertices` do.
- **Three draws of a buffer's transformed vertices on the HAL device.**
  DirectX 7 adds rectangles that no vertex or cut has (one x 0 to 0, y 37.33
  to 48). rust-dos adds nothing, as the RGB device does.

- **One corner on a half on the HAL device.** `TRANSFORM half` and
  `TRANSFORMLIGHT half` give 14 for a least x that the log has as 14.50.
  The same instructions on the RGB device give 13, and `COPY half` gives
  what rounding to the even number gives, so the HAL's number is taken to
  be a little over 14.5. rust-dos gives 13 on both.

Two things that the list doesn't show, because each case sets the clip
status first or asks for the extents:

- rust-dos counts a device's draws and `ProcessVertices` only once the
  program has called `SetClipStatus` or `GetClipStatus`, so that programs
  which never do don't pay for it. A draw that isn't counted takes the
  intersection bits away, and its union bits and extents are missing.
  Execute buffers always count in the status.
- An execute buffer grows the rectangle only from an instruction with
  D3DPROCESSVERTICES_UPDATEEXTENTS on, until the program has called one of
  the two. DirectX 7 grows it without the flag.
