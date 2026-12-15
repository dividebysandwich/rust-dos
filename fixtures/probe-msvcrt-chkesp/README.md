# MSVCRT.DLL's _chkesp on Windows 98 SE

This probe was for #4163. Disney's Dinosaur calls `_chkesp`, which code
built with Visual C++'s `/GZ` calls with the flags of a comparison of
ESP with the value it should have. The probe asks Windows 98 SE what
the function does with ZF set and with ZF clear.

`chkesp.c` loads MSVCRT.DLL, finds `_chkesp` by name, checks that
ordinal 176 is the same function and logs the DLL's file version. It
calls `_chkesp` with ZF set, then with ZF clear under a frame-based
exception handler at four stack positions, and finally with ZF clear
under a top-level exception filter. That filter logs the exception
and exits.

`chkframe.c` extends the check. It uses equal and unequal `cmp`
instructions and sets patterns of arithmetic flags at a fixed stack
position. It tests 33 stack offsets that cross a low-byte boundary,
varies the caller's EBP independently, and identifies the original
register values stored in the breakpoint frame. A frame-based handler
and a top-level filter each continue once with the original context.
Each also continues after setting EAX, EBX, ECX, EDX, ESI, EDI and the
arithmetic flags in the supplied context. The caller records which
changes reach it.

Both probes write `C:\CHK\CHK.TXT`. In a Visual Studio 2019 x86
developer command prompt, run `build.cmd` to build `CHKESP.EXE` or
`build.cmd chkframe` to build `CHKFRAME.EXE`. The build links without a
C runtime and uses `fixtures/probe-kernel32-win98/subsys.py` to set the
subsystem version to 4.0.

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

For the extended probe, change the host file in `--put` to
`fixtures/probe-msvcrt-chkesp/chkframe.exe` and the output file in
`--out` to `fixtures/probe-msvcrt-chkesp/results-frame-win98se-86box.txt`.
Both logs have CRLF turned into LF. To replay either probe in built-in
Windows 98 SE, add `--no-86box --rust-dos RUST_DOS_EXE` and use
`--rust-dos-out` for the output. The logs from release build
`d704b9d2d` are `results-rust-dos-branch.txt` and
`results-frame-rust-dos-branch.txt`. The branch uses the same measured
frame and passes the ECX and flag edits back to the caller. Compare
parity against the stack address from each run.

The test `chkesp_returns_when_esp_matches_and_breaks_when_it_doesnt`
in `tests/win32/win32_tests.rs` checks the breakpoint, the context's
stack offsets and flags, and which register and flag changes the caller
sees after the filter continues. A build without `_chkesp` logs
`_chkesp missing`.

## Results

- MSVCRT.DLL 6.00.8397.0 exports `_chkesp` as ordinal 176.
- With ZF set, the call preserved the registers, ESP and arithmetic
  flags in both tested cases. The equal `cmp` produced flags 044h.
  The input with all six arithmetic bits set was 8D5h.
- With ZF clear, the handler and the filter each received
  EXCEPTION_BREAKPOINT (80000003h) within `_chkesp`. The context's EIP
  pointed to that breakpoint, its ESP was 28 bytes below the
  pre-call ESP, and its EBP was 8 bytes below it. The seven stack
  words at offsets −28 through −4 held the caller's EDI, ESI, EBX,
  EDX, EAX, EBP and the return address. The extended log encodes
  these as `ISBDAPR`.
- Across the stack sweep, the context's PF matched the parity of the
  low byte of context EBP in all 33 cases. Other arithmetic flags
  were clear. At pre-call ESP low E4h, the context's PF was clear.
  Parity of EBP minus 16 would have set it. With pre-call ESP low E0h
  the context's flags were 004h across incoming flag patterns
  000h, 001h, 004h, 095h and 894h, and with the caller's EBP low byte
  set to FCh, 00h or 04h.
- When the handler or filter continued with the original context,
  the call returned with all registers and ESP preserved and the
  context's arithmetic flags. After either callback edited EAX,
  EBX, ECX, EDX, ESI, EDI and the arithmetic flags, the caller saw
  ECX change to 89ABCDEFh and the arithmetic flags to 891h. ESP and
  the other registers kept their pre-call values.
