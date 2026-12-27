# Inherited ON_MESSAGE handlers on a modeless CDialog

Combat Flight Simulator (WWII Europe Series, English retail CD)
uses dialog classes in Flights and FrontUI. Their message maps point
to the CSimsDialog map in SIMSUI through parent getters. The derived
maps have no 0x0469 entry. CSimsDialog has one with signature 10.

## Which map supplies the handler

Microsoft's [Derived Message Maps][maps] describes how MFC checks
the derived map first, then its bases, then the default procedure
for an ordinary window message. The Remarks for
[CWnd::OnWndMsg][dispatch] distinguish this lookup from routing
WM_COMMAND through OnCommand.

The lookup chooses an entry before the signature determines how
to call its handler. Direct and inherited entries use the same
argument and result handling in rust-dos. Only signatures 10, 23
and 34 were exercised as inherited handlers here. The other existing
adapters keep their direct-call behavior.

[maps]: https://learn.microsoft.com/en-us/cpp/mfc/derived-message-maps?view=msvc-170
[dispatch]: https://learn.microsoft.com/en-us/cpp/mfc/reference/cwnd-class#onwndmsg

## Windows 98 SE control

The helper creates its own dialog with three maps above CDialog and
uses the base WindowProc. It sends these messages in order.

- The derived map handles 0x0468 and returns 71.
- Only the parent handles 0x0469. Its handler receives the dialog
  pointer, 12 and 34, and returns 0x12345678.
- Parent and derived maps have 0x046A. Only the derived handler runs
  and returns 91.
- Only the grandparent handles 0x046B and returns 117.
- The parent handles WM_APP+3 with signature 23 as in the
  [focus control](../probe-mfc42-focus-map/README.md). It receives
  the CWnd wrapper for the OK button passed in wParam. The message
  returns zero even though the method returns 71.
- The parent handles WM_NCHITTEST with signature 34. Its CPoint
  receives the signed pairs (-17, 42) and (67, -28) from lParam.
  SendMessage returns HTTRANSPARENT (-1) and HTCAPTION (2).
- No helper map handles WM_GETTEXT. The dialog returns APP and
  length 3.

For a separate complete miss, the helper subclasses its own window
with CWnd. Only its original window procedure handles 0x046C. It
runs once and returns 0x24681357 after checking the window and both
arguments.

The transcript records the callback identities as well as the
results. It comes from the system runtime 6.00.8447.0. Its path and
XXH3-128 match the [runtime table](../probe-mfc42-container/README.md).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to the Windows 98 SE
image, $box to the 86Box executable and $work to a fresh work path.

```powershell
$src=(Resolve-Path fixtures/probe-mfc42-inherited).Path
Push-Location $build
rust-dos-lock shared --name map-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name map-reference -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
```

## Built-in comparison

Set $drive to a folder holding only prb.exe and $runs to a separate
private output folder. Pin any rebuilt helper locally because link
timestamps can change the hash. Run once per $exe with a fresh $name.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_bytes((json.dumps({'args': {'installed': {'prb.exe':xxhash.xxh3_128_hexdigest((p/'prb.exe').read_bytes())}}},indent=2)+'\n').encode())"
rust-dos-lock shared --name map-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Also compare
overlay-C/PRB.TXT line by line with results-win98se.txt, ignoring
only the first line with the loaded module path. The screenshot
alone cannot verify dispatch.
