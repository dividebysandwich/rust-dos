# CObArray::SetSize in MFC42 on Windows 98 SE

The driver uses the [array constructor](../probe-mfc42-array/README.md)
to create an array and three distinct elements. It calls ordinal 6141
with the array in ECX, the size first and the growth argument second.
It checks that the callee removed both arguments and that the observed
size matches the requested size before reading any elements.

Each live slot gets a pointer to one of the three elements in turn.
The error count covers any out-of-order or lost pointers in the retained
range and nonzero pointers in newly exposed slots. Shrinking without
releasing the buffer and then growing checks that stale pointers are
not reused. After each call the driver checks the array's table pointer
and all five words of each live element against the initial table and
empty fields.

For growth from 64 to 128 and then clearing, the helper obtains another
live allocation of the same size as the current buffer before resizing.
A subsequent allocation reuses the previous buffer's address. The
helper compares addresses without reading released storage.

The first allocation uses the requested count. Growth beyond capacity
adds the configured step or takes the requested size, whichever gives
the larger buffer. A step of zero selects adaptive growth. The samples
fit one eighth of the old size rounded down, limited to 4 through 1024.
In particular, growing from size 3 and capacity 100 to size 101 gives
capacity 104. An argument of -1 keeps the step. Clearing the array
releases its storage, resets capacity and keeps the selected step.

The results cover ordinary sizes and successful allocations. They do
not establish exception handling or a return value for a void method.

## Reproduction

Use an x86 Visual Studio 2019 developer shell with PowerShell. See
[control containment](../probe-mfc42-container/README.md) for the
versions and hashes. Set $root to the checkout, $build to an empty
private build directory, $image to a Windows 98 SE reference disk,
$box to 86Box, $mfc to MFC42.DLL version 4.21.7022 and $work and
$otherWork to new directories.

```powershell
$src = "$root/fixtures/probe-mfc42-array-size"
Push-Location $build
rust-dos-lock shared --name mfc-array-size-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name cfs-resize-win98se -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE"  --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name cfs-resize-421 -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 90 --work $otherWork --out "$build/results-421.txt"
```
