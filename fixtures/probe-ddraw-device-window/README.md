# The device window and the activation

This probe is for #4172, beside `fixtures/probe-ddraw-coop-level`. It
asks Windows 98 SE what DirectDraw does with the focus window and the
device window that DDSCL_CREATEDEVICEWINDOW makes: which window's
procedure DirectDraw replaces, what the device window answers to
WM_MOUSEACTIVATE, what happens to both windows and to the primary
surface when another program takes the activation and when the
program's window is active again, and what the device window does on
SetDisplayMode with DDSCL_NOWINDOWCHANGES.

`dddev.c` closes Windows 98's Welcome window, which a first start
opens, and makes a visible 320x240 popup window, whose procedure logs
the activation, focus, size and position messages it gets. Then, with
IDirectDraw:

1. It sets 291h (DDSCL_SETFOCUSWINDOW, DDSCL_CREATEDEVICEWINDOW,
   DDSCL_EXCLUSIVE, DDSCL_FULLSCREEN) on its window, logs both windows'
   handles and its process's top-level windows, sends the device
   window WM_MOUSEACTIVATE (HTCLIENT, WM_LBUTTONDOWN) and logs the
   answer, sets 800x600 at 16 bits and makes a primary surface. It
   starts Notepad and waits for it to be the foreground window, closes
   it, calls SetForegroundWindow on its window, and then, as the window
   is minimized, ShowWindow(SW_RESTORE). At each step it logs both
   windows (foreground, active, focus, minimized, visible, rectangle,
   topmost, and whether the window procedure is in DDRAW, the class's,
   or another) and what the primary surface's Restore returns. It then
   sets DDSCL_NORMAL and releases the object.
2. It sets 295h (291h with DDSCL_NOWINDOWCHANGES) on a new object, sets
   800x600 at 16 bits and restores the mode, and logs both windows after
   each step.

It writes `DDDEV.TXT` beside itself and quits. `DDDEV.EXE` was built
with Open Watcom 2.0 beta (the build of 2026-10-01). With the
compiler's folder in `WATCOM`, `build.sh` builds it in the current
folder. The program that ran has the XXH3-128
`d1ac5f4e68139e0b47f6fd3a05ec1e08`.

## The runs

Windows 98 SE (GetVersion C0000A04) in 86Box 6.0 on the standard
machine of `tools/guest_probe.py` (an AX6BC board, a Pentium II at 350
MHz, 128 MB, an S3 ViRGE), with the desktop at 640x480, three times:
with its own DirectX 6.1 (`results-win98se-86box.txt`), with DirectX
8.0a installed (`results-win98se-dx8a-86box.txt`) and with DirectX 9.0c
installed (`results-win98se-dx9c-86box.txt`). The three logs give the
same messages and states, handles, pointers and addresses aside:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put DDDEV.EXE='C:\PRB\DDDEV.EXE' --run 'C:\PRB\DDDEV.EXE' \
        --log 'C:\PRB\DDDEV.TXT' --done done \
        --out results-win98se-86box.txt

The message parameters that are pointers or thread IDs, and the
procedures' addresses, change between runs. The program's window was
00000180 and the device window 00000188 in each.

## Results

- **DirectDraw's procedure goes in front of the focus window's** (its
  procedure is in DDRAW while the level holds, and the class's again
  after Release). The device window's procedure is its class's, also in
  DDRAW.
- **The device window answers WM_MOUSEACTIVATE with MA_ACTIVATE** (1),
  as DefWindowProc does.
- **With 291h**, the device window covers the screen and is topmost,
  and follows SetDisplayMode to 800x600. The focus window keeps its
  place and ends the call as the foreground and active window with the
  focus. Inside the call the activation and the focus go to the device
  window and back twice: each time the focus window gets WM_NCACTIVATE
  and WM_ACTIVATE (inactive) and WM_KILLFOCUS naming the device window,
  then WM_NCACTIVATE and WM_ACTIVATE (active) and WM_SETFOCUS naming
  it, then a WM_KILLFOCUS and a WM_SETFOCUS naming itself. 295h gives
  the same messages.
- **Another program takes the activation**: the display goes back to
  the desktop's mode, the focus window is minimized (to 3000,3000) and
  gets WM_ACTIVATEAPP with wParam FALSE, and the device window is
  hidden and takes the desktop's size (640x480). Restore fails with
  DDERR_WRONGMODE (8876024B) while Notepad is in front, after it closes
  (the focus window is then the active and foreground window again,
  still minimized, without the focus), and after SetForegroundWindow.
  The focus window gets no WM_ACTIVATEAPP while it is minimized.
- **ShowWindow(SW_RESTORE)** brings the focus window back to its own
  place (0,0, 320x240, not topmost). Then the mode the program set comes
  back (WM_DISPLAYCHANGE for 800x600 at 16 bits), the focus window gets
  WM_ACTIVATEAPP with wParam TRUE, the device window is shown again at
  800x600, and Restore succeeds.
- **With 295h**, the device window isn't topmost, and SetDisplayMode
  leaves it at 640x480.

Whether the program's mode comes back depends on the display driver,
not on the device window: `fixtures/probe-ddraw-deactivate`, without a
device window, keeps the desktop's mode on a Voodoo3 with 3dfx's
driver, and gets the program's mode back on this S3 ViRGE (#4204).
