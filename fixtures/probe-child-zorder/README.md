# Child window SetWindowPos z-order invalidation on Windows 98 SE

This probe is for #4292. In Air Warrior II, the Mission Briefing Room map
overlay is a child dialog (`WS_CHILD | WS_VISIBLE | WS_BORDER | DS_SETFONT`,
without `WS_CLIPSIBLINGS`) that is a sibling of the MDI client window.
Inside its `WM_PAINT` handler, between `BeginPaint` and `EndPaint`, it calls
`SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE)`,
`BitBlt`s the map onto the MDI view, and calls
`SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE)`.
On the built-in Windows, raising the child dialog back to `HWND_TOP`
invalidated it and immediately ran `RedrawWindow(..., RDW_ERASENOW)` after
`DispatchMessageA(WM_PAINT)`, erasing the map to solid grey and looping
`WM_PAINT` at ~105 Hz. This probe asks Windows 98 SE what child z-order
restacking and `InvalidateRect` during `WM_PAINT` do.

`czprb.c` creates a 400x300 parent window `P` with two overlapping child
windows: `A` (`WS_CHILD | WS_VISIBLE | WS_BORDER`, 200x160 at 40,40) and
`B` (`WS_CHILD | WS_VISIBLE`, 360x240 at 0,0). For each style combination
(`C1` through `C7`, including `C3b` and `C5b`), it validates all windows,
drains the queue, and tests:

1. `SetWindowPos(A, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE)`:
   logs `GetUpdateRect` for `P`, `A`, and `B` and the resulting
   `WM_NCPAINT`, `WM_ERASEBKGND`, and `WM_PAINT` messages.
2. `SetWindowPos(A, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE)`:
   logs the same.
3. Invalidating `A` with `bErase = FALSE` while `A`'s `WM_PAINT` calls
   `BeginPaint`, `SetWindowPos(A, HWND_BOTTOM)`, `SetWindowPos(A, HWND_TOP)`,
   and `EndPaint` (capped at 3 iterations): logs the messages, paint count,
   and remaining update rectangles.

The style combinations are:

- `C1`: `P=0`, `A=0`, `B=WS_CLIPSIBLINGS | WS_CLIPCHILDREN` (Air Warrior II)
- `C2`: `P=WS_CLIPCHILDREN`, `A=0`, `B=WS_CLIPSIBLINGS | WS_CLIPCHILDREN`
- `C3`: `P=0`, `A=WS_CLIPSIBLINGS`, `B=WS_CLIPSIBLINGS | WS_CLIPCHILDREN`
- `C3b`: `P=WS_CLIPCHILDREN`, `A=WS_CLIPSIBLINGS`,
  `B=WS_CLIPSIBLINGS | WS_CLIPCHILDREN`
- `C4`: `P=0`, `A=0`, `B=0`
- `C5`: `P=0`, `A=WS_CLIPSIBLINGS`, `B=0`
- `C5b`: `P=WS_CLIPCHILDREN`, `A=WS_CLIPSIBLINGS`, `B=0`
- `C6`: `P=0`, `A=0`, `B=WS_EX_TRANSPARENT`
- `C7`: `P=0`, `A=WS_CLIPSIBLINGS`, `B=WS_EX_TRANSPARENT`

Additional geometry, `WM_PAINT`, and hierarchy cases follow:

- `C3p`, `C3bp`, `C3no`: partial overlap (`A` at 40,40..240,200, `B` at
  120,80..360,240) with `P=0` and `P=WS_CLIPCHILDREN`, and non-overlapping
  siblings (`A` at 10,10..100,100, `B` at 150,10..250,100).
- `C8`: `A`'s `WM_PAINT` calls `BeginPaint`, `InvalidateRect(A, NULL, TRUE)`,
  and `EndPaint`.
- `C8a1`, `C8a2`: `WM_PAINT` returns 0 without calling `BeginPaint` or
  `ValidateRect`, with `RDW_ERASE` (`C8a1`) and `RDW_FRAME | RDW_ERASE`
  (`C8a2`).
