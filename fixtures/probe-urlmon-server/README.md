# URLMON.DLL's server functions on Windows 98 SE

Deer Hunter 2's configuration program imports `CreateURLMoniker`,
`CreateAsyncBindCtx` and `RegisterBindStatusCallback` from URLMON.DLL,
for MFC's asynchronous monikers, and calls none of them. Without the DLL
it doesn't start. The built-in URLMON.DLL (`src/win32/urlmon.rs`) lets it
start and has the two functions that setups and COM call,
`DllRegisterServer` and `DllCanUnloadNow`. This probe shows what those
answer.

`url.c` writes `C:\PRB\URL.TXT` and ends it with `done`. It logs each
call's result and last error (4242 before the call), and three of the
registry keys that the DLL registers, before the calls and after each.

Build it with MinGW-w64 (`i686-w64-mingw32-gcc -O1 -mwindows -o url.exe
url.c`) and run it with `tools/guest_probe.py` (`docs/guest-probes.md`),
as `C:\PRB\URL.EXE`.

`results-win98se-86box.txt` is its log on an English Windows 98 SE in
86Box 6.0. Its URLMON.DLL is 5.0.2614.3500 (`fixtures/probe-ie-version`),
and the file's import table names OLE32, SHLWAPI, USER32, GDI32, ADVAPI32,
KERNEL32 and VERSION, in this order (read with pefile; it loads four more
DLLs late):

- `DllCanUnloadNow` gives `S_OK` in a process that made none of the DLL's
  objects, and leaves the last error alone.
- `DllRegisterServer` gives `S_OK`. The keys are there before the first
  call. `DllUnregisterServer` removes the class and the `file` handler's
  key and leaves the `http` one, and the next `DllRegisterServer` makes
  the two again. The first call leaves last error 0, the one after
  `DllUnregisterServer` 4242.

The built-in one gives the same results and leaves the last error alone.
It writes no keys: the built-in Windows has none of the DLL's protocol
handlers.
