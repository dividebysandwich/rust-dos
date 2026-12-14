# A launcher and a hidden game window on Windows 98 SE

The launcher in `focus.c` waits for a new process. It either destroys its
foreground window before starting the process, as Bob the Builder does,
or leaves it up. The new process creates a hidden top-level window and
tries one of three ways to activate it. The two SetActiveWindow cases
differ only in WS_EX_TOPMOST, which the plain case omits.

In `results-win98se-86box.txt`, from Windows 98 SE with DirectX 8.0a in
86Box, SetActiveWindow and SetFocus both give the hidden window the
foreground, activation and focus. So does IDirectDraw7's exclusive
fullscreen SetCooperativeLevel, before SetDisplayMode shows the window.
This holds with and without the launcher's window. On rust-dos 1ad5abebc
the window gets activation and focus but never the foreground. This
matters when a game acquires the foreground mouse before showing the
window. The separate question of visibility after SetDisplayMode is
outside this USER32 comparison.

The next cases give the child a visible window, destroy it and activate
another one. The second activation takes the foreground whether the
window is hidden or shown without activation first. Giving focus to a
button in a hidden window also brings the top level to the foreground.

Finally a third process shows a separate window. The probe clicks the
launcher and either destroys it or clicks the other window, leaving the
launcher behind it. The launcher can activate its own window without
taking the foreground. Its newly started child, however, can take it,
even from the other process. A click in that process after the child
starts changes the result. SetActiveWindow gives the child activation
and focus behind the other window, both on a first activation and on
reactivation. SetForegroundWindow also succeeds before such a click and
fails after it. The click lines come from WM_LBUTTONDOWN in each window.

The three handle columns compare each result with the window of the
logging process. Only DirectDraw calls have an HRESULT. Other lines use
zero in that field.

Build from this directory in an x86 Visual Studio 2022 tools prompt:

```bat
cl /O1 /GS- /Zl focus.c /link /nodefaultlib /entry:start /subsystem:windows kernel32.lib user32.lib ddraw.lib dxguid.lib
python ../probe-kernel32-win98/subsys.py focus.exe
```

Run with `tools/guest_probe.py` as in `docs/guest-probes.md`. Put and
run the executable at `C:\PRB\FOCUS.EXE`, read `C:\PRB\FOCUS.TXT` and
wait for `done`. Use a fresh guest copy with no earlier log.

## A press between launch and activation

`timing.h` adds cases in which the other program is in the foreground
at launch. Two named events hold it at a selected point in processing
the input while the child calls SetActiveWindow.

- Cases 0 to 3 inject a left button press and 4 to 7 a key press. Each
  group stops before looking at the queue, after a non-removing peek,
  after removal or after dispatch. In all eight the child gets focus
  and activation behind the other program. A system key (Y) also
  prevents taking the foreground. A move (8), posted button message
  (9), button release (U) and key release (K) do not.
- A new thread of the child (T) can take the foreground. Starting
  another process (N) does not stop the child doing so either. Giving
  the foreground back to the other program (R) does. In P the child
  can give it to the launcher. In Q a click prevents the same call.
- After a click the child's SetFocus (F) leaves it behind. DirectDraw
  exclusive fullscreen takes the foreground anyway, with the click
  before or after DirectDrawCreateEx (D and L). That separate case
  differs on main and is outside this USER32 change.
- With a click on the launcher (A), or after SetForegroundWindow gives
  the launcher the foreground (B and E), activating and then showing
  the hidden window leaves it behind. Selecting the program already
  in front (C) does not prevent taking the foreground.
- Finally, the launcher takes a key and hides its active window with
  SetWindowPos. It starts another application, waits for input idle
  and shows the window while still active behind the other one.
  Both ShowWindow and a direct SetWindowPos with SWP_SHOWWINDOW leave
  the window behind.

These observations do not establish how a chain of launchers inherits
the parent's permissions (#2168).