- `C8b`: `WM_PAINT` calls `ValidateRect(A, NULL)` without `BeginPaint`,
  with `RDW_FRAME | RDW_ERASE`.
- `C8c`: `WM_PAINT` calls `BeginPaint`, `RedrawWindow(RDW_INVALIDATE |
  RDW_FRAME | RDW_ERASE)`, and `EndPaint`.
- `C8d`: `WM_PAINT` calls `BeginPaint`, `EndPaint`, then
  `InvalidateRect(A, NULL, TRUE)`.
- `C8e`: `A` subclassed via `CallWindowProcA`, handler calls `BeginPaint`,
  `InvalidateRect(A, NULL, TRUE)`, and `EndPaint`.
- `C8f`: direct `CallWindowProcA(wnd_proc, A, WM_PAINT, 0, 0)` without
  `BeginPaint`.
- `C8g`: `UpdateWindow(A)` where `WM_PAINT` calls `BeginPaint`,
  `InvalidateRect(A, NULL, TRUE)`, and `EndPaint`.
- `C9`: Two overlapping top-level windows `T1` and `T2` restacked with
  `HWND_BOTTOM` and `HWND_TOP`.
- `C10`: `A` and `B` with `WS_CLIPSIBLINGS` extending above `P`'s client top
  (`y = -15`) into `P`'s non-client top frame.
- `C11`: Restacked child `A` with `WS_CLIPSIBLINGS | WS_EX_TRANSPARENT` over
  opaque `B` (`WS_CLIPSIBLINGS`).
- `C12`: Three siblings under `P=WS_CLIPCHILDREN`: `T` (`WS_EX_TRANSPARENT`,
  no `WS_CLIPSIBLINGS`) above `A` (`WS_CLIPSIBLINGS`) above `B`
  (`WS_CLIPSIBLINGS`).
- `C13`: Grandchild `G` inside `B` (`WS_CLIPSIBLINGS | WS_CLIPCHILDREN`)
  under `P=WS_CLIPCHILDREN` when `A` lowers to `HWND_BOTTOM`.
- `C14`: `WS_POPUP` window reparented into `P` via `SetParent`
  (`CreateWindowExA` automatically sets `WS_CLIPSIBLINGS` on `WS_POPUP`).
- `C15`: `BringWindowToTop` and `DeferWindowPos` on a child `A` without
  `WS_CLIPSIBLINGS`.

It writes `C:\CZPRB\CZPRB.TXT`. `build.cmd` builds `CZPRB.EXE` with Visual
Studio 2019's x86 compiler without the C runtime and sets subsystem 4.0.

## The runs

Windows 98 SE (`GetVersion C0000A04`) ran in 86Box 6.0 through
`tools/guest_probe.py` on its standard Windows machine, from a copy of an
installed disk image. Its log is `results-win98se-86box.txt`. The built-in
Windows of main (`c054321da`) ran the same program; its log is
`results-rust-dos-main.txt`.

## Results on Windows 98 SE

- **Child without `WS_CLIPSIBLINGS` (`C1`, `C2`, `C4`, `C6`, `C15`)**:
  `SetWindowPos(A, HWND_BOTTOM)`, `SetWindowPos(A, HWND_TOP)`,
  `BringWindowToTop(A)`, and `DeferWindowPos` in place invalidate none of
  `P`, `A`, or `B`. Restacking `HWND_BOTTOM` then `HWND_TOP` inside
  `WM_PAINT` paints once (`a_paint_count=1`) with no `WM_NCPAINT` or
  `WM_ERASEBKGND`.
