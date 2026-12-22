# DirectShow's full-screen mode and message drain

Colin McRae Rally (1998) plays its intro film with AutoShow off and then
turns IVideoWindow's full-screen mode on. The built-in Windows kept the
film's window hidden. This probe asks Windows 98 SE what
`put_FullScreenMode` does with the window, which methods work while the
mode is on, and which messages reach the window given to
`put_MessageDrain`.

`dsfull.c` plays `TEST.AVI` (20 pictures of 320x240, written by
`mkavi.py`) through a filter graph and logs, after each step, the active
window, the foreground window, the window at the middle of the screen,
the screen's size, what the video window's methods answer, the shown
top-level windows and the video window with their styles and places, and
the messages that the program's window got since the last step. The
"pointer" line is GetCursorInfo's: whether it shows, and whether it is
any cursor or the standard arrow. "ours" is the video window, "main" the
program's. A value of 9 is one that the method didn't write.

- A: the game's calls. An owner, a message drain, AutoShow off,
  full-screen mode on, Run to the end, `put_Visible(OAFALSE)`,
  `put_Owner(NULL)`, Release.
- B: the same with AutoShow on, and the mode turned off again.
- C: AutoShow off, Run, then the mode on and off.
- D: as C with no owner, the mode on before Run.
- E: as D, with the window shown first.
- F: no owner, AutoShow on, the mode on and off before Run.
- G: no owner, Run, the mode on, `put_Visible(OAFALSE)`, the mode off.
- H: every method of IVideoWindow and some of IBasicVideo while the mode
  is on, then messages posted to the video window, a key that
  TranslateMessage makes a character of, and a message that is sent.
- I: the messages of H without a message drain.
- J: the messages of H with a drain, not full-screen.
- K: as A, with the program's window made active first, and the mode
  turned off at the end.
- L, M, N: a WM_CLOSE posted to the video window: not full-screen,
  full-screen, and full-screen with an owner and a drain.
- O: a key and a click of the devices (`keybd_event`, `mouse_event`)
  while the mode is on, for a program whose loop asks PeekMessage for its
  own window's messages only.
- P, Q: the graph released in full-screen mode with the program's window
  in front under the pointer, without and with a class cursor. R: as Q,
  with the mode turned off first.
- S, T, U: keys, Shift with a key, a mouse move and a click of the
  devices, one at a time, with GetKeyState after each, for the loop of
  O. S has an owner and is full-screen, T has none, and U is not
  full-screen.
- V: WaitForCompletion after WM_CLOSE, with no time to wait and with
  1500 ms, not full-screen, and with no time full-screen.
- W: the program's window brought to the foreground in full-screen mode.
- X: a WM_CLOSE sent. Y: Alt+F4 of the devices in full-screen mode,
  without a drain, and with an owner and a drain.
- Z: `WIDE.AVI` (320x176) with a destination rectangle set before the
  mode is turned on, and set while it is on. The pixels that it reads
  say nothing about Windows' full-screen picture: they are 0 in its
  middle too.
- AA: the mode at 800x600. AB: presses in the frame of a video window
  without an owner, for its drain.

## What Windows 98 SE does

`results-win98se-86box.txt`, from Windows 98 SE with its own DirectX 6.1
in 86Box, run by `tools/guest_probe.py`:

- Turning the mode on shows the video window at once, before the graph
  runs, whatever AutoShow and `put_Visible` said (A, C, D, F). It is a
  top-level window with the style 94000000h (WS_POPUP, WS_VISIBLE,
  WS_CLIPSIBLINGS) over the whole screen, 800x600 too (AA), and in the
  foreground. With an owner it is also the active window of the
  program's thread. Without one the thread has no active window.
- IBasicVideo's destination rectangle is then the largest one with the
  film's shape in the middle of the screen: 0,64,640,352 for 320x176 at
  640x480 (Z). One set before comes back when the mode ends. One set
  while the mode is on goes when it ends.
- The mouse pointer is hidden while the mode is on. In H it is still
  hidden 1 s after Run, after the mouse moves, and 3 s later. When the
  mode is turned off, it shows again (R). When the graph is released in
  the mode, a film without an owner leaves the arrow (T). One with an
  owner leaves the thread's cursor hidden, until the window under it
  sets its class cursor (P, Q, S).
- While it is on, every method of IVideoWindow but
  `get_FullScreenMode` and `put_FullScreenMode` returns 8004023Bh
  (VFW_E_IN_FULLSCREEN_MODE) and changes nothing (H). IBasicVideo's
  methods work.
