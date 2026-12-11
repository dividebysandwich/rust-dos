# ExitWindowsEx and the caller's own window, on Windows 98 SE

This probe was for #3872, Close Combat's setup (an Acme setup from
Microsoft, 1996). At its end the setup calls ExitWindowsEx(EWX_REBOOT,
0) to restart Windows, and its own window refuses WM_QUERYENDSESSION
with "Exit the program as you normally would", which it shows when the
user tries to end the session from the desktop. The built-in Windows
asked that window, so the restart never happened. The probe asks
Windows 98 SE whether the caller's own window is asked.

`ewxq.c` makes a visible top-level window whose procedure refuses
WM_QUERYENDSESSION and logs it and WM_ENDSESSION, calls
ExitWindowsEx(EWX_LOGOFF, 0), logs what it returned, and then takes its
messages for 20 seconds, so that a WM_ENDSESSION sent or posted after
the call would show. It logs to `C:\EWXQ\EWXQ.TXT`. A logoff was asked,
not a restart, so that the probe could log what came after the call.

`build.cmd` builds `EWXQ.EXE` with Visual Studio 2022's compiler
(14.44) for x86, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`, by `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF:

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
