# CreateThread stack on Windows 98 SE

`win98-thread-entry.c` measures the distance in bytes from the stack
base at FS:[4] to ESP. The thread procedure does this before any compiler
prologue, records the argument at ESP+4 and returns the distance as its
exit code. The parent records this as `entry`. For CREATE_SUSPENDED it
also reads ESP with GetThreadContext before ResumeThread and reports the
distance as `suspended`. Zero in that column means no measurement for an
immediately started thread.

On the standard Windows 98 SE machine in 86Box, the distance at entry
was 100 bytes every time the measuring procedure ran. Before ResumeThread
it was 72 bytes. The requested sizes were the default, 12 KB and 2 MB.
The last exceeds the default 1 MB reserve. See `win98-thread-entry.txt`.
The measurements do not cover other Windows releases or process or
fiber entry.

The EBX case sets EBX to 23456 with SetThreadContext and reads it back
with GetThreadContext before the thread runs. The procedure still
received the original parameter, 12345. That parameter was absent at
the future argument slot 96 bytes below the stack base (`present`) and
at the suspended ESP plus 4 and 8 (`arg4`, `arg8`). The slot case writes
34567 in the future slot. The procedure still received 12345.

The suspended frame held the probe's procedure and argument 12 and 8
bytes below the base, respectively (`startpos`, `argpos`). The probe
records only the distances of its own two inputs. The EAX case sets EAX
to the probe's second procedure and verifies it by reading it back. The
original procedure still ran. Changing the two inputs in the suspended
frame instead ran the second procedure with the new argument 45678.
Its exit code 222 in the `entry` column identifies the second procedure.

`win98-thread-dll.c` records the distances at DLL_THREAD_ATTACH and
DLL_THREAD_DETACH without a compiler prologue. They were 572 and 892
bytes on a normal start and return, also with a second copy loaded by
LoadLibraryA in the last case. Zero for the second copy means it wasn't
loaded. The exit case calls ExitThread from the measuring procedure
and also gave 892 at detach. The probe doesn't call TerminateThread.

The attach case writes the same marker as the slot case. The DLL checks
whether the future slot holds 34567 or 12345 (`seen` bits 1 and 2),
and whether the saved argument and procedure still match the original
inputs (bits 4 and 8). Only bits 4 and 8 were set. The DLL replaced both
saved inputs with 56789 and the second procedure. The first procedure
still ran with 12345. The future slot held neither value tested during
attach. Built-in Windows uses zero as a placeholder there until the
callbacks return. The probe doesn't establish its exact contents.

The separate probe `win98-thread-move.c` moves only ESP down by 32
bytes on the same page before ResumeThread, leaving the startup frame
where it was. Its exception filter ran before its worker entered. See
`win98-thread-move.txt`. In contrast, `win98-thread-copy.c` copies the
whole frame 128 bytes lower on the same page and changes both inputs
there. The second procedure ran with the new argument 45678. Its entry
and attach depths both increased by 128 to 228 and 700, respectively.
Detach was still at 892, both on return and when the procedure reserved
another 256 bytes on its stack before calling ExitThread with code 333.
See `win98-thread-copy.txt`.

Use an x86 Visual Studio 2019 developer shell with PowerShell. Set
`$root` to the checkout, `$build` to a private build folder, `$image` to
the Windows 98 SE reference disk, `$box` to 86Box and `$work` to a new
private directory.

```powershell
Push-Location $build
rust-dos-lock shared --name thread-dll -- cl /nologo /Od /GS- "$root/tests/win32/data/win98-thread-dll.c" /link /DLL /NODEFAULTLIB /ENTRY:entry /SAFESEH:NO /OUT:depth.dll
python "$root/fixtures/probe-kernel32-win98/subsys.py" depth.dll
rust-dos-lock shared --name thread-build -- cl /nologo /Od /GS- "$root/tests/win32/data/win98-thread-entry.c" depth.lib /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:thread.exe
python "$root/fixtures/probe-kernel32-win98/subsys.py" thread.exe
rust-dos-lock shared --name thread-move-build -- cl /nologo /Od /GS- "$root/tests/win32/data/win98-thread-move.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:move.exe
python "$root/fixtures/probe-kernel32-win98/subsys.py" move.exe
rust-dos-lock shared --name thread-copy-build -- cl /nologo /Od /GS- "$root/tests/win32/data/win98-thread-copy.c" depth.lib /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:copy.exe
python "$root/fixtures/probe-kernel32-win98/subsys.py" copy.exe
Pop-Location
rust-dos-lock shared --name thread-entry -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/thread.exe=C:\THREAD.EXE" --put "$build/depth.dll=C:\DEPTH.DLL" --put "$build/depth.dll=C:\EXTRA.DLL" --run 'C:\THREAD.EXE' --log 'C:\THREAD.TXT' --done done --work $work --out "$root/tests/win32/data/win98-thread-entry.txt"
rust-dos-lock shared --name thread-move -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/move.exe=C:\THREAD.EXE" --run 'C:\THREAD.EXE' --log 'C:\MOVE.TXT' --done done --work "$work-move" --out "$root/tests/win32/data/win98-thread-move.txt"
rust-dos-lock shared --name thread-copy -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/copy.exe=C:\THREAD.EXE" --put "$build/depth.dll=C:\DEPTH.DLL" --run 'C:\THREAD.EXE' --log 'C:\MOVE.TXT' --done done --work "$work-copy" --out "$root/tests/win32/data/win98-thread-copy.txt"
```
