# MFC42 CString character search

The helper constructs a CString with ordinal 537 or 540 and calls
Find(char) through 2763. It checks the stack balance, data pointer
and bytes through the terminator. It resolves the export before
setting last error to 4242. Each case ends with destruction (800).

With MSVCRT's single-byte mode, a hit returns the first matching
byte offset and a miss returns -1. Matching is case sensitive. A
signed char containing 0xe9 matches the corresponding byte. NUL
matches the terminator of a nonempty string. Last error stays 4242.

With code page 932, bytes 81 5C form one double-byte character.
Searching 81 5C 62 5C for 5C now gives 3 rather than the single-byte
result of 1. Neither byte in the pair matches separately. The offset
of the following b is 2 and the terminator is at 4. With 78 81 00,
the last lead byte has no trail byte. Both runtimes return -1
when looking for either 81 or NUL in that string.

## Empty strings

The two versions disagree on Find(NUL) for an empty string. Combat
Flight Simulator's 4.21.7022 returns zero and Windows 98 SE's
6.00.8447.0 returns -1. This holds for the default constructor, an
empty literal and an empty buffer after GetBuffer(8) (2915) and
ReleaseBuffer(0) (5572). Both runtimes use shared storage of length
and capacity zero for the first two representations.

The check expects the 6.00 search result. It separately checks the
existing built-in buffer allocation. A request for eight bytes gets
capacity 64 as in 6.00, where 4.21 allocates eight. This capacity
is recorded before the search. No allocation rule changes here.

## Reference runs

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-find-char).Path
Push-Location $build
rust-dos-lock shared --name find-char-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "find-char-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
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
rust-dos-lock shared --name find-char-run -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Compare the two runs with fixtures/compare.py. Set $missing and $fixed
to the run folders. Verify the exit codes (3 for the missing export,
zero on success) and all lines except the runtime paths.

```powershell
rust-dos-lock shared --name find-char-check -- python "$src/check.py" $missing $fixed
```
