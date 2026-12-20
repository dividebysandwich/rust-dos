# MFC42 application names on Windows 98 SE

The helper compares six cases with the system's ANSI MFC42.DLL
6.0.8447.0. Each process records its loaded DLL's file version.
Two copies of the helper differ by one string resource (0xE000).
Each runs with a null name and with the same explicit name. The
constructor copies a supplied name into the application at offset
124. AfxWinMain fills in a missing name from the title resource or
the executable stem. By InitApplication the module state at offset
16 points to the same string, through InitInstance and the return
from AfxWinMain. Destruction clears the module's application and
name fields. The helper checks whether the former object's name
field is zero without following that pointer after destruction.

An explicitly empty name stays empty despite a title resource. For
the mixed-case copy MiXeD.Part.exe, GetModuleFileNameA returns the
uppercase path and MFC uses MIXED.PART, dropping only the final
extension.

Use an x86 Visual Studio 2019 developer shell. In PowerShell set
`$root` to the checkout, `$build` to an empty build folder, `$box`
to 86Box, `$image` to the standard Windows 98 SE image and `$work` to
a new private working directory.

```powershell
$src = "$root/fixtures/probe-mfc42-name"
Push-Location $build
rust-dos-lock shared --name name-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name name-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/title.exe=C:\TITLE.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results.txt"
```
