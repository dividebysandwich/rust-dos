# CreateThread stack on Windows 98 SE

`win98-thread-entry.c` measures the distance in bytes from the stack
base at FS:[4] to ESP. The thread procedure does this before any compiler
prologue, records the argument at ESP+4 and returns the distance as its
exit code. The parent records this as `entry`. For CREATE_SUSPENDED it
also reads ESP with GetThreadContext before ResumeThread and reports the
distance as `suspended`. Zero in that column means no measurement for an
immediately started thread.

On the standard Windows 98 SE machine in 86Box, the distance at entry
was 100 bytes for all seven cases. Before ResumeThread it was 72 bytes.
The requested sizes were the default, 12 KB and 2 MB. The last exceeds
the default 1 MB reserve. See `win98-thread-entry.txt`. The measurements
do not cover other Windows releases, the contents of the startup frame
or the entry point of a process or fiber.

The last case sets EBX to 23456 with SetThreadContext before the thread
runs. The procedure still received the original parameter, 12345. The
probe leaves the stack pointer unchanged.

Use an x86 Visual Studio 2019 developer shell with PowerShell. Set
`$root` to the checkout, `$build` to a private build folder, `$image` to
the Windows 98 SE reference disk, `$box` to 86Box and `$work` to a new
private directory.

```powershell
Push-Location $build
rust-dos-lock shared --name thread-build -- cl /nologo /Od /GS- "$root/tests/win32/data/win98-thread-entry.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:thread.exe
python "$root/fixtures/probe-kernel32-win98/subsys.py" thread.exe
Pop-Location
rust-dos-lock shared --name thread-entry -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/thread.exe=C:\THREAD.EXE" --run 'C:\THREAD.EXE' --log 'C:\THREAD.TXT' --done done --work $work --out "$root/tests/win32/data/win98-thread-entry.txt"
```
