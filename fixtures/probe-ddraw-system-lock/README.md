# The system's lock while a DirectDraw surface is locked

Windows 95 and 98 hold the Win16 mutex from a surface's Lock to its
Unlock. These probes ask Windows 98 SE which holds do that, and which
functions of another thread wait for it.

`syslock.c` holds each kind of surface for 200 ms: the front and back
buffer, a surface in video memory and one in system memory, locked with
and without DDLOCK_NOSYSLOCK and through IDirectDrawSurface7, or with
its DC out. A second thread starts one of 29 calls 50 ms into that, and
the probe logs those that took 60 ms or longer or failed. It does this
in a window and in exclusive mode, and writes `C:\PRB\SYSLOCK.TXT`.

`syscalls.c` locks the back buffer of an exclusive 640x480x16 mode for
60 ms, and a second thread calls one of about 140 functions 15 ms into
that. The time each took says whether it waited. At the end the second
thread unlocks the surface, and a thread that has it locked ends. It
writes `C:\PRB\SYSCALLS.TXT`.

`holder.c` looks at the thread that has the mutex: it waits, sends the
other thread a message, or unlocks and locks again at once. It writes
`C:\PRB\HOLDER.TXT`, and Windows hangs before its last line.

`build.sh` builds them with MinGW-w64.

## The runs

Windows 98 SE with DirectX 7 in 86Box 6.0 on the standard machine with a
Voodoo 3 3000 PCI and 3dfx's driver 4.12.01.0666 (`docs/guest-probes.md`,
`--set Video.gfxcard=voodoo3_3k_pci`).

- Lock of a surface in video memory takes the mutex, in a window and in
  exclusive mode, and so does GetDC. Unlock and ReleaseDC let it go.
- With DDLOCK_NOSYSLOCK, or a surface in system memory, nothing waits.
  The primary surface takes the mutex with DDLOCK_NOSYSLOCK too.
  (With DDLOCK_NOSYSLOCK some calls of DirectDraw give
  DDERR_SURFACEBUSY instead.)
- Every DirectDraw call waits, whichever surface it is for.
- Of USER32's and GDI32's functions, all wait but those that only work
  on memory or give a value they keep: `syscalls-win98se-86box.txt` has
  the list.
- WINMM's device counts and capabilities, MCI and PlaySound wait. Its
  timers, joyGetPosEx, DirectSound's buffers, the heap, files, the
  registry and Sleep don't.
- The second thread's Unlock waits too. The first thread's end lets the
  mutex go, and the surface stays locked.

- Each function that `syscalls.c` lists as going on was called once.
  `holder.c` saw GetWindowThreadProcessId for the other thread's window
  wait, and DefWindowProc with WM_SETTEXT.
- The thread that has the mutex keeps it while it sleeps, waits for an
  object or calls PeekMessage. When it called GetMessage with nothing in
  its queue, and the other thread then called GetCursorPos, Windows 98 SE
  hung: `holder-win98se-86box.txt` ends there.
- A message that it sends to the other thread, which waits in GetMessage,
  doesn't arrive before the mutex is free.
- With the mutex free for a moment, a waiting thread of a higher priority
  gets it, also if the first locks again at once.

## rust-dos

The calls that wait on Windows 98 SE wait in rust-dos too, except IsLost,
which answers from a cache in the program's memory
(`src/win32/ddraw/system_lock.rs`). Direct3D's methods and the other
functions of WINMM and KERNEL32 weren't measured and don't wait. Where
Windows 98 SE hangs, only the two threads do, and a message sent while the
mutex is held arrives.
