# A suspended process's imports on Windows 98 SE

This probe was for #3636, Carmageddon II's retail release (SafeDisc 1,
#3623). Its loader starts the protected program with CREATE_SUSPENDED,
loads code into the new process and walks the program's import
descriptors there, and it stopped in rust-dos with a page fault in that
walk. The probe asks Windows 98 SE what a process started suspended
holds before its first thread runs.

`susprb.c` starts itself again with the argument `child` and
CREATE_SUSPENDED. The child imports KERNEL32, USER32 and `SUSPDLL.DLL`
(`suspdll.c`), a DLL of the probe's own whose entry point sets an
exported variable to 1, at a fixed base, so it is at the same address in
both processes. From the child's memory (ReadProcessMemory) the parent
logs, before ResumeThread and a second after it:

- each import descriptor's TimeDateStamp and ForwarderChain, which are
  0 in the file;
- for the first two entries of each DLL, whether the import address
  table entry still holds what the lookup table holds (not bound), or
  another value (bound);
- whether `SUSPDLL.DLL` is mapped in the child and whether its entry
  point has run;
- before ResumeThread, where the suspended thread's EIP, EAX, EBX, ECX
  and EDX point (GetThreadContext): the child's entry point, KERNEL32,
  elsewhere above 2 GB, the program, or elsewhere, with ESI, EDI, EBP
  and EFLAGS as values.

The log is `C:\SUSPRB\SUSPRB.TXT`. `build.cmd` builds `SUSPDLL.DLL` and
`SUSPRB.EXE` with Visual Studio 2019's compiler (14.29) in an x86
developer command prompt, without the C runtime, and sets their
subsystem version to 4.0 with `fixtures/probe-kernel32-win98/subsys.py`.
`SUSPDLL.DLL`'s time stamp is the time it was linked, so another build
logs another value for it.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image, and rust-dos ran the same program on its
built-in Windows 98 SE at the same time:

```
rust-dos-lock shared --name guest-probe-susp -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-suspended-process-win98/susprb.exe='C:\SUSPRB\SUSPRB.EXE' \
    --put fixtures/probe-suspended-process-win98/suspdll.dll='C:\SUSPRB\SUSPDLL.DLL' \
    --run 'C:\SUSPRB\SUSPRB.EXE' --log 'C:\SUSPRB\SUSPRB.TXT' --done done \
    --out fixtures/probe-suspended-process-win98/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-suspended-process-win98/results-rust-dos.txt
```

The logs are `results-win98se-86box.txt` and `results-rust-dos.txt`
(this pull request's build), with CRLF turned into LF.

## Results

- While the child is suspended, Windows 98 SE has bound every import
  already, `SUSPDLL.DLL`'s too: that DLL is mapped, and its entry point
  runs only once the thread does. rust-dos does the same.
- Each descriptor Windows 98 SE bound holds the DLL's own time stamp in
  TimeDateStamp (KERNEL32 371FC2B3h, USER32 3720A1CDh, `SUSPDLL.DLL`
  its link time) and the DLL's base in ForwarderChain (BFF70000h,
  BFF50000h, 10000000h). rust-dos's main (9756c20c3) left both at 0;
  this pull request writes them. Its built-in KERNEL32 and USER32 have
  Windows 98 SE's time stamps in their headers, and its other built-in
  DLLs and the forwarder files of its system directory KERNEL32's.
- A DLL's own import descriptors are bound the same way before the
  thread runs: `SUSPDLL.DLL`'s KERNEL32 descriptor holds 371FC2B3h and
  BFF70000h while the child is suspended.
- The suspended thread's EIP is in KERNEL32 on both. Windows 98 SE has
  no register holding the entry point, and ECX and EDX above 2 GB;
  rust-dos has the entry point in EAX. Nothing changes that here.
