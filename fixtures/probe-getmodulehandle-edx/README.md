# What GetModuleHandleA leaves in EDX on Windows 98 SE

This probe was for Battle Isle: The Andosia War, whose protection reads
the EDX that GetModuleHandleA(NULL) leaves. When it is above 2 GB and
the dword at +8 there is FFFFFFFFh, the protection takes the pointer at
+4 and changes the dword at 50h it points to.

`gmhprb.c` calls GetModuleHandleA with NULL, KERNEL32, KERNEL32.DLL,
USER32, its own file name, a DLL that isn't there and WINMM (after
LoadLibraryA), with ECX and EDX set to known values first. For each it
logs EAX, the last error, and whether ECX and EDX are above 2 GB. Where
EDX is above 2 GB, it describes what EDX points to by comparing it with
what it should hold, so no system memory is printed:

- whether the dword at +0 is 0, and the dword at +8;
- whether +4 points at a copy of the module's NT headers (0F8h bytes
  compared), and whether that copy is the image's own;
- whether +0Ch and +10h point at the file's path and name as
  GetModuleFileNameA gives them (-1: not readable), and the words at
  +14h and +16h beside the two's lengths;
- whether +24h is the module's base;
- whether a second call leaves the same EDX.

Build it with `build.cmd` (Visual Studio 2019, x86). It ran with
`tools/guest_probe.py` on Windows 98 SE in 86Box
(`results-win98se-86box.txt`), and on rust-dos's built-in Windows
(`results-rust-dos-branch.txt`, the pull request's branch).

What Windows 98 SE does:

- GetModuleHandleA(NULL) leaves EDX at a record of the program's in the
  shared arena, the same on every call, with 0 at +0, FFFFFFFFh at +8, a
  copy of the NT headers at +4 (a copy, not the image's), the path at
  +0Ch and the file name at +10h, their lengths in the words at +14h and
  +16h, and the base at +24h.
- With a module's name, EDX points at another structure, with a nonzero
  +0 and 0 at +8.

The values the probe puts in ECX and EDX first, 0CCCCCCCCh and
0DDDDDDDDh, are above 2 GB themselves. So "above 2 GB" in the results
doesn't show that a call changed the register: it says nothing of ECX,
nor of EDX after the call that fails. EDX changed where the lines below
a call describe what it points to.

The built-in Windows fills the record that GetModuleHandleA(NULL) gives
(`loader::module_record`). With a name, it leaves EDX as it was: nothing
known reads it then.
