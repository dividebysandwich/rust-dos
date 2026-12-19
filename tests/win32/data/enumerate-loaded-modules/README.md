# EnumerateLoadedModules on Windows 98 SE

The probe ran as PRB.EXE in an English Windows 98 SE guest in 86Box.
It compared the named export with ordinal 4. Each callback compared
the base with GetModuleHandleA and the size with SizeOfImage in the
module's PE header. The two comparison columns contain 1 for a match.

The following arguments gave TRUE without a callback and left error 87
in place of 12345.

- Case 0 used the GetCurrentProcess pseudo-handle.
- Case 1 used 77.
- Case 5 used OpenProcess on the current process.

Cases 2 and 3 passed zero. Case 4 passed the current process ID.
All three visited each module in the snapshot and returned TRUE with
last error zero. Case 2 passed a null context and returned FALSE from
each callback. The other cases passed 42 and returned TRUE from each
callback. The callback set last error to 54321 and loaded VERSION.DLL
on the first visit. VERSION appeared only in subsequent walks.
SHELL32 had no prior mapping visible to GetModuleHandleA. Its data
file load succeeded and no callback listed it. OpenProcess returned
a non-null handle. The results show the visit order for this program.
They do not establish an order for arbitrary import graphs, behavior
across processes or results on earlier Windows versions.

Copy probe.c to a private folder. Use an x86 MSVC 2019 shell and set
repo to the checkout root. Follow docs/guest-probes.md for the guest
image, emulator and private work and output files.

```sh
rust-dos-lock shared --name enum-build -- cl /nologo /Od /GS- probe.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib
python "$repo/fixtures/probe-kernel32-win98/subsys.py" probe.exe
rust-dos-lock shared --name enum -- python "$repo/tools/guest_probe.py" --kind windows --image "$image" --86box "$box" --put 'probe.exe=C:\PRB.EXE' --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work "$work" --out "$output"
```
