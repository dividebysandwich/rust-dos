# MFC42 message maps and application loop on Windows 98 SE

The guest helper starts an application with a custom CWnd class. A
message map at virtual slot 12 points to its own handlers. It tests
the arguments of the signatures used for a custom message, size,
key, mouse position, activation, painting, background erasure,
position changes and application activation. The handlers are x86
thiscall methods implemented with an unused second register argument.
The probe records the results of all nine SendMessage calls. It passes
high-bit size components to distinguish unsigned dimensions from
signed mouse coordinates. A subclassed child first declines a message
so its parent sees it, then consumes a second message itself.

InitInstance returns TRUE with a main window. The application posts
a message to start its queue. Its idle override calls the base at
counts zero and one and posts two further messages in separate idle
passes. The application consumes one in PreTranslateMessage and passes
the other through the base implementation and the window's
PreTranslateMessage. The handler posts WM_QUIT with code 39.
ExitInstance checks its base result and returns a distinct value to
Run and AfxWinMain. The pointer offset is relative to the application
object in bytes. SetWindowPos with SWP_NOMOVE and MoveWindow without
repaint check the geometry and explicit argument counts. No accelerator
or tooltip path is exercised.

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

Both DLLs gave the same results in `results-win98se.txt`.
