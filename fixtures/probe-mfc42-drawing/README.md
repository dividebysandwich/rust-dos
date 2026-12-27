# Drawing and attribute contexts on Windows 98 SE

Draw an M through CDC virtual slots 25 and 28, select a pen, set the text
alignment and draw a line. Test a shared drawing and attribute
context (0), two different contexts (1) and no attribute context
(2). The probe reports which bitmap received text or the first pixel
of the line, which pen and alignment were returned and where each
logical pen ends up. The stack check covers explicit arguments and
the hidden result pointer for the previous point.

In mode 1, select a larger font into the attribute context. Check
that the direct DrawTextA bounds differ and compare the bounds
from slot 28 with each context using DT_CALCRECT.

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

The built-in targets the system DLL in `results-win98se.txt`. The
game runtime in `results-421.txt` differs only for the alignment
return value without an attribute context. Both update the drawing
context. The game DLL returned the requested alignment in this case
and the system DLL returned GDI_ERROR.
