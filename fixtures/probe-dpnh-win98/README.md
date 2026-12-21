# DirectPlay 8's NAT helpers on Windows 98 SE

This probe is for #4790, which shows DPNHPAST.DLL and DPNHUPNP.DLL,
DirectPlay 8's two NAT helpers, in the built-in Windows 98 SE's system
directory, because IGI 2: Covert Strike loads `dpnhpast.dll` at start
and refuses to run without it (#3895). It asks the real Windows 98 SE,
with its own DirectX 6.1a and with DirectX 8.0a, 8.1 and 9.0c
installed, whether it has both files, what they are, and what their
functions and their object do.

`dpnhprb.c` writes `C:\DPNH\DPNH.TXT` and ends it with `done`. It logs:

- Windows' version (GetVersionExA, GetVersion), the registry's DirectX
  `Version` and the system directory;
- for each helper and D3DIM700.DLL (a check of the DirectX the registry
  gives): GetFileAttributesA of the file in the system directory, its
  size, and its version resource (GetFileVersionInfoSizeA,
  GetFileVersionInfoA, VerQueryValueA): the fixed part, the
  translation and five strings;
- a snapshot of the registry, a line for each key and for each value
  with its data in full, and a line for any enumeration that ends with
  an error: the helpers' CLSID keys, their ProgIDs
  (`DirectPlayNATHelperPAST`, `DirectPlayNATHelperUPnP` and each with
  `.1`), HKLM\Software\Microsoft\DirectPlayNATHelp and DirectPlay8,
  and any other HKCR\CLSID key whose InProcServer32 names a helper;
- for each helper: LoadLibraryA by name, the ImageBase its PE header
  asks for and whether it was loaded there, its export table, and
  GetProcAddress by name for its five functions and by ordinals 1 to 6
  (each matched to a name by its address);
- then three times, with the helper registered as the setup left it,
  after DllUnregisterServer twice, and after DllRegisterServer twice:
  DllCanUnloadNow; DirectPlayNATHelpCreate with six IIDs (GUID_NULL,
  the two GUIDs stored before the CLSID in the real DLLs' data,
  {154940B6-2278-4A2F-9101-9BA9F431F603} and {154940B7-...},
  IID_IUnknown, IID_IClassFactory and a made-up GUID); DllGetClassObject
  with four CLSIDs (GUID_NULL, the helper's own, the other helper's and
  a made-up one) and the six IIDs; and the own class factory's
  CreateInstance with the six IIDs and LockServer. Each object the
  probe gets it releases, logging Release's count. The registration
  calls log the registry lines they add and remove;
- in child processes, so a fault ends only the child, with its
  exception code as the exit code: the seven calls with a NULL GUID or
  out pointer, and the object DirectPlayNATHelpCreate gives, with each
  of IDirectPlayNATHelp's methods in the order of the DirectX 8.1 SDK's
  `dpnathlp.h`: QueryInterface with the six IIDs, AddRef and Release,
  GetCaps before Initialize, Initialize twice, GetCaps with flags 0 and
  with DPNHGETCAPS_UPDATESERVERSTATUS (1), RegisterPorts for
  0.0.0.0:2302, GetRegisteredAddresses, ExtendRegisteredPortsLease and
  DeregisterPorts with the handle it gave, QueryAddress for
  10.0.0.1:2302, SetAlertEvent with NULL, Close twice and Release;
- FreeLibrary, and GetModuleHandleA after it.

Every call is made through a wrapper that logs how many bytes of its
arguments the function left on the stack: 0 for every call in every
run, as the stdcall functions the SDK declares pop their arguments.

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
9001), with nothing changed by `--set` and no network card, four
times:

- as installed, with DirectX 6.1a (registry 4.06.03.0518):
  `results-win98se-86box.txt`;
- with DirectX 8.0a installed (registry 4.08.00.0400):
  `results-win98se-dx80a-86box.txt`;
- with DirectX 8.1 installed (registry 4.08.01.0901):
  `results-win98se-dx81-86box.txt`;
- with the DirectX 9.0c redistributable of October 2006 installed
  (registry 4.09.00.0904): `results-win98se-dx9c-86box.txt`.

The logs have CRLF turned into LF. The command, with the image of each
system:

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

The other three are the first with a DirectX installed by
`DXINST.EXE`, which `guest_probe.py` started in the same way: it runs
the package's `DXSETUP.EXE /silent` (exit code 1, "Installation
succeeded need restart" in `DirectX.log`), restarts Windows, waits
until DXDLLREG.EXE has registered the setup's DLLs, and shuts Windows
down. The 9.0c package is a self-extracting file, which DXINST unpacks
with `/Q /T:` first; the setup files of 8.0a and 8.1 were put in the
image unpacked.

