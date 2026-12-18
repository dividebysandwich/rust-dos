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
The cases are:

- a box owned by the main window (`plain`);
- the same after SetForegroundWindow on the main window;
- the same after a child process that shows a window, takes the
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

## What Windows 98 SE does

`results-win98se-86box.txt` is the log from Windows 98 SE in 86Box,
on the standard machine of `docs/guest-probes.md`.

- **A box or window that the main window owns comes in front.** The
  box takes the foreground and Enter closes it, in every case with the
  main window in front, with or without SetForegroundWindow and the
  child process before it. An owned window takes the foreground
  whether it is made visible, activated or shown.
- **The second thread's unowned windows stay behind.** A box with no
  owner, and an unowned window made visible, activated or shown, is
  the active window of the second thread's queue, while the main
  window keeps the foreground. Enter goes to the main window.
- When the box closes, the main window has the foreground again.
- **With another program in front, the box came in front** in the run
  in this folder, and Enter closed it. An earlier version of the probe,
  whose log isn't kept, left the box behind the other program in the
  same case, so the result may depend on something the probe doesn't
  log, such as the time since the last input. The change leaves this
  case as it was: the box stays behind.

`results-rust-dos-branch.txt` is the change's log, which is Windows 98
SE's but for the case of another program in front.

In `results-rust-dos-main.txt`, from rust-dos 5a8e47949, every box
stayed behind the main window, active in its queue, with Enter going
to the main window, and an owned window that SetActiveWindow activated
did too. An unowned window made visible or shown took the foreground.

Build from this directory in an x86 Visual Studio tools prompt with
`build.cmd`. Run it with `tools/guest_probe.py` as in
`docs/guest-probes.md`: put the executable at `C:\PRB\MSGBOX.EXE`, run
it, read `C:\PRB\MSGBOX.TXT` and wait for `done`.

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-thread-msgbox/msgbox.exe='C:\PRB\MSGBOX.EXE' \
    --run 'C:\PRB\MSGBOX.EXE' --log 'C:\PRB\MSGBOX.TXT' --done done \
    --out fixtures/probe-thread-msgbox/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-thread-msgbox/results-rust-dos-branch.txt
```
