# Class descriptors and player labels on Windows 98 SE

Check CWnd slot zero against ordinal 3742. Check names, sizes,
schemas, factories and base classes for the exported descriptors.
Use IsKindOf on a detached window, create a second window object
through its factory and dispose of it.

For each live wrapper follow slot zero through its parent accessors,
checking IsKindOf at each step. An ID is the matching class export
in the tested ordinal range or zero for a private descriptor. Check
the paint DC descriptor directly and create an empty CObList with
the class factory. Check the created menu and GDI wrappers for a
matching descriptor and a null handle.

Compare the table words left in the local list buffers by the two
destructors. Check the bytes of a string joined across embedded
zeros, appending a null text pointer and a negative repeat count.

The object list uses two detached windows and checks its count,
head, tail, links, payloads, removal and reuse.
The text cases create repeated characters and combine strings in
both orders, checking the result address, stored length, text and
trailing NUL. The append cases include a self-append and an empty
suffix.

The format checks cover caller cleanup, detaching from a shared
string, reuse, padding, a literal percent and a zero character.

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

The system version in `results-win98se.txt` includes private subclasses
for borrowed DCs, menus and GDI objects. The game version in
`results-421.txt` starts at the corresponding public classes.
Their remaining observations agree. The built-in targets the system
version.
