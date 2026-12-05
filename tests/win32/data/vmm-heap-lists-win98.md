# VMM's heap and lists on Windows 98 SE

A probe of VMM's system heap services (_HeapAllocate, _HeapReAllocate,
_HeapFree, _HeapGetSize), its list services (List_Create to
List_Remove_First) and VWIN32's service 0Dh, called from level 0 code
on Windows 98 SE. The tests `vmm_heap_services_behave_as_windows_98s`
and `vmm_list_services_behave_as_windows_98s` in `win32_tests.rs` check
the built-in Windows against it.

`vmm-heap-lists-win98.asm` has the level 0 code. The program,
`vmm-heap-lists-win98.c`, runs it as SafeDisc does: it points the IDT's
gate 5 at the code with selector 28h, as Windows 9x lets level 3 code
do, and raises INT 5. The code writes a record for each call: a tag,
then EAX, ESI and the flags it returned with. The program writes them
to `PRB0.TXT`.

Built with Open Watcom, with the compiler's folder in `WATCOM`:

```
wasm -zq -fo=prb0a.obj vmm-heap-lists-win98.asm
wcc386 -bt=nt -zq -w3 -s -fo=prb0.obj vmm-heap-lists-win98.c
wlink option quiet system nt name PRB0.EXE file prb0.obj,prb0a.obj library kernel32
```

It ran twice, one run after the other in one boot, in 86Box 6.0 (an
ax6bc board, a Pentium II at 350 MHz) on a copy of a Windows 98 SE
install (4.10.2222). `vmm-heap-lists-win98.txt` has both runs. It
leaves out the `LCD`, `LAD` and `LND` records, which are the dwords
around a list's handle and its nodes, as Windows' memory had them. What
they showed is below.

## What it shows

- **VWIN32 0Dh** (`PH1`, `PH2`) returns the same address both times in
  a run, above 80000000h. The process ID that GetCurrentProcessId gives
  XORed with it is the same value in both runs (`pid xor`).
- **_HeapAllocate** returns addresses that are multiples of 16, and
  _HeapGetSize gives the size rounded up to 16: 10h for 1, 3 and 16
  bytes, 70h for 100, 1000h for 4096 and 10000h for 65536 (`HA`, `HGS`).
  _HeapFree returns 1 (`HF`).
- **Reuse:** a block of 64 bytes filled with 55h, freed and allocated
  again with no flags comes back at the same address with its bytes
  (`HB1`, `HB2`, ESI being its first dword). With HEAPZEROINIT (1) it
  comes back zeroed (`HZ`).
- **_HeapReAllocate** to 200 bytes moves that block and gives it D0h
  bytes (`HR1`, `HRS`). To 16 bytes it stays where it is (`HR2`).
- **List_Create** (EAX 0, ECX 12) returns the handle in ESI with CF
  clear and ZF and PF set (`LC`). The handle's first dword is the first
  node, 0 while the list is empty.
- **List_Allocate** returns nodes in EAX with CF clear (`LA`), 10h bytes
  apart for nodes of 12 bytes. Each node's next node is the dword before
  it.
- **List_Attach** puts a node at the head, **List_Attach_Tail** at the
  end, and **List_Insert** puts EAX after ECX: the walk with
  List_Get_First and List_Get_Next (`LGF`, `LGN`) gives 1, 3, 0, 2 for
  `LAT0`, `LAT1`, `LTT2`, `LIN3`. A node returns with ZF clear, the end
  with EAX 0 and ZF set, as does List_Get_First on the empty list
  (`LGF0`).
- **List_Remove** returns with ZF and PF set (flags 246h) and EAX
  unchanged, and with CF set too (247h) for a node not in the list
  (`LRM3`, `LRMX`).
- **List_Remove_First** returns the first node, and 0 with ZF set once
  the list is empty (`LRF`).
- **List_Deallocate** and then List_Allocate give the same node back
  (`LDA`, `LA2`).
- A list made with LF_USE_HEAP (2) behaves the same (`LCH`, `LAH`).
