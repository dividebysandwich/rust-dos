# Journal playback hooks

This probe is for #3894. Visual Basic 3's `SendKeys` types its keys
through a journal playback hook (`WH_JOURNALPLAYBACK`), and Mordor: The
Depths of Dejenol 1.1, a VB3 game, sets one in its dungeon. rust-dos's
built-in Windows kept the hook but never called it, so the keys never
came and the dungeon took no commands.

`jplay.c` is a 16-bit Windows program. It makes a window with the
focus and sets a journal playback hook with SetWindowsHook, as VB3
does. The hook plays six events: the key 'A' down and up, the extended
key Left down and up, and the left mouse button down and up at the
window's client point (30, 20). It asks for a wait of 200 ms the first
time it gives its first event, and after the last event's `HC_SKIP` it
takes itself away with UnhookWindowsHook. It logs to `JPLAY.TXT` in its
folder each call of the hook (its code and wParam, the event and what
it returned) and each key and mouse message the window gets, with its
wParam and lParam, the time GetMessageTime gives counted from the
hook's start, and GetKeyState of the keys and the button. `build.sh`
builds it with Open Watcom (`WATCOM` set to its folder) as `JPLAY.EXE`.

## The runs

`tools/guest_probe.py` ran it on Windows 98 SE in 86Box and on
rust-dos's built-in Windows 98 SE:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put JPLAY.EXE='C:\JP\JPLAY.EXE' --run 'C:\JP\JPLAY.EXE' \
        --log 'C:\JP\JPLAY.TXT' --done done \
        --out results-win98se-86box.txt \
        --rust-dos RUST-DOS.EXE --rust-dos-out results-rust-dos-main.txt

`results-win98se-86box.txt` is Windows'. `results-rust-dos-main.txt` is
rust-dos at main e40e9acec, which never calls the hook: the log stops
after the host's mouse move and says that the playback didn't end in
10 s. `results-rust-dos-branch.txt` is the pull request's build, which
gives Windows' calls and messages in Windows' order. Before them it has
the mouse move that main has too, from before the hook was set (its
time is -1 ms), where Windows gave none. The times differ: Windows gave
every message the same time, and the branch the times the events played
at. So does the key state at the last message, after the hook went
(#3897).

## Results

- Windows calls the hook with `HC_GETNEXT` (1) and wParam 0. For the
  first event it returned 200, and Windows asked for the same event
  again after the wait, which then returned 0.
- Once the hook returns 0, Windows calls it with `HC_SKIP` (2) at once,
  before the window gets the event's message. It asks for the next
  event only after the window took that message (and the WM_CHAR that
  TranslateMessage made for 'A').
- A key's message has the virtual key from the low byte of paramL as
  its wParam and the scan code from its high byte in its lParam, with a
  repeat count of 1, and the extended bit (bit 24) when bit 15 of
  paramH is set: 001E0001h and C01E0001h for 'A', 014B0001h and
  C14B0001h for Left. GetKeyState follows the keys.
- A mouse event's paramL and paramH are the point on the screen. The
  button's message comes at that point in the window's client
  coordinates, with no WM_MOUSEMOVE before it.
- At the last message, WM_LBUTTONUP, which comes after the hook took
  itself away, GetKeyState gives 0000h for 'A', Left and the button,
  their toggle bits included.
