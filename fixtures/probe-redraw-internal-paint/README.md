# RedrawWindow's RDW_INTERNALPAINT on Windows 98 SE

Wine's msg.c (`test_paint_messages`) asks RedrawWindow for an internal
paint of a parent window, RDW_INTERNALPAINT with no other flag, and
expects a WM_PAINT for the parent, and for its child when the parent
has no WS_CLIPCHILDREN. The built-in Windows sent none: it set the
internal paint only together with RDW_INVALIDATE, and took it back only
together with RDW_VALIDATE. This probe asks Windows 98 SE what the two
flags do alone and with the others.

`ripprb.c` makes a parent window, 200 by 200, and a child of it, 50 by
50, once without WS_CLIPCHILDREN on the parent and once with it. Before
each case it validates both windows and empties the queue. Then it
makes the calls and logs what RedrawWindow returns, GetUpdateRect of
both windows, GetQueueStatus's QS_PAINT, and the messages each window
gets until the queue is empty: WM_PAINT with BeginPaint's rectangle and
fErase, WM_ERASEBKGND and WM_NCPAINT. The cases:

- RDW_INTERNALPAINT on the parent, alone, with RDW_ALLCHILDREN and with
  RDW_NOCHILDREN, and on the child.
- RDW_INTERNALPAINT | RDW_INVALIDATE on the parent.
- RDW_INTERNALPAINT on the parent, then a second call: RDW_NOINTERNALPAINT
  alone, with RDW_ALLCHILDREN, with RDW_VALIDATE, with RDW_INVALIDATE,
  and RDW_VALIDATE alone.
- RDW_INTERNALPAINT | RDW_NOINTERNALPAINT in one call.
- RDW_INTERNALPAINT | RDW_UPDATENOW.
- RDW_INTERNALPAINT, then UpdateWindow.

It writes `C:\RIPPRB\RIPPRB.TXT`. `build.cmd` builds `RIPPRB.EXE` with
Visual Studio 2019's compiler in an x86 developer command prompt,
without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- **RDW_INTERNALPAINT alone** makes no update region (GetUpdateRect
  says none) but sets QS_PAINT, and the window gets a WM_PAINT with an
  empty rectangle and fErase 0. Without WS_CLIPCHILDREN on the parent,
  the child gets one too, as with RDW_ALLCHILDREN; RDW_NOCHILDREN keeps
  it to the parent.
- **RDW_NOINTERNALPAINT** takes back an internal paint asked for
  before, alone, with RDW_ALLCHILDREN for the child's too, or with
  RDW_VALIDATE. With RDW_INVALIDATE, the WM_PAINT for the invalid
  region still comes.
- **RDW_VALIDATE alone** leaves an internal paint as it was: the
  WM_PAINT still comes.
- **Both flags in one call**: the internal paint stays, and the WM_PAINT
  comes.
- RDW_UPDATENOW and UpdateWindow send the internal paint's WM_PAINT at
  once, and QS_PAINT is clear after it.

The built-in Windows of main (a2843f360) sent no WM_PAINT and set no
QS_PAINT in each case with RDW_INTERNALPAINT and no RDW_INVALIDATE.
Its log is `results-rust-dos-main.txt`. The branch's,
`results-rust-dos.txt`, matches Windows 98 SE in every case without
RDW_INVALIDATE. The four lines that still differ come with
RDW_INVALIDATE and are the same on main: Windows 98 SE gives the child
a WM_NCPAINT, and a WM_ERASEBKGND or an empty paint rectangle, where
neither RDW_FRAME nor RDW_ERASE asked for them, and an empty paint
rectangle to a parent with WS_CLIPCHILDREN whose update region isn't
empty. They are #3824. The child's WM_NCPAINT and WM_ERASEBKGND come
since `fixtures/probe-child-invalidate`'s change (#3867); the empty
paint rectangles are still left.
