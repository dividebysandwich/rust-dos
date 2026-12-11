# A thread's windows when the thread ends, on Windows 98 SE

Wine's msg.c checks that a window "should be destroyed on thread exit":
a thread makes a window and ends without destroying it, and IsWindow
of the window is then FALSE. On the built-in Windows the window stayed,
visible, and no thread was left to answer its messages. This probe asks
Windows 98 SE.

`tewprb.c` starts a thread that makes a shown top-level window and a
child of it, and logs the messages they get. The main thread logs
IsWindow of both, lets the thread end, waits for it, and logs IsWindow
and IsWindowVisible again, and any message the windows got after the
thread ended. The thread ends in three ways:

- A: it returns from its thread function.
- B: it calls ExitThread.
- C: the main thread calls TerminateThread on it while it waits.

It writes `C:\TEWPRB\TEWPRB.TXT`. `build.cmd` builds `TEWPRB.EXE` with
Visual Studio 2019's compiler in an x86 developer command prompt,
without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- In all three ways, both windows are gone once the thread has ended:
  IsWindow is FALSE for the top-level window and for its child, and
  neither gets a message after the thread ended (no WM_DESTROY reaches
  the window procedure, whose thread is gone).
- While they are there, Windows 98 SE's IsWindow returns a nonzero
  value that isn't 1 (the window's internal address). The built-in
  Windows returns 1, which is what the documentation's BOOL promises.

The built-in Windows of main (a2843f360), `results-rust-dos-main.txt`,
kept both windows, shown, after the thread ended, and DestroyWindow
from the main thread failed on them.

The branch's log, `results-rust-dos.txt`, matches Windows 98 SE's in
all three ways, apart from the values IsWindow returns.
