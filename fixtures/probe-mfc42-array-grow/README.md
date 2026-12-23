# CObArray::SetAtGrow on Windows 98 SE

The driver passes the array in ECX, the index as the first argument
and an object pointer as the second. It checks stack balance and
compares every logical slot against an independent sequence of three
distinct helper-owned objects and nulls. It checks the array's table
pointer and all five words of the three elements after each assignment.

Ordinal 5859 has no name. It stores a pointer at the index, increasing
the size to index plus one if necessary. It retains other pointers
and clears gaps. Replacing an existing entry does not shrink the
array. Assigning null can still extend it. After shrinking to one
element, assignment at index four clears stale pointers in the gap
and reuses the allocated buffer.

The samples cover the growth rules in the
[SetSize probe](../probe-mfc42-array-size/README.md), including a
configured step of seven and automatic growth from 80 to 90 slots.
Shrinking a 100-slot array to size three and assigning at index 100
gives capacity 104, consistent with a step based on logical size.
The first three pointers survive and slots 3 through 99 are null.
The samples cover valid indices and successful allocations only. The method
has no documented return value here.

Use an x86 Visual Studio 2019 developer shell with PowerShell. See
[control containment](../probe-mfc42-container/README.md) for the
versions and hashes. Set $root to the checkout, $build to an empty
private build directory, $image to a Windows 98 SE reference disk,
$box to 86Box, $mfc to MFC42.DLL version 4.21.7022 and $work and
$otherWork to new directories.

```powershell
$src = "$root/fixtures/probe-mfc42-array-grow"
Push-Location $build
rust-dos-lock shared --name mfc-array-grow-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name cfs-setatgrow-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE"  --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name cfs-setatgrow-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $otherWork --out "$build/results-421.txt"
```
