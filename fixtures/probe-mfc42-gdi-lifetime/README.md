# MFC42 object detachment and palette selection

The Combat Flight Simulator intro attaches a bitmap and a palette
through CGdiObject::Attach (1641). Portable startup on the parent
stops at 2452 from SIMSUI. With the original runtime, a separate
painting sequence also calls 5791 to select and restore a palette.

The first check uses only pre-existing ordinals. It gets a temporary
wrapper for BLACK_PEN through 2860 and calls DeleteObject (2414).
The field clears but the stock pen survives. Another lookup returns
the same wrapper, with its handle restored. On the parent build this
last field stays zero before the helper stops at missing export 2452.

The helper builds a bitmap (kind 7) and a palette (kind 5). For
each it gets a temporary wrapper from CGdiObject::FromHandle (2860)
before attaching a permanent wrapper. Detach (2452) returns the
handle and clears the permanent wrapper. GetObjectType confirms the
object still exists, and FromHandle returns the original temporary
wrapper again. Detach leaves zero last error on success. Repeating
on the empty wrapper returns zero and preserves 4242. The helper
reattaches the object and deletes it with 2414.

For CDC::SelectPalette (5791), each test creates two memory DCs.
The first starts with its stock palette. The second gets a different
palette so that its previous selection can be distinguished from
the first. The helper passes a permanently attached palette with
the background flag clear. If a previous wrapper was returned, it
passes that wrapper back with the background flag set, then repeats
the first selection. GetCurrentObject checks the selected handles.

Modes 0, 1 and 2 use a shared output and attribute DC, separate DCs
and only an output DC respectively. Each changes the output only.
The first and third selections return the same temporary stock
wrapper. Restoring the stock palette returns the permanent wrapper
for the test palette. Mode 3 leaves only an attribute DC. It returns
zero and neither DC selects the test palette. All these selections
leave zero last error. Each method address is resolved before
seeding last error with 4242, and the helper checks stack balance.

Detaching a temporary bitmap wrapper clears its field immediately.
A later lookup returns that same wrapper with the handle restored.
This also holds when a permanent wrapper was installed between the
first lookup and detachment. The temporary mapping becomes visible
again even though Detach was called on the temporary object.

With an empty palette wrapper (obtained by detaching the palette),
selection returns null and leaves the stock palette selected.
Selection also returns null after closing the attached output DC with
DeleteDC. Both calls leave last error zero. These controls use valid
wrapper storage. Passing a null wrapper pointer remains unmeasured.

The bitmap control detaches a temporary wrapper for a selected
bitmap. Selecting the original bitmap back through ordinal 5785
returns the same wrapper with its handle restored. GetCurrentObject
checks the selection.

The palette control detaches a temporary wrapper for a palette
selected in a memory DC. Selecting a different palette returns the
same temporary wrapper with its original handle restored.

In 8-bit mode a visible listener counts WM_PALETTECHANGED messages
from each fresh foreground window through minimization. Request 0
makes no selection. Request 1 passes an empty wrapper and request 2
passes a live one. Request 3 uses a wrapper whose unselected palette
was freed by DeleteObject. That call to SelectPalette returns null
with zero last error. Only the live palette is selected and only that
window causes a notification. With no request the helper logs zero
as a placeholder for last error.

For each color trial a foreground palette requests 236 distinct
entries marked PC_NOCOLLAPSE. The helper does not count how many
entries Windows allocates.
GetSystemPaletteEntries confirms the new test color is absent before
selection. After RealizePalette it appears for a foreground request
and stays absent for the background request. The check requires
both rows, so a display without the needed mode cannot pass it.

The measurements exclude null wrapper pointers, wrong object
types, duplicate permanent attachments and attaching a different
handle to a detached temporary wrapper. Request 3 does not cover
deferred deletion while a palette remains selected.

## Reference runs

Both DLLs below have non-forwarded exports at 2452 and 5791 with
no name in the PE export table. To check, run dumpbin /exports on
each DLL and inspect those two ordinals.

| Version | Ordinal | Name | Forwarder |
|---|---|---|---|
| 4.21.7022 | 2452 | none | none |
| 4.21.7022 | 5791 | none | none |
| 6.00.8447.0 | 2452 | none | none |
| 6.00.8447.0 | 5791 | none | none |

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2022 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-gdi-lifetime).Path
Push-Location $build
rust-dos-lock shared --name gdi-lifetime-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "gdi-lifetime-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name gdi-lifetime-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name gdi-lifetime-check -- python "$src/check.py" $missing $fixed
```
