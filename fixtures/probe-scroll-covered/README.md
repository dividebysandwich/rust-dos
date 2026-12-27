# Scrolling a window that something covers

What do ScrollWindow, ScrollWindowEx and ScrollDC copy, and what do they
leave to paint, when the window isn't all on the screen or part of it
still waits to be painted? The map of Battleground: Ardennes (1995) kept
copies of its floating toolbar as it scrolled on rust-dos: the popup over
the window was copied with the window's picture. The trails in the scenes
of Das Geheimnis der Ringe (#4196) look the same, but that game wasn't run
here.

## The program

`scrcover.c` builds as a Win32 and as a Win16 program. It scrolls a window
of 160 by 120 pixels that has a pattern, in 13 situations: under nothing,
under a popup (in its middle, over its left edge, over all of it), under a
sibling with and without WS_CLIPSIBLINGS, over a child of its own with and
without WS_CLIPCHILDREN, with a child that is half under a popup, partly
off the screen, partly outside its parent, and, in the Win32 program only,
with a window region of its own or of its parent. For each it makes 15
calls and some of them in other directions, 273 cases in all (231 in the
Win16 program). A case's lines give the call's answer, the update region's
kind and box, the child's place, update region and messages, and a map of
cells of 10 by 10 pixels: what each shows, whether it is in the update
region, and whether it is in the region the call gave. It logs to
`C:\PRB\SCRCOV32.TXT` or `SCRCOV16.TXT`.

Built with EDGE defined it is a second program, which logs to
`SCREDG32.TXT` or `SCREDG16.TXT`: 51 cases of a window with a child, where
nothing can be copied, the clip misses the child, or the child is minimized
or under the pointer, and of ScrollDC with another origin and with 3 pixels
to 2 units. 105 more (102 in the Win16 program) have a caret in the window or
its child, a window with a DC of its own or its class's, a rectangle that
misses the child or starts outside the client area, several children, a
child that waits to be painted, SW_ERASE alone, and ScrollWindowEx without a
region, a rectangle or SW_INVALIDATE. The Win32 one logs ScrollWindow's
answer too, which has no meaning in Win16.

`build.sh` builds the Win16 programs with Open Watcom, `build32.cmd` the
Win32 ones with the Visual Studio 2019 Build Tools. `mark.py IN OUT MAJOR
MINOR` marks a program for another version of Windows, since one rule
depends on it.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, with 256 colours:
  `results-win98se-86box-32.txt` (the Win32 program, marked for 4.0), and
  `-16-310.txt` and `-16-300.txt` (the Win16 one marked for 3.10 and for
  3.0). `edge-win98se-86box-32.txt` and `edge-win98se-86box-16-300.txt` are
  the second program's logs. The one of the Win16 program marked for 3.10
  had the same answers as the Win32 one, but for ScrollWindow's and the last
  three cases, which it doesn't have, and isn't kept.
- **rust-dos** with the fix, at 32 bits a pixel:
  `results-rust-dos-branch-32.txt`, `-16-310.txt` and `-16-300.txt`, and
  `edge-rust-dos-branch-32.txt` and `-16-300.txt`.

## What Windows 98 SE does

- A pixel is copied only if the window shows it before, at the place it
  comes from, and after, at the place it goes to. One that comes from
  under a popup, a sibling or a child that is cut out, from off the screen
  or from outside the parent or the region isn't: its new place keeps what
  it showed.
- What is uncovered is all that the window shows of the scrolled rectangle
  and of the place it goes to, less what was copied. ScrollWindow and
  SW_INVALIDATE add that to the update region, and ScrollWindowEx and
  ScrollDC give it. ScrollWindow answers with its kind, as ScrollWindowEx
  does. ScrollDC gives the region in the client area's pixels and the
  rectangle in the DC's units, its top the greater number where the y axis
  points up. For a window with its left 40 pixels off the screen that
  scrolls right by 20, it is 40 to 60 and not 0 to 20.
- ScrollWindow and ScrollWindowEx don't copy what is in the update region,
  or to there, and what is to paint after is the old update region with
  the uncovered part. ScrollDC copies it and leaves the update region as
  it is.
- ScrollWindow of a program marked for a Windows before 3.10 copies it
  too. What was to paint in the rectangle is to paint at its new place as
  well, past the clip rectangle, and in the children, where they are
  before they move. That happens with an empty clip rectangle too.
  ScrollWindowEx of such a program does as the others.
- With ScrollWindow of the whole client area, or SW_SCROLLCHILDREN, the
  children move with their pictures, also under WS_CLIPCHILDREN. Neither
  they nor the window have anything to paint for it, except where the
  picture wasn't copied. A child gets WM_MOVE and no
  WM_WINDOWPOSCHANGING or WM_WINDOWPOSCHANGED, and then what the mouse
  sends if the pointer is over it. With a rectangle, the children it
  touches move and get no message of the move. Hidden children move and get
  WM_MOVE as well, in the children's order, and children of children don't
  get it. A child that waits to be painted takes that along.
- The rectangle may start outside the client area or the clip rectangle: a
  child that is there moves, and where the rectangle gets to inside is
  uncovered. ScrollDC does the same.
- A rectangle or clip rectangle with its left side right of its right one,
  or its top below its bottom, is empty: nothing is copied or uncovered.
  With such a rectangle no child and no caret moves. With such a clip
  rectangle they do, as with any clip that keeps nothing.
- The caret isn't copied. It moves by as much as the children when they do:
  with ScrollWindow without a rectangle, and with SW_SCROLLCHILDREN if there
  is no rectangle or the caret is at least partly in it. A caret in a child
  stays where it is in the child.
- ScrollWindow of a window whose class has CS_OWNDC or CS_CLASSDC scrolls in
  that DC: the distance and the rectangles are in its units, from its
  origin, and its clip region holds. The children move by the pixels between
  the unit 0 and the one at the distance, where a half rounds away from the
  origin. With the window origin at 0 that is as many to the left as to the
  right and up as down, whichever way the y axis points: at 3 pixels to 2
  units, 1 unit is 2 pixels. With the window origin at 1, 1 unit there is 2
  pixels down or 1 up where the axis points down, and 2 up or 1 down where
  it points up. What counts as copied goes by the same pixels, and so does
  what waits to be painted or is covered. The bits themselves are copied in
  units, to the nearest unit of the place they go to, which can be another
  number of pixels: by -1 with a clip rectangle from unit 11 they move by 1,
  and the child by 2, and by 3 the column at pixel 22 keeps its old colour,
  though it counts as copied. Where the y axis points up, as in
  MM_LOENGLISH, a rectangle's top is the greater number, and one with the
  lesser number on top is empty. A class's DC that another window had is
  this window's afterwards. ScrollWindowEx goes by pixels and heeds none of
  that.
- SW_ERASE without SW_INVALIDATE leaves nothing to paint.
- ScrollWindowEx without a region, a rectangle and SW_INVALIDATE answers
  with SIMPLEREGION for what would be a region of several rectangles, if the
  window's visible part is one rectangle.
- The children move also in a hidden window, in one whose client area has
  no height, and with an empty clip rectangle. With a clip rectangle that
  misses a child, the child moves, its picture stays where it was, and
  nothing is left to paint for it.
- Without that, a child stays. Under WS_CLIPCHILDREN it is cut out as a
  sibling is, otherwise its picture scrolls with the rest.

Two things are not as Microsoft's pages say: ScrollWindow with a NULL
rectangle doesn't move the area that waits to be painted, except for a
program before 3.10, and SW_SCROLLCHILDREN with a rectangle sends no
WM_MOVE.

## rust-dos

It copied the window's whole rectangle on the screen, with what covered
it. Its children moved by SetWindowPos, and were to paint again with the
window behind them. With the fix the logs differ from Windows 98's in
these places:

- The pixels outside a region or outside the parent aren't the window's,
  and show the desktop behind it: the first of a case's maps has other
  letters in those cells.
- ScrollDC to the left at 3 pixels to 2 units, without a rectangle: Windows
  gives a region from 159 to 161, though the client area is 160 pixels wide,
  and rust-dos one from 159 to 160.
- ScrollWindow by 1 unit up the screen at that scale, in a client area of
  120 rows, which are 80 units: Windows copies a row from below the client
  area to row 118, in the part that is to paint. rust-dos leaves that row as
  it was.
- ScrollWindow by 1 unit down the screen at that scale, where the y axis
  points up: on Windows the bits move by 1 pixel, and in rust-dos by 2. What
  is to paint is the same.
