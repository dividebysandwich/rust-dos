# SGDT and SIDT with a 16-bit operand size

This probe is for #3496: what a 16-bit SGDT or SIDT (no 66h prefix in
16-bit code) stores of the base, and what a 16-bit LGDT or LIDT loads.

`SGDTPRB.COM`, from `sgdtprb.asm` (`nasm -f bin -o SGDTPRB.COM
sgdtprb.asm`), runs in real mode under MS-DOS without EMM386. With
interrupts off it loads GDTR and IDTR with base 89ABCDEFh, stores them
with both operand sizes into buffers filled with 5Ah, loads the same
six bytes with a 16-bit LGDT and LIDT and stores them again with a
32-bit SGDT and SIDT, then puts the registers back. Each line of the
output is the six bytes stored: the limit, then the base field.

`results-86box-pentium2.txt` is its output on MS-DOS 6.22, booted from
a floppy in 86Box 6.0 on the standard DOS machine of
`tools/guest_probe.py` (an AOpen AX6BC with a Pentium II):

```
python tools/guest_probe.py --kind dos --image DOS622.IMG \
    --delete 'A:\QBASIC.HLP' --put SGDTPRB.COM='A:\SGDTPRB.COM' \
    --run 'A:\SGDTPRB.COM > A:\SGDT.TXT' --log 'A:\SGDT.TXT' \
    --done done --out results-86box-pentium2.txt
```

What it shows:

- SGDT and SIDT store all four bytes of the base (`EF CD AB 89`) with
  either operand size.
- LGDT and LIDT with a 16-bit operand size load 24 bits of the base:
  the base read back is 00ABCDEFh.

The BIOS and DOS here are real, but the CPU is 86Box's emulation of a
Pentium II, so for these instructions this run is 86Box's behaviour and
only agrees with the evidence (`docs/real-behaviour.md`). The evidence
is the Intel SDM, Vol. 2B. Its SGDT and SIDT pages say in the
description and in "Operation" that with an operand size of 16 or 32
the limit goes to the low 2 bytes and the full 32-bit base to the high
4 bytes. Its LGDT and LIDT pages give the 24-bit load. The SGDT page's
"IA-32 Architecture Compatibility" paragraph still says that processors
after the 286 fill the upper 8 bits of the 16-bit form with 0s, which
the description and "Operation" contradict. rust-dos follows those two:
Win32s's W32SYS reads the GDT through the base a 16-bit SGDT stores,
and Windows 3.1 keeps its GDT above 80000000h, so W32SYS works on a
real CPU only if the store has the top byte (#3496).

`results-rust-dos-main.txt` is the same program on rust-dos before the
fix (its built-in DOS with `ems=false`, so in real mode): the 16-bit
SGDT and SIDT stored 00h as the base's top byte.
