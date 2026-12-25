# An erase the window didn't do, on Windows 98 SE

A window whose WM_ERASEBKGND returns 0 didn't erase itself, and BeginPaint
says so with fErase. What becomes of that erase afterwards?

LEGO Creator: Knights' Kingdom plays its films with the Windows Media
Player control, whose window invalidates itself in WM_ERASEBKGND, without
an erase, and returns 0. rust-dos sent WM_ERASEBKGND again at each
BeginPaint, so the window painted without end, and the game's timer, which
ends the wait after the film, never came.

`erainv.c` has three parts:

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
- With an erase due in a window that is covered or minimized, BeginPaint
  sends none and fErase is 0, also after an undone erase.
- ScrollWindowEx with SW_ERASE leaves the erase to BeginPaint.
- DefWindowProc returns 0 for a class without a brush.
- A Win16 program's window does the same (`results-erase16-*.txt`), but in
  one made for Windows 3.x a hide ends the undone erase: fErase is 0 then,
  also while the window is hidden. Marked for 4.0, the same program gets 1.
- So a window that invalidates itself in WM_ERASEBKGND without an erase
  paints once more, and then its timer comes. With an erase, or between
  BeginPaint and EndPaint, it paints without end, here too.

`results-rust-dos-main.txt` is from main at 08fe71741. BeginPaint sent the
erase again, and validating the window ended it.
`results-rust-dos.txt` is from the change that this folder came with.

## Running it

`build.cmd` builds ERAINV.EXE in an x86 Visual Studio developer prompt. Run
it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\ERAINV.EXE`, read `C:\PRB\ERAINV.TXT` and wait for `done`.
`build16.sh` builds ERASE16.EXE with OpenWatcom, marked for Windows 3.0; for
the other log, the version in its NE header (3Eh and 3Fh) was set to 4.0.
