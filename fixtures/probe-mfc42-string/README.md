# MFC42 ANSI strings and allocation on Windows 98 SE

This probe checks the ABI used by programs which hold a CString as one
pointer and inspect its length inline. It ran on the standard Windows 98
SE machine in 86Box with MFC42.DLL version 6.00.8447.0 beside the probe.

From the repository root in PowerShell, set $image to your installed
Windows 98 SE disk, $box to 86Box, $mfc to that licensed DLL, $build to
an empty build directory and $work to a new private work directory.
Run these commands in a Visual Studio 2019 x86 developer shell.

```powershell
$root = $PWD.Path
$src = "$root/fixtures/probe-mfc42-string"
Push-Location $build
rust-dos-lock shared --name mfc-string-build -- cmd.exe /c "$src/build.cmd" "$root"
Pop-Location
rust-dos-lock shared --name mfc-string -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$src/results-win98se-86box.txt"
```

The helper constructs a CWinApp (561), runs the checks from InitInstance
through AfxWinMain (1576), then destroys the app (815). For constructor
540 and ANSI assignment 860, ret records whether the call returned the
object address. For LoadString 4160, ret is the BOOL result. For rows
observing another live reference, ret is unused. Ordinal 800 destroys a
string. The probe takes a second reference by incrementing the reference
count inline. This tests the destructor and assignment on a shared
buffer without calling a copy constructor.

The three signed words immediately before the text hold the reference
count, length and capacity. The empty constructor shares a locked buffer
(-1, 0, 0). Fresh nonempty strings have one reference and capacities of
64, 128, 256 or 512 through those lengths, then the requested length at
513, 1024 and 1025. Assigning an empty string or loading an absent string
(404 in an absent block, 102 in a present block) preserves a unique
buffer and clears its contents. Resource 101 loads the probe's own text.
The log compares addresses for equality only. nil identifies the shared
empty buffer and same compares to the previous or other live pointer.

Operator new (823) returned a non-null pointer for zero bytes. For 37
bytes the observed pointer was eight-byte aligned and MSVCRT reported
40 bytes. Operator delete (825) accepted null. Both directions of release
across the MFC and MSVCRT allocators completed, followed by another
successful allocation. Alignment and usable size describe this run.

Destroying one of two owners leaves one reference. Assignment detaches
the destination and preserves the original text for the remaining owner.
Clearing a shared string switches the destination to the empty buffer.
