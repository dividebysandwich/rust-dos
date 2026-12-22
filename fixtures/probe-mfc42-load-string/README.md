# Which module CString::LoadString takes a string from

Combat Flight Simulator keeps the names of its weather and times of day
in SIMSUI.DLL, an MFC extension library, in a block of 16 strings of
which the program's own resources hold others.

The helper is an application with three extension libraries. ONE and TWO
register as ordinary libraries, SYS as a system library. The names say
which module holds which string:

| ID | Modules | Loaded from |
| --- | --- | --- |
| 1600 | APP, ONE | APP |
| 1601 | ONE, SYS | ONE |
| 1616 | ONE | ONE |
| 1632 | ONE, TWO | TWO |
| 1648 | ONE, SYS | ONE |
| 1664 | SYS | SYS |
| 1680 | none | empty |
| 1696 | TWO | TWO |
| 1697 | ONE | ONE |

1600 and 1601 are in one block, and so are 1696 and 1697. So each
string is searched for on its own: a module that has the block and lacks
the string is passed over. CString::LoadString (4160) clears last error,
also when it finds nothing. The constructor that takes an ID in place of
a pointer (537) finds the same strings.

## Running it

Both [reference runtimes](../probe-mfc42-container/README.md) gave the
same lines after the module's path: MFC42 6.00.8447.0 of Windows 98 SE
(`results-win98se.txt`) and the 4.21.7022 that the game installs
(`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-load-string).Path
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
