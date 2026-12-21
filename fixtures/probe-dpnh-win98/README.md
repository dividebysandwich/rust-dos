# DirectPlay 8's NAT helpers on Windows 98 SE

This probe is for #4790, which shows DPNHPAST.DLL and DPNHUPNP.DLL,
DirectPlay 8's two NAT helpers, in the built-in Windows 98 SE's system
directory, because IGI 2: Covert Strike loads `dpnhpast.dll` at start
and refuses to run without it (#3895). It asks the real Windows 98 SE,
before and after the DirectX 9.0c redistributable is installed,
whether it has both files, what they are, and what their functions do.

`dpnhprb.c` writes `C:\DPNH\DPNH.TXT` and ends it with `done`. It logs:

- Windows' version (GetVersionExA, GetVersion), the registry's DirectX
  `Version` and the system directory;
- for each helper and D3DIM700.DLL (a check of the DirectX the registry
  gives): GetFileAttributesA of the file in the system directory, its
  size, and its version resource (GetFileVersionInfoSizeA,
  GetFileVersionInfoA, VerQueryValueA): the fixed part, the
  translation and five strings;
- a snapshot of the registry: the HKCR\CLSID keys whose
  InProcServer32 names a helper, and the keys under
  HKLM\Software\Microsoft\DirectPlay8 and DirectPlayNATHelp;
- for each helper: LoadLibraryA by name, the ImageBase its PE header
  asks for and whether it was loaded there, its export table,
  GetProcAddress by name for DirectPlayNATHelpCreate, DllCanUnloadNow,
  DllGetClassObject, DllRegisterServer and DllUnregisterServer and by
  ordinals 1 to 6 (each matched to a name by its address),
  DllCanUnloadNow, DirectPlayNATHelpCreate with GUID_NULL,
  DllGetClassObject with GUID_NULL and with the helper's own CLSID
  from the registry (IID_IClassFactory) and with GUID_NULL and
  IID_IUnknown, then DllRegisterServer, DllUnregisterServer and
  DllRegisterServer again, each with the registry keys it added or
  removed, so the machine ends as it began, then DllCanUnloadNow,
  FreeLibrary, and GetModuleHandleA after it.

Before each call that sets the last error, the probe sets it to 1234h
(4660), which the log shows where a call left it. `build.cmd` builds
`DPNHPRB.EXE` with Visual Studio 2019's x86 compiler (14.29), without
the C runtime, importing only from KERNEL32, ADVAPI32 and VERSION, and
`subsys.py` sets its subsystem version to 4.0. It also builds
`DXINST.EXE` from `dxinst.c`, which installed DirectX 9.0c for the
second run (below).

## The runs

Windows 98 SE (4.10.2222 A) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build
9001), with nothing changed by `--set`, twice:

- as installed, with DirectX 6.1a (registry 4.06.03.0518):
  `results-win98se-86box.txt`;
- with the DirectX 9.0c redistributable of October 2006 installed
  (registry 4.09.00.0904): `results-win98se-dx9c-86box.txt`.

Both logs have CRLF turned into LF. The command, with the image of
each system:

```
rust-dos-lock shared --name guest-probe-dpnh -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put DPNHPRB.EXE='C:\DPNH\DPNHPRB.EXE' --run 'C:\DPNH\DPNHPRB.EXE' \
    --log 'C:\DPNH\DPNH.TXT' --done done \
    --out fixtures/probe-dpnh-win98/results-win98se-dx9c-86box.txt
```

The first image is a Windows 98 SE installation that first booted in
86Box with the CD's `WIN98` folder copied to its disk and Windows'
setup source path pointed there, so that Windows found the standard
machine's drivers there; the restart and the monitor's wizard it asked
for were answered by hand, and it was shut down cleanly, before the
runs. Probe runs need no input.

