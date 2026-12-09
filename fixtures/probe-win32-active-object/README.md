# RegisterActiveObject on Windows 98 SE

Command & Conquer: Tiberian Sun calls OLEAUT32's RegisterActiveObject
at its start, twice for one class with ACTIVEOBJECT_WEAK, and
RevokeActiveObject as it ends. This probe asks Windows 98 SE what the
three active-object functions return, which moniker the Running Object
Table keeps the object under, and how many references the table holds.

`active.c` makes an IUnknown of its own that counts its references and
logs the first field of each interface ID it is asked for, then logs
to `C:\ACTIVE\RESULTS.TXT`:

- `uninit`: RegisterActiveObject, GetActiveObject, RevokeActiveObject
  of cookie 1 and GetRunningObjectTable before CoInitialize, with
  `found` and the table's pointer set to a value that is neither null
  nor an object (`get out` is 0 for null, 1 for the object, 2 for
  anything else; `rot out` 0 for null, 1 for the value set).
- `get none`, `revoke none`, `revoke zero`: GetActiveObject of a class
  with no object, and RevokeActiveObject of cookies the table doesn't
  have.
- `strong`: a registration with ACTIVEOBJECT_STRONG, the references
  the object has then, and what it was asked for.
- `item ... found`: what IRunningObjectTable::GetObject finds under
  CreateItemMoniker("!", the CLSID in braces), with no delimiter, with
  the CLSID in lower case, and for another class (1: the object, 0:
  nothing).
- `get`: GetActiveObject, its references, and `after release`.
- `again`: a second, weak registration of the same object and class,
  then RevokeActiveObject of each cookie in turn, with GetActiveObject
  after each.
- `weak`: a weak registration alone, and `flags 2`: one with a flag
  that is neither of the two.

`build.cmd` builds `ACTIVE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`results-win98se.txt`: Windows 98 SE 4.10.2222 A, installed on a disk
image and booted on rust-dos's emulated PC (`machine=svga_s3`,
`cpu=pentium_ii`, 128 MB, `boot -l C`), so that Windows' own OLE32 and
OLEAUT32 answer the calls. `ACTIVE.EXE` was copied into the image's
`C:\PRB` and started from the Run dialog. The results are transcribed
from Notepad. The run in 86Box with `tools/guest_probe.py` stopped at
Windows' new-hardware dialogs, as the image had been installed on
other hardware.

Nothing in the log changes between runs: it holds results, counts and
flags, no handles or addresses.

## Results

- Before CoInitialize, all three return CO_E_NOTINITIALIZED
  (800401F0), and GetActiveObject leaves `found` as it was.
  GetRunningObjectTable returns it too, and writes null for the
  table.
- The table keeps the object under the item moniker "!" and the CLSID
  in braces, and finds it with the CLSID in lower case too.
  GetActiveObject gives the object itself with one reference more, and
  asks it for no interface.
- A class without an object: MK_E_UNAVAILABLE (800401E3), and `found`
  is null. A cookie the table doesn't have, 0 included, and a cookie
  revoked already: E_INVALIDARG (80070057).
- A registration holds one reference to the object, strong or weak,
  and the revoke lets it go. Flags other than the two register as
  strong. A second registration of the same class gives
  MK_S_MONIKERALREADYREGISTERED (000401E7) and a new cookie.
- Windows asks the object for IUnknown and for interfaces of standard
  marshaling (Data1 0, 3, 8, 18h, 19h and 1Bh) as it registers it.
- With the object registered twice, revoking the first cookie releases
  the object, and GetActiveObject no longer finds it, though the second
  cookie is still in the table.
