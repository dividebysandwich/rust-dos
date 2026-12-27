# A window changed while it is being created

What a window gets when its procedure changes it in WM_NCCREATE or
WM_CREATE. Chessmaster 4000 Turbo sets its menu in WM_NCCREATE, before its
own data is there. In rust-dos the window was painted at once, and the game
ended with a protection fault.

## The program

`creating.c` is a Win16 program. It creates overlapped, popup and child
windows, shown and hidden, whose procedure makes one or more calls in one of
the two messages: SetMenu, SetWindowPos, SetWindowLong, ShowWindow,
InvalidateRect, RedrawWindow and others. For each it writes the messages the
window gets during the calls and after them, in hexadecimal, and then the
window's style, its place in the list of windows and its clip region. It
writes to `C:\PRB\CREATING.TXT`. `build.sh` builds it with Open Watcom 2.0
beta (the build of 2026-10-01).

It leaves out ShowWindow and SWP_SHOWWINDOW in WM_NCCREATE. Windows 98 SE
hangs after ShowWindow there: `hang.exe`, the same source built with `HANG`
defined, does only that. Its log, `results-win98se-86box-hang.txt`, ends
once the window is made: the system no longer answered, and the run was
stopped. SWP_SHOWWINDOW wasn't run.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- In WM_NCCREATE the window isn't in its parent's list yet and nothing of
  it is visible: its clip region is empty. (A child window is the
  exception: made visible, then changed with SetWindowPos or
  SetScrollRange, it has its clip region and gets WM_ERASEBKGND.)
- A window that SetWindowLong made visible there keeps the empty clip region
  once it is made, until it is moved (the probe tried no other call before
  that). So does a child it makes meanwhile. In rust-dos they are drawn from
  then on.
- SetMenu and SetWindowPos send it WM_WINDOWPOSCHANGING, WM_NCCALCSIZE and
  WM_WINDOWPOSCHANGED, with WM_SIZE and WM_MOVE, but no WM_NCPAINT and no
  WM_ERASEBKGND.
- InvalidateRect and UpdateWindow do nothing. RedrawWindow with RDW_FRAME
  sends WM_PAINT and WM_NCPAINT, and no WM_ERASEBKGND.

The branch follows these. Its child window gets the clip region and is
painted once it is made, but SetWindowPos sends it no WM_ERASEBKGND. The
results still differ in other ways, which #5480 lists.
