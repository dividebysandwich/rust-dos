# DirectX's self-registration on Windows 98 SE

This probe is for #4838. At the first start after a setup installs
DirectX 9, its RunOnce entries have ADVPACK's `LaunchINFSection` call
each DLL's `DllRegisterServer` from `dxdllreg.inf`, and the built-in
DINPUT.DLL and DPLAYX.DLL had none, so the install reported a failure.
The probe asks Windows 98 SE with DirectX 9.0c, with DirectX 8.0a and
with its own DirectX 6.1, what DINPUT.DLL, DPLAYX.DLL, DINPUT8.DLL and
DPNET.DLL export and what their `DllRegisterServer` and
`DllUnregisterServer` return and change.

`regdx.c` writes `C:\REGDX\REGDX.TXT` and ends it with `done`. It logs
Windows' version and the registry's DirectX `Version`, then for each of
the four DLLs:

- LoadLibraryA, the DLL's export table (each ordinal and name), and
  GetProcAddress of `DllRegisterServer` and `DllUnregisterServer`;
- `DllUnregisterServer` twice, then `DllRegisterServer` twice, each with
  its result, the bytes of arguments it left on the stack (0 for a
  function that pops its own, as stdcall does) and the last error, which
  the probe sets to 1234h (4660) before the call;
- after each call, the lines of the registry it added and removed: a
  line for each key and for each value with its data in full, of all of
  HKEY_LOCAL_MACHINE (HKEY_CLASSES_ROOT is its Software\Classes key) and
  HKEY_USERS.

Then it changes the registry before more calls, and logs each change
with its result and the lines it changed:

- for DINPUT.DLL and DINPUT8.DLL: the first class's name, server and
  ThreadingModel set to other data, with a value more, then
  `DllRegisterServer`; the second class deleted, then
  `DllUnregisterServer` and `DllRegisterServer`; the second class
  deleted, then `DllRegisterServer`; the first class's InProcServer32
  deleted, then `DllUnregisterServer` and `DllRegisterServer`; the
  first class deleted, then the same two; both classes given a value
  and a subkey more and InProcServer32 a value more, then
  `DllUnregisterServer`; both classes deleted, then
  `DllRegisterServer`; then, each from freshly registered classes and
  followed by `DllUnregisterServer`, deleting both classes and
  `DllRegisterServer`: the second class with a value more, with a
  subkey more, with a value more on its InProcServer32, without
  InProcServer32, with two values and two subkeys more, with one of
  each, with three values and five subkeys more, and the first class
  holding another server's name, path (`C:\PROBE.DLL`) and
  `ThreadingModel` ("Apartment");
- for DPLAYX.DLL: the classes whose InProcServer32 names `dplayx.dll`
  and HKEY_LOCAL_MACHINE\Software\Microsoft\DirectPlay deleted, then
  `DllRegisterServer`.

A few lines change on their own between two snapshots and aren't the
DLLs' doing: the Welcome screen's `User` count and RPC's
`LastTimeAllocated`.

`build.cmd` builds `REGDX.EXE` with Visual Studio 2019's x86 compiler
(14.29), without the C runtime, importing only from KERNEL32, ADVAPI32
and USER32, and sets its subsystem version to 4.0 with
`probe-dpnh-win98/subsys.py`.

## The runs

Windows 98 SE (4.10.2222 A) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build
9001), nothing changed by `--set`, with the DirectX 9.0c redistributable
of October 2006 installed (registry 4.09.00.0904),
`results-win98se-dx9c-86box.txt`, with DirectX 8.0a's (4.08.00.0400),
`results-win98se-dx8a-86box.txt`, and as it ships (4.06.03.0518),
`results-win98se-86box.txt`:

```
rust-dos-lock shared --name guest-probe-regdx -- \
    python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put fixtures/probe-dx-register-server/regdx.exe='C:\REGDX\REGDX.EXE' \
    --run 'C:\REGDX\REGDX.EXE' --log 'C:\REGDX\REGDX.TXT' --done done \
    --out fixtures/probe-dx-register-server/results-win98se-dx9c-86box.txt \
    --timeout 2400
```

and the same with `w98se-dx8a.img` and `w98se.img`. The same program on
rust-dos's built-in Windows 98 SE with this change, `results-rust-
dos.txt`, gives the same results and the same changes for DINPUT.DLL and
DINPUT8.DLL as DirectX 9.0c's; DPLAYX.DLL's lines differ where the
built-in registry has no DirectPlay key for the first
`DllRegisterServer` to find.

## What it shows

DirectX 8.0a and 9.0c give the same results, apart from the classes
in the registry before the calls (the last point). Windows 98 SE's own
DINPUT.DLL does the same for the cases DINPUT.DLL's lines cover.

- DINPUT.DLL exports `DllRegisterServer` and `DllUnregisterServer`
  (ordinals 6 and 7; Windows 98 SE's own DirectX 6.1 file has them as 5
  and 6). `DllRegisterServer` writes two keys under
  HKEY_CLASSES_ROOT\CLSID, `{25E609E0-B259-11CF-BFC7-444553540000}`
  named "Microsoft DirectInput" and `{25E609E1-...}` named "Microsoft
  DirectInputDevice", each with an `InProcServer32` key whose default
  value is `C:\WINDOWS\SYSTEM\DINPUT.DLL` and whose `ThreadingModel` is
  "Both". It writes those values over what they held, leaves the keys'
  other values, and returns S_OK. It changes nothing else in the
  registry.
- `DllUnregisterServer` goes through the two classes. For a class whose
  key is missing, the class's result is 2 (ERROR_FILE_NOT_FOUND).
  Otherwise it deletes the class's name, the server's path and
  `ThreadingModel`, then the InProcServer32 key if nothing else is left
  in it, then the class's key if nothing else is left in it, and the
  class's result is S_OK if the key went, or, if it stayed, the number
  of values left in it ORed with the number of its subkeys: 1 for a
  value, a subkey, an InProcServer32 with a value more, or one value
  and one subkey; 2 for two of each, 3 for one value and two subkeys,
  7 for three values and five subkeys. It returns the
  second class's result: 2 with the second class missing, S_OK with the
  first missing or the second without InProcServer32. It deletes the
  three values whatever they hold, another server's included.
- DINPUT8.DLL does the same with `{25E609E4-...}` ("Microsoft
  DirectInput8") and `{25E609E5-...}` ("Microsoft DirectInputDevice8")
  and `C:\WINDOWS\SYSTEM\DINPUT8.DLL`.
- DPLAYX.DLL exports both functions (ordinals 8 and 10). They return
  S_OK. `DllUnregisterServer` changes nothing. `DllRegisterServer`
  makes HKEY_LOCAL_MACHINE\Software\Microsoft\DirectPlay and its
  `Applications` key where they aren't there, and nothing else: not
  the DLL's two classes.
- DPNET.DLL's register and unregister DirectPlay 8's classes, ProgIDs
  and service providers.
- Every call leaves no arguments on the stack and doesn't set the last
  error.
- The four DirectInput classes are there before the first call, as
  `DllRegisterServer` writes them, with DirectX 9.0c. Windows 98 SE as
  it ships has DINPUT's two named "Microsoft DirectInput Object" and
  "Microsoft DirectInputDevice Object" with the server
  `C:\WINDOWS\SYSTEM\dinput.dll`, and DirectX 8.0a's setup leaves them
  so.
