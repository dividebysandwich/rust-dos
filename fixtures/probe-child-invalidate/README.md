# A child invalidated through its parent, on Windows 98 SE

Wine's msg.c (`test_paint_messages`, "WmParentErasePaint",
"WmParentPaintNc") expects a child window that its parent's
invalidation reaches to get WM_NCPAINT and WM_ERASEBKGND, though the
call on the parent asked for neither. The built-in Windows gave the
child only what the parent was given: no WM_NCPAINT without
RDW_FRAME, and no WM_ERASEBKGND after InvalidateRect with bErase
FALSE. This probe asks Windows 98 SE.

`cfprb.c` makes a parent window, 200 by 200 at 100,100, with two
children: A, WS_BORDER, 100 by 100 at 10,10, and B, with no border,
50 by 50 at 120,10. It runs the cases once without WS_CLIPCHILDREN on
the parent and once with it. Before each case it validates the three
windows, frame and erase included, and empties the queue. Then it makes
the calls and logs GetUpdateRect of each window and the messages each
gets until the queue is empty: WM_NCPAINT (whether its wParam is 1 or
a region), WM_ERASEBKGND, and WM_PAINT with BeginPaint's rectangle and
fErase. The cases:

- InvalidateRect of the parent: the whole client area with bErase FALSE
  and TRUE, a rectangle inside A's client area (FALSE), one over A's
  left border (TRUE), and one on no child.
- RedrawWindow of the parent over a rectangle inside A's client area
  with RDW_INVALIDATE | RDW_ERASE | RDW_FRAME, then a PeekMessage loop
  filtered to A, then one for all windows.
- RedrawWindow of the parent with RDW_INVALIDATE | RDW_ALLCHILDREN,
  with RDW_INVALIDATE | RDW_NOCHILDREN, and with RDW_INVALIDATE |
  RDW_FRAME | RDW_NOCHILDREN over a rectangle inside its client area.
- RedrawWindow of A with RDW_INVALIDATE | RDW_FRAME, inside its client
  area.
