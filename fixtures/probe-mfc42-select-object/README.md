# MFC42 selection by handle

The helper calls ordinal 5785 with a memory HDC and an HGDIOBJ
using two stack arguments. It checks stack balance and records
GetLastError after seeding it with 4242. The helper resolves the
ordinal before setting the error. Both Windows 98 SE runtimes
return a wrapper for the previous bitmap or pen and leave zero last
error on each successful call in this sequence.

For a monochrome bitmap (kind 7) and a pen (kind 1), selecting the
new object returns the original object's temporary wrapper. The
helper compares it with CGdiObject::FromHandle (2860) and checks
the active handle with GetCurrentObject. It then binds the new
object with Attach (1641). Restoring the original selection returns
that permanent wrapper. Selecting the new object again returns the
same original wrapper. The helper restores the original with GDI,
deletes the DC, then deletes the test object through 2414.

For two different simple clip regions, then an empty one and the first
again, GetClipRgn and EqualRgn confirm each selection. Both runtimes
return the same nonnull value for the simple regions and a different
nonnull value for the empty region. These identities track the GDI
complexity codes (2 and 1). The values differ from both the raw codes
and the selected regions' wrappers. The helper only compares these
results for equality. It never uses them to call a method. Last error
is zero in all four cases. Failed selections are outside this check.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-select-object).Path
Push-Location $build
rust-dos-lock shared --name select-object-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "select-object-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name select-object-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name select-object-check -- python "$src/check.py" $missing $fixed
```
