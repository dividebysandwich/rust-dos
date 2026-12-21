# MFC42 intro drawing state

The helper recreates the drawing operations that SIMSUI uses during
Combat Flight Simulator startup. Use the same probe with both Windows
98 SE runtime versions below. The helper owns every DC and test brush.
It checks stack balance and sets last error to 4242 after resolving each
method. The main executable and Windows DLLs stay outside this fixture.

* 4317 orders each pair of signed rectangle coordinates independently.
  It leaves ordered or equal pairs unchanged and preserves last error.
* 5736 and 5678 are also slots 9 and 10 of a CDC. Both preserve last
  error. Mode 0 has one memory DC for output and attributes. Saves
  return levels 1 and 2. Mode 1 gives the CDC a separate attribute
  DC. Both DCs save and restore state, and saves report -1. In both
  modes the tested successful restores return 1.
* Mode 2 has only an output DC. Saves report -1, but restoring -1
  returns 3, 2 and 1 as the states come off the stack. Restoring -2
  at depth 3 returns 2. The direct GDI control at depth 3 returns 3
  for -1 and then 1 for the absolute request 1.
* 283 constructs a solid brush from a COLORREF. It returns the object,
  sets last error to zero and associates the brush handle with the
  object in the permanent map. The class accessor returns descriptor
  1794, size 8, schema 65535, without a factory. Its base accessor
  returns CGdiObject. The helper selects the brush and verifies that
  restoring the DC brings back the old brush before deletion.
* Font selection and text and background colors use existing virtual
  slots 12, 14 and 13 as controls. The helper compares changed text
  colors and restored colors and background modes on both DCs.

The last checks distinguish related cases on ordinary memory DCs.

* Brush deletion through slot 1 returns the object and clears last
  error. Both flags remove the brush. With flag 0 the handle clears
  and the final table matches that of a destroyed CDC. An allocation
  of the same size immediately reuses the address only for flag 1.
* The attribute DC starts with one saved state. With both DCs attached,
  a relative save and restore round trip leaves that extra state in
  place. With only the attribute DC, saving returns its new level 2.
  Restoring returns zero without popping the attribute stack.
* Starting at depth 2 with distinct saved text colors, direct GDI
  restores the first color for 0 and -3 and returns 1. The next save
  returns 1. Levels 3 and -4 return zero without changing the color or
  stack. Last error remains 4242 in all four cases.

The checks do not cover printer contexts or invalid handles.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-intro-draw).Path
Push-Location $build
rust-dos-lock shared --name intro-draw-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "intro-draw-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
}
```

## Built-in replay

Set $drive to a folder containing just prb.exe, $runs to a private
output folder, $exe to the emulator and $name to a new run name.
Pin the local helper build because the linker adds timestamps.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_bytes((json.dumps({'args': {'installed': {'prb.exe':xxhash.xxh3_128_hexdigest((p/'prb.exe').read_bytes())}}},indent=2)+'\n').encode())"
rust-dos-lock shared --name intro-draw-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name intro-draw-check -- python "$src/check.py" $missing $fixed
```

## Shared GDI regression

Use the US CD of Caesars Palace 2000, an empty folder for C: and the
CUE sheet for D:. Keep all tracks beside the sheet. The launcher
uses GDI32.SaveDC and GDI32.RestoreDC at level one. Check both calls
in emulator.log and compare the two launcher runs with fixtures/compare.py.
The helper above distinguishes nested levels.

```powershell
rust-dos-lock shared --name launcher -- python fixtures/run.py "$src/launcher.plan.json" --setup launcher --arg "installed=$empty" --arg "disc=$cue" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```
