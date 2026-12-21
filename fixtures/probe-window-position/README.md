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
(50, 60), independent of the preceding SetWindowPos. Five trials
use a child of a popup at (40, 50). Its coordinates are relative
to its parent. With a default x, WM_NCCREATE and WM_CREATE receive
(CW_USEDEFAULT, 0), while the rectangle starts at (40, 50).

In the first trial, hiding and showing the window again leaves its
origin at (-5, -21). After another reset to (50, 60), SetWindowPlacement
with unsigned low words as the normal position passes (-5, -21) to
WM_WINDOWPOSCHANGING and moves the window there.

During creation the current thread's HCBT_CREATEWND observer sees
the default sentinel for a default x, including a low word of 0x8000,
and still sees the given y. WM_NCCREATE and WM_CREATE then see the
cascade position for an overlapped window with explicit width. With
default width, they retain the x sentinel and see the cascade y. A
popup or child with default x gets (CW_USEDEFAULT, 0). For explicit x
and default y, the messages give CW_USEDEFAULT for y and the window
starts at -32768. The last trials let the hook
edit the position. Replacing (75, 47) with a default x takes the next
cascade slot. Replacing a default x with (75, 47) takes none. Writing
(65531, 65515) gives (-5, -21) in both creation messages and the live
rectangle. The same edit in WM_WINDOWPOSCHANGING gives (-5, -21) in
WM_WINDOWPOSCHANGED and in the rectangle.

The size trials repeat each requested size at five cascade positions.
With a 600 by 410 window the requested (66, 66) becomes (40, 66)
on screen and (88, 88) becomes (40, 70). Either axis that is too
large starts at zero independently. A 648 by 506 window starts at
(0, 0), while the same width with a height of 180 keeps the cascade y.
The independent default-size case with (75, 47) and CW_USEDEFAULT
width gives 427 by 296. This records the native size for comparison.
The built-in default-size calculation differs and this change leaves
it alone.

SetWindowPos and MoveWindow use signed low words even when placing
an MDI child, with 0 for 0x80000000. The edge trials compare framed
windows, popups and children with and without a border. GetWindowRect
wraps the individual screen edges as signed words, including when a
parent offset moves a child past 32767. WM_WINDOWPOSCHANGED still
reports positive dimensions and GetClientRect returns the client size.
Moving an existing 200 by 100 popup to (32767, 32767) gives right
-32569 and bottom -32669 with a 200 by 100 client. Creating the popup
there gives a zero by zero client instead (see below).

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

## The rectangle at creation

Run the following separately in another empty build folder and private
work directory, with the same reference machine:

```powershell
Push-Location $build
rust-dos-lock shared --name calc-build -- cmd.exe /c "$root/fixtures/probe-window-position/build-calc.cmd"
Pop-Location
rust-dos-lock shared --name calc-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/calc.exe=C:\CALC.EXE" --run 'C:\CALC.EXE' --log 'C:\CALC.TXT' --done 'done 0 0 0 0' --work $work --out "$build/results.txt"
```

In `calc-98se.txt`, request gives x, y, width and height. The first
five windows are popups (the fifth with a border), followed by an
overlapped window. The last five are children of a popup at (40, 50).
The fourth child has a border. Each keeps its parent throughout.

Input, during, output, window and client show left, top, right and
bottom. On Windows 98 SE the input rectangle of WM_NCCALCSIZE with
wParam zero matches GetWindowRect during that callback. All four edges
are signed words in screen coordinates. DefWindowProc clamps each
inverted dimension to zero independently.

For each child, origin shows the client origin in screen coordinates
(ClientToScreen) and in its parent (MapWindowPoints). Back maps the
screen point back into the child. At (32767, 32767) the screen origin
is (-32729, -32719) but the parent still sees (32767, 32767).

Offset compares ClientToScreen and MapWindowPoints to the screen for
(12, 14). Local gives the round trip through ScreenToClient and a
mapping of (12, 14) to the parent or screen. From maps (-100, -200)
through ScreenToClient and MapWindowPoints. The first two APIs use a
signed 16-bit screen origin with full point arithmetic. MapWindowPoints
narrows each result to a signed word. Pair maps both test points at
once to the parent or screen. Delta gives the signed low and high
words of the return value. Same maps (32779, -32780) within the same
window and within the screen. Both results wrap even with no offset.
