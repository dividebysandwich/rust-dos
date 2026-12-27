# Ending MFC42 modal dialogs

The helper constructs seven dialogs. It calls ordinal 2645 from
OnInitDialog and from a posted Cancel command. Cases five and six
use MFC42's own OnCancel and OnOK from the same command override.
It checks stack balance, the handle lifetime, the last error after
seeding 4242, the queued messages and the signed result of DoModal.
The ordinal has no name and takes the object in ECX and one argument
on the stack.

On Windows 98 SE with both the system MFC42 and 4.21.7022:

- The flags at byte 40 and result at byte 48 start at zero. During
  initialization the flags are 0x10 and the result is -1. By the
  posted command the flags are 0x18.
- Ending the dialog clears bit 0x10 and stores the result. The
  window is still attached and live. The last error is zero.
- In the first six cases, two WM_NULL messages lead the queue for
  that window. The helper counts and removes just those messages
  before returning from the callback. It cannot distinguish their
  senders. A result of zero still ends the dialog.
- The last callback skips all queue checks (the initial null=0 is
  a placeholder). The saved window handle is live and attached after
  EndDialog in the callback. IsWindow returns false for that handle
  after DoModal returns.
- DoModal returns the supplied result, or 2 for Cancel and 1 for
  OK. The handle is detached, the flags are zero and the result
  field retains the value.

The samples cover normal modal completion. They do not measure
an unattached object, repeated calls or modeless dialogs.

## Windows 98 SE

Use PowerShell with the x86 Visual Studio 2019 tools, Python and
86Box. See [control containment](../probe-mfc42-container/README.md)
for versions and hashes. Set $root to this checkout, $build to a
fresh build directory, $image to a reference disk, $box to 86Box,
$work to a new private folder and $mfc to MFC42.DLL 4.21.7022.

```powershell
$src = "$root/fixtures/probe-mfc42-end-dialog"
Push-Location $build
rust-dos-lock shared --name cfs-end-helper -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name cfs-enddialog-$edition -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
}
```

## Built-in Windows check

Use an empty folder for $drive. Copy only prb.exe there. Set $exe
to rust-dos, $runs to an existing work folder and $name to a new
run name. Run from the checkout. The linker timestamps may differ,
so pin the local build in a private copy of the plan.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_text(json.dumps({'args': {'installed': {'prb.exe':xxhash.xxh3_128_hexdigest((p/'prb.exe').read_bytes())}}},indent=2)+'\n')"
rust-dos-lock shared --name end-check -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
Get-ChildItem "$runs/$name" -Recurse -Filter prb.txt | Get-Content
```

Compare the two run folders with fixtures/compare.py. Compare the
probe's output after its first line (the runtime path) with the
native output. Without ordinal 2645 the helper exits with code 3.
