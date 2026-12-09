# The debug registers at level 0 on Windows 98 SE

This probe was for #3623, Carmageddon II's retail release. Its SafeDisc
1 loader runs a routine at level 0 that reads DR7 with `MOV EAX, DR7`
and adds the value to the key of the pages it decrypts. rust-dos read
DR7 as 0 where a processor reads 400h, so the loader decrypted its code
wrong and page-faulted at 00403EC3. The probe reads the debug registers
at level 0 under Windows 98 SE, the way the loader does, and what
GetThreadContext gives for them.

`drprb.c` points interrupt gate 3 of the IDT at a handler of its own,
with the code selector of the divide-error gate and DPL 3, raises
`INT 3`, and the handler reads DR0 to DR7 with `MOV r32, DRn`, DR4 and
DR5 included (written as bytes, since the assembler doesn't name them).
Then it puts the gate back. It reads them twice, with a `Sleep(500)`
between, and logs GetThreadContext's debug registers for its own
thread. The log is `C:\DRPRB\DRPRB.TXT`.

`build.cmd` builds `DRPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0 with
`fixtures/probe-kernel32-win98/subsys.py`.

## What the processor does

Intel's Software Developer's Manual, volume 3, "Debug Registers",
gives the reserved bits:

- DR6 ("Debug Status Register (DR6)"): bits 4 to 11 and 16 to
  31 read as 1, bit 12 as 0. With no debug condition, DR6 reads
  FFFF0FF0h.
- DR7 ("Debug Control Register (DR7)"): bit 10 reads as 1,
  bits 11, 12, 14 and 15 as 0. With no breakpoint set, DR7 reads 400h.
- DR4 and DR5 ("Debug Registers DR4 and DR5"): with CR4.DE
  clear they are aliases of DR6 and DR7; with it set, a reference to
  them raises #UD. Windows 98 leaves CR4.DE clear, and the emulated
  processor doesn't let a program set it.

The values at reset (volume 3, "IA-32 and Intel 64 Processor States
Following Power-up, Reset, or INIT") are the same: FFFF0FF0h and 400h.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image, and rust-dos ran the same program on its
built-in Windows 98 SE at the same time, built from this pull request's
fix (`windows=builtin`):

```
rust-dos-lock shared --name guest-probe-dr7 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-debug-registers-win98/drprb.exe='C:\DRPRB\DRPRB.EXE' \
    --run 'C:\DRPRB\DRPRB.EXE' --log 'C:\DRPRB\DRPRB.TXT' --done done \
    --out fixtures/probe-debug-registers-win98/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-debug-registers-win98/results-rust-dos.txt
```

The logs are `results-win98se-86box.txt` and `results-rust-dos.txt`
(this pull request's build), with CRLF turned into LF.
`results-rust-dos-main.txt` is the same program on main ee37f3167's
built-in Windows 98 SE, run before the fix.

## Results

- Windows 98 SE sets no breakpoint: DR0 to DR3 read 0 both times, and
  DR7 reads 400h in 86Box, as the manual gives for no breakpoint set.
  Main read 0 there (every debug register read 0), which broke
  Carmageddon II's loader; the fix reads 400h.
- DR5 reads as DR7 in 86Box, so Windows 98 leaves CR4.DE clear.
- DR6 and DR4 read 0 in 86Box, where the manual gives FFFF0FF0h. The
  processor here is 86Box's model of a Pentium II, which keeps DR6's
  reserved bits as written: it is the one value of the probe that
  comes from 86Box's own code instead of the real system's, so the
  manual decides it. The fix reads FFFF0FF0h.
- GetThreadContext gives 0 for Dr6 and Dr7 on Windows 98 SE, without
  the processor's fixed bits, and the built-in Windows gives the same.
  The fix doesn't change it.
