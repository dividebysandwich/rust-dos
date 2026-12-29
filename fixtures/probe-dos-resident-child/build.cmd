@echo off
rem Builds RC.COM, KIDX.EXE, BIGX.EXE and SMALL.EXE here with FASM.
fasm rc.asm RC.COM
fasm kidx.asm KIDX.EXE
fasm bigx.asm BIGX.EXE
fasm small.asm SMALL.EXE
