# Owner-drawn buttons in a modeless CDialog

Combat Flight Simulator (WWII Europe Series, English retail CD)
attaches its menu buttons during dialog initialization. The parent
gets WM_DRAWITEM, but without the child callback the buttons stay
blank. In SIMSUI, the owner-drawn button classes use MFC42 ordinal
4396 in slot 44 and their own DrawItem method in slot 48.

The helper creates a modeless dialog and a BS_OWNERDRAW button.
It sends WM_DRAWITEM with the button's HWND, client rectangle and
DC. It checks these cases in order.

- The plain dialog uses ordinal 4407 in slot 44. Without a permanent
  child wrapper, the dialog returns one.
- The helper replaces DWL_DLGPROC with a procedure that checks the ID
  and child, sets DWL_MSGRESULT to 117 and returns TRUE. It runs once
  for an unmapped child, a plain CWnd and a declining child. The
  parent still returns one. An accepting child or DrawItem keeps the
  request out of the replacement procedure.
- After SubclassWindow, a plain CWnd has ordinal 4407 in slot 44.
  The dialog returns one.
- A child override gets its own receiver, control ID, the original
  structure and a null result pointer. Both declining and accepting
  the notification leave the dialog result at one.
- With ordinal 4396 in slot 44, DrawItem gets the same receiver and
  structure exactly once. The helper also checks stack balance and
  dialog destruction.

See Microsoft's [CWnd::OnChildNotify][notify] and
[CButton::DrawItem][draw] for the callback contracts.

[notify]: https://learn.microsoft.com/en-us/cpp/mfc/reference/cwnd-class?view=msvc-170#onchildnotify
[draw]: https://learn.microsoft.com/en-us/cpp/mfc/reference/cbutton-class?view=msvc-170#drawitem

## Windows 98 SE control

Both [reference runtimes](../probe-mfc42-container/README.md)
export 4396 and 4407 by ordinal alone. The helper records the loaded
path. The system version 6.00.8447.0 (observed98.txt) retains the
last error set by the replacement procedure or an accepting child.
The game's 4.21.7022 (observed421.txt) clears it in all cases.
Use the system result for the built-in implementation. Only button
draw requests in this modeless path were measured.

For the second run, use fresh work and output paths and add another
`--put` for the privately installed game runtime at `C:\MFC42.DLL`.

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to the Windows 98 SE
image, $box to the 86Box executable and $work to a fresh work path.

```powershell
$src=(Resolve-Path fixtures/probe-mfc42-owner-button).Path
Push-Location $build
rust-dos-lock shared --name map-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name map-reference -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/observed98.txt"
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

Compare the runs with fixtures/compare.py. Check overlay-C/PRB.TXT
manually against observed98.txt after the module path. The blank
fixture frame alone cannot verify callback arguments or results.
