# MFC42 unsigned integer arrays on Windows 98 SE

The driver calls the unnamed constructor (559), SetSize (6144)
and destructor (812) on its own CUIntArray. It checks the receiver
returned by the constructor and stack balance for each call. The
first virtual method returns the descriptor exported at 1943. Its
base is CObject. Unlike CObArray it has no factory. The helper also
calls IsKindOf on the array, its base and an unrelated class. While
both array types are live, it checks that their tables are distinct
and return descriptors 1943 for CUIntArray and 1870 for CObArray.

On both runtimes the array has five words. Construction installs
the table and zeroes the data pointer, size, capacity and growth
step. SetSize preserves existing unsigned values and clears new
entries, even after shrinking and regrowing within capacity. The
driver stores values above 65535 so a shorter element would lose
data. Growing from 80 to 81 gives capacity 90. After shrinking
from 100 to 3, size 101 gives capacity 104.
Growing from 9200 to 9201 gives capacity 10224. The fixed step
survives a clear with growth argument -1. The checks cover the
nonnegative counts shown in the transcripts, growth arguments of
-1 or nonnegative values and successful allocations. Invalid sizes,
arithmetic overflow and allocation failure remain unverified.

The destructor leaves the four data words intact and replaces the
table with the same one as a destroyed CObArray. Allocation checks
compare addresses only. The next matching allocation reuses the
old buffer after growth, clearing or destruction, with a second
live allocation as a control. The scalar deleting destructor also
releases the array itself with flag 1. Flag 0 retains it. This
comparison covers single objects with those two flags only.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-uint-array).Path
Push-Location $build
rust-dos-lock shared --name uint-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "uint-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name uint-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name uint-check -- python "$src/check.py" $missing $fixed
```
