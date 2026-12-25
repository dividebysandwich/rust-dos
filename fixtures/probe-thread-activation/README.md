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
thread, owned by its main window. No program is known to go wrong when
the owner hears of the activation later than on Windows.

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
- A popup that SetParent moves into the other thread's window doesn't join
  the threads.
- SetFocus of the other thread's window that isn't active activates it, which
  gives it the focus, and then moves the focus to it once more.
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
  window.

`joins.c` has the main thread (A) with its window `own`, and new threads B
and C for each case, which join and part in many ways. After each step it
logs the messages, the window in front, and each thread's active window and
focus. Build it like `activation.c`. It writes `C:\PRB\JOINS.TXT`, and
`results-joins-win98se-86box.txt` is its log from the same Windows:

- Where the threads that join have an active window each, the newest
  thread's stays active and comes in front. It doesn't matter which thread
  attaches, which window was in front and which was activated last. The
  other one's window gets NCACTIVATE, ACTIVATE, ACTIVATEAPP and KILLFOCUS
  (with no window named) when its thread looks for messages, and the call
  that joined the threads doesn't wait for that.
- When threads part, each keeps the active window and the focus that are its
  own, and the front goes with the active window.
- A window that gets an owner of the other thread with SetWindowLong joins
  the threads, and parts them when it loses the owner. A WS_CHILD window
  that SetParent moves into the other thread's window does the same.
- Three threads that windows or AttachThreadInput connect share one queue,
  in whatever order they are joined. An AttachThreadInput to a second thread
  leaves the first one attached.
- AttachThreadInput with FALSE parts threads that an owned window joined.
- ShowCursor returns the sum of the counts of the threads that share the
  queue. Each takes its own count along when they part.
- An owned window, a hidden one that is shown, and a message box wait for
  the owner's thread while that sleeps.
- When the owner is destroyed, the other thread's window stays, active and
  in front, and the threads stay joined.
- When the thread whose window is in front ends, `own` isn't activated.
- A thread's unowned window opened behind `own`, active in its own queue,
  in most cases: after the thread had been joined, had destroyed a child
  window, had shown a dialog, or had done none of that. It came in front
  after the thread had destroyed an owned window that was in front, and in
  the cases with a third thread the first such window did and the second
  didn't. The probe doesn't say what decides that. An owned window of a
  thread that AttachThreadInput parted opened behind too.

What rust-dos does differently:

- A window joins the threads of one process alone. The probes here have no
  windows of two processes. `fixtures/probe-second-window` has them, and
  there Windows 98 SE joins the threads too. AttachThreadInput joins threads
  of two processes by the same rules as those of one.
- A thread's unowned window comes in front, unless the thread has shown a
  message box that another thread's window owns
  (`fixtures/probe-thread-msgbox`), or parted from a queue that stayed in
  front as a window that joined it to that queue went. A window owned by
  one of another thread in front comes in front.
- The threads part when the owner is destroyed.
- When the thread whose window is in front ends, another window of the
  program is activated.
- Of two joined threads, one that has yet to hear that its window isn't in
  front any more doesn't keep it active, even if it is the newest. No probe
  tried that.
- InSendMessage says no in the messages for the window that isn't active any
  more after a join, and SetFocus of another thread's window that isn't
  active moves the focus once.
- An activation that another thread of the queue still had to do is dropped
  when a third window is activated. Windows 98 SE does it first and then
  sends the deactivation.
