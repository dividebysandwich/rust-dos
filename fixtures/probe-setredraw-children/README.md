# A child window shown, and WM_SETREDRAW, on Windows 98 SE

This probe was for #3901: in Mordor: The Depths of Dejenol, a Visual
Basic 3 game, the Party Information form shows the MDI frame's stone
background where its contents should be. As it opens the city, the game
hides the form, moves it, shows it again with WM_MDIRESTORE, and then,
as it shows the next form, sends its MDI client WM_SETREDRAW FALSE,
calls RedrawWindow(client, RDW_ERASENOW | RDW_NOCHILDREN) and sends
WM_SETREDRAW TRUE, with no message taken in between. The probe asks
what Windows 98 SE sends a child window as it shows, and what
WM_SETREDRAW does to the update regions of a window and its children.

`srdraw.c` is a Windows 3.1 program. Its window procedure logs
WM_NCPAINT, WM_ERASEBKGND, WM_WINDOWPOSCHANGED and WM_PAINT (with
BeginPaint's rcPaint) as they come. In each case a parent window, a
child of a top-level frame, is made with two children and painted, and
then:

- A: the first child is invalidated whole;
- B: the parent, which has WS_CLIPCHILDREN, is invalidated whole;
- C: the second child, made hidden, is shown with ShowWindow(SW_SHOW);
- D: as C, under an MDICLIENT window;
- E: as the game does: an MDI child with a child of its own is hidden
  with SetWindowPos(SWP_HIDEWINDOW), shown again with WM_MDIRESTORE,
  and the MDI client gets WM_SETREDRAW FALSE, the RedrawWindow and
  WM_SETREDRAW TRUE.

After WM_SETREDRAW FALSE and TRUE, and after the messages waiting are
taken, it logs the parent's WS_VISIBLE and the update rectangles
(GetUpdateRect) of the parent and the children. Children not yet given
their names log as "other", apart from E's MDI child, which is a
child of the MDI client from WM_MDICREATE on: it logs as kid1, and its
messages go to DefMDIChildProc. The log is `SRDRAW.TXT` in the
program's folder.

`build.sh` builds `SRDRAW.EXE` with Open Watcom 2.0 (`WATCOM` names its
folder).

## The runs

Windows 98 SE ran in 86Box 6.0 on an ax6bc board with a Pentium II at
350 MHz and 128 MB, from a copy of an installed disk image, the program
from the `run=` line of `WIN.INI`: `results-win98se-86box.txt`.

The built-in Windows 98 SE of rust-dos ran it from `C:\SR` on main at
9c774c7fb, before #3909 (a build with logging lines added, which change
nothing else), `results-rust-dos-main.txt`, and on the branch of #3909,
which made a shown child erase at once, `results-rust-dos-branch.txt`.
Below, "main" is the first and "the branch" the second.

## Results

- **A child window shown is erased at once** in a parent with
  WS_CLIPCHILDREN, as all the parents here have (a parent without it is
  in `fixtures/probe-shown-child-erase`). CreateWindow of a
  visible child (every case, as the windows are made), ShowWindow of a
  hidden child (C, D) and WM_MDIRESTORE of a hidden MDI child (E) send
  the child WM_NCPAINT and WM_ERASEBKGND before they return, before
  its WM_WINDOWPOSCHANGED, and the same to its visible children (E).
  Main sent them only when the program took the WM_PAINT. The branch
  sends them at once, in the same place.
- **WM_SETREDRAW FALSE validates the window and all its children**, and
  clears WS_VISIBLE; TRUE sets WS_VISIBLE and invalidates nothing. So a
  child shown just before gets no WM_PAINT (C, D, E): its erase is all
  it gets. Main and the branch do the same.
- In E, the MDI child and its child never get WM_PAINT. Mordor's form
  fills its own background in WM_ERASEBKGND, but the panel that covers
  most of it and the buttons on that draw only in WM_PAINT, so on
  Windows 98 SE too they are left with what was on the screen under
  them, apart from the frames WM_NCPAINT draws.

The branch still differs from Windows in three ways. #3905 follows the
first two, #3914 the third:

- On Windows, a child shown (C) or made visible gets its parent's
  WM_ERASEBKGND first, but not an MDI child shown with WM_MDIRESTORE
  (E). rust-dos sends the parent one first only when it has an erase
  pending, which would otherwise paint over the child later if the
  parent has no WS_CLIPCHILDREN.
- On Windows, a child with no border made visible gets WM_NCPAINT, and
  its parent's frame window gets WM_ERASEBKGND as it is made. rust-dos
  sends neither.
- In E, the MDI child's child made visible gets rcPaint 0,0-50,58 in
  its first WM_PAINT on Windows, and its whole client area,
  0,0-118,58, in rust-dos.
