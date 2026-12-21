# DirectX's self-registration on Windows 98 SE with DirectX 9.0c

This probe is for #4838. At the first start after a setup installs
DirectX 9, its RunOnce entries have ADVPACK's `LaunchINFSection` call
each DLL's `DllRegisterServer` from `dxdllreg.inf`, and the built-in
DINPUT.DLL and DPLAYX.DLL had none, so the install reported a failure.
The probe asks Windows 98 SE with DirectX 9.0c what DINPUT.DLL,
DPLAYX.DLL, DINPUT8.DLL and DPNET.DLL export and what their
`DllRegisterServer` and `DllUnregisterServer` return and change.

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
  line for each key and for each value with its data in full, of
  HKEY_LOCAL_MACHINE\Software (HKEY_CLASSES_ROOT is its Classes key)
  and HKEY_USERS.

A few lines change on their own between two snapshots and aren't the
DLLs' doing: the Welcome screen's `User` count and RPC's
`LastTimeAllocated`.

`build.cmd` builds `REGDX.EXE` with Visual Studio 2019's x86 compiler
(14.29), without the C runtime, importing only from KERNEL32 and
ADVAPI32, and sets its subsystem version to 4.0 with
`probe-dpnh-win98/subsys.py`.

## The runs

Windows 98 SE (4.10.2222 A) with the DirectX 9.0c redistributable of
October 2006 installed (registry 4.09.00.0904), on the standard machine
of [guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build
9001), nothing changed by `--set`: `results-win98se-dx9c-86box.txt`.
The same program on rust-dos's built-in Windows 98 SE at 45563112b,
before this change: `results-rust-dos-main.txt`.

```
rust-dos-lock shared --name guest-probe-regdx -- \
    python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put fixtures/probe-dx-register-server/regdx.exe='C:\REGDX\REGDX.EXE' \
    --run 'C:\REGDX\REGDX.EXE' --log 'C:\REGDX\REGDX.TXT' --done done \
    --out fixtures/probe-dx-register-server/results-win98se-dx9c-86box.txt \
    --timeout 1500
```

## What it shows

- DINPUT.DLL exports `DllRegisterServer` and `DllUnregisterServer`
  (ordinals 6 and 7 in DirectX 9.0c's file; Windows 98 SE's own
  DirectX 6.1 file has them as 5 and 6). `DllRegisterServer` writes
  two keys under HKEY_CLASSES_ROOT\CLSID,
  `{25E609E0-B259-11CF-BFC7-444553540000}` named "Microsoft
  DirectInput" and `{25E609E1-...}` named "Microsoft
  DirectInputDevice", each with an `InProcServer32` key whose default
  value is `C:\WINDOWS\SYSTEM\DINPUT.DLL` and whose `ThreadingModel` is
  "Both". It returns S_OK, also when the keys are there already, which
  it leaves as they are. `DllUnregisterServer` deletes both keys and
  returns S_OK, and returns 2 (ERROR_FILE_NOT_FOUND) when they aren't
  there.
- DINPUT8.DLL does the same with `{25E609E4-...}` ("Microsoft
  DirectInput8") and `{25E609E5-...}` ("Microsoft DirectInputDevice8")
  and `C:\WINDOWS\SYSTEM\DINPUT8.DLL`.
- DPLAYX.DLL exports both functions (ordinals 8 and 10), and they return
  S_OK and change nothing in the registry.
- DPNET.DLL's register and unregister DirectPlay 8's classes, ProgIDs
  and service providers.
- Every call leaves no arguments on the stack and doesn't set the last
  error.
