# Drawing under a window that keeps the screen

A window of a class with CS_SAVEBITS, such as a dialog or a menu, keeps
the pixels it covers and puts them back as it goes. FireTeam's setup
changes the picture behind its dialogs meanwhile, through a DC of its main
window. This probe shows what the window under the popup then has to
paint.

`sbdraw.c` shows such a popup over a white window with two grey children,
draws in one of 21 ways, destroys the popup, and logs the update regions
before anything paints, with a row of pixels under the popup. Build it with
OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=sbdraw.exe sbdraw.c gdi32.lib user32.lib

`results-win98se-86box.txt` is Windows 98 SE's log, with DirectX 7 and a
Voodoo3 in 86Box. In the first case the popup is new and nothing is put
back: the whole of it has to be painted. After that:

- What the program draws under the popup through a window's DC has to be
  painted once the popup goes. That is the drawing's rectangle, whatever
  the clip region leaves of it: a square clipped to 5 by 5 pixels, or
  clipped away, counts whole. So does a PatBlt that changes no pixel.
- Two squares drawn far apart count as the one rectangle around both, with
  one DC and with two. Text counts with some room around it.
- It counts while the DC is held, and for a CS_OWNDC window's.
- The part is invalidated with its children, and where a child drew, the
  parent is invalidated too.
- SetPixel, and drawing through the screen's DC, don't count.

rust-dos does the same, apart from this: it keeps the two squares apart,
its text rectangle is the text's, and it doesn't count what a drawing
leaves outside the window.
