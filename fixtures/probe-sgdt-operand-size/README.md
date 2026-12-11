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

That is what the Intel SDM's SGDT and SIDT pages give in "Operation"
(the full 32-bit base is stored for operand size 16 or 32), and its
LGDT and LIDT pages for the 24-bit load.

`results-rust-dos-main.txt` is the same program on rust-dos before the
fix (its built-in DOS with `ems=false`, so in real mode): the 16-bit
SGDT and SIDT stored 00h as the base's top byte.
