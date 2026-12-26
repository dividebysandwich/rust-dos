# VMM Out_Debug_String (0001_00C2h) ring-0 probe

Probes VMM's `Out_Debug_String` service (`0001_00C2h`, ordinal 194 in the
Windows 95/98 DDK `vmm.h` / `VMM.INC`) at ring 0 (`CS=0028h`) on retail
Windows 98 SE without a kernel debugger attached, using the DPL-3 32-bit
interrupt gate pattern from `fixtures/probe-ring0-int3/`.

`outdbg.c` installs a temporary gate in vector `59h`, executes four cases
with `EAX=11111111h`, `EBX=22222222h`, `ECX=33333333h`, `EDX=44444444h`,
`EDI=55555555h`, `EBP=66666666h`, and `EFLAGS=000008C7h` (`OF=1, DF=0, SF=1,
ZF=1, AF=0, PF=1, CF=1`), then restores the gate:

1. `vmmcall_mapped`: first `INT 20h; dd 000100C2h` with mapped `ESI`.
2. `vmmcall_mapped_patched`: second call at the patched site.
3. `vxdjmp_mapped`: `INT 20h; dd 000180C2h` (`VxDJmp`) with mapped `ESI`.
4. `vmmcall_unmapped`: `INT 20h; dd 000100C2h` with unmapped `ESI=DEADBEEFh`.

## Key results on Windows 98 SE (86Box, build 2222)

- All four cases return at ring 0 (`CS=0028h`) with every GPR (`EAX` through
  `EBP`, including `ESI`) and `EFLAGS` (`000008C7h`) unchanged.
- Unmapped `ESI=DEADBEEFh` does not fault when no kernel debugger is loaded.
- Windows 98 SE patches `CD 20 C2 00 01 00` to `FF 15 70 0F 01 C0`
  (`call dword ptr [C0010F70h]`) and `CD 20 C2 80 01 00` to
  `FF 25 70 0F 01 C0` (`jmp dword ptr [C0010F70h]`).

## Running

Build `OUTDBG.EXE` with Open Watcom (`build.sh`, with `WATCOM` set), then run:

```sh
rust-dos-lock shared --name guest-probe-outdbg -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put OUTDBG.EXE='C:\OUTDBG.EXE' \
    --run 'C:\OUTDBG.EXE' --log 'C:\OUTDBG.TXT' --done done \
    --out fixtures/probe-vmm-out-debug-string/results-win98se-86box.txt
```
