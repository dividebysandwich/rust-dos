# DirectXFile on Windows 98 SE

The probe registers synthetic binary templates, creates enumerators
for authored text and binary files, and queries the resulting data and
reference objects. The inputs separate variable-length arrays, packed
WORD and DWORD fields, and strings. They exercise the read-side format
described in Microsoft's *X File Format Reference*: *Header*, *Token
Records*, *Templates*, *Data*, and *Use of Commas and Semicolons*.

Run `build.cmd` in a scratch directory from an x86 Visual Studio
developer command prompt. The command builds the probe and generates
its input files there. Put `XPROBE.EXE` and the generated `.X` files in
`C:\XPROBE`. The probe starts from `WIN.INI` and closes
`C:\XPROBE\RESULTS.TXT` before exiting.

`results-win98se-86box.txt` was recorded on Windows 98 SE in 86Box 6.0,
using the standard AX6BC, Pentium II and S3 ViRGE configuration in
[guest-probes.md](../../docs/guest-probes.md). For example, from the
directory with the generated files, with `REPO` set to the checkout:

```sh
puts=()
for f in XPROBE.EXE *.X; do puts+=(--put "$f=C:\\XPROBE\\$f"); done
rust-dos-lock shared --name guest-probe-d3dxof -- \
    python "$REPO/tools/guest_probe.py" --kind windows --image w98se.img \
    "${puts[@]}" --run 'C:\XPROBE\XPROBE.EXE' \
    --log 'C:\XPROBE\RESULTS.TXT' --done done
```

Both encodings give the same packed 12-byte block for a DWORD and two
FLOAT values. In the text case with an array, a named lookup points
into the whole object's block, accepts `COUNT` for `count`, and leaves
both outputs alone when the name is missing. The two WORD fields and
the DWORD in the separate header object occupy bytes 0, 2 and 4. A
string member contains a pointer to NUL-terminated text.

Six files take shapes that exporters of the late 1990s wrote. A name
may hold a hyphen after its first character: `frm-Leaf` is read as one
name, both for an object and in a reference to it. A template with a
member whose type no template defines makes the first
`GetNextDataObject` return `DXFILEERR_PARSEERROR` (`0x88760362`),
whether it declares a registered template again, in text or in binary,
or a new one, used or not. So does a stray value between two elements
of an array.

`GetNextObject` exposes an `IDirectXFileObject` pointer. Querying the
embedded child for `IDirectXFileData` gives a different interface
pointer. A named reference has neither a name of its own nor the data
interface. Calling `Resolve` through its data reference interface
returns the same data pointer obtained for the named top-level object.
Returned data and its payload stay usable after the enumerator and
factory are released, and returned child data survives release of its
parent.

The factory is exported at ordinal 1. Looking up the first object by
its exact name advances the enumerator to the second object. Lookup
by GUID still finds the first object and preserves its data interface
pointer. A missing or differently cased object name returns
`0x88760357` and leaves the enumerator exhausted. This differs from
named members within an object, whose lookup ignores case.

The same parser is reached by the source options in Microsoft's
*DXFILE Constants*. A text object read from memory and a binary
object read from a PE resource give their respective 12-byte
payloads. A short header in memory gives `0x8876035D`, and a missing
resource gives `0x8876035A`. Neither failure returns an enumerator.
