# Window handles that aren't a window's, on Windows 98 SE

Ancient Evil's setup calls `MessageBoxA` with its instance handle,
00400000, as the owner of each of its boxes. This probe shows what
Windows 98 SE makes of that and of other wrong handles.

`owner.c` writes `C:\PRB\OWNER.TXT` and ends it with `done`. It gives
each of nine handles to `MessageBoxA`, `DialogBoxIndirectParamA`,
`CreateWindowExA` (a popup, an overlapped and a child window) and seven
other calls. It logs the results, the last error (4242 before each call)
and the owner and parent of what was made. A second thread finds the
message box and closes it.

Build it with MinGW-w64 (`i686-w64-mingw32-gcc -O1 -mwindows -o
owner.exe owner.c`) and run it with `tools/guest_probe.py`
(`docs/guest-probes.md`) as `C:\PRB\OWNER.EXE`.

`results-win98se-86box.txt` is its log on an English Windows 98 SE in
86Box 6.0:

- `MessageBoxA`, the dialog and `CreateWindowExA` take the low word of
  the owner's handle. With nothing in it, as in 00400000, there is no
  owner: the box shows, a popup or overlapped window is made, and a child
  window isn't. A window's handle with a high word added names that
  window.
- With the handle of a window that is gone, 3 or -1, none of them makes
  anything. The box gives 0 and the dialog -1. The last error stays.
- `SendMessageA`, `GetWindowTextA` and `GetWindowLongA` take the low word
  too. `IsWindow`, `GetWindowRect` and `PostMessageA` want the whole
  handle.
- `IsWindow` gives a number other than 1 for a window.

rust-dos takes the low word of the owner of a window, a dialog and a
message box under Windows 98. `SendMessageA`, `GetWindowTextA` and
`GetWindowLongA` want the whole handle in rust-dos, and `IsWindow` gives
1.