- 9.0c: `directx_oct2006_redist.exe`, 58,260,800 bytes, SHA-256
  `daa0c3e48b44356a58ec7639d0b646e0f9fc476ad680d0a92ccd771b5be76891`.
- 8.0a: `DirectX_8.0a.zip`, SHA-256
  `c75090269c13974e2dbc483409ee60166a858792c7e9e996808698f9c58fbee4`,
  whose `directx.cab` has SHA-256
  `05a9247e8101a45f1ffe07975df749512999b0ee2222cd781dee09b3e56fb24b`.
- 8.1: the DirectX setup on IGI 2: Covert Strike's first disc (2003),
  the disc's `DXSETUP.EXE`, `DSETUP.DLL`, `DSETUP32.DLL`,
  `SETUPAPI.DLL`, `CFGMGR32.DLL` and its four cabinets; `DIRECTX.CAB`
  has SHA-256
  `9cf0373f58bbd91648468627e7c18fbee99a8986fd049e85d3cbbb9e2e704671`.
  Its setup stops with error -9 without `SETUPAPI.DLL` beside it.

The files the 8.1 and 9.0c setups put in the system directory are
byte for byte those in their `DirectX.cab`. SHA-256:

| DirectX | File | Bytes | SHA-256 |
|---|---|---|---|
| 8.1 | dpnhpast.dll | 45056 | `e624e4b5cad842c422fbed0c6f23288097da53f32f656a6f3b27df5e59d39a94` |
| 8.1 | dpnhupnp.dll | 69632 | `cd1dd245f86142ef8fb33e61c28304e0db58e9374fe16d0515c4e675d066c0d4` |
| 9.0c | dpnhpast.dll | 45056 | `862751dd9a31bdaea59bac1b200f72b5d6c80964ff9c57211ad2fb38a90653a0` |
| 9.0c | dpnhupnp.dll | 73728 | `2f0a5d4e64dba93cbe70a4651129832dcd4a0b015489e49af7f5a9bcfff7c0a9` |
| 9.0c | d3dim700.dll | 892416 | `6651cb81c461e60dd323129d8c239e140f2589ecef2a09fb319de61f491e70da` |

The logs hold no addresses but two: the handle RegisterPorts gives,
and the time until the next GetCaps, just under 25,000 ms the first
time after Initialize (the third round, below, shows how it changes
after). Both change from run to run; nothing else does.

## Results

With DirectX 6.1a and with 8.0a, neither helper is there:
GetFileAttributesA fails with ERROR_FILE_NOT_FOUND (2),
GetFileVersionInfoSizeA returns 0 with 2, and LoadLibraryA returns
NULL with ERROR_DLL_NOT_FOUND (1157). The registry has none of the
keys below. 8.0a's `directx.cab` has no NAT helper in it, and its INF
files name none.

With 8.1 and with 9.0c, both are in `C:\WINDOWS\SYSTEM` (attributes
20h, FILE_ATTRIBUTE_ARCHIVE), and LoadLibraryA loads them. The two
helpers give the same results but for their names and keys, and 8.1's
the same as 9.0c's but where this says otherwise.

- **Version.** 9.0c's are 4.9.0.901 (`4.09.00.0901`), file and
  product, flags 0; 8.1's are 4.8.1.881, flags 8 (VS_FF_PRIVATEBUILD).
  Both have flags mask 0030003Fh, OS 00010001h (VOS_DOS_WINDOWS16,
  though they are 32-bit DLLs), VFT_DLL, no date and translation
  040904E4. Their FileDescription strings are "Microsoft DirectPlay NAT
  Helper PAST" and "... UPnP". 9.0c's D3DIM700.DLL is 4.9.0.902, OS
  00010004h, while the registry gives 4.09.00.0904.
- **Exports.** Each exports five functions by name, ordinal base 1:
  DirectPlayNATHelpCreate (1), DllRegisterServer (2), DllCanUnloadNow
  (3), DllGetClassObject (4) and DllUnregisterServer (5).
  GetProcAddress finds each by name and by its ordinal; ordinal 6
  gives NULL with ERROR_PROC_NOT_FOUND (127).
- **Image base.** Both ask for 00400000h and aren't loaded there, as
  the program is.
- **DllCanUnloadNow** returns S_OK every time, also while the probe
  holds a class factory.