- RedrawWindow of A over -10,0-30,30 with RDW_INVALIDATE | RDW_FRAME |
  RDW_ERASE, then RedrawWindow of the parent with RDW_VALIDATE |
  RDW_ALLCHILDREN over 0,0-100,100 (all of A's invalid area) and over
  0,0-20,20 (part of it).

A second part runs the four steps of Wine's static.c `test_updates`
one at a time, for a static control of each type (SS_LEFT, SS_SIMPLE,
SS_BLACKRECT, SS_WHITERECT, SS_ETCHEDHORZ, SS_ETCHEDVERT,
SS_ETCHEDFRAME), made 100 by 100 at 5,5 in the parent without
WS_CLIPCHILDREN and subclassed: InvalidateRect with bErase FALSE and
UpdateWindow, of the whole parent, of 20,20-30,30 in the parent, and
of 20,20-30,30 and the whole of the static. It logs the static's
WM_NCPAINT, WM_ERASEBKGND and WM_PAINT and the parent's
WM_CTLCOLORSTATIC.

A third part makes a static control of five kinds at 5,5 in the parent:
SS_LEFT and SS_ETCHEDFRAME 100 by 100, SS_ETCHEDHORZ 100 by 100 and 100
by 1, and SS_ETCHEDVERT 100 by 100. A WH_CALLWNDPROC hook logs the
messages sent to the static as it is made, and the probe logs its
window rectangle, client size, style and extended style, then the
messages after the creation and after an invalidation of the whole
parent.

It writes `C:\CFPRB\CFPRB.TXT`. `build.cmd` builds `CFPRB.EXE` with
Visual Studio 2019's compiler in an x86 developer command prompt,
without the C runtime.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`. The
built-in Windows of main (1d3064c66) ran the same program; its log is
`results-rust-dos-main.txt`.

## Results on Windows 98 SE

- **A child that its parent's invalidation reaches** gets WM_NCPAINT
  and WM_ERASEBKGND before its WM_PAINT, whatever the call on the parent
  asked for: after InvalidateRect with bErase FALSE, after one over a
  rectangle that lies inside the child's client area, and after
  RedrawWindow with RDW_INVALIDATE | RDW_ALLCHILDREN and no RDW_ERASE
  or RDW_FRAME. A child that the area doesn't reach gets nothing. The
  WM_NCPAINT's wParam is 1 when the whole child is invalid, and a
  region otherwise.
- **RDW_FRAME** gives a WM_NCPAINT, with a region, even over a
  rectangle inside the client area, of the parent and of a child.
- With **WS_CLIPCHILDREN** on the parent, InvalidateRect of the parent
  doesn't reach the children; RDW_ALLCHILDREN does, as above.
- A PeekMessage loop filtered to A gets no WM_PAINT for A while the
  parent still has one to come.
- RDW_VALIDATE | RDW_ALLCHILDREN of the parent over all of A's invalid
  area validates A, frame included: no message follows. Over part of
  it, A keeps all of its region.
- **Statics:** each invalidation of the parent that reaches a static
  gives it WM_NCPAINT and WM_ERASEBKGND, and its parent one
  WM_CTLCOLORSTATIC, as for any child. An etched line (SS_ETCHEDHORZ,
  SS_ETCHEDVERT) is different: its parent's WM_PAINT after the
  creation covers only 98 by 2 pixels (5,5-103,7) or 2 by 98, so
  20,20-30,30 doesn't reach it, it gets no WM_ERASEBKGND, and its parent
  gets one WM_CTLCOLORSTATIC in the four steps, for the whole parent.
  An invalidation of the static alone gives a WM_PAINT and one
  WM_CTLCOLORSTATIC, and none for an etched line. Creating a visible
  static erases and repaints the parent under it.
- **Etched lines** (third part) get WS_EX_STATICEDGE before their first
  WM_NCCALCSIZE, and their WM_CREATE calls SetWindowPos with
  SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE to the client area's width
  by 2 (SS_ETCHEDHORZ) or 2 by its height (SS_ETCHEDVERT): 100 by 100
  and 100 by 1 both become 98 by 2, with a 96 by 0 client area, and the
  vertical line 2 by 98. The static edge is all that shows. SS_LEFT and
  SS_ETCHEDFRAME keep their size and get no extended style.

## Main

Main gave the child no WM_NCPAINT without RDW_FRAME and no
WM_ERASEBKGND without RDW_ERASE, and no WM_NCPAINT for RDW_FRAME over
a rectangle inside the client area. It also differs in the last three
points: it gave A its WM_PAINT in the filtered loop, it left a
WM_NCPAINT and an empty WM_PAINT after the validation of all of A's
area, and it passed 1 as the WM_NCPAINT's wParam where Windows 98 SE
passes a region. In the second part, main differs as in the first for
the statics, and also in what lies with the static control itself: an
etched line takes all of its 100 by 100 and gets WM_ERASEBKGND, an
etched frame's own invalidation sends no WM_CTLCOLORSTATIC, and
creating a static doesn't repaint the parent under it. In the third
part, main gives an etched line no static edge and keeps it 100 by 100.

## The branch

The built-in Windows of the branch at the commit that adds this third
part ran the same program; its log is `results-rust-dos.txt`. It gives
the children WM_NCPAINT and WM_ERASEBKGND where Windows 98 SE does, a
WM_NCPAINT for RDW_FRAME inside the client area, and validates a
child's frame with its parent's RDW_VALIDATE | RDW_ALLCHILDREN. The
lines that still differ in the first part are the filtered PeekMessage
and WM_NCPAINT's wParam (#3824).

An etched line gets WS_EX_STATICEDGE in WM_NCCREATE and is sized in
WM_CREATE as on Windows 98 SE, so it is 98 by 2 (or 2 by 98) with an
empty client area. BeginPaint sends no WM_ERASEBKGND to a window whose
client area is empty, and the line's WM_PAINT sends its parent the one
WM_CTLCOLORSTATIC. In the second part the etched lines then match
Windows 98 SE, as the other statics do, and Wine's static.c counts one
WM_CTLCOLORSTATIC for them, as on Windows.

What still differs lies with the static control and SetWindowPos, and
is older than this change (#3866): creating a visible static doesn't
repaint the parent under it, an etched frame's own invalidation sends
no WM_CTLCOLORSTATIC, the WM_WINDOWPOSCHANGING of the creation's show
carries the window's position and size where Windows 98 SE passes
zeros, and SetWindowPos on a window not yet visible adds SWP_NOREDRAW
to the flags its WM_WINDOWPOSCHANGING carries.
