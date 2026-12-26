# A window with WS_CHILD and WS_POPUP on Windows 98 SE

This probe was for #3181, Streets of SimCity's Urban Renewal Kit
(`WINSCURK.EXE`, a Borland OWL program). Its main window is made with
style D0C00000 (WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION) and no
parent. The built-in Windows refused it as a child window without a
parent, and the kit stopped with "Create fail for window". Its floating
palette, C2C00000 with an MDI child as its parent, has both styles too.
The probe asks Windows 98 SE how it treats a window with both WS_CHILD
and WS_POPUP.

`chpop.c` makes an overlapped main window at 100,100, then each of these
windows in turn, logs what Windows says about it and destroys it:

- A: WS_POPUP | WS_CHILD | WS_VISIBLE | WS_CAPTION, no parent, at the
  kit's place and size (170,0, 300 by 100);
- B: WS_CHILD | WS_VISIBLE, no parent;
- C: as A, with the main window as its parent, at 20,30;
- D: WS_CHILD | WS_VISIBLE, with the main window as its parent;
- E: WS_POPUP | WS_VISIBLE | WS_CAPTION, with the main window as its
  parent;
- F: as A, with a menu of one item;
- G: as A with WS_CLIPCHILDREN, the palette's style, with a child
  window of the main window ("kid") as its parent.

For each it logs to `C:\CHPOP\CHPOP.TXT` the messages both window
procedures got from CreateWindowExA until the queue was empty (with the
CREATESTRUCT's parent and style at WM_NCCREATE and WM_CREATE), the
handle and GetLastError (set to 0 before the call), the style and
extended style, GetParent, GetWindow(GW_OWNER), GWL_HWNDPARENT,
IsChild(main), whether EnumWindows, EnumChildWindows(main) and the
GW_CHILD lists of the desktop and of the main window find it, its
window rectangle and client origin on the screen, and for F GetMenu.

Last, H makes a hidden window of G's style and parent, activates the
main window and shows it with ShowWindow(SW_SHOWNORMAL), then activates
the main window again and shows it with SW_SHOWNORMAL once more, and
logs the active window and the focus after each, and after a SetFocus
of the kid.

`build.cmd` builds `CHPOP.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`. Its log
is `results-win98se-86box.txt`, with CRLF turned into LF. The Add New
Hardware wizard was open on the desktop as it started, which is why
the probe's windows aren't the foreground window and A lost the
activation as it was made.

`tools/guest_probe.py` runs it again in the same way, on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), and on a
rust-dos build at the same time:

```
rust-dos-lock shared --name guest-probe-chpop -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-child-popup/chpop.exe='C:\CHPOP\CHPOP.EXE' \
    --run 'C:\CHPOP\CHPOP.EXE' --log 'C:\CHPOP\CHPOP.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

Window handles, device contexts (WM_ERASEBKGND's wParam) and thread
IDs (WM_ACTIVATEAPP's lParam) change from run to run. So do the
activation and the mouse messages, which depend on what the desktop
shows as the probe starts and where the mouse pointer is.

The same program ran on the built-in Windows 98 SE (`builtin_windows=true`,
`windows_version=98se`, `svga_s3`, `pentium_ii`, 64 MB) of rust-dos from
`C:\CHPOP`.

## Results

- **WS_CHILD with WS_POPUP is a top-level popup.** A was made with no
  parent and no owner (GetParent, GW_OWNER and GWL_HWNDPARENT all 0),
  in the desktop's list of windows, at the screen coordinates it asked
  for. Its style became D4C00000, WS_CLIPSIBLINGS added, and its
  extended style WS_EX_WINDOWEDGE. It got the messages of a shown
  top-level window: WM_NCCREATE, WM_NCCALCSIZE, WM_CREATE, WM_SIZE,
  WM_MOVE, WM_SHOWWINDOW, WM_WINDOWPOSCHANGING, then the activation's
  WM_NCACTIVATE, WM_ACTIVATE and WM_SETFOCUS. No WM_GETMINMAXINFO, as
  for E.
- **With a parent, it is a popup that window owns.** C, like E, had
  the main window as its owner, GetParent and GWL_HWNDPARENT, but
  IsChild(main) was 0, EnumChildWindows didn't find it, and it was in
  the desktop's list at 20,30 on the screen. The main window got no
  WM_PARENTNOTIFY. Only D, with WS_CHILD alone, was a child: in the
  main window's list, at 124,153 (its client area's origin plus 20,30),
  with a WM_PARENTNOTIFY to the main window.
- **With a child window as its parent, the top-level window owns it.**
  G's owner, GetParent and GWL_HWNDPARENT were the main window, not the
  kid, and it was a top-level popup as C was.
- **It has a menu bar.** F's client area starts 19 pixels lower than
  A's, below the menu bar, and GetMenu gives the menu it was made with.
- **WS_CHILD alone needs a parent.** B failed, and GetLastError stayed
  0: Windows 98 SE sets no error there. Wine's `win.c`
  (`test_parent_owner`) has the same for Windows 9x, which leaves the
  last error as it was, where NT sets ERROR_TLW_WITH_WSCHILD.
- **SW_SHOWNORMAL activates such a window only as it shows it.** In H,
  the hidden window became active and took the focus as it was shown.
  Shown again while the main window was active, it left the main
  window active with the focus.

The built-in Windows on main (dbd336288) failed A, B and F with error
1406 (ERROR_TLW_WITH_WSCHILD) and made C and G children of their
parents: in the parent's list, with IsChild 1, a WM_PARENTNOTIFY, no
owner, GetParent 0 and a place inside the parent's client area. In H
the window never became active. D and E matched Windows 98 SE.

With #3181's change, the built-in Windows gives every value above that
Windows 98 SE gives, but for those that depend on the desktop the
probe ran on (the active and foreground windows while the wizard was
open, and WindowFromPoint) and GWL_ID of F, which is its menu's handle
there, and some other value on Windows 98 SE. Its message sequences
differ from Windows 98 SE's as those of E, a WS_POPUP window, already
did on main: no WM_GETTEXT or WM_QUERYNEWPALETTE among them.
