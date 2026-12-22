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
  without an owner, for its drain. It runs last.
- "DefWindowProc": WM_SYSKEYDOWN of F4 given to DefWindowProc for the
  active window, its child, another window and one with CS_NOCLOSE, and
  with each of them active, and with no window active.
- AC: WaitForCompletion(0) eight times after WM_CLOSE, and with the
  events before it taken first. AD: WM_CLOSE from another thread during
  WaitForCompletion(INFINITE).
- AE: as W, with an owner and without, for the loop of O. AF: Alt+F4 for
  that loop, with an owner and without. AG: as W, with a second window
  of the program made active.
- AH: the mode turned off and on again with no messages taken between.
- AI: the pointer over the program's window and not over the film's when
  the mode ends, by the program, by WM_CLOSE and as in W.
- AJ: SetCursor in the mode, then a mouse move. AK: as S without a
  drain. AL: Caps Lock with a key, on and off.
- AM: the destination rectangle for films of 120x200 and 324x188, of
  320x176 at 800x600, with half of the picture as the source, and after
  SetDefaultDestinationPosition. The film of 800x480 has no video
  renderer in the log, so its case says nothing.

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
  film's shape in the middle of the screen, rounded down: 0,64,640,352
  for 320x176 at 640x480 (Z), 0,80,800,440 at 800x600, 176,0,288,480 for
  120x200 and 0,54,640,371 for 324x188. The source rectangle doesn't
  change it, and SetDefaultDestinationPosition makes it the whole
  screen (AM). One set before the mode comes back when it ends. One set
  while the mode is on goes when it ends (Z).
- The mouse pointer is hidden while the mode is on. In H it is still
  hidden 1 s after Run, after the mouse moves, and 3 s later. When the
  mode ends, or the graph is released in it, the pointer of a film
  without an owner shows again, as the arrow in some cases (D, E, AE)
  and as another cursor in others (F, G, M). A film with an owner leaves
  the thread's cursor hidden, until the window under it sets one, as the
  film's own does (Q, R, S, AI). Which cursor that is varies too. A
  cursor that the program sets in the mode shows, with an owner, until
  the mouse moves (AJ).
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
  film has an owner (S, U, AK), and doesn't without one (T). The first
  WM_CHAR is 41h for Shift with A in both. With an owner it follows Caps
  Lock too (AL, which ran only with one).
- The mode ends when a window of the program is activated, as with
  `put_FullScreenMode(OAFALSE)`, with EC_FULLSCREEN_LOST, with an owner
  or without, and whatever the program's loop takes (W, AE, AG). Turned
  off and on again at once, it stays on (AH).
- WM_CLOSE doesn't destroy the video window or stop the graph, and queues
  EC_USERABORT. Not full-screen, it hides the window (L). Full-screen, it
  ends the mode as `put_FullScreenMode(OAFALSE)` does, with
  EC_FULLSCREEN_LOST after EC_USERABORT, and leaves the window shown (M,
  N). One that is sent hides a window that isn't full-screen too (X).
  Alt+F4 does as WM_CLOSE does (Y). With an owner and a drain the
  drain's window gets the keys and stays open (Y, AF). With a drain and
  no owner nothing closes (AF).
- DefWindowProc's Alt+F4 posts SC_CLOSE to the thread's active window,
  whichever window got the key, unless the active one's class has
  CS_NOCLOSE. With no active window it posts nothing.
- WaitForCompletion ends with EC_USERABORT after a WM_CLOSE (V), also
  one that comes while it waits (AD). With a timeout of 0 it takes one
  event from the queue, and returns 80004004h (E_ABORT) unless that one
  ends the play: in AC the fifth call gives EC_USERABORT, and the first
  one does with the other events taken before.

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
  program's thread, where Windows has none. So Alt+F4 closes a film with
  a drain and no owner, which Windows leaves (AF), and a cursor that the
  program sets shows over it until the mouse moves (AJ).
- The film's window loses the mode or closes only when the program's
  loop takes that window's messages, so not in the loops of AE and AF,
  nor during a WaitForCompletion (AD).
- With an owner and no drain, GetKeyState follows the keys only when the
  program's loop takes the film's window's messages (AK).
- When the mode ends, rust-dos shows the arrow where Windows shows
  another cursor in some cases (F, G, M).
- Caps Lock pressed over a film without an owner doesn't change the case
  of the drain's characters. What Windows does there wasn't probed.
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