The second image is the first with DirectX 9.0c installed by
`DXINST.EXE`, which `guest_probe.py` started in the same way: it runs
the package with `/Q /T:` and its `DXSETUP.EXE /silent` (exit code 1,
"Installation succeeded need restart" in `DirectX.log`), restarts
Windows, waits until DXDLLREG.EXE has registered the setup's DLLs,
`dpnhpast.dll` and `dpnhupnp.dll` among them, and shuts Windows down.

The package is `directx_oct2006_redist.exe`, 58,260,800 bytes, SHA-256
`daa0c3e48b44356a58ec7639d0b646e0f9fc476ad680d0a92ccd771b5be76891`.
The files its setup put in the system directory are byte for byte those
in its `DirectX.cab`. SHA-256:

| File | Bytes | SHA-256 |
|---|---|---|
| dpnhpast.dll | 45056 | `862751dd9a31bdaea59bac1b200f72b5d6c80964ff9c57211ad2fb38a90653a0` |
| dpnhupnp.dll | 73728 | `2f0a5d4e64dba93cbe70a4651129832dcd4a0b015489e49af7f5a9bcfff7c0a9` |
| d3dim700.dll | 892416 | `6651cb81c461e60dd323129d8c239e140f2589ecef2a09fb319de61f491e70da` |

No value in the logs changes between runs: they hold no handles or
addresses, only whether a pointer is NULL.

## Results

Without DirectX 9.0c, neither helper is there: GetFileAttributesA
fails with ERROR_FILE_NOT_FOUND (2), GetFileVersionInfoSizeA returns 0
with 2, and LoadLibraryA returns NULL with ERROR_DLL_NOT_FOUND (1157).
D3DIM700.DLL isn't there either, and the registry has none of the keys
below.

With DirectX 9.0c, both are in `C:\WINDOWS\SYSTEM` (attributes 20h,
FILE_ATTRIBUTE_ARCHIVE), and LoadLibraryA loads them:

- **Version.** Both are 4.9.0.901 (`4.09.00.0901`), file and product,
  flags mask 0030003Fh, flags 0, OS 00010001h (VOS_DOS_WINDOWS16,
  though they are 32-bit DLLs), VFT_DLL, no date; translation 040904E4.
  Their FileDescription strings are "Microsoft DirectPlay NAT Helper
  PAST" and "... UPnP". D3DIM700.DLL is 4.9.0.902, OS 00010004h, while
  the registry gives 4.09.00.0904.
- **Exports.** Each exports five functions by name, ordinal base 1:
  DirectPlayNATHelpCreate (1), DllRegisterServer (2), DllCanUnloadNow
  (3), DllGetClassObject (4) and DllUnregisterServer (5).
  GetProcAddress finds each by name and by its ordinal; ordinal 6
  gives NULL with ERROR_PROC_NOT_FOUND (127).
- **Image base.** Both ask for 00400000h and aren't loaded there, as
  the program is.
- **COM functions.** DllCanUnloadNow returns S_OK, before and after
  the registration calls. DirectPlayNATHelpCreate with GUID_NULL as the
  interface returns E_NOINTERFACE (80004002h) and sets the object to
  NULL. DllGetClassObject with GUID_NULL returns
  CLASS_E_CLASSNOTAVAILABLE (80040111h), with IID_IClassFactory and
  with IID_IUnknown, and sets the object to NULL; with the helper's
  own CLSID it returns S_OK and an object.
- **Registration.** DllRegisterServer and DllUnregisterServer return
  S_OK. With the helper registered already (by the setup), the first
  DllRegisterServer changes nothing. DllUnregisterServer deletes the
  helper's CLSID key (`{963AB779-16A1-477C-A36D-CB5E711938F7}` for
  PAST, `{B9C2E9C4-68C1-4D42-A7A1-E76A26982AD6}` for UPnP: a name,
  InProcServer32 with the bare file name and ThreadingModel "Both",
  ProgID and VersionIndependentProgID) and the values and subkeys of
  its key under HKLM\Software\Microsoft\DirectPlayNATHelp, leaving
  that key empty. DllRegisterServer writes them all back.
- FreeLibrary returns TRUE, and GetModuleHandleA then gives NULL.
