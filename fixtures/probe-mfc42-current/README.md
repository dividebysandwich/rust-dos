# The current MFC window message on Windows 98 SE

Send a key message to the top window. Within its handler send a
private message to the child. After it returns, check the top message
through the old pointer before calling GetCurrentMessage again.
Also post and dispatch an ordinary key. Check the message fields,
the time and position of the last retrieved message, and whether
the same pointer is reused. Outside the callbacks check the window
and message number. Finally, let the child destroy its own window
inside another handler. Check the original HWND and message after
the CWnd detaches, through both the retained pointer and a fresh
query. Check that they clear after the handler returns.

A second GUI thread holds its own message pointer until the main
thread sends a message and signals it to exit. The main thread
reuses its own pointer afterwards. This checks isolation and reuse,
without inspecting how native Windows cleans up the thread.

Run the same nested dispatch on the attached top window and on a
dialog list box subclassed with DDX_Control. Retrieve and dispatch a
second posted message from the first one's handler after changing the
guest cursor position and allowing the time to advance. The retained
pointer shows the first message's fields, time and position again.
A fresh query keeps its window and parameters but samples the
time and position from the latest retrieval.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to the Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. The first run uses the
system's own ANSI runtime 6.00.8447.0. For the second, set `$mfc` to
the MFC42.DLL installed by the English CD of Sorry! (4.21.7160) and
set `$otherWork` to a different new run directory.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-current-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-current -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-current -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```

The two runs produced `results-win98se.txt` and `results-421.txt`.
The first line reports the file version from the loaded module in
the guest. Compare the remaining 30 lines for behaviour.
