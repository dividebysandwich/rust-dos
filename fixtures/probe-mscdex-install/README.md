# MSCDEX's installation checks: INT 2Fh AX=1500h and AX=1100h

This probe was for #3698 (4-4-2 Soccer ends with "MSCDEX not
installed" on rust-dos, although a CD-ROM drive is mounted) and
#1303 (does real MSCDEX answer INT 2Fh AX=1100h without DADAh
pushed?). A program that checks for MSCDEX tests AL after the
call, so what real MSCDEX leaves in AL matters.

`mscdex.asm` (`PRB.COM`) presets every register a call could
change (BX=1234h, CX=5678h, DX=9ABCh, SI=1111h, DI=2222h,
BP=3333h, ES=4242h; CF set, or clear where noted), makes the
call, and logs the registers and FLAGS it left, in the order
AX BX CX DX SI DI BP ES WORD FLAGS. WORD is the word pushed
before the INT in the DADA tests, popped back after the call
(0000 in the other lines). It makes:

- AX=1500h (MSCDEX's installation check) with BX=1234h, and
  again with BX=0, the documented entry, CF clear;
- AX=1100h (the network redirector's installation check, which
  MSCDEX hooks) with nothing pushed, and with DADAh pushed;
- AX=1500h with DADAh pushed;
- AX=150Ch (MSCDEX's version).

`build.cmd` builds it with NASM: `nasm -f bin mscdex.asm -o
PRB.COM`.

## The run

MS-DOS 5.00 in 86Box 6.0, on an AMI 471 board (486DX2 at
66 MHz, 16 MB) with the disk image as the primary IDE master —
not the standard machine of `tools/guest_probe.py`, because
the MS-DOS 6.22 image at hand does not boot in 86Box (its boot
sector's BPB says 4 sectors a track, where the BIOS translates
with 63, so the kernel never loads and the BIOS falls through
to ROM BASIC). The image used is an installed MS-DOS 5.00 one
that boots on its own machine. Into a copy of it went, with
`tools/fat_image.py` at the partition's offset:

- `PRB.COM` at `C:\PRB\PRB.COM`, `MSCDEX.EXE` at
  `C:\DOS\MSCDEX.EXE` (from an MS-DOS 6.22 install; it reports
  version 2.23 by AX=150Ch) and `OAKCDROM.SYS` at
  `C:\OAKCDROM.SYS`;
- a `CONFIG.SYS` loading `OAKCDROM.SYS /D:MSCD001`;
- an `AUTOEXEC.BAT` loading `MSCDEX.EXE /D:MSCD001 /L:D` and
  then running `C:\PRB\PRB.COM`.

For `results-dos5-86box.txt` the machine had a CD image in its
secondary IDE ATAPI drive (channel 1:0), so MSCDEX loaded with
one drive at D:. For `results-dos5-nocd-86box.txt` the same
copy ran with the CD-ROM drive removed from the machine
configuration: the driver finds no drive, MSCDEX.EXE loads
nothing, and every call comes back untouched, which is what
attributes the answers in the CD run to MSCDEX. The logs were
read back from the disk copy after each run, with CRLF turned
into LF. No value in them changes between runs. Only CF
among the FLAGS is claimed; the other bits differ between lines.

## Results

- **AX=1500h answers AX=15FFh, BX=1, CX=3, leaving DX, SI, DI,
  BP and ES as they were, with CF clear.** Both BX entries
  (1234h and 0) get the same answer. Without MSCDEX loaded
  nothing changes, CF included.
- **AX=1100h answers AX=00FFh with or without DADAh pushed**
  (AL=FFh, AH cleared), BX and CX preserved, CF clear. The
  pushed word becomes ADADh only when DADAh was pushed; a
  pushed 1500h call leaves it DADAh. Without MSCDEX loaded
  AX=1100h comes back unchanged and the word stays DADAh.
- **AX=150Ch leaves AX and reports BX=0217h** with MSCDEX
  loaded; without it, nothing changes.

Ralf Brown's Interrupt List (release 61) disagrees on the
first: its AX=1500h entry (`2F1500BX0000`) returns only BX and
CX for MS MSCDEX and gives AX=15FFh to Novell DOS's NWCDEX
only, noting the check does not follow the usual format. The
probe wins: MS MSCDEX answers 15FFh too. Its AX=1100h entry
(`2F1100SFDADA`) matches the DADA to ADAD flip.
