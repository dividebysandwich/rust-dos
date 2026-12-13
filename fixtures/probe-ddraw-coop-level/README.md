# SetCooperativeLevel's focus window and device window

This probe is for #4172. F1 2000 (the Italian release) calls
SetCooperativeLevel with `DDSCL_SETFOCUSWINDOW |
DDSCL_CREATEDEVICEWINDOW | DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN` (291h)
and its game window. The built-in Windows took DDSCL_SETFOCUSWINDOW
only alone and returned DDERR_INVALIDPARAMS, so the game made no primary
surface and faulted on a null pointer. The probe asks Windows 98 SE
which sets of flags with DDSCL_SETFOCUSWINDOW and
DDSCL_CREATEDEVICEWINDOW it takes, and what the device window is.

`ddcoop.c` makes a visible 320x240 popup window, the program's only
window. For each case, it puts the window back at 0,0 with that size,
out of the topmost ones and in the foreground, makes a new DirectDraw
object (through IDirectDraw, IDirectDraw2 and IDirectDraw4 in turn;
Windows 98 SE's DirectX 6.1 has no IDirectDraw7), calls
SetCooperativeLevel once or twice, logs the results, and releases the
object. In the cases where a call can make a window, it lists the
program's top-level windows: class, title, rectangle, styles,
visibility, owner and whether it is the foreground window, and for the
device window its class's style, brush, extra bytes, cursor, icon and
procedure, its instance, and whether it is the active or the focus
window. It does that again after DDSCL_NORMAL and after Release. Some
cases also set 800x600 at 16 bits and restore the mode, set the level
twice, set plain exclusive mode on the program's window after it, or
release the object in exclusive mode. It writes `DDCOOP.TXT` beside
itself and quits.

`DDCOOP.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder. The program that ran has the XXH3-128
`52bded347f2627f2b7ec00fed644f96f`.

## The run

Windows 98 SE (GetVersion C0000A04, a clean install with DirectX 6.1)
booted from a copy of its disk image in rust-dos (main 47f8ccfa9,
`svga_s3`, `pentium_ii`, 128 MB), with the desktop at 640x480. The
program ran from the Start menu's Run, from a hard disk made from a
host folder. Its log is `results-win98se.txt`, with CRLF turned into
LF. The results come from Windows' own DDRAW.DLL and USER.

## Results

The three interfaces give the same results.

- **DDSCL_SETFOCUSWINDOW** goes alone (80h), or with
  DDSCL_CREATEDEVICEWINDOW, DDSCL_EXCLUSIVE and DDSCL_FULLSCREEN
  (291h), and then also with DDSCL_NOWINDOWCHANGES,
  DDSCL_MULTITHREADED, DDSCL_FPUSETUP, DDSCL_ALLOWMODEX,
  DDSCL_ALLOWREBOOT or DDSCL_NORMAL. Every other set fails with
  DDERR_INVALIDPARAMS (80070057): with DDSCL_NOWINDOWCHANGES alone,
  with exclusive mode but no device window, with a device window but
  not exclusive full-screen mode, and with DDSCL_SETDEVICEWINDOW.
- **291h with a NULL window** fails with DDERR_NOHWND (88760239).
- **After exclusive mode**, DDSCL_SETFOCUSWINDOW, alone or in 291h,
  fails with DDERR_HWNDALREADYSET (8876023B), and so does 291h a
  second time.
- **DDSCL_CREATEDEVICEWINDOW without DDSCL_SETFOCUSWINDOW** (211h)
  fails with DDERR_INVALIDPARAMS for a window, even after the focus
  window was set. For NULL it fails with DDERR_NOFOCUSWINDOW (8876025A)
  when no focus window was set, and succeeds when one was. With
  DDSCL_NORMAL (208h) it fails with DDERR_INVALIDPARAMS.
- **The device window**: class and title `DirectDrawDeviceWnd`, 0,0 to
  the screen's size, WS_POPUP, WS_VISIBLE and WS_CLIPSIBLINGS
  (94000000h), WS_EX_TOPMOST, owned by the focus window, of the
  program's thread. Its class has CS_DBLCLKS, the black brush, 4 extra
  bytes for each window, and no cursor or icon; its procedure is in
  DDRAW.DLL, and its instance is DDRAW's. It is neither the active nor
  the focus window. The program's window keeps its rectangle and the
  foreground.
- **SetDisplayMode** makes the device window 800x600, and
  RestoreDisplayMode 640x480 again. The program's window doesn't
  change.
- **The device window goes** with DDSCL_NORMAL, with exclusive mode on
  the program's window (`DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN`), which
  then covers the screen and is topmost, and with Release in exclusive
  mode.
