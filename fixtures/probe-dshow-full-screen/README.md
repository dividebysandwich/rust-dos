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
- L, M, N: a WM_CLOSE, such as Alt+F4's, posted to the video window: not
  full-screen, full-screen, and full-screen with an owner and a drain.
- O: a key and a click of the devices (`keybd_event`, `mouse_event`)
  while the mode is on, for a program whose loop asks PeekMessage for its
  own window's messages only.

## What Windows 98 SE does

`results-win98se-86box.txt`, from Windows 98 SE with its own DirectX 6.1
in 86Box, run by `tools/guest_probe.py`:

- Turning the mode on shows the video window at once, before the graph
  runs, whatever AutoShow and `put_Visible` said (A, C, D, F). It is a
  top-level window with the style 94000000h (WS_POPUP, WS_VISIBLE,
  WS_CLIPSIBLINGS) over the whole screen, and the active one in the
  foreground.
- The mouse pointer is hidden while the mode is on. In H it is still
  hidden 1 s after Run, after the mouse moves, and 3 s later. When the
  mode ends, or the graph is released, it shows again.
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
- The keys and clicks also reach the drain when the program's loop takes
  only its own window's messages, and GetKeyState doesn't see them (O).
- WM_CLOSE doesn't destroy the video window or stop the graph, and queues
  EC_USERABORT. Not full-screen, it hides the window (L). Full-screen, it
  ends the mode as `put_FullScreenMode(OAFALSE)` does, with
  EC_FULLSCREEN_LOST after EC_USERABORT, and leaves the window shown (M,
  N).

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
- After the release in O, Windows' log has no pointer, where it has one
  after the release in A. rust-dos shows the arrow in both.
- The window at the start: in this run Windows' welcome window was in
  front of the program's.

## Building

`build.cmd`, from an x86 developer command prompt of Visual Studio. Put
`dsfull.exe` and `TEST.AVI` in `C:\DSFULL` of the guest; the log is
`C:\DSFULL\DSFULL.TXT`.