- **Child with `WS_CLIPSIBLINGS` and opaque sibling (`C3`, `C3b`, `C5`,
  `C5b`, `C3p`, `C3bp`, `C3no`, `C10`, `C11`, `C12`, `C13`, `C14`)**:
  - Invalidation is restricted to the overlapping region clipped to `P`'s
    client area (`C3p`, `C3bp`, `C3no`, `C10`).
  - When `P` lacks `WS_CLIPCHILDREN` (`C3`, `C5`, `C3p`, `C10`, `C11`,
    `C14`), both `HWND_BOTTOM` and `HWND_TOP` invalidate `P`, `A`, and `B`
    over the overlap and synchronously send `WM_ERASEBKGND` to `P` before
    `SetWindowPos` returns.
  - When `P` has `WS_CLIPCHILDREN`, `HWND_TOP` invalidates and synchronously
    erases `A` (plus any `WS_EX_TRANSPARENT` sibling above it, `C12`).
    `HWND_BOTTOM` invalidates and synchronously erases the siblings above
    `A` and their children (`C3b`, `C3bp`, `C12`, `C13`), and also `A` when
    an opaque sibling that came above it lacks `WS_CLIPSIBLINGS` (`C5b`).
- **Child with `WS_EX_TRANSPARENT` sibling (`C6`, `C7`)**: neither
  `HWND_BOTTOM` nor `HWND_TOP` invalidates `P`, `A`, or `B`, whether or
  not `A` has `WS_CLIPSIBLINGS`.
- **`WM_PAINT` post-dispatch `WM_NCPAINT`/`WM_ERASEBKGND` (`C8`–`C8g`)**:
  - When `WM_PAINT` calls `BeginPaint` (whether invalidating before
    `EndPaint` in `C8`/`C8c`, after `EndPaint` in `C8d`, through
    `CallWindowProcA` in `C8e`, or via `UpdateWindow` in `C8g`),
    `DispatchMessageA` does not immediately send `WM_NCPAINT` or
    `WM_ERASEBKGND`; they run in the next `WM_PAINT`'s `BeginPaint`.
  - When `DispatchMessageA(WM_PAINT)` does not call `BeginPaint` (`C8a1`,
    `C8a2`, `C8b`), `DispatchMessageA` sends pending `WM_NCPAINT` and
    `WM_ERASEBKGND` before returning.
  - Direct `CallWindowProcA(wnd_proc, A, WM_PAINT, 0, 0)` without
    `BeginPaint` (`C8f`) sends neither.
- **Top-level windows (`C9`)**: `HWND_BOTTOM` invalidates and synchronously
  erases `T2` where `T1` covered it; `HWND_TOP` invalidates and synchronously
  erases `T1` where `T2` covered it.

## Tracked pre-existing departures

- Borderless child `WM_NCPAINT` and `wp=rgn` vs `wp=1` across `C3` to `C14`
  (#3824).
- Top-level `SetWindowPos(HWND_BOTTOM)` synchronous erase of uncovered `T2`
  in `C9` (#4306).
- Synchronous `WM_ERASEBKGND` on a fully covered `WS_CLIPSIBLINGS` child
  lowered under an unclipped opaque sibling in `C5b` (#4308).
- `DispatchMessageA(WM_PAINT)` sending `WM_ERASEBKGND` after `ValidateRect`
  without `BeginPaint` in `C8b` (#4309).

## Win16 document descendants

Gryphon Bricks opens an MDI document above an existing one. The new
document contains a pane and a separate canvas window. Its erase
handler validates the canvas clip box. Windows 98 SE sends the
document its background erase during the restack and leaves the pane
and canvas to their own BeginPaint if their parents lack
WS_CLIPCHILDREN. A synchronous canvas erase would clear its update
region before the program can draw the model in WM_PAINT.

`win16-restack-paint.c` raises a child with BringWindowToTop and lowers
its sibling with SetWindowPos. It repeats both operations with and
without WS_CLIPCHILDREN on the document and pane. In the native result,
the unclipped canvas still needs paint after the call and paints when
queued messages are dispatched. The clipped case receives its erase
inside the call and has no pending canvas paint after validation.

Build the probe with Open Watcom:

    wcl -q -bt=windows -l=windows -ml -fe=ZPAINT.EXE win16-restack-paint.c

`results-win16-restack-paint-win98se-86box.txt` is `C:\ZPAINT.TXT` from
Windows 98 SE in 86Box. Phase 1 is inside the restack call. Phase 2
checks the pending update rectangle and then dispatches messages.
