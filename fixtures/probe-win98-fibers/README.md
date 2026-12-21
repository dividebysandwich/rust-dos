# Flight Simulator 2002 and Windows 98 SE fibers

This program runs on English Windows 98 SE (KERNEL32 4.10.2222).
Build in a private folder with Open Watcom on PATH:

```text
wcl386 -q -bt=nt -l=nt_win -fe=probe.exe probe.c
```

The PE this produced reserves 1 MiB and commits 64 KiB by default.
Run it with the repository's `tools/guest_probe.py` on a private
Windows 98 SE image under the shared lock. Use `--kind windows`,
`--put 'probe.exe=C:\PROBE.EXE'`, `--run 'C:\PROBE.EXE'`,
`--log 'C:\PROBE.TXT'`, `--done done`, a new `--work` directory and
`--out` for the text. The 86Box run produced `win98se.txt`. Compare
the lines in order against the output of the same executable in
built-in Windows 98 SE on an empty writable guest C: drive.

- Open Watcom's GetCurrentFiber reads FS:[10h]. GetFiberData reads
  the first DWORD at that address. The data and local stack agree
  with the fiber both on entry and after a round trip.
- The initial span from FS:[8] to FS:[4] is the request rounded
  up to a page plus a page, capped at the stack size. A zero
  request uses the image's default commit. The reservation measured
  by VirtualQuery includes another 64 KiB below the usable stack.
- The root and child each see the same exception chain and stack
  bounds on resumption that they had before switching away.
  The child sees the parent's TLS value and last error. Changes
  to TLS, last error and the FPU control word reach the parent.
- Separate workers demonstrate the thread exit codes when the
  fiber returns with EAX set to 42 and when the fiber deletes
  itself. No worker uses a fiber after deletion.

For the version gate, compare the export names in the system
KERNEL32.DLL files. English Windows 95 OSR2.5 (4.00.1111) has none
of the four functions. English 98 SE exports ConvertThreadToFiber,
CreateFiber, DeleteFiber and SwitchToFiber by names and ordinals
171, 184, 215 and 761 respectively.
