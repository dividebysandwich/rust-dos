# MSVCRT.DLL's _chkesp on Windows 98 SE

This probe was for #4163. Disney's Dinosaur calls `_chkesp`, which code
built with Visual C++'s `/GZ` calls after each call through a pointer,
with the flags of `cmp esi, esp`. The probe asks Windows 98 SE what the
function does with ZF set and with ZF clear.

`chkesp.c` loads MSVCRT.DLL and finds `_chkesp` by name, and checks that
ordinal 176 is the same function. It then calls it twice, with known
values in EAX, EBX, ECX, EDX, ESI, EDI and EBP:

- with ZF set (`cmp esi, esi`), and logs whether the registers, ESP and
  ZF came back as they were;
- with ZF clear (`test esp, esp`), with an unhandled exception filter
  set, and logs the exception the filter gets and whether its address
  is in `_chkesp`, or that the call returned.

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
    --out fixtures/probe-msvcrt-chkesp/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-msvcrt-chkesp/results-rust-dos.txt
```

The logs are `results-win98se-86box.txt` and `results-rust-dos.txt`
(this branch), with CRLF turned into LF. On main the probe logs
`_chkesp missing`.

## Results

- MSVCRT.DLL exports `_chkesp` as ordinal 176.
- With ZF set it returns with every register, ESP and ZF as they were.
- With ZF clear it raises EXCEPTION_BREAKPOINT (80000003h) at an
  address in `_chkesp`, which the unhandled exception filter gets.
