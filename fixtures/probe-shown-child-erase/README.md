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

`siblings.c`, built in the same way, has two more children, one over and
one under the page, that it overlaps. It shows the page with ShowWindow,
SetWindowPos and DeferWindowPos, makes a visible one, and moves and
widens a page that shows already, with and without WS_CLIPSIBLINGS in all
three. At the end it restores a hidden MDI child and sends the MDI client
WM_SETREDRAW FALSE.

`results-win98se-86box.txt` is `C:\PRB\PAGES.TXT` from the English Windows
98 SE in 86Box 6.0, and `results-siblings-win98se-86box.txt` is
`C:\PRB\SIBLINGS.TXT`. `tools/guest_probe.py` started both.

## Results

- **An erase at once goes down to the children of a window with
  WS_CLIPCHILDREN only.** This holds at each level. ShowWindow of the top
  window erases its visible child if the top window has the style.
  ShowWindow of the page erases the page if the top window has it, and the
  control if the page has it too.
- **The other windows wait for their own BeginPaint.** It sends them
  WM_NCPAINT and WM_ERASEBKGND, after the WM_PAINT of the window they are
  in, so what that one draws doesn't stay on them.
- **A child that is shown or made invalidates its area in its parent and
  in the siblings there, over and under it.** The parent is erased in the
  call, before the child, and gets a WM_PAINT, even if it had painted
  already. With WS_CLIPCHILDREN it has nothing to draw on there: its
  WM_ERASEBKGND comes with an empty clip box, or with what it still had to
  paint elsewhere, and its rcPaint is empty.
- **Only a WS_CLIPSIBLINGS child of a WS_CLIPCHILDREN parent leaves the
  parent and the siblings alone.** An MDI child is one, in a client that
  has WS_CLIPCHILDREN. In a parent without the style, a WS_CLIPSIBLINGS
  child leaves out the siblings over it and what they cover.
- SetWindowPos and DeferWindowPos with SWP_SHOWWINDOW do what ShowWindow
  does. For a child that shows already, the flag changes nothing.
- A child that moves invalidates what it uncovers in the parent and the
  siblings, whatever the styles are. One that grows invalidates its new
  part there by the rule above. The parent is erased before SetWindowPos
  returns if it was invalidated.
- An MDI child restored in a client without WS_CLIPCHILDREN isn't erased
  in the call. WM_SETREDRAW FALSE to the client then validates it, and it
  is never drawn.
- InvalidateRect of a part under the page reaches the page and its control
  only if the parent has no WS_CLIPCHILDREN. RDW_NOCHILDREN leaves them
  out.

rust-dos does the same for a child that is shown or made. One that grows
invalidates only itself, and SetWindowPos of a child that shows already
erases later.

The probe leaves two things open. It gives WS_CLIPSIBLINGS to all three
children or to none, and rust-dos looks at the style of the shown child
alone. It has no sibling with an erase pending that the shown child
doesn't touch. In a parent with WS_CLIPCHILDREN, rust-dos erases such a
sibling too, when the call erases the parent.

`fixtures/probe-setredraw-children` shows a child without WS_CLIPSIBLINGS
in parents that all have WS_CLIPCHILDREN.
