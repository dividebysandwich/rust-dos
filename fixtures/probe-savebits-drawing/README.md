# Drawing under a window that saves the screen

A window of a class with CS_SAVEBITS, as menus and dialogs are, keeps the
screen under it and puts it back when it hides. What happens to something
that a window under it drew meanwhile? In Castle of the Winds the toolbar's
buttons were enabled under the Character Creation dialog, and on rust-dos
they stayed half gray after it closed (#678).

## The program

`savebits.c` is a Win32 program. It lays a popup window over client
(50,50)-(150,130) of another window of its own, draws something in that
other window in one of 32 ways, hides the popup, and takes no message until
it has read the update region. For each way it writes to
`C:\PRB\SAVEBITS.TXT`:

- the kind of the update region (1 empty, 2 one rectangle, 3 more) and its
  bounds, in the client area;
- the color of the pixel at (65,65);
- for a button under the popup, its own update region, and later how many
  pixels its text has in the normal color and in gray.

The two lines that start with "plain" have a popup without CS_SAVEBITS.
The last two show a real menu and say what WM_PAINTs come after it.

`build.cmd` builds it with the Visual Studio 2019 Build Tools.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and #678's fix: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- Without drawing, the popup leaves no update region.
- Where a DC of the window under it drew, the window has an update region
  when the popup hides: the bounds of what was drawn, within the popup.
  Two rectangles count as the rectangle around both, drawn with one DC or
  with two one after the other.
- The DC's clip region and BeginPaint's update region don't narrow this: a
  fill of the whole client area that a clip region cuts down to a small
  part leaves an update region all over the popup's place.
- A DC taken before the popup shows counts, and so do a window's own DC
  that isn't released, the DC of GetWindowDC and the screen's.
- What was drawn before the popup shows, or beside it, doesn't count.
  Neither do GetPixel and a BitBlt from the window to a memory DC, nor
  what a child's DC draws beside the child, in its parent (CS_PARENTDC).
- SetPixel and SetPixelV don't count either, though they draw. A PatBlt
  counts even with a raster operation that changes no pixel (AA0029h).
- ExtFloodFill counts too, by the bounds of what it filled: a fill all
  around the popup makes the popup's whole place stale, though none of it
  was drawn there.
- A text's bounds are wider than the text: 14 pixels at its left and 20 at
  its right for the System font. A line's are its own.
- A fill partly under the popup counts with its part there,
  (50,60)-(70,70). In one of three runs the popup's whole place needed
  painting, as if its pixels hadn't been kept.
- EnableWindow and SetWindowText of a button under it leave the button and
  its parent an update region, so the button paints itself again.
- A menu is the same: a FillRect under it brings a WM_PAINT for the
  rectangle when it closes.

## What rust-dos does differently

- Each piece that is drawn counts for itself, and more than 16 pieces
  become the rectangle around them. So the two rectangles of one DC are
  two pieces of the update region there.
- The text's bounds are the text's own, which is where it draws.
- What is drawn through the screen's DC doesn't count.
- Where the window needs painting, its pixels are still the popup's when
  ShowWindow returns (C0C0C0), and the window's paint erases them. On
  Windows 98 SE they are white by then, also with the popup that has no
  CS_SAVEBITS. The fix doesn't change that.
