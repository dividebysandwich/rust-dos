# What KERNEL's functions for loaders leave in the registers

`ENTRYREG.EXE` is a Win16 program that calls the functions of KERNEL
that the loader of a self-loading module uses (EntryAddrProc, MyAlloc,
FarSetOwner and PatchCodeHandle) and GetProcAddress, each with known
values in the registers and the flags, and writes to
`C:\PRB\ENTRYREG.TXT` what they hold afterwards.

GetProcAddress gives 0 for the first two on Windows 98 SE (the log's
second line). So the probe loads `SELFD.DLL`, the self-loading library
of [probe-win16-self-loading](../probe-win16-self-loading), and takes
the addresses that KERNEL wrote into the table at the start of its
loader segment: MyAlloc at 10h, EntryAddrProc at 14h, FarSetOwner at
24h.

## Building and running

`build.sh` needs Open Watcom (`WATCOM` names its folder), fasm and
Python. The run on Windows 98 SE (4.10.2222 A) took the standard machine
of [guest-probes.md](../../docs/guest-probes.md), in 86Box 6.0:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --86box 86BOX --put "ENTRYREG.EXE=C:\PRB\ENTRYREG.EXE" \
        --put "SELFD.DLL=C:\PRB\SELFD.DLL" --run "C:\PRB\ENTRYREG.EXE" \
        --log "C:\PRB\ENTRYREG.TXT" --done done --out LOG

The library writes a log of its own, `C:\PRB\SELF.TXT`, which this probe
doesn't use.

`results-win98se-86box.txt` is that run's log, and
`results-rust-dos.txt` that of rust-dos's built-in Windows 98 SE.
Handles, selectors, addresses and BX change between runs and systems.
The line below each call has what doesn't: `cx:` and `dx:` name the
values that the register equals.

## What Windows 98 SE does

SI, DI, BP, DS and SP stay in all of them.

- **EntryAddrProc** gives the address in DX:AX. CX is AX OR DX, whatever
  it was before. Without an address (an unknown ordinal, ordinal 0,
  module 0) all three are 0 and ZF is set; with one ZF is clear. CF is
  clear. A constant has FFFFh in DX, and in CX. BX has an internal
  address where there is an entry point, and ES changes.
- **GetProcAddress** leaves the same in AX, DX, CX and ZF, for ordinals,
  names and names such as `#15`, found or not. CF is set after a constant
  and clear otherwise.
- **MyAlloc** gives a block's selector in AX and its handle in DX and
  CX. The handle is one below the selector for a block that the flags
  call moveable (10h), and the selector for any other. Without a block
  (no memory for 2 GB, or an empty one that isn't moveable) all three
  are 0. An empty moveable block has 0 in AX, its handle in DX, and in
  CX the high byte of its GlobalFlags (49h, 40h or 41h). The block is
  data when the flags' low three bits are 1 or 7 and code for the others
  tried (0, 2, 3 and 5), and can be larger than 64 KB. ZF and CF are
  clear. BX and ES change.
- **FarSetOwner** from the loader's table gives the block's handle in AX
  and its selector in DX, whichever of the two it was given. For an empty
  block, a discarded one too, DX is 0 and CX is as after MyAlloc. For 0,
  AX and DX are 0. Else CX stays. ZF and CF are clear. BX changes, and ES
  for an empty block and for 0. The one that KERNEL exports (403) has
  another address. It leaves all of these registers as they were, and ZF
  and CF clear.
- **PatchCodeHandle** gives what it was given in AX and the segment's
  selector in DX, with ZF clear. CX is the segment's number in its module
  and CF is clear if the module owns the block. SELFD's segments 2 and 3
  belong to the task that loaded it: for them, as for a block that is no
  segment, CX stays and CF is set. Once FarSetOwner has given them to the
  module CX is 2 and 3. For an empty block DX is 0 and CX its flags, and
  for 0 AX and DX are 0 and CX stays, with ZF set and CF clear for both.
  BX changes, and ES but for 0.

## Where rust-dos differs

- BX and ES stay as they were in all of them.
- For an ordinal of a system module that the built-in one lacks,
  EntryAddrProc gives the address of a stub that ends the program when
  it is called, where Windows has the function. An ordinal that Windows
  lacks too, such as KERNEL's 9999, gets the stub as well.
- SHELL isn't loaded while the probe runs, so EntryAddrProc gets module 0
  for it. On Windows 98 the desktop has loaded it.
- GetProcAddress finds the ordinals 667 and 668, and a program can
  import them.
- GlobalAlloc's fixed blocks and a module's fixed segments have their
  selector as their handle, where Windows' handle is one below it
  ([probe-win16-globalunwire](../probe-win16-globalunwire)), so the
  table's FarSetOwner and PatchCodeHandle give the same in AX and DX for
  them. GlobalHandle of an empty block has a selector, where Windows has
  0.
- GlobalFlags lacks Windows' bits 0800h, of a discardable code segment,
  and 0400h, of a data segment.

What the functions do with a freed or unknown handle, whether
PatchCodeHandle patches a segment that the task owns, and what
EntryAddrProc gives for a segment that the loader hasn't allocated yet,
isn't tried here (#5613).
