# What KERNEL's functions for loaders leave in the registers

`ENTRYREG.EXE` is a Win16 program that calls the three functions KERNEL
gives the loader of a self-loading module (EntryAddrProc, MyAlloc and
FarSetOwner), each with known values in the registers, and writes to
`ENTRYREG.TXT` what they hold afterwards.

Windows 98's KERNEL gives an ordinary program no address for the first
two: GetProcAddress returns 0 for their ordinals, and Windows ends a
program that imports them. So the probe loads `SELFD.DLL`, the
self-loading library of [probe-win16-self-loading](../probe-win16-self-loading),
and takes the addresses that KERNEL wrote into the table at the start of
its loader segment: MyAlloc at 10h, EntryAddrProc at 14h, FarSetOwner at
24h.

## Building and running

`build.sh` needs Open Watcom (`WATCOM` names its folder), fasm and
Python. Put both files into `C:\PRB` and start
`C:\PRB\ENTRYREG.EXE`; its last line is `done`. The library writes a log
of its own, `C:\PRB\SELF.TXT`, which this probe doesn't use.

`results-win98se-86box.txt` is the log of Windows 98 SE in 86Box, and
`results-rust-dos.txt` that of rust-dos's built-in Windows 98 SE.

## What Windows 98 SE does

- **EntryAddrProc** gives the address in DX:AX. CX is AX OR DX, whatever
  it was before, so it is 0 only when there is no address (an unknown
  ordinal, ordinal 0, module 0). A constant has FFFFh in DX, and in CX.
  BX has an internal address where there is an entry point, and ES
  changes. SI, DI and DS stay.
- **MyAlloc** gives a block's selector in AX and its handle in DX and
  CX, which differ in bit 0 for a moveable block and are equal for a
  fixed one. An empty moveable block has 0 in AX and its handle in DX,
  and an empty fixed one 0 in both. BX and ES change.
- **FarSetOwner** gives the block's handle in AX and its selector in DX.
  CX and ES stay, and BX changes.

## Where rust-dos differs

- BX and ES stay as they were in all three. After MyAlloc of an empty
  moveable block, where Windows' CX has an internal value (0049h), and
  of an empty fixed one, where it has 0, CX stays too.
- For an ordinal of a system module that the built-in one lacks,
  EntryAddrProc gives the address of a stub that ends the program when
  it is called, where Windows has the function. An ordinal that Windows
  lacks too gets the stub as well.
- A fixed block's handle is even, one below its selector, as a moveable
  one's is.
