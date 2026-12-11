# Which windows a Win16 program's broadcasts reach

On Windows 98 SE a Win32 program's SendMessageA, PostMessageA and
SendNotifyMessageA to HWND_BROADCAST give a message from WM_USER to
0xBFFF to no window (`fixtures/probe-display-change-sent`). The
launcher that Civilization II Multiplayer Gold's IVI_95NT.EXE starts
is a Win16 program that broadcasts WM_USER with SendMessage, which
rust-dos's 16-bit USER hands on to SendMessageA. The question is
whether a Win16 program's broadcasts of private messages reach the
windows.

`wbcast.c` makes a top-level window, then broadcasts WM_USER+1 with
SendMessage, WM_USER+2 with PostMessage and a message from
RegisterWindowMessage with SendMessage, to HWND_BROADCAST (FFFFh). It
pumps messages for half a second after each and logs what each call
returned and which messages its window got.

`build.sh` builds `WBCAST.EXE` with Open Watcom (`WATCOM` set to its
folder) and marks it for Windows 3.10. `tools/guest_probe.py` ran it on
Windows 98 SE in 86Box as `C:\WBCAST.EXE`, with its log
`C:\WBCAST.TXT`: `results-win98se-86box.txt` is that log.

What Windows 98 SE does: the window gets all three broadcasts. The
WM_USER+1 of SendMessage comes inside the call, the WM_USER+2 of
PostMessage when the program next takes messages, and each call
returns 1. A Win16 program's broadcasts of private messages reach its
own window, where a Win32 program's reach none, its own included. The
probe has no window of another task or of a Win32 program, so it
doesn't show whether those get them.
