# What Windows' clocks read when the first program starts

Airline Tycoon crashed at start on the built-in Windows (#3989). Its
WM_PAINT handler draws a status bar when `timeGetTime()` minus a time
that starts at 0 is between 600 ms and 5 s, and the game paints once
before it has loaded that bar's bitmaps. The built-in Windows' clocks
counted from the machine's power-on, so the game read about 700 ms
there. The question was what a real Windows 98 SE gives the first
program it starts after booting.

`uptime.c` logs GetTickCount, timeGetTime, timeGetSystemTime and
QueryPerformanceCounter (in milliseconds) as soon as it starts. Then it
posts itself a message and logs the message's time, GetMessageTime and
GetTickCount after the message is taken.

`build.sh` builds `UPTIME.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box from
`WIN.INI`'s `run=` line, so it was the first program after the boot, as
`C:\UPTIME.EXE` with no arguments. `results-win98se-86box.txt` is its
log, `C:\UPTIME.TXT`. An earlier build, which posted its message before
it had a message queue, read 13700 ms from GetTickCount, 13709 from
timeGetTime and timeGetSystemTime, and 13707 from
QueryPerformanceCounter on the same machine.

What Windows 98 SE does:

- All four clocks count from when Windows started, about 13.6 seconds
  before the first program runs, on the probe machine.
- A message's time and GetMessageTime are on the same count as
  GetTickCount.
- QueryPerformanceFrequency gives 1193180 (`idle::PERFORMANCE_FREQUENCY`).

The same program on rust-dos's built-in Windows at bc83f6175 read 3 ms
from each clock and 7 ms in the message's time. With #3989's change the
built-in Windows' clocks start at the 13580 ms that GetTickCount gave
here (`idle::WINDOWS_UPTIME_MS`).
