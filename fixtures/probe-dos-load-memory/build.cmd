@echo off
rem Builds PRB.COM, PRBX.EXE, BIG.EXE, BAD.EXE,
rem FILL.COM, OWN.COM and OWNX.EXE here with FASM.
fasm prbcom.asm PRB.COM
fasm prbexe.asm PRBX.EXE
fasm big.asm BIG.EXE
fasm bad.asm BAD.EXE
fasm fill.asm FILL.COM
fasm owncom.asm OWN.COM
fasm ownexe.asm OWNX.EXE
