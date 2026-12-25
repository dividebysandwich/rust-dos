# A second thread's windows while its program is in front

`msgbox.c` is a Win32 program whose main thread shows a window,
brings it to the foreground and runs its messages. A second thread,
with no window of its own, then opens message boxes and windows, and
logs what GetForegroundWindow, GetActiveWindow and GetFocus give it.
F1 Championship Season 2000's setup (InstallShield 6) runs its script
in such a thread and opens its last message boxes for the main
thread's window after the EA registration program it started has
ended.

Each message box case sets a thread timer, which runs inside the box's
own message loop. After 500 ms it logs the state and presses Enter
with keybd_event. Enter closes the box with IDOK if the box has the
keyboard. Otherwise a second timer closes it with IDCANCEL 2 s later.
The cases are, in order:

- before the thread's first message box, an unowned window of its own
  made visible with WS_VISIBLE: first, after a window that the main
  window owns made visible, after another one hidden and then
  activated with SetActiveWindow, and after a key that an unowned
  window of its own took;
- a box owned by the main window (`plain`), and the unowned window
  made visible again after it;
- the box after SetForegroundWindow on the main window;
- the box after a child process that shows a window, takes the
  foreground and a click, and ends, with and without
  SetForegroundWindow;
- a box with no owner;
- a window of the second thread's own, unowned and owned by the main
  window, made visible with WS_VISIBLE, hidden and then activated with
  SetActiveWindow, or hidden and then shown with ShowWindow;
- a box while another program, which took a click, is in front.

The log names windows: `main` (the main thread's), `box` (a dialog of
the second thread), `own` (the second thread's window), `child` (the
other program's), `other` (anything else, such as the box's button,
which has the focus) and `none`.

`created.c` repeats what Wine's conformance tests do in user32's
`win.c` (`test_SetForegroundWindow`) and d3d8's `device.c`
(`test_wndproc`): the main thread shows windows, and a new second
thread creates a visible unowned window, a popup as in `win.c` or a
maximized captioned window as in `device.c`. The main thread waits in
WaitForSingleObject or runs its messages meanwhile, and both threads
log the state. The cases run before the process has taken any input,
after it has taken a key, in a child process it starts, and 210 s
after the last key, past the foreground lock's time-out, which the log
gives. In some cases the thread first shows and destroys a popup of
its own, the main thread takes a key after the thread starts, or the
thread's window is an overlapped one, as `msgbox.c`'s is. Its log
names `main` and `main2` (the main thread's windows), `thread` (the
second thread's window the case is about), `other` (any other window,
such as the shell's at the start or the thread's first popup) and
`none`.

`first.c` finds what makes the thread's unowned windows stay behind.
In each case a new second thread does one thing first, then makes an
unowned popup visible: nothing, GetMessage, a thread timer, a box owned
by the main window closed by a message (EndDialog) or by Enter, a box
with no owner closed by a message or by Enter, or the main window
disabled and enabled again. Two more cases show a hidden popup with
ShowWindow or with SetWindowPos(SWP_SHOWWINDOW). Its log names `main`,
`own` (the popup), `box`, `other` and `none`.

`owned.c` shows owned windows of a new second thread while the window
in front isn't always their owner, as InstallShield 6's wizard opens its
pages: each is owned by the setup's main window, while a disabled popup
of the main thread is in front. The main thread has a window (`main`), a
popup that `main` owns (`cover`) and an unowned window (`peer`), and
brings one of them in front. The second thread then makes a window
visible, shows or activates one, or opens a message box. The owner is
`main`, `cover`, `peer` or a popup of the second thread's own that
`main` owns (`mine`), which stays hidden, and in one case the window in
front or the owner is disabled. In some cases the thread has ended a box
owned by `main` first. Two more boxes are owned by `mine` with `cover`
and with `peer` in front. In the last cases the window is shown without
activation and then given the focus with SetFocus. The main thread hides
`cover` afterwards, as the setup does, and the log says which window
took Enter.

`gone.c` shows which window comes in front when an owned window goes
whose owner (`mid`) is hidden, disabled, minimized or in order. `main`
owns `mid`, or a second hidden window between them (`deep`), and in two
states `main` is minimized or disabled too. `peer`, which nobody owns, is
in front before, and so just below the window that goes. That is a
message box closed by EndDialog, or a popup destroyed or hidden, in the
main thread and in a second one that makes `mid` and the popup itself.
`mid` stays until the log is written. In three cases a second thread's
window (`theirs`) is in front while the main thread shows or activates a
popup that `main` owns, or opens a box. The last cases end dialogs with
EndDialog too, one from DialogBox and one from CreateDialog, and have the
second thread use a `mid` that the main thread made. They also log
whether `mid` is enabled.

## What Windows 98 SE does

`results-win98se-86box.txt`, `created-win98se-86box.txt`,
`first-win98se-86box.txt`, `owned-win98se-86box.txt` and
`gone-win98se-86box.txt` are the logs from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- **A box or window that the main window owns comes in front.** The
  box takes the foreground and Enter closes it, in every case with the
  main window in front, with or without SetForegroundWindow and the
  child process before it. An owned window takes the foreground
  whether it is made visible, activated or shown.
- **So does every owned window and box of `owned.c`**, whichever of the
  main thread's windows is in front, whoever owns the window, with the
  owner or the window in front disabled, and after an earlier box. It
  keeps the foreground when `cover` is hidden, and takes Enter.
  SetFocus brings an owned window in front too, in every case.
