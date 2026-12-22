# The handler signatures of MFC42's message maps

Each entry of a message map names its handler's signature by a number.
CWnd::OnWndMsg takes the handler's arguments from the message's wParam
and lParam by it. A program built with the class wizard uses the ones for
its messages, such as 3 for WM_SETCURSOR and 29 for WM_HSCROLL.

The helper subclasses a window with a CWnd whose map has one entry for
each signature but 4 and 5, sends each with four pairs of values
and names the part of the message that each argument equals. Arguments
whose 16 bits have the top bit set show whether they are signed. The
handlers return 15Bh.

- Points, the hit test of 3 and 8, and the scroll code and position of 29
  and 30 are signed 16-bit values. The counts, flags and menu positions
  are unsigned.
- CWnd, CDC, CMenu and CGdiObject arguments are wrappers of the handle,
  and null for a null one. The window's own handle gives the permanent
  object.
- 19 (WM_MDIACTIVATE) gets whether lParam is the window itself, then the
  windows of lParam and wParam.
- 44 gets the window of lParam, 45 the window of wParam and lParam, 46
  the four words of wParam and lParam, and 47 wParam and lParam. MFC42
  4.21 differs in 45, WM_COPYDATA's: its window is lParam's. The built-in
  DLL follows 6.00.
- 1 to 11, 33 to 35, 42, 45 and 46 return the handler's value. 32 and 43
  return 1 and the others 0.
- 49 is the last number. 38 to 41, and 50, 51 and 77, end the message
  with 0. Neither a handler nor the window's own procedure gets it.
- Last error is 0 when the handler starts, and after a message that no
  map has too.

Signatures 4 and 5 (colors) are in ../probe-mfc42-routing, and those of
commands and their updates in ../probe-mfc42-commands.

## Running it

Both [reference runtimes](../probe-mfc42-container/README.md) gave the
same lines after the module's path, but for the two of signature 45:
MFC42 6.00.8447.0 of Windows 98 SE
(`results-win98se.txt`) and the 4.21.7022 that the game installs
(`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-signatures).Path
Push-Location $build
rust-dos-lock shared --name mfc-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
$files = @(Get-ChildItem "$build/*.dll" | ForEach-Object { '--put', "$_=C:\$($_.Name)" })
rust-dos-lock shared --name mfc-reference -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work $work --out "$build/results-win98se.txt"
```

For the game's runtime, add `--put` for it at `C:\MFC42.DLL` and use
fresh work and output paths.

## Built-in comparison

Set $drive to a folder that holds only prb.exe and any DLLs built with
it, $exe to the emulator and $runs to a private output folder. The link
time changes the hashes, so pin the rebuilt files in a private copy.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_text(json.dumps({'args': {'installed': {f.name:xxhash.xxh3_128_hexdigest(f.read_bytes()) for f in p.iterdir()}}},indent=2)+'\n')"
rust-dos-lock shared --name mfc-check -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
Get-ChildItem "$runs/$name" -Recurse -Filter prb.txt | Get-Content
```

Every line after the first is the same as in `results-win98se.txt`.
