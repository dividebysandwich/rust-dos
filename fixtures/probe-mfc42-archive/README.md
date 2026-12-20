# Writing an ANSI memory archive on Windows 98 SE

Fill the object buffers with a sentinel first. Check each constructor
field and the untouched words at the boundary. Compare the empty file
name and path to the shared empty CString. The options row gives the
values of the two words at offsets 60 and 64.

Store a number and a short string, check the direct buffer before
and after flushing, then close and detach it. The length cases cover
the one-, three- and seven-byte prefixes, growth across multiple
buffers, the minimum window size and closing via the destructor.
The probe uses a growing CMemFile in store mode without an external
buffer. Loading, disk files and alternative modes are outside it.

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
