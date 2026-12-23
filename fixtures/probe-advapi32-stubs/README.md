# ADVAPI32's shared not-implemented stubs on Windows 95 and 98

Windows 95 and 98 have no security, services or event log. Their
ADVAPI32.DLL exports those functions as one shared stub each, `xor
eax,eax; mov cl,n; jmp` to a common tail. The tail is a jump through the
import of KERNEL32's export 17, which is KERNEL32's own tail
(`../probe-kernel32-stubs`). It never touches an argument, so zeros show the
same as valid ones. The Java 1.5 installer that My Amazing Human Body runs
looks many of them up and gives up at the first that isn't there (#4269).

`advstb.c` (`ADVSTB.EXE`) asks ADVAPI32, with GetProcAddress, for each of
the 240 names that Windows 98 SE's exports as the stub, and calls it with 16
zero dwords on the stack. It logs what the call returned, how many bytes of
the arguments it took off the stack, and the last error, which it sets to
1234h first.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-advapi32-stubs/advstb.exe='C:\ADVSTB.EXE' \
        --run 'C:\ADVSTB.EXE' --log 'C:\ADVSTB.TXT' --done done \
        --timeout 300 --out results-win98se.txt

- `results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.
- `results-win98se-static.txt` and `results-win95-osr25-static.txt` list
  the exports of ADVAPI32.DLL that are the stub, with their ordinals and CL
  bytes, on Windows 98 SE and on Windows 95 OSR2.5. They are what
  `../probe-kernel32-stubs/stubs.py` printed for each DLL, without its lines
  about KERNEL32's other names.

## What it found

- The low four bits of a stub's CL byte are the number of its arguments. The
  high four say what it returns: 0, 1 when they are 1, and 120
  (ERROR_CALL_NOT_IMPLEMENTED) when they are Eh, for the functions whose
  result is an error code. All of them make 120 the last error.
- Windows 95 OSR2.5's ADVAPI32.DLL (4.70.1155) exports 224 names. 175 of
  the 240 are among them, with the same CL bytes, and the other 65 aren't.
  This was read from the DLL; the probe didn't run on Windows 95.
- RegNotifyChangeKeyValue is a stub there and works on Windows 98 SE. The
  built-in ADVAPI32 lacks it (#5050).

The first editions of Windows 95 and 98 weren't looked at. The built-in
Windows takes OSR2.5's list for the one and 98 SE's for the other.

`advapi32_has_windows_98s_stubs` replays the log, and
`windows_95_lacks_some_of_advapi32s_stubs` checks the two lists.
