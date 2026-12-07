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
| W31DRP, W31DRC | W31DRP sets DR1 at level 0, reads it back, and starts W31DRC, which reads DR1 |
| W31DRS, W31DRT | W31DRS starts W31DRT, then sets DR1 and waits; W31DRT yields 20 times, then reads DR1 |

The level 0 code runs through a 386 call gate and a level 0 code
descriptor that the program writes in the LDT through the alias that
W31168A's call gives.

## Where they ran

One copy of Windows for Workgroups 3.11 (German), not a fresh install,
started with `win <program>.exe`, one program per start of Windows:

- **qemu**: qemu-system-i386 6.2, `-cpu 486 -m 16`, an SB16 at 220h, the
  standard VGA driver in SYSTEM.INI. Windows ran in enhanced mode; each
  qemu start is a fresh machine.
- **rust-dos**: the same copy booted in rust-dos (this branch), with the
  S3 driver it was installed with.

## What they found

`results.txt` has the values. Both machines gave:

- GetVersion and INT 2Fh AX=1600h: 0A03h, Windows 3.10. 160Ah: no
  answer (AX unchanged).
- The LDT's alias: 168Ah's entry with AX=0100h gives a level 3 data
  selector through which DS's descriptor reads as LSL and LAR give it,
  and descriptors written through it take effect, call gates included.
  Its number differs: 00A7h on qemu, 009Fh and 00CFh on two starts on
  rust-dos. It isn't a fixed number.
- VMM's pages from 80001000h on: present, open to level 3 and writable
  (the write back didn't fault), holding VMM's data (the dword at
  80001000h was 000000C8h on both). The directory is one of them: on
  rust-dos at 80038000h (CR3 003DC000h, with a gap at 80039000h), on
  qemu at 80039000h (CR3 003DD000h, the pages run to 8003AFFFh), as
  qemu's monitor showed (`info registers`, `info tlb`). So W31VMM's
  entries read through 80038000h are page directory entries on rust-dos
  only.
- DR1, set by one task at level 0, is what every other task reads: a
  task started afterwards, and one started before that yields. Each
  task doesn't have its own.

## What isn't shown

- Windows 3.1 (not for Workgroups), standard mode, or a real PC.
- DR0, DR2 to DR7: only DR1 was written.
- What VMM's pages hold beyond their first dword.
