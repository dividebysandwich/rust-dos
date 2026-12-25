# An erase the window didn't do, on Windows 98 SE

A window whose WM_ERASEBKGND returns 0 didn't erase itself, and BeginPaint
says so with fErase. What becomes of that erase afterwards?

LEGO Creator: Knights' Kingdom plays its films with the Windows Media
Player control, whose window invalidates itself in WM_ERASEBKGND, without
an erase, and returns 0. rust-dos sent WM_ERASEBKGND again at each
BeginPaint, so the window painted without end, and the game's timer, which
ends the wait after the film, never came.

`erainv.c` has four parts:

1. A window that invalidates all or a part of itself in WM_ERASEBKGND or
   between BeginPaint and EndPaint, with and without an erase, and whose
   WM_ERASEBKGND gives 0 or 1. The log counts the WM_PAINT and
   WM_ERASEBKGND of a second, at most 200, and says whether a WM_TIMER came,
   which Windows gives only when there is nothing to paint.
2. A window whose WM_ERASEBKGND gave 0, for an erase from BeginPaint, from
   the show or from RDW_ERASENOW, and then paints again: after more
   invalidations, validated, hidden, with GetUpdateRect, and as a child
   whose parent hides. The log has the WM_ERASEBKGND that each BeginPaint
   sends, and its fErase and rcPaint.
3. A window that did its first erases and not the next, by who sent it:
   BeginPaint, RDW_ERASENOW, GetUpdateRect, GetUpdateRgn, ScrollWindowEx or
   the program itself. The other way round, an erase that is done after an
   undone one. RDW_VALIDATE with RDW_NOERASE, an erase that is due while
   the window is covered or minimized, and DefWindowProc's own erase.
4. What ends an undone erase while there is nothing to erase on: the window
   minimized, covered, partly covered, under its own child with
   WS_CLIPCHILDREN, or invalidated on its border alone; and after a
   validated erase. ScrollWindow, and ScrollWindowEx with a child.

`erase16.c` asks a part of that for a Win16 program.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the standard
machine of `docs/guest-probes.md`.

- fErase is 1 while the last WM_ERASEBKGND that USER sent the window
  returned 0, be it from BeginPaint, a show, RDW_ERASENOW, GetUpdateRect or
  GetUpdateRgn. One that the program sends itself changes nothing. It stays
  1 in every later BeginPaint, also in one with nothing to paint or of a
  hidden window, after ValidateRect, RDW_VALIDATE with RDW_NOERASE, and a
  hide of the window or its parent and a show without a redraw, until such
  a WM_ERASEBKGND returns something else.
- BeginPaint sends no WM_ERASEBKGND for it. Only an invalidation with an
  erase, or a show, brings one.
- With an erase due that has nothing to erase on, BeginPaint sends none
  and fErase is 0, also after an undone erase: in a window that is covered,
  where its invalid part is, by another or by its own child, or that has
  only its border to paint. It stays 0 in the next BeginPaint. Without an
  erase due, a covered window's fErase stays 1. A minimized window's is 0
  in both cases.
- ScrollWindow and ScrollWindowEx with SW_ERASE leave the erase to
  BeginPaint (`erainv.c` only: `erase16.c` doesn't scroll).
- In a covered window RDW_ERASENOW and GetUpdateRect still send
  WM_ERASEBKGND. rust-dos sends none there.
- DefWindowProc returns 0 for a class without a brush.
- A Win16 program's window does the same (`results-erase16-*.txt`), marked
  for 3.10 as for 4.0. In one marked for 3.0 the window's own hide ends the
  undone erase, its parent's doesn't, and so does BeginPaint while the
  window is wholly covered, with something to paint (the one covered case
  that `erase16.c` has). After GetUpdateRect BeginPaint sends the erase there,
  which rust-dos doesn't do. `erainv.c` marked for subsystem 3.10
  (`results-subsystem-3.10-win98se-86box.txt`) gives the same as for 4.0.
- So a window that invalidates itself in WM_ERASEBKGND without an erase
  paints once more, and then its timer comes. With an erase, or between
  BeginPaint and EndPaint, it paints without end, here too.

`results-rust-dos-main.txt` is from main at 08fe71741. BeginPaint sent the
erase again, and validating the window ended it. `results-rust-dos.txt` is
from the change that this folder came with, and so are the
`results-erase16-*rust-dos.txt`. It differs from Windows 98 SE's in what is
said above, and where a window goes from over another with SWP_NOREDRAW:
rust-dos has the one under it painted and erased, and Windows 98 SE doesn't.
So it is where a child goes from over its parent with WS_CLIPCHILDREN, and
in the last lines of the covered cases, which therefore don't show what the
calls before them left. ScrollWindowEx with SW_SCROLLCHILDREN leaves a child
nothing to paint on Windows 98 SE, and all of it in rust-dos, and of the
window itself 10 rows there and 20 here. A minimized window is off the
screen, at 3000,3000, on Windows 98 SE, and above the bottom of the screen
in rust-dos.

## Running it

`build.cmd` builds ERAINV.EXE in an x86 Visual Studio developer prompt. Run
it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\ERAINV.EXE`, read `C:\PRB\ERAINV.TXT` and wait for `done`.
`build16.sh` builds ERASE16.EXE with OpenWatcom, marked for Windows 3.0; for
the other logs, the version in its NE header (3Eh and 3Fh) was set to 3.10
and 4.0. ERAINV.EXE's subsystem version (48h in its optional header) was set
to 3.10 for that log.