- **DirectPlayNATHelpCreate** returns S_OK and an object for
  {154940B6-...} and IID_IUnknown, and with 9.0c for {154940B7-...};
  for the other IIDs E_NOINTERFACE (80004002h), with the object set to
  NULL.
- **DllGetClassObject** with the helper's own CLSID returns S_OK and a
  class factory for IID_IClassFactory and IID_IUnknown, and
  E_NOINTERFACE with NULL for the other four IIDs. With GUID_NULL, the
  other helper's CLSID and the made-up one, it returns
  CLASS_E_CLASSNOTAVAILABLE (80040111h) with NULL, whatever the IID.
- **The class factory.** CreateInstance makes the objects
  DirectPlayNATHelpCreate makes, for the same IIDs, and fails with
  E_NOINTERFACE and NULL for the others. LockServer returns
  CO_E_NOTINITIALIZED (800401F0h): the probe never calls CoInitialize.
  Release returns 0.
- **NULL pointers.** All seven calls with a NULL GUID or out pointer
  fault: each child ends with C0000005h (an access violation).
- **The object** QueryInterface gives the object itself, with S_OK and
  Release then 1, for the IIDs DirectPlayNATHelpCreate takes, and
  E_NOINTERFACE for the others, leaving the out pointer as it was.
  AddRef returns 2 and Release 1, then 0 at the end. On this machine
  without a network card:
  - GetCaps and Close before Initialize, and after Close, return
    DPNHERR_NOTINITIALIZED (8015F070h).
  - Initialize returns S_OK, and DPNHERR_ALREADYINITIALIZED
    (8015F010h) the second time.
  - GetCaps returns S_OK with DPNHCAPS' size 20 kept, flags 0, no
    registered port and the lease left FFFFFFFFh; with
    DPNHGETCAPS_UPDATESERVERSTATUS it also gives the time until the
    next GetCaps, just under 25,000 ms (24,982 to 25,000), and without
    it leaves that field (until a call with it has run: the third
    round).
  - RegisterPorts returns S_OK and a handle. GetRegisteredAddresses
    with it returns DPNHERR_SERVERNOTAVAILABLE (8015F0A0h), its size 16
    kept, address types 0 and lease FFFFFFFFh.
    ExtendRegisteredPortsLease and DeregisterPorts return S_OK.
  - QueryAddress returns DPNHERR_SERVERNOTAVAILABLE.
  - SetAlertEvent with NULL returns E_INVALIDARG (80070057h).
- **Registration.** DllRegisterServer returns S_OK, and with the helper
  registered already changes nothing. DllUnregisterServer returns S_OK
  and deletes the helper's CLSID key
  (`{963AB779-16A1-477C-A36D-CB5E711938F7}` for PAST,
  `{B9C2E9C4-68C1-4D42-A7A1-E76A26982AD6}` for UPnP: a name,
  InProcServer32 with the bare file name and ThreadingModel "Both",
  ProgID and VersionIndependentProgID), both its ProgIDs (a name,
  CLSID, and CurVer in the unversioned one) and the values and subkeys
  of its key under HKLM\Software\Microsoft\DirectPlayNATHelp,
  leaving that key empty. A second DllUnregisterServer returns E_FAIL
  (80004005h) and changes nothing. Unregistered, every other function
  and the class factory give what they give registered.
  DllRegisterServer writes everything back.
- FreeLibrary returns TRUE, and GetModuleHandleA then gives NULL.

## The third round

`dpnhprb2.c` asks what the first program didn't, on the 9.0c image
alone: `results2-win98se-dx9c-86box.txt`. It writes
`C:\DPNH\DPNH2.TXT` and ends it with `done`; `build.cmd` builds it as
the first, importing only from KERNEL32 and ADVAPI32, and loads OLE32
with LoadLibraryA where it needs it. For each helper, each part runs
in a child process of its own:

- the modules GetModuleHandleA finds before and after LoadLibraryA of
  the helper and after FreeLibrary, and the helper's import table;
- the class factory's QueryInterface with seven IIDs, AddRef and
  Release, LockServer with DllCanUnloadNow after each call, without
  CoInitialize and with it, CreateInstance with an outer object,
  DllCanUnloadNow while an object lives, and CoCreateInstance and
  CLSIDFromProgID before and after CoInitialize;
