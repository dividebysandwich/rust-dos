# System messages with pointers, sent between processes

This probe was for #3671. The Magic School Bus Explores Bugs' launcher
calls SetWindowTextA, SetForegroundWindow and BringWindowToTop on the
window of its player, another process. The built-in Windows sent the
player WM_WINDOWPOSCHANGING with the address of a WINDOWPOS on the
launcher's stack, which the player's address space doesn't have, and
the player ended with a page fault. The probe shows what a window
procedure gets on Windows 98 SE when another process causes such
messages.

`xmsg.c` runs as `C:\PRB\XMSG.EXE` (process A). It makes a window and
starts itself again with the window's handle (process B), then handles
its messages until B ends. Its window procedure logs, for each
WM_WINDOWPOSCHANGING, WM_WINDOWPOSCHANGED, WM_GETMINMAXINFO,
WM_NCCALCSIZE, WM_SETTEXT, WM_GETTEXT, WM_STYLECHANGING and
WM_STYLECHANGED sent from another thread, whether lParam is readable,
and some of what it points to. It sets WM_WINDOWPOSCHANGING's cx to 123
and fills WM_GETTEXT's buffer with "text from A". B calls SetWindowTextA,
SetWindowPos (200 by 150), SendMessageA with WM_GETTEXT and
BringWindowToTop on A's window and logs what it gets back. A copies B's
log into its own, `C:\PRB\XMSG.TXT`.

`build.cmd` builds `XMSG.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime. Its lines
"from B" mean from another thread: the second WM_GETTEXT on Windows 98
SE comes from the shell.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program on the `run=` line of `WIN.INI`.
Its log is `results-win98se-86box.txt`, with CRLF turned into LF.

```
rust-dos-lock shared --name guest-probe-xmsg -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put xmsg.exe='C:\PRB\XMSG.EXE' \
    --run 'C:\PRB\XMSG.EXE' --log 'C:\PRB\XMSG.TXT' --done done \
    --out results-win98se-86box.txt --rust-dos path/to/rust-dos.exe
```

## What it shows

- The WINDOWPOS of WM_WINDOWPOSCHANGING is readable in A and holds
  what B asked for: A's window, cx 200, cy 150. What A writes there
  comes back: B's window is 123 wide after SetWindowPos.
- WM_GETMINMAXINFO's, WM_NCCALCSIZE's (and its pointer to a WINDOWPOS)
  and WM_WINDOWPOSCHANGED's data are readable in A.
- WM_GETTEXT's buffer is A's to write, and B gets the text A wrote.
- SetWindowTextA from B sends A no WM_SETTEXT, and A's title changes.
- BringWindowToTop sends WM_WINDOWPOSCHANGING with SWP_NOSIZE and
  SWP_NOMOVE (flags 3), and no WM_GETMINMAXINFO.
- Microsoft's SendMessage reference (Remarks) says the system
  marshals the messages below WM_USER between processes.
