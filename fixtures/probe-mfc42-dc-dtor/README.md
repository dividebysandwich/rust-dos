# MFC42 device context destruction

The helper constructs a CDC (323) in its own storage and calls its
ordinary destructor (640). In cases 1 to 3, it attaches a compatible
memory DC (1640) and checks that FromHandle (2859) returns the object.
Each case seeds last error with 4242 before destruction. The helper
checks the stack balance of each member call.

- Case 0 has no handle. Last error stays at 4242.
- Case 1 selects a helper bitmap. Last error becomes zero, the memory
  DC is gone and the bitmap can be selected into another memory DC.
- Case 2 detaches first (2450). Last error stays at 4242 and the
  memory DC stays live. The helper deletes it.
- Case 3 leaves the original bitmap selected. Last error becomes zero
  and the memory DC is gone.
- Case 4 attaches the screen DC from GetDC(NULL). Last error becomes
  zero and the screen DC stays live. The helper calls ReleaseDC.

For the surviving handles in cases 2 and 4, FromHandle returns a
non-null pointer distinct from the original wrapper. The helper
does not call FromHandle with a deleted memory DC.

The output and attribute handles end at zero. The printing flag was
zero after destruction. This does not test resetting a nonzero flag.
The table address changes to the same value seen after destroying a
CUIntArray. The helper compares addresses without calling through a
destroyed object. It checks memory DC lifetime with GetObjectType.
These checks cover ordinary destruction through 640. The existing
scalar deleting destructor still detaches and deletes an attached
handle, then frees storage if requested. This probe does not test
that virtual method or printer DCs.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-dc-dtor).Path
Push-Location $build
rust-dos-lock shared --name dc-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "dc-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name dc-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name dc-check -- python "$src/check.py" $missing $fixed
```
