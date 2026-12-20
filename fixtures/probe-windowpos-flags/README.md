# SetWindowPos flags on Windows 98 SE

A parent and child log the flags in WM_WINDOWPOSCHANGING (70) and
WM_WINDOWPOSCHANGED (71) in hexadecimal. The helper sends a frame
change with and without explicit SWP_NOREDRAW and a move. It repeats
the same position for a hidden child and for a visible one. The
notifications from showing and destroying the windows are also in
the log.

Three callbacks edit an initially unchanged request. The first
moves the child five pixels, the second makes it seven pixels taller
and the third clears SWP_NOREDRAW. The probe records the resulting
rectangles and the flags at WM_NCCALCSIZE and WM_WINDOWPOSCHANGED.

A hidden window receives 37 on a frame change and 183f after the
change. The initial notification includes the NOREDRAW bit only
when explicitly requested. For the repeated move the initial flags
are 14 even though the window already has that size and position.
The first differing line on the original implementation is 3f
instead of 37. The same difference affected MFC42 ModifyStyleEx.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to a Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. Compare the output with
`results-win98se.txt`.

```powershell
Push-Location $build
rust-dos-lock shared --name pos-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name pos-ref -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
```
