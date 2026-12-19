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
This walk does not establish an order for arbitrary import graphs
or results on earlier Windows versions.

Copy probe.c to a private folder. Use an x86 MSVC 2019 shell and set
repo to the checkout root. Follow docs/guest-probes.md for the guest
image, emulator and private work and output files.

```sh
rust-dos-lock shared --name enum-build -- cl /nologo /Od /GS- probe.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib
python "$repo/fixtures/probe-kernel32-win98/subsys.py" probe.exe
rust-dos-lock shared --name enum -- python "$repo/tools/guest_probe.py" --kind windows --image "$image" --86box "$box" --put 'probe.exe=C:\PRB.EXE' --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work "$work" --out "$output"
```

## Static imports, error values and a release during a walk

Build order.c with the same commands, replacing probe.c and probe.exe
with order.c and order.exe and adding imagehlp.lib after user32.lib.
Keep the name PRB.EXE in the guest. The output is order.txt.

The first walk used static imports alone. The visitor saved the last
error before calling any other function. Without a change by the
visitor, each visit saw 12345. The function returned TRUE with error
zero. VERSION and then WININET were loaded normally. A second load
of WININET as a data file returned a different handle. The next walk
listed WININET only once, followed by SHLWAPI and VERSION.

On its first visit this callback released VERSION. GetModuleHandleA
no longer found it. The walk still visited VERSION, but the next walk
did not. Each visit after the first saw 54321, set by the preceding
callback. The function again returned TRUE with error zero.

## Child process and long module name

Build child.c as for order.c. Build the empty DLL as described in
fixtures/probe-loadlibrary-relative/build.cmd, using its lldll.c.
Add `--put 'lldll.dll=C:\LLDLL.DLL'` to the guest command. The output
is child.txt. The guest runs a second copy of PRB.EXE with the argument
child. It signals readiness, waits for a stop event and exits.

The parent copied the empty DLL to a long name with an accented letter
and loaded it. Its own walk matched the 26-byte name ignoring case.
The spelling with every letter capitalized did not match exactly. The
test does not determine the exact case of each character.

The next walks used the live child's process ID, its process handle,
then its ID after exit and closure of both handles. Only the live ID
gave callbacks. Both waits returned zero. These results cover this
ordinary child of the probe, not general access to other processes.
