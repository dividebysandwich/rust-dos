# Activation between two threads' windows on Windows 98 SE

`activation.c` is a Win32 program with a window in its first thread and
others in its second. The second thread creates, activates and destroys
its windows, and both window procedures note the activation messages they
get, with `sent` where InSendMessage says so. `|call` and `|ret` stand
where the second thread makes a call and gets its result, so the log
shows which messages came before the call returned. `own` is the first
thread's window and `dlg` the second's. The program writes
`C:\PRB\ACT.TXT`.

Disney's Simba's Pride Active Play opens its print dialog in a second
thread, owned by its main window. On main the dialog's activation reached
the main window only after the dialog had closed, and the game then
ignored every click.

It is built with MinGW-w64: `i686-w64-mingw32-gcc-win32 -O1 -mwindows -o
act.exe activation.c`. `tools/guest_probe.py` ran it on an English
Windows 98 SE in 86Box 6.0, and `results-win98se-86box.txt` is its log.
What it shows:

- When the other thread's window owns the new window or is its parent,
  the two threads share an input queue. NCACTIVATE, ACTIVATE,
  ACTIVATEAPP, KILLFOCUS and SETFOCUS for the other thread's window are
  sent, and CreateWindowEx, SetActiveWindow, SetForegroundWindow and
  SetFocus return after its procedure has. SetActiveWindow of the other
  thread's window works, and GetFocus gives it.
- The calls wait as long as the other thread takes: when it sleeps for
  1.5 s, they return after that.
- AttachThreadInput does the same.
- When an owned window is destroyed, the threads part before it hides:
  DestroyWindow returns first, and the owner is activated when its thread
  next looks for messages. A child window's thread parts after the child
  is gone: the focus goes to the parent before DestroyWindow returns.
- A window that SetParent moves into the other thread's window doesn't
  join the threads.
- Windows with no such tie get their messages when their thread looks for
  them, and SetActiveWindow of the other thread's window gives 0.
- When the first thread answers its WM_ACTIVATE with
  SetForegroundWindow, that gives 0. The log doesn't say why.

`tied.c` has the main thread activate a window of its own while the second
thread's unowned window (`theirs`) is in front and that thread looks for
no messages. The second thread's hidden popup (`mid`), which the main
window owns, joins the threads or is gone. Build it like `activation.c`.
It writes `C:\PRB\TIED.TXT`, and `results-tied-win98se-86box.txt` is its
log from the same Windows:

- While the threads are joined, SetActiveWindow, or CreateWindowEx of a
  visible window, waits until the second thread looks for messages: 6 s
  in the cases where it did after 6 s, and still after 15 s in the one
  where it never did.
- With `mid` destroyed, the call returns at once. If `theirs` was made
  before that, it stays in front.
- If `mid` was destroyed first, `theirs` opened behind the main thread's
  window. rust-dos keeps to that whenever a thread parts from a queue that
  stays in front without it.

The probe has both windows in one process. rust-dos joins the threads in
that case alone, and not for windows of two processes.
