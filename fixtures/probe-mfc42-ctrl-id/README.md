# MFC42 control IDs on ordinary windows

The probe calls CWnd::GetDlgCtrlID (3089) and USER32.GetDlgCtrlID
on the same live windows. For both calls it seeds last error with 4242.
It checks each wrapper's handle before and after the calls, and checks
stack balance on the MFC calls.

FromHandle (2864) supplies temporary wrappers for a top-level static
window and a child button with ID 108. The helper also constructs its
own CWnd (567) and attaches it to the button (1651). On that wrapper
it repeats the check after changing GWL_ID to 0x12345, -1 and zero.
It then detaches (2463), destroys the wrapper (692) and closes the
parent window.

Both runtimes return zero for the parent and 108 for the button
through either wrapper. Changes to the ID show up immediately with
all 32 bits intact. Both calls preserve last error in every case.
These checks cover ordinary HWND controls, without OLE control sites.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-ctrl-id).Path
Push-Location $build
rust-dos-lock shared --name ctrl-id-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "ctrl-id-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name ctrl-id-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name ctrl-id-check -- python "$src/check.py" $missing $fixed
```