- Turning it off gives the window back its owner, style, place and
  AutoShow, and leaves it shown, hidden before or not (B, C, D, F, G,
  K). The program's window is active again if it was before (K).
- The video window posts these to the drain and doesn't act on them
  itself, full-screen or not (H, J): 100h to 107h (the keyboard's), 200h
  to 209h (the mouse's, without the wheel) and A0h to A9h (the mouse's in
  the frame). Not WM_MOUSEWHEEL, WM_MOUSEACTIVATE, WM_COMMAND, WM_TIMER
  or a WM_USER message, and not a message that is sent. In J the wheel
  reaches the program's window as DefWindowProc passes it from a child
  to its parent.
- A key's WM_CHAR comes twice (H, J): the video window's thread
  translates WM_KEYDOWN and passes both on, and the program's loop
  translates the WM_KEYDOWN again.
- Without a drain nothing is passed on (I).
- The keys, clicks and mouse moves also reach the drain when the
  program's loop takes only its own window's messages, full-screen or
  not (O, S, T, U). GetKeyState follows the keys as they come when the
  film has an owner (S, U), and doesn't without one (T). The first
  WM_CHAR of Shift with A is 41h in both.
- The mode ends when the program's window comes to the foreground, as
  with `put_FullScreenMode(OAFALSE)`, with EC_FULLSCREEN_LOST (W).
- WM_CLOSE doesn't destroy the video window or stop the graph, and queues
  EC_USERABORT. Not full-screen, it hides the window (L). Full-screen, it
  ends the mode as `put_FullScreenMode(OAFALSE)` does, with
  EC_FULLSCREEN_LOST after EC_USERABORT, and leaves the window shown (M,
  N). One that is sent does the same (X), and so does Alt+F4, with a
  drain too: the drain's window gets the keys and stays open (Y).
- WaitForCompletion gives EC_USERABORT after a WM_CLOSE, but with a
  timeout of 0 it returns 80004004h (E_ABORT) and leaves the event in
  the queue (V).

## What rust-dos does

`results-rust-dos-main.txt` is main at 9ffda7a30 (cases A to K): the
window stays hidden with AutoShow off, every method works, the drain
gets nothing and the pointer stays. `results-rust-dos.txt` is the build
with the fix. What still differs:

- The program's window gets no WM_ACTIVATEAPP when the mode is turned on
  or off (K). On Windows the video window belongs to a thread of
  quartz's own. The built-in one makes it on the program's thread.
- For the same reason the program's window stays active where Windows
  leaves no window of the program's active, after `put_Owner` and after
  the release of the graph (A to I).
- The video window keeps the extended style 100h (WS_EX_WINDOWEDGE),
  where Windows shows 0 while it is a child or full-screen.
- With the pointer hidden, GetCursorInfo gives no cursor in both, and
  flags of 0 on Windows but CURSOR_SHOWING in rust-dos.
- The style of a video window without an owner is 14CF0000h, where
  Windows has WS_CLIPCHILDREN too, 16CF0000h (D to G).
- With the video window in the program's (J), a WM_MOUSEACTIVATE posted
  to it reaches the program's window, and a WM_MOUSEWHEEL doesn't. On
  Windows the wheel does and WM_MOUSEACTIVATE doesn't.
- Without an owner, the full-screen window is the active one of the
  program's thread, where Windows has none.
- Input to a film that isn't full-screen waits until the program's loop
  takes it, for the same reason. The program's window then also gets
  WM_SETCURSOR for it, and no WM_PARENTNOTIFY and WM_MOUSEACTIVATE for a
  click (U). The messages of AB, for a film's window of its own, stay in
  the queue of a loop that takes only the program's window's.
- Windows also queues events 9, Ah, Dh and Eh (EC_PALETTE_CHANGED,
  EC_VIDEO_SIZE_CHANGED, EC_CLOCK_CHANGED and EC_PAUSED).
- The program's maximized window keeps its size when the display mode
  changes, where Windows fits it to the new screen (AA).
- The window at the start: in this run Windows' welcome window was in
  front of the program's.

## Building

`build.cmd`, from an x86 developer command prompt of Visual Studio. Put
`dsfull.exe` and `TEST.AVI` in `C:\DSFULL` of the guest; the log is
`C:\DSFULL\DSFULL.TXT`.
