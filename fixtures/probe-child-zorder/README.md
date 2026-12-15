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
(`C1` through `C7`), it validates all windows, drains the queue, and tests:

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
- `C6`: `P=0`, `A=0`, `B=WS_EX_TRANSPARENT`
- `C7`: `P=0`, `A=WS_CLIPSIBLINGS`, `B=WS_EX_TRANSPARENT`

Two further cases run after the child pairs:

- `C8`: `A`'s `WM_PAINT` calls `BeginPaint`, `InvalidateRect(A, NULL, TRUE)`,
  and `EndPaint`. Logs messages during the first `DispatchMessageA(WM_PAINT)`
  and after it returns.
- `C9`: Two overlapping top-level windows `T1` and `T2` restacked with
  `HWND_BOTTOM` and `HWND_TOP`.

It writes `C:\CZPRB\CZPRB.TXT`. `build.cmd` builds `CZPRB.EXE` with Visual
Studio 2019's x86 compiler without the C runtime and sets subsystem 4.0.

## The runs

Windows 98 SE (`GetVersion C0000A04`) ran in 86Box 6.0 through
`tools/guest_probe.py` on its standard Windows machine, from a copy of an
installed disk image. Its log is `results-win98se-86box.txt`. The built-in
Windows of main (`c054321da`) ran the same program; its log is
`results-rust-dos-main.txt`.

## Results on Windows 98 SE

- **Child without `WS_CLIPSIBLINGS` (`C1`, `C2`, `C4`, `C6`)**:
  `SetWindowPos(A, HWND_BOTTOM)` and `SetWindowPos(A, HWND_TOP)` in place
  invalidate none of `P`, `A`, or `B`. Restacking `HWND_BOTTOM` then
  `HWND_TOP` inside `WM_PAINT` paints once (`a_paint_count=1`) with no
  `WM_NCPAINT` or `WM_ERASEBKGND`.
- **Child with `WS_CLIPSIBLINGS` and opaque sibling (`C3`, `C3b`, `C5`)**:
  when `P` lacks `WS_CLIPCHILDREN` (`C3`, `C5`), both `HWND_BOTTOM` and
  `HWND_TOP` invalidate `P`, `A`, and `B` over `A`'s area. When `P` has
  `WS_CLIPCHILDREN` (`C3b`), `HWND_BOTTOM` invalidates only `B` and
  `HWND_TOP` invalidates only `A`.
- **Child with `WS_EX_TRANSPARENT` sibling (`C6`, `C7`)**: neither
  `HWND_BOTTOM` nor `HWND_TOP` invalidates `P`, `A`, or `B`, whether or
  not `A` has `WS_CLIPSIBLINGS`.
- **`InvalidateRect` inside `WM_PAINT` after `BeginPaint` (`C8`)**:
  `DispatchMessageA(WM_PAINT)` does not immediately send `WM_ERASEBKGND`
  after returning; `WM_ERASEBKGND` runs in the next `WM_PAINT`'s
  `BeginPaint`.
- **Top-level windows (`C9`)**: `HWND_BOTTOM` invalidates `T2` where `T1`
  covered it; `HWND_TOP` invalidates `T1` where `T2` covered it.
