# Flight Simulator 2002 and Windows 98 SE fibers

This program runs on English Windows 98 SE (KERNEL32 4.10.2222).
Build in a private folder with Open Watcom on PATH:

```text
wcl386 -q -bt=nt -l=nt_win -fe=probe.exe probe.c
wlink system nt_win option stack=2097152 commit stack=8192 name alt.exe file probe.obj
```

The first PE reserves 1 MiB and commits 64 KiB by default. The other
reserves 2 MiB and commits 8 KiB. Run each with the repository's
`tools/guest_probe.py` on a private Windows 98 SE image under the shared
lock. Use `--kind windows`, `--put 'probe.exe=C:\PROBE.EXE'`,
`--run 'C:\PROBE.EXE'`, `--log 'C:\PROBE.TXT'`, `--done done`, a new
`--work` directory and `--out` for the text. In the second run, use
`--put 'alt.exe=C:\PROBE.EXE'`. These runs produced `win98se.txt` and
`alternate.txt`. Compare the lines in order against the output of the
same executables in built-in Windows 98 SE on empty writable guest
drives.

- Open Watcom's GetCurrentFiber reads FS:[10h]. GetFiberData reads
  the first DWORD at that address. A second conversion on an isolated
  worker gives a different current pointer and changes the data.
- The initial span from FS:[8] to FS:[4] is the request rounded
  up to a page plus a page, capped at the stack size. A zero
  request uses the image's default commit. The reservation measured
  by VirtualQuery includes another 64 KiB below the usable stack.
  The request one byte past 1 MiB shows the 64 KiB rounding. The
  committed page at the limit is PAGE_NOACCESS until the entire stack
  is committed, when it is PAGE_READWRITE. The 12 KiB local array
  moves the protected page down on small stacks.
- Each child starts with a terminal exception record 36 bytes below
  the top of its own stack. Both compiler-generated try frames are
  distinct and survive switching. No exception is raised. The probe
  says nothing about the terminal handler's internal implementation.
- TLS, last error and the x87 control word follow the thread. Workers
  demonstrate the thread exit codes when the fiber returns with EAX
  set to 42 and when the fiber deletes itself. VirtualQuery shows
  MEM_FREE at the former top page after deletion and worker exit.
- Error 8 for exhausting the emulator's stack budget is a resource
  policy. These runs use valid fibers and ordinary stack sizes. They
  do not measure invalid pointers or exhaustion.

For the version gate, run this from a shell with binary pipes, 7-Zip
and Python with pefile. Use each installed English system image,
Windows 95 OSR2.5 and then 98 SE. See `exports.txt` for the metadata.

```sh
7z e -so "$image" WINDOWS/SYSTEM/KERNEL32.DLL | python exports.py
```

Microsoft Learn gives the calling conventions and API contracts below.
The version-specific observations above come from 86Box.

- [Argument passing and naming conventions](https://learn.microsoft.com/en-us/cpp/cpp/argument-passing-and-naming-conventions?view=msvc-170),
  x86 prolog and epilog, names ESI, EDI, EBX and EBP.
- [SwitchToFiber](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-switchtofiber),
  Remarks, allows properly synchronized handoff between threads.
- [DeleteFiber](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-deletefiber),
  Remarks, includes the stack in the data released.
- [CreateFiberEx](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createfiberex),
  Parameters, describes x86 floating-point sharing with zero flags.
  This change implements the original calls only.
