# KERNEL32's shared not-implemented stubs on Windows 95 and 98

This probe is for #607: Windows 95 and 98 export the KERNEL32
functions they don't implement as one shared stub each, `xor eax,eax;
mov cl,n; jmp` to a common tail, and the built-in KERNEL32 lacked most
of them. Jane's F/A-18 (the CD edition still sold, whose rebuilt
imports name the GetEnvironmentStringsW stub CloseProfileUserMapping)
and Soldier of Fortune (SetProcessWorkingSetSize) stop without them.

`k32stb.c` asks KERNEL32, with GetProcAddress, for each of the 208
names that Windows 95 OSR2.5's or Windows 98 SE's KERNEL32 exports as
the stub, and calls each it finds with 16 zero dwords on the stack. It
logs what the call returned, how many bytes of the arguments it took
off the stack, and the last error, which it sets to 1234h (4660) first.
DefineDosDeviceA, lstrcatW and lstrcpyW, which one of the systems has
for real, are looked up and not called. It then calls CreateFileW with
a file name, as a program does, and checks that no file was made. Last,
it checks that lstrcat, lstrcmp, lstrcmpi, lstrcpy, lstrcpyn, lstrlen,
TlsAllocInternal and TlsFreeInternal are at the addresses of the
functions with the A suffix (or of TlsAlloc and TlsFree), and calls
them. The log is `C:\PRB\K32STB.TXT`.

`build.cmd` builds `K32STB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0 with
`../probe-kernel32-win98/subsys.py`. The build that ran had the
XXH3-128 a1a4595f87c88db9ec453ce362c89b5e.

`stubs.py` reads a KERNEL32.DLL's export table and lists the exports
that are the stub, with their ordinals and CL bytes, and the exports
that share an address with the lstr and Tls names above.

## The runs

- `results-win98se-86box.txt`: Windows 98 SE (KERNEL32 4.10.2222) in
  86Box on the standard machine, with `tools/guest_probe.py`:

  ```
  python tools/guest_probe.py --kind windows --image w98se.img \
      --put fixtures/probe-kernel32-stubs/k32stb.exe='C:\PRB\K32STB.EXE' \
      --run 'C:\PRB\K32STB.EXE' --log 'C:\PRB\K32STB.TXT' --done done \
      --out fixtures/probe-kernel32-stubs/results-win98se-86box.txt
  ```

- `results-win98se-static.txt` and `results-win95-osr25-static.txt`:
  `stubs.py` on Windows 98 SE's KERNEL32.DLL (4.10.2222) and on
  Windows 95 OSR2.5's (4.00.1111), read from installed systems.

The probe didn't run on Windows 95 OSR2.5: in 86Box the installed image
stops at "System Settings Change" (a restart to finish setting up new
hardware) before WIN.INI's `run=` line starts the probe, and the runs
send no input. What this pull request says of Windows 95 rests on its
KERNEL32's export table and code: the exports, the stubs' CL bytes, and
the tail, whose instructions are the same as Windows 98 SE's apart from
the address of the SetLastError it calls.

## Results

- **The tail.** Every one of the 204 stubs Windows 98 SE exports, and
  only those, popped four bytes for each unit of the low four bits of
  its CL byte, set ERROR_CALL_NOT_IMPLEMENTED (120), and returned -1
  when the high four bits were Fh, 1 when they were 1, and 0 otherwise.
  No stub of either system has Eh or Dh there, which the tail turns into
  120 and 50.
- **CreateFileW** is the stub with CL 07h on both systems: with a file
  name it returned 0 (not INVALID_HANDLE_VALUE) with error 120, and made
  no file.
- **CreateNamedPipeA and CreateNamedPipeW** have CL F8h on Windows 98 SE
  (they returned FFFFFFFFh) and 08h on Windows 95 OSR2.5, which returns
  0 for them.
- **Windows 95 OSR2.5** exports 179 stubs. 26 of the stubs Windows 98
  SE has aren't exported there at all, such as SwitchToThread,
  SignalObjectAndWait and the waitable timers' W functions; the
  built-in KERNEL32 lists them in `ONLY_98`. Windows 95's
  DefineDosDeviceA, VirtualUnlock, lstrcatW and lstrcpyW are stubs where
  Windows 98 SE has them for real.
- **The other names.** On both systems lstrcat, lstrcmp, lstrcmpi,
  lstrcpy, lstrcpyn and lstrlen are at the address of the function with
  the A suffix, and TlsAllocInternal and TlsFreeInternal at those of
  TlsAlloc and TlsFree. On Windows 98 SE they gave what those give:
  lstrcmpi("abc", "ABC") 0, lstrcpyn of "hello" into 3 bytes "he",
  lstrlen("hello") 5, and a TLS index that kept a value and was freed.

The built-in Windows on main (b2bd8c6ae) found 86 of the 204 names
(GetProcAddress gave 0 for the others), and its CreateFileW returned
INVALID_HANDLE_VALUE. With #3648 (769e8b689) the built-in Windows 98 SE
gives the 86Box log's lines for all 204 stubs but nine that it
implements where Windows 98 SE has the stub (GetPrivateProfileSectionW,
GetProcessHeaps, HeapCompact, HeapLock, HeapUnlock, HeapValidate,
SetThreadLocale, VirtualLock) or a function that fails (VirtualUnlock).
It doesn't export DefineDosDeviceA, and its lstr and Tls names are
stubs of their own that do what the functions they name do, at other
addresses. #3653 has these.
