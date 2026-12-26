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

`flipwait.c` has a thread wait in Lock, GetDC and Flip for a flip still to
show, and in WaitForVerticalBlank, while a second one of a higher priority
calls a function each millisecond. It writes `C:\PRB\FLIPWAIT.TXT`.

Built with `-DMORE`, `syscalls.c` calls another 60 functions, with some of
Direct3D's methods, and writes `C:\PRB\MORE.TXT`. Its waveOut calls had no
open device in the run here.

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
- Every DirectDraw call waits, whichever surface it is for. Of Direct3D's,
  GetCaps, BeginScene, EndScene and a viewport's Clear do. DrawPrimitive and
  the render states don't.
- Of the functions of USER32 and GDI32 that were called, those go on that
  only work on memory or give a value they keep:
  `syscalls-win98se-86box.txt` and `more-win98se-86box.txt` have the list.
  Some wait in one case alone: DefWindowProc and TranslateMessage go on with
  WM_NULL, and SetTextColor with the color that the DC has.
- WINMM's device counts and capabilities, waveOutGetVolume, auxGetVolume,
  MCI and PlaySound wait. The other volume functions weren't called. The
  versions for Unicode, its timers, joyGetPos, midiOutShortMsg,
  DirectSound's buffers, the heap, files, the registry and Sleep don't.
- The second thread's Unlock waits too. The first thread's end lets the
  mutex go, with ExitThread too, and the surface stays locked. Releasing a
  locked surface lets it go as well.
- The thread that has the mutex keeps it while it sleeps, waits for an
  object or calls PeekMessage. When it called GetMessage with a timer of
  400 ms, and the other thread then called GetCursorPos, Windows 98 SE
  hung: `holder-win98se-86box.txt` ends there.
- A thread that waits for the display in Lock, GetDC, Flip or
  WaitForVerticalBlank has the mutex meanwhile: the other thread's
  GetCursorPos, or AddRef of the DirectDraw object, takes 12 of the 13.3 ms.
  GetTickCount goes on (`flipwait-win98se-86box.txt`).
- A message that it sends to the other thread, which waits in GetMessage,
  doesn't arrive before the mutex is free.
- A thread that unlocks and locks again at once, 40 times, lets one of the
  same priority in 35 times if it sleeps with the mutex, and 16 times if it
  works. One of a higher priority gets in 35 to 39 times.

## rust-dos

The calls that wait on Windows 98 SE wait in rust-dos too
(`src/win32/ddraw/system_lock.rs`). It differs in this:

- IsLost answers from a cache in the program's memory and doesn't wait.
- Of the functions that weren't measured, DirectDraw's wait, and USER32's
  and GDI32's but for 16 that only change the memory they are given (`ALIKE`
  in the code has them and four that were). Clear, BeginScene, EndScene and
  GetCaps wait for the devices and viewports of Direct3D up to version 7,
  where the probe called IDirect3DDevice2's and IDirect3DViewport2's. Those
  of Direct3D 8 and 9 go on, as the rest do.
- The probe didn't look at what DrawPrimitive returned, and drew one
  triangle to the locked surface. It can have failed at once, or have left
  the triangle for later.
- Lock with DDLOCK_NOSYSLOCK holds the mutex while it waits for a flip, as
  without it. The probe has no such wait.
- DefWindowProc and TranslateMessage with WM_NULL, and SetTextColor with the
  color that the DC has, wait.
- Nothing hangs where Windows 98 SE does: the thread in GetMessage gets its
  timer and unlocks.
- A message sent or posted to a thread that waits in GetMessage arrives
  while the mutex is held.
- Of two threads of the same priority the waiting one always gets in. After
  WaitForVerticalBlank it does too, which the probe didn't try. One of a
  lower priority stays out while the other goes on without a rest, and the
  probe has none.
- A waiting thread that is suspended, or moved with SetThreadContext, loses
  its turn. The probe does neither.
- Direct3D 8's Present, SwapBuffers and the frame rate cap wait without the
  mutex. The probe has none of them.
- While a surface is locked with DDLOCK_NOSYSLOCK, Flip, GetFlipStatus and
  a fill of another surface work, where Windows gives DDERR_SURFACEBUSY,
  and GetDC of the locked one gives that where Windows gives 88760249h.
