# When a child window shown over its parent is erased, on Windows 98 SE

The settings dialog of The Tower II (OPeNBooK, 1998) shows three empty
pages in rust-dos. Its pages are child windows whose controls draw
themselves in WM_ERASEBKGND. The dialog has no WS_CLIPCHILDREN, shows a
page with ShowWindow, and fills its whole client area in its WM_PAINT
afterwards. rust-dos sent the page and its controls WM_ERASEBKGND in the
ShowWindow, so the dialog painted over them.

`pages.c` asks who is erased when. It makes a top-level window with a
visible child ("other") and a hidden child ("page"), which has a visible
child of its own ("control"). It shows the page before or after the top
window painted, or invalidates a part of the top window, and logs each
window's WM_NCPAINT, WM_ERASEBKGND (with the DC's clip box), WM_PAINT and
the update regions (GetUpdateRgn). Everything runs twice: the top window
without WS_CLIPCHILDREN and with it. `drawn` says whose color is on the
screen at the end.

Build it with MinGW-w64:

    i686-w64-mingw32-gcc -O1 -mwindows -o pages.exe pages.c -lgdi32

`results-win98se-86box.txt` is `C:\PRB\PAGES.TXT` from the English Windows
98 SE in 86Box 6.0. `tools/guest_probe.py` started it.

## Results

- **An erase at once goes down to the children of a window with
  WS_CLIPCHILDREN only.** This holds at each level. ShowWindow of the top
  window erases its visible child if the top window has the style.
  ShowWindow of the page erases the page if the top window has it, and the
  control if the page has it too.
- **The other windows wait for their own BeginPaint.** It sends them
  WM_NCPAINT and WM_ERASEBKGND, after the WM_PAINT of the window they are
  in, so what that one draws doesn't stay on them.
- **The parent is erased in the ShowWindow, before the child.** Without
  WS_CLIPCHILDREN it is erased under the child, and that part is added to
  its update region: it gets a WM_PAINT even if it had painted already.
- With WS_CLIPCHILDREN a parent that had painted already gets
  WM_ERASEBKGND too, on a DC with an empty clip box, and a WM_PAINT whose
  rcPaint is empty.
- InvalidateRect of a part under the page reaches the page and its control
  only if the parent has no WS_CLIPCHILDREN. RDW_NOCHILDREN leaves them
  out.

rust-dos does the same but for the WM_ERASEBKGND and WM_PAINT with nothing
to draw on, which it doesn't send (#3905).

`fixtures/probe-setredraw-children` shows a child in parents that all have
WS_CLIPCHILDREN.
