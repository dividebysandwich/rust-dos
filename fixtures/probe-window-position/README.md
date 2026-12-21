# Silent Thunder window placement

Silent Thunder: A-10 Tank Killer II asks CreateWindowExA for a 648 by
506 window at (65531, -21) on a 640 by 480 desktop. The later
SetWindowPos shows it with SWP_NOMOVE and SWP_NOSIZE. The test uses
the same style, position, dimensions and show flags. It logs the
position and size from WM_NCCREATE, WM_CREATE, WM_WINDOWPOSCHANGING
and WM_WINDOWPOSCHANGED, plus the screen rectangle after each call.

On Windows 98 SE with a Voodoo3 3000 PCI at 640 by 480 in 86Box, the
first two trials, with 65531 and -5, agree through MoveWindow. Creation
and moving use signed low words. A no-move call still delivers those
arguments to WM_WINDOWPOSCHANGING but keeps the position reached by
the previous move. MoveWindow starts from another reset to
(50, 60), independent of the preceding SetWindowPos. The last five
trials use a child of a popup at (40, 50). Its coordinates are relative
to its parent. With a default x, WM_NCCREATE and WM_CREATE receive
(CW_USEDEFAULT, 0), while the rectangle starts at (40, 50).

In the first trial, hiding and showing the window again leaves its
origin at (-5, -21). SetWindowPlacement with unsigned low words as the
normal position also passes (-5, -21) to WM_WINDOWPOSCHANGING.

During creation, CW_USEDEFAULT and a low word of 0x8000 both select
default placement on the x axis of the overlapped windows. For an
explicit x, that y is CW_USEDEFAULT in the creation messages and
-32768 in the rectangle. SetWindowPos instead passes the signed low
word for both axes, including 0 for 0x80000000. The results also show
the system's cascade, adjustments of oversize rectangles and wrapping
of rectangle edges. Those are separate from conversion of the inputs.
This probe does not test MDI children or changing a position in a hook.

In an x86 Visual Studio developer shell, set `$root` to the checkout,
`$build` to an empty build folder, `$image` to the Windows 98 SE
reference disk with the Voodoo3 driver, `$box` to 86Box and `$work`
to a new private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name place-build -- cmd.exe /c "$root/fixtures/probe-window-position/build.cmd"
Pop-Location
rust-dos-lock shared --name place-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/place.exe=C:\PLACE.EXE" --run 'C:\PLACE.EXE' --log 'C:\PLACE.TXT' --done 'done 0 0 0 0' --work $work --out "$build/results.txt"
```