- the object's methods before Initialize; Initialize, GetCaps, Close,
  RegisterPorts, DeregisterPorts and SetAlertEvent with a flag they
  don't know; GetCaps with sizes 0, 16 and 24, three times with
  DPNHGETCAPS_UPDATESERVERSTATUS, the last two seconds after the
  second; three RegisterPorts, the third with the first's addresses,
  GetCaps after them and after DeregisterPorts of the first;
  RegisterPorts with no address, a size of 8 and a lease of 0;
  SetAlertEvent with an event, then another; SetAlertIOCompletionPort
  with NULL and with a made-up handle; and Initialize after Close;
- one call each, after Initialize but the last: a made-up handle 1234h
  to GetRegisteredAddresses, DeregisterPorts and
  ExtendRegisteredPortsLease; QueryAddress with NULL addresses;
  GetCaps with NULL, after and before Initialize; RegisterPorts with a
  NULL handle pointer; and GetRegisteredAddresses with the handle and
  NULL buffers, with no GetCaps before it.

No call faulted. The two helpers give the same results but for their
imports.

- **Imports.** DPNHPAST imports KERNEL32, WINMM (timeGetTime),
  ADVAPI32, MSVCRT and, from OLE32, StringFromGUID2 alone; DPNHUPNP
  also USER32 (wsprintfA) and from OLE32 CoInitializeEx,
  CoUninitialize, StringFromGUID2, CoTaskMemFree, CoCreateInstance and
  CoSetProxyBlanket. Neither imports DPNET, and DPNET isn't in the
  process after LoadLibraryA; OLE32, USER32 and WINMM are.
- **The class factory.** QueryInterface gives the factory for
  IID_IUnknown and IID_IClassFactory and E_NOINTERFACE with NULL for
  the others, IClassFactory2 included. LockServer returns
  CO_E_NOTINITIALIZED without CoInitialize and S_OK with it, and
  DllCanUnloadNow returns S_OK after every LockServer, locked or not.
  CreateInstance with an outer object returns CLASS_E_NOAGGREGATION
  (80040110h), leaves the out pointer as it was and calls none of the
  outer object's methods.
- **DllCanUnloadNow** returns S_FALSE (1) while an object of the
  helper lives, initialized or not, and S_OK once it is released.
- **COM.** CoCreateInstance of the helper's class returns
  CO_E_NOTINITIALIZED before CoInitialize and S_OK and an object
  after it, with the registration the setup left; CLSIDFromProgID
  gives the helper's CLSID both times.
- **Checks before Initialize.** GetCaps with size 0 returns
  E_INVALIDARG and with a NULL pointer E_POINTER (80004003h) before
  Initialize too; RegisterPorts, QueryAddress and SetAlertEvent with
  good arguments return DPNHERR_NOTINITIALIZED;
  SetAlertIOCompletionPort with NULL returns E_INVALIDARG; a made-up
  handle to GetRegisteredAddresses, DeregisterPorts and
  ExtendRegisteredPortsLease returns E_INVALIDARG, before Initialize,
  after it and after Close.
- **Flags.** Initialize, GetCaps, RegisterPorts, DeregisterPorts,
  SetAlertEvent and Close with a flag they don't know (80000000h, and
  2 for GetCaps, 1 for SetAlertEvent) return DPNHERR_INVALIDFLAGS
  (8015F030h).
- **GetCaps.** Sizes 0, 16 and 24 return E_INVALIDARG. The time until
  the next GetCaps is 25,000 ms the first time, 32,588 and 61,173 at
  the next two calls with DPNHGETCAPS_UPDATESERVERSTATUS, and under a
  second once a port is registered; once a call with that flag has
  run, GetCaps without it writes that field too, also after Close and
  Initialize, where a new object's first GetCaps without it leaves the
  field as it was.
- **RegisterPorts.** Two sets of addresses get two handles, 5Ch and
  4Ch bytes apart (heap blocks); the first's addresses again give the
  first's handle. GetCaps then counts two registered ports, and still
  two after one DeregisterPorts of the first. Each set held one
  address, so whether it counts sets or ports isn't settled. No
  address, a size of 8 for one address and a lease of 0 return
  E_INVALIDARG, and a NULL handle pointer E_POINTER.
- **Other calls.** GetRegisteredAddresses with NULL buffers and no
  GetCaps before it returns 8015F0C0h. ExtendRegisteredPortsLease with
  a lease of 0 returns S_OK. QueryAddress with NULL addresses returns
  E_POINTER. SetAlertEvent with an event returns S_OK and E_FAIL
  (80004005h) for another event; SetAlertIOCompletionPort with a
  made-up handle then returns E_FAIL too, and the event isn't set.
  After Close, Initialize returns S_OK and GetCaps counts no
  registered port.
