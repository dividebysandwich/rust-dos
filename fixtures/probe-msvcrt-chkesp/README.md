# MSVCRT.DLL's _chkesp on Windows 98 SE

This probe was for #4163. Disney's Dinosaur calls `_chkesp`, which code
built with Visual C++'s `/GZ` calls with the flags of a comparison of
ESP with the value it should have. The probe asks Windows 98 SE what
the function does with ZF set and with ZF clear.

`chkesp.c` loads MSVCRT.DLL, finds `_chkesp` by name, checks that
ordinal 176 is the same function and logs the DLL's file version. It
then calls `_chkesp` three times, with known values in EAX, EBX, ECX,
EDX, ESI, EDI and EBP, and CF set as a marker:

- with ZF set (`cmp esi, esi`), and logs whether the registers and ESP
  came back as they were, and the arithmetic flags (CF, PF, AF, ZF, SF
  and OF) before and after;
- with ZF clear (`test esp, esp`), under an exception handler of its
  own on the FS:0 chain, four times, with ESP 4 bytes lower each time.
  The handler logs ESP's low byte at the call, the exception, whether
  its address is within 64 bytes of `_chkesp`, where the context's EIP
  is, the context's ESP and EBP as offsets from ESP before the call
  (the return address is at -4), and the context's arithmetic flags.
  It lets the program go on with the
  context as it is; if it were called again, it would step over the
  breakpoint. The probe then logs the registers, ESP and the flags as
  for the first call;
- with ZF clear and no handler but an unhandled exception filter, and
  logs the exception the filter gets and whether its address is in
  `_chkesp`, or that the call returned.

The log is `C:\CHK\CHK.TXT`.

`build.cmd` builds `CHKESP.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0 with
`fixtures/probe-kernel32-win98/subsys.py`.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image:

```
rust-dos-lock shared --name guest-probe-chkesp -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcrt-chkesp/chkesp.exe='C:\CHK\CHKESP.EXE' \
    --run 'C:\CHK\CHKESP.EXE' --log 'C:\CHK\CHK.TXT' --done done \
    --timeout 300 \
    --out fixtures/probe-msvcrt-chkesp/results-win98se-86box.txt
```

The log is `results-win98se-86box.txt`, with CRLF turned into LF. The
test `chkesp_returns_when_esp_matches_and_breaks_when_it_doesnt` in
`tests/win32/win32_tests.rs` checks rust-dos against these results. A
build of rust-dos without `_chkesp` logs `_chkesp missing`.

## Results

- MSVCRT.DLL 6.00.8397.0 exports `_chkesp` as ordinal 176.
- With ZF set it returns with every register, ESP and the arithmetic
  flags as they were.
- With ZF clear it raises EXCEPTION_BREAKPOINT (80000003h) at an
  address in `_chkesp`, with EIP in the context at that address. The
  context's ESP is 24 bytes below the return address and its EBP 4
  bytes below it. The context's arithmetic flags are those of a logic
  operation on that EBP: PF set when its low byte has an even number of
  bits set, clear otherwise, and the others clear, whatever the flags
  were before the call. In the log, ESP's low byte at the call is F4h,
  F0h, ECh and E8h, so EBP's is ECh, E8h, E4h and E0h, and PF is clear,
  set, set and clear (flags 000, 004, 004, 000). A handler
  that lets the program go on is called once, and the call returns with
  every register and ESP as they were, and the context's flags.
- With no handler, the unhandled exception filter gets the breakpoint.
