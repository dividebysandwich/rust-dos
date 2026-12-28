# What KERNEL's functions for loaders leave in the registers

`ENTRYREG.EXE` is a Win16 program that calls the functions of KERNEL
that the loader of a self-loading module uses (EntryAddrProc, MyAlloc,
FarSetOwner and PatchCodeHandle), each with known values in the
registers, and writes to `C:\PRB\ENTRYREG.TXT` what they hold
afterwards.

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

SI, DI, BP, DS and SP stay in all four functions.

- **EntryAddrProc** gives the address in DX:AX. CX is AX OR DX, whatever
  it was before. Without an address (an unknown ordinal, ordinal 0,
  module 0) all three are 0 and ZF is set, and with one ZF is clear. A
  constant has FFFFh in DX, and in CX. BX has an internal address where
  there is an entry point, and ES changes.
- **MyAlloc** gives a block's selector in AX and its handle in DX and
  CX. The handle is one below the selector for a block that the flags
  call moveable (10h), and the selector for any other. An empty moveable
  block has 0 in AX, its handle in DX and an internal value in CX. An
  empty fixed one, and one there is no memory for, have 0 in all three.
  BX and ES change.
- **FarSetOwner** gives the block's handle in AX and its selector in DX,
  whichever of the two it was given. For an empty block DX is 0 and CX
  has an internal value, and for block 0 both are 0. Else CX and ES
  stay, and BX changes.
- **PatchCodeHandle** gives what it was given in AX, the segment's
  selector in DX and 1 in CX. For 0, AX and DX are 0, ZF is set and CX
  stays. BX changes.

## Where rust-dos differs

- BX and ES stay as they were in all four. CX stays after MyAlloc and
  FarSetOwner with an empty moveable block, where Windows has an
  internal value (0049h), and after PatchCodeHandle. The flags stay but
  for ZF after EntryAddrProc.
- For an ordinal of a system module that the built-in one lacks,
  EntryAddrProc gives the address of a stub that ends the program when
  it is called, where Windows has the function. An ordinal that Windows
  lacks too, such as KERNEL's 9999, gets the stub as well.
- GetProcAddress finds the ordinals 667 and 668, and a program can
  import them.
- GlobalAlloc's fixed blocks have their selector as their handle, where
  Windows' handle is one below it
  ([probe-win16-globalunwire](../probe-win16-globalunwire)), so
  FarSetOwner gives the same in AX and DX. GlobalHandle of an empty
  block has a selector, where Windows has 0.
