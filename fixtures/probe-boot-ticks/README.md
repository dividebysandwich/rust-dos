# What Windows' clocks read when the first program starts

Airline Tycoon crashed at start on the built-in Windows (#3989). Its
WM_PAINT handler draws a status bar when `timeGetTime()` minus a time
that starts at 0 is between 600 ms and 5 s, and the game paints once
before it has loaded that bar's bitmaps. The built-in Windows' clocks
counted from the machine's power-on, so the game read about 700 ms
there. The questions were what a real Windows 98 SE gives the first
program it starts after booting, whether its other clocks and the
times of its messages are on the same count, and what GetMessageTime
and GetMessagePos give after the messages that Windows makes when they
are taken.

## The programs

- `uptime.c`, a Win32 program, logs GetTickCount, timeGetTime,
  timeGetSystemTime and QueryPerformanceCounter (in milliseconds) as
  soon as it starts. Then it reads GetTickCount, timeGetTime and
  QueryPerformanceCounter one after the other in 20 rounds, 13 ms
  apart. Then it takes messages, each after moving the cursor with
  SetCursorPos, and logs each one's time and place beside GetTickCount,
  GetMessageTime and GetMessagePos: a message it posts itself, its
  window's first WM_PAINT, a WM_PAINT after InvalidateRect (taken by
  PeekMessage, then by GetMessage), a WM_TIMER of its window's timer, a
  WM_TIMER of a timer with a TimerProc and the time the TimerProc is
  given, and a WM_QUIT after PostQuitMessage (taken by PeekMessage, then
  by GetMessage), each WM_QUIT after a posted message. Last, it reads
  DirectShow's system clock (CLSID_SystemClock) and DirectMusic's master
  clock (IDirectMusic::GetMasterClock) 5 times each, each read just
  after a timeGetTime. It writes `C:\UPTIME.TXT`.
- `msgpeek.c`, a Win32 program, logs GetMessageTime and GetMessagePos
  at start, then looks at one message in each case below with
  PeekMessage, first with PM_NOREMOVE and then with PM_REMOVE. Before
  each case but the first it takes a message it posts itself, so
  GetMessageTime and GetMessagePos have a known value, and it moves the
  cursor and waits about 100 ms after the message is made, so a time
  and a place of the event differ from those of the take. The cases:
  its window's first WM_PAINT, a message it posts, a WM_PAINT after
  InvalidateRect, a WM_TIMER, a WM_PAINT it posts with PostMessage, a
  WM_QUIT it posts with PostThreadMessage, a WM_QUIT it posts with
  PostMessage, a WM_PAINT it posts with PostThreadMessage and the
  WM_QUIT of PostQuitMessage. It posts each message 100 ms after the
  known message, so their times differ from its. Last, it takes a
  posted message, a posted WM_PAINT and a posted WM_QUIT with
  GetMessage. It writes `C:\MSGPEEK.TXT`.
- `msgtm16.c`, a Win16 program, does the same for its first WM_PAINT,
  a posted message, a WM_PAINT after InvalidateRect, a WM_TIMER, a
  WM_PAINT it posts with PostMessage, a WM_QUIT it posts with
  PostMessage and with PostAppMessage and the WM_QUIT of
  PostQuitMessage, and also takes a WM_PAINT and a WM_QUIT of
  PostQuitMessage, and a posted message, a posted WM_PAINT and a posted
  WM_QUIT, with GetMessage. It writes `C:\MSGTM16.TXT`.

`build.sh` builds `UPTIME.EXE`, `MSGPEEK.EXE` and `MSGTM16.EXE` with
Open Watcom (`WATCOM` set to its folder).

## Where they ran

Windows 98 SE in 86Box 6.0, on the standard machine of
`tools/guest_probe.py`, each as the first program after the boot, from
`WIN.INI`'s `run=` line:

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-boot-ticks/UPTIME.EXE='C:\UPTIME.EXE' \
        --run 'C:\UPTIME.EXE' --log 'C:\UPTIME.TXT' --done done \
        --out fixtures/probe-boot-ticks/results-win98se-86box-2.txt

and the same with `MSGPEEK.EXE` and `MSGTM16.EXE` and their logs.

- `results-win98se-86box-1.txt`: the first version of `uptime.c`, in
  commit 0f36fa2ab, which logged the first four clocks and the posted
  message only.
- `results-win98se-86box-2.txt` and `results-win98se-86box-3.txt`:
  `uptime.c` as it is here, on two more boots.
- `results-msgpeek-win98se-86box.txt`: `msgpeek.c`.
- `results-msgtm16-win98se-86box.txt`: `msgtm16.c`.
- `results-rust-dos.txt`: `uptime.c` on rust-dos's built-in Windows 98
  SE with #3989's change, at commit 884ebaa7b, by the same command with
  `--rust-dos` and `--no-86box`. It departs from Windows at the first
  posted message, whose place is 0,0 where Windows gives the cursor's
  320,240 (#4041).

The times differ from boot to boot. The cursor's places are the ones
the programs set, and 320,240, where Windows puts the cursor at start.

## What Windows 98 SE does

- GetTickCount gave the first program 13580, 13431 and 13226 ms in the
  three boots of `uptime.c`. Microsoft's references for GetTickCount
  and timeGetTime say both count from the system's start.
- GetTickCount and timeGetTime are on one count: they read the same in
  39 of the 40 rounds, and in the other timeGetTime read 1 ms more. The
  program's first timeGetTime reads 18 to 40 ms later than its first
  GetTickCount, as that call takes that long.
- QueryPerformanceCounter read 1.0 to 2.0 ms less than GetTickCount and
  timeGetTime, read just before it, in every round.
  QueryPerformanceFrequency gives 1193180.
- In a Win32 program, a posted message has the time and the cursor's
  place of the post, a WM_PAINT and a WM_QUIT posted with PostMessage
  or PostThreadMessage included. A WM_PAINT that Windows makes for a
  window that needs painting, a WM_TIMER and the WM_QUIT of
  PostQuitMessage have the time and the place when they are taken. A
  TimerProc is given GetTickCount at the DispatchMessage that calls it,
  which can be later than its WM_TIMER's time.
- In a Win16 program, a posted message has the time and the cursor's
  place when it is taken, not those of the post (#4037).
- GetMessageTime and GetMessagePos follow each message PeekMessage or
  GetMessage returns, also when PM_NOREMOVE leaves it in the queue,
  except a WM_PAINT that Windows makes and PostQuitMessage's WM_QUIT,
  through which they keep the last message's. That holds in the Win32
  and the Win16 program. A WM_PAINT or a WM_QUIT that a program posts,
  with PostMessage, PostThreadMessage or PostAppMessage, is followed
  like any posted message, whether PeekMessage or GetMessage takes it. Before the first message both programs get
  0 and 0,0.
- DirectShow's system clock and DirectMusic's master clock read what
  timeGetTime read just before, in each of the 5 reads of both boots.
