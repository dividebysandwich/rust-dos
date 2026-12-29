# What an MCI driver gets from MMSYSTEM, on Windows 98 SE

This probe was for Critical Path (1993), whose movies QuickTime for
Windows' MCI driver plays (#5334). As it loads, the driver calls three
functions of MMSYSTEM that the built-in Windows lacked:
mciLoadCommandResource (705), mciFreeCommandResource (713) and
DriverCallback (31).

`mcitable.c` is a Win16 program with two command tables as resources
(`table.rc`). It loads and frees them in several orders. Then it calls
DriverCallback for a function, a window, a task and none, with 7777h in
AX and 8888h in DX, and writes what the two hold afterwards, what the
function got at once and what came as a message.

It logs to `C:\PRB\MCITABLE.TXT`. `build.sh` builds `MCITABLE.EXE` with
Open Watcom.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from an installed disk
image, by `tools/guest_probe.py`. Its log is `results-win98se-86box.txt`,
and the branch's is `results-rust-dos-branch.txt`. Both have CRLF turned
into LF. Main lacks the functions, and the probe, which looks them up by
number, says so and ends.

- mciLoadCommandResource gives a table the lowest number that is free,
  from 1, and a table loaded twice two numbers. It gives -1 for a
  resource that isn't there, and without an instance.
- mciFreeCommandResource gives 1 for each number that was given out once,
  free or not, and 0 for others.
- DriverCallback calls a function before it returns, with all it was
  given. A window or a task gets the message posted, with the device in
  wParam and the first parameter in lParam. The message for task 0 goes to
  the running task.
- AX and DX are the caller's after every call, also when no one was told.
