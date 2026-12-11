# ExitWindowsEx and the caller's windows, on Windows 98 SE

These probes were for #3872, Close Combat's setup (an Acme setup from
Microsoft, 1996). At its end the setup calls ExitWindowsEx(EWX_REBOOT,
0) to restart Windows, and its own window refuses WM_QUERYENDSESSION
with "Exit the program as you normally would", which it shows when the
user tries to end the session from the desktop. The built-in Windows
asked that window, so the restart never happened. The probes ask
Windows 98 SE which windows ExitWindowsEx asks and tells.

`build.cmd` builds both with Visual Studio 2022's compiler (14.44) for
x86, without the C runtime.

## EWXR: a restart, with a second thread and another process

`ewxr.c` run with no argument is the caller. It starts itself again as
`EWXR.EXE other`, a second process with a window, and waits for it to be
idle. Then it makes a window on a second thread of its own, and one on
its calling thread, which refuses WM_QUERYENDSESSION, and calls
ExitWindowsEx(EWX_REBOOT, 0). Each window logs the two messages with its
name: `own` (the calling thread), `thread` (the caller's second thread)
and `other` (the second process). The log is `C:\EWXR\EWXR.TXT`. When
Windows comes back after the restart, its `run=` line starts the caller
again, which sees the log, notes that it started again and ends.

Windows 98 SE, `results-ewxr-win98se-86box.txt`:

```
start
other process: WaitForInputIdle 0
ExitWindowsEx(EWX_REBOOT) called
other: WM_QUERYENDSESSION lParam 00000000, answers TRUE
other: WM_ENDSESSION wParam 1 lParam 00000000
started again after the restart
done
```

The other process's window is asked and told that the session ends. The
caller's windows, on its calling thread and on its second thread, get
neither message, and Windows restarts. The whole calling process is left
out. On main (`results-ewxr-rust-dos-main.txt`) the caller's own window
was asked, refused, the other window learned that the session goes on,
and the call returned FALSE. With the branch
(`results-ewxr-rust-dos-branch.txt`), rust-dos logs the same as Windows
98 SE up to the restart. Its log stops there: the built-in Windows
restarts, but `tools/guest_probe.py` doesn't start the probe again after
it, so the last two lines aren't written.

## EWXQ: a logoff, and what comes after the call

`ewxq.c` makes a visible top-level window whose procedure refuses
WM_QUERYENDSESSION and logs it and WM_ENDSESSION, calls
ExitWindowsEx(EWX_LOGOFF, 0), logs what it returned, and then takes its
messages for 20 seconds, so that a WM_ENDSESSION sent or posted after
the call would show. It logs to `C:\EWXQ\EWXQ.TXT`.

Windows 98 SE, `results-ewxq-win98se-86box.txt`:

```
window made
ExitWindowsEx(EWX_LOGOFF) called
ExitWindowsEx returned 1, GetLastError 0
20 s of messages later
done
```

The window got neither message, and the call returned TRUE. The
program kept running for the 20 seconds after it. On main the built-in
Windows sent the window WM_QUERYENDSESSION with lParam
ENDSESSION_LOGOFF, the window refused, and the call returned FALSE.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`, by `tools/guest_probe.py`. The logs have CRLF turned into LF.