- **When an owned window goes, its own owner comes in front if it is
  visible and enabled**, minimized or not (`gone.c`). If it isn't:
  - a message box, and a dialog that EndDialog ends, from DialogBox or
    CreateDialog, makes it active and brings it in front all the same,
    hidden, disabled or not;
  - a destroyed window brings its owner's owner in front, if that is
    visible and enabled, minimized or not, and no owner further up;
  - a hidden window looks at no further owner.

  Else the topmost window left comes in front. It is so in both threads,
  and for a second thread's window or box whose owner the main thread made.
  In `owned.c` the thread destroys the hidden `mine` after its box, so
  `main` is in front in the end.
- **An owned window of the main thread stays behind a second thread's
  window** that no window of the main thread owns (`gone.c`), as does its
  message box.
- **A new second thread's unowned window comes in front when it is
  made visible.** In every case of `created.c` the thread's window
  takes the foreground, whatever its style, whether the main thread
  waits or runs its messages, and whatever input came before. In
  `msgbox.c` it does so too before the thread's first message box,
  also after an owned window of the thread's and after a key the
  thread took. In `first.c` it does so after GetMessage, a thread
  timer, a box with no owner and the main window disabled and enabled
  again, and when ShowWindow or SetWindowPos shows it.
- **After a message box owned by the main window, the thread's unowned
  windows stay behind.** Once such a box has opened and closed, whether
  a message or Enter closed it, an unowned window made visible,
  activated or shown is the active window of the second thread's
  queue, while the main window keeps the foreground. A box with no
  owner stays behind too then, and Enter, pressed at it, goes to the
  main window.
- **A box with no owner, as the thread's first window, comes in
  front** (`first.c`).
- When the box closes, the main window has the foreground again.
- **With another program in front, the box came in front**, and
  Enter closed it.

## What rust-dos does

`results-rust-dos-main.txt` and `created-rust-dos-main.txt` are from
rust-dos 5a8e47949, before the owned windows' rule. There every box
stayed behind the window in front, active in its queue, with Enter
going to that window, and an owned window that SetActiveWindow
activated did too. An unowned window made visible or shown took the
foreground, before and after a box.

`owned-rust-dos-main.txt` is from rust-dos d9c010841, where an owned window
came in front only when its owner was the window in front. In the other
cases of `owned.c` the window in front kept the foreground and Enter.
`gone-rust-dos-main.txt` is from 407b0836c, with the same rule. The window
in front in the end is another one than Windows 98 SE's in 41 of the 86
cases in which a window goes: in 26, the topmost window came in front
because the owner couldn't, and in 15, the second thread's message box
never came in front.

`results-rust-dos-branch.txt`, `created-rust-dos-branch.txt`,
`first-rust-dos-branch.txt`, `owned-rust-dos-branch.txt` and
`gone-rust-dos-branch.txt` are from the built-in Windows with the owned
windows' rule, and with the thread's unowned windows kept behind once it
has ended a message box owned by a window of another thread of its process.
They are Windows 98 SE's logs but for these cases:

- the box with another program in front stays behind that program,
  for which there is no evidence yet (#4524);
- a box with no owner, as the thread's first window, stays behind the
  main window, where Windows 98 SE brings it in front (#4539);
- in `owned.c`, while a window of the thread that the main thread's
  window owns is shown without activation, GetActiveWindow and GetFocus
  in the thread give 0, where Windows 98 SE gives the main thread's
  active window (#5058);
- in `gone.c`, where the window in front in the end is Windows 98 SE's
  in all 86 cases, the second thread doesn't see the main thread's active
  window (#5058), and for a moment no window is in front after a window of
  its own is destroyed or hidden, or after its box or dialog ends whose
  owner the main thread made;
- in `gone.c`, an owner that was disabled before a message box or a dialog
  from DialogBox is enabled when it ends, where Windows 98 SE leaves it
  disabled, as on main (#5084);
- in `gone.c`, a popup that `main` owns comes in front of the second
  thread's window when it is made with WS_VISIBLE, as on main (#5058);
- in `created.c`, SPI_GETFOREGROUNDLOCKTIMEOUT gives 0, where Windows
  98 SE gives 15000 (#4542), and at the start no window is in front,
  where Windows 98 SE has a window of its shell there.

Build from this directory in an x86 Visual Studio tools prompt with
`build.cmd`. Run them with `tools/guest_probe.py` as in
`docs/guest-probes.md`: put the executable at `C:\PRB\MSGBOX.EXE`, run
it, read `C:\PRB\MSGBOX.TXT` and wait for `done`, and the same with
`CREATED.EXE` and `CREATED.TXT`, `FIRST.EXE` and `FIRST.TXT`,
`OWNED.EXE` and `OWNED.TXT`, and `GONE.EXE` and `GONE.TXT`.

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-thread-msgbox/msgbox.exe='C:\PRB\MSGBOX.EXE' \
    --run 'C:\PRB\MSGBOX.EXE' --log 'C:\PRB\MSGBOX.TXT' --done done \
    --out fixtures/probe-thread-msgbox/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-thread-msgbox/results-rust-dos-branch.txt
```

`created.c` waits 210 s, so its run needs `--timeout 900`.
