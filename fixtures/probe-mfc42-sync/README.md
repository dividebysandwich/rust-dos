# MFC42 locks, threads and registry strings on Windows 98 SE

The guest helper derives a synchronization object by overriding lock
and unlock at virtual slots 5 and 7. It checks which timeouts arrive,
the effect of denied lock and release attempts, a repeated unlock and
an initial lock. Its second object is an initially signalled auto-reset
event. The test checks a successful lock, a timeout and closure on
destruction. A manual-reset event stays signalled after unlock until the
helper resets it. GetProfileString reads a default, a stored string and
an absent entry with no default.

The drawing check constructs CDC on the stack and on the runtime
heap. It calls virtual slot one with flags zero and one respectively,
after either detaching a memory DC or leaving it attached. It checks
the returned identity, stack balance, memory DC lifetime and the
surviving stack storage's handle fields. The text checks exercise
virtual slots 12, 13 and 14 for font selection and background and text
colours. They compare one shared DC with separate drawing and attribute
DCs. Each change reaches both contexts and returns the previous value
from the attribute context. Selecting the previous font again returns
the original wrapper for the replacement font.

The worker receives a pointer to a flag. It records the argument,
priority and thread ID and waits while the caller inspects its
CWinThread fields. The caller duplicates the thread handle before
allowing the worker to return. It uses its duplicate to check the
exit code after the original handle has closed. A second worker starts
suspended. The helper clears its automatic deletion flag before
resuming it. The original handle stays open after that worker exits.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to the Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. The first run uses the
system's own ANSI runtime 6.00.8447.0. For the second, set `$mfc` to
the MFC42.DLL installed by the English CD of Sorry! (4.21.7160) and
set `$otherWork` to a different new run directory.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-startup-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```

Both DLLs gave the results in `results-win98se.txt`.
