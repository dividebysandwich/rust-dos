# Choosing a dialog template in registered libraries

On Windows 98 SE this program runs six modal dialogs. Each template
has its source module as its caption. The derived OnInitDialog reads
the caption and posts Cancel. The program logs the chosen caption and
the modal result. Both MFC42 editions return 2 for each of these
six dialogs. A final request checks a missing template.

The DLLs reuse [the extension helper](../probe-mfc42-dynlink/res.c).
The instance SYSB registers DATA as its resource handle. DATA does
not register itself.

| ID | Template owners | Caption |
| --- | --- | --- |
| 101 | Application and ONE | APP |
| 102 | ONE only | ONE |
| 103 | ONE then TWO | TWO |
| 104 | ONE then the system library SYS | ONE |
| 105 | SYS only | SYS |
| 106 | DATA only | DATA |

This is the same order as the earlier AfxFindResourceHandle
measurements. The case here is CDialog::DoModal with numeric
template IDs, not templates supplied directly in memory.

Use an x86 Visual Studio 2019 developer shell with PowerShell. See
[control containment](../probe-mfc42-container/README.md) for runtime
versions and hashes. Set $root to this checkout and $build to a fresh
build folder. Use a Windows 98 SE reference disk ($image), 86Box
($box), a new private work folder ($work) and the original MFC42.DLL
4.21.7022 ($mfc).

```powershell
$src = "$root/fixtures/probe-mfc42-modal"
Push-Location $build
rust-dos-lock shared --name cfs-modal-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    foreach ($dll in 'ONE','TWO','SYS','DATA','SYSB') {
        $files += @('--put',"$build/$dll.dll=C:\$dll.DLL")
    }
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name cfs-modal-$edition -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
}
```

Before each DoModal the driver sets the last error to 4242. It
reads it at OnInitDialog entry (init) and immediately upon return
from DoModal (last). Both readings are zero for these successful
dialogs. The driver compares the window's GWL_HINSTANCE with the
app, resource and registering module handles. For ID 106 only the
resource handle matches. Template 106 uses menu 301. The program and
DATA both contain this menu with different labels. The first menu
item reads "DATA menu" in both runs.

Template 107 belongs to SYSB alone. Its registered resource handle
points to DATA, which lacks 107. A base CDialog receives -1 with
last error zero. This last case uses no OnInitDialog override, so
init retains its sentinel 4294967295 and the window instance fields
are unsampled. The program does not infer a callback count from
those fields.

## Built-in Windows check

Use an empty folder for $drive. Copy prb.exe and the five test DLLs
there. Keep MFC42.DLL out of this folder. Set $exe to rust-dos, $runs
to an existing work folder and $name to a new run name. Run the
following from the checkout. The linker timestamps may differ, so
make a private copy of the plan and pin your own helper builds.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_text(json.dumps({'args': {'installed': {f.name:xxhash.xxh3_128_hexdigest(f.read_bytes()) for f in p.iterdir()}}},indent=2)+'\n')"
rust-dos-lock shared --name modal-check -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
Get-ChildItem "$runs/$name" -Recurse -Filter prb.txt | Get-Content
```

Compare the two run folders with fixtures/compare.py. Check the
seven result lines and menu label against the native output. The
first line identifies the runtime and can differ.
