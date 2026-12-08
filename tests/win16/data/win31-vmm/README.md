# Windows 3.1's VMM, as Windows 3.1 programs see it

These probes are for the shims `Win31Version` and `Win31Vmm`
(`src/win32/shims/win31.rs`). They record what a Windows 3.1 program
that runs code of its own at level 0 finds in enhanced mode: the
version, the LDT's alias, VMM's pages and page directory, and the debug
registers across tasks.

The probes are small Win16 programs that
`write_the_windows_3_11_probe_programs` in
`tests/win16/win16_level0_tests.rs` writes. Run it with `W31_PROBE_DIR`
set to a folder; it is ignored otherwise. Each program writes what it
finds, as binary values, to a file in C:\ (`results.txt` says which):

| Program | What it does |
|---|---|
| W31VER | GetVersion, then INT 2Fh AX=1600h |
| W31V160A | INT 2Fh AX=160Ah |
| W31168A | INT 2Fh AX=168Ah with "MS-DOS", then that entry with AX=0100h, then DS's descriptor read through the selector it gave |
| W31VMM | through a flat data selector: the dword at 80001000h, page directory entries read through 80038000h, and a write of the dword at 80001000h back to it |
| W31DIR | finds the page directory among VMM's pages: the first page from 80001000h on whose 1024 dwords are all 0 or present 4 KB directory entries, with those of the program's code and of 80000000h present; then writes its first dword back from level 3 |
| W31DRP, W31DRC | W31DRP sets DR1 at level 0, reads it back, and starts W31DRC, which reads DR1 |
| W31DRS, W31DRT | W31DRS starts W31DRT, then sets DR1 and waits; W31DRT yields 20 times, then reads DR1 |

The level 0 code runs through a 386 call gate and a level 0 code
descriptor that the program writes in the LDT through the alias that
W31168A's call gives.

## Where they ran

One copy of Windows for Workgroups 3.11 (German), not a fresh install,
started with `win <program>.exe`, one program per start of Windows:

- **86Box**: 86Box 6.0, a Lucky Star LS-486E with a 486DX2-66 and 16 MB,
  an ET4000AX, an SB16 at 220h, the standard VGA driver in SYSTEM.INI.
  Windows ran in enhanced mode. This is the run AGENTS.md asks for, an
  emulated real PC, and the shim follows it.
- **qemu**: qemu-system-i386 6.2, `-cpu 486 -m 16`, an SB16 at 220h, the
  same SYSTEM.INI; each qemu start is a fresh machine.
- **rust-dos**: the same copy booted in rust-dos (this branch), with the
  S3 driver it was installed with. It shows how rust-dos runs Windows,
  not what Windows does.

W31DIR ran on 86Box only.

## What they found

`results.txt` has the values. On 86Box:

- GetVersion and INT 2Fh AX=1600h: 0A03h, Windows 3.10. 160Ah: no
  answer (AX unchanged). The same on the other two.
- The LDT's alias: 168Ah's entry with AX=0100h gives a level 3 data
  selector through which DS's descriptor reads as LSL and LAR give it,
  and descriptors written through it take effect, call gates included.
  Its number isn't fixed: 00DFh on 86Box, 00A7h on qemu, 009Fh and
  00CFh on two starts on rust-dos.
- VMM's pages from 80001000h on: present, open to level 3 and writable
  (the write back didn't fault), holding VMM's data (the dword at
  80001000h was 000000C8h on all three).
- The page directory is one of them, at 80038000h (W31DIR), and level 3
  writes it too (W31DIR's write back didn't fault). W31VMM's entries
  read through 80038000h are the same as on rust-dos, whose directory
  was there too (CR3 003DC000h). qemu had it a page higher, at
  80039000h (CR3 003DD000h, as its monitor showed), and W31VMM's values
  there aren't directory entries.
- DR1, set by one task at level 0, is what every other task reads: a
  task started afterwards, and one started before that yields. Each
  task doesn't have its own. The same on the other two.

## What isn't shown

- Windows 3.1 (not for Workgroups), standard mode, or a real PC.
- DR0, DR2 to DR7: only DR1 was written.
- What VMM's pages hold beyond their first dword.
